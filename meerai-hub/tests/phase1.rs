use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use meerai_agents::{
    AgentCommand, AgentEvent, ItemDelta, ItemId, SessionItem, TurnEndReason, TurnId,
};
use meerai_common::secrets::MemorySecretStore;
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    HubEngine, HubEngineConfig, HubRuntimeConfig, RegisterWorkspaceRequest, TrustState,
};
use meerai_policy::ApprovalMode;
use meerai_session::{SessionId, SessionSummary};
use meerai_store::{HubRunState, Store};
use tempfile::TempDir;
use tokio::sync::mpsc;

struct FakeWorkerHandle {
    session_id: SessionId,
    cmd_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AgentCommand>>>,
    event_tx: mpsc::UnboundedSender<AgentEvent>,
}

struct FakeOpener {
    store: Store,
    next_id: Mutex<u64>,
    workers: Mutex<Vec<FakeWorkerHandle>>,
}

impl FakeOpener {
    fn new(store: Store) -> Self {
        Self {
            store,
            next_id: Mutex::new(1),
            workers: Mutex::new(Vec::new()),
        }
    }

    fn take_last_worker(&self) -> Option<FakeWorkerHandle> {
        self.workers.lock().unwrap().pop()
    }
}

#[async_trait]
impl SessionOpener for FakeOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("open_session not needed for {id}")
    }

    async fn create_session(&self) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("create_session_at expected")
    }

    async fn create_session_at(&self, cwd: &Path) -> anyhow::Result<OpenedSession> {
        assert!(cwd.is_dir(), "{cwd:?} must be a directory");
        let mut guard = self.next_id.lock().unwrap();
        let seq = *guard;
        *guard += 1;
        let session_id = SessionId::from_raw(format!("hub-ses-{seq}"));
        let cwd_str = cwd.to_string_lossy().to_string();
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, 1, 1)",
                rusqlite::params![session_id.as_str(), cwd_str, cwd_str],
            )?;
            Ok(())
        })?;
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        self.workers.lock().unwrap().push(FakeWorkerHandle {
            session_id: session_id.clone(),
            cmd_rx: Arc::new(tokio::sync::Mutex::new(cmd_rx)),
            event_tx,
        });
        Ok(OpenedSession {
            session_id,
            title: None,
            backend: Backend::Native,
            provider: "openai".to_string(),
            model: "gpt-4o".to_string(),
            approval_mode: ApprovalMode::Ask,
            transient: false,
            effort: None,
            temperature: None,
            events: Vec::new(),
            cmd_tx,
            event_rx,
        })
    }

    async fn fork_session(&self, id: &SessionId, _turn: &TurnId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("fork_session not needed for {id}")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }
}

fn new_engine(dir: &Path, store: Store, opener: Arc<FakeOpener>) -> HubEngine {
    HubEngine::new(
        HubEngineConfig {
            config_dir: None,
            data_dir: Some(dir.to_path_buf()),
            runtime: HubRuntimeConfig::default(),
        },
        store,
        opener,
        SessionRegistry::new(),
        Arc::new(MemorySecretStore::new()),
    )
    .unwrap()
}

#[tokio::test]
async fn ac_1_1_empty_start_lists_no_workspaces() {
    let dir = TempDir::new().unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store, opener);

    assert!(engine.runner().list_workspaces().unwrap().is_empty());
    assert!(engine.shutdown());
}

#[tokio::test]
async fn ac_1_2_and_1_3_manual_run_moves_to_done_and_exposes_live_events() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-a");
    std::fs::create_dir_all(&ws).unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), opener.clone());
    let runner = engine.runner();

    let ws_dto = runner
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: Some("acme-secretary".into()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();
    let orch = ws_dto.orchestrator.unwrap();

    let run = runner
        .run_manual(&orch.id, "Check daily sales".to_string())
        .await
        .unwrap();
    let session_id = run.session_id.clone();
    assert!(matches!(
        run.state,
        HubRunState::Queued | HubRunState::Running
    ));

    let worker = opener.take_last_worker().unwrap();
    assert_eq!(worker.session_id.as_str(), session_id);
    let cmd = worker.cmd_rx.lock().await.recv().await.unwrap();
    assert!(matches!(cmd, AgentCommand::SubmitPrompt(ref p) if p == "Check daily sales"));

    let mut is_running = false;
    for _ in 0..40 {
        let runs = store.hub().list_runs(None, None, 50).unwrap();
        if runs[0].state == HubRunState::Running {
            is_running = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(is_running, "run did not transition to Running");

    let turn_id = TurnId::from("turn-1");
    let item_id = ItemId::from("item-1");
    worker
        .event_tx
        .send(AgentEvent::TurnStarted {
            turn_id: turn_id.clone(),
            model: "gpt-4o".into(),
        })
        .unwrap();
    worker
        .event_tx
        .send(AgentEvent::ItemStarted {
            item: SessionItem::AgentMessage {
                id: item_id.clone(),
                text: String::new(),
            },
        })
        .unwrap();
    worker
        .event_tx
        .send(AgentEvent::ItemDelta {
            item_id: item_id.clone(),
            delta: ItemDelta::AgentText("Sales up 12%".into()),
        })
        .unwrap();

    let runs = store.hub().list_runs(None, None, 50).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].state, HubRunState::Running);

    let session_view = runner
        .session_events(&session_id, None, None)
        .await
        .unwrap();
    assert!(session_view.live);
    assert!(
        session_view.streaming_text.contains("Sales up 12%") || !session_view.entries.is_empty()
    );

    worker
        .event_tx
        .send(AgentEvent::ItemCompleted {
            item: SessionItem::AgentMessage {
                id: item_id,
                text: "Sales up 12%".into(),
            },
        })
        .unwrap();
    worker
        .event_tx
        .send(AgentEvent::TurnCompleted {
            turn_id,
            reason: TurnEndReason::Completed,
        })
        .unwrap();

    let mut settled = false;
    for _ in 0..40 {
        let runs = store.hub().list_runs(None, None, 50).unwrap();
        if runs[0].state == HubRunState::Done {
            settled = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(settled, "run did not transition to Done");

    let threads = store.hub().list_agent_threads(&orch.id).unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].session_id, session_id);

    engine.shutdown();
}

#[tokio::test]
async fn ac_1_4_multi_workspace_and_untrusted_discovery() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("company-a");
    let ws_b = dir.path().join("company-b");
    std::fs::create_dir_all(ws_a.join(".meerai")).unwrap();
    std::fs::create_dir_all(ws_b.join(".meerai")).unwrap();
    std::fs::write(ws_b.join(".mcp.json"), r#"{"mcpServers":{}}"#).unwrap();
    std::fs::write(ws_b.join(".meerai/hub.yml"), "orchestrator: sec\n").unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), opener);
    let runner = engine.runner();

    for (ws, name) in [(&ws_a, "sec-a"), (&ws_b, "sec-b")] {
        runner
            .register_workspace(RegisterWorkspaceRequest {
                path: ws.to_string_lossy().to_string(),
                orchestrator_name: Some(name.into()),
                create_orchestrator: true,
                model: None,
                provider: None,
            })
            .unwrap();
    }

    let list = runner.list_workspaces().unwrap();
    assert_eq!(list.len(), 2);

    let canonical_b = meerai_hub::canonicalize_workspace(&ws_b).unwrap();
    let item_b = list.iter().find(|w| w.workspace == canonical_b).unwrap();
    assert_eq!(item_b.discovery.mcp_trust, TrustState::NeedsTrust);
    assert_eq!(item_b.discovery.hub_yml_trust, TrustState::NeedsTrust);

    let agents_a = store
        .hub()
        .list_agents(Some(&meerai_hub::canonicalize_workspace(&ws_a).unwrap()))
        .unwrap();
    assert_eq!(agents_a.len(), 1);
    assert_eq!(agents_a[0].name, "sec-a");

    engine.shutdown();
}
