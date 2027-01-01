use meerai_core::{EffectClass, async_trait};
use meerai_session::{CheckpointId, SessionEvent};

use crate::events::ErrorCode;
use crate::intercept::{Interceptor, ToolContext, ToolPlan};

pub struct CheckpointInterceptor;

#[async_trait]
impl Interceptor for CheckpointInterceptor {
    async fn before_tool(&self, plan: &ToolPlan<'_>, ctx: &ToolContext<'_>) -> Vec<SessionEvent> {
        if plan.effect != EffectClass::Write {
            return Vec::new();
        }
        let Some(store) = ctx.snapshots else {
            return Vec::new();
        };
        let paths = crate::tool_args::tool_write_paths(plan.args);
        if paths.is_empty() {
            return Vec::new();
        }
        let mut captured = Vec::new();
        let mut events = Vec::new();
        for path in paths {
            match store
                .capture(plan.turn_id, ctx.workspace, std::path::Path::new(&path))
                .await
            {
                Ok(Some(full)) => captured.push(full),
                Ok(None) => {}
                Err(error) => events.push(SessionEvent::Error {
                    code: ErrorCode::Internal,
                    message: format!("checkpoint failed for {path}: {error:#}"),
                    retryable: false,
                }),
            }
        }
        if !captured.is_empty() {
            events.insert(
                0,
                SessionEvent::CheckpointCreated {
                    checkpoint_id: CheckpointId::new(),
                    turn_id: plan.turn_id.clone(),
                    paths: captured,
                },
            );
        }
        events
    }
}
