use std::path::PathBuf;

use agent_client_protocol::v1::schema::{
    ContentBlock, PermissionOption, PermissionOptionKind, PlanEntry, PlanEntryPriority,
    PlanEntryStatus, RequestPermissionRequest, SessionConfigKind, SessionConfigOption,
    SessionConfigOptionCategory, SessionConfigSelectOptions, SessionUpdate, StopReason, ToolCall,
    ToolCallContent, ToolCallStatus, ToolCallUpdate, ToolKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpStopReason {
    EndTurn,
    MaxTokens,
    MaxTurnRequests,
    Refusal,
    Cancelled,
    Unknown,
}

impl AcpStopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EndTurn => "end_turn",
            Self::MaxTokens => "max_tokens",
            Self::MaxTurnRequests => "max_turn_requests",
            Self::Refusal => "refusal",
            Self::Cancelled => "cancelled",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpToolKind {
    Read,
    Edit,
    Delete,
    Move,
    Search,
    Execute,
    Think,
    Fetch,
    SwitchMode,
    Other,
}

impl AcpToolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Delete => "delete",
            Self::Move => "move",
            Self::Search => "search",
            Self::Execute => "execute",
            Self::Think => "think",
            Self::Fetch => "fetch",
            Self::SwitchMode => "switch_mode",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpToolStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    Unknown,
}

impl AcpToolStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpPlanStatus {
    Pending,
    InProgress,
    Completed,
    Unknown,
}

impl AcpPlanStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpPlanPriority {
    High,
    Medium,
    Low,
    Unknown,
}

impl AcpPlanPriority {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcpEvent {
    Connected {
        agent_name: Option<String>,
        agent_version: Option<String>,
        model: Option<String>,
        session_id: String,
    },
    ModelChanged(String),
    TextDelta(String),
    ThoughtDelta(String),
    ToolCall(AcpToolCall),
    ToolCallUpdate(AcpToolCallUpdate),
    Plan(Vec<AcpPlanStep>),
    Usage {
        used: u64,
        size: u64,
    },
    PermissionRequest(AcpPermissionRequest),
    Finished {
        stop_reason: AcpStopReason,
    },
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpToolCall {
    pub id: String,
    pub title: String,
    pub kind: AcpToolKind,
    pub status: AcpToolStatus,
    pub raw_input: Option<String>,
    pub locations: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpToolCallUpdate {
    pub id: String,
    pub status: Option<AcpToolStatus>,
    pub output: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpPlanStep {
    pub content: String,
    pub status: AcpPlanStatus,
    pub priority: AcpPlanPriority,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpPermissionOption {
    pub option_id: String,
    pub name: String,
    pub kind: AcpPermissionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpPermissionKind {
    AllowOnce,
    AllowAlways,
    RejectOnce,
    RejectAlways,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpPermissionRequest {
    pub request_id: u64,
    pub tool_call: AcpToolCall,
    pub options: Vec<AcpPermissionOption>,
}

pub(crate) fn event_from_update(update: SessionUpdate) -> Option<AcpEvent> {
    match update {
        SessionUpdate::AgentMessageChunk(chunk) => text_of(chunk.content).map(AcpEvent::TextDelta),
        SessionUpdate::AgentThoughtChunk(chunk) => {
            text_of(chunk.content).map(AcpEvent::ThoughtDelta)
        }
        SessionUpdate::ToolCall(call) => Some(AcpEvent::ToolCall(tool_call(call))),
        SessionUpdate::ToolCallUpdate(update) => {
            Some(AcpEvent::ToolCallUpdate(tool_call_update(update)))
        }
        SessionUpdate::Plan(plan) => Some(AcpEvent::Plan(
            plan.entries.into_iter().map(plan_step).collect(),
        )),
        SessionUpdate::UsageUpdate(usage) => Some(AcpEvent::Usage {
            used: usage.used,
            size: usage.size,
        }),
        SessionUpdate::ConfigOptionUpdate(update) => {
            extract_model_from_config_options(&update.config_options).map(AcpEvent::ModelChanged)
        }
        _ => None,
    }
}

pub(crate) fn extract_model_from_config_options(options: &[SessionConfigOption]) -> Option<String> {
    let option = options
        .iter()
        .find(|opt| opt.category == Some(SessionConfigOptionCategory::Model))
        .or_else(|| {
            options
                .iter()
                .find(|opt| opt.id.0.eq_ignore_ascii_case("model"))
        })?;
    let SessionConfigKind::Select(select) = &option.kind else {
        return None;
    };
    let current = &select.current_value;
    let label = match &select.options {
        SessionConfigSelectOptions::Ungrouped(list) => list
            .iter()
            .find(|opt| &opt.value == current)
            .map(|opt| opt.name.trim()),
        SessionConfigSelectOptions::Grouped(groups) => groups
            .iter()
            .flat_map(|group| group.options.iter())
            .find(|opt| &opt.value == current)
            .map(|opt| opt.name.trim()),
        _ => None,
    };
    label
        .filter(|name| !name.is_empty())
        .or_else(|| {
            let raw = current.0.trim();
            (!raw.is_empty()).then_some(raw)
        })
        .map(str::to_string)
}

pub(crate) fn permission_request(
    request_id: u64,
    request: RequestPermissionRequest,
) -> AcpPermissionRequest {
    AcpPermissionRequest {
        request_id,
        tool_call: tool_call_from_update(request.tool_call),
        options: request.options.into_iter().map(permission_option).collect(),
    }
}

pub(crate) fn stop_reason(reason: &StopReason) -> AcpStopReason {
    match reason {
        StopReason::EndTurn => AcpStopReason::EndTurn,
        StopReason::MaxTokens => AcpStopReason::MaxTokens,
        StopReason::MaxTurnRequests => AcpStopReason::MaxTurnRequests,
        StopReason::Refusal => AcpStopReason::Refusal,
        StopReason::Cancelled => AcpStopReason::Cancelled,
        _ => AcpStopReason::Unknown,
    }
}

fn text_of(content: ContentBlock) -> Option<String> {
    match content {
        ContentBlock::Text(text) => Some(text.text),
        _ => None,
    }
}

fn tool_call(call: ToolCall) -> AcpToolCall {
    AcpToolCall {
        id: call.tool_call_id.to_string(),
        title: call.title,
        kind: tool_kind(call.kind),
        status: tool_status(call.status),
        raw_input: call.raw_input.map(|value| value.to_string()),
        locations: call.locations.into_iter().map(|loc| loc.path).collect(),
    }
}

fn tool_call_from_update(update: ToolCallUpdate) -> AcpToolCall {
    AcpToolCall {
        id: update.tool_call_id.to_string(),
        title: update.fields.title.unwrap_or_default(),
        kind: tool_kind(update.fields.kind.unwrap_or_default()),
        status: tool_status(update.fields.status.unwrap_or_default()),
        raw_input: update.fields.raw_input.map(|value| value.to_string()),
        locations: update
            .fields
            .locations
            .unwrap_or_default()
            .into_iter()
            .map(|loc| loc.path)
            .collect(),
    }
}

fn tool_call_update(update: ToolCallUpdate) -> AcpToolCallUpdate {
    AcpToolCallUpdate {
        id: update.tool_call_id.to_string(),
        status: update.fields.status.map(tool_status),
        output: update
            .fields
            .content
            .as_ref()
            .and_then(|content| tool_content_text(content)),
    }
}

fn tool_content_text(content: &[ToolCallContent]) -> Option<String> {
    let text: Vec<String> = content
        .iter()
        .filter_map(|block| match block {
            ToolCallContent::Content(content) => text_of(content.content.clone()),
            _ => None,
        })
        .collect();
    (!text.is_empty()).then(|| text.join("\n"))
}

fn plan_step(entry: PlanEntry) -> AcpPlanStep {
    AcpPlanStep {
        content: entry.content,
        status: plan_status(&entry.status),
        priority: plan_priority(&entry.priority),
    }
}

fn permission_option(option: PermissionOption) -> AcpPermissionOption {
    AcpPermissionOption {
        option_id: option.option_id.to_string(),
        name: option.name,
        kind: permission_kind(option.kind),
    }
}

fn permission_kind(kind: PermissionOptionKind) -> AcpPermissionKind {
    match kind {
        PermissionOptionKind::AllowOnce => AcpPermissionKind::AllowOnce,
        PermissionOptionKind::AllowAlways => AcpPermissionKind::AllowAlways,
        PermissionOptionKind::RejectOnce => AcpPermissionKind::RejectOnce,
        PermissionOptionKind::RejectAlways => AcpPermissionKind::RejectAlways,
        _ => AcpPermissionKind::Other,
    }
}

fn tool_kind(kind: ToolKind) -> AcpToolKind {
    match kind {
        ToolKind::Read => AcpToolKind::Read,
        ToolKind::Edit => AcpToolKind::Edit,
        ToolKind::Delete => AcpToolKind::Delete,
        ToolKind::Move => AcpToolKind::Move,
        ToolKind::Search => AcpToolKind::Search,
        ToolKind::Execute => AcpToolKind::Execute,
        ToolKind::Think => AcpToolKind::Think,
        ToolKind::Fetch => AcpToolKind::Fetch,
        ToolKind::SwitchMode => AcpToolKind::SwitchMode,
        _ => AcpToolKind::Other,
    }
}

fn tool_status(status: ToolCallStatus) -> AcpToolStatus {
    match status {
        ToolCallStatus::Pending => AcpToolStatus::Pending,
        ToolCallStatus::InProgress => AcpToolStatus::InProgress,
        ToolCallStatus::Completed => AcpToolStatus::Completed,
        ToolCallStatus::Failed => AcpToolStatus::Failed,
        _ => AcpToolStatus::Unknown,
    }
}

fn plan_status(status: &PlanEntryStatus) -> AcpPlanStatus {
    match status {
        PlanEntryStatus::Pending => AcpPlanStatus::Pending,
        PlanEntryStatus::InProgress => AcpPlanStatus::InProgress,
        PlanEntryStatus::Completed => AcpPlanStatus::Completed,
        _ => AcpPlanStatus::Unknown,
    }
}

fn plan_priority(priority: &PlanEntryPriority) -> AcpPlanPriority {
    match priority {
        PlanEntryPriority::High => AcpPlanPriority::High,
        PlanEntryPriority::Medium => AcpPlanPriority::Medium,
        PlanEntryPriority::Low => AcpPlanPriority::Low,
        _ => AcpPlanPriority::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use agent_client_protocol::v1::schema::{ContentChunk, TextContent};

    fn text_chunk(text: &str) -> ContentChunk {
        ContentChunk::new(ContentBlock::Text(TextContent::new(text)))
    }

    #[test]
    fn agent_message_chunk_maps_to_text_delta() {
        let event = event_from_update(SessionUpdate::AgentMessageChunk(text_chunk("OK")));
        assert_eq!(event, Some(AcpEvent::TextDelta("OK".to_string())));
    }

    #[test]
    fn agent_thought_chunk_maps_to_thought_delta() {
        let event = event_from_update(SessionUpdate::AgentThoughtChunk(text_chunk("thinking")));
        assert_eq!(event, Some(AcpEvent::ThoughtDelta("thinking".to_string())));
    }
}
