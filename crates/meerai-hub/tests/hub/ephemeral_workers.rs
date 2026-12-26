use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use meerai_agents::{
    AgentCommand, AgentEvent, ApprovalRequest, TurnEndReason, TurnId, load_memory_prompt_in_scope,
};
use meerai_core::env::now_millis;
use meerai_core::{EffectClass, ToolOutput, Toolset};
use meerai_hub::{
    CreateTriggerRequest, DecideApprovalRequest, HubCreateWorkspaceRequest, HubEngine,
    HubManagerToolset, HubRuntimeConfig, SaveHubMemoryRequest, trust_workspace_crons_in_store,
};
use meerai_policy::{ApprovalMode, PermissionAction, PermissionCheck, PolicyEngine};
use meerai_session::{
    ApprovalDecision, ApprovalKind, ApprovalPreview, CallId, RequestId, SessionEvent, SessionId,
    TurnTrigger,
};
use meerai_store::{
    HubAgentLifecycle, HubAgentRole, HubAgentState, HubPermissionLevel, HubRunState, HubSignalKind,
    HubToolProfile, HubTriggerKind, HubWorkspaceIsolation, MemoryScope, Store, UsageEntry,
};
use tempfile::TempDir;

use super::common::{
    FakeOpener, init_git_repo, next_cmd, start_engine, wait_for_run_state, wait_for_worker,
};

fn new_engine(dir: &Path, store: Store, opener: Arc<FakeOpener>) -> HubEngine {
    start_engine(
        dir,
        HubRuntimeConfig {
            scheduler_enabled: false,
            default_worker_idle_ttl_secs: 60,
            ..HubRuntimeConfig::default()
        },
        store,
        opener,
    )
}

async fn wait_for_agent_state(
    engine: &HubEngine,
    agent_id: &str,
    expected: HubAgentState,
) -> meerai_store::HubAgent {
    for _ in 0..320 {
        if let Some(agent) = engine.runner().store().hub().get_agent(agent_id).unwrap()
            && agent.state == expected
        {
            return agent;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("agent {agent_id} did not reach {expected:?}");
}

#[tokio::test]
async fn ephemeral_worker_spawns_on_demand_reaps_after_ttl_preserves_history_and_distills_memory() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("acme");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), Arc::clone(&opener));
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "acme".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let initial_agents = store.hub().list_agents(Some(&created.workspace)).unwrap();
    assert_eq!(initial_agents.len(), 1);
    assert_eq!(initial_agents[0].role, HubAgentRole::Orchestrator);
    let orch = initial_agents[0].clone();

    let toolset = HubManagerToolset::new(Arc::clone(runner), orch.id.clone());
    let assign_out = toolset
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "worker_type": "explorer",
                "idle_ttl_secs": 60,
                "prompt": "Find auth entry point"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let ToolOutput::Text(assign_json) = assign_out else {
        panic!("expected text output");
    };
    let assigned: serde_json::Value = serde_json::from_str(&assign_json).unwrap();
    let worker_id = assigned["agent_id"].as_str().unwrap().to_string();
    let run_id = assigned["run_id"].as_str().unwrap().to_string();
    let session_id = assigned["session_id"].as_str().unwrap().to_string();

    let worker = store.hub().get_agent(&worker_id).unwrap().unwrap();
    assert!(worker.name.starts_with("explorer-"), "got {}", worker.name);
    assert_eq!(worker.worker_type.as_deref(), Some("explorer"));
    assert_eq!(worker.lifecycle, HubAgentLifecycle::Ephemeral);
    assert_eq!(worker.idle_ttl_secs, Some(60));
    assert_eq!(worker.state, HubAgentState::Active);

    let handle = wait_for_worker(&opener, &session_id).await;
    let tx = handle.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("turn-1"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    let done_run = wait_for_run_state(&engine, &run_id, HubRunState::Done).await;
    assert_eq!(done_run.agent_id, worker_id);

    store
        .usage()
        .record(&UsageEntry {
            session_id: session_id.clone(),
            parent_session_id: None,
            turn_id: Some("turn-1".into()),
            agent_id: Some(worker_id.clone()),
            task_type: None,
            provider: "openai".into(),
            model: "gpt-5".into(),
            prompt_tokens: 100,
            completion_tokens: 40,
            cached_tokens: 0,
            est_cost_usd: Some(0.02),
            ts_ms: now_millis(),
        })
        .unwrap();

    let now = now_millis();
    assert!(
        runner
            .supervisor()
            .reap_idle_workers(now + 10_000)
            .await
            .unwrap()
            .is_empty(),
        "worker must stay alive before idle_ttl_secs expires"
    );
    assert!(
        runner
            .supervisor()
            .reap_idle_workers(now + 61_000)
            .await
            .unwrap()
            .contains(&worker_id)
    );

    let terminated = store.hub().get_agent(&worker_id).unwrap().unwrap();
    assert_eq!(terminated.state, HubAgentState::Terminated);
    assert!(terminated.terminated_at_ms.is_some());
    assert!(
        !runner
            .registry()
            .has_session(&SessionId::from(session_id.as_str())),
        "terminated worker session must be closed"
    );
    let active_list = store.hub().list_agents(Some(&created.workspace)).unwrap();
    assert_eq!(active_list.len(), 1);
    let runs_after = store
        .hub()
        .list_runs(Some(&created.workspace), Some(&worker_id), 10)
        .unwrap();
    assert_eq!(runs_after.len(), 1);
    let cost = store.usage().cost_by_agent_since(&worker_id, None).unwrap();
    assert!(cost > 0.0);

    let exp_memories = store
        .memories()
        .list_in_scope(
            &created.workspace,
            &MemoryScope::WorkerType("explorer".into()),
        )
        .unwrap();
    assert_eq!(exp_memories.len(), 1);

    let rejected = toolset
        .invoke(
            "hub-assign",
            &serde_json::json!({
                "agent_id": worker_id,
                "prompt": "Reuse terminated worker"
            })
            .to_string(),
        )
        .await
        .unwrap_err();
    assert!(
        rejected.to_string().contains("terminated"),
        "unexpected error: {rejected}"
    );
}

#[tokio::test]
async fn scheduled_worker_spawns_parks_safely_and_terminates_immediately() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("sched");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), Arc::clone(&opener));
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "sched".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let trigger = runner
        .create_trigger(CreateTriggerRequest {
            agent_id: String::new(),
            workspace: Some(created.workspace.clone()),
            target_worker_type: Some("reviewer".into()),
            kind: HubTriggerKind::Schedule,
            spec: "* * * * *".into(),
            prompt: "Run scheduled review".into(),
            enabled: true,
            auth_mode: None,
            timezone: Some("UTC".into()),
        })
        .unwrap()
        .trigger;
    trust_workspace_crons_in_store(Path::new(&created.workspace), &store).unwrap();
    let due_ms = trigger.next_fire_ms.unwrap();

    let dispatched = runner.scheduler().tick_at(due_ms).await.unwrap();
    assert_eq!(dispatched.len(), 1);
    let run = &dispatched[0];
    let worker = store.hub().get_agent(&run.agent_id).unwrap().unwrap();
    assert_eq!(worker.worker_type.as_deref(), Some("reviewer"));
    assert_eq!(worker.lifecycle, HubAgentLifecycle::Scheduled);
    assert_eq!(worker.idle_ttl_secs, Some(0));

    let handle = wait_for_worker(&opener, &run.session_id).await;
    let req_id = RequestId::from_raw("req-sched-1");
    let turn_id = TurnId::from("turn-sched-1");
    let preview = ApprovalPreview {
        title: "Save note".into(),
        detail: "memory-save".into(),
    };
    opener.push_event(
        &run.session_id,
        100,
        SessionEvent::ApprovalRequested {
            request_id: req_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview: preview.clone(),
        },
    );
    let tx = handle.event_tx.as_ref().unwrap();
    tx.send(AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: req_id.clone(),
            turn_id: turn_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview,
            effect: Some(EffectClass::Write),
        },
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Parked).await;

    let reaped_while_parked = runner
        .supervisor()
        .reap_idle_workers(due_ms + 1_000_000)
        .await
        .unwrap();
    assert!(
        reaped_while_parked.is_empty(),
        "scheduled worker must not terminate while parked"
    );
    let still_active = store.hub().get_agent(&worker.id).unwrap().unwrap();
    assert_eq!(still_active.state, HubAgentState::Active);

    runner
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
    tx.send(AgentEvent::TurnCompleted {
        turn_id,
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    drop(handle);

    let terminated = wait_for_agent_state(&engine, &worker.id, HubAgentState::Terminated).await;
    assert!(terminated.terminated_at_ms.is_some());
}

#[tokio::test]
async fn worker_type_memory_isolation_readonly_safety_and_dirty_worktree_guard() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("repo");
    std::fs::create_dir_all(&ws).unwrap();
    init_git_repo(&ws);
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), Arc::clone(&opener));
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "repo".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    runner
        .save_workspace_memory(SaveHubMemoryRequest {
            workspace: created.workspace.clone(),
            scope: Some("worker_type:explorer".into()),
            id: None,
            kind: "fact".into(),
            title: "Auth entry".into(),
            body: "Auth lives in auth.rs".into(),
            pinned: Some(true),
        })
        .unwrap();

    let ws_path = Path::new(&created.workspace);
    let exp_prompt = load_memory_prompt_in_scope(
        &store,
        ws_path,
        &MemoryScope::WorkerType("explorer".into()),
        2048,
    )
    .unwrap();
    assert!(exp_prompt.contains("Auth lives in auth.rs"));
    let imp_prompt = load_memory_prompt_in_scope(
        &store,
        ws_path,
        &MemoryScope::WorkerType("implementer".into()),
        2048,
    )
    .unwrap_or_default();
    assert!(!imp_prompt.contains("Auth lives in auth.rs"));
    let ws_prompt = load_memory_prompt_in_scope(&store, ws_path, &MemoryScope::Workspace, 2048)
        .unwrap_or_default();
    assert!(!ws_prompt.contains("Auth lives in auth.rs"));

    let explorer = runner
        .spawn_ephemeral_worker(
            &created.workspace,
            "explorer",
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
    assert_eq!(explorer.tool_profile, HubToolProfile::Readonly);
    assert_eq!(explorer.approval_mode, "ask");
    let caps = explorer.capabilities.as_ref().unwrap();
    let mem_save = caps.tools.iter().find(|t| t.tool == "memory-save");
    assert_eq!(
        mem_save.map(|g| g.permission),
        Some(HubPermissionLevel::Allow)
    );
    assert!(
        caps.tools
            .iter()
            .all(|t| t.tool != "code-write_file" && t.tool != "code-shell")
    );

    let plan_policy = PolicyEngine::new(ApprovalMode::Plan);
    assert!(plan_policy.plan_denies(&PermissionCheck {
        action: PermissionAction::Edit,
        effect: EffectClass::Write,
        resource: "auth.rs".into(),
        tool_name: "memory-save".into(),
    }));

    let clean_worker = runner
        .spawn_ephemeral_worker(
            &created.workspace,
            "implementer",
            None,
            None,
            None,
            None,
            None,
            Some(HubWorkspaceIsolation::GitWorktree),
        )
        .unwrap();
    let clean_wt = meerai_hub::worktree::ensure_agent_worktree(
        dir.path(),
        Path::new(&created.workspace),
        &clean_worker.id,
    )
    .unwrap();
    assert!(clean_wt.exists());
    runner
        .terminate_worker(&clean_worker.id, "done_clean")
        .await
        .unwrap();
    assert!(!clean_wt.exists(), "clean worktree must be removed");

    let dirty_worker = runner
        .spawn_ephemeral_worker(
            &created.workspace,
            "implementer",
            None,
            None,
            None,
            None,
            None,
            Some(HubWorkspaceIsolation::GitWorktree),
        )
        .unwrap();
    let dirty_wt = meerai_hub::worktree::ensure_agent_worktree(
        dir.path(),
        Path::new(&created.workspace),
        &dirty_worker.id,
    )
    .unwrap();
    std::fs::write(dirty_wt.join("uncommitted.txt"), "keep me\n").unwrap();
    runner
        .terminate_worker(&dirty_worker.id, "done_dirty")
        .await
        .unwrap();
    assert!(dirty_wt.exists(), "dirty worktree must be preserved");
    let signals = store
        .hub_signals()
        .list_pending(&created.workspace)
        .unwrap();
    assert!(
        signals.iter().any(|s| {
            s.kind == HubSignalKind::WorkerTransition
                && s.payload.contains("uncommitted changes")
                && s.agent_id.as_deref() == Some(dirty_worker.id.as_str())
        }),
        "expected dirty worktree signal, got {signals:?}"
    );
}

#[tokio::test]
async fn create_thread_ensure_orchestrator_prompt_save_and_scoped_summarize_delete() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("hub-actions");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), Arc::clone(&opener));
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "Acme Studio".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let overviews = runner.list_workspaces().unwrap();
    assert_eq!(overviews[0].name.as_deref(), Some("Acme Studio"));

    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&created.workspace)
        .unwrap()
        .unwrap();

    let thread = runner
        .create_thread(&orch.id, Some("Launch plan"))
        .await
        .unwrap();
    assert_eq!(thread.title.as_deref(), Some("Launch plan"));
    assert_eq!(thread.agent_id, orch.id);

    let events = runner
        .session_events(&thread.session_id, None, None)
        .await
        .unwrap();
    assert_eq!(events.approval_mode.as_deref(), Some("ask"));

    runner
        .set_agent_state(&orch.id, HubAgentState::Paused)
        .unwrap();
    let paused_err = runner.create_thread(&orch.id, None).await.unwrap_err();
    assert!(
        matches!(paused_err, meerai_hub::HubError::Conflict(_)),
        "expected conflict for paused orchestrator, got {paused_err:?}"
    );

    let resumed = runner
        .ensure_workspace_orchestrator(&created.workspace)
        .unwrap();
    assert_eq!(resumed.id, orch.id);
    assert_eq!(resumed.state, HubAgentState::Active);

    let types_after_save = runner
        .save_worker_type_prompt(meerai_hub::SaveWorkerTypePromptRequest {
            workspace: created.workspace.clone(),
            worker_type: "explorer".into(),
            instructions: Some("Always cite file paths.".into()),
        })
        .unwrap();
    let explorer_type = types_after_save
        .iter()
        .find(|t| t.id == "explorer")
        .unwrap();
    assert_eq!(explorer_type.instructions, "Always cite file paths.");

    let types_after_reset = runner
        .save_worker_type_prompt(meerai_hub::SaveWorkerTypePromptRequest {
            workspace: created.workspace.clone(),
            worker_type: "explorer".into(),
            instructions: None,
        })
        .unwrap();
    let explorer_reset = types_after_reset
        .iter()
        .find(|t| t.id == "explorer")
        .unwrap();
    assert_ne!(explorer_reset.instructions, "Always cite file paths.");

    let bad_type = runner
        .save_worker_type_prompt(meerai_hub::SaveWorkerTypePromptRequest {
            workspace: created.workspace.clone(),
            worker_type: "../escape".into(),
            instructions: Some("nope".into()),
        })
        .unwrap_err();
    assert!(matches!(bad_type, meerai_hub::HubError::BadRequest(_)));

    let worker = runner
        .spawn_ephemeral_worker(
            &created.workspace,
            "explorer",
            Some(60),
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
    let worker_thread_brain = runner
        .create_thread(&worker.id, Some("Architecture notes"))
        .await
        .unwrap();
    let worker_thread_role = runner
        .create_thread(&worker.id, Some("Explorer notes"))
        .await
        .unwrap();

    let run_brain = runner
        .submit_session_prompt(&worker_thread_brain.session_id, "Check layout".into())
        .await
        .unwrap();
    let handle_brain = wait_for_worker(&opener, &worker_thread_brain.session_id).await;
    handle_brain
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-b"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run_brain.id, HubRunState::Done).await;

    let brain_outcome = runner
        .summarize_and_delete_thread_in_scope(
            &worker_thread_brain.session_id,
            Some("Keep layout findings"),
            Some("workspace"),
        )
        .await
        .unwrap();
    assert!(brain_outcome.deleted);
    let brain_mem = brain_outcome.memory.expect("memory saved");
    assert_eq!(brain_mem.scope, MemoryScope::Workspace);

    let run_role = runner
        .submit_session_prompt(&worker_thread_role.session_id, "Check auth".into())
        .await
        .unwrap();
    let handle_role = wait_for_worker(&opener, &worker_thread_role.session_id).await;
    handle_role
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-r"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run_role.id, HubRunState::Done).await;

    let role_outcome = runner
        .summarize_and_delete_thread_in_scope(&worker_thread_role.session_id, None, None)
        .await
        .unwrap();
    assert!(role_outcome.deleted);
    let role_mem = role_outcome.memory.expect("memory saved");
    assert_eq!(role_mem.scope, MemoryScope::WorkerType("explorer".into()));

    runner.terminate_worker(&worker.id, "done").await.unwrap();
    let terminated_err = runner.create_thread(&worker.id, None).await.unwrap_err();
    assert!(
        matches!(terminated_err, meerai_hub::HubError::Conflict(_)),
        "expected conflict for terminated worker, got {terminated_err:?}"
    );
}

#[tokio::test]
async fn continue_run_respawns_terminated_worker_and_preserves_guards() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("respawn");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), Arc::clone(&opener));
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "respawn".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let mut legacy_req =
        super::common::worker_req(Path::new(&created.workspace), "PackVision-support");
    legacy_req.instructions = Some("Handle PackVision support triage".into());
    let legacy = runner.create_agent(legacy_req).unwrap();
    let task = runner
        .upsert_task(meerai_hub::UpsertTaskRequest {
            id: None,
            workspace: created.workspace.clone(),
            title: "Support triage".into(),
            goal: "Inspect live alerts".into(),
            status: None,
            assigned_agent_id: Some(Some(legacy.id.clone())),
            active_run_id: None,
            summary: None,
        })
        .unwrap();
    let legacy_run = runner
        .run_delegated(
            &legacy.id,
            "Run PackVision support triage".into(),
            Some(task.id.clone()),
            None,
            None,
        )
        .await
        .unwrap();
    let legacy_handle = wait_for_worker(&opener, &legacy_run.session_id).await;
    assert!(matches!(
        next_cmd(&legacy_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    legacy_handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-legacy-fail"),
            reason: TurnEndReason::Failed {
                error: "interrupted".into(),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &legacy_run.id, HubRunState::Failed).await;
    drop(legacy_handle);
    runner
        .terminate_worker(&legacy.id, "idle_ttl_expired")
        .await
        .unwrap();

    let legacy_cont = runner
        .continue_run(
            &legacy_run.id,
            meerai_hub::ContinueRunRequest {
                prompt: "Continue triage".into(),
                inspected: false,
                inspection_note: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        legacy_cont.parent_run_id.as_deref(),
        Some(legacy_run.id.as_str())
    );
    assert_eq!(legacy_cont.task_id.as_deref(), Some(task.id.as_str()));
    assert_ne!(legacy_cont.agent_id, legacy.id);
    assert_ne!(legacy_cont.session_id, legacy_run.session_id);
    assert!(legacy_cont.prompt.contains("Run PackVision support triage"));
    assert!(legacy_cont.prompt.contains("Continue triage"));

    let legacy_replacement = store
        .hub()
        .get_agent(&legacy_cont.agent_id)
        .unwrap()
        .unwrap();
    assert_eq!(legacy_replacement.name, "PackVision-support");
    assert_eq!(
        legacy_replacement.instructions.as_deref(),
        Some("Handle PackVision support triage")
    );
    let updated_task = store
        .hub()
        .list_tasks(&created.workspace)
        .unwrap()
        .into_iter()
        .find(|t| t.id == task.id)
        .unwrap();
    assert_eq!(
        updated_task.assigned_agent_id.as_deref(),
        Some(legacy_replacement.id.as_str())
    );
    assert_eq!(
        updated_task.active_run_id.as_deref(),
        Some(legacy_cont.id.as_str())
    );
    let legacy_cont_handle = wait_for_worker(&opener, &legacy_cont.session_id).await;
    assert!(matches!(
        next_cmd(&legacy_cont_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    legacy_cont_handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-legacy-cont-done"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &legacy_cont.id, HubRunState::Done).await;
    drop(legacy_cont_handle);

    let paused = runner
        .create_agent(super::common::worker_req(
            Path::new(&created.workspace),
            "paused-helper",
        ))
        .unwrap();
    let paused_run = runner
        .run_manual(&paused.id, "Do work".into())
        .await
        .unwrap();
    let paused_handle = wait_for_worker(&opener, &paused_run.session_id).await;
    assert!(matches!(
        next_cmd(&paused_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    paused_handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-paused-fail"),
            reason: TurnEndReason::Failed {
                error: "blip".into(),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &paused_run.id, HubRunState::Failed).await;
    drop(paused_handle);
    runner
        .set_agent_state(&paused.id, HubAgentState::Paused)
        .unwrap();
    let paused_err = runner
        .continue_run(
            &paused_run.id,
            meerai_hub::ContinueRunRequest {
                prompt: "Retry".into(),
                inspected: false,
                inspection_note: None,
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(paused_err, meerai_hub::HubError::Conflict(_)),
        "expected Conflict for paused worker, got {paused_err:?}"
    );

    let mut_worker = runner
        .create_agent(super::common::worker_req(
            Path::new(&created.workspace),
            "mut-helper",
        ))
        .unwrap();
    let mut_run = runner
        .run_manual(&mut_worker.id, "Write file".into())
        .await
        .unwrap();
    let mut_handle = wait_for_worker(&opener, &mut_run.session_id).await;
    assert!(matches!(
        next_cmd(&mut_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    opener.push_event(
        &mut_run.session_id,
        1,
        SessionEvent::TurnStarted {
            turn_id: TurnId::from("t-mut"),
            trigger: TurnTrigger::UserPrompt,
        },
    );
    opener.push_event(
        &mut_run.session_id,
        2,
        SessionEvent::ToolCall {
            call_id: CallId::from("call-1"),
            name: "code-write_file".into(),
            args: "{}".into(),
        },
    );
    mut_handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-mut"),
            reason: TurnEndReason::Failed {
                error: "failed after write".into(),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &mut_run.id, HubRunState::Failed).await;
    drop(mut_handle);
    runner
        .terminate_worker(&mut_worker.id, "idle_ttl_expired")
        .await
        .unwrap();

    let active_workers_before = store
        .hub()
        .list_agents(Some(&created.workspace))
        .unwrap()
        .into_iter()
        .filter(|a| a.role == HubAgentRole::Worker)
        .count();
    let gate_err = runner
        .continue_run(
            &mut_run.id,
            meerai_hub::ContinueRunRequest {
                prompt: "Keep writing".into(),
                inspected: false,
                inspection_note: None,
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(gate_err, meerai_hub::HubError::BadRequest(_)),
        "expected BadRequest from inspection gate, got {gate_err:?}"
    );
    let active_workers_after = store
        .hub()
        .list_agents(Some(&created.workspace))
        .unwrap()
        .into_iter()
        .filter(|a| a.role == HubAgentRole::Worker)
        .count();
    assert_eq!(active_workers_after, active_workers_before);

    let trigger = runner
        .create_trigger(CreateTriggerRequest {
            agent_id: String::new(),
            workspace: Some(created.workspace.clone()),
            target_worker_type: Some("reviewer".into()),
            kind: HubTriggerKind::Schedule,
            spec: "* * * * *".into(),
            prompt: "Review PR queue".into(),
            enabled: true,
            auth_mode: None,
            timezone: Some("UTC".into()),
        })
        .unwrap()
        .trigger;
    trust_workspace_crons_in_store(Path::new(&created.workspace), &store).unwrap();
    let due_ms = trigger.next_fire_ms.unwrap();
    let dispatched = runner.scheduler().tick_at(due_ms).await.unwrap();
    assert_eq!(dispatched.len(), 1);
    let sched_run = &dispatched[0];
    let sched_worker = store.hub().get_agent(&sched_run.agent_id).unwrap().unwrap();
    let sched_handle = wait_for_worker(&opener, &sched_run.session_id).await;
    assert!(matches!(
        next_cmd(&sched_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    sched_handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-sched-fail"),
            reason: TurnEndReason::Failed {
                error: "timeout".into(),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &sched_run.id, HubRunState::Failed).await;
    drop(sched_handle);
    wait_for_agent_state(&engine, &sched_worker.id, HubAgentState::Terminated).await;

    let sched_cont = runner
        .continue_run(
            &sched_run.id,
            meerai_hub::ContinueRunRequest {
                prompt: "Retry the review".into(),
                inspected: false,
                inspection_note: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        sched_cont.parent_run_id.as_deref(),
        Some(sched_run.id.as_str())
    );
    assert_ne!(sched_cont.agent_id, sched_worker.id);
    assert_ne!(sched_cont.session_id, sched_run.session_id);
    assert!(sched_cont.prompt.contains("Review PR queue"));
    assert!(sched_cont.prompt.contains("Retry the review"));
    let sched_replacement = store
        .hub()
        .get_agent(&sched_cont.agent_id)
        .unwrap()
        .unwrap();
    assert_eq!(sched_replacement.state, HubAgentState::Active);
    assert_eq!(sched_replacement.lifecycle, HubAgentLifecycle::Ephemeral);
    assert_eq!(
        store
            .hub()
            .get_agent(&sched_worker.id)
            .unwrap()
            .unwrap()
            .state,
        HubAgentState::Terminated
    );
    let sched_cont_handle = wait_for_worker(&opener, &sched_cont.session_id).await;
    assert!(matches!(
        next_cmd(&sched_cont_handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    sched_cont_handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-sched-cont-done"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &sched_cont.id, HubRunState::Done).await;
    drop(sched_cont_handle);

    engine.shutdown();
}

#[tokio::test]
async fn scheduler_wakes_terminated_legacy_named_worker() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("legacy-cron");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), Arc::clone(&opener));
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "legacy-cron".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let mut legacy_req =
        super::common::worker_req(Path::new(&created.workspace), "PackVision-support");
    legacy_req.instructions = Some("Legacy triage instructions".into());
    let legacy = runner.create_agent(legacy_req).unwrap();
    runner.terminate_worker(&legacy.id, "done").await.unwrap();

    let cfg = meerai_hub::WorkspaceConfigFile {
        crons: vec![meerai_hub::WorkspaceCronConfig {
            id: "support-triage".into(),
            agent: "PackVision-support".into(),
            worker_type: None,
            spec: "* * * * *".into(),
            timezone: Some("UTC".into()),
            prompt: "Run scheduled PackVision triage".into(),
            enabled: true,
        }],
        ..meerai_hub::WorkspaceConfigFile::default()
    };
    meerai_hub::save_workspace_config(Path::new(&created.workspace), &cfg).unwrap();
    trust_workspace_crons_in_store(Path::new(&created.workspace), &store).unwrap();

    let base_ms = now_millis();
    let init_dispatched = runner.scheduler().tick_at(base_ms).await.unwrap();
    assert!(init_dispatched.is_empty());
    let due_ms = meerai_hub::ScheduleSpec::parse("* * * * *")
        .unwrap()
        .next_after_in_tz(base_ms, Some("UTC"))
        .unwrap();
    let dispatched = runner.scheduler().tick_at(due_ms).await.unwrap();
    assert_eq!(dispatched.len(), 1);
    let run = &dispatched[0];
    assert_ne!(run.agent_id, legacy.id);
    let spawned = store.hub().get_agent(&run.agent_id).unwrap().unwrap();
    assert_eq!(spawned.name, "PackVision-support");
    assert_eq!(spawned.lifecycle, HubAgentLifecycle::Scheduled);
    assert_eq!(spawned.idle_ttl_secs, Some(0));
    assert_eq!(
        spawned.instructions.as_deref(),
        Some("Legacy triage instructions")
    );

    let handle = wait_for_worker(&opener, &run.session_id).await;
    assert!(matches!(
        next_cmd(&handle).await,
        AgentCommand::SubmitPrompt(_)
    ));
    handle
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-sched-legacy-done"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    drop(handle);

    wait_for_agent_state(&engine, &spawned.id, HubAgentState::Terminated).await;
    engine.shutdown();
}
