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
