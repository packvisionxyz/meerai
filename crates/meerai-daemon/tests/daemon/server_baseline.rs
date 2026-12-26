#![allow(dead_code)]

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use meerai_agents::{AgentCommand, AgentEvent, TurnId};
use meerai_daemon::{ServeAuth, ServeConfig, ServeSecret, start_server};
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_policy::ApprovalMode;
use meerai_protocol::ViewEvent;
use meerai_session::{LoggedEvent, SessionId, SessionSummary};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

const TEST_SECRET: &str = "test-secret-at-least-16-chars";

struct FakeWorkerHandle {
    session_id: SessionId,
    cmd_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AgentCommand>>>,
    event_tx: mpsc::UnboundedSender<AgentEvent>,
}

struct FakeOpener {
    next_id: Mutex<u64>,
    created_workers: Mutex<Vec<FakeWorkerHandle>>,
    root: Option<std::path::PathBuf>,
}

impl FakeOpener {
    fn new() -> Self {
        Self {
            next_id: Mutex::new(1),
            created_workers: Mutex::new(Vec::new()),
            root: None,
        }
    }

    fn with_root(mut self, root: std::path::PathBuf) -> Self {
        self.root = Some(root);
        self
    }

    fn take_last_worker(&self) -> Option<FakeWorkerHandle> {
        self.created_workers.lock().unwrap().pop()
    }
}

#[async_trait]
impl SessionOpener for FakeOpener {
    fn workspace_root(&self) -> Option<std::path::PathBuf> {
        self.root.clone()
    }

    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("open_session not implemented for {id}")
    }

    async fn create_session_at(&self, cwd: &std::path::Path) -> anyhow::Result<OpenedSession> {
        assert!(cwd.is_dir(), "{cwd:?} must be a directory");
        self.create_session().await
    }

    async fn create_session(&self) -> anyhow::Result<OpenedSession> {
        let mut guard = self.next_id.lock().unwrap();
        let seq = *guard;
        *guard += 1;
        let session_id = SessionId::from_raw(format!("ses-created-{seq}"));
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        self.created_workers.lock().unwrap().push(FakeWorkerHandle {
            session_id: session_id.clone(),
            cmd_rx: Arc::new(tokio::sync::Mutex::new(cmd_rx)),
            event_tx,
        });
        Ok(OpenedSession {
            session_id,
            title: None,
            backend: Backend::Native,
            provider: "gemini".to_string(),
            model: "gemini-3.8-flash".to_string(),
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

    async fn fork_session(&self, id: &SessionId, _turn: &TurnId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("fork_session not implemented for {id}")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }
}

struct TestWorker {
    session_id: SessionId,
    cmd_rx: mpsc::UnboundedReceiver<AgentCommand>,
    event_tx: mpsc::UnboundedSender<AgentEvent>,
}

fn register_fake_session(
    registry: &SessionRegistry,
    id: &str,
    events: Vec<LoggedEvent>,
) -> TestWorker {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    let session_id = SessionId::from_raw(id);
    registry.register_opened(OpenedSession {
        session_id: session_id.clone(),
        title: None,
        backend: Backend::Native,
        provider: "gemini".to_string(),
        model: "gemini-3.8-flash".to_string(),
        approval_mode: ApprovalMode::Ask,
        transient: false,
        effort: None,
        temperature: None,
        cwd: PathBuf::from("."),
        events,
        cmd_tx,
        event_rx,
    });
    TestWorker {
        session_id,
        cmd_rx,
        event_tx,
    }
}

fn basic_auth_header(user: &str, secret: &str) -> String {
    let encoded = STANDARD.encode(format!("{user}:{secret}"));
    format!("Basic {encoded}")
}

struct RawResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn send_raw_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> RawResponse {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut raw = format!("{method} {path} HTTP/1.1\r\n");
    let mut has_connection = false;
    let mut has_content_length = false;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("connection") {
            has_connection = true;
        }
        if k.eq_ignore_ascii_case("content-length") {
            has_content_length = true;
        }
        raw.push_str(&format!("{k}: {v}\r\n"));
    }
    if !has_content_length && !body.is_empty() {
        raw.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if !has_connection {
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
            Err(err) => panic!("failed reading HTTP response: {err}"),
        }
    }
    parse_raw_response(&buf)
}

fn parse_raw_response(raw: &[u8]) -> RawResponse {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("valid HTTP response head");
    let head = std::str::from_utf8(&raw[..split]).unwrap();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap();
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let body_raw = &raw[split + 4..];
    let body = if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
    {
        decode_chunked(body_raw)
    } else {
        body_raw.to_vec()
    };
    RawResponse {
        status,
        headers,
        body,
    }
}

fn decode_chunked(mut input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(pos) = input.windows(2).position(|w| w == b"\r\n") {
        let len_str = std::str::from_utf8(&input[..pos]).unwrap().trim();
        let len = usize::from_str_radix(len_str, 16).unwrap();
        input = &input[pos + 2..];
        if len == 0 {
            break;
        }
        out.extend_from_slice(&input[..len]);
        input = &input[len + 2..];
    }
    out
}

struct SseClient {
    reader: BufReader<TcpStream>,
    chunked: bool,
    remaining_chunk: usize,
    pending: String,
}

#[derive(Debug, Clone)]
struct SseMessage {
    id: Option<u64>,
    event: ViewEvent,
}

impl SseClient {
    async fn connect(addr: SocketAddr, auth: &str, last_event_id: Option<u64>) -> Self {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let host = format!("127.0.0.1:{}", addr.port());
        let mut req = format!(
            "GET /api/events HTTP/1.1\r\nHost: {host}\r\nAuthorization: {auth}\r\nAccept: text/event-stream\r\n"
        );
        if let Some(id) = last_event_id {
            req.push_str(&format!("Last-Event-ID: {id}\r\n"));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).await.unwrap();
        stream.flush().await.unwrap();

        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).await.unwrap();
        assert!(
            status_line.starts_with("HTTP/1.1 200"),
            "unexpected SSE status: {status_line}"
        );

        let mut chunked = false;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            if line == "\r\n" || line.is_empty() {
                break;
            }
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.trim().eq_ignore_ascii_case("chunked")
            {
                chunked = true;
            }
        }

        Self {
            reader,
            chunked,
            remaining_chunk: 0,
            pending: String::new(),
        }
    }

    async fn next_event(&mut self) -> Option<SseMessage> {
        loop {
            while let Some(pos) = self.pending.find("\n\n") {
                let block = self.pending[..pos].to_string();
                self.pending.drain(..pos + 2);
                if let Some(msg) = parse_sse_block(&block) {
                    return Some(msg);
                }
            }

            let bytes = if self.chunked {
                self.read_next_chunk().await?
            } else {
                let mut buf = vec![0u8; 4096];
                let n = self.reader.read(&mut buf).await.ok()?;
                if n == 0 {
                    return None;
                }
                buf.truncate(n);
                buf
            };
            self.pending
                .push_str(std::str::from_utf8(&bytes).expect("SSE UTF-8"));
        }
    }

    async fn read_next_chunk(&mut self) -> Option<Vec<u8>> {
        if self.remaining_chunk == 0 {
            let mut size_line = String::new();
            let n = self.reader.read_line(&mut size_line).await.ok()?;
            if n == 0 {
                return None;
            }
            let len = usize::from_str_radix(size_line.trim(), 16).ok()?;
            if len == 0 {
                return None;
            }
            self.remaining_chunk = len;
        }

        let mut buf = vec![0u8; self.remaining_chunk];
        self.reader.read_exact(&mut buf).await.ok()?;
        let mut crlf = [0u8; 2];
        self.reader.read_exact(&mut crlf).await.ok()?;
        self.remaining_chunk = 0;
        Some(buf)
    }
}

fn parse_sse_block(block: &str) -> Option<SseMessage> {
    let mut id: Option<u64> = None;
    let mut data_lines = Vec::new();
    for line in block.lines() {
        if line.starts_with(':') || line.is_empty() {
            continue;
        }
        if let Some(val) = line.strip_prefix("id:") {
            id = val.trim().parse::<u64>().ok();
        } else if let Some(val) = line.strip_prefix("data:") {
            data_lines.push(val.trim_start());
        }
    }
    if data_lines.is_empty() {
        return None;
    }
    let data = data_lines.join("\n");
    let event: ViewEvent = serde_json::from_str(&data).expect("valid ViewEvent JSON");
    Some(SseMessage { id, event })
}

async fn spawn_test_server(
    registry: Arc<SessionRegistry>,
    opener: Arc<FakeOpener>,
) -> meerai_daemon::RunningServer {
    let config = ServeConfig::local_loopback(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(TEST_SECRET).unwrap()),
        ),
    );
    start_server(config, opener, registry).await.unwrap()
}

#[test]
fn serve_secret_validation_and_debug_redaction() {
    assert!(ServeSecret::validate("short").is_err());
    assert!(ServeSecret::validate("7-chars").is_err());

    let raw = "8-chars!";
    let secret = ServeSecret::validate(raw).unwrap();
    let dbg = format!("{secret:?}");
    assert_eq!(dbg, "ServeSecret([REDACTED])");
    assert!(!dbg.contains(raw));

    let generated = ServeSecret::generate().unwrap();
    assert!(generated.expose().chars().count() >= 16);
    assert!(!format!("{generated:?}").contains(generated.expose()));
}

#[tokio::test]
async fn refuses_non_loopback_bind_addr() {
    let registry = SessionRegistry::new();
    let opener = Arc::new(FakeOpener::new());
    let config = ServeConfig::local_loopback(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
        ServeAuth::None,
    );
    let err = start_server(config, opener, registry).await.err().unwrap();
    assert!(err.to_string().contains("non-loopback"));
}

#[tokio::test]
async fn headless_api_serves_health_and_commands_and_returns_404_for_root() {
    let registry = SessionRegistry::new();
    let opener = Arc::new(FakeOpener::new());
    let server = spawn_test_server(registry, opener).await;
    let host = format!("127.0.0.1:{}", server.addr.port());
    let auth = format!("Basic {}", STANDARD.encode(format!("meerai:{TEST_SECRET}")));

    let health = send_raw_request(server.addr, "GET", "/api/health", &[("Host", &host)], b"").await;
    assert_eq!(health.status, 200);
    let health_json: serde_json::Value = serde_json::from_slice(&health.body).unwrap();
    assert_eq!(health_json["status"], "ok");

    let commands = send_raw_request(
        server.addr,
        "GET",
        "/api/commands",
        &[("Host", &host), ("Authorization", &auth)],
        b"",
    )
    .await;
    assert_eq!(commands.status, 200);
    let parsed: meerai_protocol::CommandsResponse = serde_json::from_slice(&commands.body).unwrap();
    for expected in ["/model", "/compact", "/context"] {
        assert!(
            parsed.commands.iter().any(|cmd| cmd.name == expected),
            "missing command {expected}"
        );
    }

    let root = send_raw_request(
        server.addr,
        "GET",
        "/",
        &[("Host", &host), ("Authorization", &auth)],
        b"",
    )
    .await;
    assert_eq!(root.status, 404);
    assert!(!String::from_utf8_lossy(&root.body).contains("<html"));

    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn activate_session_drains_split_chunked_body_without_reset() {
    let registry = SessionRegistry::new();
    let _worker = register_fake_session(&registry, "ses-drain-1", Vec::new());
    let opener = Arc::new(FakeOpener::new());
    let server = spawn_test_server(registry, opener).await;
    let host = format!("127.0.0.1:{}", server.addr.port());
    let origin = format!("http://{host}");
    let auth = basic_auth_header("meerai", TEST_SECRET);

    let mut stream = TcpStream::connect(server.addr).await.unwrap();
    let head = format!(
        "POST /api/sessions/ses-drain-1/activate HTTP/1.1\r\n\
         Host: {host}\r\n\
         Origin: {origin}\r\n\
         Authorization: {auth}\r\n\
         Content-Type: application/json\r\n\
         Transfer-Encoding: chunked\r\n\
         Connection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.flush().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    stream.write_all(b"2\r\n{}\r\n0\r\n\r\n").await.unwrap();
    stream.flush().await.unwrap();

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw);
    assert!(
        text.starts_with("HTTP/1.1 200 OK\r\n"),
        "unexpected response: {text}"
    );
    assert!(text.contains("ses-drain-1"), "missing session id: {text}");

    server.shutdown().await.unwrap();
}
