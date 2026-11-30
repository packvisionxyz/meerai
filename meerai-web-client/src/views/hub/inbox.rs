use leptos::prelude::*;
use meerai_web_protocol::hub::{
    AnswerQuestionRequest, DecideApprovalRequest, HubApprovalDecision, HubGrantScope,
    HubQuestionAnswerDto, InboxItemKind,
};

use crate::state::{hub_run_state_label, toggle_hub_question_option};
use crate::store::StoreHandle;

#[component]
pub fn HubInboxView(store: StoreHandle) -> impl IntoView {
    let inbox_memo =
        Memo::new(move |_| store.with(|s| (s.hub.inbox.clone(), s.hub.notifications.clone())));

    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Inbox & Notifications"</h3>
                    <p class="hub-muted">"Resolve parked worker approvals, answer questions, and review notifications."</p>
                </div>
            </div>

            {move || {
                let (inbox, notifications) = inbox_memo.get();
                view! {
                    <>
                        <h4>{format!("Pending requests ({})", inbox.len())}</h4>
                        {if inbox.is_empty() {
                            view! { <div class="hub-empty">"No parked approvals or questions."</div> }.into_any()
                        } else {
                            inbox.into_iter().map(|item| {
                                let rid = item.request_id.clone();
                                let sid = item.session_id.clone();
                                match item.kind {
                                    InboxItemKind::Approval => {
                                        let preview = item.preview.clone();
                                        let reason_val = store.with(|s| {
                                            s.hub
                                                .inbox_decline_reasons
                                                .get(&rid)
                                                .map(|b| b.text.clone())
                                                .unwrap_or_default()
                                        });
                                        let rid_input = rid.clone();
                                        let sid_once = sid.clone();
                                        let rid_once = rid.clone();
                                        let sid_sess = sid.clone();
                                        let rid_sess = rid.clone();
                                        let sid_dec = sid.clone();
                                        let rid_dec = rid.clone();
                                        let sid_reason = sid.clone();
                                        let rid_reason = rid.clone();
                                        let sid_cancel = sid.clone();
                                        let rid_cancel = rid.clone();
                                        view! {
                                            <article class="hub-card">
                                                <div class="hub-card-head">
                                                    <div>
                                                        <strong>{item.agent_name}</strong>
                                                        <span class="hub-badge warn">"approval"</span>
                                                        {item.stale.then(|| view! { <span class="hub-badge error">"stale"</span> })}
                                                    </div>
                                                    <span class="hub-muted">{item.workspace}</span>
                                                </div>
                                                {preview.map(|p| view! {
                                                    <>
                                                        <div class="hub-card-title">{p.title}</div>
                                                        <pre class="hub-pre">{p.detail}</pre>
                                                    </>
                                                })}
                                                <input
                                                    type="text"
                                                    class="input"
                                                    placeholder="Optional decline reason..."
                                                    prop:value=reason_val
                                                    on:input=move |ev| {
                                                        let v = event_target_value(&ev);
                                                        store.update(|s| {
                                                            s.hub
                                                                .inbox_decline_reasons
                                                                .entry(rid_input.clone())
                                                                .or_insert_with(|| crate::text::TextBuffer::new(""))
                                                                .replace_text(v);
                                                        });
                                                    }
                                                />
                                                <div class="hub-card-actions">
                                                    <button
                                                        type="button"
                                                        class="btn small primary"
                                                        on:click=move |_| send_approval(&sid_once, &rid_once, HubApprovalDecision::Accept, Some(HubGrantScope::Turn))
                                                    >
                                                        "Approve once"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| send_approval(&sid_sess, &rid_sess, HubApprovalDecision::AcceptForSession, Some(HubGrantScope::Session))
                                                    >
                                                        "Allow session"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn small danger"
                                                        on:click=move |_| send_approval(&sid_dec, &rid_dec, HubApprovalDecision::Decline, None)
                                                    >
                                                        "Decline"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn small danger"
                                                        on:click=move |_| {
                                                            let reason = store.with(|s| {
                                                                s.hub
                                                                    .inbox_decline_reasons
                                                                    .get(&rid_reason)
                                                                    .map(|b| b.text.trim().to_owned())
                                                                    .unwrap_or_default()
                                                            });
                                                            let reason = if reason.is_empty() {
                                                                "Declined from Hub Inbox".to_owned()
                                                            } else {
                                                                reason
                                                            };
                                                            send_approval(
                                                                &sid_reason,
                                                                &rid_reason,
                                                                HubApprovalDecision::DeclineWithReason { reason },
                                                                None,
                                                            );
                                                        }
                                                    >
                                                        "Decline w/ reason"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| send_approval(&sid_cancel, &rid_cancel, HubApprovalDecision::Cancel, None)
                                                    >
                                                        "Cancel"
                                                    </button>
                                                </div>
                                            </article>
                                        }.into_any()
                                    }
                                    InboxItemKind::Question => {
                                        let prompts = item.questions.unwrap_or_default();
                                        let prompts_submit = prompts.clone();
                                        let rid_submit = rid.clone();
                                        let sid_submit = sid.clone();
                                        let rid_cancel = rid.clone();
                                        let sid_cancel = sid.clone();
                                        view! {
                                            <article class="hub-card">
                                                <div class="hub-card-head">
                                                    <div>
                                                        <strong>{item.agent_name}</strong>
                                                        <span class="hub-badge warn">"question"</span>
                                                    </div>
                                                    <span class="hub-muted">{item.workspace}</span>
                                                </div>
                                                {prompts.into_iter().map(|q| {
                                                    let header = q.header.clone();
                                                    let rid_q = rid.clone();
                                                    let h_custom = header.clone();
                                                    let custom_val = store.with(|s| {
                                                        s.hub
                                                            .inbox_question_custom
                                                            .get(&rid_q)
                                                            .and_then(|m| m.get(&h_custom))
                                                            .map(|b| b.text.clone())
                                                            .unwrap_or_default()
                                                    });
                                                    view! {
                                                        <div class="hub-question-block">
                                                            <div><strong>{header.clone()}</strong>" — "{q.question}</div>
                                                            <div class="hub-chip-row">
                                                                {q.options.into_iter().map(|opt| {
                                                                    let lbl = opt.label.clone();
                                                                    let rid_opt = rid.clone();
                                                                    let h_opt = header.clone();
                                                                    let lbl_click = lbl.clone();
                                                                    let multiple = q.multiple;
                                                                    let selected = store.with(|s| {
                                                                        s.hub
                                                                            .inbox_question_selected
                                                                            .get(&rid_opt)
                                                                            .and_then(|m| m.get(&h_opt))
                                                                            .is_some_and(|v| v.contains(&lbl))
                                                                    });
                                                                    view! {
                                                                        <button
                                                                            type="button"
                                                                            class="btn small"
                                                                            class:primary=selected
                                                                            on:click=move |_| store.update(|s| {
                                                                                toggle_hub_question_option(
                                                                                    s,
                                                                                    &rid_opt,
                                                                                    &h_opt,
                                                                                    &lbl_click,
                                                                                    multiple,
                                                                                );
                                                                            })
                                                                        >
                                                                            {lbl}
                                                                        </button>
                                                                    }
                                                                }).collect_view()}
                                                            </div>
                                                            <input
                                                                type="text"
                                                                class="input"
                                                                placeholder="Or enter a custom answer..."
                                                                prop:value=custom_val
                                                                on:input=move |ev| {
                                                                    let v = event_target_value(&ev);
                                                                    store.update(|s| {
                                                                        s.hub
                                                                            .inbox_question_custom
                                                                            .entry(rid_q.clone())
                                                                            .or_default()
                                                                            .entry(h_custom.clone())
                                                                            .or_insert_with(|| crate::text::TextBuffer::new(""))
                                                                            .replace_text(v);
                                                                    });
                                                                }
                                                            />
                                                        </div>
                                                    }
                                                }).collect_view()}
                                                <div class="hub-card-actions">
                                                    <button
                                                        type="button"
                                                        class="btn small primary"
                                                        on:click=move |_| {
                                                            let answers = store.with(|s| {
                                                                prompts_submit.iter().map(|q| {
                                                                    let mut sel = s.hub
                                                                        .inbox_question_selected
                                                                        .get(&rid_submit)
                                                                        .and_then(|m| m.get(&q.header))
                                                                        .cloned()
                                                                        .unwrap_or_default();
                                                                    if let Some(custom) = s.hub
                                                                        .inbox_question_custom
                                                                        .get(&rid_submit)
                                                                        .and_then(|m| m.get(&q.header))
                                                                        .map(|b| b.text.trim())
                                                                        .filter(|t| !t.is_empty())
                                                                    {
                                                                        sel.push(custom.to_owned());
                                                                    }
                                                                    HubQuestionAnswerDto {
                                                                        header: q.header.clone(),
                                                                        selected: sel,
                                                                    }
                                                                }).collect::<Vec<_>>()
                                                            });
                                                            if let Some(transport) = crate::transport::current() {
                                                                transport.hub_answer_question(
                                                                    sid_submit.clone(),
                                                                    rid_submit.clone(),
                                                                    AnswerQuestionRequest {
                                                                        answers: Some(answers),
                                                                        rerun: false,
                                                                        prompt: None,
                                                                    },
                                                                );
                                                            }
                                                        }
                                                    >
                                                        "Submit answer"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| {
                                                            if let Some(transport) = crate::transport::current() {
                                                                transport.hub_answer_question(
                                                                    sid_cancel.clone(),
                                                                    rid_cancel.clone(),
                                                                    AnswerQuestionRequest {
                                                                        answers: None,
                                                                        rerun: false,
                                                                        prompt: None,
                                                                    },
                                                                );
                                                            }
                                                        }
                                                    >
                                                        "Cancel"
                                                    </button>
                                                </div>
                                            </article>
                                        }.into_any()
                                    }
                                }
                            }).collect_view().into_any()
                        }}

                        <h4>{format!("Notifications ({})", notifications.len())}</h4>
                        {if notifications.is_empty() {
                            view! { <div class="hub-empty">"No notifications."</div> }.into_any()
                        } else {
                            notifications.into_iter().map(|n| {
                                let nid = n.id.clone();
                                let acked = n.acknowledged;
                                view! {
                                    <article class="hub-card">
                                        <div class="hub-card-head">
                                            <div>
                                                <strong>{n.agent_name}</strong>
                                                <span class="hub-badge">{hub_run_state_label(n.state)}</span>
                                                {(!acked).then(|| view! { <span class="hub-badge warn">"unread"</span> })}
                                            </div>
                                            <span class="hub-muted">{n.workspace}</span>
                                        </div>
                                        <p class="hub-card-desc">{n.summary}</p>
                                        {(!acked).then(|| view! {
                                            <div class="hub-card-actions">
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| {
                                                        if let Some(transport) = crate::transport::current() {
                                                            transport.hub_ack_notification(nid.clone());
                                                        }
                                                    }
                                                >
                                                    "Acknowledge"
                                                </button>
                                            </div>
                                        })}
                                    </article>
                                }
                            }).collect_view().into_any()
                        }}
                    </>
                }.into_any()
            }}
        </div>
    }
}

fn send_approval(
    session_id: &str,
    request_id: &str,
    decision: HubApprovalDecision,
    scope: Option<HubGrantScope>,
) {
    if let Some(transport) = crate::transport::current() {
        transport.hub_decide_approval(
            session_id.to_owned(),
            request_id.to_owned(),
            DecideApprovalRequest {
                decision,
                scope,
                rerun: false,
                prompt: None,
            },
        );
    }
}
