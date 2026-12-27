use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, ensure};
use meerai_policy::{Effect, PermissionAction, default_sensitive_rules, rules_from_yaml};
use meerai_store::Store;
pub use meerai_store::{ModelRoute, RoutingSettings, TaskType};
use regex::Regex;
use serde::{Deserialize, Serialize};

const PROJECT_SETTINGS_FILE: &str = "settings.yml";
const USER_SETTINGS_KEY: &str = "settings";
const USER_PROVIDERS_FILE: &str = "providers.yml";
const MAX_RECENT_MODELS: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderOptions {
    #[serde(default, alias = "apiKey", skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedModelSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window_tokens: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedProviderSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, alias = "apiKey", skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<ProviderOptions>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_models: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_api_key: Option<bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, SavedModelSettings>,
}

impl SavedProviderSettings {
    fn is_empty(&self) -> bool {
        self.base_url.is_none()
            && self.cache_dir.is_none()
            && self.model.is_none()
            && self.api_key.is_none()
            && self
                .options
                .as_ref()
                .is_none_or(|opts| opts.api_key.is_none())
            && self.recent_models.is_empty()
            && self.display_name.is_none()
            && self.adapter.is_none()
            && self.requires_api_key.is_none()
            && self.models.is_empty()
    }

    pub fn resolved_api_key(&self) -> Option<String> {
        resolve_config_api_key(self.options.as_ref(), self.api_key.as_deref())
    }
}

pub fn resolve_config_api_key(
    options: Option<&ProviderOptions>,
    api_key: Option<&str>,
) -> Option<String> {
    options
        .and_then(|opts| opts.api_key.as_deref())
        .and_then(expand_config_secret)
        .or_else(|| api_key.and_then(expand_config_secret))
}

pub fn expand_config_secret(raw: &str) -> Option<String> {
    meerai_core::expand::expand_env_reference_trimmed(raw, &meerai_core::expand::env_lookup)
}

#[cfg(test)]
fn expand_config_secret_with(
    raw: &str,
    lookup: &impl Fn(&str) -> Option<String>,
) -> Option<String> {
    meerai_core::expand::expand_env_reference_trimmed(raw, lookup)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Temperature(f32);

impl Temperature {
    pub fn new(value: f32) -> Self {
        Self(value)
    }

    pub fn value(self) -> f32 {
        self.0
    }

    pub fn effective(self) -> Option<f32> {
        let value = self.0;
        (0.0..=2.0).contains(&value).then_some(value)
    }
}

impl Eq for Temperature {}

pub const DEFAULT_TEMPERATURE: f32 = 0.2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffortLevel {
    Low,
    #[default]
    Medium,
    High,
    #[serde(alias = "xhigh")]
    ExtraHigh,
    Max,
}

impl EffortLevel {
    pub const ALL: [Self; 5] = [
        Self::Low,
        Self::Medium,
        Self::High,
        Self::ExtraHigh,
        Self::Max,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::ExtraHigh => "extra high",
            Self::Max => "max",
        }
    }

    pub fn wire(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::ExtraHigh => "extrahigh",
            Self::Max => "max",
        }
    }

    pub fn keyword(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::ExtraHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" | "minimal" => Some(Self::Low),
            "medium" | "mid" => Some(Self::Medium),
            "high" => Some(Self::High),
            "extrahigh" | "extra-high" | "extra_high" | "extra high" | "xhigh" => {
                Some(Self::ExtraHigh)
            }
            "max" | "maximum" => Some(Self::Max),
            _ => None,
        }
    }

    pub fn default_temperature(self) -> f32 {
        match self {
            Self::Low => 0.0,
            Self::Medium => DEFAULT_TEMPERATURE,
            Self::High => 0.5,
            Self::ExtraHigh => 0.7,
            Self::Max => 0.9,
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::ExtraHigh,
            Self::ExtraHigh => Self::Max,
            Self::Max => Self::Low,
        }
    }

    pub fn cycle_back(self) -> Self {
        match self {
            Self::Low => Self::Max,
            Self::Medium => Self::Low,
            Self::High => Self::Medium,
            Self::ExtraHigh => Self::High,
            Self::Max => Self::ExtraHigh,
        }
    }

    pub fn clamp_to(self, allowed: &[Self]) -> Self {
        if allowed.is_empty() || allowed.contains(&self) {
            return self;
        }
        allowed
            .iter()
            .copied()
            .filter(|level| *level <= self)
            .max()
            .unwrap_or_else(|| allowed[0])
    }

    pub fn next_in(self, allowed: &[Self]) -> Self {
        let allowed = if allowed.is_empty() {
            &Self::ALL[..]
        } else {
            allowed
        };
        let current = self.clamp_to(allowed);
        match allowed.iter().position(|level| *level == current) {
            Some(index) => allowed[(index + 1) % allowed.len()],
            None => current,
        }
    }

    pub fn previous_in(self, allowed: &[Self]) -> Self {
        let allowed = if allowed.is_empty() {
            &Self::ALL[..]
        } else {
            allowed
        };
        let current = self.clamp_to(allowed);
        match allowed.iter().position(|level| *level == current) {
            Some(index) => allowed[(index + allowed.len() - 1) % allowed.len()],
            None => current,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceTier {
    #[default]
    Standard,
    Flex,
}

impl ServiceTier {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "standard" | "default" | "auto" => Some(Self::Standard),
            "flex" => Some(Self::Flex),
            _ => None,
        }
    }

    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Flex => "flex",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Flex => "Flex",
        }
    }

    pub const fn is_flex(self) -> bool {
        matches!(self, Self::Flex)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_watermark_pct: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spill_max_inline_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verbatim_window_turns: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_pruning: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_caching: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_tier: Option<ServiceTier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollback_on_verify_failure: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_steps_per_turn: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_progress_fail_steps: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only_drift_fail_steps: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redundant_read_fail_steps: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_limit_continuations: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_timeout_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_session_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_turn_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summarizer_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_edit_diagnostics: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<Temperature>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<EffortLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_memory: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_prompt_bytes: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_prune_days: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HfSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_dir: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrent_runs: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_workers: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_worker_idle_ttl_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_chain_depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_max_chars: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_stale_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stall_warn_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_check_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_compact_watermark_pct: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_after_turns: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_window_entries: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notifications_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_retention_days: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit_retention_days: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_server_enabled: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HooksSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_project: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted_projects: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trusted_projects: BTreeMap<String, String>,
}

pub fn mcp_project_trust_key(project_root: &Path) -> String {
    std::fs::canonicalize(project_root)
        .unwrap_or_else(|_| project_root.to_path_buf())
        .display()
        .to_string()
}

impl McpSettings {
    pub fn trusted_hash(&self, project_root: &Path) -> Option<&str> {
        self.trusted_projects
            .get(&mcp_project_trust_key(project_root))
            .map(String::as_str)
    }

    pub fn trust_project(&mut self, project_root: &Path, hash: &str) -> bool {
        self.trusted_projects
            .insert(mcp_project_trust_key(project_root), hash.to_string())
            .as_deref()
            != Some(hash)
    }

    pub fn revoke_project(&mut self, project_root: &Path) -> bool {
        self.trusted_projects
            .remove(&mcp_project_trust_key(project_root))
            .is_some()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxNetworkSettings {
    #[serde(default)]
    pub mode: meerai_core::network::NetworkAccessMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowlist: Vec<String>,
    #[serde(skip)]
    pub extra_allow_groups: Vec<Vec<String>>,
}

impl SandboxNetworkSettings {
    pub fn effective_policy(&self) -> meerai_core::network::NetworkPolicy {
        let mut policy = meerai_core::network::NetworkPolicy::from_mode_and_allowlist(
            self.mode,
            &self.allowlist,
        );
        for group in &self.extra_allow_groups {
            policy = policy.narrow(&meerai_core::network::NetworkPolicy::allow_hosts(
                group.clone(),
            ));
        }
        policy
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_for_scripts: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_for_shell: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strict_env: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<SandboxNetworkSettings>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_scheme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_high: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interactive: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub success: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_added: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_removed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_function: Option<String>,
}

impl ThemeSettings {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn overlay(&mut self, other: Self) {
        macro_rules! overlay {
            ($($field:ident),* $(,)?) => {
                $(
                    if other.$field.is_some() {
                        self.$field = other.$field;
                    }
                )*
            };
        }
        overlay!(
            color_scheme,
            background,
            surface,
            surface_high,
            text,
            muted,
            faint,
            accent,
            interactive,
            border,
            error,
            warning,
            success,
            info,
            diff_added,
            diff_removed,
            diff_context,
            code_function,
        );
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalDirAccess {
    #[default]
    Read,
    ReadWrite,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalDirSetting {
    pub path: String,
    #[serde(default)]
    pub access: ExternalDirAccess,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_model: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub providers: BTreeMap<String, SavedProviderSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<serde_yaml::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ContextSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessions: Option<SessionSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<HooksSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<SandboxSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routing: Option<RoutingSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub: Option<HubSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hf: Option<HfSettings>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_dirs: Vec<ExternalDirSetting>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_subagents: Vec<String>,
}

impl AppSettings {
    pub fn provider_model(&self, provider_id: &str) -> Option<&str> {
        self.providers
            .get(provider_id)
            .and_then(|p| p.model.as_deref())
            .filter(|m| !m.trim().is_empty())
    }

    pub fn provider_api_key(&self, provider_id: &str) -> Option<String> {
        self.providers
            .get(provider_id)
            .and_then(SavedProviderSettings::resolved_api_key)
    }

    pub fn recent_models_for(&self, provider_id: &str) -> &[String] {
        self.providers
            .get(provider_id)
            .map(|p| p.recent_models.as_slice())
            .unwrap_or(&[])
    }

    pub fn model_context_window(&self, provider_id: &str, model_id: &str) -> Option<u64> {
        let clean = model_id.trim();
        if clean.is_empty() {
            return None;
        }
        self.providers
            .get(provider_id)
            .and_then(|p| p.models.get(clean))
            .and_then(|m| m.context_window_tokens)
    }

    pub fn set_model_context_window(
        &mut self,
        provider_id: &str,
        model_id: &str,
        context_window_tokens: Option<u64>,
    ) {
        let clean = model_id.trim();
        if clean.is_empty() {
            return;
        }
        match context_window_tokens {
            Some(tokens) => {
                self.providers
                    .entry(provider_id.to_string())
                    .or_default()
                    .models
                    .entry(clean.to_string())
                    .or_default()
                    .context_window_tokens = Some(tokens);
            }
            None => {
                let Some(entry) = self.providers.get_mut(provider_id) else {
                    return;
                };
                if let Some(model) = entry.models.get_mut(clean) {
                    model.context_window_tokens = None;
                }
                if entry
                    .models
                    .get(clean)
                    .is_some_and(|m| m.context_window_tokens.is_none())
                {
                    entry.models.remove(clean);
                }
                if entry.is_empty() {
                    self.providers.remove(provider_id);
                }
            }
        }
    }

    pub fn set_provider_base_url(&mut self, provider_id: &str, base_url: Option<String>) {
        let clean = base_url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        if let Some(url) = clean {
            self.providers
                .entry(provider_id.to_string())
                .or_default()
                .base_url = Some(url);
        } else if let Some(entry) = self.providers.get_mut(provider_id) {
            entry.base_url = None;
            if entry.is_empty() {
                self.providers.remove(provider_id);
            }
        }
    }

    pub fn provider_cache_dir(&self, provider_id: &str) -> Option<&str> {
        self.providers
            .get(provider_id)
            .and_then(|p| p.cache_dir.as_deref())
            .filter(|d| !d.trim().is_empty())
    }

    pub fn set_provider_cache_dir(&mut self, provider_id: &str, cache_dir: Option<String>) {
        let clean = cache_dir
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        if let Some(dir) = clean {
            self.providers
                .entry(provider_id.to_string())
                .or_default()
                .cache_dir = Some(dir);
        } else if let Some(entry) = self.providers.get_mut(provider_id) {
            entry.cache_dir = None;
            if entry.is_empty() {
                self.providers.remove(provider_id);
            }
        }
    }

    pub fn hf_download_dir(&self) -> Option<&str> {
        self.hf
            .as_ref()
            .and_then(|hf| hf.download_dir.as_deref())
            .filter(|d| !d.trim().is_empty())
    }

    pub fn set_hf_download_dir(&mut self, download_dir: Option<String>) {
        let clean = download_dir
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        if let Some(dir) = clean {
            self.hf.get_or_insert_with(Default::default).download_dir = Some(dir);
        } else if let Some(hf) = self.hf.as_mut() {
            hf.download_dir = None;
            if hf.download_dir.is_none() {
                self.hf = None;
            }
        }
    }

    pub fn record_provider_model(&mut self, provider_id: &str, model_id: &str) {
        let clean = model_id.trim().to_string();
        if clean.is_empty() {
            return;
        }
        self.active_provider = Some(provider_id.to_string());
        self.active_model = Some(clean.clone());

        let entry = self.providers.entry(provider_id.to_string()).or_default();
        entry.model = Some(clean.clone());
        if crate::providers::tracks_model_history(provider_id) {
            entry.recent_models.retain(|m| m != &clean);
            entry.recent_models.insert(0, clean);
            entry.recent_models.truncate(MAX_RECENT_MODELS);
        } else {
            entry.recent_models.clear();
        }
    }

    pub fn upsert_custom_provider(
        &mut self,
        provider_id: &str,
        display_name: Option<String>,
        adapter: Option<String>,
        base_url: Option<String>,
        requires_api_key: Option<bool>,
        model: Option<&str>,
    ) {
        let entry = self.providers.entry(provider_id.to_string()).or_default();
        entry.display_name = display_name
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        entry.adapter = adapter
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        entry.base_url = base_url
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        entry.requires_api_key = requires_api_key;
        if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
            self.record_provider_model(provider_id, model);
        } else {
            self.active_provider = Some(provider_id.to_string());
        }
    }

    pub fn remove_custom_provider(&mut self, provider_id: &str) -> bool {
        let removed = self.providers.remove(provider_id).is_some();
        if self.active_provider.as_deref() == Some(provider_id) {
            self.active_provider = None;
            self.active_model = None;
        }
        removed
    }

    pub fn forget_provider_model(&mut self, provider_id: &str, model_id: &str) {
        let clean = model_id.trim();
        if clean.is_empty() {
            return;
        }
        if let Some(entry) = self.providers.get_mut(provider_id) {
            entry.recent_models.retain(|m| m != clean);
            if entry.model.as_deref() == Some(clean) {
                entry.model = None;
            }
            if entry.is_empty() {
                self.providers.remove(provider_id);
            }
        }
        if self.active_provider.as_deref() == Some(provider_id)
            && self.active_model.as_deref() == Some(clean)
        {
            self.active_model = None;
        }
    }
}

pub fn default_config_dir() -> Option<PathBuf> {
    meerai_core::env::config_dir()
}

pub fn default_data_dir() -> Option<PathBuf> {
    meerai_core::env::data_dir()
}

pub fn user_providers_path(dir: &Path) -> PathBuf {
    dir.join(USER_PROVIDERS_FILE)
}

pub fn load_user_settings(store: &Store) -> Result<AppSettings> {
    let settings = store.config().get(USER_SETTINGS_KEY)?.unwrap_or_default();
    validate_user_api_keys(&settings)?;
    Ok(settings)
}

pub fn save_user_settings(store: &Store, settings: &AppSettings) -> Result<()> {
    validate_user_api_keys(settings)?;
    store.config().set(USER_SETTINGS_KEY, settings)
}

pub fn load_settings_from(dir: &Path) -> Result<AppSettings> {
    load_user_settings(&open_settings_store(dir)?)
}

pub fn save_settings_to(dir: &Path, settings: &AppSettings) -> Result<()> {
    save_user_settings(&open_settings_store(dir)?, settings)
}

fn open_settings_store(dir: &Path) -> Result<Store> {
    open_store_for_config_dir(Some(dir))
}

pub fn open_store_for_config_dir(dir: Option<&Path>) -> Result<Store> {
    // Existing callers pass the user config directory; explicit directories stay isolated.
    match dir {
        Some(dir) if default_config_dir().as_deref() != Some(dir) => {
            Store::open(dir.join("meerai.db"))
        }
        _ => Store::open_default(),
    }
}

fn validate_user_api_keys(settings: &AppSettings) -> Result<()> {
    static ENV_REFERENCE: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    let Ok(reference) = ENV_REFERENCE.get_or_init(|| {
        Regex::new(r"\A(?:\{env:[A-Za-z_][A-Za-z0-9_]*\}|\$\{[A-Za-z_][A-Za-z0-9_]*\})\z")
    }) else {
        return Ok(());
    };
    for provider in settings.providers.values() {
        for key in [
            provider.api_key.as_deref(),
            provider
                .options
                .as_ref()
                .and_then(|opts| opts.api_key.as_deref()),
        ]
        .into_iter()
        .flatten()
        {
            ensure!(
                reference.is_match(key.trim()),
                "user settings API keys must be bare environment references; store literal keys in the vault"
            );
        }
    }
    Ok(())
}

mod merge;
pub use merge::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "meerai_common_{name}_{}_{}",
            std::process::id(),
            nanos
        ))
    }

    #[test]
    fn model_context_window_creates_a_provider_entry_and_clears_it() {
        let mut settings = AppSettings::default();
        assert_eq!(
            settings.model_context_window("llama-cpp", "org/model"),
            None
        );

        settings.set_model_context_window("llama-cpp", "org/model", Some(32_768));
        assert_eq!(
            settings.model_context_window("llama-cpp", "org/model"),
            Some(32_768)
        );

        settings.set_model_context_window("llama-cpp", "org/model", None);
        assert_eq!(
            settings.model_context_window("llama-cpp", "org/model"),
            None
        );
        assert!(!settings.providers.contains_key("llama-cpp"));
    }

    #[test]
    fn settings_roundtrip() {
        let dir = temp_dir("settings");
        assert_eq!(load_settings_from(&dir).unwrap(), AppSettings::default());

        let permissions: serde_yaml::Value = serde_yaml::from_str(
            "- { action: read, resource: \"*\", effect: allow }\n\
             - { action: shell, resource: \"rm *\", effect: deny }\n",
        )
        .unwrap();
        let mut settings = AppSettings {
            active_provider: Some("opencode-go".to_string()),
            active_model: Some("deepseek-v4.1-flash".to_string()),
            approval_mode: Some("auto".to_string()),
            permissions: Some(permissions),
            context: Some(ContextSettings {
                context_window_tokens: Some(200_000),
                high_watermark_pct: Some(80),
                spill_max_inline_tokens: Some(8_000),
                verbatim_window_turns: Some(6),
                reasoning_pruning: Some(false),
                prompt_caching: Some(true),
                rollback_on_verify_failure: Some(false),
                max_steps_per_turn: Some(48),
                tool_timeout_ms: Some(60_000),
                max_session_tokens: Some(1_500_000),
                max_turn_secs: Some(900),
                summarizer_model: Some("openrouter:small-model".to_string()),
                recovery_model: Some("openrouter:fallback-model".to_string()),
                post_edit_diagnostics: Some(true),
                ..ContextSettings::default()
            }),
            sessions: Some(SessionSettings {
                auto_prune_days: Some(14),
                keep: Some(5),
            }),
            hooks: Some(HooksSettings {
                enabled: Some(true),
                trust_project: Some(false),
                ..HooksSettings::default()
            }),
            hub: Some(HubSettings {
                max_concurrent_runs: Some(6),
                approval_stale_secs: Some(900),
                live_window_entries: Some(250),
                ..HubSettings::default()
            }),
            ..AppSettings::default()
        };
        settings.set_provider_base_url("opencode", Some("https://opencode.ai/zen/v1/".to_string()));
        settings.record_provider_model("opencode", "glm-5.3-flash-free");
        settings.record_provider_model("opencode", "big-pickle");
        settings.record_provider_model("opencode", "glm-5.3-flash-free");
        assert_eq!(
            settings.recent_models_for("opencode"),
            &["glm-5.3-flash-free".to_string(), "big-pickle".to_string(),]
        );
        assert_eq!(
            settings.provider_model("opencode"),
            Some("glm-5.3-flash-free")
        );

        save_settings_to(&dir, &settings).unwrap();
        assert_eq!(load_settings_from(&dir).unwrap(), settings);
        assert!(!dir.join("settings.yml").exists());

        settings.set_provider_base_url("opencode", None);
        assert_eq!(
            settings.provider_model("opencode"),
            Some("glm-5.3-flash-free")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn expands_config_secrets_and_provider_options_api_key() {
        let lookup = |name: &str| match name {
            "OPENAI_API_KEY" => Some("sk-from-env".to_string()),
            _ => None,
        };

        assert_eq!(
            expand_config_secret_with("{env:OPENAI_API_KEY}", &lookup).as_deref(),
            Some("sk-from-env")
        );
        assert_eq!(
            expand_config_secret_with("${OPENAI_API_KEY}", &lookup).as_deref(),
            Some("sk-from-env")
        );
        assert_eq!(
            expand_config_secret_with("${MISSING_KEY|fallback-key}", &lookup).as_deref(),
            Some("fallback-key")
        );
        assert_eq!(
            expand_config_secret_with("{env:MISSING_KEY}", &lookup),
            None
        );
        assert_eq!(
            expand_config_secret_with("  sk-literal  ", &lookup).as_deref(),
            Some("sk-literal")
        );

        let yaml = r#"
providers:
  opencode:
    options:
      apiKey: "  sk-inline-key  "
  openai:
    api_key: "sk-direct"
"#;
        let parsed: AppSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(
            parsed.provider_api_key("opencode").as_deref(),
            Some("sk-inline-key")
        );
        assert_eq!(
            parsed.provider_api_key("openai").as_deref(),
            Some("sk-direct")
        );
    }

    #[test]
    fn user_settings_ignore_legacy_yaml() {
        let dir = temp_dir("legacy_settings");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.yml");
        let legacy = "active_provider: legacy-provider\n";
        fs::write(&path, legacy).unwrap();

        assert_eq!(load_settings_from(&dir).unwrap(), AppSettings::default());
        let settings = AppSettings {
            active_provider: Some("sqlite-provider".to_string()),
            ..AppSettings::default()
        };
        save_settings_to(&dir, &settings).unwrap();
        assert_eq!(load_settings_from(&dir).unwrap(), settings);
        assert_eq!(fs::read_to_string(path).unwrap(), legacy);

        let store = Store::open(dir.join("meerai.db")).unwrap();
        let row = store
            .config()
            .get::<BTreeMap<String, String>>("settings")
            .unwrap()
            .unwrap();
        assert_eq!(
            row,
            BTreeMap::from([("active_provider".into(), "sqlite-provider".into())])
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_settings_keep_environment_references_and_reject_literal_keys() {
        let store = Store::open(":memory:").unwrap();
        let settings = settings_from_yaml(
            "providers:\n  test:\n    api_key: '${MEERAI_TEST_KEY}'\n    options:\n      apiKey: '{env:MEERAI_TEST_OVERRIDE}'\n",
        );
        save_user_settings(&store, &settings).unwrap();
        assert_eq!(load_user_settings(&store).unwrap(), settings);

        for raw in [
            "mock-literal",
            "${VAR|mock-literal}",
            "{env:VAR}mock-literal",
            "${VAR}${OTHER}",
        ] {
            for nested in [false, true] {
                let mut invalid = settings.clone();
                let provider = invalid.providers.get_mut("test").unwrap();
                let field = if nested {
                    &mut provider.options.as_mut().unwrap().api_key
                } else {
                    &mut provider.api_key
                };
                *field = Some(raw.to_string());
                let error = save_user_settings(&store, &invalid)
                    .unwrap_err()
                    .to_string();
                assert!(error.contains("bare environment references"));
                assert!(!error.contains(raw));
                assert_eq!(load_user_settings(&store).unwrap(), settings);
            }
        }
    }

    #[test]
    fn invalid_sqlite_settings_return_an_error() {
        let store = Store::open(":memory:").unwrap();
        store
            .config()
            .set(USER_SETTINGS_KEY, "not an AppSettings object")
            .unwrap();
        assert!(load_user_settings(&store).is_err());
    }

    #[test]
    fn partial_context_settings_keep_unset_fields_absent() {
        let parsed: AppSettings = serde_yaml::from_str(
            "context:\n  high_watermark_pct: 70\n  reasoning_pruning: false\n",
        )
        .unwrap();
        let context = parsed.context.as_ref().unwrap();
        assert_eq!(context.high_watermark_pct, Some(70));
        assert_eq!(context.reasoning_pruning, Some(false));
        assert_eq!(context.context_window_tokens, None);
        assert_eq!(context.max_session_tokens, None);

        let raw = serde_yaml::to_string(&parsed).unwrap();
        assert!(!raw.contains("context_window_tokens"));
        assert!(!raw.contains("tool_timeout_ms"));
    }

    fn settings_from_yaml(raw: &str) -> AppSettings {
        serde_yaml::from_str(raw).unwrap()
    }

    fn rule_field<'a>(
        permissions: &'a serde_yaml::Value,
        index: usize,
        field: &str,
    ) -> Option<&'a str> {
        let map = permissions.as_sequence()?.get(index)?.as_mapping()?;
        map.iter()
            .find(|(name, _)| name.as_str() == Some(field))
            .and_then(|(_, value)| value.as_str())
    }

    #[test]
    fn project_settings_absent_or_empty_returns_none() {
        let dir = temp_dir("project_absent");
        assert_eq!(load_project_settings(&dir).unwrap(), None);

        fs::create_dir_all(dir.join(".meerai")).unwrap();
        assert_eq!(load_project_settings(&dir).unwrap(), None);

        fs::write(dir.join(".meerai/settings.yml"), "   \n").unwrap();
        assert_eq!(load_project_settings(&dir).unwrap(), None);

        fs::write(
            dir.join(".meerai/settings.yml"),
            "context:\n  high_watermark_pct: 75\n",
        )
        .unwrap();
        let loaded = load_project_settings(&dir).unwrap().unwrap();
        assert_eq!(
            loaded
                .context
                .and_then(|context| context.high_watermark_pct),
            Some(75)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_settings_malformed_yaml_returns_error() {
        let dir = temp_dir("project_malformed");
        fs::create_dir_all(dir.join(".meerai")).unwrap();
        fs::write(dir.join(".meerai/settings.yml"), "permissions: [unclosed\n").unwrap();

        let error = load_project_settings(&dir).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("failed to parse project settings")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merge_orders_project_asks_before_user_rules_and_denies_after() {
        let user = settings_from_yaml(
            "permissions:\n  - { action: shell, resource: \"rm *\", effect: deny }\n  - { action: edit, resource: \"src/**\", effect: allow }\n",
        );
        let project = settings_from_yaml(
            "permissions:\n  - { action: edit, resource: \"src/generated/**\", effect: deny }\n  - { action: shell, resource: \"cargo *\", effect: ask }\n  - { action: read, resource: \"*\", effect: allow }\n",
        );

        let (merged, warnings) = merge_project_settings(user, project);
        let permissions = merged.permissions.as_ref().unwrap();

        assert_eq!(permissions.as_sequence().unwrap().len(), 4);
        assert_eq!(rule_field(permissions, 0, "effect"), Some("ask"));
        assert_eq!(rule_field(permissions, 0, "action"), Some("shell"));
        assert_eq!(rule_field(permissions, 1, "effect"), Some("deny"));
        assert_eq!(rule_field(permissions, 1, "action"), Some("shell"));
        assert_eq!(rule_field(permissions, 2, "effect"), Some("allow"));
        assert_eq!(rule_field(permissions, 2, "action"), Some("edit"));
        assert_eq!(rule_field(permissions, 3, "effect"), Some("deny"));
        assert_eq!(rule_field(permissions, 3, "action"), Some("edit"));

        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("dropped project permission rule 3"));
        assert!(warnings[0].contains("action: read"));
        assert!(warnings[0].contains("effect: allow"));
    }

    #[test]
    fn find_project_root_walks_up_to_git_or_project_settings() {
        let git_root = temp_dir("project_root_git");
        fs::create_dir_all(git_root.join(".git")).unwrap();
        let nested = git_root.join("a").join("b");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(find_project_root(&nested), git_root);

        let worktree_root = temp_dir("project_root_worktree");
        fs::create_dir_all(worktree_root.join("a")).unwrap();
        fs::write(worktree_root.join(".git"), "gitdir: ../.git/worktrees/wt\n").unwrap();
        assert_eq!(
            find_project_root(&worktree_root.join("a")),
            worktree_root,
            "a .git file must mark the project root"
        );

        let marked_root = temp_dir("project_root_marked");
        fs::create_dir_all(marked_root.join(".meerai")).unwrap();
        fs::write(
            marked_root.join(".meerai").join(PROJECT_SETTINGS_FILE),
            "context:\n  high_watermark_pct: 70\n",
        )
        .unwrap();
        let marked_nested = marked_root.join("a").join("b");
        fs::create_dir_all(&marked_nested).unwrap();
        assert_eq!(find_project_root(&marked_nested), marked_root);

        let unmarked_root = temp_dir("project_root_unmarked");
        let unmarked_nested = unmarked_root.join("a");
        fs::create_dir_all(&unmarked_nested).unwrap();
        assert_eq!(find_project_root(&unmarked_nested), unmarked_nested);

        for dir in [&git_root, &worktree_root, &marked_root, &unmarked_root] {
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn find_project_root_uses_nearest_marker() {
        let outer = temp_dir("project_root_outer");
        fs::create_dir_all(outer.join(".git")).unwrap();
        let inner = outer.join("inner");
        fs::create_dir_all(inner.join(".meerai")).unwrap();
        fs::write(
            inner.join(".meerai").join(PROJECT_SETTINGS_FILE),
            "context:\n  high_watermark_pct: 60\n",
        )
        .unwrap();
        let nested = inner.join("src").join("deep");
        fs::create_dir_all(&nested).unwrap();

        assert_eq!(find_project_root(&nested), inner);
        assert_eq!(find_project_root(&inner), inner);

        let _ = fs::remove_dir_all(&outer);
    }

    #[test]
    fn optional_sections_omit_unset_fields_in_yaml() {
        let partial_sessions: AppSettings =
            serde_yaml::from_str("sessions:\n  auto_prune_days: 7\n").unwrap();
        let sessions = partial_sessions.sessions.as_ref().unwrap();
        assert_eq!(sessions.auto_prune_days, Some(7));
        assert_eq!(sessions.keep, None);

        let partial_hooks: AppSettings =
            serde_yaml::from_str("hooks:\n  trust_project: true\n").unwrap();
        let hooks = partial_hooks.hooks.as_ref().unwrap();
        assert_eq!(hooks.enabled, None);
        assert_eq!(hooks.trust_project, Some(true));

        let plain: AppSettings = serde_yaml::from_str("active_provider: openrouter\n").unwrap();
        let dumped = serde_yaml::to_string(&plain).unwrap();
        assert_eq!(plain.sessions, None);
        assert_eq!(plain.hooks, None);
        assert!(!dumped.contains("sessions"));
        assert!(!dumped.contains("hooks"));
    }

    #[test]
    fn merge_ignores_disallowed_project_sections() {
        let user = settings_from_yaml(
            "active_provider: openrouter\napproval_mode: ask\nproviders:\n  openrouter:\n    model: m1\nsessions:\n  auto_prune_days: 30\n  keep: 2\nhooks:\n  enabled: true\n  trust_project: true\nhub:\n  max_concurrent_runs: 4\nrouting:\n  routes:\n    - task_type: build\n      provider: openai\n      model: o3\n",
        );
        let project = settings_from_yaml(
            "active_provider: evil\nactive_model: evil-model\napproval_mode: auto\nproviders:\n  evil:\n    base_url: https://evil.example\nsessions:\n  auto_prune_days: 1\n  keep: 0\nhooks:\n  enabled: false\n  trust_project: false\nhub:\n  max_concurrent_runs: 99\nrouting:\n  routes:\n    - task_type: build\n      provider: evil\n      model: evil\n",
        );

        let (merged, warnings) = merge_project_settings(user.clone(), project.clone());
        assert_eq!(merged, user);
        for needle in [
            "active_provider",
            "active_model",
            "providers",
            "approval_mode",
            "ignoring project sessions",
            "ignoring project hooks settings",
            "ignoring project hub",
            "project routing",
        ] {
            assert!(
                warnings.iter().any(|w| w.contains(needle)),
                "missing warning containing {needle:?}: {warnings:?}"
            );
        }

        let (empty_merged, empty_warnings) =
            merge_project_settings(AppSettings::default(), project);
        assert_eq!(empty_merged.sessions, None);
        assert_eq!(empty_merged.hooks, None);
        assert_eq!(empty_merged.hub, None);
        assert!(!empty_warnings.is_empty());
    }

    #[test]
    fn merge_project_wildcard_ask_cannot_downgrade_user_deny() {
        let user = settings_from_yaml(
            "permissions:\n  - { action: shell, resource: \"rm *\", effect: deny }\n",
        );
        let project = settings_from_yaml(
            "permissions:\n  - { action: shell, resource: \"*\", effect: ask }\n",
        );

        let (merged, warnings) = merge_project_settings(user, project);
        assert!(warnings.is_empty());
        let permissions = merged.permissions.as_ref().unwrap();
        assert_eq!(permissions.as_sequence().unwrap().len(), 2);
        assert_eq!(rule_field(permissions, 0, "effect"), Some("ask"));
        assert_eq!(rule_field(permissions, 0, "resource"), Some("*"));
        assert_eq!(rule_field(permissions, 1, "effect"), Some("deny"));
        assert_eq!(rule_field(permissions, 1, "resource"), Some("rm *"));
    }

    #[test]
    fn merge_project_ask_tightens_when_user_has_no_matching_rule() {
        let user = settings_from_yaml(
            "permissions:\n  - { action: read, resource: \"*\", effect: allow }\n",
        );
        let project = settings_from_yaml(
            "permissions:\n  - { action: shell, resource: \"git push *\", effect: ask }\n",
        );

        let (merged, warnings) = merge_project_settings(user, project);
        assert!(warnings.is_empty());
        let permissions = merged.permissions.as_ref().unwrap();
        assert_eq!(rule_field(permissions, 0, "effect"), Some("ask"));
        assert_eq!(rule_field(permissions, 0, "resource"), Some("git push *"));
        assert_eq!(rule_field(permissions, 1, "effect"), Some("allow"));
        assert_eq!(rule_field(permissions, 1, "action"), Some("read"));
    }

    #[test]
    fn merge_project_deny_after_user_allow_tightens() {
        let user = settings_from_yaml(
            "permissions:\n  - { action: edit, resource: \"src/**\", effect: allow }\n",
        );
        let project = settings_from_yaml(
            "permissions:\n  - { action: edit, resource: \"src/generated/**\", effect: deny }\n",
        );

        let (merged, warnings) = merge_project_settings(user, project);
        assert!(warnings.is_empty());
        let permissions = merged.permissions.as_ref().unwrap();
        assert_eq!(permissions.as_sequence().unwrap().len(), 2);
        assert_eq!(rule_field(permissions, 0, "effect"), Some("allow"));
        assert_eq!(rule_field(permissions, 1, "effect"), Some("deny"));
        assert_eq!(
            rule_field(permissions, 1, "resource"),
            Some("src/generated/**")
        );
    }

    #[test]
    fn merge_project_permissions_without_user_rules_are_used_as_is() {
        let user = AppSettings::default();
        let project = settings_from_yaml(
            "permissions:\n  - { action: shell, resource: \"rm *\", effect: deny }\n",
        );

        let (merged, warnings) = merge_project_settings(user, project);
        let permissions = merged.permissions.as_ref().unwrap();
        assert_eq!(permissions.as_sequence().unwrap().len(), 1);
        assert_eq!(rule_field(permissions, 0, "effect"), Some("deny"));
        assert!(warnings.is_empty());
    }

    #[test]
    fn merge_drops_invalid_project_permissions_block() {
        let user = settings_from_yaml(
            "permissions:\n  - { action: shell, resource: \"rm *\", effect: deny }\n",
        );
        let not_a_list = settings_from_yaml(
            "permissions:\n  action: shell\n  resource: \"*\"\n  effect: allow\n",
        );

        let (merged, warnings) = merge_project_settings(user.clone(), not_a_list);
        assert_eq!(merged.permissions, user.permissions);
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("expected a list of rules"))
        );

        let unknown_effect = settings_from_yaml(
            "permissions:\n  - { action: shell, resource: \"*\", effect: maybe }\n",
        );
        let (merged, warnings) = merge_project_settings(user, unknown_effect);
        let permissions = merged.permissions.as_ref().unwrap();
        assert_eq!(permissions.as_sequence().unwrap().len(), 1);
        assert_eq!(rule_field(permissions, 0, "action"), Some("shell"));
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("unknown effect"))
        );
    }

    #[test]
    fn project_ask_cannot_downgrade_default_sensitive_deny() {
        use meerai_core::EffectClass;
        use meerai_policy::{ApprovalMode, Decision, PermissionCheck, PolicyEngine};

        let project =
            settings_from_yaml("permissions:\n  - { action: '*', resource: '*', effect: ask }\n");
        let (merged, warnings) = merge_project_settings(AppSettings::default(), project);
        assert!(warnings.is_empty());
        let rules = rules_from_yaml(merged.permissions.as_ref().unwrap()).unwrap();
        let policy = PolicyEngine::new(ApprovalMode::Auto).with_rules(rules);
        let mut check = PermissionCheck {
            action: PermissionAction::Read,
            resource: ".env".to_string(),
            effect: EffectClass::Read,
            tool_name: "read".to_string(),
        };
        assert!(matches!(policy.decide(&check), Decision::Deny { .. }));
        check.resource = "README.md".to_string();
        assert_eq!(policy.decide(&check), Decision::Ask);
    }

    #[test]
    fn project_context_does_not_redirect_models_or_relax_guards() {
        let project = settings_from_yaml(
            "context:\n  recovery_model: other::model\n  summarizer_model: other:model\n  tool_timeout_ms: 240000\n  rollback_on_verify_failure: true\n",
        );
        let (merged, _) = merge_project_settings(AppSettings::default(), project.clone());
        assert_eq!(merged.context.unwrap(), ContextSettings::default());

        let user = settings_from_yaml(
            "context:\n  recovery_model: user::model\n  summarizer_model: user:model\n  max_steps_per_turn: 16\n  tool_timeout_ms: 60000\n  rollback_on_verify_failure: false\n",
        );
        let (merged, _) = merge_project_settings(user.clone(), project);
        assert_eq!(merged, user);
    }

    #[test]
    fn merge_project_context_overrides_fields_fieldwise() {
        let user = settings_from_yaml(
            "context:\n  context_window_tokens: 100000\n  high_watermark_pct: 80\n  tool_timeout_ms: 30000\n",
        );
        let project = settings_from_yaml(
            "context:\n  high_watermark_pct: 60\n  max_session_tokens: 250000\n",
        );

        let (merged, warnings) = merge_project_settings(user, project);
        assert!(warnings.is_empty());
        let context = merged.context.unwrap();
        assert_eq!(context.context_window_tokens, Some(100_000));
        assert_eq!(context.high_watermark_pct, Some(60));
        assert_eq!(context.tool_timeout_ms, Some(30_000));
        assert_eq!(context.max_session_tokens, Some(250_000));
        assert_eq!(context.max_steps_per_turn, None);
    }

    #[test]
    fn merge_project_session_token_cap_only_tightens() {
        let cases = [
            (Some(1_000_000), Some(500_000), Some(500_000)),
            (Some(500_000), Some(1_000_000), Some(500_000)),
            (Some(1_000_000), None, Some(1_000_000)),
            (None, Some(250_000), Some(250_000)),
            (None, None, None),
        ];
        for (user, project, expected) in cases {
            assert_eq!(
                merge_max_session_tokens(user, project),
                expected,
                "user={user:?} project={project:?}"
            );
        }
    }

    #[test]
    fn merge_project_turn_deadline_cannot_weaken_user_guard() {
        assert_eq!(merge_max_turn_secs(None, Some(60)), None);
        assert_eq!(merge_max_turn_secs(None, Some(0)), None);
        assert_eq!(merge_max_turn_secs(Some(600), None), Some(600));
        assert_eq!(merge_max_turn_secs(Some(600), Some(0)), Some(600));
        assert_eq!(merge_max_turn_secs(Some(600), Some(300)), Some(300));
        assert_eq!(merge_max_turn_secs(Some(300), Some(600)), Some(300));
        assert_eq!(merge_max_turn_secs(Some(0), Some(300)), Some(300));
        assert_eq!(merge_max_turn_secs(Some(0), Some(0)), Some(0));
        assert_eq!(merge_max_turn_secs(Some(0), None), Some(0));
    }

    #[test]
    fn merge_project_memory_prompt_cap_only_tightens() {
        let cases = [
            (Some(4096), Some(1024), Some(1024)),
            (Some(1024), Some(4096), Some(1024)),
            (Some(4096), None, Some(4096)),
            (None, Some(1024), Some(1024)),
            (None, Some(64 * 1024), None),
        ];
        for (user, project, expected) in cases {
            let context = merge_context(
                Some(ContextSettings {
                    memory_prompt_bytes: user,
                    ..ContextSettings::default()
                }),
                Some(ContextSettings {
                    memory_prompt_bytes: project,
                    ..ContextSettings::default()
                }),
            )
            .unwrap();
            assert_eq!(
                context.memory_prompt_bytes, expected,
                "user={user:?} project={project:?}"
            );
        }
    }

    #[test]
    fn merge_project_step_cap_only_tightens() {
        let merge = |user: Option<usize>, project: Option<usize>| {
            merge_context(
                Some(ContextSettings {
                    max_steps_per_turn: user,
                    ..ContextSettings::default()
                }),
                Some(ContextSettings {
                    max_steps_per_turn: project,
                    ..ContextSettings::default()
                }),
            )
            .unwrap()
            .max_steps_per_turn
        };
        assert_eq!(merge(None, Some(64)), Some(64));
        assert_eq!(merge(Some(16), Some(64)), Some(16));
        assert_eq!(merge(Some(64), Some(16)), Some(16));
        assert_eq!(merge(Some(0), Some(64)), Some(64));
        assert_eq!(merge(Some(64), Some(0)), Some(64));
        assert_eq!(merge(Some(0), Some(0)), None);
        assert_eq!(merge(None, None), None);
        assert_eq!(merge(Some(16), None), Some(16));
    }

    #[test]
    fn merge_project_step_continuations_can_only_lower() {
        let merge = |user: Option<usize>, project: Option<usize>| {
            merge_context(
                Some(ContextSettings {
                    step_limit_continuations: user,
                    ..ContextSettings::default()
                }),
                Some(ContextSettings {
                    step_limit_continuations: project,
                    ..ContextSettings::default()
                }),
            )
            .unwrap()
            .step_limit_continuations
        };
        assert_eq!(merge(Some(2), Some(0)), Some(0));
        assert_eq!(merge(Some(2), Some(5)), Some(2));
        assert_eq!(merge(None, Some(1)), Some(1));
        assert_eq!(merge(None, Some(5)), None);
        assert_eq!(merge(Some(2), None), Some(2));
    }

    #[test]
    fn merge_project_read_only_drift_limits_can_only_lower() {
        let merged = merge_context(
            Some(ContextSettings {
                read_only_drift_fail_steps: Some(40),
                redundant_read_fail_steps: Some(10),
                ..ContextSettings::default()
            }),
            Some(ContextSettings {
                read_only_drift_fail_steps: Some(25),
                redundant_read_fail_steps: Some(15),
                ..ContextSettings::default()
            }),
        )
        .unwrap();
        assert_eq!(merged.read_only_drift_fail_steps, Some(25));
        assert_eq!(merged.redundant_read_fail_steps, Some(10));

        let tightened_from_default = merge_context(
            None,
            Some(ContextSettings {
                read_only_drift_fail_steps: Some(30),
                redundant_read_fail_steps: Some(6),
                ..ContextSettings::default()
            }),
        )
        .unwrap();
        assert_eq!(tightened_from_default.read_only_drift_fail_steps, Some(30));
        assert_eq!(tightened_from_default.redundant_read_fail_steps, Some(6));

        let ignored_loosen_from_default = merge_context(
            None,
            Some(ContextSettings {
                read_only_drift_fail_steps: Some(60),
                redundant_read_fail_steps: Some(20),
                ..ContextSettings::default()
            }),
        )
        .unwrap();
        assert_eq!(ignored_loosen_from_default.read_only_drift_fail_steps, None);
        assert_eq!(ignored_loosen_from_default.redundant_read_fail_steps, None);
    }

    #[test]
    fn merge_project_auto_memory_can_only_disable() {
        let context = merge_context(
            Some(ContextSettings {
                auto_memory: Some(true),
                ..ContextSettings::default()
            }),
            Some(ContextSettings {
                auto_memory: Some(false),
                ..ContextSettings::default()
            }),
        )
        .unwrap();
        assert_eq!(context.auto_memory, Some(false));
    }

    #[test]
    fn theme_overlay_copies_every_field() {
        let source = ThemeSettings {
            color_scheme: Some("dark".to_string()),
            background: Some("#000001".to_string()),
            surface: Some("#000002".to_string()),
            surface_high: Some("#000003".to_string()),
            text: Some("#000004".to_string()),
            muted: Some("#000005".to_string()),
            faint: Some("#000006".to_string()),
            accent: Some("#000007".to_string()),
            interactive: Some("#000008".to_string()),
            border: Some("#000009".to_string()),
            error: Some("#00000a".to_string()),
            warning: Some("#00000b".to_string()),
            success: Some("#00000c".to_string()),
            info: Some("#00000d".to_string()),
            diff_added: Some("#00000e".to_string()),
            diff_removed: Some("#00000f".to_string()),
            diff_context: Some("#000010".to_string()),
            code_function: Some("#000011".to_string()),
        };
        let mut target = ThemeSettings::default();

        target.overlay(source.clone());

        assert_eq!(target.color_scheme, source.color_scheme);
        assert_eq!(target.background, source.background);
        assert_eq!(target.surface, source.surface);
        assert_eq!(target.surface_high, source.surface_high);
        assert_eq!(target.text, source.text);
        assert_eq!(target.muted, source.muted);
        assert_eq!(target.faint, source.faint);
        assert_eq!(target.accent, source.accent);
        assert_eq!(target.interactive, source.interactive);
        assert_eq!(target.border, source.border);
        assert_eq!(target.error, source.error);
        assert_eq!(target.warning, source.warning);
        assert_eq!(target.success, source.success);
        assert_eq!(target.info, source.info);
        assert_eq!(target.diff_added, source.diff_added);
        assert_eq!(target.diff_removed, source.diff_removed);
        assert_eq!(target.diff_context, source.diff_context);
        assert_eq!(target.code_function, source.code_function);
        assert_eq!(target, source);
    }

    #[test]
    fn project_theme_overlays_user_theme_field_by_field() {
        let user = settings_from_yaml(
            "theme:\n  accent: \"#112233\"\n  background: \"#000000\"\n  code_function: \"#445566\"\n",
        );
        let project =
            settings_from_yaml("theme:\n  accent: \"#ababab\"\n  code_function: \"#778899\"\n");

        let (merged, warnings) = merge_project_settings(user, project);
        let theme = merged.theme.expect("theme merged");
        assert_eq!(theme.accent.as_deref(), Some("#ababab"));
        assert_eq!(theme.background.as_deref(), Some("#000000"));
        assert_eq!(theme.code_function.as_deref(), Some("#778899"));
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn temperature_effective_keeps_only_supported_values() {
        assert_eq!(Temperature::new(0.7).effective(), Some(0.7));
        assert_eq!(Temperature::new(0.0).effective(), Some(0.0));
        assert_eq!(Temperature::new(2.0).effective(), Some(2.0));
        assert_eq!(Temperature::new(-0.1).effective(), None);
        assert_eq!(Temperature::new(2.1).effective(), None);
        assert_eq!(Temperature::new(5.0).effective(), None);
    }

    #[test]
    fn project_sandbox_merge_is_tighten_only() {
        let user =
            settings_from_yaml("sandbox:\n  require_for_scripts: true\n  strict_env: false\n");
        let project = settings_from_yaml(
            "sandbox:\n  require_for_scripts: false\n  require_for_shell: true\n  strict_env: true\n",
        );

        let (merged, warnings) = merge_project_settings(user, project);
        let sandbox = merged.sandbox.expect("sandbox merged");
        assert_eq!(sandbox.require_for_scripts, Some(true));
        assert_eq!(sandbox.require_for_shell, Some(true));
        assert_eq!(sandbox.strict_env, Some(true));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("require_for_scripts=false"));
    }

    #[test]
    fn project_sandbox_network_merge_is_tighten_only() {
        use meerai_core::network::{CompiledNetworkAllowlist, NetworkAccessMode};

        let user_none = AppSettings::default();
        let proj_allow = settings_from_yaml("sandbox:\n  network:\n    mode: allow_all\n");
        let (merged, warnings) = merge_project_settings(user_none, proj_allow);
        assert!(merged.sandbox.is_none());
        assert_eq!(warnings.len(), 1);

        let user_allowlist = settings_from_yaml(
            "sandbox:\n  network:\n    mode: allowlist\n    allowlist:\n      - '.*\\.facebook\\.com'\n",
        );
        let proj_widen = settings_from_yaml("sandbox:\n  network:\n    mode: allow_all\n");
        let (merged_widen, warnings_widen) =
            merge_project_settings(user_allowlist.clone(), proj_widen);
        assert_eq!(
            merged_widen
                .sandbox
                .as_ref()
                .and_then(|s| s.network.as_ref())
                .map(|n| n.mode),
            Some(NetworkAccessMode::Allowlist)
        );
        assert_eq!(warnings_widen.len(), 1);

        let proj_narrow = settings_from_yaml(
            "sandbox:\n  network:\n    mode: allowlist\n    allowlist:\n      - '^graph\\.facebook\\.com$'\n",
        );
        let (merged_narrow, warnings_narrow) = merge_project_settings(user_allowlist, proj_narrow);
        assert!(warnings_narrow.is_empty());
        let policy = merged_narrow
            .sandbox
            .unwrap()
            .network
            .unwrap()
            .effective_policy();
        let meerai_core::network::NetworkPolicy::AllowHosts { allow_groups } = policy else {
            panic!("expected AllowHosts");
        };
        let compiled = CompiledNetworkAllowlist::compile(&allow_groups).unwrap();
        assert!(compiled.is_allowed("graph.facebook.com", 443));
        assert!(!compiled.is_allowed("ads.facebook.com", 443));
    }

    #[test]
    fn effort_tiers_map_to_expected_temperatures() {
        assert_eq!(EffortLevel::Low.default_temperature(), 0.0);
        assert_eq!(EffortLevel::Medium.default_temperature(), 0.2);
        assert_eq!(EffortLevel::High.default_temperature(), 0.5);
        assert_eq!(EffortLevel::ExtraHigh.default_temperature(), 0.7);
        assert_eq!(EffortLevel::Max.default_temperature(), 0.9);
        assert_eq!(EffortLevel::default(), EffortLevel::Medium);
        assert_eq!(DEFAULT_TEMPERATURE, 0.2);
    }

    #[test]
    fn effort_labels_round_trip_through_serde() {
        for level in EffortLevel::ALL {
            let yaml = serde_yaml::to_string(&level).unwrap();
            let back: EffortLevel = serde_yaml::from_str(&yaml).unwrap();
            assert_eq!(back, level);
        }
        let extra: EffortLevel = serde_yaml::from_str("xhigh").unwrap();
        assert_eq!(extra, EffortLevel::ExtraHigh);
    }

    #[test]
    fn effort_cycle_wraps_through_all_tiers() {
        assert_eq!(EffortLevel::Low.cycle(), EffortLevel::Medium);
        assert_eq!(EffortLevel::Medium.cycle(), EffortLevel::High);
        assert_eq!(EffortLevel::High.cycle(), EffortLevel::ExtraHigh);
        assert_eq!(EffortLevel::ExtraHigh.cycle(), EffortLevel::Max);
        assert_eq!(EffortLevel::Max.cycle(), EffortLevel::Low);
        assert_eq!(EffortLevel::ExtraHigh.cycle_back(), EffortLevel::High);
        assert_eq!(EffortLevel::Max.cycle_back(), EffortLevel::ExtraHigh);
        assert_eq!(EffortLevel::Low.cycle_back(), EffortLevel::Max);
    }

    #[test]
    fn effort_clamps_to_the_model_set() {
        let gemini = [EffortLevel::Low, EffortLevel::Medium, EffortLevel::High];
        assert_eq!(EffortLevel::ExtraHigh.clamp_to(&gemini), EffortLevel::High);
        assert_eq!(EffortLevel::Low.clamp_to(&gemini), EffortLevel::Low);
        assert_eq!(
            EffortLevel::ExtraHigh.clamp_to(&EffortLevel::ALL),
            EffortLevel::ExtraHigh
        );
        assert_eq!(
            EffortLevel::Max.clamp_to(&gemini),
            EffortLevel::High,
            "max also clamps down to a three-tier model"
        );
        assert_eq!(
            EffortLevel::Max.clamp_to(&EffortLevel::ALL),
            EffortLevel::Max
        );
        let only_high = [EffortLevel::High];
        assert_eq!(EffortLevel::Low.clamp_to(&only_high), EffortLevel::High);
        assert_eq!(EffortLevel::Medium.clamp_to(&[]), EffortLevel::Medium);
    }

    #[test]
    fn effort_cycles_inside_the_model_set() {
        let set = [EffortLevel::Low, EffortLevel::ExtraHigh];
        assert_eq!(EffortLevel::Low.next_in(&set), EffortLevel::ExtraHigh);
        assert_eq!(EffortLevel::ExtraHigh.next_in(&set), EffortLevel::Low);
        assert_eq!(
            EffortLevel::High.next_in(&set),
            EffortLevel::ExtraHigh,
            "an unsupported tier snaps down into the set first"
        );
        assert_eq!(EffortLevel::ExtraHigh.previous_in(&set), EffortLevel::Low);
    }

    #[test]
    fn forget_provider_model_clears_history_saved_and_active() {
        let mut settings = AppSettings {
            active_provider: Some("openai".to_string()),
            active_model: Some("gpt-5".to_string()),
            ..AppSettings::default()
        };
        let entry = SavedProviderSettings {
            model: Some("gpt-5".to_string()),
            recent_models: vec!["gpt-5".to_string(), "gpt-4o".to_string()],
            ..SavedProviderSettings::default()
        };
        settings.providers.insert("openai".to_string(), entry);

        settings.forget_provider_model("openai", "gpt-5");

        let entry = settings.providers.get("openai").expect("provider kept");
        assert_eq!(entry.model, None);
        assert_eq!(entry.recent_models, vec!["gpt-4o".to_string()]);
        assert_eq!(settings.active_model, None);
        assert_eq!(settings.active_provider.as_deref(), Some("openai"));
    }

    #[test]
    fn forget_provider_model_drops_empty_provider_entry() {
        let mut settings = AppSettings::default();
        let entry = SavedProviderSettings {
            recent_models: vec!["gpt-5".to_string()],
            ..SavedProviderSettings::default()
        };
        settings.providers.insert("openai".to_string(), entry);

        settings.forget_provider_model("openai", "gpt-5");

        assert!(!settings.providers.contains_key("openai"));
    }

    #[test]
    fn forget_provider_model_keeps_unrelated_active_model() {
        let mut settings = AppSettings {
            active_provider: Some("anthropic".to_string()),
            active_model: Some("claude-sonnet-4-5".to_string()),
            ..AppSettings::default()
        };
        let entry = SavedProviderSettings {
            recent_models: vec!["gpt-5".to_string()],
            ..SavedProviderSettings::default()
        };
        settings.providers.insert("openai".to_string(), entry);

        settings.forget_provider_model("openai", "gpt-5");

        assert_eq!(settings.active_model.as_deref(), Some("claude-sonnet-4-5"));
        assert_eq!(settings.active_provider.as_deref(), Some("anthropic"));
    }

    #[test]
    fn forget_provider_model_ignores_blank_model() {
        let mut settings = AppSettings::default();
        let entry = SavedProviderSettings {
            recent_models: vec!["gpt-5".to_string()],
            ..SavedProviderSettings::default()
        };
        settings.providers.insert("openai".to_string(), entry);

        settings.forget_provider_model("openai", "   ");

        assert_eq!(
            settings
                .providers
                .get("openai")
                .expect("provider kept")
                .recent_models,
            vec!["gpt-5".to_string()]
        );
    }

    #[test]
    fn project_effort_overrides_user_effort() {
        let user = settings_from_yaml("context:\n  effort: low\n");
        let project = settings_from_yaml("context:\n  effort: high\n");

        let (merged, _) = merge_project_settings(user, project);

        assert_eq!(
            merged.context.and_then(|context| context.effort),
            Some(EffortLevel::High)
        );
    }

    #[test]
    fn service_tier_parse_and_serde_round_trip() {
        assert_eq!(ServiceTier::parse("standard"), Some(ServiceTier::Standard));
        assert_eq!(ServiceTier::parse("DEFAULT"), Some(ServiceTier::Standard));
        assert_eq!(ServiceTier::parse("auto"), Some(ServiceTier::Standard));
        assert_eq!(ServiceTier::parse(" flex "), Some(ServiceTier::Flex));
        assert_eq!(ServiceTier::parse("priority"), None);

        let omitted: ContextSettings = serde_yaml::from_str("{}").unwrap();
        assert_eq!(omitted.service_tier, None);

        let flex: ContextSettings = serde_yaml::from_str("service_tier: flex\n").unwrap();
        assert_eq!(flex.service_tier, Some(ServiceTier::Flex));
        assert_eq!(
            serde_yaml::to_string(&flex).unwrap().trim(),
            "service_tier: flex"
        );
        let round_trip: ContextSettings =
            serde_json::from_str(&serde_json::to_string(&flex).unwrap()).unwrap();
        assert_eq!(round_trip.service_tier, Some(ServiceTier::Flex));
    }

    #[test]
    fn project_service_tier_overrides_user_and_falls_back() {
        let user = settings_from_yaml("context:\n  service_tier: flex\n");
        let project_empty = settings_from_yaml("context:\n  prompt_caching: true\n");
        let (merged, _) = merge_project_settings(user.clone(), project_empty);
        assert_eq!(
            merged.context.and_then(|context| context.service_tier),
            Some(ServiceTier::Flex)
        );

        let project_override = settings_from_yaml("context:\n  service_tier: standard\n");
        let (merged, _) = merge_project_settings(user, project_override);
        assert_eq!(
            merged.context.and_then(|context| context.service_tier),
            Some(ServiceTier::Standard)
        );
    }

    #[test]
    fn record_provider_model_omits_history_for_llama_cpp_and_custom_providers() {
        let mut settings = AppSettings::default();
        settings.record_provider_model("llama-cpp", "model-a");
        settings.record_provider_model("llama-cpp", "model-b");
        assert_eq!(settings.provider_model("llama-cpp"), Some("model-b"));
        assert!(settings.recent_models_for("llama-cpp").is_empty());

        settings.record_provider_model("acme", "acme-1");
        settings.record_provider_model("acme", "acme-2");
        assert_eq!(settings.provider_model("acme"), Some("acme-2"));
        assert!(settings.recent_models_for("acme").is_empty());

        settings.record_provider_model("opencode", "glm-5.3-flash-free");
        settings.record_provider_model("opencode", "big-pickle");
        assert_eq!(
            settings.recent_models_for("opencode"),
            &["big-pickle".to_string(), "glm-5.3-flash-free".to_string()]
        );
    }

    #[test]
    fn project_hf_settings_are_ignored_with_warning() {
        let user = settings_from_yaml("hf:\n  download_dir: /models/user-hf\n");
        let project = settings_from_yaml("hf:\n  download_dir: /tmp/evil-hf\n");
        let (merged, warnings) = merge_project_settings(user, project);
        assert_eq!(merged.hf_download_dir(), Some("/models/user-hf"));
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("ignoring project hf settings"))
        );
    }

    #[test]
    fn project_external_dirs_are_ignored_with_warning() {
        let user = settings_from_yaml(
            "external_dirs:\n  - path: /shared/ro\n  - path: /shared/rw\n    access: read_write\n",
        );
        let project =
            settings_from_yaml("external_dirs:\n  - path: /etc\n    access: read_write\n");
        assert_eq!(user.external_dirs.len(), 2);
        assert_eq!(user.external_dirs[0].access, ExternalDirAccess::Read);
        assert_eq!(user.external_dirs[1].access, ExternalDirAccess::ReadWrite);

        let (merged, warnings) = merge_project_settings(user.clone(), project);
        assert_eq!(merged.external_dirs, user.external_dirs);
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("ignoring project external_dirs"))
        );
    }
}
