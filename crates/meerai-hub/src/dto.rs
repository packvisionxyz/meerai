use meerai_agents::RewindScope;
use meerai_host::{LiveEntry, SessionStatus, TurnMetricsSnapshot, UsageStatsSnapshot};
use meerai_session::{
    ApprovalDecision, ApprovalKind, ApprovalPreview, GrantScope, QuestionAnswer, QuestionPrompt,
};
use meerai_store::{
    HubAgent, HubAgentCapabilities, HubAgentRole, HubAgentState, HubCostWindow, HubDirPermission,
    HubNetworkPolicy, HubNotifyMode, HubRun, HubRunState, HubTask, HubTaskStatus, HubThreadSummary,
    HubToolProfile, HubTrigger, HubTriggerKind, HubWebhookAuthMode, HubWorkspace,
    HubWorkspaceIsolation, HubWorkspaceState,
};
use serde::{Deserialize, Serialize};

use crate::discovery::WorkspaceDiscovery;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubRuntimeConfig {
    #[serde(default = "default_max_concurrent_runs")]
    pub max_concurrent_runs: usize,
    #[serde(default = "default_max_workers")]
    pub max_workers: usize,
    #[serde(default = "default_worker_idle_ttl_secs")]
    pub default_worker_idle_ttl_secs: u64,
    #[serde(default = "default_max_chain_depth")]
    pub max_chain_depth: u32,
    #[serde(default = "default_report_max_chars")]
    pub report_max_chars: usize,
    #[serde(default = "default_deadline")]
    pub approval_stale_secs: u64,
    #[serde(default = "default_stall_warn_secs")]
    pub stall_warn_secs: u64,
    #[serde(default = "default_progress_check_secs")]
    pub progress_check_secs: u64,
    #[serde(default = "default_idle_compact_watermark_pct")]
    pub idle_compact_watermark_pct: u8,
    #[serde(default = "default_compact_after_turns")]
    pub compact_after_turns: usize,
    #[serde(default = "default_context_window_tokens")]
    pub context_window_tokens: u64,
    #[serde(default = "default_live_window_entries")]
    pub live_window_entries: usize,
    #[serde(default = "default_true")]
    pub scheduler_enabled: bool,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default = "default_run_retention_days")]
    pub run_retention_days: u32,
    #[serde(default = "default_audit_retention_days")]
    pub audit_retention_days: u32,
    #[serde(default)]
    pub mcp_server_enabled: bool,
}

impl Default for HubRuntimeConfig {
    fn default() -> Self {
        Self {
            max_concurrent_runs: default_max_concurrent_runs(),
            max_workers: default_max_workers(),
            default_worker_idle_ttl_secs: default_worker_idle_ttl_secs(),
            max_chain_depth: default_max_chain_depth(),
            report_max_chars: default_report_max_chars(),
            approval_stale_secs: default_deadline(),
            stall_warn_secs: default_stall_warn_secs(),
            progress_check_secs: default_progress_check_secs(),
            idle_compact_watermark_pct: default_idle_compact_watermark_pct(),
            compact_after_turns: default_compact_after_turns(),
            context_window_tokens: default_context_window_tokens(),
            live_window_entries: default_live_window_entries(),
            scheduler_enabled: true,
            notifications_enabled: true,
            run_retention_days: default_run_retention_days(),
            audit_retention_days: default_audit_retention_days(),
            mcp_server_enabled: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkspaceOverviewDto {
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_temperature: Option<f32>,
    pub orchestrator: Option<HubAgent>,
    pub worker_count: usize,
    pub running_runs: usize,
    pub failed_runs: usize,
    pub discovery: WorkspaceDiscovery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubDirPermissionDto {
    Read,
    Edit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubWorkspaceDirDto {
    pub path: String,
    pub permission: HubDirPermissionDto,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubWorkspaceDto {
    pub id: String,
    pub name: String,
    pub workspace: String,
    pub state: HubWorkspaceState,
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
    #[serde(default)]
    pub dispatch_held: bool,
    #[serde(default = "default_true")]
    pub auto_commit: bool,
    pub dirs: Vec<HubWorkspaceDirDto>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

impl From<HubWorkspace> for HubWorkspaceDto {
    fn from(value: HubWorkspace) -> Self {
        Self {
            id: value.id,
            name: value.name,
            workspace: value.path,
            state: value.state,
            orchestrator_provider: value.orchestrator_provider,
            orchestrator_model: value.orchestrator_model,
            default_effort: value.default_effort,
            default_temperature: value.default_temperature,
            max_cost_usd: value.max_cost_usd,
            cost_window: value.cost_window,
            network_policy: value.network_policy,
            dispatch_held: value.dispatch_held,
            auto_commit: value.auto_commit,
            dirs: value
                .dirs
                .into_iter()
                .map(|dir| HubWorkspaceDirDto {
                    path: dir.path,
                    permission: match dir.permission {
                        HubDirPermission::Read => HubDirPermissionDto::Read,
                        HubDirPermission::Edit => HubDirPermissionDto::Edit,
                    },
                })
                .collect(),
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubCreateWorkspaceRequest {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_user_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_user_email: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetWorkspaceCounts {
    pub runs: usize,
    pub tasks: usize,
    pub sessions: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetWorkspaceResponse {
    pub cleared: ResetWorkspaceCounts,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustTargetKind {
    Mcp,
    Hooks,
    Tools,
    Crons,
    Connectors,
    HubYml,
}

impl TrustTargetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mcp => "mcp",
            Self::Hooks => "hooks",
            Self::Tools => "tools",
            Self::Crons => "crons",
            Self::Connectors => "connectors",
            Self::HubYml => "hub_yml",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrustWorkspaceRequest {
    pub workspace: String,
    pub kind: TrustTargetKind,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDecisionAction {
    Grant,
    Deny,
    AskUser,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecidePermissionRequest {
    pub approve: bool,
    #[serde(default)]
    pub granted_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default = "default_true")]
    pub resume_worker: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunNowRequest {
    pub prompt: String,
    #[serde(default)]
    pub new_thread: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<meerai_host::PromptAttachment>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubmitPromptRequest {
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<meerai_host::PromptAttachment>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentActionResponse {
    pub agent: HubAgent,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunStartedResponse {
    pub run: HubRun,
    pub session_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentThreadsResponse {
    pub agent_id: String,
    pub threads: Vec<HubThreadSummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionEventsResponse {
    pub session_id: String,
    pub live: bool,
    pub status: SessionStatus,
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
    pub entries: Vec<LiveEntry>,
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
    pub loop_state: Option<meerai_session::LoopState>,
    #[serde(default)]
    pub usage: UsageStatsSnapshot,
    #[serde(default)]
    pub metrics: TurnMetricsSnapshot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<meerai_session::ContextBreakdown>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxItemKind {
    Approval,
    Question,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    pub approval_kind: Option<ApprovalKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<ApprovalPreview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<QuestionPrompt>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecideApprovalRequest {
    pub decision: ApprovalDecision,
    #[serde(default)]
    pub scope: Option<GrantScope>,
    #[serde(default)]
    pub rerun: bool,
    #[serde(default)]
    pub prompt: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnswerQuestionRequest {
    #[serde(default)]
    pub answers: Option<Vec<QuestionAnswer>>,
    #[serde(default)]
    pub rerun: bool,
    #[serde(default)]
    pub prompt: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InboxActionResponse {
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rerun: Option<HubRun>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateTriggerRequest {
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub target_worker_type: Option<String>,
    pub kind: HubTriggerKind,
    pub spec: String,
    pub prompt: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub auth_mode: Option<HubWebhookAuthMode>,
    #[serde(default)]
    pub timezone: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TriggerCreatedResponse {
    #[serde(flatten)]
    pub trigger: HubTrigger,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WebhookTokenResponse {
    pub trigger_id: String,
    pub auth_mode: HubWebhookAuthMode,
    pub webhook_token: String,
    pub webhook_url: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WebhookPayload {
    pub prompt: String,
    #[serde(default)]
    pub thread_key: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToggleTriggerRequest {
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateTriggerRequest {
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub target_worker_type: Option<Option<String>>,
    #[serde(default)]
    pub spec: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub timezone: Option<Option<String>>,
    #[serde(default)]
    pub prompt: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkspaceLinkRequest {
    pub from_workspace: String,
    pub to_workspace: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeleteWorkspaceLinkRequest {
    pub from_workspace: String,
    pub to_workspace: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EditQueuedRunRequest {
    pub prompt: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContinueRunRequest {
    pub prompt: String,
    #[serde(default)]
    pub inspected: bool,
    #[serde(default)]
    pub inspection_note: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RewindSessionRequest {
    pub turn_id: String,
    pub scope: RewindScope,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CompactSessionRequest {
    #[serde(default)]
    pub focus: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportBlueprintRequest {
    pub workspace: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlueprintImportResponse {
    pub workspace: String,
    pub sha256: String,
    pub orchestrator_id: Option<String>,
    pub workers_created: usize,
    pub workers_updated: usize,
    pub schedules_created: usize,
    pub webhooks_created: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClearNotificationsRequest {
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub only_acknowledged: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AckAllNotificationsRequest {
    #[serde(default)]
    pub workspace: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
#[serde(rename_all = "snake_case")]
pub enum HubMessageDirection {
    ToWorker,
    ToManager,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum HubSseEvent {
    WorkspaceUpdated {
        workspace: String,
    },
    WorkspaceRemoved {
        workspace: String,
    },
    AgentUpdated {
        agent: Box<HubAgent>,
    },
    AgentDeleted {
        agent_id: String,
    },
    RunUpdated {
        run: HubRun,
    },
    TaskUpdated {
        task: HubTask,
    },
    TriggerUpdated {
        trigger: HubTrigger,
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
    ProvidersUpdated,
    ResyncRequired,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub workspaces: usize,
    pub agents: usize,
    pub active_sessions: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StateToggleResponse {
    pub id: String,
    pub state: HubAgentState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMcpTransportKind {
    Stdio,
    Http,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMcpAuthKind {
    #[default]
    None,
    Bearer,
    Env,
    Oauth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceMcpAuthStatus {
    Ready,
    Authenticated,
    NeedsAuth,
    Disabled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
#[serde(rename_all = "snake_case")]
pub enum WorkspaceToolCategory {
    Builtin,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceToolEffect {
    Read,
    Write,
    #[default]
    Execute,
    External,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorDynamicStatusDto {
    pub label: String,
    #[serde(default)]
    pub tone: crate::connector::ConnectorPanelTone,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorDynamicStatDto {
    pub label: String,
    pub value: String,
    #[serde(default)]
    pub tone: crate::connector::ConnectorPanelTone,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorDynamicUiDto {
    #[serde(default)]
    pub fields: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub statuses: std::collections::BTreeMap<String, ConnectorDynamicStatusDto>,
    #[serde(default)]
    pub options: std::collections::BTreeMap<String, Vec<crate::connector::ConnectorSelectOption>>,
    #[serde(default)]
    pub stats: std::collections::BTreeMap<String, Vec<ConnectorDynamicStatDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    pub transport: crate::connector::ConnectorTransport,
    pub protocol: crate::connector::ConnectorProtocol,
    pub trust_state: crate::discovery::TrustState,
    pub connected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_state: Option<crate::connector_server::ConnectorServerState>,
    pub sender_policy: crate::connector::ConnectorSenderPolicy,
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
    pub panel: Vec<crate::connector::ConnectorPanelRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic_ui: Option<ConnectorDynamicUiDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceConnectorSecretDto {
    pub key: String,
    pub description: String,
    pub is_secret: bool,
    pub is_set: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
pub struct InstallWorkspaceConnectorPackRequest {
    pub workspace: String,
    pub pack_id: String,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveWorkspaceConnectorRequest {
    pub workspace: String,
    pub id: String,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub config: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    pub secrets: Option<std::collections::BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestWorkspaceConnectorRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestWorkspaceConnectorResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendWorkspaceConnectorMessageRequest {
    pub workspace: String,
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_key: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendWorkspaceConnectorMessageResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteWorkspaceConnectorRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustWorkspaceConnectorRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorActionRequest {
    pub workspace: String,
    pub id: String,
    pub endpoint: crate::connector::ConnectorActionEndpoint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorActionResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    #[serde(default = "default_true")]
    pub auto_commit: bool,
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
pub struct UpdateWorkspaceNetworkRequest {
    pub workspace: String,
    pub network_policy: HubNetworkPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateWorkspaceHoldRequest {
    pub workspace: String,
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateWorkspaceAutoCommitRequest {
    pub workspace: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
pub struct ToggleWorkspaceMcpRequest {
    pub workspace: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteWorkspaceMcpRequest {
    pub workspace: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartWorkspaceMcpAuthRequest {
    pub workspace: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartWorkspaceMcpAuthResponse {
    pub workspace: String,
    pub name: String,
    pub authorize_url: String,
    pub state: String,
    pub callback_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompleteWorkspaceMcpAuthRequest {
    pub workspace: String,
    pub name: String,
    pub callback_input: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveWorkspaceMcpCredentialsRequest {
    pub workspace: String,
    pub name: String,
    #[serde(default)]
    pub bearer_token: Option<String>,
    #[serde(default)]
    pub env_values: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClearWorkspaceMcpAuthRequest {
    pub workspace: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectWorkspaceMcpRequest {
    pub workspace: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
pub struct ToggleWorkspaceSubagentRequest {
    pub workspace: String,
    pub id: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteWorkspaceSubagentRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
pub struct ToggleWorkspaceToolRequest {
    pub workspace: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteWorkspaceToolRequest {
    pub workspace: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateWorkspaceDirsRequest {
    pub workspace: String,
    #[serde(default)]
    pub dirs: Vec<HubWorkspaceDirDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
#[serde(rename_all = "snake_case")]
pub enum HubCleanupScope {
    IdleSessions,
    FinishedRuns,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupWorkspaceRequest {
    pub workspace: String,
    pub scope: HubCleanupScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupWorkspaceResponse {
    pub deleted_sessions: usize,
    pub deleted_runs: usize,
}

fn default_mcp_timeout() -> u64 {
    120_000
}

fn default_custom_tool_timeout() -> u64 {
    30_000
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

fn default_max_concurrent_runs() -> usize {
    4
}

fn default_max_workers() -> usize {
    16
}

fn default_worker_idle_ttl_secs() -> u64 {
    300
}

fn default_max_chain_depth() -> u32 {
    8
}

fn default_report_max_chars() -> usize {
    4_000
}

fn default_stall_warn_secs() -> u64 {
    180
}

fn default_progress_check_secs() -> u64 {
    600
}

fn default_idle_compact_watermark_pct() -> u8 {
    60
}

fn default_compact_after_turns() -> usize {
    24
}

fn default_context_window_tokens() -> u64 {
    200_000
}

fn default_live_window_entries() -> usize {
    500
}

fn default_run_retention_days() -> u32 {
    0
}

fn default_audit_retention_days() -> u32 {
    0
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceEnvEntryDto {
    pub key: String,
    #[serde(default)]
    pub description: String,
    pub is_secret: bool,
    pub is_set: bool,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubWorkspaceSkillDto {
    pub id: String,
    pub source: String,
    #[serde(default)]
    pub description: String,
    pub rel_path: String,
    #[serde(default = "default_true_bool")]
    pub model_invocable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubWorkspaceSkillsResponse {
    #[serde(default)]
    pub skills: Vec<HubWorkspaceSkillDto>,
}

fn default_true_bool() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SetWorkspaceEnvRequest {
    pub workspace: String,
    pub key: String,
    pub value: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_secret: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DeleteWorkspaceEnvRequest {
    pub workspace: String,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ProvideHubEnvRequest {
    pub value: String,
    #[serde(default)]
    pub is_secret: Option<bool>,
    #[serde(default = "default_true")]
    pub grant_to_worker: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DecideHubEnvRequest {
    pub approve: bool,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkerTypeSummaryDto {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub tool_profile: HubToolProfile,
    pub approval_mode: String,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    pub builtin: bool,
    pub active_workers: usize,
    pub memory_count: usize,
    #[serde(default)]
    pub instructions: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateThreadRequest {
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpawnWorkerTypeRequest {
    pub workspace: String,
    pub worker_type: String,
    #[serde(default)]
    pub instructions_extra: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub idle_ttl_secs: Option<u64>,
    #[serde(default)]
    pub workspace_isolation: Option<HubWorkspaceIsolation>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveWorkerTypePromptRequest {
    pub workspace: String,
    pub worker_type: String,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default)]
    pub update_instructions: Option<bool>,
    #[serde(default)]
    pub update_config: bool,
    #[serde(default)]
    pub reset_config: bool,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub tool_profile: Option<HubToolProfile>,
    #[serde(default)]
    pub approval_mode: Option<String>,
    #[serde(default)]
    pub workspace_isolation: Option<HubWorkspaceIsolation>,
    #[serde(default)]
    pub notify_manager: Option<HubNotifyMode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SaveHubMemoryRequest {
    pub workspace: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    pub kind: String,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub pinned: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PinHubMemoryRequest {
    pub workspace: String,
    #[serde(default)]
    pub scope: Option<String>,
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SummarizeAndDeleteSessionRequest {
    #[serde(default)]
    pub focus: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSummaryInput {
    pub session_id: String,
    pub agent_id: String,
    pub workspace: String,
    pub agent_name: String,
    pub thread_title: Option<String>,
    pub focus: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub transcript: String,
    pub fallback_summary: String,
    pub has_content: bool,
    pub ended_with_error: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SummarizeAndDeleteSessionOutcome {
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<meerai_store::ProjectMemory>,
    pub summary: String,
    pub used_model: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CompactHubBrainRequest {
    pub workspace: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub include_pinned: bool,
    #[serde(default)]
    pub focus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrainCompactionInput {
    pub workspace: String,
    pub scope: Option<String>,
    pub include_pinned: bool,
    pub focus: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub candidate_ids: Vec<String>,
    pub rendered_memories: String,
    pub before_count: usize,
}

pub(crate) fn deserialize_double_option<'de, T, D>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}
