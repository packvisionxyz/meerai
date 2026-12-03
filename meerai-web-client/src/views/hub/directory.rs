use leptos::prelude::*;
use meerai_web_protocol::hub::{DeleteWorkspaceLinkRequest, WorkspaceLinkRequest};

use crate::store::StoreHandle;

#[component]
pub fn HubDirectoryView(store: StoreHandle) -> impl IntoView {
    let dir_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.workspace_links.clone(),
                s.hub.link_form.open,
                s.hub.selected_workspace.clone(),
            )
        })
    });

    view! {
        <div class="hub-card hub-settings-card">
            <div class="hub-settings-card-head">
                <div class="hub-settings-card-title-group">
                    <div class="hub-settings-card-title">
                        <h4>"Cross-Workspace Links"</h4>
                        {move || {
                            let count = dir_memo.get().0.len();
                            (count > 0).then(|| view! {
                                <span class="hub-badge">{count}</span>
                            })
                        }}
                    </div>
                    <p class="hub-settings-card-desc">
                        "Explicit orchestrator handoff links between Hub workspaces."
                    </p>
                </div>
                <div class="hub-settings-card-actions">
                    <button
                        type="button"
                        class=move || if dir_memo.get().1 { "btn small" } else { "btn small primary" }
                        on:click=move |_| store.update(|s| {
                            s.hub.link_form.open = !s.hub.link_form.open;
                            if let Some(ws) = &s.hub.selected_workspace {
                                s.hub.link_form.from_workspace = ws.clone();
                            }
                        })
                    >
                        {move || if dir_memo.get().1 { "Close" } else { "+ Add link" }}
                    </button>
                </div>
            </div>

            {move || {
                let (links, form_open, selected_ws) = dir_memo.get();
                view! {
                    <>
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
                                <div class="hub-inline-form">
                                    <div class="hub-form-two">
                                        <div class="hub-field">
                                            <label class="hub-label">"From workspace"</label>
                                            <div class="hub-inline-add">
                                                <input
                                                    type="text"
                                                    class="input"
                                                    prop:value=from_val
                                                    on:input=move |ev| {
                                                        let v = event_target_value(&ev);
                                                        store.update(|s| s.hub.link_form.from_workspace = v);
                                                    }
                                                />
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| {
                                                        let initial = store.with(|s| s.hub.link_form.from_workspace.clone());
                                                        crate::views::modals::trigger_dir_browser(
                                                            store,
                                                            crate::state::HubDirPickerTarget::CrossWorkspaceLinkFrom,
                                                            initial,
                                                        );
                                                    }
                                                >
                                                    "Browse…"
                                                </button>
                                            </div>
                                        </div>
                                        <div class="hub-field">
                                            <label class="hub-label">"To workspace"</label>
                                            <div class="hub-inline-add">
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
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| {
                                                        let initial = store.with(|s| {
                                                            let cur = s.hub.link_form.to_workspace.text.trim().to_owned();
                                                            if cur.is_empty() {
                                                                s.hub.selected_workspace.clone().unwrap_or_default()
                                                            } else {
                                                                cur
                                                            }
                                                        });
                                                        crate::views::modals::trigger_dir_browser(
                                                            store,
                                                            crate::state::HubDirPickerTarget::CrossWorkspaceLinkTo,
                                                            initial,
                                                        );
                                                    }
                                                >
                                                    "Browse…"
                                                </button>
                                            </div>
                                        </div>
                                    </div>
                                    <div class="hub-inline-form-foot">
                                        <div class="hub-inline-form-foot-actions">
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| store.update(|s| s.hub.link_form.open = false)
                                            >
                                                "Cancel"
                                            </button>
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
                                        </div>
                                    </div>
                                </div>
                            }
                        })}

                        {if links.is_empty() {
                            view! { <div class="hub-empty">"No cross-workspace links configured."</div> }.into_any()
                        } else {
                            view! {
                                <div class="hub-settings-list">
                                    {links.into_iter().map(|link| {
                                        let from_del = link.from_workspace.clone();
                                        let to_del = link.to_workspace.clone();
                                        view! {
                                            <div class="hub-catalog-row">
                                                <div class="hub-catalog-row-main">
                                                    <div class="hub-catalog-row-meta">
                                                        <code>{link.from_workspace}</code>
                                                        <span>"→"</span>
                                                        <code>{link.to_workspace}</code>
                                                        <span class="hub-badge" class:ok=link.enabled>
                                                            {if link.enabled { "enabled" } else { "disabled" }}
                                                        </span>
                                                    </div>
                                                </div>
                                                <div class="hub-row-actions">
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
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }}
                    </>
                }
            }}
        </div>
    }
}
