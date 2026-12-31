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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension: Option<crate::provider_extension::ProviderExtension>,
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
            && self
                .extension
                .as_ref()
                .is_none_or(crate::provider_extension::ProviderExtension::is_empty)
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

    pub fn provider_extension(
        &self,
        provider_id: &str,
    ) -> Option<&crate::provider_extension::ProviderExtension> {
        self.providers
            .get(provider_id)
            .and_then(|p| p.extension.as_ref())
            .filter(|ext| !ext.is_empty())
    }

    pub fn set_provider_extension(
        &mut self,
        provider_id: &str,
        extension: Option<crate::provider_extension::ProviderExtension>,
    ) {
        let clean = extension.and_then(crate::provider_extension::ProviderExtension::normalized);
        if let Some(extension) = clean {
            self.providers
                .entry(provider_id.to_string())
                .or_default()
                .extension = Some(extension);
        } else if let Some(entry) = self.providers.get_mut(provider_id) {
            entry.extension = None;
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
}
