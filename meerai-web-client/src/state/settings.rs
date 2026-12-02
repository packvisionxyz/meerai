use super::forms::*;
use super::misc::*;
use super::types::*;
use super::*;

pub fn toggle_diagnose(state: &mut AppState) {
    if state.sidebar_open {
        state.sidebar_diagnose_open = !state.sidebar_diagnose_open;
    } else {
        state.sidebar_open = true;
        state.sidebar_diagnose_open = true;
    }
}

pub fn toggle_changes(state: &mut AppState) {
    if state.sidebar_open {
        state.sidebar_changes_open = !state.sidebar_changes_open;
    } else {
        state.sidebar_open = true;
        state.sidebar_changes_open = true;
    }
}

pub fn effort_label(effort: EffortDto) -> &'static str {
    match effort {
        EffortDto::Low => "low",
        EffortDto::Medium => "medium",
        EffortDto::High => "high",
        EffortDto::ExtraHigh => "extra high",
        EffortDto::Max => "max",
    }
}

pub fn effort_default_temperature(effort: EffortDto) -> f32 {
    match effort {
        EffortDto::Low => 0.0,
        EffortDto::Medium => 0.2,
        EffortDto::High => 0.5,
        EffortDto::ExtraHigh => 0.7,
        EffortDto::Max => 0.9,
    }
}

pub fn temperature_steps() -> [f32; 6] {
    [0.0, 0.2, 0.5, 0.7, 0.9, 1.2]
}

pub fn session_effort(state: &AppState) -> Option<EffortDto> {
    state
        .active_session()
        .and_then(|session| session.effort)
        .or(state.host_info.settings.context.effort)
}

pub fn effective_session_effort(state: &AppState) -> EffortDto {
    session_effort(state).unwrap_or(EffortDto::Medium)
}

pub fn session_temperature(state: &AppState) -> Option<f32> {
    state
        .active_session()
        .and_then(|session| session.temperature)
        .or_else(|| {
            state
                .host_info
                .settings
                .context
                .temperature
                .filter(|value| (0.0..=2.0).contains(value) && value.is_finite())
        })
        .or_else(|| Some(effort_default_temperature(effective_session_effort(state))))
}

pub fn cycle_session_effort(state: &mut AppState) {
    let Some(session_id) = state.active_session_id.clone() else {
        return;
    };
    let allowed = state.host_info.settings.context.effort_levels.clone();
    let allowed = if allowed.is_empty() {
        EffortDto::ALL.to_vec()
    } else {
        allowed
    };
    let current = session_effort(state)
        .unwrap_or(EffortDto::Medium)
        .clamp_to(&allowed);
    let next = current.next_in(&allowed);
    if let Some(session) = state
        .sessions
        .iter_mut()
        .find(|session| session.id == session_id)
    {
        session.effort = Some(next);
    }
    if let Some(t) = crate::transport::current() {
        t.set_sampling(session_id, Some(next), None);
    }
}

pub fn cycle_session_temperature(state: &mut AppState) {
    let Some(session_id) = state.active_session_id.clone() else {
        return;
    };
    let steps = temperature_steps();
    let current = session_temperature(state).unwrap_or(steps[1]);
    let next = steps
        .iter()
        .copied()
        .find(|step| *step > current + 0.001)
        .unwrap_or(steps[0]);
    if let Some(session) = state
        .sessions
        .iter_mut()
        .find(|session| session.id == session_id)
    {
        session.temperature = Some(next);
    }
    if let Some(t) = crate::transport::current() {
        t.set_sampling(session_id, None, Some(next));
    }
}

pub fn set_effort_from_arg(state: &mut AppState, arg: &str) {
    let value = arg.trim().to_ascii_lowercase();
    let allowed = state.host_info.settings.context.effort_levels.clone();
    let allowed = if allowed.is_empty() {
        EffortDto::ALL.to_vec()
    } else {
        allowed
    };
    let current = state
        .host_info
        .settings
        .context
        .effort
        .unwrap_or(EffortDto::Medium)
        .clamp_to(&allowed);
    let next = if value.is_empty() {
        current.next_in(&allowed)
    } else if let Some(next) = EffortDto::parse(&value) {
        next
    } else {
        set_status_notice(
            state,
            format!(
                "Unknown effort '{value}' · use {}",
                allowed
                    .iter()
                    .map(|level| level.keyword())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
        return;
    };
    let next = next.clamp_to(&allowed);
    if !state.host_info.settings.config_writable {
        set_status_notice(state, "User settings file is read-only on this host.");
        return;
    }
    state.host_info.settings.context.effort = Some(next);
    state.host_info.settings.context.temperature = None;
    let context = state.host_info.settings.context.clone();
    if let Some(t) = crate::transport::current() {
        t.update_settings(UpdateSettingsRequest {
            reset_theme: false,
            theme: None,
            context: Some(context),
            session: None,
            sandbox: None,
            forget_model: None,
        });
    }
    set_status_notice(
        state,
        format!(
            "Effort {} · temp {:.2}",
            effort_label(next),
            effort_default_temperature(next)
        ),
    );
}

pub fn set_approval_mode(state: &mut AppState, mode: ApprovalModeDto) {
    let Some(sid) = state.active_session_id.clone() else {
        return;
    };
    if state.active_session().is_some_and(|s| s.transient) {
        set_status_notice(state, "btw is read-only.");
        return;
    }
    if mode == ApprovalModeDto::Plan
        && state
            .active_session()
            .is_some_and(|s| matches!(s.backend, BackendKind::Acp { .. }))
    {
        state.error_banner = Some("Plan mode is not available for ACP sessions.".to_owned());
        return;
    }
    if let Some(t) = crate::transport::current() {
        t.set_mode(sid, mode);
    }
}

pub fn cycle_approval_mode(state: &mut AppState) {
    let Some(session) = state.active_session() else {
        return;
    };
    let is_acp = matches!(session.backend, BackendKind::Acp { .. });
    let next = match session.approval_mode {
        ApprovalModeDto::Plan => ApprovalModeDto::Ask,
        ApprovalModeDto::Ask => ApprovalModeDto::Auto,
        ApprovalModeDto::Auto => {
            if is_acp {
                ApprovalModeDto::Ask
            } else {
                ApprovalModeDto::Plan
            }
        }
    };
    set_approval_mode(state, next);
}

pub fn open_hub_config(state: &mut AppState, section: Option<HubConfigSection>) {
    if let Some(t) = crate::transport::current() {
        t.hub_fetch_providers();
    }
    if let Some(section) = section {
        state.hub.settings_section = section;
    }
    state.hub.tab = HubTab::Settings;
}

pub fn open_settings(state: &mut AppState, section: Option<SettingsSection>) {
    if let Some(t) = crate::transport::current() {
        t.fetch_providers();
    }
    let mut form = SettingsFormState::from_host(&state.host_info);
    if let Some(sec) = section {
        form.section = sec;
    }
    state.modal = Some(ActiveModal::Settings(form));
}

pub fn sync_diff_modal_on_changes(state: &mut AppState) {
    let Some(ActiveModal::DiffView {
        selected_path,
        diff,
        loading,
        error,
        ..
    }) = state.modal.as_mut()
    else {
        return;
    };

    if let Some(current_path) = selected_path.as_ref()
        && let Some(entry) = state.file_changes.iter().find(|c| &c.path == current_path)
    {
        if diff.is_none() {
            *loading = true;
        }
        if let Some(t) = crate::transport::current() {
            t.fetch_workspace_diff(entry.path.clone(), Some(entry.status.clone()));
        }
        return;
    }

    if let Some(first) = state.file_changes.first().cloned() {
        *selected_path = Some(first.path.clone());
        *diff = None;
        *loading = true;
        *error = None;
        if let Some(t) = crate::transport::current() {
            t.fetch_workspace_diff(first.path, Some(first.status));
        }
    } else {
        *selected_path = None;
        *diff = None;
        *loading = false;
        *error = None;
    }
}

#[cfg(test)]
mod sampling_tests {
    use meerai_web_protocol::{ApprovalModeDto, BackendKind, EffortDto, SessionStatus};
    use meerai_web_protocol::{SessionSummaryDto, SessionSummaryDto as Summary};

    use crate::state::{
        AppState, cycle_session_effort, cycle_session_temperature, effective_session_effort,
    };

    fn state_with_session(effort: Option<EffortDto>, temperature: Option<f32>) -> AppState {
        let mut state = AppState {
            active_session_id: Some("sess-1".to_owned()),
            ..AppState::default()
        };
        state.sessions.push(Summary {
            id: "sess-1".to_owned(),
            title: None,
            backend: BackendKind::Native,
            provider: "anthropic".to_owned(),
            model: "claude-sonnet".to_owned(),
            approval_mode: ApprovalModeDto::Ask,
            status: SessionStatus::Idle,
            active_turn_id: None,
            active_tool: None,
            turn_started_at_ms: None,
            user_shell_running: false,
            effort,
            temperature,
            transient: false,
            shell_runs: Vec::new(),
        });
        state
    }

    fn summary(state: &AppState) -> &SessionSummaryDto {
        state
            .sessions
            .iter()
            .find(|s| s.id == "sess-1")
            .expect("session")
    }

    #[test]
    fn cycling_effort_leaves_an_explicit_temperature_untouched() {
        let mut state = state_with_session(Some(EffortDto::Medium), Some(1.1));
        cycle_session_effort(&mut state);
        assert_eq!(summary(&state).effort, Some(EffortDto::High));
        assert_eq!(
            summary(&state).temperature,
            Some(1.1),
            "an effort change must not overwrite the temperature"
        );
    }

    #[test]
    fn cycling_temperature_leaves_the_effort_untouched() {
        let mut state = state_with_session(Some(EffortDto::Low), None);
        cycle_session_temperature(&mut state);
        assert_eq!(summary(&state).effort, Some(EffortDto::Low));
        assert_eq!(
            summary(&state).temperature,
            Some(0.2),
            "the first temperature step above the low default"
        );
        cycle_session_temperature(&mut state);
        assert_eq!(summary(&state).effort, Some(EffortDto::Low));
        assert_eq!(summary(&state).temperature, Some(0.5));
    }

    #[test]
    fn temperature_wraps_back_to_the_lowest_step() {
        let mut state = state_with_session(Some(EffortDto::High), Some(1.2));
        cycle_session_temperature(&mut state);
        assert_eq!(summary(&state).temperature, Some(0.0));
        assert_eq!(summary(&state).effort, Some(EffortDto::High));
    }

    #[test]
    fn a_session_without_sampling_falls_back_to_the_settings_defaults() {
        let mut state = state_with_session(None, None);
        assert_eq!(effective_session_effort(&state), EffortDto::Medium);
        assert_eq!(
            crate::state::session_temperature(&state),
            Some(0.2),
            "the medium default temperature"
        );
        cycle_session_effort(&mut state);
        assert_eq!(summary(&state).effort, Some(EffortDto::High));
    }
}
