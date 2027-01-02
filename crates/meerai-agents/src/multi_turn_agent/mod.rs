use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::time::Instant;

use crate::harness::HarnessConfig;
use anyhow::{Result, anyhow};
use async_trait::async_trait;
use futures::future::join_all;
use futures::{Stream, StreamExt};
use genai::chat::{
    CacheControl, ChatMessage, ChatOptions, ChatRequest, ChatRole, ChatStreamEvent, StopReason,
    StreamEnd, Tool, ToolCall, ToolResponse,
};
use meerai_common::hooks::HookEvent;
use meerai_common::settings::{ContextSettings, EffortLevel};
use meerai_core::env::{generate_opencode_session_id, resolve_lexical_subpath, session_headers};
use meerai_core::text::floor_char_boundary;
use meerai_core::{
    EffectClass, ObservationStatus, ToolDefinition, ToolImage, ToolObservation, ToolOutput,
    ToolPermissionSpec, ToolRun, Toolset,
};
use meerai_policy::{
    ApprovalMode, Decision, PermissionAction, PermissionCheck, PermissionRule, PolicyEngine,
    approval_preview_for,
};
use meerai_session::{
    ApprovalPreview, BreakerAction, BreakerKind, CompactionId, CompactionResult, CompactionTrigger,
    ContentBlock, ContextBreakdown, IMAGE_TOKEN_ESTIMATE, ImageMime, ImageRef, InputSource,
    ProjectionPolicy, PromptSection, SessionEvent, StepFinish, StepId, StreamDigest, Usage,
    apply_spill, context_breakdown, derive_messages, estimate_tokens, has_open_compaction,
    plan_compaction_boundary, summary_message,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::events::{
    AbortCause, AgentCommand, AgentEvent, ApprovalDecision, ApprovalKind, ApprovalRequest, CallId,
    ErrorCode, GrantScope, ItemDelta, ItemId, ItemStatus, PromptImage, QuestionRequest, RequestId,
    RewindScope, SessionItem, SubagentSpec, TurnEndReason, TurnId, TurnPhase, TurnTrigger,
};
use crate::harness::AgentHarness;
use crate::hooks::{HookArgs, HookContext, HookEngine, HookReport};
use crate::intercept::{
    SharedInterceptor, StepAction, StepPlan, ToolContext, ToolOutcome, ToolPlan, TurnStopAction,
};
use crate::redact::{SecretValuesProvider, redact_run_with_secrets, redact_text_with_secrets};
use crate::subagent::{
    ParentPolicySnapshot, SUBAGENT_BRIDGE, SubagentBridge, SubagentBudgetUpdate,
    SubagentToolFactory, SubagentToolset,
};

use meerai_core::prompt::{
    NO_PROGRESS_NOTICE, READ_ONLY_DRIFT_NOTICE, REDUNDANT_READ_DRIFT_NOTICE, REPEATED_READ_NOTICE,
    STEP_CONTINUE_NOTICE, STEP_LIMIT_NOTICE, STREAM_REPETITION_NOTICE, SUMMARY_INSTRUCTION,
    oscillating_batch_notice, repeated_batch_notice,
};

const SUMMARY_MESSAGE_TOKEN_LIMIT: u64 = 2_000;

const COMPACTION_EMPTY_SKIP: &str = "no compactable range";
const COMPACTION_EMPTY_SUMMARY: &str = "compaction summary was empty";
const TOKEN_BUDGET_DECLINED: &str = "session token budget declined";
const SPEND_CAP_DECLINED: &str = "session spend cap declined";
const LOOP_DETECTED: &str = "loop detected: repeated identical tool failures";
const NO_APPROVAL_CHANNEL: &str = "no approval channel available; call declined";
const USER_DECLINED: &str = "declined by user";
const NOT_EXECUTED_STOPPED: &str = "not executed: turn stopped";
const EMPTY_STREAM_ERROR: &str =
    "provider returned an empty stream: no text, no tool calls, no usage";

const MAX_PROVIDER_ATTEMPTS: usize = 3;
const PROVIDER_BACKOFF_MS: u64 = 250;
const RATE_LIMIT_BACKOFF_MS: u64 = 2_000;
const MAX_RATE_LIMIT_RETRY_DELAY: Duration = Duration::from_secs(60);
const MAX_PRESSURE_COMPACTIONS_PER_TURN: usize = 2;
const MAX_RECOVERY_ATTEMPTS: usize = 1;
const NO_PROGRESS_FAIL_STEPS: usize = 12;

const REPEATED_READ_DIAGNOSTIC_COUNT: usize = 4;
const REPEATED_READ_FAIL_COUNT: usize = 6;
const DEFAULT_READ_ONLY_DRIFT_FAIL_STEPS: usize = 40;
const DEFAULT_REDUNDANT_READ_FAIL_STEPS: usize = 10;

const STREAM_HEADER_TIMEOUT: Duration = Duration::from_secs(120);
const STREAM_READ_TIMEOUT: Duration = Duration::from_secs(120);
const FLEX_STREAM_HEADER_TIMEOUT: Duration = Duration::from_secs(600);
const FLEX_STREAM_READ_TIMEOUT: Duration = Duration::from_secs(300);

const MAX_SCOPED_INSTRUCTION_FILES: usize = 8;
const MAX_SCOPED_INSTRUCTION_BYTES: usize = 16 * 1024;
const MAX_TITLE_CHARS: usize = 80;

const OVERFLOW_MARKERS: [&str; 5] = [
    "context length",
    "context window",
    "maximum context",
    "too many tokens",
    "reduce the length",
];

const NON_TRANSIENT_ERROR_MARKERS: [&str; 13] = [
    "api key",
    "unauthorized",
    "400",
    "401",
    "403",
    "invalid model",
    "invalid_request_error",
    "bad request",
    "insufficient_quota",
    "billing",
    "safety",
    "not found",
    "permission denied",
];

const PLAN_USAGE_TERMINAL_CODES: [&str; 7] = [
    "subscription_sharing_usage_limit_exceeded",
    "subscription_sharing_user_not_eligible",
    "subscription_sharing_unsupported_capability",
    "subscription_sharing_route_not_supported",
    "subscription_sharing_invalid_user",
    "chatpass_v2_scope_not_authorized",
    "chatpass_v2_invalid_authorization_context",
];

mod activity;
mod compaction;
mod instructions;
mod repetition;
mod tools;
mod turn;
mod worker;

#[cfg(test)]
mod tests;

use tools::{FailureTracker, ReadTracker};
pub use worker::spawn_worker;
pub(super) fn turn_deadline_exceeded(started: Instant, max_turn_secs: u64, now: Instant) -> bool {
    max_turn_secs != 0
        && now.saturating_duration_since(started) >= Duration::from_secs(max_turn_secs)
}

#[derive(Clone, Copy)]
pub(super) struct TurnClock {
    pub(super) started: Instant,
    limit: Option<Duration>,
    paused: Duration,
}

impl TurnClock {
    pub(super) fn new(started: Instant, max_secs: u64) -> Self {
        Self {
            started,
            limit: (max_secs != 0).then(|| Duration::from_secs(max_secs)),
            paused: Duration::ZERO,
        }
    }

    pub(super) fn has_deadline(&self) -> bool {
        self.limit.is_some()
    }

    pub(super) fn limit_secs(&self) -> u64 {
        self.limit.map_or(0, |d| d.as_secs())
    }

    pub(super) fn remaining(&self) -> Option<Duration> {
        let limit = self.limit?;
        let active = self.started.elapsed().saturating_sub(self.paused);
        Some(limit.saturating_sub(active))
    }

    pub(super) fn wall_clock_error(&self) -> TurnError {
        TurnError::wall_clock(anyhow!("turn exceeded {}s", self.limit_secs()))
    }

    pub(super) fn pause(&mut self, waited: Duration) {
        self.paused = self.paused.saturating_add(waited);
    }

    pub(super) fn restart(&mut self) {
        self.started = Instant::now();
        self.paused = Duration::ZERO;
    }
}

pub(super) fn tool_budget_exceeded(max_secs: u64) -> ToolRun {
    ToolRun::from_output(ToolOutput::Fail(format!(
        "tool timed out after turn exceeded {max_secs}s"
    )))
}

pub(super) struct CollectedStream {
    end: StreamEnd,
    pub(super) text: String,
    pub(super) reasoning: String,
    pub(super) tool_calls: Vec<ToolCall>,
    text_item_id: Option<ItemId>,
    reasoning_item_id: Option<ItemId>,
    pub(super) generation_ms: Option<u64>,
    pub(super) cache_read_reported: bool,
    pub(super) cache_write_reported: bool,
}

pub(in crate::multi_turn_agent) enum StreamFailure {
    Cancelled,
    WallClock,
    Provider {
        error: anyhow::Error,
        items: Vec<ItemId>,
    },
    EmptyStream {
        detail: String,
        retryable: bool,
    },
    RepetitionLoop {
        hit: repetition::RepetitionHit,
        items: Vec<ItemId>,
    },
}

pub(super) enum BudgetOutcome {
    Continue,
    Declined { detail: String },
    Cancelled,
}

pub type BoxedChatStream = Pin<Box<dyn Stream<Item = Result<ChatStreamEvent>> + Send>>;
pub type VisionSupportResolver = Arc<dyn Fn(Option<&str>, &str) -> Option<bool> + Send + Sync>;

#[async_trait]
pub trait ChatStreamer: Send + Sync {
    async fn stream_chat(
        &self,
        provider: Option<&str>,
        model: &str,
        request: ChatRequest,
        options: &ChatOptions,
    ) -> Result<BoxedChatStream>;
}

pub(super) fn start_text_item(event_tx: &mpsc::UnboundedSender<AgentEvent>) -> ItemId {
    let id = ItemId::new();
    let _ = event_tx.send(AgentEvent::ItemStarted {
        item: SessionItem::AgentMessage {
            id: id.clone(),
            text: String::new(),
        },
    });
    id
}

pub(super) fn discard_partial_items(
    event_tx: &mpsc::UnboundedSender<AgentEvent>,
    items: &[ItemId],
) {
    for item_id in items {
        let _ = event_tx.send(AgentEvent::ItemDiscarded {
            item_id: item_id.clone(),
        });
    }
}

pub(super) fn start_reasoning_item(event_tx: &mpsc::UnboundedSender<AgentEvent>) -> ItemId {
    let id = ItemId::new();
    let _ = event_tx.send(AgentEvent::ItemStarted {
        item: SessionItem::Reasoning {
            id: id.clone(),
            summary: String::new(),
        },
    });
    id
}

pub(super) fn aborted(
    event_tx: &mpsc::UnboundedSender<AgentEvent>,
    turn_id: &TurnId,
) -> (String, TurnEndReason) {
    let reason = TurnEndReason::Aborted {
        cause: AbortCause::User,
    };
    let _ = event_tx.send(AgentEvent::TurnCompleted {
        turn_id: turn_id.clone(),
        reason: reason.clone(),
    });
    (String::new(), reason)
}

pub(super) fn completed(
    event_tx: &mpsc::UnboundedSender<AgentEvent>,
    turn_id: &TurnId,
    text: String,
) -> (String, TurnEndReason) {
    let reason = TurnEndReason::Completed;
    let _ = event_tx.send(AgentEvent::TurnCompleted {
        turn_id: turn_id.clone(),
        reason: reason.clone(),
    });
    (text, reason)
}

pub(super) fn failed(
    event_tx: &mpsc::UnboundedSender<AgentEvent>,
    turn_id: &TurnId,
    error: String,
) -> (String, TurnEndReason) {
    let reason = TurnEndReason::Failed { error };
    let _ = event_tx.send(AgentEvent::TurnCompleted {
        turn_id: turn_id.clone(),
        reason: reason.clone(),
    });
    (String::new(), reason)
}

pub(super) fn tool_call_item(
    id: &ItemId,
    tool_call: &ToolCall,
    args: &str,
    effect: EffectClass,
    status: ItemStatus,
    output: Option<String>,
) -> SessionItem {
    SessionItem::ToolCall {
        id: id.clone(),
        call_id: CallId::from_raw(tool_call.call_id.clone()),
        name: tool_call.fn_name.clone(),
        args: args.to_string(),
        effect,
        status,
        output,
    }
}

const MEMORY_SECTION_MARKER: &str = "## Project memory";

fn split_memory_prompt(prompt: &str) -> (String, String) {
    match prompt.find(MEMORY_SECTION_MARKER) {
        Some(index) => (prompt[..index].to_string(), prompt[index..].to_string()),
        None => (prompt.to_string(), String::new()),
    }
}

fn stable_session_header_id(raw: &str) -> String {
    let trimmed = raw.trim();
    let normalized = if trimmed.starts_with("ses_") {
        trimmed.to_string()
    } else if let Some(rest) = trimmed.strip_prefix("ses-") {
        format!("ses_{rest}")
    } else {
        format!("ses_{trimmed}")
    };
    const MAX_HEADER_BYTES: usize = 256;
    if normalized.len() <= MAX_HEADER_BYTES {
        return normalized;
    }
    let end = floor_char_boundary(&normalized, MAX_HEADER_BYTES);
    normalized[..end].to_string()
}

pub(super) fn provider_of(model: &str) -> String {
    match model.split_once(':') {
        Some((provider, _)) if !provider.is_empty() => provider.to_string(),
        _ => "unknown".to_string(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TurnStopKind {
    Provider,
    StepLimit,
    WallClock,
    ContextOverflow,
    LoopDetected,
    Config,
}

#[derive(Debug)]
pub(super) struct TurnError {
    pub(super) code: ErrorCode,
    pub(super) stop_kind: TurnStopKind,
    pub(super) source: anyhow::Error,
    pub(super) retryable: bool,
}

impl TurnError {
    pub(super) fn provider(source: anyhow::Error) -> Self {
        Self {
            code: ErrorCode::Provider,
            stop_kind: TurnStopKind::Provider,
            source,
            retryable: false,
        }
    }

    pub(super) fn transient_provider(source: anyhow::Error) -> Self {
        Self {
            code: ErrorCode::Provider,
            stop_kind: TurnStopKind::Provider,
            source,
            retryable: true,
        }
    }

    pub(super) fn step_limit(source: anyhow::Error) -> Self {
        Self {
            code: ErrorCode::Budget,
            stop_kind: TurnStopKind::StepLimit,
            source,
            retryable: false,
        }
    }

    pub(super) fn wall_clock(source: anyhow::Error) -> Self {
        Self {
            code: ErrorCode::Budget,
            stop_kind: TurnStopKind::WallClock,
            source,
            retryable: false,
        }
    }

    pub(super) fn context_overflow(source: anyhow::Error) -> Self {
        Self {
            code: ErrorCode::ContextOverflow,
            stop_kind: TurnStopKind::ContextOverflow,
            source,
            retryable: false,
        }
    }

    pub(super) fn loop_detected(source: anyhow::Error) -> Self {
        Self {
            code: ErrorCode::LoopDetected,
            stop_kind: TurnStopKind::LoopDetected,
            source,
            retryable: false,
        }
    }

    pub(super) fn config(source: anyhow::Error) -> Self {
        Self {
            code: ErrorCode::Config,
            stop_kind: TurnStopKind::Config,
            source,
            retryable: false,
        }
    }

    pub(super) fn message(&self) -> String {
        format!("{:#}", self.source)
    }
}

impl std::fmt::Display for TurnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.source)
    }
}

impl std::error::Error for TurnError {}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PendingCompaction {
    pub(super) focus: Option<String>,
    pub(super) from_turn_id: Option<TurnId>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ProjectionOverrides {
    pub(super) verbatim_window_turns: Option<usize>,
    pub(super) reasoning_pruning: Option<bool>,
    pub(super) clear_old_tool_results: Option<bool>,
    pub(super) pinned_turns: Option<Vec<TurnId>>,
}

#[derive(Debug, Default)]
pub(super) struct AutoTitlePlan {
    pub(super) provisional_to_write: Option<String>,
    pub(super) summarize_expected_title: Option<Option<String>>,
}

#[derive(Debug, Clone)]
pub struct MultiTurnAgentConfig {
    pub max_cycles: usize,
    pub max_retries: usize,
}

impl Default for MultiTurnAgentConfig {
    fn default() -> Self {
        Self {
            max_cycles: 16,
            max_retries: 3,
        }
    }
}

pub(super) enum StepFailure {
    Cancelled,
    Error(TurnError),
}

pub(super) enum TokenBudgetCounter {
    Local(Arc<AtomicU64>),
    SubagentShared {
        used: Arc<AtomicU64>,
        parent_cap: Option<u64>,
    },
}

impl TokenBudgetCounter {
    pub(super) fn used(&self) -> &Arc<AtomicU64> {
        match self {
            Self::Local(used) | Self::SubagentShared { used, .. } => used,
        }
    }
}

pub(super) struct ProjectionCache {
    event_count: usize,
    policy: ProjectionPolicy,
    messages: Vec<ChatMessage>,
}

pub(super) struct CachedToolSchemas {
    pub(super) plan_mode: bool,
    pub(super) definitions: Vec<ToolDefinition>,
    pub(super) genai_tools: Vec<Tool>,
    pub(super) schema_tokens: u64,
}

pub struct MultiTurnAgent {
    pub(super) streamer: Arc<dyn ChatStreamer>,
    pub(super) model: String,
    pub(super) provider: Option<String>,
    pub(super) shared_model: Arc<std::sync::RwLock<String>>,
    pub(super) session_id: String,
    pub(super) chat_history: Vec<ChatMessage>,
    pub(super) tools: Vec<Box<dyn Toolset>>,
    pub(super) system_prompt: String,
    pub(super) config: MultiTurnAgentConfig,
    pub(super) cumulative_usage: Usage,
    pub(super) cumulative_cost_usd: Option<f64>,
    pub(super) harness: Option<AgentHarness>,
    pub(super) system_prompt_generation: u64,
    pub(super) logged_system_prompt: Option<String>,
    pub(super) tool_schema_tokens: u64,
    pub(super) last_prompt_tokens: Option<u64>,
    pub(super) file_changes_this_step: usize,
    projection_cache: Option<ProjectionCache>,
    pub(super) tool_schema_cache: Option<CachedToolSchemas>,
    pub(super) pressure_wasted: bool,
    pub(super) pending_steers: VecDeque<String>,
    pub(super) pending_compact: Option<PendingCompaction>,
    pub(in crate::multi_turn_agent) failure_tracker: FailureTracker,
    pub(in crate::multi_turn_agent) read_tracker: ReadTracker,
    pub(super) injected_instruction_dirs: HashSet<PathBuf>,
    pub(in crate::multi_turn_agent) outside_grants: tools::OutsideGrants,
    pub(super) sandbox_escape_grants: HashMap<String, GrantScope>,
    pub(super) interceptors: Vec<SharedInterceptor>,
    pub(super) question_cancels: usize,
    pub(super) hooks: Arc<HookEngine>,
    pub(super) post_edit_diagnostics: bool,
    pub(super) session_started: bool,
    pub(super) projection_overrides: ProjectionOverrides,
    pub(super) task_type: meerai_common::settings::TaskType,
    pub(super) subagent_factory: Option<SubagentToolFactory>,
    pub(super) subagent_agents: Vec<meerai_common::definitions::AgentDefinition>,
    pub(super) subagent_pricing: Option<crate::subagent::ModelPricingResolver>,
    pub(super) vision_resolver: Option<VisionSupportResolver>,
    pub(super) active_subagents: HashMap<ItemId, CancellationToken>,
    pub(super) memory_capture: Option<crate::memory::MemoryCapture>,
    pub(super) loop_state: Option<meerai_skills::LoopHandle>,
    last_logged_loop: Option<meerai_session::LoopState>,
    pub(super) token_counter: TokenBudgetCounter,
    pub(super) loop_auto_continue: bool,
    pub(super) auto_recovery: bool,
    pub(super) auto_approved_notified: bool,
    pub(super) secret_values_provider: Option<SecretValuesProvider>,
    pub(in crate::multi_turn_agent) turn_activity: Option<activity::TurnActivityTracker>,
}

impl std::fmt::Debug for MultiTurnAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MultiTurnAgent")
            .field("model", &self.model)
            .field("session_id", &self.session_id)
            .field("history_len", &self.chat_history.len())
            .field("tools_len", &self.tools.len())
            .field("config", &self.config)
            .field("harnessed", &self.harness.is_some())
            .finish()
    }
}

impl MultiTurnAgent {
    pub fn with_streamer(
        streamer: Arc<dyn ChatStreamer>,
        model: impl Into<String>,
        tools: Vec<Box<dyn Toolset>>,
        system_prompt: impl Into<String>,
        config: MultiTurnAgentConfig,
    ) -> Self {
        let model = model.into();
        let shared_model = Arc::new(std::sync::RwLock::new(model.clone()));
        Self {
            streamer,
            model,
            provider: None,
            shared_model,
            session_id: generate_opencode_session_id(),
            chat_history: Vec::new(),
            tools,
            system_prompt: system_prompt.into(),
            config,
            cumulative_usage: Usage::default(),
            cumulative_cost_usd: None,
            harness: None,
            system_prompt_generation: 0,
            logged_system_prompt: None,
            tool_schema_tokens: 0,
            last_prompt_tokens: None,
            file_changes_this_step: 0,
            projection_cache: None,
            tool_schema_cache: None,
            pressure_wasted: false,
            pending_steers: VecDeque::new(),
            pending_compact: None,
            failure_tracker: FailureTracker::default(),
            read_tracker: ReadTracker::default(),
            injected_instruction_dirs: HashSet::new(),
            outside_grants: tools::OutsideGrants::default(),
            sandbox_escape_grants: HashMap::new(),
            interceptors: vec![Arc::new(crate::checkpoint::CheckpointInterceptor)],
            question_cancels: 0,
            hooks: Arc::new(HookEngine::default()),
            post_edit_diagnostics: false,
            session_started: false,
            projection_overrides: ProjectionOverrides::default(),
            task_type: meerai_common::settings::TaskType::Default,
            subagent_factory: None,
            subagent_agents: Vec::new(),
            subagent_pricing: None,
            vision_resolver: None,
            active_subagents: HashMap::new(),
            memory_capture: None,
            loop_state: None,
            last_logged_loop: None,
            token_counter: TokenBudgetCounter::Local(Arc::new(AtomicU64::new(0))),
            loop_auto_continue: true,
            auto_recovery: true,
            auto_approved_notified: false,
            secret_values_provider: None,
            turn_activity: None,
        }
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn add_tool(&mut self, tool: impl Toolset + 'static) {
        self.tools.push(Box::new(tool));
        self.tool_schema_cache = None;
    }

    pub fn add_tools(&mut self, tools: Vec<Box<dyn Toolset>>) {
        self.tools.extend(tools);
        self.tool_schema_cache = None;
    }

    pub fn registered_tool_names(&self) -> Vec<String> {
        self.tools
            .iter()
            .flat_map(|toolset| toolset.definition().into_iter().map(|def| def.name))
            .collect()
    }

    pub fn tool_description(&self, name: &str) -> Option<String> {
        self.tools
            .iter()
            .flat_map(|toolset| toolset.definition())
            .find(|def| def.name == name)
            .map(|def| def.description)
    }

    pub fn subagent_child_tool_names(&self, read_only: bool) -> Vec<String> {
        let Some(factory) = &self.subagent_factory else {
            return Vec::new();
        };
        let mut names: Vec<String> = factory(read_only)
            .iter()
            .flat_map(|toolset| toolset.definition())
            .map(|definition| definition.name)
            .collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn add_interceptor(&mut self, interceptor: impl crate::intercept::Interceptor + 'static) {
        self.interceptors.push(Arc::new(interceptor));
    }

    pub fn add_shared_interceptor(&mut self, interceptor: SharedInterceptor) {
        self.interceptors.push(interceptor);
    }

    pub fn interceptors(&self) -> &[SharedInterceptor] {
        &self.interceptors
    }

    pub fn set_hooks(&mut self, hooks: Arc<HookEngine>) {
        self.hooks = hooks;
    }

    pub fn set_secret_values_provider(&mut self, provider: SecretValuesProvider) {
        self.secret_values_provider = Some(provider);
    }

    pub(super) fn current_secret_values(&self) -> Vec<String> {
        self.secret_values_provider
            .as_ref()
            .map(|provider| provider())
            .unwrap_or_default()
    }

    pub fn set_loop_handle(&mut self, state: meerai_skills::LoopHandle) {
        self.loop_state = Some(state);
    }

    pub fn loop_handle(&self) -> Option<&meerai_skills::LoopHandle> {
        self.loop_state.as_ref()
    }

    pub fn set_loop_auto_continue(&mut self, auto: bool) {
        self.loop_auto_continue = auto;
    }

    pub fn loop_auto_continue(&self) -> bool {
        self.loop_auto_continue
    }

    pub fn set_auto_recovery(&mut self, auto: bool) {
        self.auto_recovery = auto;
    }

    pub fn auto_recovery(&self) -> bool {
        self.auto_recovery
    }

    pub fn max_turn_secs(&self) -> u64 {
        self.harness
            .as_ref()
            .map_or(0, |harness| harness.config.max_turn_secs)
    }

    pub fn set_subagent_pricing_resolver(
        &mut self,
        resolver: crate::subagent::ModelPricingResolver,
    ) {
        self.subagent_pricing = Some(resolver);
    }

    pub fn set_vision_support_resolver(&mut self, resolver: VisionSupportResolver) {
        self.vision_resolver = Some(resolver);
    }

    pub(super) fn active_model_supports_vision(&self) -> bool {
        let Some(resolver) = &self.vision_resolver else {
            return true;
        };
        resolver(self.provider.as_deref(), &self.model) != Some(false)
    }

    pub(crate) fn set_subagent_token_budget(
        &mut self,
        used: Arc<AtomicU64>,
        parent_cap: Option<u64>,
    ) {
        self.token_counter = TokenBudgetCounter::SubagentShared { used, parent_cap };
    }

    pub(crate) fn subagent_parent_token_cap(&self) -> Option<u64> {
        match &self.token_counter {
            TokenBudgetCounter::SubagentShared { parent_cap, .. } => *parent_cap,
            TokenBudgetCounter::Local(_) => None,
        }
    }

    pub async fn emit_loop_updated(&mut self, event_tx: &mpsc::UnboundedSender<AgentEvent>) {
        let Some(handle) = &self.loop_state else {
            return;
        };
        let state = handle.snapshot();
        if !state.active() {
            return;
        }
        if self.last_logged_loop.as_ref() != Some(&state)
            && let Some(harness) = &self.harness
        {
            match harness
                .session
                .append(SessionEvent::LoopUpdated {
                    state: state.clone(),
                })
                .await
            {
                Ok(_) => self.last_logged_loop = Some(state.clone()),
                Err(error) => {
                    let _ = event_tx.send(AgentEvent::Error {
                        code: ErrorCode::Internal,
                        message: format!("failed to append session event: {error:#}"),
                    });
                }
            }
        }
        let _ = event_tx.send(AgentEvent::LoopUpdated { state });
    }

    pub fn set_memory_capture(&mut self, capture: crate::memory::MemoryCapture) {
        self.memory_capture = Some(capture);
    }

    pub fn set_task_type(&mut self, task_type: meerai_common::settings::TaskType) {
        self.task_type = task_type;
    }

    pub fn set_subagent_support(
        &mut self,
        factory: SubagentToolFactory,
        custom_agents: Vec<meerai_common::definitions::AgentDefinition>,
    ) {
        self.subagent_factory = Some(factory);
        self.subagent_agents = custom_agents;
    }

    pub fn set_projection_overrides(
        &mut self,
        verbatim_window_turns: Option<usize>,
        reasoning_pruning: Option<bool>,
        clear_old_tool_results: Option<bool>,
        pin_turns: Option<Vec<TurnId>>,
    ) {
        if verbatim_window_turns.is_some() {
            self.projection_overrides.verbatim_window_turns = verbatim_window_turns;
        }
        if reasoning_pruning.is_some() {
            self.projection_overrides.reasoning_pruning = reasoning_pruning;
        }
        if clear_old_tool_results.is_some() {
            self.projection_overrides.clear_old_tool_results = clear_old_tool_results;
        }
        if pin_turns.is_some() {
            self.projection_overrides.pinned_turns = pin_turns;
        }
        self.projection_cache = None;
    }

    pub(crate) async fn apply_projection_overrides(
        &mut self,
        verbatim_window_turns: Option<usize>,
        reasoning_pruning: Option<bool>,
        clear_old_tool_results: Option<bool>,
        pin_turns: Option<Vec<TurnId>>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        let previous = self
            .projection_overrides
            .pinned_turns
            .clone()
            .unwrap_or_default();
        self.set_projection_overrides(
            verbatim_window_turns,
            reasoning_pruning,
            clear_old_tool_results,
            pin_turns,
        );
        let Some(next) = self.projection_overrides.pinned_turns.clone() else {
            return;
        };
        for turn in previous.iter().filter(|turn| !next.contains(turn)) {
            self.log_event(
                event_tx,
                SessionEvent::ContextTurnPinned {
                    turn_id: turn.clone(),
                    pinned: false,
                },
            )
            .await;
        }
        for turn in next.iter().filter(|turn| !previous.contains(turn)) {
            self.log_event(
                event_tx,
                SessionEvent::ContextTurnPinned {
                    turn_id: turn.clone(),
                    pinned: true,
                },
            )
            .await;
        }
    }

    pub(crate) async fn set_turn_pinned(
        &mut self,
        turn_id: TurnId,
        pinned: bool,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        let mut pinned_turns = self
            .projection_overrides
            .pinned_turns
            .clone()
            .unwrap_or_default();
        if pinned {
            if !pinned_turns.contains(&turn_id) {
                pinned_turns.push(turn_id.clone());
            }
        } else {
            pinned_turns.retain(|turn| turn != &turn_id);
        }
        self.projection_overrides.pinned_turns = Some(pinned_turns);
        self.log_event(
            event_tx,
            SessionEvent::ContextTurnPinned { turn_id, pinned },
        )
        .await;
        self.emit_context_updated(event_tx);
    }

    pub fn cancel_subagent(&mut self, item_id: &ItemId) {
        if let Some(cancel) = self.active_subagents.get(item_id) {
            cancel.cancel();
        }
    }

    pub(crate) async fn spawn_manual_subagent(
        &mut self,
        spec: SubagentSpec,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cmd_rx: &mut mpsc::UnboundedReceiver<AgentCommand>,
        deferred: &mut VecDeque<AgentCommand>,
    ) {
        if spec.task.trim().is_empty() {
            let _ = event_tx.send(AgentEvent::Error {
                code: ErrorCode::Config,
                message: "subagent task must not be empty".to_string(),
            });
            return;
        }
        let Some(factory) = self.subagent_factory.clone() else {
            let _ = event_tx.send(AgentEvent::Error {
                code: ErrorCode::Config,
                message: "manual subagents need an attached subagent toolset".to_string(),
            });
            return;
        };
        let Some(harness) = self.harness.as_ref() else {
            let _ = event_tx.send(AgentEvent::Error {
                code: ErrorCode::Config,
                message: "manual subagents need an active session".to_string(),
            });
            return;
        };

        let item_id = ItemId::new();
        let cancel = CancellationToken::new();
        self.active_subagents
            .insert(item_id.clone(), cancel.clone());

        let (approval_tx, mut approval_rx) = mpsc::unbounded_channel();
        let (usage_tx, mut usage_rx) = mpsc::unbounded_channel();
        let (grant_tx, mut grant_rx) = mpsc::unbounded_channel();
        let (budget_tx, mut budget_rx) = mpsc::unbounded_channel();
        let bridge = SubagentBridge {
            parent_agent_id: harness.agent_id.clone(),
            parent_provider: self.provider.clone(),
            parent_session: Some(harness.session.clone()),
            event_tx: event_tx.clone(),
            approval_tx,
            usage_tx,
            grant_tx,
            budget_tx,
            cancel: cancel.clone(),
            turn_deadline: None,
            policy: ParentPolicySnapshot::from_policy(&harness.policy),
            parent_harness_config: harness.config.clone(),
            routing: harness.routing.clone(),
            parent_used_tokens: self.cumulative_usage_tokens(),
            shared_used_tokens: Arc::clone(self.token_counter.used()),
        };

        let mut toolset =
            SubagentToolset::new(self.streamer.clone(), self.shared_model.clone(), factory)
                .with_custom_agents(self.subagent_agents.clone())
                .with_hooks(self.hooks.clone());
        if let Some(resolver) = &self.subagent_pricing {
            toolset = toolset.with_pricing_resolver(Arc::clone(resolver));
        }

        let mut args = serde_json::json!({
            "agent": spec.agent,
            "task": spec.task,
            "item_id": item_id.to_string(),
        });
        if let Some(name) = spec.name {
            args["name"] = serde_json::Value::String(name);
        }
        if let Some(model) = spec.model {
            args["model"] = serde_json::Value::String(model);
        }
        if let Some(mode) = spec.approval_mode {
            args["approval_mode"] = serde_json::Value::String(mode.label().to_string());
        }
        if let Some(tools) = spec.allowed_tools {
            args["allowed_tools"] = serde_json::json!(tools);
        }
        if let Some(steps) = spec.max_steps {
            args["max_steps"] = serde_json::json!(steps);
        }
        if let Some(tokens) = spec.max_tokens {
            args["max_tokens"] = serde_json::json!(tokens);
        }
        if let Some(cost) = spec.max_cost_usd {
            args["max_cost_usd"] = serde_json::json!(cost);
        }
        let args = args.to_string();

        let mut run = std::pin::pin!(
            SUBAGENT_BRIDGE.scope(bridge, toolset.invoke_structured("subagent-run", &args))
        );

        loop {
            tokio::select! {
                result = &mut run => {
                    if let Err(error) = result {
                        let _ = event_tx.send(AgentEvent::Error {
                            code: ErrorCode::Tool,
                            message: format!("manual subagent failed: {error:?}"),
                        });
                    }
                    break;
                }
                Some(request) = approval_rx.recv() => {
                    let request_id = request.request.request_id.clone();
                    let _ = event_tx.send(AgentEvent::ApprovalRequested {
                        request: request.request.clone(),
                    });
                    self.log_event(
                        event_tx,
                        SessionEvent::ApprovalRequested {
                            request_id: request_id.clone(),
                            kind: request.request.kind,
                            preview: request.request.preview.clone(),
                        },
                    )
                    .await;
                    let outcome = self
                        .await_decision(
                            &request_id,
                            event_tx,
                            &cancel,
                            Some(cmd_rx),
                            &mut TurnClock::new(Instant::now(), 0),
                        )
                        .await;
                    let _ = request.reply.send((outcome.decision, outcome.scope));
                }
                Some((usage, step_cost)) = usage_rx.recv() => {
                    self.cumulative_usage.add(usage);
                    let delta = step_cost.or_else(|| self.estimated_cost(usage));
                    let cumulative_cost_usd =
                        accumulate_cost(&mut self.cumulative_cost_usd, delta);
                    let _ = event_tx.send(AgentEvent::UsageUpdated {
                        usage,
                        cumulative: self.cumulative_usage,
                        est_cost_usd: cumulative_cost_usd,
                        tokens_per_sec: None,
                    });
                }
                Some(grant) = grant_rx.recv() => {
                    if let Some(harness) = self.harness.as_mut() {
                        harness.policy.record_grant(grant);
                    }
                }
                Some(update) = budget_rx.recv() => {
                    if let Some(harness) = self.harness.as_mut() {
                        match update {
                            SubagentBudgetUpdate::Unlimited => {
                                harness.config.max_session_tokens = None;
                            }
                            SubagentBudgetUpdate::Increase(delta) => {
                                if let Some(cap) = harness.config.max_session_tokens {
                                    harness.config.max_session_tokens =
                                        Some(cap.saturating_add(delta));
                                }
                            }
                        }
                    }
                }
                Some(command) = cmd_rx.recv() => {
                    match command {
                        AgentCommand::CancelSubagent { item_id: id } if id == item_id => {
                            cancel.cancel();
                        }
                        AgentCommand::Cancel | AgentCommand::Quit => cancel.cancel(),
                        other => deferred.push_back(other),
                    }
                }
            }
        }

        self.active_subagents.remove(&item_id);
    }

    pub fn set_post_edit_diagnostics(&mut self, enabled: bool) {
        self.post_edit_diagnostics = enabled;
    }

    pub fn hooks(&self) -> &HookEngine {
        &self.hooks
    }

    pub async fn start_session(&mut self, event_tx: &mpsc::UnboundedSender<AgentEvent>) {
        if self.session_started {
            return;
        }
        self.session_started = true;
        self.run_hook(
            HookEvent::SessionStart,
            HookArgs {
                turn_id: None,
                ..HookArgs::default()
            },
            event_tx,
        )
        .await;
        self.emit_loop_updated(event_tx).await;
    }

    pub async fn end_session(&mut self, event_tx: &mpsc::UnboundedSender<AgentEvent>) {
        if !self.session_started {
            return;
        }
        self.session_started = false;
        self.run_hook(
            HookEvent::SessionEnd,
            HookArgs {
                turn_id: None,
                ..HookArgs::default()
            },
            event_tx,
        )
        .await;
    }

    pub(super) fn run_before_step(&self, plan: &mut StepPlan) -> StepAction {
        for interceptor in &self.interceptors {
            if let StepAction::Stop { reason } = interceptor.before_step(plan) {
                return StepAction::Stop { reason };
            }
        }
        StepAction::Continue
    }

    pub(super) fn run_after_tool(&self, outcome: &ToolOutcome) -> Vec<String> {
        self.interceptors
            .iter()
            .filter_map(|interceptor| interceptor.after_tool(outcome))
            .collect()
    }

    pub(super) async fn run_before_tool(
        &self,
        plan: &ToolPlan<'_>,
        ctx: &ToolContext<'_>,
    ) -> Vec<SessionEvent> {
        let mut events = Vec::new();
        for interceptor in &self.interceptors {
            events.extend(interceptor.before_tool(plan, ctx).await);
        }
        events
    }

    pub(super) fn run_turn_stopping(&self, turn_id: &TurnId, step_index: usize) -> Option<String> {
        for interceptor in &self.interceptors {
            if let TurnStopAction::Continue { reason } =
                interceptor.turn_stopping(turn_id, step_index)
            {
                return Some(reason);
            }
        }
        None
    }

    async fn rollback_after_verify_failure(
        &self,
        turn_id: &TurnId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Option<String> {
        let harness = self.harness.as_ref()?;
        if !harness.config.rollback_on_verify_failure {
            return None;
        }
        if harness.policy.mode() != ApprovalMode::Auto {
            return Some(
                "Automatic rollback is off outside auto mode; use /rewind to restore the turn."
                    .to_string(),
            );
        }
        let store = harness.session.snapshot_store()?;
        let report = match store
            .restore(turn_id, harness.policy.workspace_root())
            .await
        {
            Ok(report) => report,
            Err(error) => {
                self.log_event(
                    event_tx,
                    SessionEvent::Error {
                        code: ErrorCode::Internal,
                        message: format!("rollback failed: {error:#}"),
                        retryable: false,
                    },
                )
                .await;
                return None;
            }
        };
        if report.restored.is_empty() && report.deleted.is_empty() {
            return None;
        }
        let mut changed = report.restored;
        changed.extend(report.deleted);
        let count = changed.len();
        self.log_event(
            event_tx,
            SessionEvent::RewindApplied {
                turn_id: turn_id.clone(),
                scope: RewindScope::Code,
                restored: changed,
                replaced: None,
            },
        )
        .await;
        Some(format!(
            "Verify failed. Rolled back {count} file(s) to the turn snapshot. Retry from the clean state."
        ))
    }

    pub(super) fn set_activity_step(&mut self, step: usize) {
        if let Some(tracker) = &mut self.turn_activity {
            tracker.set_step(step);
        }
    }

    pub(super) fn enter_activity_phase(
        &mut self,
        phase: TurnPhase,
        detail: Option<String>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        if let Some(tracker) = &mut self.turn_activity {
            tracker.enter(phase, detail, event_tx);
        }
    }

    pub(super) fn finish_turn_activity(&mut self, event_tx: &mpsc::UnboundedSender<AgentEvent>) {
        if let Some(tracker) = &mut self.turn_activity {
            tracker.finish(event_tx);
        }
    }

    pub(super) async fn run_hook(
        &mut self,
        event: HookEvent,
        payload: HookArgs<'_>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> HookReport {
        self.run_hook_with_error(event, payload, event_tx).await
    }

    pub(super) async fn run_hook_with_error(
        &mut self,
        event: HookEvent,
        payload: HookArgs<'_>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> HookReport {
        if self.hooks.is_empty() {
            return HookReport::default();
        }
        let Some(harness) = &self.harness else {
            return HookReport::default();
        };
        let cwd = harness.policy.workspace_root().to_path_buf();
        let session_id = harness.session.id().as_str().to_string();
        self.enter_activity_phase(
            TurnPhase::RunningHook,
            Some(event.as_str().to_string()),
            event_tx,
        );
        let ctx = HookContext {
            session_id: &session_id,
            turn_id: payload.turn_id,
            tool_name: payload.tool_name,
            tool_input: payload.tool_input,
            tool_output: payload.tool_output,
            prompt: payload.prompt,
            error: payload.error,
            cwd: &cwd,
        };
        let report = self.hooks.run(event, &ctx).await;
        for firing in &report.firings {
            self.log_event(event_tx, firing.clone().into_session_event())
                .await;
            let _ = event_tx.send(AgentEvent::HookCompleted {
                event: firing.event,
                decision: firing.decision,
                reason: firing.reason.clone(),
            });
        }
        report
    }

    pub(super) fn note_routing_cost(&self, cost: Option<f64>) {
        if let Some(coordinator) = self
            .harness
            .as_ref()
            .and_then(|harness| harness.routing.clone())
            && let Some(cost) = cost
        {
            coordinator.note_cost(cost);
        }
    }

    pub(super) async fn record_usage_row(
        &self,
        turn_id: Option<&meerai_session::TurnId>,
        usage: &Usage,
        est_cost_usd: Option<f64>,
    ) {
        let Some(harness) = self.harness.as_ref() else {
            return;
        };
        let provider = crate::routing::provider_of(&self.model);
        let _ = harness
            .session
            .record_usage_for_agent(
                turn_id,
                harness.agent_id.as_deref(),
                &provider,
                &self.model,
                None,
                usage,
                est_cost_usd,
            )
            .await;
    }

    pub(super) fn estimated_cost(&self, usage: Usage) -> Option<f64> {
        let pricing = self.harness.as_ref()?.config.token_pricing?;
        Some(pricing.cost_usd(usage))
    }
}

pub(super) fn accumulate_cost(total: &mut Option<f64>, delta: Option<f64>) -> Option<f64> {
    if let Some(step) = delta.filter(|value| value.is_finite() && *value >= 0.0) {
        *total = Some(total.unwrap_or(0.0) + step);
    }
    *total
}

pub(super) fn step_output_speed(
    completion_tokens: Option<i32>,
    generation_ms: Option<u64>,
) -> Option<f64> {
    let tokens = completion_tokens.filter(|tokens| *tokens > 0)?;
    let ms = generation_ms.filter(|ms| *ms > 0)?;
    let speed = tokens as f64 / (ms as f64 / 1000.0);
    (speed.is_finite() && speed > 0.0).then_some(speed)
}

impl MultiTurnAgent {
    pub fn streamer(&self) -> Arc<dyn ChatStreamer> {
        self.streamer.clone()
    }

    pub fn model_handle(&self) -> Arc<std::sync::RwLock<String>> {
        self.shared_model.clone()
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn set_model(&mut self, model: impl Into<String>) {
        self.model = model.into();
        *self
            .shared_model
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = self.model.clone();
    }

    pub fn set_provider(&mut self, provider: impl Into<String>) {
        self.provider = Some(provider.into());
    }

    pub fn system_prompt(&self) -> &str {
        &self.system_prompt
    }

    pub fn set_system_prompt(&mut self, system_prompt: impl Into<String>) {
        self.system_prompt = system_prompt.into();
        self.projection_cache = None;
    }

    pub fn set_context_window_tokens(&mut self, tokens: u64) {
        if let Some(harness) = &mut self.harness {
            harness.config.context_window_tokens = tokens;
        }
    }

    pub fn set_effort_levels(&mut self, levels: Option<Vec<EffortLevel>>) {
        if let Some(harness) = &mut self.harness {
            harness.config.effort_levels = levels;
        }
    }

    pub fn set_sampling(&mut self, effort: Option<EffortLevel>, temperature: Option<f32>) {
        if let Some(harness) = &mut self.harness {
            if let Some(effort) = effort {
                harness.config.effort = Some(effort);
            }
            harness.config.temperature = temperature
                .and_then(|value| meerai_common::settings::Temperature::new(value).effective());
        }
    }

    pub fn set_sampling_and_emit(
        &mut self,
        effort: Option<EffortLevel>,
        temperature: Option<f32>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        self.set_sampling(effort, temperature);
        let (effort, temperature) = self
            .harness
            .as_ref()
            .map(|harness| (harness.config.effort, harness.config.temperature))
            .unwrap_or((None, None));
        if let Some(harness) = self.harness.as_ref() {
            let session = harness.session.clone();
            let effort_text = effort.map(|level| level.keyword().to_string());
            let write_temperature = temperature.filter(|value| value.is_finite());
            tokio::spawn(async move {
                let _ = session.set_sampling(effort_text, write_temperature).await;
            });
        }
        let _ = event_tx.send(AgentEvent::SamplingUpdated {
            effort,
            temperature,
        });
    }

    pub fn set_plan_usage(&mut self, plan_usage: bool) {
        if let Some(harness) = &mut self.harness {
            harness.config.plan_usage = plan_usage;
        }
    }

    pub(super) async fn persist_model(&self) {
        if let Some(harness) = &self.harness {
            let model = self
                .model
                .rsplit_once("::")
                .map(|(_, bare)| bare)
                .unwrap_or(self.model.as_str());
            let _ = harness.session.set_model(model.to_string()).await;
            if let Some(provider) = self.provider.as_deref() {
                let _ = harness.session.set_provider(provider.to_string()).await;
            }
        }
    }

    pub(super) fn effective_system_prompt(&self) -> String {
        crate::prompt::append_model_identity(self.system_prompt.clone(), &self.model)
    }

    pub fn set_permission_mode(&mut self, mode: ApprovalMode) {
        if let Some(harness) = &mut self.harness {
            harness.policy.set_mode(mode);
        }
    }

    pub fn history(&self) -> &[ChatMessage] {
        &self.chat_history
    }

    pub fn set_harness(&mut self, harness: AgentHarness) {
        let events = harness.session.events();
        let seeded = events.iter().rev().find_map(|logged| match &logged.event {
            SessionEvent::UsageUpdated { cumulative, .. } => Some(*cumulative),
            _ => None,
        });
        if let Some(usage) = seeded {
            self.cumulative_usage = usage;
        }
        if let TokenBudgetCounter::Local(used) = &self.token_counter {
            used.store(self.cumulative_usage_tokens(), Ordering::Relaxed);
        }
        self.session_id = stable_session_header_id(harness.session.id().as_str());
        if let Some((logged_prompt, generation)) = meerai_session::last_system_message(&events) {
            self.logged_system_prompt = Some(logged_prompt);
            self.system_prompt_generation = generation;
        }
        self.harness = Some(harness);
        if let Some(usage) = seeded {
            self.cumulative_cost_usd = self.estimated_cost(usage);
        }
        self.projection_cache = None;
    }

    pub fn harness(&self) -> Option<&AgentHarness> {
        self.harness.as_ref()
    }

    pub fn harness_mut(&mut self) -> Option<&mut AgentHarness> {
        self.harness.as_mut()
    }

    pub(crate) fn set_max_session_tokens(&mut self, max_tokens: Option<u64>) {
        if let Some(harness) = &mut self.harness {
            harness.config.max_session_tokens = max_tokens;
        }
    }

    pub(crate) fn cumulative_usage_tokens(&self) -> u64 {
        self.cumulative_usage
            .total_tokens
            .map(|tokens| tokens.max(0) as u64)
            .unwrap_or(0)
    }

    pub(super) fn auto_title_plan(&self, prompt: &str) -> AutoTitlePlan {
        let Some(harness) = self.harness.as_ref() else {
            return AutoTitlePlan::default();
        };
        let has_user_message = harness.session.events().iter().any(|logged| {
            matches!(
                &logged.event,
                SessionEvent::UserMessage {
                    source: InputSource::User,
                    ..
                }
            )
        });
        if has_user_message {
            return AutoTitlePlan::default();
        }
        let existing = harness.session.meta().title;
        let provisional_to_write = if existing.is_none() {
            instructions::session_title(prompt)
        } else {
            None
        };
        let summarize_expected_title = if !harness.config.auto_title {
            None
        } else {
            match existing {
                None => Some(provisional_to_write.clone()),
                Some(ref current) if instructions::is_provisional_prompt_title(current, prompt) => {
                    Some(Some(current.clone()))
                }
                Some(_) => None,
            }
        };
        AutoTitlePlan {
            provisional_to_write,
            summarize_expected_title,
        }
    }

    pub(super) fn reload_config(
        &mut self,
        rules: Option<Vec<PermissionRule>>,
        context: Option<ContextSettings>,
        effort_levels: Option<Vec<EffortLevel>>,
        system_prompt: String,
    ) {
        if let Some(harness) = self.harness.as_mut() {
            let mode = harness.policy.mode();
            let workspace = harness.policy.workspace_root().to_path_buf();
            let extra_roots = harness.policy.extra_roots().to_vec();
            let default_sensitive = harness.policy.default_sensitive_rules_enabled();
            let dir_rules = harness.policy.dir_rules().to_vec();
            let tool_rules = harness.policy.tool_rules().to_vec();
            let capability_allows = harness.policy.capability_allows().to_vec();
            let agent_rules = harness.policy.agent_rules().to_vec();
            let session_artifact_owner =
                harness.policy.session_artifact_owner().map(str::to_string);
            let mut policy = PolicyEngine::new(mode)
                .with_workspace_root(workspace)
                .with_extra_roots(extra_roots)
                .with_default_sensitive_rules(default_sensitive)
                .with_dir_rules(dir_rules)
                .with_tool_rules(tool_rules)
                .with_capability_allows(capability_allows);
            if let Some(owner) = session_artifact_owner {
                policy = policy.with_session_artifact_owner(owner);
            }
            if let Some(rules) = rules {
                policy = policy.with_rules(rules);
            }
            if !agent_rules.is_empty() {
                policy = policy.with_agent_rules(agent_rules);
            }
            harness.policy = policy;
            let token_pricing = harness.config.token_pricing;
            let plan_usage = harness.config.plan_usage;
            let auto_title = harness.config.auto_title;
            let context_window = harness.config.context_window_tokens;
            let routing = harness.config.routing.clone();
            harness.config = HarnessConfig::from_context_settings(context.as_ref());
            if effort_levels.is_some() {
                harness.config.effort_levels = effort_levels;
            }
            harness.config.token_pricing = token_pricing;
            harness.config.plan_usage = plan_usage;
            harness.config.auto_title = auto_title;
            harness.config.routing = routing;
            if context
                .as_ref()
                .and_then(|context| context.context_window_tokens)
                .is_none()
            {
                harness.config.context_window_tokens = context_window;
            }
            if let Some(coordinator) = &harness.routing {
                coordinator.set_provider_limits(&harness.config.routing);
                coordinator.set_cap(
                    harness
                        .config
                        .routing
                        .route(&meerai_common::settings::TaskType::Default)
                        .and_then(|route| route.max_cost_usd),
                );
            }
        }
        self.post_edit_diagnostics = context
            .as_ref()
            .and_then(|context| context.post_edit_diagnostics)
            .unwrap_or(false);
        if system_prompt != self.system_prompt {
            self.system_prompt = system_prompt;
            self.system_prompt_generation = self.system_prompt_generation.wrapping_add(1);
            self.logged_system_prompt = None;
            self.projection_cache = None;
        }
    }

    pub async fn rewind(&mut self, turn_id: &TurnId, scope: RewindScope) -> Result<Vec<String>> {
        let Some(harness) = self.harness.as_ref() else {
            anyhow::bail!("no session to rewind");
        };
        let turns = harness.session.turns_from(turn_id)?;
        let workspace = harness.policy.workspace_root().to_path_buf();
        let store = harness.session.snapshot_store();
        let mut restored = Vec::new();
        let mut restored_paths = Vec::new();

        if matches!(scope, RewindScope::Both | RewindScope::Code)
            && let Some(store) = store
        {
            let report = store.restore_turns(&turns, &workspace).await?;
            let mut changed = report.restored;
            changed.extend(report.deleted);
            restored = changed
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            restored_paths = changed;
        }

        if let Some(harness) = self.harness.as_ref() {
            harness
                .session
                .rewind(turn_id, scope, restored_paths)
                .await?;
        }

        if matches!(scope, RewindScope::Both | RewindScope::Conversation) {
            self.clear_rewind_state();
        }
        Ok(restored)
    }

    pub async fn reset_conversation(&mut self) -> Result<()> {
        if let Some(harness) = self.harness.as_ref() {
            harness.session.reset_conversation().await?;
        }
        self.clear_rewind_state();
        Ok(())
    }

    fn clear_rewind_state(&mut self) {
        self.chat_history.clear();
        self.pending_steers.clear();
        self.pending_compact = None;
        self.last_prompt_tokens = None;
        self.projection_cache = None;
        self.failure_tracker = FailureTracker::default();
        self.read_tracker = ReadTracker::default();
        self.injected_instruction_dirs.clear();
        self.outside_grants.clear();
        self.outside_grants.sync_to(&self.tools, &[]);
        self.sandbox_escape_grants.clear();
        self.question_cancels = 0;
        self.auto_approved_notified = false;
    }

    pub(super) fn heal_chat_history_dangling_tool_calls(&mut self) {
        let mut pending: Vec<String> = Vec::new();
        for message in &self.chat_history {
            let calls = message.content.tool_calls();
            if !calls.is_empty() {
                pending = calls.into_iter().map(|call| call.call_id.clone()).collect();
            }
            for response in message.content.tool_responses() {
                pending.retain(|id| id != &response.call_id);
            }
        }
        for call_id in pending {
            self.chat_history.push(ChatMessage::from(ToolResponse::new(
                call_id,
                "Error: tool execution interrupted before completion",
            )));
        }
    }

    pub fn reset(&mut self) {
        self.chat_history.clear();
        self.session_id = generate_opencode_session_id();
        self.cumulative_usage = Usage::default();
        self.cumulative_cost_usd = None;
        if let TokenBudgetCounter::Local(used) = &self.token_counter {
            used.store(0, Ordering::Relaxed);
        }
        self.pending_steers.clear();
        self.pending_compact = None;
        self.failure_tracker = FailureTracker::default();
        self.read_tracker = ReadTracker::default();
        self.injected_instruction_dirs.clear();
        self.outside_grants.clear();
        self.outside_grants.sync_to(&self.tools, &[]);
        self.sandbox_escape_grants.clear();
        self.question_cancels = 0;
        self.last_prompt_tokens = None;
        self.session_started = false;
        self.projection_cache = None;
    }

    pub async fn prompt(&mut self, prompt: &str) -> Result<String> {
        let (tx, _rx) = mpsc::unbounded_channel();
        self.prompt_streaming(prompt, &tx, CancellationToken::new())
            .await
    }

    pub async fn prompt_streaming(
        &mut self,
        prompt: &str,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: CancellationToken,
    ) -> Result<String> {
        let (_, outcome) = self
            .run_turn(prompt, Vec::new(), event_tx, cancel, None)
            .await;
        outcome.map(|(text, _)| text).map_err(|err| err.source)
    }

    pub async fn prompt_streaming_with_commands(
        &mut self,
        prompt: &str,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: CancellationToken,
        commands: &mut mpsc::UnboundedReceiver<AgentCommand>,
    ) -> Result<String> {
        let (_, outcome) = self
            .run_turn(prompt, Vec::new(), event_tx, cancel, Some(commands))
            .await;
        outcome.map(|(text, _)| text).map_err(|err| err.source)
    }

    pub(super) fn projection_policy(&self) -> ProjectionPolicy {
        const CACHE_CLEAR_EPOCH_TURNS: usize = 4;
        match &self.harness {
            Some(harness) => ProjectionPolicy {
                strip_ephemera: true,
                prune_reasoning: self
                    .projection_overrides
                    .reasoning_pruning
                    .unwrap_or(harness.config.reasoning_pruning),
                verbatim_window_turns: self
                    .projection_overrides
                    .verbatim_window_turns
                    .unwrap_or(harness.config.verbatim_window_turns),
                clear_old_tool_results: self
                    .projection_overrides
                    .clear_old_tool_results
                    .unwrap_or(true),
                clear_epoch_turns: if harness.config.prompt_caching && !harness.config.plan_usage {
                    CACHE_CLEAR_EPOCH_TURNS
                } else {
                    1
                },
                include_system_messages: false,
                pinned_turns: self
                    .projection_overrides
                    .pinned_turns
                    .clone()
                    .unwrap_or_default(),
            },
            None => ProjectionPolicy {
                strip_ephemera: true,
                prune_reasoning: self.projection_overrides.reasoning_pruning.unwrap_or(true),
                verbatim_window_turns: self.projection_overrides.verbatim_window_turns.unwrap_or(4),
                clear_old_tool_results: self
                    .projection_overrides
                    .clear_old_tool_results
                    .unwrap_or(true),
                clear_epoch_turns: 1,
                include_system_messages: true,
                pinned_turns: self
                    .projection_overrides
                    .pinned_turns
                    .clone()
                    .unwrap_or_default(),
            },
        }
    }

    pub fn context_breakdown(&self) -> Option<ContextBreakdown> {
        let harness = self.harness.as_ref()?;
        let policy = self.projection_policy();
        let mut breakdown = context_breakdown(
            &harness.session.events(),
            &policy,
            harness.config.context_window_tokens,
            harness.config.high_watermark_pct,
        );
        let (prompt, memory) = split_memory_prompt(&self.effective_system_prompt());
        breakdown.system_prompt_tokens = estimate_tokens(&prompt);
        breakdown.memory_tokens = estimate_tokens(&memory);
        breakdown.tool_schemas_tokens = self.tool_schema_tokens;
        breakdown.recompute_total();
        Some(breakdown)
    }

    pub fn emit_context_updated(&self, event_tx: &mpsc::UnboundedSender<AgentEvent>) {
        if let Some(breakdown) = self.context_breakdown() {
            let _ = event_tx.send(AgentEvent::ContextUpdated { breakdown });
        }
    }

    pub(super) fn request_messages(&mut self) -> Vec<ChatMessage> {
        if self.harness.is_none() {
            return self.chat_history.clone();
        }
        let policy = self.projection_policy();
        let event_count = self
            .harness
            .as_ref()
            .map(|harness| harness.session.event_count())
            .unwrap_or(0);
        if let Some(cache) = &self.projection_cache
            && cache.event_count == event_count
            && cache.policy == policy
        {
            return cache.messages.clone();
        }
        let messages = self
            .harness
            .as_ref()
            .expect("checked above")
            .session
            .derive_messages(&policy);
        self.projection_cache = Some(ProjectionCache {
            event_count,
            policy,
            messages: messages.clone(),
        });
        messages
    }

    async fn sync_system_message(&mut self, event_tx: &mpsc::UnboundedSender<AgentEvent>) {
        if self.harness.is_none() {
            return;
        }

        let prompt = self.effective_system_prompt();
        let changed = match &self.logged_system_prompt {
            Some(previous) => previous != &prompt,
            None => true,
        };
        if !changed {
            return;
        }

        if self.logged_system_prompt.is_some() {
            self.system_prompt_generation += 1;
        }
        self.logged_system_prompt = Some(prompt.clone());

        if prompt.is_empty() {
            return;
        }

        self.log_event(
            event_tx,
            SessionEvent::SystemMessage {
                sections: vec![PromptSection {
                    label: "instructions".to_string(),
                    content: prompt,
                }],
                generation: self.system_prompt_generation,
            },
        )
        .await;
    }

    pub(super) async fn enforce_turn_deadline(
        &mut self,
        clock: &TurnClock,
        turn_id: &TurnId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Option<(String, TurnEndReason)> {
        let max_turn_secs = clock.limit_secs();
        if clock.remaining().is_some_and(|left| !left.is_zero()) {
            return None;
        }
        if max_turn_secs == 0 {
            return None;
        }

        let message = format!("turn exceeded {max_turn_secs}s");
        let _ = event_tx.send(AgentEvent::Error {
            code: ErrorCode::Budget,
            message: message.clone(),
        });
        self.log_event(
            event_tx,
            SessionEvent::Error {
                code: ErrorCode::Budget,
                message: message.clone(),
                retryable: false,
            },
        )
        .await;
        self.finish_turn_activity(event_tx);
        Some(failed(event_tx, turn_id, message))
    }

    pub(super) async fn log_step_ended(
        &self,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        step_id: &StepId,
        finish: StepFinish,
    ) {
        self.log_event(
            event_tx,
            SessionEvent::StepEnded {
                step_id: step_id.clone(),
                finish,
            },
        )
        .await;
    }

    pub(super) async fn emit_circuit_breaker(
        &self,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        kind: BreakerKind,
        action: BreakerAction,
        detail: Option<String>,
    ) {
        self.log_event(event_tx, SessionEvent::CircuitBreaker { kind, action })
            .await;
        let _ = event_tx.send(AgentEvent::CircuitBreaker {
            kind,
            action,
            detail,
        });
    }

    pub(super) async fn emit_runtime_note(
        &mut self,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        text: String,
    ) {
        if self.harness.is_some() {
            self.log_event(
                event_tx,
                SessionEvent::UserMessage {
                    source: InputSource::RuntimeContext,
                    content: vec![ContentBlock::Text(text)],
                },
            )
            .await;
        } else {
            self.chat_history.push(ChatMessage::user(text));
        }
    }

    pub(super) async fn log_event(
        &self,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        event: SessionEvent,
    ) {
        let Some(harness) = &self.harness else {
            return;
        };
        if let Err(error) = harness.session.append(event).await {
            let _ = event_tx.send(AgentEvent::Error {
                code: ErrorCode::Internal,
                message: format!("failed to append session event: {error:#}"),
            });
        }
    }
}
