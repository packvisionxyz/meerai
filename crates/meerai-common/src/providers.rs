use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use crate::llm_network::LlmNetwork;
use crate::profile::RuntimePaths;
use crate::settings::{
    AppSettings, EffortLevel, ProviderOptions, Temperature, resolve_config_api_key,
    user_providers_path,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::secrets::{Credential, SecretStore};

const BUNDLED_PROVIDERS_YAML: &str = include_str!("../providers.yml");
const BUNDLED_MODELS_YAML: &str = include_str!("../models.yml");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderAuthKind {
    ApiKey,
    OAuth,
    Either,
    None,
}

impl ProviderAuthKind {
    pub fn supports_api_key(self) -> bool {
        matches!(self, Self::ApiKey | Self::Either)
    }

    pub fn supports_oauth(self) -> bool {
        matches!(self, Self::OAuth | Self::Either)
    }

    pub fn requires_credential(self) -> bool {
        !matches!(self, Self::None)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderInfo {
    pub id: String,
    pub display_name: String,
    pub adapter: String,
    pub default_base_url: Option<String>,
    pub env_vars: Vec<String>,
    pub auth: ProviderAuthKind,
    pub default_model: Option<String>,
    pub config_api_key: Option<String>,
}

impl ProviderInfo {
    pub fn genai_model_spec(&self, model_id: &str) -> String {
        let clean = model_id
            .strip_prefix(&format!("{}/", self.id))
            .unwrap_or(model_id);
        format!("{}::{}", self.adapter, clean)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalServerKind {
    LlamaCpp,
    Ollama,
}

impl LocalServerKind {
    pub fn for_provider(provider: &ProviderInfo) -> Option<Self> {
        Self::for_provider_id(&provider.id)
    }

    pub fn for_provider_id(provider_id: &str) -> Option<Self> {
        match canonical_provider_id(provider_id).as_str() {
            "llama-cpp" => Some(Self::LlamaCpp),
            "ollama" => Some(Self::Ollama),
            _ => None,
        }
    }

    pub fn launch_command(
        self,
        model: &str,
        base_url: Option<&str>,
        context_window: Option<u64>,
    ) -> Option<String> {
        let model = model.trim();
        if model.is_empty() {
            return None;
        }
        match self {
            Self::LlamaCpp => {
                let port = base_url
                    .and_then(|url| url::Url::parse(url).ok())
                    .and_then(|url| url.port())
                    .unwrap_or(9931);
                let ctx = context_window
                    .map(|tokens| format!(" --ctx-size {tokens}"))
                    .unwrap_or_default();
                Some(format!("llama-server -hf {model} --port {port}{ctx}"))
            }
            Self::Ollama => {
                if model.to_ascii_lowercase().ends_with(".gguf") {
                    Some(format!(
                        "ollama create my-model -f Modelfile  # FROM {model}"
                    ))
                } else {
                    match context_window {
                        Some(tokens) => Some(format!(
                            "OLLAMA_CONTEXT_LENGTH={tokens} ollama serve\nollama run {model}"
                        )),
                        None => Some(format!("ollama run {model}")),
                    }
                }
            }
        }
    }

    pub fn model_placeholder(self) -> &'static str {
        match self {
            Self::LlamaCpp => "ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M",
            Self::Ollama => "qwen3:8b",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyStatus {
    Stored,
    OAuth {
        expires_at_ms: u64,
        needs_relogin: bool,
    },
    Config,
    Env(String),
    NotRequired,
    Missing,
}

impl KeyStatus {
    pub fn is_configured(&self) -> bool {
        !matches!(self, Self::Missing)
            && !matches!(
                self,
                Self::OAuth {
                    needs_relogin: true,
                    ..
                }
            )
    }

    pub fn badge(&self) -> String {
        match self {
            Self::Stored => "saved".to_string(),
            Self::OAuth { .. } => "plan".to_string(),
            Self::Config => "config".to_string(),
            Self::Env(var) => format!("env:{var}"),
            Self::NotRequired => "local".to_string(),
            Self::Missing => "not set".to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ModelInfo {
    pub provider: String,
    pub id: String,
    #[serde(default)]
    pub context_window: Option<u64>,
    #[serde(default)]
    pub max_output_tokens: Option<u64>,
    #[serde(default)]
    pub input_cost_per_mtok: Option<f64>,
    #[serde(default)]
    pub output_cost_per_mtok: Option<f64>,
    #[serde(default)]
    pub cache_read_cost_per_mtok: Option<f64>,
    #[serde(default)]
    pub cache_write_cost_per_mtok: Option<f64>,
    #[serde(default)]
    pub effort_levels: Option<Vec<EffortLevel>>,
    #[serde(default)]
    pub supports_vision: Option<bool>,
    #[serde(default)]
    pub supports_tools: Option<bool>,
}

impl ModelInfo {
    pub fn supports_reasoning(&self) -> bool {
        !matches!(self.effort_levels.as_deref(), Some([]))
    }

    pub fn supports_vision(&self) -> bool {
        self.supports_vision.unwrap_or(false)
    }

    pub fn supports_tools(&self) -> bool {
        self.supports_tools.unwrap_or(true)
    }

    fn is_empty(&self) -> bool {
        self.context_window.is_none()
            && self.max_output_tokens.is_none()
            && self.input_cost_per_mtok.is_none()
            && self.output_cost_per_mtok.is_none()
            && self.cache_read_cost_per_mtok.is_none()
            && self.cache_write_cost_per_mtok.is_none()
            && self.effort_levels.is_none()
            && self.supports_vision.is_none()
            && self.supports_tools.is_none()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelLoadState {
    #[default]
    Unknown,
    Loaded,
    Loading,
    Unloaded,
}

impl ModelLoadState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Loaded => "loaded",
            Self::Loading => "loading",
            Self::Unloaded => "unloaded",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "loaded" => Self::Loaded,
            "loading" => Self::Loading,
            "unloaded" => Self::Unloaded,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProbedModelInfo {
    pub id: String,
    #[serde(default)]
    pub load_state: ModelLoadState,
    #[serde(default)]
    pub context_window: Option<u64>,
    #[serde(default)]
    pub n_ctx_train: Option<u64>,
    #[serde(default)]
    pub effort_levels: Option<Vec<EffortLevel>>,
    #[serde(default)]
    pub supports_vision: Option<bool>,
    #[serde(default)]
    pub supports_tools: Option<bool>,
    #[serde(default)]
    pub default_temperature: Option<f32>,
    #[serde(default)]
    pub default_top_p: Option<f32>,
    #[serde(default)]
    pub default_top_k: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct ProvidersFile {
    #[serde(default)]
    providers: Vec<ProviderConfigEntry>,
    #[serde(default)]
    models: Vec<ModelInfo>,
}

#[derive(Debug, Deserialize)]
struct ProviderConfigEntry {
    id: String,
    display_name: Option<String>,
    adapter: Option<String>,
    base_url: Option<String>,
    #[serde(default)]
    env_vars: Vec<String>,
    requires_api_key: Option<bool>,
    auth: Option<String>,
    default_model: Option<String>,
    #[serde(default, alias = "apiKey")]
    api_key: Option<String>,
    #[serde(default)]
    options: Option<ProviderOptions>,
}

pub fn canonical_provider_id(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "google" | "gemini" => "gemini".to_string(),
        "open_router" | "openrouter" => "openrouter".to_string(),
        "opencode_go" | "opencode-go" => "opencode-go".to_string(),
        "opencode" => "opencode".to_string(),
        "openai" => "openai".to_string(),
        "anthropic" => "anthropic".to_string(),
        "deepseek" => "deepseek".to_string(),
        "xai" => "xai".to_string(),
        "mistral" | "mistralai" | "mistral-ai" => "mistral".to_string(),
        "moonshot" | "moonshotai" | "moonshot-ai" | "kimi" => "moonshot".to_string(),
        "zai" | "z-ai" | "zai_coding" | "zai-coding" | "glm" => "zai-coding".to_string(),
        "aliyun" | "alibaba" | "alibaba-token-plan" | "dashscope" | "qwen" | "qwen-cloud"
        | "qwen_cloud" => "qwen-cloud".to_string(),
        "ollama" => "ollama".to_string(),
        "llama-cpp" | "llamacpp" | "llama_cpp" | "llama.cpp" | "llama-server" | "llama_server"
        | "llamaserver" => "llama-cpp".to_string(),
        other => other.to_string(),
    }
}

fn strip_variant(model: &str) -> &str {
    match model.rsplit_once(':') {
        Some((base, variant)) if !base.is_empty() && !variant.is_empty() => base,
        _ => model,
    }
}

pub const CUSTOM_PROVIDER_ADAPTERS: &[(&str, &str)] = &[
    ("openai", "OpenAI Compatible"),
    ("openai_resp", "OpenAI Responses"),
    ("anthropic", "Anthropic"),
    ("gemini", "Google Gemini"),
    ("open_router", "OpenRouter"),
    ("deepseek", "DeepSeek"),
    ("xai", "xAI"),
    ("mistral", "Mistral"),
    ("moonshot", "Moonshot"),
    ("zai", "Z.AI"),
    ("qwen_cloud", "Qwen Cloud"),
    ("ollama", "Ollama"),
];

pub fn parse_adapter(adapter: Option<&str>) -> String {
    match adapter
        .unwrap_or("openai")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "opencode_go" | "opencode-go" => "opencode_go",
        "open_router" | "openrouter" => "open_router",
        "gemini" | "google" => "gemini",
        "anthropic" => "anthropic",
        "deepseek" => "deepseek",
        "xai" => "xai",
        "zai" | "z-ai" => "zai",
        "moonshot" | "kimi" => "moonshot",
        "qwen_cloud" | "qwen-cloud" | "qwen" => "qwen_cloud",
        "aliyun" => "aliyun",
        "ollama" => "ollama",
        "mistral" => "mistral",
        "cohere" => "cohere",
        "openai_resp" | "openai-responses" | "openai_responses" => "openai_resp",
        _ => "openai",
    }
    .to_string()
}

pub fn custom_provider_adapter_label(adapter: &str) -> &str {
    CUSTOM_PROVIDER_ADAPTERS
        .iter()
        .find(|(id, _)| *id == adapter)
        .map(|(_, label)| *label)
        .unwrap_or(adapter)
}

pub fn normalize_custom_provider_id(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Provider name or id is required");
    }
    let mut slug = String::with_capacity(trimmed.len());
    let mut last_dash = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if ch == '_' {
            slug.push('_');
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        bail!("Provider name must contain at least one letter or digit");
    }
    Ok(canonical_provider_id(&slug))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextWindowError {
    NotWholeNumber,
    Zero,
    OutOfRange,
}

impl std::fmt::Display for ContextWindowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotWholeNumber => f.write_str("Max context must be a whole number of tokens."),
            Self::Zero => f.write_str("Max context must be greater than 0."),
            Self::OutOfRange => f.write_str("Max context is out of range."),
        }
    }
}

pub fn parse_context_window_tokens(raw: &str) -> Result<Option<u64>, ContextWindowError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    let (digits, multiplier) = match lower.chars().last() {
        Some('k') => (&lower[..lower.len() - 1], 1024u64),
        Some('m') => (&lower[..lower.len() - 1], 1024u64 * 1024),
        _ => (lower.as_str(), 1u64),
    };
    let digits = digits.trim();
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err(ContextWindowError::NotWholeNumber);
    }
    let value = digits
        .parse::<u64>()
        .map_err(|_| ContextWindowError::OutOfRange)?;
    let tokens = value
        .checked_mul(multiplier)
        .ok_or(ContextWindowError::OutOfRange)?;
    if tokens == 0 {
        return Err(ContextWindowError::Zero);
    }
    Ok(Some(tokens))
}

pub fn context_window_hint(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let tokens = parse_context_window_tokens(trimmed).ok().flatten()?;
    (trimmed != tokens.to_string()).then(|| format!("{trimmed} = {tokens} tokens"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct CustomProviderSpec {
    pub id: Option<String>,
    pub display_name: String,
    pub adapter: String,
    pub base_url: String,
    pub api_key: Option<String>,
    pub requires_api_key: Option<bool>,
    pub model: Option<String>,
    pub context_window_tokens: Option<u64>,
    pub effort: Option<EffortLevel>,
    pub temperature: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValidatedCustomProvider {
    pub info: ProviderInfo,
    pub base_url: String,
    pub api_key: Option<String>,
    pub requires_api_key: bool,
    pub model: Option<String>,
    pub context_window_tokens: Option<u64>,
    pub effort: Option<EffortLevel>,
    pub temperature: Option<Temperature>,
}

pub fn validate_custom_provider_spec(
    spec: CustomProviderSpec,
    has_existing_credential: bool,
) -> Result<ValidatedCustomProvider> {
    let display_name = spec.display_name.trim().to_string();
    if display_name.is_empty() {
        bail!("Provider name is required");
    }
    let id = match spec.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            if raw.contains('/') || raw.contains("::") {
                bail!("Provider id cannot contain '/' or '::'");
            }
            normalize_custom_provider_id(raw)?
        }
        None => normalize_custom_provider_id(&display_name)?,
    };
    let base_url = spec.base_url.trim().to_string();
    if base_url.is_empty() {
        bail!("Base URL is required");
    }
    let parsed_url =
        url::Url::parse(&base_url).with_context(|| format!("Invalid base URL '{base_url}'"))?;
    if !matches!(parsed_url.scheme(), "http" | "https") || parsed_url.host_str().is_none() {
        bail!("Base URL must use http:// or https:// with a host");
    }
    let adapter = parse_adapter(Some(&spec.adapter));
    let api_key = spec
        .api_key
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty());
    let requires_api_key = spec
        .requires_api_key
        .unwrap_or_else(|| api_key.is_some() || has_existing_credential);
    let model = spec
        .model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    let context_window_tokens = match spec.context_window_tokens {
        Some(0) => bail!("Max context must be greater than 0"),
        Some(tokens) => Some(tokens),
        None => None,
    };
    let temperature = match spec.temperature {
        Some(value) => Some(
            Temperature::new(value)
                .effective()
                .map(|_| Temperature::new(value))
                .context("Temperature must be between 0.0 and 2.0")?,
        ),
        None => None,
    };

    let mut info = synthesize_provider(&id);
    info.display_name = display_name;
    info.adapter = adapter;
    info.default_base_url = Some(base_url.clone());
    info.auth = if requires_api_key {
        ProviderAuthKind::ApiKey
    } else {
        ProviderAuthKind::None
    };
    info.default_model = model.clone();

    Ok(ValidatedCustomProvider {
        info,
        base_url,
        api_key,
        requires_api_key,
        model,
        context_window_tokens,
        effort: spec.effort,
        temperature,
    })
}

fn parse_auth_kind(raw: Option<&str>, requires_api_key: Option<bool>) -> ProviderAuthKind {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("api_key" | "api-key" | "apikey") => ProviderAuthKind::ApiKey,
        Some("oauth") => ProviderAuthKind::OAuth,
        Some("either" | "both") => ProviderAuthKind::Either,
        Some("none" | "local") => ProviderAuthKind::None,
        _ if requires_api_key == Some(false) => ProviderAuthKind::None,
        _ => ProviderAuthKind::ApiKey,
    }
}

fn synthesize_provider(provider_id: &str) -> ProviderInfo {
    let upper = provider_id.to_ascii_uppercase().replace('-', "_");
    ProviderInfo {
        id: provider_id.to_string(),
        display_name: provider_id.to_string(),
        adapter: "openai".to_string(),
        default_base_url: None,
        env_vars: vec![format!("{upper}_API_KEY")],
        auth: ProviderAuthKind::ApiKey,
        default_model: None,
        config_api_key: None,
    }
}

pub fn is_bundled_provider(provider_id: &str) -> bool {
    static BUNDLED_IDS: OnceLock<HashSet<String>> = OnceLock::new();
    let ids = BUNDLED_IDS.get_or_init(|| {
        ProviderCatalog::from_yaml(BUNDLED_PROVIDERS_YAML)
            .map(|catalog| {
                catalog
                    .providers()
                    .iter()
                    .map(|p| p.id.clone())
                    .collect::<HashSet<_>>()
            })
            .unwrap_or_default()
    });
    ids.contains(&canonical_provider_id(provider_id))
}

pub fn tracks_model_history(provider_id: &str) -> bool {
    let canonical = canonical_provider_id(provider_id);
    canonical != "llama-cpp" && is_bundled_provider(&canonical)
}

fn bundled_context_window(provider_id: &str, model_id: &str) -> Option<u64> {
    static BUNDLED_MODELS: OnceLock<Vec<ModelInfo>> = OnceLock::new();
    let models = BUNDLED_MODELS.get_or_init(|| {
        serde_yaml::from_str::<ProvidersFile>(BUNDLED_MODELS_YAML)
            .map(|file| file.models)
            .unwrap_or_default()
    });
    let provider = canonical_provider_id(provider_id);
    let model = model_id.trim();
    models
        .iter()
        .find(|info| {
            canonical_provider_id(&info.provider) == provider
                && (info.id == model || strip_variant(&info.id) == strip_variant(model))
        })
        .and_then(|info| info.context_window)
}

#[derive(Clone, Debug)]
pub struct ProviderCatalog {
    llm_network: LlmNetwork,
    providers: Vec<ProviderInfo>,
    models: Vec<ModelInfo>,
}

impl Default for ProviderCatalog {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderCatalog {
    // The bundled YAML is compiled in and covered by tests; a parse failure is a build bug.
    #[allow(clippy::expect_used)]
    pub fn new() -> Self {
        let mut catalog =
            Self::from_yaml(BUNDLED_PROVIDERS_YAML).expect("bundled providers.yml must parse");
        let models: ProvidersFile =
            serde_yaml::from_str(BUNDLED_MODELS_YAML).expect("bundled models.yml must parse");
        catalog.merge_file(models);
        catalog
    }

    pub fn from_yaml(yaml: &str) -> Result<Self> {
        let parsed: ProvidersFile =
            serde_yaml::from_str(yaml).context("failed to parse providers.yml configuration")?;
        let mut catalog = Self {
            llm_network: LlmNetwork::Default,
            providers: Vec::new(),
            models: Vec::new(),
        };
        catalog.merge_file(parsed);
        Ok(catalog)
    }

    pub fn load_with_user_dir(config_dir: Option<&Path>) -> Self {
        Self::load_with_user_dir_checked(config_dir).0
    }

    pub fn load_for_profile_checked(paths: &RuntimePaths) -> (Self, Vec<String>) {
        let (mut catalog, mut warnings) =
            Self::load_with_user_dir_checked(paths.config_dir.as_deref());
        catalog.llm_network = LlmNetwork::load(paths);
        if let LlmNetwork::Blocked { profile, reason } = &catalog.llm_network {
            warnings.push(format!("{} inference blocked: {reason}", profile.label()));
        }
        (catalog, warnings)
    }

    pub fn llm_network(&self) -> &LlmNetwork {
        &self.llm_network
    }

    pub fn load_with_user_dir_checked(config_dir: Option<&Path>) -> (Self, Vec<String>) {
        let mut catalog = Self::new();
        let mut warnings = Vec::new();
        if let Some(dir) = config_dir {
            let path = user_providers_path(dir);
            if path.is_file() {
                match fs::read_to_string(&path) {
                    Ok(raw) => match serde_yaml::from_str::<ProvidersFile>(&raw) {
                        Ok(parsed) => catalog.merge_file(parsed),
                        Err(err) => {
                            warnings.push(format!("Failed to parse {}: {err}", path.display()))
                        }
                    },
                    Err(err) => warnings.push(format!("Failed to read {}: {err}", path.display())),
                }
            }
        }
        (catalog, warnings)
    }

    fn merge_file(&mut self, file: ProvidersFile) {
        for entry in file.providers {
            let id = canonical_provider_id(&entry.id);
            let default_model = entry
                .default_model
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty());
            let config_api_key =
                resolve_config_api_key(entry.options.as_ref(), entry.api_key.as_deref());
            let auth = parse_auth_kind(entry.auth.as_deref(), entry.requires_api_key);

            if let Some(existing) = self.providers.iter_mut().find(|p| p.id == id) {
                if let Some(display_name) = entry.display_name {
                    existing.display_name = display_name;
                }
                if let Some(adapter) = entry.adapter.as_deref() {
                    existing.adapter = parse_adapter(Some(adapter));
                }
                if entry.base_url.is_some() {
                    existing.default_base_url = entry.base_url;
                }
                if !entry.env_vars.is_empty() {
                    existing.env_vars = entry.env_vars;
                }
                if entry.requires_api_key.is_some() || entry.auth.is_some() {
                    existing.auth = auth;
                }
                if default_model.is_some() {
                    existing.default_model = default_model;
                }
                if config_api_key.is_some() {
                    existing.config_api_key = config_api_key;
                }
            } else {
                self.providers.push(ProviderInfo {
                    id: id.clone(),
                    display_name: entry.display_name.unwrap_or_else(|| id.clone()),
                    adapter: parse_adapter(entry.adapter.as_deref()),
                    default_base_url: entry.base_url,
                    env_vars: entry.env_vars,
                    auth,
                    default_model,
                    config_api_key,
                });
            }
        }
        for entry in file.models {
            let provider = canonical_provider_id(&entry.provider);
            let id = entry.id.trim().to_string();
            if provider.is_empty() || id.is_empty() {
                continue;
            }
            let info = ModelInfo {
                provider: provider.clone(),
                id,
                context_window: entry.context_window,
                max_output_tokens: entry.max_output_tokens,
                input_cost_per_mtok: entry.input_cost_per_mtok,
                output_cost_per_mtok: entry.output_cost_per_mtok,
                cache_read_cost_per_mtok: entry.cache_read_cost_per_mtok,
                cache_write_cost_per_mtok: entry.cache_write_cost_per_mtok,
                effort_levels: entry.effort_levels,
                supports_vision: entry.supports_vision,
                supports_tools: entry.supports_tools,
            };
            if let Some(existing) = self
                .models
                .iter_mut()
                .find(|model| model.provider == provider && model.id == info.id)
            {
                if info.context_window.is_some() {
                    existing.context_window = info.context_window;
                }
                if info.max_output_tokens.is_some() {
                    existing.max_output_tokens = info.max_output_tokens;
                }
                if info.input_cost_per_mtok.is_some() {
                    existing.input_cost_per_mtok = info.input_cost_per_mtok;
                }
                if info.output_cost_per_mtok.is_some() {
                    existing.output_cost_per_mtok = info.output_cost_per_mtok;
                }
                if info.cache_read_cost_per_mtok.is_some() {
                    existing.cache_read_cost_per_mtok = info.cache_read_cost_per_mtok;
                }
                if info.cache_write_cost_per_mtok.is_some() {
                    existing.cache_write_cost_per_mtok = info.cache_write_cost_per_mtok;
                }
                if info.effort_levels.is_some() {
                    existing.effort_levels = info.effort_levels;
                }
                if info.supports_vision.is_some() {
                    existing.supports_vision = info.supports_vision;
                }
                if info.supports_tools.is_some() {
                    existing.supports_tools = info.supports_tools;
                }
            } else {
                self.models.push(info);
            }
        }
    }

    pub fn apply_probed_models(
        &mut self,
        provider_id: &str,
        models: &[ProbedModelInfo],
        user_settings: &AppSettings,
    ) {
        let provider = canonical_provider_id(provider_id);
        for probed in models {
            let id = probed.id.trim();
            if id.is_empty() {
                continue;
            }
            let effective_ctx = user_settings
                .model_context_window(&provider, id)
                .or(probed.context_window)
                .or(probed.n_ctx_train);
            if let Some(existing) = self
                .models
                .iter_mut()
                .find(|info| info.provider == provider && info.id == id)
            {
                if user_settings.model_context_window(&provider, id).is_none()
                    && let Some(ctx) = probed.context_window.or(probed.n_ctx_train)
                {
                    existing.context_window = Some(ctx);
                }
                if let Some(ref levels) = probed.effort_levels {
                    existing.effort_levels = Some(levels.clone());
                }
                if probed.supports_vision.is_some() {
                    existing.supports_vision = probed.supports_vision;
                }
                if probed.supports_tools.is_some() {
                    existing.supports_tools = probed.supports_tools;
                }
            } else {
                self.models.push(ModelInfo {
                    provider: provider.clone(),
                    id: id.to_string(),
                    context_window: effective_ctx,
                    effort_levels: probed.effort_levels.clone(),
                    supports_vision: probed.supports_vision,
                    supports_tools: probed.supports_tools,
                    ..ModelInfo::default()
                });
            }
        }
    }

    pub fn sync_provider_models(
        &mut self,
        provider_id: &str,
        models: &[ProbedModelInfo],
        user_settings: &AppSettings,
    ) {
        let provider = canonical_provider_id(provider_id);
        let keep: HashSet<&str> = models
            .iter()
            .map(|m| m.id.trim())
            .filter(|id| !id.is_empty())
            .collect();
        self.models
            .retain(|info| info.provider != provider || keep.contains(info.id.as_str()));
        self.apply_probed_models(&provider, models, user_settings);
    }

    pub fn apply_settings(&mut self, settings: &AppSettings) {
        for (raw_id, saved) in &settings.providers {
            let id = canonical_provider_id(raw_id);
            let resolved_key = saved.resolved_api_key();
            if let Some(existing) = self.providers.iter_mut().find(|p| p.id == id) {
                if resolved_key.is_some() {
                    existing.config_api_key = resolved_key;
                }
                if let Some(name) = saved
                    .display_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    existing.display_name = name.to_string();
                }
                if let Some(adapter) = saved.adapter.as_deref() {
                    existing.adapter = parse_adapter(Some(adapter));
                }
                if saved.base_url.is_some() {
                    existing.default_base_url = saved.base_url.clone();
                }
                if let Some(req_key) = saved.requires_api_key {
                    existing.auth = if req_key {
                        ProviderAuthKind::ApiKey
                    } else {
                        ProviderAuthKind::None
                    };
                }
                if existing.default_model.is_none() {
                    existing.default_model = saved.model.clone().or_else(|| {
                        tracks_model_history(&id)
                            .then(|| saved.recent_models.first().cloned())
                            .flatten()
                    });
                }
            } else if resolved_key.is_some()
                || saved.display_name.is_some()
                || saved.adapter.is_some()
                || saved.base_url.is_some()
                || saved.requires_api_key.is_some()
                || saved.model.is_some()
                || !saved.recent_models.is_empty()
                || !saved.models.is_empty()
            {
                let mut synthesized = synthesize_provider(&id);
                if let Some(name) = saved
                    .display_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    synthesized.display_name = name.to_string();
                }
                if let Some(adapter) = saved.adapter.as_deref() {
                    synthesized.adapter = parse_adapter(Some(adapter));
                }
                synthesized.default_base_url = saved.base_url.clone();
                if saved.requires_api_key == Some(false) {
                    synthesized.auth = ProviderAuthKind::None;
                }
                synthesized.default_model = saved.model.clone().or_else(|| {
                    tracks_model_history(&id)
                        .then(|| saved.recent_models.first().cloned())
                        .flatten()
                });
                synthesized.config_api_key = resolved_key;
                self.providers.push(synthesized);
            }
        }
        for (raw_id, saved) in &settings.providers {
            let provider = canonical_provider_id(raw_id);
            for (model_id, model) in &saved.models {
                let Some(context_window) = model.context_window_tokens else {
                    continue;
                };
                let id = model_id.trim().to_string();
                if id.is_empty() {
                    continue;
                }
                if let Some(existing) = self
                    .models
                    .iter_mut()
                    .find(|info| info.provider == provider && info.id == id)
                {
                    existing.context_window = Some(context_window);
                } else {
                    self.models.push(ModelInfo {
                        provider: provider.clone(),
                        id,
                        context_window: Some(context_window),
                        ..ModelInfo::default()
                    });
                }
            }
        }
    }

    pub fn upsert_provider(&mut self, mut info: ProviderInfo) {
        if let Some(existing) = self.providers.iter_mut().find(|p| p.id == info.id) {
            if info.config_api_key.is_none() {
                info.config_api_key = existing.config_api_key.clone();
            }
            if info.default_model.is_none() {
                info.default_model = existing.default_model.clone();
            }
            *existing = info;
        } else {
            self.providers.push(info);
        }
    }

    pub fn remove_provider(&mut self, provider_id: &str) -> bool {
        let canonical = canonical_provider_id(provider_id);
        let before = self.providers.len();
        self.providers.retain(|p| p.id != canonical);
        self.models.retain(|m| m.provider != canonical);
        self.providers.len() != before
    }

    pub fn set_model_context_window(
        &mut self,
        provider_id: &str,
        model_id: &str,
        context_window: Option<u64>,
    ) {
        let provider = canonical_provider_id(provider_id);
        let id = model_id.trim().to_string();
        if id.is_empty() {
            return;
        }
        let context_window = context_window.or_else(|| bundled_context_window(&provider, &id));
        if let Some(existing) = self
            .models
            .iter_mut()
            .find(|info| info.provider == provider && info.id == id)
        {
            existing.context_window = context_window;
            if existing.is_empty() {
                self.models
                    .retain(|info| !(info.provider == provider && info.id == id));
            }
            return;
        }
        if let Some(context_window) = context_window {
            self.models.push(ModelInfo {
                provider,
                id,
                context_window: Some(context_window),
                ..ModelInfo::default()
            });
        }
    }

    pub fn providers(&self) -> &[ProviderInfo] {
        &self.providers
    }

    pub fn provider_or_synthesized(&self, provider_id: &str) -> ProviderInfo {
        self.provider(provider_id)
            .cloned()
            .unwrap_or_else(|| synthesize_provider(provider_id))
    }

    pub fn models(&self) -> &[ModelInfo] {
        &self.models
    }

    pub fn models_for_provider(&self, provider: &str) -> Vec<&ModelInfo> {
        let provider = canonical_provider_id(provider);
        self.models
            .iter()
            .filter(|info| info.provider == provider)
            .collect()
    }

    pub fn effort_levels_for(&self, provider: &str, model: &str) -> Option<Vec<EffortLevel>> {
        self.model_info(provider, model)
            .and_then(|info| info.effort_levels.clone())
    }

    pub fn model_info(&self, provider: &str, model: &str) -> Option<&ModelInfo> {
        let provider = canonical_provider_id(provider);
        let model = model.trim();
        if model.is_empty() {
            return None;
        }
        let prefix = format!("{provider}/");
        let stripped = model.strip_prefix(prefix.as_str()).unwrap_or(model);
        let bare = stripped.rsplit("::").next().unwrap_or(stripped);
        if let Some(info) = self.models.iter().find(|info| {
            info.provider == provider
                && (info.id == model || info.id == stripped || info.id == bare)
        }) {
            return Some(info);
        }
        let base = strip_variant(bare);
        self.models
            .iter()
            .find(|info| info.provider == provider && strip_variant(&info.id) == base)
    }

    pub fn sensitive_env_vars(&self) -> Vec<String> {
        let mut vars: BTreeSet<String> = BTreeSet::new();
        for provider in &self.providers {
            for var in &provider.env_vars {
                let clean = var.trim();
                if !clean.is_empty() {
                    vars.insert(clean.to_string());
                }
            }
        }
        vars.into_iter().collect()
    }

    pub fn provider(&self, provider_id: &str) -> Option<&ProviderInfo> {
        let canonical = canonical_provider_id(provider_id);
        self.providers.iter().find(|p| p.id == canonical)
    }

    pub fn default_model_for_provider(&self, provider_id: &str) -> Option<String> {
        self.provider(provider_id)
            .and_then(|p| p.default_model.clone())
    }

    pub fn format_genai_spec(&self, provider_id: &str, model_id: &str) -> String {
        if model_id.contains("::") {
            return model_id.to_string();
        }
        if let Some(info) = self.provider(provider_id) {
            info.genai_model_spec(model_id)
        } else {
            let clean = model_id
                .strip_prefix(&format!("{provider_id}/"))
                .unwrap_or(model_id);
            format!("openai::{clean}")
        }
    }
}

pub fn check_key_status(provider: &ProviderInfo, secrets: &dyn SecretStore) -> KeyStatus {
    match secrets.read_credential(&provider.id) {
        Ok(Some(Credential::ApiKey(_))) => return KeyStatus::Stored,
        Ok(Some(Credential::OAuth(oauth))) => {
            return KeyStatus::OAuth {
                expires_at_ms: oauth.expires,
                needs_relogin: oauth.needs_relogin,
            };
        }
        _ => {}
    }
    if provider
        .config_api_key
        .as_deref()
        .is_some_and(|k| !k.trim().is_empty())
    {
        return KeyStatus::Config;
    }
    for var in &provider.env_vars {
        if let Ok(val) = std::env::var(var)
            && !val.trim().is_empty()
        {
            return KeyStatus::Env(var.clone());
        }
    }
    if !provider.auth.requires_credential() {
        return KeyStatus::NotRequired;
    }
    KeyStatus::Missing
}

pub fn resolve_credential(
    provider: &ProviderInfo,
    secrets: &dyn SecretStore,
) -> Result<Option<Credential>> {
    if let Some(credential) = secrets.read_credential(&provider.id)? {
        return Ok(Some(credential));
    }
    if let Some(key) = provider
        .config_api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        return Ok(Some(Credential::ApiKey(key.to_string())));
    }
    for var in &provider.env_vars {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim().to_string();
            if !trimmed.is_empty() {
                return Ok(Some(Credential::ApiKey(trimmed)));
            }
        }
    }
    Ok(None)
}

pub fn resolve_api_key(
    provider: &ProviderInfo,
    secrets: &dyn SecretStore,
) -> Result<Option<String>> {
    Ok(
        resolve_credential(provider, secrets)?.and_then(|credential| match credential {
            Credential::ApiKey(key) => Some(key),
            Credential::OAuth(oauth) => Some(oauth.access),
            Credential::Webhook(_) | Credential::Mcp(_) | Credential::Env(_) => None,
        }),
    )
}

pub fn first_configured_provider(
    catalog: &ProviderCatalog,
    secrets: &dyn SecretStore,
) -> Option<String> {
    let mut seen = HashSet::new();
    for provider in catalog.providers() {
        if seen.insert(provider.id.as_str())
            && provider.auth.requires_credential()
            && check_key_status(provider, secrets).is_configured()
        {
            return Some(provider.id.clone());
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct RuntimeProviderState {
    pub active_provider: String,
    pub plan_usage: bool,
    pub base_urls: HashMap<String, String>,
    pub catalog: ProviderCatalog,
}

impl RuntimeProviderState {
    pub fn from_settings(settings: &AppSettings, mut catalog: ProviderCatalog) -> Self {
        catalog.apply_settings(settings);
        let active_provider = settings
            .active_provider
            .as_deref()
            .map(canonical_provider_id)
            .unwrap_or_else(|| "opencode-go".to_string());
        let base_urls = settings
            .providers
            .iter()
            .filter_map(|(k, v)| {
                v.base_url
                    .as_ref()
                    .map(|url| (canonical_provider_id(k), url.clone()))
            })
            .collect();
        Self {
            active_provider,
            plan_usage: false,
            base_urls,
            catalog,
        }
    }

    pub fn active_provider_info(&self) -> ProviderInfo {
        self.catalog
            .provider(&self.active_provider)
            .cloned()
            .unwrap_or_else(|| synthesize_provider(&self.active_provider))
    }

    pub fn effective_base_url(&self, provider: &ProviderInfo) -> Option<String> {
        self.effective_base_url_with_plan(provider, self.plan_usage)
    }

    pub fn effective_base_url_with_plan(
        &self,
        provider: &ProviderInfo,
        plan_usage: bool,
    ) -> Option<String> {
        if let Some(url) = self.base_urls.get(&provider.id) {
            return Some(url.clone());
        }
        if plan_usage && provider.id == "openai" {
            // genai adds `prompt_cache_options` for gpt-6 models whenever the endpoint string
            // matches `https://api.openai.com`; the plan route rejects that field. The explicit
            // default port reaches the same endpoint and bypasses that string check.
            return Some("https://api.openai.com:443/v1/".to_string());
        }
        provider.default_base_url.clone()
    }

    pub fn apply_custom_provider(&mut self, info: ProviderInfo, base_url: String) {
        self.base_urls.insert(info.id.clone(), base_url);
        self.catalog.upsert_provider(info);
    }

    pub fn set_model_context_window(
        &mut self,
        provider_id: &str,
        model_id: &str,
        context_window: Option<u64>,
    ) {
        self.catalog
            .set_model_context_window(provider_id, model_id, context_window);
    }

    pub fn remove_custom_provider(&mut self, provider_id: &str) -> bool {
        let canonical = canonical_provider_id(provider_id);
        self.base_urls.remove(&canonical);
        let removed = self.catalog.remove_provider(&canonical);
        if self.active_provider == canonical {
            self.active_provider = self
                .catalog
                .providers()
                .first()
                .map(|p| p.id.clone())
                .unwrap_or_else(|| "opencode-go".to_string());
        }
        removed
    }

    pub fn can_probe_provider(&self, provider_id: &str) -> bool {
        let canonical = canonical_provider_id(provider_id);
        let Some(provider) = self.catalog.provider(&canonical) else {
            return false;
        };
        if canonical == "ollama" {
            return true;
        }
        if self.effective_base_url(provider).is_none() {
            return false;
        }
        canonical == "llama-cpp"
            || (!is_bundled_provider(&canonical)
                && matches!(provider.adapter.as_str(), "openai" | "ollama"))
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn plan_summary(oauth: &crate::secrets::OAuthCredential) -> String {
    let account = oauth.account.as_deref().unwrap_or("chatgpt");
    let remaining_ms = oauth.expires.saturating_sub(now_ms());
    let expiry = if oauth.needs_relogin {
        "sign in again".to_string()
    } else if remaining_ms == 0 {
        "expired".to_string()
    } else {
        format!("expires in {}m", remaining_ms / 60_000)
    };
    format!("{account}  {expiry}")
}

fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.trim().chars().collect();
    if chars.len() >= 10 {
        let prefix: String = chars[..4].iter().collect();
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        format!("{prefix}...{suffix}")
    } else if !chars.is_empty() {
        "****".to_string()
    } else {
        String::new()
    }
}

pub fn format_auth_list(
    catalog: &ProviderCatalog,
    secrets: &dyn SecretStore,
    auth_file: Option<&Path>,
    config_dir: Option<&Path>,
) -> String {
    format_auth_list_with_env(catalog, secrets, auth_file, config_dir, &|var| {
        std::env::var(var).ok()
    })
}

fn format_auth_list_with_env(
    catalog: &ProviderCatalog,
    secrets: &dyn SecretStore,
    auth_file: Option<&Path>,
    config_dir: Option<&Path>,
    env_lookup: &impl Fn(&str) -> Option<String>,
) -> String {
    let mut out = String::new();
    let auth_label = auth_file
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "the encrypted vault".to_string());
    let _ = writeln!(out, "Credentials ({auth_label})");
    let mut stored_count = 0;
    let mut seen_stored = BTreeSet::new();
    for provider in catalog.providers() {
        let Ok(Some(credential)) = secrets.read_credential(&provider.id) else {
            continue;
        };
        let line = match &credential {
            Credential::ApiKey(key) => format!(
                "  {} ({})  api  {}",
                provider.display_name,
                provider.id,
                mask_secret(key)
            ),
            Credential::OAuth(oauth) => format!(
                "  {} ({})  plan  {}",
                provider.display_name,
                provider.id,
                plan_summary(oauth)
            ),
            Credential::Webhook(_) | Credential::Mcp(_) | Credential::Env(_) => continue,
        };
        seen_stored.insert(provider.id.clone());
        stored_count += 1;
        let _ = writeln!(out, "{line}");
    }
    if let Ok(extra_ids) = secrets.list_providers() {
        for id in extra_ids {
            if seen_stored.contains(&id) {
                continue;
            }
            let Ok(Some(credential)) = secrets.read_credential(&id) else {
                continue;
            };
            let line = match &credential {
                Credential::ApiKey(key) => format!("  {}  api  {}", id, mask_secret(key)),
                Credential::OAuth(oauth) => format!("  {}  plan  {}", id, plan_summary(oauth)),
                Credential::Webhook(_) | Credential::Mcp(_) | Credential::Env(_) => continue,
            };
            stored_count += 1;
            let _ = writeln!(out, "{line}");
        }
    }
    if stored_count == 0 {
        let _ = writeln!(out, "  (none)");
    }

    let config_label = config_dir
        .map(|d| format!("{}/settings.yml, providers.yml", d.display()))
        .unwrap_or_else(|| "settings.yml, providers.yml".to_string());
    let _ = writeln!(out, "\nConfig ({config_label})");
    let mut config_count = 0;
    for provider in catalog.providers() {
        if let Some(key) = provider
            .config_api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            config_count += 1;
            let _ = writeln!(
                out,
                "  {} ({})  config  {}",
                provider.display_name,
                provider.id,
                mask_secret(key)
            );
        }
    }
    if config_count == 0 {
        let _ = writeln!(out, "  (none)");
    }

    let _ = writeln!(out, "\nEnvironment");
    let mut env_count = 0;
    let mut seen_env = HashSet::new();
    for provider in catalog.providers() {
        for var in &provider.env_vars {
            if let Some(raw) = env_lookup(var) {
                let trimmed = raw.trim();
                if !trimmed.is_empty() && seen_env.insert((provider.id.as_str(), var.as_str())) {
                    env_count += 1;
                    let _ = writeln!(
                        out,
                        "  {} ({})  {}  {}",
                        provider.display_name,
                        provider.id,
                        var,
                        mask_secret(trimmed)
                    );
                }
            }
        }
    }
    if env_count == 0 {
        let _ = writeln!(out, "  (none)");
    }

    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::{Credential, MemorySecretStore, OAuthCredential};

    #[test]
    fn bundled_providers_yml_loads_opencode_and_direct_providers() {
        let catalog = ProviderCatalog::new();

        let ids: Vec<&str> = catalog.providers().iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&"opencode-go"));
        assert!(ids.contains(&"opencode"));
        assert!(ids.contains(&"openrouter"));
        assert!(ids.contains(&"qwen-cloud"));
        assert!(ids.contains(&"gemini"));
        assert!(ids.contains(&"openai"));
        assert!(ids.contains(&"anthropic"));
        assert!(ids.contains(&"deepseek"));
        assert!(ids.contains(&"xai"));
        assert!(ids.contains(&"zai-coding"));
        assert!(ids.contains(&"moonshot"));
        assert!(ids.contains(&"mistral"));
        assert!(ids.contains(&"ollama"));
        assert!(ids.contains(&"llama-cpp"));
        assert!(!ids.contains(&"groq"));
        assert!(!ids.contains(&"alibaba-token-plan"));

        let ollama = catalog.provider("ollama").unwrap();
        assert_eq!(ollama.auth, ProviderAuthKind::None);

        let llama_cpp = catalog.provider("llama-cpp").unwrap();
        assert_eq!(llama_cpp.auth, ProviderAuthKind::None);
        assert_eq!(llama_cpp.adapter, "openai");
        assert_eq!(
            llama_cpp.default_base_url.as_deref(),
            Some("http://127.0.0.1:9931/v1/")
        );
        assert_eq!(
            catalog.format_genai_spec("llama-cpp", "ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M"),
            "openai::ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M"
        );

        let qwen = catalog.provider("qwen-cloud").unwrap();
        assert_eq!(qwen.adapter, "qwen_cloud");
        assert_eq!(
            qwen.default_base_url.as_deref(),
            Some("https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1/")
        );

        let zai = catalog.provider("zai-coding").unwrap();
        assert_eq!(zai.adapter, "zai");
        assert_eq!(
            zai.default_base_url.as_deref(),
            Some("https://api.z.ai/api/coding/paas/v4/")
        );

        assert_eq!(catalog.provider("moonshot").unwrap().adapter, "moonshot");
        assert_eq!(catalog.provider("mistral").unwrap().adapter, "mistral");

        let openai = catalog.provider("openai").unwrap();
        assert_eq!(openai.adapter, "openai_resp");
        assert_eq!(openai.auth, ProviderAuthKind::Either);
        assert_eq!(
            catalog.format_genai_spec("openai", "gpt-5"),
            "openai_resp::gpt-5"
        );

        assert_eq!(
            catalog.format_genai_spec("opencode-go", "deepseek-v4.1-flash"),
            "opencode_go::deepseek-v4.1-flash"
        );
        assert_eq!(
            catalog.format_genai_spec("openrouter", "anthropic/claude-sonnet-4.5"),
            "open_router::anthropic/claude-sonnet-4.5"
        );
        assert_eq!(
            catalog.format_genai_spec("zai-coding", "glm-5.3"),
            "zai::glm-5.3"
        );
        assert_eq!(
            catalog.format_genai_spec("qwen-cloud", "qwen3.8-max"),
            "qwen_cloud::qwen3.8-max"
        );
        assert_eq!(
            catalog.format_genai_spec("custom-proxy", "my-custom-model"),
            "openai::my-custom-model"
        );
    }

    #[test]
    fn bundled_default_models_exist_in_the_model_table() {
        let catalog = ProviderCatalog::new();
        for provider in catalog.providers() {
            let Some(default) = provider.default_model.as_deref() else {
                continue;
            };
            assert!(
                catalog.model_info(&provider.id, default).is_some(),
                "{} default model {} is not in models.yml",
                provider.id,
                default
            );
        }
    }

    #[test]
    fn provider_ids_canonicalize_aliases() {
        assert_eq!(canonical_provider_id("zai_coding"), "zai-coding");
        assert_eq!(canonical_provider_id("z-ai"), "zai-coding");
        assert_eq!(canonical_provider_id("moonshotai"), "moonshot");
        assert_eq!(canonical_provider_id("kimi"), "moonshot");
        assert_eq!(canonical_provider_id("mistralai"), "mistral");
        assert_eq!(canonical_provider_id("alibaba-token-plan"), "qwen-cloud");
        assert_eq!(canonical_provider_id("dashscope"), "qwen-cloud");
        assert_eq!(canonical_provider_id("qwen"), "qwen-cloud");
        assert_eq!(canonical_provider_id("llamacpp"), "llama-cpp");
        assert_eq!(canonical_provider_id("llama.cpp"), "llama-cpp");
        assert_eq!(canonical_provider_id("llama-server"), "llama-cpp");
        assert_eq!(canonical_provider_id("llama_server"), "llama-cpp");
    }

    #[test]
    fn local_servers_expose_a_launch_command_and_a_model_placeholder() {
        let catalog = ProviderCatalog::new();
        let llama_cpp = catalog.provider("llama-cpp").unwrap();
        let ollama = catalog.provider("ollama").unwrap();
        let openai = catalog.provider("openai").unwrap();

        assert_eq!(
            LocalServerKind::for_provider(llama_cpp),
            Some(LocalServerKind::LlamaCpp)
        );
        assert_eq!(
            LocalServerKind::for_provider(ollama),
            Some(LocalServerKind::Ollama)
        );
        assert_eq!(LocalServerKind::for_provider(openai), None);
        for id in ["ollama", "Ollama"] {
            assert_eq!(
                LocalServerKind::for_provider_id(id),
                Some(LocalServerKind::Ollama)
            );
        }
        for id in ["llama-cpp", "llamacpp", "llama.cpp", "llama-server"] {
            assert_eq!(
                LocalServerKind::for_provider_id(id),
                Some(LocalServerKind::LlamaCpp)
            );
        }
        for id in ["openai", "acme"] {
            assert_eq!(LocalServerKind::for_provider_id(id), None);
        }

        assert_eq!(
            LocalServerKind::LlamaCpp
                .launch_command(
                    "ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M",
                    llama_cpp.default_base_url.as_deref(),
                    None,
                )
                .as_deref(),
            Some("llama-server -hf ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M --port 9931")
        );
        assert_eq!(
            LocalServerKind::LlamaCpp.launch_command("  ", None, None),
            None,
            "a blank model has no launch command"
        );
        assert_eq!(
            LocalServerKind::Ollama
                .launch_command("qwen3:8b", None, None)
                .as_deref(),
            Some("ollama run qwen3:8b")
        );
        assert_eq!(
            LocalServerKind::for_provider(openai).and_then(|kind| kind.launch_command(
                "gpt-6.2-sol",
                None,
                None
            )),
            None
        );
    }

    #[test]
    fn clearing_a_model_context_window_restores_the_bundled_default() {
        let mut catalog = ProviderCatalog::new();
        catalog.set_model_context_window("gemini", "gemini-2.5-pro", Some(64_000));
        assert_eq!(
            catalog
                .model_info("gemini", "gemini-2.5-pro")
                .and_then(|info| info.context_window),
            Some(64_000)
        );

        catalog.set_model_context_window("gemini", "gemini-2.5-pro", None);
        assert_eq!(
            catalog
                .model_info("gemini", "gemini-2.5-pro")
                .and_then(|info| info.context_window),
            Some(1_048_576)
        );
    }

    #[test]
    fn local_server_launch_command_carries_the_configured_context_window() {
        assert_eq!(
            LocalServerKind::LlamaCpp
                .launch_command("org/model:Q4_K_M", None, Some(32_768))
                .as_deref(),
            Some("llama-server -hf org/model:Q4_K_M --port 9931 --ctx-size 32768")
        );
        assert_eq!(
            LocalServerKind::Ollama
                .launch_command("qwen3:8b", None, Some(32_768))
                .as_deref(),
            Some("OLLAMA_CONTEXT_LENGTH=32768 ollama serve\nollama run qwen3:8b")
        );
    }

    #[test]
    fn llama_cpp_launch_command_follows_the_configured_port() {
        assert_eq!(
            LocalServerKind::LlamaCpp
                .launch_command("org/model:Q4_K_M", Some("http://127.0.0.1:8080/v1/"), None)
                .as_deref(),
            Some("llama-server -hf org/model:Q4_K_M --port 8080")
        );
        assert_eq!(
            LocalServerKind::LlamaCpp
                .launch_command("org/model:Q4_K_M", Some("not a url"), None)
                .as_deref(),
            Some("llama-server -hf org/model:Q4_K_M --port 9931")
        );
    }

    #[test]
    fn user_providers_yaml_merges_overrides_and_reports_errors() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "meerai_providers_test_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();

        fs::write(
            user_providers_path(&dir),
            "providers:\n  - id: openai\n    default_model: gpt-4.1\n  - id: local-vllm\n    display_name: Local vLLM\n    adapter: openai\n    base_url: http://127.0.0.1:8000/v1/\n    requires_api_key: false\n    default_model: qwen2.5-coder\n",
        )
        .unwrap();

        let (catalog, warnings) = ProviderCatalog::load_with_user_dir_checked(Some(&dir));
        assert!(warnings.is_empty());

        let openai = catalog.provider("openai").unwrap();
        assert_eq!(openai.env_vars, vec!["OPENAI_API_KEY".to_string()]);
        assert_eq!(openai.default_model.as_deref(), Some("gpt-4.1"));

        let vllm = catalog.provider("local-vllm").unwrap();
        assert_eq!(vllm.auth, ProviderAuthKind::None);
        assert_eq!(
            vllm.default_base_url.as_deref(),
            Some("http://127.0.0.1:8000/v1/")
        );
        assert_eq!(
            catalog.default_model_for_provider("local-vllm").as_deref(),
            Some("qwen2.5-coder")
        );

        fs::write(user_providers_path(&dir), "providers: [invalid").unwrap();
        let (_, bad_warnings) = ProviderCatalog::load_with_user_dir_checked(Some(&dir));
        assert_eq!(bad_warnings.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_key_from_secret_store() {
        let store = MemorySecretStore::new();
        let catalog = ProviderCatalog::new();
        let openai = catalog.provider("openai").unwrap();

        store.set_key("openai", "sk-keychain").unwrap();
        assert_eq!(
            resolve_api_key(openai, &store).unwrap().as_deref(),
            Some("sk-keychain")
        );
        assert_eq!(check_key_status(openai, &store), KeyStatus::Stored);
    }

    #[test]
    fn resolves_key_from_config_before_missing_and_formats_auth_list() {
        let store = MemorySecretStore::new();
        store.set_key("anthropic", "sk-ant-1234567890abcd").unwrap();

        let mut settings = AppSettings::default();
        settings.providers.insert(
            "openai".to_string(),
            crate::settings::SavedProviderSettings {
                options: Some(ProviderOptions {
                    api_key: Some("sk-proj-abcdefgh9999".to_string()),
                }),
                ..Default::default()
            },
        );
        let mut catalog = ProviderCatalog::new();
        catalog.apply_settings(&settings);

        let openai = catalog.provider("openai").unwrap();
        assert_eq!(check_key_status(openai, &store), KeyStatus::Config);
        assert_eq!(
            resolve_api_key(openai, &store).unwrap().as_deref(),
            Some("sk-proj-abcdefgh9999")
        );

        let output = format_auth_list_with_env(
            &catalog,
            &store,
            Some(Path::new("/tmp/data/meerai/auth.json")),
            Some(Path::new("/tmp/cfg/meerai")),
            &|var| match var {
                "GEMINI_API_KEY" => Some("AIzaSyTestKey12345".to_string()),
                _ => None,
            },
        );
        assert!(output.contains("Credentials (/tmp/data/meerai/auth.json)"));
        assert!(output.contains("anthropic"));
        assert!(output.contains("sk-a...abcd"));
        assert!(output.contains("Config (/tmp/cfg/meerai/settings.yml, providers.yml)"));
        assert!(output.contains("openai"));
        assert!(output.contains("sk-p...9999"));
        assert!(output.contains("Environment"));
        assert!(output.contains("GEMINI_API_KEY"));
        assert!(output.contains("AIza...2345"));
    }

    #[test]
    fn oauth_credentials_drive_status_and_auth_listing() {
        let store = MemorySecretStore::new();
        let mut credential = OAuthCredential {
            access: "access-token".to_string(),
            refresh: "refresh-token".to_string(),
            expires: now_ms() + 42 * 60_000,
            client_id: "oaiapp_test".to_string(),
            scopes: vec!["chatgpt.tokens.use.direct".to_string()],
            account: Some("user@example.com".to_string()),
            needs_relogin: false,
        };
        store
            .write_credential("openai", &Credential::OAuth(credential.clone()))
            .unwrap();

        let catalog = ProviderCatalog::new();
        let openai = catalog.provider("openai").unwrap();
        assert_eq!(
            check_key_status(openai, &store),
            KeyStatus::OAuth {
                expires_at_ms: credential.expires,
                needs_relogin: false
            }
        );
        assert_eq!(
            resolve_api_key(openai, &store).unwrap().as_deref(),
            Some("access-token")
        );
        assert!(matches!(
            resolve_credential(openai, &store).unwrap(),
            Some(Credential::OAuth(_))
        ));

        let output = format_auth_list_with_env(
            &catalog,
            &store,
            Some(Path::new("/tmp/data/meerai/auth.json")),
            Some(Path::new("/tmp/cfg/meerai")),
            &|_| None,
        );
        assert!(output.contains("plan"));
        assert!(output.contains("user@example.com"));
        assert!(!output.contains("access-token"));

        credential.needs_relogin = true;
        store
            .write_credential("openai", &Credential::OAuth(credential.clone()))
            .unwrap();
        let status = check_key_status(openai, &store);
        assert!(!status.is_configured());
        assert_eq!(status.badge(), "plan");
    }

    #[test]
    fn plan_usage_routes_openai_through_the_explicit_default_port() {
        let settings = AppSettings::default();
        let mut runtime = RuntimeProviderState::from_settings(&settings, ProviderCatalog::new());
        let openai = runtime.catalog.provider("openai").unwrap().clone();
        assert_eq!(runtime.effective_base_url(&openai), None);

        runtime.plan_usage = true;
        assert_eq!(
            runtime.effective_base_url(&openai).as_deref(),
            Some("https://api.openai.com:443/v1/")
        );

        let ollama = runtime.catalog.provider("ollama").unwrap().clone();
        assert_eq!(runtime.effective_base_url(&ollama), None);
    }

    #[test]
    fn opencode_go_defaults_to_the_zen_endpoint() {
        let catalog = ProviderCatalog::new();
        let opencode_go = catalog.provider("opencode-go").unwrap();
        assert_eq!(
            opencode_go.default_base_url.as_deref(),
            Some("https://opencode.ai/zen/go/v1/")
        );
    }
}

#[cfg(test)]
mod model_metadata_tests {
    use super::*;

    #[test]
    fn bundled_models_expose_context_windows_and_effort_levels() {
        let catalog = ProviderCatalog::new();
        let info = catalog
            .model_info("opencode-go", "deepseek-v4.1-flash")
            .expect("bundled model metadata");
        assert_eq!(info.context_window, Some(1_000_000));
        assert_eq!(info.max_output_tokens, Some(384_000));
        assert_eq!(
            info.effort_levels.as_deref(),
            Some([EffortLevel::Low, EffortLevel::High, EffortLevel::Max].as_slice())
        );
        assert!(info.supports_reasoning());
        assert_eq!(
            catalog.effort_levels_for("opencode_go", "deepseek-v4.1-flash"),
            Some(vec![EffortLevel::Low, EffortLevel::High, EffortLevel::Max])
        );
    }

    #[test]
    fn bundled_catalog_covers_every_provider_and_caps_gateways() {
        let catalog = ProviderCatalog::new();
        assert!(catalog.models().len() >= 300);
        for provider in catalog.providers() {
            if !provider.auth.requires_credential() {
                continue;
            }
            assert!(
                !catalog.models_for_provider(&provider.id).is_empty(),
                "{} has no models",
                provider.id
            );
            assert!(
                catalog.models_for_provider(&provider.id).len() <= 500,
                "{} exceeds the model cap",
                provider.id
            );
        }
        let openrouter = catalog.models_for_provider("openrouter");
        assert!(openrouter.len() <= 500);
        assert!(
            openrouter
                .iter()
                .any(|model| model.id.starts_with("openai/"))
        );
        assert!(
            openrouter
                .iter()
                .any(|model| model.id.starts_with("anthropic/"))
        );
    }

    #[test]
    fn model_lookup_strips_the_provider_prefix() {
        let catalog = ProviderCatalog::from_yaml(
            "providers: []\nmodels:\n  - provider: Gemini\n    id: gemini-2.5-pro\n    context_window: 1048576\n",
        )
        .unwrap();
        let info = catalog
            .model_info("gemini", "gemini/gemini-2.5-pro")
            .expect("prefixed lookup");
        assert_eq!(info.context_window, Some(1_048_576));
        let spec = catalog
            .model_info("gemini", "gemini::gemini-2.5-pro")
            .expect("genai spec lookup");
        assert_eq!(spec.context_window, Some(1_048_576));
    }

    #[test]
    fn model_lookup_falls_back_across_variants() {
        let catalog = ProviderCatalog::from_yaml(
            "providers: []\nmodels:\n  - provider: openrouter\n    id: 'deepseek/deepseek-v4.1-flash-1017:tee'\n    input_cost_per_mtok: 0.3\n    output_cost_per_mtok: 1.2\n",
        )
        .unwrap();
        let info = catalog
            .model_info("openrouter", "deepseek/deepseek-v4.1-flash-1017")
            .expect("a base id resolves to its variant entry");
        assert_eq!(info.input_cost_per_mtok, Some(0.3));
        assert_eq!(info.output_cost_per_mtok, Some(1.2));
        let spec = catalog
            .model_info(
                "open_router",
                "open_router::deepseek/deepseek-v4.1-flash-1017",
            )
            .expect("a genai spec resolves to its variant entry");
        assert_eq!(spec.input_cost_per_mtok, Some(0.3));
    }

    #[test]
    fn a_plain_model_id_never_resolves_to_a_priced_variant() {
        let catalog = ProviderCatalog::new();
        let plain_entry = catalog
            .models()
            .iter()
            .find(|info| {
                info.provider == "openrouter" && info.id == "deepseek/deepseek-v4.1-flash-1017"
            })
            .expect("the plain id is in the catalog");
        let tee_entry = catalog
            .models()
            .iter()
            .find(|info| {
                info.provider == "openrouter" && info.id == "deepseek/deepseek-v4.1-flash-1017:tee"
            })
            .expect("the tee variant is in the catalog");
        assert_ne!(
            plain_entry.input_cost_per_mtok, tee_entry.input_cost_per_mtok,
            "the two variants must be priced differently for this test to be meaningful"
        );

        let plain = catalog
            .model_info("openrouter", "deepseek/deepseek-v4.1-flash-1017")
            .expect("the plain id is in the catalog");
        assert_eq!(plain, plain_entry);
        assert_eq!(plain.input_cost_per_mtok, plain_entry.input_cost_per_mtok);
        assert_eq!(plain.output_cost_per_mtok, plain_entry.output_cost_per_mtok);

        let spec = catalog
            .model_info(
                "open_router",
                "open_router::deepseek/deepseek-v4.1-flash-1017",
            )
            .expect("the genai spec resolves");
        assert_eq!(
            spec, plain_entry,
            "a genai spec must keep the plain entry, not the :tee variant"
        );
    }

    #[test]
    fn model_lookup_prefers_an_exact_match_over_a_variant() {
        let catalog = ProviderCatalog::from_yaml(
            "providers: []\nmodels:\n  - provider: openrouter\n    id: 'deepseek/deepseek-v4.1-flash-1017'\n    input_cost_per_mtok: 0.02\n  - provider: openrouter\n    id: 'deepseek/deepseek-v4.1-flash-1017:tee'\n    input_cost_per_mtok: 0.3\n",
        )
        .unwrap();
        let info = catalog
            .model_info("openrouter", "deepseek/deepseek-v4.1-flash-1017")
            .expect("exact lookup");
        assert_eq!(info.input_cost_per_mtok, Some(0.02));
        let tee = catalog
            .model_info("openrouter", "deepseek/deepseek-v4.1-flash-1017:tee")
            .expect("variant lookup");
        assert_eq!(tee.input_cost_per_mtok, Some(0.3));
    }

    #[test]
    fn bundled_openrouter_deepseek_flash_keeps_both_variants_priced() {
        let catalog = ProviderCatalog::new();
        let base = catalog
            .model_info("openrouter", "deepseek/deepseek-v4.1-flash-1017")
            .expect("the plain id stays in the catalog");
        assert!(
            base.input_cost_per_mtok.is_some() && base.output_cost_per_mtok.is_some(),
            "the plain id keeps both prices"
        );
        let tee = catalog
            .model_info("openrouter", "deepseek/deepseek-v4.1-flash-1017:tee")
            .expect("the tee variant stays in the catalog");
        assert!(
            tee.input_cost_per_mtok.is_some() && tee.output_cost_per_mtok.is_some(),
            "the tee variant keeps both prices"
        );
    }

    #[test]
    fn user_models_override_bundled_entries_and_keep_pricing() {
        let mut catalog = ProviderCatalog::new();
        let bundled = catalog.models().len();
        catalog.merge_file(ProvidersFile {
            providers: Vec::new(),
            models: vec![ModelInfo {
                provider: "opencode-go".to_string(),
                id: "deepseek-v4.1-flash".to_string(),
                context_window: Some(64_000),
                max_output_tokens: None,
                input_cost_per_mtok: Some(0.2),
                output_cost_per_mtok: Some(0.8),
                cache_read_cost_per_mtok: None,
                cache_write_cost_per_mtok: None,
                effort_levels: None,
                supports_vision: None,
                supports_tools: None,
            }],
        });
        let info = catalog
            .model_info("opencode_go", "deepseek-v4.1-flash")
            .expect("overridden model");
        assert_eq!(info.context_window, Some(64_000));
        assert_eq!(info.input_cost_per_mtok, Some(0.2));
        assert_eq!(
            info.effort_levels.as_deref(),
            Some([EffortLevel::Low, EffortLevel::High, EffortLevel::Max].as_slice()),
            "a partial override keeps the bundled effort set"
        );
        assert_eq!(catalog.models().len(), bundled);
    }

    #[test]
    fn webhook_tokens_never_appear_in_providers_or_auth_list() {
        let store = crate::secrets::MemorySecretStore::new();
        store.set_key("openai", "sk-openai-123456").unwrap();
        store
            .write_credential(
                "hub:webhook:trg-1",
                &Credential::Webhook("whsec-super-secret-token".into()),
            )
            .unwrap();

        assert_eq!(store.list_providers().unwrap(), vec!["openai".to_string()]);
        let catalog = ProviderCatalog::new();
        let output = format_auth_list_with_env(&catalog, &store, None, None, &|_| None);
        assert!(output.contains("openai"));
        assert!(!output.contains("hub:webhook:trg-1"));
        assert!(!output.contains("whsec-super-secret-token"));
        assert!(!output.contains("webhook"));
    }

    #[test]
    fn context_window_accepts_k_and_m_suffixes() {
        assert_eq!(parse_context_window_tokens("256K"), Ok(Some(262_144)));
        assert_eq!(parse_context_window_tokens("256k"), Ok(Some(262_144)));
        assert_eq!(parse_context_window_tokens("1M"), Ok(Some(1_048_576)));
        assert_eq!(parse_context_window_tokens("128000"), Ok(Some(128_000)));
        assert_eq!(parse_context_window_tokens("  "), Ok(None));
        assert_eq!(
            parse_context_window_tokens("0"),
            Err(ContextWindowError::Zero)
        );
        assert_eq!(
            parse_context_window_tokens("abc"),
            Err(ContextWindowError::NotWholeNumber)
        );
        assert_eq!(
            context_window_hint("256K").as_deref(),
            Some("256K = 262144 tokens")
        );
        assert_eq!(context_window_hint("262144"), None);
    }

    #[test]
    fn custom_provider_validation_and_history_preserve_recent_models() {
        let validated = validate_custom_provider_spec(
            CustomProviderSpec {
                id: None,
                display_name: "Acme".to_string(),
                adapter: "openai".to_string(),
                base_url: "https://api.example.com/v1/".to_string(),
                api_key: Some("sk-acme-123".to_string()),
                requires_api_key: None,
                model: Some("acme-coder".to_string()),
                context_window_tokens: Some(200_000),
                effort: Some(EffortLevel::High),
                temperature: Some(0.4),
            },
            false,
        )
        .unwrap();
        assert_eq!(validated.info.id, "acme");
        assert_eq!(validated.info.display_name, "Acme");
        assert_eq!(validated.info.adapter, "openai");
        assert_eq!(validated.info.auth, ProviderAuthKind::ApiKey);
        assert_eq!(
            validated.info.default_base_url.as_deref(),
            Some("https://api.example.com/v1/")
        );
        assert_eq!(validated.model.as_deref(), Some("acme-coder"));
        assert_eq!(validated.context_window_tokens, Some(200_000));
        assert_eq!(validated.effort, Some(EffortLevel::High));
        assert_eq!(validated.temperature.and_then(|t| t.effective()), Some(0.4));

        let mut settings = AppSettings::default();
        settings.upsert_custom_provider(
            &validated.info.id,
            Some(validated.info.display_name.clone()),
            Some(validated.info.adapter.clone()),
            Some(validated.base_url.clone()),
            Some(validated.requires_api_key),
            Some("acme-coder"),
        );
        settings.upsert_custom_provider(
            &validated.info.id,
            Some(validated.info.display_name.clone()),
            Some(validated.info.adapter.clone()),
            Some(validated.base_url.clone()),
            Some(validated.requires_api_key),
            Some("acme-pro"),
        );

        let mut catalog = ProviderCatalog::new();
        catalog.apply_settings(&settings);
        let provider = catalog
            .provider("acme")
            .expect("custom provider must load from settings without plaintext key");
        assert_eq!(provider.display_name, "Acme");
        assert_eq!(
            provider.default_base_url.as_deref(),
            Some("https://api.example.com/v1/")
        );
        assert_eq!(settings.provider_model("acme"), Some("acme-pro"));
        assert!(settings.recent_models_for("acme").is_empty());

        let bad_temp = validate_custom_provider_spec(
            CustomProviderSpec {
                id: None,
                display_name: "Acme".to_string(),
                adapter: "openai".to_string(),
                base_url: "https://api.example.com/v1/".to_string(),
                api_key: None,
                requires_api_key: Some(false),
                model: None,
                context_window_tokens: None,
                effort: None,
                temperature: Some(3.0),
            },
            false,
        );
        assert!(bad_temp.is_err());

        let bad_window = validate_custom_provider_spec(
            CustomProviderSpec {
                id: None,
                display_name: "Acme".to_string(),
                adapter: "openai".to_string(),
                base_url: "https://api.example.com/v1/".to_string(),
                api_key: None,
                requires_api_key: Some(false),
                model: Some("acme-coder".to_string()),
                context_window_tokens: Some(0),
                effort: None,
                temperature: None,
            },
            false,
        );
        assert!(bad_window.is_err());

        assert!(is_bundled_provider("openai"));
        assert!(!is_bundled_provider("acme"));

        let mut runtime = RuntimeProviderState::from_settings(&settings, ProviderCatalog::new());
        runtime.active_provider = "acme".to_string();
        assert!(runtime.remove_custom_provider("acme"));
        assert!(runtime.catalog.provider("acme").is_none());
        assert_ne!(runtime.active_provider, "acme");

        assert!(settings.remove_custom_provider("acme"));
        assert!(!settings.providers.contains_key("acme"));
        assert!(settings.active_provider.is_none());
        assert!(settings.active_model.is_none());
    }

    #[test]
    fn apply_probed_models_updates_capabilities_and_preserves_user_context_override() {
        let mut settings = AppSettings::default();
        settings.set_model_context_window("llama-cpp", "model-override", Some(65_536));

        let mut catalog = ProviderCatalog::new();
        catalog.apply_settings(&settings);

        let probed = vec![
            ProbedModelInfo {
                id: "model-probed".to_string(),
                load_state: ModelLoadState::Loaded,
                context_window: Some(131_072),
                n_ctx_train: Some(262_144),
                effort_levels: Some(vec![EffortLevel::Low, EffortLevel::High]),
                supports_vision: Some(true),
                supports_tools: Some(true),
                default_temperature: Some(0.7),
                default_top_p: Some(0.95),
                default_top_k: Some(64),
            },
            ProbedModelInfo {
                id: "model-override".to_string(),
                load_state: ModelLoadState::Loaded,
                context_window: Some(131_072),
                n_ctx_train: Some(262_144),
                effort_levels: Some(Vec::new()),
                supports_vision: Some(false),
                supports_tools: Some(false),
                ..ProbedModelInfo::default()
            },
        ];

        catalog.apply_probed_models("llama-cpp", &probed, &settings);

        let m1 = catalog.model_info("llama-cpp", "model-probed").unwrap();
        assert_eq!(m1.context_window, Some(131_072));
        assert_eq!(
            m1.effort_levels.as_deref(),
            Some(&[EffortLevel::Low, EffortLevel::High][..])
        );
        assert!(m1.supports_vision());
        assert!(m1.supports_tools());

        let m2 = catalog.model_info("llama-cpp", "model-override").unwrap();
        assert_eq!(m2.context_window, Some(65_536));
        assert!(!m2.supports_reasoning());
        assert!(!m2.supports_vision());
        assert!(!m2.supports_tools());
    }

    #[test]
    fn tracks_model_history_excludes_llama_cpp_and_custom_providers() {
        assert!(!tracks_model_history("llama-cpp"));
        assert!(!tracks_model_history("llamacpp"));
        assert!(!tracks_model_history("acme"));
        assert!(tracks_model_history("openai"));
        assert!(tracks_model_history("opencode"));
    }

    #[test]
    fn sync_provider_models_adds_multiple_and_removes_deleted_presets() {
        let settings = AppSettings::default();
        let mut catalog = ProviderCatalog::new();

        let initial = vec![
            ProbedModelInfo {
                id: "model-a".to_string(),
                context_window: Some(32_768),
                ..ProbedModelInfo::default()
            },
            ProbedModelInfo {
                id: "model-b".to_string(),
                context_window: Some(65_536),
                ..ProbedModelInfo::default()
            },
        ];
        catalog.sync_provider_models("llama-cpp", &initial, &settings);
        assert_eq!(catalog.models_for_provider("llama-cpp").len(), 2);

        let updated = vec![ProbedModelInfo {
            id: "model-b".to_string(),
            context_window: Some(131_072),
            ..ProbedModelInfo::default()
        }];
        catalog.sync_provider_models("llama-cpp", &updated, &settings);
        assert!(catalog.model_info("llama-cpp", "model-a").is_none());
        let b = catalog.model_info("llama-cpp", "model-b").unwrap();
        assert_eq!(b.context_window, Some(131_072));
    }
}
