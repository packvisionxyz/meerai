use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{HubAgentRole, HubRunState};

use crate::state::{
    HubTab, HubWorkerWorkTone, discovery_has_untrusted_items, hub_badge_count,
    latest_broken_orchestrator_run, open_hub_session, open_hub_trust_review,
    open_new_workspace_form, reopen_hub_session_recovery, select_hub_tab, select_hub_workspace,
    start_new_hub_orchestrator_session, worker_works_for_workspace,
};
use crate::store::StoreHandle;

use super::{chat, inbox, inspector, runs, settings, tasks, triggers, workers};

#[component]
pub fn HubWorkspace(store: StoreHandle) -> impl IntoView {
    let tab_memo = Memo::new(move |_| store.with(|s| s.hub.tab));
    let badge_memo = Memo::new(move |_| store.with(hub_badge_count));
    let connected_memo = Memo::new(move |_| store.with(|s| s.hub.connected));

    view! {
        <div class="hub-shell" class:rail-closed=move || !store.with(|s| s.hub.rail_open)>
            <WorkspaceRail store=store />
            <div class="hub-main">
                <nav class="hub-tabs" role="tablist" aria-label="Hub sections">
                    {HubTab::ALL.into_iter().map(|tab| {
                        let is_ops = tab == HubTab::Ops;
                        view! {
                            <button
                                type="button"
                                class="hub-tab"
                                class:active=move || tab_memo.get() == tab
                                role="tab"
                                title=tab.hint()
                                aria-selected=move || (tab_memo.get() == tab).to_string()
                                on:click=move |_| {
                                    store.update(|s| select_hub_tab(s, tab));
                                    refresh_for_tab(store, tab);
                                }
                            >
                                <span>{tab.label()}</span>
                                {(is_ops && badge_memo.get() > 0).then(|| view! {
                                    <span class="hub-tab-count">{badge_memo.get()}</span>
                                })}
                            </button>
                        }
                    }).collect_view()}
                    <div class="hub-tabs-spacer"></div>
                    {move || {
                        let untrusted_ws = store.with(|s| {
                            let sel = s.hub.selected_workspace.as_deref()?;
                            s.hub
                                .workspaces
                                .iter()
                                .find(|w| w.workspace == sel)
                                .filter(|w| discovery_has_untrusted_items(&w.discovery))
                                .map(|w| w.workspace.clone())
                        });
                        untrusted_ws.map(|ws| view! {
                            <button
                                type="button"
                                class="hub-recovery-pill"
                                title="Review and trust workspace MCP, tools, hooks, crons, or Telegram configs"
                                on:click=move |_| {
                                    let target = ws.clone();
                                    store.update(move |s| open_hub_trust_review(s, target));
                                }
                            >
                                "Review trust"
                            </button>
                        })
                    }}
                    {move || {
                        let recovery = store.with(|s| latest_broken_orchestrator_run(&s.hub));
                        recovery.map(|run| {
                            let tip = format!(
                                "Last orchestrator run ended as {}. Click for recovery options.",
                                run_state_label(run.state)
                            );
                            view! {
                                <button
                                    type="button"
                                    class="hub-recovery-pill"
                                    title=tip
                                    on:click=move |_| store.update(reopen_hub_session_recovery)
                                >
                                    "Recovery needed"
                                </button>
                            }
                        })
                    }}
                    <button
                        type="button"
                        class="hub-bell"
                        title="Notifications"
                        aria-label="Notifications"
                        aria-expanded=move || store.with(|s| s.hub.notifications_open).to_string()
                        on:click=move |_| store.update(|s| s.hub.notifications_open = !s.hub.notifications_open)
                    >
                        <span>"Alerts"</span>
                        {move || {
                            let count = store.with(|s| {
                                let unacked = s.hub.notifications.iter().filter(|n| !n.acknowledged).count();
                                let rec = usize::from(latest_broken_orchestrator_run(&s.hub).is_some());
                                unacked + rec
                            });
                            (count > 0).then(|| view! { <span class="hub-bell-count">{count}</span> })
                        }}
                    </button>
                    {move || store.with(|s| s.hub.notifications_open).then(|| {
                        let (rows, recovery) = store.with(|s| {
                            (
                                s.hub
                                    .notifications
                                    .iter()
                                    .filter(|n| !n.acknowledged)
                                    .cloned()
                                    .collect::<Vec<_>>(),
                                latest_broken_orchestrator_run(&s.hub),
                            )
                        });
                        let has_rows = !rows.is_empty();
                        view! {
                            <aside class="hub-notif-panel" aria-label="Notifications">
                                <div class="hub-notif-head">
                                    <h3>"Alerts"</h3>
                                    <div class="hub-row-actions">
                                        {has_rows.then(|| view! {
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| {
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_ack_all_notifications(None);
                                                    }
                                                }
                                            >
                                                "Dismiss all"
                                            </button>
                                        })}
                                        <button type="button" class="btn small" on:click=move |_| store.update(|s| s.hub.notifications_open = false)>"Close"</button>
                                    </div>
                                </div>
                                {recovery.clone().map(|run| view! {
                                    <div class="hub-notif-row hub-notif-recovery">
                                        <div class="hub-notif-top">
                                            <span class="hub-notif-agent">"Session recovery"</span>
                                            <span class="hub-notif-state">{run_state_label(run.state)}</span>
                                        </div>
                                        <div class="hub-notif-summary">
                                            {if run.prompt.trim().is_empty() {
                                                "Last orchestrator session did not finish cleanly.".to_owned()
                                            } else {
                                                run.prompt.clone()
                                            }}
                                        </div>
                                        <div class="hub-row-actions">
                                            <button type="button" class="btn small primary" on:click=move |_| {
                                                store.update(|s| {
                                                    s.hub.notifications_open = false;
                                                    reopen_hub_session_recovery(s);
                                                });
                                            }>"Review"</button>
                                            <button type="button" class="btn small" on:click=move |_| {
                                                store.update(|s| {
                                                    s.hub.notifications_open = false;
                                                    start_new_hub_orchestrator_session(s);
                                                });
                                            }>"New session"</button>
                                        </div>
                                    </div>
                                })}
                                {(rows.is_empty() && recovery.is_none()).then(|| view! { <p class="hub-muted">"No alerts or notifications."</p> })}
                                {rows.into_iter().map(|item| {
                                    let dismiss_id = item.id.clone();
                                    view! {
                                        <div class="hub-notif-row">
                                            <div class="hub-notif-top">
                                                <span class="hub-notif-agent">{item.agent_name}</span>
                                                <span class="hub-notif-state">{run_state_label(item.state)}</span>
                                            </div>
                                            <div class="hub-notif-summary">{item.summary}</div>
                                            <div class="hub-row-actions">
                                                <button type="button" class="btn small" on:click=move |_| {
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_ack_notification(dismiss_id.clone());
                                                    }
                                                }>"Dismiss"</button>
                                            </div>
                                        </div>
                                    }
                                }).collect_view()}
                            </aside>
                        }
                    })}
                    <span
                        class="hub-stream-pill"
                        class:ok=move || connected_memo.get()
                        title="Server-sent events carry live Hub updates"
                    >
                        {move || if connected_memo.get() { "Live" } else { "Reconnecting" }}
                    </span>
                </nav>

                <div class="hub-body">
                    {move || match tab_memo.get() {
                        HubTab::Chat => view! { <chat::HubChatView store=store /> }.into_any(),
                        HubTab::Team => view! { <workers::HubTeamView store=store /> }.into_any(),
                        HubTab::Work => merged_work(store),
                        HubTab::Triggers => view! { <triggers::HubTriggersView store=store /> }.into_any(),
                        HubTab::Ops => view! { <inbox::HubInboxView store=store /> }.into_any(),
                        HubTab::Settings => view! { <settings::HubSettingsView store=store /> }.into_any(),
                    }}
                </div>
            </div>
            {move || store.with(|s| s.hub.inspector_open).then(|| view! {
                <inspector::HubInspector store=store />
            })}
        </div>
    }
}

fn refresh_for_tab(store: StoreHandle, tab: HubTab) {
    let Some(transport) = crate::transport::current() else {
        return;
    };
    match tab {
        HubTab::Chat => transport.hub_refresh_workspace_scoped(),
        HubTab::Team => {
            let ws = store.with(|s| s.hub.selected_workspace.clone());
            if let Some(path) = ws.clone() {
                transport.hub_fetch_workspace_catalog(path);
            }
            transport.hub_fetch_agents(ws);
            transport.hub_fetch_providers();
            transport.hub_fetch_worker_templates();
        }
        HubTab::Work => {
            let ws = store.with(|s| s.hub.selected_workspace.clone());
            transport.hub_fetch_tasks(ws.clone());
            transport.hub_fetch_runs(ws, None);
        }
        HubTab::Triggers => {
            let ws = store.with(|s| s.hub.selected_workspace.clone());
            transport.hub_fetch_triggers(ws);
        }
        HubTab::Ops => {
            let ws = store.with(|s| s.hub.selected_workspace.clone());
            transport.hub_fetch_inbox(ws.clone());
            transport.hub_fetch_permission_requests(ws.clone());
            transport.hub_fetch_env_requests(ws);
            transport.hub_fetch_notifications();
        }
        HubTab::Settings => {
            transport.hub_refresh_workspace_scoped();
            transport.hub_fetch_providers();
        }
    }
}

fn merged_work(store: StoreHandle) -> AnyView {
    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Work"</h3>
                    <p class="hub-muted">
                        "Durable task board for this workspace, and the run history that carries it out."
                    </p>
                </div>
            </div>
            <tasks::HubTasksSection store=store />
            <runs::HubRunsSection store=store />
        </div>
    }
    .into_any()
}

#[component]
fn WorkspaceRail(store: StoreHandle) -> impl IntoView {
    let rail_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.workspaces.clone(),
                s.hub.selected_workspace.clone(),
                s.hub.providers.clone(),
            )
        })
    });

    view! {
        <aside class="hub-rail" aria-label="Hub workspaces">
            <div class="hub-rail-head">
                <h2>"Workspaces"</h2>
                <button
                    type="button"
                    class="btn small primary"
                    title="Register a workspace directory with the Hub"
                    on:click=move |_| store.update(|s| {
                        open_new_workspace_form(s);
                        if let Some(transport) = crate::transport::current() {
                            transport.hub_fetch_providers();
                        }
                    })
                >
                    "+ Workspace"
                </button>
            </div>

            {move || {
                let (workspaces, selected, _providers) = rail_memo.get();
                if workspaces.is_empty() {
                    return view! {
                        <div class="hub-rail-empty">
                            <p>"No workspaces yet."</p>
                            <p class="hub-muted">
                                "Add a directory to give the Hub a workspace. It gets one orchestrator automatically."
                            </p>
                        </div>
                    }.into_any();
                }
                view! {
                    <div class="hub-workspace-list" role="list">
                        {workspaces.iter().map(|ws| {
                            let ws_path = ws.workspace.clone();
                            let click_path = ws.workspace.clone();
                            let is_active = selected.as_deref() == Some(ws_path.as_str());
                            let short = short_workspace_name(&ws_path);
                            view! {
                                <button
                                    type="button"
                                    class="hub-ws-item"
                                    class:active=is_active
                                    role="listitem"
                                    title=ws_path
                                    on:click=move |_| {
                                        store.update(|s| select_hub_workspace(s, click_path.clone()));
                                        if let Some(transport) = crate::transport::current() {
                                            transport.hub_refresh_workspace_scoped();
                                        }
                                    }
                                >
                                    <div class="hub-ws-row">
                                        <span class="hub-ws-title">{short}</span>
                                        {discovery_has_untrusted_items(&ws.discovery).then(|| view! {
                                            <span class="hub-badge warn" title="Workspace has untrusted configs (MCP, tools, hooks, crons, or Telegram)">"Needs trust"</span>
                                        })}
                                        {(ws.running_runs > 0).then(|| view! {
                                            <span class="hub-dot running" title="Runs in progress"></span>
                                        })}
                                        {(ws.failed_runs > 0).then(|| view! {
                                            <span class="hub-dot failed" title="Failed runs"></span>
                                        })}
                                    </div>
                                    <div class="hub-ws-meta">
                                        <span>{worker_label(ws.worker_count)}</span>
                                        {(ws.running_runs > 0).then(|| view! {
                                            <span>{format!("{} running", ws.running_runs)}</span>
                                        })}
                                        {(ws.failed_runs > 0).then(|| view! {
                                            <span>{format!("{} failed", ws.failed_runs)}</span>
                                        })}
                                    </div>
                                </button>
                            }
                        }).collect_view()}
                    </div>
                }.into_any()
            }}
            <div class="hub-rail-stats">
                {move || {
                    let (workspaces, _sel, _p) = rail_memo.get();
                    let running: usize = workspaces.iter().map(|w| w.running_runs).sum();
                    let failed: usize = workspaces.iter().map(|w| w.failed_runs).sum();
                    view! {
                        <div class="hub-stat"><span class="hub-stat-value">{workspaces.len()}</span><span class="hub-stat-label">"workspaces"</span></div>
                        <div class="hub-stat"><span class="hub-stat-value">{running}</span><span class="hub-stat-label">"running"</span></div>
                        <div class="hub-stat"><span class="hub-stat-value">{failed}</span><span class="hub-stat-label">"failed"</span></div>
                    }
                }}
            </div>
            <WorkerWorksSection store=store />
        </aside>
    }
}

#[component]
fn WorkerWorksSection(store: StoreHandle) -> impl IntoView {
    let works_memo = Memo::new(move |_| {
        store.with(|s| {
            let Some(ws) = s.hub.selected_workspace.as_deref() else {
                return (false, 0usize, Vec::new());
            };
            let workers_count = s
                .hub
                .agents
                .iter()
                .filter(|a| a.workspace == ws && a.role == HubAgentRole::Worker)
                .count();
            (true, workers_count, worker_works_for_workspace(&s.hub, ws))
        })
    });

    view! {
        {move || {
            let (has_ws, workers_count, works) = works_memo.get();
            if !has_ws {
                return view! { <span></span> }.into_any();
            }
            let active_count = works.iter().filter(|w| w.is_active).count();
            view! {
                <div class="hub-rail-works">
                    <div class="hub-rail-works-head">
                        <div class="hub-rail-works-title">
                            <h3>"Worker works"</h3>
                            {(active_count > 0).then(|| view! {
                                <span class="hub-badge ok">{active_count}</span>
                            })}
                        </div>
                        <button
                            type="button"
                            class="hub-rail-link"
                            title="Open Work tab for full task board and run history"
                            on:click=move |_| {
                                store.update(|s| select_hub_tab(s, HubTab::Work));
                                refresh_for_tab(store, HubTab::Work);
                            }
                        >
                            "All"
                        </button>
                    </div>
                    {if works.is_empty() {
                        let empty_text = if workers_count == 0 {
                            "No workers configured yet."
                        } else {
                            "All workers are idle."
                        };
                        view! {
                            <p class="hub-muted hub-rail-works-empty">{empty_text}</p>
                        }.into_any()
                    } else {
                        view! {
                            <div class="hub-rail-works-list" role="list">
                                {works.into_iter().map(|item| {
                                    let dot_cls = match item.tone {
                                        HubWorkerWorkTone::Running => "hub-dot running",
                                        HubWorkerWorkTone::Warn => "hub-dot warn",
                                        HubWorkerWorkTone::Error => "hub-dot failed",
                                        HubWorkerWorkTone::Ok => "hub-dot ok",
                                        HubWorkerWorkTone::Muted => "hub-dot",
                                    };
                                    let badge_cls = match item.tone {
                                        HubWorkerWorkTone::Running => "hub-badge info",
                                        HubWorkerWorkTone::Warn => "hub-badge warn",
                                        HubWorkerWorkTone::Error => "hub-badge error",
                                        HubWorkerWorkTone::Ok => "hub-badge ok",
                                        HubWorkerWorkTone::Muted => "hub-badge",
                                    };
                                    let title_tip = if item.summary.is_empty() {
                                        item.agent_name.clone()
                                    } else {
                                        format!("{}: {}", item.agent_name, item.summary)
                                    };
                                    let sid = item.session_id.clone();
                                    let show_task = item.task_title.as_ref().filter(|t| *t != &item.summary).cloned();
                                    view! {
                                        <button
                                            type="button"
                                            class="hub-work-item"
                                            role="listitem"
                                            title=title_tip
                                            on:click=move |_| {
                                                if let Some(session_id) = sid.clone() {
                                                    store.update(|s| open_hub_session(s, session_id.clone()));
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_fetch_session_events(session_id, None);
                                                    }
                                                } else {
                                                    store.update(|s| select_hub_tab(s, HubTab::Work));
                                                    refresh_for_tab(store, HubTab::Work);
                                                }
                                            }
                                        >
                                            <div class="hub-work-top">
                                                <span class="hub-work-who">
                                                    <span class=dot_cls></span>
                                                    <span class="hub-sub-name">{item.agent_name}</span>
                                                </span>
                                                <span class=badge_cls>{item.status_label}</span>
                                            </div>
                                            {show_task.map(|task_title| view! {
                                                <div class="hub-work-task">{task_title}</div>
                                            })}
                                            {(!item.summary.is_empty()).then(|| view! {
                                                <div class="hub-work-summary">{item.summary}</div>
                                            })}
                                            {(item.est_cost_usd.is_some() || item.error.is_some()).then(|| view! {
                                                <div class="hub-work-meta">
                                                    {item.est_cost_usd.map(|c| view! {
                                                        <span>{format!("${c:.4}")}</span>
                                                    })}
                                                    {item.error.map(|err| view! {
                                                        <span class="hub-work-error">{err}</span>
                                                    })}
                                                </div>
                                            })}
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }}
                </div>
            }.into_any()
        }}
    }
}

fn worker_label(count: usize) -> String {
    if count == 1 {
        "1 worker".to_owned()
    } else {
        format!("{count} workers")
    }
}

fn run_state_label(state: HubRunState) -> &'static str {
    match state {
        HubRunState::Queued => "queued",
        HubRunState::Running => "running",
        HubRunState::Parked => "parked",
        HubRunState::Done => "done",
        HubRunState::Failed => "failed",
        HubRunState::Cancelled => "cancelled",
        HubRunState::Interrupted => "interrupted",
    }
}

fn short_workspace_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
        .to_owned()
}
