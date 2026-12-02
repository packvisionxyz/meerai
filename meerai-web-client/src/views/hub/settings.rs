use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{TrustState, TrustTargetKind, TrustWorkspaceRequest};

use crate::state::HubConfigSection;
use crate::store::StoreHandle;

use super::directory::HubDirectoryView;
use super::providers::HubProvidersView;

#[component]
pub fn HubSettingsView(store: StoreHandle) -> impl IntoView {
    let section_memo = Memo::new(move |_| store.with(|s| s.hub.settings_section));

    let cards = [
        (
            HubConfigSection::Workspace,
            "Workspace",
            "Paths, project files, and trust for the selected workspace.",
        ),
        (
            HubConfigSection::Providers,
            "Providers & models",
            "Credentials for the isolated Hub vault.",
        ),
        (
            HubConfigSection::Appearance,
            "Appearance",
            "Browser color scheme, shared with Agent mode.",
        ),
    ];

    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Settings"</h3>
                    <p class="hub-muted">
                        "Hub-side configuration. Provider credentials stay isolated from Agent mode."
                    </p>
                </div>
            </div>

            <div class="hub-settings-grid">
                {cards
                    .into_iter()
                    .map(|(section, title, blurb)| {
                        let active = move || section_memo.get() == section;
                        view! {
                            <button
                                type="button"
                                class="hub-settings-card"
                                class:active=active
                                on:click=move |_| store.update(|s| {
                                    s.hub.settings_section = section;
                                })
                            >
                                <span class="hub-settings-title">{title}</span>
                                <span class="hub-settings-blurb">{blurb}</span>
                            </button>
                        }
                    })
                    .collect_view()}
            </div>

            {move || match section_memo.get() {
                HubConfigSection::Workspace => workspace_body(store),
                HubConfigSection::Providers => view! { <HubProvidersView store=store /> }.into_any(),
                HubConfigSection::Appearance => view! {
                    <crate::views::appearance::AppearanceSection
                        store=store
                        scope=crate::views::appearance::AppearanceScope::Hub
                    />
                }
                .into_any(),
            }}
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
                let mcp_path = path.clone();
                let hooks_path = path.clone();
                let remove_path = path.clone();
                let needs_mcp = matches!(ws.discovery.mcp_trust, TrustState::NeedsTrust);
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
                                    title="Import .meerai/hub.yml blueprint"
                                    on:click=move |_| {
                                        if let Some(transport) = crate::transport::current() {
                                            transport.hub_import_blueprint(bp_path.clone());
                                        }
                                    }
                                >
                                    "Import blueprint"
                                </button>
                                <button
                                    type="button"
                                    class="btn small"
                                    class:primary=needs_mcp
                                    on:click=move |_| {
                                        if let Some(transport) = crate::transport::current() {
                                            transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                workspace: mcp_path.clone(),
                                                kind: TrustTargetKind::Mcp,
                                            });
                                        }
                                    }
                                >
                                    {if needs_mcp { "Trust .mcp.json" } else { "Re-trust .mcp.json" }}
                                </button>
                                <button
                                    type="button"
                                    class="btn small"
                                    class:primary=needs_hooks
                                    on:click=move |_| {
                                        if let Some(transport) = crate::transport::current() {
                                            transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                workspace: hooks_path.clone(),
                                                kind: TrustTargetKind::Hooks,
                                            });
                                        }
                                    }
                                >
                                    {if needs_hooks { "Trust hooks" } else { "Re-trust hooks" }}
                                </button>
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
                            {(needs_mcp || needs_hooks || needs_bp).then(|| view! {
                                <p class="hub-muted">
                                    "A project file can tighten policy but never grant it. Trust binds to the file's bytes: editing it drops trust and asks again."
                                </p>
                            })}
                            <p class="hub-muted">
                                "The config directory is derived from the workspace directory, not stored: project settings, agents, skills, hooks, and instructions always load from <workspace>/.meerai. The Hub database stays in the app data directory."
                            </p>

                        </div>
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
