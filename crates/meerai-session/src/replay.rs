use meerai_core::ObservationStatus;

use crate::{
    ApprovalKind, ApprovalPreview, ContentBlock, InputSource, LoggedEvent, QuestionAnswer,
    QuestionPrompt, RequestId, SeqRange, SessionEvent, Usage, join_text_blocks,
};

const QUESTION_TOOL: &str = "question-ask";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolCallStatus {
    Proposed,
    Running,
    Succeeded,
    Failed,
    Stopped,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayToolCall {
    pub call_id: String,
    pub name: String,
    pub args: String,
    pub status: ToolCallStatus,
    pub output: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplaySubagent {
    pub id: String,
    pub name: Option<String>,
    pub agent: String,
    pub status: ToolCallStatus,
    pub report: Option<String>,
    pub child_session_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestionResolution {
    Pending,
    Answered(Vec<QuestionAnswer>),
    Dismissed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayQuestion {
    pub request_id: String,
    pub questions: Vec<QuestionPrompt>,
    pub state: QuestionResolution,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayEntry {
    User {
        text: String,
        at_ms: u64,
    },
    Assistant {
        text: String,
        reasoning: String,
        at_ms: u64,
    },
    ToolCall(ReplayToolCall),
    Subagent(ReplaySubagent),
    Question(ReplayQuestion),
    System {
        text: String,
    },
}

pub fn replay_from_events(events: &[LoggedEvent]) -> Vec<ReplayEntry> {
    let shadowed: Vec<SeqRange> = events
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
    let mut replay = Vec::new();
    for logged in events {
        if shadowed.iter().any(|range| range.contains(logged.seq)) {
            continue;
        }
        match &logged.event {
            SessionEvent::UserMessage {
                source: InputSource::User | InputSource::Steering,
                content,
            } => {
                let text = join_text_blocks(content);
                if !text.is_empty() {
                    replay.push(ReplayEntry::User {
                        text,
                        at_ms: logged.ts_ms,
                    });
                }
            }
            SessionEvent::AssistantMessage { content, .. } => {
                let text = join_text_blocks(content);
                let reasoning = content
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlock::Reasoning(text) => Some(text.as_str()),
                        ContentBlock::Text(_) | ContentBlock::Image(_) => None,
                    })
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !text.is_empty() || !reasoning.is_empty() {
                    replay.push(ReplayEntry::Assistant {
                        text,
                        reasoning,
                        at_ms: logged.ts_ms,
                    });
                }
            }
            SessionEvent::ToolCall {
                call_id,
                name,
                args,
            } => {
                if name == QUESTION_TOOL {
                    continue;
                }
                replay.push(ReplayEntry::ToolCall(ReplayToolCall {
                    call_id: call_id.to_string(),
                    name: name.clone(),
                    args: args.clone(),
                    status: ToolCallStatus::Running,
                    output: None,
                }));
            }
            SessionEvent::ToolResult { call_id, output } => {
                let call_id = call_id.to_string();
                let status = observation_status(output.status);
                let rendered = output.render();
                let existing = replay.iter_mut().rev().find_map(|entry| match entry {
                    ReplayEntry::ToolCall(entry) if entry.call_id == call_id => Some(entry),
                    _ => None,
                });
                if let Some(entry) = existing {
                    entry.status = status;
                    if !rendered.is_empty() {
                        entry.output = Some(rendered);
                    }
                }
            }
            SessionEvent::CompactionSummary { .. } => {
                replay.push(ReplayEntry::System {
                    text: "Compacted history".to_string(),
                });
            }
            SessionEvent::QuestionAsked {
                request_id,
                questions,
            } => {
                replay.push(ReplayEntry::Question(ReplayQuestion {
                    request_id: request_id.to_string(),
                    questions: questions.clone(),
                    state: QuestionResolution::Pending,
                }));
            }
            SessionEvent::QuestionAnswered {
                request_id,
                answers,
            } => {
                let request_id = request_id.to_string();
                if let Some(ReplayEntry::Question(question)) = replay.iter_mut().rev().find(
                    |entry| matches!(entry, ReplayEntry::Question(q) if q.request_id == request_id),
                ) {
                    question.state = match answers {
                        Some(list) => QuestionResolution::Answered(list.clone()),
                        None => QuestionResolution::Dismissed,
                    };
                }
            }
            _ => {}
        }
    }
    for entry in &mut replay {
        if let ReplayEntry::ToolCall(entry) = entry
            && entry.status == ToolCallStatus::Running
        {
            entry.status = ToolCallStatus::Cancelled;
            entry.output = None;
        }
    }
    for entry in &mut replay {
        if let ReplayEntry::ToolCall(tc) = entry
            && matches!(tc.name.as_str(), "subagent-run" | "acp-run")
            && let Some(child_id) = tc.output.as_deref().and_then(parse_child_session_hint)
        {
            let agent = serde_json::from_str::<serde_json::Value>(&tc.args)
                .ok()
                .and_then(|value| {
                    value
                        .get("agent")
                        .and_then(|agent| agent.as_str())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "subagent".to_string());
            let name = serde_json::from_str::<serde_json::Value>(&tc.args)
                .ok()
                .and_then(|value| {
                    value
                        .get("name")
                        .and_then(|name| name.as_str())
                        .map(str::to_string)
                });
            *entry = ReplayEntry::Subagent(ReplaySubagent {
                id: tc.call_id.clone(),
                name,
                agent,
                status: tc.status,
                report: tc.output.clone(),
                child_session_id: Some(child_id),
            });
        }
    }
    replay
}

pub fn session_usage_from_events(events: &[LoggedEvent]) -> Option<Usage> {
    events.iter().rev().find_map(|logged| match &logged.event {
        SessionEvent::UsageUpdated { cumulative, .. } => Some(*cumulative),
        _ => None,
    })
}

pub fn session_timing_from_events(events: &[LoggedEvent]) -> (Option<u64>, Option<f64>) {
    let mut turn_started_ms: Option<u64> = None;
    let mut last_turn_ms: Option<u64> = None;
    let mut tokens_per_sec: Option<f64> = None;
    for logged in events {
        match &logged.event {
            SessionEvent::TurnStarted { .. } => {
                turn_started_ms = Some(logged.ts_ms);
            }
            SessionEvent::TurnEnded { .. } => {
                if let Some(started) = turn_started_ms.take() {
                    last_turn_ms = Some(logged.ts_ms.saturating_sub(started));
                }
            }
            SessionEvent::UsageUpdated {
                tokens_per_sec: Some(speed),
                ..
            } if speed.is_finite() && *speed >= 0.0 => {
                tokens_per_sec = Some(*speed);
            }
            _ => {}
        }
    }
    (last_turn_ms, tokens_per_sec)
}

#[derive(Clone, Debug, PartialEq)]
pub struct PendingApproval {
    pub request_id: RequestId,
    pub kind: ApprovalKind,
    pub preview: ApprovalPreview,
    pub created_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingQuestion {
    pub request_id: RequestId,
    pub questions: Vec<QuestionPrompt>,
    pub created_at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingSessionInputs {
    pub approvals: Vec<PendingApproval>,
    pub questions: Vec<PendingQuestion>,
}

pub fn unresolved_inputs_from_events(events: &[LoggedEvent]) -> PendingSessionInputs {
    let mut out = PendingSessionInputs::default();
    for logged in events {
        match &logged.event {
            SessionEvent::ApprovalRequested {
                request_id,
                kind,
                preview,
            } => {
                if !out
                    .approvals
                    .iter()
                    .any(|item| item.request_id == *request_id)
                {
                    out.approvals.push(PendingApproval {
                        request_id: request_id.clone(),
                        kind: *kind,
                        preview: preview.clone(),
                        created_at_ms: logged.ts_ms,
                    });
                }
            }
            SessionEvent::ApprovalDecided { request_id, .. } => {
                out.approvals.retain(|item| item.request_id != *request_id);
            }
            SessionEvent::QuestionAsked {
                request_id,
                questions,
            } => {
                if !out
                    .questions
                    .iter()
                    .any(|item| item.request_id == *request_id)
                {
                    out.questions.push(PendingQuestion {
                        request_id: request_id.clone(),
                        questions: questions.clone(),
                        created_at_ms: logged.ts_ms,
                    });
                }
            }
            SessionEvent::QuestionAnswered { request_id, .. } => {
                out.questions.retain(|item| item.request_id != *request_id);
            }
            _ => {}
        }
    }
    out
}

fn parse_child_session_hint(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        line.trim()
            .strip_prefix("Hint: child_session_id: ")
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
    })
}

fn observation_status(status: ObservationStatus) -> ToolCallStatus {
    match status {
        ObservationStatus::Success => ToolCallStatus::Succeeded,
        ObservationStatus::Error | ObservationStatus::Refused => ToolCallStatus::Failed,
        ObservationStatus::Stopped => ToolCallStatus::Stopped,
    }
}
