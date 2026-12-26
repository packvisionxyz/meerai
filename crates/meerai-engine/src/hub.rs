use std::sync::{Arc, OnceLock, Weak};

use anyhow::{Context, Result};
use meerai_agents::{DEFAULT_GLOBAL_CONCURRENCY, RoutingCoordinator};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::settings::load_user_settings;
use meerai_core::Toolset;
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_hub::{
    HubEngine, HubEngineConfig, HubManagerToolset, HubRunner, HubRuntimeConfig, HubWorkerToolset,
};
use meerai_store::HubAgentRole;

use crate::runtime::{ProfileBootConfig, ProfileRuntime, boot_profile_runtime};

#[derive(Default)]
pub struct HubBootConfig {
    pub paths: Option<RuntimePaths>,
    pub cli_provider: Option<String>,
    pub cli_model: Option<String>,
    pub runtime: HubRuntimeConfig,
}

pub struct HubRuntime {
    pub profile: ProfileRuntime,
    pub registry: Arc<SessionRegistry>,
    pub engine: HubEngine,
}

pub async fn boot_hub_runtime(cfg: HubBootConfig) -> Result<HubRuntime> {
    let paths = cfg
        .paths
        .unwrap_or_else(|| RuntimePaths::resolve(RuntimeProfile::Hub));

    let pre_store = paths.open_store()?;
    let routing_settings = load_user_settings(&pre_store)
        .ok()
        .and_then(|s| s.routing)
        .unwrap_or_default();
    drop(pre_store);

    let shared_routing = Arc::new(RoutingCoordinator::from_settings_without_cap(
        &routing_settings,
        DEFAULT_GLOBAL_CONCURRENCY,
    ));

    // Break SessionHost <-> HubRunner reference cycle with a Weak handle populated once the engine boots.
    let runner_slot: Arc<OnceLock<Weak<HubRunner>>> = Arc::new(OnceLock::new());
    let factory_slot = Arc::clone(&runner_slot);
    let hub_toolset_factory = Arc::new(
        move |agent_id: &str, session_id: Option<&str>| -> Option<Box<dyn Toolset>> {
            let runner = factory_slot.get()?.upgrade()?;
            let agent = runner.store().hub().get_agent(agent_id).ok().flatten()?;
            let sid = session_id.map(ToOwned::to_owned);
            match agent.role {
                HubAgentRole::Orchestrator => Some(Box::new(HubManagerToolset::with_session(
                    runner, agent.id, sid,
                ))),
                HubAgentRole::Worker => {
                    Some(Box::new(HubWorkerToolset::new(runner, agent.id, sid)))
                }
            }
        },
    );
    let env_slot = Arc::clone(&runner_slot);
    let hub_env_resolver_factory = Arc::new(
        move |agent_id: &str| -> Option<meerai_tools::SharedEnvResolver> {
            let runner = env_slot.get()?.upgrade()?;
            let aid = agent_id.to_string();
            Some(meerai_tools::SharedEnvResolver::new(move || {
                runner.resolve_agent_runtime_env_map(&aid)
            }))
        },
    );
    let net_slot = Arc::clone(&runner_slot);
    let hub_network_resolver_factory = Arc::new(
        move |agent_id: &str| -> Option<meerai_tools::SharedNetworkPolicyResolver> {
            let runner = net_slot.get()?.upgrade()?;
            let aid = agent_id.to_string();
            Some(meerai_tools::SharedNetworkPolicyResolver::new(move || {
                runner.resolve_agent_network_policy(&aid)
            }))
        },
    );
    let secret_slot = Arc::clone(&runner_slot);
    let hub_secret_values_factory = Arc::new(
        move |agent_id: &str| -> Option<meerai_agents::SecretValuesProvider> {
            let runner = secret_slot.get()?.upgrade()?;
            let aid = agent_id.to_string();
            Some(Arc::new(move || runner.resolve_agent_secret_values(&aid)))
        },
    );

    let profile = boot_profile_runtime(ProfileBootConfig {
        profile: RuntimeProfile::Hub,
        paths: Some(paths),
        workspace_root: None,
        cli_provider: cfg.cli_provider,
        cli_model: cfg.cli_model,
        cli_mode: None,
        cli_system: String::new(),
        launch_definitions: String::new(),
        agent_model: None,
        shared_routing: Some(shared_routing),
        hub_toolset_factory: Some(hub_toolset_factory),
        studio_toolset_slot: None,
        studio_env_resolver_slot: None,
        studio_network_resolver_slot: None,
        hub_env_resolver_factory: Some(hub_env_resolver_factory),
        hub_network_resolver_factory: Some(hub_network_resolver_factory),
        hub_secret_values_factory: Some(hub_secret_values_factory),
    })
    .await?;

    let store = profile
        .store
        .clone()
        .context("hub runtime requires an initialized SQLite store")?;

    let runtime_cfg = merge_hub_settings(&profile.settings, cfg.runtime);
    let registry = SessionRegistry::new();
    let engine = HubEngine::new(
        HubEngineConfig {
            config_dir: profile.paths.config_dir.clone(),
            data_dir: profile.paths.data_dir.clone(),
            runtime: runtime_cfg,
        },
        store,
        Arc::clone(&profile.host) as Arc<dyn SessionOpener>,
        Arc::clone(&registry),
        Arc::clone(&profile.secrets),
    )
    .map_err(|err| anyhow::anyhow!("{err}"))?;

    let _ = runner_slot.set(Arc::downgrade(engine.runner()));

    Ok(HubRuntime {
        profile,
        registry,
        engine,
    })
}

fn merge_hub_settings(
    settings: &meerai_common::settings::AppSettings,
    base: HubRuntimeConfig,
) -> HubRuntimeConfig {
    let Some(hub) = settings.hub.as_ref() else {
        return base;
    };
    HubRuntimeConfig {
        max_concurrent_runs: hub.max_concurrent_runs.unwrap_or(base.max_concurrent_runs),
        max_workers: hub.max_workers.unwrap_or(base.max_workers),
        default_worker_idle_ttl_secs: hub
            .default_worker_idle_ttl_secs
            .unwrap_or(base.default_worker_idle_ttl_secs),
        max_chain_depth: hub.max_chain_depth.unwrap_or(base.max_chain_depth),
        report_max_chars: hub.report_max_chars.unwrap_or(base.report_max_chars),
        approval_stale_secs: hub.approval_stale_secs.unwrap_or(base.approval_stale_secs),
        stall_warn_secs: hub.stall_warn_secs.unwrap_or(base.stall_warn_secs),
        progress_check_secs: hub.progress_check_secs.unwrap_or(base.progress_check_secs),
        idle_compact_watermark_pct: hub
            .idle_compact_watermark_pct
            .unwrap_or(base.idle_compact_watermark_pct),
        compact_after_turns: hub.compact_after_turns.unwrap_or(base.compact_after_turns),
        context_window_tokens: base.context_window_tokens,
        live_window_entries: hub.live_window_entries.unwrap_or(base.live_window_entries),
        scheduler_enabled: base.scheduler_enabled,
        notifications_enabled: hub
            .notifications_enabled
            .unwrap_or(base.notifications_enabled),
        run_retention_days: hub.run_retention_days.unwrap_or(base.run_retention_days),
        audit_retention_days: hub
            .audit_retention_days
            .unwrap_or(base.audit_retention_days),
        mcp_server_enabled: hub.mcp_server_enabled.unwrap_or(base.mcp_server_enabled),
    }
}

#[cfg(test)]
mod tests {
    use meerai_hub::{RegisterWorkspaceRequest, canonicalize_workspace};

    use super::*;

    fn register_project(hub: &HubRuntime, ws: &std::path::Path) {
        let runner = hub.engine.runner();
        let canonical = canonicalize_workspace(ws).unwrap();
        runner
            .register_workspace(RegisterWorkspaceRequest {
                path: canonical.clone(),
                orchestrator_name: None,
                create_orchestrator: true,
                model: None,
                provider: None,
            })
            .unwrap();
    }

    #[tokio::test]
    async fn booting_the_hub_never_registers_the_launch_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("project");
        std::fs::create_dir_all(&ws).unwrap();
        let hub_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(tmp.path().join("cfg/hub")),
            Some(tmp.path().join("data/hub")),
            Some(tmp.path().join("data/hub/meerai.db")),
        );
        let hub = boot_hub_runtime(HubBootConfig {
            paths: Some(hub_paths),
            cli_provider: None,
            cli_model: None,
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                ..Default::default()
            },
        })
        .await
        .unwrap();

        assert!(hub.engine.runner().list_workspaces().unwrap().is_empty());

        hub.registry.shutdown_all().await;
        hub.engine.shutdown();
    }

    #[tokio::test]
    async fn agent_and_hub_runtimes_side_by_side_keep_stores_vaults_and_registries_isolated() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("project");
        std::fs::create_dir_all(&ws).unwrap();

        let agent_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Agent,
            Some(tmp.path().join("cfg")),
            Some(tmp.path().join("data")),
            Some(tmp.path().join("data/meerai.db")),
        );
        let hub_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(tmp.path().join("cfg/hub")),
            Some(tmp.path().join("data/hub")),
            Some(tmp.path().join("data/hub/meerai.db")),
        );

        let agent = boot_profile_runtime(ProfileBootConfig {
            profile: RuntimeProfile::Agent,
            paths: Some(agent_paths),
            workspace_root: Some(ws.clone()),
            cli_provider: None,
            cli_model: None,
            cli_mode: None,
            cli_system: String::new(),
            launch_definitions: String::new(),
            agent_model: None,
            shared_routing: None,
            hub_toolset_factory: None,
            studio_toolset_slot: None,
            studio_env_resolver_slot: None,
            studio_network_resolver_slot: None,
            hub_env_resolver_factory: None,
            hub_network_resolver_factory: None,
            hub_secret_values_factory: None,
        })
        .await
        .unwrap();

        let hub = boot_hub_runtime(HubBootConfig {
            paths: Some(hub_paths),
            cli_provider: None,
            cli_model: None,
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                ..Default::default()
            },
        })
        .await
        .unwrap();

        assert_eq!(agent.paths.passphrase_env(), "MEERAI_VAULT_PASSPHRASE");
        assert_eq!(
            hub.profile.paths.passphrase_env(),
            "MEERAI_HUB_VAULT_PASSPHRASE"
        );
        assert_ne!(agent.paths.db_path, hub.profile.paths.db_path);
        assert_ne!(
            agent.host.session_config.root,
            hub.profile.host.session_config.root
        );

        let mut agent_cfg = agent.host.user_settings_snapshot();
        agent_cfg.active_provider = Some("openai".into());
        agent.host.persist_user_settings(&agent_cfg).unwrap();
        assert_eq!(
            hub.profile.host.user_settings_snapshot().active_provider,
            None
        );

        let agent_reg = SessionRegistry::new();
        let opened = SessionOpener::create_session_at(agent.host.as_ref(), &ws)
            .await
            .unwrap();
        let sid = opened.session_id.clone();
        agent_reg.register_opened(opened);
        assert!(agent_reg.has_session(&sid));
        assert!(!hub.registry.has_session(&sid));

        register_project(&hub, &ws);
        let workspaces = hub.engine.runner().list_workspaces().unwrap();
        assert_eq!(workspaces.len(), 1);
        assert!(workspaces[0].orchestrator.is_some());

        agent_reg.shutdown_all().await;
        hub.registry.shutdown_all().await;
        hub.engine.shutdown();
    }

    #[tokio::test]
    async fn run_new_thread_creates_a_distinct_thread() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("project");
        std::fs::create_dir_all(&ws).unwrap();

        let hub_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(tmp.path().join("cfg/hub")),
            Some(tmp.path().join("data/hub")),
            Some(tmp.path().join("data/hub/meerai.db")),
        );
        let hub = boot_hub_runtime(HubBootConfig {
            paths: Some(hub_paths),
            cli_provider: None,
            cli_model: None,
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                ..Default::default()
            },
        })
        .await
        .unwrap();

        register_project(&hub, &ws);
        let runner = hub.engine.runner();
        let overview = runner.list_workspaces().unwrap().remove(0);
        let orch = overview.orchestrator.expect("orchestrator");

        let hub_store = runner.store().hub();
        let before = hub_store.list_agent_threads(&orch.id).unwrap().len();
        for _ in 0..2 {
            runner
                .run_new_thread(&orch.id, "hello".to_string())
                .await
                .unwrap();
        }
        let threads = hub_store.list_agent_threads(&orch.id).unwrap();
        assert!(
            threads.len() >= before + 2,
            "run_new_thread must add a thread each call, got {} (before {before})",
            threads.len()
        );
        let mut keys: Vec<_> = threads
            .iter()
            .filter_map(|t| t.external_thread_key.clone())
            .collect();
        let keyed = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keyed, keys.len(), "every new thread needs a unique key");

        hub.registry.shutdown_all().await;
        hub.engine.shutdown();
    }

    #[tokio::test]
    async fn deleting_a_thread_removes_it_from_the_agent() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("project");
        std::fs::create_dir_all(&ws).unwrap();

        let hub_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(tmp.path().join("cfg/hub")),
            Some(tmp.path().join("data/hub")),
            Some(tmp.path().join("data/hub/meerai.db")),
        );
        let hub = boot_hub_runtime(HubBootConfig {
            paths: Some(hub_paths),
            cli_provider: None,
            cli_model: None,
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                ..Default::default()
            },
        })
        .await
        .unwrap();

        register_project(&hub, &ws);
        let runner = hub.engine.runner();
        let overview = runner.list_workspaces().unwrap().remove(0);
        let orch = overview.orchestrator.expect("orchestrator");
        let hub_store = runner.store().hub();

        let run = runner
            .run_new_thread(&orch.id, "hello".to_string())
            .await
            .unwrap();
        let sid = run.session_id.clone();
        assert!(hub_store.session_owner(&sid).unwrap().is_some());

        runner.delete_thread(&sid).await.unwrap();

        assert!(
            hub_store.session_owner(&sid).unwrap().is_none(),
            "deleted thread must leave the sessions table"
        );
        assert!(
            runner.delete_thread(&sid).await.is_err(),
            "second delete must 404"
        );

        hub.registry.shutdown_all().await;
        hub.engine.shutdown();
    }

    #[tokio::test]
    async fn updating_an_agent_provider_repoints_its_live_thread() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("project");
        std::fs::create_dir_all(&ws).unwrap();

        let hub_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(tmp.path().join("cfg/hub")),
            Some(tmp.path().join("data/hub")),
            Some(tmp.path().join("data/hub/meerai.db")),
        );
        let hub = boot_hub_runtime(HubBootConfig {
            paths: Some(hub_paths),
            cli_provider: None,
            cli_model: None,
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                ..Default::default()
            },
        })
        .await
        .unwrap();

        register_project(&hub, &ws);
        let runner = hub.engine.runner();
        let overview = runner.list_workspaces().unwrap().remove(0);
        let orch = overview.orchestrator.expect("orchestrator");
        runner
            .update_agent(
                &orch.id,
                meerai_hub::UpdateAgentRequest {
                    approval_mode: Some("auto".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();

        let created = runner
            .create_agent(meerai_hub::CreateAgentRequest {
                name: "pin-probe".to_string(),
                workspace: overview.workspace.clone(),
                role: meerai_store::HubAgentRole::Worker,
                provider: Some("openai".to_string()),
                model: Some("gpt-5".to_string()),
                agent_definition: None,
                instructions: None,
                approval_mode: "auto".to_string(),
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

        let opened =
            SessionOpener::create_hub_session(hub.profile.host.as_ref(), &ws, &created.id, 0)
                .await
                .unwrap();
        let sid = opened.session_id.clone();
        assert_eq!(opened.provider, "openai");
        assert_eq!(opened.approval_mode, meerai_policy::ApprovalMode::Auto);
        let missing =
            SessionOpener::open_hub_session(hub.profile.host.as_ref(), &sid, "missing-agent", 0)
                .await;
        assert!(
            missing.is_err(),
            "a missing agent must not open a generic worker"
        );
        hub.registry.register_opened(opened);
        runner
            .store()
            .hub()
            .attach_session_to_agent(sid.as_str(), &created.id, None)
            .unwrap();

        runner
            .update_agent(
                &created.id,
                meerai_hub::UpdateAgentRequest {
                    provider: Some(Some("qwen-cloud".to_string())),
                    model: Some(Some("deepseek-v4.1-flash-1017".to_string())),
                    ..Default::default()
                },
            )
            .unwrap();

        let summary = hub.registry.session_summary(&sid).expect("live session");
        assert_eq!(summary.provider, "qwen-cloud");
        assert_eq!(summary.model, "deepseek-v4.1-flash-1017");

        let _ = orch;
        hub.registry.shutdown_all().await;
        hub.engine.shutdown();
    }

    #[tokio::test]
    async fn hub_runtime_is_workspace_agnostic_at_boot_and_sessions_use_target_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("project");
        std::fs::create_dir_all(&ws).unwrap();
        let canon_ws = canonicalize_workspace(&ws).unwrap();

        let hub_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(tmp.path().join("cfg/hub")),
            Some(tmp.path().join("data/hub")),
            Some(tmp.path().join("data/hub/meerai.db")),
        );
        let hub = boot_hub_runtime(HubBootConfig {
            paths: Some(hub_paths),
            cli_provider: None,
            cli_model: None,
            runtime: HubRuntimeConfig {
                scheduler_enabled: false,
                ..Default::default()
            },
        })
        .await
        .unwrap();

        assert_eq!(
            SessionOpener::workspace_root(hub.profile.host.as_ref()),
            None
        );
        assert!(hub.profile.definitions.agents.is_empty());
        assert!(hub.profile.definitions.skills.is_empty());
        assert!(hub.profile.host.hooks.entries().is_empty());
        assert!(!hub.profile.host.base_system.contains("Workspace root:"));

        let info = SessionOpener::host_info(hub.profile.host.as_ref()).await;
        assert!(info.workspace_root.is_empty());
        assert!(info.git_branch.is_none());
        assert!(info.agents.is_empty());
        assert!(info.skills.is_empty());
        assert!(info.mcp_servers.is_empty());

        let reload = SessionOpener::reload_config(hub.profile.host.as_ref())
            .await
            .unwrap();
        assert!(reload.host_info.workspace_root.is_empty());
        assert!(reload.payload.hooks.is_empty());
        assert!(!reload.payload.system_prompt.contains("Workspace root:"));

        register_project(&hub, &ws);
        let runner = hub.engine.runner();
        let overview = runner.list_workspaces().unwrap().remove(0);
        let orch = overview.orchestrator.expect("orchestrator");
        let opened = SessionOpener::create_hub_session(hub.profile.host.as_ref(), &ws, &orch.id, 0)
            .await
            .unwrap();
        let store = hub.profile.store.as_ref().unwrap();
        let project_root: String = store
            .read(|conn| {
                Ok(conn.query_row(
                    "SELECT project_root FROM sessions WHERE id = ?1",
                    [opened.session_id.as_str()],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(project_root, canon_ws);

        let outcome = SessionOpener::save_custom_provider(
            hub.profile.host.as_ref(),
            meerai_host::HostCustomProviderRequest {
                id: Some("custom-probe".to_string()),
                display_name: "Custom Probe".to_string(),
                adapter: "openai".to_string(),
                base_url: "https://example.invalid/v1".to_string(),
                api_key: None,
                requires_api_key: Some(false),
                model: Some("probe-model".to_string()),
                context_window_tokens: None,
                effort: Some(meerai_common::settings::EffortLevel::High),
                temperature: Some(0.4),
            },
        )
        .await
        .unwrap();
        assert!(outcome.reload.is_none());

        hub.registry.shutdown_all().await;
        hub.engine.shutdown();
    }
}
