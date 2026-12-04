use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use meerai_agents::{
    AbortCause, AgentCommand, AgentEvent, ApprovalRequest, CallId, ItemDelta, ItemId,
    RoutingCoordinator, SessionItem, TurnEndReason, TurnId,
};
use meerai_common::secrets::MemorySecretStore;
use meerai_common::settings::{ModelRoute, RoutingSettings, TaskType};
use meerai_core::{ApprovalPreview, EffectClass, ToolObservation};
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    CreateAgentRequest, DecideApprovalRequest, HubEngine, HubEngineConfig, HubError,
    HubRuntimeConfig, InboxItemKind, RegisterWorkspaceRequest, WorkspaceOverviewDto,
};
use meerai_policy::ApprovalMode;
use meerai_session::{
    ApprovalDecision, ApprovalKind, ContentBlock, GrantScope, InputSource, LoggedEvent, RequestId,
    Seq, SessionEvent, SessionId, SessionSummary, StreamDigest, Usage,
};
use meerai_store::{
    HubAgent, HubAgentRole, HubAgentState, HubNotifyMode, HubParkedReason, HubRun, HubRunOrigin,
    HubRunState, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun, Store, UsageEntry,
};
use tempfile::TempDir;
use tokio::sync::mpsc;

struct FakeWorkerHandle {
    cmd_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AgentCommand>>>,
    event_tx: Option<mpsc::UnboundedSender<AgentEvent>>,
}

struct PersistedFakeOpener {
    store: Store,
    next_id: Mutex<u64>,
    next_seq: Mutex<u64>,
    events: Mutex<HashMap<String, Vec<LoggedEvent>>>,
    workers: Mutex<HashMap<String, Vec<FakeWorkerHandle>>>,
    open_hub_max_turn_secs: Mutex<Vec<u64>>,
    heal_count: Mutex<HashMap<String, usize>>,
}

impl PersistedFakeOpener {
    fn new(store: Store) -> Self {
        Self {
            store,
            next_id: Mutex::new(1),
            next_seq: Mutex::new(1),
            events: Mutex::new(HashMap::new()),
            workers: Mutex::new(HashMap::new()),
            open_hub_max_turn_secs: Mutex::new(Vec::new()),
            heal_count: Mutex::new(HashMap::new()),
        }
    }

    fn seed_events(&self, session_id: &str, logged: Vec<LoggedEvent>) {
        self.events
            .lock()
            .unwrap()
            .insert(session_id.to_string(), logged);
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

    fn heal_dangling(&self, session_id: &str) {
        let mut map = self.events.lock().unwrap();
        let Some(list) = map.get_mut(session_id) else {
            return;
        };
        let mut resolved: std::collections::HashSet<String> = std::collections::HashSet::new();
        for item in list.iter() {
            if let SessionEvent::ToolResult { call_id, .. } = &item.event {
                resolved.insert(call_id.to_string());
            }
        }
        let missing: Vec<CallId> = list
            .iter()
            .filter_map(|item| match &item.event {
                SessionEvent::ToolCall { call_id, .. } if !resolved.contains(call_id.as_str()) => {
                    Some(call_id.clone())
                }
                _ => None,
            })
            .collect();
        if !missing.is_empty() {
            let mut count = self.heal_count.lock().unwrap();
            *count.entry(session_id.to_string()).or_insert(0) += 1;
            let mut seq_guard = self.next_seq.lock().unwrap();
            for call_id in missing {
                let seq = Seq(*seq_guard);
                *seq_guard += 1;
                list.push(LoggedEvent {
                    ts_ms: 999,
                    seq,
                    event: SessionEvent::ToolResult {
                        call_id,
                        output: ToolObservation::error("interrupted"),
                    },
                });
            }
        }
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
impl SessionOpener for PersistedFakeOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        self.heal_dangling(id.as_str());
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
        max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        self.open_hub_max_turn_secs
            .lock()
            .unwrap()
            .push(max_turn_secs);
        self.open_session(id).await
    }

    async fn create_hub_session(
        &self,
        cwd: &Path,
        _agent_id: &str,
        max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        self.open_hub_max_turn_secs
            .lock()
            .unwrap()
            .push(max_turn_secs);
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
        self.heal_dangling(id.as_str());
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

fn new_engine(
    dir: &Path,
    store: Store,
    opener: Arc<PersistedFakeOpener>,
    runtime: HubRuntimeConfig,
) -> HubEngine {
    HubEngine::new(
        HubEngineConfig {
            config_dir: None,
            data_dir: Some(dir.to_path_buf()),
            runtime,
        },
        store,
        opener,
        SessionRegistry::new(),
        Arc::new(MemorySecretStore::new()),
    )
    .unwrap()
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

async fn wait_for_worker(opener: &PersistedFakeOpener, session_id: &str) -> FakeWorkerHandle {
    for _ in 0..80 {
        if let Some(w) = opener.pop_worker(session_id) {
            return w;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("worker for {session_id} was not opened");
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
    profile: HubToolProfile,
    isolation: HubWorkspaceIsolation,
    deadline_secs: u64,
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
            approval_mode: "ask".into(),
            tool_profile: profile,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: isolation,
            notify_manager: HubNotifyMode::Never,
            run_deadline_secs: deadline_secs,
            max_cost_usd,
            cost_window: None,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap()
}

#[tokio::test]
async fn ac_2_1_interrupted_parked_approval_survives_restart_and_reruns() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-a");
    std::fs::create_dir_all(&ws).unwrap();
    let db_path = dir.path().join("store.db");

    let opener = Arc::new(PersistedFakeOpener::new(Store::open(&db_path).unwrap()));
    let engine1 = new_engine(
        dir.path(),
        Store::open(&db_path).unwrap(),
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    let orch = register_ws(&engine1, &ws, "orch-a").orchestrator.unwrap();
    let started = engine1
        .runner()
        .run_manual(&orch.id, "Deploy release".to_string())
        .await
        .unwrap();
    let worker1 = wait_for_worker(&opener, &started.session_id).await;
    let cmd = worker1.cmd_rx.lock().await.recv().await.unwrap();
    assert!(matches!(cmd, AgentCommand::SubmitPrompt(ref p) if p == "Deploy release"));
    wait_for_run_state(&engine1, &started.id, HubRunState::Running).await;

    let req_id = RequestId::from_raw("apr-restart-1");
    let turn_id = TurnId::from("t-restart-1");
    let preview = ApprovalPreview {
        title: "Run deploy script".into(),
        detail: "deploy.sh".into(),
    };
    opener.push_event(
        &started.session_id,
        100,
        SessionEvent::ApprovalRequested {
            request_id: req_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview: preview.clone(),
        },
    );
    worker1
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: req_id.clone(),
                turn_id,
                kind: ApprovalKind::ToolCall,
                preview,
                effect: Some(EffectClass::Execute),
            },
        })
        .unwrap();

    let parked = wait_for_run_state(&engine1, &started.id, HubRunState::Parked).await;
    assert_eq!(parked.parked_reason, Some(HubParkedReason::Approval));

    let inbox = engine1.runner().list_inbox(None).await.unwrap();
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].kind, InboxItemKind::Approval);
    assert!(!inbox[0].interrupted);

    engine1.shutdown();
    drop(worker1);

    let engine2 = new_engine(
        dir.path(),
        Store::open(&db_path).unwrap(),
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    let reconciled = wait_for_run_state(&engine2, &started.id, HubRunState::Interrupted).await;
    assert!(reconciled.error.as_deref().unwrap().contains("restart"));

    let inbox2 = engine2.runner().list_inbox(None).await.unwrap();
    assert_eq!(inbox2.len(), 1);
    assert!(inbox2[0].interrupted);

    let decide_resp = engine2
        .runner()
        .decide_inbox_approval(
            &started.session_id,
            req_id.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::AcceptForSession,
                scope: None,
                rerun: true,
                prompt: Some("Continue deploy after approval".into()),
            },
        )
        .await
        .unwrap();
    assert!(decide_resp.resolved);
    let rerun = decide_resp.rerun.expect("expected continuation rerun");
    assert_eq!(rerun.origin, HubRunOrigin::Manual);

    assert!(
        opener
            .events_for(&started.session_id)
            .iter()
            .any(|ev| matches!(
                &ev.event,
                SessionEvent::ApprovalDecided {
                    request_id,
                    decision: ApprovalDecision::AcceptForSession,
                    scope: Some(GrantScope::Session),
                } if *request_id == req_id
            ))
    );

    let worker2 = wait_for_worker(&opener, &started.session_id).await;
    let cmd2 = worker2.cmd_rx.lock().await.recv().await.unwrap();
    assert!(matches!(cmd2, AgentCommand::SubmitPrompt(ref p) if p.contains("Continue deploy")));
    worker2
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-restart-2"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine2, &rerun.id, HubRunState::Done).await;

    let inbox_after = engine2.runner().list_inbox(None).await.unwrap();
    assert!(inbox_after.is_empty());

    engine2.shutdown();
}

#[tokio::test]
async fn ac_2_2_spend_cap_refuses_pre_dispatch_and_cancels_mid_run() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-budget");
    std::fs::create_dir_all(&ws).unwrap();
    let db_path = dir.path().join("store.db");

    let store = Store::open(&db_path).unwrap();
    let opener = Arc::new(PersistedFakeOpener::new(store.clone()));
    let engine = new_engine(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    register_ws(&engine, &ws, "orch-b");
    let capped = create_worker(
        &engine,
        &ws,
        "capped-worker",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        Some(1.00),
    );

    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, agent_id, created_at_ms, updated_at_ms)
                 VALUES ('prior-ses', '/tmp', '/tmp', ?1, 1, 1)",
                [&capped.id],
            )?;
            Ok(())
        })
        .unwrap();
    store
        .usage()
        .record(&UsageEntry {
            session_id: "prior-ses".into(),
            parent_session_id: None,
            turn_id: None,
            agent_id: Some(capped.id.clone()),
            task_type: None,
            provider: "openai".into(),
            model: "gpt-4o".into(),
            prompt_tokens: 100,
            completion_tokens: 50,
            cached_tokens: 0,
            est_cost_usd: Some(1.05),
            ts_ms: 10,
        })
        .unwrap();

    let err = engine
        .runner()
        .run_manual(&capped.id, "Over budget".to_string())
        .await
        .unwrap_err();
    assert!(matches!(err, HubError::BudgetExceeded(_)));

    let live_capped = create_worker(
        &engine,
        &ws,
        "midrun-worker",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        Some(1.00),
    );
    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, agent_id, created_at_ms, updated_at_ms)
                 VALUES ('prior-ses-2', '/tmp', '/tmp', ?1, 1, 1)",
                [&live_capped.id],
            )?;
            Ok(())
        })
        .unwrap();
    store
        .usage()
        .record(&UsageEntry {
            session_id: "prior-ses-2".into(),
            parent_session_id: None,
            turn_id: None,
            agent_id: Some(live_capped.id.clone()),
            task_type: None,
            provider: "openai".into(),
            model: "gpt-4o".into(),
            prompt_tokens: 50,
            completion_tokens: 20,
            cached_tokens: 0,
            est_cost_usd: Some(0.80),
            ts_ms: 10,
        })
        .unwrap();

    let started = engine
        .runner()
        .run_manual(&live_capped.id, "Expensive analysis".to_string())
        .await
        .unwrap();
    let worker = wait_for_worker(&opener, &started.session_id).await;
    let _ = worker.cmd_rx.lock().await.recv().await.unwrap();
    let turn_id = TurnId::from("t-cap");
    let tx = worker.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: turn_id.clone(),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx.send(AgentEvent::UsageUpdated {
        usage: Usage::default(),
        cumulative: Usage::default(),
        est_cost_usd: Some(0.25),
    })
    .unwrap();

    let cancel_cmd =
        tokio::time::timeout(Duration::from_secs(2), worker.cmd_rx.lock().await.recv())
            .await
            .unwrap()
            .unwrap();
    assert_eq!(cancel_cmd, AgentCommand::Cancel);
    tx.send(AgentEvent::TurnCompleted {
        turn_id,
        reason: TurnEndReason::Aborted {
            cause: AbortCause::Cancelled,
        },
    })
    .unwrap();

    let failed = wait_for_run_state(&engine, &started.id, HubRunState::Failed).await;
    assert!(failed.error.as_deref().unwrap().contains("spend cap"));

    engine.shutdown();
}

#[tokio::test]
async fn ac_2_3_concurrency_semaphore_parked_permit_release_and_workspace_write_lock() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("ws-a");
    let ws_b = dir.path().join("ws-b");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();

    // Part A: max_concurrent_runs = 1, parking run 1 lets run 2 start immediately.
    {
        let store = Store::open(dir.path().join("sem.db")).unwrap();
        let opener = Arc::new(PersistedFakeOpener::new(store.clone()));
        let engine = new_engine(
            dir.path(),
            store,
            opener.clone(),
            HubRuntimeConfig {
                max_concurrent_runs: 1,
                ..Default::default()
            },
        );

        let a1 = create_worker(
            &engine,
            &ws_a,
            "a1",
            HubToolProfile::Readonly,
            HubWorkspaceIsolation::SharedLock,
            60,
            None,
        );
        let a2 = create_worker(
            &engine,
            &ws_b,
            "a2",
            HubToolProfile::Readonly,
            HubWorkspaceIsolation::SharedLock,
            60,
            None,
        );

        let run1 = engine
            .runner()
            .run_manual(&a1.id, "first".to_string())
            .await
            .unwrap();
        let w1 = wait_for_worker(&opener, &run1.session_id).await;
        let _ = w1.cmd_rx.lock().await.recv().await.unwrap();
        wait_for_run_state(&engine, &run1.id, HubRunState::Running).await;

        let run2 = engine
            .runner()
            .run_manual(&a2.id, "second".to_string())
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        let runs = engine
            .runner()
            .store()
            .hub()
            .list_runs(None, None, 200)
            .unwrap();
        assert_eq!(
            runs.iter().find(|r| r.id == run2.id).unwrap().state,
            HubRunState::Queued
        );

        let tx1 = w1.event_tx.as_ref().unwrap();
        tx1.send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t1"),
            model: "gpt-4o".into(),
        })
        .unwrap();
        tx1.send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: RequestId::from_raw("apr-sem"),
                turn_id: TurnId::from("t1"),
                kind: ApprovalKind::ToolCall,
                preview: ApprovalPreview {
                    title: "Read".into(),
                    detail: "f".into(),
                },
                effect: Some(EffectClass::Read),
            },
        })
        .unwrap();
        wait_for_run_state(&engine, &run1.id, HubRunState::Parked).await;
        wait_for_run_state(&engine, &run2.id, HubRunState::Running).await;

        let response = engine
            .runner()
            .decide_inbox_approval(
                &run1.session_id,
                "apr-sem",
                DecideApprovalRequest {
                    decision: ApprovalDecision::Accept,
                    scope: None,
                    rerun: false,
                    prompt: None,
                },
            )
            .await
            .unwrap();
        assert!(!response.resolved);
        let mut commands = w1.cmd_rx.lock().await;
        assert!(
            tokio::time::timeout(Duration::from_millis(60), commands.recv())
                .await
                .is_err()
        );

        let w2 = wait_for_worker(&opener, &run2.session_id).await;
        w2.event_tx
            .as_ref()
            .unwrap()
            .send(AgentEvent::TurnCompleted {
                turn_id: TurnId::from("t2"),
                reason: TurnEndReason::Completed,
            })
            .unwrap();
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(2), commands.recv()).await.unwrap(),
            Some(AgentCommand::Approve { request_id, .. }) if request_id.as_str() == "apr-sem"
        ));
        wait_for_run_state(&engine, &run1.id, HubRunState::Running).await;

        engine.shutdown();
    }

    // Part B: per-workspace SharedLock serializes two writers in ws_a while ws_b runs concurrently.
    {
        let store = Store::open(dir.path().join("wlock.db")).unwrap();
        let opener = Arc::new(PersistedFakeOpener::new(store.clone()));
        let engine = new_engine(
            dir.path(),
            store,
            opener.clone(),
            HubRuntimeConfig {
                max_concurrent_runs: 4,
                ..Default::default()
            },
        );

        let w_a1 = create_worker(
            &engine,
            &ws_a,
            "writer-a1",
            HubToolProfile::Full,
            HubWorkspaceIsolation::SharedLock,
            60,
            None,
        );
        let w_a2 = create_worker(
            &engine,
            &ws_a,
            "writer-a2",
            HubToolProfile::Full,
            HubWorkspaceIsolation::SharedLock,
            60,
            None,
        );
        let w_b1 = create_worker(
            &engine,
            &ws_b,
            "writer-b1",
            HubToolProfile::Full,
            HubWorkspaceIsolation::SharedLock,
            60,
            None,
        );

        let r_a1 = engine
            .runner()
            .run_manual(&w_a1.id, "edit a1".to_string())
            .await
            .unwrap();
        let h_a1 = wait_for_worker(&opener, &r_a1.session_id).await;
        let _ = h_a1.cmd_rx.lock().await.recv().await.unwrap();
        wait_for_run_state(&engine, &r_a1.id, HubRunState::Running).await;

        let r_a2 = engine
            .runner()
            .run_manual(&w_a2.id, "edit a2".to_string())
            .await
            .unwrap();
        let r_b1 = engine
            .runner()
            .run_manual(&w_b1.id, "edit b1".to_string())
            .await
            .unwrap();

        wait_for_run_state(&engine, &r_b1.id, HubRunState::Running).await;
        let runs = engine
            .runner()
            .store()
            .hub()
            .list_runs(None, None, 200)
            .unwrap();
        assert_eq!(
            runs.iter().find(|r| r.id == r_a2.id).unwrap().state,
            HubRunState::Queued
        );

        h_a1.event_tx
            .as_ref()
            .unwrap()
            .send(AgentEvent::TurnCompleted {
                turn_id: TurnId::from("ta1"),
                reason: TurnEndReason::Completed,
            })
            .unwrap();
        wait_for_run_state(&engine, &r_a1.id, HubRunState::Done).await;
        wait_for_run_state(&engine, &r_a2.id, HubRunState::Running).await;

        engine.shutdown();
    }
}

#[tokio::test]
async fn ac_2_4_reconciler_marks_running_interrupted_and_heals_once() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-heal");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("heal.db")).unwrap();
    let opener = Arc::new(PersistedFakeOpener::new(store.clone()));

    let hub = store.hub();
    let agent = hub
        .create_agent(&NewHubAgent {
            name: "heal-agent".into(),
            workspace: ws.to_string_lossy().to_string(),
            role: HubAgentRole::Orchestrator,
            state: HubAgentState::Active,
            managed_by: None,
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
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 600,
            max_cost_usd: None,
            cost_window: meerai_store::HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();
    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES ('crash-ses', ?1, ?1, 1, 1)",
                [&agent.workspace],
            )?;
            Ok(())
        })
        .unwrap();
    hub.attach_session_to_agent("crash-ses", &agent.id, None)
        .unwrap();
    let stale_run = hub
        .create_run(&NewHubRun {
            agent_id: agent.id.clone(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            session_id: "crash-ses".into(),
            prompt: "crashed mid tool".into(),
            origin: HubRunOrigin::Manual,
            state: HubRunState::Running,
        })
        .unwrap();
    opener.seed_events(
        "crash-ses",
        vec![LoggedEvent {
            ts_ms: 10,
            seq: Seq(1),
            event: SessionEvent::ToolCall {
                call_id: CallId::from_raw("dangling-1"),
                name: "code-shell".into(),
                args: "{}".into(),
            },
        }],
    );

    let engine = new_engine(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    let reconciled = wait_for_run_state(&engine, &stale_run.id, HubRunState::Interrupted).await;
    assert!(reconciled.error.is_some());

    let next = engine
        .runner()
        .run_manual(&agent.id, "recover".to_string())
        .await
        .unwrap();
    let worker = wait_for_worker(&opener, &next.session_id).await;
    let _ = worker.cmd_rx.lock().await.recv().await.unwrap();
    assert_eq!(
        *opener
            .heal_count
            .lock()
            .unwrap()
            .get("crash-ses")
            .unwrap_or(&0),
        1
    );
    opener.heal_dangling("crash-ses");
    assert_eq!(
        *opener
            .heal_count
            .lock()
            .unwrap()
            .get("crash-ses")
            .unwrap_or(&0),
        1
    );

    engine.shutdown();
}

#[tokio::test]
async fn ac_2_5_active_deadline_pauses_while_parked_and_enforces_when_active() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-deadline");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("deadline.db")).unwrap();
    let opener = Arc::new(PersistedFakeOpener::new(store.clone()));

    let engine = new_engine(
        dir.path(),
        store,
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    register_ws(&engine, &ws, "orch-d");
    let agent = create_worker(
        &engine,
        &ws,
        "tight-deadline",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        1,
        None,
    );

    let r1 = engine
        .runner()
        .run_manual(&agent.id, "Wait on approval then finish".to_string())
        .await
        .unwrap();
    let w1 = wait_for_worker(&opener, &r1.session_id).await;
    let _ = w1.cmd_rx.lock().await.recv().await.unwrap();
    assert!(
        opener
            .open_hub_max_turn_secs
            .lock()
            .unwrap()
            .iter()
            .all(|&s| s == 0)
    );

    let req_id = RequestId::from_raw("apr-dl-1");
    let turn_id = TurnId::from("t-dl-1");
    let tx = w1.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: turn_id.clone(),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx.send(AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: req_id.clone(),
            turn_id: turn_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview: ApprovalPreview {
                title: "Edit".into(),
                detail: "a.rs".into(),
            },
            effect: Some(EffectClass::Write),
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &r1.id, HubRunState::Parked).await;

    tokio::time::sleep(Duration::from_millis(1_150)).await;
    assert!(w1.cmd_rx.lock().await.try_recv().is_err());

    engine
        .runner()
        .decide_inbox_approval(
            &r1.session_id,
            req_id.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::Accept,
                scope: None,
                rerun: false,
                prompt: None,
            },
        )
        .await
        .unwrap();
    let approve_cmd = w1.cmd_rx.lock().await.recv().await.unwrap();
    assert!(matches!(approve_cmd, AgentCommand::Approve { .. }));
    tx.send(AgentEvent::ApprovalResolved { request_id: req_id })
        .unwrap();
    wait_for_run_state(&engine, &r1.id, HubRunState::Running).await;
    tx.send(AgentEvent::TurnCompleted {
        turn_id,
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &r1.id, HubRunState::Done).await;

    let r2 = engine
        .runner()
        .run_manual(&agent.id, "Hang forever".to_string())
        .await
        .unwrap();
    let _ = w1.cmd_rx.lock().await.recv().await.unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t-dl-2"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    let cancel_cmd = tokio::time::timeout(Duration::from_secs(3), w1.cmd_rx.lock().await.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cancel_cmd, AgentCommand::Cancel);
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t-dl-2"),
        reason: TurnEndReason::Aborted {
            cause: AbortCause::Timeout,
        },
    })
    .unwrap();
    let timed_out = wait_for_run_state(&engine, &r2.id, HubRunState::Failed).await;
    assert!(timed_out.error.as_deref().unwrap().contains("deadline"));

    engine.shutdown();
}

#[tokio::test]
async fn ac_2_6_lossless_lifecycle_under_delta_burst_and_worker_panic_cleanup() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-crash");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("crash.db")).unwrap();
    let opener = Arc::new(PersistedFakeOpener::new(store.clone()));

    let engine = new_engine(
        dir.path(),
        store,
        opener.clone(),
        HubRuntimeConfig {
            max_concurrent_runs: 1,
            ..Default::default()
        },
    );

    let w1_agent = create_worker(
        &engine,
        &ws,
        "panicky",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        None,
    );
    let w2_agent = create_worker(
        &engine,
        &ws,
        "healthy",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        None,
    );

    let r1 = engine
        .runner()
        .run_manual(&w1_agent.id, "Burst then panic".to_string())
        .await
        .unwrap();
    let mut w1 = wait_for_worker(&opener, &r1.session_id).await;
    let _ = w1.cmd_rx.lock().await.recv().await.unwrap();

    let r2 = engine
        .runner()
        .run_manual(&w2_agent.id, "Run after panic".to_string())
        .await
        .unwrap();

    let item_id = ItemId::from("msg-burst");
    {
        let tx1 = w1.event_tx.as_ref().unwrap();
        tx1.send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t-burst"),
            model: "gpt-4o".into(),
        })
        .unwrap();
        tx1.send(AgentEvent::ItemStarted {
            item: SessionItem::AgentMessage {
                id: item_id.clone(),
                text: String::new(),
            },
        })
        .unwrap();
        for _ in 0..10_000 {
            tx1.send(AgentEvent::ItemDelta {
                item_id: item_id.clone(),
                delta: ItemDelta::AgentText("a".into()),
            })
            .unwrap();
        }
    }
    drop(w1.event_tx.take());

    let crashed = wait_for_run_state(&engine, &r1.id, HubRunState::Failed).await;
    assert!(crashed.error.as_deref().unwrap().contains("exited"));

    let w2 = wait_for_worker(&opener, &r2.session_id).await;
    let _ = w2.cmd_rx.lock().await.recv().await.unwrap();
    w2.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-ok"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &r2.id, HubRunState::Done).await;

    engine.shutdown();
}

#[tokio::test]
async fn ac_2_7_shared_routing_coordinator_has_no_shared_cap_wiped_by_accept_for_session() {
    let coordinator = RoutingCoordinator::from_settings_without_cap(
        &RoutingSettings {
            routes: vec![ModelRoute {
                task_type: TaskType::Default,
                provider: "openai".into(),
                model: "gpt-4o".into(),
                effort: None,
                max_tokens_per_turn: None,
                max_cost_usd: Some(5.0),
                max_concurrency: None,
            }],
        },
        4,
    );
    assert_eq!(coordinator.cap(), None);

    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-iso");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("iso.db")).unwrap();
    let opener = Arc::new(PersistedFakeOpener::new(store.clone()));

    let engine = new_engine(
        dir.path(),
        store,
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    let agent_a = create_worker(
        &engine,
        &ws,
        "agent-a",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        Some(1.0),
    );
    let agent_b = create_worker(
        &engine,
        &ws,
        "agent-b",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        Some(0.50),
    );

    let ra = engine
        .runner()
        .run_manual(&agent_a.id, "ask approval".to_string())
        .await
        .unwrap();
    let wa = wait_for_worker(&opener, &ra.session_id).await;
    let _ = wa.cmd_rx.lock().await.recv().await.unwrap();
    let txa = wa.event_tx.as_ref().unwrap();
    let req_a = RequestId::from_raw("apr-iso");
    txa.send(AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: req_a.clone(),
            turn_id: TurnId::from("ta"),
            kind: ApprovalKind::Spend,
            preview: ApprovalPreview {
                title: "Spend".into(),
                detail: "$1".into(),
            },
            effect: None,
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &ra.id, HubRunState::Parked).await;
    engine
        .runner()
        .decide_inbox_approval(
            &ra.session_id,
            req_a.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::AcceptForSession,
                scope: None,
                rerun: false,
                prompt: None,
            },
        )
        .await
        .unwrap();
    let _ = wa.cmd_rx.lock().await.recv().await.unwrap();
    txa.send(AgentEvent::ApprovalResolved { request_id: req_a })
        .unwrap();
    txa.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("ta"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &ra.id, HubRunState::Done).await;

    let rb = engine
        .runner()
        .run_manual(&agent_b.id, "hit own cap".to_string())
        .await
        .unwrap();
    let wb = wait_for_worker(&opener, &rb.session_id).await;
    let _ = wb.cmd_rx.lock().await.recv().await.unwrap();
    let txb = wb.event_tx.as_ref().unwrap();
    txb.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("tb"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    txb.send(AgentEvent::UsageUpdated {
        usage: Usage::default(),
        cumulative: Usage::default(),
        est_cost_usd: Some(0.60),
    })
    .unwrap();
    let cancel_b = tokio::time::timeout(Duration::from_secs(2), wb.cmd_rx.lock().await.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cancel_b, AgentCommand::Cancel);
    txb.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("tb"),
        reason: TurnEndReason::Aborted {
            cause: AbortCause::Cancelled,
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &rb.id, HubRunState::Failed).await;

    engine.shutdown();
}

#[tokio::test]
async fn bounded_live_window_and_paginated_replay() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-page");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("page.db")).unwrap();
    let opener = Arc::new(PersistedFakeOpener::new(store.clone()));

    let engine = new_engine(
        dir.path(),
        store,
        opener.clone(),
        HubRuntimeConfig {
            live_window_entries: 4,
            ..Default::default()
        },
    );

    let orch = register_ws(&engine, &ws, "orch-p").orchestrator.unwrap();
    let mut session_id = String::new();
    let mut worker: Option<FakeWorkerHandle> = None;

    for idx in 1..=3 {
        let prompt = format!("prompt-{idx}");
        let run = engine
            .runner()
            .run_manual(&orch.id, prompt.clone())
            .await
            .unwrap();
        session_id = run.session_id.clone();
        if worker.is_none() {
            worker = Some(wait_for_worker(&opener, &session_id).await);
        }
        let w = worker.as_ref().unwrap();
        let _ = w.cmd_rx.lock().await.recv().await.unwrap();

        opener.push_event(
            &session_id,
            idx * 10,
            SessionEvent::UserMessage {
                source: InputSource::User,
                content: vec![ContentBlock::Text(prompt)],
            },
        );
        let reply = format!("reply-{idx}");
        opener.push_event(
            &session_id,
            idx * 10 + 1,
            SessionEvent::AssistantMessage {
                provider: "openai".into(),
                model: "gpt-4o".into(),
                content: vec![ContentBlock::Text(reply.clone())],
                tool_calls: Vec::new(),
                call_signatures: Vec::new(),
                usage: Usage::default(),
                stream_digest: StreamDigest::default(),
            },
        );

        let tx = w.event_tx.as_ref().unwrap();
        let tid = TurnId::from(format!("tp-{idx}"));
        let iid = ItemId::from(format!("ip-{idx}"));
        tx.send(AgentEvent::TurnStarted {
            turn_id: tid.clone(),
            model: "gpt-4o".into(),
        })
        .unwrap();
        tx.send(AgentEvent::ItemCompleted {
            item: SessionItem::AgentMessage {
                id: iid,
                text: reply,
            },
        })
        .unwrap();
        tx.send(AgentEvent::TurnCompleted {
            turn_id: tid,
            reason: TurnEndReason::Completed,
        })
        .unwrap();
        wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    }

    let live_resp = engine
        .runner()
        .session_events(&session_id, None, None)
        .await
        .unwrap();
    assert_eq!(live_resp.entries.len(), 4);
    assert_eq!(live_resp.total_entries, 6);
    assert!(live_resp.has_more);
    assert_eq!(live_resp.next_before, Some(2));

    let older_resp = engine
        .runner()
        .session_events(&session_id, Some(2), Some(10))
        .await
        .unwrap();
    assert_eq!(older_resp.entries.len(), 2);
    assert!(!older_resp.has_more);
    assert_eq!(older_resp.next_before, None);

    engine.shutdown();
}

#[tokio::test]
async fn cancel_stale_approval_and_finished_run_do_not_conflict() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-stale-cancel");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("stale.db")).unwrap();
    let opener = Arc::new(PersistedFakeOpener::new(store.clone()));
    let engine = new_engine(
        dir.path(),
        store,
        opener.clone(),
        HubRuntimeConfig::default(),
    );
    let _ = register_ws(&engine, &ws, "orch-stale");
    let agent = create_worker(
        &engine,
        &ws,
        "stale-worker",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        60,
        None,
    );

    let run = engine
        .runner()
        .run_manual(&agent.id, "trigger approval".to_string())
        .await
        .unwrap();
    let w = wait_for_worker(&opener, &run.session_id).await;
    let _ = w.cmd_rx.lock().await.recv().await.unwrap();
    let tx = w.event_tx.as_ref().unwrap();
    let req_id = RequestId::from_raw("apr-stale-1");
    tx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t-stale"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx.send(AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: req_id.clone(),
            turn_id: TurnId::from("t-stale"),
            kind: ApprovalKind::ToolCall,
            preview: ApprovalPreview {
                title: "shell: echo hi".into(),
                detail: "code-shell".into(),
            },
            effect: None,
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Parked).await;

    opener.push_event(
        &run.session_id,
        1,
        SessionEvent::ApprovalRequested {
            request_id: req_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview: ApprovalPreview {
                title: "shell: echo hi".into(),
                detail: "code-shell".into(),
            },
        },
    );
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t-stale"),
        reason: TurnEndReason::Failed {
            error: "step failed".into(),
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Failed).await;

    let res = engine
        .runner()
        .decide_inbox_approval(
            &run.session_id,
            req_id.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::Cancel,
                scope: None,
                rerun: false,
                prompt: None,
            },
        )
        .await
        .unwrap();
    assert!(res.resolved);

    let stopped = engine.runner().stop_run(&run.id).unwrap();
    assert_eq!(stopped.state, HubRunState::Failed);

    engine.shutdown();
}
