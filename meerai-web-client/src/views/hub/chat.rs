use leptos::prelude::*;
use meerai_web_protocol::SessionStatus;

use crate::markdown::render_markdown;
use crate::state::{
    HubCommandOutcome, HubConfirmAction, cycle_hub_approval_mode, dispatch_hub_command,
    hub_approval_mode_label, open_hub_model_input, open_hub_session, selected_orchestrator_id,
};
use crate::store::StoreHandle;
use crate::views::icons::IconSend;
use crate::views::transcript::render_hub_transcript;

use super::inline_inbox::inbox_cards;

#[component]
pub fn HubChatView(store: StoreHandle) -> impl IntoView {
    let chat_memo = Memo::new(move |_| {
        store.with(|s| {
            let orch_id = selected_orchestrator_id(&s.hub);
            let orch_name = orch_id
                .as_ref()
                .and_then(|id| s.hub.agents.iter().find(|a| &a.id == id))
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "Orchestrator".to_owned());
            (
                s.hub.selected_workspace.clone(),
                orch_id,
                orch_name,
                s.hub.session.session_id.clone(),
                s.hub.session.threads.clone(),
                s.hub.session.events.clone(),
                s.hub.session.sending,
                s.hub.session.version,
                s.hub.session.effort,
                s.hub.session.temperature,
            )
        })
    });

    view! {
        <div class="hub-chat">
            {move || {
                let (ws, orch_id, orch_name, session_id, threads, events, sending, _ver, _effort, _temperature) =
                    chat_memo.get();
                let Some(_ws) = ws else {
                    return view! {
                        <div class="hub-empty">
                            "Register or select a workspace in the left rail to start chatting with its Hub orchestrator."
                        </div>
                    }.into_any();
                };

                let draft_val = store.with(|s| s.hub.session.draft.text.clone());
                let current_sid = session_id.clone().unwrap_or_default();
                let sid_for_load_earlier = session_id.clone();
                let orch_for_send = orch_id.clone();
                let sid_for_send = session_id.clone();
                let sid_for_submit = session_id.clone();
                let orch_for_submit = orch_id.clone();
                let has_thread = session_id.is_some();
                let confirm = store.with(|s| s.hub.confirm.clone());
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
                        "Open a Hub thread to choose a model".to_owned()
                    };
                    (mode, text, tooltip)
                });

                let status_label = events.as_ref().map(|e| match e.status {
                    SessionStatus::Idle => "idle",
                    SessionStatus::Running => "running",
                    SessionStatus::WaitingApproval => "waiting approval",
                    SessionStatus::WaitingQuestion => "waiting question",
                }).unwrap_or("no thread yet");

                let entries = events.as_ref().map(|e| e.entries.clone()).unwrap_or_default();
                let has_more = events.as_ref().is_some_and(|e| e.has_more);
                let next_before = events.as_ref().and_then(|e| e.next_before);
                let running = events
                    .as_ref()
                    .is_some_and(|e| e.status != SessionStatus::Idle);
                let streaming_text = events.as_ref().map(|e| e.streaming_text.clone()).unwrap_or_default();
                let streaming_reasoning = events.as_ref().map(|e| e.streaming_reasoning.clone()).unwrap_or_default();

                view! {
                    <>
                        <div class="hub-chat-bar">
                            <div class="hub-chat-meta">
                                <strong>{orch_name}</strong>
                                {threads
                                    .iter()
                                    .position(|t| t.session_id == current_sid)
                                    .map(|idx| {
                                        let title = threads
                                            .get(idx)
                                            .and_then(|t| t.title.clone())
                                            .unwrap_or_else(|| format!("Session {}", idx + 1));
                                        view! {
                                            <span class="hub-thread-title">{title}</span>
                                            <span class="hub-thread-key">{format!("#{}", idx + 1)}</span>
                                        }
                                    })}
                                <span class="hub-badge">{status_label}</span>
                                {(!threads.is_empty()).then(|| view! {
                                    <span class="hub-muted">{thread_count_label(threads.len())}</span>
                                })}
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
                            <div class="hub-chat-controls">
                                {(!threads.is_empty()).then(|| view! {
                                    <select
                                        class="input small-select"
                                        aria-label="Orchestrator thread"
                                        title="Switch between this orchestrator's Hub threads"
                                        on:change=move |ev| {
                                            let sid = event_target_value(&ev);
                                            if !sid.is_empty() {
                                                store.update(|s| open_hub_session(s, sid.clone()));
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_fetch_session_events(sid, None);
                                                }
                                            }
                                        }
                                    >
                                        {threads.iter().enumerate().map(|(idx, t)| {
                                            let tid = t.session_id.clone();
                                            let label = thread_option_label(t.title.as_deref(), idx);
                                            let selected = current_sid == tid;
                                            view! {
                                                <option value=tid prop:selected=selected>{label}</option>
                                            }
                                        }).collect_view()}
                                    </select>
                                })}
                            </div>
                        </div>

                        {match confirm {
                            Some(HubConfirmAction::DeleteThread { id, label }) => Some(view! {
                                <div class="hub-confirm">
                                    <span>{format!("Delete thread '{label}'? The transcript is removed from disk.")}</span>
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        on:click=move |_| {
                                            if let Some(transport) = crate::transport::current() {
                                                transport.hub_delete_thread(id.clone());
                                            }
                                            store.update(|s| s.hub.confirm = None);
                                        }
                                    >
                                        "Confirm delete"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn small"
                                        on:click=move |_| store.update(|s| s.hub.confirm = None)
                                    >
                                        "Cancel"
                                    </button>
                                </div>
                            }),
                            _ => None,
                        }}

                        <div class="hub-chat-transcript">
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
                                        "Send an objective below to run the Hub orchestrator for this workspace."
                                    </div>
                                }.into_any()
                            } else {
                                render_hub_transcript(store, &entries)
                            }}

                            {inbox_cards(store, (!current_sid.is_empty()).then(|| current_sid.clone()))}
                            {(!streaming_reasoning.is_empty()).then(|| view! {
                                <div class="reasoning" class:expanded=true>
                                    <div class="reasoning-head" aria-expanded="true">
                                        <span class="disclosure-caret" class:expanded=true>
                                            <crate::views::icons::IconChevronRight />
                                        </span>
                                        <span class="reasoning-label">"Thinking"</span>
                                        <span class="reasoning-meta">"streaming"</span>
                                    </div>
                                    <pre class="reasoning-body">{streaming_reasoning.clone()}</pre>
                                </div>
                            })}
                            {(!streaming_text.is_empty()).then(|| view! {
                                <div class="assistant streaming">
                                    {render_markdown(&streaming_text)}
                                </div>
                            })}
                        </div>

                        <div class="composer">
                            <div class="composer-shell conversation-column">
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
                                        aria-label="Message the Hub orchestrator"
                                        placeholder=move || if !has_thread {
                                            "Select a workspace and a thread to start."
                                        } else if running {
                                            "The orchestrator is working… press Stop to cancel."
                                        } else {
                                            "Message the Hub orchestrator… (Enter sends, Shift+Enter newline)"
                                        }
                                        prop:value=draft_val
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| s.hub.session.draft.replace_text(v));
                                        }
                                        on:keydown=move |ev| {
                                            if ev.key() == "Enter"
                                                && !ev.shift_key()
                                                && !ev.alt_key()
                                                && !ev.ctrl_key()
                                                && !ev.meta_key()
                                                && !ev.is_composing()
                                            {
                                                ev.prevent_default();
                                                send_chat(store, sid_for_send.clone(), orch_for_send.clone());
                                            }
                                        }
                                    ></textarea>
                                    <div class="composer-toolbar">
                                        <div class="composer-toolbar-left">
                                            <button
                                                type="button"
                                                class="composer-tool"
                                                disabled=!has_thread
                                                title=model_tooltip
                                                on:click=move |_| store.update(open_hub_model_input)
                                            >
                                                <span class="composer-tool-text">{model_text}</span>
                                            </button>

                                            <button
                                                type="button"
                                                class=format!("composer-tool mode {}", hub_approval_mode_label(mode))
                                                disabled=!has_thread
                                                title="Approval mode — click to cycle"
                                                on:click=move |_| store.update(cycle_hub_approval_mode)
                                            >
                                                <span class="composer-tool-text">{hub_approval_mode_label(mode)}</span>
                                            </button>
                                        </div>
                                        <div class="composer-toolbar-right">
                                            {running.then(|| {
                                                let sid_stop = session_id.clone();
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="composer-status"
                                                        title="Stop the running turn"
                                                        aria-label="Stop the running turn"
                                                        on:click=move |_| {
                                                            if let (Some(sid), Some(t)) = (
                                                                sid_stop.clone(),
                                                                crate::transport::current(),
                                                            ) {
                                                                t.hub_cancel_thread(sid);
                                                            }
                                                        }
                                                    >
                                                        <span class="working-dots" aria-hidden="true">
                                                            <span></span><span></span><span></span>
                                                        </span>
                                                        <span class="composer-status-text">{status_label}</span>
                                                    </button>
                                                }
                                            })}
                                            <button
                                                type="submit"
                                                class="composer-action send"
                                                disabled=sending || !has_thread
                                                title="Send message (Enter)"
                                                aria-label="Send message"
                                            >
                                                <IconSend />
                                            </button>
                                        </div>
                                    </div>
                                </form>
                                <div class="composer-hint">
                                    <kbd>"/"</kbd>" commands"
                                    <span class="hint-sep">"·"</span>
                                    <kbd>"@"</kbd>" mentions"
                                    <span class="hint-sep">"·"</span>
                                    <kbd>"Shift+Enter"</kbd>" newline"
                                </div>
                            </div>
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

fn send_chat(store: StoreHandle, session_id: Option<String>, orch_id: Option<String>) {
    let prompt = store.with(|s| s.hub.session.draft.text.trim().to_owned());
    if prompt.is_empty() {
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
        s.hub.session.sending = true;
        s.hub.session.pending_new_thread = false;
        s.hub.session.draft.replace_text(String::new());
    });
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

fn thread_count_label(count: usize) -> String {
    if count == 1 {
        "1 thread".to_owned()
    } else {
        format!("{count} threads")
    }
}

fn thread_option_label(title: Option<&str>, index: usize) -> String {
    match title {
        Some(title) if !title.trim().is_empty() => format!("{} · {}", index + 1, title.trim()),
        _ => format!("New thread {}", index + 1),
    }
}
