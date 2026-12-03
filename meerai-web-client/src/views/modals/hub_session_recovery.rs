use super::*;
use meerai_web_protocol::hub::HubRunState;

use crate::state::{
    close_hub_session_recovery, hub_run_state_label, open_hub_session,
    start_new_hub_orchestrator_session,
};

#[component]
pub(super) fn HubSessionRecoveryModal(store: StoreHandle) -> impl IntoView {
    let modal_memo = Memo::new(move |_| {
        store.with(|s| match &s.modal {
            Some(ActiveModal::HubSessionRecovery(modal)) => Some(modal.clone()),
            _ => None,
        })
    });

    let title = move || match modal_memo.get().map(|m| m.run_state) {
        Some(HubRunState::Done) => "Resume previous orchestrator session?".to_owned(),
        Some(HubRunState::Failed) => "Last orchestrator session failed".to_owned(),
        Some(HubRunState::Cancelled) => "Last orchestrator session was cancelled".to_owned(),
        _ => "Last orchestrator session was interrupted".to_owned(),
    };

    let body = view! {
        {move || {
            let Some(modal) = modal_memo.get() else {
                return view! { <span></span> }.into_any();
            };
            let run_state = modal.run_state;
            let is_clean_done = run_state == HubRunState::Done;
            let session_id = modal.session_id.clone();
            let prompt_val = modal.continue_prompt.text.clone();
            let last_prompt = modal.last_prompt.clone();
            let error = modal.error.clone();
            let agent_name = modal.agent_name.clone();
            let sid_submit = session_id.clone();
            let badge_class = if is_clean_done {
                "hub-badge ok"
            } else {
                "hub-badge error"
            };
            let description = if is_clean_done {
                "The orchestrator is idle with an existing previous session. Choose whether to resume it, inspect it without sending a prompt, compact it, or start a new session."
            } else {
                "The orchestrator's last session did not finish cleanly and was not continued automatically. Choose whether to continue it, compact it, start a new session, or inspect it first."
            };
            let prompt_label = if is_clean_done {
                "Resume prompt"
            } else {
                "Continue prompt"
            };

            view! {
                <div class="hub-inline-form">
                    <div class="hub-picker-title-row">
                        <strong>{agent_name}</strong>
                        <span class=badge_class>{hub_run_state_label(run_state)}</span>
                        <span class="hub-badge mono">{session_id}</span>
                    </div>
                    <p class="hub-muted">{description}</p>
                    {error.map(|err| view! { <div class="hub-entry error">{err}</div> })}
                    {(!last_prompt.trim().is_empty()).then(|| view! {
                        <div class="hub-kv-item">
                            <span class="hub-kv-label">"Last prompt"</span>
                            <span class="hub-kv-value">{last_prompt}</span>
                        </div>
                    })}
                    <div>
                        <label class="hub-label" for="hub-recovery-prompt">{prompt_label}</label>
                        <textarea
                            id="hub-recovery-prompt"
                            class="input multiline"
                            rows="3"
                            placeholder="Instruction to continue this session..."
                            prop:value=prompt_val
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| {
                                    if let Some(ActiveModal::HubSessionRecovery(m)) = &mut s.modal {
                                        m.continue_prompt.replace_text(v);
                                    }
                                });
                            }
                            on:keydown=move |ev| {
                                if crate::views::composer_controls::is_submit_key(&ev) {
                                    ev.prevent_default();
                                    submit_continue(store, sid_submit.clone());
                                }
                            }
                        ></textarea>
                    </div>
                </div>
            }
            .into_any()
        }}
    }
    .into_any();

    let actions = view! {
        {move || {
            let Some(modal) = modal_memo.get() else {
                return view! { <span></span> }.into_any();
            };
            let sid_inspect = modal.session_id.clone();
            let sid_compact = modal.session_id.clone();
            let sid_continue = modal.session_id.clone();
            let can_continue = !modal.continue_prompt.text.trim().is_empty();
            let primary_cta = if modal.run_state == HubRunState::Done {
                "Resume session"
            } else {
                "Continue session"
            };

            view! {
                <>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| {
                            let sid = sid_inspect.clone();
                            store.update(|s| {
                                close_hub_session_recovery(s);
                                open_hub_session(s, sid.clone());
                            });
                            if let Some(t) = crate::transport::current() {
                                t.hub_fetch_session_events(sid, None);
                            }
                        }
                    >
                        "Inspect"
                    </button>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| store.update(start_new_hub_orchestrator_session)
                    >
                        "New session"
                    </button>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| {
                            let sid = sid_compact.clone();
                            store.update(|s| {
                                close_hub_session_recovery(s);
                                open_hub_session(s, sid.clone());
                                s.hub.notice = Some("Compacting this thread…".to_owned());
                            });
                            if let Some(t) = crate::transport::current() {
                                t.hub_fetch_session_events(sid.clone(), None);
                                t.hub_compact_session(sid, None);
                            }
                        }
                    >
                        "Compact session"
                    </button>
                    <button
                        type="button"
                        class="btn primary"
                        disabled=!can_continue
                        on:click=move |_| submit_continue(store, sid_continue.clone())
                    >
                        {primary_cta}
                    </button>
                </>
            }
            .into_any()
        }}
    }
    .into_any();

    shell_reactive(title, store, body, actions)
}

fn submit_continue(store: StoreHandle, session_id: String) {
    let prompt = store.with(|s| match &s.modal {
        Some(ActiveModal::HubSessionRecovery(m)) => m.continue_prompt.text.trim().to_owned(),
        _ => String::new(),
    });
    if prompt.is_empty() {
        return;
    }
    store.update(|s| {
        close_hub_session_recovery(s);
        open_hub_session(s, session_id.clone());
        s.hub.session.sending = true;
    });
    if let Some(t) = crate::transport::current() {
        t.hub_fetch_session_events(session_id.clone(), None);
        t.hub_submit_prompt(session_id, prompt);
    }
}
