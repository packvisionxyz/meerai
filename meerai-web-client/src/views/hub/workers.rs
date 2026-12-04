use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{HubAgentRole, HubAgentState, HubNotifyMode, HubWorkspaceIsolation};

use crate::state::{
    HubConfirmAction, HubRunPromptForm, HubTab, agent_model_badge, agent_sampling_summary,
    hub_agent_state_label, is_orchestrator_delegate_only, missing_starter_templates,
    open_edit_agent_form, open_hub_confirm, open_new_orchestrator_form, open_new_worker_form,
    select_hub_tab,
};
use crate::store::StoreHandle;
use crate::text::TextBuffer;
use crate::views::composer_controls::is_submit_key;

#[component]
pub fn HubTeamView(store: StoreHandle) -> impl IntoView {
    let open_menu_id = RwSignal::new(Option::<String>::None);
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
                s.hub.providers.clone(),
                s.hub.workspaces.clone(),
            )
        })
    });

    view! {
        <div class="hub-section">
            {move || {
                open_menu_id.get().is_some().then(|| view! {
                    <div class="hub-menu-backdrop" on:click=move |_| open_menu_id.set(None)></div>
                })
            }}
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
                let (ws, agents, templates, run_target, _providers, _workspaces) =
                    team_memo.get();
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
                        <TeamRosterRow workspace=workspace.clone() orchestrator=active_orchestrator.clone() />

                        {match orchestrator {
                            Some(agent) => {
                                let (badge, sampling) = store.with(|s| {
                                    (
                                        agent_model_badge(&agent, &s.hub),
                                        agent_sampling_summary(&agent, &s.hub),
                                    )
                                });
                                let running_here = run_target
                                    .as_ref()
                                    .is_some_and(|(id, _)| id == &agent.id);
                                orchestrator_card(store, agent, badge, sampling, running_here, open_menu_id)
                            }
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
                                workers.into_iter().map(|agent| {
                                    let (badge, sampling) = store.with(|s| {
                                        (
                                            agent_model_badge(&agent, &s.hub),
                                            agent_sampling_summary(&agent, &s.hub),
                                        )
                                    });
                                    let running_here = run_target
                                        .as_ref()
                                        .is_some_and(|(id, _)| id == &agent.id);
                                    worker_card(store, agent, badge, sampling, running_here, open_menu_id)
                                }).collect_view().into_any()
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

fn orchestrator_card(
    store: StoreHandle,
    agent: meerai_web_protocol::hub::HubAgentDto,
    model_badge: String,
    sampling_summary: String,
    running_here: bool,
    open_menu_id: RwSignal<Option<String>>,
) -> AnyView {
    let aid_run = agent.id.clone();
    let name_run = agent.name.clone();
    let aid_threads = agent.id.clone();
    let aid_menu = agent.id.clone();
    let aid_run_submit = agent.id.clone();
    let name_run_form = agent.name.clone();
    let agent_menu = agent.clone();
    let is_paused = agent.state == HubAgentState::Paused;
    let is_delegate_only = is_orchestrator_delegate_only(agent.allowed_tools.as_deref());
    view! {
        <div class="hub-subsection-head">
            <h4>"Orchestrator (Workspace Manager)"</h4>
        </div>
        <article
            class="hub-card hub-orch-card"
            class:menu-open=move || open_menu_id.get().as_deref() == Some(aid_menu.as_str())
        >
            <div class="hub-card-head">
                <div class="hub-card-title-row">
                    <strong>{agent.name}</strong>
                    <span class="hub-badge role-orch">"Manager"</span>
                    <span class="hub-badge fixed" title="Orchestrator always runs in Auto approval mode">
                        "Approval: Auto (fixed)"
                    </span>
                    {is_delegate_only.then(|| view! {
                        <span class="hub-badge" title="Restricted to read-only inspection and Hub coordination tools; runs non-blocking alongside active writers">
                            "Delegate only"
                        </span>
                    })}
                    <span class="hub-badge" class:warn=is_paused>
                        {hub_agent_state_label(agent.state)}
                    </span>
                </div>
                <span class="hub-badge info">{model_badge}</span>
            </div>
            <div class="hub-card-meta">
                <span>{sampling_summary}</span>
                <span>{format!("deadline: {}s", agent.run_deadline_secs)}</span>
                {agent.max_cost_usd.map(|c| {
                    let w = match agent.cost_window {
                        meerai_web_protocol::hub::HubCostWindow::Lifetime => "lifetime",
                        meerai_web_protocol::hub::HubCostWindow::Daily => "daily",
                        meerai_web_protocol::hub::HubCostWindow::Monthly => "monthly",
                    };
                    view! { <span>{format!("budget: ${c:.2} ({w})")}</span> }
                })}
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
                {agent_overflow_menu(store, agent_menu, open_menu_id)}
            </div>
            {running_here.then(|| inline_run_form(store, aid_run_submit, name_run_form))}
        </article>
    }
    .into_any()
}

fn worker_card(
    store: StoreHandle,
    agent: meerai_web_protocol::hub::HubAgentDto,
    model_badge: String,
    sampling_summary: String,
    running_here: bool,
    open_menu_id: RwSignal<Option<String>>,
) -> AnyView {
    let aid_run = agent.id.clone();
    let name_run = agent.name.clone();
    let aid_threads = agent.id.clone();
    let aid_menu = agent.id.clone();
    let aid_run_submit = agent.id.clone();
    let name_run_form = agent.name.clone();
    let agent_menu = agent.clone();
    let is_paused = agent.state == HubAgentState::Paused;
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
        <article
            class="hub-card hub-worker-card"
            class:menu-open=move || open_menu_id.get().as_deref() == Some(aid_menu.as_str())
        >
            <div class="hub-card-head">
                <div class="hub-card-title-row">
                    <strong>{agent.name}</strong>
                    <span class="hub-badge role-worker">"Worker"</span>
                    <span class="hub-badge" class:warn=is_paused>
                        {hub_agent_state_label(agent.state)}
                    </span>
                </div>
                <span class="hub-badge info">{model_badge}</span>
            </div>
            <div class="hub-card-meta">
                <span>{sampling_summary}</span>
                <span>{format!("approval: {}", agent.approval_mode)}</span>
                <span>{format!("tools: {}", agent.tool_profile.label())}</span>
                <span>{isolation_label}</span>
                <span>{notify_label}</span>
                {agent.max_cost_usd.map(|c| {
                    let w = match agent.cost_window {
                        meerai_web_protocol::hub::HubCostWindow::Lifetime => "lifetime",
                        meerai_web_protocol::hub::HubCostWindow::Daily => "daily",
                        meerai_web_protocol::hub::HubCostWindow::Monthly => "monthly",
                    };
                    view! { <span>{format!("budget: ${c:.2} ({w})")}</span> }
                })}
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
                    class="btn small"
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
                {agent_overflow_menu(store, agent_menu, open_menu_id)}
            </div>
            {running_here.then(|| inline_run_form(store, aid_run_submit, name_run_form))}
        </article>
    }
    .into_any()
}

fn agent_overflow_menu(
    store: StoreHandle,
    agent: meerai_web_protocol::hub::HubAgentDto,
    open_menu_id: RwSignal<Option<String>>,
) -> AnyView {
    let aid_toggle_open = agent.id.clone();
    let aid_is_open = agent.id.clone();
    let aid_menu = agent.id.clone();
    let aid_action = agent.id.clone();
    let aid_del = agent.id.clone();
    let name_del = agent.name.clone();
    let role_del = agent.role;
    let is_paused = agent.state == HubAgentState::Paused;
    let agent_edit = agent;

    view! {
        <div
            class="hub-menu-anchor"
            on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                if ev.key() == "Escape" {
                    ev.stop_propagation();
                    open_menu_id.set(None);
                }
            }
        >
            <button
                type="button"
                class="btn small hub-menu-trigger"
                aria-haspopup="menu"
                aria-label="More actions"
                title="More actions"
                aria-expanded=move || (open_menu_id.get().as_deref() == Some(aid_is_open.as_str())).to_string()
                on:click=move |_| {
                    let target = aid_toggle_open.clone();
                    open_menu_id.update(|cur| {
                        if cur.as_deref() == Some(target.as_str()) {
                            *cur = None;
                        } else {
                            *cur = Some(target);
                        }
                    });
                }
            >
                "⋯"
            </button>
            {move || {
                (open_menu_id.get().as_deref() == Some(aid_menu.as_str())).then(|| {
                    let edit_target = agent_edit.clone();
                    let toggle_id = aid_action.clone();
                    let del_id = aid_del.clone();
                    let del_name = name_del.clone();
                    view! {
                        <div class="hub-menu-popover" role="menu">
                            <button
                                type="button"
                                class="hub-menu-item"
                                role="menuitem"
                                on:click=move |_| {
                                    open_menu_id.set(None);
                                    open_edit_agent_modal(store, &edit_target);
                                }
                            >
                                "Configure"
                            </button>
                            <button
                                type="button"
                                class="hub-menu-item"
                                role="menuitem"
                                on:click=move |_| {
                                    open_menu_id.set(None);
                                    let act = if is_paused { "resume" } else { "pause" };
                                    if let Some(transport) = crate::transport::current() {
                                        transport.hub_agent_action(toggle_id.clone(), act);
                                    }
                                }
                            >
                                {if is_paused { "Resume" } else { "Pause" }}
                            </button>
                            <div class="hub-menu-sep" role="separator"></div>
                            <button
                                type="button"
                                class="hub-menu-item danger"
                                role="menuitem"
                                on:click=move |_| {
                                    open_menu_id.set(None);
                                    let id = del_id.clone();
                                    let name = del_name.clone();
                                    store.update(move |s| {
                                        open_hub_confirm(
                                            s,
                                            HubConfirmAction::DeleteAgent {
                                                id,
                                                name,
                                                role: role_del,
                                            },
                                        );
                                    });
                                }
                            >
                                "Delete"
                            </button>
                        </div>
                    }
                })
            }}
        </div>
    }
    .into_any()
}

fn inline_run_form(store: StoreHandle, agent_id: String, agent_name: String) -> AnyView {
    let prompt_memo = Memo::new(move |_| {
        store.with(|s| match &s.hub.run_prompt_form {
            Some(HubRunPromptForm::RunNow { prompt, .. }) => prompt.text.clone(),
            _ => String::new(),
        })
    });
    let submit = {
        let agent_id = agent_id.clone();
        move || {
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
    };
    let submit_enter = submit.clone();
    let submit_btn = submit;

    view! {
        <div class="hub-inline-form">
            <h4>{format!("Run {agent_name}")}</h4>
            <textarea
                class="input multiline"
                rows="3"
                placeholder="Task prompt for this run..."
                prop:value=move || prompt_memo.get()
                on:input=move |ev| {
                    let v = event_target_value(&ev);
                    store.update(|s| {
                        if let Some(HubRunPromptForm::RunNow { prompt, .. }) = &mut s.hub.run_prompt_form {
                            prompt.replace_text(v);
                        }
                    });
                }
                on:keydown=move |ev| {
                    if is_submit_key(&ev) {
                        ev.prevent_default();
                        submit_enter();
                    } else if ev.key() == "Escape" {
                        ev.prevent_default();
                        ev.stop_propagation();
                        store.update(|s| s.hub.run_prompt_form = None);
                    }
                }
            ></textarea>
            <div class="hub-form-actions">
                <button
                    type="button"
                    class="btn small primary"
                    disabled=move || prompt_memo.get().trim().is_empty()
                    on:click=move |_| submit_btn()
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
    if let Some(net) = &caps.network {
        match net.mode {
            meerai_web_protocol::NetworkAccessMode::Deny => parts.push("net:deny".to_owned()),
            meerai_web_protocol::NetworkAccessMode::Allowlist => {
                parts.push(format!("net:allowlist({})", net.allowlist.len()))
            }
            meerai_web_protocol::NetworkAccessMode::AllowAll => parts.push("net:all".to_owned()),
        }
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
