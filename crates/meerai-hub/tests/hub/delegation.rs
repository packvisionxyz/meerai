use std::sync::Arc;
use std::time::Duration;

use meerai_agents::{AgentCommand, AgentEvent, TurnEndReason, TurnId};
use meerai_core::Toolset;
use meerai_hub::{
    AmendRunRequest, CreateAgentRequest, CreateTriggerRequest, HubError, HubManagerToolset,
};
use meerai_store::{
    HubNotifyMode, HubRunState, HubTaskStatus, HubToolProfile, HubTriggerKind, HubWebhookAuthMode,
    Store,
};
use tempfile::TempDir;

use super::common::{
    FakeOpener, create_worker_with, default_runtime, memory_vault, next_cmd, register_ws,
    start_engine, start_engine_with_secrets, trigger_manual_run, wait_for_run_state,
    wait_for_worker, worker_req,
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
    let updated_task = store.hub().get_task(&task.id).unwrap().unwrap();
    assert_eq!(
        updated_task.active_run_id.as_deref(),
        Some(resumed.id.as_str()),
        "continue_run must update task active_run_id"
    );
    assert_eq!(updated_task.status, HubTaskStatus::InProgress);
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

    let customer_chat = engine
        .runner()
        .run_new_thread(&support_orch.id, "customer ticket question".into())
        .await
        .unwrap();
    let customer_handle = wait_for_worker(&opener, customer_chat.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&customer_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    customer_handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-customer"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &customer_chat.id, HubRunState::Done).await;

    let support_worker = create_worker_with(
        &engine,
        CreateAgentRequest {
            notify_manager: HubNotifyMode::Always,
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

    let support_ops_sid = store
        .hub()
        .find_thread_by_key(
            &support_orch.id,
            meerai_hub::threads::INTERNAL_OPS_THREAD_KEY,
        )
        .unwrap()
        .expect("support orchestrator must receive internal ops wakeup thread");
    assert_ne!(
        support_ops_sid, customer_chat.session_id,
        "internal wakeups must use hub-ops instead of customer chat"
    );
    let wakeup_handle = wait_for_worker(&opener, support_ops_sid.as_str()).await;
    assert!(matches!(
        next_cmd(&wakeup_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));

    let support_threads = store.hub().list_agent_threads(&support_orch.id).unwrap();
    assert!(
        support_threads.iter().any(|t| {
            t.session_id == customer_chat.session_id && t.external_thread_key.is_some()
        }),
        "customer chat thread must preserve its keyed identity"
    );
    let customer_runs: Vec<_> = store
        .hub()
        .list_runs(None, Some(&support_orch.id), 20)
        .unwrap()
        .into_iter()
        .filter(|r| r.session_id == customer_chat.session_id)
        .collect();
    assert_eq!(
        customer_runs.len(),
        1,
        "internal wakeups must not append runs to the customer thread"
    );
    let research_threads = store.hub().list_agent_threads(&research_orch.id).unwrap();
    assert!(
        research_threads
            .iter()
            .all(|thread| thread.external_thread_key.is_none()),
        "internal manager activity must not land in a keyed conversation"
    );

    engine.shutdown();
}

#[tokio::test]
async fn webhook_rejects_reserved_hub_ops_thread_key() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-wh-ops");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-wh-ops.db")).unwrap();
    let secrets = memory_vault(store.clone());
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine_with_secrets(dir.path(), default_runtime(), store, opener, secrets);

    let orch = register_ws(&engine, &ws, "orch-wh-ops")
        .orchestrator
        .unwrap();
    let created = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id.clone(),
            workspace: None,
            target_worker_type: None,
            kind: HubTriggerKind::Webhook,
            spec: "webhook".into(),
            timezone: None,
            prompt: "Inbound:".into(),
            enabled: true,
            auth_mode: Some(HubWebhookAuthMode::Bearer),
        })
        .unwrap();
    let auth = format!("Bearer {}", created.webhook_token.unwrap());

    for bad_key in ["hub-ops", "Hub-Ops", "  HUB-OPS  "] {
        let body = serde_json::json!({
            "prompt": "hello",
            "thread_key": bad_key,
        })
        .to_string();
        let err = engine
            .ingest_webhook(&created.trigger.id, Some(&auth), None, body.as_bytes())
            .await
            .unwrap_err();
        assert!(
            matches!(err, HubError::BadRequest(_)),
            "expected BadRequest for {bad_key}, got {err:?}"
        );
    }
    engine.shutdown();
}

#[tokio::test]
async fn amend_policy_marks_session_dirty_and_reopens_next_run_from_roster_defaults() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-amend-dirty");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-amend-dirty.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    register_ws(&engine, &ws, "orch-amend-dirty");
    let worker = create_worker_with(&engine, worker_req(&ws, "w-dirty"));

    let run1 = trigger_manual_run(&engine, &worker.id, "run 1").await;
    let handle1 = wait_for_worker(&opener, run1.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&handle1).await,
        AgentCommand::SubmitPrompt(_)
    ));
    let opens_after_run1 = opener.open_hub_max_turn_secs.lock().unwrap().len();
    handle1
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t-dirty-1"),
            model: "gpt-4o".into(),
        })
        .unwrap();
    wait_for_run_state(&engine, &run1.id, HubRunState::Running).await;

    engine
        .runner()
        .amend_run(
            &run1.id,
            AmendRunRequest {
                steer: None,
                approval_mode: Some("auto".into()),
                max_session_tokens: Some(42_000),
                max_cost_usd: Some(2.5),
            },
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        next_cmd(&handle1).await,
        AgentCommand::SetPermissionMode(meerai_policy::ApprovalMode::Auto)
    );
    assert!(matches!(
        next_cmd(&handle1).await,
        AgentCommand::SetBudget { .. }
    ));

    handle1
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-dirty-1"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run1.id, HubRunState::Done).await;

    let run2 = trigger_manual_run(&engine, &worker.id, "run 2").await;
    assert_eq!(run2.session_id, run1.session_id);
    let handle2 = wait_for_worker(&opener, run2.session_id.as_str()).await;
    assert!(
        opener.open_hub_max_turn_secs.lock().unwrap().len() > opens_after_run1,
        "amended policy must mark session dirty so run 2 reopens fresh from roster defaults"
    );
    assert!(matches!(
        next_cmd(&handle2).await,
        AgentCommand::SubmitPrompt(_)
    ));
    engine.shutdown();
}

#[tokio::test]
async fn follow_worker_with_older_run_id_slices_output_without_leaking_newer_run() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-follow-moved");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-follow-moved.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    register_ws(&engine, &ws, "orch-follow-moved");
    let worker = create_worker_with(&engine, worker_req(&ws, "w-moved"));

    let run1 = trigger_manual_run(&engine, &worker.id, "first task").await;
    let handle = wait_for_worker(&opener, run1.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t-1"),
            model: "gpt-4o".into(),
        })
        .unwrap();
    wait_for_run_state(&engine, &run1.id, HubRunState::Running).await;
    let run1_running = store.hub().get_run(&run1.id).unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    let ts1 = run1_running.started_at_ms + 5;
    opener.push_event(
        run1.session_id.as_str(),
        ts1,
        meerai_session::SessionEvent::AssistantMessage {
            provider: "openai".into(),
            model: "gpt-4o".into(),
            content: vec![meerai_session::ContentBlock::Text(
                "first run output".into(),
            )],
            tool_calls: Vec::new(),
            call_signatures: Vec::new(),
            usage: Default::default(),
            stream_digest: Default::default(),
        },
    );
    tokio::time::sleep(Duration::from_millis(10)).await;
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-1"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run1.id, HubRunState::Done).await;

    tokio::time::sleep(Duration::from_millis(10)).await;
    let run2 = trigger_manual_run(&engine, &worker.id, "second task").await;
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t-2"),
            model: "gpt-4o".into(),
        })
        .unwrap();
    wait_for_run_state(&engine, &run2.id, HubRunState::Running).await;
    let run2_running = store.hub().get_run(&run2.id).unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    opener.push_event(
        run2.session_id.as_str(),
        run2_running.started_at_ms + 5,
        meerai_session::SessionEvent::AssistantMessage {
            provider: "openai".into(),
            model: "gpt-4o".into(),
            content: vec![meerai_session::ContentBlock::Text(
                "second run output should stay isolated".into(),
            )],
            tool_calls: Vec::new(),
            call_signatures: Vec::new(),
            usage: Default::default(),
            stream_digest: Default::default(),
        },
    );

    let report = engine
        .runner()
        .follow_worker(&worker.id, Some(&run1.id))
        .await
        .unwrap();
    assert_eq!(report["run_id"], run1.id);
    assert_eq!(report["run_state"], "done");
    assert_eq!(report["session_moved_on"], true);
    assert_eq!(report["tail"], "first run output");
    engine.shutdown();
}

#[tokio::test]
async fn tool_follow_schema_exposes_run_id() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-schema");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-schema.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store, opener);
    let orch = register_ws(&engine, &ws, "orch-schema")
        .orchestrator
        .unwrap();
    let tools = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id);
    let follow_def = tools
        .definition()
        .into_iter()
        .find(|d| d.name == "hub-follow")
        .expect("hub-follow definition");
    assert_eq!(
        follow_def.parameters["properties"]["run_id"]["type"],
        "string"
    );
    engine.shutdown();
}

#[tokio::test]
async fn monotonic_child_usage_cost_rolls_through_registry_into_hub_run() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-child-cost");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-child-cost.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );
    register_ws(&engine, &ws, "orch-child-cost");
    let worker = create_worker_with(&engine, worker_req(&ws, "w-child-cost"));

    let run = trigger_manual_run(&engine, &worker.id, "delegate child steps").await;
    let handle = wait_for_worker(&opener, run.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    let tx = handle.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t-cost"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    for cumulative in [0.10, 0.15, 0.22, 0.30] {
        tx.send(AgentEvent::UsageUpdated {
            usage: Default::default(),
            cumulative: Default::default(),
            est_cost_usd: Some(cumulative),
            tokens_per_sec: None,
        })
        .unwrap();
    }
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t-cost"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    let done = wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    assert!(
        (done.est_cost_usd.unwrap_or(0.0) - 0.30).abs() < 1e-9,
        "monotonic cumulative parent + child updates must total 0.30, got {:?}",
        done.est_cost_usd
    );
    engine.shutdown();
}

#[tokio::test]
async fn workspace_brain_crud_and_runtime_context_injection() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-brain");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-brain.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener);

    register_ws(&engine, &ws, "orch-brain");
    let canonical = ws.canonicalize().unwrap().to_string_lossy().to_string();

    let notice = engine
        .runner()
        .save_workspace_memory(meerai_hub::SaveHubMemoryRequest {
            workspace: canonical.clone(),
            scope: None,
            id: None,
            kind: "notice".into(),
            title: "Staging DB resets nightly".into(),
            body: "Re-seed fixtures before integration runs.".into(),
            pinned: Some(false),
        })
        .unwrap();
    assert_eq!(notice.kind, meerai_store::ProjectMemoryKind::Notice);
    assert!(!notice.pinned);

    let pinned = engine
        .runner()
        .set_workspace_memory_pinned(&canonical, &notice.id, true)
        .unwrap();
    assert!(pinned.pinned);

    let hits = engine
        .runner()
        .list_workspace_memories(&canonical, Some("fixtures"))
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, notice.id);

    let brief =
        meerai_hub::build_orchestrator_runtime_context(&store, &canonical, 180, 1_000).unwrap();
    assert!(brief.contains("[Brain]"));
    assert!(brief.contains("Staging DB resets nightly"));

    engine
        .runner()
        .delete_workspace_memory(&canonical, &notice.id)
        .unwrap();
    assert!(
        engine
            .runner()
            .list_workspace_memories(&canonical, None)
            .unwrap()
            .is_empty()
    );
    engine.shutdown();
}

#[tokio::test]
async fn workspace_brain_compaction_supports_llm_json_and_deterministic_fallback() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-brain-compact");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-brain-compact.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener);

    register_ws(&engine, &ws, "orch-brain-compact");
    let canonical = ws.canonicalize().unwrap().to_string_lossy().to_string();
    let runner = engine.runner();

    let pinned = runner
        .save_workspace_memory(meerai_hub::SaveHubMemoryRequest {
            workspace: canonical.clone(),
            scope: None,
            id: None,
            kind: "decision".into(),
            title: "Pinned rule".into(),
            body: "Keep Brain pinned rules intact.".into(),
            pinned: Some(true),
        })
        .unwrap();
    for (title, body) in [
        ("Run step 1", "Completed migration 1"),
        ("Run step 2", "Completed migration 2"),
        ("Run step 3", "Completed migration 3"),
    ] {
        runner
            .save_workspace_memory(meerai_hub::SaveHubMemoryRequest {
                workspace: canonical.clone(),
                scope: None,
                id: None,
                kind: "progress".into(),
                title: title.into(),
                body: body.into(),
                pinned: Some(false),
            })
            .unwrap();
    }

    let prepared = runner
        .prepare_brain_compaction(&canonical, false, Some("migrations"))
        .unwrap();
    assert_eq!(prepared.before_count, 4);
    assert_eq!(prepared.candidate_ids.len(), 3);
    assert!(!prepared.candidate_ids.contains(&pinned.id));

    let concurrent = runner
        .save_workspace_memory(meerai_hub::SaveHubMemoryRequest {
            workspace: canonical.clone(),
            scope: None,
            id: None,
            kind: "notice".into(),
            title: "Concurrent notice".into(),
            body: "Inserted mid-compaction".into(),
            pinned: Some(false),
        })
        .unwrap();

    let llm_outcome = runner
        .commit_brain_compaction(
            &prepared,
            Some(
                r#"[{"kind":"progress","title":"Migrations completed","body":"Migrations 1 through 3 completed."}]"#,
            ),
        )
        .unwrap();
    assert!(llm_outcome.used_model);
    assert_eq!(llm_outcome.after_count, 3);
    assert!(llm_outcome.memories.iter().any(|m| m.id == pinned.id));
    assert!(llm_outcome.memories.iter().any(|m| m.id == concurrent.id));
    assert!(
        llm_outcome
            .memories
            .iter()
            .any(|m| m.title == "Migrations completed")
    );

    let fallback_outcome = runner
        .compact_workspace_brain_deterministic(meerai_hub::CompactHubBrainRequest {
            workspace: canonical.clone(),
            scope: None,
            include_pinned: false,
            focus: None,
        })
        .unwrap();
    assert!(!fallback_outcome.used_model);
    assert_eq!(fallback_outcome.after_count, 3);
    assert!(fallback_outcome.memories.iter().any(|m| m.id == pinned.id));

    let audits = store
        .hub_audit()
        .list(&meerai_store::HubAuditQuery {
            workspace: Some(canonical),
            action: Some(meerai_hub::audit::ACTION_BRAIN_COMPACT.to_string()),
            ..Default::default()
        })
        .unwrap();
    assert!(!audits.is_empty());
    engine.shutdown();
}

#[tokio::test]
async fn summarize_and_delete_thread_saves_memory_keeps_tasks_and_rejects_active_run() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-sum-del");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-sum-del.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    register_ws(&engine, &ws, "orch-sum-del");
    let canonical = ws.canonicalize().unwrap().to_string_lossy().to_string();
    let worker = create_worker_with(&engine, worker_req(&ws, "w-sum-del"));
    let task = engine
        .runner()
        .upsert_task(meerai_hub::UpsertTaskRequest {
            id: None,
            workspace: canonical.clone(),
            title: "Ship release notes".into(),
            goal: "Prepare changelog summary".into(),
            status: None,
            assigned_agent_id: None,
            active_run_id: None,
            summary: None,
        })
        .unwrap();

    let run = engine
        .runner()
        .run_delegated(
            &worker.id,
            "draft release notes".into(),
            Some(task.id.clone()),
            None,
            None,
        )
        .await
        .unwrap();
    let handle = wait_for_worker(&opener, run.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t-sum"),
            model: "gpt-4o".into(),
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    let active_err = engine
        .runner()
        .summarize_and_delete_thread(&run.session_id, Some("outcomes"))
        .await
        .unwrap_err();
    assert!(matches!(active_err, HubError::Conflict(_)));

    opener.push_event(
        run.session_id.as_str(),
        10,
        meerai_session::SessionEvent::UserMessage {
            source: meerai_session::InputSource::User,
            content: vec![meerai_session::ContentBlock::Text(
                "draft release notes".into(),
            )],
        },
    );
    opener.push_event(
        run.session_id.as_str(),
        20,
        meerai_session::SessionEvent::AssistantMessage {
            provider: "openai".into(),
            model: "gpt-4o".into(),
            content: vec![meerai_session::ContentBlock::Text(
                "Drafted release notes in CHANGELOG.md".into(),
            )],
            tool_calls: Vec::new(),
            call_signatures: Vec::new(),
            usage: Default::default(),
            stream_digest: Default::default(),
        },
    );
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-sum"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;

    let outcome = engine
        .runner()
        .summarize_and_delete_thread(&run.session_id, Some("outcomes"))
        .await
        .unwrap();
    assert!(outcome.deleted);
    assert!(!outcome.used_model);
    let saved = outcome.memory.expect("summary memory saved to Brain");
    assert_eq!(
        saved.source_session_id.as_deref(),
        Some(run.session_id.as_str())
    );
    assert!(saved.body.contains("Drafted release notes in CHANGELOG.md"));
    assert!(store.hub().get_run(&run.id).unwrap().is_none());

    let task_after = store
        .hub()
        .get_task(&task.id)
        .unwrap()
        .expect("task preserved");
    assert_eq!(task_after.title, "Ship release notes");
    assert!(task_after.active_run_id.is_none());

    engine.shutdown();
}

#[tokio::test]
async fn dismiss_run_hides_failed_count_while_preserving_continue_run() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-dismiss");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-dismiss.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    register_ws(&engine, &ws, "orch-dismiss");
    let canonical = ws.canonicalize().unwrap().to_string_lossy().to_string();
    let worker = create_worker_with(&engine, worker_req(&ws, "w-dismiss"));
    let task = engine
        .runner()
        .upsert_task(meerai_hub::UpsertTaskRequest {
            id: None,
            workspace: canonical.clone(),
            title: "Retryable job".into(),
            goal: "Complete even if first attempt fails".into(),
            status: None,
            assigned_agent_id: None,
            active_run_id: None,
            summary: None,
        })
        .unwrap();

    let run = engine
        .runner()
        .run_delegated(
            &worker.id,
            "run step 1".into(),
            Some(task.id.clone()),
            None,
            None,
        )
        .await
        .unwrap();
    let handle = wait_for_worker(&opener, run.session_id.as_str()).await;
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-dismiss-fail"),
            reason: TurnEndReason::Failed {
                error: "network blip".into(),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Failed).await;

    let before_ws = engine
        .runner()
        .list_workspaces()
        .unwrap()
        .into_iter()
        .find(|w| w.workspace == canonical)
        .unwrap();
    assert_eq!(before_ws.failed_runs, 1);

    let dismissed = engine.runner().dismiss_run(&run.id).unwrap();
    assert!(dismissed.dismissed_at_ms.is_some());

    let after_ws = engine
        .runner()
        .list_workspaces()
        .unwrap()
        .into_iter()
        .find(|w| w.workspace == canonical)
        .unwrap();
    assert_eq!(after_ws.failed_runs, 0);

    let retried = engine
        .runner()
        .continue_run(
            &run.id,
            meerai_hub::ContinueRunRequest {
                prompt: "Retry after transient error".into(),
                inspected: true,
                inspection_note: Some("Verified transient failure".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(retried.parent_run_id.as_deref(), Some(run.id.as_str()));
    assert_eq!(retried.task_id.as_deref(), Some(task.id.as_str()));

    engine.shutdown();
}

#[tokio::test]
async fn network_egress_request_dedups_approves_live_and_resolves_dynamically() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-net");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("delegation-net.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    let orch = register_ws(&engine, &ws, "orch-net").orchestrator.unwrap();
    let worker = create_worker_with(&engine, worker_req(&ws, "w-net"));
    let runner = engine.runner();

    let initial_orch = runner.resolve_agent_network_policy(&orch.id);
    let meerai_core::network::NetworkPolicy::AllowHosts {
        allow_groups: init_orch_groups,
    } = initial_orch
    else {
        panic!("expected default AllowHosts for orch, got {initial_orch:?}");
    };
    let compiled_init_orch =
        meerai_core::network::CompiledNetworkAllowlist::compile(&init_orch_groups).unwrap();
    assert!(compiled_init_orch.is_allowed("registry.npmjs.org", 443));
    assert!(!compiled_init_orch.is_allowed("graph.facebook.com", 443));
    assert!(!compiled_init_orch.is_allowed("evil.com", 443));

    let initial_worker = runner.resolve_agent_network_policy(&worker.id);
    let meerai_core::network::NetworkPolicy::AllowHosts {
        allow_groups: init_worker_groups,
    } = initial_worker
    else {
        panic!("expected default AllowHosts for worker, got {initial_worker:?}");
    };
    let compiled_init_worker =
        meerai_core::network::CompiledNetworkAllowlist::compile(&init_worker_groups).unwrap();
    assert!(compiled_init_worker.is_allowed("registry.npmjs.org", 443));
    assert!(!compiled_init_worker.is_allowed("rupload.facebook.com", 443));
    assert!(!compiled_init_worker.is_allowed("evil.com", 443));

    let err = runner
        .request_network_egress(
            &orch.id,
            None,
            vec!["localhost".to_string()],
            "bad".to_string(),
        )
        .unwrap_err();
    assert!(matches!(err, meerai_hub::HubError::BadRequest(_)));

    let r1 = runner
        .request_network_egress(
            &orch.id,
            None,
            vec!["https://graph.facebook.com/v20.0".to_string()],
            "Publish reels".to_string(),
        )
        .unwrap();
    let r2 = runner
        .request_network_egress(
            &orch.id,
            None,
            vec!["graph.facebook.com".to_string()],
            "Duplicate".to_string(),
        )
        .unwrap();
    assert_eq!(r1.len(), 1);
    assert_eq!(r1[0].id, r2[0].id);
    assert_eq!(
        r1[0].status,
        meerai_store::HubPermissionRequestStatus::Escalated
    );
    assert_eq!(r1[0].target, "graph.facebook.com");

    let w_req = runner
        .request_worker_permission(
            &worker.id,
            None,
            meerai_store::HubPermissionRequestKind::Network,
            "rupload.facebook.com".to_string(),
            "allow".to_string(),
            "Upload video".to_string(),
        )
        .unwrap();
    assert_eq!(
        w_req.status,
        meerai_store::HubPermissionRequestStatus::PendingOrchestrator
    );

    runner
        .decide_permission_request_as_operator(
            &r1[0].id,
            meerai_hub::DecidePermissionRequest {
                approve: true,
                granted_level: None,
                note: None,
                resume_worker: false,
            },
        )
        .await
        .unwrap();
    let orch_net = runner.resolve_agent_network_policy(&orch.id);
    let meerai_core::network::NetworkPolicy::AllowHosts {
        allow_groups: orch_groups,
    } = orch_net
    else {
        panic!("expected AllowHosts for orch, got {orch_net:?}");
    };
    let compiled_orch =
        meerai_core::network::CompiledNetworkAllowlist::compile(&orch_groups).unwrap();
    assert!(compiled_orch.is_allowed("graph.facebook.com", 443));
    assert!(compiled_orch.is_allowed("registry.npmjs.org", 443));
    assert!(!compiled_orch.is_allowed("evil.com", 443));

    runner
        .decide_permission_request_as_operator(
            &w_req.id,
            meerai_hub::DecidePermissionRequest {
                approve: true,
                granted_level: None,
                note: None,
                resume_worker: false,
            },
        )
        .await
        .unwrap();

    let worker_net = runner.resolve_agent_network_policy(&worker.id);
    let meerai_core::network::NetworkPolicy::AllowHosts { allow_groups } = worker_net else {
        panic!("expected AllowHosts, got {worker_net:?}");
    };
    let compiled = meerai_core::network::CompiledNetworkAllowlist::compile(&allow_groups).unwrap();
    assert!(compiled.is_allowed("rupload.facebook.com", 443));
    assert!(compiled.is_allowed("registry.npmjs.org", 443));
    assert!(!compiled.is_allowed("evil.com", 443));

    let canonical = ws.canonicalize().unwrap().to_string_lossy().to_string();
    runner
        .update_workspace_network(meerai_hub::UpdateWorkspaceNetworkRequest {
            workspace: canonical,
            network_policy: meerai_store::HubNetworkPolicy::deny(),
        })
        .await
        .unwrap();
    assert_eq!(
        runner.resolve_agent_network_policy(&orch.id),
        meerai_core::network::NetworkPolicy::Deny
    );
    assert_eq!(
        runner.resolve_agent_network_policy(&worker.id),
        meerai_core::network::NetworkPolicy::Deny
    );

    engine.shutdown();
}

#[tokio::test]
async fn live_network_request_parks_in_turn_and_resumes_without_queuing_prompts() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-live-net-wait");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("live-net-wait.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    let orch = register_ws(&engine, &ws, "orch-live-net")
        .orchestrator
        .unwrap();
    let runner = engine.runner();
    let started = runner
        .run_manual(&orch.id, "Publish reel".to_string())
        .await
        .unwrap();
    let worker = wait_for_worker(&opener, &started.session_id).await;
    assert!(matches!(
        next_cmd(&worker).await,
        meerai_agents::AgentCommand::SubmitPrompt(ref p) if p == "Publish reel"
    ));
    wait_for_run_state(&engine, &started.id, HubRunState::Running).await;

    let runner_wait = Arc::clone(runner);
    let orch_id = orch.id.clone();
    let sid = started.session_id.clone();
    let wait_task = tokio::spawn(async move {
        runner_wait
            .request_network_egress_and_wait(
                &orch_id,
                Some(&sid),
                vec![
                    "graph.facebook.com".to_string(),
                    "blocked.example.com".to_string(),
                ],
                "Need Facebook Graph API".to_string(),
            )
            .await
            .unwrap()
    });

    let parked = wait_for_run_state(&engine, &started.id, HubRunState::Parked).await;
    assert_eq!(
        parked.parked_reason,
        Some(meerai_store::HubParkedReason::Permission)
    );

    let pending = runner
        .list_permission_requests(
            Some(&orch.workspace),
            Some(meerai_store::HubPermissionRequestStatus::Escalated),
        )
        .unwrap();
    assert_eq!(pending.len(), 2);
    let allow_req = pending
        .iter()
        .find(|r| r.target == "graph.facebook.com")
        .unwrap();
    let deny_req = pending
        .iter()
        .find(|r| r.target == "blocked.example.com")
        .unwrap();

    runner
        .decide_permission_request_as_operator(
            &deny_req.id,
            meerai_hub::DecidePermissionRequest {
                approve: false,
                granted_level: None,
                note: Some("Not needed".to_string()),
                resume_worker: false,
            },
        )
        .await
        .unwrap();
    runner
        .decide_permission_request_as_operator(
            &allow_req.id,
            meerai_hub::DecidePermissionRequest {
                approve: true,
                granted_level: None,
                note: None,
                resume_worker: true,
            },
        )
        .await
        .unwrap();

    let outcomes = wait_task.await.unwrap();
    assert_eq!(outcomes.len(), 2);
    assert_eq!(
        outcomes[0].status,
        meerai_store::HubPermissionRequestStatus::Approved
    );
    assert_eq!(
        outcomes[1].status,
        meerai_store::HubPermissionRequestStatus::Denied
    );

    wait_for_run_state(&engine, &started.id, HubRunState::Running).await;
    let all_runs = store
        .hub()
        .list_runs(Some(&orch.workspace), None, 20)
        .unwrap();
    assert_eq!(
        all_runs.len(),
        1,
        "waking a parked permission waiter must not enqueue extra user prompts: {all_runs:?}"
    );
    assert!(worker.cmd_rx.lock().await.try_recv().is_err());

    engine.shutdown();
}

#[tokio::test]
async fn operator_permission_resume_coalesces_multiple_decisions_into_single_queued_notice() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws-coalesce-net");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("coalesce-net.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(
        dir.path(),
        default_runtime(),
        store.clone(),
        Arc::clone(&opener),
    );

    let orch = register_ws(&engine, &ws, "orch-coalesce")
        .orchestrator
        .unwrap();
    let runner = engine.runner();
    let started = runner
        .run_manual(&orch.id, "Publish".to_string())
        .await
        .unwrap();
    let worker = wait_for_worker(&opener, &started.session_id).await;
    let _ = next_cmd(&worker).await;
    wait_for_run_state(&engine, &started.id, HubRunState::Running).await;

    let created = runner
        .request_network_egress(
            &orch.id,
            Some(&started.session_id),
            vec![
                "graph.facebook.com".to_string(),
                "rupload.facebook.com".to_string(),
                "pypi.org".to_string(),
            ],
            "Offline approvals".to_string(),
        )
        .unwrap();
    assert_eq!(created.len(), 3);

    for req in &created {
        runner
            .decide_permission_request_as_operator(
                &req.id,
                meerai_hub::DecidePermissionRequest {
                    approve: true,
                    granted_level: None,
                    note: None,
                    resume_worker: true,
                },
            )
            .await
            .unwrap();
    }

    let all_runs = store
        .hub()
        .list_runs(Some(&orch.workspace), None, 20)
        .unwrap();
    assert_eq!(all_runs.len(), 2);
    let queued = all_runs
        .into_iter()
        .find(|r| r.id != started.id)
        .expect("expected single coalesced queued notice run");
    assert_eq!(queued.state, HubRunState::Queued);
    assert!(queued.prompt.contains("graph.facebook.com"));
    assert!(queued.prompt.contains("rupload.facebook.com"));
    assert!(queued.prompt.contains("pypi.org"));

    engine.shutdown();
}
