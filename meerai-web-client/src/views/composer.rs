use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::{ApprovalModeDto, BackendKind, SessionStatus};

use crate::state::{
    CompletionKind, MentionCategory, RunKindDto, accept_completion, cycle_approval_mode,
    open_model_input, open_queued_edit, open_runs, remove_mention_token, remove_queued,
    reopen_pending_request, resolved_mention_chips, running_shell_count, running_subagent_count,
    steer_or_send_queued, submit_or_queue_composer, update_completion,
};
use crate::store::StoreHandle;

use super::app::mode_label;
use super::icons::{IconClose, IconSend};

#[derive(Clone, Default, PartialEq)]
struct ComposerView {
    has_session: bool,
    status: Option<SessionStatus>,
    active_tool: Option<String>,
    mode: ApprovalModeDto,
    model_text: String,
    model_tooltip: String,
    model_locked: bool,
    pending_label: Option<String>,
    modal_open: bool,
    completion_active: bool,
    queue: Vec<String>,
    chips: Vec<(MentionCategory, String, String)>,
}

impl ComposerView {
    fn waiting(&self) -> bool {
        matches!(
            self.status,
            Some(SessionStatus::WaitingApproval | SessionStatus::WaitingQuestion)
        )
    }

    fn activity_label(&self) -> String {
        if let Some(tool) = &self.active_tool {
            return format!("{} {tool}…", crate::state::activity_verb(tool));
        }
        match self.status {
            Some(SessionStatus::WaitingApproval) => "Waiting for approval…".to_owned(),
            Some(SessionStatus::WaitingQuestion) => "Waiting for answer…".to_owned(),
            _ => "Working…".to_owned(),
        }
    }
}

#[component]
pub fn Composer(store: StoreHandle) -> impl IntoView {
    Effect::new(move |_| {
        let text = store.with(|s| s.draft.text.clone());
        if let Some(window) = web_sys::window()
            && let Some(document) = window.document()
            && let Some(element) = document.get_element_by_id("composer")
            && let Ok(textarea) =
                wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlTextAreaElement>(element)
            && textarea.value() != text
        {
            textarea.set_value(&text);
        }
    });

    let composer_state = Memo::new(move |_| {
        store.with(|s| {
            let session = s.active_session();
            let (model_text, model_tooltip, model_locked) = match session {
                Some(session) => match &session.backend {
                    BackendKind::Acp { preset, .. } => (
                        format!("acp:{preset}"),
                        "ACP sessions manage their own model".to_owned(),
                        true,
                    ),
                    BackendKind::Native => (
                        session.model.clone(),
                        format!(
                            "{}/{} — switch model (Alt+L)",
                            session.provider, session.model
                        ),
                        false,
                    ),
                },
                None => (
                    "No model".to_owned(),
                    "Open a session to choose a model".to_owned(),
                    true,
                ),
            };
            let tab = s.active_tab();
            let pending_label = tab.and_then(|tab| {
                if let Some(req) = tab.pending_approvals.first() {
                    Some(format!("Approval needed: {}", req.title))
                } else if !tab.pending_questions.is_empty() {
                    Some("Question waiting for your answer".to_owned())
                } else {
                    None
                }
            });
            ComposerView {
                has_session: session.is_some(),
                status: session.map(|x| x.status),
                active_tool: session.and_then(|x| x.active_tool.clone()),
                mode: session.map(|x| x.approval_mode).unwrap_or_default(),
                model_text,
                model_tooltip,
                model_locked,
                pending_label,
                modal_open: s.modal.is_some(),
                completion_active: s.completion.active,
                queue: tab
                    .map(|tab| tab.pending_queue.iter().cloned().collect())
                    .unwrap_or_default(),
                chips: resolved_mention_chips(&s.draft.text, &s.host_info),
            }
        })
    });

    let can_send = Memo::new(move |_| store.with(|s| s.can_submit_composer()));
    let busy = Memo::new(move |_| store.with(|s| s.is_busy()));
    let run_counts =
        Memo::new(move |_| store.with(|s| (running_subagent_count(s), running_shell_count(s))));

    view! {
        <div class="composer">
            <div class="composer-shell conversation-column">
                <Show when=move || !composer_state.get().queue.is_empty()>
                    <div class="queue-strip" role="list" aria-label="Queued prompts">
                        {move || {
                            let items = composer_state.get().queue;
                            AnyView::from(Fragment::new(
                                items
                                    .into_iter()
                                    .enumerate()
                                    .map(|(index, prompt)| {
                                        view! {
                                            <div class="queue-row" role="listitem">
                                                <button
                                                    type="button"
                                                    class="queue-item"
                                                    title="Steer this prompt now (Alt+G)"
                                                    on:click=move |_| store.update(|s| steer_or_send_queued(s, index))
                                                >
                                                    <span class="queue-text">{super::app::truncate(&prompt, 96)}</span>
                                                </button>
                                                <div class="queue-actions">
                                                    <button
                                                        type="button"
                                                        class="queue-act"
                                                        title="Edit this queued prompt"
                                                        on:click=move |_| store.update(|s| open_queued_edit(s, index))
                                                    >"Edit"</button>
                                                    <button
                                                        type="button"
                                                        class="queue-act"
                                                        title="Remove from queue"
                                                        aria-label="Remove from queue"
                                                        on:click=move |_| store.update(|s| remove_queued(s, index))
                                                    ><IconClose /></button>
                                                </div>
                                            </div>
                                        }
                                        .into_any()
                                    })
                                    .collect(),
                            ))
                        }}
                    </div>
                </Show>
                {move || {
                    let v = composer_state.get();
                    if !v.modal_open && let Some(label) = v.pending_label {
                        view! {
                            <div class="pending-request-bar">
                                <span class="pending-request-text">{label}</span>
                                <button
                                    type="button"
                                    class="btn tiny warn-btn"
                                    on:click=move |_| store.update(reopen_pending_request)
                                >"Review"</button>
                            </div>
                        }
                        .into_any()
                    } else {
                        view! { <span></span> }.into_any()
                    }
                }}
                <Show when=move || composer_state.get().completion_active>
                    <CompletionPopup store=store />
                </Show>
                <form
                    class="composer-card"
                    class:busy=move || busy.get()
                    aria-label="Message composer"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        store.update(submit_or_queue_composer);
                    }
                >
                    <Show when=move || !composer_state.get().chips.is_empty()>
                        <div class="chips-strip">
                            {move || {
                                let chips = composer_state.get().chips;
                                AnyView::from(Fragment::new(
                                    chips
                                        .into_iter()
                                        .map(|(cat, id, raw_token)| {
                                            let cls = match cat {
                                                MentionCategory::Agent => "def-chip agent",
                                                MentionCategory::Skill => "def-chip skill",
                                                MentionCategory::File => "def-chip",
                                            };
                                            let prefix = match cat {
                                                MentionCategory::Agent => "agent",
                                                MentionCategory::Skill => "skill",
                                                MentionCategory::File => "file",
                                            };
                                            view! {
                                                <span class=cls>
                                                    <span class="def-chip-kind">{prefix}</span>
                                                    <span>{id}</span>
                                                    <button
                                                        type="button"
                                                        class="def-chip-remove"
                                                        title="Remove mention"
                                                        aria-label="Remove mention"
                                                        on:click=move |_| store.update(|s| {
                                                            let next = remove_mention_token(&s.draft.text, &raw_token);
                                                            s.draft.replace_text(next.clone());
                                                            if let Some(tab) = s.active_tab_mut() {
                                                                tab.draft_text = next;
                                                            }
                                                            update_completion(s);
                                                        })
                                                    ><IconClose /></button>
                                                </span>
                                            }
                                            .into_any()
                                        })
                                        .collect(),
                                ))
                            }}
                        </div>
                    </Show>
                    <textarea
                        id="composer"
                        class="composer-input"
                        rows="2"
                        aria-label="Message meerai"
                        placeholder=move || if !composer_state.get().has_session {
                            "Open a session or use + to start one."
                        } else if busy.get() {
                            "Type a follow-up to queue, or press Stop…"
                        } else {
                            "Message meerai… (/ commands, @ mentions, ! shell)"
                        }
                        on:input=move |ev| {
                            let value = event_target_value(&ev);
                            store.update(|s| {
                                s.draft.replace_text(value);
                                update_completion(s);
                            });
                        }
                        on:keydown=move |ev| {
                            crate::keymap::handle_composer_key(store, &ev);
                        }
                    ></textarea>
                    <div class="composer-toolbar">
                        <div class="composer-toolbar-left">
                            {move || {
                                let v = composer_state.get();
                                let mode = v.mode;
                                view! {
                                    <>
                                        <button
                                            type="button"
                                            class="composer-tool"
                                            disabled=v.model_locked
                                            title=v.model_tooltip
                                            on:click=move |_| store.update(open_model_input)
                                        >
                                            <span class="composer-tool-text">{v.model_text}</span>
                                        </button>
                                        <button
                                            type="button"
                                            class=format!("composer-tool mode {}", mode_label(mode))
                                            title="Approval mode — click to cycle (Alt+M)"
                                            on:click=move |_| store.update(cycle_approval_mode)
                                        >
                                            <span class="composer-tool-text">{mode_label(mode)}</span>
                                        </button>
                                    </>
                                }
                            }}
                            {move || {
                                let (agents, shells) = run_counts.get();
                                (agents > 0 || shells > 0).then(|| {
                                    view! {
                                        <div class="run-chips">
                                            {(agents > 0).then(|| view! {
                                                <button
                                                    type="button"
                                                    class="run-chip"
                                                    title="Show running agents"
                                                    on:click=move |_| store.update(|s| open_runs(s, RunKindDto::Agents))
                                                >
                                                    {format!("{agents} agent{}", plural(agents))}
                                                </button>
                                            })}
                                            {(shells > 0).then(|| view! {
                                                <button
                                                    type="button"
                                                    class="run-chip"
                                                    title="Show running shells"
                                                    on:click=move |_| store.update(|s| open_runs(s, RunKindDto::Shells))
                                                >
                                                    {format!("{shells} shell{}", plural(shells))}
                                                </button>
                                            })}
                                        </div>
                                    }
                                })
                            }}
                        </div>
                        <div class="composer-toolbar-right">
                            {move || {
                                let v = composer_state.get();
                                busy.get().then(|| {
                                    let waiting = v.waiting();
                                    view! {
                                        <button
                                            type="button"
                                            class="composer-status"
                                            class:waiting=waiting
                                            title="Stop running turn (Alt+X)"
                                            aria-label="Stop running turn"
                                            on:click=move |_| {
                                                if let (Some(id), Some(t)) = (
                                                    store.with(|s| s.active_session_id.clone()),
                                                    crate::transport::current(),
                                                ) {
                                                    t.cancel_turn(id);
                                                }
                                            }
                                        >
                                            <span class="working-dots" class:waiting=waiting aria-hidden="true">
                                                <span></span><span></span><span></span>
                                            </span>
                                            <span class="composer-status-text">{v.activity_label()}</span>
                                        </button>
                                    }
                                })
                            }}
                            {move || {
                                let is_busy = busy.get();
                                let ready = can_send.get();
                                view! {
                                    <button
                                        type="submit"
                                        class="composer-action send"
                                        class:queue=is_busy
                                        disabled=!ready
                                        title=if is_busy { "Queue prompt (Enter)" } else { "Send message (Enter)" }
                                        aria-label=if is_busy { "Queue prompt" } else { "Send message" }
                                    >
                                        {is_busy.then(|| view! { <span class="action-label">"Queue"</span> }.into_any())}
                                        <IconSend />
                                    </button>
                                }
                            }}
                        </div>
                    </div>
                </form>
                <div class="composer-hint">
                    <kbd>"/"</kbd>" commands"
                    <span class="hint-sep">"·"</span>
                    <kbd>"@"</kbd>" mentions"
                    <span class="hint-sep">"·"</span>
                    <kbd>"!"</kbd>" shell"
                    <span class="hint-sep">"·"</span>
                    <kbd>"Shift+Enter"</kbd>" newline"
                </div>
            </div>
        </div>
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

#[component]
fn CompletionPopup(store: StoreHandle) -> impl IntoView {
    let items = Memo::new(move |_| {
        store.with(|s| {
            (
                s.completion.kind,
                s.completion.items.clone(),
                s.completion.selected,
            )
        })
    });
    view! {
        <div class="completion" role="listbox">
            {move || {
                let (kind, items, selected) = items.get();
                if items.is_empty() {
                    return view! { <div class="completion-empty">"No matches"</div> }.into_any();
                }
                let header = match kind {
                    Some(CompletionKind::Command) => "Commands",
                    Some(CompletionKind::Model) => "Models",
                    Some(CompletionKind::Mention) => "Mentions",
                    None => "Suggestions",
                };
                let rows = items
                    .into_iter()
                    .enumerate()
                    .map(|(index, item)| {
                        let insert_index = index;
                        let cat_badge = item.category.map(|c| match c {
                            MentionCategory::Agent => ("agent", "cat-badge agent"),
                            MentionCategory::Skill => ("skill", "cat-badge skill"),
                            MentionCategory::File => ("file", "cat-badge"),
                        });
                        view! {
                            <button
                                class="completion-row"
                                class:selected=index == selected
                                role="option"
                                aria-selected=index == selected
                                on:click=move |_| store.update(|s| { accept_completion(s, insert_index); })
                            >
                                {cat_badge.map(|(label, cls)| view! { <span class=cls>{label}</span> }.into_any())}
                                <span class="completion-label">{item.label}</span>
                                <span class="completion-detail">{item.detail}</span>
                            </button>
                        }
                        .into_any()
                    })
                    .collect::<Vec<_>>();
                view! {
                    <div class="completion-head">{header}</div>
                    {AnyView::from(Fragment::new(rows))}
                }
                .into_any()
            }}
        </div>
    }
}
