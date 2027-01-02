use std::sync::{Arc, Mutex, MutexGuard};

use meerai_core::prompt::{
    LOOP_CONTINUATION_RULE, LOOP_NO_ITEMS, LOOP_PHASE_ACT, LOOP_PHASE_ADJUST, LOOP_PHASE_OBSERVE,
    LOOP_PHASE_PLAN, LOOP_TURN_RULE,
};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnEndOutcome {
    BudgetEnded,
    Completed,
    Failed,
}

pub fn follow_up_turn(state: &mut LoopState, outcome: TurnEndOutcome) -> Option<(usize, String)> {
    if !state.active()
        || state.all_done()
        || state.turns >= MAX_LOOP_TURNS
        || state.total_rounds >= MAX_TOTAL_LOOP_ROUNDS
    {
        return None;
    }
    let should_continue = match outcome {
        TurnEndOutcome::BudgetEnded => true,
        TurnEndOutcome::Completed => state.pending_turn,
        TurnEndOutcome::Failed => false,
    };
    if !should_continue {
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
    pub fn message(self) -> String {
        match self {
            Self::Inactive => "no active loop to resume".to_string(),
            Self::AllDone => "every loop item is done; nothing to resume".to_string(),
            Self::Turns => format!(
                "the loop used all {MAX_LOOP_TURNS} automatic turns; finish in a normal turn or start a new session"
            ),
            Self::Rounds => format!(
                "the loop used all {MAX_TOTAL_LOOP_ROUNDS} automatic rounds; finish in a normal turn or start a new session"
            ),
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
    out.push('\n');
    out.push_str(LOOP_CONTINUATION_RULE);
    out
}

pub fn turn_prompt(state: &LoopState, turn: usize, max_turns: usize) -> String {
    let mut out =
        format!("Loop turn {turn}/{max_turns}: the previous turn ended with open items.\n\n");
    out.push_str(&open_summary(state));
    out.push('\n');
    out.push_str(phase_instruction(state));
    out.push('\n');
    out.push_str(LOOP_TURN_RULE);
    out
}

fn phase_instruction(state: &LoopState) -> &'static str {
    match state.phase {
        LoopPhase::Plan => LOOP_PHASE_PLAN,
        LoopPhase::Act => LOOP_PHASE_ACT,
        LoopPhase::Observe => LOOP_PHASE_OBSERVE,
        LoopPhase::Adjust => LOOP_PHASE_ADJUST,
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
        out.push_str(LOOP_NO_ITEMS);
        out.push('\n');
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
}
