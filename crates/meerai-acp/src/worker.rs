use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use meerai_agents::events::{
    ApprovalDecision, ApprovalKind, ApprovalPreview, ContentBlock, GrantScope, RequestId,
};
use meerai_agents::{
    AbortCause, AgentCommand, AgentEvent, ApprovalRequest, CallId, ErrorCode, ItemDelta, ItemId,
    ItemStatus, PlanStep, PlanStepStatus, SessionItem, TurnEndReason, TurnId,
};
use meerai_core::{EffectClass, ToolObservation};
use meerai_session::{
    ContextBreakdown, InputSource, Session, SessionEvent, StreamDigest, TurnTrigger, Usage,
};
use tokio::sync::mpsc;

use crate::events::{
    AcpEvent, AcpPermissionKind, AcpPermissionOption, AcpPermissionRequest, AcpPlanStep,
    AcpToolCall, AcpToolCallUpdate,
};
use crate::{AcpPreset, AcpSession, AcpStart, connect_with};

const EXTERNAL_AGENT_DETAIL: &str = "ACP permission request from the external agent. meerai policy, path guards, redaction, and sandbox do not apply.";

pub struct AcpWorkerConfig {
    pub session: Session,
    pub preset: AcpPreset,
    pub cwd: PathBuf,
    pub start: AcpStart,
}

pub fn spawn_acp_worker(
    config: AcpWorkerConfig,
) -> (
    mpsc::UnboundedSender<AgentCommand>,
    mpsc::UnboundedReceiver<AgentEvent>,
) {
    let (command_tx, command_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();
    tokio::spawn(run(config, command_rx, event_tx));
    (command_tx, event_rx)
}

async fn run(
    config: AcpWorkerConfig,
    mut commands: mpsc::UnboundedReceiver<AgentCommand>,
    events: mpsc::UnboundedSender<AgentEvent>,
) {
    let AcpWorkerConfig {
        session,
        preset,
        cwd,
        start,
    } = config;
    let mut state = AcpTurnState::new(preset.id);
    let mut acp = match connect_with(preset, cwd, start).await {
        Ok(acp) => acp,
        Err(error) => {
            let _ = events.send(AgentEvent::Error {
                code: ErrorCode::Provider,
                message: error.to_string(),
            });
            return;
        }
    };
    let _ = session
        .set_remote_session(state.harness(), acp.session_id.clone())
        .await;
    let initial_model = acp.handshake().model.clone();
    let mut connected_model = None;
    let mut incoming = detach_events(&mut acp);
    while let Some(event) = incoming.recv().await {
        if let AcpEvent::Connected { model, .. } = event {
            connected_model = model;
            break;
        }
    }
    if let Some(model) = state.set_reported_model(connected_model.or(initial_model)) {
        let _ = session.set_model(&model).await;
    }
    let mut queued: VecDeque<String> = VecDeque::new();

    loop {
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else {
                    break;
                };
                match command {
                    AgentCommand::SubmitPrompt(prompt) | AgentCommand::SubmitPromptWithImages { prompt, .. } => {
                        if state.is_active() {
                            queued.push_back(prompt);
                        } else {
                            begin(&mut state, &acp, &session, &events, prompt).await;
                        }
                    }
                    AgentCommand::Cancel => {
                        if let Err(error) = acp.cancel().await {
                            let _ = events.send(AgentEvent::Error {
                                code: ErrorCode::Provider,
                                message: error.to_string(),
                            });
                        }
                    }
                    AgentCommand::Approve {
                        request_id,
                        decision,
                        scope,
                    } => {
                        if let Some((emission, reply)) =
                            state.resolve_permission(&request_id, &decision, scope)
                        {
                            apply(&session, &events, emission).await;
                            match reply {
                                PermissionReply::Selected {
                                    acp_request_id,
                                    option_id,
                                } => {
                                    let _ = acp.reply_permission(acp_request_id, option_id).await;
                                }
                                PermissionReply::Cancelled { acp_request_id } => {
                                    let _ = acp.cancel_permission(acp_request_id).await;
                                }
                            }
                        }
                    }
                    AgentCommand::Quit => {
                        let _ = acp.shutdown().await;
                        break;
                    }
                    AgentCommand::ResumeLoop => {
                        let _ = events.send(AgentEvent::Error {
                            code: ErrorCode::Internal,
                            message: "Loop resume is not supported in ACP sessions.".to_string(),
                        });
                    }
                    AgentCommand::Steer(_)
                    | AgentCommand::SetModel { .. }
                    | AgentCommand::SetPlanUsage { .. }
                    | AgentCommand::SetSampling { .. }
                    | AgentCommand::SetPermissionMode(_)
                    | AgentCommand::UpdatePolicy { .. }
                    | AgentCommand::SetBudget { .. }
                    | AgentCommand::Compact { .. }
                    | AgentCommand::SetProjectionOverrides { .. }
                    | AgentCommand::SetTurnPinned { .. }
                    | AgentCommand::InspectContext
                    | AgentCommand::SpawnSubagent { .. }
                    | AgentCommand::CancelSubagent { .. }
                    | AgentCommand::ApplyAgent { .. }
                    | AgentCommand::ApplySkill { .. }
                    | AgentCommand::Reload { .. }
                    | AgentCommand::SetHooks(_)
                    | AgentCommand::Rewind { .. }
                    | AgentCommand::AnswerQuestion { .. }
                    | AgentCommand::Reset => {}
                }
            }
            event = incoming.recv() => {
                let Some(event) = event else {
                    break;
                };
                match event {
                    AcpEvent::TextDelta(chunk) => {
                        apply(&session, &events, state.text_delta(&chunk)).await;
                    }
                    AcpEvent::ThoughtDelta(chunk) => {
                        apply(&session, &events, state.thought_delta(&chunk)).await;
                    }
                    AcpEvent::ToolCall(call) => {
                        apply(&session, &events, state.tool_call(&call)).await;
                    }
                    AcpEvent::ToolCallUpdate(update) => {
                        apply(&session, &events, state.tool_call_update(&update)).await;
                    }
                    AcpEvent::Plan(steps) => {
                        apply(&session, &events, state.plan(&steps)).await;
                    }
                    AcpEvent::PermissionRequest(request) => match state.permission(&request) {
                        Some(emission) => apply(&session, &events, emission).await,
                        None => {
                            let _ = acp.cancel_permission(request.request_id).await;
                        }
                    },
                    AcpEvent::Finished { stop_reason } => {
                        apply(&session, &events, state.finished(&stop_reason)).await;
                        if let Some(prompt) = queued.pop_front() {
                            begin(&mut state, &acp, &session, &events, prompt).await;
                        }
                    }
                    AcpEvent::Error(message) => {
                        apply(&session, &events, state.error(&message)).await;
                    }
                    AcpEvent::ModelChanged(model) => {
                        if let Some(next) = state.set_reported_model(Some(model)) {
                            let _ = session.set_model(&next).await;
                        }
                    }
                    AcpEvent::Usage { used, size } => {
                        apply(&session, &events, state.usage(used, size)).await;
                    }
                    AcpEvent::Connected { .. } => {}
                }
            }
        }
    }
}

fn detach_events(acp: &mut AcpSession) -> mpsc::UnboundedReceiver<AcpEvent> {
    let (_placeholder_tx, placeholder) = mpsc::unbounded_channel();
    std::mem::replace(&mut acp.events, placeholder)
}

async fn begin(
    state: &mut AcpTurnState,
    acp: &AcpSession,
    session: &Session,
    events: &mpsc::UnboundedSender<AgentEvent>,
    prompt: String,
) {
    let emission = state.start_turn(&prompt);
    apply(session, events, emission).await;
    if let Err(error) = acp.prompt(prompt).await {
        let message = error.to_string();
        apply(session, events, state.error(&message)).await;
    }
}

async fn apply(
    session: &Session,
    events: &mpsc::UnboundedSender<AgentEvent>,
    emission: TurnEmission,
) {
    for event in emission.log {
        let _ = session.append(event).await;
    }
    for event in emission.events {
        let _ = events.send(event);
    }
}

struct AcpTurnState {
    preset: String,
    reported_model: Option<String>,
    turn: Option<ActiveTurn>,
    permissions: HashMap<RequestId, PendingPermission>,
}

struct ActiveTurn {
    turn_id: TurnId,
    text: String,
    text_item: Option<ItemId>,
    reasoning: String,
    reasoning_item: Option<ItemId>,
    calls: HashMap<String, ToolItem>,
}

#[derive(Clone)]
struct ToolItem {
    item_id: ItemId,
    name: String,
    args: String,
}

struct PendingPermission {
    acp_request_id: u64,
    options: Vec<AcpPermissionOption>,
}

#[derive(Default)]
struct TurnEmission {
    log: Vec<SessionEvent>,
    events: Vec<AgentEvent>,
}

enum PermissionReply {
    Selected {
        acp_request_id: u64,
        option_id: String,
    },
    Cancelled {
        acp_request_id: u64,
    },
}

impl AcpTurnState {
    fn new(preset: impl Into<String>) -> Self {
        Self {
            preset: preset.into(),
            reported_model: None,
            turn: None,
            permissions: HashMap::new(),
        }
    }

    fn harness(&self) -> String {
        format!("acp:{}", self.preset)
    }

    fn set_reported_model(&mut self, model: Option<String>) -> Option<String> {
        let trimmed = model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())?;
        if self.reported_model.as_deref() == Some(trimmed.as_str()) {
            return None;
        }
        self.reported_model = Some(trimmed.clone());
        Some(trimmed)
    }

    fn effective_turn_model(&self) -> String {
        self.reported_model
            .clone()
            .unwrap_or_else(|| self.harness())
    }

    fn effective_log_model(&self) -> String {
        self.reported_model
            .clone()
            .unwrap_or_else(|| self.preset.clone())
    }

    fn is_active(&self) -> bool {
        self.turn.is_some()
    }

    fn usage(&self, used: u64, size: u64) -> TurnEmission {
        let mut emission = TurnEmission::default();
        if used == 0 && size == 0 {
            return emission;
        }
        emission.events.push(AgentEvent::ContextUpdated {
            breakdown: ContextBreakdown {
                context_window_tokens: size,
                high_watermark_tokens: size,
                estimated_total_tokens: used,
                ..ContextBreakdown::default()
            },
        });
        emission
    }

    fn start_turn(&mut self, prompt: &str) -> TurnEmission {
        let turn_id = TurnId::new();
        self.turn = Some(ActiveTurn {
            turn_id: turn_id.clone(),
            text: String::new(),
            text_item: None,
            reasoning: String::new(),
            reasoning_item: None,
            calls: HashMap::new(),
        });
        let mut emission = TurnEmission::default();
        emission.log.push(SessionEvent::TurnStarted {
            turn_id: turn_id.clone(),
            trigger: TurnTrigger::UserPrompt,
        });
        emission.log.push(SessionEvent::UserMessage {
            source: InputSource::User,
            content: vec![ContentBlock::Text(prompt.to_string())],
        });
        emission.events.push(AgentEvent::TurnStarted {
            turn_id,
            model: self.effective_turn_model(),
        });
        emission
    }

    fn text_delta(&mut self, chunk: &str) -> TurnEmission {
        let mut emission = TurnEmission::default();
        let Some(turn) = self.turn.as_mut() else {
            return emission;
        };
        let item_id = match turn.text_item.clone() {
            Some(id) => id,
            None => {
                let id = ItemId::new();
                turn.text_item = Some(id.clone());
                emission.events.push(AgentEvent::ItemStarted {
                    item: SessionItem::AgentMessage {
                        id: id.clone(),
                        text: String::new(),
                    },
                });
                id
            }
        };
        turn.text.push_str(chunk);
        emission.events.push(AgentEvent::ItemDelta {
            item_id,
            delta: ItemDelta::AgentText(chunk.to_string()),
        });
        emission
    }

    fn thought_delta(&mut self, chunk: &str) -> TurnEmission {
        let mut emission = TurnEmission::default();
        let Some(turn) = self.turn.as_mut() else {
            return emission;
        };
        let item_id = match turn.reasoning_item.clone() {
            Some(id) => id,
            None => {
                let id = ItemId::new();
                turn.reasoning_item = Some(id.clone());
                emission.events.push(AgentEvent::ItemStarted {
                    item: SessionItem::Reasoning {
                        id: id.clone(),
                        summary: String::new(),
                    },
                });
                id
            }
        };
        turn.reasoning.push_str(chunk);
        emission.events.push(AgentEvent::ItemDelta {
            item_id,
            delta: ItemDelta::ReasoningSummary(chunk.to_string()),
        });
        emission
    }

    fn tool_call(&mut self, call: &AcpToolCall) -> TurnEmission {
        let mut emission = TurnEmission::default();
        let Some(turn) = self.turn.as_mut() else {
            return emission;
        };
        let item_id = ItemId::new();
        let args = call.raw_input.clone().unwrap_or_default();
        turn.calls.insert(
            call.id.clone(),
            ToolItem {
                item_id: item_id.clone(),
                name: call.title.clone(),
                args: args.clone(),
            },
        );
        let call_id = CallId::from_raw(call.id.clone());
        emission.log.push(SessionEvent::ToolCall {
            call_id: call_id.clone(),
            name: call.title.clone(),
            args: args.clone(),
        });
        emission.events.push(AgentEvent::ItemStarted {
            item: SessionItem::ToolCall {
                id: item_id,
                call_id,
                name: call.title.clone(),
                args,
                effect: EffectClass::External,
                status: item_status(&call.status),
                output: None,
            },
        });
        emission
    }

    fn tool_call_update(&mut self, update: &AcpToolCallUpdate) -> TurnEmission {
        let mut emission = TurnEmission::default();
        let Some(turn) = self.turn.as_mut() else {
            return emission;
        };
        let record = match turn.calls.get(&update.id).cloned() {
            Some(record) => record,
            None => {
                let record = ToolItem {
                    item_id: ItemId::new(),
                    name: String::new(),
                    args: String::new(),
                };
                emission.events.push(AgentEvent::ItemStarted {
                    item: SessionItem::ToolCall {
                        id: record.item_id.clone(),
                        call_id: CallId::from_raw(update.id.clone()),
                        name: record.name.clone(),
                        args: record.args.clone(),
                        effect: EffectClass::External,
                        status: item_status(&update.status),
                        output: None,
                    },
                });
                turn.calls.insert(update.id.clone(), record.clone());
                record
            }
        };
        let call_id = CallId::from_raw(update.id.clone());
        emission.log.push(SessionEvent::ToolResult {
            call_id: call_id.clone(),
            output: observation(update),
        });
        emission.events.push(AgentEvent::ItemCompleted {
            item: SessionItem::ToolCall {
                id: record.item_id.clone(),
                call_id,
                name: record.name.clone(),
                args: record.args.clone(),
                effect: EffectClass::External,
                status: item_status(&update.status),
                output: update.output.clone(),
            },
        });
        emission
    }

    fn plan(&mut self, steps: &[AcpPlanStep]) -> TurnEmission {
        let mut emission = TurnEmission::default();
        let item = SessionItem::Plan {
            id: ItemId::new(),
            steps: steps.iter().map(plan_step).collect(),
        };
        emission
            .events
            .push(AgentEvent::ItemStarted { item: item.clone() });
        emission.events.push(AgentEvent::ItemCompleted { item });
        emission
    }

    fn permission(&mut self, request: &AcpPermissionRequest) -> Option<TurnEmission> {
        let turn_id = self.turn.as_ref()?.turn_id.clone();
        let request_id = RequestId::new();
        let mut detail = EXTERNAL_AGENT_DETAIL.to_string();
        for path in &request.tool_call.locations {
            detail.push_str(&format!("\npath: {}", path.display()));
        }
        let preview = ApprovalPreview {
            title: format!("External agent permission: {}", request.tool_call.title),
            detail,
        };
        self.permissions.insert(
            request_id.clone(),
            PendingPermission {
                acp_request_id: request.request_id,
                options: request.options.clone(),
            },
        );
        let mut emission = TurnEmission::default();
        emission.log.push(SessionEvent::ApprovalRequested {
            request_id: request_id.clone(),
            kind: ApprovalKind::ExternalAgent,
            preview: preview.clone(),
        });
        emission.events.push(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id,
                turn_id,
                kind: ApprovalKind::ExternalAgent,
                preview,
                effect: Some(EffectClass::External),
            },
        });
        Some(emission)
    }

    fn resolve_permission(
        &mut self,
        request_id: &RequestId,
        decision: &ApprovalDecision,
        scope: Option<GrantScope>,
    ) -> Option<(TurnEmission, PermissionReply)> {
        let pending = self.permissions.remove(request_id)?;
        let reply = match select_option(&pending.options, decision) {
            Some(option_id) => PermissionReply::Selected {
                acp_request_id: pending.acp_request_id,
                option_id,
            },
            None => PermissionReply::Cancelled {
                acp_request_id: pending.acp_request_id,
            },
        };
        let mut emission = TurnEmission::default();
        emission.log.push(SessionEvent::ApprovalDecided {
            request_id: request_id.clone(),
            decision: decision.clone(),
            scope,
        });
        emission.events.push(AgentEvent::ApprovalResolved {
            request_id: request_id.clone(),
        });
        Some((emission, reply))
    }

    fn finished(&mut self, stop_reason: &str) -> TurnEmission {
        let mut emission = TurnEmission::default();
        let Some(turn) = self.turn.take() else {
            return emission;
        };
        if let Some(id) = turn.reasoning_item {
            emission.events.push(AgentEvent::ItemCompleted {
                item: SessionItem::Reasoning {
                    id,
                    summary: turn.reasoning.clone(),
                },
            });
        }
        if let Some(id) = turn.text_item {
            emission.events.push(AgentEvent::ItemCompleted {
                item: SessionItem::AgentMessage {
                    id,
                    text: turn.text.clone(),
                },
            });
        }
        if !turn.text.is_empty() {
            emission.log.push(SessionEvent::AssistantMessage {
                provider: self.harness(),
                model: self.effective_log_model(),
                content: vec![ContentBlock::Text(turn.text)],
                tool_calls: Vec::new(),
                call_signatures: Vec::new(),
                usage: Usage::default(),
                stream_digest: StreamDigest::default(),
            });
        }
        let reason = turn_end_reason(stop_reason);
        emission.log.push(SessionEvent::TurnEnded {
            turn_id: turn.turn_id.clone(),
            reason: reason.clone(),
        });
        emission.events.push(AgentEvent::TurnCompleted {
            turn_id: turn.turn_id,
            reason,
        });
        emission
    }

    fn error(&mut self, message: &str) -> TurnEmission {
        let mut emission = TurnEmission::default();
        emission.events.push(AgentEvent::Error {
            code: ErrorCode::Provider,
            message: message.to_string(),
        });
        let Some(turn) = self.turn.take() else {
            return emission;
        };
        let error = message.to_string();
        emission.log.push(SessionEvent::Error {
            code: ErrorCode::Provider,
            message: error.clone(),
            retryable: false,
        });
        emission.log.push(SessionEvent::TurnEnded {
            turn_id: turn.turn_id.clone(),
            reason: TurnEndReason::Failed {
                error: error.clone(),
            },
        });
        emission.events.push(AgentEvent::TurnCompleted {
            turn_id: turn.turn_id,
            reason: TurnEndReason::Failed { error },
        });
        emission
    }
}

fn select_option(options: &[AcpPermissionOption], decision: &ApprovalDecision) -> Option<String> {
    let (primary, fallback) = match decision {
        ApprovalDecision::Accept => (AcpPermissionKind::AllowOnce, AcpPermissionKind::AllowAlways),
        ApprovalDecision::AcceptForSession => {
            (AcpPermissionKind::AllowAlways, AcpPermissionKind::AllowOnce)
        }
        ApprovalDecision::Decline | ApprovalDecision::DeclineWithReason(_) => (
            AcpPermissionKind::RejectOnce,
            AcpPermissionKind::RejectAlways,
        ),
        ApprovalDecision::Cancel => return None,
    };
    find_option(options, primary).or_else(|| find_option(options, fallback))
}

fn find_option(options: &[AcpPermissionOption], kind: AcpPermissionKind) -> Option<String> {
    options
        .iter()
        .find(|option| option.kind == kind)
        .map(|option| option.option_id.clone())
}

fn item_status(status: &str) -> ItemStatus {
    match status {
        "pending" => ItemStatus::Proposed,
        "in_progress" => ItemStatus::InProgress,
        "completed" => ItemStatus::Succeeded,
        "failed" => ItemStatus::Failed,
        _ => ItemStatus::Pending,
    }
}

fn observation(update: &AcpToolCallUpdate) -> ToolObservation {
    let output = update.output.clone().unwrap_or_default();
    match update.status.as_str() {
        "failed" => ToolObservation::error(output),
        _ => ToolObservation::success(output),
    }
}

fn plan_step(step: &AcpPlanStep) -> PlanStep {
    PlanStep {
        text: step.content.clone(),
        status: plan_status(&step.status),
    }
}

fn plan_status(status: &str) -> PlanStepStatus {
    match status {
        "in_progress" => PlanStepStatus::InProgress,
        "completed" => PlanStepStatus::Completed,
        _ => PlanStepStatus::Pending,
    }
}

fn turn_end_reason(stop_reason: &str) -> TurnEndReason {
    match stop_reason {
        "max_tokens" => TurnEndReason::MaxTokens,
        "cancelled" => TurnEndReason::Aborted {
            cause: AbortCause::User,
        },
        "refusal" => TurnEndReason::Failed {
            error: "agent refused".to_string(),
        },
        _ => TurnEndReason::Completed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool_call() -> AcpToolCall {
        AcpToolCall {
            id: "call-1".to_string(),
            title: "Edit src/lib.rs".to_string(),
            kind: "edit".to_string(),
            status: "pending".to_string(),
            raw_input: Some("{\"path\":\"src/lib.rs\"}".to_string()),
            locations: Vec::new(),
        }
    }

    fn permission_options() -> Vec<AcpPermissionOption> {
        vec![
            AcpPermissionOption {
                option_id: "allow-once".to_string(),
                name: "Allow once".to_string(),
                kind: AcpPermissionKind::AllowOnce,
            },
            AcpPermissionOption {
                option_id: "allow-always".to_string(),
                name: "Always allow".to_string(),
                kind: AcpPermissionKind::AllowAlways,
            },
            AcpPermissionOption {
                option_id: "reject-once".to_string(),
                name: "Reject".to_string(),
                kind: AcpPermissionKind::RejectOnce,
            },
            AcpPermissionOption {
                option_id: "reject-always".to_string(),
                name: "Always reject".to_string(),
                kind: AcpPermissionKind::RejectAlways,
            },
        ]
    }

    fn permission_request() -> AcpPermissionRequest {
        AcpPermissionRequest {
            request_id: 3,
            tool_call: tool_call(),
            options: permission_options(),
        }
    }

    fn text_of(event: &AgentEvent) -> Option<&str> {
        match event {
            AgentEvent::ItemDelta {
                delta: ItemDelta::AgentText(text),
                ..
            } => Some(text),
            _ => None,
        }
    }

    #[test]
    fn start_turn_logs_prompt_and_emits_turn_started() {
        let mut state = AcpTurnState::new("agy");
        let emission = state.start_turn("hello");
        assert!(state.is_active());
        assert!(matches!(
            emission.log[0],
            SessionEvent::TurnStarted {
                trigger: TurnTrigger::UserPrompt,
                ..
            }
        ));
        assert_eq!(
            emission.log[1],
            SessionEvent::UserMessage {
                source: InputSource::User,
                content: vec![ContentBlock::Text("hello".to_string())],
            }
        );
        match &emission.events[0] {
            AgentEvent::TurnStarted { model, .. } => assert_eq!(model, "acp:agy"),
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn text_deltas_open_one_item_and_finish_with_assistant_message() {
        let mut state = AcpTurnState::new("agy");
        state.start_turn("hi");
        let first = state.text_delta("OK");
        assert_eq!(first.events.len(), 2);
        let item_id = match &first.events[0] {
            AgentEvent::ItemStarted {
                item: SessionItem::AgentMessage { id, text },
            } => {
                assert!(text.is_empty());
                id.clone()
            }
            other => panic!("unexpected event: {other:?}"),
        };
        match &first.events[1] {
            AgentEvent::ItemDelta {
                item_id: delta_id,
                delta,
            } => {
                assert_eq!(delta_id, &item_id);
                assert_eq!(delta, &ItemDelta::AgentText("OK".to_string()));
            }
            other => panic!("unexpected event: {other:?}"),
        }
        let second = state.text_delta("!");
        assert_eq!(second.events.len(), 1);
        assert_eq!(text_of(&second.events[0]), Some("!"));

        let done = state.finished("end_turn");
        assert!(!state.is_active());
        match &done.events[0] {
            AgentEvent::ItemCompleted {
                item: SessionItem::AgentMessage { id, text },
            } => {
                assert_eq!(id, &item_id);
                assert_eq!(text, "OK!");
            }
            other => panic!("unexpected event: {other:?}"),
        }
        let assistant = done
            .log
            .iter()
            .find_map(|event| match event {
                SessionEvent::AssistantMessage {
                    provider,
                    model,
                    content,
                    ..
                } => Some((provider.clone(), model.clone(), content.clone())),
                _ => None,
            })
            .expect("assistant message logged");
        assert_eq!(assistant.0, "acp:agy");
        assert_eq!(assistant.1, "agy");
        assert_eq!(assistant.2, vec![ContentBlock::Text("OK!".to_string())]);
        assert!(
            done.log
                .iter()
                .any(|event| matches!(event, SessionEvent::TurnEnded { .. }))
        );
        match done.events.last() {
            Some(AgentEvent::TurnCompleted { reason, .. }) => {
                assert_eq!(reason, &TurnEndReason::Completed);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
