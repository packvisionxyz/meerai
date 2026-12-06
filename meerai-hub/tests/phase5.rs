use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use meerai_agents::{
    AbortCause, AgentCommand, AgentEvent, ApprovalRequest, CallId, ItemId, QuestionRequest,
    RewindScope, SessionItem, TurnEndReason, TurnId,
};
use meerai_common::secrets::MemorySecretStore;
use meerai_core::{ApprovalPreview, EffectClass, ToolOutput, Toolset};
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    ContinueRunRequest, CreateAgentRequest, DeleteWorkspaceLinkRequest, HubEngine, HubEngineConfig,
    HubError, HubManagerToolset, HubRuntimeConfig, InboxItemKind, RegisterWorkspaceRequest,
    WorkspaceLinkRequest, WorkspaceOverviewDto,
};
use meerai_policy::ApprovalMode;
use meerai_session::{
    ApprovalKind, CompactionId, ContentBlock, InputSource, LoggedEvent, QuestionPrompt, RequestId,
    Seq, SeqRange, SessionEvent, SessionId, SessionSummary, TurnTrigger,
};
use meerai_store::{
    HubAgent, HubAgentRole, HubNotifyMode, HubRun, HubRunOrigin, HubRunState, HubTask,
    HubTaskStatus, HubToolProfile, HubTrigger, HubWorkspaceIsolation, Store, UsageEntry,
};
use tempfile::TempDir;
use tokio::sync::mpsc;

struct FakeWorkerHandle {
    cmd_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AgentCommand>>>,
    event_tx: Option<mpsc::UnboundedSender<AgentEvent>>,
}

struct FakeOpener {
    store: Store,
    next_id: Mutex<u64>,
    next_seq: Mutex<u64>,
    events: Mutex<HashMap<String, Vec<LoggedEvent>>>,
    workers: Mutex<HashMap<String, Vec<FakeWorkerHandle>>>,
}

impl FakeOpener {
    fn new(store: Store) -> Self {
        Self {
            store,
            next_id: Mutex::new(1),
            next_seq: Mutex::new(1),
            events: Mutex::new(HashMap::new()),
            workers: Mutex::new(HashMap::new()),
        }
    }

    fn push_event(&self, session_id: &str, ts_ms: u64, event: SessionEvent) {
        let mut seq_guard = self.next_seq.lock().unwrap();
        let seq = Seq(*seq_guard);
        *seq_guard += 1;
        drop(seq_guard);
        self.events
            .lock()
            .unwrap()
            .entry(session_id.to_string())
            .or_default()
            .push(LoggedEvent { ts_ms, seq, event });
    }

    fn events_for(&self, session_id: &str) -> Vec<LoggedEvent> {
        self.events
            .lock()
            .unwrap()
            .get(session_id)
            .cloned()
            .unwrap_or_default()
    }

    fn pop_worker(&self, session_id: &str) -> Option<FakeWorkerHandle> {
        self.workers
            .lock()
            .unwrap()
            .get_mut(session_id)
            .and_then(|list| {
                if list.is_empty() {
                    None
                } else {
                    Some(list.remove(0))
                }
            })
    }

    fn spawn_opened_for(&self, session_id: SessionId) -> OpenedSession {
        let events = self.events_for(session_id.as_str());
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        self.workers
            .lock()
            .unwrap()
            .entry(session_id.to_string())
            .or_default()
            .push(FakeWorkerHandle {
                cmd_rx: Arc::new(tokio::sync::Mutex::new(cmd_rx)),
                event_tx: Some(event_tx),
            });
        OpenedSession {
            session_id,
            title: None,
            backend: Backend::Native,
            provider: "openai".to_string(),
            model: "gpt-4o".to_string(),
            approval_mode: ApprovalMode::Ask,
            transient: false,
            effort: None,
            temperature: None,
            events,
            cmd_tx,
            event_rx,
        }
    }
}

#[async_trait]
impl SessionOpener for FakeOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        Ok(self.spawn_opened_for(id.clone()))
    }

    async fn create_session(&self) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("create_session_at expected")
    }

    async fn create_session_at(&self, cwd: &Path) -> anyhow::Result<OpenedSession> {
        let mut guard = self.next_id.lock().unwrap();
        let seq = *guard;
        *guard += 1;
        drop(guard);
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
        Ok(self.spawn_opened_for(session_id))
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

    async fn read_session_events(&self, id: &SessionId) -> anyhow::Result<Vec<LoggedEvent>> {
        Ok(self.events_for(id.as_str()))
    }

    async fn append_session_event(
        &self,
        id: &SessionId,
        event: SessionEvent,
    ) -> anyhow::Result<()> {
        self.push_event(id.as_str(), 1_000, event);
        Ok(())
    }

    async fn fork_session(&self, id: &SessionId, _turn: &TurnId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("fork_session not needed for {id}")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }
}

fn engine_cfg(dir: &Path, runtime: HubRuntimeConfig) -> HubEngineConfig {
    HubEngineConfig {
        data_dir: Some(dir.to_path_buf()),
        config_dir: None,
        runtime,
    }
}

fn start_engine(
    dir: &Path,
    runtime: HubRuntimeConfig,
    store: Store,
    opener: Arc<FakeOpener>,
) -> HubEngine {
    HubEngine::new(
        engine_cfg(dir, runtime),
        store,
        opener,
        SessionRegistry::new(),
        Arc::new(MemorySecretStore::default()),
    )
    .unwrap()
}

fn default_runtime() -> HubRuntimeConfig {
    HubRuntimeConfig {
        scheduler_enabled: false,
        max_concurrent_runs: 4,
        ..Default::default()
    }
}

fn register_ws(engine: &HubEngine, ws: &Path, orch_name: &str) -> WorkspaceOverviewDto {
    engine
        .runner()
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: Some(orch_name.into()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap()
}

fn create_worker(
    engine: &HubEngine,
    ws: &Path,
    name: &str,
    approval_mode: &str,
    profile: HubToolProfile,
    notify_manager: HubNotifyMode,
    max_cost_usd: Option<f64>,
) -> HubAgent {
    engine
        .runner()
        .create_agent(CreateAgentRequest {
            name: name.into(),
            workspace: ws.to_string_lossy().to_string(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: approval_mode.into(),
            tool_profile: profile,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager,
            run_deadline_secs: 300,
            max_cost_usd,
            cost_window: None,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap()
}

async fn trigger_manual_run(engine: &HubEngine, agent_id: &str, prompt: &str) -> HubRun {
    engine
        .runner()
        .run_manual(agent_id, prompt.into())
        .await
        .unwrap()
}

async fn wait_for_worker(opener: &FakeOpener, session_id: &str) -> FakeWorkerHandle {
    for _ in 0..80 {
        if let Some(w) = opener.pop_worker(session_id) {
            return w;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("worker for {session_id} was not opened");
}

async fn wait_for_run_state(engine: &HubEngine, run_id: &str, expected: HubRunState) -> HubRun {
    for _ in 0..80 {
        let runs = engine
            .runner()
            .store()
            .hub()
            .list_runs(None, None, 200)
            .unwrap();
        if let Some(run) = runs.into_iter().find(|r| r.id == run_id)
            && run.state == expected
        {
            return run;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("run {run_id} did not reach {expected:?}");
}

fn tool_json<T: serde::de::DeserializeOwned>(out: ToolOutput) -> T {
    match out {
        ToolOutput::Text(text) => serde_json::from_str(&text).unwrap(),
        other => panic!("expected ToolOutput::Text, got {other:?}"),
    }
}

async fn next_cmd(handle: &FakeWorkerHandle) -> AgentCommand {
    let mut rx = handle.cmd_rx.lock().await;
    tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("timed out waiting for AgentCommand")
        .expect("cmd channel closed")
}

#[tokio::test]
async fn ac_5_1b_idle_compaction_triggers_on_turn_count_and_skips_paused_or_over_budget() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-1b");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runtime = HubRuntimeConfig {
        scheduler_enabled: false,
        compact_after_turns: 2,
        idle_compact_watermark_pct: 0,
        ..default_runtime()
    };
    let engine = start_engine(dir.path(), runtime, store.clone(), opener.clone());

    let _ = register_ws(&engine, &ws, "orch-5-1b");
    let w_active = create_worker(
        &engine,
        &ws,
        "w-active",
        "ask",
        HubToolProfile::Full,
        HubNotifyMode::Never,
        Some(10.0),
    );
    let w_budget = create_worker(
        &engine,
        &ws,
        "w-overbudget",
        "ask",
        HubToolProfile::Full,
        HubNotifyMode::Never,
        Some(1.0),
    );

    let r1 = trigger_manual_run(&engine, &w_active.id, "do work").await;
    let hw1 = wait_for_worker(&opener, &r1.session_id).await;
    assert!(matches!(
        next_cmd(&hw1).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    opener.push_event(
        &r1.session_id,
        10,
        SessionEvent::TurnStarted {
            turn_id: TurnId::from("t1"),
            trigger: TurnTrigger::UserPrompt,
        },
    );
    opener.push_event(
        &r1.session_id,
        20,
        SessionEvent::TurnStarted {
            turn_id: TurnId::from("t2"),
            trigger: TurnTrigger::UserPrompt,
        },
    );
    let tx1 = hw1.event_tx.as_ref().unwrap();
    tx1.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t2"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx1.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t2"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &r1.id, HubRunState::Done).await;

    let cmd = next_cmd(&hw1).await;
    assert!(
        matches!(cmd, AgentCommand::Compact { focus: Some(_), .. }),
        "expected idle auto-compact command, got {cmd:?}"
    );

    let r2 = trigger_manual_run(&engine, &w_budget.id, "expensive").await;
    let hw2 = wait_for_worker(&opener, &r2.session_id).await;
    assert!(matches!(
        next_cmd(&hw2).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    store
        .usage()
        .record(&UsageEntry {
            session_id: r2.session_id.clone(),
            parent_session_id: None,
            turn_id: None,
            agent_id: Some(w_budget.id.clone()),
            task_type: None,
            provider: "openai".into(),
            model: "gpt-4o".into(),
            prompt_tokens: 1_000,
            completion_tokens: 1_000,
            cached_tokens: 0,
            est_cost_usd: Some(2.5),
            ts_ms: 1_000,
        })
        .unwrap();
    opener.push_event(
        &r2.session_id,
        10,
        SessionEvent::TurnStarted {
            turn_id: TurnId::from("tb1"),
            trigger: TurnTrigger::UserPrompt,
        },
    );
    opener.push_event(
        &r2.session_id,
        20,
        SessionEvent::TurnStarted {
            turn_id: TurnId::from("tb2"),
            trigger: TurnTrigger::UserPrompt,
        },
    );
    let tx2 = hw2.event_tx.as_ref().unwrap();
    tx2.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("tb2"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx2.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("tb2"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &r2.id, HubRunState::Done).await;

    let mut rx2 = hw2.cmd_rx.lock().await;
    assert!(
        tokio::time::timeout(Duration::from_millis(120), rx2.recv())
            .await
            .is_err(),
        "over-budget worker must not auto-compact"
    );
    engine.shutdown();
}

#[tokio::test]
async fn ac_5_2_offline_run_completion_visible_on_reconnect_with_notification() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-2");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener.clone());

    let orch = register_ws(&engine, &ws, "orch-5-2").orchestrator.unwrap();
    let started = trigger_manual_run(&engine, &orch.id, "Prepare report").await;
    let hw = wait_for_worker(&opener, &started.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let turn_id = TurnId::from("t-report");
    let item_id = ItemId::from("item-report");
    opener.push_event(
        &started.session_id,
        2_000,
        SessionEvent::TurnStarted {
            turn_id: turn_id.clone(),
            trigger: TurnTrigger::UserPrompt,
        },
    );
    opener.push_event(
        &started.session_id,
        2_100,
        SessionEvent::AssistantMessage {
            provider: "openai".into(),
            model: "gpt-4o".into(),
            content: vec![ContentBlock::Text("Weekly KPI summary ready.".into())],
            tool_calls: Vec::new(),
            call_signatures: Vec::new(),
            usage: Default::default(),
            stream_digest: Default::default(),
        },
    );
    let tx = hw.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: turn_id.clone(),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx.send(AgentEvent::ItemCompleted {
        item: SessionItem::AgentMessage {
            id: item_id,
            text: "Weekly KPI summary ready.".into(),
        },
    })
    .unwrap();
    tx.send(AgentEvent::TurnCompleted {
        turn_id,
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &started.id, HubRunState::Done).await;

    let notifs = engine.runner().list_notifications();
    assert_eq!(notifs.len(), 1);
    assert_eq!(notifs[0].run_id, started.id);
    assert!(!notifs[0].acknowledged);

    let replay = engine
        .runner()
        .session_events(&started.session_id, None, None)
        .await
        .unwrap();
    assert!(!replay.entries.is_empty());

    engine.runner().ack_notification(&notifs[0].id).unwrap();
    let notifs_after = engine.runner().list_notifications();
    assert!(notifs_after[0].acknowledged);
    engine.shutdown();
}

#[tokio::test]
async fn ac_5_3_and_5_5_hub_assign_returns_immediately_and_hub_follow_caps_output() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-3");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener.clone());

    let orch = register_ws(&engine, &ws, "orch-5-3").orchestrator.unwrap();
    let toolset = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());

    let task_out = toolset
        .invoke(
            "hub-task_upsert",
            &serde_json::json!({
                "title": "Draft launch announcement",
                "goal": "Write concise release copy"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let task: HubTask = tool_json(task_out);

    let assigned_out = toolset
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "name": "copywriter",
                "task_id": task.id,
                "prompt": "Write 6000 char launch brief"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let assigned_val: serde_json::Value = tool_json(assigned_out);
    let worker_id = assigned_val["agent_id"].as_str().unwrap().to_string();
    let run_id = assigned_val["run_id"].as_str().unwrap().to_string();
    let session_id = assigned_val["session_id"].as_str().unwrap().to_string();

    let hw = wait_for_worker(&opener, &session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let long_output = "A".repeat(6_000);
    opener.push_event(
        &session_id,
        3_000,
        SessionEvent::TurnStarted {
            turn_id: TurnId::from("t-copy"),
            trigger: TurnTrigger::UserPrompt,
        },
    );
    opener.push_event(
        &session_id,
        3_100,
        SessionEvent::AssistantMessage {
            provider: "openai".into(),
            model: "gpt-4o".into(),
            content: vec![ContentBlock::Text(long_output)],
            tool_calls: Vec::new(),
            call_signatures: Vec::new(),
            usage: Default::default(),
            stream_digest: Default::default(),
        },
    );
    let tx = hw.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t-copy"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &run_id, HubRunState::Done).await;

    let follow_out = toolset
        .invoke(
            "hub-follow",
            &serde_json::json!({ "agent_id": worker_id }).to_string(),
        )
        .await
        .unwrap();
    let follow: serde_json::Value = tool_json(follow_out);
    assert_eq!(follow["truncated"].as_bool(), Some(true));
    assert_eq!(follow["total_chars"].as_u64(), Some(6_000));
    assert_eq!(follow["tail"].as_str().unwrap().chars().count(), 4_000);
    engine.shutdown();
}

#[tokio::test]
async fn ac_5_4_hub_amend_steers_changes_mode_and_updates_budget_live() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-4");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-5-4").orchestrator.unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "designer",
        "ask",
        HubToolProfile::Content,
        HubNotifyMode::Always,
        None,
    );
    let started = trigger_manual_run(&engine, &worker.id, "Design banner").await;
    let hw = wait_for_worker(&opener, &started.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    let tx = hw.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t-design"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    let toolset = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());
    toolset
        .invoke(
            "hub-amend",
            &serde_json::json!({
                "run_id": started.id,
                "steer": "Use high-contrast palette",
                "approval_mode": "plan",
                "max_session_tokens": 5000,
                "max_cost_usd": 1.25
            })
            .to_string(),
        )
        .await
        .unwrap();

    let cmd1 = next_cmd(&hw).await;
    let cmd2 = next_cmd(&hw).await;
    let cmd3 = next_cmd(&hw).await;
    let cmds = [cmd1, cmd2, cmd3];
    assert!(cmds.iter().any(|c| matches!(
        c,
        AgentCommand::Steer(prompt) if prompt == "Use high-contrast palette"
    )));
    assert!(
        cmds.iter()
            .any(|c| matches!(c, AgentCommand::SetPermissionMode(ApprovalMode::Plan)))
    );
    assert!(cmds.iter().any(|c| matches!(
        c,
        AgentCommand::SetBudget {
            max_session_tokens: Some(5000),
            max_cost_usd: Some(cost),
        } if (*cost - 1.25).abs() < f64::EPSILON
    )));

    let updated = store.hub().get_agent(&worker.id).unwrap().unwrap();
    assert_eq!(updated.approval_mode, "plan");
    assert_eq!(updated.max_cost_usd, Some(1.25));
    engine.shutdown();
}

#[tokio::test]
async fn ac_5_6_and_5_9_orchestrator_clamping_cross_workspace_403_and_schedule_only_triggers() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("biz-5-6-a");
    let ws_b = dir.path().join("biz-5-6-b");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener);

    let orch_a = register_ws(&engine, &ws_a, "orch-a").orchestrator.unwrap();
    store
        .hub()
        .update_agent(
            &orch_a.id,
            &meerai_store::HubAgentPatch {
                tool_profile: Some(HubToolProfile::Content),
                max_cost_usd: Some(Some(10.0)),
                approval_mode: Some("ask".into()),
                ..Default::default()
            },
        )
        .unwrap();

    let orch_b = register_ws(&engine, &ws_b, "orch-b").orchestrator.unwrap();
    let worker_b = create_worker(
        &engine,
        &ws_b,
        "other-worker",
        "ask",
        HubToolProfile::Full,
        HubNotifyMode::Never,
        None,
    );

    let toolset = HubManagerToolset::new(Arc::clone(engine.runner()), orch_a.id.clone());

    let created_json = toolset
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "clamped-worker",
                "approval_mode": "auto",
                "tool_profile": "full",
                "max_cost_usd": 99.0
            })
            .to_string(),
        )
        .await
        .unwrap();
    let created_worker: HubAgent = tool_json(created_json);
    assert_eq!(created_worker.approval_mode, "ask");
    assert_eq!(created_worker.tool_profile, HubToolProfile::Content);
    assert_eq!(created_worker.max_cost_usd, Some(10.0));

    let cross_create = toolset
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "intruder",
                "workspace": ws_b.to_string_lossy()
            })
            .to_string(),
        )
        .await;
    assert!(cross_create.unwrap_err().to_string().contains("403"));

    let cross_assign = toolset
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "agent_id": worker_b.id,
                "prompt": "hijack"
            })
            .to_string(),
        )
        .await;
    assert!(cross_assign.unwrap_err().to_string().contains("403"));

    let cross_observe = toolset
        .invoke(
            "hub-observe",
            &serde_json::json!({
                "workspace": ws_b.to_string_lossy()
            })
            .to_string(),
        )
        .await;
    assert!(cross_observe.unwrap_err().to_string().contains("403"));

    let trig_out = toolset
        .invoke(
            "hub-trigger_set",
            &serde_json::json!({
                "agent_id": created_worker.id,
                "spec": "every 15m",
                "prompt": "Check ads",
                "enabled": true
            })
            .to_string(),
        )
        .await
        .unwrap();
    let trig: HubTrigger = tool_json(trig_out);
    assert_eq!(trig.kind, meerai_store::HubTriggerKind::Schedule);

    let _ = orch_b;
    engine.shutdown();
}

#[tokio::test]
async fn ac_5_7_coalesced_chain_wakeups_and_max_chain_depth_cap() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-7");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runtime = HubRuntimeConfig {
        scheduler_enabled: false,
        max_concurrent_runs: 1,
        max_chain_depth: 2,
        ..default_runtime()
    };
    let engine = start_engine(dir.path(), runtime, store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-5-7").orchestrator.unwrap();
    let canon_ws = orch.workspace.clone();

    let busy = trigger_manual_run(&engine, &orch.id, "occupy single slot").await;
    let hw_busy = wait_for_worker(&opener, &busy.session_id).await;
    assert!(matches!(
        next_cmd(&hw_busy).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let sup = engine.runner().supervisor();
    let r1 = sup
        .enqueue_coalesced_wakeup(&canon_ws, None, 1, "worker-a finished step 1")
        .await
        .expect("depth 1 should enqueue");
    let r2 = sup
        .enqueue_coalesced_wakeup(&canon_ws, None, 2, "worker-b finished step 2")
        .await
        .expect("depth 2 should coalesce into queued chain run");
    assert_eq!(r1.id, r2.id);
    assert!(r2.prompt.contains("worker-a finished step 1"));
    assert!(r2.prompt.contains("worker-b finished step 2"));

    let blocked = sup
        .enqueue_coalesced_wakeup(&canon_ws, None, 3, "exceeds max depth")
        .await;
    assert!(blocked.is_none(), "depth > max_chain_depth must be dropped");

    let tx_busy = hw_busy.event_tx.as_ref().unwrap();
    tx_busy
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-busy"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &busy.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn chain_wakeup_reuses_keyed_orchestrator_thread_without_creating_a_session() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-wakeup-thread");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-wakeup-thread")
        .orchestrator
        .unwrap();
    let chat = engine
        .runner()
        .run_new_thread(&orch.id, "chat".to_string())
        .await
        .unwrap();
    let hw = wait_for_worker(&opener, &chat.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    assert_eq!(store.hub().list_agent_threads(&orch.id).unwrap().len(), 1);

    let wake = engine
        .runner()
        .supervisor()
        .enqueue_coalesced_wakeup(&orch.workspace, None, 1, "worker failed")
        .await
        .expect("wakeup should enqueue");
    assert_eq!(wake.session_id, chat.session_id);
    assert_eq!(store.hub().list_agent_threads(&orch.id).unwrap().len(), 1);

    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-chat"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &chat.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn queued_chat_prompts_can_be_edited_steered_and_drain_in_order() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-queued-chat");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-queued-chat")
        .orchestrator
        .unwrap();
    let runner = engine.runner();
    let first = runner.run_manual(&orch.id, "first".into()).await.unwrap();
    let hw = wait_for_worker(&opener, &first.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let q1 = runner
        .submit_session_prompt(&first.session_id, "second".into())
        .await
        .unwrap();
    let q2 = runner
        .submit_session_prompt(&first.session_id, "third".into())
        .await
        .unwrap();
    assert_eq!(q1.state, HubRunState::Queued);
    assert_eq!(q2.state, HubRunState::Queued);

    assert!(runner.edit_queued_run(&q1.id, "   ").is_err());
    let edited = runner.edit_queued_run(&q1.id, " second, edited ").unwrap();
    assert_eq!(edited.prompt, "second, edited");
    assert_eq!(
        store.hub().get_run(&q1.id).unwrap().unwrap().prompt,
        "second, edited"
    );

    let steered = runner.steer_queued_run(&q1.id).unwrap();
    assert_eq!(steered.state, HubRunState::Cancelled);
    let mut seen = Vec::new();
    let mut steered_seen = false;
    for _ in 0..4 {
        let cmd = next_cmd(&hw).await;
        if matches!(&cmd, AgentCommand::Steer(prompt) if prompt == "second, edited") {
            steered_seen = true;
            break;
        }
        seen.push(format!("{cmd:?}"));
    }
    assert!(steered_seen, "no steer command, saw {seen:?}");
    assert!(runner.steer_queued_run(&q1.id).is_err());
    assert!(runner.edit_queued_run(&q1.id, "late").is_err());

    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-first"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &first.id, HubRunState::Done).await;
    wait_for_run_state(&engine, &q2.id, HubRunState::Running).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt(prompt) if prompt == "third"
    ));
    engine.shutdown();
}

#[tokio::test]
async fn session_sampling_changes_reach_a_running_thread_without_a_model_switch() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-sampling");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-sampling")
        .orchestrator
        .unwrap();
    let runner = engine.runner();
    let run = runner.run_manual(&orch.id, "work".into()).await.unwrap();
    let hw = wait_for_worker(&opener, &run.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    assert!(
        runner
            .set_session_sampling(&run.session_id, None, None)
            .await
            .is_err()
    );
    runner
        .set_session_sampling(
            &run.session_id,
            Some(meerai_common::settings::EffortLevel::High),
            Some(meerai_common::settings::Temperature::new(0.7)),
        )
        .await
        .unwrap();

    let mut sampling = None;
    for _ in 0..4 {
        if let AgentCommand::SetSampling {
            effort,
            temperature,
        } = next_cmd(&hw).await
        {
            sampling = Some((effort, temperature));
            break;
        }
    }
    let (effort, temperature) = sampling.expect("a SetSampling command");
    assert_eq!(effort, Some(meerai_common::settings::EffortLevel::High));
    assert_eq!(temperature, Some(0.7));

    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-sampling"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn ac_5_8_worker_question_routes_to_orchestrator_while_approval_stays_in_operator_inbox() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-8");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener.clone());

    let orch = register_ws(&engine, &ws, "orch-5-8").orchestrator.unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "support-bot",
        "ask",
        HubToolProfile::Support,
        HubNotifyMode::Always,
        None,
    );
    let started = trigger_manual_run(&engine, &worker.id, "Handle ticket #42").await;
    let hw = wait_for_worker(&opener, &started.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let q_req = RequestId::from_raw("q-worker-1");
    opener.push_event(
        &started.session_id,
        now_ms,
        SessionEvent::QuestionAsked {
            request_id: q_req.clone(),
            questions: vec![QuestionPrompt {
                header: "Refund".into(),
                question: "Approve refund of $15?".into(),
                options: Vec::new(),
                multiple: false,
            }],
        },
    );
    let tx = hw.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::QuestionAsked {
        request: QuestionRequest {
            request_id: q_req.clone(),
            turn_id: TurnId::from("tq-1"),
            questions: vec![QuestionPrompt {
                header: "Refund".into(),
                question: "Approve refund of $15?".into(),
                options: Vec::new(),
                multiple: false,
            }],
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &started.id, HubRunState::Parked).await;

    let inbox_items = engine.runner().list_inbox(None).await.unwrap();
    assert!(
        !inbox_items
            .iter()
            .any(|item| item.request_id == "q-worker-1"),
        "unescalated live worker question must stay out of operator inbox"
    );

    let toolset = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());
    toolset
        .invoke(
            "hub-answer_question",
            &serde_json::json!({
                "session_id": started.session_id,
                "request_id": "q-worker-1",
                "answers": [{
                    "header": "Refund",
                    "selected": ["Yes"],
                    "custom_text": null
                }]
            })
            .to_string(),
        )
        .await
        .unwrap();
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::AnswerQuestion { .. }
    ));
    tx.send(AgentEvent::QuestionResolved { request_id: q_req })
        .unwrap();
    wait_for_run_state(&engine, &started.id, HubRunState::Running).await;

    let q_esc = RequestId::from_raw("q-worker-2");
    opener.push_event(
        &started.session_id,
        110,
        SessionEvent::QuestionAsked {
            request_id: q_esc.clone(),
            questions: vec![QuestionPrompt {
                header: "Legal".into(),
                question: "Need human signoff".into(),
                options: Vec::new(),
                multiple: false,
            }],
        },
    );
    tx.send(AgentEvent::QuestionAsked {
        request: QuestionRequest {
            request_id: q_esc.clone(),
            turn_id: TurnId::from("tq-2"),
            questions: vec![QuestionPrompt {
                header: "Legal".into(),
                question: "Need human signoff".into(),
                options: Vec::new(),
                multiple: false,
            }],
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &started.id, HubRunState::Parked).await;

    toolset
        .invoke(
            "hub-escalate_question",
            &serde_json::json!({
                "session_id": started.session_id,
                "request_id": "q-worker-2"
            })
            .to_string(),
        )
        .await
        .unwrap();

    let escalated = engine.runner().list_inbox(None).await.unwrap();
    assert!(
        escalated
            .iter()
            .any(|i| i.kind == InboxItemKind::Question && i.request_id == "q-worker-2")
    );

    let apr_req = RequestId::from_raw("apr-worker-1");
    opener.push_event(
        &started.session_id,
        120,
        SessionEvent::ApprovalRequested {
            request_id: apr_req.clone(),
            kind: ApprovalKind::ToolCall,
            preview: ApprovalPreview {
                title: "Send email".into(),
                detail: "campaign".into(),
            },
        },
    );
    tx.send(AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: apr_req,
            turn_id: TurnId::from("tq-2"),
            kind: ApprovalKind::ToolCall,
            preview: ApprovalPreview {
                title: "Send email".into(),
                detail: "campaign".into(),
            },
            effect: Some(EffectClass::External),
        },
    })
    .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let with_apr = engine.runner().list_inbox(None).await.unwrap();
    assert!(
        with_apr
            .iter()
            .any(|i| i.kind == InboxItemKind::Approval && i.request_id == "apr-worker-1")
    );

    engine.shutdown();
}

#[tokio::test]
async fn ac_5_10_runtime_context_brief_survives_three_compactions() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-10");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-5-10").orchestrator.unwrap();
    let _worker = create_worker(
        &engine,
        &ws,
        "seo-writer",
        "ask",
        HubToolProfile::Content,
        HubNotifyMode::Never,
        None,
    );
    let _task = engine
        .runner()
        .upsert_task(meerai_hub::UpsertTaskRequest {
            id: None,
            workspace: ws.to_string_lossy().to_string(),
            title: "Audit landing page".into(),
            goal: "Improve conversion".into(),
            status: Some(HubTaskStatus::Open),
            assigned_agent_id: None,
            active_run_id: None,
            summary: None,
        })
        .unwrap();

    let r_seed = trigger_manual_run(&engine, &orch.id, "seed").await;
    let hw_seed = wait_for_worker(&opener, &r_seed.session_id).await;
    assert!(matches!(
        next_cmd(&hw_seed).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    hw_seed
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-seed"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &r_seed.id, HubRunState::Done).await;

    for n in 1..=3 {
        opener.push_event(
            &r_seed.session_id,
            100 + n,
            SessionEvent::CompactionSummary {
                compaction_id: CompactionId::from_raw(format!("cmp-{n}")),
                replaced: SeqRange {
                    start: Seq(1),
                    end_inclusive: Seq(n + 1),
                },
                summary: format!("compaction {n}"),
            },
        );
    }

    let r_after = trigger_manual_run(&engine, &orch.id, "what is current status?").await;
    assert_eq!(r_after.session_id, r_seed.session_id);
    assert!(matches!(
        next_cmd(&hw_seed).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let logged = opener.events_for(&r_after.session_id);
    let last_cmp = logged
        .iter()
        .rposition(|e| matches!(e.event, SessionEvent::CompactionSummary { .. }))
        .unwrap();
    let has_brief_after_compactions = logged[last_cmp + 1..].iter().any(|e| match &e.event {
        SessionEvent::UserMessage {
            source: InputSource::RuntimeContext,
            content,
        } => {
            let txt = content
                .iter()
                .filter_map(|b| match b {
                    ContentBlock::Text(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            txt.contains("<hub_runtime_context")
                && txt.contains("Audit landing page")
                && txt.contains("seo-writer")
        }
        _ => false,
    });
    assert!(
        has_brief_after_compactions,
        "events after compaction {:?}: {:?}",
        last_cmp,
        &logged[last_cmp + 1..]
    );
    engine.shutdown();
}

#[tokio::test]
async fn ac_5_11_stall_watchdog_hub_restarted_continue_inspection_gate_and_rewind() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-11");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runtime = HubRuntimeConfig {
        scheduler_enabled: false,
        stall_warn_secs: 10,
        ..default_runtime()
    };
    let engine = start_engine(dir.path(), runtime.clone(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-5-11").orchestrator.unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "coder",
        "ask",
        HubToolProfile::Full,
        HubNotifyMode::Never,
        None,
    );

    let running = trigger_manual_run(&engine, &worker.id, "Implement endpoint").await;
    let hw = wait_for_worker(&opener, &running.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    let warned = engine.runner().check_stalled_runs(u64::MAX / 2);
    assert!(warned.contains(&running.id));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let runs_after_stall = store
        .hub()
        .list_runs(Some(&orch.workspace), None, 20)
        .unwrap();
    let stall_run = runs_after_stall
        .iter()
        .find(|r| r.origin == HubRunOrigin::Chain && r.prompt.contains("stalled:"))
        .expect("stall warning chain run expected")
        .clone();

    opener.push_event(
        &running.session_id,
        5_000,
        SessionEvent::TurnStarted {
            turn_id: TurnId::from("t-mut"),
            trigger: TurnTrigger::UserPrompt,
        },
    );
    opener.push_event(
        &running.session_id,
        5_001,
        SessionEvent::ToolCall {
            call_id: CallId::from("c-edit"),
            name: "code-edit_file".into(),
            args: "{}".into(),
        },
    );

    engine.runner().stop_run(&running.id).unwrap();
    assert!(matches!(next_cmd(&hw).await, AgentCommand::Cancel));
    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-mut"),
            reason: TurnEndReason::Aborted {
                cause: AbortCause::Cancelled,
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &running.id, HubRunState::Cancelled).await;

    // Now that worker released workspace lock, complete orchestrator's queued stall-warning wakeup run.
    let orch_hw = wait_for_worker(&opener, &stall_run.session_id).await;
    assert!(matches!(
        next_cmd(&orch_hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    orch_hw
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-orch-stall"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &stall_run.id, HubRunState::Done).await;

    let gate_fail = engine
        .runner()
        .continue_run(
            &running.id,
            ContinueRunRequest {
                prompt: "keep going".into(),
                inspected: false,
                inspection_note: None,
            },
        )
        .await;
    assert!(matches!(gate_fail, Err(HubError::BadRequest(_))));

    engine
        .runner()
        .continue_run(
            &running.id,
            ContinueRunRequest {
                prompt: "keep going".into(),
                inspected: true,
                inspection_note: Some("verified src/lib.rs diff".into()),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-cont"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    engine
        .runner()
        .rewind_session(&running.session_id, "t-mut", RewindScope::Conversation)
        .await
        .unwrap();
    assert!(matches!(next_cmd(&hw).await, AgentCommand::Rewind { .. }));

    engine.shutdown();

    // Seed an interrupted worker run and restart the engine to verify hub_restarted wakeup.
    let _interrupted = store
        .hub()
        .create_run(&meerai_store::NewHubRun {
            agent_id: worker.id.clone(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            session_id: running.session_id.clone(),
            prompt: "before crash".into(),
            origin: HubRunOrigin::Manual,
            state: HubRunState::Running,
        })
        .unwrap();

    let engine2 = start_engine(dir.path(), runtime, store.clone(), opener.clone());
    tokio::time::sleep(Duration::from_millis(100)).await;
    let post_restart_runs = store
        .hub()
        .list_runs(Some(&orch.workspace), None, 20)
        .unwrap();
    assert!(
        post_restart_runs
            .iter()
            .any(|r| r.origin == HubRunOrigin::Chain && r.prompt.contains("hub_restarted"))
    );
    engine2.shutdown();
}

#[tokio::test]
async fn blueprint_import_clamps_auto_to_ask_and_workspace_links_enforce_allowlist() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("biz-5-bp-a");
    let ws_b = dir.path().join("biz-5-bp-b");
    std::fs::create_dir_all(ws_a.join(".meerai")).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();
    std::fs::write(
        ws_a.join(".meerai").join("hub.yml"),
        r#"
orchestrator:
  name: ceo-a
  approval_mode: auto
workers:
  - name: social-mgr
    tool_profile: content
    approval_mode: auto
    notify_manager: always
schedules:
  - agent: social-mgr
    spec: "every 30m"
    prompt: "Check inbox"
"#,
    )
    .unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let ws_a_view = register_ws(&engine, &ws_a, "ceo-a");
    let orch_a = ws_a_view.orchestrator.unwrap();
    let orch_b = register_ws(&engine, &ws_b, "ceo-b").orchestrator.unwrap();

    let imp = engine
        .runner()
        .import_blueprint(&ws_a.to_string_lossy())
        .unwrap();
    assert_eq!(imp.workers_created, 1);
    assert_eq!(imp.schedules_created, 1);

    let agents_a = store.hub().list_agents(Some(&orch_a.workspace)).unwrap();
    let social = agents_a.iter().find(|a| a.name == "social-mgr").unwrap();
    assert_eq!(social.approval_mode, "ask");
    let refreshed_orch_a = store.hub().get_agent(&orch_a.id).unwrap().unwrap();
    assert_eq!(refreshed_orch_a.approval_mode, "auto");

    // Cross-workspace orchestrator messaging is denied until linked.
    let toolset = HubManagerToolset::new(Arc::clone(engine.runner()), orch_a.id.clone());
    let denied = toolset
        .invoke(
            "hub-message_orchestrator",
            &serde_json::json!({
                "target_workspace": orch_b.workspace,
                "message": "Coordinate promo"
            })
            .to_string(),
        )
        .await;
    assert!(denied.unwrap_err().to_string().contains("403"));

    let link = engine
        .runner()
        .set_workspace_link(WorkspaceLinkRequest {
            from_workspace: orch_a.workspace.clone(),
            to_workspace: orch_b.workspace.clone(),
            enabled: true,
        })
        .unwrap();
    assert!(link.enabled);

    let allowed = toolset
        .invoke(
            "hub-message_orchestrator",
            &serde_json::json!({
                "target_workspace": orch_b.workspace,
                "message": "Coordinate promo"
            })
            .to_string(),
        )
        .await
        .unwrap()
        .to_string();
    assert!(allowed.contains("Coordinate promo"));

    engine
        .runner()
        .delete_workspace_link(DeleteWorkspaceLinkRequest {
            from_workspace: orch_a.workspace.clone(),
            to_workspace: orch_b.workspace.clone(),
        })
        .unwrap();

    let denied_again = toolset
        .invoke(
            "hub-message_orchestrator",
            &serde_json::json!({
                "target_workspace": orch_b.workspace,
                "message": "After unlink"
            })
            .to_string(),
        )
        .await;
    assert!(denied_again.unwrap_err().to_string().contains("403"));
    engine.shutdown();
}

#[tokio::test]
async fn multi_llm_worker_creation_update_and_assign_preserve_provider_and_model() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-llm");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-llm").orchestrator.unwrap();
    let toolset = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());

    let created_out = toolset
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "claude-reviewer",
                "provider": "anthropic",
                "model": "claude-sonnet-4-5"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let created: HubAgent = tool_json(created_out);
    assert_eq!(created.provider.as_deref(), Some("anthropic"));
    assert_eq!(created.model.as_deref(), Some("claude-sonnet-4-5"));

    let updated_out = toolset
        .invoke(
            "hub-agent_update",
            &serde_json::json!({
                "agent_id": created.id,
                "provider": "gemini",
                "model": "gemini-2.5-pro"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let updated: HubAgent = tool_json(updated_out);
    assert_eq!(updated.provider.as_deref(), Some("gemini"));
    assert_eq!(updated.model.as_deref(), Some("gemini-2.5-pro"));

    let assigned_out = toolset
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "name": "fast-researcher",
                "provider": "openai",
                "model": "gpt-4.1-mini",
                "prompt": "Summarize findings"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let assigned_val: serde_json::Value = tool_json(assigned_out);
    let assigned_id = assigned_val["agent_id"].as_str().unwrap();
    let persisted = store.hub().get_agent(assigned_id).unwrap().unwrap();
    assert_eq!(persisted.provider.as_deref(), Some("openai"));
    assert_eq!(persisted.model.as_deref(), Some("gpt-4.1-mini"));

    engine.shutdown();
}

#[tokio::test]
async fn orchestrator_can_edit_triggers_and_delete_tasks_and_runs() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-manage");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-manage")
        .orchestrator
        .unwrap();
    let toolset = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());
    let worker = create_worker(
        &engine,
        &ws,
        "scheduler-worker",
        "ask",
        HubToolProfile::Full,
        HubNotifyMode::Never,
        None,
    );

    let trig_out = toolset
        .invoke(
            "hub-trigger_set",
            &serde_json::json!({
                "agent_id": worker.id,
                "spec": "every 15m",
                "prompt": "Check status"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let trig: HubTrigger = tool_json(trig_out);

    let edited_out = toolset
        .invoke(
            "hub-trigger_set",
            &serde_json::json!({
                "trigger_id": trig.id,
                "spec": "every 30m",
                "prompt": "Check status and report"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let edited: HubTrigger = tool_json(edited_out);
    assert_eq!(edited.spec, "every 30m");
    assert_eq!(edited.prompt, "Check status and report");

    let task_out = toolset
        .invoke(
            "hub-task_upsert",
            &serde_json::json!({
                "title": "Temporary task",
                "goal": "Will be deleted"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let task: HubTask = tool_json(task_out);
    let deleted_task: serde_json::Value = tool_json(
        toolset
            .invoke(
                "hub-task_remove",
                &serde_json::json!({ "task_id": task.id }).to_string(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(deleted_task["deleted"], true);
    assert!(store.hub().get_task(&task.id).unwrap().is_none());

    let run = engine
        .runner()
        .run_manual(&worker.id, "Do work".to_string())
        .await
        .unwrap();
    let hw = wait_for_worker(&opener, &run.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    let tx = hw.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t-manage"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    let deleted_run: serde_json::Value = tool_json(
        toolset
            .invoke(
                "hub-run_remove",
                &serde_json::json!({ "run_id": run.id }).to_string(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(deleted_run["deleted"], true);
    assert!(store.hub().get_run(&run.id).unwrap().is_none());

    engine.shutdown();
}

#[tokio::test]
async fn reconcile_skips_auto_wakeup_and_queued_resume_when_orchestrator_run_interrupted() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-broken-orch");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-broken")
        .orchestrator
        .unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "worker-broken",
        "auto",
        HubToolProfile::Readonly,
        HubNotifyMode::Always,
        None,
    );

    let orch_running = engine
        .runner()
        .run_manual(&orch.id, "initial orchestrator run".into())
        .await
        .unwrap();
    let orch_hw = wait_for_worker(&opener, &orch_running.session_id).await;
    assert!(matches!(
        next_cmd(&orch_hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let worker_running = engine
        .runner()
        .run_manual(&worker.id, "worker run".into())
        .await
        .unwrap();
    let worker_hw = wait_for_worker(&opener, &worker_running.session_id).await;
    assert!(matches!(
        next_cmd(&worker_hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    engine.shutdown();

    let queued_orch = store
        .hub()
        .create_run(&meerai_store::NewHubRun {
            agent_id: orch.id.clone(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            session_id: orch_running.session_id.clone(),
            prompt: "queued follow-up on broken session".into(),
            origin: HubRunOrigin::Manual,
            state: HubRunState::Queued,
        })
        .unwrap();

    let engine2 = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());
    tokio::time::sleep(Duration::from_millis(120)).await;

    let held = store.hub().get_run(&queued_orch.id).unwrap().unwrap();
    assert_eq!(held.state, HubRunState::Interrupted);
    assert!(
        held.error
            .as_deref()
            .unwrap_or_default()
            .contains("skipped automatic resume")
    );

    let post_restart_runs = store
        .hub()
        .list_runs(Some(&orch.workspace), None, 20)
        .unwrap();
    assert!(
        !post_restart_runs
            .iter()
            .any(|r| r.origin == HubRunOrigin::Chain && r.prompt.contains("hub_restarted"))
    );

    engine2.shutdown();
}

#[tokio::test]
async fn cancelled_run_skips_chain_wakeup_tags_prompt_source_and_clears_jsonc_notifications() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-cancel-notifs");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());
    let orch = register_ws(&engine, &ws, "orch-c").orchestrator.unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "support-w",
        "ask",
        HubToolProfile::Full,
        HubNotifyMode::Always,
        None,
    );

    let w_run = trigger_manual_run(&engine, &worker.id, "do support task").await;
    let w_hw = wait_for_worker(&opener, &w_run.session_id).await;
    assert!(matches!(
        next_cmd(&w_hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    // Park for approval twice on the same run -> orchestrator receives only one parked wakeup.
    w_hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: RequestId::from_raw("req-dup-1"),
                turn_id: TurnId::from("t-park-1"),
                kind: ApprovalKind::ToolCall,
                effect: None,
                preview: ApprovalPreview {
                    title: "Run ls".into(),
                    detail: "ls".into(),
                },
            },
        })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    w_hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: RequestId::from_raw("req-dup-2"),
                turn_id: TurnId::from("t-park-1"),
                kind: ApprovalKind::ToolCall,
                effect: None,
                preview: ApprovalPreview {
                    title: "Run pwd".into(),
                    detail: "pwd".into(),
                },
            },
        })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(80)).await;

    let parked_chains: Vec<_> = store
        .hub()
        .list_runs(Some(&orch.workspace), Some(&orch.id), 50)
        .unwrap()
        .into_iter()
        .filter(|r| r.origin == HubRunOrigin::Chain)
        .collect();
    assert_eq!(
        parked_chains.len(),
        1,
        "repeated same-reason parked events must emit only one wakeup"
    );

    let chain_events = engine
        .runner()
        .session_events(&parked_chains[0].session_id, None, None)
        .await
        .unwrap();
    assert!(chain_events.entries.iter().any(|entry| matches!(
        entry,
        meerai_host::LiveEntry::User {
            source: Some(meerai_host::PromptSourceKind::Chain),
            ..
        }
    )));

    // Cancel the worker run via stop_run -> must NOT emit another chain wakeup to the orchestrator.
    engine.runner().stop_run(&w_run.id).unwrap();
    assert!(matches!(next_cmd(&w_hw).await, AgentCommand::Cancel));
    w_hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-cancel"),
            reason: TurnEndReason::Aborted {
                cause: AbortCause::Cancelled,
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &w_run.id, HubRunState::Cancelled).await;

    // Drain and finish the orchestrator chain wakeup so it releases the workspace write lock.
    let orch_hw = wait_for_worker(&opener, &parked_chains[0].session_id).await;
    assert!(matches!(
        next_cmd(&orch_hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    orch_hw
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-orch-parked"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &parked_chains[0].id, HubRunState::Done).await;

    let post_cancel_chains: Vec<_> = store
        .hub()
        .list_runs(Some(&orch.workspace), Some(&orch.id), 50)
        .unwrap()
        .into_iter()
        .filter(|r| r.origin == HubRunOrigin::Chain)
        .collect();
    assert_eq!(
        post_cancel_chains.len(),
        1,
        "stopping a run must not send a cancellation chain wakeup to the orchestrator"
    );

    // Finish a manual run -> notification persists in .meerai/notifications.jsonc, ack + clear_acknowledged removes it.
    let w_done = trigger_manual_run(&engine, &worker.id, "finish support task").await;
    assert_eq!(w_done.session_id, w_run.session_id);
    assert!(matches!(
        next_cmd(&w_hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    w_hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-done"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(80)).await;

    let notifs = engine.runner().list_notifications();
    assert_eq!(notifs.len(), 2);
    assert!(notifs[0].created_at_ms >= notifs[1].created_at_ms);
    let notif_path = ws.join(".meerai/notifications.jsonc");
    assert!(notif_path.is_file());
    assert!(
        std::fs::read_to_string(&notif_path)
            .unwrap()
            .contains(&notifs[0].id)
    );

    // Dismissing all alerts (`ack_all_notifications`) marks them acknowledged while retaining them in storage.
    let acked_count = engine.runner().ack_all_notifications(Some(&orch.workspace));
    assert_eq!(acked_count, 2);
    let after_ack_all = engine.runner().list_notifications();
    assert_eq!(after_ack_all.len(), 2);
    assert!(after_ack_all.iter().all(|n| n.acknowledged));

    let removed = engine
        .runner()
        .clear_notifications(Some(&orch.workspace), true);
    assert_eq!(removed, 2);
    assert!(engine.runner().list_notifications().is_empty());

    engine.shutdown();
}

#[tokio::test]
async fn update_agent_while_parked_rebuilds_session_on_next_run() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-dirty-policy");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());
    let _orch = register_ws(&engine, &ws, "orch-p").orchestrator.unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "support-dirty",
        "ask",
        HubToolProfile::Support,
        HubNotifyMode::Never,
        None,
    );

    let first_run = trigger_manual_run(&engine, &worker.id, "first check").await;
    let first_hw = wait_for_worker(&opener, &first_run.session_id).await;
    assert!(matches!(
        next_cmd(&first_hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    // Park the session and update the worker's approval_mode / permissions while it is parked.
    first_hw
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: RequestId::from_raw("req-dirty-1"),
                turn_id: TurnId::from("t-dirty-1"),
                kind: ApprovalKind::ToolCall,
                effect: None,
                preview: ApprovalPreview {
                    title: "web-fetch".into(),
                    detail: "https://example.com".into(),
                },
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &first_run.id, HubRunState::Parked).await;

    engine
        .runner()
        .update_agent(
            &worker.id,
            meerai_hub::UpdateAgentRequest {
                approval_mode: Some("auto".into()),
                permissions_yaml: Some(Some(
                    "- action: web-fetch\n  resource: \"*\"\n  effect: deny".into(),
                )),
                ..Default::default()
            },
        )
        .unwrap();

    // Stop the parked run so the session returns to idle while marked policy-dirty.
    engine.runner().stop_run(&first_run.id).unwrap();
    let cmds = [next_cmd(&first_hw).await, next_cmd(&first_hw).await];
    assert!(
        cmds.iter()
            .any(|c| matches!(c, AgentCommand::SetPermissionMode(ApprovalMode::Auto)))
    );
    assert!(cmds.iter().any(|c| matches!(c, AgentCommand::Cancel)));
    first_hw
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-dirty-1"),
            reason: TurnEndReason::Aborted {
                cause: AbortCause::Cancelled,
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &first_run.id, HubRunState::Cancelled).await;

    // Starting the next run must close and reopen the session so open_session rebuilds its PolicyEngine.
    let second_run = trigger_manual_run(&engine, &worker.id, "second check").await;
    assert_eq!(second_run.session_id, first_run.session_id);
    let reopened_hw = wait_for_worker(&opener, &second_run.session_id).await;
    assert!(matches!(
        next_cmd(&reopened_hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    engine.shutdown();
}

#[tokio::test]
async fn hub_continue_refuses_after_three_consecutive_failed_runs_on_thread() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-5-retry-cap");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());
    let orch = register_ws(&engine, &ws, "orch-retry")
        .orchestrator
        .unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "impl-retry",
        "auto",
        HubToolProfile::Full,
        HubNotifyMode::Never,
        None,
    );

    let toolset = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());
    let mut last_run = trigger_manual_run(&engine, &worker.id, "attempt 1").await;
    let hw = wait_for_worker(&opener, &last_run.session_id).await;
    for attempt in 1..=3 {
        assert!(matches!(
            next_cmd(&hw).await,
            AgentCommand::SubmitPrompt { .. }
        ));
        hw.event_tx
            .as_ref()
            .unwrap()
            .send(AgentEvent::TurnCompleted {
                turn_id: TurnId::from(format!("t-fail-{attempt}")),
                reason: TurnEndReason::Failed {
                    error: "boom".into(),
                },
            })
            .unwrap();
        wait_for_run_state(&engine, &last_run.id, HubRunState::Failed).await;
        if attempt < 3 {
            let cont_out = toolset
                .invoke(
                    "hub-continue",
                    &serde_json::json!({
                        "run_id": last_run.id,
                        "prompt": format!("retry {}", attempt + 1),
                    })
                    .to_string(),
                )
                .await
                .unwrap();
            let next_run: meerai_store::HubRun = match cont_out {
                meerai_core::ToolOutput::Text(json) => serde_json::from_str(&json).unwrap(),
                other => panic!("expected continue to succeed on attempt {attempt}, got {other:?}"),
            };
            last_run = next_run;
        }
    }

    let blocked = toolset
        .invoke(
            "hub-continue",
            &serde_json::json!({
                "run_id": last_run.id,
                "prompt": "retry 4",
            })
            .to_string(),
        )
        .await
        .unwrap();
    match blocked {
        meerai_core::ToolOutput::Fail(msg) => {
            assert!(
                msg.contains("3 consecutive runs"),
                "unexpected failure message: {msg}"
            );
        }
        other => panic!("expected hub-continue to refuse 4th retry, got {other:?}"),
    }

    engine.shutdown();
}

#[tokio::test]
async fn update_trigger_preserves_webhook_token_and_enforces_same_workspace() {
    use meerai_common::secrets::{Credential, SecretStore};
    use meerai_hub::{CreateTriggerRequest, HubRunner, UpdateTriggerRequest};
    use meerai_store::{HubTriggerKind, HubWebhookAuthMode};

    let db_dir = TempDir::new().unwrap();
    let dir1 = TempDir::new().unwrap();
    let dir2 = TempDir::new().unwrap();

    let store = Store::open(db_dir.path().join("store.db")).unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runner = HubRunner::with_secrets(
        store.clone(),
        SessionRegistry::new(),
        opener,
        secrets.clone(),
        None,
        default_runtime(),
    )
    .unwrap();

    let ws1 = runner
        .register_workspace(RegisterWorkspaceRequest {
            path: dir1.path().to_string_lossy().to_string(),
            orchestrator_name: Some("orch-1".into()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();
    let ws2 = runner
        .register_workspace(RegisterWorkspaceRequest {
            path: dir2.path().to_string_lossy().to_string(),
            orchestrator_name: Some("orch-2".into()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();

    let a1 = runner
        .create_agent(CreateAgentRequest {
            name: "w1".into(),
            workspace: ws1.workspace.clone(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Content,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::OnException,
            run_deadline_secs: 600,
            max_cost_usd: None,
            cost_window: Some(meerai_store::HubCostWindow::Daily),
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();
    let a2 = runner
        .create_agent(CreateAgentRequest {
            name: "w2".into(),
            workspace: ws1.workspace.clone(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Content,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::OnException,
            run_deadline_secs: 600,
            max_cost_usd: None,
            cost_window: Some(meerai_store::HubCostWindow::Daily),
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();
    let other_ws_agent = runner
        .create_agent(CreateAgentRequest {
            name: "other".into(),
            workspace: ws2.workspace.clone(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Content,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::OnException,
            run_deadline_secs: 600,
            max_cost_usd: None,
            cost_window: Some(meerai_store::HubCostWindow::Daily),
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    let created = runner
        .create_trigger(CreateTriggerRequest {
            agent_id: a1.id.clone(),
            kind: HubTriggerKind::Webhook,
            spec: "webhook".into(),
            prompt: "initial".into(),
            enabled: true,
            auth_mode: Some(HubWebhookAuthMode::Bearer),
            timezone: None,
        })
        .unwrap();
    let orig_token = created.webhook_token.unwrap();

    let cross = runner.update_trigger(
        &created.trigger.id,
        UpdateTriggerRequest {
            agent_id: Some(other_ws_agent.id),
            ..Default::default()
        },
    );
    assert!(matches!(cross, Err(HubError::Forbidden(_))));

    let updated = runner
        .update_trigger(
            &created.trigger.id,
            UpdateTriggerRequest {
                agent_id: Some(a2.id.clone()),
                prompt: Some("updated prompt".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(updated.agent_id, a2.id);
    assert_eq!(updated.prompt, "updated prompt");
    assert_eq!(updated.id, created.trigger.id);
    let stored = secrets
        .read_credential(&format!("hub:webhook:{}", created.trigger.id))
        .unwrap()
        .unwrap();
    assert!(matches!(stored, Credential::Webhook(t) if t == orig_token));
}
