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

    let changes = runner
        .list_workspace_git_changes(&created.workspace)
        .unwrap();
    assert!(changes.entries.iter().any(|e| e.path == "dirty.txt"));
    assert!(!changes.entries.iter().any(|e| e.path == "keep.txt"));

    engine.shutdown();
}
