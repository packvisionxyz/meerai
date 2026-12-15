use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use meerai_agents::AgentEvent;
use meerai_session::SessionId;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("meerai-network-{}", SessionId::new()));
        fs::create_dir_all(root.join("config/meerai")).unwrap();
        fs::create_dir_all(root.join("workspace/.meerai")).unwrap();
        fs::write(root.join("workspace/.meerai/settings.yml"), "{}").unwrap();
        Self(root)
    }

    fn base_command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_meerai"));
        command
            .current_dir(self.0.join("workspace"))
            .kill_on_drop(true)
            .env_clear()
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("MEERAI_DISABLE_KEYCHAIN", "1")
            .env("MEERAI_VAULT_PASSPHRASE", "fixture-only");
        command
    }

    fn command(&self, endpoint: &str) -> Command {
        fs::write(
            self.0.join("config/meerai/providers.yml"),
            format!(
                "providers:
  - id: fixture
    adapter: openai
    base_url: {endpoint}/v1/
    env_vars: [FIXTURE_API_KEY]
"
            ),
        )
        .unwrap();
        let mut command = self.base_command();
        command
            .env("FIXTURE_API_KEY", "fixture-secret")
            .env("NO_PROXY", "*")
            .args([
                "--provider",
                "fixture",
                "--model",
                "gpt-4o",
                "--json",
                "--prompt",
                "test",
            ]);
        command
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn run(mut command: Command, expected_exit: i32) -> String {
    let output = tokio::time::timeout(Duration::from_secs(30), command.output())
        .await
        .expect("headless turn timed out")
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        output.status.code(),
        Some(expected_exit),
        "{stdout}\n{stderr}"
    );
    assert!(!stdout.contains("fixture-secret") && !stderr.contains("fixture-secret"));
    let events = stdout
        .lines()
        .map(|line| serde_json::from_str::<AgentEvent>(line).unwrap())
        .collect::<Vec<_>>();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, AgentEvent::TurnStarted { .. })),
        "{stdout}"
    );
    if expected_exit == 1 {
        assert!(
            events
                .iter()
                .any(|event| matches!(event, AgentEvent::Error { .. })),
            "{stdout}"
        );
    } else {
        assert!(stdout.contains("fixture-answer"), "{stdout}");
    }
    stderr
}

async fn request(mut socket: TcpStream) -> (TcpStream, String) {
    let mut reader = BufReader::new(&mut socket);
    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    let mut size = 0;
    loop {
        let mut header = String::new();
        assert!(reader.read_line(&mut header).await.unwrap() > 0);
        if header == "\r\n" {
            break;
        }
        if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
            size = value.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; size];
    reader.read_exact(&mut body).await.unwrap();
    (socket, line)
}

#[tokio::test]
async fn required_proxy_refusal_never_falls_back_to_direct_or_ambient_proxy() {
    let fixture = Fixture::new();
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ambient = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = origin.local_addr().unwrap();
    fs::write(
        fixture.0.join("config/meerai/config.yml"),
        format!(
            "llm_network:\n  mode: require_proxy\n  proxy: {}\n",
            proxy.local_addr().unwrap()
        ),
    )
    .unwrap();
    let mut cmd = fixture.command(&format!("https://{target}"));
    cmd.env(
        "HTTPS_PROXY",
        format!("http://{}", ambient.local_addr().unwrap()),
    );
    let mut attempts = 0;
    tokio::select! {
        biased;
        _ = origin.accept() => panic!("connected directly"),
        _ = ambient.accept() => panic!("used environment proxy"),
        _ = async {
            loop {
                let (mut stream, line) = request(proxy.accept().await.unwrap().0).await;
                assert_eq!(line, format!("CONNECT {target} HTTP/1.1\r\n"));
                attempts += 1;
                stream.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\nfixture-secret").await.unwrap();
            }
        } => unreachable!(),
        stderr = run(cmd, 1) => {
            assert!(stderr.contains("agent provider 'fixture' via required proxy"), "{stderr}");
        }
    }
    assert!(attempts > 1);
}

#[tokio::test]
async fn invalid_user_policy_blocks_inference_without_echoing_configuration() {
    let fixture = Fixture::new();
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    fs::write(
        fixture.0.join("config/meerai/config.yml"),
        "llm_network:\n  mode: require_proxy\n  proxy: fixture-secret\n",
    )
    .unwrap();
    let cmd = fixture.command(&format!("http://{}", origin.local_addr().unwrap()));
    tokio::select! {
        biased;
        _ = origin.accept() => panic!("bad policy silently allowed a direct request"),
        stderr = run(cmd, 1) => assert!(stderr.contains("config.yml"), "{stderr}"),
    }
}

#[tokio::test]
async fn project_policy_cannot_change_default_http_inference() {
    check_default_http(false).await;
}

#[tokio::test]
async fn absent_user_policy_keeps_environment_proxy() {
    check_default_http(true).await;
}

async fn check_default_http(use_proxy: bool) {
    let fixture = Fixture::new();
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let project_proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    fs::write(
        fixture.0.join("workspace/.meerai/config.yml"),
        format!(
            "llm_network:\n  mode: require_proxy\n  proxy: {}\n",
            project_proxy.local_addr().unwrap()
        ),
    )
    .unwrap();
    let mut cmd = fixture.command(&format!("http://{}", origin.local_addr().unwrap()));
    let ambient = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (expected, forbidden, path) = if use_proxy {
        cmd.env_remove("NO_PROXY").env(
            "HTTP_PROXY",
            format!("http://{}", ambient.local_addr().unwrap()),
        );
        (
            &ambient,
            &origin,
            format!(
                "http://{}/v1/chat/completions",
                origin.local_addr().unwrap()
            ),
        )
    } else {
        (&origin, &ambient, "/v1/chat/completions".into())
    };
    let serve = async {
        let (mut stream, line) = request(expected.accept().await.unwrap().0).await;
        assert!(line.starts_with(&format!("POST {path} ")), "{line}");
        let body = concat!(
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"fixture-answer\"}}]}\n\n",
            "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n",
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).await.unwrap();
    };
    tokio::select! {
        biased;
        _ = project_proxy.accept() => panic!("used a project-supplied proxy"),
        _ = forbidden.accept() => panic!("ignored the environment routing policy"),
        _ = async { tokio::join!(serve, run(cmd, 0)) } => {}
    }
}

#[tokio::test]
async fn wireguard_mode_without_config_blocks_inference_permanently() {
    let fixture = Fixture::new();
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    fs::write(
        fixture.0.join("config/meerai/config.yml"),
        "llm_network:\n  mode: wireguard\n",
    )
    .unwrap();
    let cmd = fixture.command(&format!("https://{}", origin.local_addr().unwrap()));
    tokio::select! {
        biased;
        _ = origin.accept() => panic!("missing WireGuard config fell back to direct request"),
        stderr = run(cmd, 1) => assert!(stderr.contains("no WireGuard configuration"), "{stderr}"),
    }
}

#[tokio::test]
async fn wireguard_mode_unreachable_peer_fails_closed_without_direct_or_ambient_fallback() {
    let fixture = Fixture::new();
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ambient = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let dead_peer = dead_udp.local_addr().unwrap();
    drop(dead_udp);

    let private = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
    let psk = "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=";
    let conf = format!(
        "[Interface]\nPrivateKey = {private}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\
         [Peer]\nPublicKey = AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=\n\
         PresharedKey = {psk}\nEndpoint = {dead_peer}\nAllowedIPs = 0.0.0.0/0\n"
    );
    let conf_path = fixture.0.join("wg.conf");
    fs::write(&conf_path, conf).unwrap();
    let import_out = fixture
        .base_command()
        .args(["config", "import-wireguard"])
        .arg(&conf_path)
        .output()
        .await
        .unwrap();
    assert!(
        import_out.status.success(),
        "{}",
        String::from_utf8_lossy(&import_out.stderr)
    );
    fs::write(
        fixture.0.join("config/meerai/config.yml"),
        "llm_network:\n  mode: wireguard\n",
    )
    .unwrap();

    let mut cmd = fixture.command(&format!("https://{}", origin.local_addr().unwrap()));
    cmd.env(
        "HTTPS_PROXY",
        format!("http://{}", ambient.local_addr().unwrap()),
    );
    tokio::select! {
        biased;
        _ = origin.accept() => panic!("WireGuard connected directly"),
        _ = ambient.accept() => panic!("WireGuard used environment proxy"),
        stderr = run(cmd, 1) => {
            assert!(stderr.contains("agent provider 'fixture' via WireGuard"), "{stderr}");
            assert!(!stderr.contains(private) && !stderr.contains(psk));
        }
    }
}

#[tokio::test]
async fn project_wireguard_policy_cannot_change_default_http_inference() {
    let fixture = Fixture::new();
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    fs::write(
        fixture.0.join("workspace/.meerai/config.yml"),
        "llm_network:\n  mode: wireguard\n",
    )
    .unwrap();
    let cmd = fixture.command(&format!("http://{}", origin.local_addr().unwrap()));
    let serve = async {
        let (mut stream, line) = request(origin.accept().await.unwrap().0).await;
        assert!(line.starts_with("POST /v1/chat/completions "), "{line}");
        let body = concat!(
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"fixture-answer\"}}]}\n\n",
            "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n",
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).await.unwrap();
    };
    tokio::join!(serve, run(cmd, 0));
}

#[tokio::test]
async fn wireguard_config_file_in_policy_fails_closed_without_import_or_key_leak() {
    let fixture = Fixture::new();
    let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ambient = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let dead_peer = dead_udp.local_addr().unwrap();
    drop(dead_udp);

    let private = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
    let psk = "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=";
    let conf = format!(
        "[Interface]\nPrivateKey = {private}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\
         [Peer]\nPublicKey = AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=\n\
         PresharedKey = {psk}\nEndpoint = {dead_peer}\nAllowedIPs = 0.0.0.0/0\n"
    );
    fs::write(fixture.0.join("config/meerai/client.conf"), conf).unwrap();
    fs::write(
        fixture.0.join("config/meerai/config.yml"),
        "llm_network:\n  mode: wireguard\n  config: client.conf\n",
    )
    .unwrap();

    let mut cmd = fixture.command(&format!("https://{}", origin.local_addr().unwrap()));
    cmd.env(
        "HTTPS_PROXY",
        format!("http://{}", ambient.local_addr().unwrap()),
    );
    tokio::select! {
        biased;
        _ = origin.accept() => panic!("WireGuard connected directly"),
        _ = ambient.accept() => panic!("WireGuard used environment proxy"),
        stderr = run(cmd, 1) => {
            assert!(stderr.contains("agent provider 'fixture' via WireGuard"), "{stderr}");
            assert!(!stderr.contains(private) && !stderr.contains(psk));
        }
    }

    fs::remove_file(fixture.0.join("config/meerai/client.conf")).unwrap();
    let missing_cmd = fixture.command(&format!("https://{}", origin.local_addr().unwrap()));
    tokio::select! {
        biased;
        _ = origin.accept() => panic!("missing WireGuard file fell back to direct"),
        stderr = run(missing_cmd, 1) => {
            assert!(stderr.contains("cannot read WireGuard config file"), "{stderr}");
        }
    }
}
