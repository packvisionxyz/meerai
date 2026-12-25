use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use meerai_daemon::server::hub_instructions::StaticInstructionWriter;
use meerai_daemon::{
    HubMountConfig, RunningServer, ServeAuth, ServeConfig, ServeSecret, start_server,
};
use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{HubEngine, HubEngineConfig, HubRuntimeConfig};
use meerai_mcp::{McpAuthConfig, McpServerConfig, McpTransport, connect};
use meerai_session::{SessionId, SessionSummary};
use serde_json::{Value, json};
use tokio::sync::mpsc;

const TEST_SECRET: &str = "mcp-test-secret-1234";

struct DummyOpener;

#[async_trait]
impl SessionOpener for DummyOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        let (cmd_tx, _cmd_rx) = mpsc::unbounded_channel();
        let (_event_tx, event_rx) = mpsc::unbounded_channel();
        Ok(OpenedSession {
            session_id: id.clone(),
            title: None,
            backend: meerai_host::Backend::Native,
            provider: "anthropic".to_string(),
            model: "test-model".to_string(),
            approval_mode: meerai_policy::ApprovalMode::Ask,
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
        self.open_session(&SessionId::from_raw("ses-mcp-1")).await
    }

    async fn fork_session(
        &self,
        id: &SessionId,
        _at: &meerai_agents::TurnId,
    ) -> anyhow::Result<OpenedSession> {
        self.open_session(id).await
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }
}

async fn start_mcp_server(enabled: bool) -> (RunningServer, String, tempfile::TempDir) {
    let tmp = tempfile::tempdir().unwrap();
    let store = meerai_store::Store::open(tmp.path().join("hub.db")).unwrap();
    let hub_registry = SessionRegistry::new();
    let hub_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
    let secrets: Arc<dyn meerai_common::secrets::SecretStore> =
        Arc::new(meerai_common::secrets::MemorySecretStore::new());
    let runtime = HubRuntimeConfig {
        mcp_server_enabled: enabled,
        ..Default::default()
    };
    let hub_engine = HubEngine::new(
        HubEngineConfig {
            config_dir: Some(tmp.path().join("config")),
            data_dir: Some(tmp.path().join("data")),
            runtime,
        },
        store,
        Arc::clone(&hub_opener),
        Arc::clone(&hub_registry),
        secrets,
    )
    .unwrap();

    let mut cfg = ServeConfig::local_loopback(
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
        ServeAuth::from_parts(
            Some("meerai".to_string()),
            Some(ServeSecret::validate(TEST_SECRET).unwrap()),
        ),
    );
    cfg.hub = Some(HubMountConfig {
        engine: hub_engine,
        opener: hub_opener,
        registry: hub_registry,
        instructions: Arc::new(StaticInstructionWriter),
    });

    let server = start_server(cfg, Arc::new(DummyOpener), SessionRegistry::new())
        .await
        .unwrap();
    let auth = format!("Basic {}", STANDARD.encode(format!("meerai:{TEST_SECRET}")));
    (server, auth, tmp)
}

#[tokio::test]
async fn rmcp_2026_07_28_client_connects_and_calls_hub_mcp_endpoint() {
    let (server, auth, _tmp) = start_mcp_server(true).await;
    let url = format!("http://127.0.0.1:{}/mcp", server.addr.port());
    let mut headers = BTreeMap::new();
    headers.insert("Authorization".to_string(), auth);

    let cfg = McpServerConfig {
        name: "hubtest".to_string(),
        transport: McpTransport::Http { url, headers },
        enabled: true,
        read_only: false,
        timeout_ms: 10_000,
        tools: None,
        auth: McpAuthConfig::None,
    };

    let conn = connect(&cfg).await.expect("rmcp client should connect");
    let tools = conn.tools();
    assert_eq!(tools.len(), 6);
    for tool in tools {
        let expected_ro = tool.name != "hub_run_agent";
        assert_eq!(
            tool.read_only, expected_ro,
            "unexpected read_only flag for {}",
            tool.name
        );
    }

    let ws_tool = tools
        .iter()
        .find(|tool| tool.name == "hub_list_workspaces")
        .unwrap();
    let obs = meerai_mcp::call_tool(conn.peer(), ws_tool, "{}")
        .await
        .unwrap();
    assert_eq!(obs.status, meerai_core::ObservationStatus::Success);
    assert!(obs.stdout.contains('['), "{}", obs.stdout);

    conn.shutdown().await.unwrap();
    server.shutdown().await.unwrap();
}

#[tokio::test]
async fn mcp_http_matrix_enforces_origin_methods_accept_and_content_type() {
    let (server, auth, _tmp) = start_mcp_server(true).await;
    let url = format!("http://127.0.0.1:{}/mcp", server.addr.port());
    let origin = format!("http://127.0.0.1:{}", server.addr.port());
    let client = reqwest::Client::new();
    let discover = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28"
            }
        }
    })
    .to_string();

    let no_origin = client
        .post(&url)
        .header("Authorization", &auth)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .body(discover.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(no_origin.status(), reqwest::StatusCode::OK);
    assert_eq!(
        no_origin
            .headers()
            .get(http::header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    let body: Value = no_origin.json().await.unwrap();
    assert_eq!(body["result"]["supportedVersions"][0], "2026-07-28");

    let bad_origin = client
        .post(&url)
        .header("Authorization", &auth)
        .header("Origin", "https://evil.example")
        .header("Content-Type", "application/json")
        .body(discover.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(bad_origin.status(), reqwest::StatusCode::FORBIDDEN);

    let ok_origin = client
        .post(&url)
        .header("Authorization", &auth)
        .header("Origin", &origin)
        .header("Content-Type", "application/json")
        .body(discover.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(ok_origin.status(), reqwest::StatusCode::OK);

    for method in [reqwest::Method::GET, reqwest::Method::DELETE] {
        let resp = client
            .request(method.clone(), &url)
            .header("Authorization", &auth)
            .send()
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            reqwest::StatusCode::METHOD_NOT_ALLOWED,
            "{method}"
        );
        assert_eq!(
            resp.headers()
                .get(http::header::ALLOW)
                .and_then(|v| v.to_str().ok()),
            Some("POST")
        );

        let bad_resp = client
            .request(method.clone(), &url)
            .header("Authorization", &auth)
            .header("Origin", "https://evil.example")
            .send()
            .await
            .unwrap();
        assert_eq!(
            bad_resp.status(),
            reqwest::StatusCode::FORBIDDEN,
            "{method} with bad origin"
        );
    }

    let bad_accept = client
        .post(&url)
        .header("Authorization", &auth)
        .header("Content-Type", "application/json")
        .header("Accept", "text/plain")
        .body(discover.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(bad_accept.status(), reqwest::StatusCode::NOT_ACCEPTABLE);

    let bad_ct = client
        .post(&url)
        .header("Authorization", &auth)
        .header("Content-Type", "text/plain")
        .body(discover)
        .send()
        .await
        .unwrap();
    assert_eq!(bad_ct.status(), reqwest::StatusCode::UNSUPPORTED_MEDIA_TYPE);

    let notif = client
        .post(&url)
        .header("Authorization", &auth)
        .header("Content-Type", "application/json")
        .body(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(notif.status(), reqwest::StatusCode::ACCEPTED);
    assert!(notif.bytes().await.unwrap().is_empty());

    server.shutdown().await.unwrap();

    let (disabled_server, disabled_auth, _tmp2) = start_mcp_server(false).await;
    let disabled_url = format!("http://127.0.0.1:{}/mcp", disabled_server.addr.port());
    let disabled_resp = client
        .post(&disabled_url)
        .header("Authorization", &disabled_auth)
        .header("Content-Type", "application/json")
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{}}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(disabled_resp.status(), reqwest::StatusCode::NOT_FOUND);

    disabled_server.shutdown().await.unwrap();
}
