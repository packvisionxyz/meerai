#![allow(dead_code)]

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::KeyPair;
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_SHA256};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use meerai_agents::{AgentCommand, TurnId};
use meerai_common::server_config::{ExposureMode, PublicOrigin, ServerAuthMode};
use meerai_daemon::{
    BearerToken, DEFAULT_SERVE_SECRET, SecretError, ServeAuth, ServeConfig, ServeSecret,
    start_server,
};
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_policy::ApprovalMode;
use meerai_session::{SessionId, SessionSummary};
use meerai_store::Store;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

const STRONG_SECRET: &str = "strong-remote-secret-value";

struct TestOpener {
    next_id: Mutex<u64>,
    store: Option<Store>,
    _rxs: Mutex<Vec<mpsc::UnboundedReceiver<AgentCommand>>>,
}

impl TestOpener {
    fn new() -> Self {
        Self {
            next_id: Mutex::new(1),
            store: None,
            _rxs: Mutex::new(Vec::new()),
        }
    }

    fn with_store(store: Store) -> Self {
        Self {
            next_id: Mutex::new(1),
            store: Some(store),
            _rxs: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl SessionOpener for TestOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (_event_tx, event_rx) = mpsc::unbounded_channel();
        self._rxs.lock().unwrap().push(cmd_rx);
        Ok(OpenedSession {
            session_id: id.clone(),
            title: None,
            backend: Backend::Native,
            provider: "anthropic".to_string(),
            model: "test-model".to_string(),
            approval_mode: ApprovalMode::Ask,
            transient: false,
            effort: None,
            temperature: None,
            cwd: PathBuf::from("."),
            events: Vec::new(),
            cmd_tx,
            event_rx,
        })
    }

    async fn create_session(&self) -> anyhow::Result<OpenedSession> {
        let seq = {
            let mut guard = self.next_id.lock().unwrap();
            let seq = *guard;
            *guard += 1;
            seq
        };
        let id = SessionId::from_raw(format!("ses-remote-{seq}"));
        self.open_session(&id).await
    }

    async fn create_session_at(&self, cwd: &std::path::Path) -> anyhow::Result<OpenedSession> {
        let seq = {
            let mut guard = self.next_id.lock().unwrap();
            let seq = *guard;
            *guard += 1;
            seq
        };
        let id = SessionId::from_raw(format!("ses-remote-{seq}"));
        if let Some(ref store) = self.store {
            let cwd_str = cwd.to_string_lossy().to_string();
            store.immediate(|tx| {
                tx.execute(
                    "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?2, 1, 1)",
                    [id.as_str(), cwd_str.as_str()],
                )?;
                Ok(())
            })?;
        }
        self.open_session(&id).await
    }

    async fn open_hub_session(
        &self,
        id: &SessionId,
        _agent_id: &str,
        _max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        self.open_session(id).await
    }

    async fn create_hub_session(
        &self,
        cwd: &std::path::Path,
        _agent_id: &str,
        _max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        self.create_session_at(cwd).await
    }

    async fn fork_session(&self, id: &SessionId, _turn: &TurnId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("fork_session not implemented for {id}")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }
}

struct RawResp {
    status: u16,
    headers: HashMap<String, Vec<String>>,
    body: Vec<u8>,
}

impl RawResp {
    fn body_str(&self) -> &str {
        std::str::from_utf8(&self.body).unwrap_or("")
    }

    fn first_header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .and_then(|vals| vals.first())
            .map(String::as_str)
    }

    fn all_headers(&self, name: &str) -> &[String] {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

async fn send_raw(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> RawResp {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut raw = format!("{method} {path} HTTP/1.1\r\n");
    let mut has_conn = false;
    let mut has_len = false;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("connection") {
            has_conn = true;
        }
        if k.eq_ignore_ascii_case("content-length") {
            has_len = true;
        }
        raw.push_str(&format!("{k}: {v}\r\n"));
    }
    if !has_len && !body.is_empty() {
        raw.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if !has_conn {
        raw.push_str("Connection: close\r\n");
    }
    raw.push_str("\r\n");
    let mut payload = raw.into_bytes();
    payload.extend_from_slice(body);
    stream.write_all(&payload).await.unwrap();
    stream.flush().await.unwrap();

    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == std::io::ErrorKind::ConnectionReset && !buf.is_empty() => {
                break;
            }
            Err(err) => panic!("HTTP read failed: {err}"),
        }
    }

    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP response head");
    let head = std::str::from_utf8(&buf[..split]).unwrap();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap();
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut header_map: HashMap<String, Vec<String>> = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            header_map
                .entry(k.trim().to_ascii_lowercase())
                .or_default()
                .push(v.trim().to_string());
        }
    }
    RawResp {
        status,
        headers: header_map,
        body: buf[split + 4..].to_vec(),
    }
}

fn sign_rs256_jwt(keypair: &KeyPair, kid: &str, claims: &Value) -> String {
    let header = json!({
        "alg": "RS256",
        "typ": "JWT",
        "kid": kid});
    let header_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).unwrap());
    let claims_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(claims).unwrap());
    let signing_input = format!("{header_b64}.{claims_b64}");
    let mut sig = vec![0u8; keypair.public_modulus_len()];
    keypair
        .sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            signing_input.as_bytes(),
            &mut sig,
        )
        .unwrap();
    format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(sig))
}

fn jwk_json(keypair: &KeyPair, kid: &str) -> Value {
    let pub_key = keypair.public_key();
    let n = URL_SAFE_NO_PAD.encode(pub_key.modulus().big_endian_without_leading_zero());
    let e = URL_SAFE_NO_PAD.encode(pub_key.exponent().big_endian_without_leading_zero());
    json!({
        "kty": "RSA",
        "alg": "RS256",
        "use": "sig",
        "kid": kid,
        "n": n,
        "e": e})
}

async fn spawn_jwks_server(keypair: &KeyPair, kid: &str) -> String {
    let jwk = jwk_json(keypair, kid);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let body = serde_json::to_vec(&json!({ "keys": [jwk] })).unwrap();
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    format!("http://{addr}/cdn-cgi/access/certs")
}

fn future_exp(offset_secs: i64) -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    now + offset_secs
}

fn basic_auth(user: &str, secret: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{secret}")))
}
#[tokio::test]
async fn ac2_non_local_exposure_fails_closed_before_binding() {
    let opener = Arc::new(TestOpener::new());
    let registry = SessionRegistry::new();

    let none_cfg = ServeConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        exposure: ExposureMode::LocalTunnel,
        public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
        cors_allowed_origins: Vec::new(),
        auth: ServeAuth::None,
        bearer_token: None,
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
        studio: None,
        runtime_info: None,
    };
    assert!(
        start_server(none_cfg, Arc::clone(&opener) as _, registry.clone())
            .await
            .is_err()
    );

    let default_secret_cfg = ServeConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
        exposure: ExposureMode::RemoteServer,
        public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
        cors_allowed_origins: Vec::new(),
        auth: ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(DEFAULT_SERVE_SECRET).unwrap()),
        ),
        bearer_token: None,
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
        studio: None,
        runtime_info: None,
    };
    let err = start_server(
        default_secret_cfg,
        Arc::clone(&opener) as _,
        registry.clone(),
    )
    .await
    .err()
    .unwrap();
    assert!(err.to_string().contains("default secret"));

    let http_origin_cfg = ServeConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        exposure: ExposureMode::LocalTunnel,
        public_origins: vec![PublicOrigin::parse("http://hub.example.com").unwrap()],
        cors_allowed_origins: Vec::new(),
        auth: ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
        ),
        bearer_token: None,
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
        studio: None,
        runtime_info: None,
    };
    assert!(
        start_server(http_origin_cfg, Arc::clone(&opener) as _, registry.clone())
            .await
            .is_err()
    );

    let non_loopback_tunnel = ServeConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
        exposure: ExposureMode::LocalTunnel,
        public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
        cors_allowed_origins: Vec::new(),
        auth: ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
        ),
        bearer_token: None,
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
        studio: None,
        runtime_info: None,
    };
    assert!(
        start_server(non_loopback_tunnel, opener, registry)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn ac6_fail_closed_cors_and_bearer_token_auth() {
    let opener = Arc::new(TestOpener::new());
    let registry = SessionRegistry::new();
    let api_token_raw = "strong-bearer-token-ac6-value";
    let bearer_token = BearerToken::from_raw(api_token_raw).unwrap();
    assert_eq!(
        BearerToken::from_raw(DEFAULT_SERVE_SECRET).unwrap_err(),
        SecretError::DefaultSecretNotAllowed
    );

    let http_cors_cfg = ServeConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        exposure: ExposureMode::LocalTunnel,
        public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
        cors_allowed_origins: vec![PublicOrigin::parse("http://remote.example.com").unwrap()],
        auth: ServeAuth::None,
        bearer_token: Some(bearer_token.clone()),
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
        studio: None,
        runtime_info: None,
    };
    assert!(
        start_server(http_cors_cfg, Arc::clone(&opener) as _, registry.clone())
            .await
            .is_err()
    );

    let local_cors_cfg = ServeConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        exposure: ExposureMode::LocalOnly,
        public_origins: Vec::new(),
        cors_allowed_origins: vec![PublicOrigin::parse("https://remote.example.com").unwrap()],
        auth: ServeAuth::None,
        bearer_token: Some(bearer_token.clone()),
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
        studio: None,
        runtime_info: None,
    };
    assert!(
        start_server(local_cors_cfg, Arc::clone(&opener) as _, registry.clone())
            .await
            .is_err()
    );

    let server = start_server(
        ServeConfig {
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            cors_allowed_origins: vec![PublicOrigin::parse("https://remote.example.com").unwrap()],
            auth: ServeAuth::from_parts(
                Some("meerai".to_string()),
                Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
            ),
            bearer_token: Some(bearer_token.clone()),
            auth_mode: ServerAuthMode::Basic,
            cloudflare_access: None,
            cloudflare_certs_url_override: None,
            lock_dir: None,
            hub: None,
            studio: None,
            runtime_info: None,
        },
        Arc::clone(&opener) as _,
        registry.clone(),
    )
    .await
    .unwrap();

    let preflight = send_raw(
        server.addr,
        "OPTIONS",
        "/api/sessions",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://remote.example.com"),
            ("Access-Control-Request-Method", "POST"),
        ],
        b"",
    )
    .await;
    assert_eq!(preflight.status, 204);
    assert_eq!(
        preflight.first_header("access-control-allow-origin"),
        Some("https://remote.example.com")
    );
    assert_eq!(preflight.first_header("vary"), Some("Origin"));
    let allow_headers = preflight
        .first_header("access-control-allow-headers")
        .unwrap_or("");
    assert!(allow_headers.contains("Authorization"));
    assert!(allow_headers.contains("Content-Type"));

    let bearer_header = format!("Bearer {api_token_raw}");
    let created = send_raw(
        server.addr,
        "POST",
        "/api/sessions",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://remote.example.com"),
            ("Authorization", &bearer_header),
            ("Content-Type", "application/json"),
        ],
        b"{}",
    )
    .await;
    assert!(
        created.status == 200 || created.status == 201,
        "unexpected status {}: {}",
        created.status,
        created.body_str()
    );
    assert_eq!(
        created.first_header("access-control-allow-origin"),
        Some("https://remote.example.com")
    );

    let evil_preflight = send_raw(
        server.addr,
        "OPTIONS",
        "/api/sessions",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://evil.example.com"),
        ],
        b"",
    )
    .await;
    assert_eq!(evil_preflight.status, 403);
    assert_eq!(
        evil_preflight.first_header("access-control-allow-origin"),
        None
    );

    let evil_post = send_raw(
        server.addr,
        "POST",
        "/api/sessions",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://evil.example.com"),
            ("Authorization", &bearer_header),
            ("Content-Type", "application/json"),
        ],
        b"{}",
    )
    .await;
    assert_eq!(evil_post.status, 403);
    assert_eq!(evil_post.first_header("access-control-allow-origin"), None);

    let evil_health = send_raw(
        server.addr,
        "GET",
        "/api/health",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://evil.example.com"),
        ],
        b"",
    )
    .await;
    assert_eq!(evil_health.status, 403);
    assert_eq!(
        evil_health.first_header("access-control-allow-origin"),
        None
    );

    let bad_host = send_raw(
        server.addr,
        "GET",
        "/api/commands",
        &[
            ("Host", "evil.example.com"),
            ("Origin", "https://remote.example.com"),
            ("Authorization", &bearer_header),
        ],
        b"",
    )
    .await;
    assert_eq!(bad_host.status, 403);

    for _ in 0..3 {
        let bad_bearer = send_raw(
            server.addr,
            "GET",
            "/api/commands",
            &[
                ("Host", "hub.example.com"),
                ("Origin", "https://remote.example.com"),
                ("Authorization", "Bearer wrong-token-value"),
            ],
            b"",
        )
        .await;
        assert_eq!(bad_bearer.status, 401);
        assert_eq!(
            bad_bearer.first_header("access-control-allow-origin"),
            Some("https://remote.example.com")
        );
    }

    let basic = basic_auth("meerai", STRONG_SECRET);
    let t0 = std::time::Instant::now();
    let basic_ok = send_raw(
        server.addr,
        "GET",
        "/api/commands",
        &[("Host", "hub.example.com"), ("Authorization", &basic)],
        b"",
    )
    .await;
    assert_eq!(basic_ok.status, 200);
    assert!(
        t0.elapsed() < std::time::Duration::from_millis(200),
        "bearer failures must not stall basic auth"
    );

    let status_resp = send_raw(
        server.addr,
        "GET",
        "/api/auth/status",
        &[
            ("Host", "hub.example.com"),
            ("Authorization", &bearer_header),
        ],
        b"",
    )
    .await;
    assert_eq!(status_resp.status, 200);
    let status_json: Value = serde_json::from_str(status_resp.body_str()).unwrap();
    assert_eq!(status_json["authenticated"], true);
    server.shutdown().await.unwrap();

    let no_cors_server = start_server(
        ServeConfig {
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            cors_allowed_origins: Vec::new(),
            auth: ServeAuth::None,
            bearer_token: Some(bearer_token),
            auth_mode: ServerAuthMode::Basic,
            cloudflare_access: None,
            cloudflare_certs_url_override: None,
            lock_dir: None,
            hub: None,
            studio: None,
            runtime_info: None,
        },
        opener,
        registry,
    )
    .await
    .unwrap();

    let opts = send_raw(
        no_cors_server.addr,
        "OPTIONS",
        "/api/commands",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://remote.example.com"),
        ],
        b"",
    )
    .await;
    assert_eq!(opts.status, 405);
    assert_eq!(opts.first_header("access-control-allow-origin"), None);

    let get_cmds = send_raw(
        no_cors_server.addr,
        "GET",
        "/api/commands",
        &[
            ("Host", "hub.example.com"),
            ("Authorization", &bearer_header),
        ],
        b"",
    )
    .await;
    assert_eq!(get_cmds.status, 200);
    assert_eq!(get_cmds.first_header("access-control-allow-origin"), None);
    no_cors_server.shutdown().await.unwrap();
}
