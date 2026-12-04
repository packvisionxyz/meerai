use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use meerai_agents::{AgentCommand, AgentEvent};
use meerai_core::{EffectClass, ToolOutput, Toolset};
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    CheckpointDiff, CheckpointRestoreReport, CheckpointSummary, HubCreateWorkspaceRequest,
    HubEngine, HubEngineConfig, HubManagerToolset, HubRuntimeConfig,
};
use meerai_policy::ApprovalMode;
use meerai_session::{SessionId, SessionSummary};
use meerai_store::{HubAgentRole, HubRunOrigin, HubRunState, NewHubRun, Store};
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
        let session_id = SessionId::from_raw(format!("chk-ses-{seq}"));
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

fn parse_tool_json<T: serde::de::DeserializeOwned>(out: ToolOutput) -> T {
    let ToolOutput::Text(text) = out else {
        panic!("expected text output");
    };
    serde_json::from_str(&text).expect("valid json tool output")
}

#[tokio::test]
async fn orchestrator_checkpoint_tools_enforce_role_and_running_worker_guard() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("acme");
    fs::create_dir_all(&ws).unwrap();
    fs::write(ws.join("draft.txt"), "baseline\n").unwrap();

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
            orchestrator_instructions: Some("Manage workspace cleanly.".into()),
        })
        .unwrap();

    let agents = store.hub().list_agents(Some(&created.workspace)).unwrap();
    let orch = agents
        .iter()
        .find(|a| a.role == HubAgentRole::Orchestrator)
        .unwrap()
        .clone();
    let worker = runner
        .seed_starter_workers(&created.workspace, None, None)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();

    let orch_tools = HubManagerToolset::new(Arc::clone(runner), orch.id.clone());
    assert!(orch_tools.contain("hub-checkpoint_create"));
    assert!(orch_tools.contain("hub-checkpoint_list"));
    assert!(orch_tools.contain("hub-checkpoint_diff"));
    assert!(orch_tools.contain("hub-checkpoint_restore"));
    assert_eq!(
        orch_tools.effect_of("hub-checkpoint_list"),
        EffectClass::Read
    );
    assert_eq!(
        orch_tools.effect_of("hub-checkpoint_diff"),
        EffectClass::Read
    );
    assert_eq!(
        orch_tools.effect_of("hub-checkpoint_create"),
        EffectClass::Write
    );
    assert_eq!(
        orch_tools.effect_of("hub-checkpoint_restore"),
        EffectClass::Write
    );

    let worker_tools = HubManagerToolset::new(Arc::clone(runner), worker.id.clone());
    let denied = worker_tools
        .invoke(
            "hub-checkpoint_create",
            &serde_json::json!({ "label": "unauthorized" }).to_string(),
        )
        .await
        .unwrap_err();
    assert!(denied.to_string().contains("403 forbidden"));

    let cp: CheckpointSummary = parse_tool_json(
        orch_tools
            .invoke(
                "hub-checkpoint_create",
                &serde_json::json!({
                    "label": "before copy edits",
                    "reason": "safe restore point"
                })
                .to_string(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(cp.label, "before copy edits");
    assert_eq!(cp.created_by, orch.name);

    let list: Vec<CheckpointSummary> =
        parse_tool_json(orch_tools.invoke("hub-checkpoint_list", "").await.unwrap());
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, cp.id);

    fs::write(ws.join("draft.txt"), "broken rewrite\n").unwrap();

    let diff: CheckpointDiff = parse_tool_json(
        orch_tools
            .invoke(
                "hub-checkpoint_diff",
                &serde_json::json!({
                    "from": cp.id,
                    "include_patch": true
                })
                .to_string(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(diff.files_changed, 1);
    assert!(
        diff.patch
            .as_deref()
            .unwrap_or("")
            .contains("+broken rewrite")
    );

    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('ses-active-worker', ?1, ?1, 1, 1)",
                rusqlite::params![created.workspace],
            )?;
            Ok(())
        })
        .unwrap();
    store
        .hub()
        .create_run(&NewHubRun {
            agent_id: worker.id.clone(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            session_id: "ses-active-worker".to_string(),
            prompt: "writing files".to_string(),
            origin: HubRunOrigin::Manual,
            state: HubRunState::Running,
        })
        .unwrap();

    let blocked = orch_tools
        .invoke(
            "hub-checkpoint_restore",
            &serde_json::json!({ "checkpoint_id": cp.id }).to_string(),
        )
        .await
        .unwrap_err();
    assert!(
        blocked.to_string().contains("still running")
            || blocked.to_string().contains("are running")
    );

    let restored: CheckpointRestoreReport = parse_tool_json(
        orch_tools
            .invoke(
                "hub-checkpoint_restore",
                &serde_json::json!({
                    "checkpoint_id": cp.id,
                    "force": true,
                    "reason": "operator confirmed override"
                })
                .to_string(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(restored.restored_to.id, cp.id);
    assert_eq!(
        fs::read_to_string(ws.join("draft.txt")).unwrap(),
        "baseline\n"
    );

    engine.shutdown();
}
