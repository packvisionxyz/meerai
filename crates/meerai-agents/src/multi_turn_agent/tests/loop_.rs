use super::fixtures::*;

#[allow(unused_imports)]
use crate::harness::HarnessConfig;
#[allow(unused_imports)]
use crate::intercept::{Interceptor, StepAction, StepPlan, ToolOutcome, TurnStopAction};
#[allow(unused_imports)]
use crate::multi_turn_agent::compaction::*;
#[allow(unused_imports)]
use crate::multi_turn_agent::turn::*;
#[allow(unused_imports)]
use crate::multi_turn_agent::*;
#[allow(unused_imports)]
use futures::stream;
#[allow(unused_imports)]
use genai::chat::{MessageContent, StreamChunk, Usage};
#[allow(unused_imports)]
use meerai_core::{
    FileChangeKind, FileDiff, ObservationStatus, ToolDefinition, ToolError, async_trait,
};
#[allow(unused_imports)]
use meerai_policy::{ActionSelector, ApprovalMode, Effect, PermissionRule, PolicyEngine};
#[allow(unused_imports)]
use meerai_session::{COMPACTED_MARKER, Session, SessionConfig, SessionId};
#[allow(unused_imports)]
use std::collections::VecDeque;
#[allow(unused_imports)]
use std::path::{Path, PathBuf};
#[allow(unused_imports)]
use std::sync::Mutex;
#[allow(unused_imports)]
use std::sync::atomic::{AtomicUsize, Ordering};
#[allow(unused_imports)]
use tokio::sync::{Barrier, Notify};

#[tokio::test]
async fn repeated_failures_trigger_breaker_and_end_turn() {
    let step = |call_id: &str| {
        vec![ChatStreamEvent::End(tool_end(vec![tool_call(
            call_id, "fail",
        )]))]
    };
    let streamer = Arc::new(FakeStreamer::new(vec![
        step("c1"),
        step("c2"),
        step("c3"),
        step("c4"),
        vec![ChatStreamEvent::End(text_end("recovered"))],
    ]));

    let session = memory_session();
    let agent = harness_agent(
        streamer.clone(),
        vec![Box::new(EchoToolset)],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );

    let (cmd_tx, mut rx) = spawn_worker(agent);
    cmd_tx
        .send(AgentCommand::SubmitPrompt("go".to_string()))
        .unwrap();

    let mut code = None;
    let mut completions = Vec::new();
    while let Some(event) = rx.recv().await {
        match event {
            AgentEvent::Error {
                code: error_code, ..
            } => code = Some(error_code),
            AgentEvent::TurnCompleted { reason, .. } => {
                completions.push(reason);
                if completions.len() == 2 {
                    break;
                }
            }
            _ => {}
        }
    }
    assert_eq!(code, Some(ErrorCode::LoopDetected));
    assert_eq!(
        completions[0],
        TurnEndReason::Failed {
            error: format!("{LOOP_DETECTED} (echo-say)")
        }
    );
    assert_eq!(completions[1], TurnEndReason::Completed);

    let events = session_events(&session);
    let breakers: Vec<&SessionEvent> = events
        .iter()
        .filter(|event| matches!(event, SessionEvent::CircuitBreaker { .. }))
        .collect();
    assert_eq!(breakers.len(), 2);
    match breakers[0] {
        SessionEvent::CircuitBreaker { kind, action } => {
            assert_eq!(*kind, BreakerKind::RepeatedToolFailure);
            assert_eq!(*action, BreakerAction::DiagnosticInjected);
        }
        other => panic!("expected circuit breaker, got {other:?}"),
    }
    match breakers[1] {
        SessionEvent::CircuitBreaker { action, .. } => {
            assert_eq!(*action, BreakerAction::TurnFailed);
        }
        other => panic!("expected circuit breaker, got {other:?}"),
    }

    let injected = events.iter().any(|event| {
        matches!(
            event,
            SessionEvent::UserMessage { source: InputSource::RuntimeContext, content }
                if content.iter().any(|block| matches!(
                    block,
                    ContentBlock::Text(text) if text.contains("failed identically 3 times")
                ))
        )
    });
    assert!(injected);
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::TurnEnded {
            reason: TurnEndReason::Failed { error },
            ..
        } if error.starts_with(LOOP_DETECTED) && error.contains("echo-say")
    )));

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs.len(), 5);
    let next_request = format!("{:?}", reqs[3].messages);
    assert!(
        next_request.contains("failed identically 3 times"),
        "the breaker diagnostic must reach the next request: {next_request}"
    );

    let _ = cmd_tx.send(AgentCommand::Quit);
}

#[derive(Default)]
struct RecordingInterceptor {
    plans: Mutex<Vec<StepPlan>>,
    outcomes: Mutex<Vec<ToolOutcome>>,
    stop_at_step: Option<usize>,
    feedback: Option<String>,
}

impl Interceptor for RecordingInterceptor {
    fn before_step(&self, plan: &mut StepPlan) -> StepAction {
        self.plans.lock().unwrap().push(plan.clone());
        if self.stop_at_step == Some(plan.step_index) {
            StepAction::Stop {
                reason: Some("hook stop".to_string()),
            }
        } else {
            StepAction::Continue
        }
    }

    fn after_tool(&self, outcome: &ToolOutcome) -> Option<String> {
        self.outcomes.lock().unwrap().push(outcome.clone());
        self.feedback.clone()
    }
}

struct CountingStopInterceptor {
    left: Mutex<usize>,
}

impl Interceptor for CountingStopInterceptor {
    fn turn_stopping(&self, _turn_id: &TurnId, _step_index: usize) -> TurnStopAction {
        let mut left = self.left.lock().unwrap();
        if *left == 0 {
            return TurnStopAction::Finish;
        }
        *left -= 1;
        TurnStopAction::Continue {
            reason: "keep going".to_string(),
        }
    }
}

fn loop_call(call_id: &str, fn_name: &str, args: serde_json::Value) -> ToolCall {
    ToolCall {
        call_id: call_id.to_string(),
        fn_name: fn_name.to_string(),
        fn_arguments: args,
        thought_signatures: None,
    }
}
