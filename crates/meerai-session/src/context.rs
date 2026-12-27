use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::blob::{IMAGE_TOKEN_ESTIMATE, estimate_tokens};
use crate::event::{ContentBlock, InputSource, LoggedEvent, SessionEvent};
use crate::ids::TurnId;
use crate::projection::{ProjectionPolicy, is_shadowed, shadowed_ranges, should_clear_tool_result};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBreakdown {
    pub context_window_tokens: u64,
    pub high_watermark_tokens: u64,
    pub estimated_total_tokens: u64,
    pub system_prompt_tokens: u64,
    pub tool_schemas_tokens: u64,
    pub memory_tokens: u64,
    pub user_messages_tokens: u64,
    pub assistant_tokens: u64,
    pub tool_results_tokens: u64,
    pub reasoning_tokens: u64,
    pub compaction_summary_tokens: u64,
    pub spilled_blob_count: usize,
    pub cleared_tool_results_count: usize,
    pub pinned_turn_ids: Vec<TurnId>,
    pub turn_ids: Vec<TurnId>,
    pub turns_in_verbatim_window: usize,
    pub verbatim_window_turns: usize,
    pub reasoning_pruning: bool,
    pub clear_old_tool_results: bool,
    pub spilled_blobs: Vec<String>,
    pub last_prompt_cached_tokens: Option<u64>,
}

impl ContextBreakdown {
    pub fn bucket_total(&self) -> u64 {
        self.system_prompt_tokens
            .saturating_add(self.tool_schemas_tokens)
            .saturating_add(self.memory_tokens)
            .saturating_add(self.user_messages_tokens)
            .saturating_add(self.assistant_tokens)
            .saturating_add(self.tool_results_tokens)
            .saturating_add(self.reasoning_tokens)
            .saturating_add(self.compaction_summary_tokens)
    }

    pub fn recompute_total(&mut self) {
        self.estimated_total_tokens = self.bucket_total();
    }

    pub fn headroom_tokens(&self) -> u64 {
        self.context_window_tokens
            .saturating_sub(self.estimated_total_tokens)
    }
}

pub fn pinned_turns(events: &[LoggedEvent]) -> Vec<TurnId> {
    let mut pinned: HashMap<TurnId, bool> = HashMap::new();
    for logged in events {
        if let SessionEvent::ContextTurnPinned {
            turn_id,
            pinned: flag,
        } = &logged.event
        {
            pinned.insert(turn_id.clone(), *flag);
        }
    }
    let mut turns: Vec<TurnId> = pinned
        .into_iter()
        .filter_map(|(turn, pinned)| pinned.then_some(turn))
        .collect();
    turns.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    turns
}

pub fn high_watermark_tokens(context_window_tokens: u64, high_watermark_pct: u8) -> u64 {
    context_window_tokens.saturating_mul(u64::from(high_watermark_pct)) / 100
}

pub fn context_breakdown(
    events: &[LoggedEvent],
    policy: &ProjectionPolicy,
    context_window_tokens: u64,
    high_watermark_pct: u8,
) -> ContextBreakdown {
    let shadowed = shadowed_ranges(events);
    let pinned = pinned_turns(events);
    let pinned_set: HashSet<&TurnId> = pinned.iter().chain(policy.pinned_turns.iter()).collect();
    let current_turn_start = events
        .iter()
        .rev()
        .find(|logged| matches!(logged.event, SessionEvent::TurnStarted { .. }))
        .map(|logged| logged.seq);
    let visible: Vec<&LoggedEvent> = events
        .iter()
        .filter(|logged| !is_shadowed(&shadowed, logged.seq))
        .collect();
    let turn_count = visible
        .iter()
        .filter(|logged| matches!(logged.event, SessionEvent::TurnStarted { .. }))
        .count();

    let mut breakdown = ContextBreakdown {
        context_window_tokens,
        high_watermark_tokens: high_watermark_tokens(context_window_tokens, high_watermark_pct),
        turns_in_verbatim_window: turn_count.min(policy.verbatim_window_turns.max(1)),
        verbatim_window_turns: policy.verbatim_window_turns,
        reasoning_pruning: policy.prune_reasoning,
        clear_old_tool_results: policy.clear_old_tool_results,
        ..ContextBreakdown::default()
    };

    let mut turn_index: Option<usize> = None;
    let mut turn_id: Option<TurnId> = None;

    for logged in events {
        if is_shadowed(&shadowed, logged.seq) {
            continue;
        }
        match &logged.event {
            SessionEvent::TurnStarted {
                turn_id: started, ..
            } => {
                turn_index = Some(turn_index.map_or(0, |index| index + 1));
                turn_id = Some(started.clone());
                breakdown.turn_ids.push(started.clone());
            }
            SessionEvent::SystemMessage { sections, .. } => {
                if !policy.include_system_messages {
                    continue;
                }
                for section in sections {
                    breakdown.system_prompt_tokens += estimate_tokens(&section.content);
                }
            }
            SessionEvent::UserMessage { source, content } => {
                let stale_ephemera = *source == InputSource::RuntimeContext
                    && !current_turn_start.is_some_and(|start| logged.seq.0 > start.0);
                if policy.strip_ephemera && stale_ephemera {
                    continue;
                }
                for block in content {
                    match block {
                        ContentBlock::Text(text) => {
                            breakdown.user_messages_tokens += estimate_tokens(text);
                        }
                        ContentBlock::Image(_) => {
                            breakdown.user_messages_tokens += IMAGE_TOKEN_ESTIMATE;
                        }
                        ContentBlock::Reasoning(_) => {}
                    }
                }
            }
            SessionEvent::AssistantMessage {
                content,
                tool_calls,
                usage,
                ..
            } => {
                for block in content {
                    match block {
                        ContentBlock::Text(text) => {
                            breakdown.assistant_tokens += estimate_tokens(text)
                        }
                        ContentBlock::Reasoning(text) => {
                            breakdown.reasoning_tokens += estimate_tokens(text)
                        }
                        ContentBlock::Image(_) => {}
                    }
                }
                for call in tool_calls {
                    breakdown.assistant_tokens +=
                        estimate_tokens(&call.name) + estimate_tokens(&call.args);
                }
                if let Some(cached) = usage.cached_tokens.filter(|tokens| *tokens >= 0) {
                    breakdown.last_prompt_cached_tokens = Some(cached as u64);
                }
            }
            SessionEvent::ToolResult { output, .. } => {
                let clears = should_clear_tool_result(
                    policy,
                    turn_index,
                    turn_count,
                    turn_is_pinned(&turn_id, &pinned_set),
                );
                if clears {
                    breakdown.cleared_tool_results_count += 1;
                    breakdown.tool_results_tokens += cleared_stub_tokens(output);
                } else {
                    breakdown.tool_results_tokens += estimate_tokens(&output.render());
                }
            }
            SessionEvent::SpillApplied { blob_key, .. } => {
                breakdown.spilled_blob_count += 1;
                if !breakdown.spilled_blobs.contains(blob_key) {
                    breakdown.spilled_blobs.push(blob_key.clone());
                }
            }
            SessionEvent::CompactionSummary { summary, .. } => {
                breakdown.compaction_summary_tokens += estimate_tokens(summary);
            }
            _ => {}
        }
    }

    let mut pinned_turn_ids = pinned;
    for turn in &policy.pinned_turns {
        if !pinned_turn_ids.contains(turn) {
            pinned_turn_ids.push(turn.clone());
        }
    }
    pinned_turn_ids.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    breakdown.pinned_turn_ids = pinned_turn_ids;
    breakdown.recompute_total();
    breakdown
}

pub(crate) fn turn_is_pinned(turn_id: &Option<TurnId>, pinned: &HashSet<&TurnId>) -> bool {
    turn_id.as_ref().is_some_and(|turn| pinned.contains(turn))
}

fn cleared_stub_tokens(output: &meerai_core::ToolObservation) -> u64 {
    estimate_tokens(&format!(
        "[tool result cleared from an earlier turn: {}, {} bytes omitted; re-run the tool if needed]",
        format!("{:?}", output.status).to_lowercase(),
        output.stdout.len().saturating_add(output.stderr.len())
    ))
}
