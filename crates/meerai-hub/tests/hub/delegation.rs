use std::sync::Arc;
use std::time::Duration;

use meerai_agents::{AgentCommand, AgentEvent, TurnId};
use meerai_hub::{AmendRunRequest, CreateAgentRequest, HubError};
use meerai_store::{HubNotifyMode, HubRunState, HubToolProfile, Store};
use tempfile::TempDir;

use super::common::{
    FakeOpener, create_worker_with, default_runtime, next_cmd, register_ws, start_engine,
    trigger_manual_run, wait_for_run_state, wait_for_worker, worker_req,
};

async fn wait_for_append_wait(opener: &FakeOpener) {
    for _ in 0..320 {
        if opener
            .append_waits
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("session startup never blocked on the append gate");
}

#[tokio::test]
async fn stop_during_session_startup_prevents_the_prompt_from_being_submitted() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-startup");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-startup.db")).unwrap();
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    let opener = Arc::new(FakeOpener::with_open_gate(store.clone(), Arc::clone(&gate)));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    let orch = register_ws(&engine, &ws, "orch-startup")
        .orchestrator
        .unwrap();
    let run = trigger_manual_run(&engine, &orch.id, "Ship the invoice").await;
    assert_eq!(run.state, HubRunState::Queued);

    wait_for_append_wait(&opener).await;
    let stopped = engine.runner().stop_run(&run.id).unwrap();
    assert_eq!(stopped.state, HubRunState::Cancelled);

    gate.add_permits(1);
    tokio::time::sleep(Duration::from_millis(200)).await;

    let after = store.hub().get_run(&run.id).unwrap().unwrap();
    assert_eq!(after.state, HubRunState::Cancelled);
    if let Some(handle) = opener.pop_worker(run.session_id.as_str()) {
        let mut rx = handle.cmd_rx.lock().await;
        while let Ok(Some(cmd)) = tokio::time::timeout(Duration::from_millis(20), rx.recv()).await {
            assert!(
                !matches!(
                    cmd,
                    AgentCommand::SubmitPrompt(_) | AgentCommand::SubmitPromptWithImages { .. }
                ),
                "a cancelled run must not submit a prompt, got {cmd:?}"
            );
        }
    }
    engine.shutdown();
}

#[tokio::test]
async fn amend_rejects_a_queued_run_and_leaves_the_active_run_untouched() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-amend-queued");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-amend.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    register_ws(&engine, &ws, "orch-amend-queued");
    let worker = create_worker_with(&engine, worker_req(&ws, "w-amend-queued"));
    let active = trigger_manual_run(&engine, &worker.id, "Prepare the report").await;
    let handle = wait_for_worker(&opener, active.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t-active"),
            model: "gpt-4o".into(),
        })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    let queued = trigger_manual_run(&engine, &worker.id, "Send the weekly digest").await;
    assert_eq!(queued.session_id, active.session_id);
    assert_eq!(queued.state, HubRunState::Queued);

    let rejected = engine
        .runner()
        .amend_run(
            &queued.id,
            AmendRunRequest {
                steer: Some("skip the digest".into()),
                approval_mode: None,
                max_session_tokens: None,
                max_cost_usd: None,
            },
            None,
        )
        .await
        .unwrap_err();
    assert!(matches!(rejected, HubError::Conflict(_)));

    let mut seen = Vec::new();
    let mut rx = handle.cmd_rx.lock().await;
    while let Ok(Some(cmd)) = tokio::time::timeout(Duration::from_millis(50), rx.recv()).await {
        seen.push(cmd);
    }
    assert!(
        !seen
            .iter()
            .any(|cmd| matches!(cmd, AgentCommand::Steer(text) if text == "skip the digest")),
        "a queued run must not steer the active run, got {seen:?}"
    );

    let still_queued = store.hub().get_run(&queued.id).unwrap().unwrap();
    assert_eq!(still_queued.state, HubRunState::Queued);
    engine.shutdown();
}

#[tokio::test]
async fn follow_targets_the_named_run_and_rejects_a_foreign_run() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-follow");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-follow.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    register_ws(&engine, &ws, "orch-follow");
    let worker = create_worker_with(&engine, worker_req(&ws, "w-follow"));
    let other = create_worker_with(&engine, worker_req(&ws, "w-other"));

    let first = trigger_manual_run(&engine, &worker.id, "first").await;
    let handle = wait_for_worker(&opener, first.session_id.as_str()).await;
    opener.seed_events(
        first.session_id.as_str(),
        vec![meerai_session::LoggedEvent {
            ts_ms: 1,
            seq: meerai_session::Seq(1),
            event: meerai_session::SessionEvent::AssistantMessage {
                provider: "openai".into(),
                model: "gpt-4o".into(),
                content: vec![meerai_session::ContentBlock::Text("first result".into())],
                tool_calls: Vec::new(),
                call_signatures: Vec::new(),
                usage: Default::default(),
                stream_digest: Default::default(),
            },
        }],
    );
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));

    let report = engine
        .runner()
        .follow_worker(&worker.id, Some(&first.id))
        .await
        .unwrap();
    assert_eq!(report["run_id"], first.id);
    assert_eq!(report["tail"], "first result");

    let foreign = trigger_manual_run(&engine, &other.id, "other work").await;
    let rejected = engine
        .runner()
        .follow_worker(&worker.id, Some(&foreign.id))
        .await
        .unwrap_err();
    assert!(matches!(rejected, HubError::NotFound(_)));
    engine.shutdown();
}

#[tokio::test]
async fn continuation_keeps_the_task_link_of_the_original_attempt() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-continue-task");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-continue.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    register_ws(&engine, &ws, "orch-continue-task");
    let worker = create_worker_with(&engine, worker_req(&ws, "w-continue"));
    let task = engine
        .runner()
        .upsert_task(meerai_hub::UpsertTaskRequest {
            id: None,
            workspace: ws.to_string_lossy().to_string(),
            title: "Invoice run".into(),
            goal: "Send one invoice".into(),
            status: None,
            assigned_agent_id: None,
            active_run_id: None,
            summary: None,
        })
        .unwrap();
    let first = engine
        .runner()
        .run_delegated(
            &worker.id,
            "do it".into(),
            Some(task.id.clone()),
            None,
            None,
        )
        .await
        .unwrap();
    let handle = wait_for_worker(&opener, first.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-1"),
            reason: meerai_agents::TurnEndReason::Failed {
                error: "boom".into(),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &first.id, HubRunState::Failed).await;

    let resumed = engine
        .runner()
        .continue_run(
            &first.id,
            meerai_hub::ContinueRunRequest {
                prompt: "try again".into(),
                inspected: false,
                inspection_note: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        resumed.task_id.as_deref(),
        Some(task.id.as_str()),
        "a continuation must stay attached to its task"
    );
    engine.shutdown();
}

#[tokio::test]
async fn amend_rejects_a_run_from_another_workspace() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("ws-a");
    let ws_b = dir.path().join("ws-b");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();
    let store = Store::open(dir.path().join("delegation-cross.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener);

    let orch_a = register_ws(&engine, &ws_a, "orch-a").orchestrator.unwrap();
    let worker_b = create_worker_with(
        &engine,
        CreateAgentRequest {
            notify_manager: HubNotifyMode::Never,
            tool_profile: HubToolProfile::Full,
            ..worker_req(&ws_b, "w-b")
        },
    );
    let run_b = trigger_manual_run(&engine, &worker_b.id, "external work").await;

    let rejected = engine
        .runner()
        .amend_run(
            &run_b.id,
            AmendRunRequest {
                steer: Some("hijack".into()),
                approval_mode: None,
                max_session_tokens: None,
                max_cost_usd: None,
            },
            Some(&orch_a),
        )
        .await
        .unwrap_err();
    assert!(matches!(rejected, HubError::Forbidden(_)));
    engine.shutdown();
}

#[tokio::test]
async fn pilot_saas_and_non_saas_workflows_share_one_delegation_path() {
    let dir = TempDir::new().unwrap();
    let support_ws = dir.path().join("pilot-support");
    let research_ws = dir.path().join("pilot-research");
    std::fs::create_dir_all(&support_ws).unwrap();
    std::fs::create_dir_all(&research_ws).unwrap();
    let store = Store::open(dir.path().join("pilot.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    let support_orch = register_ws(&engine, &support_ws, "support-manager")
        .orchestrator
        .unwrap();
    let research_orch = register_ws(&engine, &research_ws, "research-manager")
        .orchestrator
        .unwrap();

    let support_worker = create_worker_with(
        &engine,
        CreateAgentRequest {
            tool_profile: HubToolProfile::Support,
            ..worker_req(&support_ws, "ticket-drafter")
        },
    );
    let research_worker = create_worker_with(
        &engine,
        CreateAgentRequest {
            tool_profile: HubToolProfile::Readonly,
            ..worker_req(&research_ws, "brief-writer")
        },
    );

    let support_task = engine
        .runner()
        .upsert_task(meerai_hub::UpsertTaskRequest {
            id: None,
            workspace: support_ws.to_string_lossy().to_string(),
            title: "Draft reply for ticket 42".into(),
            goal: "Produce one reviewed draft reply".into(),
            status: None,
            assigned_agent_id: None,
            active_run_id: None,
            summary: None,
        })
        .unwrap();
    let research_task = engine
        .runner()
        .upsert_task(meerai_hub::UpsertTaskRequest {
            id: None,
            workspace: research_ws.to_string_lossy().to_string(),
            title: "Summarise market notes".into(),
            goal: "Produce one internal brief".into(),
            status: None,
            assigned_agent_id: None,
            active_run_id: None,
            summary: None,
        })
        .unwrap();

    let support_run = engine
        .runner()
        .run_delegated(
            &support_worker.id,
            "draft the reply".into(),
            Some(support_task.id.clone()),
            None,
            Some(support_orch.id.clone()),
        )
        .await
        .unwrap();
    let research_run = engine
        .runner()
        .run_delegated(
            &research_worker.id,
            "write the brief".into(),
            Some(research_task.id.clone()),
            None,
            Some(research_orch.id.clone()),
        )
        .await
        .unwrap();

    assert_eq!(
        support_run.task_id.as_deref(),
        Some(support_task.id.as_str())
    );
    assert_eq!(
        research_run.task_id.as_deref(),
        Some(research_task.id.as_str())
    );

    let support_handle = wait_for_worker(&opener, support_run.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&support_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    let research_handle = wait_for_worker(&opener, research_run.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&research_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));

    for (handle, run_id) in [
        (&support_handle, support_run.id.clone()),
        (&research_handle, research_run.id.clone()),
    ] {
        handle
            .event_tx
            .as_ref()
            .unwrap()
            .send(AgentEvent::TurnCompleted {
                turn_id: TurnId::from("t-pilot"),
                reason: meerai_agents::TurnEndReason::Completed,
            })
            .unwrap();
        wait_for_run_state(&engine, &run_id, HubRunState::Done).await;
    }

    for (workspace, task_id, worker_id) in [
        (&support_ws, &support_task.id, &support_worker.id),
        (&research_ws, &research_task.id, &research_worker.id),
    ] {
        let task = store.hub().get_task(task_id).unwrap().unwrap();
        assert_eq!(
            task.assigned_agent_id.as_deref(),
            Some(worker_id.as_str()),
            "assignment must be recorded for {}",
            workspace.display()
        );
        assert_eq!(
            task.status,
            meerai_store::HubTaskStatus::InProgress,
            "a finished attempt must not silently close the task"
        );
    }

    let support_threads = store.hub().list_agent_threads(&support_orch.id).unwrap();
    let research_threads = store.hub().list_agent_threads(&research_orch.id).unwrap();
    assert!(
        support_threads
            .iter()
            .all(|thread| thread.external_thread_key.is_none()),
        "internal manager activity must not land in a keyed conversation"
    );
    assert!(
        research_threads
            .iter()
            .all(|thread| thread.external_thread_key.is_none()),
        "internal manager activity must not land in a keyed conversation"
    );

    engine.shutdown();
}
