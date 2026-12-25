use std::sync::Arc;

use anyhow::{Context, Result};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_studio::{StudioEngine, StudioEngineConfig};

use crate::runtime::{ProfileBootConfig, ProfileRuntime, boot_profile_runtime};

#[derive(Default)]
pub struct StudioBootConfig {
    pub paths: Option<RuntimePaths>,
    pub cli_provider: Option<String>,
    pub cli_model: Option<String>,
}

pub struct StudioRuntime {
    pub profile: ProfileRuntime,
    pub registry: Arc<SessionRegistry>,
    pub engine: StudioEngine,
}

pub async fn boot_studio_runtime(cfg: StudioBootConfig) -> Result<StudioRuntime> {
    let paths = cfg
        .paths
        .unwrap_or_else(|| RuntimePaths::resolve(RuntimeProfile::Studio));

    let profile = boot_profile_runtime(ProfileBootConfig {
        profile: RuntimeProfile::Studio,
        paths: Some(paths),
        workspace_root: None,
        cli_provider: cfg.cli_provider,
        cli_model: cfg.cli_model,
        cli_mode: None,
        cli_system: String::new(),
        launch_definitions: String::new(),
        agent_model: None,
        shared_routing: None,
        hub_toolset_factory: None,
        hub_env_resolver_factory: None,
        hub_network_resolver_factory: None,
        hub_secret_values_factory: None,
    })
    .await?;

    let store = profile
        .store
        .clone()
        .context("studio runtime requires an initialized SQLite store")?;

    let registry = SessionRegistry::new();
    let engine = StudioEngine::new(
        StudioEngineConfig {
            config_dir: profile.paths.config_dir.clone(),
            data_dir: profile.paths.data_dir.clone(),
        },
        store,
        Arc::clone(&profile.host) as Arc<dyn SessionOpener>,
        Arc::clone(&registry),
        Arc::clone(&profile.secrets),
    )
    .map_err(|err| anyhow::anyhow!("{err}"))?;

    Ok(StudioRuntime {
        profile,
        registry,
        engine,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_common::profile::STUDIO_PASSPHRASE_ENV;

    #[tokio::test]
    async fn booting_studio_isolates_store_vault_and_ignores_launch_dir_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let launch_dir = tmp.path().join("workspace");
        std::fs::create_dir_all(launch_dir.join(".meerai")).unwrap();
        std::fs::write(
            launch_dir.join(".meerai/settings.yml"),
            "active_provider: anthropic\nactive_model: bad-model\n",
        )
        .unwrap();

        let agent_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Agent,
            Some(tmp.path().join("cfg")),
            Some(tmp.path().join("data")),
            Some(tmp.path().join("data/meerai.db")),
        );
        let studio_paths = RuntimePaths::for_dirs(
            RuntimeProfile::Studio,
            Some(tmp.path().join("cfg/studio")),
            Some(tmp.path().join("data/studio")),
            Some(tmp.path().join("data/studio/meerai.db")),
        );

        let agent = boot_profile_runtime(ProfileBootConfig {
            profile: RuntimeProfile::Agent,
            paths: Some(agent_paths),
            workspace_root: Some(launch_dir),
            cli_provider: None,
            cli_model: None,
            cli_mode: None,
            cli_system: String::new(),
            launch_definitions: String::new(),
            agent_model: None,
            shared_routing: None,
            hub_toolset_factory: None,
            hub_env_resolver_factory: None,
            hub_network_resolver_factory: None,
            hub_secret_values_factory: None,
        })
        .await
        .unwrap();
        let mut agent_cfg = agent.host.user_settings_snapshot();
        agent_cfg.active_provider = Some("openai".to_string());
        agent.host.persist_user_settings(&agent_cfg).unwrap();

        let studio = boot_studio_runtime(StudioBootConfig {
            paths: Some(studio_paths.clone()),
            cli_provider: None,
            cli_model: None,
        })
        .await
        .unwrap();

        assert_eq!(agent.paths.passphrase_env(), "MEERAI_VAULT_PASSPHRASE");
        assert_eq!(studio.profile.paths.passphrase_env(), STUDIO_PASSPHRASE_ENV);
        assert_ne!(agent.paths.db_path, studio.profile.paths.db_path);
        assert_ne!(
            agent.host.session_config.root,
            studio.profile.host.session_config.root
        );
        assert!(studio.profile.host.workspace_root.as_os_str().is_empty());
        assert_eq!(
            studio.profile.host.user_settings_snapshot().active_provider,
            None
        );
        assert!(meerai_core::redact::is_sensitive_env_with(
            STUDIO_PASSPHRASE_ENV,
            &[]
        ));

        let secret_rows: i64 = studio
            .engine
            .store()
            .read(|conn| {
                conn.query_row("SELECT COUNT(*) FROM vault_secrets", [], |row| row.get(0))
                    .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(secret_rows, 0);

        let version: i64 = studio
            .engine
            .store()
            .read(|conn| {
                conn.pragma_query_value(None, "user_version", |row| row.get(0))
                    .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(version, 21);
    }
}
