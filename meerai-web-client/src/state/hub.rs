use std::collections::{HashMap, HashSet};

use meerai_web_protocol::hub::{
    BrowseDirectoriesResponse, DirectoryEntryDto, HubAgentCapabilities, HubAgentDto, HubAgentRole,
    HubAgentState, HubCleanupScope, HubDirAccess, HubDirGrant, HubDirPermissionDto, HubEnvGrant,
    HubEnvRequestDto, HubEnvRequestStatus, HubMcpGrant, HubNetworkPolicy, HubNotificationDto,
    HubNotifyMode, HubParkedReason, HubPermissionLevel, HubPermissionRequestDto,
    HubPermissionRequestStatus, HubRewindScope, HubRunDto, HubSessionEventsResponse, HubSseEvent,
    HubStatusDto, HubSubagentGrant, HubTaskDto, HubTaskStatus, HubThreadSummaryDto, HubToolGrant,
    HubToolProfile, HubTriggerDto, HubTriggerKind, HubWebhookAuthMode, HubWorkspaceDirDto,
    HubWorkspaceIsolation, HubWorkspaceLinkDto, InboxItemDto, StartWorkspaceMcpAuthResponse,
    TriggerCreatedResponse, TrustState, UpdateAgentRequest, WebhookTokenResponse,
    WorkerTemplateDto, WorkspaceCatalogDto, WorkspaceDiscoveryDto, WorkspaceEnvEntryDto,
    WorkspaceMcpAuthKind, WorkspaceMcpAuthStatus, WorkspaceMcpItemDto, WorkspaceMcpTransportKind,
    WorkspaceOverviewDto, WorkspaceSubagentItemDto, WorkspaceToolEffect, WorkspaceToolItemDto,
};
use meerai_web_protocol::{
    ApprovalModeDto, ChatGptLoginStartResponse, EffortDto, NetworkAccessMode, ProviderItemDto,
    ProvidersResponse, SessionStatus,
};

use crate::state::{
    HubCredentialForm, effort_default_temperature, effort_label, open_hub_model_input,
};
use crate::text::{TextBuffer, UiEffects};

use super::types::{ActiveModal, AppState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppMode {
    #[default]
    Agent,
    Hub,
}

impl AppMode {
    pub fn is_hub(self) -> bool {
        matches!(self, Self::Hub)
    }

    pub fn from_pathname(path: &str) -> Self {
        let trimmed = path.trim();
        if trimmed == "/hub" || trimmed.starts_with("/hub/") {
            Self::Hub
        } else {
            Self::Agent
        }
    }

    pub fn url_path(self) -> &'static str {
        match self {
            Self::Agent => "/",
            Self::Hub => "/hub",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HubTab {
    #[default]
    Chat,
    Team,
    Work,
    Triggers,
    Ops,
    Settings,
}

impl HubTab {
    pub const ALL: [Self; 6] = [
        Self::Chat,
        Self::Team,
        Self::Work,
        Self::Triggers,
        Self::Ops,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::Team => "Team",
            Self::Work => "Work",
            Self::Triggers => "Triggers",
            Self::Ops => "Ops",
            Self::Settings => "Workspace",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Chat => "Talk to this workspace's orchestrator.",
            Self::Team => "The orchestrator plus its workers, and their models.",
            Self::Work => "Task board and run history for this workspace.",
            Self::Triggers => "Cron schedules and authenticated webhooks.",
            Self::Ops => "Approvals, questions, and run notifications.",
            Self::Settings => "Workspace provider, models, trust, discovery, and lifecycle.",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HubWizardStep {
    #[default]
    Identity,
    Directories,
    Orchestrator,
}

impl HubWizardStep {
    pub const ALL: [Self; 3] = [Self::Identity, Self::Directories, Self::Orchestrator];

    pub fn index(self) -> usize {
        match self {
            Self::Identity => 0,
            Self::Directories => 1,
            Self::Orchestrator => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Identity => "Name & model",
            Self::Directories => "Directories",
            Self::Orchestrator => "Orchestrator",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Identity => Self::Directories,
            Self::Directories => Self::Orchestrator,
            Self::Orchestrator => Self::Orchestrator,
        }
    }

    pub fn previous(self) -> Self {
        match self {
            Self::Identity => Self::Identity,
            Self::Directories => Self::Identity,
            Self::Orchestrator => Self::Directories,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubWorkspaceDirDraft {
    pub path: TextBuffer,
    pub permission: meerai_web_protocol::hub::HubDirPermissionDto,
}

impl Default for HubWorkspaceDirDraft {
    fn default() -> Self {
        Self {
            path: TextBuffer::new(""),
            permission: meerai_web_protocol::hub::HubDirPermissionDto::Read,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubWorkspaceForm {
    pub open: bool,
    pub step: HubWizardStep,
    pub name: TextBuffer,
    pub path: TextBuffer,
    pub dirs: Vec<HubWorkspaceDirDraft>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub orchestrator_provider: Option<String>,
    pub orchestrator_model: Option<String>,
    pub orchestrator_prompt: TextBuffer,
    pub orchestrator_instructions: TextBuffer,
    pub generating: bool,
    pub generation_error: Option<String>,
}

impl Default for HubWorkspaceForm {
    fn default() -> Self {
        Self {
            open: false,
            step: HubWizardStep::default(),
            name: TextBuffer::new(""),
            path: TextBuffer::new(""),
            dirs: Vec::new(),
            provider: None,
            model: None,
            orchestrator_provider: None,
            orchestrator_model: None,
            orchestrator_prompt: TextBuffer::new(""),
            orchestrator_instructions: TextBuffer::new(""),
            generating: false,
            generation_error: None,
        }
    }
}

impl HubWorkspaceForm {
    pub fn can_advance(&self) -> bool {
        match self.step {
            HubWizardStep::Identity => {
                !self.name.text().trim().is_empty() && !self.path.text().trim().is_empty()
            }
            HubWizardStep::Directories => true,
            HubWizardStep::Orchestrator => !self.orchestrator_instructions.text().trim().is_empty(),
        }
    }

    pub fn add_dir(&mut self) {
        self.dirs.push(HubWorkspaceDirDraft::default());
    }

    pub fn remove_dir(&mut self, index: usize) {
        if index < self.dirs.len() {
            self.dirs.remove(index);
        }
    }

    pub fn reset(&mut self) {
        let provider = self.provider.take();
        let model = self.model.take();
        *self = Self {
            provider,
            model,
            ..Self::default()
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubCapabilityPickerKind {
    Mcp,
    Subagent,
    Tool,
    Env,
    ExternalDir,
}

impl HubCapabilityPickerKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Mcp => "Pick MCP servers from workspace",
            Self::Subagent => "Pick subagents from workspace",
            Self::Tool => "Pick tools from workspace",
            Self::Env => "Pick environment variables from workspace",
            Self::ExternalDir => "Pick external working directories",
        }
    }

    pub fn empty_hint(self) -> &'static str {
        match self {
            Self::Mcp => {
                "No MCP servers found in the current workspace (.meerai/mcp.json or .mcp.json)."
            }
            Self::Subagent => "No subagents found in the current workspace.",
            Self::Tool => "No tools found in the current workspace.",
            Self::Env => "No environment variables configured in Workspace Settings yet.",
            Self::ExternalDir => {
                "No external working directories are registered for this workspace yet."
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct HubCapabilityPicker {
    pub kind: HubCapabilityPickerKind,
    pub query: TextBuffer,
}

impl HubCapabilityPicker {
    pub fn new(kind: HubCapabilityPickerKind) -> Self {
        Self {
            kind,
            query: TextBuffer::new(""),
        }
    }
}

pub const ORCHESTRATOR_DELEGATE_ONLY_TOOLS: &[&str] = &[
    "hub-*",
    "code-read_file",
    "code-list_dir",
    "code-grep",
    "code-glob",
    "retrieval-*",
    "lsp-*",
    "memory-*",
    "question-*",
    "skill-*",
];

pub fn is_orchestrator_delegate_only(allowed_tools: Option<&[String]>) -> bool {
    let Some(list) = allowed_tools else {
        return false;
    };
    !list.is_empty()
        && list.iter().any(|item| item == "hub-*")
        && list
            .iter()
            .all(|item| ORCHESTRATOR_DELEGATE_ONLY_TOOLS.contains(&item.as_str()))
}

#[derive(Clone, Debug)]
pub struct HubAgentForm {
    pub open: bool,
    pub editing_agent_id: Option<String>,
    pub selected_template: Option<String>,
    pub name: TextBuffer,
    pub role: HubAgentRole,
    pub provider: Option<String>,
    pub model: TextBuffer,
    pub custom_model_mode: bool,
    pub effort: Option<String>,
    pub temperature: TextBuffer,
    pub approval_mode: String,
    pub delegate_only: bool,
    pub tool_profile: HubToolProfile,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    pub instructions: TextBuffer,
    pub agent_definition: TextBuffer,
    pub max_cost_usd: TextBuffer,
    pub cost_window: meerai_web_protocol::hub::HubCostWindow,
    pub run_deadline_secs: TextBuffer,
    pub advanced_open: bool,
    pub mcp_servers: Vec<HubMcpGrant>,
    pub working_dirs: Vec<HubDirGrant>,
    pub subagents: Vec<HubSubagentGrant>,
    pub tools: Vec<HubToolGrant>,
    pub env_vars: Vec<HubEnvGrant>,
    pub network_mode: Option<NetworkAccessMode>,
    pub network_allowlist: TextBuffer,
    pub picker: Option<HubCapabilityPicker>,
    pub error: Option<String>,
}

impl Default for HubAgentForm {
    fn default() -> Self {
        Self {
            open: false,
            editing_agent_id: None,
            selected_template: None,
            name: TextBuffer::new(""),
            role: HubAgentRole::Worker,
            provider: None,
            model: TextBuffer::new(""),
            custom_model_mode: false,
            effort: None,
            temperature: TextBuffer::new(""),
            approval_mode: "ask".to_owned(),
            delegate_only: false,
            tool_profile: HubToolProfile::Full,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            instructions: TextBuffer::new(""),
            agent_definition: TextBuffer::new(""),
            max_cost_usd: TextBuffer::new(""),
            cost_window: meerai_web_protocol::hub::HubCostWindow::Lifetime,
            run_deadline_secs: TextBuffer::new("1800"),
            advanced_open: false,
            mcp_servers: Vec::new(),
            working_dirs: Vec::new(),
            subagents: Vec::new(),
            tools: Vec::new(),
            env_vars: Vec::new(),
            network_mode: None,
            network_allowlist: TextBuffer::new(""),
            picker: None,
            error: None,
        }
    }
}

impl HubAgentForm {
    pub fn capabilities(&self) -> Option<HubAgentCapabilities> {
        let caps = HubAgentCapabilities {
            mcp_servers: self
                .mcp_servers
                .iter()
                .filter_map(|g| {
                    let server = g.server.trim();
                    (!server.is_empty()).then(|| HubMcpGrant {
                        server: server.to_owned(),
                        permission: g.permission,
                    })
                })
                .collect(),
            working_dirs: self
                .working_dirs
                .iter()
                .filter_map(|g| {
                    let path = g.path.trim();
                    (!path.is_empty()).then(|| HubDirGrant {
                        path: path.to_owned(),
                        permission: g.permission,
                    })
                })
                .collect(),
            subagents: self
                .subagents
                .iter()
                .filter_map(|g| {
                    let agent_type = g.agent_type.trim();
                    (!agent_type.is_empty()).then(|| HubSubagentGrant {
                        agent_type: agent_type.to_owned(),
                        permission: g.permission,
                    })
                })
                .collect(),
            tools: self
                .tools
                .iter()
                .filter_map(|g| {
                    let tool = g.tool.trim();
                    (!tool.is_empty()).then(|| HubToolGrant {
                        tool: tool.to_owned(),
                        permission: g.permission,
                    })
                })
                .collect(),
            env_vars: self
                .env_vars
                .iter()
                .filter_map(|g| {
                    let name = g.name.trim().to_ascii_uppercase();
                    (!name.is_empty()).then_some(HubEnvGrant {
                        name,
                        permission: g.permission,
                    })
                })
                .collect(),
            network: self.network_mode.map(|mode| HubNetworkPolicy {
                mode,
                allowlist: if mode == NetworkAccessMode::Allowlist {
                    parse_allowlist_lines(&self.network_allowlist.text)
                } else {
                    Vec::new()
                },
            }),
        };
        (!caps.is_empty()).then_some(caps)
    }
}

pub fn parse_allowlist_lines(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

#[derive(Clone, Debug)]
pub struct HubTaskForm {
    pub open: bool,
    pub task_id: Option<String>,
    pub title: TextBuffer,
    pub goal: TextBuffer,
    pub status: HubTaskStatus,
    pub assigned_agent_id: Option<String>,
}

impl Default for HubTaskForm {
    fn default() -> Self {
        Self {
            open: false,
            task_id: None,
            title: TextBuffer::new(""),
            goal: TextBuffer::new(""),
            status: HubTaskStatus::Open,
            assigned_agent_id: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct HubTriggerForm {
    pub open: bool,
    pub agent_id: String,
    pub kind: HubTriggerKind,
    pub spec: TextBuffer,
    pub timezone: TextBuffer,
    pub prompt: TextBuffer,
    pub auth_mode: HubWebhookAuthMode,
    pub enabled: bool,
}

impl Default for HubTriggerForm {
    fn default() -> Self {
        Self {
            open: false,
            agent_id: String::new(),
            kind: HubTriggerKind::Schedule,
            spec: TextBuffer::new("0 * * * *"),
            timezone: TextBuffer::new(""),
            prompt: TextBuffer::new(""),
            auth_mode: HubWebhookAuthMode::Bearer,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug)]
pub enum HubRunPromptForm {
    RunNow {
        agent_id: String,
        agent_name: String,
        prompt: TextBuffer,
    },
    Amend {
        run_id: String,
        steer: TextBuffer,
        approval_mode: String,
    },
    Continue {
        run_id: String,
        prompt: TextBuffer,
    },
    EditQueued {
        run_id: String,
        prompt: TextBuffer,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubSessionRecoveryModal {
    pub workspace: String,
    pub agent_id: String,
    pub agent_name: String,
    pub run_id: String,
    pub session_id: String,
    pub run_state: HubRunState,
    pub last_prompt: String,
    pub error: Option<String>,
    pub continue_prompt: TextBuffer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubConfirmAction {
    DeleteAgent {
        id: String,
        name: String,
        role: HubAgentRole,
    },
    DeleteTrigger {
        id: String,
        label: String,
    },
    DeleteThread {
        id: String,
        label: String,
    },
    CleanupWorkspace {
        workspace: String,
        scope: HubCleanupScope,
        agent_id: Option<String>,
        agent_name: Option<String>,
    },
    ResetWorkspace {
        path: String,
    },
    RemoveWorkspace {
        path: String,
    },
    DeleteWorkspaceEnv {
        workspace: String,
        key: String,
    },
}

#[derive(Clone, Debug)]
pub struct HubLinkForm {
    pub open: bool,
    pub from_workspace: String,
    pub to_workspace: TextBuffer,
    pub enabled: bool,
}

impl Default for HubLinkForm {
    fn default() -> Self {
        Self {
            open: false,
            from_workspace: String::new(),
            to_workspace: TextBuffer::new(""),
            enabled: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct HubProviderForm {
    pub selected_provider_id: Option<String>,
    pub api_key: TextBuffer,
    pub base_url: TextBuffer,
    pub chatgpt_attempt: Option<ChatGptLoginStartResponse>,
    pub chatgpt_paste: TextBuffer,
    pub vault_reset_open: bool,
    pub vault_reset_confirm: TextBuffer,
}

impl Default for HubProviderForm {
    fn default() -> Self {
        Self {
            selected_provider_id: None,
            api_key: TextBuffer::new(""),
            base_url: TextBuffer::new(""),
            chatgpt_attempt: None,
            chatgpt_paste: TextBuffer::new(""),
            vault_reset_open: false,
            vault_reset_confirm: TextBuffer::new(""),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubWebhookSecretBanner {
    pub trigger_id: String,
    pub token: String,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct HubSessionView {
    pub session_id: Option<String>,
    pub threads: Vec<HubThreadSummaryDto>,
    pub events: Option<HubSessionEventsResponse>,
    pub version: u64,
    pub draft: TextBuffer,
    pub sending: bool,
    pub pending_new_thread: bool,
    pub approval_mode: ApprovalModeDto,
    pub model: String,
    pub provider: String,
    pub effort: Option<meerai_web_protocol::EffortDto>,
    pub temperature: Option<f32>,
    pub expanded_digests: HashSet<String>,
    pub expanded_tools: HashSet<String>,
    pub expanded_reasoning: HashSet<String>,
    pub expanded_subagents: HashSet<String>,
}

impl Default for HubSessionView {
    fn default() -> Self {
        Self {
            session_id: None,
            threads: Vec::new(),
            events: None,
            version: 0,
            draft: TextBuffer::new(""),
            sending: false,
            pending_new_thread: false,
            approval_mode: ApprovalModeDto::Ask,
            model: String::new(),
            provider: String::new(),
            effort: None,
            temperature: None,
            expanded_digests: HashSet::new(),
            expanded_tools: HashSet::new(),
            expanded_reasoning: HashSet::new(),
            expanded_subagents: HashSet::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubMcpFormState {
    pub open: bool,
    pub editing_existing: bool,
    pub name: TextBuffer,
    pub transport: WorkspaceMcpTransportKind,
    pub command: TextBuffer,
    pub args: TextBuffer,
    pub url: TextBuffer,
    pub auth_kind: WorkspaceMcpAuthKind,
    pub env_keys: TextBuffer,
    pub read_only: bool,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for HubMcpFormState {
    fn default() -> Self {
        Self {
            open: false,
            editing_existing: false,
            name: TextBuffer::new(""),
            transport: WorkspaceMcpTransportKind::Stdio,
            command: TextBuffer::new(""),
            args: TextBuffer::new(""),
            url: TextBuffer::new(""),
            auth_kind: WorkspaceMcpAuthKind::None,
            env_keys: TextBuffer::new(""),
            read_only: false,
            busy: false,
            error: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubMcpAuthPanelState {
    pub server_name: String,
    pub auth_kind: WorkspaceMcpAuthKind,
    pub pending_oauth: Option<StartWorkspaceMcpAuthResponse>,
    pub oauth_callback_input: TextBuffer,
    pub bearer_token: TextBuffer,
    pub env_values: Vec<(String, TextBuffer)>,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubSubagentFormState {
    pub open: bool,
    pub editing_existing: bool,
    pub id: TextBuffer,
    pub description: TextBuffer,
    pub instructions: TextBuffer,
    pub model: TextBuffer,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for HubSubagentFormState {
    fn default() -> Self {
        Self {
            open: false,
            editing_existing: false,
            id: TextBuffer::new(""),
            description: TextBuffer::new(""),
            instructions: TextBuffer::new(""),
            model: TextBuffer::new(""),
            busy: false,
            error: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubToolFormState {
    pub open: bool,
    pub editing_existing: bool,
    pub id: TextBuffer,
    pub description: TextBuffer,
    pub command: TextBuffer,
    pub args: TextBuffer,
    pub effect: WorkspaceToolEffect,
    pub timeout_secs: TextBuffer,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for HubToolFormState {
    fn default() -> Self {
        Self {
            open: false,
            editing_existing: false,
            id: TextBuffer::new(""),
            description: TextBuffer::new(""),
            command: TextBuffer::new(""),
            args: TextBuffer::new(""),
            effect: WorkspaceToolEffect::Read,
            timeout_secs: TextBuffer::new("60"),
            busy: false,
            error: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HubWorkspaceModelsFormState {
    pub workspace: String,
    pub default_provider: Option<String>,
    pub default_model: String,
    pub custom_model_mode: bool,
    pub default_effort: Option<String>,
    pub default_temperature: TextBuffer,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HubWorkspaceBudgetFormState {
    pub workspace: String,
    pub max_cost_usd: TextBuffer,
    pub cost_window: meerai_web_protocol::hub::HubCostWindow,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HubWorkspaceNetworkFormState {
    pub workspace: String,
    pub mode: NetworkAccessMode,
    pub allowlist: TextBuffer,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubWorkspaceTelegramFormState {
    pub workspace: String,
    pub enabled: bool,
    pub chat_id: TextBuffer,
    pub allowed_user_ids: TextBuffer,
    pub bot_token: TextBuffer,
    pub token_env: TextBuffer,
    pub api_base_url: TextBuffer,
    pub notify_approvals: bool,
    pub notify_permissions: bool,
    pub notify_questions: bool,
    pub notify_failures: bool,
    pub notify_completions: bool,
    pub allow_chat: bool,
    pub poll_timeout_secs: TextBuffer,
    pub busy: bool,
    pub testing: bool,
    pub test_result: Option<String>,
    pub error: Option<String>,
}

impl Default for HubWorkspaceTelegramFormState {
    fn default() -> Self {
        Self {
            workspace: String::new(),
            enabled: false,
            chat_id: TextBuffer::new(""),
            allowed_user_ids: TextBuffer::new(""),
            bot_token: TextBuffer::new(""),
            token_env: TextBuffer::new(""),
            api_base_url: TextBuffer::new(""),
            notify_approvals: true,
            notify_permissions: true,
            notify_questions: true,
            notify_failures: true,
            notify_completions: false,
            allow_chat: true,
            poll_timeout_secs: TextBuffer::new("25"),
            busy: false,
            testing: false,
            test_result: None,
            error: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubEnvFormState {
    pub open: bool,
    pub key: TextBuffer,
    pub value: TextBuffer,
    pub description: TextBuffer,
    pub is_secret: bool,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for HubEnvFormState {
    fn default() -> Self {
        Self {
            open: false,
            key: TextBuffer::new(""),
            value: TextBuffer::new(""),
            description: TextBuffer::new(""),
            is_secret: true,
            busy: false,
            error: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct HubWorkspaceSettingsState {
    pub models_form: HubWorkspaceModelsFormState,
    pub budget_form: HubWorkspaceBudgetFormState,
    pub network_form: HubWorkspaceNetworkFormState,
    pub telegram_form: HubWorkspaceTelegramFormState,
    pub agent_custom_models: HashSet<String>,
    pub mcp_form: HubMcpFormState,
    pub mcp_auth: Option<HubMcpAuthPanelState>,
    pub subagent_form: HubSubagentFormState,
    pub tool_form: HubToolFormState,
    pub env_form: HubEnvFormState,
    pub dir_path_input: TextBuffer,
    pub dir_permission: HubDirPermissionDto,
}

impl Default for HubWorkspaceSettingsState {
    fn default() -> Self {
        Self {
            models_form: HubWorkspaceModelsFormState::default(),
            budget_form: HubWorkspaceBudgetFormState::default(),
            network_form: HubWorkspaceNetworkFormState::default(),
            telegram_form: HubWorkspaceTelegramFormState::default(),
            agent_custom_models: HashSet::new(),
            mcp_form: HubMcpFormState::default(),
            mcp_auth: None,
            subagent_form: HubSubagentFormState::default(),
            tool_form: HubToolFormState::default(),
            env_form: HubEnvFormState::default(),
            dir_path_input: TextBuffer::new(""),
            dir_permission: HubDirPermissionDto::Read,
        }
    }
}

#[derive(Clone, Debug)]
pub struct HubState {
    pub connected: bool,
    pub loading: bool,
    pub bootstrapped: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub tab: HubTab,
    pub status: Option<HubStatusDto>,
    pub workspaces: Vec<WorkspaceOverviewDto>,
    pub selected_workspace: Option<String>,
    pub workspace_catalog: Option<WorkspaceCatalogDto>,
    pub workspace_catalog_loading: bool,
    pub agents: Vec<HubAgentDto>,
    pub worker_templates: Vec<WorkerTemplateDto>,
    pub tasks: Vec<HubTaskDto>,
    pub runs: Vec<HubRunDto>,
    pub triggers: Vec<HubTriggerDto>,
    pub latest_webhook_secret: Option<HubWebhookSecretBanner>,
    pub inbox: Vec<InboxItemDto>,
    pub permission_requests: Vec<HubPermissionRequestDto>,
    pub perm_decision_notes: HashMap<String, TextBuffer>,
    pub env_requests: Vec<HubEnvRequestDto>,
    pub env_prompt_values: HashMap<String, TextBuffer>,
    pub env_prompt_secrets: HashMap<String, bool>,
    pub env_prompt_notes: HashMap<String, TextBuffer>,
    pub inbox_decline_reasons: HashMap<String, TextBuffer>,
    pub inbox_question_selected: HashMap<String, HashMap<String, Vec<String>>>,
    pub inbox_question_custom: HashMap<String, HashMap<String, TextBuffer>>,
    pub workspace_links: Vec<HubWorkspaceLinkDto>,
    pub notifications: Vec<HubNotificationDto>,
    pub notifications_open: bool,
    pub rail_open: bool,
    pub inspector_open: bool,
    pub providers: Option<ProvidersResponse>,
    pub session: HubSessionView,
    pub workspace_form: HubWorkspaceForm,
    pub agent_form: HubAgentForm,
    pub settings: HubWorkspaceSettingsState,
    pub task_form: HubTaskForm,
    pub trigger_form: HubTriggerForm,
    pub run_prompt_form: Option<HubRunPromptForm>,
    pub confirm: Option<HubConfirmAction>,
    pub prompted_recovery_runs: HashSet<String>,
    pub prompted_resume_workspaces: HashSet<String>,
    pub prompted_trust_workspaces: HashSet<String>,
    pub link_form: HubLinkForm,
    pub provider_form: HubProviderForm,
    pub dir_browser: Option<HubDirBrowserState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubDirPickerTarget {
    WorkspaceRoot,
    WizardExternalDir(usize),
    SettingsExternalDir,
    CrossWorkspaceLinkFrom,
    CrossWorkspaceLinkTo,
}

impl HubDirPickerTarget {
    pub fn title(self) -> &'static str {
        match self {
            Self::WorkspaceRoot => "Choose workspace directory",
            Self::WizardExternalDir(_) | Self::SettingsExternalDir => {
                "Choose external working directory"
            }
            Self::CrossWorkspaceLinkFrom | Self::CrossWorkspaceLinkTo => {
                "Choose linked workspace directory"
            }
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::WorkspaceRoot => {
                "Select the project root folder. Configuration and discovery load from <workspace>/.meerai."
            }
            Self::WizardExternalDir(_) | Self::SettingsExternalDir => {
                "Select a folder outside the workspace root where workers store task data and temporary scripts."
            }
            Self::CrossWorkspaceLinkFrom | Self::CrossWorkspaceLinkTo => {
                "Select a Hub workspace folder for cross-workspace orchestrator handoffs."
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubDirBrowserState {
    pub target: HubDirPickerTarget,
    pub current_path: String,
    pub parent_path: Option<String>,
    pub home_path: Option<String>,
    pub entries: Vec<DirectoryEntryDto>,
    pub filter: TextBuffer,
    pub show_hidden: bool,
    pub loading: bool,
    pub error: Option<String>,
}

impl Default for HubState {
    fn default() -> Self {
        Self {
            connected: false,
            loading: false,
            bootstrapped: false,
            error: None,
            notice: None,
            tab: HubTab::Chat,
            status: None,
            workspaces: Vec::new(),
            selected_workspace: None,
            workspace_catalog: None,
            workspace_catalog_loading: false,
            agents: Vec::new(),
            worker_templates: Vec::new(),
            tasks: Vec::new(),
            runs: Vec::new(),
            triggers: Vec::new(),
            latest_webhook_secret: None,
            inbox: Vec::new(),
            permission_requests: Vec::new(),
            perm_decision_notes: HashMap::new(),
            env_requests: Vec::new(),
            env_prompt_values: HashMap::new(),
            env_prompt_secrets: HashMap::new(),
            env_prompt_notes: HashMap::new(),
            inbox_decline_reasons: HashMap::new(),
            inbox_question_selected: HashMap::new(),
            inbox_question_custom: HashMap::new(),
            workspace_links: Vec::new(),
            notifications: Vec::new(),
            notifications_open: false,
            rail_open: true,
            inspector_open: false,
            providers: None,
            session: HubSessionView::default(),
            workspace_form: HubWorkspaceForm::default(),
            agent_form: HubAgentForm::default(),
            settings: HubWorkspaceSettingsState::default(),
            task_form: HubTaskForm::default(),
            trigger_form: HubTriggerForm::default(),
            run_prompt_form: None,
            confirm: None,
            prompted_recovery_runs: HashSet::new(),
            prompted_resume_workspaces: HashSet::new(),
            prompted_trust_workspaces: HashSet::new(),
            link_form: HubLinkForm::default(),
            provider_form: HubProviderForm::default(),
            dir_browser: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubSseAction {
    None,
    RefreshWorkspaces,
    RefreshWorkspace(String),
    RefreshInbox,
    RefreshLinks,
    RefreshSession(String),
}

pub fn set_app_mode(state: &mut AppState, mode: AppMode, tx: Option<&mut UiEffects>) -> bool {
    let changing = state.app_mode != mode;
    state.app_mode = mode;
    if mode.is_hub() {
        state.modal = None;
        state.error_banner = None;
        if changing {
            super::misc::set_status_notice(state, "Switched to Hub mode");
        }
        maybe_open_hub_session_recovery(state);
    } else if changing {
        state.hub.settings.telegram_form.bot_token.replace_text("");
        super::misc::set_status_notice(state, "Switched to Agent mode");
    }
    if changing && let Some(tx) = tx {
        tx.replace_url(mode.url_path());
    }
    changing && mode.is_hub()
}

pub fn toggle_hub_mode(state: &mut AppState) {
    let next = if state.app_mode.is_hub() {
        AppMode::Agent
    } else {
        AppMode::Hub
    };
    let _ = set_app_mode(state, next, None);
}

pub fn hub_badge_count(state: &AppState) -> usize {
    let unacked = state
        .hub
        .notifications
        .iter()
        .filter(|item| !item.acknowledged)
        .count();
    let pending_perms = state
        .hub
        .permission_requests
        .iter()
        .filter(|item| {
            matches!(
                item.status,
                HubPermissionRequestStatus::Escalated
                    | HubPermissionRequestStatus::PendingOrchestrator
            )
        })
        .count();
    let pending_envs = state
        .hub
        .env_requests
        .iter()
        .filter(|item| {
            matches!(
                item.status,
                HubEnvRequestStatus::PendingUser
                    | HubEnvRequestStatus::Escalated
                    | HubEnvRequestStatus::PendingOrchestrator
            )
        })
        .count();
    state.hub.inbox.len() + pending_perms + pending_envs + unacked
}

pub fn select_hub_workspace(state: &mut AppState, workspace: String) {
    if state.hub.selected_workspace.as_deref() == Some(workspace.as_str()) {
        return;
    }
    state.hub.selected_workspace = Some(workspace.clone());
    state.hub.workspace_catalog = None;
    state.hub.workspace_catalog_loading = true;
    state.hub.settings.models_form = HubWorkspaceModelsFormState::default();
    state.hub.settings.budget_form = HubWorkspaceBudgetFormState::default();
    state.hub.settings.network_form = HubWorkspaceNetworkFormState::default();
    state.hub.settings.telegram_form = HubWorkspaceTelegramFormState::default();
    state.hub.settings.agent_custom_models.clear();
    state.hub.settings.mcp_auth = None;
    state.hub.session.session_id = None;
    state.hub.session.threads.clear();
    state.hub.session.events = None;
    state.hub.session.pending_new_thread = false;
    state.hub.session.provider.clear();
    state.hub.session.model.clear();
    state.hub.session.effort = None;
    state.hub.session.temperature = None;
    state.hub.session.version = state.hub.session.version.wrapping_add(1);
    state.hub.link_form.from_workspace = workspace;
    maybe_open_hub_trust_review(state);
}

pub fn select_hub_tab(state: &mut AppState, tab: HubTab) {
    if state.hub.tab == HubTab::Settings && tab != HubTab::Settings {
        state.hub.settings.telegram_form.bot_token.replace_text("");
    }
    state.hub.tab = tab;
    state.hub.error = None;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubCommandOutcome {
    NotACommand,
    Handled,
}

pub const HUB_COMMANDS: &[(&str, &str)] = &[
    (
        "/compact",
        "Summarize older turns. Optional focus: /compact <focus>",
    ),
    ("/cancel", "Stop the running turn on this thread"),
    ("/mode", "Set approval mode: /mode plan|ask|auto"),
    ("/model", "Pick the model for this thread"),
    (
        "/rewind",
        "Rewind the last turn: /rewind [both|code|conversation]",
    ),
    ("/new", "Start a new thread: /new [first message]"),
    ("/delete", "Delete this thread permanently (asks first)"),
    ("/help", "List Hub composer commands"),
];

pub fn hub_command_matches(prefix: &str) -> Vec<(&'static str, &'static str)> {
    let needle = prefix.trim().to_ascii_lowercase();
    HUB_COMMANDS
        .iter()
        .filter(|(name, _)| name.starts_with(needle.as_str()) || needle.is_empty())
        .copied()
        .collect()
}

pub fn dispatch_hub_command(state: &mut AppState, raw: &str) -> HubCommandOutcome {
    let text = raw.trim();
    let Some(rest) = text.strip_prefix('/') else {
        return HubCommandOutcome::NotACommand;
    };
    let mut parts = rest.splitn(2, char::is_whitespace);
    let name = format!("/{}", parts.next().unwrap_or_default().to_ascii_lowercase());
    let arg = parts.next().unwrap_or_default().trim().to_owned();
    let session_id = state.hub.session.session_id.clone();
    let orchestrator = selected_orchestrator_id(&state.hub);

    match name.as_str() {
        "/help" => {
            let lines = HUB_COMMANDS
                .iter()
                .map(|(cmd, help)| format!("{cmd} — {help}"))
                .collect::<Vec<_>>()
                .join("  ·  ");
            state.hub.notice = Some(lines);
        }
        "/compact" => match session_id {
            Some(sid) => {
                if let Some(t) = crate::transport::current() {
                    t.hub_compact_session(sid, (!arg.is_empty()).then_some(arg));
                }
                state.hub.notice = Some("Compacting this thread…".to_owned());
            }
            None => {
                state.hub.error = Some("/compact needs an open thread".to_owned());
            }
        },
        "/cancel" => match session_id {
            Some(sid) => {
                if let Some(t) = crate::transport::current() {
                    t.hub_cancel_thread(sid);
                }
            }
            None => {
                state.hub.error = Some("/cancel needs an open thread".to_owned());
            }
        },
        "/mode" => {
            if current_session_is_orchestrator(state) {
                state.hub.session.approval_mode = ApprovalModeDto::Auto;
                state.hub.notice = Some("Orchestrator approval mode is fixed to Auto.".to_owned());
            } else if arg.is_empty() {
                state.hub.notice = Some(format!(
                    "Approval mode is '{}'. Use /mode plan|ask|auto.",
                    hub_approval_mode_label(state.hub.session.approval_mode)
                ));
            } else {
                match parse_hub_approval_mode(&arg) {
                    Some(mode) => match session_id {
                        Some(sid) => {
                            state.hub.session.approval_mode = mode;
                            if let Some(thread) = state
                                .hub
                                .session
                                .threads
                                .iter_mut()
                                .find(|t| t.session_id == sid)
                            {
                                thread.approval_mode =
                                    Some(hub_approval_mode_label(mode).to_owned());
                            }
                            if let Some(t) = crate::transport::current() {
                                t.hub_set_session_mode(sid, mode);
                            }
                        }
                        None => {
                            state.hub.error = Some("/mode needs an open thread".to_owned());
                        }
                    },
                    None => {
                        state.hub.error = Some(format!("Unknown approval mode '{arg}'"));
                    }
                }
            }
        }
        "/model" => {
            open_hub_model_input(state);
        }
        "/rewind" => {
            let scope = match arg.to_ascii_lowercase().as_str() {
                "" | "both" => HubRewindScope::Both,
                "code" => HubRewindScope::Code,
                "conversation" => HubRewindScope::Conversation,
                other => {
                    state.hub.error = Some(format!("Unknown rewind scope '{other}'"));
                    return HubCommandOutcome::Handled;
                }
            };
            let last_turn = state
                .hub
                .session
                .events
                .as_ref()
                .and_then(|events| {
                    events.entries.iter().rev().find_map(|entry| match entry {
                        meerai_web_protocol::TranscriptEntryDto::User { turn_id, .. } => {
                            turn_id.clone()
                        }
                        _ => None,
                    })
                })
                .map(|turn_id| turn_id.to_owned());
            match (session_id, last_turn) {
                (Some(sid), Some(turn_id)) => {
                    if let Some(t) = crate::transport::current() {
                        t.hub_rewind_session(
                            sid,
                            meerai_web_protocol::hub::RewindSessionRequest { turn_id, scope },
                        );
                    }
                }
                _ => {
                    state.hub.error =
                        Some("/rewind needs an open thread with at least one turn".to_owned());
                }
            }
        }
        "/new" => match orchestrator {
            Some(agent_id) => {
                if arg.is_empty() {
                    start_new_hub_orchestrator_session(state);
                } else {
                    close_hub_session_recovery(state);
                    state.hub.session.session_id = None;
                    state.hub.session.events = None;
                    state.hub.session.pending_new_thread = true;
                    state.hub.session.provider.clear();
                    state.hub.session.model.clear();
                    state.hub.session.effort = None;
                    state.hub.session.temperature = None;
                    sync_hub_session_controls(state);
                    state.hub.session.version = state.hub.session.version.wrapping_add(1);
                    if let Some(t) = crate::transport::current() {
                        t.hub_run_agent_new_thread(agent_id, arg);
                    }
                }
            }
            None => {
                state.hub.error = Some("/new needs a selected workspace orchestrator".to_owned());
            }
        },
        "/delete" => match session_id {
            Some(sid) => {
                let label = state
                    .hub
                    .session
                    .threads
                    .iter()
                    .find(|t| t.session_id == sid)
                    .and_then(|t| t.title.clone())
                    .unwrap_or_else(|| sid.clone());
                open_hub_confirm(state, HubConfirmAction::DeleteThread { id: sid, label });
            }
            None => {
                state.hub.error = Some("/delete needs an open thread".to_owned());
            }
        },
        _ => {
            state.hub.error = Some(format!("Unknown command '{name}'. Try /help."));
        }
    }
    HubCommandOutcome::Handled
}

pub fn open_hub_confirm(state: &mut AppState, action: HubConfirmAction) {
    state.hub.confirm = None;
    state.modal = Some(ActiveModal::HubConfirm(action));
}

pub fn close_hub_confirm(state: &mut AppState) {
    state.hub.confirm = None;
    if matches!(state.modal, Some(ActiveModal::HubConfirm(_))) {
        state.modal = None;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubSessionTabItem {
    pub id: Option<String>,
    pub title: String,
    pub status_class: &'static str,
    pub active: bool,
    pub is_draft: bool,
}

fn hub_session_status_class(hub: &HubState, session_id: &str) -> &'static str {
    if hub.session.session_id.as_deref() == Some(session_id)
        && let Some(events) = &hub.session.events
    {
        return match events.status {
            SessionStatus::Running => "running",
            SessionStatus::WaitingApproval | SessionStatus::WaitingQuestion => "waiting",
            SessionStatus::Idle => "idle",
        };
    }
    if hub.runs.iter().any(|run| {
        run.session_id == session_id
            && matches!(run.state, HubRunState::Queued | HubRunState::Running)
    }) {
        return "running";
    }
    if hub
        .runs
        .iter()
        .any(|run| run.session_id == session_id && run.state == HubRunState::Parked)
    {
        return "waiting";
    }
    "idle"
}

pub fn hub_session_tabs(hub: &HubState) -> Vec<HubSessionTabItem> {
    if hub.selected_workspace.is_none() {
        return Vec::new();
    }
    let active_sid = hub.session.session_id.as_deref();
    let in_chat = hub.tab == HubTab::Chat;
    let is_draft = hub.session.pending_new_thread;
    let mut tabs: Vec<HubSessionTabItem> = hub
        .session
        .threads
        .iter()
        .filter(|t| {
            hub.agents
                .iter()
                .find(|a| a.id == t.agent_id)
                .is_none_or(|a| a.role == HubAgentRole::Orchestrator)
        })
        .enumerate()
        .map(|(idx, t)| {
            let title = t
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("Session {}", idx + 1));
            HubSessionTabItem {
                id: Some(t.session_id.clone()),
                title,
                status_class: hub_session_status_class(hub, &t.session_id),
                active: in_chat && !is_draft && active_sid == Some(t.session_id.as_str()),
                is_draft: false,
            }
        })
        .collect();

    if let Some(open_sid) = active_sid
        && !hub.session.threads.iter().any(|t| t.session_id == open_sid)
        && let Some(orch_name) = hub
            .runs
            .iter()
            .find(|r| r.session_id == open_sid)
            .and_then(|r| hub.agents.iter().find(|a| a.id == r.agent_id))
            .filter(|a| a.role == HubAgentRole::Orchestrator)
            .map(|a| a.name.clone())
    {
        tabs.push(HubSessionTabItem {
            id: Some(open_sid.to_owned()),
            title: orch_name,
            status_class: hub_session_status_class(hub, open_sid),
            active: in_chat && !is_draft,
            is_draft: false,
        });
    }

    if is_draft {
        tabs.push(HubSessionTabItem {
            id: None,
            title: "New session".to_owned(),
            status_class: "idle",
            active: in_chat,
            is_draft: true,
        });
    }

    tabs
}

pub fn open_hub_session(state: &mut AppState, session_id: String) {
    state.hub.session.session_id = Some(session_id);
    state.hub.session.pending_new_thread = false;
    state.hub.session.events = None;
    state.hub.session.version = state.hub.session.version.wrapping_add(1);
    state.hub.tab = HubTab::Chat;
    sync_hub_session_controls(state);
}

pub fn cancel_hub_new_session_draft(state: &mut AppState) {
    if !state.hub.session.pending_new_thread {
        return;
    }
    state.hub.session.pending_new_thread = false;
    if state.hub.session.session_id.is_none()
        && let Some(first) = state.hub.session.threads.first()
    {
        state.hub.session.session_id = Some(first.session_id.clone());
    }
    state.hub.session.version = state.hub.session.version.wrapping_add(1);
    sync_hub_session_controls(state);
}

pub fn is_broken_run_state(state: HubRunState) -> bool {
    matches!(
        state,
        HubRunState::Interrupted | HubRunState::Failed | HubRunState::Cancelled
    )
}

pub fn latest_broken_orchestrator_run(state: &HubState) -> Option<HubRunDto> {
    let orch_id = selected_orchestrator_id(state)?;
    let latest = state.runs.iter().find(|run| run.agent_id == orch_id)?;
    is_broken_run_state(latest.state).then(|| latest.clone())
}

pub fn latest_resumable_orchestrator_run(state: &HubState) -> Option<HubRunDto> {
    let orch_id = selected_orchestrator_id(state)?;
    let latest = state.runs.iter().find(|run| run.agent_id == orch_id)?;
    (is_broken_run_state(latest.state) || latest.state == HubRunState::Done).then(|| latest.clone())
}

pub fn open_hub_session_recovery(state: &mut AppState, run: &HubRunDto) {
    state.hub.prompted_recovery_runs.insert(run.id.clone());
    let agent = state.hub.agents.iter().find(|a| a.id == run.agent_id);
    let agent_name = agent
        .map(|a| a.name.clone())
        .unwrap_or_else(|| "Orchestrator".to_owned());
    let workspace = agent
        .map(|a| a.workspace.clone())
        .or_else(|| state.hub.selected_workspace.clone())
        .unwrap_or_default();
    if !workspace.is_empty() {
        state
            .hub
            .prompted_resume_workspaces
            .insert(workspace.clone());
    }
    let default_prompt = match run.state {
        HubRunState::Done => "Review repository status and continue.",
        HubRunState::Interrupted => "Review the interrupted session state and continue.",
        HubRunState::Failed => "Review the previous error and continue.",
        HubRunState::Cancelled => "Review where we stopped and continue.",
        _ => "Continue the previous session.",
    };
    state.modal = Some(ActiveModal::HubSessionRecovery(HubSessionRecoveryModal {
        workspace,
        agent_id: run.agent_id.clone(),
        agent_name,
        run_id: run.id.clone(),
        session_id: run.session_id.clone(),
        run_state: run.state,
        last_prompt: run.prompt.clone(),
        error: run.error.clone(),
        continue_prompt: TextBuffer::new(default_prompt),
    }));
}

pub fn maybe_open_hub_session_recovery(state: &mut AppState) {
    if state.app_mode != AppMode::Hub || state.modal.is_some() {
        return;
    }
    if let Some(run) = latest_broken_orchestrator_run(&state.hub) {
        if !state.hub.prompted_recovery_runs.contains(&run.id) {
            open_hub_session_recovery(state, &run);
        }
        return;
    }
    let Some(run) = latest_resumable_orchestrator_run(&state.hub) else {
        return;
    };
    if state.hub.prompted_recovery_runs.contains(&run.id) {
        return;
    }
    let workspace = state
        .hub
        .agents
        .iter()
        .find(|a| a.id == run.agent_id)
        .map(|a| a.workspace.as_str())
        .or(state.hub.selected_workspace.as_deref())
        .unwrap_or_default();
    if !workspace.is_empty() && state.hub.prompted_resume_workspaces.contains(workspace) {
        return;
    }
    open_hub_session_recovery(state, &run);
}

pub fn reopen_hub_session_recovery(state: &mut AppState) {
    let Some(run) = latest_broken_orchestrator_run(&state.hub)
        .or_else(|| latest_resumable_orchestrator_run(&state.hub))
    else {
        return;
    };
    open_hub_session_recovery(state, &run);
}

pub fn close_hub_session_recovery(state: &mut AppState) {
    if matches!(state.modal, Some(ActiveModal::HubSessionRecovery(_))) {
        state.modal = None;
    }
}

pub fn discovery_has_untrusted_items(d: &WorkspaceDiscoveryDto) -> bool {
    matches!(d.crons_trust, TrustState::NeedsTrust)
        || matches!(d.mcp_trust, TrustState::NeedsTrust)
        || matches!(d.hooks_trust, TrustState::NeedsTrust)
        || matches!(d.tools_trust, TrustState::NeedsTrust)
        || matches!(d.telegram_trust, TrustState::NeedsTrust)
        || matches!(d.hub_yml_trust, TrustState::NeedsTrust)
}

pub fn open_hub_trust_review(state: &mut AppState, workspace: String) {
    state
        .hub
        .prompted_trust_workspaces
        .insert(workspace.clone());
    state.modal = Some(ActiveModal::HubTrustReview { workspace });
}

pub fn close_hub_trust_review(state: &mut AppState) {
    if matches!(state.modal, Some(ActiveModal::HubTrustReview { .. })) {
        state.modal = None;
        maybe_open_hub_session_recovery(state);
    }
}

pub fn maybe_open_hub_trust_review(state: &mut AppState) {
    if state.app_mode != AppMode::Hub || state.modal.is_some() {
        return;
    }
    let Some(selected) = state.hub.selected_workspace.as_deref() else {
        return;
    };
    let Some(ws) = state
        .hub
        .workspaces
        .iter()
        .find(|w| w.workspace == selected)
        .cloned()
    else {
        return;
    };
    if state.hub.prompted_trust_workspaces.contains(&ws.workspace) {
        return;
    }
    if discovery_has_untrusted_items(&ws.discovery) {
        open_hub_trust_review(state, ws.workspace);
    }
}

pub fn start_new_hub_orchestrator_session(state: &mut AppState) {
    close_hub_session_recovery(state);
    if let Some(ws) = state.hub.selected_workspace.clone() {
        state.hub.prompted_resume_workspaces.insert(ws);
    }
    state.hub.session.session_id = None;
    state.hub.session.events = None;
    state.hub.session.pending_new_thread = true;
    state.hub.session.provider.clear();
    state.hub.session.model.clear();
    state.hub.session.effort = None;
    state.hub.session.temperature = None;
    state.hub.tab = HubTab::Chat;
    sync_hub_session_controls(state);
    state.hub.session.version = state.hub.session.version.wrapping_add(1);
    state.hub.notice = Some("New thread ready. Send a message to start it.".to_owned());
}

pub fn current_session_is_orchestrator(state: &AppState) -> bool {
    if let Some(sid) = state.hub.session.session_id.as_deref()
        && let Some(thread) = state
            .hub
            .session
            .threads
            .iter()
            .find(|t| t.session_id == sid)
        && let Some(agent) = state.hub.agents.iter().find(|a| a.id == thread.agent_id)
    {
        return agent.role == HubAgentRole::Orchestrator;
    }
    if state.hub.session.session_id.is_none() {
        return selected_orchestrator_id(&state.hub).is_some();
    }
    false
}

fn sync_hub_session_controls(state: &mut AppState) {
    let sid = state.hub.session.session_id.clone();
    let (_, _, _, default_effort, default_temperature) =
        resolve_draft_hub_session_defaults(&state.hub);
    if let Some(sid) = sid
        && let Some(thread) = state
            .hub
            .session
            .threads
            .iter()
            .find(|t| t.session_id == sid)
    {
        state.hub.session.provider = thread.provider.clone().unwrap_or_default();
        state.hub.session.model = thread.model.clone().unwrap_or_default();
        match thread.effort.as_deref().and_then(EffortDto::parse) {
            Some(effort) => {
                state.hub.session.effort = Some(effort);
                state.hub.session.temperature = thread.temperature;
            }
            None => {
                state.hub.session.effort = default_effort;
                state.hub.session.temperature = thread.temperature.or(default_temperature);
            }
        }
        if current_session_is_orchestrator(state) {
            state.hub.session.approval_mode = ApprovalModeDto::Auto;
        } else if let Some(mode) = thread
            .approval_mode
            .as_deref()
            .and_then(parse_hub_approval_mode)
        {
            state.hub.session.approval_mode = mode;
        }
    }
    if current_session_is_orchestrator(state) {
        state.hub.session.approval_mode = ApprovalModeDto::Auto;
    }
    sync_hub_session_defaults(state);
}

fn resolve_draft_hub_session_defaults(
    hub: &HubState,
) -> (
    bool,
    Option<String>,
    Option<String>,
    Option<EffortDto>,
    Option<f32>,
) {
    let ws = hub
        .selected_workspace
        .as_deref()
        .and_then(|sel| hub.workspaces.iter().find(|w| w.workspace == sel));
    let orch = selected_orchestrator_id(hub)
        .and_then(|id| hub.agents.iter().find(|a| a.id == id))
        .or_else(|| ws.and_then(|w| w.orchestrator.as_ref()));
    let has_record = ws.is_some() || orch.is_some();

    let agent_provider = orch
        .and_then(|a| a.provider.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ws_provider = ws
        .and_then(|w| w.default_provider.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let provider = agent_provider.or(ws_provider).map(ToOwned::to_owned);

    let agent_model = orch
        .and_then(|a| a.model.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ws_model = ws
        .and_then(|w| w.default_model.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| agent_provider.is_none() || agent_provider == ws_provider);
    let model = agent_model.or(ws_model).map(ToOwned::to_owned);

    let effort = orch
        .and_then(|a| a.effort.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            ws.and_then(|w| w.default_effort.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .and_then(EffortDto::parse);
    let temperature = orch
        .and_then(|a| a.temperature)
        .or_else(|| ws.and_then(|w| w.default_temperature));

    (has_record, provider, model, effort, temperature)
}

fn sync_hub_session_defaults(state: &mut AppState) {
    let (has_record, provider, model, effort, temperature) =
        resolve_draft_hub_session_defaults(&state.hub);
    if !has_record {
        return;
    }
    if state.hub.session.session_id.is_none() {
        state.hub.session.provider = provider.unwrap_or_default();
        state.hub.session.model = model.unwrap_or_default();
        state.hub.session.effort = effort;
        state.hub.session.temperature = temperature;
        return;
    }
    if !state.hub.session.provider.is_empty() && !state.hub.session.model.is_empty() {
        return;
    }
    if state.hub.session.provider.is_empty() {
        state.hub.session.provider = provider.unwrap_or_default();
    }
    if state.hub.session.model.is_empty() {
        state.hub.session.model = model.unwrap_or_default();
    }
}

pub fn resolved_workspace_provider_model(hub: &HubState) -> (Option<String>, Option<String>) {
    let ws = hub
        .selected_workspace
        .as_deref()
        .and_then(|sel| hub.workspaces.iter().find(|w| w.workspace == sel));
    let ws_orch = selected_orchestrator_id(hub)
        .and_then(|id| hub.agents.iter().find(|a| a.id == id))
        .or_else(|| ws.and_then(|w| w.orchestrator.as_ref()));
    let ws_prov = ws
        .and_then(|w| w.default_provider.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let orch_prov = ws_orch
        .and_then(|a| a.provider.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let default_prov = hub
        .providers
        .as_ref()
        .and_then(|p| p.default_provider.clone());
    let provider = ws_prov.clone().or(orch_prov.clone()).or(default_prov);

    let ws_model = ws
        .and_then(|w| w.default_model.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| ws_prov.is_none() || ws_prov == provider)
        .map(ToOwned::to_owned);
    let orch_model = ws_orch
        .and_then(|a| a.model.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| orch_prov.is_none() || orch_prov == provider)
        .map(ToOwned::to_owned);
    let default_model = provider.as_ref().and_then(|pid| {
        hub.providers
            .as_ref()
            .and_then(|p| p.providers.iter().find(|item| &item.id == pid))
            .and_then(|item| item.default_model.clone())
    });
    let model = ws_model.or(orch_model).or(default_model);
    (provider, model)
}

pub fn agent_model_badge(agent: &HubAgentDto, hub: &HubState) -> String {
    let (ws_prov, ws_model) = resolved_workspace_provider_model(hub);
    if agent.role == HubAgentRole::Orchestrator {
        let p = agent
            .provider
            .as_deref()
            .or(ws_prov.as_deref())
            .unwrap_or("Workspace default");
        let m = agent
            .model
            .as_deref()
            .or_else(|| {
                agent.provider.as_deref().and_then(|pid| {
                    hub.providers
                        .as_ref()
                        .and_then(|resp| resp.providers.iter().find(|item| item.id == pid))
                        .and_then(|item| item.default_model.as_deref())
                })
            })
            .or(ws_model.as_deref())
            .unwrap_or("provider default");
        return format!("{p} / {m}");
    }
    match (&agent.provider, &agent.model) {
        (Some(p), Some(m)) => format!("{p} / {m}"),
        (Some(p), None) => {
            let m = hub
                .providers
                .as_ref()
                .and_then(|resp| resp.providers.iter().find(|item| item.id == *p))
                .and_then(|item| item.default_model.as_deref())
                .unwrap_or("default");
            format!("{p} / {m}")
        }
        (None, Some(m)) => {
            let p = ws_prov.as_deref().unwrap_or("default");
            format!("{p} / {m}")
        }
        (None, None) => match (ws_prov.as_deref(), ws_model.as_deref()) {
            (Some(p), Some(m)) => format!("{p} / {m} (inherited)"),
            (Some(p), None) => format!("{p} / default (inherited)"),
            (None, Some(m)) => format!("default / {m} (inherited)"),
            (None, None) => "inherit workspace default".to_owned(),
        },
    }
}

pub fn parse_optional_temperature(raw: &str) -> Result<Option<f32>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let value = trimmed
        .parse::<f32>()
        .map_err(|_| "Temperature must be a number between 0.0 and 2.0.".to_owned())?;
    if !value.is_finite() || !(0.0..=2.0).contains(&value) {
        return Err("Temperature must be between 0.0 and 2.0.".to_owned());
    }
    Ok(Some(value))
}

pub fn format_optional_temperature(temp: Option<f32>) -> String {
    temp.map(|v| {
        let s = format!("{v:.2}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s.is_empty() {
            "0".to_owned()
        } else {
            s.to_owned()
        }
    })
    .unwrap_or_default()
}

pub fn workspace_default_sampling(
    hub: &HubState,
    workspace: &str,
) -> (Option<String>, Option<f32>) {
    if let Some(cat) = hub
        .workspace_catalog
        .as_ref()
        .filter(|c| c.workspace == workspace)
    {
        return (cat.default_effort.clone(), cat.default_temperature);
    }
    hub.workspaces
        .iter()
        .find(|ws| ws.workspace == workspace)
        .map(|ws| (ws.default_effort.clone(), ws.default_temperature))
        .unwrap_or((None, None))
}

pub fn agent_sampling_summary(agent: &HubAgentDto, hub: &HubState) -> String {
    let (ws_effort, ws_temp) = workspace_default_sampling(hub, &agent.workspace);
    let eff = match (
        agent
            .effort
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        ws_effort
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    ) {
        (Some(own), _) => Some(format!("effort: {own}")),
        (None, Some(ws)) => Some(format!("effort: {ws} (ws)")),
        (None, None) => None,
    };
    let temp = match (agent.temperature, ws_temp) {
        (Some(own), _) => Some(format!("temp: {}", format_optional_temperature(Some(own)))),
        (None, Some(ws)) => Some(format!(
            "temp: {} (ws)",
            format_optional_temperature(Some(ws))
        )),
        (None, None) => None,
    };
    match (eff, temp) {
        (Some(e), Some(t)) => format!("{e} · {t}"),
        (Some(e), None) => e,
        (None, Some(t)) => t,
        (None, None) => "sampling: default".to_owned(),
    }
}

fn parse_hub_approval_mode(raw: &str) -> Option<ApprovalModeDto> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "plan" => Some(ApprovalModeDto::Plan),
        "ask" => Some(ApprovalModeDto::Ask),
        "auto" => Some(ApprovalModeDto::Auto),
        _ => None,
    }
}

pub fn cycle_hub_approval_mode(state: &mut AppState) {
    if current_session_is_orchestrator(state) {
        state.hub.session.approval_mode = ApprovalModeDto::Auto;
        state.hub.notice = Some("Orchestrator approval mode is fixed to Auto.".to_owned());
        return;
    }
    let Some(sid) = state.hub.session.session_id.clone() else {
        return;
    };
    let mut next = match state.hub.session.approval_mode {
        ApprovalModeDto::Plan => ApprovalModeDto::Ask,
        ApprovalModeDto::Ask => ApprovalModeDto::Auto,
        ApprovalModeDto::Auto => ApprovalModeDto::Plan,
    };
    if let Some(ceiling) = hub_mode_ceiling(state)
        && hub_mode_rank(next) > hub_mode_rank(ceiling)
    {
        next = ceiling;
    }
    state.hub.session.approval_mode = next;
    if let Some(thread) = state
        .hub
        .session
        .threads
        .iter_mut()
        .find(|t| t.session_id == sid)
    {
        thread.approval_mode = Some(hub_approval_mode_label(next).to_owned());
    }
    if let Some(transport) = crate::transport::current() {
        transport.hub_set_session_mode(sid, next);
    }
}

fn hub_mode_rank(mode: ApprovalModeDto) -> u8 {
    match mode {
        ApprovalModeDto::Plan => 0,
        ApprovalModeDto::Ask => 1,
        ApprovalModeDto::Auto => 2,
    }
}

fn hub_mode_ceiling(state: &AppState) -> Option<ApprovalModeDto> {
    let agent_id = selected_orchestrator_id(&state.hub)?;
    state
        .hub
        .agents
        .iter()
        .find(|agent| agent.id == agent_id)
        .and_then(|agent| parse_hub_approval_mode(&agent.approval_mode))
}

pub fn hub_effort_label(effort: Option<EffortDto>) -> String {
    format!(
        "effort {}",
        effort_label(effort.unwrap_or(EffortDto::Medium))
    )
}

pub fn hub_temperature_label(effort: Option<EffortDto>, temperature: Option<f32>) -> String {
    let effort = effort.unwrap_or(EffortDto::Medium);
    let temperature = temperature.unwrap_or_else(|| effort_default_temperature(effort));
    format!("temp {temperature:.2}")
}

pub fn cycle_hub_effort(state: &mut AppState) {
    let current = state.hub.session.effort.unwrap_or(EffortDto::Medium);
    let next = current.next_in(&EffortDto::ALL);
    let previous_temperature = state.hub.session.temperature;
    state.hub.session.effort = Some(next);
    let temperature_was_derived = previous_temperature
        .is_none_or(|value| (value - effort_default_temperature(current)).abs() < 0.001);
    if temperature_was_derived {
        state.hub.session.temperature = None;
    }
    persist_hub_sampling(state, Some(next), temperature_was_derived);
}

pub fn cycle_hub_temperature(state: &mut AppState) {
    let effort = state.hub.session.effort.unwrap_or(EffortDto::Medium);
    let current = state
        .hub
        .session
        .temperature
        .unwrap_or_else(|| effort_default_temperature(effort));
    let steps = crate::state::temperature_steps();
    let next = steps
        .iter()
        .copied()
        .find(|step| *step > current + 0.001)
        .unwrap_or(steps[0]);
    state.hub.session.temperature = Some(next);
    persist_hub_sampling(state, None, false);
}

fn persist_hub_sampling(
    state: &mut AppState,
    effort: Option<EffortDto>,
    cleared_temperature: bool,
) {
    let temperature = state.hub.session.temperature;
    let Some(sid) = state.hub.session.session_id.clone() else {
        persist_draft_hub_sampling(state, effort, temperature, cleared_temperature);
        return;
    };
    if let Some(thread) = state
        .hub
        .session
        .threads
        .iter_mut()
        .find(|thread| thread.session_id == sid)
    {
        if let Some(level) = effort {
            thread.effort = Some(level.keyword().to_owned());
        }
        if temperature.is_some() || cleared_temperature {
            thread.temperature = temperature;
        }
    }
    if let Some(transport) = crate::transport::current() {
        transport.hub_set_session_sampling(sid, effort, temperature.filter(|_| effort.is_none()));
    }
}

fn persist_draft_hub_sampling(
    state: &mut AppState,
    effort: Option<EffortDto>,
    temperature: Option<f32>,
    cleared_temperature: bool,
) {
    let Some(agent_id) = selected_orchestrator_id(&state.hub) else {
        return;
    };
    let patch = UpdateAgentRequest {
        effort: effort.map(|level| Some(level.keyword().to_owned())),
        temperature: if cleared_temperature {
            Some(None)
        } else {
            temperature.filter(|_| effort.is_none()).map(Some)
        },
        ..Default::default()
    };
    if let Some(transport) = crate::transport::current() {
        transport.hub_update_agent(agent_id, patch);
    }
}

pub fn hub_approval_mode_label(mode: ApprovalModeDto) -> &'static str {
    match mode {
        ApprovalModeDto::Plan => "plan",
        ApprovalModeDto::Ask => "ask",
        ApprovalModeDto::Auto => "auto",
    }
}

pub fn apply_hub_status(state: &mut AppState, status: HubStatusDto) {
    state.hub.status = Some(status);
}

pub fn apply_hub_workspaces(state: &mut AppState, workspaces: Vec<WorkspaceOverviewDto>) {
    let valid_selection = state
        .hub
        .selected_workspace
        .as_ref()
        .is_some_and(|selected| workspaces.iter().any(|w| &w.workspace == selected));
    if !valid_selection {
        state.hub.selected_workspace = workspaces.first().map(|w| w.workspace.clone());
    }
    if state.hub.link_form.from_workspace.is_empty()
        && let Some(selected) = &state.hub.selected_workspace
    {
        state.hub.link_form.from_workspace = selected.clone();
    }
    state.hub.workspaces = workspaces;
    state.hub.bootstrapped = true;
    sync_hub_session_controls(state);
    state.hub.session.version = state.hub.session.version.wrapping_add(1);
    maybe_open_hub_trust_review(state);
    maybe_open_hub_session_recovery(state);
}

pub fn apply_hub_agents(state: &mut AppState, agents: Vec<HubAgentDto>) {
    state.hub.agents = agents;
    sync_hub_session_controls(state);
    state.hub.session.version = state.hub.session.version.wrapping_add(1);
    maybe_open_hub_session_recovery(state);
}

pub fn apply_hub_worker_templates(state: &mut AppState, templates: Vec<WorkerTemplateDto>) {
    state.hub.worker_templates = templates;
}

pub fn apply_hub_tasks(state: &mut AppState, tasks: Vec<HubTaskDto>) {
    state.hub.tasks = tasks;
}

pub fn apply_hub_runs(state: &mut AppState, mut runs: Vec<HubRunDto>) {
    runs.sort_by_key(|a| std::cmp::Reverse(a.started_at_ms));
    state.hub.runs = runs;
    maybe_open_hub_session_recovery(state);
}

pub fn apply_hub_triggers(state: &mut AppState, triggers: Vec<HubTriggerDto>) {
    state.hub.triggers = triggers;
}

pub fn apply_hub_trigger_created(state: &mut AppState, created: TriggerCreatedResponse) {
    upsert_trigger(&mut state.hub.triggers, created.trigger.clone());
    if let (Some(token), Some(url)) = (created.webhook_token, created.webhook_url) {
        state.hub.latest_webhook_secret = Some(HubWebhookSecretBanner {
            trigger_id: created.trigger.id,
            token,
            url,
        });
    }
    state.hub.trigger_form.open = false;
    state.hub.trigger_form.prompt.replace_text(String::new());
}

pub fn apply_hub_webhook_token(state: &mut AppState, response: WebhookTokenResponse) {
    state.hub.latest_webhook_secret = Some(HubWebhookSecretBanner {
        trigger_id: response.trigger_id,
        token: response.webhook_token,
        url: response.webhook_url,
    });
}

pub fn apply_hub_inbox(state: &mut AppState, inbox: Vec<InboxItemDto>) {
    state.hub.inbox = inbox;
}

pub fn apply_hub_permission_requests(state: &mut AppState, mut list: Vec<HubPermissionRequestDto>) {
    list.sort_by_key(|item| std::cmp::Reverse(item.created_at_ms));
    state.hub.permission_requests = list;
}

pub fn apply_hub_env_requests(state: &mut AppState, mut list: Vec<HubEnvRequestDto>) {
    list.sort_by_key(|item| std::cmp::Reverse(item.created_at_ms));
    state.hub.env_requests = list;
}

pub fn apply_hub_links(state: &mut AppState, links: Vec<HubWorkspaceLinkDto>) {
    state.hub.workspace_links = links;
}

pub fn apply_hub_notifications(state: &mut AppState, mut list: Vec<HubNotificationDto>) {
    sort_notifications_newest_first(&mut list);
    state.hub.notifications = list;
}

pub fn apply_hub_notification_acked(state: &mut AppState, notif_id: &str) {
    if let Some(item) = state
        .hub
        .notifications
        .iter_mut()
        .find(|n| n.id == notif_id)
    {
        item.acknowledged = true;
    }
}

pub fn apply_hub_notifications_acked(state: &mut AppState, workspace: Option<&str>) {
    for item in &mut state.hub.notifications {
        if workspace.is_none_or(|ws| item.workspace == ws) {
            item.acknowledged = true;
        }
    }
}

pub fn apply_hub_notification_dismissed(state: &mut AppState, notif_id: &str) {
    state.hub.notifications.retain(|n| n.id != notif_id);
}

pub fn apply_hub_notifications_cleared(
    state: &mut AppState,
    workspace: Option<&str>,
    only_acknowledged: bool,
) {
    state.hub.notifications.retain(|n| {
        let in_scope = workspace.is_none_or(|ws| n.workspace == ws);
        if !in_scope {
            return true;
        }
        if only_acknowledged {
            !n.acknowledged
        } else {
            false
        }
    });
}

pub fn apply_hub_providers(state: &mut AppState, providers: ProvidersResponse) {
    let valid_selected = state
        .hub
        .provider_form
        .selected_provider_id
        .as_ref()
        .is_some_and(|id| providers.providers.iter().any(|p| &p.id == id));
    if !valid_selected {
        let preferred = providers
            .default_provider
            .as_ref()
            .filter(|id| providers.providers.iter().any(|p| &p.id == *id))
            .cloned()
            .or_else(|| providers.providers.first().map(|p| p.id.clone()));
        if let Some(id) = preferred {
            select_hub_provider_inner(&mut state.hub.provider_form, &providers, &id);
        }
    } else if let Some(id) = state.hub.provider_form.selected_provider_id.clone()
        && let Some(item) = providers.providers.iter().find(|p| p.id == id)
        && state.hub.provider_form.base_url.text.is_empty()
        && let Some(url) = &item.base_url
    {
        state.hub.provider_form.base_url.replace_text(url.clone());
    }
    state.hub.providers = Some(providers);
}

pub fn select_hub_provider(state: &mut AppState, provider_id: &str) {
    if let Some(providers) = &state.hub.providers {
        select_hub_provider_inner(&mut state.hub.provider_form, providers, provider_id);
    } else {
        state.hub.provider_form.selected_provider_id = Some(provider_id.to_owned());
    }
}

pub fn open_hub_provider_credential(state: &mut AppState, provider: &ProviderItemDto) {
    state.modal = Some(ActiveModal::HubCredential(HubCredentialForm {
        provider: provider.clone(),
        api_key: TextBuffer::new(""),
        base_url: TextBuffer::new(provider.base_url.clone().unwrap_or_default()),
    }));
}

fn select_hub_provider_inner(
    form: &mut HubProviderForm,
    providers: &ProvidersResponse,
    provider_id: &str,
) {
    form.selected_provider_id = Some(provider_id.to_owned());
    form.api_key.replace_text(String::new());
    let base_url = providers
        .providers
        .iter()
        .find(|p| p.id == provider_id)
        .and_then(|p| p.base_url.clone())
        .unwrap_or_default();
    form.base_url.replace_text(base_url);
}

pub fn apply_hub_session_events(state: &mut AppState, response: HubSessionEventsResponse) {
    if state.hub.session.session_id.as_deref() == Some(response.session_id.as_str())
        || state.hub.session.session_id.is_none()
    {
        state.hub.session.session_id = Some(response.session_id.clone());
        if let Some(provider) = response.provider.clone() {
            state.hub.session.provider = provider.clone();
            if let Some(thread) = state
                .hub
                .session
                .threads
                .iter_mut()
                .find(|t| t.session_id == response.session_id)
            {
                thread.provider = Some(provider);
            }
        }
        if let Some(model) = response.model.clone() {
            state.hub.session.model = model.clone();
            if let Some(thread) = state
                .hub
                .session
                .threads
                .iter_mut()
                .find(|t| t.session_id == response.session_id)
            {
                thread.model = Some(model);
            }
        }
        state.hub.session.events = Some(response);
        state.hub.session.version = state.hub.session.version.wrapping_add(1);
    }
}

pub fn apply_hub_agent_threads(
    state: &mut AppState,
    threads: Vec<HubThreadSummaryDto>,
) -> Option<String> {
    state.hub.session.threads = threads;
    if state.hub.session.session_id.is_none()
        && !state.hub.session.pending_new_thread
        && let Some(first) = state.hub.session.threads.first()
    {
        state.hub.session.session_id = Some(first.session_id.clone());
        sync_hub_session_controls(state);
        return Some(state.hub.session.session_id.clone().unwrap_or_default());
    }
    sync_hub_session_controls(state);
    state.hub.session.session_id.clone()
}

pub fn apply_hub_sse_event(state: &mut AppState, event: HubSseEvent) -> HubSseAction {
    state.hub.connected = true;
    match event {
        HubSseEvent::WorkspaceUpdated { workspace } => HubSseAction::RefreshWorkspace(workspace),
        HubSseEvent::WorkspaceRemoved { .. } => HubSseAction::RefreshWorkspaces,
        HubSseEvent::AgentUpdated { agent } => {
            let is_orch = agent.role == HubAgentRole::Orchestrator;
            let is_selected_ws =
                state.hub.selected_workspace.as_deref() == Some(agent.workspace.as_str());
            if is_orch {
                if let Some(ws) = state
                    .hub
                    .workspaces
                    .iter_mut()
                    .find(|w| w.workspace == agent.workspace)
                {
                    ws.orchestrator = Some(agent.clone());
                }
                if is_selected_ws {
                    for thread in &mut state.hub.session.threads {
                        if thread.agent_id == agent.id {
                            thread.provider = agent.provider.clone();
                            thread.model = agent.model.clone();
                        }
                    }
                    if state.hub.session.session_id.is_none() {
                        state.hub.session.provider = agent.provider.clone().unwrap_or_default();
                        state.hub.session.model = agent.model.clone().unwrap_or_default();
                    }
                }
            }
            upsert_agent(&mut state.hub.agents, agent);
            sync_hub_session_controls(state);
            state.hub.session.version = state.hub.session.version.wrapping_add(1);
            HubSseAction::None
        }
        HubSseEvent::AgentDeleted { agent_id } => {
            state.hub.agents.retain(|a| a.id != agent_id);
            HubSseAction::None
        }
        HubSseEvent::RunUpdated { run } => {
            if run.state == HubRunState::Done {
                state.hub.prompted_recovery_runs.insert(run.id.clone());
            }
            if let Some(ws) = state
                .hub
                .agents
                .iter()
                .find(|a| a.id == run.agent_id && a.role == HubAgentRole::Orchestrator)
                .map(|a| a.workspace.clone())
            {
                state.hub.prompted_resume_workspaces.insert(ws);
            }
            upsert_run(&mut state.hub.runs, run);
            HubSseAction::None
        }
        HubSseEvent::TaskUpdated { task } => {
            upsert_task(&mut state.hub.tasks, task);
            HubSseAction::None
        }
        HubSseEvent::TriggerUpdated { trigger } => {
            upsert_trigger(&mut state.hub.triggers, trigger);
            HubSseAction::None
        }
        HubSseEvent::TriggerDeleted { trigger_id } => {
            state.hub.triggers.retain(|t| t.id != trigger_id);
            HubSseAction::None
        }
        HubSseEvent::WorkspaceLinksUpdated => HubSseAction::RefreshLinks,
        HubSseEvent::NotificationAdded { notification } => {
            upsert_notification(&mut state.hub.notifications, notification);
            HubSseAction::None
        }
        HubSseEvent::NotificationAcked { id } => {
            apply_hub_notification_acked(state, &id);
            HubSseAction::None
        }
        HubSseEvent::NotificationsAcked { workspace } => {
            apply_hub_notifications_acked(state, workspace.as_deref());
            HubSseAction::None
        }
        HubSseEvent::NotificationDismissed { id } => {
            apply_hub_notification_dismissed(state, &id);
            HubSseAction::None
        }
        HubSseEvent::NotificationsCleared {
            workspace,
            only_acknowledged,
        } => {
            apply_hub_notifications_cleared(state, workspace.as_deref(), only_acknowledged);
            HubSseAction::None
        }
        HubSseEvent::InboxUpdated => HubSseAction::RefreshInbox,
        HubSseEvent::SessionUpdated { session_id } => {
            if state.hub.session.session_id.as_deref() == Some(session_id.as_str()) {
                HubSseAction::RefreshSession(session_id)
            } else {
                HubSseAction::None
            }
        }
    }
}

pub fn open_new_workspace_form(state: &mut AppState) {
    let mut form = HubWorkspaceForm::default();
    if let Some(providers) = &state.hub.providers {
        let default_pid = providers
            .default_provider
            .as_ref()
            .filter(|id| providers.providers.iter().any(|p| &p.id == *id))
            .or_else(|| {
                providers
                    .providers
                    .iter()
                    .find(|p| p.configured)
                    .map(|p| &p.id)
            })
            .cloned();
        if let Some(pid) = default_pid {
            let model = providers
                .providers
                .iter()
                .find(|p| p.id == pid)
                .and_then(|p| p.default_model.clone())
                .unwrap_or_default();
            form.provider = Some(pid);
            form.model = Some(model);
        }
    }
    form.open = true;
    state.hub.workspace_form = form;
    state.modal = Some(ActiveModal::HubWorkspaceCreate);
}

pub(crate) fn provider_has_model(
    providers: &Option<ProvidersResponse>,
    provider_id: Option<&str>,
    model_id: &str,
) -> bool {
    let Some(providers) = providers.as_ref() else {
        return true;
    };
    let Some(pid) = provider_id else {
        return false;
    };
    providers
        .models
        .iter()
        .any(|m| m.provider == pid && m.id == model_id)
}

fn default_provider_and_model(providers: &Option<ProvidersResponse>) -> Option<(String, String)> {
    let providers = providers.as_ref()?;
    let default_pid = providers
        .default_provider
        .as_ref()
        .filter(|id| providers.providers.iter().any(|p| &p.id == *id))
        .or_else(|| {
            providers
                .providers
                .iter()
                .find(|p| p.configured)
                .map(|p| &p.id)
        })
        .cloned()?;
    let model = providers
        .providers
        .iter()
        .find(|p| p.id == default_pid)
        .and_then(|p| p.default_model.clone())
        .unwrap_or_default();
    Some((default_pid, model))
}

pub fn open_new_agent_form(state: &mut AppState) {
    open_new_worker_form(state);
}

pub fn open_new_orchestrator_form(state: &mut AppState) {
    let mut form = HubAgentForm {
        open: true,
        role: HubAgentRole::Orchestrator,
        approval_mode: "auto".to_owned(),
        ..HubAgentForm::default()
    };
    if let Some((pid, model)) = default_provider_and_model(&state.hub.providers) {
        form.provider = Some(pid);
        form.model.replace_text(model);
    }
    state.hub.agent_form = form;
    state.modal = Some(ActiveModal::HubAgentForm);
}

pub fn open_new_worker_form(state: &mut AppState) {
    let mut form = HubAgentForm {
        open: true,
        role: HubAgentRole::Worker,
        approval_mode: "ask".to_owned(),
        ..HubAgentForm::default()
    };
    if let Some((pid, model)) = default_provider_and_model(&state.hub.providers) {
        form.provider = Some(pid);
        form.model.replace_text(model);
    }
    state.hub.agent_form = form;
    state.modal = Some(ActiveModal::HubAgentForm);
}

pub fn open_edit_agent_form(state: &mut AppState, agent: &HubAgentDto) {
    let caps = agent.capabilities.clone().unwrap_or_default();
    let model_str = agent.model.clone().unwrap_or_default();
    let custom_model_mode = !model_str.trim().is_empty()
        && !provider_has_model(&state.hub.providers, agent.provider.as_deref(), &model_str);
    let approval_mode = if agent.role == HubAgentRole::Orchestrator {
        "auto".to_owned()
    } else {
        agent.approval_mode.clone()
    };
    let delegate_only = agent.role == HubAgentRole::Orchestrator
        && is_orchestrator_delegate_only(agent.allowed_tools.as_deref());
    let mut form = HubAgentForm {
        open: true,
        editing_agent_id: Some(agent.id.clone()),
        role: agent.role,
        provider: agent.provider.clone(),
        custom_model_mode,
        effort: agent.effort.clone(),
        approval_mode,
        delegate_only,
        tool_profile: agent.tool_profile,
        workspace_isolation: agent.workspace_isolation,
        notify_manager: agent.notify_manager,
        cost_window: agent.cost_window,
        mcp_servers: caps.mcp_servers,
        working_dirs: caps.working_dirs,
        subagents: caps.subagents,
        tools: caps.tools,
        env_vars: caps.env_vars,
        network_mode: caps.network.as_ref().map(|n| n.mode),
        ..HubAgentForm::default()
    };
    form.network_allowlist.replace_text(
        caps.network
            .as_ref()
            .map(|n| n.allowlist.join("\n"))
            .unwrap_or_default(),
    );
    form.name.replace_text(agent.name.clone());
    form.model.replace_text(model_str);
    form.temperature
        .replace_text(format_optional_temperature(agent.temperature));
    form.instructions
        .replace_text(agent.instructions.clone().unwrap_or_default());
    form.agent_definition
        .replace_text(agent.agent_definition.clone().unwrap_or_default());
    form.max_cost_usd.replace_text(
        agent
            .max_cost_usd
            .map(|c| format!("{c:.2}"))
            .unwrap_or_default(),
    );
    form.run_deadline_secs
        .replace_text(agent.run_deadline_secs.to_string());
    state.hub.agent_form = form;
    state.modal = Some(ActiveModal::HubAgentForm);
}

pub fn close_hub_agent_form(state: &mut AppState) {
    state.hub.agent_form.open = false;
    state.hub.agent_form.picker = None;
    state.hub.agent_form.error = None;
    if matches!(state.modal, Some(ActiveModal::HubAgentForm)) {
        state.modal = None;
    }
}

pub fn open_capability_picker(state: &mut AppState, kind: HubCapabilityPickerKind) {
    state.hub.agent_form.picker = Some(HubCapabilityPicker::new(kind));
}

pub fn close_capability_picker(state: &mut AppState) {
    state.hub.agent_form.picker = None;
}

pub fn open_dir_browser(state: &mut AppState, target: HubDirPickerTarget, initial_path: String) {
    state.hub.dir_browser = Some(HubDirBrowserState {
        target,
        current_path: initial_path,
        parent_path: None,
        home_path: None,
        entries: Vec::new(),
        filter: TextBuffer::new(""),
        show_hidden: false,
        loading: true,
        error: None,
    });
}

pub fn close_dir_browser(state: &mut AppState) {
    state.hub.dir_browser = None;
}

pub fn apply_dir_listing(state: &mut AppState, listing: BrowseDirectoriesResponse) {
    if let Some(browser) = state.hub.dir_browser.as_mut() {
        browser.current_path = listing.current_path;
        browser.parent_path = listing.parent_path;
        browser.home_path = listing.home_path;
        browser.entries = listing.entries;
        browser.filter.replace_text("");
        browser.loading = false;
        browser.error = None;
    }
}

pub fn apply_dir_browser_error(state: &mut AppState, err: String) {
    if let Some(browser) = state.hub.dir_browser.as_mut() {
        browser.loading = false;
        browser.error = Some(err);
    }
}

pub fn select_dir_browser_path(state: &mut AppState, selected_path: String) {
    let trimmed = selected_path.trim().to_owned();
    let Some(browser) = state.hub.dir_browser.take() else {
        return;
    };
    if trimmed.is_empty() {
        return;
    }
    match browser.target {
        HubDirPickerTarget::WorkspaceRoot => {
            state.hub.workspace_form.path.replace_text(trimmed.clone());
            if state.hub.workspace_form.name.text.trim().is_empty()
                && let Some(base) = trimmed
                    .trim_end_matches(['/', '\\'])
                    .rsplit(['/', '\\'])
                    .find(|s| !s.is_empty())
            {
                state.hub.workspace_form.name.replace_text(base);
            }
        }
        HubDirPickerTarget::WizardExternalDir(index) => {
            if let Some(dir) = state.hub.workspace_form.dirs.get_mut(index) {
                dir.path.replace_text(trimmed);
            }
        }
        HubDirPickerTarget::SettingsExternalDir => {
            state.hub.settings.dir_path_input.replace_text(trimmed);
        }
        HubDirPickerTarget::CrossWorkspaceLinkFrom => {
            state.hub.link_form.from_workspace = trimmed;
        }
        HubDirPickerTarget::CrossWorkspaceLinkTo => {
            state.hub.link_form.to_workspace.replace_text(trimmed);
        }
    }
}

pub fn apply_workspace_catalog(state: &mut AppState, catalog: WorkspaceCatalogDto) {
    if let Some(auth_panel) = state.hub.settings.mcp_auth.as_ref() {
        let should_clear = catalog
            .mcp_servers
            .iter()
            .find(|item| item.name == auth_panel.server_name)
            .is_none_or(|item| item.auth_status == WorkspaceMcpAuthStatus::Authenticated);
        if should_clear {
            state.hub.settings.mcp_auth = None;
        }
    }
    let is_selected = state.hub.selected_workspace.as_deref() == Some(catalog.workspace.as_str());
    if let Some(ws) = state
        .hub
        .workspaces
        .iter_mut()
        .find(|w| w.workspace == catalog.workspace)
    {
        ws.default_provider = catalog.default_provider.clone();
        ws.default_model = catalog.default_model.clone();
        ws.default_effort = catalog.default_effort.clone();
        ws.default_temperature = catalog.default_temperature;
        ws.discovery.telegram_trust = catalog.telegram.trust_state;
    }
    if state
        .hub
        .selected_workspace
        .as_deref()
        .is_some_and(|sel| sel != catalog.workspace.as_str())
    {
        return;
    }
    let default_provider = catalog.default_provider.clone();
    let default_model = catalog.default_model.clone().unwrap_or_default();
    let default_effort = catalog.default_effort.clone();
    let default_temperature =
        TextBuffer::new(format_optional_temperature(catalog.default_temperature));
    let custom_model_mode = !default_model.trim().is_empty()
        && !provider_has_model(
            &state.hub.providers,
            default_provider.as_deref(),
            &default_model,
        );
    state.hub.settings.models_form = HubWorkspaceModelsFormState {
        workspace: catalog.workspace.clone(),
        default_provider,
        default_model,
        custom_model_mode,
        default_effort,
        default_temperature,
        busy: false,
        error: None,
    };
    state.hub.settings.budget_form = HubWorkspaceBudgetFormState {
        workspace: catalog.workspace.clone(),
        max_cost_usd: TextBuffer::new(
            catalog
                .max_cost_usd
                .map(|v| format!("{v:.2}"))
                .unwrap_or_default(),
        ),
        cost_window: catalog.cost_window,
        busy: false,
        error: None,
    };
    let net = catalog.network_policy.clone().unwrap_or_default();
    state.hub.settings.network_form = HubWorkspaceNetworkFormState {
        workspace: catalog.workspace.clone(),
        mode: net.mode,
        allowlist: TextBuffer::new(net.allowlist.join("\n")),
        busy: false,
        error: None,
    };
    let tg = &catalog.telegram;
    state.hub.settings.telegram_form = HubWorkspaceTelegramFormState {
        workspace: catalog.workspace.clone(),
        enabled: tg.enabled,
        chat_id: TextBuffer::new(if tg.chat_id == 0 && !tg.configured {
            String::new()
        } else {
            tg.chat_id.to_string()
        }),
        allowed_user_ids: TextBuffer::new(
            tg.allowed_user_ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        bot_token: TextBuffer::new(""),
        token_env: TextBuffer::new(tg.token_env.clone().unwrap_or_default()),
        api_base_url: TextBuffer::new(tg.api_base_url.clone().unwrap_or_default()),
        notify_approvals: tg.notify_approvals,
        notify_permissions: tg.notify_permissions,
        notify_questions: tg.notify_questions,
        notify_failures: tg.notify_failures,
        notify_completions: tg.notify_completions,
        allow_chat: tg.allow_chat,
        poll_timeout_secs: TextBuffer::new(if tg.poll_timeout_secs == 0 {
            "25".to_owned()
        } else {
            tg.poll_timeout_secs.to_string()
        }),
        busy: false,
        testing: false,
        test_result: None,
        error: None,
    };
    state.hub.workspace_catalog = Some(catalog);
    state.hub.workspace_catalog_loading = false;
    if is_selected {
        sync_hub_session_controls(state);
        state.hub.session.version = state.hub.session.version.wrapping_add(1);
    }
}

pub fn start_mcp_auth_panel(state: &mut AppState, item: &WorkspaceMcpItemDto) {
    let keys = if !item.auth_env_keys.is_empty() {
        &item.auth_env_keys
    } else {
        &item.env_keys
    };
    let env_values = keys
        .iter()
        .map(|k| (k.clone(), TextBuffer::new("")))
        .collect();
    state.hub.settings.mcp_auth = Some(HubMcpAuthPanelState {
        server_name: item.name.clone(),
        auth_kind: item.auth_kind,
        pending_oauth: None,
        oauth_callback_input: TextBuffer::new(""),
        bearer_token: TextBuffer::new(""),
        env_values,
        busy: false,
        error: None,
    });
}

pub fn apply_mcp_oauth_started(state: &mut AppState, started: StartWorkspaceMcpAuthResponse) {
    if let Some(panel) = state.hub.settings.mcp_auth.as_mut()
        && panel.server_name == started.name
    {
        panel.pending_oauth = Some(started);
        panel.busy = false;
        panel.error = None;
    } else {
        state.hub.settings.mcp_auth = Some(HubMcpAuthPanelState {
            server_name: started.name.clone(),
            auth_kind: WorkspaceMcpAuthKind::Oauth,
            pending_oauth: Some(started),
            oauth_callback_input: TextBuffer::new(""),
            bearer_token: TextBuffer::new(""),
            env_values: Vec::new(),
            busy: false,
            error: None,
        });
    }
}

pub fn filter_catalog_mcps<'a>(
    catalog: &'a WorkspaceCatalogDto,
    query: &str,
) -> Vec<&'a WorkspaceMcpItemDto> {
    let q = query.trim().to_ascii_lowercase();
    catalog
        .mcp_servers
        .iter()
        .filter(|m| {
            q.is_empty()
                || m.name.to_ascii_lowercase().contains(&q)
                || m.source.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn filter_catalog_subagents<'a>(
    catalog: &'a WorkspaceCatalogDto,
    query: &str,
) -> Vec<&'a WorkspaceSubagentItemDto> {
    let q = query.trim().to_ascii_lowercase();
    catalog
        .subagents
        .iter()
        .filter(|s| {
            q.is_empty()
                || s.id.to_ascii_lowercase().contains(&q)
                || s.description
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains(&q)
        })
        .collect()
}

pub fn filter_catalog_tools<'a>(
    catalog: &'a WorkspaceCatalogDto,
    query: &str,
) -> Vec<&'a WorkspaceToolItemDto> {
    let q = query.trim().to_ascii_lowercase();
    catalog
        .tools
        .iter()
        .filter(|t| {
            q.is_empty()
                || t.id.to_ascii_lowercase().contains(&q)
                || t.name.to_ascii_lowercase().contains(&q)
                || t.description.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn filter_catalog_env_vars<'a>(
    catalog: &'a WorkspaceCatalogDto,
    query: &str,
) -> Vec<&'a WorkspaceEnvEntryDto> {
    let q = query.trim().to_ascii_lowercase();
    catalog
        .env_vars
        .iter()
        .filter(|e| {
            q.is_empty()
                || e.key.to_ascii_lowercase().contains(&q)
                || e.description.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn filter_catalog_external_dirs<'a>(
    catalog: &'a WorkspaceCatalogDto,
    query: &str,
) -> Vec<&'a HubWorkspaceDirDto> {
    let q = query.trim().to_ascii_lowercase();
    catalog
        .external_dirs
        .iter()
        .filter(|d| q.is_empty() || d.path.to_ascii_lowercase().contains(&q))
        .collect()
}

pub fn parse_command_args(raw: &str) -> Vec<String> {
    raw.split(|c: char| c.is_whitespace() || c == ',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn mcp_auth_status_label(status: WorkspaceMcpAuthStatus) -> &'static str {
    match status {
        WorkspaceMcpAuthStatus::Ready => "Ready",
        WorkspaceMcpAuthStatus::Authenticated => "Authenticated",
        WorkspaceMcpAuthStatus::NeedsAuth => "Needs sign-in",
        WorkspaceMcpAuthStatus::Failed => "Check failed",
        WorkspaceMcpAuthStatus::Disabled => "Disabled",
    }
}

pub fn apply_worker_template_to_form(state: &mut AppState, template: &WorkerTemplateDto) {
    let workspace_prefix = state
        .hub
        .selected_workspace
        .as_deref()
        .and_then(|path| {
            path.trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("workspace");
    if state.hub.agent_form.editing_agent_id.is_none() {
        state.hub.agent_form.role = HubAgentRole::Worker;
        state
            .hub
            .agent_form
            .name
            .replace_text(format!("{workspace_prefix}-{}", template.id));
    }
    state.hub.agent_form.selected_template = Some(template.id.clone());
    state.hub.agent_form.tool_profile = template.tool_profile;
    state.hub.agent_form.approval_mode = template.approval_mode.clone();
    state.hub.agent_form.workspace_isolation = template.workspace_isolation;
    state.hub.agent_form.notify_manager = template.notify_manager;
    state
        .hub
        .agent_form
        .instructions
        .replace_text(template.instructions.clone());
    if let Some(ws) = state.hub.selected_workspace.clone() {
        let caps = default_form_capabilities_for_template(&template.id, &ws);
        state.hub.agent_form.mcp_servers = caps.mcp_servers;
        state.hub.agent_form.working_dirs = caps.working_dirs;
        state.hub.agent_form.subagents = caps.subagents;
        state.hub.agent_form.tools = caps.tools;
        state.hub.agent_form.env_vars = caps.env_vars;
    }
    state.hub.agent_form.error = None;
}

fn default_form_capabilities_for_template(
    template_id: &str,
    workspace: &str,
) -> HubAgentCapabilities {
    let read_tools = || {
        vec![
            HubToolGrant {
                tool: "code-read_file".into(),
                permission: HubPermissionLevel::Allow,
            },
            HubToolGrant {
                tool: "code-list_dir".into(),
                permission: HubPermissionLevel::Allow,
            },
            HubToolGrant {
                tool: "code-grep".into(),
                permission: HubPermissionLevel::Allow,
            },
            HubToolGrant {
                tool: "code-glob".into(),
                permission: HubPermissionLevel::Allow,
            },
            HubToolGrant {
                tool: "retrieval-repo_map".into(),
                permission: HubPermissionLevel::Allow,
            },
            HubToolGrant {
                tool: "lsp-*".into(),
                permission: HubPermissionLevel::Allow,
            },
        ]
    };
    match template_id {
        "explorer" | "planner" | "reviewer" => HubAgentCapabilities {
            mcp_servers: Vec::new(),
            working_dirs: vec![HubDirGrant {
                path: workspace.to_owned(),
                permission: HubDirAccess::Read,
            }],
            subagents: vec![HubSubagentGrant {
                agent_type: "explore".into(),
                permission: HubPermissionLevel::Allow,
            }],
            tools: read_tools(),
            env_vars: Vec::new(),
            network: None,
        },
        "integrator" => {
            let mut tools = read_tools();
            tools.extend([
                HubToolGrant {
                    tool: "code-write_file".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "code-edit_file".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "code-shell".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "web-*".into(),
                    permission: HubPermissionLevel::Ask,
                },
            ]);
            HubAgentCapabilities {
                mcp_servers: vec![HubMcpGrant {
                    server: "*".into(),
                    permission: HubPermissionLevel::Ask,
                }],
                working_dirs: vec![HubDirGrant {
                    path: workspace.to_owned(),
                    permission: HubDirAccess::ReadWrite,
                }],
                subagents: vec![
                    HubSubagentGrant {
                        agent_type: "explore".into(),
                        permission: HubPermissionLevel::Allow,
                    },
                    HubSubagentGrant {
                        agent_type: "general".into(),
                        permission: HubPermissionLevel::Ask,
                    },
                ],
                tools,
                env_vars: Vec::new(),
                network: None,
            }
        }
        "implementer" => {
            let mut tools = read_tools();
            tools.extend([
                HubToolGrant {
                    tool: "code-write_file".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "code-edit_file".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "code-shell".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "acp-*".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "web-*".into(),
                    permission: HubPermissionLevel::Ask,
                },
            ]);
            HubAgentCapabilities {
                mcp_servers: Vec::new(),
                working_dirs: vec![HubDirGrant {
                    path: workspace.to_owned(),
                    permission: HubDirAccess::ReadWrite,
                }],
                subagents: vec![
                    HubSubagentGrant {
                        agent_type: "explore".into(),
                        permission: HubPermissionLevel::Allow,
                    },
                    HubSubagentGrant {
                        agent_type: "general".into(),
                        permission: HubPermissionLevel::Ask,
                    },
                ],
                tools,
                env_vars: Vec::new(),
                network: None,
            }
        }
        _ => {
            let mut tools = read_tools();
            tools.extend([
                HubToolGrant {
                    tool: "code-write_file".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "code-edit_file".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "code-shell".into(),
                    permission: HubPermissionLevel::Ask,
                },
                HubToolGrant {
                    tool: "web-*".into(),
                    permission: HubPermissionLevel::Ask,
                },
            ]);
            HubAgentCapabilities {
                mcp_servers: Vec::new(),
                working_dirs: vec![HubDirGrant {
                    path: workspace.to_owned(),
                    permission: HubDirAccess::ReadWrite,
                }],
                subagents: vec![
                    HubSubagentGrant {
                        agent_type: "explore".into(),
                        permission: HubPermissionLevel::Allow,
                    },
                    HubSubagentGrant {
                        agent_type: "general".into(),
                        permission: HubPermissionLevel::Ask,
                    },
                ],
                tools,
                env_vars: Vec::new(),
                network: None,
            }
        }
    }
}

pub fn missing_starter_templates<'a>(
    workspace: &str,
    agents: &[HubAgentDto],
    templates: &'a [WorkerTemplateDto],
) -> Vec<&'a WorkerTemplateDto> {
    let prefix = workspace
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("workspace");
    templates
        .iter()
        .filter(|tpl| {
            let expected = format!("{prefix}-{}", tpl.id);
            !agents.iter().any(|agent| {
                agent.workspace == workspace
                    && agent.role == HubAgentRole::Worker
                    && (agent.name.eq_ignore_ascii_case(&expected)
                        || agent.name.eq_ignore_ascii_case(&tpl.id))
            })
        })
        .collect()
}

pub fn open_new_task_form(state: &mut AppState) {
    state.hub.task_form = HubTaskForm {
        open: true,
        ..Default::default()
    };
}

pub fn open_edit_task_form(state: &mut AppState, task: &HubTaskDto) {
    let mut form = HubTaskForm {
        open: true,
        task_id: Some(task.id.clone()),
        status: task.status,
        assigned_agent_id: task.assigned_agent_id.clone(),
        ..HubTaskForm::default()
    };
    form.title.replace_text(task.title.clone());
    form.goal.replace_text(task.goal.clone());
    state.hub.task_form = form;
}

pub fn open_new_trigger_form(state: &mut AppState, default_agent_id: String) {
    state.hub.trigger_form = HubTriggerForm {
        open: true,
        agent_id: default_agent_id,
        ..Default::default()
    };
}

pub fn selected_orchestrator_id(state: &HubState) -> Option<String> {
    let ws = state.selected_workspace.as_deref()?;
    let orchestrator = |agent: &&meerai_web_protocol::hub::HubAgentDto| {
        agent.workspace == ws && agent.role == HubAgentRole::Orchestrator
    };
    let from_agents = |active_only: bool| {
        state
            .agents
            .iter()
            .filter(orchestrator)
            .find(|agent| !active_only || agent.state == HubAgentState::Active)
            .map(|agent| agent.id.clone())
    };
    let from_workspaces = |fallback: bool| {
        state
            .workspaces
            .iter()
            .find(|w| w.workspace == ws)
            .and_then(|w| w.orchestrator.as_ref())
            .filter(|o| fallback || o.state == HubAgentState::Active)
            .map(|o| o.id.clone())
    };
    from_agents(true)
        .or_else(|| from_workspaces(false))
        .or_else(|| from_agents(false))
        .or_else(|| from_workspaces(true))
}

fn perm_rank(level: HubPermissionLevel) -> u8 {
    match level {
        HubPermissionLevel::Deny => 0,
        HubPermissionLevel::Ask => 1,
        HubPermissionLevel::Allow => 2,
    }
}

fn match_orch_mcp_ceiling(grants: &[HubMcpGrant], server: &str) -> HubPermissionLevel {
    if let Some(exact) = grants
        .iter()
        .rev()
        .find(|g| g.server.eq_ignore_ascii_case(server))
    {
        return exact.permission;
    }
    grants
        .iter()
        .rev()
        .find(|g| g.server == "*")
        .map_or(HubPermissionLevel::Deny, |g| g.permission)
}

pub fn worker_mcp_ceiling_notice(state: &HubState) -> Option<String> {
    if state.agent_form.role != HubAgentRole::Worker {
        return None;
    }
    if state.agent_form.approval_mode.eq_ignore_ascii_case("plan")
        || state.agent_form.tool_profile == HubToolProfile::Readonly
    {
        return Some(
            "MCP servers clamp to Deny while Approval mode is Plan or Tool profile is Read-only."
                .to_owned(),
        );
    }
    let orch_id = selected_orchestrator_id(state)?;
    let ws = state.selected_workspace.as_deref()?;
    let orch = state.agents.iter().find(|a| a.id == orch_id).or_else(|| {
        state
            .workspaces
            .iter()
            .find(|w| w.workspace == ws)
            .and_then(|w| w.orchestrator.as_ref())
    })?;
    if orch.tool_profile == HubToolProfile::Readonly {
        return Some(
            "Orchestrator tool profile is Read-only: all worker MCP servers clamp to Deny."
                .to_owned(),
        );
    }
    let orch_mcps = orch
        .capabilities
        .as_ref()
        .map(|c| c.mcp_servers.as_slice())
        .unwrap_or(&[]);
    if orch_mcps.is_empty() {
        return None;
    }
    let capped: Vec<String> = state
        .agent_form
        .mcp_servers
        .iter()
        .filter_map(|grant| {
            let server = grant.server.trim();
            if server.is_empty() {
                return None;
            }
            let ceiling = match_orch_mcp_ceiling(orch_mcps, server);
            (perm_rank(grant.permission) > perm_rank(ceiling))
                .then(|| format!("{server}: {}", ceiling.as_str()))
        })
        .collect();
    (!capped.is_empty()).then(|| {
        format!(
            "Capped by orchestrator ceiling ({}). Raise it in Configure orchestrator.",
            capped.join(", ")
        )
    })
}

fn is_readonly_form_tool_grant(tool: &str) -> bool {
    let lower = tool.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "code-read_file"
            | "code-list_dir"
            | "code-grep"
            | "code-glob"
            | "retrieval-repo_map"
            | "skill-load"
            | "question-ask"
            | "memory-search"
            | "hub-request_permission"
    ) || lower.starts_with("lsp-")
        || lower.starts_with("loop-")
}

fn is_readonly_form_subagent(agent_type: &str) -> bool {
    matches!(
        agent_type.trim().to_ascii_lowercase().as_str(),
        "explore" | "plan" | "research" | "review"
    )
}

pub fn allow_all_agent_form_ask_grants(state: &mut HubState) {
    for grant in &mut state.agent_form.tools {
        if grant.permission == HubPermissionLevel::Ask {
            grant.permission = HubPermissionLevel::Allow;
        }
    }
    for grant in &mut state.agent_form.mcp_servers {
        if grant.permission == HubPermissionLevel::Ask {
            grant.permission = HubPermissionLevel::Allow;
        }
    }
    for grant in &mut state.agent_form.subagents {
        if grant.permission == HubPermissionLevel::Ask {
            grant.permission = HubPermissionLevel::Allow;
        }
    }
}

pub fn set_agent_form_approval_mode(state: &mut HubState, next_mode: &str) {
    let was_auto = state.agent_form.approval_mode.eq_ignore_ascii_case("auto");
    state.agent_form.approval_mode = next_mode.to_owned();
    if state.agent_form.role != HubAgentRole::Worker {
        return;
    }
    if next_mode.eq_ignore_ascii_case("auto") {
        allow_all_agent_form_ask_grants(state);
    } else if was_auto && next_mode.eq_ignore_ascii_case("ask") {
        for grant in &mut state.agent_form.tools {
            if grant.permission == HubPermissionLevel::Allow
                && !is_readonly_form_tool_grant(&grant.tool)
            {
                grant.permission = HubPermissionLevel::Ask;
            }
        }
        for grant in &mut state.agent_form.mcp_servers {
            if grant.permission == HubPermissionLevel::Allow {
                grant.permission = HubPermissionLevel::Ask;
            }
        }
        for grant in &mut state.agent_form.subagents {
            if grant.permission == HubPermissionLevel::Allow
                && !is_readonly_form_subagent(&grant.agent_type)
            {
                grant.permission = HubPermissionLevel::Ask;
            }
        }
    }
}

pub fn auto_mode_asking_grants(state: &HubState) -> Vec<String> {
    if state.agent_form.role != HubAgentRole::Worker
        || !state.agent_form.approval_mode.eq_ignore_ascii_case("auto")
    {
        return Vec::new();
    }
    let mut items = Vec::new();
    for grant in &state.agent_form.tools {
        if grant.permission == HubPermissionLevel::Ask {
            items.push(grant.tool.clone());
        }
    }
    for grant in &state.agent_form.mcp_servers {
        if grant.permission == HubPermissionLevel::Ask {
            items.push(format!("mcp:{}", grant.server));
        }
    }
    for grant in &state.agent_form.subagents {
        if grant.permission == HubPermissionLevel::Ask {
            items.push(format!("subagent:{}", grant.agent_type));
        }
    }
    items
}

pub fn toggle_hub_question_option(
    state: &mut AppState,
    request_id: &str,
    header: &str,
    label: &str,
    multiple: bool,
) {
    let by_header = state
        .hub
        .inbox_question_selected
        .entry(request_id.to_owned())
        .or_default();
    let list = by_header.entry(header.to_owned()).or_default();
    if multiple {
        if let Some(pos) = list.iter().position(|item| item == label) {
            list.remove(pos);
        } else {
            list.push(label.to_owned());
        }
    } else if list.len() == 1 && list[0] == label {
        list.clear();
    } else {
        *list = vec![label.to_owned()];
    }
}

pub fn hub_agent_state_label(state: HubAgentState) -> &'static str {
    match state {
        HubAgentState::Active => "active",
        HubAgentState::Paused => "paused",
    }
}

pub fn hub_run_state_label(state: HubRunState) -> &'static str {
    match state {
        HubRunState::Queued => "queued",
        HubRunState::Running => "running",
        HubRunState::Parked => "parked",
        HubRunState::Done => "done",
        HubRunState::Failed => "failed",
        HubRunState::Cancelled => "cancelled",
        HubRunState::Interrupted => "interrupted",
    }
}

pub fn hub_task_status_label(status: HubTaskStatus) -> &'static str {
    match status {
        HubTaskStatus::Open => "Open",
        HubTaskStatus::InProgress => "In progress",
        HubTaskStatus::Blocked => "Blocked",
        HubTaskStatus::Done => "Done",
        HubTaskStatus::Cancelled => "Cancelled",
    }
}

pub fn hub_workspace_pending_requests(hub: &HubState) -> Vec<InboxItemDto> {
    let Some(ws) = hub.selected_workspace.as_deref() else {
        return Vec::new();
    };
    let mut items: Vec<InboxItemDto> = hub
        .inbox
        .iter()
        .filter(|item| item.workspace == ws)
        .cloned()
        .collect();
    items.sort_by(|a, b| {
        b.created_at_ms
            .cmp(&a.created_at_ms)
            .then_with(|| b.request_id.cmp(&a.request_id))
    });
    items
}

pub fn hub_workspace_permission_requests(hub: &HubState) -> Vec<HubPermissionRequestDto> {
    let Some(ws) = hub.selected_workspace.as_deref() else {
        return Vec::new();
    };
    hub.permission_requests
        .iter()
        .filter(|req| {
            req.workspace == ws
                && matches!(
                    req.status,
                    HubPermissionRequestStatus::Escalated
                        | HubPermissionRequestStatus::PendingOrchestrator
                )
        })
        .cloned()
        .collect()
}

pub fn hub_workspace_env_requests(hub: &HubState) -> Vec<HubEnvRequestDto> {
    let Some(ws) = hub.selected_workspace.as_deref() else {
        return Vec::new();
    };
    hub.env_requests
        .iter()
        .filter(|req| {
            req.workspace == ws
                && matches!(
                    req.status,
                    HubEnvRequestStatus::PendingUser
                        | HubEnvRequestStatus::Escalated
                        | HubEnvRequestStatus::PendingOrchestrator
                )
        })
        .cloned()
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubWorkerWorkTone {
    Running,
    Warn,
    Error,
    Ok,
    Muted,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubWorkerWorkItem {
    pub agent_id: String,
    pub agent_name: String,
    pub session_id: Option<String>,
    pub run_id: Option<String>,
    pub task_id: Option<String>,
    pub task_title: Option<String>,
    pub status_label: &'static str,
    pub tone: HubWorkerWorkTone,
    pub summary: String,
    pub error: Option<String>,
    pub est_cost_usd: Option<f64>,
    pub is_active: bool,
    priority: u8,
    timestamp_ms: u64,
}

fn run_work_priority(state: HubRunState) -> u8 {
    match state {
        HubRunState::Parked => 0,
        HubRunState::Running => 1,
        HubRunState::Queued => 2,
        HubRunState::Failed | HubRunState::Interrupted => 4,
        HubRunState::Done | HubRunState::Cancelled => 5,
    }
}

fn find_linked_task<'a>(
    run: &'a HubRunDto,
    runs_by_id: &HashMap<&'a str, &'a HubRunDto>,
    tasks_by_id: &HashMap<&'a str, &'a HubTaskDto>,
    run_to_task: &HashMap<&'a str, &'a HubTaskDto>,
) -> Option<&'a HubTaskDto> {
    let mut current = Some(run);
    let mut visited: HashSet<&str> = HashSet::new();
    while let Some(node) = current {
        if let Some(task) = node
            .task_id
            .as_deref()
            .and_then(|tid| tasks_by_id.get(tid).copied())
            .or_else(|| run_to_task.get(node.id.as_str()).copied())
        {
            return Some(task);
        }
        if !visited.insert(node.id.as_str()) {
            break;
        }
        current = node
            .parent_run_id
            .as_deref()
            .and_then(|pid| runs_by_id.get(pid).copied());
    }
    None
}

pub fn worker_works_for_workspace(hub: &HubState, workspace: &str) -> Vec<HubWorkerWorkItem> {
    const MAX_FINISHED_RUNS: usize = 8;

    let workers_by_id: HashMap<&str, &HubAgentDto> = hub
        .agents
        .iter()
        .filter(|a| a.workspace == workspace && a.role == HubAgentRole::Worker)
        .map(|a| (a.id.as_str(), a))
        .collect();
    if workers_by_id.is_empty() {
        return Vec::new();
    }

    let tasks_by_id: HashMap<&str, &HubTaskDto> = hub
        .tasks
        .iter()
        .filter(|t| t.workspace == workspace)
        .map(|t| (t.id.as_str(), t))
        .collect();
    let run_to_task: HashMap<&str, &HubTaskDto> = hub
        .tasks
        .iter()
        .filter(|t| t.workspace == workspace)
        .filter_map(|t| t.active_run_id.as_deref().map(|rid| (rid, t)))
        .collect();

    let mut worker_runs: Vec<&HubRunDto> = hub
        .runs
        .iter()
        .filter(|r| workers_by_id.contains_key(r.agent_id.as_str()))
        .collect();
    let runs_by_id: HashMap<&str, &HubRunDto> =
        worker_runs.iter().map(|r| (r.id.as_str(), *r)).collect();
    let mut superseded_run_ids: HashSet<&str> = HashSet::new();
    for run in &worker_runs {
        let mut parent = run.parent_run_id.as_deref();
        while let Some(pid) = parent {
            if !superseded_run_ids.insert(pid) {
                break;
            }
            parent = runs_by_id.get(pid).and_then(|r| r.parent_run_id.as_deref());
        }
    }
    worker_runs.sort_by(|a, b| {
        run_work_priority(a.state)
            .cmp(&run_work_priority(b.state))
            .then_with(|| b.started_at_ms.cmp(&a.started_at_ms))
            .then_with(|| b.id.cmp(&a.id))
    });

    let mut items = Vec::new();
    let mut covered_task_ids: HashSet<&str> = HashSet::new();
    let mut seen_agent_sessions: HashSet<(&str, &str)> = HashSet::new();
    let mut finished_count = 0usize;

    for run in worker_runs {
        let linked_task = find_linked_task(run, &runs_by_id, &tasks_by_id, &run_to_task);
        if let Some(task) = linked_task {
            covered_task_ids.insert(task.id.as_str());
        }
        if superseded_run_ids.contains(run.id.as_str()) {
            continue;
        }
        let sid_key = run.session_id.trim();
        if !sid_key.is_empty() && !seen_agent_sessions.insert((run.agent_id.as_str(), sid_key)) {
            continue;
        }
        let (status_label, tone, priority, is_active) = match run.state {
            HubRunState::Parked => {
                let label = match run.parked_reason {
                    Some(HubParkedReason::Approval) => "parked: approval",
                    Some(HubParkedReason::Question) => "parked: question",
                    Some(HubParkedReason::Env) => "parked: env",
                    None => "parked",
                };
                (label, HubWorkerWorkTone::Warn, 0, true)
            }
            HubRunState::Running => ("running", HubWorkerWorkTone::Running, 1, true),
            HubRunState::Queued => ("queued", HubWorkerWorkTone::Warn, 2, true),
            HubRunState::Failed => ("failed", HubWorkerWorkTone::Error, 4, false),
            HubRunState::Interrupted => ("interrupted", HubWorkerWorkTone::Error, 4, false),
            HubRunState::Done => ("done", HubWorkerWorkTone::Ok, 5, false),
            HubRunState::Cancelled => ("cancelled", HubWorkerWorkTone::Muted, 5, false),
        };
        if !is_active {
            if finished_count >= MAX_FINISHED_RUNS {
                continue;
            }
            finished_count += 1;
        }
        let Some(agent) = workers_by_id.get(run.agent_id.as_str()) else {
            continue;
        };
        let summary = if !run.prompt.trim().is_empty() {
            run.prompt.trim().to_owned()
        } else if let Some(task) = linked_task {
            if !task.goal.trim().is_empty() {
                task.goal.trim().to_owned()
            } else {
                task.title.clone()
            }
        } else {
            String::new()
        };
        items.push(HubWorkerWorkItem {
            agent_id: agent.id.clone(),
            agent_name: agent.name.clone(),
            session_id: (!sid_key.is_empty()).then(|| run.session_id.clone()),
            run_id: Some(run.id.clone()),
            task_id: linked_task.map(|t| t.id.clone()),
            task_title: linked_task.map(|t| t.title.clone()),
            status_label,
            tone,
            summary,
            error: run.error.clone(),
            est_cost_usd: run.est_cost_usd,
            is_active,
            priority,
            timestamp_ms: run.last_event_at_ms.unwrap_or(run.started_at_ms),
        });
    }

    for task in &hub.tasks {
        if task.workspace != workspace
            || covered_task_ids.contains(task.id.as_str())
            || matches!(task.status, HubTaskStatus::Done | HubTaskStatus::Cancelled)
        {
            continue;
        }
        let Some(agent_id) = task.assigned_agent_id.as_deref() else {
            continue;
        };
        let Some(agent) = workers_by_id.get(agent_id) else {
            continue;
        };
        let (status_label, tone, is_active) = match task.status {
            HubTaskStatus::Blocked => ("blocked", HubWorkerWorkTone::Warn, true),
            HubTaskStatus::InProgress => ("in progress", HubWorkerWorkTone::Running, true),
            HubTaskStatus::Open => ("open", HubWorkerWorkTone::Muted, false),
            HubTaskStatus::Done | HubTaskStatus::Cancelled => continue,
        };
        let session_id = task.active_run_id.as_deref().and_then(|rid| {
            hub.runs
                .iter()
                .find(|r| r.id == rid && !r.session_id.trim().is_empty())
                .map(|r| r.session_id.clone())
        });
        let summary = if !task.goal.trim().is_empty() {
            task.goal.trim().to_owned()
        } else {
            task.title.clone()
        };
        items.push(HubWorkerWorkItem {
            agent_id: agent.id.clone(),
            agent_name: agent.name.clone(),
            session_id,
            run_id: task.active_run_id.clone(),
            task_id: Some(task.id.clone()),
            task_title: Some(task.title.clone()),
            status_label,
            tone,
            summary,
            error: None,
            est_cost_usd: None,
            is_active,
            priority: 3,
            timestamp_ms: task.updated_at_ms,
        });
    }

    items.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| b.timestamp_ms.cmp(&a.timestamp_ms))
            .then_with(|| a.agent_name.cmp(&b.agent_name))
    });
    items
}

use meerai_web_protocol::hub::HubRunState;

fn upsert_agent(list: &mut Vec<HubAgentDto>, item: HubAgentDto) {
    if let Some(existing) = list.iter_mut().find(|a| a.id == item.id) {
        *existing = item;
    } else {
        list.push(item);
    }
}

fn upsert_run(list: &mut Vec<HubRunDto>, item: HubRunDto) {
    if let Some(existing) = list.iter_mut().find(|r| r.id == item.id) {
        *existing = item;
    } else {
        list.insert(0, item);
    }
    list.sort_by_key(|a| std::cmp::Reverse(a.started_at_ms));
}

fn upsert_task(list: &mut Vec<HubTaskDto>, item: HubTaskDto) {
    if let Some(existing) = list.iter_mut().find(|t| t.id == item.id) {
        *existing = item;
    } else {
        list.insert(0, item);
    }
}

fn upsert_trigger(list: &mut Vec<HubTriggerDto>, item: HubTriggerDto) {
    if let Some(existing) = list.iter_mut().find(|t| t.id == item.id) {
        *existing = item;
    } else {
        list.insert(0, item);
    }
}

fn sort_notifications_newest_first(list: &mut [HubNotificationDto]) {
    list.sort_by(|a, b| {
        b.created_at_ms
            .cmp(&a.created_at_ms)
            .then_with(|| b.id.cmp(&a.id))
    });
}

fn upsert_notification(list: &mut Vec<HubNotificationDto>, item: HubNotificationDto) {
    if let Some(existing) = list.iter_mut().find(|n| n.id == item.id) {
        *existing = item;
    } else {
        list.insert(0, item);
    }
    sort_notifications_newest_first(list);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use meerai_web_protocol::hub::{
        HubAgentRole, HubAgentState, HubNotifyMode, HubRunOrigin, HubRunState, HubSseEvent,
        HubTaskStatus, HubToolProfile, HubTriggerKind, HubWebhookAuthMode, HubWorkspaceIsolation,
        TriggerCreatedResponse, TrustState, WorkspaceDiscoveryDto, WorkspaceOverviewDto,
    };
    use meerai_web_protocol::{AuthKindDto, ProviderItemDto, ProvidersResponse};

    use crate::state::{
        HubSettingsSection, custom_model_candidate_for, filtered_models_sorted, open_hub_config,
    };

    use super::*;

    fn sample_agent(id: &str, name: &str, role: HubAgentRole) -> HubAgentDto {
        HubAgentDto {
            id: id.to_owned(),
            name: name.to_owned(),
            workspace: "/tmp/ws".to_owned(),
            role,
            state: HubAgentState::Active,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: Some("anthropic".to_owned()),
            model: Some("claude-sonnet-4".to_owned()),
            approval_mode: "ask".to_owned(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 1800,
            max_cost_usd: None,
            cost_window: meerai_web_protocol::hub::HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
            created_at_ms: 1,
            updated_at_ms: 1,
        }
    }

    fn sample_run(id: &str, started_at_ms: u64, state: HubRunState) -> HubRunDto {
        HubRunDto {
            id: id.to_owned(),
            agent_id: "ag-1".to_owned(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            session_id: "sess-1".to_owned(),
            prompt: "Run job".to_owned(),
            origin: HubRunOrigin::Manual,
            state,
            parked_reason: None,
            started_at_ms,
            ended_at_ms: None,
            last_event_at_ms: None,
            est_cost_usd: None,
            error: None,
        }
    }

    #[test]
    fn app_mode_parses_hub_and_agent_pathnames() {
        assert_eq!(AppMode::from_pathname("/"), AppMode::Agent);
        assert_eq!(AppMode::from_pathname("/index.html"), AppMode::Agent);
        assert_eq!(AppMode::from_pathname("/hub"), AppMode::Hub);
        assert_eq!(AppMode::from_pathname("/hub/"), AppMode::Hub);
        assert_eq!(AppMode::from_pathname("/hub/workers"), AppMode::Hub);
    }

    #[test]
    fn workspaces_auto_selects_first_workspace_when_none_selected() {
        let mut state = AppState::default();
        let ws = WorkspaceOverviewDto {
            workspace: "/repo/alpha".to_owned(),
            default_provider: None,
            default_model: None,
            default_effort: None,
            default_temperature: None,
            orchestrator: Some(sample_agent(
                "orch-1",
                "Orchestrator",
                HubAgentRole::Orchestrator,
            )),
            worker_count: 1,
            running_runs: 0,
            failed_runs: 0,
            discovery: WorkspaceDiscoveryDto {
                workspace: "/repo/alpha".to_owned(),
                has_agents_md: true,
                has_instructions_md: false,
                has_settings_yml: false,
                has_config_jsonc: false,
                agent_definitions: Vec::new(),
                skills: Vec::new(),
                crons_trust: TrustState::Absent,
                mcp_trust: TrustState::Absent,
                hooks_trust: TrustState::Absent,
                tools_trust: TrustState::Absent,
                telegram_trust: TrustState::Absent,
                hub_yml_trust: TrustState::Absent,
                warnings: Vec::new(),
            },
        };
        apply_hub_workspaces(&mut state, vec![ws]);
        assert_eq!(state.hub.selected_workspace.as_deref(), Some("/repo/alpha"));
        assert_eq!(
            selected_orchestrator_id(&state.hub).as_deref(),
            Some("orch-1")
        );
    }

    #[test]
    fn active_orchestrator_wins_over_a_paused_one() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/tmp/ws".to_owned());
        let mut paused = sample_agent("orch-old", "Old", HubAgentRole::Orchestrator);
        paused.state = HubAgentState::Paused;
        let active = sample_agent("orch-new", "New", HubAgentRole::Orchestrator);
        state.hub.agents = vec![paused, active];
        assert_eq!(
            selected_orchestrator_id(&state.hub).as_deref(),
            Some("orch-new")
        );
    }

    #[test]
    fn paused_orchestrator_is_still_selectable_as_fallback() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/tmp/ws".to_owned());
        let mut paused = sample_agent("orch-old", "Old", HubAgentRole::Orchestrator);
        paused.state = HubAgentState::Paused;
        state.hub.agents = vec![paused];
        assert_eq!(
            selected_orchestrator_id(&state.hub).as_deref(),
            Some("orch-old")
        );
    }

    #[test]
    fn sse_events_upsert_and_delete_hub_entities_and_signal_refreshes() {
        let mut state = AppState::default();
        state.hub.session.session_id = Some("sess-1".to_owned());

        let action = apply_hub_sse_event(
            &mut state,
            HubSseEvent::AgentUpdated {
                agent: sample_agent("a1", "Worker 1", HubAgentRole::Worker),
            },
        );
        assert_eq!(action, HubSseAction::None);
        assert_eq!(state.hub.agents.len(), 1);
        assert!(state.hub.connected);

        apply_hub_sse_event(
            &mut state,
            HubSseEvent::RunUpdated {
                run: sample_run("r1", 10, HubRunState::Queued),
            },
        );
        apply_hub_sse_event(
            &mut state,
            HubSseEvent::RunUpdated {
                run: sample_run("r2", 20, HubRunState::Running),
            },
        );
        assert_eq!(state.hub.runs[0].id, "r2");

        let action = apply_hub_sse_event(
            &mut state,
            HubSseEvent::AgentDeleted {
                agent_id: "a1".to_owned(),
            },
        );
        assert_eq!(action, HubSseAction::None);
        assert!(state.hub.agents.is_empty());

        assert_eq!(
            apply_hub_sse_event(&mut state, HubSseEvent::InboxUpdated),
            HubSseAction::RefreshInbox
        );
        assert_eq!(
            apply_hub_sse_event(
                &mut state,
                HubSseEvent::SessionUpdated {
                    session_id: "sess-1".to_owned(),
                },
            ),
            HubSseAction::RefreshSession("sess-1".to_owned())
        );
        assert_eq!(
            apply_hub_sse_event(
                &mut state,
                HubSseEvent::SessionUpdated {
                    session_id: "other".to_owned(),
                },
            ),
            HubSseAction::None
        );
    }

    #[test]
    fn badge_counts_pending_inbox_and_unacked_notifications() {
        let mut state = AppState::default();
        apply_hub_notifications(
            &mut state,
            vec![
                HubNotificationDto {
                    id: "n1".to_owned(),
                    workspace: "/tmp/ws".to_owned(),
                    agent_id: "a1".to_owned(),
                    agent_name: "w1".to_owned(),
                    run_id: "r1".to_owned(),
                    state: HubRunState::Failed,
                    est_cost_usd: None,
                    summary: "failed".to_owned(),
                    created_at_ms: 100,
                    acknowledged: false,
                },
                HubNotificationDto {
                    id: "n2".to_owned(),
                    workspace: "/tmp/ws".to_owned(),
                    agent_id: "a1".to_owned(),
                    agent_name: "w1".to_owned(),
                    run_id: "r2".to_owned(),
                    state: HubRunState::Done,
                    est_cost_usd: None,
                    summary: "ok".to_owned(),
                    created_at_ms: 90,
                    acknowledged: true,
                },
            ],
        );
        assert_eq!(hub_badge_count(&state), 1);
        apply_hub_notification_acked(&mut state, "n1");
        assert_eq!(hub_badge_count(&state), 0);
    }

    #[test]
    fn webhook_secret_banner_captures_token_once() {
        let mut state = AppState::default();
        state.hub.trigger_form.open = true;
        apply_hub_trigger_created(
            &mut state,
            TriggerCreatedResponse {
                trigger: HubTriggerDto {
                    id: "tr-1".to_owned(),
                    agent_id: "a1".to_owned(),
                    kind: HubTriggerKind::Webhook,
                    spec: "/hook".to_owned(),
                    timezone: None,
                    auth_mode: HubWebhookAuthMode::Bearer,
                    prompt: "go".to_owned(),
                    enabled: true,
                    next_fire_ms: None,
                    created_at_ms: 1,
                    updated_at_ms: 1,
                },
                webhook_token: Some("secret-xyz".to_owned()),
                webhook_url: Some("/api/hub/hooks/tr-1".to_owned()),
            },
        );
        assert!(!state.hub.trigger_form.open);
        assert_eq!(
            state.hub.latest_webhook_secret,
            Some(HubWebhookSecretBanner {
                trigger_id: "tr-1".to_owned(),
                token: "secret-xyz".to_owned(),
                url: "/api/hub/hooks/tr-1".to_owned(),
            })
        );
    }

    #[test]
    fn hub_providers_remain_isolated_from_agent_providers() {
        let mut state = AppState {
            providers: Some(ProvidersResponse {
                default_provider: Some("openai".to_owned()),
                providers: vec![ProviderItemDto {
                    id: "openai".to_owned(),
                    display_name: "OpenAI".to_owned(),
                    adapter: "openai".to_owned(),
                    auth_kind: AuthKindDto::ApiKey,
                    configured: true,
                    status_badge: "configured".to_owned(),
                    env_vars: Vec::new(),
                    default_model: Some("gpt-5".to_owned()),
                    base_url: None,
                    is_custom: false,
                }],
                models: Vec::new(),
                recent_models: BTreeMap::new(),
            }),
            ..Default::default()
        };
        apply_hub_providers(
            &mut state,
            ProvidersResponse {
                default_provider: Some("anthropic".to_owned()),
                providers: vec![ProviderItemDto {
                    id: "anthropic".to_owned(),
                    display_name: "Anthropic".to_owned(),
                    adapter: "anthropic".to_owned(),
                    auth_kind: AuthKindDto::ApiKey,
                    configured: true,
                    status_badge: "configured".to_owned(),
                    env_vars: Vec::new(),
                    default_model: Some("claude-sonnet-4".to_owned()),
                    base_url: Some("https://hub.example/v1".to_owned()),
                    is_custom: false,
                }],
                models: Vec::new(),
                recent_models: BTreeMap::new(),
            },
        );
        assert_eq!(
            state
                .providers
                .as_ref()
                .and_then(|p| p.default_provider.as_deref()),
            Some("openai")
        );
        assert_eq!(
            state
                .hub
                .providers
                .as_ref()
                .and_then(|p| p.default_provider.as_deref()),
            Some("anthropic")
        );
        assert_eq!(
            state.hub.provider_form.selected_provider_id.as_deref(),
            Some("anthropic")
        );
        assert_eq!(
            state.hub.provider_form.base_url.text(),
            "https://hub.example/v1"
        );
    }

    #[test]
    fn task_status_labels_cover_all_variants() {
        assert_eq!(hub_task_status_label(HubTaskStatus::Open), "Open");
        assert_eq!(
            hub_task_status_label(HubTaskStatus::InProgress),
            "In progress"
        );
        assert_eq!(hub_task_status_label(HubTaskStatus::Done), "Done");
    }

    fn sample_thread(session_id: &str, mode: Option<&str>) -> HubThreadSummaryDto {
        HubThreadSummaryDto {
            session_id: session_id.to_owned(),
            agent_id: "ag-1".to_owned(),
            external_thread_key: None,
            title: Some("Main".to_owned()),
            provider: Some("anthropic".to_owned()),
            model: Some("claude-sonnet-4".to_owned()),
            approval_mode: mode.map(str::to_owned),
            created_at_ms: 1,
            updated_at_ms: 1,
            ..Default::default()
        }
    }

    #[test]
    fn selecting_a_hub_thread_syncs_provider_model_and_mode() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("plan"))]);

        assert_eq!(state.hub.session.session_id.as_deref(), Some("sess-1"));
        assert_eq!(state.hub.session.provider, "anthropic");
        assert_eq!(state.hub.session.model, "claude-sonnet-4");
        assert_eq!(state.hub.session.approval_mode, ApprovalModeDto::Plan);
    }

    fn sample_orchestrator(provider: Option<&str>, model: Option<&str>) -> HubAgentDto {
        HubAgentDto {
            id: "ag-orch".to_owned(),
            name: "meerai-secretary".to_owned(),
            workspace: "/ws".to_owned(),
            role: HubAgentRole::Orchestrator,
            state: HubAgentState::Active,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider: provider.map(str::to_owned),
            model: model.map(str::to_owned),
            approval_mode: "ask".to_owned(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: 60,
            max_cost_usd: None,
            cost_window: meerai_web_protocol::hub::HubCostWindow::Lifetime,
            max_concurrency: None,
            effort: None,
            temperature: None,
            created_at_ms: 1,
            updated_at_ms: 1,
        }
    }

    #[test]
    fn composer_shows_the_orchestrator_model_before_any_thread_exists() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws".to_owned());
        assert!(state.hub.session.provider.is_empty());

        apply_hub_agents(
            &mut state,
            vec![sample_orchestrator(
                Some("anthropic"),
                Some("claude-sonnet-4"),
            )],
        );

        assert!(state.hub.session.session_id.is_none(), "no thread yet");
        assert_eq!(state.hub.session.provider, "anthropic");
        assert_eq!(state.hub.session.model, "claude-sonnet-4");
    }

    #[test]
    fn an_existing_thread_model_wins_over_the_orchestrator_default() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws".to_owned());
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);

        apply_hub_agents(
            &mut state,
            vec![sample_orchestrator(Some("openai"), Some("gpt-5"))],
        );

        assert_eq!(state.hub.session.provider, "anthropic");
        assert_eq!(state.hub.session.model, "claude-sonnet-4");
    }

    #[test]
    fn switching_workspace_clears_the_previous_model() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws".to_owned());
        apply_hub_agents(
            &mut state,
            vec![sample_orchestrator(
                Some("anthropic"),
                Some("claude-sonnet-4"),
            )],
        );
        assert_eq!(state.hub.session.model, "claude-sonnet-4");

        select_hub_workspace(&mut state, "/b".to_owned());

        assert!(state.hub.session.provider.is_empty());
        assert!(state.hub.session.model.is_empty());
    }

    #[test]
    fn cycling_hub_approval_mode_wraps_and_updates_the_thread_row() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);

        cycle_hub_approval_mode(&mut state);
        assert_eq!(state.hub.session.approval_mode, ApprovalModeDto::Auto);
        assert_eq!(
            state.hub.session.threads[0].approval_mode.as_deref(),
            Some("auto")
        );

        cycle_hub_approval_mode(&mut state);
        assert_eq!(state.hub.session.approval_mode, ApprovalModeDto::Plan);

        cycle_hub_approval_mode(&mut state);
        assert_eq!(state.hub.session.approval_mode, ApprovalModeDto::Ask);
    }

    #[test]
    fn orchestrator_session_approval_mode_stays_locked_to_auto() {
        let mut state = AppState::default();
        state.hub.agents = vec![sample_agent(
            "ag-1",
            "Orchestrator",
            HubAgentRole::Orchestrator,
        )];
        state.hub.agents[0].approval_mode = "auto".to_owned();
        state.hub.selected_workspace = Some("/tmp/ws".to_owned());
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);

        assert_eq!(
            state.hub.session.approval_mode,
            ApprovalModeDto::Auto,
            "orchestrator threads always sync to Auto"
        );

        cycle_hub_approval_mode(&mut state);
        assert_eq!(
            state.hub.session.approval_mode,
            ApprovalModeDto::Auto,
            "cycling approval mode must keep orchestrator fixed on Auto"
        );
        assert!(
            state
                .hub
                .notice
                .as_deref()
                .is_some_and(|msg| msg.contains("fixed to Auto"))
        );

        let _ = dispatch_hub_command(&mut state, "/mode plan");
        assert_eq!(
            state.hub.session.approval_mode,
            ApprovalModeDto::Auto,
            "/mode plan cannot unlock orchestrator away from Auto"
        );
    }

    #[test]
    fn hub_sampling_labels_show_effort_and_temperature_separately() {
        assert_eq!(
            hub_temperature_label(Some(EffortDto::High), None),
            "temp 0.50"
        );
        assert_eq!(
            hub_temperature_label(Some(EffortDto::Low), Some(1.25)),
            "temp 1.25"
        );
        assert_eq!(hub_temperature_label(None, None), "temp 0.20");
        assert_eq!(hub_effort_label(Some(EffortDto::High)), "effort high");
        assert_eq!(hub_effort_label(None), "effort medium");
    }

    #[test]
    fn cycling_hub_effort_advances_the_thread_sampling() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);
        assert_eq!(state.hub.session.effort, None);

        cycle_hub_effort(&mut state);
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
        assert_eq!(state.hub.session.temperature, None);

        for _ in 0..4 {
            cycle_hub_effort(&mut state);
        }
        assert_eq!(state.hub.session.effort, Some(EffortDto::Medium));
    }

    #[test]
    fn hub_effort_and_temperature_cycle_without_touching_each_other() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);

        cycle_hub_temperature(&mut state);
        assert_eq!(
            state.hub.session.temperature,
            Some(0.5),
            "medium default 0.2 climbs to the next step"
        );
        assert_eq!(state.hub.session.effort, None, "temp never sets the effort");

        cycle_hub_effort(&mut state);
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
        assert_eq!(
            state.hub.session.temperature,
            Some(0.5),
            "an explicit temperature survives an effort change"
        );

        cycle_hub_temperature(&mut state);
        assert_eq!(state.hub.session.temperature, Some(0.7));
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));

        for _ in 0..2 {
            cycle_hub_temperature(&mut state);
        }
        assert_eq!(
            state.hub.session.temperature,
            Some(1.2),
            "0.7 climbs through 0.9 to the highest step"
        );
        cycle_hub_temperature(&mut state);
        assert_eq!(state.hub.session.temperature, Some(0.0), "then wrap");
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
    }

    #[test]
    fn thread_sampling_is_restored_when_switching_threads() {
        let mut state = AppState::default();
        let mut tuned = sample_thread("tuned", Some("ask"));
        tuned.effort = Some("high".to_owned());
        tuned.temperature = Some(0.7);
        let plain = sample_thread("plain", Some("ask"));
        apply_hub_agent_threads(&mut state, vec![tuned, plain]);
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
        assert_eq!(state.hub.session.temperature, Some(0.7));

        open_hub_session(&mut state, "plain".to_owned());
        assert_eq!(state.hub.session.effort, None);
        assert_eq!(state.hub.session.temperature, None);

        open_hub_session(&mut state, "tuned".to_owned());
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
        assert_eq!(state.hub.session.temperature, Some(0.7));
    }

    #[test]
    fn cycling_sampling_updates_the_thread_row_so_a_resync_keeps_it() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);

        cycle_hub_effort(&mut state);
        open_hub_session(&mut state, "sess-1".to_owned());
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
        assert_eq!(state.hub.session.threads[0].effort.as_deref(), Some("high"));

        cycle_hub_temperature(&mut state);
        open_hub_session(&mut state, "sess-1".to_owned());
        assert_eq!(state.hub.session.temperature, Some(0.7));
        assert_eq!(state.hub.session.threads[0].temperature, Some(0.7));
    }

    #[test]
    fn cycling_sampling_without_a_thread_changes_the_draft_only() {
        let mut state = AppState::default();
        cycle_hub_effort(&mut state);
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
        cycle_hub_temperature(&mut state);
        assert_eq!(state.hub.session.temperature, Some(0.7));
        assert!(state.hub.session.session_id.is_none());
    }

    #[test]
    fn hub_approval_mode_labels_match_the_wire_values() {
        assert_eq!(hub_approval_mode_label(ApprovalModeDto::Plan), "plan");
        assert_eq!(hub_approval_mode_label(ApprovalModeDto::Ask), "ask");
        assert_eq!(hub_approval_mode_label(ApprovalModeDto::Auto), "auto");
    }

    #[test]
    fn hub_session_events_carry_the_live_provider_and_model() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);
        assert_eq!(state.hub.session.model, "claude-sonnet-4");

        apply_hub_session_events(
            &mut state,
            HubSessionEventsResponse {
                session_id: "sess-1".to_owned(),
                live: true,
                status: meerai_web_protocol::SessionStatus::Idle,
                provider: Some("qwen-cloud".to_owned()),
                model: Some("deepseek-v4.1-flash-1017".to_owned()),
                entries: Vec::new(),
                streaming_text: String::new(),
                streaming_reasoning: String::new(),
                total_entries: 0,
                has_more: false,
                next_before: None,
            },
        );

        assert_eq!(state.hub.session.provider, "qwen-cloud");
        assert_eq!(state.hub.session.model, "deepseek-v4.1-flash-1017");
        assert_eq!(
            state.hub.session.threads[0].provider.as_deref(),
            Some("qwen-cloud")
        );
        assert_eq!(
            state.hub.session.threads[0].model.as_deref(),
            Some("deepseek-v4.1-flash-1017")
        );
    }

    #[test]
    fn hub_events_without_a_model_leave_the_control_unchanged() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);
        apply_hub_session_events(
            &mut state,
            HubSessionEventsResponse {
                session_id: "sess-1".to_owned(),
                live: false,
                status: meerai_web_protocol::SessionStatus::Idle,
                provider: None,
                model: None,
                entries: Vec::new(),
                streaming_text: String::new(),
                streaming_reasoning: String::new(),
                total_entries: 0,
                has_more: false,
                next_before: None,
            },
        );
        assert_eq!(state.hub.session.model, "claude-sonnet-4");
    }

    #[test]
    fn hub_model_picker_reads_the_hub_catalog_not_the_agent_catalog() {
        use meerai_web_protocol::{AuthKindDto, ModelItemDto, ProviderItemDto};
        let provider = |id: &str| ProviderItemDto {
            id: id.to_owned(),
            display_name: id.to_owned(),
            adapter: id.to_owned(),
            auth_kind: AuthKindDto::ApiKey,
            configured: true,
            status_badge: "ready".to_owned(),
            env_vars: Vec::new(),
            default_model: None,
            base_url: None,
            is_custom: false,
        };
        let model = |provider: &str, id: &str| ModelItemDto {
            id: id.to_owned(),
            provider: provider.to_owned(),
            display_name: id.to_owned(),
            context_window_tokens: None,
            max_output_tokens: None,
            supports_reasoning: false,
            supports_vision: false,
            supports_tools: false,
            is_custom: false,
        };

        let agent_catalog = ProvidersResponse {
            default_provider: Some("openai".to_owned()),
            providers: vec![provider("openai")],
            models: vec![model("openai", "gpt-5")],
            ..Default::default()
        };
        let hub_catalog = ProvidersResponse {
            default_provider: Some("qwen-cloud".to_owned()),
            providers: vec![provider("qwen-cloud")],
            models: vec![model("qwen-cloud", "deepseek-v4.1-flash-1017")],
            ..Default::default()
        };

        let hub_models = filtered_models_sorted(Some(&hub_catalog), None, None, "");
        assert_eq!(hub_models.len(), 1);
        assert_eq!(hub_models[0].provider, "qwen-cloud");

        let agent_models = filtered_models_sorted(Some(&agent_catalog), None, None, "");
        assert_eq!(agent_models.len(), 1);
        assert_eq!(agent_models[0].provider, "openai");

        let custom = custom_model_candidate_for(
            Some(&hub_catalog),
            None,
            Some("qwen-cloud"),
            "made-up-model",
            &hub_models,
        );
        assert_eq!(
            custom,
            Some(("qwen-cloud".to_owned(), "made-up-model".to_owned()))
        );
    }

    #[test]
    fn hub_delete_command_asks_for_confirmation() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);
        assert_eq!(
            dispatch_hub_command(&mut state, "/delete"),
            HubCommandOutcome::Handled
        );
        match state.modal {
            Some(ActiveModal::HubConfirm(HubConfirmAction::DeleteThread { ref id, .. })) => {
                assert_eq!(id, "sess-1");
            }
            other => panic!("expected HubConfirm DeleteThread modal, got {other:?}"),
        }
    }

    #[test]
    fn hub_delete_command_requires_an_open_thread() {
        let mut state = AppState::default();
        dispatch_hub_command(&mut state, "/delete");
        assert!(state.modal.is_none());
        assert!(
            state
                .hub
                .error
                .as_deref()
                .is_some_and(|e| e.contains("/delete"))
        );
    }

    #[test]
    fn hub_new_command_marks_the_next_send_as_a_fresh_thread() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/tmp/ws".to_owned());
        state.hub.agents = vec![sample_agent(
            "ag-1",
            "Orchestrator",
            HubAgentRole::Orchestrator,
        )];
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);

        dispatch_hub_command(&mut state, "/new");

        assert!(state.hub.session.session_id.is_none());
        assert!(
            state.hub.session.pending_new_thread,
            "/new must mark the next send as a fresh thread"
        );
    }

    #[test]
    fn plain_text_is_not_a_hub_command() {
        let mut state = AppState::default();
        assert_eq!(
            dispatch_hub_command(&mut state, "fix the parser"),
            HubCommandOutcome::NotACommand
        );
    }

    #[test]
    fn unknown_hub_command_sets_an_error_instead_of_submitting() {
        let mut state = AppState::default();
        assert_eq!(
            dispatch_hub_command(&mut state, "/nope"),
            HubCommandOutcome::Handled
        );
        let error = state.hub.error.clone().unwrap_or_default();
        assert!(error.contains("/nope"), "unexpected error: {error}");
        assert!(error.contains("/help"));
    }

    #[test]
    fn hub_help_lists_every_command() {
        let mut state = AppState::default();
        assert_eq!(
            dispatch_hub_command(&mut state, "/help"),
            HubCommandOutcome::Handled
        );
        let notice = state.hub.notice.clone().unwrap_or_default();
        for (cmd, _) in HUB_COMMANDS {
            assert!(notice.contains(cmd), "{cmd} missing from help notice");
        }
    }

    #[test]
    fn hub_mode_command_sets_the_local_approval_mode() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);
        assert_eq!(
            dispatch_hub_command(&mut state, "/mode plan"),
            HubCommandOutcome::Handled
        );
        assert_eq!(state.hub.session.approval_mode, ApprovalModeDto::Plan);
        assert_eq!(
            state.hub.session.threads[0].approval_mode.as_deref(),
            Some("plan")
        );
    }

    #[test]
    fn hub_mode_command_rejects_an_unknown_mode() {
        let mut state = AppState::default();
        apply_hub_agent_threads(&mut state, vec![sample_thread("sess-1", Some("ask"))]);
        dispatch_hub_command(&mut state, "/mode sideways");
        assert_eq!(state.hub.session.approval_mode, ApprovalModeDto::Ask);
        assert!(state.hub.error.is_some());
    }

    #[test]
    fn hub_commands_that_need_a_thread_report_an_error() {
        let mut state = AppState::default();
        dispatch_hub_command(&mut state, "/compact");
        assert!(
            state
                .hub
                .error
                .as_deref()
                .is_some_and(|e| e.contains("/compact"))
        );
        state.hub.error = None;
        dispatch_hub_command(&mut state, "/rewind");
        assert!(state.hub.error.is_some());
    }

    #[test]
    fn hub_command_prefix_matching_filters_the_list() {
        let matches = hub_command_matches("/co");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].0, "/compact");
        assert_eq!(hub_command_matches("").len(), HUB_COMMANDS.len());
    }

    #[test]
    fn opening_hub_settings_opens_the_dialog_not_the_tab() {
        let mut state = AppState::default();
        open_hub_config(&mut state, Some(HubSettingsSection::Appearance));
        assert!(matches!(
            state.modal,
            Some(crate::state::ActiveModal::HubSettings(
                HubSettingsSection::Appearance
            ))
        ));
    }

    #[test]
    fn workspace_wizard_steps_advance_and_go_back_in_order() {
        use super::HubWizardStep;

        assert_eq!(HubWizardStep::Identity.index(), 0);
        assert_eq!(HubWizardStep::Identity.next(), HubWizardStep::Directories);
        assert_eq!(
            HubWizardStep::Directories.next(),
            HubWizardStep::Orchestrator
        );
        assert_eq!(
            HubWizardStep::Orchestrator.next(),
            HubWizardStep::Orchestrator,
            "the last step does not advance past itself"
        );
        assert_eq!(HubWizardStep::Identity.previous(), HubWizardStep::Identity);
        assert_eq!(
            HubWizardStep::Orchestrator.previous(),
            HubWizardStep::Directories
        );
        assert_eq!(HubWizardStep::ALL.len(), 3);
    }

    #[test]
    fn workspace_wizard_blocks_step_one_until_name_and_path_are_set() {
        let mut form = super::HubWorkspaceForm::default();
        assert!(!form.can_advance(), "an empty step one cannot advance");
        form.name.replace_text("acme");
        assert!(!form.can_advance(), "the directory is still missing");
        form.path.replace_text("/work/acme");
        assert!(
            form.can_advance(),
            "the config directory is always <workspace>/.meerai, so it is never a field"
        );
    }

    #[test]
    fn reset_clears_the_wizard_but_keeps_the_chosen_provider() {
        let mut form = super::HubWorkspaceForm::default();
        form.name.replace_text("acme");
        form.orchestrator_prompt.replace_text("ship it");
        form.provider = Some("anthropic".to_string());
        form.model = Some("claude".to_string());
        form.step = super::HubWizardStep::Orchestrator;
        form.add_dir();

        form.reset();

        assert_eq!(form.step, super::HubWizardStep::Identity);
        assert!(form.name.text().is_empty());
        assert!(form.orchestrator_prompt.text().is_empty());
        assert!(form.dirs.is_empty());
        assert_eq!(form.provider.as_deref(), Some("anthropic"));
        assert_eq!(form.model.as_deref(), Some("claude"));
    }

    #[test]
    fn wizard_gate_is_silent_on_the_directories_step() {
        let mut form = super::HubWorkspaceForm {
            step: super::HubWizardStep::Directories,
            ..Default::default()
        };
        form.name.replace_text("acme");
        form.path.replace_text("/work/acme");
        assert!(
            form.can_advance(),
            "extra directories are optional, so the step never blocks"
        );
        form.add_dir();
        assert!(
            !form.can_advance() || form.dirs.len() == 1,
            "a blank staged row must not trap the operator on this step"
        );
    }

    #[test]
    fn wizard_gate_requires_instructions_before_create() {
        let mut form = super::HubWorkspaceForm {
            step: super::HubWizardStep::Orchestrator,
            ..Default::default()
        };
        assert!(
            !form.can_advance(),
            "Create stays disabled until the instructions are non-empty"
        );
        form.orchestrator_instructions.replace_text("   ");
        assert!(!form.can_advance(), "whitespace alone is not instructions");
        form.orchestrator_instructions
            .replace_text("# Mission\nShip it.");
        assert!(form.can_advance());
    }

    #[test]
    fn editing_orchestrator_or_worker_opens_hub_agent_modal() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/tmp/ws".to_owned());
        let mut orch = sample_agent("ag-orch", "ws-secretary", HubAgentRole::Orchestrator);
        orch.provider = Some("openai".to_owned());
        orch.model = Some("gpt-5".to_owned());
        orch.instructions = Some("Lead the workspace.".to_owned());

        open_edit_agent_form(&mut state, &orch);
        assert!(matches!(state.modal, Some(ActiveModal::HubAgentForm)));
        assert_eq!(
            state.hub.agent_form.editing_agent_id.as_deref(),
            Some("ag-orch")
        );
        assert_eq!(state.hub.agent_form.role, HubAgentRole::Orchestrator);
        assert_eq!(state.hub.agent_form.provider.as_deref(), Some("openai"));
        assert_eq!(state.hub.agent_form.model.text, "gpt-5");
        assert_eq!(
            state.hub.agent_form.instructions.text,
            "Lead the workspace."
        );

        let mut worker = sample_agent("ag-w1", "ws-integrator", HubAgentRole::Worker);
        worker.provider = Some("anthropic".to_owned());
        worker.model = Some("claude-sonnet-4".to_owned());
        worker.instructions = Some("Build MCP tools.".to_owned());

        open_edit_agent_form(&mut state, &worker);
        assert!(matches!(state.modal, Some(ActiveModal::HubAgentForm)));
        assert_eq!(
            state.hub.agent_form.editing_agent_id.as_deref(),
            Some("ag-w1")
        );
        assert_eq!(state.hub.agent_form.role, HubAgentRole::Worker);
        assert_eq!(state.hub.agent_form.provider.as_deref(), Some("anthropic"));
        assert_eq!(state.hub.agent_form.model.text, "claude-sonnet-4");
        assert_eq!(state.hub.agent_form.instructions.text, "Build MCP tools.");

        close_hub_agent_form(&mut state);
        assert!(state.modal.is_none());
        assert!(!state.hub.agent_form.open);
    }

    #[test]
    fn worker_template_application_and_missing_detection() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/tmp/acme".to_owned());
        let explorer = WorkerTemplateDto {
            id: "explorer".to_owned(),
            title: "Explorer".to_owned(),
            summary: "Read-only search".to_owned(),
            tool_profile: HubToolProfile::Readonly,
            approval_mode: "plan".to_owned(),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            instructions: "Inspect read-only.".to_owned(),
        };
        let integrator = WorkerTemplateDto {
            id: "integrator".to_owned(),
            title: "Integrator".to_owned(),
            summary: "Build MCP tools".to_owned(),
            tool_profile: HubToolProfile::Full,
            approval_mode: "ask".to_owned(),
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            instructions: "Build integrations.".to_owned(),
        };

        open_new_agent_form(&mut state);
        apply_worker_template_to_form(&mut state, &explorer);
        assert_eq!(state.hub.agent_form.name.text, "acme-explorer");
        assert_eq!(state.hub.agent_form.tool_profile, HubToolProfile::Readonly);
        assert_eq!(state.hub.agent_form.approval_mode, "plan");
        assert_eq!(state.hub.agent_form.instructions.text, "Inspect read-only.");

        let mut existing_worker = sample_agent("w-1", "acme-explorer", HubAgentRole::Worker);
        existing_worker.workspace = "/tmp/acme".to_owned();
        let existing = vec![existing_worker];
        let templates = [explorer, integrator];
        let missing = missing_starter_templates("/tmp/acme", &existing, &templates);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].id, "integrator");
    }

    #[test]
    fn agent_form_capabilities_roundtrip_and_permission_requests_count_in_badge() {
        let mut state = AppState::default();
        let mut worker = sample_agent("w-perm", "acme-integrator", HubAgentRole::Worker);
        worker.capabilities = Some(HubAgentCapabilities {
            mcp_servers: vec![HubMcpGrant {
                server: "github".into(),
                permission: HubPermissionLevel::Ask,
            }],
            working_dirs: vec![HubDirGrant {
                path: "/tmp/acme".into(),
                permission: HubDirAccess::ReadWrite,
            }],
            subagents: vec![HubSubagentGrant {
                agent_type: "explore".into(),
                permission: HubPermissionLevel::Allow,
            }],
            tools: vec![HubToolGrant {
                tool: "code-read_file".into(),
                permission: HubPermissionLevel::Allow,
            }],
            env_vars: Vec::new(),
            network: None,
        });

        open_edit_agent_form(&mut state, &worker);
        state.hub.agent_form.mcp_servers.push(HubMcpGrant {
            server: "   ".into(),
            permission: HubPermissionLevel::Allow,
        });
        let caps = state.hub.agent_form.capabilities().expect("capabilities");
        assert_eq!(caps.mcp_servers.len(), 1);
        assert_eq!(caps.mcp_servers[0].server, "github");
        assert_eq!(caps.working_dirs[0].permission, HubDirAccess::ReadWrite);
        assert_eq!(caps.subagents[0].agent_type, "explore");
        assert_eq!(caps.tools[0].tool, "code-read_file");

        apply_hub_permission_requests(
            &mut state,
            vec![
                HubPermissionRequestDto {
                    id: "pr-1".into(),
                    workspace: "/tmp/acme".into(),
                    worker_id: "w-perm".into(),
                    worker_name: "acme-integrator".into(),
                    session_id: None,
                    kind: meerai_web_protocol::hub::HubPermissionRequestKind::Mcp,
                    target: "linear".into(),
                    requested_level: "ask".into(),
                    reason: "need issues".into(),
                    status: HubPermissionRequestStatus::Escalated,
                    decision_note: None,
                    decided_by: None,
                    created_at_ms: 10,
                    updated_at_ms: 10,
                },
                HubPermissionRequestDto {
                    id: "pr-2".into(),
                    workspace: "/tmp/acme".into(),
                    worker_id: "w-perm".into(),
                    worker_name: "acme-integrator".into(),
                    session_id: None,
                    kind: meerai_web_protocol::hub::HubPermissionRequestKind::Tool,
                    target: "code-bash".into(),
                    requested_level: "ask".into(),
                    reason: "done".into(),
                    status: HubPermissionRequestStatus::Approved,
                    decision_note: None,
                    decided_by: Some("operator".into()),
                    created_at_ms: 5,
                    updated_at_ms: 5,
                },
            ],
        );
        assert_eq!(hub_badge_count(&state), 1);
    }

    #[test]
    fn orchestrator_and_worker_forms_keep_distinct_roles_and_custom_model_detection() {
        let mut state = AppState::default();
        state.hub.providers = Some(ProvidersResponse {
            default_provider: Some("anthropic".to_owned()),
            providers: vec![ProviderItemDto {
                id: "anthropic".to_owned(),
                display_name: "Anthropic".to_owned(),
                adapter: "anthropic".to_owned(),
                auth_kind: meerai_web_protocol::AuthKindDto::ApiKey,
                configured: true,
                status_badge: "configured".to_owned(),
                env_vars: Vec::new(),
                default_model: Some("claude-sonnet-4".to_owned()),
                base_url: None,
                is_custom: false,
            }],
            models: vec![meerai_web_protocol::ModelItemDto {
                id: "claude-sonnet-4".to_owned(),
                provider: "anthropic".to_owned(),
                display_name: "Claude Sonnet 4".to_owned(),
                context_window_tokens: None,
                max_output_tokens: None,
                supports_reasoning: true,
                supports_vision: true,
                supports_tools: true,
                is_custom: false,
            }],
            recent_models: Default::default(),
        });

        open_new_orchestrator_form(&mut state);
        assert_eq!(state.hub.agent_form.role, HubAgentRole::Orchestrator);
        assert_eq!(state.hub.agent_form.approval_mode, "auto");
        assert!(!state.hub.agent_form.custom_model_mode);

        open_new_worker_form(&mut state);
        assert_eq!(state.hub.agent_form.role, HubAgentRole::Worker);
        assert_eq!(state.hub.agent_form.approval_mode, "ask");

        let mut custom_worker = sample_agent("ag-custom", "custom-w", HubAgentRole::Worker);
        custom_worker.provider = Some("anthropic".to_owned());
        custom_worker.model = Some("claude-custom-experimental".to_owned());
        open_edit_agent_form(&mut state, &custom_worker);
        assert!(
            state.hub.agent_form.custom_model_mode,
            "unknown model ID must toggle custom_model_mode"
        );

        let mut old_orch = sample_agent("ag-orch", "orch", HubAgentRole::Orchestrator);
        old_orch.approval_mode = "ask".to_owned();
        old_orch.allowed_tools = Some(
            ORCHESTRATOR_DELEGATE_ONLY_TOOLS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        );
        open_edit_agent_form(&mut state, &old_orch);
        assert_eq!(
            state.hub.agent_form.approval_mode, "auto",
            "editing an orchestrator must normalize its approval mode to auto"
        );
        assert!(
            state.hub.agent_form.delegate_only,
            "delegate-only orchestrator allowlist must round-trip"
        );
    }

    #[test]
    fn capability_picker_filters_only_current_workspace_catalog() {
        let mut state = AppState::default();
        apply_workspace_catalog(
            &mut state,
            WorkspaceCatalogDto {
                workspace: "/ws/main".to_owned(),
                default_provider: None,
                default_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: None,
                cost_window: meerai_web_protocol::hub::HubCostWindow::Lifetime,
                network_policy: None,
                telegram: Default::default(),
                mcp_servers: vec![
                    WorkspaceMcpItemDto {
                        name: "github".to_owned(),
                        transport: WorkspaceMcpTransportKind::Http,
                        enabled: true,
                        read_only: false,
                        timeout_ms: 120_000,
                        source: ".meerai/mcp.json".to_owned(),
                        command: None,
                        args: Vec::new(),
                        env_keys: Vec::new(),
                        url: Some("https://mcp.example/github".to_owned()),
                        header_keys: Vec::new(),
                        auth_kind: WorkspaceMcpAuthKind::Oauth,
                        auth_header: None,
                        auth_env_keys: Vec::new(),
                        oauth_client_id: None,
                        oauth_scopes: Vec::new(),
                        oauth_authorization_url: None,
                        oauth_token_url: None,
                        auth_status: WorkspaceMcpAuthStatus::NeedsAuth,
                        auth_detail: Some("Sign in required".to_owned()),
                        tools: Vec::new(),
                    },
                    WorkspaceMcpItemDto {
                        name: "local-fs".to_owned(),
                        transport: WorkspaceMcpTransportKind::Stdio,
                        enabled: true,
                        read_only: true,
                        timeout_ms: 120_000,
                        source: ".mcp.json".to_owned(),
                        command: Some("npx".to_owned()),
                        args: Vec::new(),
                        env_keys: Vec::new(),
                        url: None,
                        header_keys: Vec::new(),
                        auth_kind: WorkspaceMcpAuthKind::None,
                        auth_header: None,
                        auth_env_keys: Vec::new(),
                        oauth_client_id: None,
                        oauth_scopes: Vec::new(),
                        oauth_authorization_url: None,
                        oauth_token_url: None,
                        auth_status: WorkspaceMcpAuthStatus::Ready,
                        auth_detail: None,
                        tools: Vec::new(),
                    },
                ],
                subagents: vec![WorkspaceSubagentItemDto {
                    id: "explore".to_owned(),
                    source: "built-in".to_owned(),
                    description: Some("Fast codebase explorer".to_owned()),
                    model: None,
                    prompt: None,
                    read_only: true,
                    enabled: true,
                    builtin: true,
                    editable: false,
                }],
                tools: vec![WorkspaceToolItemDto {
                    name: "custom-lint".to_owned(),
                    id: "lint".to_owned(),
                    category: meerai_web_protocol::hub::WorkspaceToolCategory::Custom,
                    effect: WorkspaceToolEffect::Read,
                    description: "Run project linter".to_owned(),
                    enabled: true,
                    command: Some("npm".to_owned()),
                    args: vec!["run".into(), "lint".into()],
                    timeout_ms: Some(30_000),
                }],
                env_vars: Vec::new(),
                external_dirs: vec![HubWorkspaceDirDto {
                    path: "/tmp/scratch-scripts".to_owned(),
                    permission: HubDirPermissionDto::Edit,
                }],
                warnings: Vec::new(),
            },
        );

        let catalog = state.hub.workspace_catalog.as_ref().expect("catalog");
        assert_eq!(filter_catalog_mcps(catalog, "git").len(), 1);
        assert_eq!(filter_catalog_subagents(catalog, "exp").len(), 1);
        assert_eq!(filter_catalog_tools(catalog, "lint").len(), 1);
        assert_eq!(filter_catalog_external_dirs(catalog, "scratch").len(), 1);

        let mcp_item = catalog.mcp_servers[0].clone();
        start_mcp_auth_panel(&mut state, &mcp_item);
        assert_eq!(
            state
                .hub
                .settings
                .mcp_auth
                .as_ref()
                .map(|a| a.server_name.as_str()),
            Some("github")
        );

        // Switching workspaces clears stale catalog & auth panels.
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        select_hub_workspace(&mut state, "/ws/other".to_owned());
        assert!(state.hub.workspace_catalog.is_none());
        assert!(state.hub.settings.mcp_auth.is_none());
    }

    #[test]
    fn dir_browser_routes_selection_to_all_targets_and_fills_workspace_name() {
        let mut state = AppState::default();

        open_dir_browser(&mut state, HubDirPickerTarget::WorkspaceRoot, String::new());
        apply_dir_listing(
            &mut state,
            BrowseDirectoriesResponse {
                current_path: "/repos/acme".to_owned(),
                parent_path: Some("/repos".to_owned()),
                home_path: Some("/Users/dev".to_owned()),
                entries: vec![DirectoryEntryDto {
                    name: "api".to_owned(),
                    path: "/repos/acme/api".to_owned(),
                }],
            },
        );
        select_dir_browser_path(&mut state, "/repos/acme/api".to_owned());
        assert!(state.hub.dir_browser.is_none());
        assert_eq!(state.hub.workspace_form.path.text(), "/repos/acme/api");
        assert_eq!(state.hub.workspace_form.name.text(), "api");

        state.hub.workspace_form.add_dir();
        open_dir_browser(
            &mut state,
            HubDirPickerTarget::WizardExternalDir(0),
            String::new(),
        );
        select_dir_browser_path(&mut state, "/tmp/worker-scratch".to_owned());
        assert_eq!(
            state.hub.workspace_form.dirs[0].path.text(),
            "/tmp/worker-scratch"
        );

        open_dir_browser(
            &mut state,
            HubDirPickerTarget::SettingsExternalDir,
            String::new(),
        );
        select_dir_browser_path(&mut state, "/var/data/worker".to_owned());
        assert_eq!(state.hub.settings.dir_path_input.text(), "/var/data/worker");

        open_dir_browser(
            &mut state,
            HubDirPickerTarget::CrossWorkspaceLinkFrom,
            String::new(),
        );
        select_dir_browser_path(&mut state, "/repos/source".to_owned());
        assert_eq!(state.hub.link_form.from_workspace, "/repos/source");

        open_dir_browser(
            &mut state,
            HubDirPickerTarget::CrossWorkspaceLinkTo,
            String::new(),
        );
        select_dir_browser_path(&mut state, "/repos/target".to_owned());
        assert_eq!(state.hub.link_form.to_workspace.text(), "/repos/target");
    }

    #[test]
    fn workspace_models_form_syncs_from_catalog_and_clears_on_switch() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        apply_hub_workspaces(
            &mut state,
            vec![WorkspaceOverviewDto {
                workspace: "/ws/main".to_owned(),
                default_provider: None,
                default_model: None,
                default_effort: None,
                default_temperature: None,
                orchestrator: None,
                worker_count: 0,
                running_runs: 0,
                failed_runs: 0,
                discovery: WorkspaceDiscoveryDto {
                    workspace: "/ws/main".to_owned(),
                    has_agents_md: false,
                    has_instructions_md: false,
                    has_settings_yml: false,
                    has_config_jsonc: false,
                    agent_definitions: Vec::new(),
                    skills: Vec::new(),
                    crons_trust: TrustState::Absent,
                    mcp_trust: TrustState::Absent,
                    hooks_trust: TrustState::Absent,
                    tools_trust: TrustState::Absent,
                    telegram_trust: TrustState::Absent,
                    hub_yml_trust: TrustState::Absent,
                    warnings: Vec::new(),
                },
            }],
        );
        apply_workspace_catalog(
            &mut state,
            WorkspaceCatalogDto {
                workspace: "/ws/main".to_owned(),
                default_provider: Some("anthropic".to_owned()),
                default_model: Some("claude-custom-x".to_owned()),
                default_effort: Some("high".to_owned()),
                default_temperature: Some(0.35),
                max_cost_usd: None,
                cost_window: meerai_web_protocol::hub::HubCostWindow::Lifetime,
                network_policy: None,
                telegram: Default::default(),
                mcp_servers: Vec::new(),
                subagents: Vec::new(),
                tools: Vec::new(),
                env_vars: Vec::new(),
                external_dirs: Vec::new(),
                warnings: Vec::new(),
            },
        );
        assert_eq!(
            state.hub.settings.models_form.default_provider.as_deref(),
            Some("anthropic")
        );
        assert_eq!(
            state.hub.settings.models_form.default_model,
            "claude-custom-x"
        );
        assert_eq!(
            state.hub.settings.models_form.default_effort.as_deref(),
            Some("high")
        );
        assert_eq!(
            state.hub.settings.models_form.default_temperature.text,
            "0.35"
        );
        assert_eq!(
            state.hub.workspaces[0].default_provider.as_deref(),
            Some("anthropic")
        );
        assert_eq!(
            state.hub.workspaces[0].default_model.as_deref(),
            Some("claude-custom-x")
        );
        assert_eq!(
            state.hub.workspaces[0].default_effort.as_deref(),
            Some("high")
        );
        assert_eq!(state.hub.workspaces[0].default_temperature, Some(0.35));

        state
            .hub
            .settings
            .agent_custom_models
            .insert("ag-1".to_owned());
        select_hub_workspace(&mut state, "/ws/other".to_owned());
        assert!(state.hub.settings.models_form.default_provider.is_none());
        assert!(state.hub.settings.models_form.default_model.is_empty());
        assert!(state.hub.settings.models_form.default_effort.is_none());
        assert!(
            state
                .hub
                .settings
                .models_form
                .default_temperature
                .text
                .is_empty()
        );
        assert!(state.hub.settings.agent_custom_models.is_empty());
    }

    fn test_agent(id: &str, workspace: &str, role: HubAgentRole) -> HubAgentDto {
        let mut agent = sample_agent(id, id, role);
        agent.workspace = workspace.to_owned();
        agent.provider = None;
        agent.model = None;
        agent.approval_mode = "auto".to_owned();
        agent
    }

    fn test_run(
        id: &str,
        agent_id: &str,
        session_id: &str,
        state: HubRunState,
        started_at_ms: u64,
    ) -> HubRunDto {
        HubRunDto {
            id: id.to_owned(),
            agent_id: agent_id.to_owned(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            session_id: session_id.to_owned(),
            prompt: "work on task".to_owned(),
            origin: HubRunOrigin::Manual,
            state,
            parked_reason: None,
            started_at_ms,
            ended_at_ms: Some(started_at_ms + 10),
            last_event_at_ms: Some(started_at_ms + 10),
            est_cost_usd: None,
            error: Some("interrupted by hub restart".to_owned()),
        }
    }

    #[test]
    fn opens_recovery_modal_once_for_broken_orchestrator_run_regardless_of_load_order() {
        let mut state = AppState::default();
        let _ = set_app_mode(&mut state, AppMode::Hub, None);
        state.hub.selected_workspace = Some("/ws/main".to_owned());

        apply_hub_runs(
            &mut state,
            vec![test_run(
                "run-1",
                "orch-1",
                "ses-1",
                HubRunState::Interrupted,
                200,
            )],
        );
        assert!(state.modal.is_none());

        apply_hub_agents(
            &mut state,
            vec![test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator)],
        );
        assert!(matches!(
            state.modal,
            Some(ActiveModal::HubSessionRecovery(ref modal))
                if modal.run_id == "run-1" && modal.session_id == "ses-1"
        ));

        close_hub_session_recovery(&mut state);
        assert!(state.modal.is_none());

        apply_hub_runs(
            &mut state,
            vec![test_run(
                "run-1",
                "orch-1",
                "ses-1",
                HubRunState::Interrupted,
                200,
            )],
        );
        assert!(state.modal.is_none());
    }

    #[test]
    fn opens_resume_modal_once_for_idle_done_orchestrator_and_skips_active_or_worker_runs() {
        let mut state = AppState::default();
        let _ = set_app_mode(&mut state, AppMode::Hub, None);
        state.hub.selected_workspace = Some("/ws/main".to_owned());

        apply_hub_agents(
            &mut state,
            vec![
                test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator),
                test_agent("worker-1", "/ws/main", HubAgentRole::Worker),
            ],
        );
        apply_hub_runs(
            &mut state,
            vec![
                test_run(
                    "run-orch-running",
                    "orch-1",
                    "ses-o",
                    HubRunState::Running,
                    300,
                ),
                test_run(
                    "run-worker-broken",
                    "worker-1",
                    "ses-w",
                    HubRunState::Failed,
                    400,
                ),
            ],
        );
        assert!(state.modal.is_none());

        apply_hub_runs(
            &mut state,
            vec![test_run(
                "run-orch-done",
                "orch-1",
                "ses-o",
                HubRunState::Done,
                500,
            )],
        );
        assert!(latest_broken_orchestrator_run(&state.hub).is_none());
        assert!(matches!(
            state.modal,
            Some(ActiveModal::HubSessionRecovery(ref modal))
                if modal.run_id == "run-orch-done" && modal.run_state == HubRunState::Done
        ));

        close_hub_session_recovery(&mut state);
        assert!(state.modal.is_none());

        apply_hub_sse_event(
            &mut state,
            HubSseEvent::RunUpdated {
                run: test_run("run-orch-done-2", "orch-1", "ses-o", HubRunState::Done, 600),
            },
        );
        apply_hub_runs(
            &mut state,
            vec![test_run(
                "run-orch-done-2",
                "orch-1",
                "ses-o",
                HubRunState::Done,
                600,
            )],
        );
        assert!(state.modal.is_none());
    }

    #[test]
    fn start_new_hub_orchestrator_session_closes_modal_and_blocks_thread_reselect() {
        let mut state = AppState::default();
        let _ = set_app_mode(&mut state, AppMode::Hub, None);
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.session.session_id = Some("ses-old".to_owned());

        apply_hub_agents(
            &mut state,
            vec![test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator)],
        );
        apply_hub_runs(
            &mut state,
            vec![test_run(
                "run-broken",
                "orch-1",
                "ses-old",
                HubRunState::Failed,
                200,
            )],
        );
        assert!(matches!(
            state.modal,
            Some(ActiveModal::HubSessionRecovery(_))
        ));

        start_new_hub_orchestrator_session(&mut state);
        assert!(state.modal.is_none());
        assert!(state.hub.session.session_id.is_none());
        assert!(state.hub.session.pending_new_thread);

        let selected = apply_hub_agent_threads(
            &mut state,
            vec![HubThreadSummaryDto {
                session_id: "ses-old".to_owned(),
                agent_id: "orch-1".to_owned(),
                external_thread_key: None,
                title: Some("Broken".to_owned()),
                provider: None,
                model: None,
                approval_mode: None,
                created_at_ms: 100,
                updated_at_ms: 100,
                ..Default::default()
            }],
        );
        assert!(selected.is_none());
        assert!(state.hub.session.session_id.is_none());
    }

    #[test]
    fn agent_model_badge_resolves_overrides_and_inherited_workspace_defaults() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.workspaces = vec![WorkspaceOverviewDto {
            workspace: "/ws/main".to_owned(),
            default_provider: Some("anthropic".to_owned()),
            default_model: Some("claude-sonnet-4".to_owned()),
            default_effort: None,
            default_temperature: None,
            orchestrator: None,
            worker_count: 0,
            running_runs: 0,
            failed_runs: 0,
            discovery: WorkspaceDiscoveryDto {
                workspace: "/ws/main".to_owned(),
                has_agents_md: false,
                has_instructions_md: false,
                has_settings_yml: false,
                has_config_jsonc: false,
                agent_definitions: Vec::new(),
                skills: Vec::new(),
                crons_trust: TrustState::Absent,
                mcp_trust: TrustState::Absent,
                hooks_trust: TrustState::Absent,
                tools_trust: TrustState::Absent,
                telegram_trust: TrustState::Absent,
                hub_yml_trust: TrustState::Absent,
                warnings: Vec::new(),
            },
        }];

        let mut inherited_worker = test_agent("w-inh", "/ws/main", HubAgentRole::Worker);
        assert_eq!(
            agent_model_badge(&inherited_worker, &state.hub),
            "anthropic / claude-sonnet-4 (inherited)"
        );

        inherited_worker.provider = Some("openai".to_owned());
        inherited_worker.model = Some("gpt-5".to_owned());
        assert_eq!(
            agent_model_badge(&inherited_worker, &state.hub),
            "openai / gpt-5"
        );

        let orch = test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator);
        assert_eq!(
            agent_model_badge(&orch, &state.hub),
            "anthropic / claude-sonnet-4"
        );
    }

    #[test]
    fn parse_optional_temperature_validates_bounds() {
        assert_eq!(parse_optional_temperature(""), Ok(None));
        assert_eq!(parse_optional_temperature("  "), Ok(None));
        assert_eq!(parse_optional_temperature("0.25"), Ok(Some(0.25)));
        assert_eq!(parse_optional_temperature("2.0"), Ok(Some(2.0)));
        assert!(parse_optional_temperature("-0.1").is_err());
        assert!(parse_optional_temperature("2.5").is_err());
        assert!(parse_optional_temperature("abc").is_err());
    }

    #[test]
    fn agent_sampling_summary_inherits_workspace_defaults() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.workspaces = vec![WorkspaceOverviewDto {
            workspace: "/ws/main".to_owned(),
            default_provider: None,
            default_model: None,
            default_effort: Some("high".to_owned()),
            default_temperature: Some(0.3),
            orchestrator: None,
            worker_count: 0,
            running_runs: 0,
            failed_runs: 0,
            discovery: WorkspaceDiscoveryDto {
                workspace: "/ws/main".to_owned(),
                has_agents_md: false,
                has_instructions_md: false,
                has_settings_yml: false,
                has_config_jsonc: false,
                agent_definitions: Vec::new(),
                skills: Vec::new(),
                crons_trust: TrustState::Absent,
                mcp_trust: TrustState::Absent,
                hooks_trust: TrustState::Absent,
                tools_trust: TrustState::Absent,
                telegram_trust: TrustState::Absent,
                hub_yml_trust: TrustState::Absent,
                warnings: Vec::new(),
            },
        }];

        let mut worker = test_agent("w-1", "/ws/main", HubAgentRole::Worker);
        assert_eq!(
            agent_sampling_summary(&worker, &state.hub),
            "effort: high (ws) · temp: 0.3 (ws)"
        );

        worker.effort = Some("low".to_owned());
        worker.temperature = Some(0.1);
        assert_eq!(
            agent_sampling_summary(&worker, &state.hub),
            "effort: low · temp: 0.1"
        );
    }

    #[test]
    fn open_hub_confirm_opens_modal_and_close_clears_it() {
        let mut state = AppState::default();
        open_hub_confirm(
            &mut state,
            HubConfirmAction::DeleteAgent {
                id: "ag-1".to_owned(),
                name: "builder".to_owned(),
                role: HubAgentRole::Worker,
            },
        );
        assert!(matches!(
            state.modal,
            Some(ActiveModal::HubConfirm(
                HubConfirmAction::DeleteAgent { .. }
            ))
        ));
        close_hub_confirm(&mut state);
        assert!(state.modal.is_none());
    }

    #[test]
    fn agent_updated_sse_syncs_workspace_orchestrator_threads_and_session() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.workspaces = vec![WorkspaceOverviewDto {
            workspace: "/ws/main".to_owned(),
            default_provider: None,
            default_model: None,
            default_effort: None,
            default_temperature: None,
            orchestrator: None,
            worker_count: 0,
            running_runs: 0,
            failed_runs: 0,
            discovery: WorkspaceDiscoveryDto {
                workspace: "/ws/main".to_owned(),
                has_agents_md: false,
                has_instructions_md: false,
                has_settings_yml: false,
                has_config_jsonc: false,
                agent_definitions: Vec::new(),
                skills: Vec::new(),
                crons_trust: TrustState::Absent,
                mcp_trust: TrustState::Absent,
                hooks_trust: TrustState::Absent,
                tools_trust: TrustState::Absent,
                telegram_trust: TrustState::Absent,
                hub_yml_trust: TrustState::Absent,
                warnings: Vec::new(),
            },
        }];
        state.hub.session.threads = vec![HubThreadSummaryDto {
            session_id: "ses-1".to_owned(),
            agent_id: "orch-1".to_owned(),
            external_thread_key: None,
            title: Some("Main".to_owned()),
            provider: None,
            model: None,
            approval_mode: None,
            created_at_ms: 100,
            updated_at_ms: 100,
            ..Default::default()
        }];

        let mut updated_orch = test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator);
        updated_orch.provider = Some("openai".to_owned());
        updated_orch.model = Some("gpt-5".to_owned());

        let action = apply_hub_sse_event(
            &mut state,
            HubSseEvent::AgentUpdated {
                agent: updated_orch,
            },
        );
        assert_eq!(action, HubSseAction::None);
        assert_eq!(state.hub.session.provider, "openai");
        assert_eq!(state.hub.session.model, "gpt-5");
        assert_eq!(
            state.hub.session.threads[0].provider.as_deref(),
            Some("openai")
        );
        assert_eq!(state.hub.session.threads[0].model.as_deref(), Some("gpt-5"));
        assert_eq!(
            state.hub.workspaces[0]
                .orchestrator
                .as_ref()
                .and_then(|o| o.model.as_deref()),
            Some("gpt-5")
        );
    }

    #[test]
    fn hub_session_tabs_include_threads_status_draft_and_inspected_runs() {
        let mut state = AppState::default();
        assert!(hub_session_tabs(&state.hub).is_empty());

        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.tab = HubTab::Chat;
        state.hub.agents = vec![
            test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator),
            test_agent("worker-1", "/ws/main", HubAgentRole::Worker),
        ];
        state.hub.session.threads = vec![
            HubThreadSummaryDto {
                title: None,
                ..sample_thread("ses-1", None)
            },
            HubThreadSummaryDto {
                title: Some("Fix login bug".to_owned()),
                ..sample_thread("ses-2", None)
            },
        ];
        state.hub.runs = vec![test_run(
            "run-2",
            "orch-1",
            "ses-2",
            HubRunState::Running,
            100,
        )];
        state.hub.session.session_id = Some("ses-1".to_owned());

        let tabs = hub_session_tabs(&state.hub);
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].title, "Session 1");
        assert!(tabs[0].active);
        assert_eq!(tabs[0].status_class, "idle");
        assert_eq!(tabs[1].title, "Fix login bug");
        assert!(!tabs[1].active);
        assert_eq!(tabs[1].status_class, "running");

        start_new_hub_orchestrator_session(&mut state);
        let with_draft = hub_session_tabs(&state.hub);
        assert_eq!(with_draft.len(), 3);
        assert!(with_draft[2].is_draft);
        assert!(with_draft[2].active);
        assert!(!with_draft[0].active);

        open_hub_session(&mut state, "ses-2".to_owned());
        assert!(!state.hub.session.pending_new_thread);
        let after_open = hub_session_tabs(&state.hub);
        assert_eq!(after_open.len(), 2);
        assert!(after_open[1].active);

        state.hub.runs.push(test_run(
            "run-w",
            "worker-1",
            "ses-worker",
            HubRunState::Done,
            200,
        ));
        open_hub_session(&mut state, "ses-worker".to_owned());
        let with_worker_open = hub_session_tabs(&state.hub);
        assert_eq!(with_worker_open.len(), 2);
        assert!(with_worker_open.iter().all(|t| !t.active));
        assert!(
            with_worker_open
                .iter()
                .all(|t| t.id.as_deref() != Some("ses-worker"))
        );

        state.hub.runs.push(test_run(
            "run-o-new",
            "orch-1",
            "ses-orch-new",
            HubRunState::Running,
            250,
        ));
        open_hub_session(&mut state, "ses-orch-new".to_owned());
        let with_orch_unlisted = hub_session_tabs(&state.hub);
        assert_eq!(with_orch_unlisted.len(), 3);
        assert_eq!(with_orch_unlisted[2].id.as_deref(), Some("ses-orch-new"));
        assert!(with_orch_unlisted[2].active);
    }

    #[test]
    fn start_new_hub_orchestrator_session_uses_workspace_default_instead_of_previous_thread_model()
    {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.workspaces = vec![WorkspaceOverviewDto {
            workspace: "/ws/main".to_owned(),
            default_provider: Some("gemini".to_owned()),
            default_model: Some("gemini-hydrogen".to_owned()),
            default_effort: Some("high".to_owned()),
            default_temperature: Some(0.4),
            orchestrator: None,
            worker_count: 0,
            running_runs: 0,
            failed_runs: 0,
            discovery: WorkspaceDiscoveryDto {
                workspace: "/ws/main".to_owned(),
                has_agents_md: false,
                has_instructions_md: false,
                has_settings_yml: false,
                has_config_jsonc: false,
                agent_definitions: Vec::new(),
                skills: Vec::new(),
                crons_trust: TrustState::Absent,
                mcp_trust: TrustState::Absent,
                hooks_trust: TrustState::Absent,
                tools_trust: TrustState::Absent,
                telegram_trust: TrustState::Absent,
                hub_yml_trust: TrustState::Absent,
                warnings: Vec::new(),
            },
        }];
        state.hub.agents = vec![test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator)];
        apply_hub_agent_threads(
            &mut state,
            vec![HubThreadSummaryDto {
                session_id: "ses-old".to_owned(),
                agent_id: "orch-1".to_owned(),
                external_thread_key: None,
                title: Some("Old session".to_owned()),
                provider: Some("gemini".to_owned()),
                model: Some("gemini-neon".to_owned()),
                approval_mode: Some("auto".to_owned()),
                created_at_ms: 1,
                updated_at_ms: 1,
                ..Default::default()
            }],
        );
        assert_eq!(state.hub.session.provider, "gemini");
        assert_eq!(state.hub.session.model, "gemini-neon");

        start_new_hub_orchestrator_session(&mut state);

        assert!(state.hub.session.session_id.is_none());
        assert!(state.hub.session.pending_new_thread);
        assert_eq!(state.hub.session.provider, "gemini");
        assert_eq!(state.hub.session.model, "gemini-hydrogen");
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
        assert_eq!(state.hub.session.temperature, Some(0.4));
    }

    #[test]
    fn workspace_default_updates_refresh_draft_session_even_after_agent_sse_order() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.workspaces = vec![WorkspaceOverviewDto {
            workspace: "/ws/main".to_owned(),
            default_provider: Some("gemini".to_owned()),
            default_model: Some("gemini-neon".to_owned()),
            default_effort: None,
            default_temperature: None,
            orchestrator: None,
            worker_count: 0,
            running_runs: 0,
            failed_runs: 0,
            discovery: WorkspaceDiscoveryDto {
                workspace: "/ws/main".to_owned(),
                has_agents_md: false,
                has_instructions_md: false,
                has_settings_yml: false,
                has_config_jsonc: false,
                agent_definitions: Vec::new(),
                skills: Vec::new(),
                crons_trust: TrustState::Absent,
                mcp_trust: TrustState::Absent,
                hooks_trust: TrustState::Absent,
                tools_trust: TrustState::Absent,
                telegram_trust: TrustState::Absent,
                hub_yml_trust: TrustState::Absent,
                warnings: Vec::new(),
            },
        }];
        state.hub.agents = vec![test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator)];
        start_new_hub_orchestrator_session(&mut state);
        assert_eq!(state.hub.session.provider, "gemini");
        assert_eq!(state.hub.session.model, "gemini-neon");

        let mut updated_orch = test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator);
        updated_orch.provider = None;
        updated_orch.model = None;
        apply_hub_sse_event(
            &mut state,
            HubSseEvent::AgentUpdated {
                agent: updated_orch,
            },
        );
        assert_eq!(state.hub.session.model, "gemini-neon");

        let version_before = state.hub.session.version;
        apply_workspace_catalog(
            &mut state,
            WorkspaceCatalogDto {
                workspace: "/ws/main".to_owned(),
                default_provider: Some("gemini".to_owned()),
                default_model: Some("gemini-hydrogen".to_owned()),
                default_effort: Some("high".to_owned()),
                default_temperature: Some(0.3),
                max_cost_usd: None,
                cost_window: meerai_web_protocol::hub::HubCostWindow::Lifetime,
                network_policy: None,
                telegram: Default::default(),
                mcp_servers: Vec::new(),
                subagents: Vec::new(),
                tools: Vec::new(),
                env_vars: Vec::new(),
                external_dirs: Vec::new(),
                warnings: Vec::new(),
            },
        );

        assert_eq!(state.hub.session.provider, "gemini");
        assert_eq!(state.hub.session.model, "gemini-hydrogen");
        assert_eq!(state.hub.session.effort, Some(EffortDto::High));
        assert_eq!(state.hub.session.temperature, Some(0.3));
        assert!(state.hub.session.version > version_before);
    }

    #[test]
    fn workspace_budget_and_telegram_forms_sync_and_clear_on_switch() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        apply_workspace_catalog(
            &mut state,
            WorkspaceCatalogDto {
                workspace: "/ws/main".to_owned(),
                default_provider: None,
                default_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: Some(42.5),
                cost_window: meerai_web_protocol::hub::HubCostWindow::Daily,
                network_policy: None,
                telegram: meerai_web_protocol::hub::WorkspaceTelegramStatusDto {
                    configured: true,
                    enabled: true,
                    trust_state: TrustState::Trusted,
                    token_stored: true,
                    token_env: Some("TG_TOKEN".to_owned()),
                    chat_id: -10012345,
                    allowed_user_ids: vec![111, 222],
                    api_base_url: None,
                    notify_approvals: true,
                    notify_permissions: true,
                    notify_questions: true,
                    notify_failures: true,
                    notify_completions: true,
                    allow_chat: true,
                    poll_timeout_secs: 30,
                    connected: true,
                    bot_username: Some("my_hub_bot".to_owned()),
                    last_error: None,
                    last_poll_at_ms: Some(999),
                },
                mcp_servers: Vec::new(),
                subagents: Vec::new(),
                tools: Vec::new(),
                env_vars: Vec::new(),
                external_dirs: Vec::new(),
                warnings: Vec::new(),
            },
        );
        assert_eq!(state.hub.settings.budget_form.max_cost_usd.text, "42.50");
        assert_eq!(
            state.hub.settings.budget_form.cost_window,
            meerai_web_protocol::hub::HubCostWindow::Daily
        );
        assert!(state.hub.settings.telegram_form.enabled);
        assert_eq!(state.hub.settings.telegram_form.chat_id.text, "-10012345");
        assert_eq!(
            state.hub.settings.telegram_form.allowed_user_ids.text,
            "111, 222"
        );
        assert_eq!(state.hub.settings.telegram_form.token_env.text, "TG_TOKEN");
        assert_eq!(
            state.hub.settings.telegram_form.poll_timeout_secs.text,
            "30"
        );
        assert!(state.hub.settings.telegram_form.notify_completions);

        select_hub_workspace(&mut state, "/ws/other".to_owned());
        assert!(state.hub.settings.budget_form.max_cost_usd.text.is_empty());
        assert!(!state.hub.settings.telegram_form.enabled);
        assert!(state.hub.settings.telegram_form.chat_id.text.is_empty());
    }

    #[test]
    fn trust_review_opens_once_per_workspace_and_notifications_dismiss_cleanly() {
        use meerai_web_protocol::hub::{HubNotificationDto, HubRunState};

        let mut state = AppState {
            app_mode: AppMode::Hub,
            ..AppState::default()
        };
        apply_hub_workspaces(
            &mut state,
            vec![WorkspaceOverviewDto {
                workspace: "/ws/existing".to_owned(),
                default_provider: None,
                default_model: None,
                default_effort: None,
                default_temperature: None,
                orchestrator: None,
                worker_count: 0,
                running_runs: 0,
                failed_runs: 0,
                discovery: WorkspaceDiscoveryDto {
                    workspace: "/ws/existing".to_owned(),
                    has_agents_md: false,
                    has_instructions_md: false,
                    has_settings_yml: false,
                    has_config_jsonc: true,
                    agent_definitions: Vec::new(),
                    skills: Vec::new(),
                    crons_trust: TrustState::NeedsTrust,
                    mcp_trust: TrustState::Absent,
                    hooks_trust: TrustState::Absent,
                    tools_trust: TrustState::Absent,
                    telegram_trust: TrustState::Absent,
                    hub_yml_trust: TrustState::Absent,
                    warnings: Vec::new(),
                },
            }],
        );
        assert!(matches!(
            state.modal,
            Some(ActiveModal::HubTrustReview { ref workspace }) if workspace == "/ws/existing"
        ));

        close_hub_trust_review(&mut state);
        assert!(state.modal.is_none());

        // Refreshing workspaces must not re-open the dialog once reviewed.
        let cached_workspaces = state.hub.workspaces.clone();
        apply_hub_workspaces(&mut state, cached_workspaces);
        assert!(state.modal.is_none());

        apply_hub_notifications(
            &mut state,
            vec![
                HubNotificationDto {
                    id: "n-1".to_owned(),
                    workspace: "/ws/existing".to_owned(),
                    agent_id: "ag-1".to_owned(),
                    agent_name: "worker".to_owned(),
                    run_id: "run-1".to_owned(),
                    state: HubRunState::Done,
                    est_cost_usd: None,
                    summary: "done".to_owned(),
                    created_at_ms: 100,
                    acknowledged: false,
                },
                HubNotificationDto {
                    id: "n-2".to_owned(),
                    workspace: "/ws/existing".to_owned(),
                    agent_id: "ag-1".to_owned(),
                    agent_name: "worker".to_owned(),
                    run_id: "run-2".to_owned(),
                    state: HubRunState::Done,
                    est_cost_usd: None,
                    summary: "done 2".to_owned(),
                    created_at_ms: 200,
                    acknowledged: false,
                },
            ],
        );
        apply_hub_sse_event(
            &mut state,
            HubSseEvent::NotificationAcked {
                id: "n-1".to_owned(),
            },
        );
        assert!(
            state
                .hub
                .notifications
                .iter()
                .find(|n| n.id == "n-1")
                .unwrap()
                .acknowledged
        );
        assert_eq!(state.hub.notifications[0].id, "n-2");
        assert_eq!(state.hub.notifications[1].id, "n-1");

        // Adding an older notification keeps newest-to-oldest order.
        apply_hub_sse_event(
            &mut state,
            HubSseEvent::NotificationAdded {
                notification: HubNotificationDto {
                    id: "n-0".to_owned(),
                    workspace: "/ws/existing".to_owned(),
                    agent_id: "ag-1".to_owned(),
                    agent_name: "worker".to_owned(),
                    run_id: "run-0".to_owned(),
                    state: HubRunState::Done,
                    est_cost_usd: None,
                    summary: "oldest".to_owned(),
                    created_at_ms: 50,
                    acknowledged: false,
                },
            },
        );
        assert_eq!(
            state
                .hub
                .notifications
                .iter()
                .map(|n| n.id.as_str())
                .collect::<Vec<_>>(),
            vec!["n-2", "n-1", "n-0"]
        );

        apply_hub_sse_event(
            &mut state,
            HubSseEvent::NotificationsAcked {
                workspace: Some("/ws/existing".to_owned()),
            },
        );
        assert_eq!(state.hub.notifications.len(), 3);
        assert!(state.hub.notifications.iter().all(|n| n.acknowledged));

        apply_hub_sse_event(
            &mut state,
            HubSseEvent::NotificationDismissed {
                id: "n-0".to_owned(),
            },
        );
        assert_eq!(state.hub.notifications.len(), 2);

        apply_hub_sse_event(
            &mut state,
            HubSseEvent::NotificationsCleared {
                workspace: Some("/ws/existing".to_owned()),
                only_acknowledged: true,
            },
        );
        assert!(state.hub.notifications.is_empty());
    }

    #[test]
    fn worker_mcp_ceiling_notice_explains_clamping_conditions() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        let mut orch = test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator);
        state.hub.agents = vec![orch.clone()];
        state.hub.agent_form.role = HubAgentRole::Worker;
        state.hub.agent_form.approval_mode = "auto".to_owned();
        state.hub.agent_form.tool_profile = HubToolProfile::Full;
        state.hub.agent_form.mcp_servers = vec![HubMcpGrant {
            server: "browse".to_owned(),
            permission: HubPermissionLevel::Allow,
        }];

        assert!(worker_mcp_ceiling_notice(&state.hub).is_none());

        state.hub.agent_form.tool_profile = HubToolProfile::Readonly;
        assert!(
            worker_mcp_ceiling_notice(&state.hub)
                .unwrap()
                .contains("Plan or Tool profile is Read-only")
        );

        state.hub.agent_form.tool_profile = HubToolProfile::Full;
        orch.capabilities = Some(HubAgentCapabilities {
            mcp_servers: vec![HubMcpGrant {
                server: "github".to_owned(),
                permission: HubPermissionLevel::Ask,
            }],
            ..Default::default()
        });
        state.hub.agents = vec![orch];
        let msg = worker_mcp_ceiling_notice(&state.hub).unwrap();
        assert!(msg.contains("browse: deny"), "got {msg}");
    }

    #[test]
    fn workspace_requests_filter_by_selected_workspace_and_open_permission_status() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/a".to_owned());
        state.hub.inbox = vec![
            InboxItemDto {
                kind: meerai_web_protocol::hub::InboxItemKind::Approval,
                workspace: "/ws/b".to_owned(),
                agent_id: "w-b".to_owned(),
                agent_name: "worker-b".to_owned(),
                session_id: "s-b".to_owned(),
                run_id: None,
                request_id: "req-b".to_owned(),
                created_at_ms: 200,
                stale: false,
                interrupted: false,
                approval_kind: None,
                preview: None,
                questions: None,
            },
            InboxItemDto {
                kind: meerai_web_protocol::hub::InboxItemKind::Question,
                workspace: "/ws/a".to_owned(),
                agent_id: "w-a".to_owned(),
                agent_name: "worker-a".to_owned(),
                session_id: "s-a".to_owned(),
                run_id: None,
                request_id: "req-a".to_owned(),
                created_at_ms: 100,
                stale: false,
                interrupted: false,
                approval_kind: None,
                preview: None,
                questions: None,
            },
        ];
        state.hub.permission_requests = vec![
            HubPermissionRequestDto {
                id: "p1".to_owned(),
                workspace: "/ws/a".to_owned(),
                worker_id: "w-a".to_owned(),
                worker_name: "worker-a".to_owned(),
                session_id: Some("s-a".to_owned()),
                kind: meerai_web_protocol::hub::HubPermissionRequestKind::Tool,
                target: "code-shell".to_owned(),
                requested_level: "allow".to_owned(),
                reason: "run tests".to_owned(),
                status: HubPermissionRequestStatus::Escalated,
                decision_note: None,
                decided_by: None,
                created_at_ms: 10,
                updated_at_ms: 10,
            },
            HubPermissionRequestDto {
                id: "p2".to_owned(),
                workspace: "/ws/a".to_owned(),
                worker_id: "w-a".to_owned(),
                worker_name: "worker-a".to_owned(),
                session_id: None,
                kind: meerai_web_protocol::hub::HubPermissionRequestKind::Mcp,
                target: "gh".to_owned(),
                requested_level: "allow".to_owned(),
                reason: "already approved".to_owned(),
                status: HubPermissionRequestStatus::Approved,
                decision_note: None,
                decided_by: None,
                created_at_ms: 20,
                updated_at_ms: 20,
            },
            HubPermissionRequestDto {
                id: "p3".to_owned(),
                workspace: "/ws/b".to_owned(),
                worker_id: "w-b".to_owned(),
                worker_name: "worker-b".to_owned(),
                session_id: None,
                kind: meerai_web_protocol::hub::HubPermissionRequestKind::Tool,
                target: "code-write_file".to_owned(),
                requested_level: "ask".to_owned(),
                reason: "other workspace".to_owned(),
                status: HubPermissionRequestStatus::PendingOrchestrator,
                decision_note: None,
                decided_by: None,
                created_at_ms: 30,
                updated_at_ms: 30,
            },
        ];

        let pending = hub_workspace_pending_requests(&state.hub);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].request_id, "req-a");

        let perms = hub_workspace_permission_requests(&state.hub);
        assert_eq!(perms.len(), 1);
        assert_eq!(perms[0].id, "p1");
    }

    #[test]
    fn worker_works_combine_runs_and_unstarted_tasks_without_duplicating_orchestrator() {
        let mut state = AppState::default();
        let orch = test_agent("orch-1", "/ws/main", HubAgentRole::Orchestrator);
        let w1 = test_agent("w1", "/ws/main", HubAgentRole::Worker);
        let w2 = test_agent("w2", "/ws/main", HubAgentRole::Worker);
        let other = test_agent("w-other", "/ws/other", HubAgentRole::Worker);
        state.hub.agents = vec![orch, w1, w2, other];

        let mut orch_run = sample_run("r-orch", 900, HubRunState::Running);
        orch_run.agent_id = "orch-1".to_owned();

        let mut parked_run = sample_run("r-parked", 500, HubRunState::Parked);
        parked_run.agent_id = "w1".to_owned();
        parked_run.task_id = Some("t1".to_owned());
        parked_run.parked_reason = Some(HubParkedReason::Approval);
        parked_run.prompt = "Edit config".to_owned();

        let mut running_run = sample_run("r-running", 700, HubRunState::Running);
        running_run.agent_id = "w2".to_owned();
        running_run.prompt = "Search files".to_owned();

        let mut other_ws_run = sample_run("r-other", 800, HubRunState::Running);
        other_ws_run.agent_id = "w-other".to_owned();

        state.hub.runs = vec![orch_run, parked_run, running_run, other_ws_run];
        state.hub.tasks = vec![
            HubTaskDto {
                id: "t1".to_owned(),
                workspace: "/ws/main".to_owned(),
                orchestrator_id: "orch-1".to_owned(),
                title: "Config update".to_owned(),
                goal: "Update settings".to_owned(),
                status: HubTaskStatus::InProgress,
                assigned_agent_id: Some("w1".to_owned()),
                active_run_id: Some("r-parked".to_owned()),
                summary: None,
                created_at_ms: 100,
                updated_at_ms: 500,
            },
            HubTaskDto {
                id: "t2".to_owned(),
                workspace: "/ws/main".to_owned(),
                orchestrator_id: "orch-1".to_owned(),
                title: "Pending audit".to_owned(),
                goal: "Audit tests".to_owned(),
                status: HubTaskStatus::Open,
                assigned_agent_id: Some("w2".to_owned()),
                active_run_id: None,
                summary: None,
                created_at_ms: 200,
                updated_at_ms: 200,
            },
            HubTaskDto {
                id: "t3".to_owned(),
                workspace: "/ws/main".to_owned(),
                orchestrator_id: "orch-1".to_owned(),
                title: "Done task".to_owned(),
                goal: "Already finished".to_owned(),
                status: HubTaskStatus::Done,
                assigned_agent_id: Some("w2".to_owned()),
                active_run_id: None,
                summary: None,
                created_at_ms: 50,
                updated_at_ms: 50,
            },
        ];

        let works = worker_works_for_workspace(&state.hub, "/ws/main");
        assert_eq!(works.len(), 3);
        assert_eq!(works[0].run_id.as_deref(), Some("r-parked"));
        assert_eq!(works[0].status_label, "parked: approval");
        assert_eq!(works[0].task_title.as_deref(), Some("Config update"));
        assert_eq!(works[1].run_id.as_deref(), Some("r-running"));
        assert_eq!(works[1].status_label, "running");
        assert_eq!(works[2].task_id.as_deref(), Some("t2"));
        assert_eq!(works[2].status_label, "open");
    }

    #[test]
    fn switching_worker_form_to_auto_promotes_ask_grants_and_reports_remaining_ask() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.agent_form.role = HubAgentRole::Worker;
        let caps = default_form_capabilities_for_template("implementer", "/ws/main");
        assert!(caps.tools.iter().any(|g| g.tool == "acp-*"));
        state.hub.agent_form.approval_mode = "ask".to_owned();
        state.hub.agent_form.tools = caps.tools;
        assert!(auto_mode_asking_grants(&state.hub).is_empty());

        state.hub.agent_form.approval_mode = "auto".to_owned();
        let remaining = auto_mode_asking_grants(&state.hub);
        assert!(remaining.contains(&"code-shell".to_owned()));

        set_agent_form_approval_mode(&mut state.hub, "auto");
        assert!(auto_mode_asking_grants(&state.hub).is_empty());
        assert_eq!(
            state
                .hub
                .agent_form
                .tools
                .iter()
                .find(|g| g.tool == "code-shell")
                .map(|g| g.permission),
            Some(HubPermissionLevel::Allow)
        );

        set_agent_form_approval_mode(&mut state.hub, "ask");
        assert_eq!(
            state
                .hub
                .agent_form
                .tools
                .iter()
                .find(|g| g.tool == "code-shell")
                .map(|g| g.permission),
            Some(HubPermissionLevel::Ask)
        );
        assert_eq!(
            state
                .hub
                .agent_form
                .tools
                .iter()
                .find(|g| g.tool == "code-read_file")
                .map(|g| g.permission),
            Some(HubPermissionLevel::Allow)
        );
    }

    #[test]
    fn worker_works_collapses_continued_cancelled_run_into_single_card() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.agents = vec![test_agent("w1", "/ws/main", HubAgentRole::Worker)];
        state.hub.tasks = vec![HubTaskDto {
            id: "t1".to_owned(),
            workspace: "/ws/main".to_owned(),
            orchestrator_id: "orch-1".to_owned(),
            title: "[P1-5] Implement Meta Pixel".to_owned(),
            goal: "Implement Meta Pixel".to_owned(),
            status: HubTaskStatus::InProgress,
            assigned_agent_id: Some("w1".to_owned()),
            active_run_id: Some("r-cancelled".to_owned()),
            summary: None,
            created_at_ms: 100,
            updated_at_ms: 200,
        }];
        let mut cancelled = test_run("r-cancelled", "w1", "ses-w1", HubRunState::Cancelled, 200);
        cancelled.task_id = Some("t1".to_owned());
        cancelled.error = Some("aborted: User".to_owned());
        let mut continued = test_run("r-cont", "w1", "ses-w1", HubRunState::Running, 400);
        continued.parent_run_id = Some("r-cancelled".to_owned());
        continued.prompt = "continue".to_owned();
        state.hub.runs = vec![cancelled, continued];

        let works = worker_works_for_workspace(&state.hub, "/ws/main");
        assert_eq!(works.len(), 1);
        assert_eq!(works[0].run_id.as_deref(), Some("r-cont"));
        assert_eq!(works[0].status_label, "running");
        assert_eq!(
            works[0].task_title.as_deref(),
            Some("[P1-5] Implement Meta Pixel")
        );
    }

    #[test]
    fn env_catalog_filtering_and_pending_request_badges() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        state.hub.workspace_catalog = Some(WorkspaceCatalogDto {
            workspace: "/ws/main".to_owned(),
            default_provider: None,
            default_model: None,
            default_effort: None,
            default_temperature: None,
            max_cost_usd: None,
            cost_window: meerai_web_protocol::hub::HubCostWindow::Lifetime,
            network_policy: None,
            telegram: Default::default(),
            mcp_servers: Vec::new(),
            subagents: Vec::new(),
            tools: Vec::new(),
            env_vars: vec![
                WorkspaceEnvEntryDto {
                    key: "META_PAGE_ID".to_owned(),
                    description: "Page ID".to_owned(),
                    is_secret: false,
                    is_set: true,
                    updated_at_ms: 100,
                },
                WorkspaceEnvEntryDto {
                    key: "GEMINI_API_KEY".to_owned(),
                    description: "Gemini key".to_owned(),
                    is_secret: true,
                    is_set: true,
                    updated_at_ms: 100,
                },
            ],
            external_dirs: Vec::new(),
            warnings: Vec::new(),
        });
        let filtered =
            filter_catalog_env_vars(state.hub.workspace_catalog.as_ref().unwrap(), "gemini");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].key, "GEMINI_API_KEY");

        state.hub.env_requests = vec![
            HubEnvRequestDto {
                id: "env-req-1".to_owned(),
                workspace: "/ws/main".to_owned(),
                worker_id: "w1".to_owned(),
                worker_name: "w1".to_owned(),
                session_id: Some("ses-1".to_owned()),
                key: "META_SYSTEM_USER_TOKEN".to_owned(),
                description: "Token".to_owned(),
                is_secret: true,
                kind: meerai_web_protocol::hub::HubEnvRequestKind::ProvideValue,
                reason: "Need token".to_owned(),
                status: HubEnvRequestStatus::PendingUser,
                target_agent_id: Some("w1".to_owned()),
                decision_note: None,
                decided_by: None,
                created_at_ms: 1,
                updated_at_ms: 1,
            },
            HubEnvRequestDto {
                id: "env-req-2".to_owned(),
                workspace: "/ws/main".to_owned(),
                worker_id: "w1".to_owned(),
                worker_name: "w1".to_owned(),
                session_id: Some("ses-1".to_owned()),
                key: "META_PAGE_ID".to_owned(),
                description: "Page".to_owned(),
                is_secret: false,
                kind: meerai_web_protocol::hub::HubEnvRequestKind::RequestAccess,
                reason: "Already decided".to_owned(),
                status: HubEnvRequestStatus::Approved,
                target_agent_id: Some("w1".to_owned()),
                decision_note: None,
                decided_by: None,
                created_at_ms: 1,
                updated_at_ms: 2,
            },
        ];
        assert_eq!(hub_badge_count(&state), 1);

        let mut parked_run = test_run("r-env", "w1", "ses-1", HubRunState::Parked, 300);
        parked_run.parked_reason = Some(HubParkedReason::Env);
        assert_eq!(parked_run.parked_reason, Some(HubParkedReason::Env));
    }

    #[test]
    fn workspace_network_form_syncs_and_agent_form_roundtrips() {
        let mut state = AppState::default();
        state.hub.selected_workspace = Some("/ws/main".to_owned());
        apply_workspace_catalog(
            &mut state,
            WorkspaceCatalogDto {
                workspace: "/ws/main".to_owned(),
                default_provider: None,
                default_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: None,
                cost_window: meerai_web_protocol::hub::HubCostWindow::Lifetime,
                network_policy: Some(HubNetworkPolicy {
                    mode: NetworkAccessMode::Allowlist,
                    allowlist: vec![r"^graph\.facebook\.com$".to_owned()],
                }),
                telegram: Default::default(),
                mcp_servers: Vec::new(),
                subagents: Vec::new(),
                tools: Vec::new(),
                env_vars: Vec::new(),
                external_dirs: Vec::new(),
                warnings: Vec::new(),
            },
        );
        assert_eq!(
            state.hub.settings.network_form.mode,
            NetworkAccessMode::Allowlist
        );
        assert_eq!(
            state.hub.settings.network_form.allowlist.text,
            r"^graph\.facebook\.com$"
        );

        let mut worker = sample_agent("w-ads", "PackVision-ads", HubAgentRole::Worker);
        worker.capabilities = Some(HubAgentCapabilities {
            network: Some(HubNetworkPolicy {
                mode: NetworkAccessMode::Allowlist,
                allowlist: vec![r"^graph\.facebook\.com:443$".to_owned()],
            }),
            ..Default::default()
        });
        open_edit_agent_form(&mut state, &worker);
        assert_eq!(
            state.hub.agent_form.network_mode,
            Some(NetworkAccessMode::Allowlist)
        );
        assert_eq!(
            state.hub.agent_form.network_allowlist.text,
            r"^graph\.facebook\.com:443$"
        );
        let caps = state.hub.agent_form.capabilities().expect("caps");
        assert_eq!(
            caps.network,
            Some(HubNetworkPolicy {
                mode: NetworkAccessMode::Allowlist,
                allowlist: vec![r"^graph\.facebook\.com:443$".to_owned()],
            })
        );
    }
}
