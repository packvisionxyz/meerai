use super::*;
use meerai_web_protocol::hub::{
    CreateAgentRequest, HubAgentRole, HubCostWindow, HubDirAccess, HubNotifyMode,
    HubPermissionLevel, HubToolProfile, HubWorkspaceIsolation, UpdateAgentRequest,
};

use crate::state::{
    HubCapabilityPickerKind, ORCHESTRATOR_DELEGATE_ONLY_TOOLS, allow_all_agent_form_ask_grants,
    apply_worker_template_to_form, auto_mode_asking_grants, close_hub_agent_form,
    format_optional_temperature, model_combo_options, open_capability_picker,
    parse_optional_temperature, provider_combo_options, set_agent_form_approval_mode,
    worker_mcp_ceiling_notice, workspace_default_sampling,
};
use crate::views::combobox::AutocompleteSelect;

#[component]
pub(super) fn HubAgentModal(store: StoreHandle) -> impl IntoView {
    let editing_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.editing_agent_id.clone()));
    let role_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.role));
    let workspace_memo =
        Memo::new(move |_| store.with(|s| s.hub.selected_workspace.clone().unwrap_or_default()));
    let templates_memo = Memo::new(move |_| store.with(|s| s.hub.worker_templates.clone()));
    let selected_template_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.selected_template.clone()));
    let provider_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.provider.clone().unwrap_or_default()));
    let model_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.model.text.clone()));
    let ws_provider_memo = Memo::new(move |_| {
        store.with(|s| {
            let ws = s.hub.selected_workspace.as_deref().unwrap_or_default();
            s.hub
                .workspace_catalog
                .as_ref()
                .filter(|c| c.workspace == ws)
                .and_then(|c| c.default_provider.clone())
                .or_else(|| {
                    s.hub
                        .workspaces
                        .iter()
                        .find(|w| w.workspace == ws)
                        .and_then(|w| w.default_provider.clone())
                })
                .or_else(|| {
                    s.hub
                        .providers
                        .as_ref()
                        .and_then(|p| p.default_provider.clone())
                })
        })
    });
    let provider_options_sig = Signal::derive(move || {
        store.with(|s| {
            provider_combo_options(
                s.hub.providers.as_ref(),
                s.hub.agent_form.provider.as_deref(),
                Some("Inherit workspace default"),
            )
        })
    });
    let model_options_sig = Signal::derive(move || {
        store.with(|s| {
            let sel_prov = provider_memo.get();
            let ws_prov = ws_provider_memo.get();
            let effective = (!sel_prov.is_empty())
                .then_some(sel_prov.as_str())
                .or(ws_prov.as_deref());
            model_combo_options(
                s.hub.providers.as_ref(),
                effective,
                Some("Use provider default"),
            )
        })
    });
    let effort_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.effort.clone().unwrap_or_default()));
    let temp_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.temperature.text.clone()));
    let ws_sampling_memo = Memo::new(move |_| {
        store.with(|s| {
            let ws = s.hub.selected_workspace.as_deref().unwrap_or_default();
            workspace_default_sampling(&s.hub, ws)
        })
    });
    let name_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.name.text.clone()));
    let approval_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.approval_mode.clone()));
    let delegate_only_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.delegate_only));
    let profile_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.tool_profile));
    let isolation_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.workspace_isolation));
    let notify_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.notify_manager));
    let advanced_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.advanced_open));
    let deadline_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.run_deadline_secs.text.clone()));
    let max_cost_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.max_cost_usd.text.clone()));
    let cost_window_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.cost_window));
    let instructions_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.instructions.text.clone()));
    let mcp_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.mcp_servers.clone()));
    let mcp_ceiling_memo = Memo::new(move |_| store.with(|s| worker_mcp_ceiling_notice(&s.hub)));
    let dirs_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.working_dirs.clone()));
    let subagents_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.subagents.clone()));
    let tools_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.tools.clone()));
    let env_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.env_vars.clone()));
    let net_mode_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.network_mode));
    let net_allowlist_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.network_allowlist.text.clone()));
    let auto_asking_memo = Memo::new(move |_| store.with(|s| auto_mode_asking_grants(&s.hub)));
    let error_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.error.clone()));

    let title = move || match (editing_memo.get().is_some(), role_memo.get()) {
        (true, HubAgentRole::Orchestrator) => "Configure orchestrator".to_owned(),
        (false, HubAgentRole::Orchestrator) => "Create orchestrator".to_owned(),
        (true, HubAgentRole::Worker) => "Configure worker".to_owned(),
        (false, HubAgentRole::Worker) => "New worker".to_owned(),
    };

    let open_picker = move |kind: HubCapabilityPickerKind| {
        let ws = store.with(|s| {
            s.hub
                .workspace_catalog
                .is_none()
                .then(|| s.hub.selected_workspace.clone())
                .flatten()
        });
        if let Some(path) = ws
            && !path.is_empty()
            && let Some(t) = crate::transport::current()
        {
            t.hub_fetch_workspace_catalog(path);
        }
        store.update(|s| open_capability_picker(s, kind));
    };

    let body = view! {
        <div
            class="modal-form hub-form-grid"
            data-no-autofocus=move || editing_memo.get().is_some().then_some("true")
        >
            <div class="hub-agent-role-banner">
                {move || match role_memo.get() {
                    HubAgentRole::Orchestrator => view! {
                        <div class="hub-card-meta">
                            <span class="hub-badge role-orch">"Orchestrator · Workspace Manager"</span>
                            <span class="hub-badge fixed">"Approval: Auto (fixed)"</span>
                            <span>{format!("Workspace: {}", workspace_memo.get())}</span>
                        </div>
                    }.into_any(),
                    HubAgentRole::Worker => view! {
                        <div class="hub-card-meta">
                            <span class="hub-badge role-worker">"Worker · Delegated Specialist"</span>
                            <span>{format!("Workspace: {}", workspace_memo.get())}</span>
                        </div>
                    }.into_any(),
                }}
            </div>

            {move || error_memo.get().map(|msg| view! {
                <div class="banner error" role="alert">{msg}</div>
            })}

            {move || {
                let templates = templates_memo.get();
                let is_orch = role_memo.get() == HubAgentRole::Orchestrator;
                if templates.is_empty() || is_orch || editing_memo.get().is_some() {
                    return view! { <span></span> }.into_any();
                }
                let selected_id = selected_template_memo.get();
                view! {
                    <div class="hub-form-full">
                        <span class="hub-label">"Starter template (optional)"</span>
                        <div class="hub-template-pills">
                            {templates.into_iter().map(|tpl| {
                                let tpl_click = tpl.clone();
                                let active = selected_id.as_deref() == Some(tpl.id.as_str());
                                view! {
                                    <button
                                        type="button"
                                        class=if active { "btn small primary" } else { "btn small" }
                                        title=tpl.summary.clone()
                                        on:click=move |_| store.update(|s| apply_worker_template_to_form(s, &tpl_click))
                                    >
                                        {tpl.title}
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </div>
                }.into_any()
            }}

            <div class="hub-form-two">
                <div>
                    <label class="hub-label" for="hub-agent-name">"Name"</label>
                    <input
                        id="hub-agent-name"
                        type="text"
                        class="input"
                        placeholder="e.g. code-reviewer"
                        disabled=move || editing_memo.get().is_some()
                        prop:value=move || name_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.name.replace_text(v));
                        }
                    />
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-provider">"Provider"</label>
                    <AutocompleteSelect
                        id="hub-agent-provider"
                        aria_label="Provider"
                        value=Signal::derive(move || provider_memo.get())
                        options=provider_options_sig
                        allow_custom=false
                        on_select=Callback::new(move |v: String| {
                            store.update(|s| {
                                let next_prov = (!v.is_empty()).then_some(v);
                                let current_model = s.hub.agent_form.model.text.trim().to_owned();
                                let keep_model = match (&next_prov, &s.hub.providers) {
                                    (Some(pid), Some(providers)) if !current_model.is_empty() => {
                                        providers
                                            .models
                                            .iter()
                                            .any(|m| m.provider == *pid && m.id == current_model)
                                    }
                                    _ => false,
                                };
                                s.hub.agent_form.provider = next_prov;
                                if !keep_model {
                                    s.hub.agent_form.model.replace_text(String::new());
                                    s.hub.agent_form.custom_model_mode = false;
                                }
                            });
                        })
                    />
                </div>
            </div>

            <div>
                <label class="hub-label" for="hub-agent-model-select">"Model"</label>
                <AutocompleteSelect
                    id="hub-agent-model-select"
                    aria_label="Model"
                    value=Signal::derive(move || model_memo.get())
                    options=model_options_sig
                    allow_custom=true
                    commit_custom_on_blur=true
                    on_select=Callback::new(move |v: String| {
                        store.update(|s| {
                            let trimmed = v.trim().to_owned();
                            let sel_prov = s.hub.agent_form.provider.as_deref().unwrap_or_default();
                            let known_hit = !trimmed.is_empty()
                                && s.hub.providers.as_ref().is_some_and(|p| {
                                    p.models.iter().any(|m| {
                                        (sel_prov.is_empty() || m.provider == sel_prov)
                                            && m.id == trimmed
                                    })
                                });
                            s.hub.agent_form.custom_model_mode = !trimmed.is_empty() && !known_hit;
                            s.hub.agent_form.model.replace_text(trimmed);
                        });
                    })
                />
            </div>

            <div class="hub-grid-2">
                <div>
                    <label class="hub-label" for="hub-agent-effort">"Reasoning effort"</label>
                    <select
                        id="hub-agent-effort"
                        class="input"
                        on:change=move |ev| {
                            let val = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.agent_form.effort =
                                    (!val.trim().is_empty()).then_some(val);
                            });
                        }
                    >
                        {move || {
                            let sel_eff = effort_memo.get();
                            let (ws_eff, _) = ws_sampling_memo.get();
                            let inherit_label = match ws_eff {
                                Some(ref e) => format!("Inherit workspace default ({e})"),
                                None => "Inherit workspace default".to_owned(),
                            };
                            view! {
                                <>
                                    <option value="" prop:selected=sel_eff.is_empty()>
                                        {inherit_label}
                                    </option>
                                    <option value="low" prop:selected=sel_eff == "low">"low"</option>
                                    <option value="medium" prop:selected=sel_eff == "medium">"medium"</option>
                                    <option value="high" prop:selected=sel_eff == "high">"high"</option>
                                    <option value="xhigh" prop:selected=sel_eff == "xhigh">"xhigh"</option>
                                    <option value="max" prop:selected=sel_eff == "max">"max"</option>
                                </>
                            }
                        }}
                    </select>
                    <span class="hub-field-hint">"Leave empty to inherit workspace default."</span>
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-temperature">"Temperature (0.0–2.0)"</label>
                    <input
                        id="hub-agent-temperature"
                        type="text"
                        inputmode="decimal"
                        class="input"
                        placeholder=move || {
                            let (_, ws_temp) = ws_sampling_memo.get();
                            match ws_temp {
                                Some(t) => format!("Inherit ({})", format_optional_temperature(Some(t))),
                                None => "Inherit workspace default".to_owned(),
                            }
                        }
                        prop:value=move || temp_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.agent_form.temperature.replace_text(v);
                                s.hub.agent_form.error = None;
                            });
                        }
                    />
                    <span class="hub-field-hint">"Clear to inherit workspace default."</span>
                </div>
            </div>

            {move || match role_memo.get() {
                HubAgentRole::Orchestrator => view! {
                    <div class="hub-fixed-rule-box">
                        <div class="hub-card-meta">
                            <span class="hub-badge fixed">"Approval mode: Auto (fixed)"</span>
                        </div>
                        <p class="hub-field-hint">
                            "The Orchestrator plans tasks, delegates work, and runs workspace chat. Approval mode is always Auto and cannot be changed."
                        </p>
                        <div style="margin-top: 8px;">
                            <label class="hub-label" for="hub-orch-exec-mode">"Orchestrator execution mode"</label>
                            <select
                                id="hub-orch-exec-mode"
                                class="input"
                                on:change=move |ev| {
                                    let delegate = event_target_value(&ev) == "delegate";
                                    store.update(|s| s.hub.agent_form.delegate_only = delegate);
                                }
                            >
                                {move || {
                                    let delegate = delegate_only_memo.get();
                                    view! {
                                        <>
                                            <option value="full" prop:selected=!delegate>
                                                "Full access (can edit files & run tools directly)"
                                            </option>
                                            <option value="delegate" prop:selected=delegate>
                                                "Delegate only (read workspace & coordinate workers; non-blocking)"
                                            </option>
                                        </>
                                    }
                                }}
                            </select>
                            <span class="hub-field-hint">
                                "Delegate-only restricts the Orchestrator to read-only inspection and Hub coordination tools without limiting its workers, and skips the workspace write lock so it runs concurrently with active writers."
                            </span>
                        </div>
                    </div>
                }.into_any(),
                HubAgentRole::Worker => view! {
                    <div class="hub-form-section">
                        <h4>"Behavior & Safety"</h4>
                        <div class="hub-form-three">
                            <div>
                                <label class="hub-label" for="hub-agent-mode">"Approval mode"</label>
                                <select
                                    id="hub-agent-mode"
                                    class="input"
                                    on:change=move |ev| {
                                        let v = event_target_value(&ev);
                                        store.update(|s| set_agent_form_approval_mode(&mut s.hub, &v));
                                    }
                                >
                                    {move || {
                                        let mode = approval_memo.get();
                                        view! {
                                            <>
                                                <option value="ask" prop:selected=mode == "ask">"Ask before edits & shell"</option>
                                                <option value="plan" prop:selected=mode == "plan">"Plan (read-only)"</option>
                                                <option value="auto" prop:selected=mode == "auto">"Auto (no prompts)"</option>
                                            </>
                                        }
                                    }}
                                </select>
                                <span class="hub-field-hint">"When this worker pauses for approval."</span>
                                {move || {
                                    let asking = auto_asking_memo.get();
                                    (!asking.is_empty()).then(|| view! {
                                        <div class="hub-field-hint" style="margin-top: 4px; color: var(--m-warning);">
                                            <span>
                                                {format!(
                                                    "{} explicit Ask grant(s) will still prompt ({}). ",
                                                    asking.len(),
                                                    asking.join(", ")
                                                )}
                                            </span>
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| store.update(|s| allow_all_agent_form_ask_grants(&mut s.hub))
                                            >
                                                "Allow all"
                                            </button>
                                        </div>
                                    })
                                }}
                            </div>
                            <div>
                                <label class="hub-label" for="hub-agent-profile">"Tool profile"</label>
                                <select
                                    id="hub-agent-profile"
                                    class="input"
                                    on:change=move |ev| {
                                        let profile = match event_target_value(&ev).as_str() {
                                            "readonly" => HubToolProfile::Readonly,
                                            "content" => HubToolProfile::Content,
                                            "support" => HubToolProfile::Support,
                                            _ => HubToolProfile::Full,
                                        };
                                        store.update(|s| s.hub.agent_form.tool_profile = profile);
                                    }
                                >
                                    {move || {
                                        let prof = profile_memo.get();
                                        view! {
                                            <>
                                                <option value="full" prop:selected=prof == HubToolProfile::Full>"Full access"</option>
                                                <option value="content" prop:selected=prof == HubToolProfile::Content>"Content (docs & web)"</option>
                                                <option value="support" prop:selected=prof == HubToolProfile::Support>"Support (read & triage)"</option>
                                                <option value="readonly" prop:selected=prof == HubToolProfile::Readonly>"Read-only"</option>
                                            </>
                                        }
                                    }}
                                </select>
                                <span class="hub-field-hint">"Coarse tool family ceiling."</span>
                            </div>
                            <div>
                                <label class="hub-label" for="hub-agent-notify">"Notify orchestrator"</label>
                                <select
                                    id="hub-agent-notify"
                                    class="input"
                                    on:change=move |ev| {
                                        let mode = match event_target_value(&ev).as_str() {
                                            "on_exception" => HubNotifyMode::OnException,
                                            "never" => HubNotifyMode::Never,
                                            _ => HubNotifyMode::Always,
                                        };
                                        store.update(|s| s.hub.agent_form.notify_manager = mode);
                                    }
                                >
                                    {move || {
                                        let notify = notify_memo.get();
                                        view! {
                                            <>
                                                <option value="always" prop:selected=notify == HubNotifyMode::Always>"When done, blocked, or failed"</option>
                                                <option value="on_exception" prop:selected=notify == HubNotifyMode::OnException>"Only on block or error"</option>
                                                <option value="never" prop:selected=notify == HubNotifyMode::Never>"Never"</option>
                                            </>
                                        }
                                    }}
                                </select>
                                <span class="hub-field-hint">"Whether runs report back to the orchestrator."</span>
                            </div>
                        </div>
                    </div>
                }.into_any(),
            }}

            <div class="hub-form-full">
                <label class="hub-label" for="hub-agent-instructions">
                    {move || match role_memo.get() {
                        HubAgentRole::Orchestrator => "Orchestrator instructions",
                        HubAgentRole::Worker => "Worker instructions",
                    }}
                </label>
                <textarea
                    id="hub-agent-instructions"
                    class="input hub-textarea"
                    rows="4"
                    placeholder="Role instructions appended to this agent's system prompt..."
                    prop:value=move || instructions_memo.get()
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        store.update(|s| s.hub.agent_form.instructions.replace_text(v));
                    }
                ></textarea>
            </div>

            <div class="hub-perm-section">
                <div class="hub-perm-head">
                    <h4>
                        {move || match role_memo.get() {
                            HubAgentRole::Orchestrator => "Workspace capability ceiling",
                            HubAgentRole::Worker => "Capabilities (picked from current workspace)",
                        }}
                    </h4>
                    <span class="hub-muted">
                        "Pick only items configured in this workspace. Manage them in Workspace Settings."
                    </span>
                </div>

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span>"MCP servers"</span>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| open_picker(HubCapabilityPickerKind::Mcp)
                        >
                            "+ Pick MCP"
                        </button>
                    </div>
                    {move || {
                        let items = mcp_memo.get();
                        if items.is_empty() {
                            return view! { <span class="hub-muted">"No MCP servers selected."</span> }.into_any();
                        }
                        items.into_iter().enumerate().map(|(idx, grant)| {
                            let perm = grant.permission;
                            view! {
                                <div class="hub-perm-row">
                                    <code>{grant.server}</code>
                                    {grant_level_select(perm, move |lvl| store.update(|s| {
                                        if let Some(g) = s.hub.agent_form.mcp_servers.get_mut(idx) {
                                            g.permission = lvl;
                                        }
                                    }))}
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        on:click=move |_| store.update(|s| {
                                            if idx < s.hub.agent_form.mcp_servers.len() {
                                                s.hub.agent_form.mcp_servers.remove(idx);
                                            }
                                        })
                                    >
                                        "Remove"
                                    </button>
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                    {move || mcp_ceiling_memo.get().map(|msg| view! {
                        <span class="hub-field-hint">{msg}</span>
                    })}
                </div>

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span>"Subagents"</span>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| open_picker(HubCapabilityPickerKind::Subagent)
                        >
                            "+ Pick Subagent"
                        </button>
                    </div>
                    {move || {
                        let items = subagents_memo.get();
                        if items.is_empty() {
                            return view! { <span class="hub-muted">"No subagents selected."</span> }.into_any();
                        }
                        items.into_iter().enumerate().map(|(idx, grant)| {
                            let perm = grant.permission;
                            view! {
                                <div class="hub-perm-row">
                                    <code>{grant.agent_type}</code>
                                    {grant_level_select(perm, move |lvl| store.update(|s| {
                                        if let Some(g) = s.hub.agent_form.subagents.get_mut(idx) {
                                            g.permission = lvl;
                                        }
                                    }))}
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        on:click=move |_| store.update(|s| {
                                            if idx < s.hub.agent_form.subagents.len() {
                                                s.hub.agent_form.subagents.remove(idx);
                                            }
                                        })
                                    >
                                        "Remove"
                                    </button>
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                    {move || mcp_ceiling_memo.get().map(|msg| view! {
                        <span class="hub-field-hint">{msg}</span>
                    })}
                </div>

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span>"Tools"</span>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| open_picker(HubCapabilityPickerKind::Tool)
                        >
                            "+ Pick Tool"
                        </button>
                    </div>
                    {move || {
                        let items = tools_memo.get();
                        if items.is_empty() {
                            return view! { <span class="hub-muted">"All enabled workspace tools follow the tool profile."</span> }.into_any();
                        }
                        items.into_iter().enumerate().map(|(idx, grant)| {
                            let perm = grant.permission;
                            view! {
                                <div class="hub-perm-row">
                                    <code>{grant.tool}</code>
                                    {grant_level_select(perm, move |lvl| store.update(|s| {
                                        if let Some(g) = s.hub.agent_form.tools.get_mut(idx) {
                                            g.permission = lvl;
                                        }
                                    }))}
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        on:click=move |_| store.update(|s| {
                                            if idx < s.hub.agent_form.tools.len() {
                                                s.hub.agent_form.tools.remove(idx);
                                            }
                                        })
                                    >
                                        "Remove"
                                    </button>
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                    {move || mcp_ceiling_memo.get().map(|msg| view! {
                        <span class="hub-field-hint">{msg}</span>
                    })}
                </div>

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span>"Environment variables"</span>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| open_picker(HubCapabilityPickerKind::Env)
                        >
                            "+ Pick Env"
                        </button>
                    </div>
                    {move || {
                        let items = env_memo.get();
                        if items.is_empty() {
                            return view! { <span class="hub-muted">"No workspace env variables granted to this agent."</span> }.into_any();
                        }
                        items.into_iter().enumerate().map(|(idx, grant)| {
                            let perm = grant.permission;
                            view! {
                                <div class="hub-perm-row">
                                    <code>{grant.name}</code>
                                    {grant_level_select(perm, move |lvl| store.update(|s| {
                                        if let Some(g) = s.hub.agent_form.env_vars.get_mut(idx) {
                                            g.permission = lvl;
                                        }
                                    }))}
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        on:click=move |_| store.update(|s| {
                                            if idx < s.hub.agent_form.env_vars.len() {
                                                s.hub.agent_form.env_vars.remove(idx);
                                            }
                                        })
                                    >
                                        "Remove"
                                    </button>
                                </div>
                            }
                        }).collect_view().into_any()
                    }}
                </div>

                {move || (role_memo.get() == HubAgentRole::Worker).then(|| view! {
                    <div class="hub-perm-group">
                        <div class="hub-perm-group-head">
                            <span>"External working directories"</span>
                            <button
                                type="button"
                                class="btn small"
                                on:click=move |_| open_picker(HubCapabilityPickerKind::ExternalDir)
                            >
                                "+ Pick External Dir"
                            </button>
                        </div>
                        <span class="hub-field-hint">
                            "Directories outside the workspace root where workers store task data or reusable/removable temp scripts — never scanned for discovery."
                        </span>
                        {move || {
                            let items = dirs_memo.get();
                            if items.is_empty() {
                                return view! { <span class="hub-muted">"No external working directories attached."</span> }.into_any();
                            }
                            items.into_iter().enumerate().map(|(idx, grant)| {
                                let acc = grant.permission;
                                view! {
                                    <div class="hub-perm-row">
                                        <code>{grant.path}</code>
                                        <select
                                            class="input"
                                            on:change=move |ev| {
                                                let access = if event_target_value(&ev) == "read_write" {
                                                    HubDirAccess::ReadWrite
                                                } else {
                                                    HubDirAccess::Read
                                                };
                                                store.update(|s| {
                                                    if let Some(g) = s.hub.agent_form.working_dirs.get_mut(idx) {
                                                        g.permission = access;
                                                    }
                                                });
                                            }
                                        >
                                            <option value="read" prop:selected=acc == HubDirAccess::Read>"Read only"</option>
                                            <option value="read_write" prop:selected=acc == HubDirAccess::ReadWrite>"Read & write"</option>
                                        </select>
                                        <button
                                            type="button"
                                            class="btn small danger"
                                            on:click=move |_| store.update(|s| {
                                                if idx < s.hub.agent_form.working_dirs.len() {
                                                    s.hub.agent_form.working_dirs.remove(idx);
                                                }
                                            })
                                        >
                                            "Remove"
                                        </button>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }}
                    </div>
                })}

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span>"Network sandbox"</span>
                    </div>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let mode = match event_target_value(&ev).as_str() {
                                "deny" => Some(meerai_web_protocol::NetworkAccessMode::Deny),
                                "allowlist" => Some(meerai_web_protocol::NetworkAccessMode::Allowlist),
                                "allow_all" => Some(meerai_web_protocol::NetworkAccessMode::AllowAll),
                                _ => None,
                            };
                            store.update(|s| {
                                s.hub.agent_form.network_mode = mode;
                            });
                        }
                    >
                        <option value="inherit" prop:selected=move || net_mode_memo.get().is_none()>
                            "Inherit workspace"
                        </option>
                        <option
                            value="deny"
                            prop:selected=move || net_mode_memo.get() == Some(meerai_web_protocol::NetworkAccessMode::Deny)
                        >
                            "Disabled (deny all)"
                        </option>
                        <option
                            value="allowlist"
                            prop:selected=move || net_mode_memo.get() == Some(meerai_web_protocol::NetworkAccessMode::Allowlist)
                        >
                            "Allowlist (regex)"
                        </option>
                        <option
                            value="allow_all"
                            prop:selected=move || net_mode_memo.get() == Some(meerai_web_protocol::NetworkAccessMode::AllowAll)
                        >
                            "Enabled (allow all)"
                        </option>
                    </select>
                    {move || (net_mode_memo.get() == Some(meerai_web_protocol::NetworkAccessMode::Allowlist)).then(|| view! {
                        <textarea
                            class="input hub-textarea"
                            rows="3"
                            placeholder="^graph\\.facebook\\.com$"
                            prop:value=move || net_allowlist_memo.get()
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| {
                                    s.hub.agent_form.network_allowlist.replace_text(v);
                                });
                            }
                        ></textarea>
                    })}
                    <span class="hub-field-hint">
                        "Controls outbound network for sandboxed shell/scripts. One regex per line (e.g. ^graph\\.facebook\\.com$)."
                    </span>
                </div>
            </div>

            <div class="hub-collapsible">
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| store.update(|s| s.hub.agent_form.advanced_open = !s.hub.agent_form.advanced_open)
                >
                    {move || {
                        let open = advanced_memo.get();
                        let label = if role_memo.get() == HubAgentRole::Orchestrator {
                            "Limits (deadline & budget)"
                        } else {
                            "Advanced & Limits (isolation, deadline, budget)"
                        };
                        if open { format!("Hide {label}") } else { format!("Show {label}") }
                    }}
                </button>
                {move || advanced_memo.get().then(|| view! {
                    <div class="hub-collapsible-body">
                        {(role_memo.get() == HubAgentRole::Worker).then(|| view! {
                            <div>
                                <label class="hub-label" for="hub-agent-isolation">"Workspace isolation"</label>
                                <select
                                    id="hub-agent-isolation"
                                    class="input"
                                    on:change=move |ev| {
                                        let iso = match event_target_value(&ev).as_str() {
                                            "git_worktree" => HubWorkspaceIsolation::GitWorktree,
                                            _ => HubWorkspaceIsolation::SharedLock,
                                        };
                                        store.update(|s| s.hub.agent_form.workspace_isolation = iso);
                                    }
                                >
                                    {move || {
                                        let iso = isolation_memo.get();
                                        view! {
                                            <>
                                                <option value="shared_lock" prop:selected=iso == HubWorkspaceIsolation::SharedLock>
                                                    "Shared lock (parallel on disjoint dirs; waits on overlap)"
                                                </option>
                                                <option value="git_worktree" prop:selected=iso == HubWorkspaceIsolation::GitWorktree>
                                                    "Isolated git worktree (own branch)"
                                                </option>
                                            </>
                                        }
                                    }}
                                </select>
                            </div>
                        })}
                        <div class="hub-form-three">
                            <div>
                                <label class="hub-label" for="hub-agent-deadline">"Run deadline (seconds)"</label>
                                <input
                                    id="hub-agent-deadline"
                                    type="text"
                                    class="input"
                                    placeholder="1800"
                                    prop:value=move || deadline_memo.get()
                                    on:input=move |ev| {
                                        let v = event_target_value(&ev);
                                        store.update(|s| s.hub.agent_form.run_deadline_secs.replace_text(v));
                                    }
                                />
                            </div>
                            <div>
                                <label class="hub-label" for="hub-agent-cost">"Max spend limit (USD)"</label>
                                <input
                                    id="hub-agent-cost"
                                    type="text"
                                    class="input"
                                    placeholder="Optional cap, e.g. 2.50"
                                    prop:value=move || max_cost_memo.get()
                                    on:input=move |ev| {
                                        let v = event_target_value(&ev);
                                        store.update(|s| s.hub.agent_form.max_cost_usd.replace_text(v));
                                    }
                                />
                            </div>
                            <div>
                                <label class="hub-label" for="hub-agent-cost-window">"Spend window"</label>
                                <select
                                    id="hub-agent-cost-window"
                                    class="input"
                                    on:change=move |ev| {
                                        let w = match event_target_value(&ev).as_str() {
                                            "daily" => HubCostWindow::Daily,
                                            "monthly" => HubCostWindow::Monthly,
                                            _ => HubCostWindow::Lifetime,
                                        };
                                        store.update(|s| s.hub.agent_form.cost_window = w);
                                    }
                                >
                                    {move || {
                                        let w = cost_window_memo.get();
                                        view! {
                                            <>
                                                <option value="lifetime" prop:selected=w == HubCostWindow::Lifetime>"Lifetime"</option>
                                                <option value="daily" prop:selected=w == HubCostWindow::Daily>"Daily (UTC day)"</option>
                                                <option value="monthly" prop:selected=w == HubCostWindow::Monthly>"Monthly (UTC month)"</option>
                                            </>
                                        }
                                    }}
                                </select>
                            </div>
                        </div>
                    </div>
                })}

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span>"Network sandbox"</span>
                    </div>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let mode = match event_target_value(&ev).as_str() {
                                "deny" => Some(meerai_web_protocol::NetworkAccessMode::Deny),
                                "allowlist" => Some(meerai_web_protocol::NetworkAccessMode::Allowlist),
                                "allow_all" => Some(meerai_web_protocol::NetworkAccessMode::AllowAll),
                                _ => None,
                            };
                            store.update(|s| {
                                s.hub.agent_form.network_mode = mode;
                            });
                        }
                    >
                        <option value="inherit" prop:selected=move || net_mode_memo.get().is_none()>
                            "Inherit workspace"
                        </option>
                        <option
                            value="deny"
                            prop:selected=move || net_mode_memo.get() == Some(meerai_web_protocol::NetworkAccessMode::Deny)
                        >
                            "Disabled (deny all)"
                        </option>
                        <option
                            value="allowlist"
                            prop:selected=move || net_mode_memo.get() == Some(meerai_web_protocol::NetworkAccessMode::Allowlist)
                        >
                            "Allowlist (regex)"
                        </option>
                        <option
                            value="allow_all"
                            prop:selected=move || net_mode_memo.get() == Some(meerai_web_protocol::NetworkAccessMode::AllowAll)
                        >
                            "Enabled (allow all)"
                        </option>
                    </select>
                    {move || (net_mode_memo.get() == Some(meerai_web_protocol::NetworkAccessMode::Allowlist)).then(|| view! {
                        <textarea
                            class="input hub-textarea"
                            rows="3"
                            placeholder="^graph\\.facebook\\.com$"
                            prop:value=move || net_allowlist_memo.get()
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| {
                                    s.hub.agent_form.network_allowlist.replace_text(v);
                                });
                            }
                        ></textarea>
                    })}
                    <span class="hub-field-hint">
                        "Controls outbound network for sandboxed shell/scripts. One regex per line (e.g. ^graph\\.facebook\\.com$)."
                    </span>
                </div>
            </div>
        </div>
    }
    .into_any();

    let actions = view! {
        <button
            type="button"
            class="btn"
            on:click=move |_| store.update(close_hub_agent_form)
        >
            "Cancel"
        </button>
        <button
            type="button"
            class="btn primary"
            on:click=move |_| save_agent(store)
        >
            "Save"
        </button>
    }
    .into_any();

    view! {
        <>
            {shell_reactive_class(title, store, body, actions, "modal modal-wide")}
            <HubCapabilityPickerModal store=store />
        </>
    }
}

fn grant_level_select(
    cur_perm: HubPermissionLevel,
    on_change: impl Fn(HubPermissionLevel) + Send + Sync + 'static,
) -> AnyView {
    view! {
        <select
            class="input"
            on:change=move |ev| {
                let lvl = match event_target_value(&ev).as_str() {
                    "allow" => HubPermissionLevel::Allow,
                    "deny" => HubPermissionLevel::Deny,
                    _ => HubPermissionLevel::Ask,
                };
                on_change(lvl);
            }
        >
            <option value="allow" prop:selected=cur_perm == HubPermissionLevel::Allow>"Allow"</option>
            <option value="ask" prop:selected=cur_perm == HubPermissionLevel::Ask>"Ask"</option>
            <option value="deny" prop:selected=cur_perm == HubPermissionLevel::Deny>"Deny"</option>
        </select>
    }
    .into_any()
}

fn save_agent(store: StoreHandle) {
    let (workspace, form) = store.with(|s| {
        (
            s.hub.selected_workspace.clone().unwrap_or_default(),
            s.hub.agent_form.clone(),
        )
    });
    let prov = form
        .provider
        .clone()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let model = (!form.model.text.trim().is_empty()).then(|| form.model.text.trim().to_owned());
    let effort = form
        .effort
        .clone()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let temperature = match parse_optional_temperature(&form.temperature.text) {
        Ok(val) => val,
        Err(err) => {
            store.update(|s| {
                s.hub.agent_form.error = Some(err);
            });
            return;
        }
    };
    let instructions =
        (!form.instructions.text.trim().is_empty()).then(|| form.instructions.text.clone());
    let def =
        (!form.agent_definition.text.trim().is_empty()).then(|| form.agent_definition.text.clone());
    let max_cost_raw = form.max_cost_usd.text.trim();
    let max_cost = if max_cost_raw.is_empty() {
        None
    } else {
        match max_cost_raw.parse::<f64>() {
            Ok(val) if val.is_finite() && val >= 0.0 => Some(val),
            _ => {
                store.update(|s| {
                    s.hub.agent_form.error =
                        Some("Max cost must be a non-negative number.".to_owned());
                });
                return;
            }
        }
    };
    let deadline_raw = form.run_deadline_secs.text.trim();
    let deadline = if deadline_raw.is_empty() {
        1800
    } else {
        match deadline_raw.parse::<u64>() {
            Ok(val) => val,
            Err(_) => {
                store.update(|s| {
                    s.hub.agent_form.error =
                        Some("Run deadline must be a whole number of seconds.".to_owned());
                });
                return;
            }
        }
    };

    let Some(transport) = crate::transport::current() else {
        store.update(|s| {
            s.hub.agent_form.error = Some("Saving requires a live Hub connection.".to_owned());
        });
        return;
    };

    let approval_mode = if form.role == HubAgentRole::Orchestrator {
        "auto".to_owned()
    } else {
        form.approval_mode.clone()
    };
    let orch_allowed_tools = if form.role == HubAgentRole::Orchestrator && form.delegate_only {
        Some(
            ORCHESTRATOR_DELEGATE_ONLY_TOOLS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        )
    } else {
        None
    };
    let capabilities = form.capabilities();

    if let Some(id) = form.editing_agent_id {
        transport.hub_update_agent(
            id,
            UpdateAgentRequest {
                agent_definition: Some(def),
                instructions: Some(instructions),
                provider: Some(prov),
                model: Some(model),
                approval_mode: Some(approval_mode),
                tool_profile: Some(form.tool_profile),
                allowed_tools: (form.role == HubAgentRole::Orchestrator)
                    .then_some(orch_allowed_tools),
                capabilities: Some(capabilities),
                workspace_isolation: Some(form.workspace_isolation),
                notify_manager: Some(form.notify_manager),
                run_deadline_secs: Some(deadline),
                max_cost_usd: Some(max_cost),
                cost_window: Some(form.cost_window),
                effort: Some(effort),
                temperature: Some(temperature),
                ..Default::default()
            },
        );
    } else {
        let name = form.name.text.trim().to_owned();
        if name.is_empty() {
            store.update(|s| {
                s.hub.agent_form.error = Some("Agent name is required.".to_owned());
            });
            return;
        }
        if workspace.is_empty() {
            store.update(|s| {
                s.hub.agent_form.error = Some("Select a workspace first.".to_owned());
            });
            return;
        }
        transport.hub_create_agent(CreateAgentRequest {
            name,
            workspace,
            role: form.role,
            agent_definition: def,
            instructions,
            provider: prov,
            model,
            approval_mode,
            tool_profile: form.tool_profile,
            allowed_tools: orch_allowed_tools,
            permissions_yaml: None,
            capabilities,
            workspace_isolation: form.workspace_isolation,
            notify_manager: form.notify_manager,
            run_deadline_secs: deadline,
            max_cost_usd: max_cost,
            cost_window: Some(form.cost_window),
            max_concurrency: None,
            effort,
            temperature,
        });
    }
}
