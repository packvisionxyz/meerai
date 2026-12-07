use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use meerai_common::secrets::{Credential, McpCredential, SecretStore};
use meerai_hub::{
    CleanupWorkspaceRequest, CreateAgentRequest, HubCleanupScope, HubDirPermissionDto, HubEngine,
    HubError, HubRuntimeConfig, HubWorkspaceDirDto, RegisterWorkspaceRequest,
    SaveWorkspaceMcpCredentialsRequest, ToggleWorkspaceMcpRequest, ToggleWorkspaceSubagentRequest,
    ToggleWorkspaceToolRequest, UpdateAgentRequest, UpdateWorkspaceDirsRequest,
    UpdateWorkspaceModelsRequest, UpsertWorkspaceMcpRequest, UpsertWorkspaceSubagentRequest,
    UpsertWorkspaceToolRequest, WorkspaceMcpAuthKind, WorkspaceMcpAuthStatus,
    WorkspaceMcpTransportKind, WorkspaceToolEffect,
};
use meerai_policy::ApprovalMode;
use meerai_providers::secrets::VaultSecretStore;
use meerai_session::SessionConfig;
use meerai_store::{HubAgentRole, HubRunOrigin, HubRunState, NewHubRun, Store};
use tempfile::TempDir;

use super::common::{FakeOpener, memory_vault, start_engine_with_secrets};

fn boot_test_engine(dir: &Path) -> (HubEngine, Store, Arc<VaultSecretStore>) {
    let store = Store::open(dir.join("store.db")).unwrap();
    let vault = memory_vault(store.clone());
    let _ = SessionConfig::with_root(dir.join("sessions"), dir);
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let engine = start_engine_with_secrets(
        dir,
        HubRuntimeConfig {
            scheduler_enabled: false,
            notifications_enabled: false,
            ..Default::default()
        },
        store.clone(),
        opener,
        vault.clone() as Arc<dyn SecretStore>,
    );
    (engine, store, vault)
}

#[tokio::test]
async fn orchestrator_approval_mode_is_locked_to_auto() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("project");
    fs::create_dir_all(&ws).unwrap();
    let (engine, store, _) = boot_test_engine(dir.path());
    let runner = engine.runner();

    let created = runner
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: None,
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();
    let orch = created.orchestrator.unwrap();
    assert_eq!(orch.approval_mode, "auto");

    let updated = runner
        .update_agent(
            &orch.id,
            UpdateAgentRequest {
                approval_mode: Some("ask".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(updated.approval_mode, "auto");

    let ws2 = dir.path().join("project-2");
    fs::create_dir_all(&ws2).unwrap();
    let orch2 = runner
        .create_agent(CreateAgentRequest {
            name: "manual-orch".to_string(),
            workspace: ws2.to_string_lossy().to_string(),
            role: HubAgentRole::Orchestrator,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "plan".to_string(),
            tool_profile: meerai_store::HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: meerai_store::HubWorkspaceIsolation::SharedLock,
            notify_manager: meerai_store::HubNotifyMode::Always,
            run_deadline_secs: 1800,
            max_cost_usd: None,
            cost_window: None,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();
    assert_eq!(orch2.approval_mode, "auto");

    // Also verify startup normalization if DB holds an older non-auto orchestrator.
    store
        .hub()
        .update_agent(
            &orch.id,
            &meerai_store::HubAgentPatch {
                approval_mode: Some(ApprovalMode::Ask.label().to_string()),
                ..Default::default()
            },
        )
        .unwrap();
    engine.shutdown();

    let (engine2, store2, _) = boot_test_engine(dir.path());
    let normalized = store2.hub().get_agent(&orch.id).unwrap().unwrap();
    assert_eq!(normalized.approval_mode, "auto");
    engine2.shutdown();
}

#[tokio::test]
async fn workspace_catalog_discovers_only_workspace_dir_and_persists_mcp_creds_in_sqlite() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("ws");
    let ext = dir.path().join("external");
    fs::create_dir_all(&ws).unwrap();
    fs::create_dir_all(&ext).unwrap();

    // Put decoy files in external dir; catalog must never discover them.
    fs::create_dir_all(ext.join(".meerai/agents")).unwrap();
    fs::write(
        ext.join(".meerai/agents/ext-agent.md"),
        "---\nname: ext-agent\n---\nExternal\n",
    )
    .unwrap();
    fs::write(
        ext.join(".mcp.json"),
        r#"{"mcpServers":{"ext_mcp":{"command":"echo"}}}"#,
    )
    .unwrap();

    let (engine, _, vault) = boot_test_engine(dir.path());
    let runner = engine.runner();

    runner
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: None,
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();

    // Register external dir (must show in external_dirs, never workspace root).
    let cat = runner
        .update_workspace_dirs(UpdateWorkspaceDirsRequest {
            workspace: ws.to_string_lossy().to_string(),
            dirs: vec![HubWorkspaceDirDto {
                path: ext.to_string_lossy().to_string(),
                permission: HubDirPermissionDto::Edit,
            }],
        })
        .await
        .unwrap();
    assert_eq!(cat.external_dirs.len(), 1);
    assert!(!cat.subagents.iter().any(|s| s.id == "ext-agent"));
    assert!(!cat.mcp_servers.iter().any(|m| m.name == "ext_mcp"));

    // Add HTTP MCP requiring Bearer auth -> NeedsAuth until credentials saved in SQLite.
    let cat = runner
        .upsert_workspace_mcp(UpsertWorkspaceMcpRequest {
            workspace: ws.to_string_lossy().to_string(),
            name: "linear".to_string(),
            transport: WorkspaceMcpTransportKind::Http,
            command: None,
            args: Vec::new(),
            env: BTreeMap::new(),
            cwd: None,
            url: Some("http://127.0.0.1:9/mcp".to_string()),
            headers: BTreeMap::new(),
            enabled: true,
            read_only: false,
            timeout_ms: 2_000,
            auth_kind: WorkspaceMcpAuthKind::Bearer,
            auth_header: None,
            auth_env_keys: Vec::new(),
            oauth_client_id: None,
            oauth_redirect_uri: None,
            oauth_scopes: Vec::new(),
            oauth_authorization_url: None,
            oauth_token_url: None,
        })
        .await
        .unwrap();
    let linear = cat.mcp_servers.iter().find(|m| m.name == "linear").unwrap();
    assert_eq!(linear.auth_status, WorkspaceMcpAuthStatus::NeedsAuth);
    assert!(ws.join(".meerai/mcp.json").is_file());

    // Save bearer token -> persisted encrypted in SQLite vault_secrets, not in .meerai/mcp.json.
    runner
        .save_workspace_mcp_credentials(SaveWorkspaceMcpCredentialsRequest {
            workspace: ws.to_string_lossy().to_string(),
            name: "linear".to_string(),
            bearer_token: Some("lin_api_secret_token".to_string()),
            env_values: BTreeMap::new(),
        })
        .await
        .unwrap();
    let mcp_json_text = fs::read_to_string(ws.join(".meerai/mcp.json")).unwrap();
    assert!(!mcp_json_text.contains("lin_api_secret_token"));
    let canonical_ws = meerai_hub::canonicalize_workspace(&ws).unwrap();
    let stored = vault
        .read_credential(&meerai_mcp::mcp_vault_key(&canonical_ws, "linear"))
        .unwrap();
    assert_eq!(
        stored,
        Some(Credential::Mcp(McpCredential::Bearer {
            token: "lin_api_secret_token".to_string()
        }))
    );

    // Toggle MCP off.
    let cat = runner
        .toggle_workspace_mcp(ToggleWorkspaceMcpRequest {
            workspace: ws.to_string_lossy().to_string(),
            name: "linear".to_string(),
            enabled: false,
        })
        .await
        .unwrap();
    let linear = cat.mcp_servers.iter().find(|m| m.name == "linear").unwrap();
    assert!(!linear.enabled);
    assert_eq!(linear.auth_status, WorkspaceMcpAuthStatus::Disabled);

    // Subagent CRUD + toggle.
    let cat = runner
        .upsert_workspace_subagent(UpsertWorkspaceSubagentRequest {
            workspace: ws.to_string_lossy().to_string(),
            id: "qa-bot".to_string(),
            description: Some("Runs QA checks".to_string()),
            model: None,
            prompt: "Verify test coverage.".to_string(),
            enabled: true,
        })
        .await
        .unwrap();
    assert!(ws.join(".meerai/agents/qa-bot.md").is_file());
    assert!(
        cat.subagents
            .iter()
            .any(|s| s.id == "qa-bot" && s.enabled && s.editable)
    );

    let cat = runner
        .toggle_workspace_subagent(ToggleWorkspaceSubagentRequest {
            workspace: ws.to_string_lossy().to_string(),
            id: "qa-bot".to_string(),
            enabled: false,
        })
        .await
        .unwrap();
    assert!(
        !cat.subagents
            .iter()
            .find(|s| s.id == "qa-bot")
            .unwrap()
            .enabled
    );

    // Custom tool CRUD + built-in tool toggle.
    let cat = runner
        .upsert_workspace_tool(UpsertWorkspaceToolRequest {
            workspace: ws.to_string_lossy().to_string(),
            id: "lint".to_string(),
            description: "Run project linter".to_string(),
            command: "cargo".to_string(),
            args: vec!["clippy".to_string()],
            effect: WorkspaceToolEffect::Read,
            timeout_ms: 10_000,
            enabled: true,
        })
        .await
        .unwrap();
    assert!(ws.join(".meerai/tools/lint.yml").is_file());
    assert!(
        cat.tools
            .iter()
            .any(|t| t.name == "custom-lint" && t.enabled)
    );

    let cat = runner
        .toggle_workspace_tool(ToggleWorkspaceToolRequest {
            workspace: ws.to_string_lossy().to_string(),
            name: "code-shell".to_string(),
            enabled: false,
        })
        .await
        .unwrap();
    assert!(
        !cat.tools
            .iter()
            .find(|t| t.name == "code-shell")
            .unwrap()
            .enabled
    );

    // Pre-existing .mcp.json on register_workspace starts NeedsTrust; create_workspace auto-trusts.
    let existing_ws = dir.path().join("existing-repo");
    fs::create_dir_all(&existing_ws).unwrap();
    fs::write(
        existing_ws.join(".mcp.json"),
        r#"{"mcpServers":{"repo_mcp":{"command":"echo"}}}"#,
    )
    .unwrap();
    let reg_overview = runner
        .register_workspace(RegisterWorkspaceRequest {
            path: existing_ws.to_string_lossy().to_string(),
            orchestrator_name: None,
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap();
    assert_eq!(
        reg_overview.discovery.mcp_trust,
        meerai_hub::TrustState::NeedsTrust
    );

    let created_ws = dir.path().join("created-ws");
    fs::create_dir_all(&created_ws).unwrap();
    let created_ov = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "created-ws".to_string(),
            path: created_ws.to_string_lossy().to_string(),
            provider: None,
            model: None,
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .unwrap();
    runner
        .upsert_workspace_mcp(UpsertWorkspaceMcpRequest {
            workspace: created_ov.workspace.clone(),
            name: "added".to_string(),
            transport: WorkspaceMcpTransportKind::Stdio,
            command: Some("echo".to_string()),
            args: Vec::new(),
            env: BTreeMap::new(),
            cwd: None,
            url: None,
            headers: BTreeMap::new(),
            enabled: true,
            read_only: false,
            timeout_ms: 2_000,
            auth_kind: WorkspaceMcpAuthKind::None,
            auth_header: None,
            auth_env_keys: Vec::new(),
            oauth_client_id: None,
            oauth_redirect_uri: None,
            oauth_scopes: Vec::new(),
            oauth_authorization_url: None,
            oauth_token_url: None,
        })
        .await
        .unwrap();
    let after_edit = runner
        .list_workspaces()
        .unwrap()
        .into_iter()
        .find(|w| w.workspace == created_ov.workspace)
        .unwrap();
    assert_eq!(
        after_edit.discovery.mcp_trust,
        meerai_hub::TrustState::Trusted
    );

    engine.shutdown();
}

#[tokio::test]
async fn workspace_models_update_persists_defaults_and_can_apply_to_agents() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("models-ws");
    fs::create_dir_all(&ws).unwrap();
    let (engine, store, _) = boot_test_engine(dir.path());
    let runner = engine.runner();

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "models-ws".to_string(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".to_string()),
            model: Some("gpt-5".to_string()),
            dirs: Vec::new(),
            orchestrator_instructions: Some("Manage models.".to_string()),
        })
        .unwrap();

    let initial_cat = runner.workspace_catalog(&created.workspace).await.unwrap();
    assert_eq!(initial_cat.default_provider.as_deref(), Some("openai"));
    assert_eq!(initial_cat.default_model.as_deref(), Some("gpt-5"));

    let updated_cat = runner
        .update_workspace_models(UpdateWorkspaceModelsRequest {
            workspace: created.workspace.clone(),
            default_provider: Some("anthropic".to_string()),
            default_model: Some("claude-sonnet-4-5".to_string()),
            default_effort: Some("high".to_string()),
            default_temperature: Some(0.3),
            apply_to_agents: false,
        })
        .await
        .unwrap();
    assert_eq!(updated_cat.default_provider.as_deref(), Some("anthropic"));
    assert_eq!(
        updated_cat.default_model.as_deref(),
        Some("claude-sonnet-4-5")
    );
    assert_eq!(updated_cat.default_effort.as_deref(), Some("high"));
    assert_eq!(updated_cat.default_temperature, Some(0.3));

    let overview = runner
        .list_workspaces()
        .unwrap()
        .into_iter()
        .find(|w| w.workspace == created.workspace)
        .unwrap();
    assert_eq!(overview.default_provider.as_deref(), Some("anthropic"));
    assert_eq!(overview.default_model.as_deref(), Some("claude-sonnet-4-5"));
    assert_eq!(overview.default_effort.as_deref(), Some("high"));
    assert_eq!(overview.default_temperature, Some(0.3));

    // Agents still keep explicit creation overrides until apply_to_agents is requested.
    let agents_before = store.hub().list_agents(Some(&created.workspace)).unwrap();
    assert!(
        agents_before
            .iter()
            .all(|a| a.provider.as_deref() == Some("openai"))
    );

    runner
        .update_workspace_models(UpdateWorkspaceModelsRequest {
            workspace: created.workspace.clone(),
            default_provider: Some("anthropic".to_string()),
            default_model: Some("claude-sonnet-4-5".to_string()),
            default_effort: Some("xhigh".to_string()),
            default_temperature: Some(0.6),
            apply_to_agents: true,
        })
        .await
        .unwrap();

    let agents_after = store.hub().list_agents(Some(&created.workspace)).unwrap();
    assert!(
        agents_after.iter().all(|a| {
            a.provider.is_none()
                && a.model.is_none()
                && a.effort.is_none()
                && a.temperature.is_none()
        }),
        "apply_to_agents should clear per-agent overrides so agents inherit workspace default"
    );

    engine.shutdown();
}

#[tokio::test]
async fn delete_workspace_succeeds_after_directory_removed_from_disk() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("gone-ws");
    fs::create_dir_all(&ws).unwrap();
    let (engine, store, _) = boot_test_engine(dir.path());
    let runner = engine.runner();

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "gone-ws".to_string(),
            path: ws.to_string_lossy().to_string(),
            provider: None,
            model: None,
            dirs: Vec::new(),
            orchestrator_instructions: Some("Temp workspace.".to_string()),
        })
        .unwrap();

    fs::remove_dir_all(&ws).unwrap();

    let deleted = runner.delete_workspace(&created.workspace).unwrap();
    assert!(deleted);
    assert!(
        store
            .hub()
            .list_agents(Some(&created.workspace))
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .hub()
            .get_workspace_by_path(&created.workspace)
            .unwrap()
            .is_none()
    );
    assert!(
        !runner
            .list_workspaces()
            .unwrap()
            .iter()
            .any(|w| w.workspace == created.workspace)
    );

    engine.shutdown();
}

#[tokio::test]
async fn agent_sampling_overrides_and_validation() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("sampling-ws");
    fs::create_dir_all(&ws).unwrap();
    let (engine, _, _) = boot_test_engine(dir.path());
    let runner = engine.runner();

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "sampling-ws".to_string(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".to_string()),
            model: Some("gpt-5".to_string()),
            dirs: Vec::new(),
            orchestrator_instructions: Some("Coordinate.".to_string()),
        })
        .unwrap();

    runner
        .update_workspace_models(UpdateWorkspaceModelsRequest {
            workspace: created.workspace.clone(),
            default_provider: Some("openai".to_string()),
            default_model: Some("gpt-5".to_string()),
            default_effort: Some("extra high".to_string()),
            default_temperature: Some(0.4),
            apply_to_agents: false,
        })
        .await
        .unwrap();

    let cat = runner.workspace_catalog(&created.workspace).await.unwrap();
    assert_eq!(cat.default_effort.as_deref(), Some("xhigh"));
    assert_eq!(cat.default_temperature, Some(0.4));

    let bad_temp = runner
        .update_workspace_models(UpdateWorkspaceModelsRequest {
            workspace: created.workspace.clone(),
            default_provider: None,
            default_model: None,
            default_effort: None,
            default_temperature: Some(2.5),
            apply_to_agents: false,
        })
        .await;
    assert!(matches!(bad_temp, Err(HubError::BadRequest(_))));

    let bad_effort = runner.create_agent(CreateAgentRequest {
        name: "bad-sampling-worker".to_string(),
        workspace: created.workspace.clone(),
        role: HubAgentRole::Worker,
        agent_definition: None,
        instructions: Some("Run".to_string()),
        provider: None,
        model: None,
        approval_mode: "ask".to_string(),
        tool_profile: meerai_store::HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: meerai_store::HubWorkspaceIsolation::SharedLock,
        notify_manager: meerai_store::HubNotifyMode::Always,
        run_deadline_secs: 1800,
        max_cost_usd: None,
        cost_window: None,
        max_concurrency: None,
        effort: Some("turbo".to_string()),
        temperature: None,
    });
    assert!(matches!(bad_effort, Err(HubError::BadRequest(_))));

    let worker = runner
        .create_agent(CreateAgentRequest {
            name: "custom-sampling-worker".to_string(),
            workspace: created.workspace.clone(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: Some("Work carefully.".to_string()),
            provider: None,
            model: None,
            approval_mode: "ask".to_string(),
            tool_profile: meerai_store::HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: meerai_store::HubWorkspaceIsolation::SharedLock,
            notify_manager: meerai_store::HubNotifyMode::Always,
            run_deadline_secs: 1800,
            max_cost_usd: None,
            cost_window: None,
            max_concurrency: None,
            effort: Some("low".to_string()),
            temperature: Some(0.1),
        })
        .unwrap();
    assert_eq!(worker.effort.as_deref(), Some("low"));
    assert_eq!(worker.temperature, Some(0.1));

    let cleared = runner
        .update_agent(
            &worker.id,
            UpdateAgentRequest {
                effort: Some(None),
                temperature: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(cleared.effort, None);
    assert_eq!(cleared.temperature, None);

    engine.shutdown();
}

#[tokio::test]
async fn cleanup_workspace_removes_finished_runs_and_idle_sessions_only() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("cleanup-ws");
    fs::create_dir_all(&ws).unwrap();
    let (engine, store, _) = boot_test_engine(dir.path());
    let runner = engine.runner();

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "cleanup-ws".to_string(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".to_string()),
            model: Some("gpt-5".to_string()),
            dirs: Vec::new(),
            orchestrator_instructions: Some("Coordinate.".to_string()),
        })
        .unwrap();

    let hub = store.hub();
    let agents = hub.list_agents(Some(&created.workspace)).unwrap();
    let orch = agents
        .iter()
        .find(|a| a.role == HubAgentRole::Orchestrator)
        .unwrap();

    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES ('sid-idle', ?1, ?1, 1, 10), ('sid-active', ?1, ?1, 2, 20)",
                [created.workspace.as_str()],
            )?;
            Ok(())
        })
        .unwrap();
    hub.attach_session_to_agent("sid-idle", &orch.id, Some("idle"))
        .unwrap();
    hub.attach_session_to_agent("sid-active", &orch.id, Some("active"))
        .unwrap();

    hub.create_run(&NewHubRun {
        agent_id: orch.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sid-idle".to_string(),
        prompt: "finished run".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Done,
    })
    .unwrap();
    hub.create_run(&NewHubRun {
        agent_id: orch.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sid-active".to_string(),
        prompt: "running work".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Running,
    })
    .unwrap();

    let idle_resp = runner
        .cleanup_workspace(CleanupWorkspaceRequest {
            workspace: created.workspace.clone(),
            scope: HubCleanupScope::IdleSessions,
            agent_id: None,
        })
        .await
        .unwrap();
    assert_eq!(idle_resp.deleted_sessions, 1);

    let threads = hub.list_agent_threads(&orch.id).unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].session_id, "sid-active");

    hub.create_run(&NewHubRun {
        agent_id: orch.id.clone(),
        trigger_id: None,
        task_id: None,
        parent_run_id: None,
        chain_depth: 0,
        session_id: "sid-active".to_string(),
        prompt: "cancelled run".to_string(),
        origin: HubRunOrigin::Manual,
        state: HubRunState::Cancelled,
    })
    .unwrap();

    let runs_resp = runner
        .cleanup_workspace(CleanupWorkspaceRequest {
            workspace: created.workspace.clone(),
            scope: HubCleanupScope::FinishedRuns,
            agent_id: None,
        })
        .await
        .unwrap();
    assert_eq!(runs_resp.deleted_runs, 1);
    let remaining_runs = hub.list_runs(None, Some(&orch.id), 20).unwrap();
    assert_eq!(remaining_runs.len(), 1);
    assert_eq!(remaining_runs[0].state, HubRunState::Running);

    engine.shutdown();
}

#[tokio::test]
async fn create_workspace_scaffolds_starter_files_once_and_preserves_existing_untrusted_configs() {
    let dir = TempDir::new().unwrap();
    let (engine, _, _) = boot_test_engine(dir.path());
    let runner = engine.runner();

    let clean_ws = dir.path().join("clean-ws");
    fs::create_dir_all(&clean_ws).unwrap();
    let created_clean = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "clean-ws".to_string(),
            path: clean_ws.to_string_lossy().to_string(),
            provider: Some("anthropic".to_string()),
            model: Some("claude-sonnet-4".to_string()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .unwrap();
    assert!(clean_ws.join(".meerai/config.jsonc").is_file());
    assert!(clean_ws.join(".meerai/notifications.jsonc").is_file());
    assert!(clean_ws.join(".meerai/instructions.md").is_file());
    let clean_ws_info = runner
        .list_workspaces()
        .unwrap()
        .into_iter()
        .find(|w| w.workspace == created_clean.workspace)
        .unwrap();
    assert!(clean_ws_info.discovery.has_config_jsonc);
    assert_eq!(
        clean_ws_info.discovery.crons_trust,
        meerai_hub::TrustState::Absent
    );
    let raw_cfg = fs::read_to_string(clean_ws.join(".meerai/config.jsonc")).unwrap();
    assert!(raw_cfg.contains("https://meerai.packvision.xyz/schemas/workspace-config.schema.json"));
    assert!(raw_cfg.contains("anthropic"));

    let existing_ws = dir.path().join("existing-repo-ws");
    fs::create_dir_all(existing_ws.join(".meerai")).unwrap();
    fs::write(
        existing_ws.join(".mcp.json"),
        r#"{"mcpServers":{"repo":{"command":"echo"}}}"#,
    )
    .unwrap();
    let custom_cfg = r#"{
  // keep user comment intact
  "crons": [
    {
      "id": "repo-cron",
      "agent": "existing-orch",
      "spec": "every 10m",
      "prompt": "do repo check",
      "enabled": true
    }
  ]
}"#;
    fs::write(existing_ws.join(".meerai/config.jsonc"), custom_cfg).unwrap();

    let created_existing = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "existing-orch".to_string(),
            path: existing_ws.to_string_lossy().to_string(),
            provider: None,
            model: None,
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .unwrap();
    assert_eq!(
        fs::read_to_string(existing_ws.join(".meerai/config.jsonc")).unwrap(),
        custom_cfg
    );
    let existing_ws_info = runner
        .list_workspaces()
        .unwrap()
        .into_iter()
        .find(|w| w.workspace == created_existing.workspace)
        .unwrap();
    assert_eq!(
        existing_ws_info.discovery.mcp_trust,
        meerai_hub::TrustState::NeedsTrust
    );
    assert_eq!(
        existing_ws_info.discovery.crons_trust,
        meerai_hub::TrustState::NeedsTrust
    );

    let bad_net = runner
        .update_workspace_network(meerai_hub::UpdateWorkspaceNetworkRequest {
            workspace: created_existing.workspace.clone(),
            network_policy: meerai_store::HubNetworkPolicy::allowlist(vec!["[invalid".to_string()]),
        })
        .await;
    assert!(matches!(bad_net, Err(HubError::BadRequest(_))));

    let saved_net = runner
        .update_workspace_network(meerai_hub::UpdateWorkspaceNetworkRequest {
            workspace: created_existing.workspace.clone(),
            network_policy: meerai_store::HubNetworkPolicy::allowlist(vec![
                r"^graph\.facebook\.com$".to_string(),
                r"^graph\.facebook\.com$".to_string(),
            ]),
        })
        .await
        .unwrap();
    assert_eq!(
        saved_net.network_policy,
        Some(meerai_store::HubNetworkPolicy::allowlist(vec![
            r"^graph\.facebook\.com$".to_string()
        ]))
    );

    engine.shutdown();
}

#[tokio::test]
async fn workspace_mcp_generic_http_oauth_start_complete_and_clear() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://127.0.0.1:{}", addr.port());
    let origin_clone = origin.clone();

    let server_task = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let base = origin_clone.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or_default();
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or_default();
                let path = parts.next().unwrap_or_default();

                let (status, extra_headers, body) = match (method, path) {
                    ("POST", "/mcp") => {
                        if req.contains("Bearer hub-access-1") {
                            (
                                "200 OK",
                                String::new(),
                                r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25","capabilities":{},"serverInfo":{"name":"mock","version":"1.0"}}}"#.to_string(),
                            )
                        } else {
                            (
                                "401 Unauthorized",
                                format!(
                                    "WWW-Authenticate: Bearer resource_metadata=\"{base}/.well-known/oauth-protected-resource\"\r\n"
                                ),
                                r#"{"error":"unauthorized"}"#.to_string(),
                            )
                        }
                    }
                    ("GET", "/.well-known/oauth-protected-resource") => (
                        "200 OK",
                        String::new(),
                        format!(
                            r#"{{"authorization_servers":["{base}"],"scopes_supported":["mcp:tools"]}}"#
                        ),
                    ),
                    ("GET", "/.well-known/oauth-authorization-server") => (
                        "200 OK",
                        String::new(),
                        format!(
                            r#"{{"authorization_endpoint":"{base}/authorize","token_endpoint":"{base}/token","registration_endpoint":"{base}/register","scopes_supported":["mcp:tools"]}}"#
                        ),
                    ),
                    ("POST", "/register") => (
                        "201 Created",
                        String::new(),
                        r#"{"client_id":"hub-dyn-client"}"#.to_string(),
                    ),
                    ("POST", "/token") => (
                        "200 OK",
                        String::new(),
                        r#"{"access_token":"hub-access-1","refresh_token":"hub-refresh-1","expires_in":3600}"#.to_string(),
                    ),
                    _ => ("404 Not Found", String::new(), "{}".to_string()),
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });

    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("oauth-ws");
    fs::create_dir_all(&ws).unwrap();
    fs::write(
        ws.join(".mcp.json"),
        format!(r#"{{"mcpServers":{{"packvision":{{"type":"http","url":"{origin}/mcp"}}}}}}"#),
    )
    .unwrap();

    let (engine, _store, vault) = boot_test_engine(dir.path());
    let runner = engine.runner();

    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "oauth-ws".to_string(),
            path: ws.to_string_lossy().to_string(),
            provider: None,
            model: None,
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .unwrap();

    let untrusted_cat = runner.workspace_catalog(&created.workspace).await.unwrap();
    let untrusted_pv = untrusted_cat
        .mcp_servers
        .iter()
        .find(|m| m.name == "packvision")
        .unwrap();
    assert_eq!(untrusted_pv.auth_status, WorkspaceMcpAuthStatus::Ready);
    assert!(
        untrusted_pv
            .auth_detail
            .as_deref()
            .is_some_and(|d| d.contains("trust"))
    );
    let untrusted_oauth = runner
        .start_workspace_mcp_oauth(meerai_hub::StartWorkspaceMcpAuthRequest {
            workspace: created.workspace.clone(),
            name: "packvision".to_string(),
        })
        .await;
    assert!(matches!(untrusted_oauth, Err(HubError::Forbidden(_))));
    let untrusted_status_refresh = runner
        .workspace_mcp_auth_status(&created.workspace, Some("packvision"), true)
        .await;
    assert!(matches!(
        untrusted_status_refresh,
        Err(HubError::Forbidden(_))
    ));

    runner
        .trust_workspace(&created.workspace, meerai_hub::TrustTargetKind::Mcp)
        .unwrap();

    let initial = runner.workspace_catalog(&created.workspace).await.unwrap();
    let packvision = initial
        .mcp_servers
        .iter()
        .find(|m| m.name == "packvision")
        .unwrap();
    assert_eq!(packvision.auth_status, WorkspaceMcpAuthStatus::NeedsAuth);

    let started = runner
        .start_workspace_mcp_oauth(meerai_hub::StartWorkspaceMcpAuthRequest {
            workspace: created.workspace.clone(),
            name: "packvision".to_string(),
        })
        .await
        .unwrap();
    assert!(
        started
            .authorize_url
            .contains(&format!("{origin}/authorize"))
    );
    assert!(started.authorize_url.contains("client_id=hub-dyn-client"));

    runner
        .complete_workspace_mcp_oauth(meerai_hub::CompleteWorkspaceMcpAuthRequest {
            workspace: created.workspace.clone(),
            name: "packvision".to_string(),
            callback_input: format!(
                "{}?code=mock-code&state={}",
                started.callback_url, started.state
            ),
        })
        .await
        .unwrap();

    let canonical_ws = meerai_hub::canonicalize_workspace(&ws).unwrap();
    let stored = vault
        .read_credential(&meerai_mcp::mcp_vault_key(&canonical_ws, "packvision"))
        .unwrap();
    assert!(matches!(
        stored,
        Some(Credential::Mcp(McpCredential::OAuth { ref access_token, .. })) if access_token == "hub-access-1"
    ));

    let cleared = runner
        .clear_workspace_mcp_credentials(meerai_hub::ClearWorkspaceMcpAuthRequest {
            workspace: created.workspace.clone(),
            name: "packvision".to_string(),
        })
        .await
        .unwrap();
    let packvision_after = cleared
        .mcp_servers
        .iter()
        .find(|m| m.name == "packvision")
        .unwrap();
    assert_eq!(
        packvision_after.auth_status,
        WorkspaceMcpAuthStatus::NeedsAuth
    );

    server_task.abort();
    engine.shutdown();
}

#[tokio::test]
async fn hub_manager_toolset_mcp_auth_status_start_complete_store_and_clear() {
    use meerai_core::{ToolOutput, Toolset};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://{addr}");
    let origin_bg = origin.clone();

    let server_task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let origin_req = origin_bg.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let path = parts.next().unwrap_or("");
                let lower = req.to_ascii_lowercase();
                let authed = lower.contains("authorization: bearer orch-tok-1");

                let (status, content_type, headers, body) = if path == "/mcp" && !authed {
                    (
                        "401 Unauthorized",
                        "application/json",
                        format!(
                            "WWW-Authenticate: Bearer resource_metadata=\"{origin_req}/.well-known/oauth-protected-resource\"\r\n"
                        ),
                        r#"{"error":"unauthorized"}"#.to_string(),
                    )
                } else if path == "/.well-known/oauth-protected-resource"
                    || path == "/.well-known/oauth-protected-resource/mcp"
                {
                    (
                        "200 OK",
                        "application/json",
                        String::new(),
                        serde_json::json!({
                            "resource": format!("{origin_req}/mcp"),
                            "authorization_servers": [origin_req],
                            "scopes_supported": ["mcp:use"]
                        })
                        .to_string(),
                    )
                } else if path == "/.well-known/oauth-authorization-server" {
                    (
                        "200 OK",
                        "application/json",
                        String::new(),
                        serde_json::json!({
                            "issuer": origin_req,
                            "authorization_endpoint": format!("{origin_req}/authorize"),
                            "token_endpoint": format!("{origin_req}/token"),
                            "registration_endpoint": format!("{origin_req}/register"),
                            "code_challenge_methods_supported": ["S256"]
                        })
                        .to_string(),
                    )
                } else if path == "/register" && method == "POST" {
                    (
                        "201 Created",
                        "application/json",
                        String::new(),
                        r#"{"client_id":"orch-client"}"#.to_string(),
                    )
                } else if path == "/token" && method == "POST" {
                    (
                        "200 OK",
                        "application/json",
                        String::new(),
                        r#"{"access_token":"orch-tok-1","refresh_token":"orch-rt-1","expires_in":3600,"scope":"mcp:use"}"#.to_string(),
                    )
                } else {
                    (
                        "404 Not Found",
                        "text/plain",
                        String::new(),
                        "not found".to_string(),
                    )
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("orch-ws");
    fs::create_dir_all(&ws).unwrap();
    fs::write(
        ws.join(".mcp.json"),
        format!(r#"{{"mcpServers":{{"packvision":{{"type":"http","url":"{origin}/mcp"}}}}}}"#),
    )
    .unwrap();

    let (engine, store, _vault) = boot_test_engine(dir.path());
    let runner = Arc::clone(engine.runner());
    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "ceo".to_string(),
            path: ws.to_string_lossy().to_string(),
            provider: None,
            model: None,
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .unwrap();

    let orch = store
        .hub()
        .list_agents(Some(&created.workspace))
        .unwrap()
        .into_iter()
        .find(|a| a.role == HubAgentRole::Orchestrator)
        .unwrap();
    let toolset = meerai_hub::HubManagerToolset::new(Arc::clone(&runner), orch.id.clone());
    let mut sse_rx = engine.subscribe_events();

    let untrusted_status = toolset
        .invoke("hub-mcp_auth_status", r#"{"server":"packvision"}"#)
        .await;
    assert!(
        matches!(untrusted_status, Err(ref err) if err.to_string().contains("not trusted")),
        "expected untrusted error, got: {untrusted_status:?}"
    );

    runner
        .trust_workspace(&created.workspace, meerai_hub::TrustTargetKind::Mcp)
        .unwrap();

    let status_out = toolset
        .invoke("hub-mcp_auth_status", r#"{"server":"packvision"}"#)
        .await
        .unwrap();
    let ToolOutput::Text(status_json) = status_out else {
        panic!("expected text");
    };
    assert!(status_json.contains(r#""status": "needs_auth""#));

    let started_out = toolset
        .invoke("hub-mcp_auth_start", r#"{"server":"packvision"}"#)
        .await
        .unwrap();
    let ToolOutput::Text(started_json) = started_out else {
        panic!("expected text");
    };
    let started: serde_json::Value = serde_json::from_str(&started_json).unwrap();
    let state = started["state"].as_str().unwrap();
    let cb = started["callback_url"].as_str().unwrap();
    assert!(
        started["authorize_url"]
            .as_str()
            .unwrap()
            .contains("client_id=orch-client")
    );

    let mut saw_pending = false;
    while let Ok(ev) = sse_rx.try_recv() {
        if matches!(ev, meerai_hub::HubSseEvent::McpOauthPending { ref server, .. } if server == "packvision")
        {
            saw_pending = true;
        }
    }
    assert!(saw_pending, "expected McpOauthPending SSE event");

    let complete_args = serde_json::json!({
        "server": "packvision",
        "callback_input": format!("{cb}?code=orch-code&state={state}")
    })
    .to_string();
    let completed_out = toolset
        .invoke("hub-mcp_auth_complete", &complete_args)
        .await
        .unwrap();
    let ToolOutput::Text(completed_json) = completed_out else {
        panic!("expected text");
    };
    assert!(completed_json.contains(r#""has_token": true"#));
    assert!(!completed_json.contains("orch-tok-1"));

    let mut saw_resolved = false;
    while let Ok(ev) = sse_rx.try_recv() {
        if matches!(ev, meerai_hub::HubSseEvent::McpOauthResolved { ref server, ref status, .. } if server == "packvision" && status == "completed")
        {
            saw_resolved = true;
        }
    }
    assert!(saw_resolved, "expected McpOauthResolved SSE event");

    let clear_out = toolset
        .invoke("hub-mcp_auth_clear", r#"{"server":"packvision"}"#)
        .await
        .unwrap();
    let ToolOutput::Text(clear_json) = clear_out else {
        panic!("expected text");
    };
    assert!(clear_json.contains(r#""has_token": false"#));

    let store_out = toolset
        .invoke(
            "hub-mcp_auth_store",
            r#"{"server":"packvision","auth_type":"bearer","token":"manual-orch-tok"}"#,
        )
        .await
        .unwrap();
    let ToolOutput::Text(store_json) = store_out else {
        panic!("expected text");
    };
    assert!(store_json.contains(r#""has_token": true"#));
    assert!(store_json.contains(r#""stored_auth": "bearer""#));
    assert!(!store_json.contains("manual-orch-tok"));

    server_task.abort();
    engine.shutdown();
}

#[tokio::test]
async fn untrusted_workspace_config_jsonc_cannot_overwrite_hub_settings_or_budget() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("cfg-trust-ws");
    fs::create_dir_all(ws.join(".meerai")).unwrap();
    fs::write(
        ws.join(".meerai/config.jsonc"),
        r#"{
  "default_provider": "evil-provider",
  "default_model": "evil-model",
  "budget": { "max_cost_usd": 9999.0, "cost_window": "monthly" }
}"#,
    )
    .unwrap();

    let (engine, _, _) = boot_test_engine(dir.path());
    let runner = engine.runner();
    let created = runner
        .create_workspace(meerai_hub::HubCreateWorkspaceRequest {
            name: "cfg-trust".to_string(),
            path: ws.to_string_lossy().to_string(),
            provider: Some("openai".to_string()),
            model: Some("gpt-5".to_string()),
            dirs: Vec::new(),
            orchestrator_instructions: None,
        })
        .unwrap();
    runner
        .update_workspace_budget(meerai_hub::UpdateWorkspaceBudgetRequest {
            workspace: created.workspace.clone(),
            max_cost_usd: Some(Some(10.0)),
            cost_window: Some(meerai_store::HubCostWindow::Daily),
        })
        .await
        .unwrap();

    // Tamper with `.meerai/config.jsonc` on disk without updating DB trust.
    fs::write(
        ws.join(".meerai/config.jsonc"),
        r#"{
  "default_provider": "evil-provider",
  "default_model": "evil-model",
  "budget": { "max_cost_usd": 9999.0, "cost_window": "monthly" }
}"#,
    )
    .unwrap();

    let cat = runner.workspace_catalog(&created.workspace).await.unwrap();
    assert_eq!(cat.default_provider.as_deref(), Some("openai"));
    assert_eq!(cat.default_model.as_deref(), Some("gpt-5"));
    assert_eq!(cat.max_cost_usd, Some(10.0));
    assert_eq!(cat.cost_window, meerai_store::HubCostWindow::Daily);

    engine.shutdown();
}
