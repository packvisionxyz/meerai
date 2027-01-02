use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use meerai_common::hf::{HfDownloadRequest, discover_local_hf_models, resolve_hf_download_root};
use meerai_common::llama_cpp::{
    DEFAULT_LLAMA_CPP_BASE_URL, LlamaCppModelPreset, models_ini_path_for_dir, parse_models_ini,
    upsert_model_section,
};
use meerai_common::local_models::{
    load_shared_local_models_config, save_shared_local_models_config,
};
use meerai_common::mlx::{
    DEFAULT_MLX_BASE_URL, MlxServerOptions, default_mlx_model_dirs, validate_mlx_server_options,
};
use meerai_common::providers::RuntimeProviderState;
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    Toolset, async_trait,
};
use serde::Deserialize;
use serde_json::json;

use crate::runtime::SharedLocalModels;

pub const TOOL_LOCAL_MODEL_PROBE_SYSTEM: &str = "local_model-probe_system";
pub const TOOL_LOCAL_MODEL_INSPECT_HF: &str = "local_model-inspect_hf";
pub const TOOL_LOCAL_MODEL_DOWNLOAD_HF: &str = "local_model-download_hf";
pub const TOOL_LOCAL_MODEL_CONFIGURE_LLAMA: &str = "local_model-configure_llama";
pub const TOOL_LOCAL_MODEL_MANAGE_SERVER: &str = "local_model-manage_server";

const DEFAULT_WAIT_TIMEOUT_SECS: u64 = 600;
const DOWNLOAD_POLL_INTERVAL: Duration = Duration::from_secs(1);

pub struct LocalModelToolset {
    local_models: Arc<SharedLocalModels>,
    runtime: Arc<RwLock<RuntimeProviderState>>,
}

impl LocalModelToolset {
    pub fn new(
        local_models: Arc<SharedLocalModels>,
        runtime: Arc<RwLock<RuntimeProviderState>>,
    ) -> Self {
        Self {
            local_models,
            runtime,
        }
    }

    fn base_url_for(&self, provider_id: &str, fallback: &str) -> String {
        if let Some(dir) = self.local_models.config_dir.as_deref() {
            let cfg = load_shared_local_models_config(dir);
            let override_url = match provider_id {
                "llama-cpp" => cfg.llama_cpp_base_url,
                "mlx" => cfg.mlx_base_url,
                _ => None,
            };
            if let Some(url) = override_url.filter(|u| !u.trim().is_empty()) {
                return url;
            }
        }
        self.runtime
            .read()
            .ok()
            .and_then(|rt| {
                rt.catalog
                    .provider(provider_id)
                    .and_then(|p| rt.effective_base_url(p))
            })
            .unwrap_or_else(|| fallback.to_string())
    }

    fn hf_dir_override(&self) -> Option<String> {
        self.local_models
            .config_dir
            .as_deref()
            .and_then(|dir| load_shared_local_models_config(dir).hf_download_dir)
    }

    fn llama_cache_override(&self) -> Option<String> {
        self.local_models
            .config_dir
            .as_deref()
            .and_then(|dir| load_shared_local_models_config(dir).llama_cpp_cache_dir)
    }

    fn mlx_options(&self) -> MlxServerOptions {
        self.local_models
            .config_dir
            .as_deref()
            .and_then(|dir| load_shared_local_models_config(dir).mlx_options)
            .unwrap_or_default()
    }

    fn save_mlx_options(&self, options: &MlxServerOptions) -> Result<MlxServerOptions> {
        let clean = validate_mlx_server_options(options)?;
        if let Some(dir) = self.local_models.config_dir.as_deref() {
            let mut cfg = load_shared_local_models_config(dir);
            cfg.mlx_options = (!clean.is_empty()).then_some(clean.clone());
            save_shared_local_models_config(dir, &cfg)?;
        }
        Ok(clean)
    }

    async fn handle_probe_system(&self) -> Result<String> {
        let dir_override = self.hf_dir_override();
        let (root_opt, _) = resolve_hf_download_root(None, dir_override.as_deref());
        let llama_url = self.base_url_for("llama-cpp", DEFAULT_LLAMA_CPP_BASE_URL);
        let mlx_url = self.base_url_for("mlx", DEFAULT_MLX_BASE_URL);
        let ollama_url = self.base_url_for("ollama", "http://127.0.0.1:11434");

        let hardware = meerai_providers::system_probe::probe_system_hardware(
            root_opt.as_deref(),
            &llama_url,
            &mlx_url,
            &ollama_url,
        )
        .await;

        let local_models = match root_opt {
            Some(root) => tokio::task::spawn_blocking(move || discover_local_hf_models(&root))
                .await
                .unwrap_or_default(),
            None => Vec::new(),
        };

        let (models_ini_path, llama_presets) = match self.local_models.config_dir.as_deref() {
            Some(dir) => {
                let path = models_ini_path_for_dir(dir);
                let parsed = std::fs::read_to_string(&path)
                    .map(|raw| parse_models_ini(&raw))
                    .unwrap_or_default();
                (Some(path.display().to_string()), parsed.models)
            }
            None => (None, Vec::new()),
        };

        let payload = json!({
            "hardware": hardware,
            "models_ini_path": models_ini_path,
            "llama_presets": llama_presets,
            "mlx_options": self.mlx_options(),
            "downloaded_models": local_models,
        });
        Ok(serde_json::to_string_pretty(&payload)?)
    }

    async fn handle_inspect_hf(&self, args: &str) -> Result<String> {
        #[derive(Deserialize)]
        struct Args {
            repo: String,
            #[serde(default)]
            revision: Option<String>,
        }
        let parsed: Args = serde_json::from_str(args)?;
        let dir_override = self.hf_dir_override();
        let (root_opt, _) = resolve_hf_download_root(None, dir_override.as_deref());
        let llama_url = self.base_url_for("llama-cpp", DEFAULT_LLAMA_CPP_BASE_URL);
        let mlx_url = self.base_url_for("mlx", DEFAULT_MLX_BASE_URL);
        let ollama_url = self.base_url_for("ollama", "http://127.0.0.1:11434");
        let hw = meerai_providers::system_probe::probe_system_hardware(
            root_opt.as_deref(),
            &llama_url,
            &mlx_url,
            &ollama_url,
        )
        .await;
        let token = std::env::var("HF_TOKEN")
            .ok()
            .or_else(|| std::env::var("HUGGING_FACE_HUB_TOKEN").ok())
            .filter(|t| !t.trim().is_empty());
        let info = meerai_providers::hf_inspect::inspect_hf_repo(
            &parsed.repo,
            parsed.revision.as_deref(),
            token.as_deref(),
            Some(&hw),
        )
        .await?;
        Ok(serde_json::to_string_pretty(&info)?)
    }

    async fn handle_download_hf(&self, args: &str) -> Result<String> {
        #[derive(Deserialize)]
        struct Args {
            repo: String,
            #[serde(default)]
            include: Vec<String>,
            #[serde(default)]
            revision: Option<String>,
            #[serde(default)]
            target_dir: Option<String>,
            #[serde(default = "default_true")]
            wait: bool,
            #[serde(default)]
            timeout_secs: Option<u64>,
        }
        fn default_true() -> bool {
            true
        }
        let parsed: Args = serde_json::from_str(args)?;
        let dir_override = self.hf_dir_override();
        let req = HfDownloadRequest {
            repo_id: parsed.repo,
            include: parsed.include,
            revision: parsed.revision,
            target_dir: parsed.target_dir,
        };
        let mut status = self
            .local_models
            .hf_download
            .start(req, dir_override.as_deref())
            .await?;

        if parsed.wait {
            let max_wait = Duration::from_secs(
                parsed
                    .timeout_secs
                    .unwrap_or(DEFAULT_WAIT_TIMEOUT_SECS)
                    .clamp(5, 3600),
            );
            let started = Instant::now();
            while status.state.is_running() && started.elapsed() < max_wait {
                tokio::time::sleep(DOWNLOAD_POLL_INTERVAL).await;
                status = self
                    .local_models
                    .hf_download
                    .status(dir_override.as_deref())
                    .await;
            }
        }
        Ok(serde_json::to_string_pretty(&status)?)
    }

    fn handle_configure_llama(&self, args: &str) -> Result<String> {
        let Some(config_dir) = self.local_models.config_dir.as_deref() else {
            bail!("no config directory available for llama-cpp models.ini");
        };
        let preset: LlamaCppModelPreset = serde_json::from_str(args)?;
        let path = models_ini_path_for_dir(config_dir);
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = upsert_model_section(&existing, &preset)?;
        meerai_providers::llama_server::write_models_ini_private(&path, &updated)?;
        let parsed = parse_models_ini(&updated);
        let payload = json!({
            "path": path.display().to_string(),
            "preset_id": preset.id,
            "models": parsed.models,
        });
        Ok(serde_json::to_string_pretty(&payload)?)
    }

    async fn handle_manage_server(&self, args: &str) -> Result<String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum LocalServerBackend {
            #[serde(alias = "llama-cpp", alias = "llama")]
            LlamaCpp,
            Mlx,
        }
        #[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
        #[serde(rename_all = "snake_case")]
        enum LocalServerAction {
            Start,
            Restart,
            Stop,
            Status,
        }
        #[derive(Deserialize)]
        struct Args {
            backend: LocalServerBackend,
            action: LocalServerAction,
            #[serde(default)]
            model: Option<String>,
            #[serde(default)]
            mlx_options: Option<MlxServerOptions>,
        }
        let parsed: Args = serde_json::from_str(args)?;

        match parsed.backend {
            LocalServerBackend::LlamaCpp => {
                let Some(config_dir) = self.local_models.config_dir.as_deref() else {
                    bail!("no config directory available for llama-cpp models.ini");
                };
                let ini_path = models_ini_path_for_dir(config_dir);
                let base_url = self.base_url_for("llama-cpp", DEFAULT_LLAMA_CPP_BASE_URL);
                let cache_override = self.llama_cache_override();
                let status = match parsed.action {
                    LocalServerAction::Start | LocalServerAction::Restart => {
                        if parsed.action == LocalServerAction::Restart {
                            let _ = self
                                .local_models
                                .llama_server
                                .stop(&base_url, Some(&ini_path), cache_override.as_deref())
                                .await;
                        }
                        self.local_models
                            .llama_server
                            .start(&base_url, &ini_path, cache_override.as_deref())
                            .await?
                    }
                    LocalServerAction::Stop => {
                        self.local_models
                            .llama_server
                            .stop(&base_url, Some(&ini_path), cache_override.as_deref())
                            .await?
                    }
                    LocalServerAction::Status => {
                        self.local_models
                            .llama_server
                            .status(&base_url, Some(&ini_path), cache_override.as_deref())
                            .await
                    }
                };
                Ok(serde_json::to_string_pretty(&status)?)
            }
            LocalServerBackend::Mlx => {
                let base_url = self.base_url_for("mlx", DEFAULT_MLX_BASE_URL);
                let dir_override = self.hf_dir_override();
                let (download_root, _) = resolve_hf_download_root(None, dir_override.as_deref());
                let model_dirs = default_mlx_model_dirs(download_root.as_deref());
                let hf_home = dir_override.map(std::path::PathBuf::from);
                let options = match parsed.mlx_options {
                    Some(opts) => self.save_mlx_options(&opts)?,
                    None => self.mlx_options(),
                };
                let status = match parsed.action {
                    LocalServerAction::Start | LocalServerAction::Restart => {
                        if parsed.action == LocalServerAction::Restart {
                            let _ = self
                                .local_models
                                .mlx_server
                                .stop(&base_url, hf_home.as_deref(), &options)
                                .await;
                        }
                        self.local_models
                            .mlx_server
                            .start(
                                &base_url,
                                parsed.model.as_deref(),
                                hf_home.as_deref(),
                                &model_dirs,
                                &options,
                            )
                            .await?
                    }
                    LocalServerAction::Stop => {
                        self.local_models
                            .mlx_server
                            .stop(&base_url, hf_home.as_deref(), &options)
                            .await?
                    }
                    LocalServerAction::Status => {
                        self.local_models
                            .mlx_server
                            .status(&base_url, hf_home.as_deref(), &options)
                            .await
                    }
                };
                Ok(serde_json::to_string_pretty(&status)?)
            }
        }
    }
}

#[async_trait]
impl Toolset for LocalModelToolset {
    fn name(&self) -> String {
        "local_model".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        let def = |name: &str, description: &str, parameters: serde_json::Value| ToolDefinition {
            r#type: "function".to_string(),
            name: name.to_string(),
            description: description.to_string(),
            parameters,
        };
        vec![
            def(
                TOOL_LOCAL_MODEL_PROBE_SYSTEM,
                "Probe hardware, installed local model runtimes, models.ini presets, MLX options, and downloaded HF models.",
                json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }),
            ),
            def(
                TOOL_LOCAL_MODEL_INSPECT_HF,
                "Inspect a Hugging Face repo against host hardware: format, quant variants, split files, mmproj, drafts, and fit.",
                json!({
                    "type": "object",
                    "properties": {
                        "repo": { "type": "string", "description": "Hugging Face URL or owner/repo ID" },
                        "revision": { "type": "string", "description": "Optional branch, tag, or commit revision" }
                    },
                    "required": ["repo"],
                    "additionalProperties": false
                }),
            ),
            def(
                TOOL_LOCAL_MODEL_DOWNLOAD_HF,
                "Download files from a Hugging Face repo via hf CLI. Pass exact include globs for GGUF; omit for full MLX repos.",
                json!({
                    "type": "object",
                    "properties": {
                        "repo": { "type": "string", "description": "Hugging Face URL or owner/repo ID" },
                        "include": { "type": "array", "items": { "type": "string" }, "description": "Exact file paths or globs to download" },
                        "revision": { "type": "string", "description": "Optional branch, tag, or commit revision" },
                        "target_dir": { "type": "string", "description": "Optional destination directory override" },
                        "wait": { "type": "boolean", "default": true, "description": "Wait for download completion" },
                        "timeout_secs": { "type": "integer", "minimum": 5, "maximum": 3600, "default": 600, "description": "Maximum wait duration in seconds" }
                    },
                    "required": ["repo"],
                    "additionalProperties": false
                }),
            ),
            def(
                TOOL_LOCAL_MODEL_CONFIGURE_LLAMA,
                "Add or update a [model-id] preset in llama-cpp/models.ini with downloaded paths, context size, and cache flags.",
                json!({
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "description": "Preset section name in models.ini" },
                        "model": { "type": "string", "description": "Path to primary GGUF file" },
                        "model_draft": { "type": "string", "description": "Optional draft GGUF path for speculative decoding" },
                        "shard": { "type": "string", "description": "Optional first shard path for split GGUF models" },
                        "mmproj": { "type": "string", "description": "Optional multimodal projector GGUF path" },
                        "hf_repo": { "type": "string", "description": "Optional Hugging Face owner/repo source" },
                        "hf_file": { "type": "string", "description": "Optional Hugging Face filename source" },
                        "load_on_startup": { "type": "boolean", "default": false, "description": "Pre-load at server startup instead of on demand" },
                        "ctx_size": { "type": "integer", "minimum": 256, "description": "Context window size in tokens" },
                        "image_max_tokens": { "type": "integer", "minimum": 1, "description": "Max image token budget for vision models" },
                        "temp": { "type": "number", "minimum": 0, "description": "Default sampling temperature" },
                        "top_p": { "type": "number", "minimum": 0, "maximum": 1, "description": "Default nucleus sampling top_p" },
                        "top_k": { "type": "integer", "minimum": 0, "description": "Default top_k sampling cap" },
                        "n_gpu_layers": { "type": "string", "description": "GPU offload layer count or \"auto\"" },
                        "flash_attn": { "type": "string", "description": "Flash attention mode (for example \"on\", \"off\", or \"auto\")" },
                        "cache_type_k": { "type": "string", "description": "KV key cache quantization (for example \"f16\" or \"q8_0\")" },
                        "cache_type_v": { "type": "string", "description": "KV value cache quantization (for example \"f16\" or \"q8_0\")" }
                    },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
            def(
                TOOL_LOCAL_MODEL_MANAGE_SERVER,
                "Start, restart, stop, or inspect the managed llama-server or mlx-serve.",
                json!({
                    "type": "object",
                    "properties": {
                        "backend": { "type": "string", "enum": ["llama_cpp", "mlx"], "description": "Local inference server backend" },
                        "action": { "type": "string", "enum": ["start", "restart", "stop", "status"], "description": "Server lifecycle action" },
                        "model": { "type": "string", "description": "Optional local MLX model directory (mlx backend only)" },
                        "mlx_options": {
                            "type": "object",
                            "description": "Optional mlx-serve startup flags",
                            "properties": {
                                "ctx_size": { "type": "integer", "minimum": 256, "description": "Context window size in tokens" },
                                "max_tokens": { "type": "integer", "minimum": 1, "description": "Default maximum generated tokens" },
                                "temp": { "type": "number", "minimum": 0, "description": "Default sampling temperature" },
                                "kv_quant": { "type": "string", "enum": ["off", "4", "8", "sym8gs16"], "description": "KV cache quantization level" },
                                "prefix_cache_mem": { "type": "string", "description": "In-memory prefix cache limit" },
                                "prefix_cache_disk": { "type": "string", "description": "On-disk prefix cache limit" },
                                "no_splash": { "type": "boolean", "description": "Suppress startup splash screen" }
                            },
                            "additionalProperties": false
                        }
                    },
                    "required": ["backend", "action"],
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn contain(&self, fn_name: &str) -> bool {
        matches!(
            fn_name,
            TOOL_LOCAL_MODEL_PROBE_SYSTEM
                | TOOL_LOCAL_MODEL_INSPECT_HF
                | TOOL_LOCAL_MODEL_DOWNLOAD_HF
                | TOOL_LOCAL_MODEL_CONFIGURE_LLAMA
                | TOOL_LOCAL_MODEL_MANAGE_SERVER
        )
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        match fn_name {
            TOOL_LOCAL_MODEL_PROBE_SYSTEM => EffectClass::Read,
            TOOL_LOCAL_MODEL_INSPECT_HF | TOOL_LOCAL_MODEL_DOWNLOAD_HF => EffectClass::External,
            TOOL_LOCAL_MODEL_CONFIGURE_LLAMA => EffectClass::Write,
            TOOL_LOCAL_MODEL_MANAGE_SERVER => EffectClass::Execute,
            _ => EffectClass::Read,
        }
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        match fn_name {
            TOOL_LOCAL_MODEL_PROBE_SYSTEM => Some(ToolPermissionSpec {
                action: PermissionAction::Read,
                resource_arg: None,
            }),
            TOOL_LOCAL_MODEL_INSPECT_HF => Some(ToolPermissionSpec {
                action: PermissionAction::WebFetch,
                resource_arg: Some("repo"),
            }),
            TOOL_LOCAL_MODEL_DOWNLOAD_HF => Some(ToolPermissionSpec {
                action: PermissionAction::Edit,
                resource_arg: Some("repo"),
            }),
            TOOL_LOCAL_MODEL_CONFIGURE_LLAMA => Some(ToolPermissionSpec {
                action: PermissionAction::Edit,
                resource_arg: Some("id"),
            }),
            TOOL_LOCAL_MODEL_MANAGE_SERVER => Some(ToolPermissionSpec {
                action: PermissionAction::Shell,
                resource_arg: Some("backend"),
            }),
            _ => None,
        }
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        false
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        let result = match fn_name {
            TOOL_LOCAL_MODEL_PROBE_SYSTEM => self.handle_probe_system().await,
            TOOL_LOCAL_MODEL_INSPECT_HF => self.handle_inspect_hf(args).await,
            TOOL_LOCAL_MODEL_DOWNLOAD_HF => self.handle_download_hf(args).await,
            TOOL_LOCAL_MODEL_CONFIGURE_LLAMA => self.handle_configure_llama(args),
            TOOL_LOCAL_MODEL_MANAGE_SERVER => self.handle_manage_server(args).await,
            _ => return Err(ToolError::InvalidFunctionName(fn_name.to_string())),
        };
        match result {
            Ok(text) => Ok(ToolOutput::Text(text)),
            Err(err) => Ok(ToolOutput::Fail(format!("{err:#}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_specs_and_configure_llama_write_isolated_models_ini() {
        let temp = tempfile::tempdir().expect("tempdir");
        let toolset = LocalModelToolset::new(
            Arc::new(SharedLocalModels::new(Some(temp.path().to_path_buf()))),
            Arc::new(RwLock::new(RuntimeProviderState::from_settings(
                &meerai_common::settings::AppSettings::default(),
                meerai_common::providers::ProviderCatalog::default(),
            ))),
        );

        assert_eq!(
            toolset
                .permission_spec(TOOL_LOCAL_MODEL_PROBE_SYSTEM)
                .map(|s| s.action),
            Some(PermissionAction::Read)
        );
        assert_eq!(
            toolset
                .permission_spec(TOOL_LOCAL_MODEL_INSPECT_HF)
                .map(|s| s.action),
            Some(PermissionAction::WebFetch)
        );
        assert_eq!(
            toolset
                .permission_spec(TOOL_LOCAL_MODEL_DOWNLOAD_HF)
                .map(|s| s.action),
            Some(PermissionAction::Edit)
        );
        assert_eq!(
            toolset
                .permission_spec(TOOL_LOCAL_MODEL_CONFIGURE_LLAMA)
                .map(|s| s.action),
            Some(PermissionAction::Edit)
        );
        assert_eq!(
            toolset
                .permission_spec(TOOL_LOCAL_MODEL_MANAGE_SERVER)
                .map(|s| s.action),
            Some(PermissionAction::Shell)
        );

        let args = json!({
            "id": "qwen3-8b-q4",
            "model": "/tmp/qwen3-8b-Q4_K_M.gguf",
            "mmproj": "/tmp/mmproj-f16.gguf",
            "ctx_size": 32768,
            "n_gpu_layers": "auto",
            "flash_attn": "on",
            "cache_type_k": "q8_0",
            "cache_type_v": "q8_0",
            "load_on_startup": true
        })
        .to_string();
        let out = toolset
            .handle_configure_llama(&args)
            .expect("configure llama");
        assert!(out.contains("qwen3-8b-q4"));

        let ini_path = models_ini_path_for_dir(temp.path());
        let raw = std::fs::read_to_string(&ini_path).expect("read models.ini");
        assert!(raw.contains("[qwen3-8b-q4]"));
        assert!(raw.contains("ctx-size = 32768"));
        assert!(raw.contains("n-gpu-layers = auto"));
        assert!(raw.contains("flash-attn = on"));
        assert!(raw.contains("cache-type-k = q8_0"));
        assert!(raw.contains("cache-type-v = q8_0"));
    }
}
