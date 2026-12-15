use std::sync::Arc;

use meerai_agents::{AgentCommand, AgentEvent, TurnEndReason, TurnId};
use meerai_hub::HubRuntimeConfig;
use meerai_store::{HubAgentState, HubRunOrigin, HubRunState, HubSignalKind, HubTaskStatus, Store};
use tempfile::TempDir;

use crate::common::{
    FakeOpener, create_worker_with, default_runtime, next_cmd, register_ws, start_engine,
    trigger_manual_run, wait_for_run_state, wait_for_worker, worker_req,
};

#[tokio::test]
async fn worker_transition_signal_survives_a_paused_orchestrator() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-signal-paused");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-signal")
        .orchestrator
        .unwrap();
    let canon_ws = orch.workspace.clone();
    engine
        .runner()
        .set_agent_state(&orch.id, HubAgentState::Paused)
        .unwrap();

    let delivered = engine
        .runner()
        .supervisor()
        .record_signal_and_deliver(
            &canon_ws,
            None,
            1,
            HubSignalKind::WorkerTransition,
            "worker finished while manager paused",
        )
        .await;
    assert!(
        delivered.is_none(),
        "a paused orchestrator must not receive a wake-up run"
    );

    let pending = store.hub_signals().list_pending(&canon_ws).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].kind, HubSignalKind::WorkerTransition);
    assert!(
        pending[0]
            .payload
            .contains("worker finished while manager paused")
    );

    engine
        .runner()
        .set_agent_state(&orch.id, HubAgentState::Active)
        .unwrap();
    let mut delivered_run = None;
    for _ in 0..200 {
        let runs = store.hub().list_runs(None, Some(&orch.id), 10).unwrap();
        if let Some(run) = runs
            .into_iter()
            .find(|run| run.origin == HubRunOrigin::Chain)
        {
            delivered_run = Some(run);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let run = delivered_run.expect("pending signal delivers once the manager is active again");
    assert!(run.prompt.contains("worker finished while manager paused"));
    assert_eq!(store.hub_signals().count_pending(&canon_ws).unwrap(), 0);

    engine.shutdown();
}

#[tokio::test]
async fn held_workspace_keeps_queued_runs_and_releases_them_on_unhold() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-hold");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runtime = HubRuntimeConfig {
        scheduler_enabled: false,
        max_concurrent_runs: 1,
        ..default_runtime()
    };
    let engine = start_engine(dir.path(), runtime, store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-hold").orchestrator.unwrap();
    let worker = create_worker_with(&engine, worker_req(&ws, "held-worker"));

    engine
        .runner()
        .update_workspace_hold(meerai_hub::UpdateWorkspaceHoldRequest {
            workspace: orch.workspace.clone(),
            held: true,
        })
        .await
        .unwrap();

    let run = trigger_manual_run(&engine, &worker.id, "work while held").await;
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    let stored = store.hub().get_run(&run.id).unwrap().unwrap();
    assert_eq!(
        stored.state,
        HubRunState::Queued,
        "a held workspace must not dispatch queued work"
    );

    engine
        .runner()
        .update_workspace_hold(meerai_hub::UpdateWorkspaceHoldRequest {
            workspace: orch.workspace.clone(),
            held: false,
        })
        .await
        .unwrap();
    let hw = wait_for_worker(&opener, &run.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-held"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn pausing_an_agent_holds_its_queued_run_instead_of_failing_it() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-pause-hold");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runtime = HubRuntimeConfig {
        scheduler_enabled: false,
        max_concurrent_runs: 1,
        ..default_runtime()
    };
    let engine = start_engine(dir.path(), runtime, store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-pause")
        .orchestrator
        .unwrap();
    let worker = create_worker_with(&engine, worker_req(&ws, "paused-worker"));

    let busy = trigger_manual_run(&engine, &orch.id, "occupy the only slot").await;
    let hw_busy = wait_for_worker(&opener, &busy.session_id).await;
    assert!(matches!(
        next_cmd(&hw_busy).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let queued = trigger_manual_run(&engine, &worker.id, "queued behind the slot").await;
    engine
        .runner()
        .set_agent_state(&worker.id, HubAgentState::Paused)
        .unwrap();

    hw_busy
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-busy"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &busy.id, HubRunState::Done).await;
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;

    let stored = store.hub().get_run(&queued.id).unwrap().unwrap();
    assert_eq!(
        stored.state,
        HubRunState::Queued,
        "pausing an agent must hold its queued run, not fail it"
    );
    assert!(stored.error.is_none());

    engine
        .runner()
        .set_agent_state(&worker.id, HubAgentState::Active)
        .unwrap();
    engine.runner().supervisor().notify_dispatch();
    let hw = wait_for_worker(&opener, &queued.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    wait_for_run_state(&engine, &queued.id, HubRunState::Running).await;

    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-queued"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &queued.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn finished_run_clears_the_task_active_run_link() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-task-link");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-task").orchestrator.unwrap();
    let worker = create_worker_with(&engine, worker_req(&ws, "task-worker"));

    let task = engine
        .runner()
        .upsert_task(meerai_hub::UpsertTaskRequest {
            id: None,
            workspace: orch.workspace.clone(),
            title: "Ship the report".into(),
            goal: "Produce the weekly report".into(),
            status: Some(HubTaskStatus::Open),
            assigned_agent_id: None,
            active_run_id: None,
            summary: None,
        })
        .unwrap();

    let run = engine
        .runner()
        .run_delegated(
            &worker.id,
            "produce the report".into(),
            Some(task.id.clone()),
            None,
            Some(orch.id.clone()),
        )
        .await
        .unwrap();
    let linked = store.hub().get_task(&task.id).unwrap().unwrap();
    assert_eq!(linked.active_run_id.as_deref(), Some(run.id.as_str()));
    assert_eq!(linked.status, HubTaskStatus::InProgress);

    let hw = wait_for_worker(&opener, &run.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-task"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;

    let settled = store.hub().get_task(&task.id).unwrap().unwrap();
    assert!(
        settled.active_run_id.is_none(),
        "a settled run must not stay linked as the task's active run"
    );
    assert_eq!(
        settled.status,
        HubTaskStatus::InProgress,
        "the manager still reviews the attempt before closing the task"
    );
    engine.shutdown();
}

#[tokio::test]
async fn progress_check_warns_once_for_a_long_running_worker() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-progress");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runtime = HubRuntimeConfig {
        scheduler_enabled: false,
        stall_warn_secs: 0,
        progress_check_secs: 1,
        ..default_runtime()
    };
    let engine = start_engine(dir.path(), runtime, store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-progress")
        .orchestrator
        .unwrap();
    let worker = create_worker_with(&engine, worker_req(&ws, "slow-worker"));

    let run = trigger_manual_run(&engine, &worker.id, "long task").await;
    let hw = wait_for_worker(&opener, &run.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    let future_ms = meerai_core::env::now_millis() + 5_000;
    let warned = engine.runner().supervisor().check_progress_runs(future_ms);
    assert_eq!(warned, vec![run.id.clone()]);
    let again = engine.runner().supervisor().check_progress_runs(future_ms);
    assert!(again.is_empty(), "a progress warning must not repeat");

    let mut delivered = false;
    for _ in 0..200 {
        let runs = store.hub().list_runs(None, Some(&orch.id), 10).unwrap();
        if runs
            .iter()
            .any(|run| run.origin == HubRunOrigin::Chain && run.prompt.contains("progress_check"))
        {
            delivered = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(
        delivered,
        "the progress check must reach the orchestrator as a chain wake-up"
    );

    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-slow"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    engine.shutdown();
}

#[tokio::test]
async fn create_agent_enforces_the_workspace_worker_limit() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-max-workers");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runtime = HubRuntimeConfig {
        scheduler_enabled: false,
        max_workers: 1,
        ..default_runtime()
    };
    let engine = start_engine(dir.path(), runtime, store.clone(), opener.clone());

    register_ws(&engine, &ws, "orch-max").orchestrator.unwrap();
    create_worker_with(&engine, worker_req(&ws, "first-worker"));

    let err = engine
        .runner()
        .create_agent(worker_req(&ws, "second-worker"))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("worker limit reached"),
        "expected a worker limit error, got {err}"
    );
    engine.shutdown();
}
