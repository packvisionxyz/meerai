use super::*;
use meerai_web_protocol::hub::{
    HubDirAccess, HubDirGrant, HubDirPermissionDto, HubEnvGrant, HubMcpGrant, HubPermissionLevel,
    HubSubagentGrant, HubToolGrant, TrustState, TrustTargetKind, TrustWorkspaceRequest,
    WorkspaceCatalogDto, WorkspaceMcpAuthStatus, WorkspaceToolCategory,
};

use crate::state::{
    HubCapabilityPickerKind, HubTab, close_capability_picker, close_hub_agent_form,
    filter_catalog_env_vars, filter_catalog_external_dirs, filter_catalog_mcps,
    filter_catalog_subagents, filter_catalog_tools, mcp_auth_status_label, select_hub_tab,
};

#[component]
pub(super) fn HubCapabilityPickerModal(store: StoreHandle) -> impl IntoView {
    let picker_memo = Memo::new(move |_| {
        store.with(|s| {
            let picker = s.hub.agent_form.picker.clone();
            let ws = s.hub.selected_workspace.clone().unwrap_or_default();
            let mcp_trust = s
                .hub
                .workspaces
                .iter()
                .find(|w| w.workspace == ws)
                .map(|w| w.discovery.mcp_trust)
                .unwrap_or(TrustState::Absent);
            (
                picker.as_ref().map(|p| p.kind),
                picker.map(|p| p.query.text).unwrap_or_default(),
                s.hub.workspace_catalog.clone(),
                s.hub.workspace_catalog_loading,
                ws,
                mcp_trust,
                s.hub.agent_form.mcp_servers.clone(),
                s.hub.agent_form.subagents.clone(),
                s.hub.agent_form.tools.clone(),
                s.hub.agent_form.env_vars.clone(),
                s.hub.agent_form.working_dirs.clone(),
            )
        })
    });

    move || {
        let (
            maybe_kind,
            query,
            catalog,
            loading,
            ws_path,
            mcp_trust,
            sel_mcps,
            sel_subagents,
            sel_tools,
            sel_envs,
            sel_dirs,
        ) = picker_memo.get();
        let Some(kind) = maybe_kind else {
            return view! { <span></span> }.into_any();
        };
        let ws_refresh = ws_path.clone();
        let ws_trust = ws_path.clone();
        let subtitle = match kind {
            HubCapabilityPickerKind::Env => {
                "Workspace environment variables stored in Hub vault. Granting one injects $VAR into this agent's shell and custom tools."
            }
            HubCapabilityPickerKind::ExternalDir => {
                "Directories outside the root workspace where workers store data or temporary scripts. Never scanned for discovery."
            }
            _ => {
                "Discovered only from the current workspace directory (.meerai / .mcp.json / built-ins). Manage items in Workspace Settings."
            }
        };

        view! {
            <div
                class="modal-backdrop hub-picker-backdrop"
                on:click=move |ev| {
                    if ev.target() == ev.current_target() {
                        store.update(close_capability_picker);
                    }
                }
            >
                <div class="modal hub-picker-modal" role="dialog" aria-modal="true">
                    <div class="modal-head">
                        <h2>{kind.title()}</h2>
                        <button
                            type="button"
                            class="modal-close"
                            aria-label="Close picker"
                            on:click=move |_| store.update(close_capability_picker)
                        >
                            <crate::views::icons::IconClose />
                        </button>
                    </div>
                    <div class="modal-body hub-picker-body">
                        <p class="hub-muted">{subtitle}</p>
                        <div class="hub-inline-add">
                            <input
                                type="search"
                                class="input"
                                placeholder="Filter workspace items..."
                                prop:value=query.clone()
                                on:input=move |ev| {
                                    let val = event_target_value(&ev);
                                    store.update(|s| {
                                        if let Some(p) = s.hub.agent_form.picker.as_mut() {
                                            p.query.replace_text(val);
                                        }
                                    });
                                }
                            />
                            <button
                                type="button"
                                class="btn small"
                                disabled=loading || ws_refresh.is_empty()
                                on:click=move |_| {
                                    if !ws_refresh.is_empty()
                                        && let Some(t) = crate::transport::current()
                                    {
                                        t.hub_fetch_workspace_catalog(ws_refresh.clone());
                                    }
                                }
                            >
                                {if loading { "Scanning..." } else { "Refresh" }}
                            </button>
                        </div>

                        {(kind == HubCapabilityPickerKind::Mcp && mcp_trust == TrustState::NeedsTrust && !ws_trust.is_empty()).then(|| view! {
                            <div class="hub-banner error">
                                <span>"Workspace MCP config is untrusted. Click Trust MCP to enable runs and allow orchestrator access."</span>
                                <button
                                    type="button"
                                    class="btn small primary"
                                    on:click=move |_| {
                                        if let Some(t) = crate::transport::current() {
                                            t.hub_trust_workspace(TrustWorkspaceRequest {
                                                workspace: ws_trust.clone(),
                                                kind: TrustTargetKind::Mcp,
                                            });
                                        }
                                    }
                                >
                                    "Trust MCP"
                                </button>
                            </div>
                        })}
                        {match catalog {
                            None if loading => view! {
                                <div class="hub-empty">"Scanning current workspace..."</div>
                            }.into_any(),
                            None => empty_catalog_cta(store, kind),
                            Some(cat) => render_picker_list(
                                store,
                                kind,
                                &cat,
                                &query,
                                &sel_mcps,
                                &sel_subagents,
                                &sel_tools,
                                &sel_envs,
                                &sel_dirs,
                            ),
                        }}
                    </div>
                    <div class="modal-actions">
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| {
                                store.update(|s| {
                                    close_hub_agent_form(s);
                                    select_hub_tab(s, HubTab::Settings);
                                });
                            }
                        >
                            "Open Workspace Settings"
                        </button>
                        <button
                            type="button"
                            class="btn primary small"
                            on:click=move |_| store.update(close_capability_picker)
                        >
                            "Done"
                        </button>
                    </div>
                </div>
            </div>
        }
        .into_any()
    }
}

fn empty_catalog_cta(store: StoreHandle, kind: HubCapabilityPickerKind) -> AnyView {
    view! {
        <div class="hub-empty">
            <p>{kind.empty_hint()}</p>
            <button
                type="button"
                class="btn small primary"
                on:click=move |_| {
                    store.update(|s| {
                        close_hub_agent_form(s);
                        select_hub_tab(s, HubTab::Settings);
                    });
                }
            >
                "Go to Workspace Settings"
            </button>
        </div>
    }
    .into_any()
}

#[allow(clippy::too_many_arguments)]
fn render_picker_list(
    store: StoreHandle,
    kind: HubCapabilityPickerKind,
    catalog: &WorkspaceCatalogDto,
    query: &str,
    sel_mcps: &[HubMcpGrant],
    sel_subagents: &[HubSubagentGrant],
    sel_tools: &[HubToolGrant],
    sel_envs: &[HubEnvGrant],
    sel_dirs: &[HubDirGrant],
) -> AnyView {
    match kind {
        HubCapabilityPickerKind::Mcp => {
            let items = filter_catalog_mcps(catalog, query);
            if items.is_empty() {
                return empty_catalog_cta(store, kind);
            }
            view! {
                <div class="hub-picker-list">
                    {items.into_iter().map(|item| {
                        let name = item.name.clone();
                        let selected = sel_mcps.iter().find(|g| g.server == name);
                        let is_selected = selected.is_some();
                        let current_level = selected.map(|g| g.permission).unwrap_or(HubPermissionLevel::Ask);
                        let auth_badge = mcp_auth_status_label(item.auth_status);
                        let needs_auth = item.auth_status == WorkspaceMcpAuthStatus::NeedsAuth;
                        let name_toggle = name.clone();
                        let name_lvl = name.clone();
                        view! {
                            <div class="hub-picker-row">
                                <div class="hub-picker-info">
                                    <div class="hub-picker-title-row">
                                        <strong>{name}</strong>
                                        <span class="hub-badge">{item.source.clone()}</span>
                                        <span class="hub-badge" class:warn=needs_auth || !item.enabled>
                                            {if !item.enabled { "Disabled" } else { auth_badge }}
                                        </span>
                                    </div>
                                    <span class="hub-muted">
                                        {if !item.tools.is_empty() {
                                            format!("Tools: {}", item.tools.join(", "))
                                        } else if let Some(url) = &item.url {
                                            url.clone()
                                        } else {
                                            item.command.clone().unwrap_or_default()
                                        }}
                                    </span>
                                </div>
                                <div class="hub-picker-actions">
                                    {is_selected.then(|| permission_select(current_level, move |lvl| {
                                        let target = name_lvl.clone();
                                        store.update(|s| {
                                            if let Some(g) = s.hub.agent_form.mcp_servers.iter_mut().find(|g| g.server == target) {
                                                g.permission = lvl;
                                            }
                                        });
                                    }))}
                                    <button
                                        type="button"
                                        class=if is_selected { "btn small danger" } else { "btn small primary" }
                                        on:click=move |_| {
                                            let target = name_toggle.clone();
                                            store.update(|s| {
                                                if let Some(pos) = s.hub.agent_form.mcp_servers.iter().position(|g| g.server == target) {
                                                    s.hub.agent_form.mcp_servers.remove(pos);
                                                } else {
                                                    s.hub.agent_form.mcp_servers.push(HubMcpGrant {
                                                        server: target,
                                                        permission: HubPermissionLevel::Ask,
                                                    });
                                                }
                                            });
                                        }
                                    >
                                        {if is_selected { "Remove" } else { "Add" }}
                                    </button>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any()
        }
        HubCapabilityPickerKind::Subagent => {
            let items = filter_catalog_subagents(catalog, query);
            if items.is_empty() {
                return empty_catalog_cta(store, kind);
            }
            view! {
                <div class="hub-picker-list">
                    {items.into_iter().map(|item| {
                        let id = item.id.clone();
                        let selected = sel_subagents.iter().find(|g| g.agent_type == id);
                        let is_selected = selected.is_some();
                        let current_level = selected.map(|g| g.permission).unwrap_or(HubPermissionLevel::Allow);
                        let id_toggle = id.clone();
                        let id_lvl = id.clone();
                        view! {
                            <div class="hub-picker-row">
                                <div class="hub-picker-info">
                                    <div class="hub-picker-title-row">
                                        <strong>{id}</strong>
                                        <span class="hub-badge">{item.source.clone()}</span>
                                        {(!item.enabled).then(|| view! { <span class="hub-badge warn">"Disabled"</span> })}
                                    </div>
                                    {item.description.as_ref().map(|d| view! { <span class="hub-muted">{d.clone()}</span> })}
                                </div>
                                <div class="hub-picker-actions">
                                    {is_selected.then(|| permission_select(current_level, move |lvl| {
                                        let target = id_lvl.clone();
                                        store.update(|s| {
                                            if let Some(g) = s.hub.agent_form.subagents.iter_mut().find(|g| g.agent_type == target) {
                                                g.permission = lvl;
                                            }
                                        });
                                    }))}
                                    <button
                                        type="button"
                                        class=if is_selected { "btn small danger" } else { "btn small primary" }
                                        on:click=move |_| {
                                            let target = id_toggle.clone();
                                            store.update(|s| {
                                                if let Some(pos) = s.hub.agent_form.subagents.iter().position(|g| g.agent_type == target) {
                                                    s.hub.agent_form.subagents.remove(pos);
                                                } else {
                                                    s.hub.agent_form.subagents.push(HubSubagentGrant {
                                                        agent_type: target,
                                                        permission: HubPermissionLevel::Allow,
                                                    });
                                                }
                                            });
                                        }
                                    >
                                        {if is_selected { "Remove" } else { "Add" }}
                                    </button>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any()
        }
        HubCapabilityPickerKind::Tool => {
            let items = filter_catalog_tools(catalog, query);
            if items.is_empty() {
                return empty_catalog_cta(store, kind);
            }
            view! {
                <div class="hub-picker-list">
                    {items.into_iter().map(|item| {
                        let tool_name = item.name.clone();
                        let selected = sel_tools.iter().find(|g| g.tool == tool_name);
                        let is_selected = selected.is_some();
                        let current_level = selected.map(|g| g.permission).unwrap_or(HubPermissionLevel::Allow);
                        let source_label = match item.category {
                            WorkspaceToolCategory::Builtin => "Built-in",
                            WorkspaceToolCategory::Custom => "Custom (.meerai/tools)",
                        };
                        let t_toggle = tool_name.clone();
                        let t_lvl = tool_name.clone();
                        view! {
                            <div class="hub-picker-row">
                                <div class="hub-picker-info">
                                    <div class="hub-picker-title-row">
                                        <strong>{tool_name}</strong>
                                        <span class="hub-badge">{source_label}</span>
                                        {(!item.enabled).then(|| view! { <span class="hub-badge warn">"Disabled"</span> })}
                                    </div>
                                    <span class="hub-muted">{item.description.clone()}</span>
                                </div>
                                <div class="hub-picker-actions">
                                    {is_selected.then(|| permission_select(current_level, move |lvl| {
                                        let target = t_lvl.clone();
                                        store.update(|s| {
                                            if let Some(g) = s.hub.agent_form.tools.iter_mut().find(|g| g.tool == target) {
                                                g.permission = lvl;
                                            }
                                        });
                                    }))}
                                    <button
                                        type="button"
                                        class=if is_selected { "btn small danger" } else { "btn small primary" }
                                        on:click=move |_| {
                                            let target = t_toggle.clone();
                                            store.update(|s| {
                                                if let Some(pos) = s.hub.agent_form.tools.iter().position(|g| g.tool == target) {
                                                    s.hub.agent_form.tools.remove(pos);
                                                } else {
                                                    s.hub.agent_form.tools.push(HubToolGrant {
                                                        tool: target,
                                                        permission: HubPermissionLevel::Allow,
                                                    });
                                                }
                                            });
                                        }
                                    >
                                        {if is_selected { "Remove" } else { "Add" }}
                                    </button>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any()
        }
        HubCapabilityPickerKind::Env => {
            let items = filter_catalog_env_vars(catalog, query);
            if items.is_empty() {
                return empty_catalog_cta(store, kind);
            }
            view! {
                <div class="hub-picker-list">
                    {items.into_iter().map(|entry| {
                        let name = entry.key.clone();
                        let selected = sel_envs.iter().find(|g| g.name == name);
                        let is_selected = selected.is_some();
                        let current_level = selected.map(|g| g.permission).unwrap_or(HubPermissionLevel::Allow);
                        let n_toggle = name.clone();
                        let n_lvl = name.clone();
                        view! {
                            <div class="hub-picker-row">
                                <div class="hub-picker-info">
                                    <div class="hub-picker-title-row">
                                        <strong><code>{name}</code></strong>
                                        <span class=if entry.is_secret { "hub-badge warn" } else { "hub-badge" }>
                                            {if entry.is_secret { "Secret" } else { "Plain" }}
                                        </span>
                                    </div>
                                    {(!entry.description.is_empty()).then(|| view! {
                                        <span class="hub-muted">{entry.description.clone()}</span>
                                    })}
                                </div>
                                <div class="hub-picker-actions">
                                    {is_selected.then(|| permission_select(current_level, move |lvl| {
                                        let target = n_lvl.clone();
                                        store.update(|s| {
                                            if let Some(g) = s.hub.agent_form.env_vars.iter_mut().find(|g| g.name == target) {
                                                g.permission = lvl;
                                            }
                                        });
                                    }))}
                                    <button
                                        type="button"
                                        class=if is_selected { "btn small danger" } else { "btn small primary" }
                                        on:click=move |_| {
                                            let target = n_toggle.clone();
                                            store.update(|s| {
                                                if let Some(pos) = s.hub.agent_form.env_vars.iter().position(|g| g.name == target) {
                                                    s.hub.agent_form.env_vars.remove(pos);
                                                } else {
                                                    s.hub.agent_form.env_vars.push(HubEnvGrant {
                                                        name: target,
                                                        permission: HubPermissionLevel::Allow,
                                                    });
                                                }
                                            });
                                        }
                                    >
                                        {if is_selected { "Remove" } else { "Add" }}
                                    </button>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any()
        }
        HubCapabilityPickerKind::ExternalDir => {
            let items = filter_catalog_external_dirs(catalog, query);
            if items.is_empty() {
                return empty_catalog_cta(store, kind);
            }
            view! {
                <div class="hub-picker-list">
                    {items.into_iter().map(|dir| {
                        let path = dir.path.clone();
                        let selected = sel_dirs.iter().find(|g| g.path == path);
                        let is_selected = selected.is_some();
                        let allow_edit = dir.permission == HubDirPermissionDto::Edit;
                        let current_access = selected.map(|g| g.permission).unwrap_or(HubDirAccess::Read);
                        let p_toggle = path.clone();
                        let p_acc = path.clone();
                        view! {
                            <div class="hub-picker-row">
                                <div class="hub-picker-info">
                                    <div class="hub-picker-title-row">
                                        <code>{path}</code>
                                        <span class="hub-badge">
                                            {if allow_edit { "Workspace: Read & edit" } else { "Workspace: Read only" }}
                                        </span>
                                    </div>
                                    <span class="hub-muted">
                                        "Worker directory for task data and reusable/removable temp scripts."
                                    </span>
                                </div>
                                <div class="hub-picker-actions">
                                    {is_selected.then(|| view! {
                                        <select
                                            class="input"
                                            on:change=move |ev| {
                                                let access = if event_target_value(&ev) == "read_write" && allow_edit {
                                                    HubDirAccess::ReadWrite
                                                } else {
                                                    HubDirAccess::Read
                                                };
                                                let target = p_acc.clone();
                                                store.update(|s| {
                                                    if let Some(g) = s.hub.agent_form.working_dirs.iter_mut().find(|g| g.path == target) {
                                                        g.permission = access;
                                                    }
                                                });
                                            }
                                        >
                                            <option value="read" prop:selected=current_access == HubDirAccess::Read>"Read only"</option>
                                            {allow_edit.then(|| view! {
                                                <option value="read_write" prop:selected=current_access == HubDirAccess::ReadWrite>"Read & write"</option>
                                            })}
                                        </select>
                                    })}
                                    <button
                                        type="button"
                                        class=if is_selected { "btn small danger" } else { "btn small primary" }
                                        on:click=move |_| {
                                            let target = p_toggle.clone();
                                            store.update(|s| {
                                                if let Some(pos) = s.hub.agent_form.working_dirs.iter().position(|g| g.path == target) {
                                                    s.hub.agent_form.working_dirs.remove(pos);
                                                } else {
                                                    s.hub.agent_form.working_dirs.push(HubDirGrant {
                                                        path: target,
                                                        permission: if allow_edit {
                                                            HubDirAccess::ReadWrite
                                                        } else {
                                                            HubDirAccess::Read
                                                        },
                                                    });
                                                }
                                            });
                                        }
                                    >
                                        {if is_selected { "Remove" } else { "Add" }}
                                    </button>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            }.into_any()
        }
    }
}

fn permission_select(
    current: HubPermissionLevel,
    on_change: impl Fn(HubPermissionLevel) + Send + Sync + 'static,
) -> AnyView {
    view! {
        <select
            class="input"
            on:change=move |ev| {
                let next = match event_target_value(&ev).as_str() {
                    "allow" => HubPermissionLevel::Allow,
                    "deny" => HubPermissionLevel::Deny,
                    _ => HubPermissionLevel::Ask,
                };
                on_change(next);
            }
        >
            <option value="allow" prop:selected=current == HubPermissionLevel::Allow>"Allow"</option>
            <option value="ask" prop:selected=current == HubPermissionLevel::Ask>"Ask"</option>
            <option value="deny" prop:selected=current == HubPermissionLevel::Deny>"Deny"</option>
        </select>
    }
    .into_any()
}
