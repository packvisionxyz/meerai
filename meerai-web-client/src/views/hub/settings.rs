use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{TrustState, TrustTargetKind, TrustWorkspaceRequest};

use crate::store::StoreHandle;

use super::directory::HubDirectoryView;
use super::workspace_items::{
    HubWorkspaceExternalDirsCard, HubWorkspaceSubagentsCard, HubWorkspaceToolsCard,
};
use super::workspace_mcp::HubWorkspaceMcpCard;

#[component]
pub fn HubSettingsView(store: StoreHandle) -> impl IntoView {
    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Workspace"</h3>
                    <p class="hub-muted">
                        "Paths, project files, and trust for the selected workspace. Providers and appearance live in the Settings dialog."
                    </p>
                </div>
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
            (
                s.hub.selected_workspace.clone(),
                overview,
                s.hub.confirm.clone(),
            )
        })
    });

    view! {
        <div class="hub-settings-detail">
            {move || {
                let (selected, overview, confirm) = state_memo.get();
                let Some(ws) = overview else {
                    return view! {
                        <div class="hub-empty">
                            "Select a workspace in the left rail. Use the rail's + Workspace button to add one."
                        </div>
                    }.into_any();
                };
                let path = ws.workspace.clone();
                let bp_path = path.clone();
                let refresh_path = path.clone();
                let hooks_path = path.clone();
                let remove_path = path.clone();
                let needs_hooks = matches!(ws.discovery.hooks_trust, TrustState::NeedsTrust);
                let needs_bp = matches!(ws.discovery.hub_yml_trust, TrustState::NeedsTrust);
                let can_remove = true;
                let removing = matches!(
                    &confirm,
                    Some(crate::state::HubConfirmAction::RemoveWorkspace { path: target }) if target == &path
                );
                let selected_path = selected.clone().unwrap_or_default();
                let config_dir = crate::state::workspace_config_dir(&path);
                view! {
                    <>
                        <div class="hub-card">
                            <div class="hub-card-head">
                                <div>
                                    <strong>{short_name(&path)}</strong>
                                    <span class="hub-badge">{worker_label(ws.worker_count)}</span>
                                    <span class="hub-badge fixed">"MCP auto-trusted"</span>
                                </div>
                                <span class="hub-muted">{selected_path}</span>
                            </div>
                            <div class="hub-card-meta hub-paths">
                                <span>{format!("config: {config_dir}")}</span>
                            </div>
                            <div class="hub-card-meta">
                                <span>{format!("running: {}", ws.running_runs)}</span>
                                <span>{format!("failed: {}", ws.failed_runs)}</span>
                            </div>
                            <div class="hub-card-actions">
                                <button
                                    type="button"
                                    class="btn small"
                                    title="Re-scan .meerai configuration and probe MCP authentication"
                                    on:click=move |_| {
                                        if let Some(transport) = crate::transport::current() {
                                            transport.hub_fetch_workspace_catalog(refresh_path.clone());
                                        }
                                    }
                                >
                                    "Refresh discovery"
                                </button>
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
                                {lifecycle_buttons(store, path.clone())}
                                {can_remove.then(|| view! {
                                    <button
                                        type="button"
                                        class="btn small danger"
                                        title="Remove this workspace from the Hub roster"
                                        on:click=move |_| {
                                            let path = remove_path.clone();
                                            store.update(move |s| {
                                                s.hub.confirm = Some(
                                                    crate::state::HubConfirmAction::RemoveWorkspace { path }
                                                );
                                            });
                                        }
                                    >
                                        "Delete workspace"
                                    </button>
                                })}
                            </div>
                            {removing.then(|| {
                                let confirm_path = path.clone();
                                view! {
                                    <div class="hub-confirm">
                                        <span>{format!("Delete workspace {confirm_path}? This removes its agents, runs, tasks, triggers, and sessions. Files in the working directories and custom config stay on disk.")}</span>
                                        <button
                                            type="button"
                                            class="btn small danger"
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_delete_workspace(path.clone());
                                                }
                                                store.update(|s| s.hub.confirm = None);
                                            }
                                        >
                                            "Delete workspace"
                                        </button>
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| store.update(|s| s.hub.confirm = None)
                                        >
                                            "Cancel"
                                        </button>
                                    </div>
                                }
                            })}
                            {(needs_hooks || needs_bp).then(|| view! {
                                <p class="hub-muted">
                                    "Project hooks and blueprints can tighten policy but never grant it. Trust binds to the file's bytes."
                                </p>
                            })}
                            <p class="hub-muted">
                                "All MCP servers, subagents, custom tools, and settings above are stored directly in <workspace>/.meerai and discovered automatically for this workspace."
                            </p>

                        </div>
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

fn lifecycle_buttons(_store: StoreHandle, path: String) -> AnyView {
    let start_path = path.clone();
    let stop_path = path.clone();
    let reset_path = path.clone();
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
        <button
            type="button"
            class="btn small"
            title="Clear runs, tasks, and sessions but keep the agents and configuration"
            on:click=move |_| {
                if let Some(transport) = crate::transport::current() {
                    transport.hub_reset_workspace(reset_path.clone());
                }
            }
        >
            "Reset"
        </button>
    }
    .into_any()
}
