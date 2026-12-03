use leptos::prelude::*;
use meerai_web_protocol::hub::{CreateTriggerRequest, HubTriggerKind, HubWebhookAuthMode};

use crate::state::{HubConfirmAction, open_new_trigger_form};
use crate::store::{StoreHandle, copy_text};

#[component]
pub fn HubTriggersView(store: StoreHandle) -> impl IntoView {
    let trig_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.selected_workspace.clone(),
                s.hub.triggers.clone(),
                s.hub.agents.clone(),
                s.hub.trigger_form.open,
                s.hub.latest_webhook_secret.clone(),
                s.hub.confirm.clone(),
            )
        })
    });

    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Triggers"</h3>
                    <p class="hub-muted">"Cron schedules and authenticated webhooks for workspace agents."</p>
                </div>
                <button
                    type="button"
                    class="btn primary small"
                    on:click=move |_| store.update(|s| {
                        let ws = s.hub.selected_workspace.as_deref().unwrap_or("");
                        let first_agent = s
                            .hub
                            .agents
                            .iter()
                            .find(|a| a.workspace == ws)
                            .map(|a| a.id.clone())
                            .unwrap_or_default();
                        open_new_trigger_form(s, first_agent);
                    })
                >
                    "+ New trigger"
                </button>
            </div>

            {move || {
                let (ws, triggers, agents, form_open, secret_banner, confirm) = trig_memo.get();
                let Some(workspace) = ws else {
                    return view! { <div class="hub-empty">"Select a workspace first."</div> }.into_any();
                };
                let ws_agents: Vec<_> = agents.into_iter().filter(|a| a.workspace == workspace).collect();
                let ws_triggers: Vec<_> = triggers
                    .into_iter()
                    .filter(|t| ws_agents.iter().any(|a| a.id == t.agent_id))
                    .collect();

                view! {
                    <>
                        {secret_banner.map(|banner| {
                            let tok_copy = banner.token.clone();
                            let url_copy = banner.url.clone();
                            view! {
                                <div class="hub-secret-banner">
                                    <div>
                                        <strong>"Webhook secret (shown once)"</strong>
                                        <div class="hub-muted">{format!("Trigger {} · POST {}", banner.trigger_id, banner.url)}</div>
                                        <pre class="hub-pre">{banner.token}</pre>
                                    </div>
                                    <div class="hub-form-actions">
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                copy_text(tok_copy.clone());
                                                store.update(|s| s.hub.notice = Some("Copied webhook token".to_owned()));
                                            }
                                        >
                                            "Copy token"
                                        </button>
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| {
                                                copy_text(url_copy.clone());
                                                store.update(|s| s.hub.notice = Some("Copied webhook path".to_owned()));
                                            }
                                        >
                                            "Copy path"
                                        </button>
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| store.update(|s| s.hub.latest_webhook_secret = None)
                                        >
                                            "Dismiss"
                                        </button>
                                    </div>
                                </div>
                            }
                        })}

                        {match confirm {
                            Some(HubConfirmAction::DeleteTrigger { id }) => Some(view! {
                                <div class="hub-confirm">
                                    <span>{format!("Delete trigger {id}?")}</span>
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        on:click=move |_| {
                                            if let Some(transport) = crate::transport::current() {
                                                transport.hub_delete_trigger(id.clone());
                                            }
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

                        {form_open.then(|| {
                            let f = store.with(|s| s.hub.trigger_form.clone());
                            view! {
                                <div class="hub-card hub-form-grid">
                                    <h4>"New trigger"</h4>
                                    <div class="hub-fields-2">
                                        <div>
                                            <label class="hub-label">"Target agent"</label>
                                            <select
                                                class="input"
                                                on:change=move |ev| {
                                                    let v = event_target_value(&ev);
                                                    store.update(|s| s.hub.trigger_form.agent_id = v);
                                                }
                                            >
                                                {ws_agents.iter().map(|a| {
                                                    let aid = a.id.clone();
                                                    let sel = f.agent_id == aid;
                                                    view! { <option value=aid prop:selected=sel>{a.name.clone()}</option> }
                                                }).collect_view()}
                                            </select>
                                        </div>
                                        <div>
                                            <label class="hub-label">"Kind"</label>
                                            <select
                                                class="input"
                                                on:change=move |ev| {
                                                    let v = event_target_value(&ev);
                                                    store.update(|s| {
                                                        s.hub.trigger_form.kind = if v == "webhook" {
                                                            HubTriggerKind::Webhook
                                                        } else {
                                                            HubTriggerKind::Schedule
                                                        };
                                                    });
                                                }
                                            >
                                                <option value="schedule" prop:selected=f.kind == HubTriggerKind::Schedule>"schedule"</option>
                                                <option value="webhook" prop:selected=f.kind == HubTriggerKind::Webhook>"webhook"</option>
                                            </select>
                                        </div>
                                        <div>
                                            <label class="hub-label">"Spec (cron or webhook slug)"</label>
                                            <input
                                                type="text"
                                                class="input"
                                                prop:value=f.spec.text
                                                on:input=move |ev| {
                                                    let v = event_target_value(&ev);
                                                    store.update(|s| s.hub.trigger_form.spec.replace_text(v));
                                                }
                                            />
                                        </div>
                                        {(f.kind == HubTriggerKind::Webhook).then(|| view! {
                                            <div>
                                                <label class="hub-label">"Webhook auth mode"</label>
                                                <select
                                                    class="input"
                                                    on:change=move |ev| {
                                                        let v = event_target_value(&ev);
                                                        store.update(|s| {
                                                            s.hub.trigger_form.auth_mode = if v == "hmac_sha256" {
                                                                HubWebhookAuthMode::HmacSha256
                                                            } else {
                                                                HubWebhookAuthMode::Bearer
                                                            };
                                                        });
                                                    }
                                                >
                                                    <option value="bearer" prop:selected=f.auth_mode == HubWebhookAuthMode::Bearer>"bearer"</option>
                                                    <option value="hmac_sha256" prop:selected=f.auth_mode == HubWebhookAuthMode::HmacSha256>"hmac_sha256"</option>
                                                </select>
                                            </div>
                                        })}
                                    </div>
                                    <label class="hub-label">"Prompt"</label>
                                    <textarea
                                        class="input multiline"
                                        rows="3"
                                        prop:value=f.prompt.text
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| s.hub.trigger_form.prompt.replace_text(v));
                                        }
                                    ></textarea>
                                    <div class="hub-form-actions">
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                let form = store.with(|s| s.hub.trigger_form.clone());
                                                if form.agent_id.is_empty() || form.prompt.text.trim().is_empty() {
                                                    store.update(|s| s.hub.error = Some("Agent and prompt are required".to_owned()));
                                                    return;
                                                }
                                                let auth = (form.kind == HubTriggerKind::Webhook).then_some(form.auth_mode);
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_create_trigger(CreateTriggerRequest {
                                                        agent_id: form.agent_id,
                                                        kind: form.kind,
                                                        spec: form.spec.text,
                                                        prompt: form.prompt.text,
                                                        enabled: form.enabled,
                                                        auth_mode: auth,
                                                    });
                                                }
                                            }
                                        >
                                            "Create trigger"
                                        </button>
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| store.update(|s| s.hub.trigger_form.open = false)
                                        >
                                            "Cancel"
                                        </button>
                                    </div>
                                </div>
                            }
                        })}

                        <div class="hub-grid">
                            {if ws_triggers.is_empty() {
                                view! { <div class="hub-empty">"No triggers configured in this workspace."</div> }.into_any()
                            } else {
                                ws_triggers.into_iter().map(|tr| {
                                    let agent_name = ws_agents
                                        .iter()
                                        .find(|a| a.id == tr.agent_id)
                                        .map(|a| a.name.clone())
                                        .unwrap_or_else(|| tr.agent_id.clone());
                                    let is_webhook = tr.kind == HubTriggerKind::Webhook;
                                    let tid_toggle = tr.id.clone();
                                    let tid_rot = tr.id.clone();
                                    let tid_rev = tr.id.clone();
                                    let tid_del = tr.id.clone();
                                    let enabled = tr.enabled;
                                    let kind_label = if is_webhook { "webhook" } else { "schedule" };
                                    view! {
                                        <article class="hub-card">
                                            <div class="hub-card-head">
                                                <div>
                                                    <strong>{agent_name}</strong>
                                                    <span class="hub-badge">{kind_label}</span>
                                                    <span class="hub-badge" class:ok=enabled class:warn=!enabled>
                                                        {if enabled { "enabled" } else { "disabled" }}
                                                    </span>
                                                </div>
                                                <code>{tr.spec}</code>
                                            </div>
                                            <p class="hub-card-desc">{tr.prompt}</p>
                                            <div class="hub-card-actions">
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| {
                                                        if let Some(transport) = crate::transport::current() {
                                                            transport.hub_toggle_trigger(tid_toggle.clone(), !enabled);
                                                        }
                                                    }
                                                >
                                                    {if enabled { "Disable" } else { "Enable" }}
                                                </button>
                                                {is_webhook.then(|| view! {
                                                    <>
                                                        <button
                                                            type="button"
                                                            class="btn small"
                                                            on:click=move |_| {
                                                                if let Some(transport) = crate::transport::current() {
                                                                    transport.hub_rotate_trigger_token(tid_rot.clone());
                                                                }
                                                            }
                                                        >
                                                            "Rotate secret"
                                                        </button>
                                                        <button
                                                            type="button"
                                                            class="btn small"
                                                            on:click=move |_| {
                                                                if let Some(transport) = crate::transport::current() {
                                                                    transport.hub_revoke_trigger_token(tid_rev.clone());
                                                                }
                                                            }
                                                        >
                                                            "Revoke secret"
                                                        </button>
                                                    </>
                                                })}
                                                <button
                                                    type="button"
                                                    class="btn small danger"
                                                    on:click=move |_| store.update(|s| {
                                                        s.hub.confirm = Some(HubConfirmAction::DeleteTrigger {
                                                            id: tid_del.clone(),
                                                        });
                                                    })
                                                >
                                                    "Delete"
                                                </button>
                                            </div>
                                        </article>
                                    }
                                }).collect_view().into_any()
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}
