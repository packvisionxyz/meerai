use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use meerai_store::Store;

use crate::settings::{default_config_dir, default_data_dir};

pub const AGENT_PASSPHRASE_ENV: &str = "MEERAI_VAULT_PASSPHRASE";
pub const HUB_PASSPHRASE_ENV: &str = "MEERAI_HUB_VAULT_PASSPHRASE";
pub const HUB_DB_ENV: &str = "MEERAI_HUB_DB_PATH";
pub const STUDIO_PASSPHRASE_ENV: &str = "MEERAI_STUDIO_VAULT_PASSPHRASE";
pub const STUDIO_DB_ENV: &str = "MEERAI_STUDIO_DB_PATH";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RuntimeProfile {
    #[default]
    Agent,
    Hub,
    Studio,
}

impl RuntimeProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Hub => "hub",
            Self::Studio => "studio",
        }
    }

    pub fn passphrase_env(self) -> &'static str {
        match self {
            Self::Agent => AGENT_PASSPHRASE_ENV,
            Self::Hub => HUB_PASSPHRASE_ENV,
            Self::Studio => STUDIO_PASSPHRASE_ENV,
        }
    }

    pub fn is_workspace_agnostic(self) -> bool {
        matches!(self, Self::Hub | Self::Studio)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimePaths {
    pub profile: RuntimeProfile,
    pub config_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub db_path: Option<PathBuf>,
}

impl RuntimePaths {
    pub fn resolve(profile: RuntimeProfile) -> Self {
        match profile {
            RuntimeProfile::Agent => {
                let config_dir = default_config_dir();
                let data_dir = default_data_dir();
                let db_path = non_empty_env_path("MEERAI_DB_PATH")
                    .or_else(|| data_dir.as_ref().map(|dir| dir.join("meerai.db")));
                Self {
                    profile,
                    config_dir,
                    data_dir,
                    db_path,
                }
            }
            RuntimeProfile::Hub => {
                let config_dir = default_config_dir().map(|dir| dir.join("hub"));
                let data_dir = default_data_dir().map(|dir| dir.join("hub"));
                let db_path = non_empty_env_path(HUB_DB_ENV)
                    .or_else(|| data_dir.as_ref().map(|dir| dir.join("meerai.db")));
                Self {
                    profile,
                    config_dir,
                    data_dir,
                    db_path,
                }
            }
            RuntimeProfile::Studio => {
                let config_dir = default_config_dir().map(|dir| dir.join("studio"));
                let data_dir = default_data_dir().map(|dir| dir.join("studio"));
                let db_path = non_empty_env_path(STUDIO_DB_ENV)
                    .or_else(|| data_dir.as_ref().map(|dir| dir.join("meerai.db")));
                Self {
                    profile,
                    config_dir,
                    data_dir,
                    db_path,
                }
            }
        }
    }

    pub fn for_dirs(
        profile: RuntimeProfile,
        config_dir: Option<PathBuf>,
        data_dir: Option<PathBuf>,
        db_path: Option<PathBuf>,
    ) -> Self {
        let db_path = db_path.or_else(|| data_dir.as_ref().map(|dir| dir.join("meerai.db")));
        Self {
            profile,
            config_dir,
            data_dir,
            db_path,
        }
    }

    pub fn passphrase_env(&self) -> &'static str {
        self.profile.passphrase_env()
    }

    pub fn open_store(&self) -> Result<Store> {
        match self.profile {
            RuntimeProfile::Agent => match self.db_path.as_deref() {
                Some(path) if Store::default_path().ok().as_deref() != Some(path) => {
                    Store::open(path)
                }
                _ => Store::open_default(),
            },
            RuntimeProfile::Hub => {
                let path = self.db_path.as_deref().context(
                    "no hub database path available (set HOME, XDG_DATA_HOME, or MEERAI_HUB_DB_PATH)",
                )?;
                Store::open(path)
            }
            RuntimeProfile::Studio => {
                let path = self.db_path.as_deref().context(
                    "no studio database path available (set HOME, XDG_DATA_HOME, or MEERAI_STUDIO_DB_PATH)",
                )?;
                Store::open(path)
            }
        }
    }

    pub fn sessions_root(&self) -> Option<PathBuf> {
        match self.profile {
            RuntimeProfile::Agent => self.data_dir.as_ref().and_then(|dir| {
                if default_data_dir().as_deref() == Some(dir.as_path())
                    && self.db_path.as_deref() == Store::default_path().ok().as_deref()
                {
                    None
                } else {
                    Some(dir.clone())
                }
            }),
            RuntimeProfile::Hub | RuntimeProfile::Studio => self
                .db_path
                .as_deref()
                .and_then(Path::parent)
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(Path::to_path_buf)
                .or_else(|| self.data_dir.clone()),
        }
    }
}

fn non_empty_env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|val| !val.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_and_hub_profiles_resolve_separate_directories_and_stores() {
        let root = std::env::temp_dir().join(format!(
            "meerai-profile-test-{}-{}",
            std::process::id(),
            crate::settings::default_config_dir()
                .map(|p| p.display().to_string().len())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let agent_cfg = root.join("cfg");
        let agent_data = root.join("data");
        let hub_cfg = agent_cfg.join("hub");
        let hub_data = agent_data.join("hub");

        let agent = RuntimePaths::for_dirs(
            RuntimeProfile::Agent,
            Some(agent_cfg),
            Some(agent_data.clone()),
            Some(agent_data.join("meerai.db")),
        );
        let hub = RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(hub_cfg),
            Some(hub_data.clone()),
            Some(hub_data.join("meerai.db")),
        );

        assert_ne!(agent.config_dir, hub.config_dir);
        assert_ne!(agent.data_dir, hub.data_dir);
        assert_ne!(agent.db_path, hub.db_path);
        assert_ne!(agent.passphrase_env(), hub.passphrase_env());

        let agent_store = agent.open_store().unwrap();
        let hub_store = hub.open_store().unwrap();
        let agent_settings = crate::settings::AppSettings {
            active_provider: Some("openai".to_string()),
            ..Default::default()
        };
        crate::settings::save_user_settings(&agent_store, &agent_settings).unwrap();

        let hub_loaded = crate::settings::load_user_settings(&hub_store).unwrap();
        assert_eq!(hub_loaded.active_provider, None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hub_profile_requires_explicit_or_resolved_db_path() {
        let hub = RuntimePaths::for_dirs(RuntimeProfile::Hub, None, None, None);
        assert!(hub.open_store().is_err());
    }

    #[test]
    fn studio_profile_is_isolated_and_requires_db_path() {
        let root =
            std::env::temp_dir().join(format!("meerai-studio-profile-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let agent = RuntimePaths::for_dirs(
            RuntimeProfile::Agent,
            Some(root.join("cfg")),
            Some(root.join("data")),
            Some(root.join("data/meerai.db")),
        );
        let hub = RuntimePaths::for_dirs(
            RuntimeProfile::Hub,
            Some(root.join("cfg/hub")),
            Some(root.join("data/hub")),
            Some(root.join("data/hub/meerai.db")),
        );
        let studio = RuntimePaths::for_dirs(
            RuntimeProfile::Studio,
            Some(root.join("cfg/studio")),
            Some(root.join("data/studio")),
            Some(root.join("data/studio/meerai.db")),
        );

        assert_ne!(agent.config_dir, studio.config_dir);
        assert_ne!(hub.config_dir, studio.config_dir);
        assert_ne!(agent.data_dir, studio.data_dir);
        assert_ne!(hub.data_dir, studio.data_dir);
        assert_ne!(agent.db_path, studio.db_path);
        assert_ne!(hub.db_path, studio.db_path);
        assert_ne!(agent.passphrase_env(), studio.passphrase_env());
        assert_ne!(hub.passphrase_env(), studio.passphrase_env());
        assert_eq!(studio.passphrase_env(), STUDIO_PASSPHRASE_ENV);
        assert!(RuntimeProfile::Studio.is_workspace_agnostic());
        assert!(RuntimeProfile::Hub.is_workspace_agnostic());
        assert!(!RuntimeProfile::Agent.is_workspace_agnostic());

        let studio_no_db = RuntimePaths::for_dirs(RuntimeProfile::Studio, None, None, None);
        assert!(studio_no_db.open_store().is_err());

        let agent_store = agent.open_store().unwrap();
        let studio_store = studio.open_store().unwrap();
        crate::settings::save_user_settings(
            &agent_store,
            &crate::settings::AppSettings {
                active_provider: Some("openai".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            crate::settings::load_user_settings(&studio_store)
                .unwrap()
                .active_provider,
            None
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
