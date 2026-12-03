use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{HubAgentRole, HubAgentState, HubNotifyMode, HubWorkspaceIsolation};

use crate::state::{
    HubConfirmAction, HubRunPromptForm, HubTab, hub_agent_state_label,
    is_orchestrator_delegate_only, missing_starter_templates, open_edit_agent_form,
    open_new_orchestrator_form, open_new_worker_form, select_hub_tab,
};
use crate::store::StoreHandle;
use crate::text::TextBuffer;

#[component]
pub fn HubTeamView(store: StoreHandle) -> impl IntoView {
    let team_memo = Memo::new(move |_| {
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
                s.hub.worker_templates.clone(),
                run_target,
                s.hub.confirm.clone(),
            )
        })
    });

    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Team"</h3>
                    <p class="hub-muted">
                        "The Orchestrator manages this workspace in Auto approval mode and delegates specialized tasks to Workers."
                    </p>
                </div>
                {move || {
                    let has_workspace =
                        store.with(|s| s.hub.selected_workspace.is_some());
                    has_workspace.then(|| view! {
                        <button
                            type="button"
                            class="btn primary small"
                            on:click=move |_| {
                                open_new_worker_modal(store);
                            }
                        >
                            "+ New worker"
                        </button>
                    })
                }}
            </div>

            {move || {
                let (ws, agents, templates, run_target, confirm) = team_memo.get();
                let Some(workspace) = ws else {
                    return view! {
                        <div class="hub-empty">
                            "Select a workspace in the left rail to see its team."
                        </div>
                    }.into_any();
                };
                let orchestrator = agents
                    .iter()
                    .find(|a| a.workspace == workspace && a.role == HubAgentRole::Orchestrator)
                    .cloned();
                let active_orchestrator = agents
                    .iter()
                    .find(|a| {
                        a.workspace == workspace
                            && a.role == HubAgentRole::Orchestrator
                            && a.state == HubAgentState::Active
                    })
                    .map(|a| a.name.clone());
                let missing_count =
                    missing_starter_templates(&workspace, &agents, &templates).len();
                let workers: Vec<_> = agents
                    .into_iter()
                    .filter(|a| a.workspace == workspace && a.role == HubAgentRole::Worker)
                    .collect();
                let seed_ws = workspace.clone();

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

                        <TeamRosterRow workspace=workspace.clone() orchestrator=active_orchestrator.clone() />

                        {match orchestrator {
                            Some(agent) => orchestrator_card(store, agent),
                            None => missing_orchestrator_card(store),
                        }}

                        <div class="hub-subsection-head">
                            <h4>{format!("Workers · {}", worker_heading(workers.len()))}</h4>
                            {(missing_count > 0).then(|| {
                                let label = if workers.is_empty() {
                                    format!("Seed starter workers ({missing_count})")
                                } else {
                                    format!("Add missing starter workers ({missing_count})")
                                };
                                view! {
                                    <button
                                        type="button"
                                        class="btn small"
                                        title="Create missing domain-agnostic starter workers (explorer, planner, implementer, reviewer, integrator)"
                                        on:click=move |_| {
                                            if let Some(transport) = crate::transport::current() {
                                                transport.hub_seed_starter_workers(seed_ws.clone());
                                            }
                                        }
                                    >
                                        {label}
                                    </button>
                                }
                            })}
                        </div>

                        <div class="hub-grid">
                            {if workers.is_empty() {
                                view! {
                                    <div class="hub-empty">
                                        "No workers yet. Seed starter workers or click + New worker."
                                    </div>
                                }.into_any()
                            } else {
                                workers.into_iter().map(|agent| worker_card(store, agent)).collect_view().into_any()
                            }}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}

fn prefetch_modal_data(store: StoreHandle) {
    let (needs_providers, needs_templates, ws_for_catalog) = store.with(|s| {
        let ws = s
            .hub
            .workspace_catalog
            .is_none()
            .then(|| s.hub.selected_workspace.clone())
            .flatten();
        (
            s.hub.providers.is_none(),
            s.hub.worker_templates.is_empty(),
            ws,
        )
    });
    if let Some(transport) = crate::transport::current() {
        if needs_providers {
            transport.hub_fetch_providers();
        }
        if needs_templates {
            transport.hub_fetch_worker_templates();
        }
        if let Some(ws) = ws_for_catalog {
            transport.hub_fetch_workspace_catalog(ws);
        }
    }
}

fn open_new_worker_modal(store: StoreHandle) {
    prefetch_modal_data(store);
    store.update(open_new_worker_form);
}

fn open_new_orchestrator_modal(store: StoreHandle) {
    prefetch_modal_data(store);
    store.update(open_new_orchestrator_form);
}

fn open_edit_agent_modal(store: StoreHandle, agent: &meerai_web_protocol::hub::HubAgentDto) {
    prefetch_modal_data(store);
    store.update(|s| open_edit_agent_form(s, agent));
}

#[component]
fn TeamRosterRow(workspace: String, orchestrator: Option<String>) -> impl IntoView {
    view! {
        <div class="hub-card">
            <div class="hub-card-head">
                <div>
                    <strong>{short_name(&workspace)}</strong>
                    <span class="hub-badge">"workspace"</span>
                </div>
                <span class="hub-muted">{workspace.clone()}</span>
            </div>
            <div class="hub-card-meta">
                <span>
                    {match &orchestrator {
                        Some(name) => format!("Active manager: {name}"),
                        None => "Active manager: none — create or resume the orchestrator below".to_owned(),
                    }}
                </span>
            </div>
        </div>
    }
}

fn missing_orchestrator_card(store: StoreHandle) -> AnyView {
    view! {
        <div class="hub-subsection-head">
            <h4>"Orchestrator (Workspace Manager)"</h4>
        </div>
        <article class="hub-card hub-orch-card">
            <div class="hub-card-head">
                <div>
                    <strong>"No orchestrator configured"</strong>
                    <span class="hub-badge warn">"Missing"</span>
                </div>
                <button
                    type="button"
                    class="btn small primary"
                    on:click=move |_| open_new_orchestrator_modal(store)
                >
                    "+ Create orchestrator"
                </button>
            </div>
            <p class="hub-card-desc hub-muted">
                "The Orchestrator plans tasks, delegates work to Workers, and handles Workspace chat. Its approval mode is always Auto."
            </p>
        </article>
    }
    .into_any()
}

fn orchestrator_card(store: StoreHandle, agent: meerai_web_protocol::hub::HubAgentDto) -> AnyView {
    let aid_run = agent.id.clone();
    let name_run = agent.name.clone();
    let agent_edit = agent.clone();
    let provider = agent
        .provider
        .clone()
        .unwrap_or_else(|| "Hub default".to_owned());
    let model = agent
        .model
        .clone()
        .unwrap_or_else(|| "provider default".to_owned());
    let is_paused = agent.state == HubAgentState::Paused;
    let is_delegate_only = is_orchestrator_delegate_only(agent.allowed_tools.as_deref());
    let aid_toggle = agent.id.clone();
    let aid_threads = agent.id.clone();
    let aid_del = agent.id.clone();
    let name_del = agent.name.clone();
    view! {
        <div class="hub-subsection-head">
            <h4>"Orchestrator (Workspace Manager)"</h4>
        </div>
        <article class="hub-card hub-orch-card">
            <div class="hub-card-head">
                <div>
                    <strong>{agent.name}</strong>
                    <span class="hub-badge role-orch">"Manager"</span>
                    <span class="hub-badge fixed" title="Orchestrator always runs in Auto approval mode">
                        "Approval: Auto (fixed)"
                    </span>
                    {is_delegate_only.then(|| view! {
                        <span class="hub-badge" title="Restricted to read-only inspection and Hub coordination tools">
                            "Delegate only"
                        </span>
                    })}
                    <span class="hub-badge" class:warn=is_paused>
                        {hub_agent_state_label(agent.state)}
                    </span>
                </div>
                <span class="hub-badge info">{format!("{provider} / {model}")}</span>
            </div>
            <div class="hub-card-meta">
                <span>{format!("deadline: {}s", agent.run_deadline_secs)}</span>
                {agent.max_cost_usd.map(|c| view! { <span>{format!("budget: ${c:.2}")}</span> })}
                {capabilities_summary(agent.capabilities.as_ref()).map(|summary| view! {
                    <span>{format!("ceiling: {summary}")}</span>
                })}
            </div>
            {agent.instructions.as_ref().filter(|s| !s.trim().is_empty()).map(|ins| {
                view! { <p class="hub-card-desc">{ins.clone()}</p> }
            })}
            <div class="hub-card-actions">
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
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| open_edit_agent_modal(store, &agent_edit)
                >
                    "Configure"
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
    .into_any()
}

fn worker_card(store: StoreHandle, agent: meerai_web_protocol::hub::HubAgentDto) -> AnyView {
    let aid_toggle = agent.id.clone();
    let aid_threads = agent.id.clone();
    let aid_del = agent.id.clone();
    let name_del = agent.name.clone();
    let agent_edit = agent.clone();
    let is_paused = agent.state == HubAgentState::Paused;
    let model_badge = match (&agent.provider, &agent.model) {
        (Some(p), Some(m)) => format!("{p} / {m}"),
        (Some(p), None) => format!("{p} / default"),
        (None, Some(m)) => format!("default / {m}"),
        (None, None) => "inherit Hub default".to_owned(),
    };
    let notify_label = match agent.notify_manager {
        HubNotifyMode::Always => "notify: always",
        HubNotifyMode::OnException => "notify: on blocked/error",
        HubNotifyMode::Never => "notify: never",
    };
    let isolation_label = match agent.workspace_isolation {
        HubWorkspaceIsolation::SharedLock => "shared lock",
        HubWorkspaceIsolation::GitWorktree => "git worktree",
    };
    view! {
        <article class="hub-card hub-worker-card">
            <div class="hub-card-head">
                <div>
                    <strong>{agent.name}</strong>
                    <span class="hub-badge role-worker">"Worker"</span>
                    <span class="hub-badge" class:warn=is_paused>
                        {hub_agent_state_label(agent.state)}
                    </span>
                </div>
                <span class="hub-badge info">{model_badge}</span>
            </div>
            <div class="hub-card-meta">
                <span>{format!("approval: {}", agent.approval_mode)}</span>
                <span>{format!("tools: {}", agent.tool_profile.label())}</span>
                <span>{isolation_label}</span>
                <span>{notify_label}</span>
                {capabilities_summary(agent.capabilities.as_ref()).map(|summary| view! {
                    <span>{summary}</span>
                })}
            </div>
            {agent.instructions.as_ref().filter(|s| !s.trim().is_empty()).map(|ins| {
                view! { <p class="hub-card-desc">{ins.clone()}</p> }
            })}
            <div class="hub-card-actions">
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
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| open_edit_agent_modal(store, &agent_edit)
                >
                    "Configure"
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
    .into_any()
}

fn worker_heading(count: usize) -> String {
    if count == 1 {
        "1 worker".to_owned()
    } else {
        format!("{count} workers")
    }
}

fn capabilities_summary(
    caps: Option<&meerai_web_protocol::hub::HubAgentCapabilities>,
) -> Option<String> {
    let caps = caps.filter(|c| !c.is_empty())?;
    let mut parts = Vec::new();
    if !caps.mcp_servers.is_empty() {
        parts.push(format!("mcp:{}", caps.mcp_servers.len()));
    }
    if !caps.working_dirs.is_empty() {
        parts.push(format!("dirs:{}", caps.working_dirs.len()));
    }
    if !caps.subagents.is_empty() {
        parts.push(format!("subagents:{}", caps.subagents.len()));
    }
    if !caps.tools.is_empty() {
        parts.push(format!("tools:{}", caps.tools.len()));
    }
    (!parts.is_empty()).then(|| format!("perms: {}", parts.join(" · ")))
}

fn short_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
        .to_owned()
}
