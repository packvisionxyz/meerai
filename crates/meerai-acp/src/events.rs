use std::path::PathBuf;

use agent_client_protocol::v1::schema::{
    ContentBlock, PermissionOption, PermissionOptionKind, PlanEntry, PlanEntryPriority,
    PlanEntryStatus, RequestPermissionRequest, SessionConfigKind, SessionConfigOption,
    SessionConfigOptionCategory, SessionConfigSelectOptions, SessionUpdate, StopReason, ToolCall,
    ToolCallContent, ToolCallStatus, ToolCallUpdate, ToolKind,
};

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
        stop_reason: String,
    },
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpToolCall {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub status: String,
    pub raw_input: Option<String>,
    pub locations: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpToolCallUpdate {
    pub id: String,
    pub status: String,
    pub output: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpPlanStep {
    pub content: String,
    pub status: String,
    pub priority: String,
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

pub(crate) fn stop_reason(reason: &StopReason) -> String {
    match reason {
        StopReason::EndTurn => "end_turn",
        StopReason::MaxTokens => "max_tokens",
        StopReason::MaxTurnRequests => "max_turn_requests",
        StopReason::Refusal => "refusal",
        StopReason::Cancelled => "cancelled",
        _ => "unknown",
    }
    .to_string()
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
        status: update.fields.status.map(tool_status).unwrap_or_default(),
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

fn tool_kind(kind: ToolKind) -> String {
    match kind {
        ToolKind::Read => "read",
        ToolKind::Edit => "edit",
        ToolKind::Delete => "delete",
        ToolKind::Move => "move",
        ToolKind::Search => "search",
        ToolKind::Execute => "execute",
        ToolKind::Think => "think",
        ToolKind::Fetch => "fetch",
        ToolKind::SwitchMode => "switch_mode",
        _ => "other",
    }
    .to_string()
}

fn tool_status(status: ToolCallStatus) -> String {
    match status {
        ToolCallStatus::Pending => "pending",
        ToolCallStatus::InProgress => "in_progress",
        ToolCallStatus::Completed => "completed",
        ToolCallStatus::Failed => "failed",
        _ => "unknown",
    }
    .to_string()
}

fn plan_status(status: &PlanEntryStatus) -> String {
    match status {
        PlanEntryStatus::Pending => "pending",
        PlanEntryStatus::InProgress => "in_progress",
        PlanEntryStatus::Completed => "completed",
        _ => "unknown",
    }
    .to_string()
}

fn plan_priority(priority: &PlanEntryPriority) -> String {
    match priority {
        PlanEntryPriority::High => "high",
        PlanEntryPriority::Medium => "medium",
        PlanEntryPriority::Low => "low",
        _ => "unknown",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    use agent_client_protocol::v1::schema::{
        Content, ContentChunk, Plan, PlanEntry, TextContent, ToolCallContent, ToolCallId,
        ToolCallUpdateFields, UsageUpdate,
    };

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
