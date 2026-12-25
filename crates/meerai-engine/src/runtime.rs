use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use anyhow::Result;
use meerai_agents::HookEngine;
use meerai_common::definitions::DefinitionCatalog;
use meerai_common::hooks::load_hooks_for_run;
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::providers::{
    ProviderCatalog, RuntimeProviderState, canonical_provider_id, first_configured_provider,
    resolve_credential,
};
use meerai_common::secrets::{Credential, MemorySecretStore, SecretStore};
use meerai_common::settings::{
    AppSettings, find_project_root, load_project_settings, load_user_settings,
    merge_project_settings,
};
use meerai_policy::ApprovalMode;
use meerai_providers::secrets::secret_store_for_store;
use meerai_session::SessionConfig;
use meerai_store::Store;
use meerai_tools::detect_execution_world;
use meerai_tools::search_as_code::ScriptRuntime;

use crate::host::{
    FALLBACK_PROVIDER, HubEnvResolverFactory, HubNetworkResolverFactory, HubSecretValuesFactory,
    HubToolsetFactory, SessionHost, StudioToolsetSlot, non_empty_env, pick_model,
    resolve_approval_mode,
};
use crate::streamer::ProviderStreamer;
use crate::toolsets::load_definitions_for_paths;

pub struct ProfileBootConfig {
    pub profile: RuntimeProfile,
    pub paths: Option<RuntimePaths>,
    pub workspace_root: Option<PathBuf>,
    pub cli_provider: Option<String>,
    pub cli_model: Option<String>,
    pub cli_mode: Option<String>,
    pub cli_system: String,
    pub launch_definitions: String,
    pub agent_model: Option<String>,
    pub shared_routing: Option<Arc<meerai_agents::RoutingCoordinator>>,
    pub hub_toolset_factory: Option<HubToolsetFactory>,
    pub studio_toolset_slot: Option<StudioToolsetSlot>,
    pub studio_env_resolver_slot: Option<crate::host::StudioEnvResolverSlot>,
    pub studio_network_resolver_slot: Option<crate::host::StudioNetworkResolverSlot>,
    pub hub_env_resolver_factory: Option<HubEnvResolverFactory>,
    pub hub_network_resolver_factory: Option<HubNetworkResolverFactory>,
    pub hub_secret_values_factory: Option<HubSecretValuesFactory>,
}

pub struct ProfileRuntime {
    pub paths: RuntimePaths,
    pub store: Option<Store>,
    pub secrets: Arc<dyn SecretStore>,
    pub user_settings: AppSettings,
    pub settings: AppSettings,
    pub runtime: Arc<RwLock<RuntimeProviderState>>,
    pub definitions: DefinitionCatalog,
    pub active_provider: String,
    pub active_model: String,
    pub approval_mode: ApprovalMode,
    pub warnings: Vec<String>,
    pub host: Arc<SessionHost>,
}

pub fn open_profile_store_and_secrets(
    paths: &RuntimePaths,
) -> Result<(Option<Store>, Arc<dyn SecretStore>)> {
    if paths.profile == RuntimeProfile::Agent
        && paths.data_dir.is_none()
        && std::env::var_os("MEERAI_DB_PATH").is_none()
    {
        return Ok((None, Arc::new(MemorySecretStore::new())));
    }
    let store = paths.open_store()?;
    let secrets = secret_store_for_store(store.clone(), paths.passphrase_env());
    Ok((Some(store), secrets))
}

pub async fn boot_profile_runtime(cfg: ProfileBootConfig) -> Result<ProfileRuntime> {
    let paths = cfg
        .paths
        .unwrap_or_else(|| RuntimePaths::resolve(cfg.profile));
    let project_workspace = (!cfg.profile.is_workspace_agnostic())
        .then_some(cfg.workspace_root.as_deref())
        .flatten();
    let project_root = project_workspace.map(find_project_root);
    let mut warnings = Vec::new();

    let (store, secrets) = open_profile_store_and_secrets(&paths)?;
    let mut user_settings = store
        .as_ref()
        .and_then(|s| load_user_settings(s).ok())
        .unwrap_or_default();

    let mut settings = user_settings.clone();
    if let Some(project_root) = project_root.as_deref() {
        let project_settings_path = project_root.join(".meerai").join("settings.yml");
        match load_project_settings(project_root) {
            Ok(Some(project)) => {
                let (merged, project_warnings) =
                    merge_project_settings(user_settings.clone(), project);
                warnings.extend(project_warnings);
                settings = merged;
            }
            Ok(None) => {}
            Err(err) => warnings.push(format!(
                "ignoring project settings ({}): {err:#}",
                project_settings_path.display()
            )),
        }
    }

    let (mut catalog, catalog_warnings) = ProviderCatalog::load_for_profile_checked(&paths);
    warnings.extend(catalog_warnings);
    catalog.apply_settings(&settings);

    let definitions = match project_root.as_deref() {
        Some(project_root) => {
            let loaded = load_definitions_for_paths(&paths, project_root);
            warnings.extend(loaded.warnings.clone());
            loaded
        }
        None => DefinitionCatalog::default(),
    };

    let (provider_env_key, model_env_key) = match paths.profile {
        RuntimeProfile::Agent => ("MEERAI_PROVIDER", "MEERAI_MODEL"),
        RuntimeProfile::Hub => ("MEERAI_HUB_PROVIDER", "MEERAI_HUB_MODEL"),
        RuntimeProfile::Studio => ("MEERAI_STUDIO_PROVIDER", "MEERAI_STUDIO_MODEL"),
    };
    let env_provider = non_empty_env(provider_env_key);
    let active_provider = cfg
        .cli_provider
        .or(env_provider)
        .or_else(|| settings.active_provider.clone())
        .or_else(|| first_configured_provider(&catalog, secrets.as_ref()))
        .map(|p| canonical_provider_id(&p))
        .unwrap_or_else(|| FALLBACK_PROVIDER.to_string());

    let env_model = non_empty_env(model_env_key);
    let active_model = pick_model(
        cfg.cli_model.as_deref(),
        env_model.as_deref(),
        cfg.agent_model.as_deref(),
        settings.active_model.as_deref(),
    )
    .or_else(|| {
        settings
            .provider_model(&active_provider)
            .map(str::to_string)
    })
    .or_else(|| catalog.default_model_for_provider(&active_provider))
    .unwrap_or_default();

    settings.active_provider = Some(active_provider.clone());
    settings.active_model = (!active_model.trim().is_empty()).then(|| active_model.clone());
    user_settings.active_provider = Some(active_provider.clone());
    user_settings.active_model = (!active_model.trim().is_empty()).then(|| active_model.clone());

    let sensitive_env_vars = catalog.sensitive_env_vars();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings, catalog,
    )));
    if let Ok(mut rt) = runtime.write() {
        let plan_usage = {
            let provider = rt.active_provider_info();
            matches!(
                resolve_credential(&provider, secrets.as_ref())
                    .ok()
                    .flatten(),
                Some(Credential::OAuth(_))
            )
        };
        rt.plan_usage = plan_usage;
    }

    let approval_mode =
        resolve_approval_mode(cfg.cli_mode.as_deref(), settings.approval_mode.as_deref())?;
    let execution_world = detect_execution_world(true).await;
    if let Some(warning) = execution_world.warning() {
        warnings.push(warning.to_string());
    }
    let script_runtime = ScriptRuntime::detect_async().await;

    let base_system = if let (Some(workspace), Some(project_root)) =
        (project_workspace, project_root.as_deref())
    {
        let memory_bytes = settings
            .context
            .as_ref()
            .and_then(|context| context.memory_prompt_bytes)
            .unwrap_or(meerai_store::DEFAULT_MEMORY_PROMPT_BYTES as u64)
            as usize;
        let memory_block = store
            .as_ref()
            .and_then(|s| meerai_agents::load_memory_prompt(s, project_root, memory_bytes));
        meerai_agents::prompt::compose_system_prompt_with_memory(
            &cfg.cli_system,
            workspace,
            memory_block.as_deref(),
        )
        .await
    } else {
        meerai_agents::prompt::BASE_SYSTEM_PROMPT.to_string()
    };
    let base_system = meerai_agents::prompt::append_script_guidance(
        base_system,
        script_runtime.map(ScriptRuntime::program),
    );

    let hooks_enabled = settings
        .hooks
        .as_ref()
        .and_then(|hooks| hooks.enabled)
        .unwrap_or(true);
    let hooks = if hooks_enabled && let Some(project_root) = project_root.as_deref() {
        let (entries, hook_warnings) = load_hooks_for_run(
            paths.config_dir.as_deref(),
            project_root,
            settings.hooks.as_ref(),
        );
        warnings.extend(hook_warnings);
        Arc::new(HookEngine::new(entries))
    } else {
        Arc::new(HookEngine::default())
    };

    let host_workspace_root = if cfg.profile.is_workspace_agnostic() {
        PathBuf::new()
    } else {
        cfg.workspace_root.unwrap_or_default()
    };
    let session_config = match paths.sessions_root() {
        Some(root) => SessionConfig::with_root(root, host_workspace_root.clone()),
        None => SessionConfig::new(host_workspace_root.clone()),
    };

    let mut host_settings = settings.clone();
    host_settings.external_dirs.clear();
    let host = Arc::new(SessionHost {
        paths: paths.clone(),
        workspace_root: host_workspace_root,
        session_config,
        runtime: runtime.clone(),
        secrets: secrets.clone(),
        settings: host_settings,
        user_settings: Mutex::new(user_settings.clone()),
        streamer: Arc::new(ProviderStreamer::new(
            runtime.clone(),
            secrets.clone(),
            active_provider.clone(),
        )),
        approval_mode,
        execution_world,
        sensitive_env_vars,
        hooks,
        custom_agents: definitions.agents.clone(),
        skill_catalog: Arc::new(definitions.skills.clone()),
        base_system,
        launch_system: cfg.cli_system,
        launch_definitions: cfg.launch_definitions,
        script_runtime,
        default_provider: active_provider.clone(),
        default_model: active_model.clone(),
        mcp: Arc::new(tokio::sync::Mutex::new(BTreeMap::new())),
        mcp_runtime: Default::default(),
        shared_routing: cfg.shared_routing,
        hub_toolset_factory: cfg.hub_toolset_factory,
        studio_toolset_slot: cfg.studio_toolset_slot,
        studio_env_resolver_slot: cfg.studio_env_resolver_slot,
        studio_network_resolver_slot: cfg.studio_network_resolver_slot,
        hub_env_resolver_factory: cfg.hub_env_resolver_factory,
        hub_network_resolver_factory: cfg.hub_network_resolver_factory,
        hub_secret_values_factory: cfg.hub_secret_values_factory,
        llama_server: Arc::new(meerai_providers::llama_server::LlamaServerManager::default()),
        hf_download: Arc::new(meerai_providers::hf_download::HfDownloadManager::default()),
        probed_load_states: Mutex::new(std::collections::HashMap::new()),
    });

    Ok(ProfileRuntime {
        paths,
        store,
        secrets,
        user_settings,
        settings,
        runtime,
        definitions,
        active_provider,
        active_model,
        approval_mode,
        warnings,
        host,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn booting_agent_and_hub_profiles_keeps_stores_and_secrets_isolated() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("cfg/hub")).unwrap();
        std::fs::write(
            tmp.path().join("cfg/hub/config.yml"),
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:7890",
        )
        .unwrap();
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
            workspace_root: Some(tmp.path().to_path_buf()),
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

        let hub = boot_profile_runtime(ProfileBootConfig {
            profile: RuntimeProfile::Hub,
            paths: Some(hub_paths),
            workspace_root: None,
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

        assert_ne!(agent.host.session_config.root, hub.host.session_config.root);
        use meerai_common::llm_network::LlmNetwork;
        assert_eq!(
            agent.runtime.read().unwrap().catalog.llm_network(),
            &LlmNetwork::Default
        );
        assert!(matches!(
            hub.runtime.read().unwrap().catalog.llm_network(),
            LlmNetwork::RequireProxy {
                profile: RuntimeProfile::Hub,
                ..
            }
        ));
        let mut agent_cfg = agent.host.user_settings_snapshot();
        agent_cfg.active_provider = Some("openai".to_string());
        agent.host.persist_user_settings(&agent_cfg).unwrap();

        assert_eq!(hub.host.user_settings_snapshot().active_provider, None);
    }
}
