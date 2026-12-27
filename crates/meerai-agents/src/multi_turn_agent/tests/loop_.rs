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

#[tokio::test]
async fn repeated_identical_tool_batches_end_with_loop_detected() {
    let batch = || {
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: "c1".to_string(),
            fn_name: "echo-say".to_string(),
            fn_arguments: serde_json::json!({"text": "hi"}),
            thought_signatures: None,
        }]))]
    };
    let streamer = Arc::new(FakeStreamer::new(vec![
        batch(),
        batch(),
        batch(),
        batch(),
        batch(),
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(EchoToolset)],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 10,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("loop must fail");
    assert!(
        format!("{error:#}").contains("(echo-say)"),
        "loop message must name the offending call: {error:#}"
    );
    assert!(session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::Error {
            code: ErrorCode::LoopDetected,
            ..
        }
    )));
}

#[tokio::test]
async fn repeated_identical_edits_log_the_edit_breaker() {
    let batch = || {
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: "c1".to_string(),
            fn_name: "code-edit_file".to_string(),
            fn_arguments: serde_json::json!({
                "path": "src/lib.rs",
                "old_text": "a",
                "new_text": "b"
            }),
            thought_signatures: None,
        }]))]
    };
    let streamer = Arc::new(FakeStreamer::new(vec![
        batch(),
        batch(),
        batch(),
        batch(),
        batch(),
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-edit_file",
            "edited",
            EffectClass::Write,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 10,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let _ = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await;

    let breakers: Vec<(BreakerKind, BreakerAction)> = session_events(&session)
        .iter()
        .filter_map(|event| match event {
            SessionEvent::CircuitBreaker { kind, action } => Some((*kind, *action)),
            _ => None,
        })
        .collect();
    assert!(breakers.contains(&(
        BreakerKind::RepeatedIdenticalEdit,
        BreakerAction::DiagnosticInjected
    )));
    assert!(breakers.contains(&(
        BreakerKind::RepeatedIdenticalEdit,
        BreakerAction::TurnFailed
    )));
}

#[tokio::test]
async fn no_progress_breaker_emits_diagnostic_and_fails() {
    let batches: Vec<Vec<ChatStreamEvent>> = (0..12)
        .map(|index| {
            vec![ChatStreamEvent::End(tool_end(vec![
                ToolCall {
                    call_id: format!("read-{index}"),
                    fn_name: "code-read_file".to_string(),
                    fn_arguments: serde_json::json!({ "path": format!("src/{index}.rs") }),
                    thought_signatures: None,
                },
                ToolCall {
                    call_id: format!("edit-{index}"),
                    fn_name: "code-edit_file".to_string(),
                    fn_arguments: serde_json::json!({
                        "path": format!("src/{index}.rs"),
                        "old_text": format!("old-{index}"),
                        "new_text": format!("new-{index}")
                    }),
                    thought_signatures: None,
                },
            ]))]
        })
        .collect();
    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![
            Box::new(StaticToolset::new(
                "code",
                "code-read_file",
                "content",
                EffectClass::Read,
            )),
            Box::new(StaticToolset::new(
                "code",
                "code-edit_file",
                "edited",
                EffectClass::Write,
            )),
        ],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 20,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("no progress must fail");
    let message = format!("{error:#}");
    assert!(message.contains("no progress"));
    assert!(
        message.contains("last write: code-edit_file src/11.rs"),
        "the breaker must name the write that made no change: {message}"
    );

    let breakers: Vec<(BreakerKind, BreakerAction)> = session_events(&session)
        .iter()
        .filter_map(|event| match event {
            SessionEvent::CircuitBreaker { kind, action } => Some((*kind, *action)),
            _ => None,
        })
        .collect();
    assert!(breakers.contains(&(BreakerKind::NoProgress, BreakerAction::DiagnosticInjected)));
    assert!(breakers.contains(&(BreakerKind::NoProgress, BreakerAction::TurnFailed)));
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

#[tokio::test]
async fn interceptors_observe_steps_and_tool_outcomes() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![tool_call("c1", "ok")]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(EchoToolset)],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let recorder = Arc::new(RecordingInterceptor {
        feedback: Some("hook feedback".to_string()),
        ..Default::default()
    });
    agent.add_shared_interceptor(recorder.clone());

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done");

    let plans = recorder.plans.lock().unwrap();
    assert_eq!(plans.len(), 2);
    assert_eq!(plans[0].step_index, 0);
    assert_eq!(plans[0].tool_count, 1);
    assert!(!plans[0].final_step);
    assert_eq!(plans[1].step_index, 1);

    let outcomes = recorder.outcomes.lock().unwrap();
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].tool_name, "echo-say");
    assert_eq!(outcomes[0].status, ItemStatus::Succeeded);
    assert_eq!(outcomes[0].step_index, 0);

    let logged = session.events();
    assert!(logged.iter().any(|entry| matches!(
        &entry.event,
        SessionEvent::UserMessage { source: InputSource::RuntimeContext, content }
            if matches!(content.first(), Some(ContentBlock::Text(text)) if text == "hook feedback")
    )));
}

#[tokio::test]
async fn before_step_can_stop_the_turn() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("never sent"),
    )]]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        Vec::new(),
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let recorder = Arc::new(RecordingInterceptor {
        stop_at_step: Some(0),
        ..Default::default()
    });
    agent.add_shared_interceptor(recorder.clone());

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "hook stop");
    assert_eq!(recorder.plans.lock().unwrap().len(), 1);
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

#[tokio::test]
async fn turn_stopping_can_continue_more_than_once() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(text_end("first"))],
        vec![ChatStreamEvent::End(text_end("second"))],
        vec![ChatStreamEvent::End(text_end("third"))],
        vec![ChatStreamEvent::End(text_end("fourth"))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer.clone(),
        Vec::new(),
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.add_shared_interceptor(Arc::new(CountingStopInterceptor {
        left: Mutex::new(2),
    }));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "third");
    assert_eq!(streamer.requests.lock().unwrap().len(), 3);
}

fn loop_call(call_id: &str, fn_name: &str, args: serde_json::Value) -> ToolCall {
    ToolCall {
        call_id: call_id.to_string(),
        fn_name: fn_name.to_string(),
        fn_arguments: args,
        thought_signatures: None,
    }
}

#[tokio::test]
async fn the_loop_continues_until_every_item_is_done() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![loop_call(
            "l1",
            "loop-plan",
            serde_json::json!({
                "objective": "Fix the failing test",
                "done_when": ["cargo test passes"],
                "items": [{ "text": "Fix it", "expect": "cargo test passes" }]
            }),
        )]))],
        vec![ChatStreamEvent::End(text_end("done early"))],
        vec![ChatStreamEvent::End(tool_end(vec![
            loop_call(
                "l2",
                "loop-act",
                serde_json::json!({
                    "item_id": 1,
                    "action": "changed the assertion",
                    "expect": "cargo test passes"
                }),
            ),
            loop_call(
                "l3",
                "loop-observe",
                serde_json::json!({
                    "item_id": 1,
                    "observation": "test result: ok. 12 passed"
                }),
            ),
            loop_call(
                "l4",
                "loop-adjust",
                serde_json::json!({ "item_id": 1, "status": "done" }),
            ),
        ]))],
        vec![ChatStreamEvent::End(text_end("complete"))],
    ]));
    let session = memory_session();
    let state = meerai_skills::new_loop_handle();
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(meerai_skills::LoopToolset::new(state.clone()))],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.add_shared_interceptor(Arc::new(crate::LoopInterceptor::new(state.clone())));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("ship the fix", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "complete");
    assert_eq!(streamer.requests.lock().unwrap().len(), 4);
    assert!(state.lock().all_done());

    let continued = session.events().iter().any(|entry| matches!(
        &entry.event,
        SessionEvent::UserMessage { source: InputSource::RuntimeContext, content }
            if matches!(content.first(), Some(ContentBlock::Text(text)) if text.contains("Loop round 1/"))
    ));
    assert!(continued, "the early stop must be continued once");
}

#[tokio::test]
async fn the_worker_starts_a_new_turn_while_the_loop_has_open_items() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(text_end("blocked"))],
        vec![ChatStreamEvent::End(tool_end(vec![
            loop_call(
                "l1",
                "loop-plan",
                serde_json::json!({
                    "objective": "Fix it",
                    "items": [{ "text": "Fix", "expect": "it passes" }]
                }),
            ),
            loop_call(
                "l2",
                "loop-act",
                serde_json::json!({ "item_id": 1, "action": "fixed it" }),
            ),
            loop_call(
                "l3",
                "loop-observe",
                serde_json::json!({ "item_id": 1, "observation": "it passes" }),
            ),
            loop_call(
                "l4",
                "loop-adjust",
                serde_json::json!({ "item_id": 1, "status": "done" }),
            ),
        ]))],
        vec![ChatStreamEvent::End(text_end("complete"))],
    ]));
    let session = memory_session();
    let state = meerai_skills::new_loop_handle();
    {
        let mut state = state.lock();
        state.objective = Some("Fix it".to_string());
        state.items = vec![meerai_session::LoopItem {
            id: 1,
            text: "Fix".to_string(),
            status: meerai_session::LoopItemStatus::Open,
            ..meerai_session::LoopItem::default()
        }];
        state.current = Some(1);
        state.phase = meerai_session::LoopPhase::Act;
        state.rounds = meerai_session::MAX_LOOP_ROUNDS;
    }
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(meerai_skills::LoopToolset::new(state.clone()))],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.set_loop_handle(state.clone());
    agent.add_shared_interceptor(Arc::new(crate::LoopInterceptor::new(state.clone())));

    let (cmd_tx, mut event_rx) = spawn_worker(agent);
    cmd_tx
        .send(AgentCommand::SubmitPrompt("go".to_string()))
        .unwrap();

    let mut starts = 0usize;
    let mut continued = false;
    let deadline = tokio::time::Duration::from_secs(5);
    tokio::time::timeout(deadline, async {
        while let Some(event) = event_rx.recv().await {
            match event {
                AgentEvent::TurnStarted { .. } => starts += 1,
                AgentEvent::LoopContinued { turn, .. } => {
                    assert_eq!(turn, 1);
                    continued = true;
                }
                AgentEvent::TurnCompleted { .. } if starts >= 2 => break,
                _ => {}
            }
        }
    })
    .await
    .expect("worker did not finish");

    let _ = cmd_tx.send(AgentCommand::Quit);
    assert!(continued, "the worker must announce the loop continuation");
    assert_eq!(starts, 2, "the loop must run one follow-up turn");
    assert!(state.lock().all_done());
}

#[tokio::test]
async fn loop_detected_message_names_the_offending_calls() {
    let names = ["tool-alpha", "tool-beta", "tool-delta", "tool-gamma"];
    let batch = || {
        let calls = names
            .iter()
            .enumerate()
            .map(|(index, name)| ToolCall {
                call_id: format!("call-{index}"),
                fn_name: name.to_string(),
                fn_arguments: serde_json::json!({ "index": index }),
                thought_signatures: None,
            })
            .collect();
        vec![ChatStreamEvent::End(tool_end(calls))]
    };
    let streamer = Arc::new(FakeStreamer::new(vec![
        batch(),
        batch(),
        batch(),
        batch(),
        batch(),
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        Vec::new(),
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 10,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("loop must fail");
    let message = format!("{error:#}");
    assert!(
        message.contains("loop detected: repeated identical tool calls (tool-alpha (+3 more))"),
        "{message}"
    );
}

#[tokio::test]
async fn batch_diagnostics_land_after_every_tool_result() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![
            ToolCall {
                call_id: "c1".to_string(),
                fn_name: "invalid-run".to_string(),
                fn_arguments: serde_json::json!({ "count": 1 }),
                thought_signatures: None,
            },
            ToolCall {
                call_id: "c2".to_string(),
                fn_name: "invalid-run".to_string(),
                fn_arguments: serde_json::json!({ "count": 2 }),
                thought_signatures: None,
            },
        ]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(InvalidArgsToolset)],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let events = session_events(&session);
    let last_result = events
        .iter()
        .rposition(|event| matches!(event, SessionEvent::ToolResult { .. }))
        .expect("tool results");
    let notes: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| {
            matches!(
                event,
                SessionEvent::UserMessage { source: InputSource::RuntimeContext, content }
                    if content.iter().any(|block| matches!(
                        block,
                        ContentBlock::Text(text) if text.contains("Retry the same tool")
                    ))
            )
        })
        .map(|(index, _)| index)
        .collect();

    assert_eq!(notes.len(), 1, "batch notes must merge into one message");
    assert!(
        notes[0] > last_result,
        "runtime notes must follow every tool result: {notes:?} <= {last_result}"
    );
}

#[tokio::test]
async fn repeated_same_tool_error_with_varying_args_triggers_breaker_and_ends_turn() {
    let step = |index: usize| {
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("c-{index}"),
            fn_name: "echo-say".to_string(),
            fn_arguments: serde_json::json!({ "text": "fail", "attempt": index }),
            thought_signatures: None,
        }]))]
    };
    let streamer = Arc::new(FakeStreamer::new(vec![
        step(1),
        step(2),
        step(3),
        step(4),
        step(5),
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(EchoToolset)],
        "",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 10,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("varying-args repeated tool error must trip breaker");
    assert!(format!("{error:#}").contains("(echo-say)"));

    let events = session_events(&session);
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::RepeatedSameToolError,
            action: BreakerAction::DiagnosticInjected,
        }
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::RepeatedSameToolError,
            action: BreakerAction::TurnFailed,
        }
    )));
    let kinds: Vec<BreakerKind> = events
        .iter()
        .filter_map(|event| match event {
            SessionEvent::CircuitBreaker { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect();
    assert!(
        !kinds.contains(&BreakerKind::RepeatedToolFailure),
        "unexpected breaker kinds: {kinds:?}"
    );
}

#[tokio::test]
async fn interleaved_repeated_reads_trip_the_repeated_read_breaker() {
    let read = |index: usize| {
        let path = if index.is_multiple_of(2) {
            "src/a.rs"
        } else {
            "src/b.rs"
        };
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("read-{index}"),
            fn_name: "code-read_file".to_string(),
            fn_arguments: serde_json::json!({ "path": path }),
            thought_signatures: None,
        }]))]
    };
    let streamer = Arc::new(FakeStreamer::new((0..12).map(read).collect()));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 20,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("repeated identical reads must fail");
    assert!(
        format!("{error:#}").contains("repeated identical read (code-read_file)"),
        "the breaker must name the repeated read: {error:#}"
    );

    let breakers: Vec<(BreakerKind, BreakerAction)> = session_events(&session)
        .iter()
        .filter_map(|event| match event {
            SessionEvent::CircuitBreaker { kind, action } => Some((*kind, *action)),
            _ => None,
        })
        .collect();
    assert!(breakers.contains(&(BreakerKind::RepeatedRead, BreakerAction::DiagnosticInjected)));
    assert!(breakers.contains(&(BreakerKind::RepeatedRead, BreakerAction::TurnFailed)));
}

#[tokio::test]
async fn repeated_reads_across_turns_do_not_trip_the_repeated_read_breaker() {
    let read = |index: usize| {
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("read-{index}"),
            fn_name: "code-read_file".to_string(),
            fn_arguments: serde_json::json!({ "path": "src/a.rs" }),
            thought_signatures: None,
        }]))]
    };
    let mut turns: Vec<Vec<ChatStreamEvent>> = Vec::new();
    for turn in 0..6 {
        turns.push(read(turn));
        turns.push(vec![ChatStreamEvent::End(text_end("done"))]);
    }
    let streamer = Arc::new(FakeStreamer::new(turns));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 20,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    for turn in 0..6 {
        let out = agent
            .prompt_streaming("go", &tx, CancellationToken::new())
            .await
            .unwrap_or_else(|error| {
                panic!("turn {turn} must not trip a breaker: {error:#}");
            });
        assert_eq!(out, "done");
    }
    assert!(!session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::RepeatedRead,
            ..
        }
    )));
}

#[tokio::test]
async fn distinct_reads_still_trip_the_read_only_drift_breaker() {
    let read = |index: usize| {
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("read-{index}"),
            fn_name: "code-read_file".to_string(),
            fn_arguments: serde_json::json!({ "path": format!("src/{index}.rs") }),
            thought_signatures: None,
        }]))]
    };
    let streamer = Arc::new(FakeStreamer::new((0..40).map(read).collect()));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 60,
            ..HarnessConfig::default()
        },
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("read-only drift must fail");
    let message = format!("{error:#}");
    assert!(
        message.contains("40 consecutive read-only steps"),
        "the breaker must report read-only drift: {message}"
    );
    assert!(
        message.contains("40 unique targets"),
        "the breaker must include evidence summary: {message}"
    );

    let breakers: Vec<(BreakerKind, BreakerAction)> = session_events(&session)
        .iter()
        .filter_map(|event| match event {
            SessionEvent::CircuitBreaker { kind, action } => Some((*kind, *action)),
            _ => None,
        })
        .collect();
    assert!(breakers.contains(&(
        BreakerKind::ReadOnlyDrift,
        BreakerAction::DiagnosticInjected
    )));
    assert!(breakers.contains(&(BreakerKind::ReadOnlyDrift, BreakerAction::TurnFailed)));

    let mut agent_breakers = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::CircuitBreaker { kind, action, .. } = event {
            agent_breakers.push((kind, action));
        }
    }
    assert!(agent_breakers.contains(&(
        BreakerKind::ReadOnlyDrift,
        BreakerAction::DiagnosticInjected
    )));
    assert!(agent_breakers.contains(&(BreakerKind::ReadOnlyDrift, BreakerAction::TurnFailed)));
}

#[tokio::test]
async fn novel_exploration_of_28_files_warns_without_failing() {
    let mut batches: Vec<Vec<ChatStreamEvent>> = (0..28)
        .map(|index| {
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("read-{index}"),
                fn_name: "code-read_file".to_string(),
                fn_arguments: serde_json::json!({ "path": format!("src/{index}.rs") }),
                thought_signatures: None,
            }]))]
        })
        .collect();
    batches.push(vec![ChatStreamEvent::End(text_end("explored"))]);

    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 40,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("explore", &tx, CancellationToken::new())
        .await
        .expect("28 novel reads should succeed under the 40-step cap");
    assert_eq!(out, "explored");
    assert!(session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::ReadOnlyDrift,
            action: BreakerAction::DiagnosticInjected
        }
    )));
}

#[tokio::test]
async fn redundant_reads_trip_read_only_drift_early() {
    let mut batches: Vec<Vec<ChatStreamEvent>> = Vec::new();
    for i in 0..3 {
        batches.push(vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("seed-{i}"),
            fn_name: "code-read_file".to_string(),
            fn_arguments: serde_json::json!({ "path": format!("src/{i}.rs") }),
            thought_signatures: None,
        }]))]);
    }
    for i in 0..10 {
        let target = i % 3;
        batches.push(vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("dup-{i}"),
            fn_name: "code-read_file".to_string(),
            fn_arguments: serde_json::json!({
                "path": format!("./src/{target}.rs"),
            }),
            thought_signatures: None,
        }]))]);
    }

    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 40,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("redundant reads must trip ReadOnlyDrift early");
    let message = format!("{error:#}");
    assert!(
        message.contains("10 redundant steps"),
        "expected redundant step count in error: {message}"
    );
    assert!(session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::UserMessage {
            source: InputSource::RuntimeContext,
            content
        } if content.iter().any(|block| matches!(
            block,
            ContentBlock::Text(text) if text == meerai_core::prompt::REDUNDANT_READ_DRIFT_NOTICE
        ))
    )));
}

#[tokio::test]
async fn custom_read_only_drift_limits_override_defaults() {
    let read = |index: usize| {
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("read-{index}"),
            fn_name: "code-read_file".to_string(),
            fn_arguments: serde_json::json!({ "path": format!("src/{index}.rs") }),
            thought_signatures: None,
        }]))]
    };
    let streamer = Arc::new(FakeStreamer::new((0..6).map(read).collect()));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 20,
            read_only_drift_fail_steps: 5,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("custom drift limit should fail at step 5");
    assert!(format!("{error:#}").contains("5 consecutive read-only steps"));
}

#[tokio::test]
async fn reordered_json_keys_still_trip_repeated_read() {
    let batches: Vec<Vec<ChatStreamEvent>> = (0..12)
        .map(|i| {
            let path = if i % 2 == 0 { "src/a.rs" } else { "src/b.rs" };
            let mut map = serde_json::Map::new();
            if (i / 2) % 2 == 0 {
                map.insert("path".to_string(), serde_json::json!(path));
                map.insert("limit".to_string(), serde_json::json!(50));
            } else {
                map.insert("limit".to_string(), serde_json::json!(50));
                map.insert("path".to_string(), serde_json::json!(path));
            }
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("read-{i}"),
                fn_name: "code-read_file".to_string(),
                fn_arguments: serde_json::Value::Object(map),
                thought_signatures: None,
            }]))]
        })
        .collect();
    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 20,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("reordered JSON keys must still trip RepeatedRead");
    assert!(format!("{error:#}").contains("repeated identical read (code-read_file)"));
}

#[tokio::test]
async fn oscillating_edit_batches_diagnose_and_fail() {
    let batches: Vec<Vec<ChatStreamEvent>> = (0..8)
        .map(|i| {
            let (old, new) = if i % 2 == 0 { ("a", "b") } else { ("b", "a") };
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("edit-{i}"),
                fn_name: "code-edit_file".to_string(),
                fn_arguments: serde_json::json!({
                    "path": "src/lib.rs",
                    "old_text": old,
                    "new_text": new
                }),
                thought_signatures: None,
            }]))]
        })
        .collect();
    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-edit_file",
            "edited",
            EffectClass::Write,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 20,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("oscillating edit batches must fail");
    let message = format!("{error:#}");
    assert!(
        message.contains("oscillating tool calls"),
        "expected oscillating tool calls error: {message}"
    );
    assert!(session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::UserMessage {
            source: InputSource::RuntimeContext,
            content
        } if content.iter().any(|block| matches!(
            block,
            ContentBlock::Text(text) if text == meerai_core::prompt::OSCILLATING_BATCH_NOTICE
        ))
    )));
}

#[tokio::test]
async fn a_write_resets_the_read_only_drift_counter() {
    let mut batches: Vec<Vec<ChatStreamEvent>> = (0..14)
        .map(|index| {
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("read-{index}"),
                fn_name: "code-read_file".to_string(),
                fn_arguments: serde_json::json!({ "path": format!("src/{index}.rs") }),
                thought_signatures: None,
            }]))]
        })
        .collect();
    batches.push(vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
        call_id: "edit-0".to_string(),
        fn_name: "code-edit_file".to_string(),
        fn_arguments: serde_json::json!({
            "path": "src/0.rs",
            "old_text": "old",
            "new_text": "new"
        }),
        thought_signatures: None,
    }]))]);
    for index in 0..14 {
        batches.push(vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("read-b-{index}"),
            fn_name: "code-read_file".to_string(),
            fn_arguments: serde_json::json!({ "path": format!("src/b{index}.rs") }),
            thought_signatures: None,
        }]))]);
    }
    batches.push(vec![ChatStreamEvent::End(text_end("done"))]);

    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![
            Box::new(StaticToolset::new(
                "code",
                "code-read_file",
                "content",
                EffectClass::Read,
            )),
            Box::new(StaticToolset::new(
                "code",
                "code-edit_file",
                "edited",
                EffectClass::Write,
            )),
        ],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 60,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done");
    assert!(!session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::ReadOnlyDrift,
            ..
        }
    )));
}

#[tokio::test]
async fn consecutive_failures_across_different_errors_trigger_breaker() {
    let step = |index: usize| {
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: format!("c-{index}"),
            fn_name: "fail-tool".to_string(),
            fn_arguments: serde_json::json!({ "text": format!("error-{index}") }),
            thought_signatures: None,
        }]))]
    };
    let streamer = Arc::new(FakeStreamer::new((1..=6).map(step).collect()));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(FailingToolset)],
        "",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 20,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("consecutive tool failures must trip breaker");
    assert!(format!("{error:#}").contains("(fail-tool)"));
}

#[tokio::test]
async fn plan_mode_does_not_trip_read_only_drift() {
    let mut batches: Vec<Vec<ChatStreamEvent>> = (0..42)
        .map(|index| {
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("read-{index}"),
                fn_name: "code-read_file".to_string(),
                fn_arguments: serde_json::json!({ "path": format!("src/{index}.rs") }),
                thought_signatures: None,
            }]))]
        })
        .collect();
    batches.push(vec![ChatStreamEvent::End(text_end("plan ready"))]);

    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        PolicyEngine::new(ApprovalMode::Plan),
        HarnessConfig {
            max_steps_per_turn: 60,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("explore everything", &tx, CancellationToken::new())
        .await
        .expect("plan mode must allow read-only exploration without ReadOnlyDrift");
    assert_eq!(out, "plan ready");
}

#[tokio::test]
async fn exempt_read_only_drift_allows_extended_read_only_inspection_in_auto_mode() {
    let mut batches: Vec<Vec<ChatStreamEvent>> = (0..42)
        .map(|index| {
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("read-{index}"),
                fn_name: "code-read_file".to_string(),
                fn_arguments: serde_json::json!({ "path": format!("src/{index}.rs") }),
                thought_signatures: None,
            }]))]
        })
        .collect();
    batches.push(vec![ChatStreamEvent::End(text_end("qa review complete"))]);

    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 60,
            read_only_drift: crate::harness::ReadOnlyDriftPolicy::Exempt,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("review all changed files", &tx, CancellationToken::new())
        .await
        .expect("exempt read-only drift must allow extended QA inspection in auto mode");
    assert_eq!(out, "qa review complete");
    assert!(!session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::ReadOnlyDrift,
            ..
        }
    )));
}

#[tokio::test]
async fn non_filesystem_write_tool_does_not_trip_no_progress() {
    let mut batches: Vec<Vec<ChatStreamEvent>> = (0..12)
        .map(|index| {
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("mem-{index}"),
                fn_name: "memory-save".to_string(),
                fn_arguments: serde_json::json!({ "key": format!("k{index}"), "value": "v" }),
                thought_signatures: None,
            }]))]
        })
        .collect();
    batches.push(vec![ChatStreamEvent::End(text_end("saved"))]);

    let streamer = Arc::new(FakeStreamer::new(batches));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(StaticToolset::new(
            "memory",
            "memory-save",
            "saved",
            EffectClass::Write,
        ))],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 30,
            ..HarnessConfig::default()
        },
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("save all", &tx, CancellationToken::new())
        .await
        .expect("non-filesystem write tool must count as progress");
    assert_eq!(out, "saved");
}

#[tokio::test]
async fn successful_browser_mcp_steps_do_not_trip_no_progress() {
    let mut batches: Vec<Vec<ChatStreamEvent>> = (0..13)
        .map(|index| {
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("browser-{index}"),
                fn_name: "mcp__browse__click".to_string(),
                fn_arguments: serde_json::json!({ "selector": format!("#tab-{index}") }),
                thought_signatures: None,
            }]))]
        })
        .collect();
    batches.push(vec![ChatStreamEvent::End(text_end("browser task done"))]);

    let session = memory_session();
    let mut agent = harness_agent(
        Arc::new(FakeStreamer::new(batches)),
        vec![
            Box::new(StaticToolset::new(
                "browse",
                "mcp__browse__click",
                "clicked",
                EffectClass::External,
            )),
            Box::new(StaticToolset::new(
                "code",
                "code-write_file",
                "written",
                EffectClass::Write,
            )),
        ],
        "system",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("click each tab", &tx, CancellationToken::new())
        .await
        .expect("successful browser steps must not require a file change");
    assert_eq!(out, "browser task done");
    assert!(!session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::NoProgress,
            ..
        }
    )));
}

#[tokio::test]
async fn successful_shell_steps_do_not_trip_no_progress() {
    let mut batches: Vec<Vec<ChatStreamEvent>> = (0..13)
        .map(|index| {
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: format!("shell-{index}"),
                fn_name: "code-shell".to_string(),
                fn_arguments: serde_json::json!({ "command": format!("echo {index}") }),
                thought_signatures: None,
            }]))]
        })
        .collect();
    batches.push(vec![ChatStreamEvent::End(text_end("shell task done"))]);

    let session = memory_session();
    let mut agent = harness_agent(
        Arc::new(FakeStreamer::new(batches)),
        vec![
            Box::new(StaticToolset::new(
                "code",
                "code-shell",
                "ok",
                EffectClass::Execute,
            )),
            Box::new(StaticToolset::new(
                "code",
                "code-write_file",
                "written",
                EffectClass::Write,
            )),
        ],
        "system",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("run the checks", &tx, CancellationToken::new())
        .await
        .expect("successful shell steps must not require a file change");
    assert_eq!(out, "shell task done");
    assert!(!session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::NoProgress,
            ..
        }
    )));
}

#[tokio::test]
async fn wall_clock_budget_does_not_trigger_loop_continuation() {
    let streamer = Arc::new(FakeStreamer::with_script(vec![ScriptedStream::Stall]));
    let session = memory_session();
    let state = meerai_skills::new_loop_handle();
    {
        let mut state = state.lock();
        state.objective = Some("Finish it".to_string());
        state.items = vec![meerai_session::LoopItem {
            id: 1,
            text: "Item".to_string(),
            status: meerai_session::LoopItemStatus::Open,
            ..meerai_session::LoopItem::default()
        }];
        state.current = Some(1);
        state.phase = meerai_session::LoopPhase::Act;
    }
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(meerai_skills::LoopToolset::new(state.clone()))],
        "",
        &session,
        auto_mode(),
        HarnessConfig {
            max_turn_secs: 1,
            ..HarnessConfig::default()
        },
    );
    agent.set_loop_handle(state);

    let (cmd_tx, mut event_rx) = spawn_worker(agent);
    cmd_tx
        .send(AgentCommand::SubmitPrompt("go".to_string()))
        .unwrap();

    let mut continued = false;
    let mut completed = 0usize;
    let deadline = tokio::time::Duration::from_secs(5);
    tokio::time::timeout(deadline, async {
        while let Some(event) = event_rx.recv().await {
            match event {
                AgentEvent::LoopContinued { .. } => continued = true,
                AgentEvent::TurnCompleted { .. } => {
                    completed += 1;
                    break;
                }
                _ => {}
            }
        }
    })
    .await
    .expect("worker did not finish on wall clock stall");

    let _ = cmd_tx.send(AgentCommand::Quit);
    assert_eq!(completed, 1);
    assert!(
        !continued,
        "wall-clock failure must not launch a loop continuation"
    );
}

#[tokio::test(start_paused = true)]
async fn recovery_attempts_stay_bounded_across_loop_auto_continue() {
    let streamer = Arc::new(FakeStreamer::with_script(vec![
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Events(vec![ChatStreamEvent::End(text_end("recovered once"))]),
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Error("temporary provider failure".to_string()),
    ]));
    let session = memory_session();
    let state = meerai_skills::new_loop_handle();
    {
        let mut state = state.lock();
        state.objective = Some("Keep going".to_string());
        state.items = vec![meerai_session::LoopItem {
            id: 1,
            text: "Item".to_string(),
            status: meerai_session::LoopItemStatus::Open,
            ..meerai_session::LoopItem::default()
        }];
        state.current = Some(1);
        state.phase = meerai_session::LoopPhase::Act;
        state.rounds = meerai_session::MAX_LOOP_ROUNDS;
    }
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(meerai_skills::LoopToolset::new(state.clone()))],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.set_loop_handle(state.clone());
    agent.add_shared_interceptor(Arc::new(crate::LoopInterceptor::new(state)));
    agent.set_auto_recovery(true);

    let (cmd_tx, mut event_rx) = spawn_worker(agent);
    cmd_tx
        .send(AgentCommand::SubmitPrompt("go".to_string()))
        .unwrap();

    let mut recoveries = 0usize;
    let mut continued = false;
    let mut completed = 0usize;
    let deadline = tokio::time::Duration::from_secs(60);
    tokio::time::timeout(deadline, async {
        while let Some(event) = event_rx.recv().await {
            match event {
                AgentEvent::RecoveryStarted { .. } => recoveries += 1,
                AgentEvent::LoopContinued { .. } => continued = true,
                AgentEvent::TurnCompleted { .. } => {
                    completed += 1;
                    if completed == 3 {
                        break;
                    }
                }
                _ => {}
            }
        }
    })
    .await
    .expect("worker did not finish bounded recovery turns");

    let _ = cmd_tx.send(AgentCommand::Quit);
    assert!(continued);
    assert_eq!(completed, 3);
    assert_eq!(recoveries, 1);
}

#[tokio::test]
async fn idle_resume_loop_starts_a_turn() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("resumed"),
    )]]));
    let session = memory_session();
    let state = meerai_skills::new_loop_handle();
    {
        let mut state = state.lock();
        state.objective = Some("Finish it".to_string());
        state.items = vec![meerai_session::LoopItem {
            id: 1,
            text: "Item".to_string(),
            status: meerai_session::LoopItemStatus::Open,
            ..meerai_session::LoopItem::default()
        }];
        state.current = Some(1);
        state.phase = meerai_session::LoopPhase::Act;
    }
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(meerai_skills::LoopToolset::new(state.clone()))],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.set_loop_handle(state.clone());

    let (cmd_tx, mut event_rx) = spawn_worker(agent);
    cmd_tx.send(AgentCommand::ResumeLoop).unwrap();

    let mut started = false;
    let mut completed = false;
    tokio::time::timeout(tokio::time::Duration::from_secs(5), async {
        while let Some(event) = event_rx.recv().await {
            match event {
                AgentEvent::TurnStarted { .. } => started = true,
                AgentEvent::TurnCompleted { .. } => {
                    completed = true;
                    break;
                }
                _ => {}
            }
        }
    })
    .await
    .expect("resume must start a turn without another prompt");

    let _ = cmd_tx.send(AgentCommand::Quit);
    assert!(started, "resume must start a turn");
    assert!(completed, "resume must finish the turn");
    assert_eq!(state.lock().turns, 1);
    assert!(
        session_events(&session)
            .iter()
            .any(|event| matches!(event, SessionEvent::LoopUpdated { .. })),
        "resume must persist the loop state"
    );
}

#[tokio::test]
async fn resume_loop_reports_an_exhausted_budget() {
    let streamer = Arc::new(FakeStreamer::new(Vec::new()));
    let session = memory_session();
    let state = meerai_skills::new_loop_handle();
    {
        let mut state = state.lock();
        state.objective = Some("Finish it".to_string());
        state.items = vec![meerai_session::LoopItem {
            id: 1,
            text: "Item".to_string(),
            status: meerai_session::LoopItemStatus::Open,
            ..meerai_session::LoopItem::default()
        }];
        state.current = Some(1);
        state.phase = meerai_session::LoopPhase::Act;
        state.turns = meerai_skills::MAX_LOOP_TURNS;
    }
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(meerai_skills::LoopToolset::new(state.clone()))],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.set_loop_handle(state.clone());

    let (cmd_tx, mut event_rx) = spawn_worker(agent);
    cmd_tx.send(AgentCommand::ResumeLoop).unwrap();

    let mut message = None;
    tokio::time::timeout(tokio::time::Duration::from_secs(5), async {
        while let Some(event) = event_rx.recv().await {
            if let AgentEvent::Error { message: text, .. } = event {
                message = Some(text);
                break;
            }
        }
    })
    .await
    .expect("an exhausted resume must report an error");

    let _ = cmd_tx.send(AgentCommand::Quit);
    assert!(message.unwrap_or_default().contains("automatic turns"));
    assert_eq!(state.lock().turns, meerai_skills::MAX_LOOP_TURNS);
}

#[tokio::test]
async fn loop_progress_is_durable_within_a_turn() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![loop_call(
            "l1",
            "loop-plan",
            serde_json::json!({
                "objective": "Fix the failing test",
                "items": [{ "text": "Fix it", "expect": "cargo test passes" }]
            }),
        )]))],
        vec![ChatStreamEvent::End(tool_end(vec![loop_call(
            "l2",
            "loop-act",
            serde_json::json!({ "item_id": 1, "action": "changed the assertion" }),
        )]))],
        vec![ChatStreamEvent::End(text_end("stopped mid loop"))],
    ]));
    let session = memory_session();
    let state = meerai_skills::new_loop_handle();
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(meerai_skills::LoopToolset::new(state.clone()))],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.set_loop_handle(state.clone());

    let (tx, _rx) = mpsc::unbounded_channel();
    let _ = agent
        .prompt_streaming("ship the fix", &tx, CancellationToken::new())
        .await;

    let logged = meerai_session::last_loop(&session.events())
        .expect("loop state must be durable before the turn ends");
    assert_eq!(logged.objective.as_deref(), Some("Fix the failing test"));
    assert_eq!(logged.phase, meerai_session::LoopPhase::Observe);
    assert_eq!(
        logged.items[0].action.as_deref(),
        Some("changed the assertion")
    );
}

#[tokio::test]
async fn exact_stream_stutter_discards_and_retries_once_cleanly() {
    let stutter_text = "I will do it ".repeat(20);
    let stutter_events: Vec<ChatStreamEvent> = stutter_text
        .as_bytes()
        .chunks(13)
        .map(|chunk| {
            ChatStreamEvent::Chunk(StreamChunk {
                content: String::from_utf8_lossy(chunk).to_string(),
            })
        })
        .collect();
    let streamer = Arc::new(FakeStreamer::new(vec![
        stutter_events,
        vec![ChatStreamEvent::End(text_end("Done cleanly."))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![],
        "system",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect("single retry after stream repetition should succeed");
    assert_eq!(out, "Done cleanly.");

    let mut discarded = 0usize;
    let mut breakers = Vec::new();
    while let Ok(event) = rx.try_recv() {
        match event {
            AgentEvent::ItemDiscarded { .. } => discarded += 1,
            AgentEvent::CircuitBreaker { kind, action, .. } => breakers.push((kind, action)),
            _ => {}
        }
    }
    assert!(discarded >= 1, "expected discarded partial text item");
    assert!(breakers.contains(&(
        BreakerKind::StreamRepetition,
        BreakerAction::DiagnosticInjected
    )));
    assert!(!session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::AssistantMessage { content, .. }
            if content.iter().any(|block| matches!(
                block,
                ContentBlock::Text(text) if text.contains("I will do it I will do it")
            ))
    )));
}

#[tokio::test]
async fn repeated_fuzzy_stream_stutter_fails_after_one_retry() {
    let fuzzy_text = [
        "I will do it.",
        "Now I will do it!",
        "Okay, I will do it now.",
        "Really, I will do it now.",
        "Yes, I will do it right now.",
        "Sure, I will do it right now.",
        "Okay, I will do it right now!",
        "Alright, I will do it right now.",
    ]
    .join(" ");
    let make_chunks = || -> Vec<ChatStreamEvent> {
        fuzzy_text
            .as_bytes()
            .chunks(24)
            .map(|chunk| {
                ChatStreamEvent::Chunk(StreamChunk {
                    content: String::from_utf8_lossy(chunk).to_string(),
                })
            })
            .collect()
    };
    let streamer = Arc::new(FakeStreamer::new(vec![make_chunks(), make_chunks()]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![],
        "system",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("second repetition hit must fail the turn");
    assert!(format!("{error:#}").contains("stream repeated similar clauses"));

    let mut discarded = 0usize;
    let mut breakers = Vec::new();
    while let Ok(event) = rx.try_recv() {
        match event {
            AgentEvent::ItemDiscarded { .. } => discarded += 1,
            AgentEvent::CircuitBreaker { kind, action, .. } => breakers.push((kind, action)),
            _ => {}
        }
    }
    assert_eq!(discarded, 2, "both partial text items must be discarded");
    assert!(breakers.contains(&(
        BreakerKind::StreamRepetition,
        BreakerAction::DiagnosticInjected
    )));
    assert!(breakers.contains(&(BreakerKind::StreamRepetition, BreakerAction::TurnFailed)));
}

#[tokio::test]
async fn reasoning_stream_repetition_discards_and_recovers() {
    let spiral = [
        "Wait, let me check this again.",
        "Actually, wait, let me check this again.",
        "Hmm, wait, let me check this again.",
        "Wait, let me check this one more time.",
        "Actually, wait, let me check this one more time.",
        "Wait, let me check this again now.",
        "Okay, wait, let me check this again now.",
    ]
    .join(" ");
    let chunks: Vec<ChatStreamEvent> = spiral
        .as_bytes()
        .chunks(25)
        .map(|chunk| {
            ChatStreamEvent::ReasoningChunk(StreamChunk {
                content: String::from_utf8_lossy(chunk).to_string(),
            })
        })
        .collect();
    let streamer = Arc::new(FakeStreamer::new(vec![
        chunks,
        vec![ChatStreamEvent::End(text_end(
            "Recovered after reasoning loop.",
        ))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![],
        "system",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect("reasoning repetition retry should succeed");
    assert_eq!(out, "Recovered after reasoning loop.");

    let mut saw_discarded = false;
    let mut saw_reasoning_warning = false;
    while let Ok(event) = rx.try_recv() {
        match event {
            AgentEvent::ItemDiscarded { .. } => saw_discarded = true,
            AgentEvent::CircuitBreaker {
                kind: BreakerKind::StreamRepetition,
                action: BreakerAction::DiagnosticInjected,
                detail: Some(detail),
            } if detail.starts_with("reasoning stream") => saw_reasoning_warning = true,
            _ => {}
        }
    }
    assert!(saw_discarded);
    assert!(saw_reasoning_warning);
}

#[tokio::test]
async fn cross_step_toolless_repetition_fails_after_three_similar_replies() {
    struct AlwaysContinue;

    impl Interceptor for AlwaysContinue {
        fn turn_stopping(&self, _turn_id: &TurnId, _step_index: usize) -> TurnStopAction {
            TurnStopAction::Continue {
                reason: "keep going".to_string(),
            }
        }
    }

    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(text_end(
            "I will now apply the fix to the file.",
        ))],
        vec![ChatStreamEvent::End(text_end(
            "Okay, I will now apply the fix to the file.",
        ))],
        vec![ChatStreamEvent::End(text_end(
            "Yes, I will now apply the fix to the file.",
        ))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![],
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            max_steps_per_turn: 10,
            ..HarnessConfig::default()
        },
    );
    agent.add_interceptor(AlwaysContinue);
    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect_err("three similar tool-less replies must trip StreamRepetition");
    assert!(
        format!("{error:#}").contains("repeated tool-less reply 3 times"),
        "unexpected error: {error:#}"
    );
    assert!(session_events(&session).iter().any(|event| matches!(
        event,
        SessionEvent::CircuitBreaker {
            kind: BreakerKind::StreamRepetition,
            action: BreakerAction::TurnFailed
        }
    )));
}
