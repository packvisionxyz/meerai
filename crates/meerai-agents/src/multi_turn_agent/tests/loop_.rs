use super::fixtures::*;

use crate::harness::HarnessConfig;
use crate::multi_turn_agent::*;
use meerai_core::{ToolDefinition, ToolError, async_trait};
use std::sync::atomic::{AtomicUsize, Ordering};

struct StudioSubtaskToolset {
    tick: AtomicUsize,
}

#[async_trait]
impl Toolset for StudioSubtaskToolset {
    fn name(&self) -> String {
        "studio".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            r#type: "function".to_string(),
            name: "studio-update_subtask".to_string(),
            description: "Update a subtask".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "change_request_id": { "type": "string" },
                    "subtask_id": { "type": "string" },
                    "status": { "type": "string" }
                },
                "required": ["change_request_id", "subtask_id"]
            }),
        }]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "studio-update_subtask"
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Write
    }

    async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        let ts = 1_700_000_000_000u64 + self.tick.fetch_add(1, Ordering::SeqCst) as u64;
        Ok(ToolOutput::Text(
            serde_json::json!({
                "subtask": {
                    "id": "st-1",
                    "status": "completed",
                    "updated_at_ms": ts,
                    "completed_at_ms": ts
                }
            })
            .to_string(),
        ))
    }
}

#[tokio::test]
async fn loop_breaker_warns_and_halts_repeated_and_volatile_failures() {
    {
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
        assert!(matches!(
            breakers[0],
            SessionEvent::CircuitBreaker {
                kind: BreakerKind::RepeatedToolFailure,
                action: BreakerAction::DiagnosticInjected,
            }
        ));
        assert!(matches!(
            breakers[1],
            SessionEvent::CircuitBreaker {
                action: BreakerAction::TurnFailed,
                ..
            }
        ));
        assert!(events.iter().any(|event| matches!(
            event,
            SessionEvent::UserMessage { source: InputSource::RuntimeContext, content }
                if content.iter().any(|block| matches!(
                    block,
                    ContentBlock::Text(text) if text.contains("failed identically 3 times")
                ))
        )));
        let reqs = streamer.requests.lock().unwrap();
        assert_eq!(reqs.len(), 5);
        assert!(format!("{:?}", reqs[3].messages).contains("failed identically 3 times"));
        let _ = cmd_tx.send(AgentCommand::Quit);
    }

    {
        let batch = vec![ChatStreamEvent::End(tool_end(vec![
            tool_call("c1", "fail"),
            tool_call("c2", "fail"),
            tool_call("c3", "fail"),
            tool_call("c4", "fail"),
        ]))];
        let streamer = Arc::new(FakeStreamer::new(vec![
            batch,
            vec![ChatStreamEvent::End(text_end("stopped after warning"))],
        ]));
        let session = memory_session();
        let agent = harness_agent(
            streamer,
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
        let mut completion = None;
        while let Some(event) = rx.recv().await {
            if let AgentEvent::TurnCompleted { reason, .. } = event {
                completion = Some(reason);
                break;
            }
        }
        assert_eq!(completion, Some(TurnEndReason::Completed));
        let breakers: Vec<_> = session_events(&session)
            .into_iter()
            .filter(|event| matches!(event, SessionEvent::CircuitBreaker { .. }))
            .collect();
        assert_eq!(breakers.len(), 1);
        assert!(matches!(
            breakers[0],
            SessionEvent::CircuitBreaker {
                kind: BreakerKind::RepeatedToolFailure,
                action: BreakerAction::DiagnosticInjected,
            }
        ));
        let _ = cmd_tx.send(AgentCommand::Quit);
    }

    {
        let call = |call_id: &str| {
            vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
                call_id: call_id.to_string(),
                fn_name: "studio-update_subtask".to_string(),
                fn_arguments: serde_json::json!({
                    "change_request_id": "CR-1",
                    "subtask_id": "st-1",
                    "status": "completed"
                }),
                thought_signatures: None,
            }]))]
        };
        let streamer = Arc::new(FakeStreamer::new(vec![
            call("c1"),
            call("c2"),
            call("c3"),
            call("c4"),
            vec![ChatStreamEvent::End(text_end("recovered"))],
        ]));
        let session = memory_session();
        let agent = harness_agent(
            streamer.clone(),
            vec![Box::new(StudioSubtaskToolset {
                tick: AtomicUsize::new(1),
            })],
            "",
            &session,
            auto_mode(),
            HarnessConfig::default(),
        );
        let (cmd_tx, mut rx) = spawn_worker(agent);
        cmd_tx
            .send(AgentCommand::SubmitPrompt("finish subtask".to_string()))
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
        assert!(matches!(
            &completions[0],
            TurnEndReason::Failed { error }
                if error.starts_with("loop detected: repeated identical tool calls (")
                    && error.contains("studio-update_subtask")
        ));
        assert_eq!(completions[1], TurnEndReason::Completed);
        let events = session_events(&session);
        let breakers: Vec<(usize, BreakerKind, BreakerAction)> = events
            .iter()
            .enumerate()
            .filter_map(|(idx, event)| match event {
                SessionEvent::CircuitBreaker { kind, action } => Some((idx, *kind, *action)),
                _ => None,
            })
            .collect();
        assert_eq!(breakers.len(), 2);
        assert_eq!(breakers[0].1, BreakerKind::RepeatedToolCall);
        assert_eq!(breakers[0].2, BreakerAction::DiagnosticInjected);
        assert_eq!(breakers[1].1, BreakerKind::RepeatedToolCall);
        assert_eq!(breakers[1].2, BreakerAction::TurnFailed);
        let third_result_idx = events
            .iter()
            .position(|event| {
                matches!(event, SessionEvent::ToolResult { call_id, .. } if call_id.as_str() == "c3")
            })
            .expect("c3 ToolResult logged");
        let notice_idx = events
            .iter()
            .position(|event| {
                matches!(
                    event,
                    SessionEvent::UserMessage {
                        source: InputSource::RuntimeContext,
                        content,
                    } if content.iter().any(|block| matches!(
                        block,
                        ContentBlock::Text(text)
                            if text.contains("studio-update_subtask") && text.contains("same result")
                    ))
                )
            })
            .expect("runtime notice logged");
        assert!(notice_idx > third_result_idx);
        let started_steps = events
            .iter()
            .filter(|event| matches!(event, SessionEvent::StepStarted { .. }))
            .count();
        let ended_steps = events
            .iter()
            .filter(|event| matches!(event, SessionEvent::StepEnded { .. }))
            .count();
        assert_eq!(started_steps, ended_steps);
        assert!(!events.iter().any(|event| matches!(
            event,
            SessionEvent::ToolResult { output, .. }
                if output.stderr.contains("interrupted") || output.stdout.contains("interrupted")
        )));
        let reqs = streamer.requests.lock().unwrap();
        assert_eq!(reqs.len(), 5);
        let step4_msgs = &reqs[3].messages;
        let c3_resp_pos = step4_msgs
            .iter()
            .position(|msg| format!("{msg:?}").contains("\"c3\""))
            .expect("c3 response in step 4 request");
        let notice_pos = step4_msgs
            .iter()
            .position(|msg| {
                let rendered = format!("{msg:?}");
                rendered.contains("studio-update_subtask") && rendered.contains("same result")
            })
            .expect("tool-named notice in step 4 request");
        assert!(notice_pos > c3_resp_pos);
        let _ = cmd_tx.send(AgentCommand::Quit);
    }
}
