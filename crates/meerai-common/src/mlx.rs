use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

pub const DEFAULT_MLX_HOST: &str = "127.0.0.1";
pub const DEFAULT_MLX_PORT: u16 = 11234;
pub const DEFAULT_MLX_BASE_URL: &str = "http://127.0.0.1:11234/v1/";
pub const MLX_INSTALL_HINT: &str = "scripts/install-mlx.sh";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MlxServerRunState {
    #[default]
    Stopped,
    Starting,
    RunningManaged,
    RunningExternal,
    Failed,
}

impl MlxServerRunState {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MlxKvQuant {
    Off,
    #[serde(rename = "4", alias = "q4")]
    Q4,
    #[serde(rename = "8", alias = "q8")]
    Q8,
    #[serde(rename = "sym8gs16", alias = "sym8", alias = "sym_i8")]
    Sym8Gs16,
}

impl MlxKvQuant {
    pub fn as_cli_arg(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Q4 => "4",
            Self::Q8 => "8",
            Self::Sym8Gs16 => "sym8gs16",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MlxServerOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ctx_size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kv_quant: Option<MlxKvQuant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_cache_mem: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_cache_disk: Option<String>,
    #[serde(default)]
    pub no_splash: bool,
}

impl MlxServerOptions {
    pub fn is_empty(&self) -> bool {
        self.ctx_size.is_none()
            && self.max_tokens.is_none()
            && self.temp.is_none()
            && self.kv_quant.is_none()
            && self
                .prefix_cache_mem
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
            && self
                .prefix_cache_disk
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
            && !self.no_splash
    }
}

fn validate_cache_size(field: &str, value: Option<&str>) -> Result<Option<String>> {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        Some(raw) => {
            if !raw.bytes().next().is_some_and(|b| b.is_ascii_digit())
                || !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
            {
                bail!("Invalid MLX {field} value '{raw}'");
            }
            Ok(Some(raw.to_string()))
        }
        None => Ok(None),
    }
}

pub fn validate_mlx_server_options(options: &MlxServerOptions) -> Result<MlxServerOptions> {
    if let Some(ctx_size) = options.ctx_size
        && ctx_size == 0
    {
        bail!("MLX ctx_size must be greater than 0");
    }
    if let Some(max_tokens) = options.max_tokens
        && max_tokens == 0
    {
        bail!("MLX max_tokens must be greater than 0");
    }
    if let Some(temp) = options.temp
        && (!temp.is_finite() || !(0.0..=2.0).contains(&temp))
    {
        bail!("MLX temp must be between 0.0 and 2.0");
    }
    let prefix_cache_mem =
        validate_cache_size("prefix_cache_mem", options.prefix_cache_mem.as_deref())?;
    let prefix_cache_disk =
        validate_cache_size("prefix_cache_disk", options.prefix_cache_disk.as_deref())?;
    Ok(MlxServerOptions {
        ctx_size: options.ctx_size,
        max_tokens: options.max_tokens,
        temp: options.temp,
        kv_quant: options.kv_quant,
        prefix_cache_mem,
        prefix_cache_disk,
        no_splash: options.no_splash,
    })
}

pub fn default_mlx_model_dirs(hf_download_root: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(root) = hf_download_root {
        let local_models = root.join("local-models");
        if local_models.is_dir() {
            dirs.push(local_models);
        }
    }
    #[cfg(windows)]
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    if let Some(home_os) = home {
        let mlx_home = PathBuf::from(home_os).join(".mlx-serve").join("models");
        if mlx_home.is_dir() && !dirs.iter().any(|existing| existing == &mlx_home) {
            dirs.push(mlx_home);
        }
    }
    dirs
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MlxServerStatus {
    pub state: MlxServerRunState,
    pub base_url: String,
    pub binary_found: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default)]
    pub recent_logs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf_home: Option<String>,
    #[serde(default)]
    pub options: MlxServerOptions,
}

pub fn mlx_loopback_bind_target(base_url: Option<&str>) -> Result<(String, u16)> {
    let raw = base_url
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_MLX_BASE_URL);
    let parsed = url::Url::parse(raw)
        .map_err(|err| anyhow::anyhow!("Invalid mlx base URL '{raw}': {err}"))?;
    if parsed.scheme() != "http" {
        bail!("Managed mlx-serve requires an http:// loopback base URL");
    }
    let Some(host_str) = parsed.host_str() else {
        bail!("Managed mlx-serve base URL is missing a host");
    };
    if !crate::llama_cpp::is_loopback_host(host_str) {
        bail!("Managed mlx-serve only binds to loopback hosts (127.0.0.1, localhost, ::1)");
    }
    let port = parsed.port().unwrap_or(DEFAULT_MLX_PORT);
    let host = host_str.trim_matches(|c| c == '[' || c == ']').to_string();
    Ok((host, port))
}

pub fn validate_mlx_model(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("MLX model id or path cannot be empty");
    }
    if trimmed.starts_with('-') {
        bail!("MLX model id or path cannot start with '-'");
    }
    if trimmed.chars().any(char::is_control) {
        bail!("MLX model id or path cannot contain control characters");
    }
    Ok(trimmed.to_string())
}
