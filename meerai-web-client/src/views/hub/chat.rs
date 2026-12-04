use leptos::prelude::*;
use meerai_web_protocol::SessionStatus;

use crate::state::{
    HubCommandOutcome, HubRunPromptForm, cancel_hub_queued_edit, commit_hub_queued_edit,
    current_session_is_orchestrator, cycle_hub_approval_mode, cycle_hub_effort,
    cycle_hub_temperature, dispatch_hub_command, hub_approval_mode_label, hub_effort_label,
    hub_queued_runs, hub_temperature_label, open_hub_model_input, open_hub_queued_edit,
    remove_hub_queued, selected_orchestrator_id, steer_hub_queued, steer_oldest_hub_queued,
};
use crate::store::StoreHandle;
use crate::views::composer_controls as controls;
use crate::views::icons::IconClose;
use crate::views::transcript::{TranscriptScroll, render_hub_transcript, render_streaming};

use super::inline_inbox::{HubChatRequestsPanel, inbox_cards};

#[component]
fn HubQueueStrip(store: StoreHandle) -> impl IntoView {
    let queue_memo = Memo::new(move |_| {
        store.with(|s| {
            let sid = s.hub.session.session_id.clone().unwrap_or_default();
            let items: Vec<(String, String)> = hub_queued_runs(&s.hub, &sid)
                .into_iter()
                .map(|run| (run.id, run.prompt))
                .collect();
            let editing = match &s.hub.run_prompt_form {
                Some(HubRunPromptForm::EditQueued { run_id, .. }) => Some(run_id.clone()),
                _ => None,
            };
            (items, editing)
        })
    });

    view! {
        <Show when=move || !queue_memo.get().0.is_empty()>
            <div class="queue-strip" role="list" aria-label="Queued prompts">
                {move || {
                    let (items, editing) = queue_memo.get();
                    items
                        .into_iter()
                        .map(|(run_id, prompt)| {
                            if editing.as_deref() == Some(run_id.as_str()) {
                                return render_queue_edit(store, run_id).into_any();
                            }
                            let rid_steer = run_id.clone();
                            let rid_edit = run_id.clone();
                            let rid_remove = run_id;
                            view! {
                                <div class="queue-row" role="listitem">
                                    <button
                                        type="button"
                                        class="queue-item"
                                        title="Steer this prompt into the running turn now (Alt+G)"
                                        on:click=move |_| store.update(|s| steer_hub_queued(s, &rid_steer))
                                    >
                                        <span class="queue-text">{crate::views::app::truncate(&prompt, 96)}</span>
                                    </button>
                                    <div class="queue-actions">
                                        <button
                                            type="button"
                                            class="queue-act"
                                            title="Edit this queued prompt"
                                            on:click=move |_| store.update(|s| open_hub_queued_edit(s, &rid_edit))
                                        >"Edit"</button>
                                        <button
                                            type="button"
                                            class="queue-act"
                                            title="Remove from queue"
                                            aria-label="Remove from queue"
                                            on:click=move |_| store.update(|s| remove_hub_queued(s, &rid_remove))
                                        ><IconClose /></button>
                                    </div>
                                </div>
                            }
                            .into_any()
                        })
                        .collect_view()
                }}
            </div>
        </Show>
    }
}

fn render_queue_edit(store: StoreHandle, run_id: String) -> impl IntoView {
    let prompt_val = store.with(|s| match &s.hub.run_prompt_form {
        Some(HubRunPromptForm::EditQueued { prompt, .. }) => prompt.text.clone(),
        _ => String::new(),
    });
    view! {
        <div class="hub-inline-form" role="listitem" data-run-id=run_id>
            <textarea
                class="input multiline"
                rows="2"
                aria-label="Edit queued message"
                prop:value=prompt_val
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        if let Some(HubRunPromptForm::EditQueued { prompt, .. }) = &mut s.hub.run_prompt_form {
                            prompt.replace_text(v);
                        }
                    });
                }
                on:keydown=move |ev| {
                    if controls::is_submit_key(&ev) {
                        ev.prevent_default();
                        store.update(commit_hub_queued_edit);
                    } else if ev.key() == "Escape" {
                        ev.prevent_default();
                        ev.stop_propagation();
                        store.update(cancel_hub_queued_edit);
                    }
                }
            ></textarea>
            <div class="hub-form-actions">
                <button
                    type="button"
                    class="btn small primary"
                    on:click=move |_| store.update(commit_hub_queued_edit)
                >"Save"</button>
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| store.update(cancel_hub_queued_edit)
                >"Cancel"</button>
            </div>
        </div>
    }
}

#[component]
pub fn HubChatView(store: StoreHandle) -> impl IntoView {
    let chat_memo = Memo::new(move |_| {
        store.with(|s| {
            let orch_id = selected_orchestrator_id(&s.hub);
            let active_agent_id = s
                .hub
                .session
                .session_id
                .as_deref()
                .and_then(|sid| {
                    s.hub
                        .session
                        .threads
                        .iter()
                        .find(|t| t.session_id == sid)
                        .map(|t| t.agent_id.clone())
                        .or_else(|| {
                            s.hub
                                .runs
                                .iter()
                                .find(|r| r.session_id == sid)
                                .map(|r| r.agent_id.clone())
                        })
                })
                .or_else(|| orch_id.clone());
            let agent_name = active_agent_id
                .as_ref()
                .and_then(|id| s.hub.agents.iter().find(|a| &a.id == id))
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "Orchestrator".to_owned());
            (
                s.hub.selected_workspace.clone(),
                orch_id,
                agent_name,
                s.hub.session.session_id.clone(),
                s.hub.session.events.clone(),
                s.hub.session.sending,
                s.hub.session.version,
                hub_effort_label(s.hub.session.effort),
                hub_temperature_label(s.hub.session.effort, s.hub.session.temperature),
            )
        })
    });

    view! {
        <div class="hub-chat">
            {move || {
                let (
                    ws,
                    orch_id,
                    agent_name,
                    session_id,
                    events,
                    sending,
                    _ver,
                    effort_badge,
                    temperature_badge,
                ) = chat_memo.get();
                let Some(_ws) = ws else {
                    return view! {
                        <div class="hub-empty">
                            "Register or select a workspace in the left rail to start chatting with its Hub orchestrator."
                        </div>
                    }.into_any();
                };

                let draft = Memo::new(move |_| store.with(|s| s.hub.session.draft.text.clone()));
                let current_sid = session_id.clone().unwrap_or_default();
                let stop_sid = session_id.clone();
                let sid_for_inbox = session_id.clone();
                let sid_for_load_earlier = session_id.clone();
                let orch_for_send = orch_id.clone();
                let sid_for_send = session_id.clone();
                let sid_for_submit = session_id.clone();
                let orch_for_submit = orch_id.clone();
                let has_thread = session_id.is_some();
                let has_target = has_thread || orch_id.is_some();
                let is_orch = store.with(current_session_is_orchestrator);
                let (mode, model_text, model_tooltip) = store.with(|s| {
                    let mode = s.hub.session.approval_mode;
                    let provider = s.hub.session.provider.clone();
                    let model = s.hub.session.model.clone();
                    let text = match (provider.is_empty(), model.is_empty()) {
                        (true, true) => "No model".to_owned(),
                        (false, true) => format!("{provider}/default"),
                        (true, false) => model,
                        (false, false) => format!("{provider}/{model}"),
                    };
                    let tooltip = if s.hub.session.session_id.is_some() {
                        "Switch the model for this Hub thread".to_owned()
                    } else {
                        "Set the default model for this workspace".to_owned()
                    };
                    (mode, text, tooltip)
                });

                let status = events.as_ref().map(|e| e.status);
                let status_label = status.map(crate::views::status_label).unwrap_or("no thread yet");
                let entries = events.as_ref().map(|e| e.entries.clone()).unwrap_or_default();
                let has_more = events.as_ref().is_some_and(|e| e.has_more);
                let next_before = events.as_ref().and_then(|e| e.next_before);
                let running = events
                    .as_ref()
                    .is_some_and(|e| e.status != SessionStatus::Idle);
                let streaming_text = events.as_ref().map(|e| e.streaming_text.clone()).unwrap_or_default();
                let streaming_reasoning = events.as_ref().map(|e| e.streaming_reasoning.clone()).unwrap_or_default();
                let empty_msg = if is_orch {
                    "Send an objective below to run the Hub orchestrator for this workspace.".to_owned()
                } else {
                    format!("Send a message below to run {agent_name}.")
                };
                let composer_aria_label = if is_orch {
                    "Message the Hub orchestrator".to_owned()
                } else {
                    format!("Message {agent_name}")
                };
                let composer_placeholder = if !has_target {
                    "Configure an orchestrator to start.".to_owned()
                } else if running {
                    if is_orch {
                        "The orchestrator is working… Enter queues your message, Stop cancels.".to_owned()
                    } else {
                        format!("{agent_name} is working… Enter queues your message, Stop cancels.")
                    }
                } else if is_orch {
                    "Message the Hub orchestrator… (Enter sends, Shift+Enter newline)".to_owned()
                } else {
                    format!("Message {agent_name}… (Enter sends, Shift+Enter newline)")
                };

                view! {
                    <>
                        <div class="hub-chat-main">
                            <div class="hub-chat-bar">
                                <div class="hub-chat-meta">
                                    <strong>{agent_name}</strong>
                                    <span class="hub-badge">{status_label}</span>
                                    {(!current_sid.is_empty()).then(|| {
                                        let sid_for_copy = current_sid.clone();
                                        view! {
                                            <button
                                                type="button"
                                                class="hub-sid"
                                                title=format!("Thread id: {current_sid} — click to copy")
                                                on:click=move |_| {
                                                    crate::store::copy_text(sid_for_copy.clone());
                                                    store.update(|s| crate::state::set_status_notice(s, "Copied thread id"));
                                                }
                                            >
                                                "id"
                                            </button>
                                        }
                                    })}
                                </div>
                            </div>

                            <TranscriptScroll store=store id="hub-messages">
                                {has_more.then(|| {
                                    let sid = sid_for_load_earlier.clone().unwrap_or_default();
                                    view! {
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_fetch_session_events(sid.clone(), next_before);
                                                }
                                            }
                                        >
                                            "Load earlier messages"
                                        </button>
                                    }
                                })}

                                {if entries.is_empty() && streaming_text.is_empty() && streaming_reasoning.is_empty() {
                                    view! {
                                        <div class="hub-empty">
                                            {empty_msg}
                                        </div>
                                    }.into_any()
                                } else {
                                    render_hub_transcript(store, &entries)
                                }}

                                {move || inbox_cards(store, sid_for_inbox.clone())}
                                {(!streaming_text.is_empty() || !streaming_reasoning.is_empty() || status == Some(SessionStatus::Running))
                                    .then(|| render_streaming(&streaming_text, &streaming_reasoning, None, true))}
                            </TranscriptScroll>

                            <div class="composer">
                                <div class="composer-shell conversation-column">
                                    <HubQueueStrip store=store />
                                    <form
                                        class="composer-card"
                                        class:busy=running
                                        aria-label="Hub composer"
                                        on:submit=move |ev: leptos::ev::SubmitEvent| {
                                            ev.prevent_default();
                                            send_chat(store, sid_for_submit.clone(), orch_for_submit.clone());
                                        }
                                    >
                                        <textarea
                                            id="composer"
                                            class="composer-input"
                                            rows="2"
                                            aria-label=composer_aria_label
                                            placeholder=composer_placeholder
                                            prop:value=move || draft.get()
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                store.update(|s| s.hub.session.draft.replace_text(v));
                                            }
                                            on:keydown=move |ev| {
                                                if ev.alt_key() && !ev.ctrl_key() && !ev.meta_key() && !ev.shift_key() && ev.code() == "KeyG" {
                                                    ev.prevent_default();
                                                    store.update(steer_oldest_hub_queued);
                                                    return;
                                                }
                                                if controls::is_submit_key(&ev) {
                                                    ev.prevent_default();
                                                    send_chat(store, sid_for_send.clone(), orch_for_send.clone());
                                                }
                                            }
                                        ></textarea>
                                        <div class="composer-toolbar">
                                            <div class="composer-toolbar-left">
                                                {controls::tool(model_text, model_tooltip, "composer-tool", false,
                                                    move |_| store.update(open_hub_model_input))}
                                                {controls::tool(effort_badge, "Reasoning effort — click to cycle",
                                                    "composer-tool effort", !has_target,
                                                    move |_| store.update(cycle_hub_effort))}
                                                {controls::tool(temperature_badge, "Temperature — click to cycle",
                                                    "composer-tool temperature", !has_target,
                                                    move |_| store.update(cycle_hub_temperature))}
                                                {if is_orch {
                                                    view! {
                                                        <span
                                                            class="composer-tool mode auto hub-badge-inline-fixed"
                                                            title="Orchestrator approval mode is fixed to Auto"
                                                        >
                                                            "auto (fixed)"
                                                        </span>
                                                    }.into_any()
                                                } else {
                                                    controls::tool(hub_approval_mode_label(mode), "Approval mode — click to cycle",
                                                        format!("composer-tool mode {}", hub_approval_mode_label(mode)), !has_thread,
                                                        move |_| store.update(cycle_hub_approval_mode)).into_any()
                                                }}
                                            </div>
                                            <div class="composer-toolbar-right">
                                                {running.then(|| controls::stop(status_label, "Stop the running turn",
                                                    matches!(status, Some(SessionStatus::WaitingApproval | SessionStatus::WaitingQuestion)),
                                                    move |_| {
                                                        if let (Some(sid), Some(t)) = (stop_sid.clone(), crate::transport::current()) {
                                                            t.hub_cancel_thread(sid);
                                                        }
                                                    }))}
                                                {move || controls::submit(has_target && !sending && !draft.get().trim().is_empty(), false)}
                                            </div>
                                        </div>
                                    </form>
                                    {controls::hints(false)}
                                </div>
                            </div>
                        </div>
                        <HubChatRequestsPanel store=store />
                    </>
                }.into_any()
            }}
        </div>
    }
}

fn send_chat(store: StoreHandle, session_id: Option<String>, orch_id: Option<String>) {
    let (sending, prompt) = store.with(|s| {
        (
            s.hub.session.sending,
            s.hub.session.draft.text.trim().to_owned(),
        )
    });
    if sending || (session_id.is_none() && orch_id.is_none()) || prompt.is_empty() {
        return;
    }
    let mut handled = HubCommandOutcome::NotACommand;
    store.update(|state| {
        handled = dispatch_hub_command(state, &prompt);
    });
    if handled == HubCommandOutcome::Handled {
        store.update(|s| s.hub.session.draft.replace_text(String::new()));
        return;
    }
    let Some(transport) = crate::transport::current() else {
        return;
    };
    let pending_new_thread = store.with(|s| s.hub.session.pending_new_thread);
    store.update(|s| {
        if let Some(ws) = s.hub.selected_workspace.clone() {
            s.hub.prompted_resume_workspaces.insert(ws);
        }
        s.hub.session.sending = true;
        s.hub.session.pending_new_thread = false;
        s.hub.session.draft.replace_text(String::new());
    });
    store.effect(crate::text::UiEffect::ScrollToBottom(
        "hub-messages".to_owned(),
    ));
    if let Some(oid) = orch_id.clone()
        && (session_id.is_none() || pending_new_thread)
    {
        transport.hub_run_agent_new_thread(oid, prompt);
        return;
    }
    if let Some(sid) = session_id {
        transport.hub_submit_prompt(sid, prompt);
    } else if let Some(oid) = orch_id {
        transport.hub_run_agent(oid, prompt, true);
    } else {
        store.update(|s| {
            s.hub.session.sending = false;
            s.hub.error = Some("No orchestrator configured for this workspace".to_owned());
        });
    }
}
