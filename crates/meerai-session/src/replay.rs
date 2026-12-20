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
pub struct ReplayQuestion {
    pub request_id: String,
    pub questions: Vec<QuestionPrompt>,
    pub answers: Option<Vec<QuestionAnswer>>,
    pub resolved: bool,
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
                    answers: None,
                    resolved: false,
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
                    question.answers = answers.clone();
                    question.resolved = true;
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

#[cfg(test)]
mod tests {
    use meerai_core::ToolObservation;

    use super::*;
    use crate::{
        CallId, CompactionId, QuestionOption, RequestId, RewindScope, Seq, StreamDigest, TurnId,
        TurnTrigger,
    };

    #[test]
    fn replays_known_entries_and_skips_runtime_events() {
        let events = vec![
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(1),
                event: SessionEvent::SystemMessage {
                    sections: Vec::new(),
                    generation: 0,
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(2),
                event: SessionEvent::UserMessage {
                    source: InputSource::RuntimeContext,
                    content: vec![ContentBlock::Text("runtime context".to_string())],
                },
            },
            LoggedEvent {
                ts_ms: 1700000000000,
                seq: Seq(3),
                event: SessionEvent::UserMessage {
                    source: InputSource::User,
                    content: vec![ContentBlock::Text("hello".to_string())],
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(4),
                event: SessionEvent::AssistantMessage {
                    provider: "gemini".to_string(),
                    model: "gemini-3.8-flash".to_string(),
                    content: vec![
                        ContentBlock::Reasoning("thinking".to_string()),
                        ContentBlock::Text("answer".to_string()),
                    ],
                    tool_calls: Vec::new(),
                    call_signatures: Vec::new(),
                    usage: Usage::default(),
                    stream_digest: StreamDigest::default(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(5),
                event: SessionEvent::ToolCall {
                    call_id: CallId::from_raw("call-1"),
                    name: "code-read_file".to_string(),
                    args: "{\"path\":\"src/lib.rs\"}".to_string(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(6),
                event: SessionEvent::ToolResult {
                    call_id: CallId::from_raw("call-1"),
                    output: ToolObservation::success("file contents"),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(7),
                event: SessionEvent::ToolCall {
                    call_id: CallId::from_raw("call-2"),
                    name: "code-shell".to_string(),
                    args: "{}".to_string(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(8),
                event: SessionEvent::CompactionSummary {
                    compaction_id: CompactionId::from_raw("cmp-1"),
                    replaced: SeqRange {
                        start: Seq(1),
                        end_inclusive: Seq(4),
                    },
                    summary: "summary".to_string(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(9),
                event: SessionEvent::StepStarted {
                    step_id: crate::StepId::from_raw("step-1"),
                    turn_id: TurnId::from_raw("turn-1"),
                },
            },
        ];

        assert_eq!(
            replay_from_events(&events),
            vec![
                ReplayEntry::User {
                    text: "hello".to_string(),
                    at_ms: 1700000000000,
                },
                ReplayEntry::Assistant {
                    text: "answer".to_string(),
                    reasoning: "thinking".to_string(),
                    at_ms: 0,
                },
                ReplayEntry::ToolCall(ReplayToolCall {
                    call_id: "call-1".to_string(),
                    name: "code-read_file".to_string(),
                    args: "{\"path\":\"src/lib.rs\"}".to_string(),
                    status: ToolCallStatus::Succeeded,
                    output: Some("file contents".to_string()),
                }),
                ReplayEntry::ToolCall(ReplayToolCall {
                    call_id: "call-2".to_string(),
                    name: "code-shell".to_string(),
                    args: "{}".to_string(),
                    status: ToolCallStatus::Cancelled,
                    output: None,
                }),
                ReplayEntry::System {
                    text: "Compacted history".to_string(),
                },
            ]
        );
    }

    #[test]
    fn marks_unmatched_tool_calls_cancelled() {
        let events = vec![LoggedEvent {
            ts_ms: 0,
            seq: Seq(1),
            event: SessionEvent::ToolCall {
                call_id: CallId::from_raw("call-crashed"),
                name: "code-shell".to_string(),
                args: "{}".to_string(),
            },
        }];

        assert_eq!(
            replay_from_events(&events),
            vec![ReplayEntry::ToolCall(ReplayToolCall {
                call_id: "call-crashed".to_string(),
                name: "code-shell".to_string(),
                args: "{}".to_string(),
                status: ToolCallStatus::Cancelled,
                output: None,
            })]
        );
    }

    #[test]
    fn excludes_shadowed_events() {
        let events = vec![
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(1),
                event: SessionEvent::UserMessage {
                    source: InputSource::User,
                    content: vec![ContentBlock::Text("keep prompt".to_string())],
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(2),
                event: SessionEvent::AssistantMessage {
                    provider: "gemini".to_string(),
                    model: "gemini-3.8-flash".to_string(),
                    content: vec![ContentBlock::Text("keep reply".to_string())],
                    tool_calls: Vec::new(),
                    call_signatures: Vec::new(),
                    usage: Usage::default(),
                    stream_digest: StreamDigest::default(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(3),
                event: SessionEvent::TurnStarted {
                    turn_id: TurnId::from_raw("turn-reverted"),
                    trigger: TurnTrigger::UserPrompt,
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(4),
                event: SessionEvent::UserMessage {
                    source: InputSource::User,
                    content: vec![ContentBlock::Text("reverted prompt".to_string())],
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(5),
                event: SessionEvent::ToolCall {
                    call_id: CallId::from_raw("call-reverted"),
                    name: "code-write_file".to_string(),
                    args: "{}".to_string(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(6),
                event: SessionEvent::ToolResult {
                    call_id: CallId::from_raw("call-reverted"),
                    output: ToolObservation::success("written"),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(7),
                event: SessionEvent::AssistantMessage {
                    provider: "gemini".to_string(),
                    model: "gemini-3.8-flash".to_string(),
                    content: vec![ContentBlock::Text("reverted reply".to_string())],
                    tool_calls: Vec::new(),
                    call_signatures: Vec::new(),
                    usage: Usage::default(),
                    stream_digest: StreamDigest::default(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(8),
                event: SessionEvent::RewindApplied {
                    turn_id: TurnId::from_raw("turn-reverted"),
                    scope: RewindScope::Conversation,
                    restored: Vec::new(),
                    replaced: Some(SeqRange {
                        start: Seq(3),
                        end_inclusive: Seq(7),
                    }),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(9),
                event: SessionEvent::CompactionSummary {
                    compaction_id: CompactionId::from_raw("cmp-keep"),
                    replaced: SeqRange {
                        start: Seq(1),
                        end_inclusive: Seq(2),
                    },
                    summary: "summary".to_string(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(10),
                event: SessionEvent::UserMessage {
                    source: InputSource::User,
                    content: vec![ContentBlock::Text("after revert".to_string())],
                },
            },
        ];

        assert_eq!(
            replay_from_events(&events),
            vec![
                ReplayEntry::User {
                    text: "keep prompt".to_string(),
                    at_ms: 0,
                },
                ReplayEntry::Assistant {
                    text: "keep reply".to_string(),
                    reasoning: String::new(),
                    at_ms: 0,
                },
                ReplayEntry::System {
                    text: "Compacted history".to_string(),
                },
                ReplayEntry::User {
                    text: "after revert".to_string(),
                    at_ms: 0,
                },
            ]
        );
    }

    #[test]
    fn converts_subagent_run_with_child_hint() {
        let events = vec![
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(1),
                event: SessionEvent::ToolCall {
                    call_id: CallId::from_raw("sub-call"),
                    name: "subagent-run".to_string(),
                    args: "{\"agent\":\"explore\",\"task\":\"find it\",\"name\":\"parser scan\"}"
                        .to_string(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(2),
                event: SessionEvent::ToolResult {
                    call_id: CallId::from_raw("sub-call"),
                    output: ToolObservation {
                        hint: Some("child_session_id: ses-child-replay".to_string()),
                        ..ToolObservation::success("found it")
                    },
                },
            },
        ];

        assert_eq!(
            replay_from_events(&events),
            vec![ReplayEntry::Subagent(ReplaySubagent {
                id: "sub-call".to_string(),
                name: Some("parser scan".to_string()),
                agent: "explore".to_string(),
                status: ToolCallStatus::Succeeded,
                report: Some("found it\nHint: child_session_id: ses-child-replay".to_string()),
                child_session_id: Some("ses-child-replay".to_string()),
            })]
        );
    }

    #[test]
    fn converts_acp_run_with_child_hint() {
        let events = vec![
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(1),
                event: SessionEvent::ToolCall {
                    call_id: CallId::from_raw("acp-call"),
                    name: "acp-run".to_string(),
                    args: "{\"agent\":\"agy\",\"task\":\"fix the test\"}".to_string(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(2),
                event: SessionEvent::ToolResult {
                    call_id: CallId::from_raw("acp-call"),
                    output: ToolObservation {
                        hint: Some("child_session_id: ses-acp-child".to_string()),
                        ..ToolObservation::success("test fixed")
                    },
                },
            },
        ];

        assert_eq!(
            replay_from_events(&events),
            vec![ReplayEntry::Subagent(ReplaySubagent {
                id: "acp-call".to_string(),
                name: None,
                agent: "agy".to_string(),
                status: ToolCallStatus::Succeeded,
                report: Some("test fixed\nHint: child_session_id: ses-acp-child".to_string()),
                child_session_id: Some("ses-acp-child".to_string()),
            })]
        );
    }

    #[test]
    fn session_usage_from_events_returns_last_cumulative_usage() {
        let events = vec![
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(1),
                event: SessionEvent::UsageUpdated {
                    usage: Usage::default(),
                    cumulative: Usage {
                        prompt_tokens: Some(10),
                        completion_tokens: Some(5),
                        total_tokens: Some(15),
                        cached_tokens: None,
                        cache_creation_tokens: None,
                    },
                    tokens_per_sec: None,
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(2),
                event: SessionEvent::UsageUpdated {
                    usage: Usage::default(),
                    cumulative: Usage {
                        prompt_tokens: Some(20),
                        completion_tokens: Some(7),
                        total_tokens: Some(27),
                        cached_tokens: None,
                        cache_creation_tokens: None,
                    },
                    tokens_per_sec: None,
                },
            },
        ];

        assert_eq!(
            session_usage_from_events(&events),
            Some(Usage {
                prompt_tokens: Some(20),
                completion_tokens: Some(7),
                total_tokens: Some(27),
                cached_tokens: None,
                cache_creation_tokens: None,
            })
        );
        assert_eq!(session_usage_from_events(&[]), None);
    }

    #[test]
    fn session_timing_from_events_restores_last_turn_and_speed() {
        let events = vec![
            LoggedEvent {
                ts_ms: 1_000,
                seq: Seq(1),
                event: SessionEvent::TurnStarted {
                    turn_id: TurnId::from_raw("t1"),
                    trigger: TurnTrigger::UserPrompt,
                },
            },
            LoggedEvent {
                ts_ms: 1_500,
                seq: Seq(2),
                event: SessionEvent::UsageUpdated {
                    usage: Usage::default(),
                    cumulative: Usage::default(),
                    tokens_per_sec: Some(42.5),
                },
            },
            LoggedEvent {
                ts_ms: 3_400,
                seq: Seq(3),
                event: SessionEvent::TurnEnded {
                    turn_id: TurnId::from_raw("t1"),
                    reason: crate::TurnEndReason::Completed,
                },
            },
        ];

        assert_eq!(
            session_timing_from_events(&events),
            (Some(2_400), Some(42.5))
        );
        assert_eq!(session_timing_from_events(&[]), (None, None));
    }

    #[test]
    fn replays_questions_with_answers_and_skips_the_tool_row() {
        let request_id = RequestId::from_raw("req-1");
        let questions = vec![QuestionPrompt {
            header: "Update scope".to_string(),
            question: "Code or docs?".to_string(),
            options: vec![QuestionOption {
                label: "Code + docs".to_string(),
                description: None,
            }],
            multiple: false,
        }];
        let answers = vec![QuestionAnswer {
            header: "Update scope".to_string(),
            selected: vec!["Code + docs".to_string()],
        }];
        let events = vec![
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(1),
                event: SessionEvent::ToolCall {
                    call_id: CallId::from_raw("call-q"),
                    name: "question-ask".to_string(),
                    args: "{}".to_string(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(2),
                event: SessionEvent::QuestionAsked {
                    request_id: request_id.clone(),
                    questions: questions.clone(),
                },
            },
            LoggedEvent {
                ts_ms: 0,
                seq: Seq(3),
                event: SessionEvent::QuestionAnswered {
                    request_id,
                    answers: Some(answers.clone()),
                },
            },
        ];
        assert_eq!(
            replay_from_events(&events),
            vec![ReplayEntry::Question(ReplayQuestion {
                request_id: "req-1".to_string(),
                questions,
                answers: Some(answers),
                resolved: true,
            })]
        );
    }

    #[test]
    fn collects_only_unresolved_approvals_and_questions_with_timestamps() {
        let events = vec![
            LoggedEvent {
                ts_ms: 100,
                seq: Seq(1),
                event: SessionEvent::ApprovalRequested {
                    request_id: RequestId::from_raw("apr-done"),
                    kind: ApprovalKind::ToolCall,
                    preview: crate::ApprovalPreview {
                        title: "Edit".into(),
                        detail: "a.rs".into(),
                    },
                },
            },
            LoggedEvent {
                ts_ms: 120,
                seq: Seq(2),
                event: SessionEvent::ApprovalDecided {
                    request_id: RequestId::from_raw("apr-done"),
                    decision: crate::ApprovalDecision::Accept,
                    scope: None,
                },
            },
            LoggedEvent {
                ts_ms: 200,
                seq: Seq(3),
                event: SessionEvent::ApprovalRequested {
                    request_id: RequestId::from_raw("apr-open"),
                    kind: ApprovalKind::Spend,
                    preview: crate::ApprovalPreview {
                        title: "Cap".into(),
                        detail: "$1".into(),
                    },
                },
            },
            LoggedEvent {
                ts_ms: 300,
                seq: Seq(4),
                event: SessionEvent::QuestionAsked {
                    request_id: RequestId::from_raw("q-open"),
                    questions: vec![QuestionPrompt {
                        header: "Choice".into(),
                        question: "Which?".into(),
                        options: vec![],
                        multiple: false,
                    }],
                },
            },
            LoggedEvent {
                ts_ms: 350,
                seq: Seq(5),
                event: SessionEvent::QuestionAsked {
                    request_id: RequestId::from_raw("q-done"),
                    questions: vec![],
                },
            },
            LoggedEvent {
                ts_ms: 360,
                seq: Seq(6),
                event: SessionEvent::QuestionAnswered {
                    request_id: RequestId::from_raw("q-done"),
                    answers: None,
                },
            },
        ];

        let unresolved = unresolved_inputs_from_events(&events);
        assert_eq!(unresolved.approvals.len(), 1);
        assert_eq!(unresolved.approvals[0].request_id.as_str(), "apr-open");
        assert_eq!(unresolved.approvals[0].kind, ApprovalKind::Spend);
        assert_eq!(unresolved.approvals[0].created_at_ms, 200);
        assert_eq!(unresolved.questions.len(), 1);
        assert_eq!(unresolved.questions[0].request_id.as_str(), "q-open");
        assert_eq!(unresolved.questions[0].created_at_ms, 300);
    }
}
