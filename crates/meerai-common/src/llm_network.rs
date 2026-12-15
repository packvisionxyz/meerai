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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderCatalog;
    use crate::settings::user_providers_path;

    #[test]
    fn accepts_only_literal_loopback_addresses_and_nonzero_ports() {
        for raw in ["", "# comment\n", "{}\n"] {
            assert_eq!(
                LlmNetwork::parse(RuntimeProfile::Agent, None, raw),
                LlmNetwork::Default,
                "{raw}"
            );
        }
        for address in ["127.0.0.1:7890", "127.0.0.2:1", "[::1]:65535"] {
            let raw = format!("llm_network:\n  mode: require_proxy\n  proxy: '{address}'");
            let LlmNetwork::RequireProxy { profile, proxy } =
                LlmNetwork::parse(RuntimeProfile::Hub, None, &raw)
            else {
                panic!("expected a loopback proxy for {address}");
            };
            assert_eq!(profile, RuntimeProfile::Hub);
            assert_eq!(proxy.to_string(), address);
        }
        for address in [
            "localhost:7890",
            "http://127.0.0.1:7890",
            "user:secret@127.0.0.1:7890",
            "127.0.0.1:7890/path",
            "127.0.0.1:0",
            "127.0.0.1:65536",
            "0.0.0.0:7890",
            "192.168.1.1:7890",
            "[::]:7890",
            "[::1%0]:7890",
            "[::1%2]:7890",
        ] {
            let raw = format!("llm_network:\n  mode: require_proxy\n  proxy: '{address}'");
            assert!(
                matches!(
                    LlmNetwork::parse(RuntimeProfile::Agent, None, &raw),
                    LlmNetwork::Blocked { .. }
                ),
                "{address}"
            );
        }
    }

    #[test]
    fn missing_duplicate_and_unknown_fields_block_inference() {
        for raw in [
            "invalid: [",
            "[require_proxy, '127.0.0.1:1']",
            "llm_network:",
            "llm_network: null",
            "other_key: 1",
            "llm_network:\n  mode: require_proxy",
            "llm_network:\n  proxy: 127.0.0.1:1",
            "llm_network:\n  mode: default\n  proxy: 127.0.0.1:1",
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:1\n  allow_direct: true",
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:1\n  proxy: 127.0.0.1:2",
            "llm_network:\n  mode: require_proxy\n  mode: require_proxy\n  proxy: 127.0.0.1:1",
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:1\nllm_network:\n  mode: wireguard",
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:1\n---\nllm_network:\n  mode: wireguard",
            "llm_network:\n  mode: wire_guard",
            "llm_network:\n  mode: wireguard\n  proxy: 127.0.0.1:1",
            "llm_network:\n  mode: wireguard\n  allow_direct: true",
            "llm_network:\n  mode: wireguard\n  mode: wireguard",
            "llm_network:\n  mode: wireguard\n---\n{}",
            "llm_network:\n  mode: wireguard\n  config: ''",
            "llm_network:\n  mode: wireguard\n  config: '   '",
            "llm_network:\n  mode: wireguard\n  config: '~'",
            "llm_network:\n  mode: wireguard\n  config: \"bad\\0.conf\"",
        ] {
            assert!(
                matches!(
                    LlmNetwork::parse(RuntimeProfile::Hub, None, raw),
                    LlmNetwork::Blocked {
                        profile: RuntimeProfile::Hub,
                        ..
                    }
                ),
                "{raw}"
            );
        }
    }

    #[test]
    fn profiles_load_independent_policies_even_when_the_provider_catalog_is_invalid() {
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("meerai-llm-network-{}-{id}", std::process::id()));
        let hub_dir = root.join("hub");
        let project_dir = root.join(".meerai");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&hub_dir).unwrap();
        fs::create_dir(&project_dir).unwrap();
        let agent = RuntimePaths::for_dirs(RuntimeProfile::Agent, Some(root.clone()), None, None);
        let hub = RuntimePaths::for_dirs(RuntimeProfile::Hub, Some(hub_dir.clone()), None, None);
        fs::write(
            project_dir.join(FILE_NAME),
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:3",
        )
        .unwrap();
        assert_eq!(LlmNetwork::load(&agent), LlmNetwork::Default);
        let file = root.join(FILE_NAME);
        fs::write(
            &file,
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:1",
        )
        .unwrap();
        fs::write(user_providers_path(&root), "providers: [").unwrap();
        let (catalog, warnings) = ProviderCatalog::load_for_profile_checked(&agent);
        assert_eq!(warnings.len(), 1);
        assert!(matches!(
            catalog.llm_network(),
            LlmNetwork::RequireProxy {
                profile: RuntimeProfile::Agent,
                ..
            }
        ));
        assert_eq!(LlmNetwork::load(&hub), LlmNetwork::Default);
        fs::write(
            hub_dir.join(FILE_NAME),
            "llm_network:\n  mode: require_proxy\n  proxy: user:secret@127.0.0.1:2",
        )
        .unwrap();
        let (hub_catalog, warnings) = ProviderCatalog::load_for_profile_checked(&hub);
        assert!(matches!(
            hub_catalog.llm_network(),
            LlmNetwork::Blocked {
                profile: RuntimeProfile::Hub,
                ..
            }
        ));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("config.yml"));
        assert!(!warnings[0].contains("secret"));
        fs::write(
            &file,
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:2",
        )
        .unwrap();
        assert_ne!(catalog.llm_network(), &LlmNetwork::load(&agent));
        fs::remove_file(&file).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("missing"), &file).unwrap();
            assert!(matches!(
                LlmNetwork::load(&agent),
                LlmNetwork::Blocked { .. }
            ));
            fs::remove_file(&file).unwrap();
        }
        fs::create_dir(&file).unwrap();
        assert!(matches!(
            LlmNetwork::load(&agent),
            LlmNetwork::Blocked { .. }
        ));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn wireguard_mode_supports_vault_or_config_file_and_keeps_profiles_isolated() {
        for profile in [RuntimeProfile::Agent, RuntimeProfile::Hub] {
            assert_eq!(
                LlmNetwork::parse(profile, None, "llm_network:\n  mode: wireguard\n"),
                LlmNetwork::WireGuard {
                    profile,
                    source: WireGuardSource::Vault,
                }
            );
        }
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("meerai-wg-network-{}-{id}", std::process::id()));
        let hub_dir = root.join("hub");
        fs::create_dir_all(&hub_dir).unwrap();
        let agent = RuntimePaths::for_dirs(RuntimeProfile::Agent, Some(root.clone()), None, None);
        let hub = RuntimePaths::for_dirs(RuntimeProfile::Hub, Some(hub_dir.clone()), None, None);

        fs::write(root.join(FILE_NAME), "llm_network:\n  mode: wireguard\n").unwrap();
        assert_eq!(
            LlmNetwork::load(&agent),
            LlmNetwork::WireGuard {
                profile: RuntimeProfile::Agent,
                source: WireGuardSource::Vault,
            }
        );

        let conf = root.join("client.conf");
        fs::write(&conf, "[Interface]\n").unwrap();
        fs::write(
            root.join(FILE_NAME),
            "llm_network:\n  mode: wireguard\n  config: client.conf\n",
        )
        .unwrap();
        assert_eq!(
            LlmNetwork::load(&agent),
            LlmNetwork::WireGuard {
                profile: RuntimeProfile::Agent,
                source: WireGuardSource::File(conf.clone()),
            }
        );

        let abs_yaml = format!(
            "llm_network:\n  mode: wireguard\n  config: {}\n",
            conf.display()
        );
        assert_eq!(
            LlmNetwork::parse(RuntimeProfile::Hub, Some(&hub_dir), &abs_yaml),
            LlmNetwork::WireGuard {
                profile: RuntimeProfile::Hub,
                source: WireGuardSource::File(conf.clone()),
            }
        );

        if let Some(home) = meerai_core::env::home_dir() {
            assert_eq!(
                LlmNetwork::parse(
                    RuntimeProfile::Agent,
                    Some(&root),
                    "llm_network:\n  mode: wireguard\n  config: ~/wg/client.conf\n",
                ),
                LlmNetwork::WireGuard {
                    profile: RuntimeProfile::Agent,
                    source: WireGuardSource::File(home.join("wg/client.conf")),
                }
            );
        }

        fs::write(
            root.join(FILE_NAME),
            "llm_network:\n  mode: wireguard\n  config: missing.conf\n",
        )
        .unwrap();
        assert!(matches!(
            LlmNetwork::load(&agent),
            LlmNetwork::Blocked {
                profile: RuntimeProfile::Agent,
                ..
            }
        ));

        let dir_conf = root.join("dir.conf");
        fs::create_dir(&dir_conf).unwrap();
        fs::write(
            root.join(FILE_NAME),
            "llm_network:\n  mode: wireguard\n  config: dir.conf\n",
        )
        .unwrap();
        assert!(matches!(
            LlmNetwork::load(&agent),
            LlmNetwork::Blocked { .. }
        ));

        #[cfg(unix)]
        {
            let link_conf = root.join("link.conf");
            std::os::unix::fs::symlink(root.join("no-such.conf"), &link_conf).unwrap();
            fs::write(
                root.join(FILE_NAME),
                "llm_network:\n  mode: wireguard\n  config: link.conf\n",
            )
            .unwrap();
            assert!(matches!(
                LlmNetwork::load(&agent),
                LlmNetwork::Blocked { .. }
            ));
        }

        assert_eq!(LlmNetwork::load(&hub), LlmNetwork::Default);
        fs::write(
            hub_dir.join(FILE_NAME),
            "llm_network:\n  mode: require_proxy\n  proxy: 127.0.0.1:7890\n",
        )
        .unwrap();
        assert!(matches!(
            LlmNetwork::load(&hub),
            LlmNetwork::RequireProxy {
                profile: RuntimeProfile::Hub,
                ..
            }
        ));
        fs::remove_dir_all(root).unwrap();
    }
}
