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
async fn turn_streams_persists_history_and_maps_budget_failures() {
    {
        let streamer = Arc::new(FakeStreamer::new(vec![
            vec![
                ChatStreamEvent::Start,
                ChatStreamEvent::Chunk(StreamChunk {
                    content: "Hello ".to_string(),
                }),
                ChatStreamEvent::Chunk(StreamChunk {
                    content: "world!".to_string(),
                }),
                ChatStreamEvent::End(text_end("Hello world!")),
            ],
            vec![
                ChatStreamEvent::Chunk(StreamChunk {
                    content: "Second reply".to_string(),
                }),
                ChatStreamEvent::End(text_end("Second reply")),
            ],
        ]));
        let mut agent = MultiTurnAgent::with_streamer(
            streamer.clone(),
            "gemini-3.8-flash",
            vec![],
            "Be concise.",
            MultiTurnAgentConfig::default(),
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        assert_eq!(
            agent
                .prompt_streaming("Hi", &tx, CancellationToken::new())
                .await
                .unwrap(),
            "Hello world!"
        );
        assert_eq!(
            agent
                .prompt_streaming("Follow up", &tx, CancellationToken::new())
                .await
                .unwrap(),
            "Second reply"
        );
        assert_eq!(agent.history().len(), 4);
        assert_eq!(streamer.requests.lock().unwrap()[1].messages.len(), 3);
        let initial_session = agent.session_id().to_string();
        assert!(initial_session.starts_with("ses_"));
        let opts = streamer.options.lock().unwrap();
        assert_eq!(opts.len(), 2);
        for opt in opts.iter() {
            let headers = opt.extra_headers.as_ref().expect("extra_headers");
            assert_eq!(
                headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("x-opencode-session"))
                    .map(|(_, v)| v.as_str()),
                None
            );
            assert_eq!(
                headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("x-session-id"))
                    .map(|(_, v)| v.as_str()),
                Some(initial_session.as_str())
            );
            assert!(
                headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
                    .map(|(_, v)| v.as_str())
                    .is_some_and(|v| v.starts_with("meerai/"))
            );
        }
        let mut deltas = Vec::new();
        let mut started_messages = 0;
        let mut completed_messages = 0;
        let mut turn_starts = 0;
        let mut turn_completions = 0;
        let mut usage_updates = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            match ev {
                AgentEvent::ItemDelta {
                    delta: ItemDelta::AgentText(d),
                    ..
                } => deltas.push(d),
                AgentEvent::ItemStarted {
                    item: SessionItem::AgentMessage { text, .. },
                } => {
                    assert!(text.is_empty());
                    started_messages += 1;
                }
                AgentEvent::ItemCompleted {
                    item: SessionItem::AgentMessage { .. },
                } => completed_messages += 1,
                AgentEvent::TurnStarted { .. } => turn_starts += 1,
                AgentEvent::TurnCompleted {
                    reason: TurnEndReason::Completed,
                    ..
                } => turn_completions += 1,
                AgentEvent::UsageUpdated {
                    usage, cumulative, ..
                } => usage_updates.push((usage, cumulative)),
                _ => {}
            }
        }
        assert_eq!(deltas, vec!["Hello ", "world!", "Second reply"]);
        assert_eq!(started_messages, 2);
        assert_eq!(completed_messages, 2);
        assert_eq!(turn_starts, 2);
        assert_eq!(turn_completions, 2);
        assert_eq!(usage_updates.len(), 2);
        assert_eq!(usage_updates[0].0.total_tokens, Some(15));
        assert_eq!(usage_updates[1].1.total_tokens, Some(30));
        assert_eq!(usage_updates[1].1.prompt_tokens, Some(20));
        assert_eq!(usage_updates[1].1.completion_tokens, Some(10));
        agent.reset();
        assert!(agent.history().is_empty());
        assert_ne!(agent.session_id(), initial_session);
    }

    {
        let calls = vec![ToolCall {
            call_id: "c1".to_string(),
            fn_name: "echo-say".to_string(),
            fn_arguments: serde_json::json!({"text": "ok"}),
            thought_signatures: None,
        }];
        let streamer = Arc::new(FakeStreamer::new(vec![
            vec![ChatStreamEvent::End(tool_end(calls.clone()))],
            vec![ChatStreamEvent::End(tool_end(calls))],
        ]));
        let agent = MultiTurnAgent::with_streamer(
            streamer,
            "gpt-4o-mini",
            vec![Box::new(EchoToolset)],
            "",
            MultiTurnAgentConfig {
                max_cycles: 2,
                max_retries: 1,
            },
        );
        let (cmd_tx, mut rx) = spawn_worker(agent);
        cmd_tx
            .send(AgentCommand::SubmitPrompt("first".to_string()))
            .unwrap();
        let mut saw_error = None;
        let mut saw_failed_turn = None;
        while let Some(ev) = rx.recv().await {
            match ev {
                AgentEvent::Error { code, message } => saw_error = Some((code, message)),
                AgentEvent::TurnCompleted {
                    reason: TurnEndReason::Failed { error },
                    ..
                } => {
                    saw_failed_turn = Some(error);
                    break;
                }
                _ => {}
            }
        }
        assert_eq!(saw_error.map(|(code, _)| code), Some(ErrorCode::Budget));
        assert!(
            saw_failed_turn
                .as_deref()
                .is_some_and(|msg| msg.contains("Exceeded maximum number of cycles"))
        );
        let _ = cmd_tx.send(AgentCommand::Quit);
    }
}

#[async_trait]
impl Toolset for BarrierToolset {
    fn name(&self) -> String {
        "barrier".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        ["barrier-a", "barrier-b"]
            .into_iter()
            .map(|name| ToolDefinition {
                r#type: "function".to_string(),
                name: name.to_string(),
                description: "Waits for its sibling to run".to_string(),
                parameters: serde_json::json!({ "type": "object", "properties": {} }),
            })
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "barrier-a" || fn_name == "barrier-b"
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    async fn invoke(&self, fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        tokio::time::timeout(Duration::from_secs(2), self.barrier.wait())
            .await
            .map_err(|_| anyhow!("barrier timed out; calls did not overlap"))?;
        Ok(ToolOutput::Text(format!("ran:{fn_name}")))
    }
}

#[async_trait]
impl Toolset for StopBatchToolset {
    fn name(&self) -> String {
        "batch".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        ["batch-stop", "batch-after"]
            .into_iter()
            .map(|name| ToolDefinition {
                r#type: "function".to_string(),
                name: name.to_string(),
                description: "Stops the batch or records a later call".to_string(),
                parameters: serde_json::json!({ "type": "object", "properties": {} }),
            })
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "batch-stop" || fn_name == "batch-after"
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        self.effect
    }

    async fn invoke(&self, fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        if fn_name == "batch-stop" {
            return Ok(ToolOutput::Stop("stopped the batch".to_string()));
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(ToolOutput::Text("should not run".to_string()))
    }
}

#[async_trait]
impl Toolset for OrderToolset {
    fn name(&self) -> String {
        "order".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        ["order-read", "order-write"]
            .into_iter()
            .map(|name| ToolDefinition {
                r#type: "function".to_string(),
                name: name.to_string(),
                description: "Records its execution position".to_string(),
                parameters: serde_json::json!({ "type": "object", "properties": {} }),
            })
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "order-read" || fn_name == "order-write"
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        if fn_name == "order-read" {
            EffectClass::Read
        } else {
            EffectClass::Write
        }
    }

    async fn invoke(&self, fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        let label = fn_name.strip_prefix("order-").unwrap_or(fn_name);
        self.order.lock().unwrap().push(label.to_string());
        Ok(ToolOutput::Text(format!("did:{label}")))
    }
}
