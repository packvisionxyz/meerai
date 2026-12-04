use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{
    AnswerQuestionRequest, DecideApprovalRequest, DecideHubEnvRequest, DecidePermissionRequest,
    HubApprovalDecision, HubEnvRequestDto, HubEnvRequestStatus, HubGrantScope,
    HubPermissionRequestDto, HubPermissionRequestStatus, HubQuestionAnswerDto, InboxItemDto,
    InboxItemKind, ProvideHubEnvRequest,
};

use crate::state::{
    hub_run_state_label, latest_broken_orchestrator_run, open_hub_session,
    reopen_hub_session_recovery, start_new_hub_orchestrator_session, toggle_hub_question_option,
};
use crate::store::StoreHandle;

#[component]
pub fn HubInboxView(store: StoreHandle) -> impl IntoView {
    let inbox_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                latest_broken_orchestrator_run(&s.hub),
                s.hub.inbox.clone(),
                s.hub.permission_requests.clone(),
                s.hub.env_requests.clone(),
                s.hub.notifications.clone(),
            )
        })
    });

    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Ops & Alerts"</h3>
                    <p class="hub-muted">"Resolve session recovery, parked approvals, permission requests, env requests, questions, and notifications."</p>
                </div>
            </div>

            {move || {
                let (recovery, inbox, perm_requests, env_requests, notifications) = inbox_memo.get();
                let open_perms: Vec<_> = perm_requests
                    .into_iter()
                    .filter(|r| {
                        matches!(
                            r.status,
                            HubPermissionRequestStatus::Escalated
                                | HubPermissionRequestStatus::PendingOrchestrator
                        )
                    })
                    .collect();
                let open_envs: Vec<_> = env_requests
                    .into_iter()
                    .filter(|r| {
                        matches!(
                            r.status,
                            HubEnvRequestStatus::PendingUser
                                | HubEnvRequestStatus::Escalated
                                | HubEnvRequestStatus::PendingOrchestrator
                        )
                    })
                    .collect();
                view! {
                    <>
                        {recovery.map(|run| {
                            let sid_inspect = run.session_id.clone();
                            let sid_compact = run.session_id.clone();
                            view! {
                                <section class="hub-recovery-section">
                                    <h4>"Session recovery"</h4>
                                    <article class="hub-card hub-recovery-card">
                                        <div class="hub-card-head">
                                            <div class="hub-card-title-row">
                                                <strong>"Last orchestrator session did not finish cleanly"</strong>
                                                <span class="hub-badge warn">{hub_run_state_label(run.state)}</span>
                                                <span class="hub-badge mono">{run.session_id}</span>
                                            </div>
                                        </div>
                                        {(!run.prompt.trim().is_empty()).then(|| view! {
                                            <p class="hub-card-desc">{run.prompt}</p>
                                        })}
                                        {run.error.map(|err| view! {
                                            <div class="hub-entry error">{err}</div>
                                        })}
                                        <div class="hub-card-actions">
                                            <button
                                                type="button"
                                                class="btn small primary"
                                                on:click=move |_| store.update(reopen_hub_session_recovery)
                                            >
                                                "Open recovery"
                                            </button>
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| {
                                                    let sid = sid_inspect.clone();
                                                    store.update(|s| open_hub_session(s, sid.clone()));
                                                    if let Some(t) = crate::transport::current() {
                                                        t.hub_fetch_session_events(sid, None);
                                                    }
                                                }
                                            >
                                                "Inspect"
                                            </button>
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| {
                                                    let sid = sid_compact.clone();
                                                    store.update(|s| {
                                                        open_hub_session(s, sid.clone());
                                                        s.hub.notice = Some("Compacting session…".to_owned());
                                                    });
                                                    if let Some(t) = crate::transport::current() {
                                                        t.hub_fetch_session_events(sid.clone(), None);
                                                        t.hub_compact_session(sid, None);
                                                    }
                                                }
                                            >
                                                "Compact"
                                            </button>
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| store.update(start_new_hub_orchestrator_session)
                                            >
                                                "New session"
                                            </button>
                                        </div>
                                    </article>
                                </section>
                            }
                        })}

                        <h4>{format!("Permission requests ({})", open_perms.len())}</h4>
                        {if open_perms.is_empty() {
                            view! { <div class="hub-empty">"No pending worker permission requests."</div> }.into_any()
                        } else {
                            open_perms.into_iter().map(|req| {
                                render_permission_request(store, req)
                            }).collect_view().into_any()
                        }}

                        <h4>{format!("Env requests ({})", open_envs.len())}</h4>
                        {if open_envs.is_empty() {
                            view! { <div class="hub-empty">"No pending env value or access requests."</div> }.into_any()
                        } else {
                            open_envs.into_iter().map(|req| {
                                render_env_request(store, req)
                            }).collect_view().into_any()
                        }}

                        <h4>{format!("Pending requests ({})", inbox.len())}</h4>
                        {if inbox.is_empty() {
                            view! { <div class="hub-empty">"No parked approvals or questions."</div> }.into_any()
                        } else {
                            inbox.into_iter().map(|item| {
                                render_inbox_item(store, item)
                            }).collect_view().into_any()
                        }}

                        <div class="hub-section-head">
                            <h4>{format!("Notifications ({})", notifications.len())}</h4>
                            <div class="hub-row-actions">
                                {notifications.iter().any(|n| n.acknowledged).then(|| view! {
                                    <button
                                        type="button"
                                        class="btn small"
                                        on:click=move |_| {
                                            if let Some(transport) = crate::transport::current() {
                                                transport.hub_clear_notifications(None, true);
                                            }
                                        }
                                    >
                                        "Clear acknowledged"
                                    </button>
                                })}
                                {(!notifications.is_empty()).then(|| view! {
                                    <button
                                        type="button"
                                        class="btn small"
                                        on:click=move |_| {
                                            if let Some(transport) = crate::transport::current() {
                                                transport.hub_clear_notifications(None, false);
                                            }
                                        }
                                    >
                                        "Clear all"
                                    </button>
                                })}
                            </div>
                        </div>
                        {if notifications.is_empty() {
                            view! { <div class="hub-empty">"No notifications."</div> }.into_any()
                        } else {
                            notifications.into_iter().map(|n| {
                                let nid = n.id.clone();
                                let delete_id = n.id.clone();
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
                                        <div class="hub-card-actions">
                                            {(!acked).then(|| view! {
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
                                            })}
                                            <button
                                                type="button"
                                                class="btn small danger"
                                                on:click=move |_| {
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_dismiss_notification(delete_id.clone());
                                                    }
                                                }
                                            >
                                                "Delete"
                                            </button>
                                        </div>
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

pub(super) fn render_permission_request(
    store: StoreHandle,
    req: HubPermissionRequestDto,
) -> AnyView {
    let id_input = req.id.clone();
    let id_approve = req.id.clone();
    let id_deny = req.id.clone();
    let note_val = store.with(|s| {
        s.hub
            .perm_decision_notes
            .get(&req.id)
            .map(|b| b.text.clone())
            .unwrap_or_default()
    });
    let is_escalated = req.status == HubPermissionRequestStatus::Escalated;
    let status_label = if is_escalated {
        "escalated to operator"
    } else {
        "awaiting orchestrator"
    };
    view! {
        <article class="hub-card">
            <div class="hub-card-head">
                <div>
                    <strong>{req.worker_name}</strong>
                    <span class="hub-badge info">{req.kind.label()}</span>
                    <span class="hub-badge" class:warn=is_escalated>{status_label}</span>
                </div>
                <span class="hub-muted">{req.workspace}</span>
            </div>
            <div class="hub-card-title">
                {format!("Request {} = {}", req.target, req.requested_level)}
            </div>
            <p class="hub-card-desc">{req.reason}</p>
            {req.decision_note.as_ref().filter(|n| !n.trim().is_empty()).map(|note| view! {
                <div class="hub-card-meta">
                    <span>{format!("Orchestrator note: {note}")}</span>
                </div>
            })}
            <div class="hub-card-meta">
                <span>"Approving grants this worker capability and widens the orchestrator ceiling if needed."</span>
            </div>
            <input
                type="text"
                class="input"
                placeholder="Optional note for worker..."
                prop:value=note_val
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        s.hub
                            .perm_decision_notes
                            .entry(id_input.clone())
                            .or_insert_with(|| crate::text::TextBuffer::new(""))
                            .replace_text(v);
                    });
                }
            />
            <div class="hub-card-actions">
                <button
                    type="button"
                    class="btn small primary"
                    on:click=move |_| {
                        let note = store.with(|s| {
                            s.hub
                                .perm_decision_notes
                                .get(&id_approve)
                                .map(|b| b.text.trim().to_owned())
                                .filter(|t| !t.is_empty())
                        });
                        if let Some(transport) = crate::transport::current() {
                            transport.hub_decide_permission_request(
                                id_approve.clone(),
                                DecidePermissionRequest {
                                    approve: true,
                                    granted_level: None,
                                    note,
                                    resume_worker: true,
                                },
                            );
                        }
                    }
                >
                    "Approve"
                </button>
                <button
                    type="button"
                    class="btn small danger"
                    on:click=move |_| {
                        let note = store.with(|s| {
                            s.hub
                                .perm_decision_notes
                                .get(&id_deny)
                                .map(|b| b.text.trim().to_owned())
                                .filter(|t| !t.is_empty())
                        });
                        if let Some(transport) = crate::transport::current() {
                            transport.hub_decide_permission_request(
                                id_deny.clone(),
                                DecidePermissionRequest {
                                    approve: false,
                                    granted_level: None,
                                    note,
                                    resume_worker: true,
                                },
                            );
                        }
                    }
                >
                    "Deny"
                </button>
                {req.session_id.clone().filter(|sid| {
                    !sid.trim().is_empty()
                        && store.with(|s| s.hub.session.session_id.as_deref() != Some(sid.as_str()))
                }).map(|sid| view! {
                    <button
                        type="button"
                        class="btn small hub-action-end"
                        title="Inspect worker thread in Chat"
                        on:click=move |_| {
                            let target = sid.clone();
                            store.update(|s| open_hub_session(s, target.clone()));
                            if let Some(transport) = crate::transport::current() {
                                transport.hub_fetch_session_events(target, None);
                            }
                        }
                    >
                        "Inspect"
                    </button>
                })}
            </div>
        </article>
    }
    .into_any()
}

pub(super) fn render_env_request(store: StoreHandle, req: HubEnvRequestDto) -> AnyView {
    let needs_value = req.status == HubEnvRequestStatus::PendingUser;
    let is_escalated = req.status == HubEnvRequestStatus::Escalated;
    let status_label = match req.status {
        HubEnvRequestStatus::PendingUser => "awaiting user value",
        HubEnvRequestStatus::PendingOrchestrator => "awaiting orchestrator",
        HubEnvRequestStatus::Escalated => "escalated to operator",
        HubEnvRequestStatus::Approved => "approved",
        HubEnvRequestStatus::Denied => "denied",
    };

    let id_val = req.id.clone();
    let id_sec = req.id.clone();
    let id_note = req.id.clone();
    let id_save = req.id.clone();
    let id_approve = req.id.clone();
    let id_deny = req.id.clone();

    let default_secret = req.is_secret;
    let val_text = store.with(|s| {
        s.hub
            .env_prompt_values
            .get(&req.id)
            .map(|b| b.text.clone())
            .unwrap_or_default()
    });
    let note_text = store.with(|s| {
        s.hub
            .env_prompt_notes
            .get(&req.id)
            .map(|b| b.text.clone())
            .unwrap_or_default()
    });
    let is_secret = store.with(|s| {
        s.hub
            .env_prompt_secrets
            .get(&req.id)
            .copied()
            .unwrap_or(default_secret)
    });

    view! {
        <article class="hub-card">
            <div class="hub-card-head">
                <div>
                    <strong>{req.worker_name}</strong>
                    <span class="hub-badge info">{req.kind.label()}</span>
                    <span class="hub-badge" class:warn=needs_value || is_escalated>{status_label}</span>
                </div>
                <span class="hub-muted">{req.workspace}</span>
            </div>
            <div class="hub-card-title">
                <code>{req.key.clone()}</code>
                {(req.target_agent_id.is_some()).then(|| view! {
                    <span class="hub-muted">" (grant access on save)"</span>
                })}
            </div>
            {(!req.reason.trim().is_empty()).then(|| {
                let reason_txt = req.reason.clone();
                view! { <p class="hub-card-desc">{reason_txt}</p> }
            })}
            {(!req.description.trim().is_empty() && req.description != req.reason).then(|| view! {
                <div class="hub-card-meta"><span>{req.description}</span></div>
            })}

            {if needs_value {
                view! {
                    <div class="hub-card-fields">
                        <input
                            type={
                                let id_sec_type = id_sec.clone();
                                move || {
                                    let sec = store.with(|s| {
                                        s.hub
                                            .env_prompt_secrets
                                            .get(&id_sec_type)
                                            .copied()
                                            .unwrap_or(default_secret)
                                    });
                                    if sec { "password" } else { "text" }
                                }
                            }
                            class="input"
                            placeholder=format!("Enter value for {}...", req.key)
                            prop:value=val_text
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| {
                                    s.hub
                                        .env_prompt_values
                                        .entry(id_val.clone())
                                        .or_insert_with(|| crate::text::TextBuffer::new(""))
                                        .replace_text(v);
                                });
                            }
                        />
                        <label class="hub-checkbox-row">
                            <input
                                type="checkbox"
                                prop:checked=is_secret
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    store.update(|s| {
                                        s.hub.env_prompt_secrets.insert(id_sec.clone(), checked);
                                    });
                                }
                            />
                            <span>"Secret (mask in UI, inject as $VAR in shell only)"</span>
                        </label>
                    </div>
                }.into_any()
            } else {
                view! {
                    <div class="hub-card-meta">
                        <span>"Value is already encrypted in Hub vault; approving grants this worker access."</span>
                    </div>
                }.into_any()
            }}

            <input
                type="text"
                class="input"
                placeholder="Optional note..."
                prop:value=note_text
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        s.hub
                            .env_prompt_notes
                            .entry(id_note.clone())
                            .or_insert_with(|| crate::text::TextBuffer::new(""))
                            .replace_text(v);
                    });
                }
            />

            <div class="hub-card-actions">
                {if needs_value {
                    view! {
                        <button
                            type="button"
                            class="btn small primary"
                            on:click=move |_| {
                                let (val, sec, note) = store.with(|s| {
                                    let val = s
                                        .hub
                                        .env_prompt_values
                                        .get(&id_save)
                                        .map(|b| b.text.clone())
                                        .unwrap_or_default();
                                    let sec = s
                                        .hub
                                        .env_prompt_secrets
                                        .get(&id_save)
                                        .copied()
                                        .unwrap_or(default_secret);
                                    let note = s
                                        .hub
                                        .env_prompt_notes
                                        .get(&id_save)
                                        .map(|b| b.text.trim().to_owned())
                                        .filter(|t| !t.is_empty());
                                    (val, sec, note)
                                });
                                if val.is_empty() {
                                    store.update(|s| s.hub.error = Some("Env value cannot be empty".to_owned()));
                                    return;
                                }
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_provide_env_request(
                                        id_save.clone(),
                                        ProvideHubEnvRequest {
                                            value: val,
                                            is_secret: Some(sec),
                                            grant_to_worker: true,
                                            note,
                                        },
                                    );
                                }
                            }
                        >
                            "Save & Approve"
                        </button>
                    }.into_any()
                } else {
                    view! {
                        <button
                            type="button"
                            class="btn small primary"
                            on:click=move |_| {
                                let note = store.with(|s| {
                                    s.hub
                                        .env_prompt_notes
                                        .get(&id_approve)
                                        .map(|b| b.text.trim().to_owned())
                                        .filter(|t| !t.is_empty())
                                });
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_decide_env_request(
                                        id_approve.clone(),
                                        DecideHubEnvRequest {
                                            approve: true,
                                            note,
                                        },
                                    );
                                }
                            }
                        >
                            "Approve"
                        </button>
                    }.into_any()
                }}
                <button
                    type="button"
                    class="btn small danger"
                    on:click=move |_| {
                        let note = store.with(|s| {
                            s.hub
                                .env_prompt_notes
                                .get(&id_deny)
                                .map(|b| b.text.trim().to_owned())
                                .filter(|t| !t.is_empty())
                        });
                        if let Some(transport) = crate::transport::current() {
                            transport.hub_decide_env_request(
                                id_deny.clone(),
                                DecideHubEnvRequest {
                                    approve: false,
                                    note,
                                },
                            );
                        }
                    }
                >
                    "Deny"
                </button>
                {req.session_id.clone().filter(|sid| {
                    !sid.trim().is_empty()
                        && store.with(|s| s.hub.session.session_id.as_deref() != Some(sid.as_str()))
                }).map(|sid| view! {
                    <button
                        type="button"
                        class="btn small hub-action-end"
                        title="Inspect worker thread in Chat"
                        on:click=move |_| {
                            let target = sid.clone();
                            store.update(|s| open_hub_session(s, target.clone()));
                            if let Some(transport) = crate::transport::current() {
                                transport.hub_fetch_session_events(target, None);
                            }
                        }
                    >
                        "Inspect"
                    </button>
                })}
            </div>
        </article>
    }
    .into_any()
}

pub(super) fn render_inbox_item(store: StoreHandle, item: InboxItemDto) -> AnyView {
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
                        {(!sid.trim().is_empty()
                            && store.with(|s| s.hub.session.session_id.as_deref() != Some(sid.as_str())))
                        .then(|| {
                            let sid_inspect = sid.clone();
                            view! {
                                <button
                                    type="button"
                                    class="btn small hub-action-end"
                                    title="Inspect thread in Chat"
                                    on:click=move |_| {
                                        let target = sid_inspect.clone();
                                        store.update(|s| open_hub_session(s, target.clone()));
                                        if let Some(transport) = crate::transport::current() {
                                            transport.hub_fetch_session_events(target, None);
                                        }
                                    }
                                >
                                    "Inspect"
                                </button>
                            }
                        })}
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
                                <div class="pick-list">
                                    {q.options.into_iter().map(|opt| {
                                        let lbl = opt.label.clone();
                                        let rid_opt = rid.clone();
                                        let h_opt = header.clone();
                                        let lbl_click = lbl.clone();
                                        let multiple = q.multiple;
                                        let selected = store.with(|s| {
                                            s.hub.inbox_question_selected.get(&rid_opt)
                                                .and_then(|m| m.get(&h_opt))
                                                .is_some_and(|v| v.contains(&lbl))
                                        });
                                        super::super::question_option::question_option(
                                            lbl, opt.description, multiple, selected, false,
                                            move |_| store.update(|s| {
                                                toggle_hub_question_option(s, &rid_opt, &h_opt, &lbl_click, multiple);
                                            }),
                                        )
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
                        {(!sid.trim().is_empty()
                            && store.with(|s| s.hub.session.session_id.as_deref() != Some(sid.as_str())))
                        .then(|| {
                            let sid_inspect = sid.clone();
                            view! {
                                <button
                                    type="button"
                                    class="btn small hub-action-end"
                                    title="Inspect thread in Chat"
                                    on:click=move |_| {
                                        let target = sid_inspect.clone();
                                        store.update(|s| open_hub_session(s, target.clone()));
                                        if let Some(transport) = crate::transport::current() {
                                            transport.hub_fetch_session_events(target, None);
                                        }
                                    }
                                >
                                    "Inspect"
                                </button>
                            }
                        })}
                    </div>
                </article>
            }
            .into_any()
        }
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
