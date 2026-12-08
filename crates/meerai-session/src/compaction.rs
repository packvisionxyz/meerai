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

#[cfg(test)]
mod tests {
    use meerai_core::{ToolCall, ToolObservation};

    use super::*;
    use crate::event::{ContentBlock, InputSource, Seq, StreamDigest, TurnEndReason, Usage};
    use crate::ids::CallId;

    fn logged(seq: u64, event: SessionEvent) -> LoggedEvent {
        LoggedEvent {
            ts_ms: 0,
            seq: Seq(seq),
            event,
        }
    }

    fn turn(seq: u64, turn_id: &TurnId) -> (LoggedEvent, LoggedEvent) {
        (
            logged(
                seq,
                SessionEvent::TurnStarted {
                    turn_id: turn_id.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
            logged(
                seq + 1,
                SessionEvent::TurnEnded {
                    turn_id: turn_id.clone(),
                    reason: TurnEndReason::Completed,
                },
            ),
        )
    }

    fn user(seq: u64, text: &str) -> LoggedEvent {
        logged(
            seq,
            SessionEvent::UserMessage {
                source: InputSource::User,
                content: vec![ContentBlock::Text(text.to_string())],
            },
        )
    }

    fn assistant_with_call(seq: u64, call_id: &str) -> LoggedEvent {
        logged(
            seq,
            SessionEvent::AssistantMessage {
                provider: "test".to_string(),
                model: "test".to_string(),
                content: Vec::new(),
                tool_calls: vec![ToolCall {
                    id: call_id.to_string(),
                    name: "read_file".to_string(),
                    args: "{}".to_string(),
                }],
                call_signatures: Vec::new(),
                usage: Usage::default(),
                stream_digest: StreamDigest::default(),
            },
        )
    }

    fn tool_result(seq: u64, call_id: &str) -> LoggedEvent {
        logged(
            seq,
            SessionEvent::ToolResult {
                call_id: CallId::from(call_id),
                output: ToolObservation::success("ok"),
            },
        )
    }

    #[test]
    fn plans_largest_balanced_boundary_outside_verbatim_window() {
        let turn_a = TurnId::from("a");
        let turn_b = TurnId::from("b");
        let turn_c = TurnId::from("c");
        let (a_start, a_end) = turn(1, &turn_a);
        let (b_start, b_end) = turn(3, &turn_b);
        let (c_start, c_end) = turn(5, &turn_c);
        let events = vec![a_start, a_end, b_start, b_end, c_start, c_end];

        let range = plan_compaction_boundary(&events, 1).unwrap();
        assert_eq!(range.start, Seq(1));
        assert_eq!(range.end_inclusive, Seq(4));
        assert!(plan_compaction_boundary(&events, 3).is_none());

        let full = plan_compaction_boundary(&events, 0).unwrap();
        assert_eq!(full.end_inclusive, Seq(6));
    }

    #[test]
    fn from_turn_summarizes_only_the_older_history() {
        let turn_a = TurnId::from("a");
        let turn_b = TurnId::from("b");
        let turn_c = TurnId::from("c");
        let (a_start, a_end) = turn(1, &turn_a);
        let (b_start, b_end) = turn(3, &turn_b);
        let (c_start, c_end) = turn(5, &turn_c);
        let events = vec![a_start, a_end, b_start, b_end, c_start, c_end];

        let range = plan_compaction_boundary_from(&events, &turn_c).unwrap();
        assert_eq!(range.start, Seq(1));
        assert_eq!(range.end_inclusive, Seq(4));

        let range = plan_compaction_boundary_from(&events, &turn_b).unwrap();
        assert_eq!(range.end_inclusive, Seq(2));

        assert!(plan_compaction_boundary_from(&events, &turn_a).is_none());
        assert!(plan_compaction_boundary_from(&events, &TurnId::from("missing")).is_none());
    }

    #[test]
    fn falls_back_to_step_boundaries_inside_a_long_turn() {
        let turn = TurnId::from("turn");
        let mut events = vec![
            logged(
                1,
                SessionEvent::TurnStarted {
                    turn_id: turn.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
            user(2, "goal"),
        ];
        let mut seq = 3;
        for index in 0..6 {
            events.push(assistant_with_call(seq, &format!("call-{index}")));
            seq += 1;
            events.push(tool_result(seq, &format!("call-{index}")));
            seq += 1;
            events.push(logged(
                seq,
                SessionEvent::StepEnded {
                    step_id: crate::ids::StepId::new(),
                    finish: crate::event::StepFinish::Completed,
                },
            ));
            seq += 1;
        }

        let range = plan_compaction_boundary(&events, 2).unwrap();
        assert_eq!(range.start, Seq(1));
        assert_eq!(range.end_inclusive, Seq(14));
        assert!(plan_compaction_boundary(&events, 6).is_none());
    }

    #[test]
    fn boundary_snaps_back_to_keep_tool_pairs_together() {
        let turn_a = TurnId::from("a");
        let turn_b = TurnId::from("b");
        let turn_c = TurnId::from("c");
        let events = vec![
            logged(
                1,
                SessionEvent::TurnStarted {
                    turn_id: turn_a.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
            logged(
                2,
                SessionEvent::TurnEnded {
                    turn_id: turn_a,
                    reason: TurnEndReason::Completed,
                },
            ),
            logged(
                3,
                SessionEvent::TurnStarted {
                    turn_id: turn_b.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
            assistant_with_call(4, "call-1"),
            logged(
                5,
                SessionEvent::TurnEnded {
                    turn_id: turn_b,
                    reason: TurnEndReason::Completed,
                },
            ),
            tool_result(6, "call-1"),
            logged(
                7,
                SessionEvent::TurnStarted {
                    turn_id: turn_c.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
            logged(
                8,
                SessionEvent::TurnEnded {
                    turn_id: turn_c,
                    reason: TurnEndReason::Completed,
                },
            ),
        ];

        let range = plan_compaction_boundary(&events, 1).unwrap();
        assert_eq!(range.end_inclusive, Seq(2));
    }

    #[test]
    fn summary_message_carries_marker_and_state_headings() {
        let message = summary_message("Fixed the parser.\n");
        assert!(message.starts_with(COMPACTED_MARKER));
        assert!(message.contains("Fixed the parser."));
        for heading in STATE_BLOCK_HEADINGS {
            assert!(message.contains(&format!("## {heading}")), "{heading}");
        }
        assert!(summary_message("").starts_with(COMPACTED_MARKER));
        let structured = summary_message(
            "## Goal\nShip fix\n## Completed progress\nDone\n## Modified files\nNone\n## Key decisions\nKeep clean\n## Open blockers\nNone\n## Notices\nWatch limit",
        );
        assert_eq!(structured.matches("## Goal").count(), 1);
        assert_eq!(structured.matches("## Notices").count(), 1);
    }

    #[test]
    fn detects_open_compaction_brackets() {
        let id = CompactionId::from("cmp-1");
        let started = logged(
            1,
            SessionEvent::CompactionStarted {
                compaction_id: id.clone(),
                trigger: crate::event::CompactionTrigger::Manual,
            },
        );
        let ended = logged(
            2,
            SessionEvent::CompactionEnded {
                compaction_id: id,
                result: crate::event::CompactionResult::Applied { freed_tokens: 0 },
            },
        );

        assert!(has_open_compaction(std::slice::from_ref(&started)));
        assert!(!has_open_compaction(&[started, ended]));
        assert!(!has_open_compaction(&[]));
    }

    #[test]
    fn open_turn_scan_ignores_closed_turns() {
        let turn_a = TurnId::from("a");
        let turn_b = TurnId::from("b");
        let (a_start, a_end) = turn(1, &turn_a);
        let events = vec![
            a_start,
            a_end,
            logged(
                3,
                SessionEvent::TurnStarted {
                    turn_id: turn_b.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
        ];

        assert_eq!(open_turns(&events), vec![turn_b.clone()]);
        assert_eq!(turn_start(&events, &turn_b), Some(Seq(3)));
        assert_eq!(turn_start(&events, &TurnId::from("missing")), None);
    }

    #[test]
    fn turn_start_ignores_turn_end() {
        let turn_a = TurnId::from("a");
        let events = vec![
            user(0, "before"),
            logged(
                1,
                SessionEvent::TurnStarted {
                    turn_id: turn_a.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
            user(2, "inside"),
            logged(
                3,
                SessionEvent::TurnEnded {
                    turn_id: turn_a.clone(),
                    reason: TurnEndReason::Completed,
                },
            ),
        ];

        assert_eq!(turn_start(&events, &turn_a), Some(Seq(1)));
    }

    #[test]
    fn multi_compaction_skips_shadowed_history_and_preserves_leading_system_message() {
        use crate::event::PromptSection;
        use crate::projection::{ProjectionPolicy, derive_messages};

        let mut events = vec![logged(
            0,
            SessionEvent::SystemMessage {
                sections: vec![PromptSection {
                    label: "instructions".to_string(),
                    content: "system prompt".to_string(),
                }],
                generation: 0,
            },
        )];
        let turn_a = TurnId::from("a");
        let turn_b = TurnId::from("b");
        let (a_s, a_e) = turn(1, &turn_a);
        let (b_s, b_e) = turn(3, &turn_b);
        events.extend([a_s, a_e, b_s, b_e]);

        let first_range = plan_compaction_boundary(&events, 1).unwrap();
        assert_eq!(first_range.start, Seq(1));
        assert_eq!(first_range.end_inclusive, Seq(2));

        events.push(logged(
            5,
            SessionEvent::CompactionSummary {
                compaction_id: CompactionId::from("cmp-1"),
                replaced: first_range,
                summary: summary_message("first summary"),
            },
        ));
        assert!(plan_compaction_boundary(&events, 1).is_none());

        let turn_c = TurnId::from("c");
        events.extend([
            logged(
                6,
                SessionEvent::TurnStarted {
                    turn_id: turn_c.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
            user(7, "keep c"),
            logged(
                8,
                SessionEvent::TurnEnded {
                    turn_id: turn_c,
                    reason: TurnEndReason::Completed,
                },
            ),
        ]);

        let second_range = plan_compaction_boundary(&events, 1).unwrap();
        assert_eq!(second_range.start, Seq(3));
        assert_eq!(second_range.end_inclusive, Seq(4));

        events.push(logged(
            9,
            SessionEvent::CompactionSummary {
                compaction_id: CompactionId::from("cmp-2"),
                replaced: second_range,
                summary: summary_message("second summary"),
            },
        ));
        let turn_d = TurnId::from("d");
        events.extend([
            logged(
                10,
                SessionEvent::TurnStarted {
                    turn_id: turn_d.clone(),
                    trigger: crate::event::TurnTrigger::UserPrompt,
                },
            ),
            user(11, "keep d"),
            logged(
                12,
                SessionEvent::TurnEnded {
                    turn_id: turn_d,
                    reason: TurnEndReason::Completed,
                },
            ),
        ]);

        let third_range = plan_compaction_boundary(&events, 1).unwrap();
        assert_eq!(third_range.start, Seq(5));
        assert_eq!(third_range.end_inclusive, Seq(8));

        events.push(logged(
            13,
            SessionEvent::CompactionSummary {
                compaction_id: CompactionId::from("cmp-3"),
                replaced: third_range,
                summary: summary_message("third summary"),
            },
        ));
        let messages = derive_messages(&events, &ProjectionPolicy::default());
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0].content.first_text(), Some("system prompt"));
        assert!(
            messages[1]
                .content
                .first_text()
                .is_some_and(|t| t.contains("second summary"))
        );
        assert!(
            messages[2]
                .content
                .first_text()
                .is_some_and(|t| t.contains("third summary"))
        );
        assert_eq!(messages[3].content.first_text(), Some("keep d"));
    }
}
