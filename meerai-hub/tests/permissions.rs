use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use meerai_agents::{AgentCommand, AgentEvent};
use meerai_core::{ToolOutput, Toolset};
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    DecidePermissionRequest, HubCreateWorkspaceRequest, HubEngine, HubEngineConfig,
    HubManagerToolset, HubRuntimeConfig, HubWorkerToolset,
};
use meerai_policy::ApprovalMode;
use meerai_session::{SessionId, SessionSummary};
use meerai_store::{
    HubAgent, HubAgentCapabilities, HubDirAccess, HubDirGrant, HubMcpGrant, HubPermissionLevel,
    HubPermissionRequest, HubPermissionRequestStatus, HubSubagentGrant, HubToolGrant,
    HubToolProfile, Store,
};
use tempfile::TempDir;
use tokio::sync::mpsc;

struct DummyOpener {
    store: Store,
    next_id: Mutex<u64>,
    _handles: Mutex<
        Vec<(
            mpsc::UnboundedReceiver<AgentCommand>,
            mpsc::UnboundedSender<AgentEvent>,
        )>,
    >,
}

impl DummyOpener {
    fn new(store: Store) -> Self {
        Self {
            store,
            next_id: Mutex::new(1),
            _handles: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl SessionOpener for DummyOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        self._handles.lock().unwrap().push((cmd_rx, event_tx));
        Ok(OpenedSession {
            session_id: id.clone(),
            title: None,
            backend: Backend::Native,
            provider: "openai".to_string(),
            model: "gpt-5".to_string(),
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
        anyhow::bail!("create_session_at expected")
    }

    async fn create_session_at(&self, cwd: &Path) -> anyhow::Result<OpenedSession> {
        let seq = {
            let mut guard = self.next_id.lock().unwrap();
            let seq = *guard;
            *guard += 1;
            seq
        };
        let session_id = SessionId::from_raw(format!("perm-ses-{seq}"));
        let cwd_str = cwd.to_string_lossy().to_string();
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, 1, 1)",
                rusqlite::params![session_id.as_str(), cwd_str, cwd_str],
            )?;
            Ok(())
        })?;
        self.open_session(&session_id).await
    }

    async fn fork_session(
        &self,
        _id: &SessionId,
        _up_to: &meerai_agents::TurnId,
    ) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("fork unused")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(true)
    }
}

fn new_engine(dir: &Path, store: Store) -> HubEngine {
    let registry = SessionRegistry::new();
    let opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener::new(store.clone()));
    let secrets = Arc::new(meerai_client::secrets::MemorySecretStore::new());
    HubEngine::new(
        HubEngineConfig {
            config_dir: Some(dir.join("cfg")),
            data_dir: Some(dir.join("data")),
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                ..HubRuntimeConfig::default()
            },
        },
        store,
        opener,
        registry,
        secrets,
    )
    .expect("engine")
}

fn ok_text(output: ToolOutput) -> String {
    match output {
        ToolOutput::Text(text) => text,
        other => panic!("expected tool text output, got: {other:?}"),
    }
}

#[tokio::test]
async fn worker_permission_lifecycle_clamps_to_orchestrator_and_escalates_above_ceiling() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path().join("acme");
    let docs_dir = ws.join("docs");
    std::fs::create_dir_all(&docs_dir).unwrap();
    let ws_canon = std::fs::canonicalize(&ws)
        .unwrap()
        .to_string_lossy()
        .to_string();
    let docs_canon = std::fs::canonicalize(&docs_dir)
        .unwrap()
        .to_string_lossy()
        .to_string();

    let store = Store::open(tmp.path().join("hub.db")).unwrap();
    let engine = new_engine(tmp.path(), store.clone());
    let runner = Arc::clone(engine.runner());

    let _ws_dto = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "acme".into(),
            path: ws_canon.clone(),
            dirs: Vec::new(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            orchestrator_instructions: Some("Manage acme.".into()),
        })
        .unwrap();
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&ws_canon)
        .unwrap()
        .expect("orchestrator");

    runner
        .update_agent(
            &orch.id,
            meerai_hub::UpdateAgentRequest {
                capabilities: Some(Some(HubAgentCapabilities {
                    mcp_servers: vec![HubMcpGrant {
                        server: "github".into(),
                        permission: HubPermissionLevel::Ask,
                    }],
                    working_dirs: vec![HubDirGrant {
                        path: ws_canon.clone(),
                        permission: HubDirAccess::ReadWrite,
                    }],
                    subagents: vec![
                        HubSubagentGrant {
                            agent_type: "explore".into(),
                            permission: HubPermissionLevel::Allow,
                        },
                        HubSubagentGrant {
                            agent_type: "general".into(),
                            permission: HubPermissionLevel::Ask,
                        },
                    ],
                    tools: vec![
                        HubToolGrant {
                            tool: "code-read_file".into(),
                            permission: HubPermissionLevel::Allow,
                        },
                        HubToolGrant {
                            tool: "code-edit_file".into(),
                            permission: HubPermissionLevel::Ask,
                        },
                    ],
                })),
                ..Default::default()
            },
        )
        .unwrap();

    let orch_tools = HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());

    let create_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "acme-doc-bot",
                "tool_profile": "full",
                "approval_mode": "auto",
                "capabilities": {
                    "mcp_servers": [
                        { "server": "github", "permission": "allow" },
                        { "server": "stripe", "permission": "allow" }
                    ],
                    "working_dirs": [
                        { "path": docs_canon, "permission": "read" }
                    ],
                    "subagents": [
                        { "agent_type": "explore", "permission": "allow" },
                        { "agent_type": "general", "permission": "allow" }
                    ],
                    "tools": [
                        { "tool": "code-read_file", "permission": "allow" },
                        { "tool": "code-edit_file", "permission": "allow" }
                    ]
                }
            })
            .to_string(),
        )
        .await
        .unwrap();
    let worker: HubAgent = serde_json::from_str(&ok_text(create_out)).unwrap();
    assert_eq!(worker.approval_mode, "auto");
    let w_caps = worker.capabilities.expect("clamped capabilities");
    assert_eq!(
        w_caps
            .mcp_servers
            .iter()
            .find(|g| g.server == "github")
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "worker github MCP must clamp to orchestrator's ask ceiling"
    );
    assert_eq!(
        w_caps
            .mcp_servers
            .iter()
            .find(|g| g.server == "stripe")
            .map(|g| g.permission),
        Some(HubPermissionLevel::Deny),
        "ungranted MCP server must clamp to deny"
    );
    assert_eq!(
        w_caps
            .subagents
            .iter()
            .find(|g| g.agent_type == "general")
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "worker subagent permission must clamp to orchestrator ceiling"
    );
    assert_eq!(
        w_caps
            .tools
            .iter()
            .find(|g| g.tool == "code-edit_file")
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "worker tool permission must clamp to orchestrator ceiling"
    );

    let worker_tools = HubWorkerToolset::new(Arc::clone(&runner), worker.id.clone(), None);

    let req1_out = worker_tools
        .invoke(
            "hub-request_permission",
            &serde_json::json!({
                "kind": "working_dir",
                "target": docs_canon,
                "level": "read_write",
                "reason": "Need to update docs/architecture.md"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let req1: HubPermissionRequest = serde_json::from_str(&ok_text(req1_out)).unwrap();
    assert_eq!(req1.status, HubPermissionRequestStatus::PendingOrchestrator);

    let list_out = orch_tools
        .invoke(
            "hub-list_permission_requests",
            r#"{"status":"pending_orchestrator"}"#,
        )
        .await
        .unwrap();
    let pending: Vec<HubPermissionRequest> = serde_json::from_str(&ok_text(list_out)).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, req1.id);

    let grant_out = orch_tools
        .invoke(
            "hub-decide_permission_request",
            &serde_json::json!({
                "request_id": req1.id,
                "decision": "grant",
                "note": "Approved for docs updates"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let granted: HubPermissionRequest = serde_json::from_str(&ok_text(grant_out)).unwrap();
    assert_eq!(granted.status, HubPermissionRequestStatus::Approved);

    let refreshed_worker = store.hub().get_agent(&worker.id).unwrap().unwrap();
    let refreshed_caps = refreshed_worker.capabilities.unwrap();
    assert_eq!(
        refreshed_caps
            .working_dirs
            .iter()
            .find(|g| g.path == docs_canon)
            .map(|g| g.permission),
        Some(HubDirAccess::ReadWrite)
    );

    let req2_out = worker_tools
        .invoke(
            "hub-request_permission",
            &serde_json::json!({
                "kind": "mcp",
                "target": "linear",
                "level": "ask",
                "reason": "Need Linear MCP to file issues"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let req2: HubPermissionRequest = serde_json::from_str(&ok_text(req2_out)).unwrap();

    let refused = orch_tools
        .invoke(
            "hub-decide_permission_request",
            &serde_json::json!({
                "request_id": req2.id,
                "decision": "grant"
            })
            .to_string(),
        )
        .await;
    assert!(
        refused.is_err(),
        "orchestrator must not grant MCP server above its own ceiling"
    );

    let esc_out = orch_tools
        .invoke(
            "hub-decide_permission_request",
            &serde_json::json!({
                "request_id": req2.id,
                "decision": "ask_user",
                "note": "Exceeds orchestrator MCP ceiling; asking operator"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let escalated: HubPermissionRequest = serde_json::from_str(&ok_text(esc_out)).unwrap();
    assert_eq!(escalated.status, HubPermissionRequestStatus::Escalated);

    let approved = runner
        .decide_permission_request_as_operator(
            &req2.id,
            DecidePermissionRequest {
                approve: true,
                granted_level: None,
                note: Some("Operator approved Linear MCP".into()),
                resume_worker: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(approved.status, HubPermissionRequestStatus::Approved);

    let orch_after = store.hub().get_agent(&orch.id).unwrap().unwrap();
    let worker_after = store.hub().get_agent(&worker.id).unwrap().unwrap();
    assert_eq!(
        orch_after
            .capabilities
            .as_ref()
            .and_then(|c| c.mcp_servers.iter().find(|g| g.server == "linear"))
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "operator approval must widen orchestrator ceiling so worker <= orchestrator holds"
    );
    assert_eq!(
        worker_after
            .capabilities
            .as_ref()
            .and_then(|c| c.mcp_servers.iter().find(|g| g.server == "linear"))
            .map(|g| g.permission),
        Some(HubPermissionLevel::Ask),
        "operator approval must grant requested capability to worker"
    );

    let _ = HubToolProfile::Readonly;
    engine.shutdown();
}
