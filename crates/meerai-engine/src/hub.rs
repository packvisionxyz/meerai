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

use crate::runtime::{ProfileBootConfig, ProfileRuntime, SharedLocalModels, boot_profile_runtime};

#[derive(Default)]
pub struct HubBootConfig {
    pub paths: Option<RuntimePaths>,
    pub cli_provider: Option<String>,
    pub cli_model: Option<String>,
    pub runtime: HubRuntimeConfig,
    pub local_models: Option<Arc<SharedLocalModels>>,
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
        local_models: cfg.local_models,
        hub_toolset_factory: Some(hub_toolset_factory),
        studio_toolset_slot: None,
        studio_subagent_provider_slot: None,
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
