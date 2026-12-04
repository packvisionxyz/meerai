use leptos::prelude::*;
use meerai_web_protocol::hub::{HubAgentRole, UpdateAgentRequest, UpdateWorkspaceModelsRequest};

use crate::state::{
    format_optional_temperature, model_combo_options, parse_optional_temperature,
    provider_combo_options,
};
use crate::store::StoreHandle;
use crate::views::combobox::AutocompleteSelect;

#[component]
pub fn HubWorkspaceModelsCard(store: StoreHandle) -> impl IntoView {
    let selected_ws_memo =
        Memo::new(move |_| store.with(|s| s.hub.selected_workspace.clone().unwrap_or_default()));

    view! {
        <div class="hub-card hub-settings-card">
            {move || {
                let workspace = selected_ws_memo.get();
                if workspace.is_empty() {
                    return view! { <div class="hub-empty">"Select a workspace."</div> }.into_any();
                }

                let ws_saved_memo = Memo::new({
                    let ws = workspace.clone();
                    move |_| {
                        store.with(|s| {
                            let ws_overview = s.hub.workspaces.iter().find(|w| w.workspace == ws);
                            let catalog = s
                                .hub
                                .workspace_catalog
                                .as_ref()
                                .filter(|c| c.workspace == ws);
                            let saved_provider = catalog
                                .and_then(|c| c.default_provider.clone())
                                .or_else(|| ws_overview.and_then(|w| w.default_provider.clone()));
                            let saved_model = catalog
                                .and_then(|c| c.default_model.clone())
                                .or_else(|| ws_overview.and_then(|w| w.default_model.clone()));
                            let saved_effort = catalog
                                .and_then(|c| c.default_effort.clone())
                                .or_else(|| ws_overview.and_then(|w| w.default_effort.clone()));
                            let saved_temp = catalog
                                .and_then(|c| c.default_temperature)
                                .or_else(|| ws_overview.and_then(|w| w.default_temperature));
                            (saved_provider, saved_model, saved_effort, saved_temp)
                        })
                    }
                });

                let summary_badge_memo = Memo::new(move |_| {
                    let (saved_provider, saved_model, _, _) = ws_saved_memo.get();
                    match (&saved_provider, &saved_model) {
                        (Some(p), Some(m)) => format!("{p} / {m}"),
                        (Some(p), None) => format!("{p} / provider default"),
                        (None, Some(m)) => format!("Hub default / {m}"),
                        (None, None) => "Inherit Hub default".to_owned(),
                    }
                });

                let busy_memo = Memo::new(move |_| store.with(|s| s.hub.settings.models_form.busy));
                let error_memo =
                    Memo::new(move |_| store.with(|s| s.hub.settings.models_form.error.clone()));

                let default_provider_sig = Signal::derive(move || {
                    store.with(|s| {
                        s.hub
                            .settings
                            .models_form
                            .default_provider
                            .clone()
                            .unwrap_or_default()
                    })
                });
                let default_provider_opts = Signal::derive(move || {
                    store.with(|s| {
                        let host_default = s
                            .hub
                            .providers
                            .as_ref()
                            .and_then(|p| p.default_provider.as_deref());
                        let reset_label = match host_default {
                            Some(dp) => format!("Inherit Hub default ({dp})"),
                            None => "Inherit Hub default".to_owned(),
                        };
                        provider_combo_options(
                            s.hub.providers.as_ref(),
                            s.hub.settings.models_form.default_provider.as_deref(),
                            Some(&reset_label),
                        )
                    })
                });

                let default_model_sig = Signal::derive(move || {
                    store.with(|s| s.hub.settings.models_form.default_model.clone())
                });
                let default_model_opts = Signal::derive(move || {
                    store.with(|s| {
                        let host_default = s
                            .hub
                            .providers
                            .as_ref()
                            .and_then(|p| p.default_provider.as_deref());
                        let form_prov = s
                            .hub
                            .settings
                            .models_form
                            .default_provider
                            .as_deref()
                            .filter(|p| !p.is_empty());
                        let effective = form_prov.or(host_default);
                        model_combo_options(
                            s.hub.providers.as_ref(),
                            effective,
                            Some("Use provider default"),
                        )
                    })
                });

                let sel_effort_memo = Memo::new(move |_| {
                    store.with(|s| {
                        s.hub
                            .settings
                            .models_form
                            .default_effort
                            .clone()
                            .unwrap_or_default()
                    })
                });
                let temp_value_memo = Memo::new(move |_| {
                    store.with(|s| s.hub.settings.models_form.default_temperature.text.clone())
                });

                let agent_ids_memo = Memo::new({
                    let ws = workspace.clone();
                    move |_| {
                        store.with(|s| {
                            let mut agents: Vec<_> = s
                                .hub
                                .agents
                                .iter()
                                .filter(|a| a.workspace == ws)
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
                            agents.into_iter().map(|a| a.id).collect::<Vec<_>>()
                        })
                    }
                });

                let submit_ws_models = {
                    let ws = workspace.clone();
                    move |apply_to_agents: bool| {
                        let (prov, model, eff, temp_raw) = store.with(|s| {
                            (
                                s.hub.settings.models_form.default_provider.clone(),
                                s.hub.settings.models_form.default_model.clone(),
                                s.hub.settings.models_form.default_effort.clone(),
                                s.hub.settings.models_form.default_temperature.text.clone(),
                            )
                        });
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
                                workspace: ws.clone(),
                                default_provider: prov,
                                default_model: (!model.trim().is_empty())
                                    .then(|| model.trim().to_owned()),
                                default_effort: eff.filter(|s| !s.trim().is_empty()),
                                default_temperature: parsed_temp,
                                apply_to_agents,
                            });
                        }
                    }
                };
                let submit_apply = submit_ws_models.clone();
                let submit_save = submit_ws_models;

                view! {
                    <>
                        <div class="hub-settings-card-head">
                            <div class="hub-settings-card-title-group">
                                <div class="hub-settings-card-title">
                                    <h4>"Provider & models"</h4>
                                    <span class="hub-badge info">{move || summary_badge_memo.get()}</span>
                                </div>
                                <p class="hub-settings-card-desc">
                                    "Configure the default provider and model for this workspace, and set per-agent models for its orchestrator and workers."
                                </p>
                            </div>
                        </div>

                        <div class="hub-inline-form">
                            <div class="hub-grid-2">
                                <div class="hub-field">
                                    <label class="hub-label" for="hub-ws-default-provider">"Default provider"</label>
                                    <AutocompleteSelect
                                        id="hub-ws-default-provider"
                                        aria_label="Default provider"
                                        value=default_provider_sig
                                        options=default_provider_opts
                                        disabled=Signal::derive(move || busy_memo.get())
                                        allow_custom=false
                                        on_select=Callback::new(move |val: String| {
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
                                        })
                                    />
                                </div>

                                <div class="hub-field">
                                    <label class="hub-label" for="hub-ws-default-model">"Default model"</label>
                                    <AutocompleteSelect
                                        id="hub-ws-default-model"
                                        aria_label="Default model"
                                        value=default_model_sig
                                        options=default_model_opts
                                        disabled=Signal::derive(move || busy_memo.get())
                                        allow_custom=true
                                        commit_custom_on_blur=true
                                        on_select=Callback::new(move |val: String| {
                                            store.update(|s| {
                                                let trimmed = val.trim().to_owned();
                                                let host_default = s
                                                    .hub
                                                    .providers
                                                    .as_ref()
                                                    .and_then(|p| p.default_provider.as_deref());
                                                let eff_prov = s
                                                    .hub
                                                    .settings
                                                    .models_form
                                                    .default_provider
                                                    .as_deref()
                                                    .filter(|p| !p.is_empty())
                                                    .or(host_default);
                                                let known_hit = !trimmed.is_empty()
                                                    && s.hub.providers.as_ref().is_some_and(|p| {
                                                        p.models.iter().any(|m| {
                                                            eff_prov.is_none_or(|pid| m.provider == pid)
                                                                && m.id == trimmed
                                                        })
                                                    });
                                                s.hub.settings.models_form.default_model = trimmed.clone();
                                                s.hub.settings.models_form.custom_model_mode =
                                                    !trimmed.is_empty() && !known_hit;
                                                s.hub.settings.models_form.error = None;
                                            });
                                        })
                                    />
                                </div>
                            </div>

                            <div class="hub-grid-2">
                                <div class="hub-field">
                                    <label class="hub-label" for="hub-ws-default-effort">"Default effort"</label>
                                    <select
                                        id="hub-ws-default-effort"
                                        class="input"
                                        disabled=move || busy_memo.get()
                                        on:change=move |ev| {
                                            let val = event_target_value(&ev);
                                            store.update(|s| {
                                                s.hub.settings.models_form.default_effort =
                                                    (!val.trim().is_empty()).then_some(val);
                                                s.hub.settings.models_form.error = None;
                                            });
                                        }
                                    >
                                        {move || {
                                            let sel_effort = sel_effort_memo.get();
                                            view! {
                                                <>
                                                    <option value="" prop:selected=sel_effort.is_empty()>
                                                        "Provider default"
                                                    </option>
                                                    <option value="low" prop:selected=sel_effort == "low">"low"</option>
                                                    <option value="medium" prop:selected=sel_effort == "medium">"medium"</option>
                                                    <option value="high" prop:selected=sel_effort == "high">"high"</option>
                                                    <option value="xhigh" prop:selected=sel_effort == "xhigh">"xhigh"</option>
                                                    <option value="max" prop:selected=sel_effort == "max">"max"</option>
                                                </>
                                            }
                                        }}
                                    </select>
                                </div>
                                <div class="hub-field">
                                    <label class="hub-label" for="hub-ws-default-temperature">"Default temperature (0.0–2.0)"</label>
                                    <input
                                        id="hub-ws-default-temperature"
                                        type="text"
                                        inputmode="decimal"
                                        class="input"
                                        placeholder="Provider default"
                                        disabled=move || busy_memo.get()
                                        prop:value=move || temp_value_memo.get()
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

                            {move || error_memo.get().map(|err| view! { <div class="hub-entry error" role="alert">{err}</div> })}

                            <div class="hub-inline-form-foot">
                                <span class="hub-field-hint">
                                    "Agents without overrides automatically inherit these workspace defaults."
                                </span>
                                <div class="hub-inline-form-foot-actions">
                                    <button
                                        type="button"
                                        class="btn small"
                                        disabled=move || busy_memo.get()
                                        title="Save workspace defaults and reset every agent in this workspace to inherit them"
                                        on:click=move |_| submit_apply(true)
                                    >
                                        "Apply to all agents"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn small primary"
                                        disabled=move || busy_memo.get()
                                        on:click=move |_| submit_save(false)
                                    >
                                        {move || if busy_memo.get() { "Saving…" } else { "Save workspace default" }}
                                    </button>
                                </div>
                            </div>
                        </div>

                        <Show when=move || !agent_ids_memo.get().is_empty()>
                            <div class="hub-settings-list">
                                <For
                                    each=move || agent_ids_memo.get()
                                    key=|id| id.clone()
                                    children=move |agent_id| {
                                        agent_model_row(store, agent_id, ws_saved_memo)
                                    }
                                />
                            </div>
                        </Show>
                    </>
                }
                .into_any()
            }}
        </div>
    }
}

fn agent_model_row(
    store: StoreHandle,
    agent_id: String,
    ws_saved_memo: Memo<(Option<String>, Option<String>, Option<String>, Option<f32>)>,
) -> impl IntoView {
    let agent_id_memo = agent_id.clone();
    let agent_memo = Memo::new(move |_| {
        store.with(|s| s.hub.agents.iter().find(|a| a.id == agent_id_memo).cloned())
    });

    let temp_draft = RwSignal::new(
        agent_memo
            .get_untracked()
            .map(|a| format_optional_temperature(a.temperature))
            .unwrap_or_default(),
    );
    Effect::new(move |_| {
        if let Some(a) = agent_memo.get() {
            temp_draft.set(format_optional_temperature(a.temperature));
        }
    });

    let agent_prov_sig = Signal::derive(move || {
        agent_memo
            .get()
            .and_then(|a| a.provider)
            .unwrap_or_default()
    });
    let agent_prov_opts = Signal::derive(move || {
        store.with(|s| {
            let active = agent_memo.get().and_then(|a| a.provider);
            provider_combo_options(
                s.hub.providers.as_ref(),
                active.as_deref(),
                Some("Workspace default"),
            )
        })
    });

    let agent_model_sig =
        Signal::derive(move || agent_memo.get().and_then(|a| a.model).unwrap_or_default());
    let agent_model_opts = Signal::derive(move || {
        store.with(|s| {
            let agent_prov = agent_memo.get().and_then(|a| a.provider);
            let (ws_provider, _, _, _) = ws_saved_memo.get();
            let host_default = s
                .hub
                .providers
                .as_ref()
                .and_then(|p| p.default_provider.clone());
            let reset_label = if agent_prov.as_deref().is_none_or(str::is_empty) {
                "Workspace default"
            } else {
                "Provider default"
            };
            let effective = agent_prov
                .filter(|p| !p.is_empty())
                .or(ws_provider)
                .or(host_default);
            model_combo_options(
                s.hub.providers.as_ref(),
                effective.as_deref(),
                Some(reset_label),
            )
        })
    });

    let agent_id_prov = agent_id.clone();
    let agent_id_model = agent_id.clone();
    let agent_id_effort = agent_id.clone();
    let agent_id_temp = agent_id;

    view! {
        <div class="hub-catalog-row hub-agent-model-row">
            <div class="hub-catalog-row-main">
                <div class="hub-picker-title-row">
                    <strong>{move || agent_memo.get().map(|a| a.name).unwrap_or_default()}</strong>
                    {move || agent_memo.get().map(|a| {
                        let (role_label, role_class) = match a.role {
                            HubAgentRole::Orchestrator => ("Manager", "hub-badge role-orch"),
                            HubAgentRole::Worker => ("Worker", "hub-badge role-worker"),
                        };
                        let (ws_provider, ws_model, _, _) = ws_saved_memo.get();
                        let summary = match (&a.provider, &a.model) {
                            (Some(p), Some(m)) => format!("{p} / {m}"),
                            (Some(p), None) => format!("{p} / provider default"),
                            (None, Some(m)) => {
                                let p = ws_provider.as_deref().unwrap_or("default");
                                format!("{p} / {m}")
                            }
                            (None, None) => match (ws_provider.as_deref(), ws_model.as_deref()) {
                                (Some(p), Some(m)) => format!("inherits {p} / {m}"),
                                (Some(p), None) => format!("inherits {p} / provider default"),
                                (None, Some(m)) => format!("inherits Hub default / {m}"),
                                (None, None) => "inherits Hub default".to_owned(),
                            },
                        };
                        view! {
                            <>
                                <span class=role_class>{role_label}</span>
                                <span class="hub-badge info">{summary}</span>
                            </>
                        }
                    })}
                </div>
            </div>
            <div class="hub-agent-model-controls">
                <AutocompleteSelect
                    aria_label="Agent provider"
                    value=agent_prov_sig
                    options=agent_prov_opts
                    allow_custom=false
                    on_select=Callback::new(move |val: String| {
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
                    })
                />
                <AutocompleteSelect
                    aria_label="Agent model"
                    value=agent_model_sig
                    options=agent_model_opts
                    allow_custom=true
                    commit_custom_on_blur=false
                    on_select=Callback::new(move |val: String| {
                        let trimmed = val.trim().to_owned();
                        let next_model = (!trimmed.is_empty()).then_some(trimmed);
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
                    })
                />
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
                    {move || {
                        let sel_effort = agent_memo
                            .get()
                            .and_then(|a| a.effort)
                            .unwrap_or_default();
                        let (_, _, ws_effort, _) = ws_saved_memo.get();
                        let effort_inherit_label = match ws_effort {
                            Some(e) => format!("Effort: inherit ({e})"),
                            None => "Effort: inherit".to_owned(),
                        };
                        view! {
                            <>
                                <option value="" prop:selected=sel_effort.is_empty()>
                                    {effort_inherit_label}
                                </option>
                                <option value="low" prop:selected=sel_effort == "low">"low"</option>
                                <option value="medium" prop:selected=sel_effort == "medium">"medium"</option>
                                <option value="high" prop:selected=sel_effort == "high">"high"</option>
                                <option value="xhigh" prop:selected=sel_effort == "xhigh">"xhigh"</option>
                                <option value="max" prop:selected=sel_effort == "max">"max"</option>
                            </>
                        }
                    }}
                </select>
                <input
                    type="text"
                    inputmode="decimal"
                    class="input hub-temp-input"
                    aria-label="Agent temperature"
                    placeholder=move || {
                        let (_, _, _, ws_temp) = ws_saved_memo.get();
                        match ws_temp {
                            Some(t) => format!("ws ({})", format_optional_temperature(Some(t))),
                            None => "Temp (ws)".to_owned(),
                        }
                    }
                    title="Temperature (0.0–2.0). Leave empty to inherit workspace default."
                    prop:value=move || temp_draft.get()
                    on:input=move |ev| {
                        temp_draft.set(event_target_value(&ev));
                    }
                    on:change=move |_| {
                        let raw = temp_draft.get();
                        let saved_temp_str = agent_memo
                            .get_untracked()
                            .map(|a| format_optional_temperature(a.temperature))
                            .unwrap_or_default();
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
    }
}
