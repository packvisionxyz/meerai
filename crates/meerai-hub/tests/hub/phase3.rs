use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use meerai_agents::{AgentCommand, AgentEvent, TurnEndReason, TurnId};
use meerai_hub::{
    CreateTriggerRequest, HubEngine, HubError, HubRuntimeConfig,
    workspace_config::{
        CronRuntimeState, cron_runtime_key, load_cron_runtime_map, save_cron_runtime_map,
    },
};
use meerai_store::{
    HubAgentState, HubRun, HubRunOrigin, HubRunState, HubTriggerKind, HubWebhookAuthMode,
    NewHubTrigger, Store,
};
use tempfile::TempDir;

use super::common::{
    FakeOpener, FakeWorkerHandle, register_ws, start_engine as start_common_engine,
    wait_for_run_state, wait_for_worker,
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

fn start_engine(
    dir: &Path,
    scheduler_enabled: bool,
    store: Store,
    opener: Arc<FakeOpener>,
) -> HubEngine {
    start_common_engine(
        dir,
        HubRuntimeConfig {
            scheduler_enabled,
            ..Default::default()
        },
        store,
        opener,
    )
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
            workspace: None,
            target_worker_type: None,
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
                workspace: None,
                target_worker_type: None,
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
        let ws_b = dir.path().join("ws_b");
        std::fs::create_dir_all(&ws_b).unwrap();
        let db_path = dir.path().join("part_b.db");
        let store1 = Store::open(&db_path).unwrap();
        let opener1 = Arc::new(FakeOpener::new(store1.clone()));
        let engine1 = start_engine(dir.path(), false, store1.clone(), opener1);
        let orch = register_ws(&engine1, &ws_b, "orch-b").orchestrator.unwrap();
        let trigger = engine1
            .runner()
            .create_trigger(CreateTriggerRequest {
                agent_id: orch.id.clone(),
                workspace: None,
                target_worker_type: None,
                kind: HubTriggerKind::Schedule,
                spec: "every 1h".into(),
                timezone: None,
                prompt: "Hourly health check".into(),
                enabled: true,
                auth_mode: None,
            })
            .unwrap()
            .trigger;
        set_cron_next_fire_ms(&store1, &ws_b, &trigger.id, Some(100_000));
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
            workspace: None,
            target_worker_type: None,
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
            workspace: None,
            target_worker_type: None,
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
        workspace: None,
        target_worker_type: None,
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
        workspace: None,
        target_worker_type: None,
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
        workspace: None,
        target_worker_type: None,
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
            workspace: None,
            target_worker_type: None,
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
            workspace: None,
            target_worker_type: None,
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
        .session_cwds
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
            workspace: None,
            target_worker_type: None,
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
                                       state, started_at_ms, last_event_at_ms, chain_depth)
                 VALUES ('run-queued-restart', ?1, ?2, 'queued-ses', 'Durable tick', 'schedule',
                         'queued', 1, 1, 3)",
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
    assert_eq!(
        reloaded.chain_depth, 3,
        "a recovered run must keep its persisted chain depth"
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

#[tokio::test]
async fn a_replayed_schedule_occurrence_creates_only_one_run() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-cron-replay");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), false, store.clone(), opener);

    register_ws(&engine, &ws, "orch-cron-replay");
    let created = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: store
                .hub()
                .active_orchestrator_for_workspace(&ws.canonicalize().unwrap().to_string_lossy())
                .unwrap()
                .unwrap()
                .id,
            workspace: None,
            target_worker_type: None,
            kind: HubTriggerKind::Schedule,
            spec: "every 1h".into(),
            timezone: None,
            prompt: "Hourly report".into(),
            enabled: true,
            auth_mode: Some(HubWebhookAuthMode::Bearer),
        })
        .unwrap();
    set_cron_next_fire_ms(&store, &ws, &created.trigger.id, Some(100_000));

    let first = engine.runner().tick_schedules_at(400_000).await.unwrap();
    assert_eq!(first.len(), 1, "the due occurrence must fire once");

    set_cron_next_fire_ms(&store, &ws, &created.trigger.id, Some(100_000));
    let replay = engine.runner().tick_schedules_at(400_000).await.unwrap();
    assert!(
        replay.is_empty(),
        "replaying the same occurrence must not create a second run"
    );
    assert_eq!(
        store.hub().list_runs(None, None, 50).unwrap().len(),
        1,
        "one accepted occurrence means one run"
    );

    engine.shutdown();
}
