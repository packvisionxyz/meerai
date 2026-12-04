use leptos::prelude::*;
use meerai_web_protocol::hub::{
    CreateTriggerRequest, HubAgentDto, HubTriggerKind, HubWebhookAuthMode, TrustState,
    TrustTargetKind, TrustWorkspaceRequest,
};

use crate::state::{
    HubConfirmAction, open_hub_confirm, open_hub_trust_review, open_new_trigger_form,
};
use crate::store::{StoreHandle, copy_text};

#[component]
pub fn HubTriggersView(store: StoreHandle) -> impl IntoView {
    let trig_memo = Memo::new(move |_| {
        store.with(|s| {
            let crons_untrusted = s
                .hub
                .selected_workspace
                .as_ref()
                .and_then(|ws| s.hub.workspaces.iter().find(|w| &w.workspace == ws))
                .is_some_and(|w| matches!(w.discovery.crons_trust, TrustState::NeedsTrust));
            (
                s.hub.selected_workspace.clone(),
                s.hub.triggers.clone(),
                s.hub.agents.clone(),
                s.hub.trigger_form.open,
                s.hub.latest_webhook_secret.clone(),
                crons_untrusted,
            )
        })
    });

    let has_ws_agents_memo = Memo::new(move |_| {
        store.with(|s| {
            let ws = s.hub.selected_workspace.as_deref().unwrap_or("");
            !ws.is_empty() && s.hub.agents.iter().any(|a| a.workspace == ws)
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
                    disabled=move || !has_ws_agents_memo.get()
                    title=move || {
                        if has_ws_agents_memo.get() {
                            "Create a cron schedule or webhook trigger"
                        } else {
                            "Create an orchestrator or worker in the Team tab first"
                        }
                    }
                    on:click=move |_| store.update(|s| {
                        let ws = s.hub.selected_workspace.as_deref().unwrap_or("");
                        let first_agent = s
                            .hub
                            .agents
                            .iter()
                            .find(|a| a.workspace == ws)
                            .map(|a| a.id.clone())
                            .unwrap_or_default();
                        if !first_agent.is_empty() {
                            open_new_trigger_form(s, first_agent);
                        }
                    })
                >
                    "+ New trigger"
                </button>
            </div>

            {move || {
                let (ws, triggers, agents, form_open, secret_banner, crons_untrusted) = trig_memo.get();
                let Some(workspace) = ws else {
                    return view! { <div class="hub-empty">"Select a workspace first."</div> }.into_any();
                };
                let trust_ws = workspace.clone();
                let review_ws = workspace.clone();
                let ws_agents: Vec<_> = agents.into_iter().filter(|a| a.workspace == workspace).collect();
                let ws_triggers: Vec<_> = triggers
                    .into_iter()
                    .filter(|t| ws_agents.iter().any(|a| a.id == t.agent_id))
                    .collect();

                view! {
                    <>
                        {crons_untrusted.then(|| {
                            view! {
                                <div class="hub-entry warn">
                                    <div>
                                        <strong>"Scheduled crons need trust"</strong>
                                        <div class="hub-muted">
                                            "Cron schedules in .meerai/config.jsonc are paused until this repository's cron config is trusted."
                                        </div>
                                    </div>
                                    <div class="hub-form-actions">
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                        workspace: trust_ws.clone(),
                                                        kind: TrustTargetKind::Crons,
                                                    });
                                                }
                                            }
                                        >
                                            "Trust crons"
                                        </button>
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| {
                                                let target = review_ws.clone();
                                                store.update(move |s| open_hub_trust_review(s, target));
                                            }
                                        >
                                            "Review trust"
                                        </button>
                                    </div>
                                </div>
                            }
                        })}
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

                        {form_open.then(|| view! {
                            <HubNewTriggerForm store=store ws_agents=ws_agents.clone() />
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
                                    let tid_copy = tr.id.clone();
                                    let tid_toggle = tr.id.clone();
                                    let tid_rot = tr.id.clone();
                                    let tid_rev = tr.id.clone();
                                    let tid_del = tr.id.clone();
                                    let webhook_path = format!("/api/hub/hooks/{}", tr.id);
                                    let webhook_path_copy = webhook_path.clone();
                                    let enabled = tr.enabled;
                                    let kind_label = if is_webhook { "webhook" } else { "schedule" };
                                    let del_label = format!("{agent_name} · {kind_label} ({})", tr.spec);
                                    view! {
                                        <article class="hub-card">
                                            <div class="hub-card-head">
                                                <div class="hub-card-title-row">
                                                    <strong>{agent_name}</strong>
                                                    <span class="hub-badge">{kind_label}</span>
                                                    <span class="hub-badge" class:ok=enabled class:warn=!enabled>
                                                        {if enabled { "enabled" } else { "disabled" }}
                                                    </span>
                                                    {tr.timezone.clone().map(|tz| view! {
                                                        <span class="hub-badge info">{tz}</span>
                                                    })}
                                                </div>
                                                <code>{tr.spec}</code>
                                            </div>
                                            <p class="hub-card-desc">{tr.prompt}</p>
                                            {is_webhook.then(|| view! {
                                                <div class="hub-catalog-row-meta">
                                                    <span>"Endpoint:"</span>
                                                    <code>{format!("POST {webhook_path}")}</code>
                                                </div>
                                            })}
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
                                                            data-trigger-id=tid_copy
                                                            on:click=move |_| {
                                                                copy_text(webhook_path_copy.clone());
                                                                store.update(|s| s.hub.notice = Some("Copied webhook path".to_owned()));
                                                            }
                                                        >
                                                            "Copy URL"
                                                        </button>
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
                                                    class="btn small danger hub-action-end"
                                                    on:click=move |_| store.update(|s| {
                                                        open_hub_confirm(
                                                            s,
                                                            HubConfirmAction::DeleteTrigger {
                                                                id: tid_del.clone(),
                                                                label: del_label.clone(),
                                                            },
                                                        );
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

#[component]
fn HubNewTriggerForm(store: StoreHandle, ws_agents: Vec<HubAgentDto>) -> impl IntoView {
    let agent_memo = Memo::new(move |_| store.with(|s| s.hub.trigger_form.agent_id.clone()));
    let kind_memo = Memo::new(move |_| store.with(|s| s.hub.trigger_form.kind));
    let spec_memo = Memo::new(move |_| store.with(|s| s.hub.trigger_form.spec.text.clone()));
    let tz_memo = Memo::new(move |_| store.with(|s| s.hub.trigger_form.timezone.text.clone()));
    let auth_memo = Memo::new(move |_| store.with(|s| s.hub.trigger_form.auth_mode));
    let prompt_memo = Memo::new(move |_| store.with(|s| s.hub.trigger_form.prompt.text.clone()));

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
                        {ws_agents.into_iter().map(|a| {
                            let aid = a.id.clone();
                            let aid_cmp = aid.clone();
                            view! {
                                <option
                                    value=aid
                                    prop:selected=move || agent_memo.get() == aid_cmp
                                >
                                    {a.name}
                                </option>
                            }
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
                        <option value="schedule" prop:selected=move || kind_memo.get() == HubTriggerKind::Schedule>"schedule"</option>
                        <option value="webhook" prop:selected=move || kind_memo.get() == HubTriggerKind::Webhook>"webhook"</option>
                    </select>
                </div>
                <div>
                    <label class="hub-label">"Spec (cron or webhook slug)"</label>
                    <input
                        type="text"
                        class="input"
                        prop:value=move || spec_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.trigger_form.spec.replace_text(v));
                        }
                    />
                </div>
                {move || (kind_memo.get() == HubTriggerKind::Schedule).then(|| view! {
                    <div>
                        <label class="hub-label">"Timezone (IANA, optional)"</label>
                        <input
                            type="text"
                            class="input"
                            placeholder="UTC (e.g. Asia/Ho_Chi_Minh)"
                            prop:value=move || tz_memo.get()
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| s.hub.trigger_form.timezone.replace_text(v));
                            }
                        />
                    </div>
                })}
                {move || (kind_memo.get() == HubTriggerKind::Webhook).then(|| view! {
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
                            <option value="bearer" prop:selected=move || auth_memo.get() == HubWebhookAuthMode::Bearer>"bearer"</option>
                            <option value="hmac_sha256" prop:selected=move || auth_memo.get() == HubWebhookAuthMode::HmacSha256>"hmac_sha256"</option>
                        </select>
                    </div>
                })}
            </div>
            <label class="hub-label">"Prompt"</label>
            <textarea
                class="input multiline"
                rows="3"
                prop:value=move || prompt_memo.get()
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| s.hub.trigger_form.prompt.replace_text(v));
                }
            ></textarea>
            <div class="hub-form-actions">
                <button
                    type="button"
                    class="btn small primary"
                    disabled=move || {
                        agent_memo.get().trim().is_empty()
                            || spec_memo.get().trim().is_empty()
                            || prompt_memo.get().trim().is_empty()
                    }
                    on:click=move |_| {
                        let form = store.with(|s| s.hub.trigger_form.clone());
                        if form.agent_id.is_empty()
                            || form.spec.text.trim().is_empty()
                            || form.prompt.text.trim().is_empty()
                        {
                            store.update(|s| {
                                s.hub.error = Some("Agent, spec, and prompt are required".to_owned());
                            });
                            return;
                        }
                        let auth = (form.kind == HubTriggerKind::Webhook).then_some(form.auth_mode);
                        let tz = (form.kind == HubTriggerKind::Schedule)
                            .then_some(form.timezone.text.trim().to_owned())
                            .filter(|s| !s.is_empty());
                        if let Some(transport) = crate::transport::current() {
                            transport.hub_create_trigger(CreateTriggerRequest {
                                agent_id: form.agent_id,
                                kind: form.kind,
                                spec: form.spec.text.trim().to_owned(),
                                timezone: tz,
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
}
