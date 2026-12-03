use std::collections::BTreeMap;

use leptos::prelude::*;
use meerai_web_protocol::hub::{
    ClearWorkspaceMcpAuthRequest, CompleteWorkspaceMcpAuthRequest, DeleteWorkspaceMcpRequest,
    SaveWorkspaceMcpCredentialsRequest, StartWorkspaceMcpAuthRequest, ToggleWorkspaceMcpRequest,
    TrustState, UpsertWorkspaceMcpRequest, WorkspaceMcpAuthKind, WorkspaceMcpAuthStatus,
    WorkspaceMcpItemDto, WorkspaceMcpTransportKind,
};

use crate::state::{mcp_auth_status_label, parse_command_args, start_mcp_auth_panel};
use crate::store::StoreHandle;

#[component]
pub fn HubWorkspaceMcpCard(store: StoreHandle) -> impl IntoView {
    let mcp_memo = Memo::new(move |_| {
        store.with(|s| {
            let ws = s.hub.selected_workspace.clone().unwrap_or_default();
            let trust = s
                .hub
                .workspaces
                .iter()
                .find(|w| w.workspace == ws)
                .map(|w| w.discovery.mcp_trust)
                .unwrap_or(TrustState::Absent);
            (
                ws,
                trust,
                s.hub.workspace_catalog.clone(),
                s.hub.workspace_catalog_loading,
                s.hub.settings.mcp_form.clone(),
                s.hub.settings.mcp_auth.clone(),
            )
        })
    });

    view! {
        <div class="hub-card hub-settings-card">
            <div class="hub-settings-card-head">
                <div class="hub-settings-card-title-group">
                    <div class="hub-settings-card-title">
                        <h4>"MCP Servers"</h4>
                        {move || match mcp_memo.get().1 {
                            TrustState::NeedsTrust => Some(view! {
                                <span class="hub-badge warn">"Needs trust"</span>
                            }),
                            TrustState::Trusted => Some(view! {
                                <span class="hub-badge ok">"Trusted"</span>
                            }),
                            TrustState::Absent => None,
                        }}
                    </div>
                    <p class="hub-settings-card-desc">
                        "Discovered in <workspace>/.meerai/mcp.json and <workspace>/.mcp.json. Pre-existing repos must be trusted before runs; credentials stay encrypted in SQLite."
                    </p>
                </div>
                <div class="hub-settings-card-actions">
                    <button
                        type="button"
                        class="btn small"
                        on:click=move |_| {
                            let ws = store.with(|s| s.hub.selected_workspace.clone());
                            if let Some(path) = ws
                                && let Some(t) = crate::transport::current()
                            {
                                t.hub_fetch_workspace_catalog(path);
                            }
                        }
                    >
                        "Refresh"
                    </button>
                    <button
                        type="button"
                        class=move || if mcp_memo.get().4.open { "btn small" } else { "btn small primary" }
                        on:click=move |_| store.update(|s| {
                            let open = !s.hub.settings.mcp_form.open;
                            s.hub.settings.mcp_form = Default::default();
                            s.hub.settings.mcp_form.open = open;
                        })
                    >
                        {move || if mcp_memo.get().4.open { "Close" } else { "+ Add MCP server" }}
                    </button>
                </div>
            </div>

            {move || {
                let (ws, trust, catalog, loading, form, auth_panel) = mcp_memo.get();
                view! {
                    <>
                        {(trust == TrustState::NeedsTrust).then(|| view! {
                            <div class="hub-banner error">
                                "Pre-existing MCP config in this workspace is untrusted. Review the servers below and click Trust workspace MCP above before enabling runs."
                            </div>
                        })}
                        {form.open.then(|| mcp_add_form(store, ws.clone(), form.clone()))}
                        {match catalog {
                            None if loading => view! { <div class="hub-empty">"Probing MCP servers..."</div> }.into_any(),
                            Some(cat) if !cat.mcp_servers.is_empty() => view! {
                                <div class="hub-settings-list">
                                    {cat.mcp_servers.into_iter().map(|item| {
                                        mcp_server_row(store, ws.clone(), item, auth_panel.clone())
                                    }).collect_view()}
                                </div>
                            }.into_any(),
                            _ => view! {
                                <div class="hub-empty">
                                    "No MCP servers configured in this workspace yet."
                                </div>
                            }.into_any(),
                        }}
                    </>
                }
            }}
        </div>
    }
}

fn mcp_server_row(
    store: StoreHandle,
    ws: String,
    item: WorkspaceMcpItemDto,
    auth_panel: Option<crate::state::HubMcpAuthPanelState>,
) -> impl IntoView {
    let name = item.name.clone();
    let name_toggle = name.clone();
    let name_del = name.clone();
    let name_clear = name.clone();
    let ws_toggle = ws.clone();
    let ws_del = ws.clone();
    let ws_clear = ws.clone();
    let item_edit = item.clone();
    let item_auth = item.clone();
    let enabled = item.enabled;
    let needs_auth = item.auth_status == WorkspaceMcpAuthStatus::NeedsAuth;
    let is_authed = item.auth_status == WorkspaceMcpAuthStatus::Authenticated;
    let is_failed = item.auth_status == WorkspaceMcpAuthStatus::Failed;
    let is_custom = item.source == ".meerai/mcp.json";
    let show_auth_btn = needs_auth || item.auth_kind != WorkspaceMcpAuthKind::None;
    let auth_open_for_this = auth_panel
        .as_ref()
        .is_some_and(|panel| panel.server_name == name);
    let transport_label = match item.transport {
        WorkspaceMcpTransportKind::Stdio => "stdio",
        WorkspaceMcpTransportKind::Http => "http",
        WorkspaceMcpTransportKind::Unsupported => "unsupported",
    };
    let endpoint_label = item.url.clone().or_else(|| {
        item.command
            .as_ref()
            .map(|cmd| format!("{cmd} {}", item.args.join(" ")).trim().to_owned())
    });

    view! {
        <div class="hub-catalog-row">
            <div class="hub-catalog-row-main">
                <div class="hub-picker-title-row">
                    <strong>{name.clone()}</strong>
                    <span class="hub-badge">{transport_label}</span>
                    <span class="hub-badge">{item.source.clone()}</span>
                    {item.read_only.then(|| view! { <span class="hub-badge">"Read-only"</span> })}
                    <span
                        class="hub-badge"
                        class:warn=needs_auth || !enabled || is_failed
                        class:ok=is_authed
                    >
                        {mcp_auth_status_label(item.auth_status)}
                    </span>
                </div>
                {(endpoint_label.is_some() || item.auth_detail.is_some()).then(|| view! {
                    <div class="hub-catalog-row-meta">
                        {endpoint_label.map(|ep| view! { <code>{ep}</code> })}
                        {item.auth_detail.as_ref().map(|d| view! { <span class="hub-muted">{d.clone()}</span> })}
                    </div>
                })}
            </div>

            <div class="hub-row-actions">
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| {
                        if let Some(t) = crate::transport::current() {
                            t.hub_toggle_workspace_mcp(ToggleWorkspaceMcpRequest {
                                workspace: ws_toggle.clone(),
                                name: name_toggle.clone(),
                                enabled: !enabled,
                            });
                        }
                    }
                >
                    {if enabled { "Disable" } else { "Enable" }}
                </button>
                {show_auth_btn.then(|| view! {
                    <button
                        type="button"
                        class=if needs_auth { "btn small primary" } else { "btn small" }
                        on:click=move |_| {
                            let item_clone = item_auth.clone();
                            store.update(|s| start_mcp_auth_panel(s, &item_clone));
                        }
                    >
                        {if needs_auth { "Start auth" } else { "Authenticate" }}
                    </button>
                })}
                {is_authed.then(|| view! {
                    <button
                        type="button"
                        class="btn small"
                        on:click=move |_| {
                            if let Some(t) = crate::transport::current() {
                                t.hub_clear_workspace_mcp_credentials(ClearWorkspaceMcpAuthRequest {
                                    workspace: ws_clear.clone(),
                                    name: name_clear.clone(),
                                });
                            }
                        }
                    >
                        "Clear auth"
                    </button>
                })}
                {is_custom.then(|| view! {
                    <>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| {
                                let it = item_edit.clone();
                                store.update(|s| {
                                    let f = &mut s.hub.settings.mcp_form;
                                    f.open = true;
                                    f.editing_existing = true;
                                    f.name.replace_text(it.name);
                                    f.transport = it.transport;
                                    f.command.replace_text(it.command.unwrap_or_default());
                                    f.args.replace_text(it.args.join(" "));
                                    f.url.replace_text(it.url.unwrap_or_default());
                                    f.auth_kind = it.auth_kind;
                                    f.env_keys.replace_text(it.auth_env_keys.join(", "));
                                    f.read_only = it.read_only;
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
                                    t.hub_delete_workspace_mcp(DeleteWorkspaceMcpRequest {
                                        workspace: ws_del.clone(),
                                        name: name_del.clone(),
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
        {(auth_open_for_this).then(|| mcp_auth_box(store, ws.clone(), auth_panel.clone().unwrap()))}
    }
}

fn mcp_auth_box(
    store: StoreHandle,
    ws: String,
    panel: crate::state::HubMcpAuthPanelState,
) -> impl IntoView {
    let server = panel.server_name.clone();
    let server_oauth = server.clone();
    let server_complete = server.clone();
    let server_save = server.clone();
    let ws_oauth = ws.clone();
    let ws_complete = ws.clone();
    let ws_save = ws.clone();

    view! {
        <div class="hub-mcp-auth-box">
            <div class="hub-settings-card-head">
                <div class="hub-settings-card-title-group">
                    <div class="hub-settings-card-title">
                        <strong>{format!("Authenticate: {server}")}</strong>
                    </div>
                    <p class="hub-settings-card-desc">
                        "Secrets and OAuth tokens are encrypted and saved in SQLite (vault_secrets)."
                    </p>
                </div>
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| store.update(|s| s.hub.settings.mcp_auth = None)
                >
                    "Close"
                </button>
            </div>
            {panel.error.clone().map(|err| view! { <div class="hub-banner error">{err}</div> })}

            {match panel.auth_kind {
                WorkspaceMcpAuthKind::Oauth => view! {
                    <div class="hub-form-grid">
                        {match panel.pending_oauth {
                            None => view! {
                                <div class="hub-inline-form-foot">
                                    <div class="hub-inline-form-foot-actions">
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            disabled=panel.busy
                                            on:click=move |_| {
                                                if let Some(t) = crate::transport::current() {
                                                    t.hub_start_workspace_mcp_oauth(StartWorkspaceMcpAuthRequest {
                                                        workspace: ws_oauth.clone(),
                                                        name: server_oauth.clone(),
                                                    });
                                                }
                                            }
                                        >
                                            {if panel.busy { "Starting sign-in..." } else { "Start OAuth sign-in" }}
                                        </button>
                                    </div>
                                </div>
                            }.into_any(),
                            Some(started) => view! {
                                <div class="hub-form-grid">
                                    <div class="hub-settings-card-actions">
                                        <a
                                            class="btn small primary"
                                            href=started.authorize_url.clone()
                                            target="_blank"
                                            rel="noopener noreferrer"
                                        >
                                            "Open sign-in page"
                                        </a>
                                        <span class="hub-muted">{format!("Callback: {}", started.callback_url)}</span>
                                    </div>
                                    <div class="hub-inline-add">
                                        <input
                                            type="text"
                                            class="input"
                                            placeholder="Paste full callback URL or authorization code..."
                                            prop:value=panel.oauth_callback_input.text.clone()
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                store.update(|s| {
                                                    if let Some(p) = s.hub.settings.mcp_auth.as_mut() {
                                                        p.oauth_callback_input.replace_text(v);
                                                    }
                                                });
                                            }
                                        />
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            disabled=panel.busy
                                            on:click=move |_| {
                                                let input = store.with(|s| {
                                                    s.hub.settings.mcp_auth
                                                        .as_ref()
                                                        .map(|p| p.oauth_callback_input.text.trim().to_owned())
                                                        .unwrap_or_default()
                                                });
                                                if input.is_empty() {
                                                    return;
                                                }
                                                if let Some(t) = crate::transport::current() {
                                                    t.hub_complete_workspace_mcp_oauth(CompleteWorkspaceMcpAuthRequest {
                                                        workspace: ws_complete.clone(),
                                                        name: server_complete.clone(),
                                                        callback_input: input,
                                                    });
                                                }
                                            }
                                        >
                                            "Complete sign-in"
                                        </button>
                                    </div>
                                </div>
                            }.into_any(),
                        }}
                    </div>
                }.into_any(),
                WorkspaceMcpAuthKind::Bearer => view! {
                    <div class="hub-inline-add">
                        <input
                            type="password"
                            class="input"
                            placeholder="Bearer token or API key..."
                            prop:value=panel.bearer_token.text.clone()
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| {
                                    if let Some(p) = s.hub.settings.mcp_auth.as_mut() {
                                        p.bearer_token.replace_text(v);
                                    }
                                });
                            }
                        />
                        <button
                            type="button"
                            class="btn small primary"
                            disabled=panel.busy
                            on:click=move |_| {
                                let token = store.with(|s| {
                                    s.hub.settings.mcp_auth
                                        .as_ref()
                                        .map(|p| p.bearer_token.text.trim().to_owned())
                                        .unwrap_or_default()
                                });
                                if token.is_empty() {
                                    return;
                                }
                                if let Some(t) = crate::transport::current() {
                                    t.hub_save_workspace_mcp_credentials(SaveWorkspaceMcpCredentialsRequest {
                                        workspace: ws_save.clone(),
                                        name: server_save.clone(),
                                        bearer_token: Some(token),
                                        env_values: BTreeMap::new(),
                                    });
                                }
                            }
                        >
                            "Save token"
                        </button>
                    </div>
                }.into_any(),
                WorkspaceMcpAuthKind::Env | WorkspaceMcpAuthKind::None => view! {
                    <div class="hub-form-grid">
                        {panel.env_values.iter().enumerate().map(|(idx, (key, buf))| {
                            view! {
                                <div class="hub-form-two">
                                    <code class="hub-env-key">{key.clone()}</code>
                                    <input
                                        type="password"
                                        class="input"
                                        placeholder="Enter secret value..."
                                        prop:value=buf.text.clone()
                                        on:input=move |ev| {
                                            let v = event_target_value(&ev);
                                            store.update(|s| {
                                                if let Some(p) = s.hub.settings.mcp_auth.as_mut()
                                                    && let Some((_, b)) = p.env_values.get_mut(idx)
                                                {
                                                    b.replace_text(v);
                                                }
                                            });
                                        }
                                    />
                                </div>
                            }
                        }).collect_view()}
                        <div class="hub-inline-form-foot">
                            <div class="hub-inline-form-foot-actions">
                                <button
                                    type="button"
                                    class="btn small primary"
                                    disabled=panel.busy
                                    on:click=move |_| {
                                        let env_values = store.with(|s| {
                                            s.hub.settings.mcp_auth
                                                .as_ref()
                                                .map(|p| {
                                                    p.env_values
                                                        .iter()
                                                        .filter(|(_, v)| !v.text.trim().is_empty())
                                                        .map(|(k, v)| (k.clone(), v.text.clone()))
                                                        .collect::<BTreeMap<_, _>>()
                                                })
                                                .unwrap_or_default()
                                        });
                                        if let Some(t) = crate::transport::current() {
                                            t.hub_save_workspace_mcp_credentials(SaveWorkspaceMcpCredentialsRequest {
                                                workspace: ws_save.clone(),
                                                name: server_save.clone(),
                                                bearer_token: None,
                                                env_values,
                                            });
                                        }
                                    }
                                >
                                    "Save credentials to vault"
                                </button>
                            </div>
                        </div>
                    </div>
                }.into_any(),
            }}
        </div>
    }
}

fn mcp_add_form(
    store: StoreHandle,
    ws: String,
    form: crate::state::HubMcpFormState,
) -> impl IntoView {
    let ws_submit = ws;
    view! {
        <div class="hub-inline-form">
            {form.error.clone().map(|err| view! { <div class="hub-banner error">{err}</div> })}
            <div class="hub-form-three">
                <div class="hub-field">
                    <label class="hub-label">"Server name"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="e.g. linear"
                        disabled=form.editing_existing
                        prop:value=form.name.text.clone()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.settings.mcp_form.name.replace_text(v));
                        }
                    />
                </div>
                <div class="hub-field">
                    <label class="hub-label">"Transport"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let t = if event_target_value(&ev) == "http" {
                                WorkspaceMcpTransportKind::Http
                            } else {
                                WorkspaceMcpTransportKind::Stdio
                            };
                            store.update(|s| s.hub.settings.mcp_form.transport = t);
                        }
                    >
                        <option value="stdio" prop:selected=form.transport == WorkspaceMcpTransportKind::Stdio>"Local command (stdio)"</option>
                        <option value="http" prop:selected=form.transport == WorkspaceMcpTransportKind::Http>"Remote URL (HTTP)"</option>
                    </select>
                </div>
                <div class="hub-field">
                    <label class="hub-label">"Authentication"</label>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let kind = match event_target_value(&ev).as_str() {
                                "oauth" => WorkspaceMcpAuthKind::Oauth,
                                "bearer" => WorkspaceMcpAuthKind::Bearer,
                                "env" => WorkspaceMcpAuthKind::Env,
                                _ => WorkspaceMcpAuthKind::None,
                            };
                            store.update(|s| s.hub.settings.mcp_form.auth_kind = kind);
                        }
                    >
                        <option value="none" prop:selected=form.auth_kind == WorkspaceMcpAuthKind::None>"None"</option>
                        <option value="oauth" prop:selected=form.auth_kind == WorkspaceMcpAuthKind::Oauth>"OAuth 2.1 (browser sign-in)"</option>
                        <option value="bearer" prop:selected=form.auth_kind == WorkspaceMcpAuthKind::Bearer>"Bearer token / API key"</option>
                        <option value="env" prop:selected=form.auth_kind == WorkspaceMcpAuthKind::Env>"Environment secret vars"</option>
                    </select>
                </div>
            </div>

            {if form.transport == WorkspaceMcpTransportKind::Stdio {
                view! {
                    <div class="hub-form-two">
                        <div class="hub-field">
                            <label class="hub-label">"Command"</label>
                            <input
                                type="text"
                                class="input"
                                placeholder="e.g. npx"
                                prop:value=form.command.text.clone()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| s.hub.settings.mcp_form.command.replace_text(v));
                                }
                            />
                        </div>
                        <div class="hub-field">
                            <label class="hub-label">"Arguments"</label>
                            <input
                                type="text"
                                class="input"
                                placeholder="-y @modelcontextprotocol/server-github"
                                prop:value=form.args.text.clone()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| s.hub.settings.mcp_form.args.replace_text(v));
                                }
                            />
                        </div>
                    </div>
                }.into_any()
            } else {
                view! {
                    <div class="hub-field">
                        <label class="hub-label">"Server URL"</label>
                        <input
                            type="text"
                            class="input"
                            placeholder="https://mcp.example.com/mcp"
                            prop:value=form.url.text.clone()
                            on:input=move |ev| {
                                let v = event_target_value(&ev);
                                store.update(|s| s.hub.settings.mcp_form.url.replace_text(v));
                            }
                        />
                    </div>
                }.into_any()
            }}

            {(form.auth_kind == WorkspaceMcpAuthKind::Env).then(|| view! {
                <div class="hub-field">
                    <label class="hub-label">"Required environment variable names (comma-separated)"</label>
                    <input
                        type="text"
                        class="input"
                        placeholder="GITHUB_TOKEN, ORG_ID"
                        prop:value=form.env_keys.text.clone()
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            store.update(|s| s.hub.settings.mcp_form.env_keys.replace_text(v));
                        }
                    />
                </div>
            })}

            <div class="hub-inline-form-foot">
                <label class="hub-checkbox-label">
                    <input
                        type="checkbox"
                        prop:checked=form.read_only
                        on:change=move |ev| {
                            let checked = event_target_checked(&ev);
                            store.update(|s| s.hub.settings.mcp_form.read_only = checked);
                        }
                    />
                    <span>"Read-only server"</span>
                </label>
                <div class="hub-inline-form-foot-actions">
                    <button
                        type="button"
                        class="btn small"
                        on:click=move |_| store.update(|s| s.hub.settings.mcp_form.open = false)
                    >
                        "Cancel"
                    </button>
                    <button
                        type="button"
                        class="btn small primary"
                        disabled=form.busy
                        on:click=move |_| {
                            let f = store.with(|s| s.hub.settings.mcp_form.clone());
                            let name = f.name.text.trim().to_owned();
                            if name.is_empty() {
                                store.update(|s| s.hub.settings.mcp_form.error = Some("Server name is required.".to_owned()));
                                return;
                            }
                            if let Some(t) = crate::transport::current() {
                                t.hub_upsert_workspace_mcp(UpsertWorkspaceMcpRequest {
                                    workspace: ws_submit.clone(),
                                    name,
                                    transport: f.transport,
                                    command: (!f.command.text.trim().is_empty()).then(|| f.command.text.trim().to_owned()),
                                    args: parse_command_args(&f.args.text),
                                    env: BTreeMap::new(),
                                    cwd: None,
                                    url: (!f.url.text.trim().is_empty()).then(|| f.url.text.trim().to_owned()),
                                    headers: BTreeMap::new(),
                                    enabled: true,
                                    read_only: f.read_only,
                                    timeout_ms: 120_000,
                                    auth_kind: f.auth_kind,
                                    auth_header: None,
                                    auth_env_keys: parse_command_args(&f.env_keys.text),
                                    oauth_client_id: None,
                                    oauth_scopes: Vec::new(),
                                    oauth_authorization_url: None,
                                    oauth_token_url: None,
                                });
                            }
                        }
                    >
                        "Save MCP server"
                    </button>
                </div>
            </div>
        </div>
    }
}
