use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::{KeyPair, KeySize};
use aws_lc_rs::signature::{KeyPair as _, RSA_PKCS1_SHA256};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use meerai_agents::{AgentCommand, TurnId};
use meerai_common::secrets::MemorySecretStore;
use meerai_common::server_config::{
    CloudflareAccessConfig, ExposureMode, PublicOrigin, ServerAuthMode,
};
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    CreateTriggerRequest, HubEngine, HubEngineConfig, HubRuntimeConfig, RegisterWorkspaceRequest,
    RunStartedResponse,
};
use meerai_policy::ApprovalMode;
use meerai_session::{SessionId, SessionSummary};
use meerai_store::{HubTriggerKind, HubWebhookAuthMode, Store};
use meerai_web::{
    CF_ACCESS_JWT_HEADER, DEFAULT_SERVE_SECRET, HubMountConfig, SESSION_COOKIE_NAME, ServeAuth,
    ServeConfig, ServeSecret, start_server,
};
use meerai_web_protocol::{
    ApiError, ApiErrorCode, AuthStatusResponse, CreateSessionResponse, DaemonStatusResponse,
    HealthResponse, SnapshotResponse,
};
use serde_json::{Value, json};
use tempfile::TempDir;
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
        "kid": kid,
    });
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
        "e": e,
    })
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
async fn ac1_local_only_health_daemon_status_and_host_guard() {
    let server = start_server(
        ServeConfig::local_loopback(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            ServeAuth::from_parts(
                Some("meerai".to_string()),
                Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
            ),
        ),
        Arc::new(TestOpener::new()),
        SessionRegistry::new(),
    )
    .await
    .unwrap();

    let local_host = format!("127.0.0.1:{}", server.addr.port());
    let health = send_raw(
        server.addr,
        "GET",
        "/api/health",
        &[("Host", &local_host)],
        b"",
    )
    .await;
    assert_eq!(health.status, 200);
    let health_json: HealthResponse = serde_json::from_slice(&health.body).unwrap();
    assert_eq!(health_json.status, "ok");
    assert_eq!(health_json.exposure, "local_only");
    assert_eq!(health_json.port, server.addr.port());

    let unauthed_status = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[("Host", &local_host)],
        b"",
    )
    .await;
    assert_eq!(unauthed_status.status, 401);

    let auth = basic_auth("meerai", STRONG_SECRET);
    let authed_status = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[("Host", &local_host), ("Authorization", &auth)],
        b"",
    )
    .await;
    assert_eq!(authed_status.status, 200);
    let daemon: DaemonStatusResponse = serde_json::from_slice(&authed_status.body).unwrap();
    assert_eq!(daemon.exposure, "local_only");
    assert_eq!(daemon.port, server.addr.port());
    assert!(!daemon.cloudflare_access_enabled);

    let evil = send_raw(
        server.addr,
        "GET",
        "/api/health",
        &[("Host", "evil.example.com")],
        b"",
    )
    .await;
    assert_eq!(evil.status, 403);

    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn ac2_non_local_exposure_fails_closed_before_binding() {
    let opener = Arc::new(TestOpener::new());
    let registry = SessionRegistry::new();

    let none_cfg = ServeConfig {
        bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        exposure: ExposureMode::LocalTunnel,
        public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
        auth: ServeAuth::None,
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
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
        auth: ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(DEFAULT_SERVE_SECRET).unwrap()),
        ),
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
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
        auth: ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
        ),
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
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
        auth: ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
        ),
        auth_mode: ServerAuthMode::Basic,
        cloudflare_access: None,
        cloudflare_certs_url_override: None,
        lock_dir: None,
        hub: None,
        runtime_info: None,
    };
    assert!(
        start_server(non_loopback_tunnel, opener, registry)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn ac3_local_tunnel_public_origin_host_csrf_and_session_cookie_flow() {
    let server = start_server(
        ServeConfig {
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            auth: ServeAuth::from_parts(
                Some("operator".to_string()),
                Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
            ),
            auth_mode: ServerAuthMode::SessionCookie,
            cloudflare_access: None,
            cloudflare_certs_url_override: None,
            lock_dir: None,
            hub: None,
            runtime_info: None,
        },
        Arc::new(TestOpener::new()),
        SessionRegistry::new(),
    )
    .await
    .unwrap();

    let login = send_raw(
        server.addr,
        "POST",
        "/api/auth/login",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://hub.example.com"),
            ("Content-Type", "application/json"),
        ],
        format!(r#"{{"username":"operator","password":"{STRONG_SECRET}"}}"#).as_bytes(),
    )
    .await;
    assert_eq!(login.status, 200, "login failed: {}", login.body_str());
    let auth_status: AuthStatusResponse = serde_json::from_slice(&login.body).unwrap();
    assert!(auth_status.authenticated);
    assert_eq!(auth_status.exposure, "local_tunnel");

    let set_cookie = login
        .all_headers("set-cookie")
        .iter()
        .find(|c| c.starts_with(&format!("{SESSION_COOKIE_NAME}=")))
        .expect("session cookie header")
        .clone();
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Secure"));
    let cookie_pair = set_cookie.split(';').next().unwrap().to_string();

    let created = send_raw(
        server.addr,
        "POST",
        "/api/sessions",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://hub.example.com"),
            ("Content-Type", "application/json"),
            ("Cookie", &cookie_pair),
        ],
        b"{}",
    )
    .await;
    assert_eq!(created.status, 201, "create failed: {}", created.body_str());
    let created_dto: CreateSessionResponse = serde_json::from_slice(&created.body).unwrap();
    assert!(created_dto.session.id.starts_with("ses-remote-"));

    let bad_host = send_raw(
        server.addr,
        "POST",
        "/api/sessions",
        &[
            ("Host", "evil.example.com"),
            ("Origin", "https://evil.example.com"),
            ("Content-Type", "application/json"),
            ("Cookie", &cookie_pair),
        ],
        b"{}",
    )
    .await;
    assert_eq!(bad_host.status, 403);
    let err: ApiError = serde_json::from_slice(&bad_host.body).unwrap();
    assert_eq!(err.code, ApiErrorCode::Forbidden);

    let downgrade_origin = send_raw(
        server.addr,
        "POST",
        "/api/sessions",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "http://hub.example.com"),
            ("Content-Type", "application/json"),
            ("Cookie", &cookie_pair),
        ],
        b"{}",
    )
    .await;
    assert_eq!(downgrade_origin.status, 403);

    let logout = send_raw(
        server.addr,
        "POST",
        "/api/auth/logout",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://hub.example.com"),
            ("Content-Type", "application/json"),
            ("Cookie", &cookie_pair),
        ],
        b"{}",
    )
    .await;
    assert_eq!(logout.status, 200);

    let after_logout = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[("Host", "hub.example.com"), ("Cookie", &cookie_pair)],
        b"",
    )
    .await;
    assert_eq!(after_logout.status, 401);

    let token = server.issue_bootstrap_token().unwrap();
    let local_host = format!("127.0.0.1:{}", server.addr.port());
    let boot = send_raw(
        server.addr,
        "GET",
        &format!("/api/auth/bootstrap?token={token}&next=/hub"),
        &[("Host", &local_host)],
        b"",
    )
    .await;
    assert_eq!(boot.status, 303);
    assert_eq!(boot.first_header("location"), Some("/hub"));
    let boot_cookie = boot
        .first_header("set-cookie")
        .expect("bootstrap cookie")
        .split(';')
        .next()
        .unwrap()
        .to_string();
    assert!(!boot.first_header("set-cookie").unwrap().contains("Secure"));

    let boot_authed = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[("Host", &local_host), ("Cookie", &boot_cookie)],
        b"",
    )
    .await;
    assert_eq!(boot_authed.status, 200);

    let replay = send_raw(
        server.addr,
        "GET",
        &format!("/api/auth/bootstrap?token={token}&next=/hub"),
        &[("Host", &local_host)],
        b"",
    )
    .await;
    assert_eq!(replay.status, 401);

    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn ac4_ac5_cloudflare_access_jwt_isolation_and_webhook_ingest() {
    let keypair = KeyPair::generate(KeySize::Rsa2048).unwrap();
    let certs_url = spawn_jwks_server(&keypair, "cf-kid-1").await;

    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-cf");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("hub.db")).unwrap();
    let hub_opener: Arc<dyn SessionOpener> = Arc::new(TestOpener::with_store(store.clone()));
    let hub_registry = SessionRegistry::new();
    let engine = HubEngine::new(
        HubEngineConfig {
            config_dir: None,
            data_dir: Some(dir.path().to_path_buf()),
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                ..Default::default()
            },
        },
        store,
        Arc::clone(&hub_opener),
        Arc::clone(&hub_registry),
        Arc::new(MemorySecretStore::new()),
    )
    .unwrap();

    let overview = engine
        .runner()
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.display().to_string(),
            orchestrator_name: Some("orch-cf".into()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();
    let orch = overview.orchestrator.unwrap();
    let trigger = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id,
            kind: HubTriggerKind::Webhook,
            spec: "webhook".into(),
            timezone: None,
            prompt: "Inbound:".into(),
            enabled: true,
            auth_mode: Some(HubWebhookAuthMode::Bearer),
        })
        .unwrap();
    let webhook_token = trigger.webhook_token.unwrap();
    let hook_path = format!("/api/hub/hooks/{}", trigger.trigger.id);

    let server = start_server(
        ServeConfig {
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            auth: ServeAuth::None,
            auth_mode: ServerAuthMode::CloudflareAccess,
            cloudflare_access: Some(CloudflareAccessConfig {
                team_domain: "myteam.cloudflareaccess.com".to_string(),
                audience: "cf-aud-tag".to_string(),
                allowed_emails: vec!["alice@example.com".to_string()],
            }),
            cloudflare_certs_url_override: Some(certs_url),
            lock_dir: None,
            hub: Some(HubMountConfig {
                engine: engine.clone(),
                opener: hub_opener,
                registry: Arc::clone(&hub_registry),
                instructions: Arc::new(
                    meerai_web::server::hub_instructions::StaticInstructionWriter,
                ),
            }),
            runtime_info: None,
        },
        Arc::new(TestOpener::new()),
        SessionRegistry::new(),
    )
    .await
    .unwrap();

    let no_jwt = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[("Host", "hub.example.com")],
        b"",
    )
    .await;
    assert_eq!(no_jwt.status, 401);

    let valid_jwt = sign_rs256_jwt(
        &keypair,
        "cf-kid-1",
        &json!({
            "iss": "https://myteam.cloudflareaccess.com",
            "aud": ["cf-aud-tag"],
            "sub": "user-1",
            "email": "alice@example.com",
            "exp": future_exp(300),
        }),
    );

    let snap = send_raw(
        server.addr,
        "GET",
        "/api/snapshot",
        &[
            ("Host", "hub.example.com"),
            (CF_ACCESS_JWT_HEADER, &valid_jwt),
        ],
        b"",
    )
    .await;
    assert_eq!(snap.status, 200);
    let snap_dto: SnapshotResponse = serde_json::from_slice(&snap.body).unwrap();
    assert!(snap_dto.host_info.is_some());

    let status = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[
            ("Host", "hub.example.com"),
            (CF_ACCESS_JWT_HEADER, &valid_jwt),
        ],
        b"",
    )
    .await;
    assert_eq!(status.status, 200);
    let daemon: DaemonStatusResponse = serde_json::from_slice(&status.body).unwrap();
    assert!(daemon.cloudflare_access_enabled);
    assert_eq!(daemon.auth_mode, "cloudflare_access");

    let wrong_aud_jwt = sign_rs256_jwt(
        &keypair,
        "cf-kid-1",
        &json!({
            "iss": "https://myteam.cloudflareaccess.com",
            "aud": ["wrong-aud"],
            "email": "alice@example.com",
            "exp": future_exp(300),
        }),
    );
    let wrong_aud = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[
            ("Host", "hub.example.com"),
            (CF_ACCESS_JWT_HEADER, &wrong_aud_jwt),
        ],
        b"",
    )
    .await;
    assert_eq!(wrong_aud.status, 401);

    let disallowed_email_jwt = sign_rs256_jwt(
        &keypair,
        "cf-kid-1",
        &json!({
            "iss": "https://myteam.cloudflareaccess.com",
            "aud": ["cf-aud-tag"],
            "email": "bob@example.com",
            "exp": future_exp(300),
        }),
    );
    let disallowed = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[
            ("Host", "hub.example.com"),
            (CF_ACCESS_JWT_HEADER, &disallowed_email_jwt),
        ],
        b"",
    )
    .await;
    assert_eq!(disallowed.status, 403);

    // AC-5: webhook ingest authenticates via trigger secret without Cloudflare JWT.
    let bad_hook = send_raw(
        server.addr,
        "POST",
        &hook_path,
        &[
            ("Host", "hub.example.com"),
            ("Content-Type", "application/json"),
        ],
        br#"{"prompt":"nope"}"#,
    )
    .await;
    assert_eq!(bad_hook.status, 401);

    let bearer = format!("Bearer {webhook_token}");
    let good_hook = send_raw(
        server.addr,
        "POST",
        &hook_path,
        &[
            ("Host", "hub.example.com"),
            ("Authorization", &bearer),
            ("Content-Type", "application/json"),
        ],
        br#"{"prompt":"from webhook"}"#,
    )
    .await;
    assert_eq!(
        good_hook.status,
        202,
        "hook failed: {}",
        good_hook.body_str()
    );
    let started: RunStartedResponse = serde_json::from_slice(&good_hook.body).unwrap();
    assert!(started.run.prompt.contains("from webhook"));

    hub_registry.shutdown_all().await;
    engine.shutdown();
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn r6_basic_auth_failures_do_not_penalize_cloudflare_jwt_requests() {
    let keypair = KeyPair::generate(KeySize::Rsa2048).unwrap();
    let certs_url = spawn_jwks_server(&keypair, "cf-kid-2").await;

    let server = start_server(
        ServeConfig {
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            auth: ServeAuth::from_parts(
                Some("meerai".to_string()),
                Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
            ),
            auth_mode: ServerAuthMode::CloudflareAccessOrSecret,
            cloudflare_access: Some(CloudflareAccessConfig {
                team_domain: "myteam.cloudflareaccess.com".to_string(),
                audience: "cf-aud-tag".to_string(),
                allowed_emails: Vec::new(),
            }),
            cloudflare_certs_url_override: Some(certs_url),
            lock_dir: None,
            hub: None,
            runtime_info: None,
        },
        Arc::new(TestOpener::new()),
        SessionRegistry::new(),
    )
    .await
    .unwrap();

    let bad_basic = basic_auth("meerai", "wrong-password-123");
    for _ in 0..4 {
        let resp = send_raw(
            server.addr,
            "GET",
            "/api/daemon/status",
            &[("Host", "hub.example.com"), ("Authorization", &bad_basic)],
            b"",
        )
        .await;
        assert_eq!(resp.status, 401);
    }

    let valid_jwt = sign_rs256_jwt(
        &keypair,
        "cf-kid-2",
        &json!({
            "iss": "https://myteam.cloudflareaccess.com",
            "aud": ["cf-aud-tag"],
            "email": "ops@example.com",
            "exp": future_exp(300),
        }),
    );

    let start = std::time::Instant::now();
    let jwt_resp = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[
            ("Host", "hub.example.com"),
            (CF_ACCESS_JWT_HEADER, &valid_jwt),
        ],
        b"",
    )
    .await;
    assert_eq!(jwt_resp.status, 200);
    assert!(
        start.elapsed() < std::time::Duration::from_millis(250),
        "valid Cloudflare JWT should not wait on Basic auth backoff"
    );

    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn post_auth_bootstrap_issues_loopback_token_and_rejects_public_origin() {
    let server = start_server(
        ServeConfig {
            bind_addr: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            auth: ServeAuth::from_parts(
                Some("meerai".to_string()),
                Some(ServeSecret::validate(STRONG_SECRET).unwrap()),
            ),
            auth_mode: ServerAuthMode::Basic,
            cloudflare_access: None,
            cloudflare_certs_url_override: None,
            lock_dir: None,
            hub: None,
            runtime_info: Some(meerai_web::DaemonRuntimeInfo {
                config_dir: Some("/tmp/cfg".to_string()),
                agent_data_dir: Some("/tmp/data".to_string()),
                hub_data_dir: Some("/tmp/data/hub".to_string()),
                agent_vault_mode: Some("keychain".to_string()),
                hub_vault_mode: Some("uninitialized".to_string()),
            }),
        },
        Arc::new(TestOpener::new()),
        SessionRegistry::new(),
    )
    .await
    .unwrap();

    let local_host = format!("127.0.0.1:{}", server.addr.port());
    let local_origin = format!("http://{local_host}");
    let auth_header = basic_auth("meerai", STRONG_SECRET);

    let rejected = send_raw(
        server.addr,
        "POST",
        "/api/auth/bootstrap",
        &[
            ("Host", "hub.example.com"),
            ("Origin", "https://hub.example.com"),
            ("Content-Type", "application/json"),
            ("Authorization", &auth_header),
        ],
        b"{}",
    )
    .await;
    assert_eq!(rejected.status, 403);

    let issued = send_raw(
        server.addr,
        "POST",
        "/api/auth/bootstrap",
        &[
            ("Host", &local_host),
            ("Origin", &local_origin),
            ("Content-Type", "application/json"),
            ("Authorization", &auth_header),
        ],
        b"{}",
    )
    .await;
    assert_eq!(
        issued.status,
        200,
        "bootstrap issue failed: {}",
        issued.body_str()
    );
    let payload: Value = serde_json::from_slice(&issued.body).unwrap();
    let token = payload["token"].as_str().unwrap();
    assert!(!token.is_empty());

    let exchange = send_raw(
        server.addr,
        "GET",
        &format!("/api/auth/bootstrap?token={token}&next=%2F%23%2Fhub%2Fops"),
        &[("Host", &local_host)],
        b"",
    )
    .await;
    assert_eq!(exchange.status, 303);
    assert_eq!(exchange.first_header("location"), Some("/#/hub/ops"));
    let cookie_header = exchange.first_header("set-cookie").unwrap();
    let cookie_kv = cookie_header.split(';').next().unwrap();
    assert!(cookie_kv.starts_with(SESSION_COOKIE_NAME));

    let authed_status = send_raw(
        server.addr,
        "GET",
        "/api/daemon/status",
        &[("Host", &local_host), ("Cookie", cookie_kv)],
        b"",
    )
    .await;
    assert_eq!(authed_status.status, 200);
    let status_dto: DaemonStatusResponse = serde_json::from_slice(&authed_status.body).unwrap();
    assert_eq!(status_dto.config_dir.as_deref(), Some("/tmp/cfg"));
    assert_eq!(status_dto.agent_vault_mode.as_deref(), Some("keychain"));

    server.shutdown().await.unwrap();
}
