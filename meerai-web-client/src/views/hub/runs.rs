use leptos::prelude::*;
use meerai_web_protocol::hub::{
    AmendRunRequest, ContinueRunRequest, HubAgentRole, HubCleanupScope, HubParkedReason, HubRunDto,
    HubRunOrigin, HubRunState,
};

use crate::state::{
    HubConfirmAction, HubRunPromptForm, HubRunSessionGroup, group_hub_runs_by_session,
    hub_run_state_label, open_hub_confirm, open_hub_session,
};
use crate::store::StoreHandle;
use crate::text::TextBuffer;
use crate::views::composer_controls::is_submit_key;

#[derive(Clone, PartialEq, Eq)]
enum RunFormKey {
    Amend(String),
    Continue(String),
}

#[component]
pub fn HubRunsSection(store: StoreHandle) -> impl IntoView {
    let runs_memo = Memo::new(move |_| {
        store.with(|s| {
            let form_key = match &s.hub.run_prompt_form {
                Some(HubRunPromptForm::Amend { run_id, .. }) => {
                    Some(RunFormKey::Amend(run_id.clone()))
                }
                Some(HubRunPromptForm::Continue { run_id, .. }) => {
                    Some(RunFormKey::Continue(run_id.clone()))
                }
                _ => None,
            };
            (
                s.hub.selected_workspace.clone(),
                group_hub_runs_by_session(&s.hub.runs, &s.hub.agents),
                form_key,
            )
        })
    });

    view! {
        <div class="hub-subsection">
            <div class="hub-subsection-head">
                <h4>"Runs"</h4>
                {move || {
                    let (ws, groups, _) = runs_memo.get();
                    ws.filter(|_| !groups.is_empty()).map(|workspace| {
                        let ws_sessions = workspace.clone();
                        let ws_runs = workspace;
                        view! {
                            <div class="hub-settings-card-actions">
                                <button
                                    type="button"
                                    class="btn small"
                                    title="Delete idle sessions while keeping sessions with active runs"
                                    on:click=move |_| {
                                        let ws = ws_sessions.clone();
                                        store.update(move |s| {
                                            open_hub_confirm(
                                                s,
                                                HubConfirmAction::CleanupWorkspace {
                                                    workspace: ws,
                                                    scope: HubCleanupScope::IdleSessions,
                                                    agent_id: None,
                                                    agent_name: None,
                                                },
                                            );
                                        });
                                    }
                                >
                                    "Clean up sessions"
                                </button>
                                <button
                                    type="button"
                                    class="btn small"
                                    title="Clear all done, failed, cancelled, and interrupted runs while keeping chat sessions"
                                    on:click=move |_| {
                                        let ws = ws_runs.clone();
                                        store.update(move |s| {
                                            open_hub_confirm(
                                                s,
                                                HubConfirmAction::CleanupWorkspace {
                                                    workspace: ws,
                                                    scope: HubCleanupScope::FinishedRuns,
                                                    agent_id: None,
                                                    agent_name: None,
                                                },
                                            );
                                        });
                                    }
                                >
                                    "Clear finished runs"
                                </button>
                            </div>
                        }
                    })
                }}
            </div>

            {move || {
                let (_ws, groups, form_key) = runs_memo.get();
                if groups.is_empty() {
                    return view! { <div class="hub-empty">"No runs recorded yet."</div> }.into_any();
                }
                view! {
                    <div class="hub-session-runs-stack">
                        {groups
                            .into_iter()
                            .map(|group| render_session_group(store, group, form_key.as_ref()))
                            .collect_view()}
                    </div>
                }
                .into_any()
            }}
        </div>
    }
}

fn render_session_group(
    store: StoreHandle,
    group: HubRunSessionGroup,
    form_key: Option<&RunFormKey>,
) -> impl IntoView {
    let has_session = !group.session_id.is_empty();
    let sid_open = group.session_id.clone();
    let sid_del = group.session_id.clone();
    let has_active = group.active_count > 0;
    let short_sid = if group.session_id.len() > 8 {
        group.session_id[..8].to_owned()
    } else {
        group.session_id.clone()
    };
    let del_label = format!("{} (session {short_sid})", group.agent_name);
    let role_badge = group.agent_role.map(|role| match role {
        HubAgentRole::Orchestrator => ("Manager", "hub-badge role-orch"),
        HubAgentRole::Worker => ("Worker", "hub-badge role-worker"),
    });
    let inspect_title = if has_active {
        "Open session in Chat (review live progress or approvals)"
    } else {
        "Inspect session transcript in Chat"
    };
    let delete_title = if has_active {
        "Stop active runs before deleting this session"
    } else {
        "Delete this chat session and all its runs"
    };
    let run_count = group.runs.len();
    let run_count_label = if run_count == 1 {
        "1 run".to_owned()
    } else {
        format!("{run_count} runs")
    };

    view! {
        <article class="hub-card hub-session-runs-card">
            <div class="hub-session-runs-head">
                <div class="hub-card-title-row">
                    <strong>{group.agent_name}</strong>
                    {role_badge.map(|(label, cls)| view! { <span class=cls>{label}</span> })}
                    {has_session.then(|| view! {
                        <span class="hub-badge mono" title=group.session_id.clone()>
                            {format!("session {short_sid}")}
                        </span>
                    })}
                    <span class="hub-badge">{run_count_label}</span>
                    {(group.active_count > 0).then(|| view! {
                        <span class="hub-badge warn">{format!("{} active", group.active_count)}</span>
                    })}
                    {(group.done_count > 0).then(|| view! {
                        <span class="hub-badge ok">{format!("{} done", group.done_count)}</span>
                    })}
                    {(group.problem_count > 0).then(|| view! {
                        <span class="hub-badge error">{format!("{} failed/stopped", group.problem_count)}</span>
                    })}
                    {group.total_cost_usd.map(|c| view! {
                        <span class="hub-muted">{format!("${c:.4}")}</span>
                    })}
                </div>
                {has_session.then(|| view! {
                    <div class="hub-session-runs-actions">
                        <button
                            type="button"
                            class="btn small primary"
                            title=inspect_title
                            on:click=move |_| {
                                store.update(|s| open_hub_session(s, sid_open.clone()));
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_fetch_session_events(sid_open.clone(), None);
                                }
                            }
                        >
                            "Inspect session"
                        </button>
                        <button
                            type="button"
                            class="btn small danger"
                            disabled=has_active
                            title=delete_title
                            on:click=move |_| {
                                let id = sid_del.clone();
                                let label = del_label.clone();
                                store.update(move |s| {
                                    open_hub_confirm(
                                        s,
                                        HubConfirmAction::DeleteThread { id, label },
                                    );
                                });
                            }
                        >
                            "Delete session"
                        </button>
                    </div>
                })}
            </div>
            <div class="hub-session-runs-list">
                {group
                    .runs
                    .into_iter()
                    .map(|run| render_run_row(store, run, form_key))
                    .collect_view()}
            </div>
        </article>
    }
}

fn render_run_row(
    store: StoreHandle,
    run: HubRunDto,
    form_key: Option<&RunFormKey>,
) -> impl IntoView {
    let rid_stop = run.id.clone();
    let rid_amend = run.id.clone();
    let rid_cont = run.id.clone();
    let rid_clear = run.id.clone();
    let rid_amend_form = run.id.clone();
    let rid_cont_form = run.id.clone();
    let short_rid = if run.id.len() > 8 {
        run.id[..8].to_owned()
    } else {
        run.id.clone()
    };

    let is_active = matches!(
        run.state,
        HubRunState::Queued | HubRunState::Running | HubRunState::Parked
    );
    let can_amend = run.state == HubRunState::Running;
    let can_continue = matches!(
        run.state,
        HubRunState::Failed | HubRunState::Cancelled | HubRunState::Interrupted
    );
    let is_terminal = run.state == HubRunState::Done || can_continue;
    let amending_here = matches!(form_key, Some(RunFormKey::Amend(id)) if id == &run.id);
    let continuing_here = matches!(form_key, Some(RunFormKey::Continue(id)) if id == &run.id);

    let origin_label = match run.origin {
        HubRunOrigin::Manual => "manual",
        HubRunOrigin::Schedule => "schedule",
        HubRunOrigin::Webhook => "webhook",
        HubRunOrigin::Chain => "chain",
    };
    let parked = run.parked_reason.map(|r| match r {
        HubParkedReason::Approval => "approval",
        HubParkedReason::Question => "question",
        HubParkedReason::Env => "env",
    });

    view! {
        <div class="hub-session-run-row">
            <div class="hub-session-run-top">
                <div class="hub-card-title-row">
                    <span class="hub-badge">{origin_label}</span>
                    <span
                        class="hub-badge"
                        class:ok=run.state == HubRunState::Done || run.state == HubRunState::Running
                        class:warn=run.state == HubRunState::Parked || run.state == HubRunState::Queued
                        class:error=run.state == HubRunState::Failed || run.state == HubRunState::Interrupted
                    >
                        {hub_run_state_label(run.state)}
                    </span>
                    {parked.map(|p| view! { <span class="hub-badge warn">{format!("parked: {p}")}</span> })}
                    <span class="hub-muted mono" title=run.id>{format!("#{short_rid}")}</span>
                    {run.est_cost_usd.map(|c| view! {
                        <span class="hub-muted">{format!("${c:.4}")}</span>
                    })}
                </div>
                <div class="hub-session-run-actions">
                    {can_amend.then(|| view! {
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| store.update(|s| {
                                s.hub.run_prompt_form = Some(HubRunPromptForm::Amend {
                                    run_id: rid_amend.clone(),
                                    steer: TextBuffer::new(""),
                                    approval_mode: String::new(),
                                });
                            })
                        >
                            "Amend"
                        </button>
                    })}
                    {is_active.then(|| view! {
                        <button
                            type="button"
                            class="btn small danger"
                            on:click=move |_| {
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_stop_run(rid_stop.clone());
                                }
                            }
                        >
                            "Stop"
                        </button>
                    })}
                    {can_continue.then(|| view! {
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| store.update(|s| {
                                s.hub.run_prompt_form = Some(HubRunPromptForm::Continue {
                                    run_id: rid_cont.clone(),
                                    prompt: TextBuffer::new(""),
                                });
                            })
                        >
                            "Continue"
                        </button>
                    })}
                    {is_terminal.then(|| view! {
                        <button
                            type="button"
                            class="btn small"
                            title="Clear this run entry without deleting the chat session"
                            on:click=move |_| {
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_delete_run(rid_clear.clone());
                                }
                            }
                        >
                            "Clear"
                        </button>
                    })}
                </div>
            </div>
            <p class="hub-card-desc">{run.prompt}</p>
            {run.error.map(|e| view! { <div class="hub-entry error">{e}</div> })}
            {amending_here.then(|| render_inline_amend_form(store, rid_amend_form))}
            {continuing_here.then(|| render_inline_continue_form(store, rid_cont_form))}
        </div>
    }
}

fn render_inline_amend_form(store: StoreHandle, run_id: String) -> impl IntoView {
    let steer_memo = Memo::new(move |_| {
        store.with(|s| match &s.hub.run_prompt_form {
            Some(HubRunPromptForm::Amend { steer, .. }) => steer.text.clone(),
            _ => String::new(),
        })
    });
    let mode_memo = Memo::new(move |_| {
        store.with(|s| match &s.hub.run_prompt_form {
            Some(HubRunPromptForm::Amend { approval_mode, .. }) => approval_mode.clone(),
            _ => String::new(),
        })
    });
    let submit = {
        let run_id = run_id.clone();
        move || {
            let (steer_val, mode_val) = store.with(|s| match &s.hub.run_prompt_form {
                Some(HubRunPromptForm::Amend {
                    steer,
                    approval_mode,
                    ..
                }) => (steer.text.trim().to_owned(), approval_mode.clone()),
                _ => (String::new(), String::new()),
            });
            if steer_val.is_empty() && mode_val.is_empty() {
                return;
            }
            if let Some(transport) = crate::transport::current() {
                transport.hub_amend_run(
                    run_id.clone(),
                    AmendRunRequest {
                        steer: (!steer_val.is_empty()).then_some(steer_val),
                        approval_mode: (!mode_val.is_empty()).then_some(mode_val),
                        max_session_tokens: None,
                        max_cost_usd: None,
                    },
                );
            }
        }
    };
    let submit_enter = submit.clone();
    let submit_btn = submit;

    view! {
        <div class="hub-inline-form">
            <h4>{format!("Amend run {run_id}")}</h4>
            <label class="hub-label">"Steering instruction"</label>
            <textarea
                class="input multiline"
                rows="2"
                prop:value=move || steer_memo.get()
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        if let Some(HubRunPromptForm::Amend { steer, .. }) = &mut s.hub.run_prompt_form {
                            steer.replace_text(v);
                        }
                    });
                }
                on:keydown=move |ev| {
                    if is_submit_key(&ev) {
                        ev.prevent_default();
                        submit_enter();
                    } else if ev.key() == "Escape" {
                        ev.prevent_default();
                        ev.stop_propagation();
                        store.update(|s| s.hub.run_prompt_form = None);
                    }
                }
            ></textarea>
            <label class="hub-label">"Approval mode"</label>
            <select
                class="input"
                on:change=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        if let Some(HubRunPromptForm::Amend { approval_mode, .. }) = &mut s.hub.run_prompt_form {
                            *approval_mode = v;
                        }
                    });
                }
            >
                <option value="" prop:selected=move || mode_memo.get().is_empty()>"Unchanged"</option>
                <option value="ask" prop:selected=move || mode_memo.get() == "ask">"ask"</option>
                <option value="auto" prop:selected=move || mode_memo.get() == "auto">"auto"</option>
                <option value="plan" prop:selected=move || mode_memo.get() == "plan">"plan"</option>
            </select>
            <div class="hub-form-actions">
                <button
                    type="button"
                    class="btn small primary"
                    disabled=move || steer_memo.get().trim().is_empty() && mode_memo.get().is_empty()
                    on:click=move |_| submit_btn()
                >
                    "Apply"
                </button>
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| store.update(|s| s.hub.run_prompt_form = None)
                >
                    "Cancel"
                </button>
            </div>
        </div>
    }
}

fn render_inline_continue_form(store: StoreHandle, run_id: String) -> impl IntoView {
    let prompt_memo = Memo::new(move |_| {
        store.with(|s| match &s.hub.run_prompt_form {
            Some(HubRunPromptForm::Continue { prompt, .. }) => prompt.text.clone(),
            _ => String::new(),
        })
    });
    let inspected_sig = RwSignal::new(false);
    let note_sig = RwSignal::new(String::new());
    let submit = {
        let run_id = run_id.clone();
        move || {
            let text = store.with(|s| match &s.hub.run_prompt_form {
                Some(HubRunPromptForm::Continue { prompt, .. }) => prompt.text.trim().to_owned(),
                _ => String::new(),
            });
            let inspected = inspected_sig.get_untracked();
            let note = note_sig.get_untracked().trim().to_owned();
            if text.is_empty() || (inspected && note.is_empty()) {
                return;
            }
            if let Some(transport) = crate::transport::current() {
                transport.hub_continue_run(
                    run_id.clone(),
                    ContinueRunRequest {
                        prompt: text,
                        inspected,
                        inspection_note: inspected.then_some(note),
                    },
                );
            }
        }
    };
    let submit_enter = submit.clone();
    let submit_btn = submit;

    view! {
        <div class="hub-inline-form">
            <h4>{format!("Continue run {run_id}")}</h4>
            <textarea
                class="input multiline"
                rows="2"
                placeholder="Follow-up prompt..."
                prop:value=move || prompt_memo.get()
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        if let Some(HubRunPromptForm::Continue { prompt, .. }) = &mut s.hub.run_prompt_form {
                            prompt.replace_text(v);
                        }
                    });
                }
                on:keydown=move |ev| {
                    if is_submit_key(&ev) {
                        ev.prevent_default();
                        submit_enter();
                    } else if ev.key() == "Escape" {
                        ev.prevent_default();
                        ev.stop_propagation();
                        store.update(|s| s.hub.run_prompt_form = None);
                    }
                }
            ></textarea>
            <label class="hub-checkbox-label">
                <input
                    type="checkbox"
                    prop:checked=move || inspected_sig.get()
                    on:change=move |ev| inspected_sig.set(event_target_checked(&ev))
                />
                <span>"I verified side effects from any mutating or external tool calls"</span>
            </label>
            {move || inspected_sig.get().then(|| view! {
                <input
                    type="text"
                    class="input"
                    placeholder="Inspection note (required when verified)..."
                    prop:value=move || note_sig.get()
                    on:input=move |ev| note_sig.set(event_target_value(&ev))
                />
            })}
            <div class="hub-form-actions">
                <button
                    type="button"
                    class="btn small primary"
                    disabled=move || {
                        prompt_memo.get().trim().is_empty()
                            || (inspected_sig.get() && note_sig.get().trim().is_empty())
                    }
                    on:click=move |_| submit_btn()
                >
                    "Continue"
                </button>
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| store.update(|s| s.hub.run_prompt_form = None)
                >
                    "Cancel"
                </button>
            </div>
        </div>
    }
}
