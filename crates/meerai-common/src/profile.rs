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
