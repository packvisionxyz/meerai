use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

pub const LOCAL_MODELS_CONFIG_FILE: &str = "local-models.json";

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
