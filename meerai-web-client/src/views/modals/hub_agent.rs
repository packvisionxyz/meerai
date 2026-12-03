use super::*;
use meerai_web_protocol::hub::{
    CreateAgentRequest, HubAgentRole, HubAgentState, HubDirAccess, HubDirGrant, HubMcpGrant,
    HubNotifyMode, HubPermissionLevel, HubSubagentGrant, HubToolGrant, HubToolProfile,
    HubWorkspaceIsolation, UpdateAgentRequest,
};

use crate::state::{apply_worker_template_to_form, close_hub_agent_form};

#[component]
pub(super) fn HubAgentModal(store: StoreHandle) -> impl IntoView {
    let editing_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.editing_agent_id.clone()));
    let role_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.role));
    let workspace_memo =
        Memo::new(move |_| store.with(|s| s.hub.selected_workspace.clone().unwrap_or_default()));
    let active_orch_memo = Memo::new(move |_| {
        store.with(|s| {
            let ws = s.hub.selected_workspace.as_deref()?;
            s.hub
                .agents
                .iter()
                .find(|a| {
                    a.workspace == ws
                        && a.role == HubAgentRole::Orchestrator
                        && a.state == HubAgentState::Active
                })
                .map(|a| a.name.clone())
        })
    });
    let editing_orch_memo = Memo::new(move |_| {
        store.with(|s| {
            let Some(edit_id) = s.hub.agent_form.editing_agent_id.as_deref() else {
                return false;
            };
            s.hub
                .agents
                .iter()
                .any(|a| a.id == edit_id && a.role == HubAgentRole::Orchestrator)
        })
    });
    let providers_memo = Memo::new(move |_| store.with(|s| s.hub.providers.clone()));
    let templates_memo = Memo::new(move |_| store.with(|s| s.hub.worker_templates.clone()));
    let selected_template_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.selected_template.clone()));
    let provider_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.provider.clone().unwrap_or_default()));
    let model_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.model.text.clone()));
    let name_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.name.text.clone()));
    let approval_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.approval_mode.clone()));
    let profile_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.tool_profile));
    let isolation_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.workspace_isolation));
    let notify_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.notify_manager));
    let deadline_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.run_deadline_secs.text.clone()));
    let max_cost_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.max_cost_usd.text.clone()));
    let instructions_memo =
        Memo::new(move |_| store.with(|s| s.hub.agent_form.instructions.text.clone()));
    let mcp_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.mcp_servers.clone()));
    let dirs_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.working_dirs.clone()));
    let subagents_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.subagents.clone()));
    let tools_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.tools.clone()));
    let error_memo = Memo::new(move |_| store.with(|s| s.hub.agent_form.error.clone()));

    let title = move || {
        if editing_memo.get().is_some() {
            if editing_orch_memo.get() {
                "Edit orchestrator".to_owned()
            } else {
                "Edit worker".to_owned()
            }
        } else {
            "New agent".to_owned()
        }
    };

    let body = view! {
        <div class="modal-form hub-form-grid">
            <div class="hub-card-meta">
                <span>{move || format!("Workspace: {}", workspace_memo.get())}</span>
            </div>

            {move || error_memo.get().map(|msg| view! {
                <div class="banner error" role="alert">{msg}</div>
            })}

            {move || {
                let templates = templates_memo.get();
                let is_orch = role_memo.get() == HubAgentRole::Orchestrator;
                if templates.is_empty() || is_orch {
                    return view! { <span></span> }.into_any();
                }
                let selected_id = selected_template_memo.get();
                let label = if editing_memo.get().is_some() {
                    "Load starter template"
                } else {
                    "Starter templates (agnostic)"
                };
                view! {
                    <div class="hub-template-bar">
                        <span class="hub-label">{label}</span>
                        <div class="hub-chip-row">
                            {templates.into_iter().map(|tpl| {
                                let is_sel = selected_id.as_deref() == Some(tpl.id.as_str());
                                let title_text = tpl.title.clone();
                                let hint_text = tpl.summary.clone();
                                view! {
                                    <button
                                        type="button"
                                        class="btn small"
                                        class:primary=is_sel
                                        title=hint_text
                                        on:click=move |_| {
                                            let tpl_clone = tpl.clone();
                                            store.update(move |s| {
                                                apply_worker_template_to_form(s, &tpl_clone);
                                            });
                                        }
                                    >
                                        {title_text}
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </div>
                }
                .into_any()
            }}

            <div class="hub-fields-2">
                <div>
                    <label class="hub-label" for="hub-agent-name">"Name"</label>
                    <input
                        id="hub-agent-name"
                        type="text"
                        class="input"
                        placeholder="e.g. acme-explorer"
                        disabled=move || editing_memo.get().is_some()
                        prop:value=move || name_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.agent_form.name.replace_text(v);
                                s.hub.agent_form.error = None;
                            });
                        }
                    />
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-role">"Role"</label>
                    <select
                        id="hub-agent-role"
                        class="input"
                        disabled=move || editing_memo.get().is_some()
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.agent_form.role = if v == "orchestrator" {
                                    HubAgentRole::Orchestrator
                                } else {
                                    HubAgentRole::Worker
                                };
                            });
                        }
                    >
                        {move || {
                            let role = role_memo.get();
                            let show_orch = editing_orch_memo.get() || active_orch_memo.get().is_none();
                            view! {
                                <>
                                    <option value="worker" prop:selected=role == HubAgentRole::Worker>
                                        "Worker (reports to the orchestrator)"
                                    </option>
                                    {show_orch.then(|| view! {
                                        <option value="orchestrator" prop:selected=role == HubAgentRole::Orchestrator>
                                            "Orchestrator (manages this workspace)"
                                        </option>
                                    })}
                                </>
                            }
                        }}
                    </select>
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-provider">"LLM Provider (Hub vault)"</label>
                    <select
                        id="hub-agent-provider"
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                let next_prov = (!v.is_empty()).then_some(v.clone());
                                let current_model = s.hub.agent_form.model.text.trim().to_owned();
                                let keep_model = match (&next_prov, &s.hub.providers) {
                                    (Some(pid), Some(providers)) if !current_model.is_empty() => {
                                        providers
                                            .models
                                            .iter()
                                            .any(|m| m.provider == *pid && m.id == current_model)
                                    }
                                    (None, _) => false,
                                    _ => false,
                                };
                                s.hub.agent_form.provider = next_prov;
                                if !keep_model {
                                    s.hub.agent_form.model.replace_text(String::new());
                                }
                            });
                        }
                    >
                        {move || {
                            let prov_list = providers_memo
                                .get()
                                .map(|p| p.providers)
                                .unwrap_or_default();
                            let sel_prov = provider_memo.get();
                            view! {
                                <>
                                    <option value="" prop:selected=sel_prov.is_empty()>
                                        "Inherit Hub default"
                                    </option>
                                    {prov_list.into_iter().map(|p| {
                                        let pid = p.id.clone();
                                        let sel = sel_prov == pid;
                                        view! {
                                            <option value=pid prop:selected=sel>
                                                {format!("{} ({})", p.display_name, p.status_badge)}
                                            </option>
                                        }
                                    }).collect_view()}
                                </>
                            }
                        }}
                    </select>
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-model-select">"Model"</label>
                    <select
                        id="hub-agent-model-select"
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.model.replace_text(v));
                        }
                    >
                        {move || {
                            let sel_prov = provider_memo.get();
                            let sel_model = model_memo.get();
                            let model_list = providers_memo
                                .get()
                                .map(|p| {
                                    p.models
                                        .into_iter()
                                        .filter(|m| sel_prov.is_empty() || m.provider == sel_prov)
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default();
                            view! {
                                <>
                                    <option value="" prop:selected=sel_model.is_empty()>
                                        "Provider default"
                                    </option>
                                    {model_list.into_iter().map(|m| {
                                        let mid = m.id.clone();
                                        let sel = sel_model == mid;
                                        view! {
                                            <option value=mid prop:selected=sel>
                                                {format!("{}/{}", m.provider, m.display_name)}
                                            </option>
                                        }
                                    }).collect_view()}
                                </>
                            }
                        }}
                    </select>
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-model-custom">"Custom model id"</label>
                    <input
                        id="hub-agent-model-custom"
                        type="text"
                        class="input"
                        placeholder="Provider default or custom model id"
                        prop:value=move || model_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.model.replace_text(v));
                        }
                    />
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-approval">"Approval mode"</label>
                    <select
                        id="hub-agent-approval"
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.approval_mode = v);
                        }
                    >
                        {move || {
                            let current = approval_memo.get();
                            ["ask", "plan", "auto"].into_iter().map(|m| {
                                let sel = current == m;
                                view! { <option value=m prop:selected=sel>{m}</option> }
                            }).collect_view()
                        }}
                    </select>
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-profile">"Tool profile"</label>
                    <select
                        id="hub-agent-profile"
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                let next = match v.as_str() {
                                    "content" => HubToolProfile::Content,
                                    "support" => HubToolProfile::Support,
                                    "readonly" => HubToolProfile::Readonly,
                                    _ => HubToolProfile::Full,
                                };
                                s.hub.agent_form.tool_profile = next;
                                if next == HubToolProfile::Readonly {
                                    s.hub.agent_form.approval_mode = "plan".to_owned();
                                }
                            });
                        }
                    >
                        {move || {
                            let current = profile_memo.get();
                            [
                                HubToolProfile::Full,
                                HubToolProfile::Content,
                                HubToolProfile::Support,
                                HubToolProfile::Readonly,
                            ]
                            .into_iter()
                            .map(|tp| {
                                let sel = current == tp;
                                view! { <option value=tp.label() prop:selected=sel>{tp.label()}</option> }
                            })
                            .collect_view()
                        }}
                    </select>
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-isolation">"Workspace isolation"</label>
                    <select
                        id="hub-agent-isolation"
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.agent_form.workspace_isolation = if v == "git_worktree" {
                                    HubWorkspaceIsolation::GitWorktree
                                } else {
                                    HubWorkspaceIsolation::SharedLock
                                };
                            });
                        }
                    >
                        {move || {
                            let iso = isolation_memo.get();
                            view! {
                                <>
                                    <option
                                        value="shared_lock"
                                        prop:selected=iso == HubWorkspaceIsolation::SharedLock
                                    >
                                        "shared_lock"
                                    </option>
                                    <option
                                        value="git_worktree"
                                        prop:selected=iso == HubWorkspaceIsolation::GitWorktree
                                    >
                                        "git_worktree"
                                    </option>
                                </>
                            }
                        }}
                    </select>
                </div>
                <div>
                    <label class="hub-label" for="hub-agent-notify">"Notify manager"</label>
                    <select
                        id="hub-agent-notify"
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.agent_form.notify_manager = match v.as_str() {
                                    "on_exception" => HubNotifyMode::OnException,
                                    "never" => HubNotifyMode::Never,
                                    _ => HubNotifyMode::Always,
                                };
                            });
                        }
                    >
                        {move || {
                            let mode = notify_memo.get();
                            view! {
                                <>
                                    <option value="always" prop:selected=mode == HubNotifyMode::Always>
                                        "always"
                                    </option>
                                    <option value="on_exception" prop:selected=mode == HubNotifyMode::OnException>
                                        "on_exception"
                                    </option>
                                    <option value="never" prop:selected=mode == HubNotifyMode::Never>
                                        "never"
                                    </option>
                                </>
                            }
                        }}
                    </select>
                </div>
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
                    <label class="hub-label" for="hub-agent-cost">"Max cost (USD, optional)"</label>
                    <input
                        id="hub-agent-cost"
                        type="text"
                        class="input"
                        placeholder="Unlimited"
                        prop:value=move || max_cost_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.max_cost_usd.replace_text(v));
                        }
                    />
                </div>
            </div>

            {move || match (active_orch_memo.get(), editing_memo.get().is_some()) {
                (Some(name), false) => Some(view! {
                    <div class="hint hub-role-hint">
                        <span class="hub-label">"Orchestrator exists"</span>
                        {format!("{name} is active. Pause it to add a replacement.")}
                    </div>
                }),
                (None, false) => Some(view! {
                    <div class="hint hub-role-hint info">
                        <span class="hub-label">"No orchestrator"</span>
                        {"Choose Orchestrator to add the manager.".to_owned()}
                    </div>
                }),
                _ => None,
            }}

            <div>
                <label class="hub-label" for="hub-agent-instructions">"Instructions"</label>
                <textarea
                    id="hub-agent-instructions"
                    class="input multiline"
                    rows="8"
                    placeholder="Operating instructions for this agent..."
                    prop:value=move || instructions_memo.get()
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        store.update(|s| s.hub.agent_form.instructions.replace_text(v));
                    }
                ></textarea>
            </div>

            <div class="hub-perm-section">
                <div class="hub-perm-head">
                    <span class="hub-label">"Capabilities & Permissions"</span>
                    <span class="hub-muted">
                        "Scoped per MCP, working dir, subagent type, and tool. Workers never exceed the orchestrator's permissions."
                    </span>
                </div>

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span class="hub-label">"MCP servers"</span>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| store.update(|s| {
                                s.hub.agent_form.mcp_servers.push(HubMcpGrant {
                                    server: String::new(),
                                    permission: HubPermissionLevel::Ask,
                                });
                            })
                        >
                            "+ MCP"
                        </button>
                    </div>
                    {move || {
                        let rows = mcp_memo.get();
                        if rows.is_empty() {
                            return view! { <div class="hub-muted">"No MCP server grants."</div> }.into_any();
                        }
                        rows.into_iter().enumerate().map(|(idx, row)| {
                            let cur_perm = row.permission;
                            view! {
                                <div class="hub-perm-row">
                                    <input
                                        type="text"
                                        class="input"
                                        placeholder="server name or *"
                                        prop:value=row.server
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(entry) = s.hub.agent_form.mcp_servers.get_mut(idx) {
                                                    entry.server = v;
                                                }
                                            });
                                        }
                                    />
                                    <select
                                        class="input"
                                        on:change=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(entry) = s.hub.agent_form.mcp_servers.get_mut(idx) {
                                                    entry.permission = HubPermissionLevel::parse_lossy(&v);
                                                }
                                            });
                                        }
                                    >
                                        <option value="deny" prop:selected=cur_perm == HubPermissionLevel::Deny>"deny"</option>
                                        <option value="ask" prop:selected=cur_perm == HubPermissionLevel::Ask>"ask"</option>
                                        <option value="allow" prop:selected=cur_perm == HubPermissionLevel::Allow>"allow"</option>
                                    </select>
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
                </div>

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span class="hub-label">"Working directories"</span>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| store.update(|s| {
                                let default_path = s.hub.selected_workspace.clone().unwrap_or_default();
                                s.hub.agent_form.working_dirs.push(HubDirGrant {
                                    path: default_path,
                                    permission: HubDirAccess::Read,
                                });
                            })
                        >
                            "+ Dir"
                        </button>
                    </div>
                    {move || {
                        let rows = dirs_memo.get();
                        if rows.is_empty() {
                            return view! { <div class="hub-muted">"Default workspace directories apply."</div> }.into_any();
                        }
                        rows.into_iter().enumerate().map(|(idx, row)| {
                            let cur_perm = row.permission;
                            view! {
                                <div class="hub-perm-row">
                                    <input
                                        type="text"
                                        class="input"
                                        placeholder="/path/to/dir"
                                        prop:value=row.path
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(entry) = s.hub.agent_form.working_dirs.get_mut(idx) {
                                                    entry.path = v;
                                                }
                                            });
                                        }
                                    />
                                    <select
                                        class="input"
                                        on:change=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(entry) = s.hub.agent_form.working_dirs.get_mut(idx) {
                                                    entry.permission = HubDirAccess::parse_lossy(&v);
                                                }
                                            });
                                        }
                                    >
                                        <option value="none" prop:selected=cur_perm == HubDirAccess::None>"none"</option>
                                        <option value="read" prop:selected=cur_perm == HubDirAccess::Read>"read"</option>
                                        <option value="read_write" prop:selected=cur_perm == HubDirAccess::ReadWrite>"read_write"</option>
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

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span class="hub-label">"Spawn subagents"</span>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| store.update(|s| {
                                s.hub.agent_form.subagents.push(HubSubagentGrant {
                                    agent_type: "explore".to_owned(),
                                    permission: HubPermissionLevel::Ask,
                                });
                            })
                        >
                            "+ Subagent"
                        </button>
                    </div>
                    {move || {
                        let rows = subagents_memo.get();
                        if rows.is_empty() {
                            return view! { <div class="hub-muted">"No subagent spawn grants."</div> }.into_any();
                        }
                        rows.into_iter().enumerate().map(|(idx, row)| {
                            let cur_perm = row.permission;
                            view! {
                                <div class="hub-perm-row">
                                    <input
                                        type="text"
                                        class="input"
                                        placeholder="explore, plan, general, or *"
                                        prop:value=row.agent_type
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(entry) = s.hub.agent_form.subagents.get_mut(idx) {
                                                    entry.agent_type = v;
                                                }
                                            });
                                        }
                                    />
                                    <select
                                        class="input"
                                        on:change=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(entry) = s.hub.agent_form.subagents.get_mut(idx) {
                                                    entry.permission = HubPermissionLevel::parse_lossy(&v);
                                                }
                                            });
                                        }
                                    >
                                        <option value="deny" prop:selected=cur_perm == HubPermissionLevel::Deny>"deny"</option>
                                        <option value="ask" prop:selected=cur_perm == HubPermissionLevel::Ask>"ask"</option>
                                        <option value="allow" prop:selected=cur_perm == HubPermissionLevel::Allow>"allow"</option>
                                    </select>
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
                </div>

                <div class="hub-perm-group">
                    <div class="hub-perm-group-head">
                        <span class="hub-label">"Tools"</span>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| store.update(|s| {
                                s.hub.agent_form.tools.push(HubToolGrant {
                                    tool: String::new(),
                                    permission: HubPermissionLevel::Ask,
                                });
                            })
                        >
                            "+ Tool"
                        </button>
                    </div>
                    {move || {
                        let rows = tools_memo.get();
                        if rows.is_empty() {
                            return view! { <div class="hub-muted">"Profile default tools apply."</div> }.into_any();
                        }
                        rows.into_iter().enumerate().map(|(idx, row)| {
                            let cur_perm = row.permission;
                            view! {
                                <div class="hub-perm-row">
                                    <input
                                        type="text"
                                        class="input"
                                        placeholder="code-read_file, code-bash, web-*, ..."
                                        prop:value=row.tool
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(entry) = s.hub.agent_form.tools.get_mut(idx) {
                                                    entry.tool = v;
                                                }
                                            });
                                        }
                                    />
                                    <select
                                        class="input"
                                        on:change=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(entry) = s.hub.agent_form.tools.get_mut(idx) {
                                                    entry.permission = HubPermissionLevel::parse_lossy(&v);
                                                }
                                            });
                                        }
                                    >
                                        <option value="deny" prop:selected=cur_perm == HubPermissionLevel::Deny>"deny"</option>
                                        <option value="ask" prop:selected=cur_perm == HubPermissionLevel::Ask>"ask"</option>
                                        <option value="allow" prop:selected=cur_perm == HubPermissionLevel::Allow>"allow"</option>
                                    </select>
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

    shell_reactive_class(title, store, body, actions, "modal modal-wide")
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

    let capabilities = form.capabilities();

    if let Some(id) = form.editing_agent_id {
        transport.hub_update_agent(
            id,
            UpdateAgentRequest {
                agent_definition: Some(def),
                instructions: Some(instructions),
                provider: Some(prov),
                model: Some(model),
                approval_mode: Some(form.approval_mode),
                tool_profile: Some(form.tool_profile),
                capabilities: Some(capabilities),
                workspace_isolation: Some(form.workspace_isolation),
                notify_manager: Some(form.notify_manager),
                run_deadline_secs: Some(deadline),
                max_cost_usd: Some(max_cost),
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
            approval_mode: form.approval_mode,
            tool_profile: form.tool_profile,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities,
            workspace_isolation: form.workspace_isolation,
            notify_manager: form.notify_manager,
            run_deadline_secs: deadline,
            max_cost_usd: max_cost,
            max_concurrency: None,
        });
    }
}
