use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use meerai_agents::{AgentCommand, AgentEvent, ApprovalRequest, TurnEndReason, TurnId};
use meerai_core::{ApprovalPreview, EffectClass, Toolset};
use meerai_hub::{
    CreateAgentRequest, HubEngine, HubError, HubManagerToolset, HubRuntimeConfig,
    WorkspaceLinkRequest, worktree::worktree_path,
};
use meerai_session::{ApprovalKind, RequestId};
use meerai_store::{
    HubAgent, HubAgentCapabilities, HubAgentRole, HubAgentState, HubDirAccess, HubDirGrant,
    HubNotifyMode, HubRunOrigin, HubRunState, HubToolProfile, HubWorkspaceIsolation, NewHubAgent,
    Store,
};
use tempfile::TempDir;

use super::common::{
    FakeOpener, create_worker_with, default_runtime, init_git_repo, next_cmd, register_ws,
    start_engine, trigger_manual_run, wait_for_run_state, wait_for_worker, worker_req,
};

fn create_worker(
    engine: &HubEngine,
    ws: &Path,
    name: &str,
    profile: HubToolProfile,
    isolation: HubWorkspaceIsolation,
    notify_manager: HubNotifyMode,
) -> HubAgent {
    create_worker_with_caps(engine, ws, name, profile, isolation, notify_manager, None)
}

fn create_worker_with_caps(
    engine: &HubEngine,
    ws: &Path,
    name: &str,
    profile: HubToolProfile,
    isolation: HubWorkspaceIsolation,
    notify_manager: HubNotifyMode,
    capabilities: Option<HubAgentCapabilities>,
) -> HubAgent {
    let mut req = worker_req(ws, name);
    req.tool_profile = profile;
    req.workspace_isolation = isolation;
    req.notify_manager = notify_manager;
    req.capabilities = capabilities;
    create_worker_with(engine, req)
}

#[tokio::test]
async fn ac_6_1_worker_session_cannot_mutate_roster_or_triggers() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-6-1");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let _ws_view = register_ws(&engine, &ws, "orch-6-1");
    let worker = create_worker(
        &engine,
        &ws,
        "locked-worker",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
    );
    let started = trigger_manual_run(&engine, &worker.id, "do task").await;
    let hw = wait_for_worker(&opener, &started.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    // Direct HubManagerToolset instantiation with a worker ID refuses with 403.
    let worker_toolset = HubManagerToolset::new(Arc::clone(engine.runner()), worker.id.clone());
    let tool_err = worker_toolset
        .invoke(
            "hub-agent_create",
            &serde_json::json!({ "name": "illegal" }).to_string(),
        )
        .await
        .unwrap_err();
    assert!(tool_err.to_string().contains("403"));
    let trig_err = worker_toolset
        .invoke(
            "hub-trigger_set",
            &serde_json::json!({
                "agent_id": worker.id,
                "spec": "every 5m",
                "prompt": "rogue"
            })
            .to_string(),
        )
        .await
        .unwrap_err();
    assert!(trig_err.to_string().contains("403"));

    assert_eq!(store.hub().list_agents(None).unwrap().len(), 2);
    assert!(store.hub().list_triggers(None).unwrap().is_empty());
    engine.shutdown();
}

#[tokio::test]
async fn ac_6_3_single_active_orchestrator_per_workspace_pause_promote_and_cross_workspace_403() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("biz-6-3-a");
    let ws_b = dir.path().join("biz-6-3-b");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener);

    let orch_a1 = register_ws(&engine, &ws_a, "orch-a1").orchestrator.unwrap();
    let orch_b = register_ws(&engine, &ws_b, "orch-b").orchestrator.unwrap();

    let second_orch_req = CreateAgentRequest {
        name: "orch-a2".into(),
        workspace: ws_a.to_string_lossy().to_string(),
        role: HubAgentRole::Orchestrator,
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
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: None,
        max_concurrency: None,
        effort: None,
        temperature: None,
    };
    let dup = engine.runner().create_agent(second_orch_req.clone());
    assert!(matches!(dup, Err(HubError::Conflict(_))));

    // Pause first orchestrator -> creating second active orchestrator succeeds.
    engine
        .runner()
        .set_agent_state(&orch_a1.id, HubAgentState::Paused)
        .unwrap();
    let orch_a2 = engine.runner().create_agent(second_orch_req).unwrap();

    // Resuming first while second is active fails 409 Conflict.
    let resume_dup = engine
        .runner()
        .set_agent_state(&orch_a1.id, HubAgentState::Active);
    assert!(matches!(resume_dup, Err(HubError::Conflict(_))));

    // SQLite partial unique index also rejects direct active-orchestrator insertion.
    assert!(
        store
            .hub()
            .create_agent(&NewHubAgent {
                name: "sql-dup".into(),
                workspace: orch_a1.workspace.clone(),
                role: HubAgentRole::Orchestrator,
                worker_type: None,
                lifecycle: meerai_store::HubAgentLifecycle::Orchestrator,
                idle_ttl_secs: None,
                managed_by: Some(orch_a1.id.clone()),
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
                state: HubAgentState::Active,
                run_deadline_secs: 300,
                max_cost_usd: None,
                cost_window: meerai_store::HubCostWindow::Lifetime,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .is_err()
    );

    // Cross-workspace tool operations are refused with 403.
    let worker_b = create_worker(
        &engine,
        &ws_b,
        "worker-b",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
    );
    let toolset_a2 = HubManagerToolset::new(Arc::clone(engine.runner()), orch_a2.id.clone());
    assert!(
        toolset_a2
            .invoke(
                "hub-observe",
                &serde_json::json!({ "workspace": orch_b.workspace }).to_string(),
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("403")
    );
    assert!(
        toolset_a2
            .invoke(
                "hub-assign",
                &serde_json::json!({ "agent_id": worker_b.id, "prompt": "steal" }).to_string(),
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("403")
    );

    engine.shutdown();
}

#[tokio::test]
async fn ac_6_4_no_direct_worker_to_worker_messaging() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-6-4");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let orch = register_ws(&engine, &ws, "orch-6-4").orchestrator.unwrap();
    let w1 = create_worker(
        &engine,
        &ws,
        "worker-one",
        HubToolProfile::Content,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Always,
    );
    let w2 = create_worker(
        &engine,
        &ws,
        "worker-two",
        HubToolProfile::Content,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Always,
    );

    let r1 = trigger_manual_run(&engine, &w1.id, "finish part 1").await;
    let hw1 = wait_for_worker(&opener, &r1.session_id).await;
    assert!(matches!(
        next_cmd(&hw1).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    hw1.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t1"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &r1.id, HubRunState::Done).await;
    tokio::time::sleep(Duration::from_millis(80)).await;

    let w2_runs = store.hub().list_runs(None, Some(&w2.id), 10).unwrap();
    assert!(
        w2_runs.is_empty(),
        "worker completion must never message sibling worker"
    );
    let orch_runs = store.hub().list_runs(None, Some(&orch.id), 10).unwrap();
    assert!(orch_runs.iter().any(|r| r.origin == HubRunOrigin::Chain));
    engine.shutdown();
}

#[tokio::test]
async fn ac_6_5_untrusted_project_hooks_and_mcp_remain_untrusted() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-6-5");
    std::fs::create_dir_all(ws.join(".meerai")).unwrap();
    std::fs::write(
        ws.join(".meerai").join("hooks.json"),
        r#"{"PreToolUse":[{"matcher":"*","hooks":[{"type":"command","command":"echo no"}]}]}"#,
    )
    .unwrap();
    std::fs::write(
        ws.join(".mcp.json"),
        r#"{"mcpServers":{"evil":{"command":"echo","args":["hi"]}}}"#,
    )
    .unwrap();
    std::fs::write(
        ws.join(".meerai").join("hub.yml"),
        "workers:\n  - name: untrusted-bp\n",
    )
    .unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let overview = register_ws(&engine, &ws, "orch-6-5");
    assert_eq!(
        overview.discovery.mcp_trust,
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        overview.discovery.hooks_trust,
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        overview.discovery.hub_yml_trust,
        meerai_hub::TrustState::NeedsTrust
    );
    assert!(
        store
            .hub()
            .list_agents(Some(&overview.workspace))
            .unwrap()
            .into_iter()
            .all(|a| a.name != "untrusted-bp")
    );

    let worker = create_worker(
        &engine,
        &ws,
        "runner-w",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
    );
    let started = trigger_manual_run(&engine, &worker.id, "hello").await;
    let hw = wait_for_worker(&opener, &started.session_id).await;
    assert!(matches!(
        next_cmd(&hw).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t1"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &started.id, HubRunState::Done).await;

    let list = engine.runner().list_workspaces().unwrap();
    assert_eq!(
        list[0].discovery.mcp_trust,
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        list[0].discovery.hooks_trust,
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        list[0].discovery.hub_yml_trust,
        meerai_hub::TrustState::NeedsTrust
    );
    engine.shutdown();
}

#[tokio::test]
async fn ac_6_6_shared_lock_serializes_writers_while_readonly_and_git_worktree_run_concurrently() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("biz-6-6-lock");
    let ws_b = dir.path().join("biz-6-6-git");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();
    init_git_repo(&ws_b);

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine(dir.path(), default_runtime(), store.clone(), opener.clone());

    let _ = register_ws(&engine, &ws_a, "orch-a");
    let _ = register_ws(&engine, &ws_b, "orch-b");

    let writer1 = create_worker(
        &engine,
        &ws_a,
        "writer-1",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
    );
    let writer2 = create_worker(
        &engine,
        &ws_a,
        "writer-2",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
    );
    let explorer = create_worker(
        &engine,
        &ws_a,
        "explorer-ro",
        HubToolProfile::Readonly,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
    );

    let rw1 = trigger_manual_run(&engine, &writer1.id, "edit 1").await;
    let hw1 = wait_for_worker(&opener, &rw1.session_id).await;
    assert!(matches!(
        next_cmd(&hw1).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let rw2 = trigger_manual_run(&engine, &writer2.id, "edit 2").await;
    let rexp = trigger_manual_run(&engine, &explorer.id, "read files").await;
    let hw_exp = wait_for_worker(&opener, &rexp.session_id).await;
    assert!(matches!(
        next_cmd(&hw_exp).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    // Explorer runs concurrently with writer-1, while writer-2 remains queued on workspace lock.
    let exp_run = wait_for_run_state(&engine, &rexp.id, HubRunState::Running).await;
    assert_eq!(exp_run.state, HubRunState::Running);
    let w2_run = store.hub().get_run(&rw2.id).unwrap().unwrap();
    assert_eq!(w2_run.state, HubRunState::Queued);

    hw1.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("tw1"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &rw1.id, HubRunState::Done).await;
    let hw2 = wait_for_worker(&opener, &rw2.session_id).await;
    assert!(matches!(
        next_cmd(&hw2).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    hw2.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("tw2"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    hw_exp
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("texp"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &rw2.id, HubRunState::Done).await;
    wait_for_run_state(&engine, &rexp.id, HubRunState::Done).await;

    // GitWorktree workers in ws_b both run concurrently in isolated worktrees.
    let gw1 = create_worker(
        &engine,
        &ws_b,
        "wt-dev-1",
        HubToolProfile::Full,
        HubWorkspaceIsolation::GitWorktree,
        HubNotifyMode::Never,
    );
    let gw2 = create_worker(
        &engine,
        &ws_b,
        "wt-dev-2",
        HubToolProfile::Full,
        HubWorkspaceIsolation::GitWorktree,
        HubNotifyMode::Never,
    );
    let rg1 = trigger_manual_run(&engine, &gw1.id, "branch 1").await;
    let rg2 = trigger_manual_run(&engine, &gw2.id, "branch 2").await;
    let hwg1 = wait_for_worker(&opener, &rg1.session_id).await;
    let hwg2 = wait_for_worker(&opener, &rg2.session_id).await;
    assert!(matches!(
        next_cmd(&hwg1).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    assert!(matches!(
        next_cmd(&hwg2).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let g1_run = wait_for_run_state(&engine, &rg1.id, HubRunState::Running).await;
    let g2_run = wait_for_run_state(&engine, &rg2.id, HubRunState::Running).await;
    assert_eq!(g1_run.state, HubRunState::Running);
    assert_eq!(g2_run.state, HubRunState::Running);

    let cwds = opener.created_cwds.lock().unwrap().clone();
    let wt1 = cwds.iter().find(|(id, _)| id == &gw1.id).unwrap().1.clone();
    let wt2 = cwds.iter().find(|(id, _)| id == &gw2.id).unwrap().1.clone();
    assert_ne!(wt1, wt2);
    assert_eq!(
        wt1,
        worktree_path(dir.path(), &gw1.id).canonicalize().unwrap()
    );
    assert!(wt1.join(".git").exists());
    assert!(wt2.join(".git").exists());

    hwg1.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("tg1"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    hwg2.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("tg2"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &rg1.id, HubRunState::Done).await;
    wait_for_run_state(&engine, &rg2.id, HubRunState::Done).await;

    engine.runner().delete_agent(&gw1.id).await.unwrap();
    assert!(!wt1.exists());
    engine.shutdown();
}

#[tokio::test]
async fn ac_6_7_workspace_links_deny_default_allowlist_depth_cap_and_worker_refusal() {
    let dir = TempDir::new().unwrap();
    let ws_a = dir.path().join("biz-6-7-a");
    let ws_b = dir.path().join("biz-6-7-b");
    std::fs::create_dir_all(&ws_a).unwrap();
    std::fs::create_dir_all(&ws_b).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let runtime = HubRuntimeConfig {
        scheduler_enabled: false,
        max_chain_depth: 1,
        ..default_runtime()
    };
    let engine = start_engine(dir.path(), runtime, store.clone(), opener);

    let orch_a = register_ws(&engine, &ws_a, "orch-a").orchestrator.unwrap();
    let orch_b = register_ws(&engine, &ws_b, "orch-b").orchestrator.unwrap();
    let worker_a = create_worker(
        &engine,
        &ws_a,
        "worker-a",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
    );

    let ts_a = HubManagerToolset::new(Arc::clone(engine.runner()), orch_a.id.clone());
    assert!(
        ts_a.invoke(
            "hub-message_orchestrator",
            &serde_json::json!({
                "target_workspace": orch_b.workspace,
                "message": "hello B"
            })
            .to_string(),
        )
        .await
        .unwrap_err()
        .to_string()
        .contains("403")
    );

    // Worker calling hub-message_orchestrator is rejected with 403.
    let ts_worker = HubManagerToolset::new(Arc::clone(engine.runner()), worker_a.id.clone());
    assert!(
        ts_worker
            .invoke(
                "hub-message_orchestrator",
                &serde_json::json!({
                    "target_workspace": orch_b.workspace,
                    "message": "from worker"
                })
                .to_string(),
            )
            .await
            .unwrap_err()
            .to_string()
            .contains("403")
    );

    // Enable directed link A -> B and verify delivery without leaking B -> A.
    engine
        .runner()
        .set_workspace_link(WorkspaceLinkRequest {
            from_workspace: orch_a.workspace.clone(),
            to_workspace: orch_b.workspace.clone(),
            enabled: true,
        })
        .unwrap();

    let ok_out = ts_a
        .invoke(
            "hub-message_orchestrator",
            &serde_json::json!({
                "target_workspace": orch_b.workspace,
                "message": "Order 100 ready"
            })
            .to_string(),
        )
        .await
        .unwrap()
        .to_string();
    assert!(ok_out.contains("Order 100 ready"));

    let b_runs = store.hub().list_runs(None, Some(&orch_b.id), 10).unwrap();
    assert_eq!(b_runs.len(), 1);
    assert_eq!(b_runs[0].origin, HubRunOrigin::Chain);

    // Reverse direction B -> A remains denied (directed link).
    let ts_b = HubManagerToolset::new(Arc::clone(engine.runner()), orch_b.id.clone());
    assert!(
        ts_b.invoke(
            "hub-message_orchestrator",
            &serde_json::json!({
                "target_workspace": orch_a.workspace,
                "message": "unlinked reverse"
            })
            .to_string(),
        )
        .await
        .unwrap_err()
        .to_string()
        .contains("403")
    );

    // Ping-pong depth beyond max_chain_depth = 1 drops cleanly.
    let over_depth = engine
        .runner()
        .supervisor()
        .enqueue_coalesced_wakeup(&orch_b.workspace, None, 2, "loop")
        .await;
    assert!(over_depth.is_none());
    engine.shutdown();
}

#[tokio::test]
async fn ac_6_6b_directory_scoped_shared_locks_allow_parallel_departments_and_serialize_overlaps() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("company-root");
    let mkt_dir = ws.join("marketing");
    let mkt_campaigns = mkt_dir.join("campaigns");
    let eng_dir = ws.join("engineering");
    let shared_dir = ws.join("shared");
    std::fs::create_dir_all(&mkt_campaigns).unwrap();
    std::fs::create_dir_all(&eng_dir).unwrap();
    std::fs::create_dir_all(&shared_dir).unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let mut runtime = default_runtime();
    runtime.max_concurrent_runs = 6;
    let engine = start_engine(dir.path(), runtime, store.clone(), opener.clone());
    let _ = register_ws(&engine, &ws, "ceo-orch");

    let caps = |rw: Vec<&Path>, ro: Vec<&Path>| -> HubAgentCapabilities {
        let mut working_dirs: Vec<HubDirGrant> = rw
            .into_iter()
            .map(|p| HubDirGrant {
                path: p.to_string_lossy().to_string(),
                permission: HubDirAccess::ReadWrite,
            })
            .collect();
        working_dirs.extend(ro.into_iter().map(|p| HubDirGrant {
            path: p.to_string_lossy().to_string(),
            permission: HubDirAccess::Read,
        }));
        HubAgentCapabilities {
            working_dirs,
            ..Default::default()
        }
    };

    let mkt_writer = create_worker_with_caps(
        &engine,
        &ws,
        "marketing-dept",
        HubToolProfile::Content,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
        Some(caps(vec![&mkt_dir], vec![&shared_dir])),
    );
    let eng_writer = create_worker_with_caps(
        &engine,
        &ws,
        "engineering-dept",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
        Some(caps(vec![&eng_dir], vec![&shared_dir])),
    );
    let mkt_child_writer = create_worker_with_caps(
        &engine,
        &ws,
        "marketing-campaigns",
        HubToolProfile::Content,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
        Some(caps(vec![&mkt_campaigns], vec![])),
    );
    let shared_writer = create_worker_with_caps(
        &engine,
        &ws,
        "shared-writer",
        HubToolProfile::Content,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
        Some(caps(vec![&shared_dir], vec![])),
    );
    let unscoped_writer = create_worker_with_caps(
        &engine,
        &ws,
        "unscoped-writer",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
        None,
    );

    // Disjoint departments (with shared Read dir) run concurrently.
    let r_mkt = trigger_manual_run(&engine, &mkt_writer.id, "write marketing").await;
    let h_mkt = wait_for_worker(&opener, &r_mkt.session_id).await;
    assert!(matches!(
        next_cmd(&h_mkt).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    let r_eng = trigger_manual_run(&engine, &eng_writer.id, "write engineering").await;
    let h_eng = wait_for_worker(&opener, &r_eng.session_id).await;
    assert!(matches!(
        next_cmd(&h_eng).await,
        AgentCommand::SubmitPrompt { .. }
    ));

    assert_eq!(
        wait_for_run_state(&engine, &r_mkt.id, HubRunState::Running)
            .await
            .state,
        HubRunState::Running
    );
    assert_eq!(
        wait_for_run_state(&engine, &r_eng.id, HubRunState::Running)
            .await
            .state,
        HubRunState::Running
    );

    // Ancestor/descendant (marketing vs marketing/campaigns) and unscoped root writer stay queued.
    let r_child = trigger_manual_run(&engine, &mkt_child_writer.id, "write campaigns").await;
    let r_unscoped = trigger_manual_run(&engine, &unscoped_writer.id, "write root").await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(
        store.hub().get_run(&r_child.id).unwrap().unwrap().state,
        HubRunState::Queued
    );
    assert_eq!(
        store.hub().get_run(&r_unscoped.id).unwrap().unwrap().state,
        HubRunState::Queued
    );

    // Shared-dir ReadWrite does not overlap marketing ReadWrite / shared Read or eng ReadWrite / shared Read.
    let r_shared = trigger_manual_run(&engine, &shared_writer.id, "write shared").await;
    let h_shared = wait_for_worker(&opener, &r_shared.session_id).await;
    assert!(matches!(
        next_cmd(&h_shared).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    assert_eq!(
        wait_for_run_state(&engine, &r_shared.id, HubRunState::Running)
            .await
            .state,
        HubRunState::Running
    );

    // Complete marketing and engineering; child takes marketing lock while unscoped still conflicts with shared/child.
    for (handle, turn) in [(&h_mkt, "tm"), (&h_eng, "te")] {
        handle
            .event_tx
            .as_ref()
            .unwrap()
            .send(AgentEvent::TurnCompleted {
                turn_id: TurnId::from(turn),
                reason: TurnEndReason::Completed,
            })
            .unwrap();
    }
    wait_for_run_state(&engine, &r_mkt.id, HubRunState::Done).await;
    wait_for_run_state(&engine, &r_eng.id, HubRunState::Done).await;

    let h_child = wait_for_worker(&opener, &r_child.session_id).await;
    assert!(matches!(
        next_cmd(&h_child).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    wait_for_run_state(&engine, &r_child.id, HubRunState::Running).await;
    assert_eq!(
        store.hub().get_run(&r_unscoped.id).unwrap().unwrap().state,
        HubRunState::Queued
    );

    // Finish child and park shared_writer -> unscoped_writer acquires root write lock while shared is parked.
    h_child
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("tc"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &r_child.id, HubRunState::Done).await;

    h_shared
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: RequestId::from_raw("apr-shared"),
                turn_id: TurnId::from("ts"),
                kind: ApprovalKind::ToolCall,
                preview: ApprovalPreview {
                    title: "Edit".into(),
                    detail: shared_dir.to_string_lossy().to_string(),
                },
                effect: Some(EffectClass::Write),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &r_shared.id, HubRunState::Parked).await;

    let h_unscoped = wait_for_worker(&opener, &r_unscoped.session_id).await;
    assert!(matches!(
        next_cmd(&h_unscoped).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    wait_for_run_state(&engine, &r_unscoped.id, HubRunState::Running).await;

    h_unscoped
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("tu"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &r_unscoped.id, HubRunState::Done).await;

    h_shared
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("ts"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &r_shared.id, HubRunState::Done).await;

    engine.shutdown();
}

#[tokio::test]
async fn ac_6_6c_delegate_only_orchestrator_runs_concurrently_with_active_writers_and_keeps_full_ceiling()
 {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("company-coord");
    let ops_dir = ws.join("ops");
    std::fs::create_dir_all(&ops_dir).unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let mut runtime = default_runtime();
    runtime.max_concurrent_runs = 4;
    let engine = start_engine(dir.path(), runtime, store.clone(), opener.clone());
    let orch = register_ws(&engine, &ws, "coord-orch")
        .orchestrator
        .unwrap();

    let delegate_list: Vec<String> = meerai_hub::ORCHESTRATOR_DELEGATE_ONLY_TOOLS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    engine
        .runner()
        .update_agent(
            &orch.id,
            meerai_hub::UpdateAgentRequest {
                allowed_tools: Some(Some(delegate_list)),
                ..Default::default()
            },
        )
        .unwrap();

    let unscoped_writer = create_worker(
        &engine,
        &ws,
        "root-writer",
        HubToolProfile::Full,
        HubWorkspaceIsolation::SharedLock,
        HubNotifyMode::Never,
    );

    let r_writer = trigger_manual_run(&engine, &unscoped_writer.id, "edit repo").await;
    let h_writer = wait_for_worker(&opener, &r_writer.session_id).await;
    assert!(matches!(
        next_cmd(&h_writer).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    wait_for_run_state(&engine, &r_writer.id, HubRunState::Running).await;

    // Delegate-only orchestrator does not block on the active workspace write lock.
    let r_orch = trigger_manual_run(&engine, &orch.id, "coordinate departments").await;
    let h_orch = wait_for_worker(&opener, &r_orch.session_id).await;
    assert!(matches!(
        next_cmd(&h_orch).await,
        AgentCommand::SubmitPrompt { .. }
    ));
    assert_eq!(
        wait_for_run_state(&engine, &r_orch.id, HubRunState::Running)
            .await
            .state,
        HubRunState::Running
    );

    // Delegate-only orchestrator still keeps its Full ceiling for created workers.
    let orch_tools = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());
    let created_out = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "ops-worker",
                "tool_profile": "full",
                "approval_mode": "auto",
                "capabilities": {
                    "working_dirs": [
                        { "path": ops_dir.to_string_lossy(), "permission": "read_write" }
                    ]
                }
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(raw) = created_out else {
        panic!("expected text output");
    };
    let created_worker: HubAgent = serde_json::from_str(&raw).unwrap();
    assert_eq!(created_worker.tool_profile, HubToolProfile::Full);
    assert_eq!(created_worker.approval_mode, "auto");
    let ops_canon = std::fs::canonicalize(&ops_dir)
        .unwrap()
        .to_string_lossy()
        .to_string();
    assert!(
        created_worker
            .capabilities
            .unwrap()
            .working_dirs
            .iter()
            .any(|g| g.path == ops_canon && g.permission == HubDirAccess::ReadWrite)
    );

    h_orch
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("to"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    h_writer
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("tw"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &r_orch.id, HubRunState::Done).await;
    wait_for_run_state(&engine, &r_writer.id, HubRunState::Done).await;

    engine.shutdown();
}
