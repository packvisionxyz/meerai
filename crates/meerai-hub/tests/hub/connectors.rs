use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meerai_agents::{
    AgentCommand, AgentEvent, ApprovalRequest, QuestionRequest, TurnEndReason, TurnId,
};
use meerai_core::{ApprovalPreview, EffectClass, Toolset};
use meerai_hub::connector::{
    ConnectorActionDecision, ConnectorActionEndpoint, ConnectorActionSpec, ConnectorConfigSpec,
    ConnectorCursorAdvance, ConnectorCursorSource, ConnectorCursorSpec, ConnectorInboundSpec,
    ConnectorManifest, ConnectorNotifyKind, ConnectorOutboundSpec, ConnectorPanelKind,
    ConnectorPanelRow, ConnectorPanelTone, ConnectorPollSpec, ConnectorProtocol,
    ConnectorReplyMode, ConnectorRestartPolicy, ConnectorSecretSpec, ConnectorSelectOption,
    ConnectorSenderPolicy, ConnectorServerSpec, ConnectorTransport, ConnectorUiSpec,
};
use meerai_hub::connector_server::ConnectorServerState;
use meerai_hub::{
    ConnectorActionRequest, ConnectorActionResponse, CreateAgentRequest,
    DeleteWorkspaceConnectorRequest, HubManagerToolset, InstallWorkspaceConnectorPackRequest,
    ProvideHubEnvRequest, SaveWorkspaceConnectorRequest, TestWorkspaceConnectorRequest,
    TrustWorkspaceConnectorRequest,
};
use meerai_session::{
    ApprovalKind, ContentBlock, QuestionOption, QuestionPrompt, RequestId, SessionEvent,
    StreamDigest, Usage,
};
use meerai_store::{
    HubAgentRole, HubAuditActorKind, HubAuditQuery, HubConnectorItemStatus, HubNotifyMode,
    HubParkedReason, HubRunState, HubToolProfile, HubWorkspaceIsolation, Store,
};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::common::{
    FakeOpener, default_runtime, next_cmd, register_ws, start_engine, tool_json,
    wait_for_run_state, wait_for_worker,
};

fn setup() -> (
    TempDir,
    std::path::PathBuf,
    meerai_hub::HubEngine,
    meerai_store::HubAgent,
    Arc<FakeOpener>,
    Store,
) {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-connectors");
    std::fs::create_dir_all(&ws).unwrap();
    let ws = ws.canonicalize().unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        &dir.path().join("data"),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );
    let orch = register_ws(&engine, &ws, "orchestrator")
        .orchestrator
        .expect("orchestrator created");
    (dir, ws, engine, orch, opener, store)
}

#[derive(Clone, Debug)]
struct RecordedHttpRequest {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
    body: String,
}

type MockResponder =
    Arc<dyn Fn(&RecordedHttpRequest) -> (u16, String, Vec<(String, String)>) + Send + Sync>;

async fn start_mock_http_server(
    responder: MockResponder,
) -> (String, Arc<Mutex<Vec<RecordedHttpRequest>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let recorded_clone = Arc::clone(&recorded);
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let responder = Arc::clone(&responder);
            let recorded = Arc::clone(&recorded_clone);
            tokio::spawn(async move {
                let Some(req) = read_http_request(&mut stream).await else {
                    return;
                };
                recorded.lock().unwrap().push(req.clone());
                let (status, body, extra_headers) = responder(&req);
                let reason = match status {
                    200 => "OK",
                    202 => "Accepted",
                    204 => "No Content",
                    401 => "Unauthorized",
                    404 => "Not Found",
                    _ => "OK",
                };
                let mut resp = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    body.len()
                );
                for (k, v) in extra_headers {
                    resp.push_str(&format!("{k}: {v}\r\n"));
                }
                resp.push_str("\r\n");
                resp.push_str(&body);
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    (format!("http://127.0.0.1:{}", addr.port()), recorded)
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> Option<RecordedHttpRequest> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 2048];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }
    let header_text = String::from_utf8_lossy(&buf[..header_end - 4]);
    let mut lines = header_text.split("\r\n");
    let req_line = lines.next()?;
    let mut req_parts = req_line.split_whitespace();
    let method = req_parts.next()?.to_string();
    let target = req_parts.next()?.to_string();
    let mut headers = BTreeMap::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let key = name.trim().to_ascii_lowercase();
            let val = value.trim().to_string();
            if key == "content-length" {
                content_length = val.parse().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }
    while buf.len() < header_end + content_length {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body_end = (header_end + content_length).min(buf.len());
    let body = String::from_utf8_lossy(&buf[header_end..body_end]).to_string();
    Some(RecordedHttpRequest {
        method,
        target,
        headers,
        body,
    })
}

async fn wait_until<F>(mut cond: F)
where
    F: FnMut() -> bool,
{
    for _ in 0..120 {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("condition timed out");
}

async fn shutdown_engine(engine: &meerai_hub::HubEngine) {
    assert!(
        tokio::time::timeout(Duration::from_secs(15), engine.shutdown_wait())
            .await
            .expect("hub engine shutdown timed out")
    );
}

#[tokio::test]
async fn orchestrator_reads_schema_and_creates_custom_connector_without_template() {
    let (_dir, ws, engine, orch, _opener, store) = setup();
    let runner = engine.runner();
    let toolset = HubManagerToolset::new(Arc::clone(runner), orch.id.clone());

    let schema_out = toolset.invoke("hub-connector_schema", "{}").await.unwrap();
    let schema_json: serde_json::Value = tool_json(schema_out);
    assert!(schema_json.get("manifest_schema").is_some());
    assert!(schema_json.get("hub_v1").is_some());
    assert!(schema_json.get("http_placeholders").is_some());

    let manifest = serde_json::json!({
        "id": "discord-bridge",
        "title": "Discord Bridge",
        "description": "Generic channel connector for Discord",
        "transport": "poll",
        "protocol": "hub_v1",
        "base_url": "http://127.0.0.1:9999",
        "secrets": [
            {"key": "DISCORD_BOT_TOKEN", "description": "Bot token", "is_secret": true}
        ],
        "config": [
            {"key": "allowed_senders", "label": "Allowed senders", "default": "user-1"}
        ],
        "inbound": {
            "sender_policy": "allowlist",
            "allowed_senders_config": "allowed_senders"
        },
        "outbound": {
            "notify": ["approval", "reply"]
        }
    });
    let args = serde_json::json!({ "manifest": manifest }).to_string();
    let out = toolset.invoke("hub-connector_create", &args).await.unwrap();
    let list: serde_json::Value = tool_json(out);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert!(ws.join(".meerai/connectors/discord-bridge.yml").is_file());

    let connectors = runner.workspace_connectors(&ws.to_string_lossy());
    assert_eq!(connectors.len(), 1);
    assert_eq!(connectors[0].id, "discord-bridge");
    assert_eq!(connectors[0].protocol, ConnectorProtocol::HubV1);
    assert_eq!(connectors[0].transport, ConnectorTransport::Poll);
    assert_eq!(
        connectors[0].trust_state,
        meerai_hub::TrustState::NeedsTrust
    );

    let audit_entries = store
        .hub_audit()
        .list(&HubAuditQuery {
            workspace: Some(ws.to_string_lossy().to_string()),
            action: Some("connector.create".to_string()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(audit_entries.len(), 1);
    assert_eq!(audit_entries[0].actor_kind, HubAuditActorKind::Orchestrator);
    assert_eq!(audit_entries[0].actor_id.as_deref(), Some(orch.id.as_str()));
    engine.shutdown();
}

#[tokio::test]
async fn per_connector_trust_isolation_on_save_and_delete() {
    let (_dir, ws, engine, _orch, _opener, store) = setup();
    let runner = engine.runner();
    let ws_str = ws.to_string_lossy().to_string();

    let make_push = |id: &str, secret: &str| ConnectorManifest {
        id: id.to_string(),
        title: id.to_string(),
        description: String::new(),
        enabled: false,
        pack: None,
        transport: ConnectorTransport::Push,
        protocol: ConnectorProtocol::Http,
        base_url: Some("https://example.com".to_string()),
        server: None,
        auth: None,
        secrets: vec![ConnectorSecretSpec {
            key: secret.to_string(),
            description: "Token".to_string(),
            is_secret: true,
        }],
        config: vec![ConnectorConfigSpec {
            key: "channel".to_string(),
            label: "Channel".to_string(),
            default: "general".to_string(),
            description: String::new(),
            placeholder: String::new(),
        }],
        poll: None,
        inbound: ConnectorInboundSpec::default(),
        outbound: ConnectorOutboundSpec {
            notify: vec![ConnectorNotifyKind::FailedRun],
            path: Some("/send".to_string()),
            body: Some(r#"{"text":"{text}"}"#.to_string()),
            ..Default::default()
        },
        ui: ConnectorUiSpec::default(),
    };

    meerai_hub::connector::save_workspace_connector(&ws, &make_push("alpha", "ALPHA_TOK")).unwrap();
    meerai_hub::connector::save_workspace_connector(&ws, &make_push("beta", "BETA_TOK")).unwrap();
    meerai_hub::connector::save_workspace_connector(&ws, &make_push("gamma", "GAMMA_TOK")).unwrap();

    let catalog = runner
        .trust_workspace_connector(TrustWorkspaceConnectorRequest {
            workspace: ws_str.clone(),
            id: "alpha".to_string(),
        })
        .await
        .unwrap();
    let state_of = |cat: &meerai_hub::WorkspaceCatalogDto, id: &str| {
        cat.connectors
            .iter()
            .find(|c| c.id == id)
            .unwrap()
            .trust_state
    };
    assert_eq!(state_of(&catalog, "alpha"), meerai_hub::TrustState::Trusted);
    assert_eq!(
        state_of(&catalog, "beta"),
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        state_of(&catalog, "gamma"),
        meerai_hub::TrustState::NeedsTrust
    );

    let after_save = runner
        .save_workspace_connector(SaveWorkspaceConnectorRequest {
            workspace: ws_str.clone(),
            id: "alpha".to_string(),
            enabled: Some(true),
            config: Some(
                [("channel".to_string(), "ops".to_string())]
                    .into_iter()
                    .collect(),
            ),
            secrets: Some(
                [("ALPHA_TOK".to_string(), "sec-alpha".to_string())]
                    .into_iter()
                    .collect(),
            ),
        })
        .await
        .unwrap();
    assert_eq!(
        state_of(&after_save, "alpha"),
        meerai_hub::TrustState::Trusted
    );
    assert_eq!(
        state_of(&after_save, "beta"),
        meerai_hub::TrustState::NeedsTrust
    );

    let env_requests = store.hub().list_env_requests(Some(&ws_str), None).unwrap();
    assert!(
        !env_requests
            .iter()
            .any(|r| r.key == "BETA_TOK" || r.key == "GAMMA_TOK"),
        "untrusted connectors must not create env requests: {env_requests:?}"
    );

    let after_del = runner
        .delete_workspace_connector(DeleteWorkspaceConnectorRequest {
            workspace: ws_str.clone(),
            id: "alpha".to_string(),
        })
        .await
        .unwrap();
    assert_eq!(
        state_of(&after_del, "beta"),
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        state_of(&after_del, "gamma"),
        meerai_hub::TrustState::NeedsTrust
    );
    engine.shutdown();
}

fn write_health_server_script(
    path: &std::path::Path,
    state_file: &std::path::Path,
    history_file: Option<&std::path::Path>,
) {
    let history_block = match history_file {
        Some(h) => format!(
            r#"
HISTORY_FILE = {h:?}
if os.path.exists(HISTORY_FILE):
    with open(HISTORY_FILE, "r") as hf:
        lines = [line.strip() for line in hf.readlines() if line.strip()]
    if lines:
        prev_pid = int(lines[-1])
        try:
            os.kill(prev_pid, 0)
            sys.stderr.write(f"previous pid {{prev_pid}} still alive\n")
            sys.exit(2)
        except ProcessLookupError:
            pass
with open(HISTORY_FILE, "a") as hf:
    hf.write(f"{{os.getpid()}}\n")
"#,
            h = h.to_string_lossy().to_string()
        ),
        None => String::new(),
    };
    let script = format!(
        r#"import json, os, signal, sys
from http.server import BaseHTTPRequestHandler, HTTPServer

TOKEN = os.environ["MEERAI_CONNECTOR_TOKEN"]
{history_block}
class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass
    def do_GET(self):
        if self.headers.get("Authorization") != f"Bearer {{TOKEN}}":
            self.send_response(401)
            self.end_headers()
            return
        if self.path == "/health":
            payload = json.dumps({{"ok": True, "protocol": "hub_v1", "ready": True}}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
            return
        self.send_response(404)
        self.end_headers()

host = os.environ["MEERAI_CONNECTOR_HOST"]
port = int(os.environ["MEERAI_CONNECTOR_PORT"])
srv = HTTPServer((host, port), Handler)

def handle_term(_signum, _frame):
    sys.exit(0)

signal.signal(signal.SIGTERM, handle_term)
with open({state:?}, "w") as f:
    f.write(f"{{os.getpid()}}\n{{port}}\n")
srv.serve_forever()
"#,
        state = state_file.to_string_lossy().to_string()
    );
    std::fs::write(path, script).unwrap();
}

#[cfg(unix)]
fn pid_is_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(not(unix))]
fn pid_is_alive(_pid: u32) -> bool {
    false
}

fn read_pid_and_port(path: &std::path::Path) -> Option<(u32, u16)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut lines = raw.lines();
    let pid: u32 = lines.next()?.trim().parse().ok()?;
    let port: u16 = lines.next()?.trim().parse().ok()?;
    Some((pid, port))
}
