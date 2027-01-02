use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

pub const LOCAL_MODELS_CONFIG_FILE: &str = "local-models.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalServerRunState {
    #[default]
    Stopped,
    Starting,
    RunningManaged,
    RunningExternal,
    Failed,
}

impl LocalServerRunState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::RunningManaged => "running_managed",
            Self::RunningExternal => "running_external",
            Self::Failed => "failed",
        }
    }

    pub fn is_running(self) -> bool {
        matches!(self, Self::RunningManaged | Self::RunningExternal)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalModelBackend {
    #[default]
    LlamaCpp,
    Mlx,
    Ollama,
}

impl LocalModelBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LlamaCpp => "llama_cpp",
            Self::Mlx => "mlx",
            Self::Ollama => "ollama",
        }
    }
}

pub fn loopback_bind_target_for(
    label: &str,
    url_label: &str,
    base_url: Option<&str>,
    default_url: &str,
    default_port: u16,
) -> Result<(String, u16)> {
    let raw = base_url
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default_url);
    let parsed = url::Url::parse(raw)
        .map_err(|err| anyhow::anyhow!("Invalid {url_label} base URL '{raw}': {err}"))?;
    if parsed.scheme() != "http" {
        bail!("Managed {label} requires an http:// loopback base URL");
    }
    let Some(host_str) = parsed.host_str() else {
        bail!("Managed {label} base URL is missing a host");
    };
    if !crate::llama_cpp::is_loopback_host(host_str) {
        bail!("Managed {label} only binds to loopback hosts (127.0.0.1, localhost, ::1)");
    }
    let port = parsed.port().unwrap_or(default_port);
    let host = host_str.trim_matches(|c| c == '[' || c == ']').to_string();
    Ok((host, port))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SharedLocalModelsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llama_cpp_base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llama_cpp_cache_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mlx_base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mlx_options: Option<crate::mlx::MlxServerOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf_download_dir: Option<String>,
}

pub fn local_models_config_path(config_dir: &Path) -> PathBuf {
    config_dir.join(LOCAL_MODELS_CONFIG_FILE)
}

pub fn load_shared_local_models_config(config_dir: &Path) -> SharedLocalModelsConfig {
    let path = local_models_config_path(config_dir);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return SharedLocalModelsConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_shared_local_models_config(
    config_dir: &Path,
    cfg: &SharedLocalModelsConfig,
) -> Result<()> {
    std::fs::create_dir_all(config_dir)
        .map_err(|err| anyhow::anyhow!("failed to create {}: {err}", config_dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(config_dir, std::fs::Permissions::from_mode(0o700));
    }
    let path = local_models_config_path(config_dir);
    let content = serde_json::to_string_pretty(cfg)
        .map_err(|err| anyhow::anyhow!("failed to serialize local models config: {err}"))?;
    std::fs::write(&path, content)
        .map_err(|err| anyhow::anyhow!("failed to write {}: {err}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}
