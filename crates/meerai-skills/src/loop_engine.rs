use std::sync::{Arc, Mutex, MutexGuard};

use meerai_session::loop_state::{LoopItemStatus, LoopPhase, LoopState, MAX_LOOP_ROUNDS};

pub const MAX_LOOP_TURNS: usize = 4;
pub const MAX_TOTAL_LOOP_ROUNDS: usize = MAX_LOOP_ROUNDS * MAX_LOOP_TURNS;
const MAX_TEXT_CHARS: usize = 500;
const MAX_OBSERVATION_CHARS: usize = 400;
const MAX_RENDER_CHARS: usize = 6_000;

#[derive(Clone, Debug)]
pub struct LoopHandle(Arc<Mutex<LoopState>>);

impl LoopHandle {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(LoopState::default())))
    }

    pub fn lock(&self) -> MutexGuard<'_, LoopState> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn snapshot(&self) -> LoopState {
        self.lock().clone()
    }
}

impl Default for LoopHandle {
    fn default() -> Self {
        Self::new()
    }
}

pub fn new_loop_handle() -> LoopHandle {
    LoopHandle::new()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoopTurn {
    Finish,
    Continue { reason: String },
}

pub fn turn_stopping(state: &mut LoopState) -> LoopTurn {
    if !state.active() || state.all_done() {
        return LoopTurn::Finish;
    }
    let turn_cap = MAX_LOOP_ROUNDS.saturating_mul(state.turns.saturating_add(1));
    if state.total_rounds >= MAX_TOTAL_LOOP_ROUNDS {
        return LoopTurn::Finish;
    }
    if state.rounds >= MAX_LOOP_ROUNDS || state.total_rounds >= turn_cap {
        state.pending_turn = true;
        return LoopTurn::Finish;
    }
    state.rounds += 1;
    state.total_rounds += 1;
    LoopTurn::Continue {
        reason: continuation(state),
    }
}

pub fn follow_up_turn(
    state: &mut LoopState,
    budget_ended: bool,
    turn_ok: bool,
) -> Option<(usize, String)> {
    if !state.active()
        || state.all_done()
        || state.turns >= MAX_LOOP_TURNS
        || state.total_rounds >= MAX_TOTAL_LOOP_ROUNDS
    {
        return None;
    }
    if !(budget_ended || (turn_ok && state.pending_turn)) {
        return None;
    }
    state.turns += 1;
    state.reset_rounds();
    let turn = state.turns;
    Some((turn, turn_prompt(state, turn, MAX_LOOP_TURNS)))
}

pub fn resume_turn(state: &mut LoopState) -> Result<(usize, String), LoopExhausted> {
    if !state.active() {
        return Err(LoopExhausted::Inactive);
    }
    if state.all_done() {
        return Err(LoopExhausted::AllDone);
    }
    if state.turns >= MAX_LOOP_TURNS {
        return Err(LoopExhausted::Turns);
    }
    if state.total_rounds >= MAX_TOTAL_LOOP_ROUNDS {
        return Err(LoopExhausted::Rounds);
    }
    state.turns += 1;
    state.reset_rounds();
    let turn = state.turns;
    Ok((turn, turn_prompt(state, turn, MAX_LOOP_TURNS)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopExhausted {
    Inactive,
    AllDone,
    Turns,
    Rounds,
}

impl LoopExhausted {
    pub fn message(self) -> &'static str {
        match self {
            Self::Inactive => "no active loop to resume",
            Self::AllDone => "every loop item is done; nothing to resume",
            Self::Turns => {
                "the loop used all 4 automatic turns; finish in a normal turn or start a new session"
            }
            Self::Rounds => {
                "the loop used all 96 automatic rounds; finish in a normal turn or start a new session"
            }
        }
    }
}

pub fn exhausted(state: &LoopState) -> bool {
    state.active()
        && !state.all_done()
        && (state.turns >= MAX_LOOP_TURNS || state.total_rounds >= MAX_TOTAL_LOOP_ROUNDS)
}

pub fn render(state: &LoopState) -> String {
    let mut out = String::new();
    match state.objective.as_deref().map(str::trim) {
        Some(objective) if !objective.is_empty() => {
            out.push_str("Objective: ");
            out.push_str(&cap_text(objective, MAX_TEXT_CHARS));
            out.push('\n');
        }
        _ => out.push_str("Objective: (none)\n"),
    }
    if !state.done_when.is_empty() {
        out.push_str("Done when:\n");
        for line in &state.done_when {
            out.push_str("- ");
            out.push_str(&cap_text(line, MAX_TEXT_CHARS));
            out.push('\n');
        }
    }
    if !state.constraints.is_empty() {
        out.push_str("Constraints:\n");
        for line in &state.constraints {
            out.push_str("- ");
            out.push_str(&cap_text(line, MAX_TEXT_CHARS));
            out.push('\n');
        }
    }
    out.push_str("Phase: ");
    out.push_str(state.phase.label());
    out.push('\n');
    if let Some(item) = state.current_item() {
        out.push_str(&format!(
            "Current item: {}. {}\n",
            item.id,
            cap_text(&item.text, MAX_TEXT_CHARS)
        ));
    }
    if state.items.is_empty() {
        out.push_str("Items: (none)\n");
    } else {
        out.push_str("Items:\n");
        for item in &state.items {
            out.push_str(&format!(
                "- [{}] {}. {}",
                item.status.mark(),
                item.id,
                cap_text(&item.text, MAX_TEXT_CHARS)
            ));
            if let Some(expect) = item.expect.as_deref() {
                out.push_str(" (observe: ");
                out.push_str(&cap_text(expect, MAX_TEXT_CHARS));
                out.push(')');
            }
            out.push('\n');
            if let Some(action) = item.action.as_deref() {
                out.push_str("  action: ");
                out.push_str(&cap_text(action, MAX_TEXT_CHARS));
                out.push('\n');
            }
            if let Some(observation) = item.observation.as_deref() {
                out.push_str("  observation: ");
                out.push_str(&cap_text(observation, MAX_OBSERVATION_CHARS));
                out.push('\n');
            }
        }
    }
    let done = state
        .items
        .iter()
        .filter(|item| item.status == LoopItemStatus::Done)
        .count();
    out.push_str(&format!("\nProgress: {done}/{} done", state.items.len()));
    if state.rounds > 0 {
        out.push_str(&format!(
            ", round {}/{}",
            state.rounds.min(MAX_LOOP_ROUNDS),
            MAX_LOOP_ROUNDS
        ));
    }
    out.push('\n');
    cap_text(&out, MAX_RENDER_CHARS)
}

pub fn continuation(state: &LoopState) -> String {
    let mut out = format!(
        "Loop round {}/{}: the objective is not complete.\n\n",
        state.rounds, MAX_LOOP_ROUNDS
    );
    out.push_str(&open_summary(state));
    out.push('\n');
    out.push_str(phase_instruction(state));
    out.push_str(
        "\nDo not stop while the loop is active. If a decision blocks you, call question-ask and \
         stop.",
    );
    out
}

pub fn turn_prompt(state: &LoopState, turn: usize, max_turns: usize) -> String {
    let mut out =
        format!("Loop turn {turn}/{max_turns}: the previous turn ended with open items.\n\n");
    out.push_str(&open_summary(state));
    out.push('\n');
    out.push_str(phase_instruction(state));
    out.push_str("\nThe loop stays active until every item is done or you must ask the user.");
    out
}

fn phase_instruction(state: &LoopState) -> &'static str {
    match state.phase {
        LoopPhase::Plan => {
            "Call loop-plan with the corrected objective, done condition, constraints, and items."
        }
        LoopPhase::Act => {
            "Do one action on the current item, then call loop-act with the action and the \
             expected observation."
        }
        LoopPhase::Observe => {
            "Collect the observation for the current item, then call loop-observe with the raw \
             result."
        }
        LoopPhase::Adjust => {
            "Judge the observation, then call loop-adjust with status done, failed, or open. \
             For an item that needs human sign-off, record the human answer before done."
        }
    }
}

fn open_summary(state: &LoopState) -> String {
    let mut out = String::new();
    if let Some(objective) = state.objective.as_deref() {
        out.push_str("Objective: ");
        out.push_str(&cap_text(objective, MAX_TEXT_CHARS));
        out.push_str("\n\n");
    }
    out.push_str("Phase: ");
    out.push_str(state.phase.label());
    out.push('\n');
    if let Some(item) = state.current_item() {
        out.push_str(&format!(
            "Current item {}: {}\n",
            item.id,
            cap_text(&item.text, 300)
        ));
        if let Some(expect) = item.expect.as_deref() {
            out.push_str("Expected observation: ");
            out.push_str(&cap_text(expect, 300));
            out.push('\n');
        }
        if let Some(observation) = item.observation.as_deref() {
            out.push_str("Last observation: ");
            out.push_str(&cap_text(observation, 200));
            out.push('\n');
        }
        return out;
    }
    if state.items.is_empty() {
        out.push_str(
            "No items yet. Call loop-plan with 3-8 small, verifiable items before you act.\n",
        );
        return out;
    }
    out.push_str("Open items:\n");
    for item in state.open_items().take(10) {
        out.push_str("- ");
        out.push_str(&item.id.to_string());
        out.push_str(". ");
        out.push_str(&cap_text(&item.text, 300));
        out.push('\n');
    }
    out
}

pub fn cap_text(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use meerai_session::loop_state::LoopPhase;

    use super::*;

    fn open_loop() -> LoopState {
        LoopState {
            objective: Some("Ship it".to_string()),
            items: vec![meerai_session::LoopItem {
                id: 1,
                text: "Fix it".to_string(),
                ..Default::default()
            }],
            current: Some(1),
            phase: LoopPhase::Act,
            ..LoopState::default()
        }
    }

    #[test]
    fn an_open_loop_continues_and_caps_rounds() {
        let mut state = open_loop();
        let LoopTurn::Continue { reason } = turn_stopping(&mut state) else {
            panic!("expected a continuation");
        };
        assert!(reason.contains("Loop round 1/"));
        assert!(reason.contains("Current item 1"));

        state.rounds = MAX_LOOP_ROUNDS;
        assert_eq!(turn_stopping(&mut state), LoopTurn::Finish);
        assert!(state.pending_turn);
    }

    #[test]
    fn a_done_or_empty_loop_finishes() {
        let mut empty = LoopState::default();
        assert_eq!(turn_stopping(&mut empty), LoopTurn::Finish);

        let mut done = open_loop();
        done.items[0].status = LoopItemStatus::Done;
        assert_eq!(turn_stopping(&mut done), LoopTurn::Finish);
    }

    #[test]
    fn follow_up_turns_need_a_pending_or_budget_end() {
        let mut state = open_loop();
        assert!(follow_up_turn(&mut state, false, true).is_none());

        state.pending_turn = true;
        let (turn, prompt) = follow_up_turn(&mut state, false, true).unwrap();
        assert_eq!(turn, 1);
        assert!(prompt.contains("Loop turn 1/"));

        state.turns = MAX_LOOP_TURNS;
        assert!(follow_up_turn(&mut state, true, false).is_none());
    }

    #[test]
    fn loop_plan_round_reset_does_not_bypass_total_rounds_cap() {
        let mut state = open_loop();
        for _turn in 0..MAX_LOOP_TURNS {
            for _ in 0..=MAX_LOOP_ROUNDS {
                state.reset_rounds();
                let outcome = turn_stopping(&mut state);
                if outcome == LoopTurn::Finish {
                    break;
                }
            }
            assert_eq!(
                state.pending_turn,
                state.total_rounds < MAX_TOTAL_LOOP_ROUNDS
            );
            if follow_up_turn(&mut state, false, true).is_none() {
                break;
            }
        }
        assert_eq!(state.total_rounds, MAX_TOTAL_LOOP_ROUNDS);
        state.reset_rounds();
        assert_eq!(turn_stopping(&mut state), LoopTurn::Finish);
        assert!(follow_up_turn(&mut state, true, true).is_none());
    }

    #[test]
    fn render_names_the_phase_and_the_item() {
        let state = open_loop();
        let text = render(&state);
        assert!(text.contains("Objective: Ship it"));
        assert!(text.contains("Phase: act"));
        assert!(text.contains("Current item: 1. Fix it"));
    }

    #[test]
    fn resume_turn_continues_an_open_loop() {
        let mut state = open_loop();
        let (turn, prompt) = resume_turn(&mut state).expect("an open loop must resume");
        assert_eq!(turn, 1);
        assert_eq!(state.turns, 1);
        assert!(prompt.contains("Loop turn 1/"));
        assert!(prompt.contains("Current item 1"));
    }

    #[test]
    fn resume_turn_rejects_a_spent_budget() {
        let mut state = open_loop();
        state.turns = MAX_LOOP_TURNS;
        assert_eq!(resume_turn(&mut state), Err(LoopExhausted::Turns));

        let mut state = open_loop();
        state.total_rounds = MAX_TOTAL_LOOP_ROUNDS;
        assert_eq!(resume_turn(&mut state), Err(LoopExhausted::Rounds));

        let mut done = open_loop();
        done.items[0].status = LoopItemStatus::Done;
        assert_eq!(resume_turn(&mut done), Err(LoopExhausted::AllDone));

        let mut empty = LoopState::default();
        assert_eq!(resume_turn(&mut empty), Err(LoopExhausted::Inactive));
    }

    #[test]
    fn exhausted_reports_only_an_active_unfinished_loop() {
        let mut state = open_loop();
        assert!(!exhausted(&state));
        state.turns = MAX_LOOP_TURNS;
        assert!(exhausted(&state));
        state.items[0].status = LoopItemStatus::Done;
        assert!(!exhausted(&state));
        assert!(!exhausted(&LoopState::default()));
    }
}
