use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use meerai_agents::{AgentCommand, AgentEvent};
use meerai_core::Toolset;
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    HubCreateWorkspaceRequest, HubEngine, HubEngineConfig, HubManagerToolset, HubRuntimeConfig,
    HubSseEvent,
};
use meerai_policy::ApprovalMode;
use meerai_session::{SessionId, SessionSummary};
use meerai_store::{HubAgent, HubAgentRole, HubToolProfile, Store};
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
        let session_id = SessionId::from_raw(format!("starter-ses-{seq}"));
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
    let secrets = Arc::new(meerai_common::secrets::MemorySecretStore::new());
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

#[tokio::test]
async fn orchestrator_can_reuse_update_and_spawn_from_starter_templates() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("acme");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let engine = new_engine(dir.path(), store.clone());
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "acme".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: Some("Run the workspace.".into()),
        })
        .unwrap();

    let agents = store.hub().list_agents(Some(&created.workspace)).unwrap();
    assert_eq!(
        agents.len(),
        1,
        "workspace creation must only create the orchestrator (workers are created on demand)"
    );
    let orch = agents
        .iter()
        .find(|a| a.role == HubAgentRole::Orchestrator)
        .unwrap()
        .clone();

    let mut sse_rx = engine.subscribe_events();
    let toolset = HubManagerToolset::new(Arc::clone(runner), orch.id.clone());

    let seeded_explorer_out = toolset
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "acme-explorer",
                "template": "explorer"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(explorer_json) = seeded_explorer_out else {
        panic!("expected text output");
    };
    let explorer: HubAgent = serde_json::from_str(&explorer_json).unwrap();
    assert_eq!(explorer.tool_profile, HubToolProfile::Readonly);
    assert_eq!(explorer.approval_mode, "plan");
    let sse = sse_rx.try_recv().expect("AgentUpdated SSE emitted");
    assert!(matches!(sse, HubSseEvent::AgentUpdated { agent } if agent.id == explorer.id));

    let updated_out = toolset
        .invoke(
            "hub-agent_update",
            &serde_json::json!({
                "agent_id": explorer.id,
                "instructions": "Focus on API routes first.",
                "provider": null,
                "model": null
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(updated_json) = updated_out else {
        panic!("expected text output");
    };
    let updated_explorer: HubAgent = serde_json::from_str(&updated_json).unwrap();
    assert_eq!(
        updated_explorer.instructions.as_deref(),
        Some("Focus on API routes first.")
    );
    assert_eq!(updated_explorer.provider, None);
    assert_eq!(updated_explorer.model, None);

    let sse = sse_rx.try_recv().expect("AgentUpdated SSE emitted");
    assert!(matches!(sse, HubSseEvent::AgentUpdated { agent } if agent.id == explorer.id));

    let suggest_out = toolset
        .invoke(
            "hub-suggest_tool",
            &serde_json::json!({
                "tools": ["nodejs", "uv", "nvm", "browse", "coding"],
                "reason": "Workspace needs JS/Python tooling, browser MCP, and a coding strategy",
                "notify_user": true
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(suggest_json) = suggest_out else {
        panic!("expected text output");
    };
    let suggest_val: serde_json::Value = serde_json::from_str(&suggest_json).unwrap();
    assert_eq!(suggest_val["notified"], true);
    assert!(
        suggest_val["user_message"]
            .as_str()
            .unwrap()
            .contains("https://github.com/anomalyco/browse")
    );
    assert!(
        suggest_val["coding_question_hint"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap().contains("agy"))
    );
    assert!(
        runner
            .list_notifications()
            .iter()
            .any(|n| n.agent_id == orch.id && n.summary.contains("browser MCP"))
    );
    let mut saw_notif_sse = false;
    while let Ok(ev) = sse_rx.try_recv() {
        if matches!(ev, HubSseEvent::NotificationAdded { .. }) {
            saw_notif_sse = true;
            break;
        }
    }
    assert!(saw_notif_sse, "NotificationAdded SSE emitted");

    let spawned_out = toolset
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "mcp-integrator",
                "template": "integrator",
                "instructions": "Set up the GitHub MCP server."
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(spawned_json) = spawned_out else {
        panic!("expected text output");
    };
    let spawned: HubAgent = serde_json::from_str(&spawned_json).unwrap();
    assert_eq!(spawned.name, "mcp-integrator");
    assert_eq!(spawned.tool_profile, HubToolProfile::Full);
    assert_eq!(spawned.approval_mode, "ask");
    let spawned_inst = spawned.instructions.as_deref().unwrap_or_default();
    assert!(spawned_inst.contains("Integrator worker"));
    assert!(spawned_inst.contains("Set up the GitHub MCP server."));

    let bad_err = toolset
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "bad-tpl",
                "template": "nonexistent"
            })
            .to_string(),
        )
        .await
        .unwrap_err();
    assert!(bad_err.to_string().contains("unknown worker template"));

    let assign_out = toolset
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "name": "security-reviewer",
                "template": "reviewer",
                "prompt": "Review auth checks"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(assign_json) = assign_out else {
        panic!("expected text output");
    };
    let assign_val: serde_json::Value = serde_json::from_str(&assign_json).unwrap();
    let assigned_id = assign_val["agent_id"].as_str().unwrap();
    let assigned = store.hub().get_agent(assigned_id).unwrap().unwrap();
    assert_eq!(assigned.name, "security-reviewer");
    assert_eq!(assigned.tool_profile, HubToolProfile::Readonly);
    assert_eq!(assigned.approval_mode, "plan");

    let support_out = toolset
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "tier1-support",
                "template": "support",
                "cost_window": "daily"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(support_json) = support_out else {
        panic!("expected text output");
    };
    let support: HubAgent = serde_json::from_str(&support_json).unwrap();
    assert_eq!(support.tool_profile, HubToolProfile::Support);
    assert_eq!(support.approval_mode, "ask");
    assert_eq!(support.cost_window, meerai_store::HubCostWindow::Daily);

    let content_out = toolset
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "name": "editorial-writer",
                "template": "content",
                "cost_window": "monthly",
                "prompt": "Draft release notes"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(content_json) = content_out else {
        panic!("expected text output");
    };
    let content_val: serde_json::Value = serde_json::from_str(&content_json).unwrap();
    let content_id = content_val["agent_id"].as_str().unwrap();
    let content_agent = store.hub().get_agent(content_id).unwrap().unwrap();
    assert_eq!(content_agent.tool_profile, HubToolProfile::Content);
    assert_eq!(
        content_agent.cost_window,
        meerai_store::HubCostWindow::Monthly
    );

    engine.shutdown();
}
