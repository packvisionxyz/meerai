use meerai_web_protocol::hub::{HubRunDto, HubRunState};

use super::types::*;
use super::*;
use crate::text::TextBuffer;

pub fn hub_queued_runs(hub: &HubState, session_id: &str) -> Vec<HubRunDto> {
    let mut queued: Vec<HubRunDto> = hub
        .runs
        .iter()
        .filter(|run| run.session_id == session_id && run.state == HubRunState::Queued)
        .cloned()
        .collect();
    queued.sort_by(|a, b| {
        a.started_at_ms
            .cmp(&b.started_at_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    queued
}

pub fn open_hub_queued_edit(state: &mut AppState, run_id: &str) {
    let Some(prompt) = state
        .hub
        .runs
        .iter()
        .find(|run| run.id == run_id && run.state == HubRunState::Queued)
        .map(|run| run.prompt.clone())
    else {
        set_status_notice(state, "Queued message was removed or sent");
        return;
    };
    state.hub.run_prompt_form = Some(HubRunPromptForm::EditQueued {
        run_id: run_id.to_owned(),
        prompt: TextBuffer::new(prompt),
    });
}

pub fn commit_hub_queued_edit(state: &mut AppState) {
    let Some(HubRunPromptForm::EditQueued { run_id, prompt }) = state.hub.run_prompt_form.clone()
    else {
        return;
    };
    let text = prompt.text.trim().to_owned();
    if text.is_empty() {
        state.hub.error = Some("Message is required".to_owned());
        return;
    }
    state.hub.error = None;
    if let Some(transport) = crate::transport::current() {
        transport.hub_edit_queued_run(run_id, text);
    }
}

pub fn cancel_hub_queued_edit(state: &mut AppState) {
    if matches!(
        state.hub.run_prompt_form,
        Some(HubRunPromptForm::EditQueued { .. })
    ) {
        state.hub.run_prompt_form = None;
    }
}

pub fn remove_hub_queued(state: &mut AppState, run_id: &str) {
    if matches!(
        &state.hub.run_prompt_form,
        Some(HubRunPromptForm::EditQueued { run_id: editing, .. }) if editing == run_id
    ) {
        state.hub.run_prompt_form = None;
    }
    if let Some(transport) = crate::transport::current() {
        transport.hub_stop_run(run_id.to_owned());
    }
    set_status_notice(state, "Removed queued message");
}

pub fn steer_hub_queued(state: &mut AppState, run_id: &str) {
    set_status_notice(state, "Steering queued message into the running turn");
    if let Some(transport) = crate::transport::current() {
        transport.hub_steer_queued_run(run_id.to_owned());
    }
}

pub fn steer_oldest_hub_queued(state: &mut AppState) {
    let Some(sid) = state.hub.session.session_id.clone() else {
        return;
    };
    if let Some(first) = hub_queued_runs(&state.hub, &sid).first() {
        let run_id = first.id.clone();
        steer_hub_queued(state, &run_id);
    }
}

#[cfg(test)]
mod tests {
    use meerai_web_protocol::hub::HubRunOrigin;

    use super::*;

    fn run(id: &str, session: &str, started_at_ms: u64, state: HubRunState) -> HubRunDto {
        HubRunDto {
            id: id.to_owned(),
            agent_id: "ag-1".to_owned(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            session_id: session.to_owned(),
            prompt: format!("prompt {id}"),
            origin: HubRunOrigin::Manual,
            state,
            parked_reason: None,
            started_at_ms,
            ended_at_ms: None,
            last_event_at_ms: None,
            est_cost_usd: None,
            error: None,
        }
    }

    #[test]
    fn queued_runs_are_scoped_to_the_thread_and_ordered_oldest_first() {
        let mut state = AppState::default();
        state.hub.runs = vec![
            run("r3", "s1", 30, HubRunState::Queued),
            run("r2", "s2", 20, HubRunState::Queued),
            run("r1", "s1", 10, HubRunState::Queued),
            run("r0", "s1", 5, HubRunState::Running),
        ];
        let ids: Vec<String> = hub_queued_runs(&state.hub, "s1")
            .into_iter()
            .map(|run| run.id)
            .collect();
        assert_eq!(ids, vec!["r1".to_owned(), "r3".to_owned()]);
        assert!(hub_queued_runs(&state.hub, "missing").is_empty());
    }

    #[test]
    fn queued_edit_opens_for_queued_runs_only_and_rejects_empty_text() {
        let mut state = AppState::default();
        state.hub.runs = vec![
            run("q", "s1", 10, HubRunState::Queued),
            run("d", "s1", 5, HubRunState::Done),
        ];

        open_hub_queued_edit(&mut state, "d");
        assert!(state.hub.run_prompt_form.is_none());

        open_hub_queued_edit(&mut state, "q");
        let Some(HubRunPromptForm::EditQueued { run_id, prompt }) =
            state.hub.run_prompt_form.clone()
        else {
            panic!("expected edit form");
        };
        assert_eq!(run_id, "q");
        assert_eq!(prompt.text, "prompt q");

        if let Some(HubRunPromptForm::EditQueued { prompt, .. }) = &mut state.hub.run_prompt_form {
            prompt.replace_text("   ");
        }
        commit_hub_queued_edit(&mut state);
        assert_eq!(state.hub.error.as_deref(), Some("Message is required"));
        assert!(state.hub.run_prompt_form.is_some());

        cancel_hub_queued_edit(&mut state);
        assert!(state.hub.run_prompt_form.is_none());
    }

    #[test]
    fn removing_the_edited_queued_run_closes_its_form() {
        let mut state = AppState::default();
        state.hub.runs = vec![run("q", "s1", 10, HubRunState::Queued)];
        open_hub_queued_edit(&mut state, "q");
        remove_hub_queued(&mut state, "q");
        assert!(state.hub.run_prompt_form.is_none());
    }
}
