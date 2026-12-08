use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use meerai_agents::AgentCommand;
use meerai_common::secrets::MemorySecretStore;
use meerai_host::{
    Backend, HostAuthKind, HostProviderItem, HostProvidersSnapshot, OpenedSession, SessionOpener,
    SessionRegistry,
};
use meerai_hub::{
    CreateAgentRequest, CreateTriggerRequest, HubEngine, HubEngineConfig, HubRuntimeConfig,
    RegisterWorkspaceRequest, RunStartedResponse, is_webhook_ingest_path,
};
use meerai_policy::ApprovalMode;
use meerai_session::{SessionId, SessionSummary, TurnId};
use meerai_store::{
    HubAgentRole, HubNotifyMode, HubToolProfile, HubTriggerKind, HubWebhookAuthMode,
    HubWorkspaceIsolation, Store,
};
use meerai_web::{
    HUB_SESSION_HEADER, HubMountConfig, ServeAuth, ServeConfig, ServeSecret, start_server,
};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

const TEST_SECRET: &str = "test-secret-at-least-16-chars";

struct ProfileFakeOpener {
    provider_id: &'static str,
    api_key: Mutex<Option<String>>,
    store: Option<Store>,
    next_id: Mutex<u64>,
    _rxs: Mutex<Vec<mpsc::UnboundedReceiver<AgentCommand>>>,
}

impl ProfileFakeOpener {
    fn new(provider_id: &'static str) -> Self {
        Self {
            provider_id,
            api_key: Mutex::new(None),
            store: None,
            next_id: Mutex::new(1),
            _rxs: Mutex::new(Vec::new()),
        }
    }

    fn with_store(provider_id: &'static str, store: Store) -> Self {
        Self {
            provider_id,
            api_key: Mutex::new(None),
            store: Some(store),
            next_id: Mutex::new(1),
            _rxs: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl SessionOpener for ProfileFakeOpener {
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
            provider: self.provider_id.to_string(),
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
        anyhow::bail!("no session in this test")
    }

    async fn create_session_at(&self, cwd: &Path) -> anyhow::Result<OpenedSession> {
        let seq = {
            let mut seq_guard = self.next_id.lock().unwrap();
            let s = *seq_guard;
            *seq_guard += 1;
            s
        };
        let session_id = SessionId::from_raw(format!("ses-test-{seq}"));
        if let Some(ref store) = self.store {
            let cwd_str = cwd.to_string_lossy().to_string();
            store.immediate(|tx| {
                tx.execute(
                    "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?2, 1, 1)",
                    [session_id.as_str(), cwd_str.as_str()],
                )?;
                Ok(())
            })?;
        }
        self.open_session(&session_id).await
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
        cwd: &Path,
        _agent_id: &str,
        _max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        self.create_session_at(cwd).await
    }

    async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("no session in this test")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }

    async fn providers_snapshot(&self) -> anyhow::Result<HostProvidersSnapshot> {
        let configured = self.api_key.lock().unwrap().is_some();
        Ok(HostProvidersSnapshot {
            default_provider: Some(self.provider_id.to_string()),
            providers: vec![HostProviderItem {
                id: self.provider_id.to_string(),
                display_name: self.provider_id.to_string(),
                adapter: self.provider_id.to_string(),
                auth_kind: HostAuthKind::ApiKey,
                configured,
                status_badge: if configured {
                    "saved".to_string()
                } else {
                    "missing".to_string()
                },
                env_vars: Vec::new(),
                default_model: None,
                base_url: None,
                is_custom: false,
            }],
            models: Vec::new(),
            recent_models: std::collections::HashMap::new(),
        })
    }

    async fn set_api_key(&self, _provider_id: &str, api_key: &str) -> anyhow::Result<()> {
        *self.api_key.lock().unwrap() = Some(api_key.to_string());
        Ok(())
    }

    async fn reset_vault(&self) -> anyhow::Result<usize> {
        let had = self.api_key.lock().unwrap().take().is_some();
        Ok(usize::from(had))
    }

    async fn list_vault_provider_credentials(
        &self,
    ) -> anyhow::Result<Vec<(String, meerai_common::secrets::Credential)>> {
        let mut out = Vec::new();
        if let Some(key) = self.api_key.lock().unwrap().clone() {
            out.push((
                self.provider_id.to_string(),
                meerai_common::secrets::Credential::ApiKey(key),
            ));
        }
        Ok(out)
    }

    async fn import_provider_credentials(
        &self,
        entries: Vec<(String, meerai_common::secrets::Credential)>,
    ) -> anyhow::Result<(usize, usize)> {
        let mut guard = self.api_key.lock().unwrap();
        let mut copied = 0usize;
        let mut skipped = 0usize;
        for (_, cred) in entries {
            if guard.is_some() {
                skipped += 1;
            } else if let meerai_common::secrets::Credential::ApiKey(key) = cred {
                *guard = Some(key);
                copied += 1;
            }
        }
        Ok((copied, skipped))
    }
}

fn basic(secret: &str) -> String {
    STANDARD.encode(format!("meerai:{secret}"))
}

async fn send_req(
    addr: SocketAddr,
    method: &str,
    path: &str,
    auth: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let port = addr.port();
    let mut req =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(secret) = auth {
        req.push_str(&format!("Authorization: Basic {}\r\n", basic(secret)));
    }
    for (k, v) in extra_headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some(body) = body {
        if !extra_headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("Origin"))
        {
            req.push_str(&format!("Origin: http://127.0.0.1:{port}\r\n"));
        }
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
    } else {
        req.push_str("\r\n");
    }
    stream.write_all(req.as_bytes()).await.expect("write");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.expect("read");
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, resp_body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    (status, head.to_string(), resp_body.to_string())
}

async fn spawn_unified(
    dir: &TempDir,
    lock_dir: Option<&Path>,
    with_hub: bool,
) -> (meerai_web::RunningServer, Option<HubEngine>) {
    spawn_unified_with_runtime(
        dir,
        lock_dir,
        with_hub,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..Default::default()
        },
    )
    .await
}

async fn spawn_unified_with_runtime(
    dir: &TempDir,
    lock_dir: Option<&Path>,
    with_hub: bool,
    hub_runtime: HubRuntimeConfig,
) -> (meerai_web::RunningServer, Option<HubEngine>) {
    let (hub_mount, engine_out) = if with_hub {
        let store = Store::open(dir.path().join("hub.db")).expect("hub store");
        let hub_opener: Arc<dyn SessionOpener> =
            Arc::new(ProfileFakeOpener::with_store("anthropic", store.clone()));
        let hub_registry = SessionRegistry::new();
        let engine = HubEngine::new(
            HubEngineConfig {
                config_dir: None,
                data_dir: Some(dir.path().to_path_buf()),
                runtime: hub_runtime,
            },
            store,
            Arc::clone(&hub_opener),
            Arc::clone(&hub_registry),
            Arc::new(MemorySecretStore::new()),
        )
        .expect("engine");
        (
            Some(HubMountConfig {
                engine: engine.clone(),
                opener: hub_opener,
                registry: hub_registry,
                instructions: Arc::new(
                    meerai_web::server::hub_instructions::StaticInstructionWriter,
                ),
            }),
            Some(engine),
        )
    } else {
        (None, None)
    };

    let server = start_server(
        ServeConfig {
            lock_dir: lock_dir.map(Path::to_path_buf),
            hub: hub_mount,
            ..ServeConfig::local_loopback(
                SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
                ServeAuth::from_parts(
                    Some("meerai".to_string()),
                    Some(ServeSecret::validate(TEST_SECRET).expect("secret")),
                ),
            )
        },
        Arc::new(ProfileFakeOpener::new("openai")),
        SessionRegistry::new(),
    )
    .await
    .expect("server");

    (server, engine_out)
}

#[tokio::test]
async fn unified_serve_auth_protects_both_agent_and_hub_routes_without_double_auth() {
    let dir = TempDir::new().expect("tempdir");
    let (server, _engine) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;

    for path in ["/api/snapshot", "/api/hub/health", "/api/hub/status"] {
        let (status, headers, _) = send_req(addr, "GET", path, None, &[], None).await;
        assert_eq!(status, 401, "{path} rejects anonymous caller");
        assert!(
            headers.to_ascii_lowercase().contains("www-authenticate:"),
            "{path} includes WWW-Authenticate header: {headers}"
        );
    }

    let (snap_s, _, _) = send_req(addr, "GET", "/api/snapshot", Some(TEST_SECRET), &[], None).await;
    assert_eq!(snap_s, 200);

    let (hub_s, headers, hub_body) =
        send_req(addr, "GET", "/api/hub/status", Some(TEST_SECRET), &[], None).await;
    assert_eq!(hub_s, 200, "hub status failed: {hub_body}");
    assert!(hub_body.contains("\"enabled\":true"));
    assert!(
        headers
            .to_ascii_lowercase()
            .contains("content-security-policy:"),
        "CSP applied to hub API responses"
    );

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn hub_routes_return_404_when_unmounted() {
    let dir = TempDir::new().expect("tempdir");
    let (server, _) = spawn_unified(&dir, None, false).await;
    let (status, _, _) = send_req(
        server.addr,
        "GET",
        "/api/hub/status",
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(status, 404);
    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn web_lock_blocks_second_web_instance_on_different_port() {
    let dir = TempDir::new().expect("tempdir");
    let (first, _) = spawn_unified(&dir, Some(dir.path()), true).await;
    assert!(dir.path().join("web.lock").exists());

    let second = start_server(
        ServeConfig {
            lock_dir: Some(dir.path().to_path_buf()),
            ..ServeConfig::local_loopback(
                SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
                ServeAuth::None,
            )
        },
        Arc::new(ProfileFakeOpener::new("openai")),
        SessionRegistry::new(),
    )
    .await;
    assert!(second.is_err());

    first.shutdown().await.expect("shutdown");
    assert!(!dir.path().join("web.lock").exists());
}

#[tokio::test]
async fn webhook_ingest_bypasses_serve_auth_and_uses_trigger_vault_secret() {
    assert!(is_webhook_ingest_path("/api/hub/hooks/trig-1"));
    assert!(!is_webhook_ingest_path("/api/hub/health"));

    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("ws-wh");
    std::fs::create_dir_all(&ws).unwrap();
    let (server, engine) = spawn_unified(&dir, None, true).await;
    let engine = engine.unwrap();

    let overview = engine
        .runner()
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: Some("orch-wh".into()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();
    let orch = overview.orchestrator.unwrap();
    let created = engine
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
    let tok = created.webhook_token.unwrap();
    let hook_path = format!("/api/hub/hooks/{}", created.trigger.id);

    // Reject without trigger bearer secret even though ServeAuth is bypassed.
    let (bad_s, _, _) = send_req(
        server.addr,
        "POST",
        &hook_path,
        None,
        &[],
        Some(r#"{"prompt":"unauthenticated"}"#),
    )
    .await;
    assert_eq!(bad_s, 401);

    // Accept valid trigger bearer token WITHOUT ServeAuth Basic credentials or Origin header.
    let bearer_val = format!("Bearer {tok}");
    let (ok_s, _, ok_body) = send_req(
        server.addr,
        "POST",
        &hook_path,
        None,
        &[("Authorization", &bearer_val)],
        Some(r#"{"prompt":"hello webhook"}"#),
    )
    .await;
    assert_eq!(ok_s, 202, "webhook failed: {ok_body}");
    let started: RunStartedResponse = serde_json::from_str(&ok_body).unwrap();
    assert!(started.run.prompt.contains("hello webhook"));

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn hub_worker_session_header_returns_403_on_roster_trigger_and_provider_mutations() {
    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("ws-sec");
    std::fs::create_dir_all(&ws).unwrap();
    let (server, engine) = spawn_unified(&dir, None, true).await;
    let engine = engine.unwrap();
    let runner = engine.runner();

    let overview = runner
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: Some("orch-sec".into()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();
    let orch = overview.orchestrator.unwrap();
    let worker = runner
        .create_agent(CreateAgentRequest {
            name: "locked-w".into(),
            workspace: ws.to_string_lossy().to_string(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Never,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: None,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    runner
        .store()
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES ('worker-ses-1', ?1, ?1, 1, 1)",
                [&overview.workspace],
            )?;
            Ok(())
        })
        .unwrap();
    runner
        .store()
        .hub()
        .attach_session_to_agent("worker-ses-1", &worker.id, None)
        .unwrap();

    let hdr = [(HUB_SESSION_HEADER, "worker-ses-1")];
    let (s_agent, _, _) = send_req(
        server.addr,
        "POST",
        "/api/hub/agents",
        Some(TEST_SECRET),
        &hdr,
        Some(&format!(
            "{{\"name\":\"rogue\",\"workspace\":\"{}\",\"role\":\"worker\"}}",
            overview.workspace
        )),
    )
    .await;
    assert_eq!(s_agent, 403);

    let (s_trig, _, _) = send_req(
        server.addr,
        "POST",
        "/api/hub/triggers",
        Some(TEST_SECRET),
        &hdr,
        Some(&format!(
            "{{\"agent_id\":\"{}\",\"kind\":\"schedule\",\"spec\":\"every 5m\",\"prompt\":\"no\"}}",
            worker.id
        )),
    )
    .await;
    assert_eq!(s_trig, 403);

    let (s_del, _, _) = send_req(
        server.addr,
        "POST",
        &format!("/api/hub/agents/{}/delete", orch.id),
        Some(TEST_SECRET),
        &hdr,
        Some("{}"),
    )
    .await;
    assert_eq!(s_del, 403);

    let (s_ws, _, _) = send_req(
        server.addr,
        "POST",
        "/api/hub/workspaces",
        Some(TEST_SECRET),
        &hdr,
        Some(&format!("{{\"path\":\"{}\"}}", overview.workspace)),
    )
    .await;
    assert_eq!(s_ws, 403);

    let (s_prov, _, _) = send_req(
        server.addr,
        "POST",
        "/api/hub/providers/openai/api-key",
        Some(TEST_SECRET),
        &hdr,
        Some(r#"{"apiKey":"sk-nope"}"#),
    )
    .await;
    assert_eq!(s_prov, 403);

    let (s_mcp_w, _, _) = send_req(
        server.addr,
        "POST",
        "/api/hub/workspaces/mcp/upsert",
        Some(TEST_SECRET),
        &hdr,
        Some(
            &serde_json::json!({
                "workspace": overview.workspace,
                "name": "rogue_mcp",
                "transport": "stdio",
                "command": "echo"
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(s_mcp_w, 403);

    let (s_mcp_ok, _, body_mcp) = send_req(
        server.addr,
        "POST",
        "/api/hub/workspaces/mcp/upsert",
        Some(TEST_SECRET),
        &[],
        Some(
            &serde_json::json!({
                "workspace": overview.workspace,
                "name": "local_echo",
                "transport": "stdio",
                "command": "echo",
                "args": ["ok"]
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(s_mcp_ok, 200, "upsert mcp body: {body_mcp}");
    let cat: meerai_hub::WorkspaceCatalogDto =
        serde_json::from_str(&body_mcp).expect("workspace catalog response");
    assert!(cat.mcp_servers.iter().any(|m| m.name == "local_echo"));

    let (s_cat, _, body_cat) = send_req(
        server.addr,
        "GET",
        &format!(
            "/api/hub/workspaces/catalog?workspace={}",
            overview.workspace
        ),
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_cat, 200, "get catalog body: {body_cat}");
    let fetched_cat: meerai_hub::WorkspaceCatalogDto =
        serde_json::from_str(&body_cat).expect("fetched catalog");
    assert!(
        fetched_cat
            .mcp_servers
            .iter()
            .any(|m| m.name == "local_echo")
    );

    let (s_models_worker, _, _) = send_req(
        server.addr,
        "POST",
        "/api/hub/workspaces/models",
        Some(TEST_SECRET),
        &hdr,
        Some(
            &serde_json::json!({
                "workspace": overview.workspace,
                "default_provider": "anthropic",
                "default_model": "claude-sonnet-4-5",
                "apply_to_agents": false
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(s_models_worker, 403);

    let (s_models_ok, _, body_models) = send_req(
        server.addr,
        "POST",
        "/api/hub/workspaces/models",
        Some(TEST_SECRET),
        &[],
        Some(
            &serde_json::json!({
                "workspace": overview.workspace,
                "default_provider": "anthropic",
                "default_model": "claude-sonnet-4-5",
                "default_effort": "high",
                "default_temperature": 0.4,
                "apply_to_agents": true
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(s_models_ok, 200, "update models body: {body_models}");
    let models_cat: meerai_hub::WorkspaceCatalogDto =
        serde_json::from_str(&body_models).expect("models catalog response");
    assert_eq!(models_cat.default_provider.as_deref(), Some("anthropic"));
    assert_eq!(
        models_cat.default_model.as_deref(),
        Some("claude-sonnet-4-5")
    );
    assert_eq!(models_cat.default_effort.as_deref(), Some("high"));
    assert_eq!(models_cat.default_temperature, Some(0.4));

    let (s_cleanup, _, body_cleanup) = send_req(
        server.addr,
        "POST",
        "/api/hub/workspaces/cleanup",
        Some(TEST_SECRET),
        &[],
        Some(
            &serde_json::json!({
                "workspace": overview.workspace,
                "scope": "finished_runs"
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(s_cleanup, 200, "cleanup body: {body_cleanup}");
    let cleanup_resp: meerai_hub::CleanupWorkspaceResponse =
        serde_json::from_str(&body_cleanup).expect("cleanup response");
    assert_eq!(cleanup_resp.deleted_runs, 0);
    assert_eq!(cleanup_resp.deleted_sessions, 0);

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn hub_providers_routes_stay_isolated_from_agent_providers_routes() {
    let dir = TempDir::new().expect("tempdir");
    let (server, _) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;

    let (s_key, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/providers/anthropic/api-key",
        Some(TEST_SECRET),
        &[],
        Some(r#"{"apiKey":"sk-hub-only"}"#),
    )
    .await;
    assert_eq!(s_key, 200);

    let (_, _, hub_list) = send_req(
        addr,
        "GET",
        "/api/hub/providers",
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    let (_, _, agent_list) =
        send_req(addr, "GET", "/api/providers", Some(TEST_SECRET), &[], None).await;

    assert!(hub_list.contains("anthropic"));
    assert!(hub_list.contains("\"configured\":true"));
    assert!(agent_list.contains("openai"));
    assert!(agent_list.contains("\"configured\":false"));

    // Save an Agent key, then explicitly copy into Hub vault without overwriting existing Hub key.
    let (s_agent_set, _, _) = send_req(
        addr,
        "POST",
        "/api/providers/openai/api-key",
        Some(TEST_SECRET),
        &[],
        Some(r#"{"apiKey":"sk-agent-key"}"#),
    )
    .await;
    assert_eq!(s_agent_set, 200);

    // Since ProfileFakeOpener already has anthropic configured in Hub slot, copy returns skipped=1, copied=0.
    let (s_copy_skip, _, copy_skip_body) = send_req(
        addr,
        "POST",
        "/api/hub/providers/copy-from-agent",
        Some(TEST_SECRET),
        &[],
        Some("{}"),
    )
    .await;
    assert_eq!(s_copy_skip, 200, "copy body: {copy_skip_body}");
    let skip_dto: meerai_web_protocol::hub::CopyProvidersFromAgentResponse =
        serde_json::from_str(&copy_skip_body).expect("copy dto");
    assert_eq!(skip_dto.copied, 0);
    assert_eq!(skip_dto.skipped, 1);

    // Reset Hub vault, then copy imports the Agent key into Hub.
    let (s_reset, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/vault/reset",
        Some(TEST_SECRET),
        &[],
        Some("{}"),
    )
    .await;
    assert_eq!(s_reset, 200);
    let (s_copy_ok, _, copy_ok_body) = send_req(
        addr,
        "POST",
        "/api/hub/providers/copy-from-agent",
        Some(TEST_SECRET),
        &[],
        Some("{}"),
    )
    .await;
    assert_eq!(s_copy_ok, 200, "copy body: {copy_ok_body}");
    let ok_dto: meerai_web_protocol::hub::CopyProvidersFromAgentResponse =
        serde_json::from_str(&copy_ok_body).expect("copy dto");
    assert_eq!(ok_dto.copied, 1);
    assert_eq!(ok_dto.skipped, 0);

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn hub_thread_delete_rejects_unknown_threads() {
    let dir = TempDir::new().expect("tempdir");
    let (server, _) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;

    let (status, _, body) = send_req(
        addr,
        "DELETE",
        "/api/hub/sessions/sess-missing",
        Some(TEST_SECRET),
        &[("Origin", &format!("http://127.0.0.1:{}", addr.port()))],
        None,
    )
    .await;
    assert_eq!(
        status, 404,
        "a body-less DELETE must reach the handler, not the auth gate: {body}"
    );

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn hub_session_control_routes_reject_unknown_threads() {
    let dir = TempDir::new().expect("tempdir");
    let (server, _) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;

    let (cancel_status, _, cancel_body) = send_req(
        addr,
        "POST",
        "/api/hub/sessions/sess-missing/cancel",
        Some(TEST_SECRET),
        &[],
        Some("{}"),
    )
    .await;
    assert_eq!(cancel_status, 404, "unexpected body: {cancel_body}");

    let (model_status, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/sessions/sess-missing/model",
        Some(TEST_SECRET),
        &[],
        Some(r#"{"provider":"anthropic","model":"claude-sonnet-4"}"#),
    )
    .await;
    assert_eq!(model_status, 404);

    let (mode_status, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/sessions/sess-missing/mode",
        Some(TEST_SECRET),
        &[],
        Some(r#"{"mode":"plan"}"#),
    )
    .await;
    assert_eq!(mode_status, 404);

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn workspace_lifecycle_pauses_resumes_resets_and_deletes_without_touching_files() {
    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("ws-life");
    let root = ws.join(".meerai");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(ws.join("keep.txt"), b"custom config").unwrap();
    let (server, engine) = spawn_unified(&dir, None, true).await;
    let _ = &server;
    let engine = engine.unwrap();
    let runner = engine.runner();

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "life".into(),
            path: ws.to_string_lossy().to_string(),
            provider: None,
            model: None,
            dirs: Vec::new(),
            orchestrator_instructions: Some("keep the api stable".into()),
        })
        .expect("create");
    assert_eq!(created.name, "life");
    assert!(
        created.workspace.ends_with("ws-life"),
        "the workspace path is the canonicalized directory: {}",
        created.workspace
    );

    let stopped = runner.stop_workspace(&created.workspace).expect("stop");
    assert!(matches!(
        stopped.state,
        meerai_store::HubWorkspaceState::Stopped
    ));
    let paused = runner
        .store()
        .hub()
        .list_agents(Some(&created.workspace))
        .expect("agents");
    assert!(
        paused
            .iter()
            .all(|agent| agent.state == meerai_store::HubAgentState::Paused),
        "stop must pause every agent in the workspace"
    );

    let started = runner.start_workspace(&created.workspace).expect("start");
    assert!(matches!(
        started.state,
        meerai_store::HubWorkspaceState::Active
    ));
    let resumed = runner
        .store()
        .hub()
        .list_agents(Some(&created.workspace))
        .expect("agents");
    assert!(
        resumed
            .iter()
            .all(|agent| agent.state == meerai_store::HubAgentState::Active),
        "start must reactivate every agent"
    );

    let reset = runner.reset_workspace(&created.workspace).expect("reset");
    assert_eq!(reset.cleared.runs, 0);
    assert!(
        runner
            .store()
            .hub()
            .get_workspace_by_path(&created.workspace)
            .expect("get")
            .is_some(),
        "reset keeps the workspace record"
    );

    assert!(runner.delete_workspace(&created.workspace).expect("delete"));
    assert!(
        runner
            .store()
            .hub()
            .get_workspace_by_path(&created.workspace)
            .expect("get")
            .is_none(),
        "delete removes the workspace record"
    );
    assert!(
        runner
            .store()
            .hub()
            .list_agents(Some(&created.workspace))
            .expect("agents")
            .is_empty(),
        "delete removes the workspace agents"
    );
    assert!(
        ws.join("keep.txt").exists(),
        "delete must never touch the working directory files"
    );
    assert!(
        root.is_dir(),
        "delete must never touch the config directory"
    );
}

#[tokio::test]
async fn create_workspace_writes_a_starter_config_file_and_never_overwrites_it() {
    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("ws-scaffold");
    std::fs::create_dir_all(&ws).unwrap();
    let (server, engine) = spawn_unified(&dir, None, true).await;
    let _ = &server;
    let engine = engine.unwrap();
    let runner = engine.runner();

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "scaffold".into(),
            path: ws.to_string_lossy().to_string(),
            provider: None,
            model: None,
            dirs: Vec::new(),
            orchestrator_instructions: Some("keep the api stable".into()),
        })
        .expect("create");
    let instructions = ws.join(".meerai/instructions.md");
    let scaffolded = std::fs::read_to_string(&instructions).expect("starter instructions");
    assert!(
        scaffolded.contains("# Workspace instructions"),
        "create writes a starter instructions.md: {scaffolded}"
    );

    let overview = runner
        .list_workspaces()
        .expect("workspaces")
        .into_iter()
        .find(|item| item.workspace == created.workspace)
        .expect("created workspace");
    assert!(
        overview.discovery.has_instructions_md,
        "the scaffolded file shows up in workspace discovery"
    );

    std::fs::write(&instructions, "# Edited\n\nKeep it.").unwrap();
    runner.delete_workspace(&created.workspace).expect("delete");
    runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "scaffold".into(),
            path: ws.to_string_lossy().to_string(),
            provider: None,
            model: None,
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .expect("recreate");
    assert_eq!(
        std::fs::read_to_string(&instructions).expect("kept instructions"),
        "# Edited\n\nKeep it.",
        "a second create must not overwrite operator edits"
    );
}

#[tokio::test]
async fn starter_worker_templates_seed_and_agent_updates_clear_null_fields() {
    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("ws-team");
    std::fs::create_dir_all(&ws).unwrap();
    let (server, engine) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;
    let engine = engine.unwrap();
    let runner = engine.runner();

    let (status, _, body) = send_req(
        addr,
        "GET",
        "/api/hub/worker-templates",
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(status, 200, "templates body: {body}");
    let templates: Vec<meerai_hub::WorkerTemplateDto> =
        serde_json::from_str(&body).expect("templates json");
    let ids: Vec<&str> = templates.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "explorer",
            "planner",
            "implementer",
            "reviewer",
            "integrator",
            "support",
            "content",
        ]
    );

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "team".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: Some("Coordinate delivery.".into()),
        })
        .expect("create");

    let agents = runner
        .store()
        .hub()
        .list_agents(Some(&created.workspace))
        .expect("agents");
    assert_eq!(
        agents.len(),
        1,
        "workspace create creates only the orchestrator without pre-seeding workers"
    );
    let orch = agents
        .iter()
        .find(|a| a.role == meerai_store::HubAgentRole::Orchestrator)
        .expect("orchestrator");

    let seed_payload = serde_json::json!({ "workspace": created.workspace }).to_string();
    let (status, _, body) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/seed-workers",
        Some(TEST_SECRET),
        &[],
        Some(&seed_payload),
    )
    .await;
    assert_eq!(status, 200, "seed body: {body}");
    let seeded: meerai_hub::SeedStarterWorkersResponse =
        serde_json::from_str(&body).expect("seed json");
    assert_eq!(
        seeded.created.len(),
        5,
        "explicit seed-workers endpoint creates the 5 starter workers"
    );
    let integrator = seeded
        .created
        .iter()
        .find(|a| a.name.ends_with("-integrator"))
        .expect("integrator worker");
    assert_eq!(integrator.managed_by.as_deref(), Some(orch.id.as_str()));
    assert_eq!(integrator.provider.as_deref(), Some("openai"));
    assert_eq!(integrator.model.as_deref(), Some("gpt-5"));

    let (status, _, body) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/seed-workers",
        Some(TEST_SECRET),
        &[],
        Some(&seed_payload),
    )
    .await;
    assert_eq!(status, 200, "second seed body: {body}");
    let reseeded: meerai_hub::SeedStarterWorkersResponse =
        serde_json::from_str(&body).expect("reseed json");
    assert!(
        reseeded.created.is_empty(),
        "re-seeding must be idempotent when all starter workers exist"
    );

    let update_orch = serde_json::json!({
        "instructions": "Updated orchestrator rules.",
        "provider": null,
        "model": null
    })
    .to_string();
    let (status, _, body) = send_req(
        addr,
        "POST",
        &format!("/api/hub/agents/{}/update", orch.id),
        Some(TEST_SECRET),
        &[],
        Some(&update_orch),
    )
    .await;
    assert_eq!(status, 200, "update orch body: {body}");
    let updated_orch: meerai_store::HubAgent = serde_json::from_str(&body).expect("updated orch");
    assert_eq!(
        updated_orch.instructions.as_deref(),
        Some("Updated orchestrator rules.")
    );
    assert_eq!(updated_orch.provider, None, "explicit null clears provider");
    assert_eq!(updated_orch.model, None, "explicit null clears model");

    let update_worker = serde_json::json!({
        "instructions": "Build Linear MCP connector.",
        "provider": "anthropic",
        "model": "claude-sonnet-4"
    })
    .to_string();
    let (status, _, body) = send_req(
        addr,
        "POST",
        &format!("/api/hub/agents/{}/update", integrator.id),
        Some(TEST_SECRET),
        &[],
        Some(&update_worker),
    )
    .await;
    assert_eq!(status, 200, "update worker body: {body}");
    let updated_worker: meerai_store::HubAgent =
        serde_json::from_str(&body).expect("updated worker");
    assert_eq!(
        updated_worker.instructions.as_deref(),
        Some("Build Linear MCP connector.")
    );
    assert_eq!(updated_worker.provider.as_deref(), Some("anthropic"));
    assert_eq!(updated_worker.model.as_deref(), Some("claude-sonnet-4"));

    let perm_req = runner
        .request_worker_permission(
            &integrator.id,
            None,
            meerai_store::HubPermissionRequestKind::Mcp,
            "linear".into(),
            "ask".into(),
            "Need Linear MCP for issue sync".into(),
        )
        .expect("worker permission request");

    let (status, _, body) = send_req(
        addr,
        "GET",
        "/api/hub/permission-requests",
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(status, 200, "list permission requests body: {body}");
    let listed: Vec<meerai_store::HubPermissionRequest> =
        serde_json::from_str(&body).expect("list json");
    assert!(listed.iter().any(|r| r.id == perm_req.id));

    runner
        .store()
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES ('perm-worker-ses', ?1, ?1, 1, 1)",
                [&created.workspace],
            )?;
            Ok(())
        })
        .unwrap();
    runner
        .store()
        .hub()
        .attach_session_to_agent("perm-worker-ses", &integrator.id, None)
        .unwrap();
    let decide_body = serde_json::json!({
        "approve": true,
        "resume_worker": false
    })
    .to_string();
    let (status, _, body) = send_req(
        addr,
        "POST",
        &format!("/api/hub/permission-requests/{}/decide", perm_req.id),
        Some(TEST_SECRET),
        &[(HUB_SESSION_HEADER, "perm-worker-ses")],
        Some(&decide_body),
    )
    .await;
    assert_eq!(
        status, 403,
        "worker session must be forbidden from deciding permission requests: {body}"
    );

    let (status, _, body) = send_req(
        addr,
        "POST",
        &format!("/api/hub/permission-requests/{}/decide", perm_req.id),
        Some(TEST_SECRET),
        &[],
        Some(&decide_body),
    )
    .await;
    assert_eq!(status, 200, "operator decide body: {body}");
    let decided: meerai_store::HubPermissionRequest =
        serde_json::from_str(&body).expect("decided json");
    assert_eq!(
        decided.status,
        meerai_store::HubPermissionRequestStatus::Approved
    );
}

#[tokio::test]
async fn hub_fs_dirs_lists_only_subdirectories_and_blocks_worker_sessions() {
    let dir = TempDir::new().unwrap();
    let sample_root = dir.path().join("browse-root");
    let sub_alpha = sample_root.join("alpha");
    let sub_hidden = sample_root.join(".hidden");
    let regular_file = sample_root.join("notes.txt");
    std::fs::create_dir_all(&sub_alpha).unwrap();
    std::fs::create_dir_all(&sub_hidden).unwrap();
    std::fs::write(&regular_file, "hello").unwrap();

    let (server, engine) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;
    let engine = engine.unwrap();
    let runner = engine.runner();

    let query_path = sample_root.to_string_lossy();
    let encoded: String = query_path
        .bytes()
        .flat_map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                vec![b as char]
            }
            _ => format!("%{b:02X}").chars().collect(),
        })
        .collect();
    let (status, _, body) = send_req(
        addr,
        "GET",
        &format!("/api/hub/fs/dirs?path={encoded}"),
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(status, 200, "fs dirs body: {body}");
    let listing: meerai_web_protocol::hub::BrowseDirectoriesResponse =
        serde_json::from_str(&body).expect("browse dirs json");
    assert!(listing.parent_path.is_some());
    assert_eq!(listing.entries.len(), 2);
    assert_eq!(listing.entries[0].name, "alpha");
    assert_eq!(listing.entries[1].name, ".hidden");

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "browse-ws".into(),
            path: sample_root.to_string_lossy().into_owned(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .unwrap();
    let worker = runner
        .seed_starter_workers(&created.workspace, None, None)
        .unwrap()
        .into_iter()
        .next()
        .expect("seeded worker");
    runner
        .store()
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES ('fs-worker-ses', ?1, ?1, 1, 1)",
                [&created.workspace],
            )?;
            Ok(())
        })
        .unwrap();
    runner
        .store()
        .hub()
        .attach_session_to_agent("fs-worker-ses", &worker.id, None)
        .unwrap();
    let (status, _, body) = send_req(
        addr,
        "GET",
        &format!("/api/hub/fs/dirs?path={encoded}"),
        Some(TEST_SECRET),
        &[(HUB_SESSION_HEADER, "fs-worker-ses")],
        None,
    )
    .await;
    assert_eq!(status, 403, "worker session must be blocked: {body}");

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn phase_a_budget_telegram_trust_and_webhook_idempotency_http_routes() {
    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("ws-phase-a");
    std::fs::create_dir_all(ws.join(".meerai").join("tools")).unwrap();
    std::fs::write(
        ws.join(".meerai").join("tools").join("ping.yml"),
        "id: ping\ndescription: Ping\ncommand: echo\nargs: [ok]\neffect: read\nenabled: true\n",
    )
    .unwrap();
    let (server, engine) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;
    let engine = engine.unwrap();
    let runner = engine.runner();

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "phase-a".into(),
            path: ws.to_string_lossy().into_owned(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .unwrap();
    let orch = runner
        .store()
        .hub()
        .active_orchestrator_for_workspace(&created.workspace)
        .unwrap()
        .unwrap();
    let worker = runner
        .seed_starter_workers(&created.workspace, None, None)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    runner
        .store()
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES ('pa-worker-ses', ?1, ?1, 1, 1)",
                [&created.workspace],
            )?;
            Ok(())
        })
        .unwrap();
    runner
        .store()
        .hub()
        .attach_session_to_agent("pa-worker-ses", &worker.id, None)
        .unwrap();

    // Budget save & clear + worker-session 403.
    let budget_payload = serde_json::json!({
        "workspace": created.workspace,
        "max_cost_usd": 12.5,
        "cost_window": "daily"
    })
    .to_string();
    let (status, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/budget",
        Some(TEST_SECRET),
        &[(HUB_SESSION_HEADER, "pa-worker-ses")],
        Some(&budget_payload),
    )
    .await;
    assert_eq!(status, 403);

    let (status, _, body) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/budget",
        Some(TEST_SECRET),
        &[],
        Some(&budget_payload),
    )
    .await;
    assert_eq!(status, 200, "budget save: {body}");
    let cat: meerai_web_protocol::hub::WorkspaceCatalogDto = serde_json::from_str(&body).unwrap();
    assert_eq!(cat.max_cost_usd, Some(12.5));
    assert_eq!(
        cat.cost_window,
        meerai_web_protocol::hub::HubCostWindow::Daily
    );

    let clear_budget = serde_json::json!({
        "workspace": created.workspace,
        "max_cost_usd": null,
        "cost_window": "monthly"
    })
    .to_string();
    let (status, _, body) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/budget",
        Some(TEST_SECRET),
        &[],
        Some(&clear_budget),
    )
    .await;
    assert_eq!(status, 200, "budget clear: {body}");
    let cat: meerai_web_protocol::hub::WorkspaceCatalogDto = serde_json::from_str(&body).unwrap();
    assert_eq!(cat.max_cost_usd, None);
    assert_eq!(
        cat.cost_window,
        meerai_web_protocol::hub::HubCostWindow::Monthly
    );

    // TrustTargetKind::{Tools, Telegram}.
    let trust_tools = serde_json::json!({
        "workspace": created.workspace,
        "kind": "tools"
    })
    .to_string();
    let (status, _, body) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/trust",
        Some(TEST_SECRET),
        &[],
        Some(&trust_tools),
    )
    .await;
    assert_eq!(status, 200, "trust tools: {body}");
    let ov: meerai_web_protocol::hub::WorkspaceOverviewDto = serde_json::from_str(&body).unwrap();
    assert_eq!(
        ov.discovery.tools_trust,
        meerai_web_protocol::hub::TrustState::Trusted
    );

    // Telegram save/clear-token + non-echo + worker 403.
    let tg_secret = "555111:HTTP_SECRET_NEVER_ECHO";
    let tg_save = serde_json::json!({
        "workspace": created.workspace,
        "enabled": false,
        "chat_id": 12345,
        "allowed_user_ids": [12345],
        "bot_token": tg_secret,
        "poll_timeout_secs": 20
    })
    .to_string();
    let (status, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/telegram/save",
        Some(TEST_SECRET),
        &[(HUB_SESSION_HEADER, "pa-worker-ses")],
        Some(&tg_save),
    )
    .await;
    assert_eq!(status, 403);

    let (status, _, body) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/telegram/save",
        Some(TEST_SECRET),
        &[],
        Some(&tg_save),
    )
    .await;
    assert_eq!(status, 200, "tg save: {body}");
    assert!(!body.contains(tg_secret), "bot_token leaked in HTTP body!");
    let cat: meerai_web_protocol::hub::WorkspaceCatalogDto = serde_json::from_str(&body).unwrap();
    assert!(cat.telegram.token_stored);
    assert_eq!(
        cat.telegram.trust_state,
        meerai_web_protocol::hub::TrustState::Trusted
    );

    let tg_clear = serde_json::json!({ "workspace": created.workspace }).to_string();
    let (status, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/telegram/clear-token",
        Some(TEST_SECRET),
        &[(HUB_SESSION_HEADER, "pa-worker-ses")],
        Some(&tg_clear),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _, body) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/telegram/clear-token",
        Some(TEST_SECRET),
        &[],
        Some(&tg_clear),
    )
    .await;
    assert_eq!(status, 200, "tg clear: {body}");
    let cat: meerai_web_protocol::hub::WorkspaceCatalogDto = serde_json::from_str(&body).unwrap();
    assert!(!cat.telegram.token_stored);

    // Webhook idempotency_key deduplication over HTTP without ServeAuth.
    let trig = runner
        .create_trigger(meerai_hub::CreateTriggerRequest {
            agent_id: orch.id,
            kind: meerai_store::HubTriggerKind::Webhook,
            spec: "webhook".into(),
            timezone: None,
            prompt: "Process event".into(),
            enabled: true,
            auth_mode: Some(meerai_store::HubWebhookAuthMode::Bearer),
        })
        .unwrap();
    let wh_auth = format!("Bearer {}", trig.webhook_token.unwrap());
    let wh_body = r#"{"prompt":"Order 77","idempotency_key":"http-idem-77"}"#;
    let (s1, _, b1) = send_req(
        addr,
        "POST",
        &format!("/api/hub/hooks/{}", trig.trigger.id),
        None,
        &[("Authorization", &wh_auth)],
        Some(wh_body),
    )
    .await;
    assert_eq!(s1, 202, "first webhook: {b1}");
    let (s2, _, b2) = send_req(
        addr,
        "POST",
        &format!("/api/hub/hooks/{}", trig.trigger.id),
        None,
        &[("Authorization", &wh_auth)],
        Some(wh_body),
    )
    .await;
    assert_eq!(s2, 202, "second webhook: {b2}");
    let r1: serde_json::Value = serde_json::from_str(&b1).unwrap();
    let r2: serde_json::Value = serde_json::from_str(&b2).unwrap();
    assert_eq!(r1["run_id"], r2["run_id"]);

    // Notification ack, clear_acknowledged, and single dismiss over HTTP.
    let mut notif_doc = meerai_hub::workspace_notifications::WorkspaceNotificationsFile::default();
    notif_doc.notifications.push(
        meerai_hub::workspace_notifications::WorkspaceNotificationEntry {
            id: "n-http-1".to_owned(),
            agent_id: worker.id.clone(),
            agent_name: worker.name.clone(),
            run_id: "r-http-1".to_owned(),
            state: meerai_hub::workspace_notifications::WorkspaceNotificationState::Done,
            est_cost_usd: None,
            summary: "first".to_owned(),
            created_at_ms: 100,
            acknowledged: false,
        },
    );
    notif_doc.notifications.push(
        meerai_hub::workspace_notifications::WorkspaceNotificationEntry {
            id: "n-http-2".to_owned(),
            agent_id: worker.id.clone(),
            agent_name: worker.name.clone(),
            run_id: "r-http-2".to_owned(),
            state: meerai_hub::workspace_notifications::WorkspaceNotificationState::Done,
            est_cost_usd: None,
            summary: "second".to_owned(),
            created_at_ms: 200,
            acknowledged: false,
        },
    );
    meerai_hub::workspace_notifications::save_workspace_notifications(
        std::path::Path::new(&created.workspace),
        &notif_doc,
    )
    .unwrap();

    let (s_ack_all, _, b_ack_all) = send_req(
        addr,
        "POST",
        "/api/hub/notifications/ack-all",
        Some(TEST_SECRET),
        &[],
        Some(&serde_json::json!({ "workspace": created.workspace }).to_string()),
    )
    .await;
    assert_eq!(s_ack_all, 200, "ack-all: {b_ack_all}");

    let (s_list_acked, _, b_list_acked) = send_req(
        addr,
        "GET",
        "/api/hub/notifications",
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_list_acked, 200);
    let listed_acked: Vec<meerai_web_protocol::hub::HubNotificationDto> =
        serde_json::from_str(&b_list_acked).unwrap();
    assert_eq!(listed_acked.len(), 2);
    assert_eq!(listed_acked[0].id, "n-http-2");
    assert_eq!(listed_acked[1].id, "n-http-1");
    assert!(listed_acked.iter().all(|n| n.acknowledged));

    let (s_ack, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/notifications/n-http-1/ack",
        Some(TEST_SECRET),
        &[],
        Some("{}"),
    )
    .await;
    assert_eq!(s_ack, 200);

    let (s_del_one, _, _) = send_req(
        addr,
        "DELETE",
        "/api/hub/notifications/n-http-1",
        Some(TEST_SECRET),
        &[],
        Some("{}"),
    )
    .await;
    assert_eq!(s_del_one, 200);

    let (s_list, _, b_list) = send_req(
        addr,
        "GET",
        "/api/hub/notifications",
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_list, 200);
    let listed: Vec<meerai_web_protocol::hub::HubNotificationDto> =
        serde_json::from_str(&b_list).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "n-http-2");

    let (s_del, _, _) = send_req(
        addr,
        "DELETE",
        "/api/hub/notifications/n-http-2",
        Some(TEST_SECRET),
        &[],
        Some("{}"),
    )
    .await;
    assert_eq!(s_del, 200);

    let (_, _, b_list2) = send_req(
        addr,
        "GET",
        "/api/hub/notifications",
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    let listed2: Vec<meerai_web_protocol::hub::HubNotificationDto> =
        serde_json::from_str(&b_list2).unwrap();
    assert!(listed2.is_empty());

    // Workspace Env vault + Env request HTTP routes + worker session 403 guard.
    let env_set_body = serde_json::json!({
        "workspace": created.workspace,
        "key": "META_SYSTEM_USER_TOKEN",
        "value": "EAAG_http_secret_token",
        "description": "Meta System User token",
        "is_secret": true
    })
    .to_string();
    let (s_w_env, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/env/set",
        Some(TEST_SECRET),
        &[(HUB_SESSION_HEADER, "pa-worker-ses")],
        Some(&env_set_body),
    )
    .await;
    assert_eq!(s_w_env, 403);

    let (s_set_env, _, b_set_env) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/env/set",
        Some(TEST_SECRET),
        &[],
        Some(&env_set_body),
    )
    .await;
    assert_eq!(s_set_env, 200, "env set: {b_set_env}");
    assert!(!b_set_env.contains("EAAG_http_secret_token"));
    let created_entry: meerai_web_protocol::hub::WorkspaceEnvEntryDto =
        serde_json::from_str(&b_set_env).unwrap();
    assert_eq!(created_entry.key, "META_SYSTEM_USER_TOKEN");
    assert!(created_entry.is_secret);
    assert!(created_entry.is_set);

    let (s_get_env, _, b_get_env) = send_req(
        addr,
        "GET",
        &format!("/api/hub/workspaces/env?workspace={}", created.workspace),
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_get_env, 200, "env get: {b_get_env}");
    assert!(!b_get_env.contains("EAAG_http_secret_token"));
    let env_entries: Vec<meerai_web_protocol::hub::WorkspaceEnvEntryDto> =
        serde_json::from_str(&b_get_env).unwrap();
    assert_eq!(env_entries.len(), 1);
    assert_eq!(env_entries[0].key, "META_SYSTEM_USER_TOKEN");

    let (s_list_req, _, b_list_req) = send_req(
        addr,
        "GET",
        &format!("/api/hub/env-requests?workspace={}", created.workspace),
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_list_req, 200, "env requests list: {b_list_req}");

    let (s_w_provide, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/env-requests/nonexistent/provide",
        Some(TEST_SECRET),
        &[(HUB_SESSION_HEADER, "pa-worker-ses")],
        Some(r#"{"value":"x","grant_to_worker":true}"#),
    )
    .await;
    assert_eq!(s_w_provide, 403);

    let env_del_body = serde_json::json!({
        "workspace": created.workspace,
        "key": "META_SYSTEM_USER_TOKEN"
    })
    .to_string();
    let (s_del_env, _, b_del_env) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/env/delete",
        Some(TEST_SECRET),
        &[],
        Some(&env_del_body),
    )
    .await;
    assert_eq!(s_del_env, 200, "env delete: {b_del_env}");
    let del_json: serde_json::Value = serde_json::from_str(&b_del_env).unwrap();
    assert_eq!(del_json["deleted"], true);

    let (s_get_env2, _, b_get_env2) = send_req(
        addr,
        "GET",
        &format!("/api/hub/workspaces/env?workspace={}", created.workspace),
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_get_env2, 200);
    let after_del_env: Vec<meerai_web_protocol::hub::WorkspaceEnvEntryDto> =
        serde_json::from_str(&b_get_env2).unwrap();
    assert!(after_del_env.is_empty());

    let net_ok_body = serde_json::json!({
        "workspace": created.workspace,
        "network_policy": {
            "mode": "allowlist",
            "allowlist": [r"^graph\.facebook\.com$"]
        }
    })
    .to_string();
    let (s_net_ok, _, b_net_ok) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/network",
        Some(TEST_SECRET),
        &[],
        Some(&net_ok_body),
    )
    .await;
    assert_eq!(s_net_ok, 200, "network update: {b_net_ok}");
    let cat: meerai_web_protocol::hub::WorkspaceCatalogDto =
        serde_json::from_str(&b_net_ok).unwrap();
    assert_eq!(
        cat.network_policy.as_ref().map(|n| n.mode),
        Some(meerai_web_protocol::NetworkAccessMode::Allowlist)
    );
    assert_eq!(
        cat.network_policy
            .as_ref()
            .map(|n| n.allowlist.clone())
            .unwrap_or_default(),
        vec![r"^graph\.facebook\.com$".to_string()]
    );

    let net_bad_body = serde_json::json!({
        "workspace": created.workspace,
        "network_policy": {
            "mode": "allowlist",
            "allowlist": ["[unclosed"]
        }
    })
    .to_string();
    let (s_net_bad, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/network",
        Some(TEST_SECRET),
        &[],
        Some(&net_bad_body),
    )
    .await;
    assert_eq!(s_net_bad, 400);

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn phase_3b_trigger_update_board_and_blueprint_routes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ws_a = dir.path().join("ws_a");
    let ws_b = dir.path().join("ws_b");
    std::fs::create_dir_all(&ws_a).expect("mkdir a");
    std::fs::create_dir_all(&ws_b).expect("mkdir b");

    let (server, hub_engine) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;
    let hub_engine = hub_engine.expect("hub engine");
    let runner = hub_engine.runner();

    let create_ws_a = serde_json::json!({
        "name": "ws-a",
        "path": ws_a.to_string_lossy(),
        "provider": null,
        "model": null,
        "dirs": [],
        "orchestrator_instructions": "Coordinate A"
    })
    .to_string();
    let (s_ws_a, _, b_ws_a) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/create",
        Some(TEST_SECRET),
        &[],
        Some(&create_ws_a),
    )
    .await;
    assert_eq!(s_ws_a, 201, "create ws_a: {b_ws_a}");
    let ws_a_dto: meerai_hub::HubWorkspaceDto = serde_json::from_str(&b_ws_a).unwrap();
    let orch_a = runner
        .store()
        .hub()
        .active_orchestrator_for_workspace(&ws_a_dto.workspace)
        .unwrap()
        .expect("orchestrator");

    let create_ws_b = serde_json::json!({
        "name": "ws-b",
        "path": ws_b.to_string_lossy(),
        "provider": null,
        "model": null,
        "dirs": [],
        "orchestrator_instructions": null
    })
    .to_string();
    let (s_ws_b, _, b_ws_b) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/create",
        Some(TEST_SECRET),
        &[],
        Some(&create_ws_b),
    )
    .await;
    assert_eq!(s_ws_b, 201, "create ws_b: {b_ws_b}");
    let ws_b_dto: meerai_hub::HubWorkspaceDto = serde_json::from_str(&b_ws_b).unwrap();
    let orch_b = runner
        .store()
        .hub()
        .active_orchestrator_for_workspace(&ws_b_dto.workspace)
        .unwrap()
        .expect("orch b");

    let create_worker = serde_json::json!({
        "name": "worker-a",
        "workspace": ws_a_dto.workspace,
        "role": "worker",
        "agent_definition": null,
        "instructions": "Work on A",
        "provider": null,
        "model": null,
        "approval_mode": "ask",
        "tool_profile": "content",
        "allowed_tools": null,
        "permissions_yaml": null,
        "capabilities": null,
        "workspace_isolation": "shared_lock",
        "notify_manager": "on_exception",
        "run_deadline_secs": 600,
        "max_cost_usd": null,
        "cost_window": "daily",
        "max_concurrency": null,
        "effort": null,
        "temperature": null
    })
    .to_string();
    let (s_worker, _, b_worker) = send_req(
        addr,
        "POST",
        "/api/hub/agents",
        Some(TEST_SECRET),
        &[],
        Some(&create_worker),
    )
    .await;
    assert_eq!(s_worker, 201, "create worker: {b_worker}");
    let worker_a: meerai_web_protocol::hub::HubAgentDto = serde_json::from_str(&b_worker).unwrap();

    let create_trig = serde_json::json!({
        "agent_id": orch_a.id,
        "kind": "webhook",
        "spec": "webhook",
        "timezone": null,
        "prompt": "hook trigger",
        "enabled": true,
        "auth_mode": "bearer"
    })
    .to_string();
    let (s_trig, _, b_trig) = send_req(
        addr,
        "POST",
        "/api/hub/triggers",
        Some(TEST_SECRET),
        &[],
        Some(&create_trig),
    )
    .await;
    assert_eq!(s_trig, 201, "create webhook trigger: {b_trig}");
    let created_trig: meerai_web_protocol::hub::TriggerCreatedResponse =
        serde_json::from_str(&b_trig).unwrap();

    let cross_update = serde_json::json!({ "agent_id": orch_b.id }).to_string();
    let (s_cross, _, _) = send_req(
        addr,
        "POST",
        &format!("/api/hub/triggers/{}/update", created_trig.trigger.id),
        Some(TEST_SECRET),
        &[],
        Some(&cross_update),
    )
    .await;
    assert_eq!(s_cross, 403);

    let same_update = serde_json::json!({
        "agent_id": worker_a.id,
        "prompt": "updated webhook prompt"
    })
    .to_string();
    let (s_upd, _, b_upd) = send_req(
        addr,
        "POST",
        &format!("/api/hub/triggers/{}/update", created_trig.trigger.id),
        Some(TEST_SECRET),
        &[],
        Some(&same_update),
    )
    .await;
    assert_eq!(s_upd, 200, "update trigger: {b_upd}");
    let updated_trig: meerai_web_protocol::hub::HubTriggerDto =
        serde_json::from_str(&b_upd).unwrap();
    assert_eq!(updated_trig.agent_id, worker_a.id);
    assert_eq!(updated_trig.prompt, "updated webhook prompt");

    let ws_q = &ws_a_dto.workspace;
    let (s_board_get, _, b_board_get) = send_req(
        addr,
        "GET",
        &format!("/api/hub/workspaces/board?workspace={ws_q}"),
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_board_get, 200, "get board: {b_board_get}");
    let board_initial: meerai_web_protocol::hub::WorkspaceBoardResponse =
        serde_json::from_str(&b_board_get).unwrap();
    assert_eq!(board_initial.sha256, None);

    let save_board = serde_json::json!({
        "workspace": ws_a_dto.workspace,
        "board": {
            "version": 1,
            "nodes": { "chat": { "x": 40.0, "y": 80.0 } },
            "collapsed_lanes": [],
            "groups": [],
            "notes": [{ "id": "n1", "text": "Hello board", "x": 120.0, "y": 60.0, "w": 200.0, "h": 90.0, "color": "info" }]
        },
        "base_sha256": null
    })
    .to_string();
    let (s_board_save, _, b_board_save) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/board",
        Some(TEST_SECRET),
        &[],
        Some(&save_board),
    )
    .await;
    assert_eq!(s_board_save, 200, "save board: {b_board_save}");
    let saved_board: meerai_web_protocol::hub::WorkspaceBoardResponse =
        serde_json::from_str(&b_board_save).unwrap();
    assert!(saved_board.sha256.is_some());

    let (s_board_conflict, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/board",
        Some(TEST_SECRET),
        &[],
        Some(&save_board),
    )
    .await;
    assert_eq!(s_board_conflict, 409);

    let (s_bp_get, _, b_bp_get) = send_req(
        addr,
        "GET",
        &format!("/api/hub/workspaces/blueprint?workspace={ws_q}"),
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_bp_get, 200, "preview blueprint: {b_bp_get}");
    let bp_preview: meerai_web_protocol::hub::WorkspaceBlueprintResponse =
        serde_json::from_str(&b_bp_get).unwrap();
    assert!(bp_preview.yaml.contains("worker-a"));

    let bp_export = serde_json::json!({
        "workspace": ws_a_dto.workspace,
        "base_sha256": bp_preview.existing_sha256
    })
    .to_string();
    let (s_bp_exp, _, b_bp_exp) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/blueprint/export",
        Some(TEST_SECRET),
        &[],
        Some(&bp_export),
    )
    .await;
    assert_eq!(s_bp_exp, 200, "export blueprint: {b_bp_exp}");
    let exported: meerai_web_protocol::hub::ExportBlueprintResponse =
        serde_json::from_str(&b_bp_exp).unwrap();
    assert!(!exported.sha256.is_empty());

    let (s_bp_conflict, _, _) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces/blueprint/export",
        Some(TEST_SECRET),
        &[],
        Some(&bp_export),
    )
    .await;
    assert_eq!(s_bp_conflict, 409);

    std::fs::create_dir_all(ws_a.join("src")).unwrap();
    std::fs::write(ws_a.join("src/lib.rs"), "pub fn ok() {}").unwrap();
    let (s_ws_files, _, b_ws_files) = send_req(
        addr,
        "GET",
        &format!("/api/hub/workspaces/files?workspace={ws_q}"),
        Some(TEST_SECRET),
        &[],
        None,
    )
    .await;
    assert_eq!(s_ws_files, 200, "hub workspace files: {b_ws_files}");
    let ws_files: meerai_web_protocol::WorkspaceFilesResponse =
        serde_json::from_str(&b_ws_files).unwrap();
    assert!(ws_files.files.contains(&"src/lib.rs".to_string()));
    assert!(ws_files.dirs.contains(&"src".to_string()));

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn mcp_endpoint_is_disabled_by_default_and_rejects_get() {
    let dir = TempDir::new().expect("tempdir");
    let (server, _engine) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;

    let (status, _, _) = send_req(
        addr,
        "POST",
        "/mcp",
        Some(TEST_SECRET),
        &[],
        Some(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
    )
    .await;
    assert_eq!(status, 404, "a disabled endpoint must not answer");

    let (status, _, _) = send_req(addr, "GET", "/mcp", Some(TEST_SECRET), &[], None).await;
    assert_eq!(status, 404, "a disabled endpoint must not answer GET");

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn mcp_endpoint_accepts_notifications_and_rejects_get_when_enabled() {
    let dir = TempDir::new().expect("tempdir");
    let (server, _engine) = spawn_unified_with_runtime(
        &dir,
        None,
        true,
        HubRuntimeConfig {
            scheduler_enabled: false,
            mcp_server_enabled: true,
            ..Default::default()
        },
    )
    .await;
    let addr = server.addr;

    let (status, _, body) = send_req(
        addr,
        "POST",
        "/mcp",
        Some(TEST_SECRET),
        &[],
        Some(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#),
    )
    .await;
    assert_eq!(status, 200, "initialize: {body}");
    let init: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "meerai-hub");

    let (status, _, body) = send_req(
        addr,
        "POST",
        "/mcp",
        Some(TEST_SECRET),
        &[],
        Some(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
    )
    .await;
    assert_eq!(status, 202, "a notification must return 202: {body}");
    assert!(body.is_empty(), "a notification must return no body");

    let (status, _, _) = send_req(addr, "GET", "/mcp", Some(TEST_SECRET), &[], None).await;
    assert_eq!(status, 405, "the endpoint offers no SSE stream");

    let (status, _, _) = send_req(
        addr,
        "POST",
        "/mcp",
        None,
        &[],
        Some(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
    )
    .await;
    assert_eq!(status, 401, "the endpoint keeps operator auth");

    server.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn standard_session_mode_route_enforces_hub_rules_on_hub_sessions() {
    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("ws-mode-guard");
    std::fs::create_dir_all(&ws).unwrap();
    let (server, engine) = spawn_unified(&dir, None, true).await;
    let addr = server.addr;

    let create_ws = serde_json::json!({
        "name": "mode-guard",
        "path": ws.to_string_lossy(),
        "provider": "openai",
        "model": "gpt-5"
    })
    .to_string();
    let (s_ws, _, b_ws) = send_req(
        addr,
        "POST",
        "/api/hub/workspaces",
        Some(TEST_SECRET),
        &[],
        Some(&create_ws),
    )
    .await;
    assert_eq!(s_ws, 201, "create ws: {b_ws}");
    let ws_dto: meerai_web_protocol::hub::WorkspaceOverviewDto =
        serde_json::from_str(&b_ws).unwrap();
    let runner = engine.expect("hub engine").runner().clone();
    let agents = runner
        .store()
        .hub()
        .list_agents(Some(&ws_dto.workspace))
        .unwrap();
    let orch = agents
        .iter()
        .find(|a| a.role == meerai_store::HubAgentRole::Orchestrator)
        .unwrap();
    let hub_sid = "orch-mode-guard-ses";
    runner
        .store()
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?2, 1, 1)",
                [hub_sid, &ws_dto.workspace],
            )?;
            Ok(())
        })
        .unwrap();
    runner
        .store()
        .hub()
        .attach_session_to_agent(hub_sid, &orch.id, None)
        .unwrap();

    let (status, _, body) = send_req(
        addr,
        "POST",
        &format!("/api/sessions/{hub_sid}/mode"),
        Some(TEST_SECRET),
        &[],
        Some(r#"{"mode":"plan"}"#),
    )
    .await;
    assert_eq!(status, 400, "expected hub mode guard rejection: {body}");

    server.shutdown().await.expect("shutdown");
}
