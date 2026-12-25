use std::fs;
use std::path::Path;
use std::sync::Arc;

use meerai_core::{EffectClass, Toolset};
use meerai_hub::{
    CheckpointDiff, CheckpointRestoreReport, CheckpointSummary, CreateAgentRequest,
    HubCreateWorkspaceRequest, HubEngine, HubManagerToolset, HubRuntimeConfig,
};
use meerai_store::{
    HubAgentRole, HubNotifyMode, HubRunOrigin, HubRunState, HubToolProfile, HubWorkspaceIsolation,
    NewHubRun, Store,
};
use tempfile::TempDir;

use super::common::{FakeOpener, start_engine, tool_json as parse_tool_json};

fn new_engine(dir: &Path, store: Store) -> HubEngine {
    let opener = Arc::new(FakeOpener::new(store.clone()));
    start_engine(
        dir,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        store,
        opener,
    )
}

#[tokio::test]
async fn orchestrator_checkpoint_tools_enforce_role_and_running_worker_guard() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("acme");
    fs::create_dir_all(&ws).unwrap();
    fs::write(ws.join("draft.txt"), "baseline\n").unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let engine = new_engine(dir.path(), store.clone());
    let runner = engine.runner();

    let created = runner
        .create_workspace(HubCreateWorkspaceRequest {
            name: "acme".into(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            dirs: Vec::new(),
            orchestrator_instructions: Some("Manage workspace cleanly.".into()),
            git_user_name: None,
            git_user_email: None,
        })
        .unwrap();

    let agents = store.hub().list_agents(Some(&created.workspace)).unwrap();
    let orch = agents
        .iter()
        .find(|a| a.role == HubAgentRole::Orchestrator)
        .unwrap()
        .clone();
    let worker = runner
        .create_agent(CreateAgentRequest {
            name: "checkpoint-worker".into(),
            workspace: created.workspace.clone(),
            role: HubAgentRole::Worker,
            provider: Some("openai".into()),
            model: Some("gpt-5".into()),
            agent_definition: None,
            instructions: None,
            approval_mode: "ask".into(),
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

    let orch_tools = HubManagerToolset::new(Arc::clone(runner), orch.id.clone());
    assert!(orch_tools.contain("hub-checkpoint_create"));
    assert!(orch_tools.contain("hub-checkpoint_list"));
    assert!(orch_tools.contain("hub-checkpoint_diff"));
    assert!(orch_tools.contain("hub-checkpoint_restore"));
    assert_eq!(
        orch_tools.effect_of("hub-checkpoint_list"),
        EffectClass::Read
    );
    assert_eq!(
        orch_tools.effect_of("hub-checkpoint_diff"),
        EffectClass::Read
    );
    assert_eq!(
        orch_tools.effect_of("hub-checkpoint_create"),
        EffectClass::Write
    );
    assert_eq!(
        orch_tools.effect_of("hub-checkpoint_restore"),
        EffectClass::Write
    );

    let worker_tools = HubManagerToolset::new(Arc::clone(runner), worker.id.clone());
    let denied = worker_tools
        .invoke(
            "hub-checkpoint_create",
            &serde_json::json!({ "label": "unauthorized" }).to_string(),
        )
        .await
        .unwrap_err();
    assert!(denied.to_string().contains("403 forbidden"));

    let cp: CheckpointSummary = parse_tool_json(
        orch_tools
            .invoke(
                "hub-checkpoint_create",
                &serde_json::json!({
                    "label": "before copy edits",
                    "reason": "safe restore point"
                })
                .to_string(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(cp.label, "before copy edits");
    assert_eq!(cp.created_by, orch.name);

    let list: Vec<CheckpointSummary> =
        parse_tool_json(orch_tools.invoke("hub-checkpoint_list", "").await.unwrap());
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, cp.id);

    fs::write(ws.join("draft.txt"), "broken rewrite\n").unwrap();

    let diff: CheckpointDiff = parse_tool_json(
        orch_tools
            .invoke(
                "hub-checkpoint_diff",
                &serde_json::json!({
                    "from": cp.id,
                    "include_patch": true
                })
                .to_string(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(diff.files_changed, 1);
    assert!(
        diff.patch
            .as_deref()
            .unwrap_or("")
            .contains("+broken rewrite")
    );

    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
             VALUES ('ses-active-worker', ?1, ?1, 1, 1)",
                rusqlite::params![created.workspace],
            )?;
            Ok(())
        })
        .unwrap();
    store
        .hub()
        .create_run(&NewHubRun {
            agent_id: worker.id.clone(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            chain_depth: 0,
            session_id: "ses-active-worker".to_string(),
            prompt: "writing files".to_string(),
            origin: HubRunOrigin::Manual,
            state: HubRunState::Running,
        })
        .unwrap();

    let blocked = orch_tools
        .invoke(
            "hub-checkpoint_restore",
            &serde_json::json!({ "checkpoint_id": cp.id }).to_string(),
        )
        .await
        .unwrap_err();
    assert!(
        blocked.to_string().contains("still running")
            || blocked.to_string().contains("are running")
    );

    let runs = store
        .hub()
        .list_runs(Some(&created.workspace), None, 10)
        .unwrap();
    let run_id = runs[0].id.clone();
    store
        .immediate(|tx| {
            tx.execute(
                "UPDATE hub_runs SET state = 'queued' WHERE id = ?1",
                rusqlite::params![run_id],
            )?;
            Ok(())
        })
        .unwrap();
    let blocked_queued = orch_tools
        .invoke(
            "hub-checkpoint_restore",
            &serde_json::json!({ "checkpoint_id": cp.id }).to_string(),
        )
        .await
        .unwrap_err();
    assert!(blocked_queued.to_string().contains("queued"));

    store
        .immediate(|tx| {
            tx.execute(
                "UPDATE hub_runs SET state = 'parked' WHERE id = ?1",
                rusqlite::params![run_id],
            )?;
            Ok(())
        })
        .unwrap();
    let blocked_parked = orch_tools
        .invoke(
            "hub-checkpoint_restore",
            &serde_json::json!({ "checkpoint_id": cp.id }).to_string(),
        )
        .await
        .unwrap_err();
    assert!(blocked_parked.to_string().contains("parked"));

    let restored: CheckpointRestoreReport = parse_tool_json(
        orch_tools
            .invoke(
                "hub-checkpoint_restore",
                &serde_json::json!({
                    "checkpoint_id": cp.id,
                    "force": true,
                    "reason": "operator confirmed override"
                })
                .to_string(),
            )
            .await
            .unwrap(),
    );
    assert_eq!(restored.restored_to.id, cp.id);
    assert_eq!(
        fs::read_to_string(ws.join("draft.txt")).unwrap(),
        "baseline\n"
    );

    engine.shutdown();
}
