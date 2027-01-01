use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use meerai_agents::{AgentCommand, AgentEvent, TurnId};
use meerai_common::hooks::HookEntry;
use meerai_common::settings::{ContextSettings, SandboxSettings, SessionSettings, ThemeSettings};
use meerai_policy::{ApprovalMode, DirPermissionRule, PermissionRule};
use meerai_session::{LoggedEvent, SessionId, SessionSummary};
use meerai_store::{
    InstalledPack, MemoryCompactionOutcome, ModelRoute, NewProjectMemory, ProjectMemory,
    RoutingSettings,
};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::theme::{HostPalette, ResolvedThemeHex};
use crate::workspace::WorkspaceQuery;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum Backend {
    #[default]
    Native,
    Acp {
        preset: String,
        remote_session_id: Option<String>,
    },
}

pub struct OpenedSession {
    pub session_id: SessionId,
    pub title: Option<String>,
    pub backend: Backend,
    pub provider: String,
    pub model: String,
    pub approval_mode: ApprovalMode,
    pub transient: bool,
    pub effort: Option<meerai_common::settings::EffortLevel>,
    pub temperature: Option<meerai_common::settings::Temperature>,
    pub cwd: PathBuf,
    pub events: Vec<LoggedEvent>,
    pub cmd_tx: mpsc::UnboundedSender<AgentCommand>,
    pub event_rx: mpsc::UnboundedReceiver<AgentEvent>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostPromptCompletion {
    pub text: String,
    pub ttft_ms: u64,
    pub latency_ms: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Debug)]
pub struct ChatGptLoginOutcome {
    pub provider_id: String,
    pub account: Option<String>,
}

pub struct ChatGptLogin {
    pub url: String,
    pub paste_tx: mpsc::UnboundedSender<String>,
    pub cancel_tx: tokio::sync::oneshot::Sender<()>,
    pub result_rx: tokio::sync::oneshot::Receiver<Result<ChatGptLoginOutcome>>,
}

pub const BUILTIN_ACP_PRESET_IDS: &[&str] = &["agy", "claude", "codex"];

pub fn normalize_acp_preset(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    BUILTIN_ACP_PRESET_IDS
        .iter()
        .copied()
        .find(|id| id.eq_ignore_ascii_case(trimmed))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcpPresetInfo {
    pub id: String,
    pub label: String,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostAgentInfo {
    pub id: String,
    pub source: String,
    pub description: Option<String>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSkillInfo {
    pub id: String,
    pub source: String,
    pub description: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostMcpStatus {
    #[default]
    Disabled,
    Unsupported,
    Untrusted,
    Undeclared,
    NeedsAuth,
    Configured,
    Connected,
    Failed,
}

impl HostMcpStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Unsupported => "unsupported",
            Self::Untrusted => "needs trust",
            Self::Undeclared => "undeclared",
            Self::NeedsAuth => "needs auth",
            Self::Configured => "configured",
            Self::Connected => "connected",
            Self::Failed => "failed",
        }
    }

    pub fn is_usable(self) -> bool {
        matches!(self, Self::Configured | Self::Connected)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostMcpServerInfo {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    #[serde(default)]
    pub status: HostMcpStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostMcpAuthKind {
    #[default]
    None,
    Bearer,
    Env,
    Oauth,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostMcpAuthStatus {
    pub server: String,
    pub kind: String,
    pub enabled: bool,
    pub status: HostMcpStatus,
    pub configured_auth: HostMcpAuthKind,
    pub stored_auth: HostMcpAuthKind,
    pub has_token: bool,
    pub has_refresh_token: bool,
    pub expired: bool,
    pub refreshed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostMcpOAuthStart {
    pub server: String,
    pub authorize_url: String,
    pub callback_url: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum HostMcpAuthEvent {
    Started {
        server: String,
        authorize_url: String,
        callback_url: String,
        state: String,
    },
    Completed {
        server: String,
    },
    Failed {
        server: String,
        message: String,
    },
    Cleared {
        server: String,
    },
    Unauthorized {
        server: String,
        message: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostAuthKind {
    ApiKey,
    OAuth,
    Either,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostProviderItem {
    pub id: String,
    pub display_name: String,
    pub adapter: String,
    pub auth_kind: HostAuthKind,
    pub configured: bool,
    pub status_badge: String,
    pub env_vars: Vec<String>,
    pub default_model: Option<String>,
    pub base_url: Option<String>,
    #[serde(default)]
    pub extension: Option<meerai_common::provider_extension::ProviderExtension>,
    pub is_custom: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostModelItem {
    pub id: String,
    pub provider: String,
    pub display_name: String,
    pub context_window_tokens: Option<u64>,
    pub max_output_tokens: Option<u64>,
    pub supports_reasoning: bool,
    pub supports_vision: bool,
    pub supports_tools: bool,
    #[serde(default)]
    pub effort_levels: Option<Vec<meerai_common::settings::EffortLevel>>,
    #[serde(default)]
    pub load_state: meerai_common::providers::ModelLoadState,
    pub is_custom: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostProviderProbe {
    pub provider_id: String,
    pub reachable: bool,
    pub models: Vec<meerai_common::providers::ProbedModelInfo>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostLlamaServerConfig {
    pub path: String,
    pub exists: bool,
    pub content: String,
    pub models: Vec<meerai_common::llama_cpp::LlamaCppModelPreset>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HostCustomProviderRequest {
    pub id: Option<String>,
    pub display_name: String,
    pub adapter: String,
    pub base_url: String,
    pub api_key: Option<String>,
    pub requires_api_key: Option<bool>,
    pub model: Option<String>,
    pub context_window_tokens: Option<u64>,
    pub effort: Option<meerai_common::settings::EffortLevel>,
    pub temperature: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct HostCustomProviderOutcome {
    pub provider_id: String,
    pub display_model: Option<String>,
    pub context_window_tokens: Option<u64>,
    pub effort: Option<meerai_common::settings::EffortLevel>,
    pub temperature: Option<f32>,
    pub reload: Option<HostReloadOutcome>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SamplingFieldPatch<T> {
    #[default]
    Unchanged,
    Set(T),
    Clear,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HostDefaultSamplingUpdate {
    pub effort: SamplingFieldPatch<meerai_common::settings::EffortLevel>,
    pub temperature: SamplingFieldPatch<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HostProvidersSnapshot {
    pub default_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<meerai_common::settings::EffortLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_temperature: Option<f32>,
    pub providers: Vec<HostProviderItem>,
    pub models: Vec<HostModelItem>,
    pub recent_models: HashMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSettingsView {
    pub theme: ResolvedThemeHex,
    pub raw_theme: ThemeSettings,
    pub context: ContextSettings,
    #[serde(default)]
    pub effort_levels: Vec<meerai_common::settings::EffortLevel>,
    pub session: SessionSettings,
    pub sandbox: SandboxSettings,
    pub permissions_summary: Vec<String>,
    pub config_writable: bool,
}

impl Default for HostSettingsView {
    fn default() -> Self {
        Self {
            theme: HostPalette::default().to_hex_tokens(),
            raw_theme: ThemeSettings::default(),
            context: ContextSettings::default(),
            effort_levels: Vec::new(),
            session: SessionSettings::default(),
            sandbox: SandboxSettings::default(),
            permissions_summary: Vec::new(),
            config_writable: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostInfoSnapshot {
    pub workspace_root: String,
    pub git_branch: Option<String>,
    pub acp_presets: Vec<AcpPresetInfo>,
    pub agents: Vec<HostAgentInfo>,
    pub skills: Vec<HostSkillInfo>,
    pub mcp_servers: Vec<HostMcpServerInfo>,
    pub enabled_tools: Vec<String>,
    pub hooks_count: usize,
    pub update_available: Option<String>,
    pub install_hint: String,
    pub settings: HostSettingsView,
}

impl Default for HostInfoSnapshot {
    fn default() -> Self {
        Self {
            workspace_root: String::new(),
            git_branch: None,
            acp_presets: Vec::new(),
            agents: Vec::new(),
            skills: Vec::new(),
            mcp_servers: Vec::new(),
            enabled_tools: Vec::new(),
            hooks_count: 0,
            update_available: None,
            install_hint: crate::update::install_hint().to_string(),
            settings: HostSettingsView::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostDefinitionInfo {
    pub id: String,
    pub kind: String,
    pub source: String,
    pub path: String,
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_invocable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    pub token_estimate: u64,
    pub warnings: Vec<String>,
    pub supporting_files: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostShadowedDefinition {
    pub id: String,
    pub kind: String,
    pub source: String,
    pub path: String,
    pub kept_source: String,
    pub kept_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostDefinitionsDiagnostics {
    pub agents: Vec<HostDefinitionInfo>,
    pub skills: Vec<HostDefinitionInfo>,
    pub warnings: Vec<String>,
    pub shadows: Vec<HostShadowedDefinition>,
}

pub fn definition_token_estimate(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4)
}

#[derive(Clone, Debug)]
pub struct HostReloadPayload {
    pub rules: Option<Vec<PermissionRule>>,
    pub context: Option<ContextSettings>,
    pub system_prompt: String,
    pub hooks: Vec<HookEntry>,
}

#[derive(Clone, Debug)]
pub struct HostReloadOutcome {
    pub host_info: HostInfoSnapshot,
    pub warnings: Vec<String>,
    pub payload: HostReloadPayload,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSettingsUpdate {
    pub reset_theme: bool,
    pub theme: Option<ThemeSettings>,
    pub context: Option<ContextSettings>,
    pub session: Option<SessionSettings>,
    pub sandbox: Option<SandboxSettings>,
    pub forget_model: Option<ForgetModel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgetModel {
    pub provider: String,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedModelSelection {
    pub provider: String,
    pub display_model: String,
    pub command_model: String,
    pub context_window_tokens: Option<u64>,
    pub effort_levels: Option<Vec<meerai_common::settings::EffortLevel>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioSessionToolProfile {
    Readonly,
    Coordinator,
    Creative,
    Full,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudioSessionPolicy {
    pub project_id: String,
    pub role_id: String,
    pub tool_profile: StudioSessionToolProfile,
    pub approval_mode: ApprovalMode,
    pub mcp_servers: Vec<String>,
    pub ask_mcp_servers: Vec<String>,
    pub max_cost_usd: Option<f64>,
    pub allow_custom_workspace_tools: bool,
    pub read_only_drift: meerai_agents::ReadOnlyDriftPolicy,
    pub extra_roots: Vec<DirPermissionRule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedAgentApplication {
    pub name: String,
    pub instructions: String,
    pub model: Option<String>,
    pub context_window_tokens: Option<u64>,
    pub effort_levels: Option<Vec<meerai_common::settings::EffortLevel>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedSkillApplication {
    pub name: String,
    pub instructions: String,
}

#[async_trait]
pub trait SessionOpener: Send + Sync {
    async fn list_sessions(&self) -> Result<Vec<SessionSummary>>;
    async fn session_lock_holder(&self, _id: &SessionId) -> Option<String> {
        None
    }
    async fn open_session(&self, id: &SessionId) -> Result<OpenedSession>;
    async fn create_session(&self) -> Result<OpenedSession>;
    async fn create_session_at(&self, _cwd: &Path) -> Result<OpenedSession> {
        self.create_session().await
    }
    async fn open_hub_session(
        &self,
        id: &SessionId,
        _agent_id: &str,
        _max_turn_secs: u64,
    ) -> Result<OpenedSession> {
        self.open_session(id).await
    }
    async fn create_hub_session(
        &self,
        cwd: &Path,
        _agent_id: &str,
        _max_turn_secs: u64,
    ) -> Result<OpenedSession> {
        self.create_session_at(cwd).await
    }
    async fn create_studio_session(
        &self,
        cwd: &Path,
        _policy: StudioSessionPolicy,
    ) -> Result<OpenedSession> {
        self.create_session_at(cwd).await
    }
    async fn open_studio_session(
        &self,
        id: &SessionId,
        _cwd: &Path,
        _policy: StudioSessionPolicy,
    ) -> Result<OpenedSession> {
        self.open_session(id).await
    }
    async fn append_session_event(
        &self,
        _id: &SessionId,
        _event: meerai_session::SessionEvent,
    ) -> Result<()> {
        Err(anyhow::anyhow!("appending session events is not supported"))
    }
    async fn switch_workspace(&self, id: &SessionId, _cwd: &Path) -> Result<OpenedSession> {
        self.open_session(id).await
    }
    async fn fork_session(&self, id: &SessionId, turn: &TurnId) -> Result<OpenedSession>;
    async fn btw_session(&self, _id: &SessionId) -> Result<OpenedSession> {
        anyhow::bail!("btw sessions are not supported by this client")
    }
    async fn delete_session(&self, id: &SessionId) -> Result<bool>;
    async fn create_acp_session(&self, _preset: &str) -> Result<OpenedSession> {
        anyhow::bail!("ACP sessions are not supported by this client")
    }
    async fn create_acp_session_at(&self, _cwd: &Path, preset: &str) -> Result<OpenedSession> {
        self.create_acp_session(preset).await
    }
    async fn read_session_events(&self, _id: &SessionId) -> Result<Vec<LoggedEvent>> {
        Err(anyhow::anyhow!("reading session events is not supported"))
    }
    async fn run_user_shell(&self, _command: &str) -> Result<String> {
        Err(anyhow::anyhow!("user shell commands are not supported"))
    }

    async fn open_in_editor(&self, _path: &Path, _line: Option<u32>) -> Result<()> {
        Err(anyhow::anyhow!(
            "opening files in an editor is not supported"
        ))
    }

    async fn ensure_credentials(&self) -> Result<()> {
        Ok(())
    }

    async fn start_chatgpt_login(&self, _provider_id: &str) -> Result<ChatGptLogin> {
        anyhow::bail!("ChatGPT plan sign-in is not supported by this client")
    }

    fn workspace_root(&self) -> Option<PathBuf> {
        None
    }

    fn workspace_query(&self) -> Option<Arc<dyn WorkspaceQuery>> {
        self.workspace_root().map(crate::workspace::local_workspace)
    }

    async fn project_root_for(&self, _session_id: Option<&SessionId>) -> Result<PathBuf> {
        Ok(match self.workspace_root() {
            Some(root) => meerai_common::settings::find_project_root(&root),
            None => PathBuf::from("."),
        })
    }

    async fn host_info(&self) -> HostInfoSnapshot {
        HostInfoSnapshot::default()
    }

    async fn providers_snapshot(&self) -> Result<HostProvidersSnapshot> {
        Ok(HostProvidersSnapshot::default())
    }

    async fn set_api_key(&self, _provider_id: &str, _api_key: &str) -> Result<()> {
        anyhow::bail!("updating provider credentials is not supported by this client")
    }

    async fn remove_credential(&self, _provider_id: &str) -> Result<()> {
        anyhow::bail!("removing provider credentials is not supported by this client")
    }

    async fn set_provider_base_url(
        &self,
        _provider_id: &str,
        _base_url: Option<String>,
    ) -> Result<()> {
        anyhow::bail!("updating provider settings is not supported by this client")
    }

    async fn set_provider_extension(
        &self,
        _provider_id: &str,
        _extension: Option<meerai_common::provider_extension::ProviderExtension>,
    ) -> Result<()> {
        anyhow::bail!("updating provider extensions is not supported by this client")
    }

    async fn set_model_context_window(
        &self,
        _provider_id: &str,
        _model_id: &str,
        _context_window_tokens: Option<u64>,
    ) -> Result<()> {
        anyhow::bail!("updating model context windows is not supported by this client")
    }

    async fn save_custom_provider(
        &self,
        _req: HostCustomProviderRequest,
    ) -> Result<HostCustomProviderOutcome> {
        anyhow::bail!("custom providers are not supported by this client")
    }

    async fn delete_custom_provider(&self, _provider_id: &str) -> Result<String> {
        anyhow::bail!("custom providers are not supported by this client")
    }

    async fn probe_provider_models(&self, _provider_id: &str) -> Result<HostProviderProbe> {
        anyhow::bail!("probing provider models is not supported by this client")
    }

    async fn llama_server_status(&self) -> Result<meerai_common::llama_cpp::LlamaServerStatus> {
        anyhow::bail!("llama-server status is not supported by this client")
    }

    async fn llama_server_config(&self) -> Result<HostLlamaServerConfig> {
        anyhow::bail!("llama-server config is not supported by this client")
    }

    async fn save_llama_server_config(&self, _content: String) -> Result<HostLlamaServerConfig> {
        anyhow::bail!("saving llama-server config is not supported by this client")
    }

    async fn upsert_llama_server_model(
        &self,
        _preset: meerai_common::llama_cpp::LlamaCppModelPreset,
    ) -> Result<HostLlamaServerConfig> {
        anyhow::bail!("updating llama-server presets is not supported by this client")
    }

    async fn remove_llama_server_model(&self, _model_id: &str) -> Result<HostLlamaServerConfig> {
        anyhow::bail!("removing llama-server presets is not supported by this client")
    }

    async fn start_llama_server(&self) -> Result<meerai_common::llama_cpp::LlamaServerStatus> {
        anyhow::bail!("starting llama-server is not supported by this client")
    }

    async fn stop_llama_server(&self) -> Result<meerai_common::llama_cpp::LlamaServerStatus> {
        anyhow::bail!("stopping llama-server is not supported by this client")
    }

    async fn set_llama_server_cache_dir(
        &self,
        _cache_dir: Option<String>,
    ) -> Result<meerai_common::llama_cpp::LlamaServerStatus> {
        anyhow::bail!("setting llama-server cache directory is not supported by this client")
    }

    async fn clean_llama_server_cache(
        &self,
    ) -> Result<meerai_common::llama_cpp::LlamaCacheCleanupResult> {
        anyhow::bail!("cleaning llama-server cache is not supported by this client")
    }

    async fn mlx_server_status(&self) -> Result<meerai_common::mlx::MlxServerStatus> {
        anyhow::bail!("mlx_lm.server status is not supported by this client")
    }

    async fn start_mlx_server(
        &self,
        _model: Option<String>,
        _options: Option<meerai_common::mlx::MlxServerOptions>,
    ) -> Result<meerai_common::mlx::MlxServerStatus> {
        anyhow::bail!("starting mlx_lm.server is not supported by this client")
    }

    async fn set_mlx_server_options(
        &self,
        _options: meerai_common::mlx::MlxServerOptions,
    ) -> Result<meerai_common::mlx::MlxServerStatus> {
        anyhow::bail!("configuring mlx_lm.server options is not supported by this client")
    }

    async fn stop_mlx_server(&self) -> Result<meerai_common::mlx::MlxServerStatus> {
        anyhow::bail!("stopping mlx_lm.server is not supported by this client")
    }

    async fn probe_system_hardware(
        &self,
    ) -> Result<meerai_common::system_probe::SystemHardwareProfile> {
        anyhow::bail!("hardware probing is not supported by this client")
    }

    async fn inspect_hf_repo(
        &self,
        _repo_id: &str,
        _revision: Option<&str>,
    ) -> Result<meerai_common::hf::HfRepoInspection> {
        anyhow::bail!("Hugging Face repo inspection is not supported by this client")
    }

    async fn hf_download_status(&self) -> Result<meerai_common::hf::HfDownloadStatus> {
        anyhow::bail!("Hugging Face downloads are not supported by this client")
    }

    async fn start_hf_download(
        &self,
        _request: meerai_common::hf::HfDownloadRequest,
    ) -> Result<meerai_common::hf::HfDownloadStatus> {
        anyhow::bail!("Hugging Face downloads are not supported by this client")
    }

    async fn cancel_hf_download(&self) -> Result<meerai_common::hf::HfDownloadStatus> {
        anyhow::bail!("cancelling Hugging Face downloads is not supported by this client")
    }

    async fn list_hf_models(&self) -> Result<meerai_common::hf::HfLibrarySnapshot> {
        Ok(meerai_common::hf::HfLibrarySnapshot::default())
    }

    async fn set_hf_download_dir(
        &self,
        _download_dir: Option<String>,
    ) -> Result<meerai_common::hf::HfDownloadStatus> {
        anyhow::bail!("setting Hugging Face download directory is not supported by this client")
    }

    async fn delete_hf_model(
        &self,
        _repo_id: &str,
    ) -> Result<meerai_common::hf::HfLibrarySnapshot> {
        anyhow::bail!("deleting Hugging Face models is not supported by this client")
    }

    fn resolve_model_selection(
        &self,
        _provider_id: &str,
        _model_id: &str,
    ) -> Result<ResolvedModelSelection> {
        anyhow::bail!("model resolution is not supported by this client")
    }

    async fn select_model(
        &self,
        _provider_id: &str,
        _model_id: &str,
    ) -> Result<ResolvedModelSelection> {
        anyhow::bail!("model switching is not supported by this client")
    }

    async fn confirm_model_selection(&self, _provider_id: &str, _model_id: &str) -> Result<()> {
        Ok(())
    }

    async fn set_default_sampling(&self, _update: HostDefaultSamplingUpdate) -> Result<()> {
        anyhow::bail!("updating default sampling is not supported by this client")
    }

    async fn resolve_agent_application(
        &self,
        _name: &str,
        _current_provider: &str,
    ) -> Result<ResolvedAgentApplication> {
        anyhow::bail!("agent definitions are not supported by this client")
    }

    async fn resolve_skill_application(&self, _name: &str) -> Result<ResolvedSkillApplication> {
        anyhow::bail!("skill definitions are not supported by this client")
    }

    async fn update_settings(&self, _update: HostSettingsUpdate) -> Result<HostReloadOutcome> {
        anyhow::bail!("updating settings is not supported by this client")
    }

    async fn reload_config(&self) -> Result<HostReloadOutcome> {
        anyhow::bail!("reloading configuration is not supported by this client")
    }

    async fn list_memories(&self, _project_root: &str) -> Result<Vec<ProjectMemory>> {
        Ok(Vec::new())
    }

    async fn search_memories(
        &self,
        _project_root: &str,
        _query: &str,
    ) -> Result<Vec<ProjectMemory>> {
        Ok(Vec::new())
    }

    async fn save_memory(
        &self,
        _draft: NewProjectMemory,
        _id: Option<&str>,
    ) -> Result<ProjectMemory> {
        anyhow::bail!("project memories are not supported by this client")
    }

    async fn set_memory_pinned(
        &self,
        _project_root: &str,
        _id: &str,
        _pinned: bool,
    ) -> Result<Option<ProjectMemory>> {
        anyhow::bail!("project memories are not supported by this client")
    }

    async fn delete_memory(&self, _project_root: &str, _id: &str) -> Result<bool> {
        Ok(false)
    }

    async fn compact_memories(
        &self,
        _project_root: &str,
        _include_pinned: bool,
    ) -> Result<MemoryCompactionOutcome> {
        Ok(MemoryCompactionOutcome {
            before_count: 0,
            after_count: 0,
            removed_count: 0,
            merged_count: 0,
            used_model: false,
            memories: Vec::new(),
        })
    }

    async fn routes(&self) -> Result<RoutingSettings> {
        Ok(RoutingSettings::default())
    }

    async fn upsert_route(&self, _route: ModelRoute) -> Result<()> {
        anyhow::bail!("model routing is not supported by this client")
    }

    async fn delete_route(&self, _task_type: &str) -> Result<bool> {
        Ok(false)
    }

    async fn list_packs(&self) -> Result<Vec<InstalledPack>> {
        Ok(Vec::new())
    }

    async fn install_pack(&self, _source: &str, _rev: Option<&str>) -> Result<InstalledPack> {
        anyhow::bail!("installing packs is not supported by this client")
    }

    async fn set_pack_enabled(&self, _id: &str, _enabled: bool) -> Result<bool> {
        Ok(false)
    }

    async fn set_pack_trusted(&self, _id: &str, _trusted: bool) -> Result<bool> {
        Ok(false)
    }

    async fn pin_pack(&self, _id: &str, _rev: &str) -> Result<bool> {
        Ok(false)
    }

    async fn remove_pack(&self, _id: &str) -> Result<bool> {
        Ok(false)
    }

    async fn definitions_diagnostics(&self) -> Result<HostDefinitionsDiagnostics> {
        Ok(HostDefinitionsDiagnostics::default())
    }

    async fn mcp_servers(&self, _project_root: &Path) -> Result<Vec<HostMcpServerInfo>> {
        Ok(Vec::new())
    }

    async fn mcp_is_trusted(&self, _project_root: &Path) -> Result<bool> {
        Ok(false)
    }

    async fn mcp_trust_project(&self, _project_root: &Path) -> Result<String> {
        anyhow::bail!("mcp trust is not supported by this client")
    }

    async fn mcp_revoke_project(&self, _project_root: &Path) -> Result<String> {
        anyhow::bail!("mcp trust is not supported by this client")
    }

    async fn hooks_is_trusted(&self, _project_root: &Path) -> Result<bool> {
        Ok(false)
    }

    async fn hooks_trust_project(&self, _project_root: &Path) -> Result<String> {
        anyhow::bail!("hooks trust is not supported by this client")
    }

    async fn mcp_reload(&self, _project_root: &Path) -> Result<Vec<HostMcpServerInfo>> {
        Ok(Vec::new())
    }

    async fn invalidate_mcp(&self, _project_root: &Path) {}

    fn subscribe_mcp_auth(&self) -> Option<tokio::sync::broadcast::Receiver<HostMcpAuthEvent>> {
        None
    }

    async fn mcp_auth_status(
        &self,
        _project_root: &Path,
        _server: Option<&str>,
        _refresh: bool,
    ) -> Result<Vec<HostMcpAuthStatus>> {
        Ok(Vec::new())
    }

    async fn mcp_auth_start(
        &self,
        _project_root: &Path,
        _server: &str,
    ) -> Result<HostMcpOAuthStart> {
        anyhow::bail!("mcp authentication is not supported by this client")
    }

    async fn mcp_auth_complete(
        &self,
        _project_root: &Path,
        _server: &str,
        _callback_input: &str,
    ) -> Result<HostMcpAuthStatus> {
        anyhow::bail!("mcp authentication is not supported by this client")
    }

    async fn mcp_auth_store_bearer(
        &self,
        _project_root: &Path,
        _server: &str,
        _token: &str,
    ) -> Result<HostMcpAuthStatus> {
        anyhow::bail!("mcp authentication is not supported by this client")
    }

    async fn mcp_auth_store_env(
        &self,
        _project_root: &Path,
        _server: &str,
        _values: BTreeMap<String, String>,
    ) -> Result<HostMcpAuthStatus> {
        anyhow::bail!("mcp authentication is not supported by this client")
    }

    async fn mcp_auth_clear(
        &self,
        _project_root: &Path,
        _server: &str,
    ) -> Result<HostMcpAuthStatus> {
        anyhow::bail!("mcp authentication is not supported by this client")
    }

    async fn read_session_blob(&self, _id: &SessionId, _blob_key: &str) -> Result<String> {
        anyhow::bail!("session blob inspection is not supported by this client")
    }

    async fn reset_vault(&self) -> Result<usize> {
        anyhow::bail!("resetting the credential vault is not supported by this client")
    }

    async fn list_vault_provider_credentials(
        &self,
    ) -> Result<Vec<(String, meerai_common::secrets::Credential)>> {
        Ok(Vec::new())
    }

    async fn import_provider_credentials(
        &self,
        _entries: Vec<(String, meerai_common::secrets::Credential)>,
    ) -> Result<(usize, usize)> {
        anyhow::bail!("importing provider credentials is not supported by this client")
    }

    async fn complete_prompt(
        &self,
        _provider: &str,
        _model: &str,
        _system: &str,
        _user: &str,
    ) -> Result<HostPromptCompletion> {
        anyhow::bail!("provider completion is not configured on this host")
    }
}
