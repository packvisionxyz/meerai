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
async fn spill_stores_blob_and_retains_notice() {
    let root = std::env::temp_dir().join(format!("meerai-spill-{}", SessionId::new()));
    let session = persistent_session(&root).await;
    let output = big_output(300);
    let tool = StaticToolset::new("big", "big-out", output.clone(), EffectClass::Read);
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: "c1".to_string(),
            fn_name: "big-out".to_string(),
            fn_arguments: serde_json::json!({}),
            thought_signatures: None,
        }]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));
    let config = HarnessConfig {
        spill_max_inline_tokens: 20,
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(tool)],
        "",
        &session,
        auto_mode(),
        config,
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done");

    let mut completed = None;
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::ItemCompleted {
            item: SessionItem::ToolCall { output, .. },
        } = event
        {
            completed = output;
        }
    }
    let completed = completed.expect("tool item completed");
    assert!(completed.contains("(Omitted "));
    assert!(completed.contains("Full result stored as blob"));

    let events = session_events(&session);
    let (bytes_omitted, blob_key) = events
        .iter()
        .find_map(|event| match event {
            SessionEvent::SpillApplied {
                bytes_omitted,
                blob_key,
                ..
            } => Some((*bytes_omitted, blob_key.clone())),
            _ => None,
        })
        .expect("spill applied");
    assert!(bytes_omitted > 0);
    assert!(session.read_blob(&blob_key).await.unwrap().is_some());

    let observation = events
        .iter()
        .find_map(|event| match event {
            SessionEvent::ToolResult { output, .. } => Some(output.clone()),
            _ => None,
        })
        .expect("tool result logged");
    assert!(observation.stdout.starts_with("row 0 with"));
    assert!(observation.stdout.contains("Full result stored as blob"));

    let reqs = streamer.requests.lock().unwrap();
    assert!(format!("{:?}", reqs[1].messages).contains("Full result stored as blob"));

    std::fs::remove_dir_all(&root).ok();
}

struct LongTurnStreamer {
    tool_steps: AtomicUsize,
    summaries: AtomicUsize,
    steps: usize,
}

#[async_trait]
impl ChatStreamer for LongTurnStreamer {
    async fn stream_chat(
        &self,
        _provider: Option<&str>,
        _model: &str,
        request: ChatRequest,
        _options: &ChatOptions,
    ) -> Result<BoxedChatStream> {
        let wants_summary = request
            .system
            .as_deref()
            .is_some_and(|system| system.contains("Summarize the transcript"))
            || request
                .messages
                .last()
                .and_then(|message| message.content.first_text())
                .is_some_and(|text| text.contains("Summarize the transcript"));
        if wants_summary {
            self.summaries.fetch_add(1, Ordering::SeqCst);
            let events: Vec<Result<ChatStreamEvent>> = vec![
                Ok(ChatStreamEvent::Chunk(StreamChunk {
                    content: "Goal: finish".to_string(),
                })),
                Ok(ChatStreamEvent::End(text_end("Goal: finish"))),
            ];
            return Ok(Box::pin(stream::iter(events)));
        }
        let step = self.tool_steps.fetch_add(1, Ordering::SeqCst);
        let events: Vec<Result<ChatStreamEvent>> = if step < self.steps {
            vec![Ok(ChatStreamEvent::End(tool_end(vec![tool_call(
                &format!("call-{step}"),
                &format!("go-{step}"),
            )])))]
        } else {
            vec![Ok(ChatStreamEvent::End(text_end("done")))]
        };
        Ok(Box::pin(stream::iter(events)))
    }
}

struct SummaryProbeStreamer {
    requests: Mutex<Vec<ChatRequest>>,
    turn_requests: AtomicUsize,
}

#[async_trait]
impl ChatStreamer for SummaryProbeStreamer {
    async fn stream_chat(
        &self,
        _provider: Option<&str>,
        _model: &str,
        request: ChatRequest,
        _options: &ChatOptions,
    ) -> Result<BoxedChatStream> {
        let wants_summary = request
            .messages
            .last()
            .and_then(|message| message.content.first_text())
            .is_some_and(|text| text.contains("Summarize the transcript"));
        self.requests.lock().unwrap().push(request);
        if wants_summary {
            let events: Vec<Result<ChatStreamEvent>> =
                vec![Ok(ChatStreamEvent::End(text_end("Goal: probe")))];
            return Ok(Box::pin(stream::iter(events)));
        }
        let index = self.turn_requests.fetch_add(1, Ordering::SeqCst);
        let events: Vec<Result<ChatStreamEvent>> = if index.is_multiple_of(2) {
            vec![Ok(ChatStreamEvent::End(tool_end(vec![tool_call(
                &format!("call-{index}"),
                &format!("go-{index}"),
            )])))]
        } else {
            vec![Ok(ChatStreamEvent::End(text_end(&format!(
                "reply-{index}"
            ))))]
        };
        Ok(Box::pin(stream::iter(events)))
    }
}
