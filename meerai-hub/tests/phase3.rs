use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use meerai_agents::{AgentCommand, AgentEvent, TurnEndReason, TurnId};
use meerai_common::secrets::MemorySecretStore;
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    CreateTriggerRequest, HubEngine, HubEngineConfig, HubError, HubRuntimeConfig,
    RegisterWorkspaceRequest, WorkspaceOverviewDto,
    workspace_config::{
        CronRuntimeState, cron_runtime_key, load_cron_runtime_map, save_cron_runtime_map,
    },
};

fn set_cron_next_fire_ms(store: &Store, workspace: &Path, trigger_id: &str, ms: Option<u64>) {
    let mut map = load_cron_runtime_map(store).unwrap();
    let canon = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    let key = cron_runtime_key(&canon.to_string_lossy(), trigger_id);
    map.insert(key, CronRuntimeState { next_fire_ms: ms });
    save_cron_runtime_map(store, &map).unwrap();
}
use meerai_policy::ApprovalMode;
use meerai_session::{LoggedEvent, Seq, SessionEvent, SessionId, SessionSummary};
use meerai_store::{
    HubAgentState, HubRun, HubRunOrigin, HubRunState, HubTriggerKind, HubWebhookAuthMode,
    NewHubTrigger, Store,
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
    created_cwds: Mutex<HashMap<String, String>>,
    workers: Mutex<HashMap<String, Vec<FakeWorkerHandle>>>,
}

impl FakeOpener {
    fn new(store: Store) -> Self {
        Self {
            store,
            next_id: Mutex::new(1),
            next_seq: Mutex::new(1),
            events: Mutex::new(HashMap::new()),
            created_cwds: Mutex::new(HashMap::new()),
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
        self.created_cwds
            .lock()
            .unwrap()
            .insert(session_id.to_string(), cwd_str.clone());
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

fn engine_cfg(dir: &Path, scheduler_enabled: bool) -> HubEngineConfig {
    HubEngineConfig {
        data_dir: Some(dir.to_path_buf()),
        config_dir: None,
        runtime: HubRuntimeConfig {
            scheduler_enabled,
            ..Default::default()
        },
    }
}

fn start_engine(
    dir: &Path,
    scheduler_enabled: bool,
    store: Store,
    opener: Arc<FakeOpener>,
) -> HubEngine {
    HubEngine::new(
        engine_cfg(dir, scheduler_enabled),
        store,
        opener,
        SessionRegistry::new(),
        Arc::new(MemorySecretStore::default()),
    )
    .unwrap()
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

async fn complete_run_on_worker(
    engine: &HubEngine,
    worker: &FakeWorkerHandle,
    run: &HubRun,
    expected_prompt: &str,
    turn_label: &str,
) {
    let cmd = worker.cmd_rx.lock().await.recv().await.unwrap();
    assert!(
        matches!(cmd, AgentCommand::SubmitPrompt(ref p) if p == expected_prompt),
        "unexpected command for run {}: {cmd:?}",
        run.id
    );
    let tx = worker.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from(turn_label),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from(turn_label),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(engine, &run.id, HubRunState::Done).await;
}

async fn complete_triggered_run(
    engine: &HubEngine,
    opener: &FakeOpener,
    run: &HubRun,
    expected_prompt: &str,
    turn_label: &str,
) {
    let worker = wait_for_worker(opener, &run.session_id).await;
    complete_run_on_worker(engine, &worker, run, expected_prompt, turn_label).await;
}

#[tokio::test]
async fn ac_3_1_interval_trigger_fires_exact_count_with_prompt_and_no_duplicates() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-ci");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), false, store, opener.clone());

    let orch = register_ws(&engine, &ws, "orch-ci").orchestrator.unwrap();

    let created = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id.clone(),
            kind: HubTriggerKind::Schedule,
            spec: "every 1m".into(),
            timezone: None,
            prompt: "Check CI".into(),
            enabled: true,
            auth_mode: None,
        })
        .unwrap();
    let trigger = created.trigger;
    let t_due = trigger.next_fire_ms.unwrap();

    // Advance across 10 one-minute intervals, mixing duplicate ticks at identical and mid-interval times.
    let mut fired_ids = Vec::new();
    let mut worker: Option<FakeWorkerHandle> = None;
    for step in 0..10u64 {
        let ms = t_due + step * 60_000;
        let first = engine.runner().tick_schedules_at(ms).await.unwrap();
        assert_eq!(first.len(), 1, "expected 1 run at step {step}");
        assert_eq!(first[0].origin, HubRunOrigin::Schedule);
        assert_eq!(first[0].trigger_id.as_deref(), Some(trigger.id.as_str()));
        assert_eq!(first[0].prompt, "Check CI");
        fired_ids.push(first[0].id.clone());

        // Duplicate tick at same timestamp and at +30s must not fire again.
        let dup_same = engine.runner().tick_schedules_at(ms).await.unwrap();
        assert!(dup_same.is_empty());
        let dup_mid = engine
            .runner()
            .tick_schedules_at(ms + 30_000)
            .await
            .unwrap();
        assert!(dup_mid.is_empty());

        if worker.is_none() {
            worker = Some(wait_for_worker(&opener, &first[0].session_id).await);
        }
        complete_run_on_worker(
            &engine,
            worker.as_ref().unwrap(),
            &first[0],
            "Check CI",
            &format!("t-ci-{step}"),
        )
        .await;
    }

    assert_eq!(fired_ids.len(), 10);
    let all_runs = engine
        .runner()
        .store()
        .hub()
        .list_runs(None, None, 200)
        .unwrap();
    let sched_runs: Vec<_> = all_runs
        .into_iter()
        .filter(|r| r.trigger_id.as_deref() == Some(trigger.id.as_str()))
        .collect();
    assert_eq!(sched_runs.len(), 10);
    assert!(sched_runs.iter().all(|r| r.state == HubRunState::Done));

    engine.shutdown();
}

#[tokio::test]
async fn ac_3_2_missed_schedule_fires_once_on_startup_and_advances_past_now() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-catchup");
    std::fs::create_dir_all(&ws).unwrap();

    // Part A: deterministic simulated clock catch-up (5 minutes overdue at startup -> 1 run, next_fire_ms > now).
    {
        let store = Store::open(dir.path().join("part_a.db")).unwrap();
        let opener = Arc::new(FakeOpener::new(store.clone()));
        let engine = start_engine(dir.path(), false, store.clone(), opener.clone());

        let orch = register_ws(&engine, &ws, "orch-a").orchestrator.unwrap();
        let trigger = engine
            .runner()
            .create_trigger(CreateTriggerRequest {
                agent_id: orch.id.clone(),
                kind: HubTriggerKind::Schedule,
                spec: "every 1m".into(),
                timezone: None,
                prompt: "Catch up once".into(),
                enabled: true,
                auth_mode: None,
            })
            .unwrap()
            .trigger;
        set_cron_next_fire_ms(&store, &ws, &trigger.id, Some(100_000));

        let now = 400_000;
        let fired = engine.runner().tick_schedules_at(now).await.unwrap();
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].trigger_id.as_deref(), Some(trigger.id.as_str()));
        complete_triggered_run(&engine, &opener, &fired[0], "Catch up once", "t-catch").await;

        let second = engine
            .runner()
            .tick_schedules_at(now + 1_000)
            .await
            .unwrap();
        assert!(second.is_empty());

        let updated = engine
            .runner()
            .list_triggers(None, Some(&orch.id))
            .unwrap()
            .into_iter()
            .find(|t| t.id == trigger.id)
            .unwrap();
        assert!(
            updated.next_fire_ms.unwrap() > now,
            "next_fire_ms {:?} must advance past {now}",
            updated.next_fire_ms
        );
        engine.shutdown();
    }

    // Part B: live background scheduler ticks on startup when a persisted trigger is past due.
    {
        let db_path = dir.path().join("part_b.db");
        let store1 = Store::open(&db_path).unwrap();
        let opener1 = Arc::new(FakeOpener::new(store1.clone()));
        let engine1 = start_engine(dir.path(), false, store1.clone(), opener1);
        let orch = register_ws(&engine1, &ws, "orch-b").orchestrator.unwrap();
        let trigger = engine1
            .runner()
            .create_trigger(CreateTriggerRequest {
                agent_id: orch.id.clone(),
                kind: HubTriggerKind::Schedule,
                spec: "every 1h".into(),
                timezone: None,
                prompt: "Hourly health check".into(),
                enabled: true,
                auth_mode: None,
            })
            .unwrap()
            .trigger;
        set_cron_next_fire_ms(&store1, &ws, &trigger.id, Some(100_000));
        engine1.shutdown();

        let store2 = Store::open(&db_path).unwrap();
        let opener2 = Arc::new(FakeOpener::new(store2.clone()));
        let engine2 = start_engine(dir.path(), true, store2.clone(), opener2.clone());

        let mut caught_up_run = None;
        for _ in 0..80 {
            let runs = engine2
                .runner()
                .store()
                .hub()
                .list_runs(None, None, 200)
                .unwrap();
            if let Some(run) = runs
                .into_iter()
                .find(|r| r.trigger_id.as_deref() == Some(trigger.id.as_str()))
            {
                caught_up_run = Some(run);
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let run = caught_up_run.expect("startup scheduler tick did not fire overdue trigger");
        complete_triggered_run(&engine2, &opener2, &run, "Hourly health check", "t-startup").await;

        tokio::time::sleep(Duration::from_millis(120)).await;
        let runs = engine2
            .runner()
            .store()
            .hub()
            .list_runs(None, None, 200)
            .unwrap();
        assert_eq!(runs.len(), 1);
        let refreshed = engine2
            .runner()
            .list_triggers(None, Some(&orch.id))
            .unwrap()
            .into_iter()
            .find(|t| t.id == trigger.id)
            .unwrap();
        assert!(refreshed.next_fire_ms.unwrap() > 100_000);

        engine2.shutdown();
    }
}

#[tokio::test]
async fn ac_3_3_disabled_trigger_and_paused_agent_advance_without_enqueuing_runs() {
    let dir = TempDir::new().unwrap();
    let ws1 = dir.path().join("biz-disabled");
    let ws2 = dir.path().join("biz-paused");
    std::fs::create_dir_all(&ws1).unwrap();
    std::fs::create_dir_all(&ws2).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), false, store.clone(), opener);

    let active_orch = register_ws(&engine, &ws1, "orch-active")
        .orchestrator
        .unwrap();
    let paused_orch = register_ws(&engine, &ws2, "orch-paused")
        .orchestrator
        .unwrap();
    engine
        .runner()
        .set_agent_state(&paused_orch.id, HubAgentState::Paused)
        .unwrap();

    let disabled_trigger = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: active_orch.id.clone(),
            kind: HubTriggerKind::Schedule,
            spec: "every 1m".into(),
            timezone: None,
            prompt: "Should not run (disabled)".into(),
            enabled: false,
            auth_mode: None,
        })
        .unwrap()
        .trigger;
    set_cron_next_fire_ms(&store, &ws1, &disabled_trigger.id, Some(100_000));
    let paused_trigger = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: paused_orch.id.clone(),
            kind: HubTriggerKind::Schedule,
            spec: "every 1m".into(),
            timezone: None,
            prompt: "Should not run (paused)".into(),
            enabled: true,
            auth_mode: None,
        })
        .unwrap()
        .trigger;
    set_cron_next_fire_ms(&store, &ws2, &paused_trigger.id, Some(100_000));

    let now = 400_000;
    let fired = engine.runner().tick_schedules_at(now).await.unwrap();
    assert!(fired.is_empty());

    let runs = engine
        .runner()
        .store()
        .hub()
        .list_runs(None, None, 200)
        .unwrap();
    assert!(runs.is_empty());

    let listed = engine.runner().list_triggers(None, None).unwrap();
    let t1 = listed
        .iter()
        .find(|t| t.id == disabled_trigger.id)
        .unwrap()
        .clone();
    let t2 = listed
        .iter()
        .find(|t| t.id == paused_trigger.id)
        .unwrap()
        .clone();
    assert!(!t1.enabled);
    assert!(t2.enabled);
    assert!(t1.next_fire_ms.unwrap() > now);
    assert!(t2.next_fire_ms.unwrap() > now);

    engine.shutdown();
}

#[tokio::test]
async fn trigger_crud_and_validation() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-crud");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), false, store, opener);

    let overview = register_ws(&engine, &ws, "orch-crud");
    let orch = overview.orchestrator.unwrap();

    let bad_spec = engine.runner().create_trigger(CreateTriggerRequest {
        agent_id: orch.id.clone(),
        kind: HubTriggerKind::Schedule,
        spec: "every 0m".into(),
        timezone: None,
        prompt: "Ping".into(),
        enabled: true,
        auth_mode: None,
    });
    assert!(matches!(bad_spec, Err(HubError::BadRequest(_))));

    let bad_cron = engine.runner().create_trigger(CreateTriggerRequest {
        agent_id: orch.id.clone(),
        kind: HubTriggerKind::Schedule,
        spec: "not a cron".into(),
        timezone: None,
        prompt: "Ping".into(),
        enabled: true,
        auth_mode: None,
    });
    assert!(matches!(bad_cron, Err(HubError::BadRequest(_))));

    let empty_prompt = engine.runner().create_trigger(CreateTriggerRequest {
        agent_id: orch.id.clone(),
        kind: HubTriggerKind::Schedule,
        spec: "*/5 * * * *".into(),
        timezone: None,
        prompt: "   ".into(),
        enabled: true,
        auth_mode: None,
    });
    assert!(matches!(empty_prompt, Err(HubError::BadRequest(_))));

    let created = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id.clone(),
            kind: HubTriggerKind::Schedule,
            spec: "*/5 * * * *".into(),
            timezone: None,
            prompt: "Run 5m report".into(),
            enabled: true,
            auth_mode: None,
        })
        .unwrap()
        .trigger;
    assert_eq!(created.spec, "*/5 * * * *");
    assert!(created.next_fire_ms.is_some());

    let listed = engine
        .runner()
        .list_triggers(Some(&overview.workspace), None)
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, created.id);

    let toggled = engine
        .runner()
        .set_trigger_enabled(&created.id, false)
        .unwrap();
    assert!(!toggled.enabled);

    engine.runner().delete_trigger(&created.id).unwrap();

    let remaining = engine
        .runner()
        .list_triggers(Some(&overview.workspace), None)
        .unwrap();
    assert!(remaining.is_empty());

    engine.shutdown();
}

fn git_init(dir: &Path) {
    let ok = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    };
    ok(&["init"]);
    std::fs::write(dir.join("README.md"), "hello\n").unwrap();
    ok(&["add", "README.md"]);
    ok(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.com",
        "commit",
        "-m",
        "init",
    ]);
}

#[tokio::test]
async fn scheduled_first_thread_uses_the_agent_worktree() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-wt-schedule");
    std::fs::create_dir_all(&ws).unwrap();
    git_init(&ws);
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), false, store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-wt").orchestrator.unwrap();
    engine
        .runner()
        .update_agent(
            &orch.id,
            meerai_hub::UpdateAgentRequest {
                workspace_isolation: Some(meerai_store::HubWorkspaceIsolation::GitWorktree),
                ..Default::default()
            },
        )
        .unwrap();
    let trigger = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id.clone(),
            kind: HubTriggerKind::Schedule,
            spec: "every 1m".into(),
            timezone: None,
            prompt: "Branch work".into(),
            enabled: true,
            auth_mode: None,
        })
        .unwrap()
        .trigger;
    set_cron_next_fire_ms(&store, &ws, &trigger.id, Some(100_000));

    let fired = engine.runner().tick_schedules_at(400_000).await.unwrap();
    assert_eq!(fired.len(), 1);
    let cwd = opener
        .created_cwds
        .lock()
        .unwrap()
        .get(&fired[0].session_id)
        .cloned()
        .expect("scheduled session recorded its cwd");
    let expected_worktree = meerai_hub::worktree::worktree_path(dir.path(), &orch.id);
    assert_eq!(
        cwd,
        expected_worktree.canonicalize().unwrap().to_string_lossy()
    );
    assert_ne!(cwd, ws.to_string_lossy().to_string());
    assert_eq!(fired[0].trigger_id.as_deref(), Some(trigger.id.as_str()));

    let second = engine
        .runner()
        .tick_schedules_at(400_000 + 60_000)
        .await
        .unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(
        second[0].session_id, fired[0].session_id,
        "a later tick must reuse the worktree thread instead of creating a new one"
    );

    engine.shutdown();
}

#[tokio::test]
async fn persisted_queued_run_survives_a_restart_without_a_dead_trigger() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-queued");
    std::fs::create_dir_all(&ws).unwrap();
    let db = dir.path().join("store.db");
    let store1 = Store::open(&db).unwrap();
    let opener1 = Arc::new(FakeOpener::new(store1.clone()));
    let engine1 = start_engine(dir.path(), false, store1.clone(), opener1);
    let orch = register_ws(&engine1, &ws, "orch-queued")
        .orchestrator
        .unwrap();
    let trigger = store1
        .hub()
        .create_trigger(&NewHubTrigger {
            agent_id: orch.id.clone(),
            kind: HubTriggerKind::Schedule,
            spec: "every 1h".into(),
            timezone: None,
            auth_mode: HubWebhookAuthMode::Bearer,
            prompt: "Durable tick".into(),
            enabled: true,
            next_fire_ms: Some(100_000),
        })
        .unwrap();
    store1
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, agent_id, created_at_ms, updated_at_ms)
                 VALUES ('queued-ses', ?1, ?1, ?2, 1, 1)",
                rusqlite::params![ws.to_string_lossy().to_string(), orch.id],
            )?;
            tx.execute(
                "INSERT INTO hub_runs (id, agent_id, trigger_id, session_id, prompt, origin,
                                       state, started_at_ms, last_event_at_ms)
                 VALUES ('run-queued-restart', ?1, ?2, 'queued-ses', 'Durable tick', 'schedule',
                         'queued', 1, 1)",
                rusqlite::params![orch.id, trigger.id],
            )?;
            Ok(())
        })
        .unwrap();
    engine1.shutdown();

    let store2 = Store::open(&db).unwrap();
    let opener2 = Arc::new(FakeOpener::new(store2.clone()));
    let engine2 = start_engine(dir.path(), false, store2.clone(), opener2.clone());
    let mut reloaded = None;
    for _ in 0..80 {
        let run = store2.hub().get_run("run-queued-restart").unwrap();
        if let Some(run) = &run
            && run.state == HubRunState::Running
        {
            reloaded = run.clone().into();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        reloaded = run;
    }
    let reloaded = reloaded.expect("run survives restart");
    assert_eq!(
        reloaded.state,
        HubRunState::Running,
        "a queued schedule run must be adopted, not orphaned"
    );
    let worker = wait_for_worker(&opener2, "queued-ses").await;
    assert!(matches!(
        worker.cmd_rx.lock().await.recv().await.unwrap(),
        AgentCommand::SubmitPrompt(ref p) if p == "Durable tick"
    ));

    engine2.shutdown();
}

#[tokio::test]
async fn untrusted_config_jsonc_crons_do_not_fire_until_explicitly_trusted() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-untrusted-cron");
    std::fs::create_dir_all(ws.join(".meerai")).unwrap();
    std::fs::write(
        ws.join(".meerai").join("config.jsonc"),
        r#"{
  // Checked-in repo cron must stay untrusted until approved
  "crons": [
    {
      "id": "cron-ext",
      "agent": "orch-untrusted",
      "spec": "every 1m",
      "prompt": "Should wait for trust",
      "enabled": true
    }
  ]
}"#,
    )
    .unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), false, store.clone(), opener);

    let overview = register_ws(&engine, &ws, "orch-untrusted");
    assert_eq!(
        overview.discovery.crons_trust,
        meerai_hub::TrustState::NeedsTrust
    );
    set_cron_next_fire_ms(&store, &ws, "cron-ext", Some(100_000));

    let before_trust = engine.runner().tick_schedules_at(400_000).await.unwrap();
    assert!(
        before_trust.is_empty(),
        "untrusted config.jsonc crons must not fire before approval"
    );

    let trusted = engine
        .runner()
        .trust_workspace(&overview.workspace, meerai_hub::TrustTargetKind::Crons)
        .unwrap();
    assert_eq!(
        trusted.discovery.crons_trust,
        meerai_hub::TrustState::Trusted
    );

    let after_trust = engine.runner().tick_schedules_at(400_000).await.unwrap();
    assert_eq!(after_trust.len(), 1);
    assert_eq!(after_trust[0].trigger_id.as_deref(), Some("cron-ext"));

    engine.shutdown();
}
