use leptos::prelude::*;
use meerai_web_protocol::hub::{DeleteWorkspaceLinkRequest, TrustState, WorkspaceLinkRequest};

use crate::store::StoreHandle;

#[component]
pub fn HubDirectoryView(store: StoreHandle) -> impl IntoView {
    let dir_memo = Memo::new(move |_| {
        store.with(|s| {
            let overview = s
                .hub
                .selected_workspace
                .as_ref()
                .and_then(|ws| s.hub.workspaces.iter().find(|w| &w.workspace == ws))
                .cloned();
            (
                overview,
                s.hub.workspace_links.clone(),
                s.hub.link_form.open,
                s.hub.selected_workspace.clone(),
            )
        })
    });

    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Directory & Cross-Workspace Links"</h3>
                    <p class="hub-muted">"Workspace discovery status and explicit orchestrator handoff links."</p>
                </div>
                <button
                    type="button"
                    class="btn primary small"
                    on:click=move |_| store.update(|s| {
                        s.hub.link_form.open = !s.hub.link_form.open;
                        if let Some(ws) = &s.hub.selected_workspace {
                            s.hub.link_form.from_workspace = ws.clone();
                        }
                    })
                >
                    "+ Add link"
                </button>
            </div>

            {move || {
                let (overview, links, form_open, selected_ws) = dir_memo.get();
                view! {
                    <>
                        {overview.map(|ws| {
                            let d = ws.discovery;
                            view! {
                                <article class="hub-card">
                                    <h4>{format!("Discovery: {}", d.workspace)}</h4>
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
                                        <span>{format!("hub.yml trust: {}", trust_label(d.hub_yml_trust))}</span>
                                    </div>
                                    {(!d.warnings.is_empty()).then(|| view! {
                                        <div class="hub-entry warn">{d.warnings.join(" · ")}</div>
                                    })}
                                </article>
                            }
                        })}

                        {form_open.then(|| {
                            let from_val = store.with(|s| {
                                if s.hub.link_form.from_workspace.is_empty() {
                                    selected_ws.clone().unwrap_or_default()
                                } else {
                                    s.hub.link_form.from_workspace.clone()
                                }
                            });
                            let to_val = store.with(|s| s.hub.link_form.to_workspace.text.clone());
                            view! {
                                <div class="hub-card hub-form-grid">
                                    <h4>"Link target workspace"</h4>
                                    <label class="hub-label">"From workspace"</label>
                                    <input
                                        type="text"
                                        class="input"
                                        prop:value=from_val
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| s.hub.link_form.from_workspace = v);
                                        }
                                    />
                                    <label class="hub-label">"To workspace"</label>
                                    <input
                                        type="text"
                                        class="input"
                                        placeholder="/path/to/target/workspace"
                                        prop:value=to_val
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| s.hub.link_form.to_workspace.replace_text(v));
                                        }
                                    />
                                    <div class="hub-form-actions">
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                let form = store.with(|s| s.hub.link_form.clone());
                                                if form.from_workspace.trim().is_empty() || form.to_workspace.text.trim().is_empty() {
                                                    store.update(|s| s.hub.error = Some("Both workspaces are required".to_owned()));
                                                    return;
                                                }
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_upsert_link(WorkspaceLinkRequest {
                                                        from_workspace: form.from_workspace.trim().to_owned(),
                                                        to_workspace: form.to_workspace.text.trim().to_owned(),
                                                        enabled: true,
                                                    });
                                                }
                                            }
                                        >
                                            "Save link"
                                        </button>
                                        <button
                                            type="button"
                                            class="btn small"
                                            on:click=move |_| store.update(|s| s.hub.link_form.open = false)
                                        >
                                            "Cancel"
                                        </button>
                                    </div>
                                </div>
                            }
                        })}

                        <div class="hub-grid">
                            {if links.is_empty() {
                                view! { <div class="hub-empty">"No cross-workspace links yet."</div> }.into_any()
                            } else {
                                links.into_iter().map(|link| {
                                    let from_del = link.from_workspace.clone();
                                    let to_del = link.to_workspace.clone();
                                    view! {
                                        <article class="hub-card">
                                            <div class="hub-card-head">
                                                <span>{format!("{} → {}", link.from_workspace, link.to_workspace)}</span>
                                                <span class="hub-badge" class:ok=link.enabled>
                                                    {if link.enabled { "enabled" } else { "disabled" }}
                                                </span>
                                            </div>
                                            <div class="hub-card-actions">
                                                <button
                                                    type="button"
                                                    class="btn small danger"
                                                    on:click=move |_| {
                                                        if let Some(transport) = crate::transport::current() {
                                                            transport.hub_delete_link(DeleteWorkspaceLinkRequest {
                                                                from_workspace: from_del.clone(),
                                                                to_workspace: to_del.clone(),
                                                            });
                                                        }
                                                    }
                                                >
                                                    "Remove"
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

fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}

fn trust_label(state: TrustState) -> &'static str {
    match state {
        TrustState::Absent => "none",
        TrustState::Trusted => "trusted",
        TrustState::NeedsTrust => "needs trust",
    }
}
