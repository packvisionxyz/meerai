use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::profile::{RuntimePaths, RuntimeProfile};

const FILE_NAME: &str = "config.yml";

#[derive(Debug)]
pub struct InferenceBlocked {
    pub profile: RuntimeProfile,
    pub provider: String,
    pub reason: &'static str,
}

impl fmt::Display for InferenceBlocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} provider '{}' inference blocked: {}",
            self.profile.label(),
            self.provider,
            self.reason
        )
    }
}

impl std::error::Error for InferenceBlocked {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WireGuardSource {
    Vault,
    File(PathBuf),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LlmNetwork {
    Default,
    RequireProxy {
        profile: RuntimeProfile,
        proxy: LoopbackProxy,
    },
    WireGuard {
        profile: RuntimeProfile,
        source: WireGuardSource,
    },
    Blocked {
        profile: RuntimeProfile,
        reason: &'static str,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoopbackProxy(SocketAddr);

impl fmt::Display for LoopbackProxy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    #[serde(default)]
    llm_network: Option<NetworkConfig>,
}

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum NetworkConfig {
    RequireProxy {
        proxy: String,
    },
    #[serde(rename = "wireguard")]
    WireGuard {
        #[serde(default)]
        config: Option<String>,
    },
}

fn resolve_config_path(config_dir: Option<&Path>, raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed == "~" {
        return None;
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        return meerai_core::env::home_dir().map(|home| home.join(rest));
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        Some(path.to_path_buf())
    } else {
        config_dir.map(|dir| dir.join(path))
    }
}

fn is_readable_file(path: &Path) -> bool {
    matches!(
        fs::symlink_metadata(path),
        Ok(meta) if meta.is_file() || (meta.is_symlink() && path.is_file())
    )
}

impl LlmNetwork {
    pub fn load(paths: &RuntimePaths) -> Self {
        let Some(dir) = &paths.config_dir else {
            return Self::Default;
        };
        let path = dir.join(FILE_NAME);
        let unreadable = Self::Blocked {
            profile: paths.profile,
            reason: "cannot read config.yml",
        };
        match fs::symlink_metadata(&path) {
            Err(err) if err.kind() == ErrorKind::NotFound => return Self::Default,
            Ok(meta) if meta.is_file() || (meta.is_symlink() && path.is_file()) => {}
            _ => return unreadable,
        }
        let Ok(raw) = fs::read_to_string(path) else {
            return unreadable;
        };
        let policy = Self::parse(paths.profile, Some(dir.as_path()), &raw);
        if let Self::WireGuard {
            profile,
            source: WireGuardSource::File(ref conf_path),
        } = policy
            && !is_readable_file(conf_path)
        {
            return Self::Blocked {
                profile,
                reason: "cannot read WireGuard config file in config.yml",
            };
        }
        policy
    }

    fn parse(profile: RuntimeProfile, config_dir: Option<&Path>, raw: &str) -> Self {
        let invalid = || Self::Blocked {
            profile,
            reason: "invalid config.yml, expected llm_network with mode require_proxy or wireguard",
        };
        let Ok(value) = serde_yaml::from_str::<serde_yaml::Value>(raw) else {
            return invalid();
        };
        let fields = match value {
            serde_yaml::Value::Null => return Self::Default,
            serde_yaml::Value::Mapping(fields) => fields,
            _ => return invalid(),
        };
        if fields
            .get(serde_yaml::Value::String("llm_network".into()))
            .is_some_and(serde_yaml::Value::is_null)
        {
            return invalid();
        }
        let Ok(ConfigFile { llm_network }) =
            ConfigFile::deserialize(serde_yaml::Value::Mapping(fields))
        else {
            return invalid();
        };
        let Some(network) = llm_network else {
            return Self::Default;
        };
        let proxy = match network {
            NetworkConfig::WireGuard { config: None } => {
                return Self::WireGuard {
                    profile,
                    source: WireGuardSource::Vault,
                };
            }
            NetworkConfig::WireGuard { config: Some(raw) } => {
                return match resolve_config_path(config_dir, &raw) {
                    Some(path) => Self::WireGuard {
                        profile,
                        source: WireGuardSource::File(path),
                    },
                    None => Self::Blocked {
                        profile,
                        reason: "invalid config path in config.yml",
                    },
                };
            }
            NetworkConfig::RequireProxy { proxy } => proxy,
        };
        if !proxy.contains('%')
            && let Ok(addr) = proxy.parse::<SocketAddr>()
            && addr.ip().is_loopback()
            && addr.port() != 0
        {
            return Self::RequireProxy {
                profile,
                proxy: LoopbackProxy(addr),
            };
        }
        Self::Blocked {
            profile,
            reason: "invalid proxy in config.yml, expected a loopback IP and a nonzero port",
        }
    }
}
