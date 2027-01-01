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

struct WebpImageToolset;

#[async_trait]
impl Toolset for WebpImageToolset {
    fn name(&self) -> String {
        "img".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            r#type: "function".to_string(),
            name: "img-load".to_string(),
            description: "Load a webp image.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
        }]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "img-load"
    }

    async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        Ok(ToolOutput::Text("loaded".to_string()))
    }

    async fn invoke_structured(&self, _fn_name: &str, _args: &str) -> Result<ToolRun, ToolError> {
        Ok(
            ToolRun::from_output(ToolOutput::Text("loaded preview.webp".to_string())).with_image(
                meerai_core::ToolImage {
                    mime_type: "image/webp".to_string(),
                    data_base64: "UklGRg4AAABXRUJQVlA4".to_string(),
                    name: Some("preview.webp".to_string()),
                },
            ),
        )
    }
}

#[tokio::test]
async fn tool_returned_webp_image_is_stored_and_projected() {
    let calls = vec![ToolCall {
        call_id: "c-webp".to_string(),
        fn_name: "img-load".to_string(),
        fn_arguments: serde_json::json!({ "path": "preview.webp" }),
        thought_signatures: None,
    }];
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(calls))],
        vec![ChatStreamEvent::End(text_end("looks good"))],
    ]));

    let session = memory_session();
    let policy = PolicyEngine::new(ApprovalMode::Auto);
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(WebpImageToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, policy, HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("Inspect preview.webp", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "looks good");

    let stored_webp = session.events().iter().any(|logged| {
        matches!(
            &logged.event,
            SessionEvent::UserMessage {
                source: InputSource::RuntimeContext,
                content,
            } if content.iter().any(|block| matches!(
                block,
                ContentBlock::Image(img) if img.mime_type == ImageMime::Webp
                    && img.name.as_deref() == Some("preview.webp")
            ))
        )
    });
    assert!(stored_webp);

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    let projected_webp = reqs[1].messages.iter().any(|msg| {
        msg.content.parts().iter().any(|part| {
            matches!(
                part,
                genai::chat::ContentPart::Binary(bin) if bin.content_type == "image/webp"
            )
        })
    });
    assert!(projected_webp);
}

#[tokio::test]
async fn tool_images_are_omitted_for_non_vision_models() {
    struct WebpOnlyToolset;

    #[async_trait::async_trait]
    impl Toolset for WebpOnlyToolset {
        fn name(&self) -> String {
            "img".to_string()
        }

        fn definition(&self) -> Vec<ToolDefinition> {
            vec![ToolDefinition {
                r#type: "function".to_string(),
                name: "img-load".to_string(),
                description: "Load preview".to_string(),
                parameters: serde_json::json!({ "type": "object" }),
            }]
        }

        fn contain(&self, fn_name: &str) -> bool {
            fn_name == "img-load"
        }

        async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
            Ok(ToolOutput::Text("ok".to_string()))
        }

        async fn invoke_structured(
            &self,
            _fn_name: &str,
            _args: &str,
        ) -> Result<ToolRun, ToolError> {
            Ok(
                ToolRun::from_output(ToolOutput::Text("ok".to_string())).with_image(ToolImage {
                    mime_type: "image/png".to_string(),
                    data_base64: "iVBORw0KGgo=".to_string(),
                    name: Some("probe.png".to_string()),
                }),
            )
        }
    }

    let calls = vec![ToolCall {
        call_id: "c1".to_string(),
        fn_name: "img-load".to_string(),
        fn_arguments: serde_json::json!({}),
        thought_signatures: None,
    }];
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(calls))],
        vec![ChatStreamEvent::End(text_end("omitted ok"))],
    ]));

    let session = memory_session();
    let policy = PolicyEngine::new(ApprovalMode::Auto);
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "text-only-model",
        vec![Box::new(WebpOnlyToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_vision_support_resolver(Arc::new(|_, _| Some(false)));
    agent.set_harness(harness(&session, policy, HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("Inspect probe.png", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "omitted ok");

    let has_image_block = session.events().iter().any(|logged| {
        matches!(
            &logged.event,
            SessionEvent::UserMessage { content, .. }
                if content.iter().any(|b| matches!(b, ContentBlock::Image(_)))
        )
    });
    assert!(!has_image_block);

    let has_omission_note = session.events().iter().any(|logged| {
        matches!(
            &logged.event,
            SessionEvent::UserMessage { content, .. }
                if content.iter().any(|b| matches!(
                    b,
                    ContentBlock::Text(t) if t.contains("probe.png") && t.contains("does not support vision")
                ))
        )
    });
    assert!(has_omission_note);

    let reqs = streamer.requests.lock().unwrap();
    assert!(!reqs[1].messages.iter().any(|msg| {
        msg.content
            .parts()
            .iter()
            .any(|part| matches!(part, genai::chat::ContentPart::Binary(_)))
    }));
}
