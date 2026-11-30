use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{
    CreateAgentRequest, HubAgentRole, HubAgentState, HubNotifyMode, HubToolProfile,
    HubWorkspaceIsolation, UpdateAgentRequest,
};

use crate::state::{
    HubConfirmAction, HubRunPromptForm, HubTab, hub_agent_state_label, open_edit_agent_form,
    open_new_agent_form, select_hub_tab,
};
use crate::store::StoreHandle;
use crate::text::TextBuffer;

#[component]
pub fn HubWorkersView(store: StoreHandle) -> impl IntoView {
    let workers_memo = Memo::new(move |_| {
        store.with(|s| {
            let run_target = match &s.hub.run_prompt_form {
                Some(HubRunPromptForm::RunNow {
                    agent_id,
                    agent_name,
                    ..
                }) => Some((agent_id.clone(), agent_name.clone())),
                _ => None,
            };
            (
                s.hub.selected_workspace.clone(),
                s.hub.agents.clone(),
                s.hub.providers.clone(),
                s.hub.agent_form.open,
                s.hub.agent_form.editing_agent_id.clone(),
                run_target,
                s.hub.confirm.clone(),
            )
        })
    });

    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Agents & Workers"</h3>
                    <p class="hub-muted">"Assign a distinct LLM provider and model per worker, independent of the orchestrator."</p>
                </div>
                <button
                    type="button"
                    class="btn primary small"
                    on:click=move |_| store.update(open_new_agent_form)
                >
                    "+ New worker"
                </button>
            </div>

            {move || {
                let (ws, agents, providers, form_open, _edit_id, run_target, confirm) = workers_memo.get();
                let Some(workspace) = ws else {
                    return view! { <div class="hub-empty">"Select a workspace first."</div> }.into_any();
                };
                let filtered: Vec<_> = agents
                    .into_iter()
                    .filter(|a| a.workspace == workspace)
                    .collect();

                view! {
                    <>
                        {match confirm {
                            Some(HubConfirmAction::DeleteAgent { id, name }) => Some(view! {
                                <div class="hub-confirm">
                                    <span>{format!("Delete agent '{name}'?")}</span>
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        on:click=move |_| {
                                            if let Some(transport) = crate::transport::current() {
                                                transport.hub_agent_action(id.clone(), "delete");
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

                        {run_target.map(|(agent_id, agent_name)| {
                            let val = store.with(|s| match &s.hub.run_prompt_form {
                                Some(HubRunPromptForm::RunNow { prompt, .. }) => prompt.text.clone(),
                                _ => String::new(),
                            });
                            view! {
                                <div class="hub-card">
                                    <h4>{format!("Run {agent_name}")}</h4>
                                    <textarea
                                        class="input multiline"
                                        rows="3"
                                        placeholder="Task prompt for this run..."
                                        prop:value=val
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(HubRunPromptForm::RunNow { prompt, .. }) = &mut s.hub.run_prompt_form {
                                                    prompt.replace_text(v);
                                                }
                                            });
                                        }
                                    ></textarea>
                                    <div class="hub-form-actions">
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                let text = store.with(|s| match &s.hub.run_prompt_form {
                                                    Some(HubRunPromptForm::RunNow { prompt, .. }) => prompt.text.trim().to_owned(),
                                                    _ => String::new(),
                                                });
                                                if text.is_empty() {
                                                    return;
                                                }
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_run_agent(agent_id.clone(), text, true);
                                                }
                                            }
                                        >
                                            "Start run"
                                        </button>
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| store.update(|s| s.hub.run_prompt_form = None)
                                        >
                                            "Cancel"
                                        </button>
                                    </div>
                                </div>
                            }
                        })}

                        {form_open.then(|| render_agent_form(store, workspace.clone(), providers.as_ref()))}

                        <div class="hub-grid">
                            {if filtered.is_empty() {
                                view! { <div class="hub-empty">"No agents registered in this workspace yet."</div> }.into_any()
                            } else {
                                filtered.into_iter().map(|agent| {
                                    let aid_toggle = agent.id.clone();
                                    let aid_threads = agent.id.clone();
                                    let aid_del = agent.id.clone();
                                    let aid_run = agent.id.clone();
                                    let name_run = agent.name.clone();
                                    let name_del = agent.name.clone();
                                    let agent_edit = agent.clone();
                                    let is_paused = agent.state == HubAgentState::Paused;
                                    let is_orchestrator = agent.role == HubAgentRole::Orchestrator;
                                    let role_label = match agent.role {
                                        HubAgentRole::Orchestrator => "orchestrator",
                                        HubAgentRole::Worker => "worker",
                                    };
                                    let model_badge = match (&agent.provider, &agent.model) {
                                        (Some(p), Some(m)) => format!("{p} / {m}"),
                                        (Some(p), None) => format!("{p} / default"),
                                        (None, Some(m)) => format!("default / {m}"),
                                        (None, None) => "inherit Hub default".to_owned(),
                                    };
                                    view! {
                                        <article class="hub-card">
                                            <div class="hub-card-head">
                                                <div>
                                                    <strong>{agent.name}</strong>
                                                    <span class="hub-badge">{role_label}</span>
                                                    <span class="hub-badge" class:warn=is_paused>
                                                        {hub_agent_state_label(agent.state)}
                                                    </span>
                                                </div>
                                                <span class="hub-badge info">{model_badge}</span>
                                            </div>
                                            <div class="hub-card-meta">
                                                <span>{format!("mode: {}", agent.approval_mode)}</span>
                                                <span>{format!("profile: {}", agent.tool_profile.label())}</span>
                                                <span>{format!("deadline: {}s", agent.run_deadline_secs)}</span>
                                            </div>
                                            {agent.instructions.as_ref().filter(|s| !s.trim().is_empty()).map(|ins| {
                                                view! { <p class="hub-card-desc">{ins.clone()}</p> }
                                            })}
                                            <div class="hub-card-actions">
                                                {is_orchestrator.then(|| {
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="btn small primary"
                                                            on:click=move |_| store.update(|s| {
                                                                s.hub.run_prompt_form = Some(HubRunPromptForm::RunNow {
                                                                    agent_id: aid_run.clone(),
                                                                    agent_name: name_run.clone(),
                                                                    prompt: TextBuffer::new(""),
                                                                });
                                                            })
                                                        >
                                                            "Run"
                                                        </button>
                                                    }
                                                })}
                                                {(!is_orchestrator).then(|| view! {
                                                    <button
                                                        type="button"
                                                        class="btn small primary"
                                                        on:click=move |_| {
                                                            store.update(|s| {
                                                                s.hub.session.session_id = None;
                                                                s.hub.session.events = None;
                                                                select_hub_tab(s, HubTab::Chat);
                                                            });
                                                            if let Some(transport) = crate::transport::current() {
                                                                transport.hub_fetch_agent_threads(aid_threads.clone());
                                                            }
                                                        }
                                                    >
                                                        "Open chat"
                                                    </button>
                                                })}
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| store.update(|s| open_edit_agent_form(s, &agent_edit))
                                                >
                                                    "Edit"
                                                </button>
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| {
                                                        let act = if is_paused { "resume" } else { "pause" };
                                                        if let Some(transport) = crate::transport::current() {
                                                            transport.hub_agent_action(aid_toggle.clone(), act);
                                                        }
                                                    }
                                                >
                                                    {if is_paused { "Resume" } else { "Pause" }}
                                                </button>
                                                <button
                                                    type="button"
                                                    class="btn small danger"
                                                    on:click=move |_| store.update(|s| {
                                                        s.hub.confirm = Some(HubConfirmAction::DeleteAgent {
                                                            id: aid_del.clone(),
                                                            name: name_del.clone(),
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

#[component]
pub fn HubOrchestratorCard(store: StoreHandle) -> impl IntoView {
    let info = Memo::new(move |_| {
        store.with(|s| {
            let workspace = s.hub.selected_workspace.clone();
            let orch = workspace
                .as_ref()
                .and_then(|ws| {
                    s.hub
                        .workspaces
                        .iter()
                        .find(|item| &item.workspace == ws)
                        .and_then(|overview| overview.orchestrator.clone())
                })
                .or_else(|| {
                    let ws = workspace.clone()?;
                    s.hub
                        .agents
                        .iter()
                        .find(|agent| {
                            agent.workspace == ws && agent.role == HubAgentRole::Orchestrator
                        })
                        .cloned()
                });
            (workspace, orch)
        })
    });

    view! {
        <div class="hub-settings-detail">
            <p class="hub-muted">
                "The orchestrator receives every operator message for this workspace. Changing its provider or model applies to its live thread immediately."
            </p>
            {move || {
                let (workspace, orch) = info.get();
                let Some(workspace) = workspace else {
                    return view! { <div class="hub-empty">"Select a workspace in the left rail first."</div> }.into_any();
                };
                let Some(agent) = orch else {
                    return view! {
                        <div class="hub-empty">
                            "This workspace has no orchestrator yet. Register the workspace again to create one."
                        </div>
                    }.into_any();
                };
                let provider = agent.provider.clone().unwrap_or_else(|| "Hub default".to_owned());
                let model = agent.model.clone().unwrap_or_else(|| "provider default".to_owned());
                let edit_agent = agent.clone();
                view! {
                    <div class="hub-card">
                        <div class="hub-card-head">
                            <div>
                                <strong>{agent.name.clone()}</strong>
                                <span class="hub-badge">"orchestrator"</span>
                                <span class="hub-badge" class:warn=agent.state == HubAgentState::Paused>
                                    {hub_agent_state_label(agent.state)}
                                </span>
                            </div>
                            <span class="hub-badge info">{format!("{provider} / {model}")}</span>
                        </div>
                        <div class="hub-card-meta">
                            <span>{format!("mode: {}", agent.approval_mode)}</span>
                            <span>{format!("workspace: {workspace}")}</span>
                        </div>
                        <div class="hub-card-actions">
                            <button
                                type="button"
                                class="btn small primary"
                                on:click=move |_| store.update(|s| open_edit_agent_form(s, &edit_agent))
                            >
                                "Edit provider & model"
                            </button>
                        </div>
                    </div>
                }
                .into_any()
            }}
        </div>
    }
}

fn render_agent_form(
    store: StoreHandle,
    workspace: String,
    providers: Option<&meerai_web_protocol::ProvidersResponse>,
) -> AnyView {
    let snapshot = store.with(|s| s.hub.agent_form.clone());
    let editing = snapshot.editing_agent_id.clone();
    let prov_list = providers.map(|p| p.providers.clone()).unwrap_or_default();
    let sel_prov = snapshot.provider.clone().unwrap_or_default();
    let model_list = providers
        .map(|p| {
            p.models
                .iter()
                .filter(|m| sel_prov.is_empty() || m.provider == sel_prov)
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let sel_model = snapshot.model.text.clone();

    view! {
        <div class="hub-card hub-form-grid">
            <h4>{if editing.is_some() { "Edit agent" } else { "New worker" }}</h4>
            <div class="hub-fields-2">
                <div>
                    <label class="hub-label">"Name"</label>
                    <input
                        type="text"
                        class="input"
                        disabled=editing.is_some()
                        prop:value=snapshot.name.text
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.name.replace_text(v));
                        }
                    />
                </div>
                <div>
                    <label class="hub-label">"Approval mode"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.approval_mode = v);
                        }
                    >
                        {["ask", "plan", "auto"].into_iter().map(|m| {
                            let sel = snapshot.approval_mode == m;
                            view! { <option value=m prop:selected=sel>{m}</option> }
                        }).collect_view()}
                    </select>
                </div>
                <div>
                    <label class="hub-label">"LLM Provider (Hub vault)"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.agent_form.provider = (!v.is_empty()).then_some(v);
                            });
                        }
                    >
                        <option value="" prop:selected=sel_prov.is_empty()>"Inherit Hub default"</option>
                        {prov_list.into_iter().map(|p| {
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
                    <label class="hub-label">"Model (pick or override below)"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.model.replace_text(v));
                        }
                    >
                        <option value="" prop:selected=sel_model.is_empty()>"Provider default"</option>
                        {model_list.into_iter().map(|m| {
                            let mid = m.id.clone();
                            let sel = sel_model == mid;
                            view! {
                                <option value=mid prop:selected=sel>
                                    {format!("{}/{}", m.provider, m.display_name)}
                                </option>
                            }
                        }).collect_view()}
                    </select>
                </div>
                <div>
                    <label class="hub-label">"Custom model id"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="e.g. gpt-5 or claude-sonnet-4"
                        prop:value=sel_model
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.agent_form.model.replace_text(v));
                        }
                    />
                </div>
                <div>
                    <label class="hub-label">"Tool profile"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| {
                                s.hub.agent_form.tool_profile = match v.as_str() {
                                    "content" => HubToolProfile::Content,
                                    "support" => HubToolProfile::Support,
                                    "readonly" => HubToolProfile::Readonly,
                                    _ => HubToolProfile::Full,
                                };
                            });
                        }
                    >
                        {[HubToolProfile::Full, HubToolProfile::Content, HubToolProfile::Support, HubToolProfile::Readonly].into_iter().map(|tp| {
                            let sel = snapshot.tool_profile == tp;
                            view! { <option value=tp.label() prop:selected=sel>{tp.label()}</option> }
                        }).collect_view()}
                    </select>
                </div>
                <div>
                    <label class="hub-label">"Workspace isolation"</label>
                    <select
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
                        <option value="shared_lock" prop:selected=snapshot.workspace_isolation == HubWorkspaceIsolation::SharedLock>"shared_lock"</option>
                        <option value="git_worktree" prop:selected=snapshot.workspace_isolation == HubWorkspaceIsolation::GitWorktree>"git_worktree"</option>
                    </select>
                </div>
                <div>
                    <label class="hub-label">"Notify manager"</label>
                    <select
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
                        <option value="always" prop:selected=snapshot.notify_manager == HubNotifyMode::Always>"always"</option>
                        <option value="on_exception" prop:selected=snapshot.notify_manager == HubNotifyMode::OnException>"on_exception"</option>
                        <option value="never" prop:selected=snapshot.notify_manager == HubNotifyMode::Never>"never"</option>
                    </select>
                </div>
            </div>

            <label class="hub-label">"Instructions"</label>
            <textarea
                class="input multiline"
                rows="3"
                prop:value=snapshot.instructions.text
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| s.hub.agent_form.instructions.replace_text(v));
                }
            ></textarea>

            <div class="hub-form-actions">
                <button
                    type="button"
                    class="btn small primary"
                    on:click=move |_| {
                        let f = store.with(|s| s.hub.agent_form.clone());
                        let Some(transport) = crate::transport::current() else {
                            return;
                        };
                        let prov = f.provider.filter(|s| !s.trim().is_empty());
                        let model = (!f.model.text.trim().is_empty()).then(|| f.model.text.trim().to_owned());
                        let instructions = (!f.instructions.text.trim().is_empty()).then(|| f.instructions.text.clone());
                        let def = (!f.agent_definition.text.trim().is_empty()).then(|| f.agent_definition.text.clone());
                        let max_cost = f.max_cost_usd.text.trim().parse::<f64>().ok();
                        let deadline = f.run_deadline_secs.text.trim().parse::<u64>().unwrap_or(1800);

                        if let Some(id) = f.editing_agent_id {
                            transport.hub_update_agent(id, UpdateAgentRequest {
                                agent_definition: Some(def),
                                instructions: Some(instructions),
                                provider: Some(prov),
                                model: Some(model),
                                approval_mode: Some(f.approval_mode),
                                tool_profile: Some(f.tool_profile),
                                workspace_isolation: Some(f.workspace_isolation),
                                notify_manager: Some(f.notify_manager),
                                run_deadline_secs: Some(deadline),
                                max_cost_usd: Some(max_cost),
                                ..Default::default()
                            });
                        } else {
                            let name = f.name.text.trim().to_owned();
                            if name.is_empty() {
                                store.update(|s| s.hub.error = Some("Agent name is required".to_owned()));
                                return;
                            }
                            transport.hub_create_agent(CreateAgentRequest {
                                name,
                                workspace: workspace.clone(),
                                role: HubAgentRole::Worker,
                                agent_definition: def,
                                instructions,
                                provider: prov,
                                model,
                                approval_mode: f.approval_mode,
                                tool_profile: f.tool_profile,
                                allowed_tools: None,
                                permissions_yaml: None,
                                workspace_isolation: f.workspace_isolation,
                                notify_manager: f.notify_manager,
                                run_deadline_secs: deadline,
                                max_cost_usd: max_cost,
                                max_concurrency: None,
                            });
                        }
                    }
                >
                    "Save"
                </button>
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| store.update(|s| s.hub.agent_form.open = false)
                >
                    "Cancel"
                </button>
            </div>
        </div>
    }.into_any()
}
