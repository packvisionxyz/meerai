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
async fn executes_multiple_tool_calls_and_feeds_failures_back() {
    let calls = vec![
        ToolCall {
            call_id: "c1".to_string(),
            fn_name: "echo-say".to_string(),
            fn_arguments: serde_json::json!({"text": "ok"}),
            thought_signatures: None,
        },
        ToolCall {
            call_id: "c2".to_string(),
            fn_name: "echo-say".to_string(),
            fn_arguments: serde_json::json!({"text": "fail"}),
            thought_signatures: None,
        },
    ];

    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(calls))],
        vec![
            ChatStreamEvent::Chunk(StreamChunk {
                content: "Handled both tools".to_string(),
            }),
            ChatStreamEvent::End(text_end("Handled both tools")),
        ],
    ]));

    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("Run tools", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "Handled both tools");

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }

    let mut started = Vec::new();
    let mut running = Vec::new();
    let mut completed = Vec::new();
    for ev in &events {
        match ev {
            AgentEvent::ItemStarted {
                item:
                    SessionItem::ToolCall {
                        call_id,
                        name,
                        args,
                        effect,
                        status,
                        output,
                        ..
                    },
            } => {
                started.push((call_id.clone(), name.clone(), args.clone(), *effect));
                assert_eq!(*status, ItemStatus::Proposed);
                assert!(output.is_none());
            }
            AgentEvent::ItemDelta {
                delta: ItemDelta::StatusChanged(status),
                ..
            } => running.push(*status),
            AgentEvent::ItemCompleted {
                item:
                    SessionItem::ToolCall {
                        call_id,
                        status,
                        output,
                        ..
                    },
            } => completed.push((call_id.clone(), *status, output.clone())),
            _ => {}
        }
    }

    assert_eq!(started.len(), 2);
    assert_eq!(started[0].0, CallId::from_raw("c1"));
    assert_eq!(started[0].1, "echo-say");
    assert_eq!(started[0].2, "{\"text\":\"ok\"}");
    assert_eq!(started[0].3, EffectClass::Read);
    assert_eq!(started[1].0, CallId::from_raw("c2"));
    assert_eq!(
        running,
        vec![ItemStatus::InProgress, ItemStatus::InProgress]
    );
    assert_eq!(
        completed,
        vec![
            (
                CallId::from_raw("c1"),
                ItemStatus::Succeeded,
                Some("echoed:ok".to_string())
            ),
            (
                CallId::from_raw("c2"),
                ItemStatus::Failed,
                Some("soft failure".to_string())
            ),
        ]
    );

    assert!(events.iter().any(|ev| matches!(
        ev,
        AgentEvent::TurnCompleted {
            reason: TurnEndReason::Completed,
            ..
        }
    )));

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[1].messages.len(), 4);
}

#[tokio::test]
async fn stops_immediately_on_tool_output_stop() {
    let calls = vec![ToolCall {
        call_id: "c-stop".to_string(),
        fn_name: "echo-say".to_string(),
        fn_arguments: serde_json::json!({"text": "stop"}),
        thought_signatures: None,
    }];

    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        tool_end(calls),
    )]]));

    let mut agent = MultiTurnAgent::with_streamer(
        streamer,
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("Stop please", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done now");

    let mut stopped = None;
    let mut completed_turn = false;
    while let Ok(ev) = rx.try_recv() {
        match ev {
            AgentEvent::ItemCompleted {
                item: SessionItem::ToolCall { status, output, .. },
            } => stopped = Some((status, output)),
            AgentEvent::TurnCompleted {
                reason: TurnEndReason::Completed,
                ..
            } => completed_turn = true,
            _ => {}
        }
    }
    assert_eq!(
        stopped,
        Some((ItemStatus::Stopped, Some("done now".to_string())))
    );
    assert!(completed_turn);
}

struct WrongArgsToolset {
    calls: Arc<AtomicUsize>,
}

#[async_trait]
impl Toolset for WrongArgsToolset {
    fn name(&self) -> String {
        "wrong".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            r#type: "function".to_string(),
            name: "wrong-call".to_string(),
            description: "always fails to parse".to_string(),
            parameters: serde_json::json!({"type": "object", "properties": {}}),
        }]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "wrong-call"
    }

    async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Err(ToolError::WrongArguments(
            serde_json::from_str::<u32>("not a number").unwrap_err(),
        ))
    }
}
