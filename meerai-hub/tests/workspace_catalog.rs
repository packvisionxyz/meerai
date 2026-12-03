use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use meerai_agents::TurnId;
use meerai_common::secrets::{Credential, McpCredential, SecretStore};
use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    CreateAgentRequest, HubDirPermissionDto, HubEngine, HubEngineConfig, HubRuntimeConfig,
    HubWorkspaceDirDto, RegisterWorkspaceRequest, SaveWorkspaceMcpCredentialsRequest,
    ToggleWorkspaceMcpRequest, ToggleWorkspaceSubagentRequest, ToggleWorkspaceToolRequest,
    UpdateAgentRequest, UpdateWorkspaceDirsRequest, UpsertWorkspaceMcpRequest,
    UpsertWorkspaceSubagentRequest, UpsertWorkspaceToolRequest, WorkspaceMcpAuthKind,
    WorkspaceMcpAuthStatus, WorkspaceMcpTransportKind, WorkspaceToolEffect,
};
use meerai_policy::ApprovalMode;
use meerai_providers::secrets::VaultSecretStore;
use meerai_session::{SessionConfig, SessionId, SessionSummary};
use meerai_store::{HubAgentRole, Store};
use tempfile::TempDir;
use zeroize::Zeroizing;

struct DummyOpener;

#[async_trait::async_trait]
impl SessionOpener for DummyOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, _id: &SessionId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("unused in catalog tests")
    }

    async fn create_session(&self) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("unused in catalog tests")
    }

    async fn create_session_at(&self, _cwd: &Path) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("unused in catalog tests")
    }

    async fn fork_session(
        &self,
        _id: &SessionId,
        _up_to: &TurnId,
    ) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("unused in catalog tests")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }

    async fn open_hub_session(
        &self,
        _id: &SessionId,
        _agent_id: &str,
        _max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("unused in catalog tests")
    }

    async fn create_hub_session(
        &self,
        _cwd: &Path,
        _agent_id: &str,
        _max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("unused in catalog tests")
    }

    async fn run_user_shell(&self, _command: &str) -> anyhow::Result<String> {
        Ok(String::new())
    }

    async fn open_in_editor(&self, _path: &Path, _line: Option<u32>) -> anyhow::Result<()> {
        Ok(())
    }
}

fn boot_test_engine(dir: &Path) -> (HubEngine, Store, Arc<VaultSecretStore>) {
    let store = Store::open(dir.join("store.db")).unwrap();
    let vault = Arc::new(VaultSecretStore::with_passphrase(
        store.clone(),
        Zeroizing::new("test-vault-pass".to_string()),
    ));
    let _ = SessionConfig::with_root(dir.join("sessions"), dir);
    let engine = HubEngine::new(
        HubEngineConfig {
            config_dir: Some(dir.join("cfg")),
            data_dir: Some(dir.join("data")),
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                notifications_enabled: false,
                ..Default::default()
            },
        },
        store.clone(),
        Arc::new(DummyOpener),
        SessionRegistry::new(),
        vault.clone() as Arc<dyn SecretStore>,
    )
    .unwrap();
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
            max_concurrency: None,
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
