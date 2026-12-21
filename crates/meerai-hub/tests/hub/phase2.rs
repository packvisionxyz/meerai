use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use meerai_agents::{
    AbortCause, AgentCommand, AgentEvent, ApprovalRequest, CallId, ItemDelta, ItemId,
    QuestionRequest, RoutingCoordinator, SessionItem, TurnEndReason, TurnId,
};
use meerai_common::settings::{ModelRoute, RoutingSettings, TaskType};
use meerai_core::{ApprovalPreview, EffectClass};
use meerai_hub::{DecideApprovalRequest, HubEngine, HubError, HubRuntimeConfig, InboxItemKind};
use meerai_session::{
    ApprovalDecision, ApprovalKind, ContentBlock, GrantScope, InputSource, LoggedEvent,
    QuestionPrompt, RequestId, Seq, SessionEvent, StreamDigest, Usage,
};
use meerai_store::{
    HubAgent, HubAgentRole, HubAgentState, HubNotifyMode, HubParkedReason, HubRunOrigin,
    HubRunState, HubToolProfile, HubWorkspaceIsolation, NewHubAgent, NewHubRun, Store, UsageEntry,
};
use tempfile::TempDir;

use super::common::{
    FakeOpener, FakeWorkerHandle, create_worker_with, register_ws, start_engine,
    wait_for_run_state, wait_for_worker, worker_req,
};

fn new_engine(
    dir: &Path,
    store: Store,
    opener: Arc<FakeOpener>,
    runtime: HubRuntimeConfig,
) -> HubEngine {
    start_engine(dir, runtime, store, opener)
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
    let mut req = worker_req(ws, name);
    req.tool_profile = profile;
    req.workspace_isolation = isolation;
    req.run_deadline_secs = deadline_secs;
    req.max_cost_usd = max_cost_usd;
    create_worker_with(engine, req)
}

#[tokio::test]
async fn ac_2_1_interrupted_parked_approval_survives_restart_and_reruns() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-a");
    std::fs::create_dir_all(&ws).unwrap();
    let db_path = dir.path().join("store.db");

    let opener = Arc::new(FakeOpener::with_healing(Store::open(&db_path).unwrap()));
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
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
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
        tokens_per_sec: None,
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
        let opener = Arc::new(FakeOpener::with_healing(store.clone()));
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
        let opener = Arc::new(FakeOpener::with_healing(store.clone()));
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
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));

    let hub = store.hub();
    let agent = hub
        .create_agent(&NewHubAgent {
            name: "heal-agent".into(),
            workspace: ws.to_string_lossy().to_string(),
            role: HubAgentRole::Orchestrator,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Orchestrator,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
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
            chain_depth: 0,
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

#[tokio::test(start_paused = true)]
async fn ac_2_5_active_deadline_pauses_while_parked_and_enforces_when_active() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-deadline");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("deadline.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));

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
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));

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
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));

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
        tokens_per_sec: None,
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
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));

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
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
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

#[tokio::test]
async fn multi_step_and_reused_session_run_cost_stays_linear() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-linear-cost");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("linear.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
    let engine = new_engine(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    register_ws(&engine, &ws, "orch-linear");
    let worker = create_worker(
        &engine,
        &ws,
        "w-linear",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        None,
    );

    let run1 = engine
        .runner()
        .run_manual(&worker.id, "run one".to_string())
        .await
        .unwrap();
    let handle = wait_for_worker(&opener, &run1.session_id).await;
    let _ = handle.cmd_rx.lock().await.recv().await.unwrap();
    let tx = handle.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t1"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx.send(AgentEvent::UsageUpdated {
        usage: Usage::default(),
        cumulative: Usage::default(),
        est_cost_usd: Some(0.20),
        tokens_per_sec: None,
    })
    .unwrap();
    tx.send(AgentEvent::UsageUpdated {
        usage: Usage::default(),
        cumulative: Usage::default(),
        est_cost_usd: Some(0.45),
        tokens_per_sec: None,
    })
    .unwrap();
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t1"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    let done1 = wait_for_run_state(&engine, &run1.id, HubRunState::Done).await;
    assert!(
        (done1.est_cost_usd.unwrap_or(0.0) - 0.45).abs() < 1e-9,
        "run 1 cost should equal cumulative 0.45, got {:?}",
        done1.est_cost_usd
    );

    let run2 = engine
        .runner()
        .run_manual(&worker.id, "run two".to_string())
        .await
        .unwrap();
    let _ = handle.cmd_rx.lock().await.recv().await.unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t2"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx.send(AgentEvent::UsageUpdated {
        usage: Usage::default(),
        cumulative: Usage::default(),
        est_cost_usd: Some(0.55),
        tokens_per_sec: None,
    })
    .unwrap();
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t2"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    let done2 = wait_for_run_state(&engine, &run2.id, HubRunState::Done).await;
    assert!(
        (done2.est_cost_usd.unwrap_or(0.0) - 0.10).abs() < 1e-9,
        "run 2 on reused session must only count incremental 0.10, got {:?}",
        done2.est_cost_usd
    );

    engine.shutdown();
}

#[tokio::test]
async fn chain_depth_breaker_rejects_hub_assign_and_continue_beyond_limit() {
    use meerai_core::Toolset;
    use meerai_hub::HubManagerToolset;

    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-depth");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("depth.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
    let runtime = HubRuntimeConfig {
        max_chain_depth: 1,
        ..HubRuntimeConfig::default()
    };
    let engine = new_engine(dir.path(), store.clone(), opener.clone(), runtime);

    let orch = register_ws(&engine, &ws, "orch-depth")
        .orchestrator
        .unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "w-depth",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        None,
    );
    let orch_tools = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());

    let wakeup = engine
        .runner()
        .supervisor()
        .enqueue_coalesced_wakeup(&orch.workspace, None, 1, "worker returned")
        .await
        .expect("depth 1 wakeup allowed");
    let hw_orch = wait_for_worker(&opener, &wakeup.session_id).await;
    let _ = hw_orch.cmd_rx.lock().await.recv().await.unwrap();
    wait_for_run_state(&engine, &wakeup.id, HubRunState::Running).await;

    let assign_err = orch_tools
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "agent_id": worker.id,
                "prompt": "spawn at depth 2"
            })
            .to_string(),
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(
        assign_err.contains("max_chain_depth"),
        "expected max_chain_depth rejection on hub-assign, got {assign_err}"
    );

    let failed_run = store
        .hub()
        .create_run(&NewHubRun {
            agent_id: worker.id.clone(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            chain_depth: 0,
            session_id: wakeup.session_id.clone(),
            prompt: "prior".into(),
            origin: HubRunOrigin::Manual,
            state: HubRunState::Failed,
        })
        .unwrap();
    let cont_err = orch_tools
        .invoke(
            "hub-continue",
            &serde_json::json!({
                "run_id": failed_run.id,
                "prompt": "retry at depth 2"
            })
            .to_string(),
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(
        cont_err.contains("max_chain_depth"),
        "expected max_chain_depth rejection on hub-continue, got {cont_err}"
    );

    hw_orch
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-depth"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &wakeup.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn amend_run_rejects_invalid_budget_and_uses_windowed_orchestrator_spend() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-amend");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("amend.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
    let engine = new_engine(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    let orch = register_ws(&engine, &ws, "orch-amend")
        .orchestrator
        .unwrap();
    let worker = create_worker(
        &engine,
        &ws,
        "w-amend",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        None,
    );
    let run = engine
        .runner()
        .run_manual(&worker.id, "task".to_string())
        .await
        .unwrap();
    let bad = engine
        .runner()
        .amend_run(
            &run.id,
            meerai_hub::AmendRunRequest {
                steer: None,
                approval_mode: None,
                max_session_tokens: None,
                max_cost_usd: Some(-1.0),
            },
            Some(&orch),
        )
        .await
        .unwrap_err();
    assert!(matches!(bad, HubError::BadRequest(_)));

    let hw = wait_for_worker(&opener, &run.session_id).await;
    let _ = hw.cmd_rx.lock().await.recv().await.unwrap();
    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-amend"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn multiple_concurrent_approvals_do_not_deadlock_or_conflict() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-multi-approve");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("multi-approve.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
    let engine = new_engine(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    register_ws(&engine, &ws, "orch-multi");
    let worker = create_worker(
        &engine,
        &ws,
        "w-multi",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        None,
    );

    let run = engine
        .runner()
        .run_manual(&worker.id, "run parallel tools".to_string())
        .await
        .unwrap();
    let w = wait_for_worker(&opener, &run.session_id).await;
    let _ = w.cmd_rx.lock().await.recv().await.unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    let turn_id = TurnId::from("t-multi");
    let req1 = RequestId::from_raw("apr-multi-1");
    let req2 = RequestId::from_raw("apr-multi-2");
    let tx = w.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: turn_id.clone(),
        model: "gpt-4o".into(),
    })
    .unwrap();
    for (req_id, detail) in [(req1.clone(), "a.rs"), (req2.clone(), "b.rs")] {
        tx.send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: req_id,
                turn_id: turn_id.clone(),
                kind: ApprovalKind::ToolCall,
                preview: ApprovalPreview {
                    title: "Read".into(),
                    detail: detail.into(),
                },
                effect: Some(EffectClass::Read),
            },
        })
        .unwrap();
    }
    wait_for_run_state(&engine, &run.id, HubRunState::Parked).await;

    engine
        .runner()
        .decide_inbox_approval(
            &run.session_id,
            req1.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::Accept,
                scope: None,
                rerun: false,
                prompt: None,
            },
        )
        .await
        .unwrap();

    let cmd1 = tokio::time::timeout(Duration::from_secs(2), w.cmd_rx.lock().await.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(cmd1, AgentCommand::Approve { request_id, .. } if request_id == req1));
    tx.send(AgentEvent::ApprovalResolved { request_id: req1 })
        .unwrap();

    tokio::time::sleep(Duration::from_millis(50)).await;
    let mid_run = store.hub().get_run(&run.id).unwrap().unwrap();
    assert_eq!(mid_run.state, HubRunState::Parked);

    engine
        .runner()
        .decide_inbox_approval(
            &run.session_id,
            req2.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::Accept,
                scope: None,
                rerun: false,
                prompt: None,
            },
        )
        .await
        .unwrap();

    let cmd2 = tokio::time::timeout(Duration::from_secs(2), w.cmd_rx.lock().await.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(cmd2, AgentCommand::Approve { request_id, .. } if request_id == req2));
    tx.send(AgentEvent::ApprovalResolved { request_id: req2 })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    tx.send(AgentEvent::TurnCompleted {
        turn_id,
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn repeated_approval_while_waiting_for_permit_is_idempotent() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("ws-dup-a");
    let ws_b = dir.path().join("ws-dup-b");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();

    let store = Store::open(dir.path().join("dup-approve.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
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

    let req_id = RequestId::from_raw("apr-dup");
    let tx1 = w1.event_tx.as_ref().unwrap();
    tx1.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t1"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx1.send(AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: req_id.clone(),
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

    let first = engine
        .runner()
        .decide_inbox_approval(
            &run1.session_id,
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
    assert!(!first.resolved);

    let second = engine
        .runner()
        .decide_inbox_approval(
            &run1.session_id,
            req_id.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::AcceptForSession,
                scope: Some(GrantScope::Session),
                rerun: false,
                prompt: None,
            },
        )
        .await
        .unwrap();
    assert!(!second.resolved);

    let w2 = wait_for_worker(&opener, &run2.session_id).await;
    w2.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t2"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run2.id, HubRunState::Done).await;

    let approve_cmd = tokio::time::timeout(Duration::from_secs(2), w1.cmd_rx.lock().await.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        approve_cmd,
        AgentCommand::Approve {
            request_id,
            decision: ApprovalDecision::AcceptForSession,
            scope: Some(GrantScope::Session),
        } if request_id == req_id
    ));
    wait_for_run_state(&engine, &run1.id, HubRunState::Running).await;
    engine.shutdown();
}

#[tokio::test]
async fn approving_active_unparked_run_delivers_immediately_and_does_not_repark() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-unparked-approve");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("unparked-approve.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
    let engine = new_engine(
        dir.path(),
        store,
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    register_ws(&engine, &ws, "orch-unparked");
    let worker = create_worker(
        &engine,
        &ws,
        "w-unparked",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        60,
        None,
    );

    let run = engine
        .runner()
        .run_manual(&worker.id, "quick approval".to_string())
        .await
        .unwrap();
    let w = wait_for_worker(&opener, &run.session_id).await;
    let _ = w.cmd_rx.lock().await.recv().await.unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    let turn_id = TurnId::from("t-unparked");
    let req_id = RequestId::from_raw("apr-unparked-1");
    let tx = w.event_tx.as_ref().unwrap();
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
                title: "Read".into(),
                detail: "lib.rs".into(),
            },
            effect: Some(EffectClass::Read),
        },
    })
    .unwrap();

    let sid = meerai_session::SessionId::from(run.session_id.as_str());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        if engine
            .registry()
            .session_detail(&sid)
            .is_some_and(|d| !d.pending_approvals.is_empty())
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "pending approval never reached registry"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    engine
        .runner()
        .decide_inbox_approval(
            &run.session_id,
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

    let approve_cmd = tokio::time::timeout(Duration::from_secs(2), w.cmd_rx.lock().await.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(approve_cmd, AgentCommand::Approve { request_id, .. } if request_id == req_id)
    );
    tx.send(AgentEvent::ApprovalResolved { request_id: req_id })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    tx.send(AgentEvent::TurnCompleted {
        turn_id,
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn queued_and_delivered_live_approvals_do_not_reappear_in_inbox() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("ws-inbox-a");
    let ws_b = dir.path().join("ws-inbox-b");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();
    let store = Store::open(dir.path().join("inbox-queued.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
    let engine = new_engine(
        dir.path(),
        store,
        opener.clone(),
        HubRuntimeConfig {
            max_concurrent_runs: 1,
            ..HubRuntimeConfig::default()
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

    let req_id = RequestId::from_raw("apr-inbox-hide");
    let preview = ApprovalPreview {
        title: "mcp: packvision/mcp-search".into(),
        detail: "tool: mcp-search".into(),
    };
    opener.push_event(
        &run1.session_id,
        10,
        SessionEvent::ApprovalRequested {
            request_id: req_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview: preview.clone(),
        },
    );
    let tx1 = w1.event_tx.as_ref().unwrap();
    tx1.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t1"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx1.send(AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: req_id.clone(),
            turn_id: TurnId::from("t1"),
            kind: ApprovalKind::ToolCall,
            preview,
            effect: Some(EffectClass::External),
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &run1.id, HubRunState::Parked).await;
    wait_for_run_state(&engine, &run2.id, HubRunState::Running).await;

    let before = engine.runner().list_inbox(None).await.unwrap();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].request_id, req_id.as_str());

    let queued = engine
        .runner()
        .decide_inbox_approval(
            &run1.session_id,
            req_id.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::AcceptForSession,
                scope: Some(GrantScope::Session),
                rerun: false,
                prompt: None,
            },
        )
        .await
        .unwrap();
    assert!(!queued.resolved);

    let while_queued = engine.runner().list_inbox(None).await.unwrap();
    assert!(
        while_queued.is_empty(),
        "queued approval must immediately disappear from inbox: {while_queued:?}"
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
    wait_for_run_state(&engine, &run2.id, HubRunState::Done).await;

    let approve_cmd = tokio::time::timeout(Duration::from_secs(2), w1.cmd_rx.lock().await.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        approve_cmd,
        AgentCommand::Approve {
            request_id,
            decision: ApprovalDecision::AcceptForSession,
            scope: Some(GrantScope::Session),
        } if request_id == req_id
    ));
    wait_for_run_state(&engine, &run1.id, HubRunState::Running).await;

    let after_delivery = engine.runner().list_inbox(None).await.unwrap();
    assert!(
        after_delivery.is_empty(),
        "delivered live approval must not reappear before SessionEvent::ApprovalDecided flushes: {after_delivery:?}"
    );

    let second = engine
        .runner()
        .decide_inbox_approval(
            &run1.session_id,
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
    assert!(second.resolved);
    let decided_count = opener
        .events_for(&run1.session_id)
        .iter()
        .filter(|ev| {
            matches!(
                &ev.event,
                SessionEvent::ApprovalDecided { request_id, .. } if *request_id == req_id
            )
        })
        .count();
    assert_eq!(decided_count, 0);

    engine.shutdown();
}

#[tokio::test]
async fn parking_worker_for_approval_does_not_wake_orchestrator() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-no-orch-wakeup");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("no-orch-wakeup.db")).unwrap();
    let opener = Arc::new(FakeOpener::with_healing(store.clone()));
    let engine = new_engine(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig::default(),
    );

    let overview = register_ws(&engine, &ws, "orch-nowake");
    let orch = overview.orchestrator.unwrap();
    let mut req = worker_req(&ws, "w-nowake");
    req.notify_manager = HubNotifyMode::Always;
    req.tool_profile = HubToolProfile::Readonly;
    let worker = create_worker_with(&engine, req);

    let run = engine
        .runner()
        .run_manual(&worker.id, "check external tool".to_string())
        .await
        .unwrap();
    let w = wait_for_worker(&opener, &run.session_id).await;
    let _ = w.cmd_rx.lock().await.recv().await.unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    let apr_id = RequestId::from_raw("apr-no-orch-1");
    let tx = w.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t-nowake"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    tx.send(AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: apr_id.clone(),
            turn_id: TurnId::from("t-nowake"),
            kind: ApprovalKind::ToolCall,
            preview: ApprovalPreview {
                title: "mcp: packvision/mcp-search".into(),
                detail: "tool: mcp-search".into(),
            },
            effect: Some(EffectClass::External),
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Parked).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    let orch_runs_after_apr = store
        .hub()
        .list_runs(Some(&overview.workspace), Some(&orch.id), 10)
        .unwrap();
    assert!(
        orch_runs_after_apr.is_empty(),
        "human-only approval park must not wake orchestrator: {orch_runs_after_apr:?}"
    );
    assert!(
        store
            .hub_signals()
            .list_pending(&overview.workspace)
            .unwrap()
            .is_empty()
    );

    engine
        .runner()
        .decide_inbox_approval(
            &run.session_id,
            apr_id.as_str(),
            DecideApprovalRequest {
                decision: ApprovalDecision::AcceptForSession,
                scope: Some(GrantScope::Session),
                rerun: false,
                prompt: None,
            },
        )
        .await
        .unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(2), w.cmd_rx.lock().await.recv())
        .await
        .unwrap()
        .unwrap();
    tx.send(AgentEvent::ApprovalResolved { request_id: apr_id })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    let q_id = RequestId::from_raw("q-wake-orch-1");
    tx.send(AgentEvent::QuestionAsked {
        request: QuestionRequest {
            request_id: q_id,
            turn_id: TurnId::from("t-nowake"),
            questions: vec![QuestionPrompt {
                header: "Scope".into(),
                question: "Which account should I query?".into(),
                options: Vec::new(),
                multiple: false,
            }],
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Parked).await;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        let orch_runs = store
            .hub()
            .list_runs(Some(&overview.workspace), Some(&orch.id), 10)
            .unwrap();
        if orch_runs.iter().any(|r| r.origin == HubRunOrigin::Chain) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "worker question park must wake orchestrator"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    engine.shutdown();
}
