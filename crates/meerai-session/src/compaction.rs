use crate::event::{LoggedEvent, Seq, SeqRange, SessionEvent};
use crate::ids::{CompactionId, TurnId};
use crate::projection::shadowed_ranges;

pub const COMPACTED_MARKER: &str = "[compacted-history]";
pub const COMPACTION_INTERRUPTED: &str = "compaction interrupted by process exit";

const STATE_BLOCK_HEADINGS: [&str; 6] = [
    "Goal",
    "Completed progress",
    "Modified files",
    "Key decisions",
    "Open blockers",
    "Notices",
];

fn live_compactable_events(events: &[LoggedEvent]) -> Vec<&LoggedEvent> {
    let shadowed = shadowed_ranges(events);
    let mut live: Vec<&LoggedEvent> = events
        .iter()
        .filter(|logged| !shadowed.iter().any(|range| range.contains(logged.seq)))
        .collect();
    while live
        .first()
        .is_some_and(|logged| matches!(logged.event, SessionEvent::SystemMessage { .. }))
    {
        live.remove(0);
    }
    live
}

pub fn plan_compaction_boundary(
    events: &[LoggedEvent],
    verbatim_window_turns: usize,
) -> Option<SeqRange> {
    let live = live_compactable_events(events);
    let first = *live.first()?;
    let turn_starts: Vec<usize> = live
        .iter()
        .enumerate()
        .filter(|(_, logged)| matches!(logged.event, SessionEvent::TurnStarted { .. }))
        .map(|(index, _)| index)
        .collect();
    let step_fallback = turn_starts.len() <= verbatim_window_turns;
    let window_start = if !step_fallback {
        if verbatim_window_turns == 0 {
            live.len()
        } else {
            turn_starts[turn_starts.len() - verbatim_window_turns]
        }
    } else {
        let step_ends: Vec<usize> = live
            .iter()
            .enumerate()
            .filter(|(_, logged)| matches!(logged.event, SessionEvent::StepEnded { .. }))
            .map(|(index, _)| index)
            .collect();
        let keep_steps = verbatim_window_turns.max(1);
        if step_ends.len() <= keep_steps {
            return None;
        }
        step_ends[step_ends.len() - keep_steps]
    };
    let candidates: Vec<usize> = live
        .iter()
        .enumerate()
        .take(window_start)
        .filter(|(_, logged)| {
            matches!(logged.event, SessionEvent::TurnEnded { .. })
                || (step_fallback && matches!(logged.event, SessionEvent::StepEnded { .. }))
        })
        .map(|(index, _)| index)
        .collect();

    for index in candidates.into_iter().rev() {
        if tool_pairing_balanced(&live[..=index]) {
            return Some(SeqRange {
                start: first.seq,
                end_inclusive: live[index].seq,
            });
        }
    }

    None
}

/// Compacts everything before `turn_id` and keeps that turn and later turns verbatim.
pub fn plan_compaction_boundary_from(events: &[LoggedEvent], turn_id: &TurnId) -> Option<SeqRange> {
    let live = live_compactable_events(events);
    let first = *live.first()?;
    let window_start = live.iter().position(|logged| {
        matches!(
            &logged.event,
            SessionEvent::TurnStarted { turn_id: started, .. } if started == turn_id
        )
    })?;
    if window_start == 0 {
        return None;
    }
    let candidates: Vec<usize> = live
        .iter()
        .enumerate()
        .take(window_start)
        .filter(|(_, logged)| {
            matches!(
                logged.event,
                SessionEvent::TurnEnded { .. } | SessionEvent::StepEnded { .. }
            )
        })
        .map(|(index, _)| index)
        .collect();
    for index in candidates.into_iter().rev() {
        if tool_pairing_balanced(&live[..=index]) {
            return Some(SeqRange {
                start: first.seq,
                end_inclusive: live[index].seq,
            });
        }
    }
    None
}

fn has_heading(block: &str, heading: &str) -> bool {
    let needle = format!("## {}", heading.to_ascii_lowercase());
    block
        .lines()
        .any(|line| line.trim().to_ascii_lowercase().starts_with(&needle))
}

pub fn summary_message(state_block: &str) -> String {
    let mut sections: Vec<String> = Vec::new();
    let block = state_block.trim();
    if !block.is_empty() {
        sections.push(format!("## Summary\n{block}"));
    }
    for heading in STATE_BLOCK_HEADINGS {
        if !has_heading(block, heading) {
            sections.push(format!("## {heading}"));
        }
    }
    format!("{COMPACTED_MARKER}\n\n{}\n", sections.join("\n\n"))
}

pub fn has_open_compaction(events: &[LoggedEvent]) -> bool {
    !open_compactions(events).is_empty()
}

pub(crate) fn open_compactions(events: &[LoggedEvent]) -> Vec<CompactionId> {
    let mut open: Vec<CompactionId> = Vec::new();
    for logged in events {
        match &logged.event {
            SessionEvent::CompactionStarted { compaction_id, .. } => {
                open.push(compaction_id.clone());
            }
            SessionEvent::CompactionEnded { compaction_id, .. } => {
                open.retain(|id| id != compaction_id);
            }
            _ => {}
        }
    }
    open
}

fn tool_pairing_balanced(prefix: &[&LoggedEvent]) -> bool {
    let mut pending: Vec<String> = Vec::new();
    for logged in prefix {
        match &logged.event {
            SessionEvent::AssistantMessage { tool_calls, .. } => {
                pending.extend(tool_calls.iter().map(|call| call.id.clone()));
            }
            SessionEvent::ToolResult { call_id, .. } => {
                pending.retain(|id| id.as_str() != call_id.as_str());
            }
            _ => {}
        }
    }
    pending.is_empty()
}

pub(crate) fn open_turns(events: &[LoggedEvent]) -> Vec<TurnId> {
    let mut open: Vec<TurnId> = Vec::new();
    for logged in events {
        match &logged.event {
            SessionEvent::TurnStarted { turn_id, .. } => {
                if !open.contains(turn_id) {
                    open.push(turn_id.clone());
                }
            }
            SessionEvent::TurnEnded { turn_id, .. } => {
                open.retain(|id| id != turn_id);
            }
            _ => {}
        }
    }
    open
}

pub(crate) fn turn_start(events: &[LoggedEvent], turn_id: &TurnId) -> Option<Seq> {
    events
        .iter()
        .find(|logged| matches!(&logged.event, SessionEvent::TurnStarted { turn_id: id, .. } if id == turn_id))
        .map(|logged| logged.seq)
}
