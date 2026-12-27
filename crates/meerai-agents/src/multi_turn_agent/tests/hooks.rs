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
async fn redacts_tool_output_in_session_log_and_items() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: "c1".to_string(),
            fn_name: "leak-echo".to_string(),
            fn_arguments: serde_json::json!({}),
            thought_signatures: None,
        }]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(LeakToolset)],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let logged = serde_json::to_string(&session_events(&session)).unwrap();
    assert!(logged.contains("[REDACTED:openai_key]"));
    assert!(!logged.contains(LEAKED_TOKEN));

    let mut outputs = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::ItemCompleted {
            item: SessionItem::ToolCall { output, .. },
        } = event
            && let Some(output) = output
        {
            outputs.push(output);
        }
    }
    assert_eq!(outputs.len(), 1);
    assert!(outputs[0].contains("[REDACTED:openai_key]"));
    assert!(!outputs[0].contains(LEAKED_TOKEN));

    let reqs = streamer.requests.lock().unwrap();
    let model_view = format!("{:?}", reqs[1].messages);
    assert!(model_view.contains("[REDACTED:openai_key]"));
    assert!(!model_view.contains(LEAKED_TOKEN));
}

struct WritingToolset {
    root: PathBuf,
}

#[async_trait]
impl Toolset for WritingToolset {
    fn name(&self) -> String {
        "writer".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            r#type: "function".to_string(),
            name: "writer-write".to_string(),
            description: "Writes a file".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": { "path": { "type": "string" }, "content": { "type": "string" } }
            }),
        }]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "writer-write"
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Write
    }

    async fn invoke(&self, _fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        let value: serde_json::Value = serde_json::from_str(args)?;
        let path = value["path"].as_str().unwrap_or_default();
        let content = value["content"].as_str().unwrap_or_default();
        let full = self.root.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, content).unwrap();
        Ok(ToolOutput::Text("written".to_string()))
    }
}
