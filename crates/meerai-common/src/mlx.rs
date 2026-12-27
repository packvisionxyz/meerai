use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

pub const DEFAULT_MLX_HOST: &str = "127.0.0.1";
pub const DEFAULT_MLX_PORT: u16 = 8080;
pub const DEFAULT_MLX_BASE_URL: &str = "http://127.0.0.1:8080/v1/";
pub const MLX_INSTALL_HINT: &str = "uv tool install mlx-lm";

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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
}

pub fn mlx_loopback_bind_target(base_url: Option<&str>) -> Result<(String, u16)> {
    let raw = base_url
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_MLX_BASE_URL);
    let parsed = url::Url::parse(raw)
        .map_err(|err| anyhow::anyhow!("Invalid mlx base URL '{raw}': {err}"))?;
    if parsed.scheme() != "http" {
        bail!("Managed mlx_lm.server requires an http:// loopback base URL");
    }
    let Some(host_str) = parsed.host_str() else {
        bail!("Managed mlx_lm.server base URL is missing a host");
    };
    if !crate::llama_cpp::is_loopback_host(host_str) {
        bail!("Managed mlx_lm.server only binds to loopback hosts (127.0.0.1, localhost, ::1)");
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
