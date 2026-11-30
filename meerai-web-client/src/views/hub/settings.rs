use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{
    RegisterWorkspaceRequest, TrustState, TrustTargetKind, TrustWorkspaceRequest,
};

use crate::state::HubConfigSection;
use crate::store::StoreHandle;

use super::directory::HubDirectoryView;
use super::providers::HubProvidersView;
use super::workers::HubOrchestratorCard;

#[component]
pub fn HubSettingsView(store: StoreHandle) -> impl IntoView {
    let section_memo = Memo::new(move |_| store.with(|s| s.hub.settings_section));

    let cards = [
        (
            HubConfigSection::Workspace,
            "Workspace",
            "Register a directory, and trust its project files.",
        ),
        (
            HubConfigSection::Orchestrator,
            "Orchestrator",
            "The agent that runs this workspace.",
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
                        "Hub-side configuration. Provider credentials and the orchestrator stay isolated from Agent mode."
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
                HubConfigSection::Orchestrator => view! {
                    <HubOrchestratorCard store=store />
                }
                .into_any(),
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
                s.hub.workspace_form.path.text.clone(),
                s.hub.workspace_form.orchestrator_name.text.clone(),
            )
        })
    });

    view! {
        <div class="hub-settings-detail">
            <div class="hub-card hub-form-grid">
                <h4>"Register a workspace"</h4>
                <p class="hub-muted">
                    "Add a directory root. The Hub gives it one orchestrator automatically, and every agent that runs there inherits the project files."
                </p>
                {move || {
                    let (_, _, path, orch) = state_memo.get();
                    view! {
                        <label class="hub-label">"Directory path"</label>
                        <input
                            type="text"
                            class="input"
                            placeholder="/path/to/repo"
                            prop:value=path
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| s.hub.workspace_form.path.replace_text(v));
                            }
                        />
                        <label class="hub-label">"Orchestrator name (optional)"</label>
                        <input
                            type="text"
                            class="input"
                            placeholder="Defaults to the directory name"
                            prop:value=orch
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| s.hub.workspace_form.orchestrator_name.replace_text(v));
                            }
                        />
                    }
                }}
                <div class="hub-form-actions">
                    <button
                        type="button"
                        class="btn small primary"
                        on:click=move |_| {
                            let form = store.with(|s| s.hub.workspace_form.clone());
                            let path = form.path.text.trim().to_owned();
                            if path.is_empty() {
                                store.update(|s| s.hub.error = Some("Workspace path is required".to_owned()));
                                return;
                            }
                            let orch = form.orchestrator_name.text.trim().to_owned();
                            if let Some(transport) = crate::transport::current() {
                                transport.hub_register_workspace(RegisterWorkspaceRequest {
                                    path,
                                    orchestrator_name: (!orch.is_empty()).then_some(orch),
                                    create_orchestrator: true,
                                    model: None,
                                    provider: None,
                                });
                            }
                        }
                    >
                        "Register"
                    </button>
                </div>
            </div>

            {move || {
                let (_, overview, _, _) = state_memo.get();
                let Some(ws) = overview else {
                    return view! {
                        <div class="hub-empty">"Select a workspace in the left rail to see its files and trust state."</div>
                    }.into_any();
                };
                let path = ws.workspace.clone();
                let bp_path = path.clone();
                let mcp_path = path.clone();
                let hooks_path = path.clone();
                let needs_mcp = matches!(ws.discovery.mcp_trust, TrustState::NeedsTrust);
                let needs_hooks = matches!(ws.discovery.hooks_trust, TrustState::NeedsTrust);
                let needs_bp = matches!(ws.discovery.hub_yml_trust, TrustState::NeedsTrust);
                view! {
                    <>
                        <div class="hub-card">
                            <div class="hub-card-head">
                                <div>
                                    <strong>{short_name(&path)}</strong>
                                    <span class="hub-badge">{format!("{} workers", ws.worker_count)}</span>
                                </div>
                                <span class="hub-muted">{path.clone()}</span>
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
                            </div>
                            {(needs_mcp || needs_hooks || needs_bp).then(|| view! {
                                <p class="hub-muted">
                                    "A project file can tighten policy but never grant it. Trust binds to the file's bytes: editing it drops trust and asks again."
                                </p>
                            })}
                        </div>
                        <HubDirectoryView store=store />
                    </>
                }.into_any()
            }}
        </div>
    }
    .into_any()
}

fn short_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
        .to_owned()
}
