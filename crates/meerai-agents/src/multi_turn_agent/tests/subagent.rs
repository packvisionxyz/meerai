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

#[tokio::test(start_paused = true)]
async fn subagent_turn_budget_reserves_a_parent_margin() {
    use crate::subagent::{SUBAGENT_TURN_DEADLINE_MARGIN_SECS, child_turn_secs};

    let earlier = Instant::now();
    tokio::time::advance(Duration::from_secs(30)).await;
    let now = Instant::now();
    assert_eq!(child_turn_secs(None, now), 0);
    assert_eq!(
        child_turn_secs(Some(now + Duration::from_secs(600)), now),
        600 - SUBAGENT_TURN_DEADLINE_MARGIN_SECS
    );
    assert_eq!(
        child_turn_secs(
            Some(now + Duration::from_secs(SUBAGENT_TURN_DEADLINE_MARGIN_SECS)),
            now
        ),
        1
    );
    assert_eq!(child_turn_secs(Some(now), now), 1);
    assert_eq!(child_turn_secs(Some(earlier), now), 1);
}

struct BarrierStreamer {
    barrier: Arc<Barrier>,
    concurrent_calls: AtomicUsize,
    max_concurrent: AtomicUsize,
    turns: Mutex<VecDeque<Vec<ChatStreamEvent>>>,
}

impl BarrierStreamer {
    fn new(parties: usize, turns: Vec<Vec<ChatStreamEvent>>) -> Self {
        Self {
            barrier: Arc::new(Barrier::new(parties)),
            concurrent_calls: AtomicUsize::new(0),
            max_concurrent: AtomicUsize::new(0),
            turns: Mutex::new(turns.into()),
        }
    }
}

#[async_trait]
impl ChatStreamer for BarrierStreamer {
    async fn stream_chat(
        &self,
        _provider: Option<&str>,
        _model: &str,
        _request: ChatRequest,
        _options: &ChatOptions,
    ) -> Result<BoxedChatStream> {
        let active = self.concurrent_calls.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_concurrent.fetch_max(active, Ordering::SeqCst);
        tokio::time::timeout(Duration::from_secs(10), self.barrier.wait())
            .await
            .expect("barrier timed out");
        self.concurrent_calls.fetch_sub(1, Ordering::SeqCst);
        let events = self
            .turns
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected extra turn");
        Ok(Box::pin(stream::iter(events.into_iter().map(Ok))))
    }
}

fn subagent_call(call_id: &str, agent: &str, task: &str) -> ToolCall {
    ToolCall {
        call_id: call_id.to_string(),
        fn_name: "subagent-run".to_string(),
        fn_arguments: serde_json::json!({ "agent": agent, "task": task }),
        thought_signatures: None,
    }
}

fn mock_tool_factory() -> crate::subagent::SubagentToolFactory {
    Arc::new(|read_only| {
        if read_only {
            vec![Box::new(StaticToolset::new(
                "code",
                "code-read_file",
                "file content",
                EffectClass::Read,
            ))]
        } else {
            vec![
                Box::new(StaticToolset::new(
                    "code",
                    "code-read_file",
                    "file content",
                    EffectClass::Read,
                )),
                Box::new(StaticToolset::new(
                    "write",
                    "code-write_file",
                    "wrote file",
                    EffectClass::Write,
                )),
            ]
        }
    })
}
