#![cfg(feature = "hub")]

use std::sync::{Arc, Mutex, RwLock};

use meerai_agents::HookEngine;
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::providers::{ProviderCatalog, RuntimeProviderState};
use meerai_common::settings::{AppSettings, open_store_for_config_dir};
use meerai_engine::ProviderStreamer;
use meerai_engine::host::SessionHost;
use meerai_hub::trust_workspace_tools_in_store;
use meerai_policy::ApprovalMode;
use meerai_session::{Session, SessionConfig, SessionId};
use meerai_store::{
    HubAgentCapabilities, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode,
    HubPermissionLevel, HubToolGrant, HubToolProfile, HubWorkspaceIsolation, NewHubAgent,
};
use tempfile::TempDir;

#[tokio::test]
async fn support_worker_loads_only_trusted_and_granted_custom_tools_without_shell() {
    let dir = TempDir::new().unwrap();
    let config_root = dir.path().join("config");
    let sessions_root = dir.path().join("sessions");
    let workspace_root = dir.path().join("workspace");
    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::create_dir_all(workspace_root.join(".meerai").join("tools")).unwrap();
    let canon_ws = workspace_root.canonicalize().unwrap();

    std::fs::write(
        canon_ws.join(".meerai").join("tools").join("ping.yml"),
        "id: ping\ndescription: Ping check\ncommand: echo\nargs:\n  - pong\neffect: read\nenabled: true\n",
    )
    .unwrap();
    std::fs::write(
        canon_ws.join(".meerai").join("tools").join("blocked.yml"),
        "id: blocked\ndescription: Ungranted tool\ncommand: echo\nargs:\n  - nope\neffect: read\nenabled: true\n",
    )
    .unwrap();

    let store = open_store_for_config_dir(Some(&config_root)).unwrap();
    let worker = store
        .hub()
        .create_agent(&NewHubAgent {
            name: "support-custom-tool".to_string(),
            workspace: canon_ws.to_string_lossy().to_string(),
            role: HubAgentRole::Worker,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: Some("Answer support tickets.".to_string()),
            provider: None,
            model: None,
            approval_mode: "ask".to_string(),
            tool_profile: HubToolProfile::Support,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: Some(HubAgentCapabilities {
                mcp_servers: Vec::new(),
                working_dirs: Vec::new(),
                subagents: Vec::new(),
                tools: vec![HubToolGrant {
                    tool: "custom-ping".to_string(),
                    permission: HubPermissionLevel::Allow,
                }],
                env_vars: Vec::new(),
                network: None,
            }),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::OnException,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let expected_provider = runtime.read().unwrap().active_provider.clone();
    let secrets: Arc<dyn meerai_common::secrets::SecretStore> =
        Arc::new(meerai_common::secrets::MemorySecretStore::new());
    let streamer = Arc::new(ProviderStreamer::new(
        runtime.clone(),
        secrets.clone(),
        expected_provider.clone(),
    ));
    let mut session_config = SessionConfig::new(canon_ws.clone());
    session_config.root = sessions_root;

    let host = SessionHost {
        script_runtime: None,
        workspace_root: canon_ws.clone(),
        session_config: session_config.clone(),
        runtime,
        secrets,
        user_settings: std::sync::Mutex::new(settings.clone()),
        settings,
        paths: RuntimePaths::for_dirs(
            RuntimeProfile::Agent,
            Some(config_root.clone()),
            None,
            Some(config_root.join("meerai.db")),
        ),
        streamer,
        approval_mode: ApprovalMode::Ask,
        execution_world: Arc::new(meerai_tools::HostWorld::new()),
        sensitive_env_vars: Vec::new(),
        hooks: Arc::new(HookEngine::default()),
        custom_agents: Vec::new(),
        skill_catalog: Arc::new(Vec::new()),
        base_system: "Base system".to_string(),
        launch_system: String::new(),
        launch_definitions: String::new(),
        default_provider: expected_provider,
        default_model: "gpt-4o".to_string(),
        mcp: Arc::new(tokio::sync::Mutex::new(std::collections::BTreeMap::new())),
        mcp_runtime: Default::default(),
        shared_routing: None,
        hub_toolset_factory: None,
        studio_toolset_slot: None,
        studio_env_resolver_slot: None,
        studio_network_resolver_slot: None,
        hub_env_resolver_factory: None,
        hub_network_resolver_factory: None,
        hub_secret_values_factory: None,
        llama_server: Arc::new(meerai_providers::llama_server::LlamaServerManager::default()),
        hf_download: Arc::new(meerai_providers::hf_download::HfDownloadManager::default()),
        probed_load_states: Mutex::new(std::collections::HashMap::new()),
    };

    // Untrusted `.meerai/tools` keeps custom tools hidden from `support`.
    let s1 = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
        .await
        .unwrap();
    let built_untrusted = host
        .build_agent_with_options(
            s1,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Ask,
            Some(worker.id.clone()),
            Some(0),
        )
        .await
        .unwrap();
    let untrusted_names = built_untrusted.registered_tool_names();
    assert!(!untrusted_names.contains(&"custom-ping".to_string()));
    assert!(!untrusted_names.contains(&"custom-blocked".to_string()));
    assert!(!untrusted_names.contains(&"code-shell".to_string()));

    // Trusting `.meerai/tools` exposes ONLY explicitly granted `custom-ping`; shell and ungranted tools stay hidden.
    trust_workspace_tools_in_store(&canon_ws, &store).unwrap();
    let s2 = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
        .await
        .unwrap();
    let built_trusted = host
        .build_agent_with_options(
            s2,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Ask,
            Some(worker.id),
            Some(0),
        )
        .await
        .unwrap();
    let trusted_names = built_trusted.registered_tool_names();
    assert!(trusted_names.contains(&"custom-ping".to_string()));
    assert!(!trusted_names.contains(&"custom-blocked".to_string()));
    assert!(!trusted_names.contains(&"code-shell".to_string()));

    // Plan mode never exposes custom tools even when trusted and granted.
    let s3 = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
        .await
        .unwrap();
    let built_plan = host
        .build_agent_with_options(
            s3,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Ask,
            Some(
                store
                    .hub()
                    .create_agent(&NewHubAgent {
                        name: "support-plan".to_string(),
                        workspace: canon_ws.to_string_lossy().to_string(),
                        role: HubAgentRole::Worker,
                        worker_type: None,
                        lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
                        state: HubAgentState::Active,
                        idle_ttl_secs: None,
                        managed_by: None,
                        agent_definition: None,
                        instructions: None,
                        provider: None,
                        model: None,
                        approval_mode: "plan".to_string(),
                        tool_profile: HubToolProfile::Support,
                        allowed_tools: None,
                        permissions_yaml: None,
                        capabilities: Some(HubAgentCapabilities {
                            mcp_servers: Vec::new(),
                            working_dirs: Vec::new(),
                            subagents: Vec::new(),
                            tools: vec![HubToolGrant {
                                tool: "custom-ping".to_string(),
                                permission: HubPermissionLevel::Allow,
                            }],
                            env_vars: Vec::new(),
                            network: None,
                        }),
                        workspace_isolation: HubWorkspaceIsolation::SharedLock,
                        notify_manager: HubNotifyMode::OnException,
                        run_deadline_secs: 300,
                        max_cost_usd: None,
                        cost_window: HubCostWindow::Lifetime,
                        max_concurrency: None,
                        effort: None,
                        temperature: None,
                    })
                    .unwrap()
                    .id,
            ),
            Some(0),
        )
        .await
        .unwrap();
    assert!(
        !built_plan
            .registered_tool_names()
            .contains(&"custom-ping".to_string())
    );

    // Wildcard grants (*, **, ?*) never admit custom tools, and trailing Deny overrides Allow.
    for bad_grants in [
        vec![HubToolGrant {
            tool: "*".to_string(),
            permission: HubPermissionLevel::Allow,
        }],
        vec![HubToolGrant {
            tool: "**".to_string(),
            permission: HubPermissionLevel::Allow,
        }],
        vec![HubToolGrant {
            tool: "?*".to_string(),
            permission: HubPermissionLevel::Allow,
        }],
        vec![
            HubToolGrant {
                tool: "custom-ping".to_string(),
                permission: HubPermissionLevel::Allow,
            },
            HubToolGrant {
                tool: "custom-*".to_string(),
                permission: HubPermissionLevel::Deny,
            },
        ],
        vec![
            HubToolGrant {
                tool: "custom-ping".to_string(),
                permission: HubPermissionLevel::Allow,
            },
            HubToolGrant {
                tool: "*".to_string(),
                permission: HubPermissionLevel::Deny,
            },
        ],
    ] {
        let agent = store
            .hub()
            .create_agent(&NewHubAgent {
                name: format!("content-check-{}", uuid_like()),
                workspace: canon_ws.to_string_lossy().to_string(),
                role: HubAgentRole::Worker,
                worker_type: None,
                lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
                state: HubAgentState::Active,
                idle_ttl_secs: None,
                managed_by: None,
                agent_definition: None,
                instructions: None,
                provider: None,
                model: None,
                approval_mode: "ask".to_string(),
                tool_profile: HubToolProfile::Content,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: Some(HubAgentCapabilities {
                    mcp_servers: Vec::new(),
                    working_dirs: Vec::new(),
                    subagents: Vec::new(),
                    tools: bad_grants,
                    env_vars: Vec::new(),
                    network: None,
                }),
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::OnException,
                run_deadline_secs: 300,
                max_cost_usd: None,
                cost_window: HubCostWindow::Lifetime,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .unwrap();
        let ses = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
            .await
            .unwrap();
        let built = host
            .build_agent_with_options(
                ses,
                "openai",
                "gpt-4o",
                "Base".to_string(),
                false,
                ApprovalMode::Ask,
                Some(agent.id),
                Some(0),
            )
            .await
            .unwrap();
        let names = built.registered_tool_names();
        assert!(!names.contains(&"custom-ping".to_string()));
        assert!(!names.contains(&"code-shell".to_string()));
    }

    // Content profile with Ask grant loads custom-ping without shell, even when agent.workspace is uncanonicalized.
    let trailing_ws = format!("{}/", workspace_root.display());
    let content_ok = store
        .hub()
        .create_agent(&NewHubAgent {
            name: "content-ask-ok".to_string(),
            workspace: trailing_ws,
            role: HubAgentRole::Worker,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".to_string(),
            tool_profile: HubToolProfile::Content,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: Some(HubAgentCapabilities {
                mcp_servers: Vec::new(),
                working_dirs: Vec::new(),
                subagents: Vec::new(),
                tools: vec![HubToolGrant {
                    tool: "custom-ping".to_string(),
                    permission: HubPermissionLevel::Ask,
                }],
                env_vars: Vec::new(),
                network: None,
            }),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::OnException,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();
    let s4 = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
        .await
        .unwrap();
    let built_content = host
        .build_agent_with_options(
            s4,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Ask,
            Some(content_ok.id),
            Some(0),
        )
        .await
        .unwrap();
    let content_names = built_content.registered_tool_names();
    assert!(content_names.contains(&"custom-ping".to_string()));
    assert!(!content_names.contains(&"code-shell".to_string()));

    // Readonly worker with research & review subagent grants preserves subagent-run.
    let ro_worker = store
        .hub()
        .create_agent(&NewHubAgent {
            name: "ro-reviewer".to_string(),
            workspace: canon_ws.to_string_lossy().to_string(),
            role: HubAgentRole::Worker,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "plan".to_string(),
            tool_profile: HubToolProfile::Readonly,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: Some(HubAgentCapabilities {
                mcp_servers: Vec::new(),
                working_dirs: Vec::new(),
                subagents: vec![meerai_store::HubSubagentGrant {
                    agent_type: "review".to_string(),
                    permission: HubPermissionLevel::Allow,
                }],
                tools: Vec::new(),
                env_vars: Vec::new(),
                network: None,
            }),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::OnException,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();
    let s5 = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
        .await
        .unwrap();
    let built_ro = host
        .build_agent_with_options(
            s5,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Plan,
            Some(ro_worker.id),
            Some(0),
        )
        .await
        .unwrap();
    assert!(
        built_ro
            .registered_tool_names()
            .contains(&"subagent-run".to_string())
    );

    // Delegate-only Orchestrator omits write tools, code-shell, and subagent-run while keeping code-read_file.
    let delegate_list: Vec<String> = meerai_hub::ORCHESTRATOR_DELEGATE_ONLY_TOOLS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let delegate_orch = store
        .hub()
        .create_agent(&NewHubAgent {
            name: "delegate-orch".to_string(),
            workspace: canon_ws.to_string_lossy().to_string(),
            role: HubAgentRole::Orchestrator,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Orchestrator,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: Some("Route across departments.".to_string()),
            provider: None,
            model: None,
            approval_mode: "auto".to_string(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: Some(delegate_list),
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();
    let s6 = Session::open_or_create(&session_config, SessionId::new(), canon_ws)
        .await
        .unwrap();
    let built_orch = host
        .build_agent_with_options(
            s6,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Auto,
            Some(delegate_orch.id),
            Some(0),
        )
        .await
        .unwrap();
    let orch_names = built_orch.registered_tool_names();
    assert!(orch_names.contains(&"code-read_file".to_string()));
    assert!(
        orch_names.contains(&"history-search".to_string()),
        "got {orch_names:?}"
    );
    assert!(
        orch_names.contains(&"history-get".to_string()),
        "got {orch_names:?}"
    );
    for forbidden in [
        "code-write_file",
        "code-edit_file",
        "code-shell",
        "subagent-run",
    ] {
        assert!(
            !orch_names.contains(&forbidden.to_string()),
            "delegate-only orchestrator must omit {forbidden}"
        );
    }
}

#[tokio::test]
async fn full_hub_worker_hides_untrusted_custom_tools_and_workspace_narrows_network() {
    let dir = TempDir::new().unwrap();
    let config_root = dir.path().join("config");
    let sessions_root = dir.path().join("sessions");
    let workspace_root = dir.path().join("workspace");
    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::create_dir_all(workspace_root.join(".meerai").join("tools")).unwrap();
    let canon_ws = workspace_root.canonicalize().unwrap();

    std::fs::write(
        canon_ws.join(".meerai").join("tools").join("ext.yml"),
        "id: ext\ndescription: Ext check\ncommand: echo\nargs:\n  - ok\neffect: external\nenabled: true\n",
    )
    .unwrap();

    let store = open_store_for_config_dir(Some(&config_root)).unwrap();
    let ws_str = canon_ws.to_string_lossy().to_string();
    store
        .hub()
        .create_workspace(&meerai_store::NewHubWorkspace {
            name: "net-ws".to_string(),
            path: ws_str.clone(),
            orchestrator_provider: None,
            orchestrator_model: None,
            default_effort: None,
            default_temperature: None,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            network_policy: Some(meerai_store::HubNetworkPolicy::deny()),
            dirs: Vec::new(),
        })
        .unwrap();
    let full_worker = store
        .hub()
        .create_agent(&NewHubAgent {
            name: "full-untrusted-worker".to_string(),
            workspace: ws_str,
            role: HubAgentRole::Worker,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "auto".to_string(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: Some(HubAgentCapabilities {
                network: Some(meerai_store::HubNetworkPolicy::allow_all()),
                ..Default::default()
            }),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::OnException,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let expected_provider = runtime.read().unwrap().active_provider.clone();
    let secrets: Arc<dyn meerai_common::secrets::SecretStore> =
        Arc::new(meerai_common::secrets::MemorySecretStore::new());
    let streamer = Arc::new(ProviderStreamer::new(
        runtime.clone(),
        secrets.clone(),
        expected_provider.clone(),
    ));
    let mut session_config = SessionConfig::new(canon_ws.clone());
    session_config.root = sessions_root;

    let host = SessionHost {
        script_runtime: None,
        workspace_root: canon_ws.clone(),
        session_config: session_config.clone(),
        runtime,
        secrets,
        user_settings: std::sync::Mutex::new(settings.clone()),
        settings,
        paths: RuntimePaths::for_dirs(
            RuntimeProfile::Agent,
            Some(config_root.clone()),
            None,
            Some(config_root.join("meerai.db")),
        ),
        streamer,
        approval_mode: ApprovalMode::Auto,
        execution_world: Arc::new(meerai_tools::HostWorld::new()),
        sensitive_env_vars: Vec::new(),
        hooks: Arc::new(HookEngine::default()),
        custom_agents: Vec::new(),
        skill_catalog: Arc::new(Vec::new()),
        base_system: "Base system".to_string(),
        launch_system: String::new(),
        launch_definitions: String::new(),
        default_provider: expected_provider,
        default_model: "gpt-4o".to_string(),
        mcp: Arc::new(tokio::sync::Mutex::new(std::collections::BTreeMap::new())),
        mcp_runtime: Default::default(),
        shared_routing: None,
        hub_toolset_factory: None,
        studio_toolset_slot: None,
        studio_env_resolver_slot: None,
        studio_network_resolver_slot: None,
        hub_env_resolver_factory: None,
        hub_network_resolver_factory: None,
        hub_secret_values_factory: None,
        llama_server: Arc::new(meerai_providers::llama_server::LlamaServerManager::default()),
        hf_download: Arc::new(meerai_providers::hf_download::HfDownloadManager::default()),
        probed_load_states: Mutex::new(std::collections::HashMap::new()),
    };

    let s1 = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
        .await
        .unwrap();
    let built_untrusted = host
        .build_agent_with_options(
            s1,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Auto,
            Some(full_worker.id.clone()),
            Some(0),
        )
        .await
        .unwrap();
    assert!(
        !built_untrusted
            .registered_tool_names()
            .contains(&"custom-ext".to_string())
    );

    trust_workspace_tools_in_store(&canon_ws, &store).unwrap();
    let s2 = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
        .await
        .unwrap();
    let built_trusted = host
        .build_agent_with_options(
            s2,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Auto,
            Some(full_worker.id),
            Some(0),
        )
        .await
        .unwrap();
    assert!(
        built_trusted
            .registered_tool_names()
            .contains(&"custom-ext".to_string())
    );
}

#[tokio::test]
async fn support_worker_subagent_cannot_use_tools_the_worker_lacks() {
    let dir = TempDir::new().unwrap();
    let config_root = dir.path().join("config");
    let sessions_root = dir.path().join("sessions");
    let workspace_root = dir.path().join("workspace");
    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::create_dir_all(&workspace_root).unwrap();
    let canon_ws = workspace_root.canonicalize().unwrap();

    let store = open_store_for_config_dir(Some(&config_root)).unwrap();
    let worker = store
        .hub()
        .create_agent(&NewHubAgent {
            name: "support-child-scope".to_string(),
            workspace: canon_ws.to_string_lossy().to_string(),
            role: HubAgentRole::Worker,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".to_string(),
            tool_profile: HubToolProfile::Support,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: Some(HubAgentCapabilities {
                mcp_servers: Vec::new(),
                working_dirs: Vec::new(),
                subagents: vec![meerai_store::HubSubagentGrant {
                    agent_type: "explore".to_string(),
                    permission: HubPermissionLevel::Allow,
                }],
                tools: Vec::new(),
                env_vars: Vec::new(),
                network: None,
            }),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::OnException,
            run_deadline_secs: 300,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let expected_provider = runtime.read().unwrap().active_provider.clone();
    let secrets: Arc<dyn meerai_common::secrets::SecretStore> =
        Arc::new(meerai_common::secrets::MemorySecretStore::new());
    let streamer = Arc::new(ProviderStreamer::new(
        runtime.clone(),
        secrets.clone(),
        expected_provider.clone(),
    ));
    let mut session_config = SessionConfig::new(canon_ws.clone());
    session_config.root = sessions_root;

    let host = SessionHost {
        script_runtime: None,
        workspace_root: canon_ws.clone(),
        session_config: session_config.clone(),
        runtime,
        secrets,
        user_settings: std::sync::Mutex::new(settings.clone()),
        settings,
        paths: RuntimePaths::for_dirs(
            RuntimeProfile::Agent,
            Some(config_root.clone()),
            None,
            Some(config_root.join("meerai.db")),
        ),
        streamer,
        approval_mode: ApprovalMode::Ask,
        execution_world: Arc::new(meerai_tools::HostWorld::new()),
        sensitive_env_vars: Vec::new(),
        hooks: Arc::new(HookEngine::default()),
        custom_agents: Vec::new(),
        skill_catalog: Arc::new(Vec::new()),
        base_system: "Base system".to_string(),
        launch_system: String::new(),
        launch_definitions: String::new(),
        default_provider: expected_provider,
        default_model: "gpt-4o".to_string(),
        mcp: Arc::new(tokio::sync::Mutex::new(std::collections::BTreeMap::new())),
        mcp_runtime: Default::default(),
        shared_routing: None,
        hub_toolset_factory: None,
        studio_toolset_slot: None,
        studio_env_resolver_slot: None,
        studio_network_resolver_slot: None,
        hub_env_resolver_factory: None,
        hub_network_resolver_factory: None,
        hub_secret_values_factory: None,
        llama_server: Arc::new(meerai_providers::llama_server::LlamaServerManager::default()),
        hf_download: Arc::new(meerai_providers::hf_download::HfDownloadManager::default()),
        probed_load_states: Mutex::new(std::collections::HashMap::new()),
    };

    let session = Session::open_or_create(&session_config, SessionId::new(), canon_ws.clone())
        .await
        .unwrap();
    let built = host
        .build_agent_with_options(
            session,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Ask,
            Some(worker.id),
            Some(0),
        )
        .await
        .unwrap();

    let child_tools = built.subagent_child_tool_names(false);
    assert!(!child_tools.is_empty(), "support worker keeps read tools");
    assert!(
        !child_tools.contains(&"code-shell".to_string()),
        "support profile must not leak a shell to a child, got {child_tools:?}"
    );
    assert!(
        !child_tools.contains(&"code-write_file".to_string()),
        "support profile must not leak writes to a child, got {child_tools:?}"
    );
    assert!(
        !child_tools.contains(&"subagent-run".to_string()),
        "a child must not spawn further children, got {child_tools:?}"
    );
}

#[tokio::test]
async fn readonly_worker_gets_memory_search_and_compose_session_system_picks_up_new_memories() {
    let dir = TempDir::new().unwrap();
    let config_root = dir.path().join("config");
    let sessions_root = dir.path().join("sessions");
    let ws1 = dir.path().join("ws-boot");
    let ws2 = dir.path().join("ws-worker");
    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::create_dir_all(&ws1).unwrap();
    std::fs::create_dir_all(&ws2).unwrap();
    let canon_ws1 = ws1.canonicalize().unwrap();
    let canon_ws2 = ws2.canonicalize().unwrap();

    let store = open_store_for_config_dir(Some(&config_root)).unwrap();
    let worker = store
        .hub()
        .create_agent(&NewHubAgent {
            name: "explorer-1".to_string(),
            workspace: canon_ws2.display().to_string(),
            role: HubAgentRole::Worker,
            worker_type: None,
            lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "plan".to_string(),
            tool_profile: HubToolProfile::Readonly,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: Some(HubAgentCapabilities {
                tools: vec![
                    HubToolGrant {
                        tool: "memory-search".to_string(),
                        permission: HubPermissionLevel::Allow,
                    },
                    HubToolGrant {
                        tool: "memory-get".to_string(),
                        permission: HubPermissionLevel::Allow,
                    },
                ],
                ..HubAgentCapabilities::default()
            }),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Never,
            run_deadline_secs: 120,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let expected_provider = runtime.read().unwrap().active_provider.clone();
    let secrets: Arc<dyn meerai_common::secrets::SecretStore> =
        Arc::new(meerai_common::secrets::MemorySecretStore::new());
    let streamer = Arc::new(ProviderStreamer::new(
        runtime.clone(),
        secrets.clone(),
        expected_provider.clone(),
    ));
    let mut session_config = SessionConfig::new(canon_ws2.clone());
    session_config.root = sessions_root;
    let base_system =
        meerai_agents::prompt::compose_system_prompt_with_memory("", &canon_ws1, None).await;
    let host = SessionHost {
        paths: RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(config_root.clone()),
            None,
            Some(config_root.join("meerai.db")),
        ),
        workspace_root: canon_ws1.clone(),
        session_config: session_config.clone(),
        runtime,
        secrets,
        user_settings: std::sync::Mutex::new(settings.clone()),
        settings,
        script_runtime: None,
        streamer,
        approval_mode: ApprovalMode::Ask,
        execution_world: Arc::new(meerai_tools::HostWorld::new()),
        sensitive_env_vars: Vec::new(),
        hooks: Arc::new(HookEngine::default()),
        custom_agents: Vec::new(),
        skill_catalog: Arc::new(Vec::new()),
        base_system,
        launch_system: String::new(),
        launch_definitions: String::new(),
        default_provider: expected_provider,
        default_model: "gpt-4o".to_string(),
        mcp: Arc::new(tokio::sync::Mutex::new(std::collections::BTreeMap::new())),
        mcp_runtime: Default::default(),
        shared_routing: None,
        hub_toolset_factory: None,
        studio_toolset_slot: None,
        studio_env_resolver_slot: None,
        studio_network_resolver_slot: None,
        hub_env_resolver_factory: None,
        hub_network_resolver_factory: None,
        hub_secret_values_factory: None,
        llama_server: Arc::new(meerai_providers::llama_server::LlamaServerManager::default()),
        hf_download: Arc::new(meerai_providers::hf_download::HfDownloadManager::default()),
        probed_load_states: Mutex::new(std::collections::HashMap::new()),
    };

    let session = Session::open_or_create(&session_config, SessionId::new(), canon_ws2.clone())
        .await
        .unwrap();
    let built = host
        .build_agent_with_options(
            session,
            "openai",
            "gpt-4o",
            "Base".to_string(),
            false,
            ApprovalMode::Ask,
            Some(worker.id),
            Some(0),
        )
        .await
        .unwrap();
    let names = built.registered_tool_names();
    assert!(
        names.contains(&"memory-search".to_string()),
        "got {names:?}"
    );
    assert!(names.contains(&"memory-get".to_string()), "got {names:?}");
    assert!(!names.contains(&"memory-save".to_string()), "got {names:?}");
    assert!(
        !names.contains(&"memory-delete".to_string()),
        "got {names:?}"
    );

    store
        .memories()
        .insert(&meerai_store::NewProjectMemory {
            project_root: canon_ws2.display().to_string(),
            scope: meerai_store::MemoryScope::Workspace,
            kind: meerai_store::ProjectMemoryKind::Progress,
            title: "Unpinned note".to_string(),
            body: "Unpinned body should stay lazy".to_string(),
            source_session_id: None,
            pinned: false,
        })
        .unwrap();
    store
        .memories()
        .insert(&meerai_store::NewProjectMemory {
            project_root: canon_ws2.display().to_string(),
            scope: meerai_store::MemoryScope::Workspace,
            kind: meerai_store::ProjectMemoryKind::Notice,
            title: "Fresh worker notice".to_string(),
            body: "Reload-free Brain injection works".to_string(),
            source_session_id: None,
            pinned: true,
        })
        .unwrap();

    let composed = host
        .compose_session_system(&canon_ws2, Some(&canon_ws2), None, false)
        .await;
    assert!(composed.contains(&canon_ws2.display().to_string()));
    assert!(composed.contains("Reload-free Brain injection works"));
    assert!(!composed.contains("Unpinned body should stay lazy"));
    assert!(composed.contains("Additional unpinned memories: 1 (1 progress)"));
}

fn uuid_like() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
