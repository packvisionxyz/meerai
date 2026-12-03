use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{
    HubCleanupScope, TrustState, TrustTargetKind, TrustWorkspaceRequest,
};

use crate::state::{HubConfirmAction, open_hub_confirm};
use crate::store::StoreHandle;

use super::directory::HubDirectoryView;
use super::workspace_items::{
    HubWorkspaceExternalDirsCard, HubWorkspaceSubagentsCard, HubWorkspaceToolsCard,
};
use super::workspace_mcp::HubWorkspaceMcpCard;
use super::workspace_models::HubWorkspaceModelsCard;

#[component]
pub fn HubSettingsView(store: StoreHandle) -> impl IntoView {
    let selected_memo = Memo::new(move |_| store.with(|s| s.hub.selected_workspace.clone()));

    view! {
        <div class="hub-section hub-settings-page">
            <div class="hub-section-head">
                <div>
                    <h3>"Workspace"</h3>
                    <p class="hub-muted">
                        "Provider, models, <workspace>/.meerai configuration, trust status, and lifecycle for the selected workspace."
                    </p>
                </div>
                {move || selected_memo.get().map(|path| view! {
                    <button
                        type="button"
                        class="btn small"
                        title="Re-scan .meerai configuration and probe MCP authentication"
                        on:click=move |_| {
                            if let Some(transport) = crate::transport::current() {
                                transport.hub_fetch_workspace_catalog(path.clone());
                            }
                        }
                    >
                        "Refresh discovery"
                    </button>
                })}
            </div>
            {workspace_body(store)}
        </div>
    }
}

fn workspace_body(store: StoreHandle) -> AnyView {
    let state_memo = Memo::new(move |_| {
        store.with(|s| {
            let overview = s
                .hub
                .selected_workspace
                .as_ref()
                .and_then(|ws| s.hub.workspaces.iter().find(|w| &w.workspace == ws))
                .cloned();
            (s.hub.selected_workspace.clone(), overview)
        })
    });

    view! {
        <div class="hub-settings-detail">
            {move || {
                let (selected, overview) = state_memo.get();
                let Some(ws) = overview else {
                    return view! {
                        <div class="hub-empty">
                            "Select a workspace in the left rail. Use + Workspace to add one."
                        </div>
                    }.into_any();
                };
                let path = ws.workspace.clone();
                let bp_path = path.clone();
                let mcp_path = path.clone();
                let hooks_path = path.clone();
                let cleanup_sessions_path = path.clone();
                let cleanup_runs_path = path.clone();
                let reset_path = path.clone();
                let remove_path = path.clone();
                let needs_mcp = matches!(ws.discovery.mcp_trust, TrustState::NeedsTrust);
                let mcp_trusted = matches!(ws.discovery.mcp_trust, TrustState::Trusted);
                let needs_hooks = matches!(ws.discovery.hooks_trust, TrustState::NeedsTrust);
                let needs_bp = matches!(ws.discovery.hub_yml_trust, TrustState::NeedsTrust);
                let selected_path = selected.unwrap_or_default();
                let config_dir = crate::state::workspace_config_dir(&path);
                let d = &ws.discovery;
                let file_summary = [
                    d.has_agents_md.then_some("AGENTS.md"),
                    d.has_instructions_md.then_some("instructions.md"),
                    d.has_settings_yml.then_some("settings.yml"),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
                let file_text = if file_summary.is_empty() {
                    format!(
                        "no root files · {} agents · {} skills",
                        d.agent_definitions.len(),
                        d.skills.len()
                    )
                } else {
                    format!(
                        "{} · {} agents · {} skills",
                        file_summary.join(", "),
                        d.agent_definitions.len(),
                        d.skills.len()
                    )
                };

                view! {
                    <>
                        <div class="hub-card hub-settings-card">
                            <div class="hub-settings-card-head">
                                <div class="hub-settings-card-title-group">
                                    <div class="hub-settings-card-title">
                                        <h4>{short_name(&path)}</h4>
                                        <span class="hub-badge">{worker_label(ws.worker_count)}</span>
                                        {needs_mcp.then(|| view! { <span class="hub-badge warn">"MCP needs trust"</span> })}
                                        {mcp_trusted.then(|| view! { <span class="hub-badge ok">"MCP trusted"</span> })}
                                    </div>
                                    <p class="hub-settings-card-desc">
                                        "All workspace MCP servers, subagents, custom tools, and settings live in <workspace>/.meerai."
                                    </p>
                                </div>
                                <div class="hub-settings-card-actions">
                                    {lifecycle_buttons(path.clone())}
                                </div>
                            </div>

                            <div class="hub-kv-grid">
                                <div class="hub-kv-item">
                                    <span class="hub-kv-label">"Workspace path"</span>
                                    <span class="hub-kv-value mono">{selected_path}</span>
                                </div>
                                <div class="hub-kv-item">
                                    <span class="hub-kv-label">"Config directory"</span>
                                    <span class="hub-kv-value mono">{config_dir}</span>
                                </div>
                                <div class="hub-kv-item">
                                    <span class="hub-kv-label">"Runtime"</span>
                                    <div class="hub-kv-value">
                                        <span class="hub-badge" class:ok={ws.running_runs > 0}>
                                            {format!("running: {}", ws.running_runs)}
                                        </span>
                                        <span class="hub-badge" class:error={ws.failed_runs > 0}>
                                            {format!("failed: {}", ws.failed_runs)}
                                        </span>
                                    </div>
                                </div>
                                <div class="hub-kv-item">
                                    <span class="hub-kv-label">"Discovery"</span>
                                    <span class="hub-kv-value">{file_text}</span>
                                </div>
                            </div>

                            {(!d.warnings.is_empty()).then(|| view! {
                                <div class="hub-entry warn">{d.warnings.join(" · ")}</div>
                            })}

                            <div class="hub-settings-toolbar">
                                <div class="hub-picker-title-row">
                                    <span class={trust_badge_class(d.mcp_trust)}>
                                        {format!("MCP: {}", trust_label(d.mcp_trust))}
                                    </span>
                                    <span class={trust_badge_class(d.hooks_trust)}>
                                        {format!("Hooks: {}", trust_label(d.hooks_trust))}
                                    </span>
                                    <span class={trust_badge_class(d.hub_yml_trust)}>
                                        {format!("hub.yml: {}", trust_label(d.hub_yml_trust))}
                                    </span>
                                </div>
                                <div class="hub-settings-card-actions">
                                    {needs_mcp.then(|| view! {
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                        workspace: mcp_path.clone(),
                                                        kind: TrustTargetKind::Mcp,
                                                    });
                                                }
                                            }
                                        >
                                            "Trust workspace MCP"
                                        </button>
                                    })}
                                    {needs_hooks.then(|| view! {
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                        workspace: hooks_path.clone(),
                                                        kind: TrustTargetKind::Hooks,
                                                    });
                                                }
                                            }
                                        >
                                            "Trust hooks"
                                        </button>
                                    })}
                                    <button
                                        type="button"
                                        class="btn small"
                                        title="Import .meerai/hub.yml blueprint"
                                        on:click=move |_| {
                                            if let Some(transport) = crate::transport::current() {
                                                transport.hub_import_blueprint(bp_path.clone());
                                            }
                                        }
                                    >
                                        "Import blueprint"
                                    </button>
                                </div>
                            </div>

                            {(needs_mcp || needs_hooks || needs_bp).then(|| view! {
                                <p class="hub-field-hint">
                                    "Pre-existing project MCP configs, hooks, and blueprints require explicit trust and bind to the file's SHA-256 bytes."
                                </p>
                            })}

                            <div class="hub-danger-row">
                                <div class="hub-settings-card-title-group">
                                    <strong>"Session & history cleanup"</strong>
                                    <p class="hub-settings-card-desc">
                                        "Delete idle chat sessions or clear finished runs in this workspace without stopping active work."
                                    </p>
                                </div>
                                <div class="hub-settings-card-actions">
                                    <button
                                        type="button"
                                        class="btn small"
                                        on:click=move |_| {
                                            let workspace = cleanup_sessions_path.clone();
                                            store.update(move |s| {
                                                open_hub_confirm(
                                                    s,
                                                    HubConfirmAction::CleanupWorkspace {
                                                        workspace,
                                                        scope: HubCleanupScope::IdleSessions,
                                                        agent_id: None,
                                                        agent_name: None,
                                                    },
                                                );
                                            });
                                        }
                                    >
                                        "Clean up idle sessions"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn small"
                                        on:click=move |_| {
                                            let workspace = cleanup_runs_path.clone();
                                            store.update(move |s| {
                                                open_hub_confirm(
                                                    s,
                                                    HubConfirmAction::CleanupWorkspace {
                                                        workspace,
                                                        scope: HubCleanupScope::FinishedRuns,
                                                        agent_id: None,
                                                        agent_name: None,
                                                    },
                                                );
                                            });
                                        }
                                    >
                                        "Clear finished runs"
                                    </button>
                                </div>
                            </div>

                            <div class="hub-danger-row">
                                <div class="hub-settings-card-title-group">
                                    <strong>"Reset or delete workspace"</strong>
                                    <p class="hub-settings-card-desc">
                                        "Reset clears stored Hub runs, tasks, and sessions while keeping agents. Delete unregisters this workspace from Hub. Files on disk stay untouched."
                                    </p>
                                </div>
                                <div class="hub-settings-card-actions">
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        title="Clear runs, tasks, and sessions while keeping agents and config"
                                        on:click=move |_| {
                                            let path = reset_path.clone();
                                            store.update(move |s| {
                                                open_hub_confirm(
                                                    s,
                                                    HubConfirmAction::ResetWorkspace { path },
                                                );
                                            });
                                        }
                                    >
                                        "Reset workspace"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        title="Remove this workspace from the Hub roster"
                                        on:click=move |_| {
                                            let path = remove_path.clone();
                                            store.update(move |s| {
                                                open_hub_confirm(
                                                    s,
                                                    HubConfirmAction::RemoveWorkspace { path },
                                                );
                                            });
                                        }
                                    >
                                        "Delete workspace"
                                    </button>
                                </div>
                            </div>
                        </div>

                        <HubWorkspaceModelsCard store=store />
                        <HubWorkspaceMcpCard store=store />
                        <HubWorkspaceSubagentsCard store=store />
                        <HubWorkspaceToolsCard store=store />
                        <HubWorkspaceExternalDirsCard store=store />
                        <HubDirectoryView store=store />
                    </>
                }.into_any()
            }}
        </div>
    }
    .into_any()
}

fn worker_label(count: usize) -> String {
    if count == 1 {
        "1 worker".to_owned()
    } else {
        format!("{count} workers")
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

fn trust_label(state: TrustState) -> &'static str {
    match state {
        TrustState::Absent => "none",
        TrustState::Trusted => "trusted",
        TrustState::NeedsTrust => "needs trust",
    }
}

fn trust_badge_class(state: TrustState) -> &'static str {
    match state {
        TrustState::Absent => "hub-badge",
        TrustState::Trusted => "hub-badge ok",
        TrustState::NeedsTrust => "hub-badge warn",
    }
}

fn lifecycle_buttons(path: String) -> AnyView {
    let start_path = path.clone();
    let stop_path = path;
    view! {
        <button
            type="button"
            class="btn small"
            title="Resume this workspace: agents become active and triggers re-enable"
            on:click=move |_| {
                if let Some(transport) = crate::transport::current() {
                    transport.hub_start_workspace(start_path.clone());
                }
            }
        >
            "Start"
        </button>
        <button
            type="button"
            class="btn small"
            title="Pause this workspace: agents pause and triggers stop firing"
            on:click=move |_| {
                if let Some(transport) = crate::transport::current() {
                    transport.hub_stop_workspace(stop_path.clone());
                }
            }
        >
            "Stop"
        </button>
    }
    .into_any()
}
