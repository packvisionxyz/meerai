use super::fixtures::*;

#[allow(unused_imports)]
use crate::harness::HarnessConfig;
#[allow(unused_imports)]
use crate::multi_turn_agent::*;
#[allow(unused_imports)]
use genai::chat::StreamChunk;
#[allow(unused_imports)]
use meerai_core::{ToolDefinition, ToolError, async_trait};
#[allow(unused_imports)]
use meerai_policy::{ApprovalMode, PolicyEngine};

struct ImageToolset {
    mime_type: &'static str,
    name: &'static str,
}

#[async_trait]
impl Toolset for ImageToolset {
    fn name(&self) -> String {
        "img".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            r#type: "function".to_string(),
            name: "img-load".to_string(),
            description: "Load an image.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": { "path": { "type": "string" } }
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
            ToolRun::from_output(ToolOutput::Text("loaded".to_string())).with_image(ToolImage {
                mime_type: self.mime_type.to_string(),
                data_base64: "UklGRg4AAABXRUJQVlA4".to_string(),
                name: Some(self.name.to_string()),
            }),
        )
    }
}

#[tokio::test]
async fn tool_execution_stop_signal_and_vision_image_projection() {
    {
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
        assert_eq!(
            agent
                .prompt_streaming("Run tools", &tx, CancellationToken::new())
                .await
                .unwrap(),
            "Handled both tools"
        );
        let mut started = Vec::new();
        let mut running = Vec::new();
        let mut completed = Vec::new();
        let mut turn_done = false;
        while let Ok(ev) = rx.try_recv() {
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
                    started.push((call_id, name, args, effect));
                    assert_eq!(status, ItemStatus::Proposed);
                    assert!(output.is_none());
                }
                AgentEvent::ItemDelta {
                    delta: ItemDelta::StatusChanged(status),
                    ..
                } => running.push(status),
                AgentEvent::ItemCompleted {
                    item:
                        SessionItem::ToolCall {
                            call_id,
                            status,
                            output,
                            ..
                        },
                } => completed.push((call_id, status, output)),
                AgentEvent::TurnCompleted {
                    reason: TurnEndReason::Completed,
                    ..
                } => turn_done = true,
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
        assert!(turn_done);
        let reqs = streamer.requests.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        assert_eq!(reqs[1].messages.len(), 4);
    }

    {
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
        assert_eq!(
            agent
                .prompt_streaming("Stop please", &tx, CancellationToken::new())
                .await
                .unwrap(),
            "done now"
        );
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

    {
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
        let mut agent = MultiTurnAgent::with_streamer(
            streamer.clone(),
            "gpt-4o-mini",
            vec![Box::new(ImageToolset {
                mime_type: "image/webp",
                name: "preview.webp",
            })],
            "",
            MultiTurnAgentConfig::default(),
        );
        agent.set_harness(harness(
            &session,
            PolicyEngine::new(ApprovalMode::Auto),
            HarnessConfig::default(),
        ));
        let (tx, _rx) = mpsc::unbounded_channel();
        assert_eq!(
            agent
                .prompt_streaming("Inspect preview.webp", &tx, CancellationToken::new())
                .await
                .unwrap(),
            "looks good"
        );
        assert!(session.events().iter().any(|logged| matches!(
            &logged.event,
            SessionEvent::UserMessage {
                source: InputSource::RuntimeContext,
                content,
            } if content.iter().any(|block| matches!(
                block,
                ContentBlock::Image(img) if img.mime_type == ImageMime::Webp
                    && img.name.as_deref() == Some("preview.webp")
            ))
        )));
        let reqs = streamer.requests.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        assert!(reqs[1].messages.iter().any(|msg| {
            msg.content.parts().iter().any(|part| {
                matches!(
                    part,
                    genai::chat::ContentPart::Binary(bin) if bin.content_type == "image/webp"
                )
            })
        }));
    }

    {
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
        let mut agent = MultiTurnAgent::with_streamer(
            streamer.clone(),
            "text-only-model",
            vec![Box::new(ImageToolset {
                mime_type: "image/png",
                name: "probe.png",
            })],
            "",
            MultiTurnAgentConfig::default(),
        );
        agent.set_vision_support_resolver(Arc::new(|_, _| Some(false)));
        agent.set_harness(harness(
            &session,
            PolicyEngine::new(ApprovalMode::Auto),
            HarnessConfig::default(),
        ));
        let (tx, _rx) = mpsc::unbounded_channel();
        assert_eq!(
            agent
                .prompt_streaming("Inspect probe.png", &tx, CancellationToken::new())
                .await
                .unwrap(),
            "omitted ok"
        );
        assert!(!session.events().iter().any(|logged| matches!(
            &logged.event,
            SessionEvent::UserMessage { content, .. }
                if content.iter().any(|b| matches!(b, ContentBlock::Image(_)))
        )));
        assert!(session.events().iter().any(|logged| matches!(
            &logged.event,
            SessionEvent::UserMessage { content, .. }
                if content.iter().any(|b| matches!(
                    b,
                    ContentBlock::Text(t) if t.contains("probe.png") && t.contains("does not support vision")
                ))
        )));
        let reqs = streamer.requests.lock().unwrap();
        assert!(!reqs[1].messages.iter().any(|msg| {
            msg.content
                .parts()
                .iter()
                .any(|part| matches!(part, genai::chat::ContentPart::Binary(_)))
        }));
    }
}
