use leptos::prelude::*;
use meerai_web_protocol::hub::{
    HubAgentRole, HubAgentState, HubRunState, HubTaskStatus, TrustState,
};

use crate::store::StoreHandle;

#[component]
pub fn HubInspector(store: StoreHandle) -> impl IntoView {
    let info = Memo::new(move |_| {
        store.with(|s| {
            let workspace = s.hub.selected_workspace.clone();
            let overview = workspace
                .as_ref()
                .and_then(|ws| s.hub.workspaces.iter().find(|w| &w.workspace == ws))
                .cloned();
            let orchestrator = workspace
                .as_ref()
                .and_then(|ws| {
                    s.hub
                        .agents
                        .iter()
                        .filter(|a| &a.workspace == ws && a.role == HubAgentRole::Orchestrator)
                        .find(|a| a.state == HubAgentState::Active)
                })
                .map(|a| a.name.clone());
            let worker_count = s
                .hub
                .agents
                .iter()
                .filter(|a| {
                    workspace.as_deref() == Some(a.workspace.as_str())
                        && a.role == HubAgentRole::Worker
                })
                .count();
            let running_runs = s
                .hub
                .runs
                .iter()
                .filter(|r| r.state == HubRunState::Running)
                .count();
            let failed_runs = s
                .hub
                .runs
                .iter()
                .filter(|r| r.state == HubRunState::Failed)
                .count();
            let open_tasks = s
                .hub
                .tasks
                .iter()
                .filter(|t| {
                    workspace.as_deref() == Some(t.workspace.as_str())
                        && !matches!(t.status, HubTaskStatus::Done | HubTaskStatus::Cancelled)
                })
                .count();
            let pending_inbox = s.hub.inbox.len();
            (
                workspace,
                overview,
                orchestrator,
                worker_count,
                running_runs,
                failed_runs,
                open_tasks,
                pending_inbox,
            )
        })
    });

    view! {
        <aside class="hub-inspector" aria-label="Hub inspector">
            <div class="hub-rail-head">
                <h2>"Inspector"</h2>
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| store.update(|s| s.hub.inspector_open = false)
                >
                    "Close"
                </button>
            </div>
            {move || {
                let (
                    workspace,
                    overview,
                    orchestrator,
                    worker_count,
                    running_runs,
                    failed_runs,
                    open_tasks,
                    pending_inbox,
                ) = info.get();
                let Some(workspace) = workspace else {
                    return view! {
                        <p class="hub-muted">"No workspace selected."</p>
                    }.into_any();
                };
                let path = overview
                    .as_ref()
                    .map(|o| o.workspace.clone())
                    .unwrap_or_default();
                let discovery = overview.as_ref().map(|o| o.discovery.clone());
                let config_dir = crate::state::workspace_config_dir(&workspace);
                view! {
                    <div class="hub-card">
                        <div class="hub-card-head">
                            <strong>{short_name(&workspace)}</strong>
                        </div>
                        <p class="hub-muted hub-path">{path}</p>
                        <div class="hub-card-meta">
                            <span>{format!("config: {config_dir}")}</span>
                        </div>
                        <div class="hub-card-meta">
                            <span>{format!(
                                "orchestrator: {}",
                                orchestrator.clone().unwrap_or_else(|| "none".to_owned()),
                            )}</span>
                            <span>{format!("workers: {worker_count}")}</span>
                            <span>{format!("open tasks: {open_tasks}")}</span>
                            <span>{format!("inbox: {pending_inbox}")}</span>
                            <span>{format!("running: {running_runs}")}</span>
                            <span>{format!("failed: {failed_runs}")}</span>
                        </div>
                    </div>
                    {discovery.map(|d| view! {
                        <div class="hub-card">
                            <div class="hub-card-head">
                                <strong>"Project files"</strong>
                            </div>
                            <div class="hub-card-meta">
                                <span>{format!("AGENTS.md: {}", yes_no(d.has_agents_md))}</span>
                                <span>{format!("instructions.md: {}", yes_no(d.has_instructions_md))}</span>
                                <span>{format!("settings.yml: {}", yes_no(d.has_settings_yml))}</span>
                                <span>{format!("agents: {}", d.agent_definitions.len())}</span>
                                <span>{format!("skills: {}", d.skills.len())}</span>
                            </div>
                            <div class="hub-card-meta">
                                <span>{format!("MCP trust: {}", trust_label(d.mcp_trust))}</span>
                                <span>{format!("Hooks trust: {}", trust_label(d.hooks_trust))}</span>
                                <span>{format!("Tools trust: {}", trust_label(d.tools_trust))}</span>
                                <span>{format!("Telegram trust: {}", trust_label(d.telegram_trust))}</span>
                                <span>{format!("hub.yml trust: {}", trust_label(d.hub_yml_trust))}</span>
                            </div>
                            {(!d.warnings.is_empty()).then(|| view! {
                                <p class="hub-muted">{d.warnings.join(" · ")}</p>
                            })}
                        </div>
                    })}
                }.into_any()
            }}
        </aside>
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn trust_label(state: TrustState) -> &'static str {
    match state {
        TrustState::Absent => "none",
        TrustState::Trusted => "trusted",
        TrustState::NeedsTrust => "needs trust",
    }
}

fn short_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
        .to_owned()
}
