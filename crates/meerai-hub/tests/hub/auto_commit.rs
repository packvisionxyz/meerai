use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use meerai_agents::{AgentEvent, TurnEndReason, TurnId};
use meerai_hub::{
    CreateAgentRequest, HubCreateWorkspaceRequest, HubEngine, HubRuntimeConfig,
    UpdateWorkspaceAutoCommitRequest,
};
use meerai_store::{
    HubAgentRole, HubNotifyMode, HubRunState, HubToolProfile, HubWorkspaceIsolation, Store,
};
use tempfile::TempDir;

use super::common::{
    FakeOpener, default_runtime, start_engine, trigger_manual_run, wait_for_run_state,
    wait_for_worker,
};

fn git_head_subject(root: &Path) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["log", "-1", "--format=%s"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn new_engine(dir: &Path, store: Store, opener: Arc<FakeOpener>) -> HubEngine {
    start_engine(
        dir,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..default_runtime()
        },
        store,
        opener,
    )
}

#[tokio::test]
async fn hub_manual_commit_and_auto_commit_toggle_persist() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("pack");
    fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), opener);
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "pack".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();
    assert!(created.auto_commit);

    let off = runner
        .update_workspace_auto_commit(UpdateWorkspaceAutoCommitRequest {
            workspace: created.workspace.clone(),
            enabled: false,
        })
        .await
        .unwrap();
    assert!(!off.auto_commit);

    let on = runner
        .update_workspace_auto_commit(UpdateWorkspaceAutoCommitRequest {
            workspace: created.workspace.clone(),
            enabled: true,
        })
        .await
        .unwrap();
    assert!(on.auto_commit);

    fs::write(ws.join("keep.txt"), "tracked\n").unwrap();
    fs::write(ws.join("dirty.txt"), "unstaged\n").unwrap();
    let report = runner
        .commit_workspace_git_changes(
            &created.workspace,
            "chore(hub): commit keep.txt",
            Some(&["keep.txt".to_string()]),
        )
        .unwrap()
        .expect("expected commit report");
    assert_eq!(report.files_committed, 1);
    assert_eq!(git_head_subject(&ws), "chore(hub): commit keep.txt");

    let changes = runner.list_workspace_git_changes(&created.workspace).unwrap();
    assert!(changes.entries.iter().any(|e| e.path == "dirty.txt"));
    assert!(!changes.entries.iter().any(|e| e.path == "keep.txt"));

    engine.shutdown();
}

#[tokio::test]
async fn hub_post_run_and_worktree_apply_auto_commit_only_changed_files() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("pack-post-run");
    fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = new_engine(dir.path(), store.clone(), opener.clone());
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "pack".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let worker = runner
        .create_agent(CreateAgentRequest {
            name: "support".into(),
            workspace: created.workspace.clone(),
            role: HubAgentRole::Worker,
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            agent_definition: None,
            instructions: None,
            approval_mode: "auto".into(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 1800,
            max_cost_usd: None,
            cost_window: None,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    fs::write(ws.join("scratch.txt"), "unrelated dirty edit\n").unwrap();

    let run = trigger_manual_run(&engine, &worker.id, "Write today's support report").await;
    let fake_worker = wait_for_worker(&opener, &run.session_id).await;
    wait_for_run_state(&engine, &run.id, HubRunState::Running).await;

    fs::create_dir_all(ws.join("reports/support")).unwrap();
    fs::write(ws.join("reports/support/2026-12-27.md"), "# Daily report\n").unwrap();

    fake_worker
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-report"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    let done = wait_for_run_state(&engine, &run.id, HubRunState::Done).await;
    assert_eq!(done.state, HubRunState::Done);

    let mut committed = false;
    for _ in 0..200 {
        let changes = runner.list_workspace_git_changes(&created.workspace).unwrap();
        if !changes
            .entries
            .iter()
            .any(|e| e.path == "reports/support/2026-12-27.md")
        {
            committed = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(committed, "expected post-run report to be auto-committed");

    let changes = runner.list_workspace_git_changes(&created.workspace).unwrap();
    assert!(changes.entries.iter().any(|e| e.path == "scratch.txt"));
    assert!(git_head_subject(&ws).starts_with("chore(support): manual run ("));

    let wt_worker = runner
        .create_agent(CreateAgentRequest {
            name: "wt-worker".into(),
            workspace: created.workspace.clone(),
            role: HubAgentRole::Worker,
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            agent_definition: None,
            instructions: None,
            approval_mode: "auto".into(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::GitWorktree,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 1800,
            max_cost_usd: None,
            cost_window: None,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();
    let wt_dir = meerai_hub::ensure_agent_worktree(dir.path(), Path::new(&created.workspace), &wt_worker.id).unwrap();
    fs::write(wt_dir.join("wt_note.md"), "from worktree\n").unwrap();
    let applied = runner.apply_agent_worktree(&wt_worker.id, true).unwrap();
    assert!(applied.changed_paths.contains(&"wt_note.md".to_string()));

    let after_wt = runner.list_workspace_git_changes(&created.workspace).unwrap();
    assert!(!after_wt.entries.iter().any(|e| e.path == "wt_note.md"));
    assert!(after_wt.entries.iter().any(|e| e.path == "scratch.txt"));
    assert_eq!(git_head_subject(&ws), "chore(wt-worker): apply worktree changes");

    engine.shutdown();
}
