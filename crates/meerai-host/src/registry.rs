use crate::diff::{FileChangeEntry, UnifiedLine, tool_edit_diff};
use crate::session::{
    Backend, HostInfoSnapshot, HostMcpAuthEvent, HostMcpServerInfo, HostReloadOutcome,
    OpenedSession, ResolvedAgentApplication, ResolvedSkillApplication,
};
use meerai_agents::{
    AgentCommand, AgentEvent, ApprovalRequest, ErrorCode, ItemDelta, ItemId, ItemStatus,
    QuestionAnswer, QuestionPrompt, QuestionRequest, RewindScope, SessionItem, TurnActivity,
    TurnEndReason, TurnId, Usage,
};
use meerai_core::EffectClass;
use meerai_core::env::now_millis;
use meerai_policy::ApprovalMode;
use meerai_session::replay::{
    ReplayEntry, ToolCallStatus, replay_from_events, session_timing_from_events,
    session_usage_from_events,
};
use meerai_session::{
    ApprovalDecision, GrantScope, InputSource, LoggedEvent, RequestId, SessionEvent, SessionId,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;

mod config;

pub use config::ModelSampling;
pub use turns::{
    attachment_images, format_display_with_attachments, format_prompt_with_attachments,
    normalize_prompt_attachments,
};
mod events_input;
mod events_items;
mod events_meta;
mod events_turn;
mod input;
mod notify;
mod open;
mod shell;
mod tui;
mod turns;
pub const CAPACITY: usize = 4096;
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
const TITLE_MAX_CHARS: usize = 80;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostError {
    SessionNotFound(SessionId),
    Busy,
    NotRunning,
    UnsupportedBackend(String),
    EmptyPrompt,
    StaleRequest(RequestId),
    InvalidInput(String),
    WorkerClosed,
    Poisoned,
}
impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SessionNotFound(id) => write!(f, "session not found: {id}"),
            Self::Busy => write!(f, "session is busy"),
            Self::NotRunning => write!(f, "session has no active turn"),
            Self::UnsupportedBackend(msg) => write!(f, "{msg}"),
            Self::EmptyPrompt => write!(f, "prompt must not be empty"),
            Self::StaleRequest(id) => write!(f, "stale or unknown request: {id}"),
            Self::InvalidInput(msg) => write!(f, "{msg}"),
            Self::WorkerClosed => write!(f, "session worker is closed"),
            Self::Poisoned => write!(f, "session registry lock was poisoned"),
        }
    }
}
impl std::error::Error for HostError {}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Idle,
    Running,
    WaitingApproval,
    WaitingQuestion,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageStatsSnapshot {
    pub prompt_tokens: Option<i32>,
    pub completion_tokens: Option<i32>,
    pub total_tokens: Option<i32>,
    pub cached_tokens: Option<i32>,
    pub cache_creation_tokens: Option<i32>,
    pub est_cost_usd: Option<f64>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnMetricsSnapshot {
    pub turn_count: usize,
    pub tool_calls: usize,
    pub session_prompt_tokens: u64,
    pub session_completion_tokens: u64,
    pub session_total_tokens: u64,
    pub session_cached_tokens: u64,
    pub session_cache_creation_tokens: u64,
    pub last_turn_ms: Option<u64>,
    pub tokens_per_sec: Option<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptSourceKind {
    User,
    Chain,
    Schedule,
    Webhook,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PromptAttachmentKind {
    File,
    Dir,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptAttachment {
    pub path: String,
    pub kind: PromptAttachmentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum LiveEntry {
    User {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<TurnId>,
        text: String,
        #[serde(default)]
        at_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<PromptSourceKind>,
    },
    Assistant {
        id: String,
        text: String,
        reasoning: String,
        #[serde(default)]
        at_ms: u64,
    },
    System {
        id: String,
        text: String,
    },
    Error {
        id: String,
        message: String,
    },
    ToolCall {
        id: String,
        name: String,
        #[serde(default)]
        args: String,
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edit_diff: Option<Vec<UnifiedLine>>,
    },
    Subagent {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        agent: String,
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        report: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        child_session_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(default)]
        approval_mode: String,
        #[serde(default)]
        steps_used: usize,
        #[serde(default)]
        max_steps: usize,
        #[serde(default)]
        usage: Usage,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        est_cost_usd: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        active_tool: Option<String>,
    },
    Question {
        id: String,
        questions: Vec<QuestionPrompt>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answers: Option<Vec<QuestionAnswer>>,
        resolved: bool,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveShellRun {
    pub id: String,
    pub command: String,
    pub started_at_ms: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSessionSummary {
    pub session_id: SessionId,
    pub title: Option<String>,
    pub backend: Backend,
    pub provider: String,
    pub model: String,
    pub approval_mode: ApprovalMode,
    pub status: SessionStatus,
    pub active_turn_id: Option<TurnId>,
    pub active_tool: Option<String>,
    pub turn_started_at_ms: Option<u64>,
    #[serde(default)]
    pub effort: Option<meerai_common::settings::EffortLevel>,
    #[serde(default)]
    pub temperature: Option<meerai_common::settings::Temperature>,
    pub user_shell_running: bool,
    #[serde(default)]
    pub transient: bool,
    #[serde(default)]
    pub shell_runs: Vec<LiveShellRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiveSessionDetail {
    pub summary: LiveSessionSummary,
    pub entries: Vec<LiveEntry>,
    #[serde(default)]
    pub dropped_entries: usize,
    pub streaming_item_id: Option<String>,
    pub streaming_text: String,
    pub streaming_reasoning: String,
    pub pending_approvals: Vec<ApprovalRequest>,
    pub pending_questions: Vec<QuestionRequest>,
    pub usage: UsageStatsSnapshot,
    pub metrics: TurnMetricsSnapshot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<meerai_session::ContextBreakdown>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_state: Option<meerai_session::LoopState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_activity: Option<TurnActivity>,
}

#[derive(Clone, Debug)]
pub enum SessionLifecycleEvent {
    TurnStarted {
        session_id: SessionId,
        turn_id: TurnId,
        model: String,
    },
    TurnCompleted {
        session_id: SessionId,
        turn_id: TurnId,
        reason: TurnEndReason,
    },
    ApprovalRequested {
        session_id: SessionId,
        request: ApprovalRequest,
    },
    ApprovalResolved {
        session_id: SessionId,
        request_id: RequestId,
    },
    QuestionAsked {
        session_id: SessionId,
        request: QuestionRequest,
    },
    QuestionResolved {
        session_id: SessionId,
        request_id: RequestId,
    },
    UsageUpdated {
        session_id: SessionId,
        usage: Usage,
        cumulative: Usage,
        est_cost_usd: Option<f64>,
    },
    Activity {
        session_id: SessionId,
    },
    Error {
        session_id: SessionId,
        message: String,
    },
    WorkerExited {
        session_id: SessionId,
        had_active_turn: bool,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistrySnapshot {
    pub event_id: u64,
    pub active_session_id: Option<SessionId>,
    pub sessions: Vec<LiveSessionSummary>,
    pub active_session: Option<LiveSessionDetail>,
    pub file_changes: Vec<FileChangeEntry>,
    pub poisoned: bool,
}

impl RegistrySnapshot {
    pub fn poisoned() -> Self {
        Self {
            event_id: 0,
            active_session_id: None,
            sessions: Vec::new(),
            active_session: None,
            file_changes: Vec::new(),
            poisoned: true,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum ChatGptLoginStatus {
    Started {
        attempt_id: String,
        provider_id: String,
        url: String,
    },
    Completed {
        attempt_id: String,
        provider_id: String,
        account: Option<String>,
    },
    Failed {
        attempt_id: String,
        provider_id: String,
        message: String,
    },
    Cancelled {
        attempt_id: String,
        provider_id: String,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum RegistryEventKind {
    SessionOpened {
        session: LiveSessionSummary,
    },
    SessionUpdated {
        session: LiveSessionSummary,
    },
    ContextUpdated {
        session_id: SessionId,
        breakdown: meerai_session::ContextBreakdown,
    },
    LoopUpdated {
        session_id: SessionId,
        state: meerai_session::LoopState,
    },
    TurnActivityUpdated {
        session_id: SessionId,
        activity: TurnActivity,
    },
    SessionActivated {
        session_id: SessionId,
    },
    SessionClosed {
        session_id: SessionId,
        next_active_session_id: Option<SessionId>,
    },
    SessionReset {
        session_id: SessionId,
    },
    SessionRewound {
        session_id: SessionId,
        turn_id: TurnId,
        scope: RewindScope,
        restored: Vec<String>,
        error: Option<String>,
        entries: Option<Vec<LiveEntry>>,
        restored_prompt: Option<String>,
    },
    TurnStarted {
        session_id: SessionId,
        turn_id: TurnId,
        model: String,
    },
    WorkspaceChanged {
        session_id: SessionId,
        path: String,
        carry: bool,
    },
    UserPromptSubmitted {
        session_id: SessionId,
        entry_id: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<PromptSourceKind>,
    },
    TextDelta {
        session_id: SessionId,
        item_id: String,
        delta: String,
    },
    ReasoningDelta {
        session_id: SessionId,
        item_id: String,
        delta: String,
    },
    StreamDiscarded {
        session_id: SessionId,
    },
    EntryCompleted {
        session_id: SessionId,
        entry: LiveEntry,
    },
    EntryUpdated {
        session_id: SessionId,
        entry: LiveEntry,
    },
    ApprovalRequested {
        session_id: SessionId,
        request: ApprovalRequest,
    },
    ApprovalResolved {
        session_id: SessionId,
        request_id: RequestId,
    },
    QuestionAsked {
        session_id: SessionId,
        request: QuestionRequest,
    },
    QuestionResolved {
        session_id: SessionId,
        request_id: RequestId,
    },
    UsageUpdated {
        session_id: SessionId,
        usage: UsageStatsSnapshot,
        metrics: TurnMetricsSnapshot,
    },
    TurnCompleted {
        session_id: SessionId,
        turn_id: TurnId,
        reason: TurnEndReason,
    },
    Error {
        session_id: SessionId,
        code: ErrorCode,
        message: String,
    },
    FileChangesUpdated {
        changes: Vec<FileChangeEntry>,
    },
    Reloaded {
        host_info: Box<HostInfoSnapshot>,
        warnings: Vec<String>,
    },
    ProvidersUpdated,
    ChatGptLoginUpdated(ChatGptLoginStatus),
    McpAuthUpdated {
        event: HostMcpAuthEvent,
        mcp_servers: Vec<HostMcpServerInfo>,
    },
    HostDisconnected,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistryEvent {
    pub seq: u64,
    pub kind: RegistryEventKind,
}
#[derive(Debug)]
pub enum SubscribeResult {
    Replay {
        events: Vec<RegistryEvent>,
        rx: broadcast::Receiver<RegistryEvent>,
    },
    ResyncRequired {
        current_seq: u64,
        rx: broadcast::Receiver<RegistryEvent>,
    },
}
struct SessionRecord {
    summary: LiveSessionSummary,
    entries: Vec<LiveEntry>,
    dropped_entries: usize,
    streaming_item_id: Option<String>,
    streaming_text: String,
    streaming_reasoning: String,
    cmd_tx: mpsc::UnboundedSender<AgentCommand>,
    pending_approvals: VecDeque<ApprovalRequest>,
    pending_questions: VecDeque<QuestionRequest>,
    usage: UsageStatsSnapshot,
    last_est_cost_usd: Option<f64>,
    metrics: TurnMetricsSnapshot,
    context: Option<meerai_session::ContextBreakdown>,
    loop_state: Option<meerai_session::LoopState>,
    turn_activity: Option<TurnActivity>,
    turn_started_instant: Option<Instant>,
    tool_items: HashMap<ItemId, String>,
    recovery_pending: bool,
    pending_workspace_change: Option<(String, bool)>,
}
impl SessionRecord {
    fn to_detail(&self) -> LiveSessionDetail {
        LiveSessionDetail {
            summary: self.summary.clone(),
            entries: self.entries.clone(),
            dropped_entries: self.dropped_entries,
            streaming_item_id: self.streaming_item_id.clone(),
            streaming_text: self.streaming_text.clone(),
            streaming_reasoning: self.streaming_reasoning.clone(),
            pending_approvals: self.pending_approvals.iter().cloned().collect(),
            pending_questions: self.pending_questions.iter().cloned().collect(),
            usage: self.usage.clone(),
            metrics: self.metrics.clone(),
            context: self.context.clone(),
            loop_state: self.loop_state.clone(),
            turn_activity: self.turn_activity.clone(),
        }
    }
    fn trim_entries(&mut self, max_entries: Option<usize>) {
        let Some(max) = max_entries else {
            return;
        };
        if self.entries.len() > max {
            let excess = self.entries.len() - max;
            self.entries.drain(0..excess);
            self.dropped_entries = self.dropped_entries.saturating_add(excess);
        }
    }
    fn recompute_status(&mut self) {
        self.summary.status = if !self.pending_approvals.is_empty() {
            SessionStatus::WaitingApproval
        } else if !self.pending_questions.is_empty() {
            SessionStatus::WaitingQuestion
        } else if self.summary.active_turn_id.is_some() {
            SessionStatus::Running
        } else {
            SessionStatus::Idle
        };
    }
    fn is_acp(&self) -> bool {
        matches!(self.summary.backend, Backend::Acp { .. })
    }
}
struct RegistryState {
    active_session_id: Option<SessionId>,
    session_order: Vec<SessionId>,
    sessions: HashMap<SessionId, SessionRecord>,
    file_changes: Vec<FileChangeEntry>,
    current_seq: u64,
    ring: VecDeque<RegistryEvent>,
    next_entry_seq: u64,
    pump_handles: HashMap<SessionId, JoinHandle<()>>,
    lifecycle_subscribers: Vec<mpsc::UnboundedSender<SessionLifecycleEvent>>,
    live_window_entries: Option<usize>,
}
impl RegistryState {
    fn new() -> Self {
        Self {
            active_session_id: None,
            session_order: Vec::new(),
            sessions: HashMap::new(),
            file_changes: Vec::new(),
            current_seq: 0,
            ring: VecDeque::with_capacity(CAPACITY),
            next_entry_seq: 0,
            pump_handles: HashMap::new(),
            lifecycle_subscribers: Vec::new(),
            live_window_entries: None,
        }
    }
    fn emit_lifecycle(&mut self, event: SessionLifecycleEvent) {
        self.lifecycle_subscribers
            .retain(|tx| tx.send(event.clone()).is_ok());
    }
    fn trim_session_entries(&mut self, session_id: &SessionId) {
        let max_entries = self.live_window_entries;
        if let Some(record) = self.sessions.get_mut(session_id) {
            record.trim_entries(max_entries);
        }
    }
    fn next_entry_id(&mut self) -> String {
        self.next_entry_seq += 1;
        format!("entry-{}", self.next_entry_seq)
    }
    fn push_event(
        &mut self,
        broadcast_tx: &broadcast::Sender<RegistryEvent>,
        kind: RegistryEventKind,
    ) {
        self.current_seq += 1;
        let event = RegistryEvent {
            seq: self.current_seq,
            kind,
        };
        if self.ring.len() == CAPACITY {
            self.ring.pop_front();
        }
        self.ring.push_back(event.clone());
        let _ = broadcast_tx.send(event);
    }
    fn push_notice(
        &mut self,
        broadcast_tx: &broadcast::Sender<RegistryEvent>,
        session_id: &SessionId,
        text: String,
    ) {
        let entry_id = self.next_entry_id();
        let Some(record) = self.sessions.get_mut(session_id) else {
            return;
        };
        let entry = LiveEntry::System { id: entry_id, text };
        record.entries.push(entry.clone());
        self.push_event(
            broadcast_tx,
            RegistryEventKind::EntryCompleted {
                session_id: session_id.clone(),
                entry,
            },
        );
    }
    fn flush_streaming(
        &mut self,
        session_id: &SessionId,
        broadcast_tx: &broadcast::Sender<RegistryEvent>,
    ) {
        let entry_id = self.next_entry_id();
        let completed = {
            let Some(record) = self.sessions.get_mut(session_id) else {
                return;
            };
            if record.streaming_text.is_empty() && record.streaming_reasoning.is_empty() {
                record.streaming_item_id = None;
                return;
            }
            let id = record.streaming_item_id.take().unwrap_or(entry_id);
            let text = std::mem::take(&mut record.streaming_text);
            let reasoning = std::mem::take(&mut record.streaming_reasoning);
            let entry = LiveEntry::Assistant {
                id,
                text,
                reasoning,
                at_ms: now_millis(),
            };
            record.entries.push(entry.clone());
            entry
        };
        self.push_event(
            broadcast_tx,
            RegistryEventKind::EntryCompleted {
                session_id: session_id.clone(),
                entry: completed,
            },
        );
    }
}
struct RegistryInner {
    state: Mutex<RegistryState>,
    broadcast_tx: broadcast::Sender<RegistryEvent>,
    agent_broadcast_tx: broadcast::Sender<(SessionId, AgentEvent)>,
}
pub struct SessionRegistry {
    inner: Arc<RegistryInner>,
}
async fn run_pump(
    inner: Arc<RegistryInner>,
    session_id: SessionId,
    mut event_rx: mpsc::UnboundedReceiver<AgentEvent>,
) {
    while let Some(event) = event_rx.recv().await {
        let mut lifecycle = lifecycle_from_agent_event(&session_id, &event);
        match inner.state.lock() {
            Ok(mut state) => {
                if let Some(SessionLifecycleEvent::UsageUpdated { est_cost_usd, .. }) =
                    &mut lifecycle
                    && let Some(record) = state.sessions.get_mut(&session_id)
                {
                    *est_cost_usd = match (*est_cost_usd, record.last_est_cost_usd) {
                        (Some(cur), Some(prev)) => {
                            let cur = cur.max(0.0);
                            record.last_est_cost_usd = Some(cur);
                            Some(cur - prev)
                        }
                        (Some(cur), None) => {
                            let cur = cur.max(0.0);
                            record.last_est_cost_usd = Some(cur);
                            Some(cur)
                        }
                        (None, _) => None,
                    };
                }
                apply_agent_event(&mut state, &inner.broadcast_tx, &session_id, event.clone());
                state.trim_session_entries(&session_id);
                if let Some(lc) = lifecycle {
                    state.emit_lifecycle(lc);
                }
            }
            Err(_) => return,
        }
        let _ = inner.agent_broadcast_tx.send((session_id.clone(), event));
    }

    if let Ok(mut state) = inner.state.lock()
        && state.sessions.contains_key(&session_id)
    {
        let (had_active_turn, updated_subagents, updated_summary) = {
            let Some(record) = state.sessions.get_mut(&session_id) else {
                return;
            };
            let had_active_turn = record.summary.active_turn_id.is_some()
                || !record.pending_approvals.is_empty()
                || !record.pending_questions.is_empty()
                || record.summary.status != SessionStatus::Idle;
            if had_active_turn {
                let prev = record.summary.clone();
                let updated = finalize_open_entries(record, ToolCallStatus::Failed);
                record.pending_approvals.clear();
                record.pending_questions.clear();
                record.recovery_pending = false;
                record.streaming_item_id = None;
                record.streaming_text.clear();
                record.streaming_reasoning.clear();
                record.turn_started_instant = None;
                record.summary.active_turn_id = None;
                record.summary.active_tool = None;
                record.summary.turn_started_at_ms = None;
                record.recompute_status();
                let summary = (record.summary != prev).then(|| record.summary.clone());
                (true, updated, summary)
            } else {
                (false, Vec::new(), None)
            }
        };
        for entry in updated_subagents {
            state.push_event(
                &inner.broadcast_tx,
                RegistryEventKind::EntryUpdated {
                    session_id: session_id.clone(),
                    entry,
                },
            );
        }
        if let Some(session) = updated_summary {
            state.push_event(
                &inner.broadcast_tx,
                RegistryEventKind::SessionUpdated { session },
            );
        }
        state.emit_lifecycle(SessionLifecycleEvent::WorkerExited {
            session_id,
            had_active_turn,
        });
    }
}

fn lifecycle_from_agent_event(
    session_id: &SessionId,
    event: &AgentEvent,
) -> Option<SessionLifecycleEvent> {
    match event {
        AgentEvent::TurnStarted { turn_id, model } => Some(SessionLifecycleEvent::TurnStarted {
            session_id: session_id.clone(),
            turn_id: turn_id.clone(),
            model: model.clone(),
        }),
        AgentEvent::TurnCompleted { turn_id, reason } => {
            Some(SessionLifecycleEvent::TurnCompleted {
                session_id: session_id.clone(),
                turn_id: turn_id.clone(),
                reason: reason.clone(),
            })
        }
        AgentEvent::ApprovalRequested { request } => {
            Some(SessionLifecycleEvent::ApprovalRequested {
                session_id: session_id.clone(),
                request: request.clone(),
            })
        }
        AgentEvent::ApprovalResolved { request_id } => {
            Some(SessionLifecycleEvent::ApprovalResolved {
                session_id: session_id.clone(),
                request_id: request_id.clone(),
            })
        }
        AgentEvent::QuestionAsked { request } => Some(SessionLifecycleEvent::QuestionAsked {
            session_id: session_id.clone(),
            request: request.clone(),
        }),
        AgentEvent::QuestionResolved { request_id } => {
            Some(SessionLifecycleEvent::QuestionResolved {
                session_id: session_id.clone(),
                request_id: request_id.clone(),
            })
        }
        AgentEvent::UsageUpdated {
            usage,
            cumulative,
            est_cost_usd,
            ..
        } => Some(SessionLifecycleEvent::UsageUpdated {
            session_id: session_id.clone(),
            usage: *usage,
            cumulative: *cumulative,
            est_cost_usd: *est_cost_usd,
        }),
        AgentEvent::Error { message, .. } => Some(SessionLifecycleEvent::Error {
            session_id: session_id.clone(),
            message: message.clone(),
        }),
        AgentEvent::ItemDelta { .. }
        | AgentEvent::TurnActivityUpdated { .. }
        | AgentEvent::TitleUpdated { .. } => None,
        AgentEvent::RecoveryStarted { .. }
        | AgentEvent::ItemStarted { .. }
        | AgentEvent::ItemCompleted { .. }
        | AgentEvent::ItemDiscarded { .. }
        | AgentEvent::ContextUpdated { .. }
        | AgentEvent::SamplingUpdated { .. }
        | AgentEvent::LoopUpdated { .. }
        | AgentEvent::LoopContinued { .. }
        | AgentEvent::HookCompleted { .. }
        | AgentEvent::AutoApproved { .. }
        | AgentEvent::CircuitBreaker { .. }
        | AgentEvent::RewindCompleted { .. } => Some(SessionLifecycleEvent::Activity {
            session_id: session_id.clone(),
        }),
    }
}
fn apply_agent_event(
    state: &mut RegistryState,
    broadcast_tx: &broadcast::Sender<RegistryEvent>,
    session_id: &SessionId,
    event: AgentEvent,
) {
    if !state.sessions.contains_key(session_id) {
        return;
    }
    match event {
        AgentEvent::TurnStarted { .. }
        | AgentEvent::RecoveryStarted { .. }
        | AgentEvent::TurnCompleted { .. }
        | AgentEvent::Error { .. } => {
            state.apply_turn_event(broadcast_tx, session_id, event);
        }
        AgentEvent::ItemStarted { .. }
        | AgentEvent::ItemDelta { .. }
        | AgentEvent::ItemCompleted { .. }
        | AgentEvent::ItemDiscarded { .. } => {
            state.apply_items_event(broadcast_tx, session_id, event);
        }
        AgentEvent::ApprovalRequested { .. }
        | AgentEvent::ApprovalResolved { .. }
        | AgentEvent::QuestionAsked { .. }
        | AgentEvent::QuestionResolved { .. } => {
            state.apply_input_event(broadcast_tx, session_id, event);
        }
        AgentEvent::ContextUpdated { .. }
        | AgentEvent::SamplingUpdated { .. }
        | AgentEvent::LoopUpdated { .. }
        | AgentEvent::LoopContinued { .. }
        | AgentEvent::TurnActivityUpdated { .. }
        | AgentEvent::TitleUpdated { .. }
        | AgentEvent::HookCompleted { .. }
        | AgentEvent::AutoApproved { .. }
        | AgentEvent::CircuitBreaker { .. }
        | AgentEvent::UsageUpdated { .. }
        | AgentEvent::RewindCompleted { .. } => {
            state.apply_meta_event(broadcast_tx, session_id, event);
        }
    }
}
fn finalize_open_entries(record: &mut SessionRecord, fallback: ToolCallStatus) -> Vec<LiveEntry> {
    let fallback_str = replay_status_str(fallback).to_string();
    let mut updated = Vec::new();
    for entry in &mut record.entries {
        match entry {
            LiveEntry::Subagent { status, .. }
                if matches!(status.as_str(), "proposed" | "running") =>
            {
                *status = fallback_str.clone();
                updated.push(entry.clone());
            }
            _ => {}
        }
    }
    updated
}
fn update_pending_status<F>(
    state: &mut RegistryState,
    broadcast_tx: &broadcast::Sender<RegistryEvent>,
    session_id: &SessionId,
    mutate: F,
) where
    F: FnOnce(&mut SessionRecord),
{
    let updated = {
        let Some(record) = state.sessions.get_mut(session_id) else {
            return;
        };
        let prev_status = record.summary.status;
        mutate(record);
        record.recompute_status();
        if record.summary.status != prev_status {
            Some(record.summary.clone())
        } else {
            None
        }
    };
    if let Some(session) = updated {
        state.push_event(broadcast_tx, RegistryEventKind::SessionUpdated { session });
    }
}
fn update_or_push_tool_entry(
    record: &mut SessionRecord,
    item_id: &ItemId,
    fallback_id: String,
    name: String,
    args: String,
    status: &str,
    output: Option<String>,
) -> LiveEntry {
    let entry_id = record.tool_items.remove(item_id).unwrap_or(fallback_id);
    if let Some(existing) = record
        .entries
        .iter_mut()
        .rev()
        .find(|entry| matches!(entry, LiveEntry::ToolCall { id, .. } if *id == entry_id))
    {
        if let LiveEntry::ToolCall {
            name: slot_name,
            args: slot_args,
            status: slot_status,
            output: slot_output,
            edit_diff: slot_diff,
            ..
        } = existing
        {
            *slot_name = name.clone();
            if !args.is_empty() {
                *slot_args = args.clone();
            }
            *slot_status = status.to_string();
            if output.is_some() {
                *slot_output = output;
            }
            *slot_diff = tool_edit_diff(slot_name, slot_args, slot_output.as_deref());
        }
        return existing.clone();
    }
    let edit_diff = tool_edit_diff(&name, &args, output.as_deref());
    let entry = LiveEntry::ToolCall {
        id: entry_id,
        name,
        args,
        status: status.to_string(),
        output,
        edit_diff,
    };
    record.entries.push(entry.clone());
    entry
}
fn update_or_push_subagent_entry(
    record: &mut SessionRecord,
    item_id: &ItemId,
    name: Option<String>,
    agent: String,
    status: &str,
    report: Option<String>,
    child_session_id: Option<String>,
) -> LiveEntry {
    let fallback_id = item_id.to_string();
    let entry_id = record.tool_items.remove(item_id).unwrap_or(fallback_id);
    if let Some(existing) = record
        .entries
        .iter_mut()
        .rev()
        .find(|entry| matches!(entry, LiveEntry::Subagent { id, .. } if *id == entry_id))
    {
        if let LiveEntry::Subagent {
            name: slot_name,
            agent: slot_agent,
            status: slot_status,
            report: slot_report,
            child_session_id: slot_child,
            ..
        } = existing
        {
            if name.is_some() {
                *slot_name = name;
            }
            *slot_agent = agent;
            *slot_status = status.to_string();
            if report.is_some() {
                *slot_report = report;
            }
            if child_session_id.is_some() {
                *slot_child = child_session_id;
            }
        }
        return existing.clone();
    }
    let entry = LiveEntry::Subagent {
        id: entry_id,
        name,
        agent,
        status: status.to_string(),
        report,
        child_session_id,
        model: None,
        approval_mode: ApprovalMode::Ask.label().to_string(),
        steps_used: 0,
        max_steps: 0,
        usage: Usage::default(),
        est_cost_usd: None,
        active_tool: None,
    };
    record.entries.push(entry.clone());
    entry
}
fn last_loop_from_events(events: &[LoggedEvent]) -> Option<meerai_session::LoopState> {
    meerai_session::last_loop(events)
}
fn collect_user_turn_ids(events: &[LoggedEvent]) -> Vec<Option<TurnId>> {
    let shadowed: Vec<_> = events
        .iter()
        .filter_map(|logged| match &logged.event {
            SessionEvent::RewindApplied {
                replaced: Some(replaced),
                ..
            } => Some(*replaced),
            SessionEvent::ConversationReset { replaced } => Some(*replaced),
            _ => None,
        })
        .collect();
    let mut turns = Vec::new();
    let mut current: Option<TurnId> = None;
    for logged in events {
        if shadowed.iter().any(|range| range.contains(logged.seq)) {
            continue;
        }
        match &logged.event {
            SessionEvent::TurnStarted { turn_id, .. } => current = Some(turn_id.clone()),
            SessionEvent::UserMessage {
                source: InputSource::User | InputSource::Steering,
                ..
            } => turns.push(current.clone()),
            _ => {}
        }
    }
    turns
}
fn cumulative_metrics_from_usage(
    usage: Option<&Usage>,
    last_turn_ms: Option<u64>,
    tokens_per_sec: Option<f64>,
) -> TurnMetricsSnapshot {
    let Some(u) = usage else {
        return TurnMetricsSnapshot {
            last_turn_ms,
            tokens_per_sec,
            ..TurnMetricsSnapshot::default()
        };
    };
    let prompt = u.prompt_tokens.unwrap_or(0).max(0) as u64;
    let completion = u.completion_tokens.unwrap_or(0).max(0) as u64;
    let total = u
        .total_tokens
        .map(|t| t.max(0) as u64)
        .unwrap_or(prompt + completion);
    let cached = u.cached_tokens.unwrap_or(0).max(0) as u64;
    TurnMetricsSnapshot {
        turn_count: 0,
        tool_calls: 0,
        session_prompt_tokens: prompt,
        session_completion_tokens: completion,
        session_total_tokens: total,
        session_cached_tokens: cached,
        session_cache_creation_tokens: u.cache_creation_tokens.unwrap_or(0).max(0) as u64,
        last_turn_ms,
        tokens_per_sec,
    }
}
pub fn replay_entry_to_live(
    entry: ReplayEntry,
    next_id: impl FnOnce() -> String,
    turn_id: Option<TurnId>,
    include_edit_diff: bool,
) -> LiveEntry {
    match entry {
        ReplayEntry::User { text, at_ms } => LiveEntry::User {
            id: next_id(),
            turn_id,
            text,
            at_ms,
            source: None,
        },
        ReplayEntry::Assistant {
            text,
            reasoning,
            at_ms,
        } => LiveEntry::Assistant {
            id: next_id(),
            text,
            reasoning,
            at_ms,
        },
        ReplayEntry::ToolCall(tc) => {
            let edit_diff = include_edit_diff
                .then(|| tool_edit_diff(&tc.name, &tc.args, tc.output.as_deref()))
                .flatten();
            LiveEntry::ToolCall {
                id: tc.call_id,
                name: tc.name,
                args: tc.args,
                status: replay_status_str(tc.status).to_string(),
                output: tc.output,
                edit_diff,
            }
        }
        ReplayEntry::Subagent(sub) => LiveEntry::Subagent {
            id: sub.id,
            name: sub.name,
            agent: sub.agent,
            status: replay_status_str(sub.status).to_string(),
            report: sub.report,
            child_session_id: sub.child_session_id,
            model: None,
            approval_mode: ApprovalMode::Ask.label().to_string(),
            steps_used: 0,
            max_steps: 0,
            usage: Usage::default(),
            est_cost_usd: None,
            active_tool: None,
        },
        ReplayEntry::Question(q) => LiveEntry::Question {
            id: q.request_id,
            questions: q.questions,
            answers: q.answers,
            resolved: q.resolved,
        },
        ReplayEntry::System { text } => LiveEntry::System {
            id: next_id(),
            text,
        },
    }
}
pub fn replay_status_str(status: ToolCallStatus) -> &'static str {
    match status {
        ToolCallStatus::Proposed => "proposed",
        ToolCallStatus::Running => "running",
        ToolCallStatus::Succeeded => "succeeded",
        ToolCallStatus::Failed => "failed",
        ToolCallStatus::Stopped => "stopped",
        ToolCallStatus::Cancelled => "cancelled",
    }
}
fn item_status_str(status: ItemStatus) -> &'static str {
    match status {
        ItemStatus::Proposed => "proposed",
        ItemStatus::Pending | ItemStatus::InProgress => "running",
        ItemStatus::Succeeded => "succeeded",
        ItemStatus::Failed | ItemStatus::Denied | ItemStatus::Cancelled => "failed",
        ItemStatus::Stopped => "stopped",
    }
}
fn completed_item_status_str(status: ItemStatus) -> &'static str {
    match item_status_str(status) {
        "proposed" => "running",
        other => other,
    }
}
fn display_model(model: &str) -> String {
    model
        .split_once("::")
        .map(|(_, m)| m.to_string())
        .unwrap_or_else(|| model.to_string())
}
fn display_text(display: Option<String>, prompt: &str) -> String {
    display
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| prompt.to_string())
}
fn normalize_title(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|line| !line.is_empty())?;
    let single: String = line
        .chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .take(TITLE_MAX_CHARS + 1)
        .collect();
    if single.chars().count() > TITLE_MAX_CHARS {
        let prefix: String = single
            .chars()
            .take(TITLE_MAX_CHARS.saturating_sub(3))
            .collect();
        Some(format!("{prefix}..."))
    } else {
        Some(single)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use meerai_agents::{ApprovalRequest, CallId};
    use meerai_core::EffectClass;
    use meerai_session::{
        AbortCause, ApprovalKind, ApprovalPreview, ContentBlock, InputSource, LoggedEvent, Seq,
        SessionEvent,
    };
    use std::path::PathBuf;
    struct TestWorker {
        session_id: SessionId,
        cmd_rx: mpsc::UnboundedReceiver<AgentCommand>,
        event_tx: mpsc::UnboundedSender<AgentEvent>,
    }
    fn open_test_session(
        registry: &SessionRegistry,
        id: &str,
        title: Option<&str>,
        events: Vec<LoggedEvent>,
    ) -> TestWorker {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let session_id = SessionId::from_raw(id);
        registry.register_opened(OpenedSession {
            session_id: session_id.clone(),
            title: title.map(str::to_string),
            backend: Backend::Native,
            provider: "gemini".to_string(),
            model: "gemini-3.8-flash".to_string(),
            approval_mode: ApprovalMode::Ask,
            transient: false,
            effort: None,
            temperature: None,
            cwd: PathBuf::from("."),
            events,
            cmd_tx,
            event_rx,
        });
        TestWorker {
            session_id,
            cmd_rx,
            event_tx,
        }
    }
    async fn wait_until<F>(mut predicate: F)
    where
        F: FnMut() -> bool,
    {
        for _ in 0..100 {
            if predicate() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("condition not satisfied before timeout");
    }
    #[test]
    fn cumulative_metrics_carry_cache_read_and_write_tokens() {
        let usage = Usage {
            prompt_tokens: Some(200),
            completion_tokens: Some(20),
            total_tokens: Some(220),
            cached_tokens: Some(150),
            cache_creation_tokens: Some(40),
        };
        let metrics = cumulative_metrics_from_usage(Some(&usage), None, None);
        assert_eq!(metrics.session_prompt_tokens, 200);
        assert_eq!(metrics.session_cached_tokens, 150);
        assert_eq!(metrics.session_cache_creation_tokens, 40);
    }
    #[tokio::test]
    async fn submit_prompt_keeps_display_text_and_sends_the_clean_prompt() {
        let registry = SessionRegistry::new();
        let mut worker = open_test_session(&registry, "ses-display", None, Vec::new());
        registry
            .submit_prompt(
                &worker.session_id,
                "review this".to_string(),
                Some("@skill/orchestrate review this".to_string()),
            )
            .unwrap();
        assert_eq!(
            worker.cmd_rx.recv().await,
            Some(AgentCommand::SubmitPrompt("review this".to_string()))
        );
        let snap = registry.snapshot();
        assert_eq!(snap.sessions[0].title.as_deref(), Some("review this"));
        assert!(
            snap.active_session
                .as_ref()
                .unwrap()
                .entries
                .iter()
                .any(|entry| matches!(
                    entry,
                    LiveEntry::User { text, .. } if text == "@skill/orchestrate review this"
                ))
        );
    }
}
