use tokio::time::{Duration, Instant};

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
