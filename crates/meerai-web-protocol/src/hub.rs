use serde::{Deserialize, Serialize};

use crate::{ApprovalModeDto, SessionStatus, TranscriptEntryDto};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubAgentRole {
    Orchestrator,
    Worker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubAgentState {
    Active,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubToolProfile {
    Full,
    Content,
    Support,
    Readonly,
}

impl HubToolProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Content => "content",
            Self::Support => "support",
            Self::Readonly => "readonly",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubWorkspaceIsolation {
    SharedLock,
    GitWorktree,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubNotifyMode {
    Always,
    OnException,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubTriggerKind {
    Schedule,
    Webhook,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubWebhookAuthMode {
    Bearer,
    HmacSha256,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubTaskStatus {
    Open,
    InProgress,
    Blocked,
    Done,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubRunOrigin {
    Manual,
    Schedule,
    Webhook,
    Chain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubRunState {
    Queued,
    Running,
    Parked,
    Done,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubParkedReason {
    Approval,
    Question,
    Env,
    Permission,
    Worker,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum TrustState {
    #[default]
    Absent,
    Trusted,
    NeedsTrust,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum TrustTargetKind {
    Mcp,
    Hooks,
    Tools,
    Crons,
    Connectors,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubCostWindow {
    #[default]
    Lifetime,
    Daily,
    Monthly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum InboxItemKind {
    Approval,
    Question,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubApprovalKind {
    ToolCall,
    Spend,
    SandboxEscape,
    ExternalAgent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum HubApprovalDecision {
    Accept,
    AcceptForSession,
    Decline,
    DeclineWithReason { reason: String },
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubGrantScope {
    Turn,
    Session,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubRewindScope {
    Both,
    Code,
    Conversation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubStatusDto {
    pub enabled: bool,
    pub workspaces: usize,
    pub agents: usize,
    pub active_sessions: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceDiscoveryDto {
    pub workspace: String,
    pub has_agents_md: bool,
    pub has_instructions_md: bool,
    pub has_settings_yml: bool,
    #[serde(default)]
    pub has_config_jsonc: bool,
    pub agent_definitions: Vec<String>,
    pub skills: Vec<String>,
    pub mcp_trust: TrustState,
    pub hooks_trust: TrustState,
    #[serde(default)]
    pub tools_trust: TrustState,
    #[serde(default)]
    pub crons_trust: TrustState,
    #[serde(default)]
    pub connectors_trust: TrustState,
    pub hub_yml_trust: TrustState,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubPermissionLevel {
    Deny,
    Ask,
    Allow,
}

impl HubPermissionLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deny => "deny",
            Self::Ask => "ask",
            Self::Allow => "allow",
        }
    }

    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "deny" => Self::Deny,
            "allow" => Self::Allow,
            _ => Self::Ask,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubDirAccess {
    None,
    Read,
    ReadWrite,
}

impl HubDirAccess {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Read => "read",
            Self::ReadWrite => "read_write",
        }
    }

    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" | "deny" => Self::None,
            "read_write" | "write" | "edit" => Self::ReadWrite,
            _ => Self::Read,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubMcpGrant {
    pub server: String,
    pub permission: HubPermissionLevel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubDirGrant {
    pub path: String,
    pub permission: HubDirAccess,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubSubagentGrant {
    pub agent_type: String,
    pub permission: HubPermissionLevel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubToolGrant {
    pub tool: String,
    pub permission: HubPermissionLevel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubEnvGrant {
    pub name: String,
    pub permission: HubPermissionLevel,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubNetworkPolicy {
    #[serde(default)]
    pub mode: crate::settings::NetworkAccessMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowlist: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubAgentCapabilities {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<HubMcpGrant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub working_dirs: Vec<HubDirGrant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subagents: Vec<HubSubagentGrant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<HubToolGrant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_vars: Vec<HubEnvGrant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<HubNetworkPolicy>,
}

impl HubAgentCapabilities {
    pub fn is_empty(&self) -> bool {
        self.mcp_servers.is_empty()
            && self.working_dirs.is_empty()
            && self.subagents.is_empty()
            && self.tools.is_empty()
            && self.env_vars.is_empty()
            && self.network.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubPermissionRequestKind {
    Mcp,
    WorkingDir,
    Subagent,
    Tool,
    Network,
}

impl HubPermissionRequestKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mcp => "MCP server",
            Self::WorkingDir => "Working dir",
            Self::Subagent => "Subagent",
            Self::Tool => "Tool",
            Self::Network => "Network egress",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubPermissionRequestStatus {
    PendingOrchestrator,
    Escalated,
    Approved,
    Denied,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubPermissionRequestDto {
    pub id: String,
    pub workspace: String,
    pub worker_id: String,
    pub worker_name: String,
    pub session_id: Option<String>,
    pub kind: HubPermissionRequestKind,
    pub target: String,
    pub requested_level: String,
    pub reason: String,
    pub status: HubPermissionRequestStatus,
    pub decision_note: Option<String>,
    pub decided_by: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DecidePermissionRequest {
    pub approve: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub granted_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default = "default_true")]
    pub resume_worker: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubEnvRequestKind {
    RequestAccess,
    ProvideValue,
    ProvideAndGrant,
}

impl HubEnvRequestKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::RequestAccess => "Access request",
            Self::ProvideValue => "Value needed",
            Self::ProvideAndGrant => "Value + grant needed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubEnvRequestStatus {
    PendingOrchestrator,
    PendingUser,
    Escalated,
    Approved,
    Denied,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubEnvRequestDto {
    pub id: String,
    pub workspace: String,
    pub worker_id: String,
    pub worker_name: String,
    pub session_id: Option<String>,
    pub key: String,
    #[serde(default)]
    pub description: String,
    pub is_secret: bool,
    pub kind: HubEnvRequestKind,
    #[serde(default)]
    pub reason: String,
    pub status: HubEnvRequestStatus,
    pub target_agent_id: Option<String>,
    pub decision_note: Option<String>,
    pub decided_by: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceEnvEntryDto {
    pub key: String,
    #[serde(default)]
    pub description: String,
    pub is_secret: bool,
    pub is_set: bool,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SetWorkspaceEnvRequest {
    pub workspace: String,
    pub key: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_secret: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DeleteWorkspaceEnvRequest {
    pub workspace: String,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ProvideHubEnvRequest {
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_secret: Option<bool>,
    #[serde(default = "default_true")]
    pub grant_to_worker: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DecideHubEnvRequest {
    pub approve: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubAgentDto {
    pub id: String,
    pub name: String,
    pub workspace: String,
    pub role: HubAgentRole,
    pub state: HubAgentState,
    pub managed_by: Option<String>,
    pub agent_definition: Option<String>,
    pub instructions: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub approval_mode: String,
    pub tool_profile: HubToolProfile,
    pub allowed_tools: Option<Vec<String>>,
    pub permissions_yaml: Option<String>,
    #[serde(default)]
    pub capabilities: Option<HubAgentCapabilities>,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    pub run_deadline_secs: u64,
    pub max_cost_usd: Option<f64>,
    #[serde(default)]
    pub cost_window: HubCostWindow,
    pub max_concurrency: Option<u32>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub temperature: Option<f32>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceOverviewDto {
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_temperature: Option<f32>,
    pub orchestrator: Option<HubAgentDto>,
    pub worker_count: usize,
    pub running_runs: usize,
    pub failed_runs: usize,
    pub discovery: WorkspaceDiscoveryDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RegisterWorkspaceRequest {
    pub path: String,
    #[serde(default)]
    pub orchestrator_name: Option<String>,
    #[serde(default = "default_true")]
    pub create_orchestrator: bool,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RemoveWorkspaceRequest {
    pub workspace: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TrustWorkspaceRequest {
    pub workspace: String,
    pub kind: TrustTargetKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ImportBlueprintRequest {
    pub workspace: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct BlueprintImportResponse {
    pub workspace: String,
    pub sha256: String,
    pub orchestrator_id: Option<String>,
    pub workers_created: usize,
    pub workers_updated: usize,
    pub schedules_created: usize,
    pub webhooks_created: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CreateAgentRequest {
    pub name: String,
    pub workspace: String,
    pub role: HubAgentRole,
    #[serde(default)]
    pub agent_definition: Option<String>,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default = "default_approval_mode")]
    pub approval_mode: String,
    #[serde(default = "default_tool_profile")]
    pub tool_profile: HubToolProfile,
    #[serde(default)]
    pub allowed_tools: Option<Vec<String>>,
    #[serde(default)]
    pub permissions_yaml: Option<String>,
    #[serde(default)]
    pub capabilities: Option<HubAgentCapabilities>,
    #[serde(default = "default_isolation")]
    pub workspace_isolation: HubWorkspaceIsolation,
    #[serde(default = "default_notify")]
    pub notify_manager: HubNotifyMode,
    #[serde(default = "default_deadline")]
    pub run_deadline_secs: u64,
    #[serde(default)]
    pub max_cost_usd: Option<f64>,
    #[serde(default)]
    pub cost_window: Option<HubCostWindow>,
    #[serde(default)]
    pub max_concurrency: Option<u32>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub temperature: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpdateAgentRequest {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub agent_definition: Option<Option<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub instructions: Option<Option<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub provider: Option<Option<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub model: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_profile: Option<HubToolProfile>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub allowed_tools: Option<Option<Vec<String>>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub permissions_yaml: Option<Option<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub capabilities: Option<Option<HubAgentCapabilities>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_isolation: Option<HubWorkspaceIsolation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_manager: Option<HubNotifyMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_deadline_secs: Option<u64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub max_cost_usd: Option<Option<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_window: Option<HubCostWindow>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub max_concurrency: Option<Option<u32>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub effort: Option<Option<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub temperature: Option<Option<f32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<HubAgentState>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkerTemplateDto {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub tool_profile: HubToolProfile,
    pub approval_mode: String,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    pub instructions: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SeedStarterWorkersRequest {
    pub workspace: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SeedStarterWorkersResponse {
    pub workspace: String,
    pub created: Vec<HubAgentDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubTaskDto {
    pub id: String,
    pub workspace: String,
    pub orchestrator_id: String,
    pub title: String,
    pub goal: String,
    pub status: HubTaskStatus,
    pub assigned_agent_id: Option<String>,
    pub active_run_id: Option<String>,
    pub summary: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpsertTaskRequest {
    #[serde(default)]
    pub id: Option<String>,
    pub workspace: String,
    pub title: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub status: Option<HubTaskStatus>,
    #[serde(default)]
    pub assigned_agent_id: Option<Option<String>>,
    #[serde(default)]
    pub active_run_id: Option<Option<String>>,
    #[serde(default)]
    pub summary: Option<Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubRunDto {
    pub id: String,
    pub agent_id: String,
    pub trigger_id: Option<String>,
    pub task_id: Option<String>,
    pub parent_run_id: Option<String>,
    pub session_id: String,
    pub prompt: String,
    pub origin: HubRunOrigin,
    pub state: HubRunState,
    pub parked_reason: Option<HubParkedReason>,
    pub started_at_ms: u64,
    pub ended_at_ms: Option<u64>,
    pub last_event_at_ms: Option<u64>,
    pub est_cost_usd: Option<f64>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RunNowRequest {
    pub prompt: String,
    #[serde(default)]
    pub new_thread: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::PromptAttachmentDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, rename = "HubSubmitPromptRequest")
)]
pub struct SubmitPromptRequest {
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::PromptAttachmentDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RunStartedResponse {
    pub run: HubRunDto,
    pub session_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct AmendRunRequest {
    #[serde(default)]
    pub steer: Option<String>,
    #[serde(default)]
    pub approval_mode: Option<String>,
    #[serde(default)]
    pub max_session_tokens: Option<u64>,
    #[serde(default)]
    pub max_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct EditQueuedRunRequest {
    pub prompt: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ContinueRunRequest {
    pub prompt: String,
    #[serde(default)]
    pub inspected: bool,
    #[serde(default)]
    pub inspection_note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubTriggerDto {
    pub id: String,
    pub agent_id: String,
    pub kind: HubTriggerKind,
    pub spec: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    pub auth_mode: HubWebhookAuthMode,
    pub prompt: String,
    pub enabled: bool,
    pub next_fire_ms: Option<u64>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CreateTriggerRequest {
    pub agent_id: String,
    pub kind: HubTriggerKind,
    pub spec: String,
    #[serde(default)]
    pub timezone: Option<String>,
    pub prompt: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub auth_mode: Option<HubWebhookAuthMode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TriggerCreatedResponse {
    #[serde(flatten)]
    pub trigger: HubTriggerDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WebhookTokenResponse {
    pub trigger_id: String,
    pub auth_mode: HubWebhookAuthMode,
    pub webhook_token: String,
    pub webhook_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ToggleTriggerRequest {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubApprovalPreviewDto {
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubQuestionOptionDto {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubQuestionPromptDto {
    pub header: String,
    pub question: String,
    #[serde(default)]
    pub options: Vec<HubQuestionOptionDto>,
    #[serde(default)]
    pub multiple: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubQuestionAnswerDto {
    pub header: String,
    pub selected: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct InboxItemDto {
    pub kind: InboxItemKind,
    pub workspace: String,
    pub agent_id: String,
    pub agent_name: String,
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub request_id: String,
    pub created_at_ms: u64,
    pub stale: bool,
    pub interrupted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_kind: Option<HubApprovalKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<HubApprovalPreviewDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<HubQuestionPromptDto>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DecideApprovalRequest {
    pub decision: HubApprovalDecision,
    #[serde(default)]
    pub scope: Option<HubGrantScope>,
    #[serde(default)]
    pub rerun: bool,
    #[serde(default)]
    pub prompt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct AnswerQuestionRequest {
    #[serde(default)]
    pub answers: Option<Vec<HubQuestionAnswerDto>>,
    #[serde(default)]
    pub rerun: bool,
    #[serde(default)]
    pub prompt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct InboxActionResponse {
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rerun: Option<HubRunDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubThreadSummaryDto {
    pub session_id: String,
    pub agent_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_thread_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubAgentThreadsResponse {
    pub agent_id: String,
    pub threads: Vec<HubThreadSummaryDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubSessionEventsResponse {
    pub session_id: String,
    pub live: bool,
    pub status: SessionStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub entries: Vec<TranscriptEntryDto>,
    pub streaming_text: String,
    pub streaming_reasoning: String,
    #[serde(default)]
    pub total_entries: usize,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_before: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_state: Option<crate::LoopDto>,
    #[serde(default)]
    pub usage: crate::UsageDto,
    #[serde(default)]
    pub metrics: crate::TurnMetricsDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<crate::ContextBreakdownDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RewindSessionRequest {
    pub turn_id: String,
    pub scope: HubRewindScope,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CompactSessionRequest {
    #[serde(default)]
    pub focus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SetHubSessionModelRequest {
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<crate::EffortDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SetHubSessionModeRequest {
    pub mode: ApprovalModeDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubWorkspaceLinkDto {
    pub from_workspace: String,
    pub to_workspace: String,
    pub enabled: bool,
    pub created_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceLinkRequest {
    pub from_workspace: String,
    pub to_workspace: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DeleteWorkspaceLinkRequest {
    pub from_workspace: String,
    pub to_workspace: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ClearNotificationsRequest {
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub only_acknowledged: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct AckAllNotificationsRequest {
    #[serde(default)]
    pub workspace: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubNotificationDto {
    pub id: String,
    pub workspace: String,
    pub agent_id: String,
    pub agent_name: String,
    pub run_id: String,
    pub state: HubRunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub est_cost_usd: Option<f64>,
    pub summary: String,
    pub created_at_ms: u64,
    pub acknowledged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubWorkspaceStateDto {
    Active,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubDirPermissionDto {
    Read,
    Edit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubWorkspaceDirDto {
    pub path: String,
    pub permission: HubDirPermissionDto,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubWorkspaceDto {
    pub id: String,
    pub name: String,
    pub workspace: String,
    pub state: HubWorkspaceStateDto,
    pub orchestrator_provider: Option<String>,
    pub orchestrator_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<f64>,
    #[serde(default)]
    pub cost_window: HubCostWindow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_policy: Option<HubNetworkPolicy>,
    pub dirs: Vec<HubWorkspaceDirDto>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CreateWorkspaceRequest {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub dirs: Vec<HubWorkspaceDirDto>,
    #[serde(default)]
    pub orchestrator_instructions: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceLifecycleRequest {
    pub workspace: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ResetWorkspaceCounts {
    pub runs: usize,
    pub tasks: usize,
    pub sessions: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ResetWorkspaceResponse {
    pub cleared: ResetWorkspaceCounts,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct GenerateInstructionsRequest {
    pub prompt: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub workspace: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct GenerateInstructionsResponse {
    pub instructions: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMcpTransportKind {
    Stdio,
    Http,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMcpAuthKind {
    #[default]
    None,
    Bearer,
    Env,
    Oauth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMcpAuthStatus {
    Ready,
    Authenticated,
    NeedsAuth,
    Disabled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceMcpItemDto {
    pub name: String,
    pub transport: WorkspaceMcpTransportKind,
    pub enabled: bool,
    pub read_only: bool,
    pub timeout_ms: u64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub header_keys: Vec<String>,
    pub auth_kind: WorkspaceMcpAuthKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_header: Option<String>,
    #[serde(default)]
    pub auth_env_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_redirect_uri: Option<String>,
    #[serde(default)]
    pub oauth_scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_authorization_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_token_url: Option<String>,
    pub auth_status: WorkspaceMcpAuthStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_detail: Option<String>,
    #[serde(default)]
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceSubagentItemDto {
    pub id: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    pub read_only: bool,
    pub enabled: bool,
    pub builtin: bool,
    pub editable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceToolCategory {
    Builtin,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceToolEffect {
    Read,
    Write,
    #[default]
    Execute,
    External,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceToolItemDto {
    pub name: String,
    pub id: String,
    pub category: WorkspaceToolCategory,
    pub effect: WorkspaceToolEffect,
    pub description: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceCatalogDto {
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<f64>,
    #[serde(default)]
    pub cost_window: HubCostWindow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_policy: Option<HubNetworkPolicy>,
    #[serde(default)]
    pub dispatch_held: bool,
    #[serde(default)]
    pub connectors: Vec<WorkspaceConnectorDto>,
    #[serde(default)]
    pub connector_packs: Vec<WorkspaceConnectorPackDto>,
    #[serde(default)]
    pub mcp_servers: Vec<WorkspaceMcpItemDto>,
    #[serde(default)]
    pub subagents: Vec<WorkspaceSubagentItemDto>,
    #[serde(default)]
    pub tools: Vec<WorkspaceToolItemDto>,
    #[serde(default)]
    pub env_vars: Vec<WorkspaceEnvEntryDto>,
    #[serde(default)]
    pub external_dirs: Vec<HubWorkspaceDirDto>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ConnectorTransportDto {
    Push,
    #[default]
    Poll,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ConnectorProtocolDto {
    #[default]
    #[serde(rename = "hub_v1")]
    HubV1,
    Http,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ConnectorServerStateDto {
    #[default]
    Stopped,
    Starting,
    Running,
    Crashed,
    CrashLoop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ConnectorSenderPolicyDto {
    #[default]
    Allowlist,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ConnectorPanelKindDto {
    Status,
    Info,
    Secret,
    Config,
    Textarea,
    Select,
    Toggle,
    Action,
    Notice,
    Link,
    Copy,
    Stats,
    Logs,
    Section,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ConnectorPanelToneDto {
    #[default]
    Neutral,
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ConnectorSelectOptionDto {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ConnectorActionEndpointDto {
    Test,
    RestartServer,
    ResetCursor,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ConnectorPanelRowDto {
    pub kind: ConnectorPanelKindDto,
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options_source: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<ConnectorSelectOptionDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<ConnectorActionEndpointDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<ConnectorPanelToneDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ConnectorDynamicStatusDto {
    pub label: String,
    #[serde(default)]
    pub tone: ConnectorPanelToneDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ConnectorDynamicStatDto {
    pub label: String,
    pub value: String,
    #[serde(default)]
    pub tone: ConnectorPanelToneDto,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ConnectorDynamicUiDto {
    #[serde(default)]
    pub fields: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub statuses: std::collections::BTreeMap<String, ConnectorDynamicStatusDto>,
    #[serde(default)]
    pub options: std::collections::BTreeMap<String, Vec<ConnectorSelectOptionDto>>,
    #[serde(default)]
    pub stats: std::collections::BTreeMap<String, Vec<ConnectorDynamicStatDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceConnectorSecretDto {
    pub key: String,
    pub description: String,
    pub is_secret: bool,
    pub is_set: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceConnectorConfigDto {
    pub key: String,
    pub label: String,
    pub value: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub placeholder: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceConnectorDto {
    pub id: String,
    pub title: String,
    pub description: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_update_available: Option<String>,
    pub transport: ConnectorTransportDto,
    pub protocol: ConnectorProtocolDto,
    pub trust_state: TrustState,
    pub connected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_state: Option<ConnectorServerStateDto>,
    pub sender_policy: ConnectorSenderPolicyDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_poll_at_ms: Option<u64>,
    #[serde(default)]
    pub recent_logs: Vec<String>,
    #[serde(default)]
    pub secrets: Vec<WorkspaceConnectorSecretDto>,
    #[serde(default)]
    pub config: Vec<WorkspaceConnectorConfigDto>,
    #[serde(default)]
    pub panel: Vec<ConnectorPanelRowDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic_ui: Option<ConnectorDynamicUiDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceConnectorPackDto {
    pub id: String,
    pub version: String,
    pub title: String,
    pub description: String,
    pub runtime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
    pub update_available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct InstallWorkspaceConnectorPackRequest {
    pub workspace: String,
    pub pack_id: String,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SaveWorkspaceConnectorRequest {
    pub workspace: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secrets: Option<std::collections::BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TestWorkspaceConnectorRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TestWorkspaceConnectorResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DeleteWorkspaceConnectorRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TrustWorkspaceConnectorRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ConnectorActionRequest {
    pub workspace: String,
    pub id: String,
    pub endpoint: ConnectorActionEndpointDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ConnectorActionResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpdateWorkspaceBudgetRequest {
    pub workspace: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub max_cost_usd: Option<Option<f64>>,
    #[serde(default)]
    pub cost_window: Option<HubCostWindow>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpdateWorkspaceNetworkRequest {
    pub workspace: String,
    pub network_policy: HubNetworkPolicy,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpdateWorkspaceHoldRequest {
    pub workspace: String,
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpsertWorkspaceMcpRequest {
    pub workspace: String,
    pub name: String,
    pub transport: WorkspaceMcpTransportKind,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: std::collections::BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default = "default_mcp_timeout")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub auth_kind: WorkspaceMcpAuthKind,
    #[serde(default)]
    pub auth_header: Option<String>,
    #[serde(default)]
    pub auth_env_keys: Vec<String>,
    #[serde(default)]
    pub oauth_client_id: Option<String>,
    #[serde(default)]
    pub oauth_redirect_uri: Option<String>,
    #[serde(default)]
    pub oauth_scopes: Vec<String>,
    #[serde(default)]
    pub oauth_authorization_url: Option<String>,
    #[serde(default)]
    pub oauth_token_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ToggleWorkspaceMcpRequest {
    pub workspace: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DeleteWorkspaceMcpRequest {
    pub workspace: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct StartWorkspaceMcpAuthRequest {
    pub workspace: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct StartWorkspaceMcpAuthResponse {
    pub workspace: String,
    pub name: String,
    pub authorize_url: String,
    pub state: String,
    pub callback_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CompleteWorkspaceMcpAuthRequest {
    pub workspace: String,
    pub name: String,
    pub callback_input: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SaveWorkspaceMcpCredentialsRequest {
    pub workspace: String,
    pub name: String,
    #[serde(default)]
    pub bearer_token: Option<String>,
    #[serde(default)]
    pub env_values: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ClearWorkspaceMcpAuthRequest {
    pub workspace: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpsertWorkspaceSubagentRequest {
    pub workspace: String,
    pub id: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    pub prompt: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ToggleWorkspaceSubagentRequest {
    pub workspace: String,
    pub id: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DeleteWorkspaceSubagentRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpsertWorkspaceToolRequest {
    pub workspace: String,
    pub id: String,
    pub description: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub effect: WorkspaceToolEffect,
    #[serde(default = "default_custom_tool_timeout")]
    pub timeout_ms: u64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ToggleWorkspaceToolRequest {
    pub workspace: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DeleteWorkspaceToolRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpdateWorkspaceDirsRequest {
    pub workspace: String,
    #[serde(default)]
    pub dirs: Vec<HubWorkspaceDirDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpdateWorkspaceModelsRequest {
    pub workspace: String,
    #[serde(default)]
    pub default_provider: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_effort: Option<String>,
    #[serde(default)]
    pub default_temperature: Option<f32>,
    #[serde(default)]
    pub apply_to_agents: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubCleanupScope {
    IdleSessions,
    FinishedRuns,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CleanupWorkspaceRequest {
    pub workspace: String,
    pub scope: HubCleanupScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CleanupWorkspaceResponse {
    pub deleted_sessions: usize,
    pub deleted_runs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CopyProvidersFromAgentResponse {
    pub copied: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DirectoryEntryDto {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct BrowseDirectoriesResponse {
    pub current_path: String,
    pub parent_path: Option<String>,
    pub home_path: Option<String>,
    pub entries: Vec<DirectoryEntryDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UpdateTriggerRequest {
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub spec: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub timezone: Option<Option<String>>,
    #[serde(default)]
    pub prompt: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum BoardColor {
    #[default]
    Neutral,
    Accent,
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct BoardNodePosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct BoardGroup {
    pub id: String,
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub color: BoardColor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct BoardNote {
    pub id: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub color: BoardColor,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceBoard {
    pub version: u32,
    #[serde(default)]
    pub nodes: std::collections::BTreeMap<String, BoardNodePosition>,
    #[serde(default)]
    pub collapsed_lanes: Vec<String>,
    #[serde(default)]
    pub groups: Vec<BoardGroup>,
    #[serde(default)]
    pub notes: Vec<BoardNote>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceBoardResponse {
    pub board: WorkspaceBoard,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SaveWorkspaceBoardRequest {
    pub workspace: String,
    pub board: WorkspaceBoard,
    #[serde(default)]
    pub base_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceBlueprintResponse {
    pub yaml: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub existing_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ExportBlueprintRequest {
    pub workspace: String,
    #[serde(default)]
    pub base_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ExportBlueprintResponse {
    pub sha256: String,
    pub yaml: String,
}

fn default_mcp_timeout() -> u64 {
    120_000
}

fn default_custom_tool_timeout() -> u64 {
    30_000
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubActivityKind {
    Idle,
    Thinking,
    Working,
    Inform,
    Waiting,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum HubMessageDirection {
    ToWorker,
    ToManager,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubMemoryDto {
    pub id: String,
    pub project_root: String,
    pub kind: String,
    pub title: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_session_id: Option<String>,
    pub pinned: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubMemoriesResponse {
    pub memories: Vec<HubMemoryDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SaveHubMemoryRequest {
    pub workspace: String,
    #[serde(default)]
    pub id: Option<String>,
    pub kind: String,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub pinned: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct PinHubMemoryRequest {
    pub workspace: String,
    pub pinned: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SummarizeAndDeleteSessionRequest {
    #[serde(default)]
    pub focus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SummarizeAndDeleteSessionResponse {
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<HubMemoryDto>,
    pub summary: String,
    pub used_model: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CompactHubMemoriesRequest {
    pub workspace: String,
    #[serde(default)]
    pub include_pinned: bool,
    #[serde(default)]
    pub focus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CompactHubMemoriesResponse {
    pub before_count: usize,
    pub after_count: usize,
    pub removed_count: usize,
    pub merged_count: usize,
    pub used_model: bool,
    pub memories: Vec<HubMemoryDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct HubAgentActivityDto {
    pub agent_id: String,
    pub workspace: String,
    pub session_id: String,
    pub kind: HubActivityKind,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_subagent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<HubMessageDirection>,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum HubSseEvent {
    WorkspaceUpdated {
        workspace: String,
    },
    WorkspaceRemoved {
        workspace: String,
    },
    AgentUpdated {
        agent: Box<HubAgentDto>,
    },
    AgentDeleted {
        agent_id: String,
    },
    RunUpdated {
        run: HubRunDto,
    },
    TaskUpdated {
        task: HubTaskDto,
    },
    TriggerUpdated {
        trigger: HubTriggerDto,
    },
    TriggerDeleted {
        trigger_id: String,
    },
    WorkspaceLinksUpdated,
    NotificationAdded {
        notification: HubNotificationDto,
    },
    NotificationAcked {
        id: String,
    },
    NotificationsAcked {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workspace: Option<String>,
    },
    NotificationDismissed {
        id: String,
    },
    NotificationsCleared {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workspace: Option<String>,
        only_acknowledged: bool,
    },
    InboxUpdated,
    McpOauthPending {
        workspace: String,
        server: String,
        authorize_url: String,
        callback_url: String,
        state: String,
    },
    McpOauthResolved {
        workspace: String,
        server: String,
        status: String,
    },
    SessionUpdated {
        session_id: String,
    },
    AgentActivity {
        activity: HubAgentActivityDto,
    },
}

fn default_true() -> bool {
    true
}

fn default_approval_mode() -> String {
    "ask".to_string()
}

fn default_tool_profile() -> HubToolProfile {
    HubToolProfile::Full
}

fn default_isolation() -> HubWorkspaceIsolation {
    HubWorkspaceIsolation::SharedLock
}

fn default_notify() -> HubNotifyMode {
    HubNotifyMode::Always
}

fn default_deadline() -> u64 {
    1_800
}

fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hub_protocol_round_trips_wire_shapes() {
        let decision = HubApprovalDecision::DeclineWithReason {
            reason: "needs review".into(),
        };
        let encoded = serde_json::to_string(&decision).unwrap();
        let decoded: HubApprovalDecision = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, decision);

        let sse = HubSseEvent::WorkspaceUpdated {
            workspace: "/tmp/ws".into(),
        };
        let sse_json = serde_json::to_string(&sse).unwrap();
        assert!(sse_json.contains("\"type\":\"workspace_updated\""));
        let decoded_sse: HubSseEvent = serde_json::from_str(&sse_json).unwrap();
        assert_eq!(decoded_sse, sse);
    }

    #[test]
    fn update_agent_request_distinguishes_omitted_from_explicit_null() {
        let partial: UpdateAgentRequest = serde_json::from_str(r#"{"provider":null}"#).unwrap();
        assert_eq!(partial.provider, Some(None));
        assert_eq!(partial.model, None);
        assert_eq!(partial.instructions, None);

        let cleared = UpdateAgentRequest {
            provider: Some(None),
            model: Some(Some("gpt-5".into())),
            instructions: Some(Some("focus on tests".into())),
            ..Default::default()
        };
        let encoded = serde_json::to_string(&cleared).unwrap();
        assert!(encoded.contains("\"provider\":null"));
        assert!(!encoded.contains("\"agent_definition\""));
        let decoded: UpdateAgentRequest = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, cleared);
    }

    #[test]
    fn update_workspace_budget_round_trip() {
        let omitted: UpdateWorkspaceBudgetRequest =
            serde_json::from_str(r#"{"workspace":"/tmp/ws"}"#).unwrap();
        assert_eq!(omitted.max_cost_usd, None);

        let cleared: UpdateWorkspaceBudgetRequest = serde_json::from_str(
            r#"{"workspace":"/tmp/ws","max_cost_usd":null,"cost_window":"daily"}"#,
        )
        .unwrap();
        assert_eq!(cleared.max_cost_usd, Some(None));
        assert_eq!(cleared.cost_window, Some(HubCostWindow::Daily));
    }
}
