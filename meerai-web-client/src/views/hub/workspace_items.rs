use leptos::prelude::*;
use meerai_web_protocol::hub::{
    DeleteWorkspaceSubagentRequest, DeleteWorkspaceToolRequest, HubDirPermissionDto,
    HubWorkspaceDirDto, SetWorkspaceEnvRequest, ToggleWorkspaceSubagentRequest,
    ToggleWorkspaceToolRequest, UpdateWorkspaceDirsRequest, UpsertWorkspaceSubagentRequest,
    UpsertWorkspaceToolRequest, WorkspaceToolCategory, WorkspaceToolEffect,
};

use crate::state::{HubConfirmAction, model_combo_options, open_hub_confirm, parse_command_args};
use crate::store::StoreHandle;
use crate::views::combobox::AutocompleteSelect;

#[component]
pub fn HubWorkspaceSubagentsCard(store: StoreHandle) -> impl IntoView {
    let sub_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.selected_workspace.clone().unwrap_or_default(),
                s.hub.workspace_catalog.clone(),
                s.hub.settings.subagent_form.open,
            )
        })
    });

    view! {
        <div class="hub-card hub-settings-card">
            <div class="hub-settings-card-head">
                <div class="hub-settings-card-title-group">
                    <div class="hub-settings-card-title">
                        <h4>"Subagents"</h4>
                        <span class="hub-badge">".meerai/agents & built-ins"</span>
                        {move || sub_memo.get().1.as_ref().map(|cat| {
                            let enabled_count = cat.subagents.iter().filter(|a| a.enabled).count();
                            let total = cat.subagents.len();
                            view! { <span class="hub-badge">{format!("{enabled_count} / {total} enabled")}</span> }
                        })}
                    </div>
                    <p class="hub-settings-card-desc">
                        "Subagents discovered in the current workspace. Disable unused ones or add custom role prompts under <workspace>/.meerai/agents/."
                    </p>
                </div>
                <div class="hub-settings-card-actions">
                    <button
                        type="button"
                        class=move || if sub_memo.get().2 { "btn small" } else { "btn small primary" }
                        on:click=move |_| store.update(|s| {
                            let open = !s.hub.settings.subagent_form.open;
                            s.hub.settings.subagent_form = Default::default();
                            s.hub.settings.subagent_form.open = open;
                        })
                    >
                        {move || if sub_memo.get().2 { "Close" } else { "+ Add subagent" }}
                    </button>
                </div>
            </div>

            {move || {
                let (ws, catalog, form_open) = sub_memo.get();
                let ws_submit = ws.clone();
                view! {
                    <>
                        {form_open.then(|| subagent_form_view(store, ws_submit))}
                        {match catalog {
                            Some(cat) if !cat.subagents.is_empty() => view! {
                                <div class="hub-settings-list">
                                    {cat.subagents.into_iter().map(|item| {
                                        let id = item.id.clone();
                                        let id_toggle = id.clone();
                                        let id_del = id.clone();
                                        let ws_t = ws.clone();
                                        let ws_d = ws.clone();
                                        let enabled = item.enabled;
                                        let editable = item.editable;
                                        let item_edit = item.clone();
                                        view! {
                                            <div class="hub-catalog-row">
                                                <div class="hub-catalog-row-main">
                                                    <div class="hub-picker-title-row">
                                                        <strong>{id}</strong>
                                                        <span class="hub-badge">{item.source.clone()}</span>
                                                        {(!enabled).then(|| view! { <span class="hub-badge warn">"Disabled"</span> })}
                                                    </div>
                                                    {item.description.as_ref().map(|d| view! { <span class="hub-muted">{d.clone()}</span> })}
                                                </div>
                                                <div class="hub-row-actions">
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| {
                                                            if let Some(t) = crate::transport::current() {
                                                                t.hub_toggle_workspace_subagent(ToggleWorkspaceSubagentRequest {
                                                                    workspace: ws_t.clone(),
                                                                    id: id_toggle.clone(),
                                                                    enabled: !enabled,
                                                                });
                                                            }
                                                        }
                                                    >
                                                        {if enabled { "Disable" } else { "Enable" }}
                                                    </button>
                                                    {editable.then(|| view! {
                                                        <>
                                                            <button
                                                                type="button"
                                                                class="btn small"
                                                                on:click=move |_| {
                                                                    let it = item_edit.clone();
                                                                    store.update(|s| {
                                                                        let f = &mut s.hub.settings.subagent_form;
                                                                        f.open = true;
                                                                        f.editing_existing = true;
                                                                        f.id.replace_text(it.id);
                                                                        f.description.replace_text(it.description.unwrap_or_default());
                                                                        f.model.replace_text(it.model.unwrap_or_default());
                                                                        f.instructions.replace_text(it.prompt.unwrap_or_default());
                                                                        f.error = None;
                                                                    });
                                                                }
                                                            >
                                                                "Edit"
                                                            </button>
                                                            <button
                                                                type="button"
                                                                class="btn small danger"
                                                                on:click=move |_| {
                                                                    if let Some(t) = crate::transport::current() {
                                                                        t.hub_delete_workspace_subagent(DeleteWorkspaceSubagentRequest {
                                                                            workspace: ws_d.clone(),
                                                                            id: id_del.clone(),
                                                                        });
                                                                    }
                                                                }
                                                            >
                                                                "Delete"
                                                            </button>
                                                        </>
                                                    })}
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any(),
                            _ => view! { <div class="hub-empty">"No subagents discovered."</div> }.into_any(),
                        }}
                    </>
                }
            }}
        </div>
    }
}

#[component]
pub fn HubWorkspaceToolsCard(store: StoreHandle) -> impl IntoView {
    let tools_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.selected_workspace.clone().unwrap_or_default(),
                s.hub.workspace_catalog.clone(),
                s.hub.settings.tool_form.open,
            )
        })
    });

    view! {
        <div class="hub-card hub-settings-card">
            <div class="hub-settings-card-head">
                <div class="hub-settings-card-title-group">
                    <div class="hub-settings-card-title">
                        <h4>"Tools"</h4>
                        <span class="hub-badge">"Built-ins & .meerai/tools/*.yml"</span>
                        {move || tools_memo.get().1.as_ref().map(|cat| {
                            let enabled_count = cat.tools.iter().filter(|t| t.enabled).count();
                            let total = cat.tools.len();
                            view! { <span class="hub-badge">{format!("{enabled_count} / {total} enabled")}</span> }
                        })}
                    </div>
                    <p class="hub-settings-card-desc">
                        "Enable or disable built-in tools for this workspace, or define custom sandboxed tools saved under <workspace>/.meerai/tools/."
                    </p>
                </div>
                <div class="hub-settings-card-actions">
                    <button
                        type="button"
                        class=move || if tools_memo.get().2 { "btn small" } else { "btn small primary" }
                        on:click=move |_| store.update(|s| {
                            let open = !s.hub.settings.tool_form.open;
                            s.hub.settings.tool_form = Default::default();
                            s.hub.settings.tool_form.open = open;
                        })
                    >
                        {move || if tools_memo.get().2 { "Close" } else { "+ Add custom tool" }}
                    </button>
                </div>
            </div>

            {move || {
                let (ws, catalog, form_open) = tools_memo.get();
                let ws_submit = ws.clone();
                view! {
                    <>
                        {form_open.then(|| tool_form_view(store, ws_submit))}
                        {match catalog {
                            Some(cat) if !cat.tools.is_empty() => view! {
                                <div class="hub-settings-list scrollable">
                                    {cat.tools.into_iter().map(|tool| {
                                        let name = tool.name.clone();
                                        let name_toggle = name.clone();
                                        let id_del = tool.id.clone();
                                        let ws_t = ws.clone();
                                        let ws_d = ws.clone();
                                        let enabled = tool.enabled;
                                        let is_custom = tool.category == WorkspaceToolCategory::Custom;
                                        let tool_edit = tool.clone();
                                        view! {
                                            <div class="hub-catalog-row">
                                                <div class="hub-catalog-row-main">
                                                    <div class="hub-picker-title-row">
                                                        <strong>{name}</strong>
                                                        <span class="hub-badge">
                                                            {if is_custom { "Custom" } else { "Built-in" }}
                                                        </span>
                                                        {(!enabled).then(|| view! { <span class="hub-badge warn">"Disabled"</span> })}
                                                    </div>
                                                    <span class="hub-muted">{tool.description.clone()}</span>
                                                </div>
                                                <div class="hub-row-actions">
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| {
                                                            if let Some(t) = crate::transport::current() {
                                                                t.hub_toggle_workspace_tool(ToggleWorkspaceToolRequest {
                                                                    workspace: ws_t.clone(),
                                                                    name: name_toggle.clone(),
                                                                    enabled: !enabled,
                                                                });
                                                            }
                                                        }
                                                    >
                                                        {if enabled { "Disable" } else { "Enable" }}
                                                    </button>
                                                    {is_custom.then(|| view! {
                                                        <>
                                                            <button
                                                                type="button"
                                                                class="btn small"
                                                                on:click=move |_| {
                                                                    let it = tool_edit.clone();
                                                                    store.update(|s| {
                                                                        let f = &mut s.hub.settings.tool_form;
                                                                        f.open = true;
                                                                        f.editing_existing = true;
                                                                        f.id.replace_text(it.id);
                                                                        f.description.replace_text(it.description);
                                                                        f.command.replace_text(it.command.unwrap_or_default());
                                                                        f.args.replace_text(it.args.join(" "));
                                                                        f.effect = it.effect;
                                                                        f.timeout_secs.replace_text(
                                                                            (it.timeout_ms.unwrap_or(60_000) / 1000).max(1).to_string()
                                                                        );
                                                                        f.error = None;
                                                                    });
                                                                }
                                                            >
                                                                "Edit"
                                                            </button>
                                                            <button
                                                                type="button"
                                                                class="btn small danger"
                                                                on:click=move |_| {
                                                                    if let Some(t) = crate::transport::current() {
                                                                        t.hub_delete_workspace_tool(DeleteWorkspaceToolRequest {
                                                                            workspace: ws_d.clone(),
                                                                            id: id_del.clone(),
                                                                        });
                                                                    }
                                                                }
                                                            >
                                                                "Delete"
                                                            </button>
                                                        </>
                                                    })}
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any(),
                            _ => view! { <div class="hub-empty">"No tools found."</div> }.into_any(),
                        }}
                    </>
                }
            }}
        </div>
    }
}

#[component]
pub fn HubWorkspaceEnvCard(store: StoreHandle) -> impl IntoView {
    let env_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.selected_workspace.clone().unwrap_or_default(),
                s.hub.workspace_catalog.clone(),
                s.hub.settings.env_form.clone(),
            )
        })
    });

    view! {
        <div class="hub-card hub-settings-card">
            <div class="hub-settings-card-head">
                <div class="hub-settings-card-title-group">
                    <div class="hub-settings-card-title">
                        <h4>"Environment Variables & Vault"</h4>
                        <span class="hub-badge">"Encrypted SQLite vault · per-worker grants"</span>
                        {move || env_memo.get().1.as_ref().map(|cat| {
                            view! { <span class="hub-badge">{format!("{} configured", cat.env_vars.len())}</span> }
                        })}
                    </div>
                    <p class="hub-settings-card-desc">
                        "Store workspace API tokens and IDs in the encrypted Hub vault. Values stay hidden and are injected as $VAR only into workers explicitly granted access."
                    </p>
                </div>
                <div class="hub-settings-card-actions">
                    <button
                        type="button"
                        class=move || if env_memo.get().2.open { "btn small" } else { "btn small primary" }
                        on:click=move |_| store.update(|s| {
                            let open = !s.hub.settings.env_form.open;
                            s.hub.settings.env_form = Default::default();
                            s.hub.settings.env_form.open = open;
                        })
                    >
                        {move || if env_memo.get().2.open { "Close" } else { "+ Set env var" }}
                    </button>
                </div>
            </div>

            {move || {
                let (ws, catalog, form) = env_memo.get();
                let ws_save = ws.clone();
                view! {
                    <>
                        {form.open.then(|| view! {
                            <div class="hub-settings-form">
                                {form.error.clone().map(|err| view! {
                                    <div class="hub-banner error">{err}</div>
                                })}
                                <div class="hub-grid-2">
                                    <div>
                                        <label class="hub-label">"Variable name"</label>
                                        <input
                                            type="text"
                                            class="input"
                                            placeholder="META_SYSTEM_USER_TOKEN"
                                            prop:value=form.key.text.clone()
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                store.update(|s| {
                                                    s.hub.settings.env_form.key.replace_text(v);
                                                    s.hub.settings.env_form.error = None;
                                                });
                                            }
                                        />
                                    </div>
                                    <div>
                                        <label class="hub-label">"Value"</label>
                                        <input
                                            type=if form.is_secret { "password" } else { "text" }
                                            class="input"
                                            placeholder="Enter value..."
                                            prop:value=form.value.text.clone()
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                store.update(|s| {
                                                    s.hub.settings.env_form.value.replace_text(v);
                                                    s.hub.settings.env_form.error = None;
                                                });
                                            }
                                        />
                                    </div>
                                </div>
                                <div>
                                    <label class="hub-label">"Description (optional)"</label>
                                    <input
                                        type="text"
                                        class="input"
                                        placeholder="What this token or ID is for..."
                                        prop:value=form.description.text.clone()
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| s.hub.settings.env_form.description.replace_text(v));
                                        }
                                    />
                                </div>
                                <label class="hub-checkbox-row">
                                    <input
                                        type="checkbox"
                                        prop:checked=form.is_secret
                                        on:change=move |ev| {
                                            let checked = event_target_checked(&ev);
                                            store.update(|s| s.hub.settings.env_form.is_secret = checked);
                                        }
                                    />
                                    <span>"Secret (redact from chat/tool output; inject as $VAR in shell only)"</span>
                                </label>
                                <div class="hub-card-actions">
                                    <button
                                        type="button"
                                        class="btn small primary"
                                        disabled=form.busy || ws_save.is_empty()
                                        on:click=move |_| {
                                            let (key, value, desc, is_sec) = store.with(|s| {
                                                let f = &s.hub.settings.env_form;
                                                (
                                                    f.key.text.trim().to_ascii_uppercase(),
                                                    f.value.text.clone(),
                                                    f.description.text.trim().to_owned(),
                                                    f.is_secret,
                                                )
                                            });
                                            if key.is_empty() || value.is_empty() {
                                                store.update(|s| {
                                                    s.hub.settings.env_form.error =
                                                        Some("Variable name and value are required.".to_owned());
                                                });
                                                return;
                                            }
                                            if let Some(t) = crate::transport::current() {
                                                t.hub_set_workspace_env(SetWorkspaceEnvRequest {
                                                    workspace: ws_save.clone(),
                                                    key,
                                                    value,
                                                    description: (!desc.is_empty()).then_some(desc),
                                                    is_secret: Some(is_sec),
                                                });
                                            }
                                        }
                                    >
                                        {if form.busy { "Saving..." } else { "Save to vault" }}
                                    </button>
                                </div>
                            </div>
                        })}
                        {match catalog {
                            Some(cat) if !cat.env_vars.is_empty() => view! {
                                <div class="hub-settings-list scrollable">
                                    {cat.env_vars.into_iter().map(|entry| {
                                        let key_disp = entry.key.clone();
                                        let key_edit = entry.key.clone();
                                        let key_del = entry.key.clone();
                                        let desc_edit = entry.description.clone();
                                        let is_secret = entry.is_secret;
                                        let ws_d = ws.clone();
                                        view! {
                                            <div class="hub-catalog-row">
                                                <div class="hub-catalog-row-main">
                                                    <div class="hub-picker-title-row">
                                                        <strong><code>{key_disp}</code></strong>
                                                        <span class=if is_secret { "hub-badge warn" } else { "hub-badge" }>
                                                            {if is_secret { "Secret" } else { "Plain" }}
                                                        </span>
                                                        <span class=if entry.is_set { "hub-badge ok" } else { "hub-badge" }>
                                                            {if entry.is_set { "Stored" } else { "Unset" }}
                                                        </span>
                                                    </div>
                                                    {(!entry.description.is_empty()).then(|| view! {
                                                        <span class="hub-muted">{entry.description}</span>
                                                    })}
                                                </div>
                                                <div class="hub-row-actions">
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| {
                                                            let k = key_edit.clone();
                                                            let d = desc_edit.clone();
                                                            store.update(|s| {
                                                                let f = &mut s.hub.settings.env_form;
                                                                f.open = true;
                                                                f.key.replace_text(k);
                                                                f.value.replace_text("");
                                                                f.description.replace_text(d);
                                                                f.is_secret = is_secret;
                                                                f.error = None;
                                                            });
                                                        }
                                                    >
                                                        "Update"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn small danger"
                                                        on:click=move |_| {
                                                            let ws_c = ws_d.clone();
                                                            let key_c = key_del.clone();
                                                            store.update(|s| {
                                                                open_hub_confirm(
                                                                    s,
                                                                    HubConfirmAction::DeleteWorkspaceEnv {
                                                                        workspace: ws_c,
                                                                        key: key_c,
                                                                    },
                                                                );
                                                            });
                                                        }
                                                    >
                                                        "Delete"
                                                    </button>
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any(),
                            _ => view! { <div class="hub-empty">"No environment variables stored for this workspace yet."</div> }.into_any(),
                        }}
                    </>
                }
            }}
        </div>
    }
}

#[component]
pub fn HubWorkspaceExternalDirsCard(store: StoreHandle) -> impl IntoView {
    let dir_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.selected_workspace.clone().unwrap_or_default(),
                s.hub
                    .workspace_catalog
                    .as_ref()
                    .map(|c| c.external_dirs.clone())
                    .unwrap_or_default(),
                s.hub.settings.dir_path_input.text.clone(),
                s.hub.settings.dir_permission,
            )
        })
    });

    view! {
        <div class="hub-card hub-settings-card">
            <div class="hub-settings-card-head">
                <div class="hub-settings-card-title-group">
                    <div class="hub-settings-card-title">
                        <h4>"External Working Directories"</h4>
                        <span class="hub-badge">"Worker storage & scripts"</span>
                    </div>
                    <p class="hub-settings-card-desc">
                        "Directories outside the workspace root where workers store task data and temporary scripts. Never scanned for MCP servers, subagents, or tools."
                    </p>
                </div>
            </div>
            {move || {
                let (ws, dirs, input_path, input_perm) = dir_memo.get();
                let dirs_for_add = dirs.clone();
                let ws_add = ws.clone();
                view! {
                    <>
                        <div class="hub-inline-add">
                            <input
                                type="text"
                                class="input"
                                placeholder="/path/to/worker-data-or-temp-scripts"
                                prop:value=input_path
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| s.hub.settings.dir_path_input.replace_text(v));
                                }
                            />
                            <button
                                type="button"
                                class="btn small"
                                on:click=move |_| {
                                    let initial = store.with(|s| {
                                        let current = s.hub.settings.dir_path_input.text.trim().to_owned();
                                        if current.is_empty() {
                                            s.hub.selected_workspace.clone().unwrap_or_default()
                                        } else {
                                            current
                                        }
                                    });
                                    crate::views::modals::trigger_dir_browser(
                                        store,
                                        crate::state::HubDirPickerTarget::SettingsExternalDir,
                                        initial,
                                    );
                                }
                            >
                                "Browse…"
                            </button>
                            <select
                                class="input"
                                on:change=move |ev| {
                                    let perm = if event_target_value(&ev) == "edit" {
                                        HubDirPermissionDto::Edit
                                    } else {
                                        HubDirPermissionDto::Read
                                    };
                                    store.update(|s| s.hub.settings.dir_permission = perm);
                                }
                            >
                                <option value="read" prop:selected=input_perm == HubDirPermissionDto::Read>"Read only"</option>
                                <option value="edit" prop:selected=input_perm == HubDirPermissionDto::Edit>"Read & edit"</option>
                            </select>
                            <button
                                type="button"
                                class="btn small primary"
                                on:click=move |_| {
                                    let new_path = store.with(|s| s.hub.settings.dir_path_input.text.trim().to_owned());
                                    if new_path.is_empty() {
                                        return;
                                    }
                                    let mut next = dirs_for_add.clone();
                                    next.retain(|d| d.path != new_path);
                                    next.push(HubWorkspaceDirDto {
                                        path: new_path,
                                        permission: input_perm,
                                    });
                                    if let Some(t) = crate::transport::current() {
                                        t.hub_update_workspace_dirs(UpdateWorkspaceDirsRequest {
                                            workspace: ws_add.clone(),
                                            dirs: next,
                                        });
                                    }
                                }
                            >
                                "Add directory"
                            </button>
                        </div>

                        {if dirs.is_empty() {
                            view! { <div class="hub-empty">"No external working directories registered."</div> }.into_any()
                        } else {
                            view! {
                                <div class="hub-settings-list">
                                    {dirs.iter().enumerate().map(|(idx, d)| {
                                        let path = d.path.clone();
                                        let perm = d.permission;
                                        let dirs_perm = dirs.clone();
                                        let dirs_rm = dirs.clone();
                                        let ws_p = ws.clone();
                                        let ws_r = ws.clone();
                                        view! {
                                            <div class="hub-catalog-row">
                                                <div class="hub-catalog-row-main">
                                                    <div class="hub-catalog-row-meta">
                                                        <code>{path}</code>
                                                    </div>
                                                </div>
                                                <div class="hub-row-actions">
                                                    <select
                                                        class="input"
                                                        on:change=move |ev| {
                                                            let next_perm = if event_target_value(&ev) == "edit" {
                                                                HubDirPermissionDto::Edit
                                                            } else {
                                                                HubDirPermissionDto::Read
                                                            };
                                                            let mut next = dirs_perm.clone();
                                                            if let Some(entry) = next.get_mut(idx) {
                                                                entry.permission = next_perm;
                                                            }
                                                            if let Some(t) = crate::transport::current() {
                                                                t.hub_update_workspace_dirs(UpdateWorkspaceDirsRequest {
                                                                    workspace: ws_p.clone(),
                                                                    dirs: next,
                                                                });
                                                            }
                                                        }
                                                    >
                                                        <option value="read" prop:selected=perm == HubDirPermissionDto::Read>"Read only"</option>
                                                        <option value="edit" prop:selected=perm == HubDirPermissionDto::Edit>"Read & edit"</option>
                                                    </select>
                                                    <button
                                                        type="button"
                                                        class="btn small danger"
                                                        on:click=move |_| {
                                                            let mut next = dirs_rm.clone();
                                                            if idx < next.len() {
                                                                next.remove(idx);
                                                            }
                                                            if let Some(t) = crate::transport::current() {
                                                                t.hub_update_workspace_dirs(UpdateWorkspaceDirsRequest {
                                                                    workspace: ws_r.clone(),
                                                                    dirs: next,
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

fn subagent_form_view(store: StoreHandle, ws_submit: String) -> impl IntoView {
    let editing_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.subagent_form.editing_existing));
    let id_memo = Memo::new(move |_| store.with(|s| s.hub.settings.subagent_form.id.text.clone()));
    let desc_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.subagent_form.description.text.clone()));
    let model_sig =
        Signal::derive(move || store.with(|s| s.hub.settings.subagent_form.model.text.clone()));
    let model_opts = Signal::derive(move || {
        store.with(|s| {
            model_combo_options(s.hub.providers.as_ref(), None, Some("Inherit agent model"))
        })
    });
    let instr_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.subagent_form.instructions.text.clone()));
    let busy_memo = Memo::new(move |_| store.with(|s| s.hub.settings.subagent_form.busy));
    let error_memo = Memo::new(move |_| store.with(|s| s.hub.settings.subagent_form.error.clone()));

    view! {
        <div class="hub-inline-form">
            {move || error_memo.get().map(|err| view! { <div class="hub-banner error">{err}</div> })}
            <div class="hub-form-three">
                <div class="hub-field">
                    <label class="hub-label">"Subagent ID"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="e.g. security-auditor"
                        disabled=move || editing_memo.get()
                        prop:value=move || id_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.settings.subagent_form.id.replace_text(v));
                        }
                    />
                </div>
                <div class="hub-field">
                    <label class="hub-label">"Description"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="What it handles..."
                        prop:value=move || desc_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.settings.subagent_form.description.replace_text(v));
                        }
                    />
                </div>
                <div class="hub-field">
                    <label class="hub-label">"Optional model override"</label>
                    <AutocompleteSelect
                        aria_label="Optional model override"
                        value=model_sig
                        options=model_opts
                        allow_custom=true
                        commit_custom_on_blur=true
                        on_select=Callback::new(move |val: String| {
                            store.update(|s| s.hub.settings.subagent_form.model.replace_text(val));
                        })
                    />
                </div>
            </div>
            <div class="hub-field">
                <label class="hub-label">"System prompt"</label>
                <textarea
                    class="input hub-textarea"
                    rows="3"
                    placeholder="Instructions for this workspace subagent..."
                    prop:value=move || instr_memo.get()
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        store.update(|s| s.hub.settings.subagent_form.instructions.replace_text(v));
                    }
                ></textarea>
            </div>
            <div class="hub-inline-form-foot">
                <div class="hub-inline-form-foot-actions">
                    <button
                        type="button"
                        class="btn small"
                        on:click=move |_| store.update(|s| s.hub.settings.subagent_form.open = false)
                    >
                        "Cancel"
                    </button>
                    <button
                        type="button"
                        class="btn small primary"
                        disabled=move || busy_memo.get()
                        on:click=move |_| {
                            let f = store.with(|s| s.hub.settings.subagent_form.clone());
                            let id = f.id.text.trim().to_owned();
                            let prompt = f.instructions.text.trim().to_owned();
                            if id.is_empty() || prompt.is_empty() {
                                store.update(|s| {
                                    s.hub.settings.subagent_form.error =
                                        Some("Subagent ID and prompt are required.".to_owned());
                                });
                                return;
                            }
                            if let Some(t) = crate::transport::current() {
                                t.hub_upsert_workspace_subagent(UpsertWorkspaceSubagentRequest {
                                    workspace: ws_submit.clone(),
                                    id,
                                    description: (!f.description.text.trim().is_empty()).then(|| f.description.text.trim().to_owned()),
                                    model: (!f.model.text.trim().is_empty()).then(|| f.model.text.trim().to_owned()),
                                    prompt,
                                    enabled: true,
                                });
                            }
                        }
                    >
                        "Save subagent"
                    </button>
                </div>
            </div>
        </div>
    }
}

fn tool_form_view(store: StoreHandle, ws_submit: String) -> impl IntoView {
    let editing_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.editing_existing));
    let id_memo = Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.id.text.clone()));
    let effect_memo = Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.effect));
    let timeout_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.timeout_secs.text.clone()));
    let desc_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.description.text.clone()));
    let cmd_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.command.text.clone()));
    let args_memo = Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.args.text.clone()));
    let busy_memo = Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.busy));
    let error_memo = Memo::new(move |_| store.with(|s| s.hub.settings.tool_form.error.clone()));

    view! {
        <div class="hub-inline-form">
            {move || error_memo.get().map(|err| view! { <div class="hub-banner error">{err}</div> })}
            <div class="hub-form-three">
                <div class="hub-field">
                    <label class="hub-label">"Tool ID"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="e.g. run-tests"
                        disabled=move || editing_memo.get()
                        prop:value=move || id_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.settings.tool_form.id.replace_text(v));
                        }
                    />
                </div>
                <div class="hub-field">
                    <label class="hub-label">"Effect class"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let effect = match event_target_value(&ev).as_str() {
                                "read" => WorkspaceToolEffect::Read,
                                "write" => WorkspaceToolEffect::Write,
                                "external" => WorkspaceToolEffect::External,
                                _ => WorkspaceToolEffect::Execute,
                            };
                            store.update(|s| s.hub.settings.tool_form.effect = effect);
                        }
                    >
                        <option value="read" prop:selected=move || effect_memo.get() == WorkspaceToolEffect::Read>"Read-only"</option>
                        <option value="write" prop:selected=move || effect_memo.get() == WorkspaceToolEffect::Write>"Local write"</option>
                        <option value="execute" prop:selected=move || effect_memo.get() == WorkspaceToolEffect::Execute>"Execute command"</option>
                        <option value="external" prop:selected=move || effect_memo.get() == WorkspaceToolEffect::External>"External / network"</option>
                    </select>
                </div>
                <div class="hub-field">
                    <label class="hub-label">"Timeout (seconds)"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="60"
                        prop:value=move || timeout_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.settings.tool_form.timeout_secs.replace_text(v));
                        }
                    />
                </div>
            </div>
            <div class="hub-field">
                <label class="hub-label">"Description"</label>
                <input
                    type="text"
                    class="input"
                    placeholder="Runs the workspace test suite..."
                    prop:value=move || desc_memo.get()
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        store.update(|s| s.hub.settings.tool_form.description.replace_text(v));
                    }
                />
            </div>
            <div class="hub-form-two">
                <div class="hub-field">
                    <label class="hub-label">"Command / script"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="cargo"
                        prop:value=move || cmd_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.settings.tool_form.command.replace_text(v));
                        }
                    />
                </div>
                <div class="hub-field">
                    <label class="hub-label">"Arguments"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="test --workspace"
                        prop:value=move || args_memo.get()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.settings.tool_form.args.replace_text(v));
                        }
                    />
                </div>
            </div>
            <div class="hub-inline-form-foot">
                <div class="hub-inline-form-foot-actions">
                    <button
                        type="button"
                        class="btn small"
                        on:click=move |_| store.update(|s| s.hub.settings.tool_form.open = false)
                    >
                        "Cancel"
                    </button>
                    <button
                        type="button"
                        class="btn small primary"
                        disabled=move || busy_memo.get()
                        on:click=move |_| {
                            let f = store.with(|s| s.hub.settings.tool_form.clone());
                            let id = f.id.text.trim().to_owned();
                            let description = f.description.text.trim().to_owned();
                            let command = f.command.text.trim().to_owned();
                            if id.is_empty() || description.is_empty() || command.is_empty() {
                                store.update(|s| {
                                    s.hub.settings.tool_form.error =
                                        Some("Tool ID, description, and command are required.".to_owned());
                                });
                                return;
                            }
                            let timeout_secs = f.timeout_secs.text.trim().parse::<u64>().unwrap_or(60).max(1);
                            if let Some(t) = crate::transport::current() {
                                t.hub_upsert_workspace_tool(UpsertWorkspaceToolRequest {
                                    workspace: ws_submit.clone(),
                                    id,
                                    description,
                                    command,
                                    args: parse_command_args(&f.args.text),
                                    effect: f.effect,
                                    timeout_ms: timeout_secs.saturating_mul(1000),
                                    enabled: true,
                                });
                            }
                        }
                    >
                        "Save custom tool"
                    </button>
                </div>
            </div>
        </div>
    }
}
