use leptos::prelude::*;
use meerai_web_protocol::hub::{
    HubAgentDto, HubAgentRole, UpdateAgentRequest, UpdateWorkspaceModelsRequest,
};

use crate::state::{format_optional_temperature, parse_optional_temperature};
use crate::store::StoreHandle;

const CUSTOM_MODEL_SENTINEL: &str = "__custom__";

#[component]
pub fn HubWorkspaceModelsCard(store: StoreHandle) -> impl IntoView {
    let data_memo = Memo::new(move |_| {
        store.with(|s| {
            let workspace = s.hub.selected_workspace.clone().unwrap_or_default();
            let ws_overview = s
                .hub
                .workspaces
                .iter()
                .find(|w| w.workspace == workspace)
                .cloned();
            let catalog_prov = s
                .hub
                .workspace_catalog
                .as_ref()
                .filter(|c| c.workspace == workspace)
                .and_then(|c| c.default_provider.clone());
            let catalog_model = s
                .hub
                .workspace_catalog
                .as_ref()
                .filter(|c| c.workspace == workspace)
                .and_then(|c| c.default_model.clone());
            let saved_provider = catalog_prov.or_else(|| {
                ws_overview
                    .as_ref()
                    .and_then(|w| w.default_provider.clone())
            });
            let saved_model = catalog_model
                .or_else(|| ws_overview.as_ref().and_then(|w| w.default_model.clone()));
            let catalog_effort = s
                .hub
                .workspace_catalog
                .as_ref()
                .filter(|c| c.workspace == workspace)
                .and_then(|c| c.default_effort.clone());
            let catalog_temp = s
                .hub
                .workspace_catalog
                .as_ref()
                .filter(|c| c.workspace == workspace)
                .and_then(|c| c.default_temperature);
            let saved_effort = catalog_effort
                .or_else(|| ws_overview.as_ref().and_then(|w| w.default_effort.clone()));
            let saved_temp =
                catalog_temp.or_else(|| ws_overview.as_ref().and_then(|w| w.default_temperature));
            let mut agents: Vec<HubAgentDto> = s
                .hub
                .agents
                .iter()
                .filter(|a| a.workspace == workspace)
                .cloned()
                .collect();
            agents.sort_by(|a, b| {
                let role_rank = |role: HubAgentRole| match role {
                    HubAgentRole::Orchestrator => 0u8,
                    HubAgentRole::Worker => 1u8,
                };
                role_rank(a.role)
                    .cmp(&role_rank(b.role))
                    .then_with(|| a.name.cmp(&b.name))
            });
            (
                workspace,
                saved_provider,
                saved_model,
                saved_effort,
                saved_temp,
                s.hub.settings.models_form.clone(),
                s.hub.settings.agent_custom_models.clone(),
                s.hub.providers.clone(),
                agents,
            )
        })
    });

    view! {
        <div class="hub-settings-card">
            {move || {
                let (
                    workspace,
                    saved_provider,
                    saved_model,
                    saved_effort,
                    saved_temp,
                    form,
                    agent_custom_models,
                    providers_resp,
                    agents,
                ) = data_memo.get();
                if workspace.is_empty() {
                    return view! { <div class="hub-empty">"Select a workspace."</div> }.into_any();
                }

                let summary_badge = match (&saved_provider, &saved_model) {
                    (Some(p), Some(m)) => format!("{p} / {m}"),
                    (Some(p), None) => format!("{p} / provider default"),
                    (None, Some(m)) => format!("Hub default / {m}"),
                    (None, None) => "Inherit Hub default".to_owned(),
                };

                let host_default_provider = providers_resp
                    .as_ref()
                    .and_then(|p| p.default_provider.clone());
                let provider_items = providers_resp
                    .as_ref()
                    .map(|p| p.providers.clone())
                    .unwrap_or_default();
                let all_models = providers_resp
                    .as_ref()
                    .map(|p| p.models.clone())
                    .unwrap_or_default();

                let sel_prov = form.default_provider.clone().unwrap_or_default();
                let filter_prov = (!sel_prov.is_empty())
                    .then_some(sel_prov.as_str())
                    .or(host_default_provider.as_deref());
                let matching_models: Vec<_> = all_models
                    .iter()
                    .filter(|m| filter_prov.is_none_or(|pid| m.provider == pid))
                    .cloned()
                    .collect();
                let sel_model = form.default_model.clone();
                let known_hit = !sel_model.trim().is_empty()
                    && matching_models.iter().any(|m| m.id == sel_model);
                let is_custom = form.custom_model_mode
                    || (!sel_model.trim().is_empty() && !known_hit);

                let ws_save = workspace.clone();
                let ws_apply = workspace.clone();
                let prov_for_save = form.default_provider.clone();
                let model_for_save = form.default_model.clone();
                let effort_for_save = form.default_effort.clone();
                let temp_for_save = form.default_temperature.text.clone();
                let prov_for_apply = form.default_provider.clone();
                let model_for_apply = form.default_model.clone();
                let effort_for_apply = form.default_effort.clone();
                let temp_for_apply = form.default_temperature.text.clone();
                let sel_effort = form.default_effort.clone().unwrap_or_default();
                let sel_temp = form.default_temperature.text.clone();
                let busy = form.busy;
                let form_error = form.error.clone();

                let submit_ws_models = move |target_ws: String,
                                             prov: Option<String>,
                                             model: String,
                                             eff: Option<String>,
                                             temp_raw: String,
                                             apply_to_agents: bool| {
                    let parsed_temp = match parse_optional_temperature(&temp_raw) {
                        Ok(val) => val,
                        Err(err) => {
                            store.update(|s| {
                                s.hub.settings.models_form.error = Some(err);
                            });
                            return;
                        }
                    };
                    if let Some(t) = crate::transport::current() {
                        t.hub_update_workspace_models(UpdateWorkspaceModelsRequest {
                            workspace: target_ws,
                            default_provider: prov,
                            default_model: (!model.trim().is_empty()).then(|| model.trim().to_owned()),
                            default_effort: eff.filter(|s| !s.trim().is_empty()),
                            default_temperature: parsed_temp,
                            apply_to_agents,
                        });
                    }
                };

                view! {
                    <>
                        <div class="hub-settings-card-head">
                            <div class="hub-settings-card-title-group">
                                <div class="hub-settings-card-title">
                                    <h4>"Provider & models"</h4>
                                    <span class="hub-badge info">{summary_badge}</span>
                                </div>
                                <p class="hub-settings-card-desc">
                                    "Configure the default provider and model for this workspace, and set per-agent models for its orchestrator and workers."
                                </p>
                            </div>
                        </div>

                        <div class="hub-inline-form">
                            <div class="hub-grid-2">
                                <div>
                                    <label class="hub-label" for="hub-ws-default-provider">"Default provider"</label>
                                    <select
                                        id="hub-ws-default-provider"
                                        class="input"
                                        disabled=busy
                                        on:change=move |ev| {
                                            let val = event_target_value(&ev);
                                            store.update(|s| {
                                                let next_prov = (!val.trim().is_empty()).then_some(val);
                                                let next_model = next_prov
                                                    .as_deref()
                                                    .and_then(|pid| {
                                                        s.hub.providers.as_ref().and_then(|resp| {
                                                            resp.providers
                                                                .iter()
                                                                .find(|p| p.id == pid)
                                                                .and_then(|p| p.default_model.clone())
                                                        })
                                                    })
                                                    .unwrap_or_default();
                                                s.hub.settings.models_form.default_provider = next_prov;
                                                s.hub.settings.models_form.default_model = next_model;
                                                s.hub.settings.models_form.custom_model_mode = false;
                                                s.hub.settings.models_form.error = None;
                                            });
                                        }
                                    >
                                        <option value="" prop:selected=sel_prov.is_empty()>
                                            {match &host_default_provider {
                                                Some(dp) => format!("Inherit Hub default ({dp})"),
                                                None => "Inherit Hub default".to_owned(),
                                            }}
                                        </option>
                                        {provider_items.iter().map(|p| {
                                            let pid = p.id.clone();
                                            let sel = sel_prov == pid;
                                            view! {
                                                <option value=pid prop:selected=sel>
                                                    {format!("{} ({})", p.display_name, p.status_badge)}
                                                </option>
                                            }
                                        }).collect_view()}
                                    </select>
                                </div>

                                <div>
                                    <label class="hub-label" for="hub-ws-default-model">"Default model"</label>
                                    <select
                                        id="hub-ws-default-model"
                                        class="input"
                                        disabled=busy
                                        on:change=move |ev| {
                                            let val = event_target_value(&ev);
                                            store.update(|s| {
                                                if val == CUSTOM_MODEL_SENTINEL {
                                                    s.hub.settings.models_form.custom_model_mode = true;
                                                } else {
                                                    s.hub.settings.models_form.custom_model_mode = false;
                                                    s.hub.settings.models_form.default_model = val;
                                                }
                                                s.hub.settings.models_form.error = None;
                                            });
                                        }
                                    >
                                        <option value="" prop:selected=!is_custom && sel_model.trim().is_empty()>
                                            "Use provider default"
                                        </option>
                                        {matching_models.iter().map(|m| {
                                            let mid = m.id.clone();
                                            let sel = !is_custom && sel_model == mid;
                                            view! {
                                                <option value=mid.clone() prop:selected=sel>
                                                    {format!("{} ({})", m.display_name, mid)}
                                                </option>
                                            }
                                        }).collect_view()}
                                        <option value=CUSTOM_MODEL_SENTINEL prop:selected=is_custom>
                                            "Custom model ID…"
                                        </option>
                                    </select>
                                </div>
                            </div>

                            {is_custom.then(|| {
                                let custom_val = sel_model.clone();
                                view! {
                                    <div>
                                        <label class="hub-label" for="hub-ws-custom-model">"Custom default model ID"</label>
                                        <input
                                            id="hub-ws-custom-model"
                                            type="text"
                                            class="input"
                                            placeholder="e.g. claude-sonnet-4-5 or provider/model"
                                            disabled=busy
                                            prop:value=custom_val
                                            on:input=move |ev| {
                                                let val = event_target_value(&ev);
                                                store.update(|s| {
                                                    s.hub.settings.models_form.default_model = val;
                                                    s.hub.settings.models_form.error = None;
                                                });
                                            }
                                        />
                                    </div>
                                }
                            })}

                            <div class="hub-grid-2">
                                <div>
                                    <label class="hub-label" for="hub-ws-default-effort">"Default effort"</label>
                                    <select
                                        id="hub-ws-default-effort"
                                        class="input"
                                        disabled=busy
                                        on:change=move |ev| {
                                            let val = event_target_value(&ev);
                                            store.update(|s| {
                                                s.hub.settings.models_form.default_effort =
                                                    (!val.trim().is_empty()).then_some(val);
                                                s.hub.settings.models_form.error = None;
                                            });
                                        }
                                    >
                                        <option value="" prop:selected=sel_effort.is_empty()>
                                            "Provider default"
                                        </option>
                                        <option value="low" prop:selected=sel_effort == "low">"low"</option>
                                        <option value="medium" prop:selected=sel_effort == "medium">"medium"</option>
                                        <option value="high" prop:selected=sel_effort == "high">"high"</option>
                                        <option value="xhigh" prop:selected=sel_effort == "xhigh">"xhigh"</option>
                                        <option value="max" prop:selected=sel_effort == "max">"max"</option>
                                    </select>
                                </div>
                                <div>
                                    <label class="hub-label" for="hub-ws-default-temperature">"Default temperature (0.0–2.0)"</label>
                                    <input
                                        id="hub-ws-default-temperature"
                                        type="text"
                                        inputmode="decimal"
                                        class="input"
                                        placeholder="Provider default"
                                        disabled=busy
                                        prop:value=sel_temp
                                        on:input=move |ev| {
                                            let val = event_target_value(&ev);
                                            store.update(|s| {
                                                s.hub.settings.models_form.default_temperature.replace_text(val);
                                                s.hub.settings.models_form.error = None;
                                            });
                                        }
                                    />
                                </div>
                            </div>

                            {form_error.map(|err| view! { <div class="hub-error">{err}</div> })}

                            <div class="hub-inline-form-foot">
                                <span class="hub-field-hint">
                                    "Agents without overrides automatically inherit these workspace defaults."
                                </span>
                                <div class="hub-inline-form-foot-actions">
                                    <button
                                        type="button"
                                        class="btn small"
                                        disabled=busy
                                        title="Save workspace defaults and reset every agent in this workspace to inherit them"
                                        on:click=move |_| {
                                            submit_ws_models(
                                                ws_apply.clone(),
                                                prov_for_apply.clone(),
                                                model_for_apply.clone(),
                                                effort_for_apply.clone(),
                                                temp_for_apply.clone(),
                                                true,
                                            );
                                        }
                                    >
                                        "Apply to all agents"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn small primary"
                                        disabled=busy
                                        on:click=move |_| {
                                            submit_ws_models(
                                                ws_save.clone(),
                                                prov_for_save.clone(),
                                                model_for_save.clone(),
                                                effort_for_save.clone(),
                                                temp_for_save.clone(),
                                                false,
                                            );
                                        }
                                    >
                                        {if busy { "Saving…" } else { "Save workspace default" }}
                                    </button>
                                </div>
                            </div>
                        </div>

                        {(!agents.is_empty()).then(|| {
                            let rows = agents
                                .into_iter()
                                .map(|agent| {
                                    let is_custom_agent = agent_custom_models.contains(&agent.id);
                                    agent_model_row(
                                        store,
                                        agent,
                                        saved_provider.as_deref(),
                                        saved_model.as_deref(),
                                        saved_effort.as_deref(),
                                        saved_temp,
                                        host_default_provider.as_deref(),
                                        &provider_items,
                                        &all_models,
                                        is_custom_agent,
                                    )
                                })
                                .collect_view();
                            view! {
                                <div class="hub-settings-list">
                                    {rows}
                                </div>
                            }
                        })}
                    </>
                }
                .into_any()
            }}
        </div>
    }
}

#[allow(clippy::too_many_arguments)]
fn agent_model_row(
    store: StoreHandle,
    agent: HubAgentDto,
    ws_provider: Option<&str>,
    ws_model: Option<&str>,
    ws_effort: Option<&str>,
    ws_temperature: Option<f32>,
    host_default_provider: Option<&str>,
    provider_items: &[meerai_web_protocol::ProviderItemDto],
    all_models: &[meerai_web_protocol::ModelItemDto],
    custom_mode_flag: bool,
) -> impl IntoView {
    let agent_id_prov = agent.id.clone();
    let agent_id_model = agent.id.clone();
    let agent_id_custom = agent.id.clone();
    let agent_id_cancel = agent.id.clone();
    let agent_id_effort = agent.id.clone();
    let agent_id_temp = agent.id.clone();
    let role_label = match agent.role {
        HubAgentRole::Orchestrator => "Manager",
        HubAgentRole::Worker => "Worker",
    };
    let role_class = match agent.role {
        HubAgentRole::Orchestrator => "hub-badge role-orch",
        HubAgentRole::Worker => "hub-badge role-worker",
    };

    let sel_prov = agent.provider.clone().unwrap_or_default();
    let sel_model = agent.model.clone().unwrap_or_default();
    let sel_effort = agent.effort.clone().unwrap_or_default();
    let temp_draft = RwSignal::new(format_optional_temperature(agent.temperature));
    let saved_temp_str = format_optional_temperature(agent.temperature);
    let temp_placeholder = match ws_temperature {
        Some(t) => format!("ws ({})", format_optional_temperature(Some(t))),
        None => "Temp (ws)".to_owned(),
    };
    let effort_inherit_label = match ws_effort {
        Some(e) => format!("Effort: inherit ({e})"),
        None => "Effort: inherit".to_owned(),
    };
    let effective_prov = (!sel_prov.is_empty())
        .then_some(sel_prov.as_str())
        .or(ws_provider)
        .or(host_default_provider);
    let agent_models: Vec<_> = all_models
        .iter()
        .filter(|m| effective_prov.is_none_or(|pid| m.provider == pid))
        .cloned()
        .collect();
    let known_hit = !sel_model.trim().is_empty() && agent_models.iter().any(|m| m.id == sel_model);
    let is_custom = custom_mode_flag || (!sel_model.trim().is_empty() && !known_hit);

    let effective_summary = match (&agent.provider, &agent.model) {
        (Some(p), Some(m)) => format!("{p} / {m}"),
        (Some(p), None) => format!("{p} / provider default"),
        (None, Some(m)) => {
            let p = ws_provider.unwrap_or("default");
            format!("{p} / {m}")
        }
        (None, None) => match (ws_provider, ws_model) {
            (Some(p), Some(m)) => format!("inherits {p} / {m}"),
            (Some(p), None) => format!("inherits {p} / provider default"),
            (None, Some(m)) => format!("inherits Hub default / {m}"),
            (None, None) => "inherits Hub default".to_owned(),
        },
    };

    let custom_draft = RwSignal::new(sel_model.clone());
    let custom_mode_saved_model = agent.model.clone();

    view! {
        <div class="hub-catalog-row">
            <div class="hub-catalog-row-main">
                <div class="hub-picker-title-row">
                    <strong>{agent.name}</strong>
                    <span class=role_class>{role_label}</span>
                    <span class="hub-badge info">{effective_summary}</span>
                </div>
                {is_custom.then(|| {
                    view! {
                        <div class="hub-inline-add">
                            <input
                                type="text"
                                class="input"
                                placeholder="Custom model ID"
                                prop:value=move || custom_draft.get()
                                on:input=move |ev| custom_draft.set(event_target_value(&ev))
                            />
                            <button
                                type="button"
                                class="btn small primary"
                                on:click=move |_| {
                                    let val = custom_draft.get().trim().to_owned();
                                    let next_model = (!val.is_empty()).then_some(val);
                                    store.update(|s| {
                                        s.hub.settings.agent_custom_models.remove(&agent_id_custom);
                                    });
                                    if let Some(t) = crate::transport::current() {
                                        t.hub_update_agent(
                                            agent_id_custom.clone(),
                                            UpdateAgentRequest {
                                                model: Some(next_model),
                                                ..Default::default()
                                            },
                                        );
                                    }
                                }
                            >
                                "Save"
                            </button>
                            <button
                                type="button"
                                class="btn small"
                                on:click=move |_| {
                                    custom_draft.set(custom_mode_saved_model.clone().unwrap_or_default());
                                    store.update(|s| {
                                        s.hub.settings.agent_custom_models.remove(&agent_id_cancel);
                                    });
                                }
                            >
                                "Cancel"
                            </button>
                        </div>
                    }
                })}
            </div>
            <div class="hub-row-actions">
                <select
                    class="input"
                    aria-label="Agent provider"
                    on:change=move |ev| {
                        let val = event_target_value(&ev);
                        let next_prov = (!val.trim().is_empty()).then_some(val);
                        store.update(|s| {
                            s.hub.settings.agent_custom_models.remove(&agent_id_prov);
                        });
                        if let Some(t) = crate::transport::current() {
                            t.hub_update_agent(
                                agent_id_prov.clone(),
                                UpdateAgentRequest {
                                    provider: Some(next_prov),
                                    model: Some(None),
                                    ..Default::default()
                                },
                            );
                        }
                    }
                >
                    <option value="" prop:selected=sel_prov.is_empty()>
                        "Workspace default"
                    </option>
                    {provider_items.iter().map(|p| {
                        let pid = p.id.clone();
                        let sel = sel_prov == pid;
                        view! {
                            <option value=pid prop:selected=sel>
                                {p.display_name.clone()}
                            </option>
                        }
                    }).collect_view()}
                </select>
                <select
                    class="input"
                    aria-label="Agent model"
                    on:change=move |ev| {
                        let val = event_target_value(&ev);
                        if val == CUSTOM_MODEL_SENTINEL {
                            store.update(|s| {
                                s.hub.settings.agent_custom_models.insert(agent_id_model.clone());
                            });
                            return;
                        }
                        let next_model = (!val.trim().is_empty()).then_some(val);
                        store.update(|s| {
                            s.hub.settings.agent_custom_models.remove(&agent_id_model);
                        });
                        if let Some(t) = crate::transport::current() {
                            t.hub_update_agent(
                                agent_id_model.clone(),
                                UpdateAgentRequest {
                                    model: Some(next_model),
                                    ..Default::default()
                                },
                            );
                        }
                    }
                >
                    <option value="" prop:selected=!is_custom && sel_model.trim().is_empty()>
                        {if sel_prov.is_empty() {
                            "Workspace default"
                        } else {
                            "Provider default"
                        }}
                    </option>
                    {agent_models.iter().map(|m| {
                        let mid = m.id.clone();
                        let sel = !is_custom && sel_model == mid;
                        view! {
                            <option value=mid.clone() prop:selected=sel>
                                {format!("{} ({})", m.display_name, mid)}
                            </option>
                        }
                    }).collect_view()}
                    <option value=CUSTOM_MODEL_SENTINEL prop:selected=is_custom>
                        "Custom model ID…"
                    </option>
                </select>
                <div class="hub-sampling-controls">
                    <select
                        class="input"
                        aria-label="Agent reasoning effort"
                        on:change=move |ev| {
                            let val = event_target_value(&ev);
                            let next_effort = (!val.trim().is_empty()).then_some(val);
                            if let Some(t) = crate::transport::current() {
                                t.hub_update_agent(
                                    agent_id_effort.clone(),
                                    UpdateAgentRequest {
                                        effort: Some(next_effort),
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                    >
                        <option value="" prop:selected=sel_effort.is_empty()>
                            {effort_inherit_label}
                        </option>
                        <option value="low" prop:selected=sel_effort == "low">"low"</option>
                        <option value="medium" prop:selected=sel_effort == "medium">"medium"</option>
                        <option value="high" prop:selected=sel_effort == "high">"high"</option>
                        <option value="xhigh" prop:selected=sel_effort == "xhigh">"xhigh"</option>
                        <option value="max" prop:selected=sel_effort == "max">"max"</option>
                    </select>
                    <input
                        type="text"
                        inputmode="decimal"
                        class="input hub-temp-input"
                        aria-label="Agent temperature"
                        placeholder=temp_placeholder
                        title="Temperature (0.0–2.0). Leave empty to inherit workspace default."
                        prop:value=move || temp_draft.get()
                        on:input=move |ev| {
                            temp_draft.set(event_target_value(&ev));
                        }
                        on:change=move |_| {
                            let raw = temp_draft.get();
                            if raw.trim() == saved_temp_str {
                                return;
                            }
                            match parse_optional_temperature(&raw) {
                                Ok(next_temp) => {
                                    store.update(|s| {
                                        s.hub.settings.models_form.error = None;
                                    });
                                    if let Some(t) = crate::transport::current() {
                                        t.hub_update_agent(
                                            agent_id_temp.clone(),
                                            UpdateAgentRequest {
                                                temperature: Some(next_temp),
                                                ..Default::default()
                                            },
                                        );
                                    }
                                }
                                Err(err) => {
                                    store.update(|s| {
                                        s.hub.settings.models_form.error = Some(err);
                                    });
                                }
                            }
                        }
                    />
                </div>
            </div>
        </div>
    }
}
