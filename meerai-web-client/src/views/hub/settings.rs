use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{
    HubAgentState, HubCleanupScope, TrustState, TrustTargetKind, TrustWorkspaceRequest,
};

use crate::state::{HubConfirmAction, open_hub_confirm, open_hub_trust_review};
use crate::store::StoreHandle;

use super::directory::HubDirectoryView;
use super::workspace_items::{
    HubWorkspaceEnvCard, HubWorkspaceExternalDirsCard, HubWorkspaceSubagentsCard,
    HubWorkspaceToolsCard,
};
use super::workspace_mcp::HubWorkspaceMcpCard;
use super::workspace_models::HubWorkspaceModelsCard;
use super::workspace_telegram::HubWorkspaceTelegramCard;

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
            let ws_agents: Vec<_> = s
                .hub
                .selected_workspace
                .as_deref()
                .map(|ws| {
                    s.hub
                        .agents
                        .iter()
                        .filter(|a| a.workspace == ws)
                        .map(|a| a.state)
                        .collect()
                })
                .unwrap_or_default();
            (s.hub.selected_workspace.clone(), overview, ws_agents)
        })
    });

    view! {
        <div class="hub-settings-detail">
            {move || {
                let (selected, overview, agent_states) = state_memo.get();
                let Some(ws) = overview else {
                    return view! {
                        <div class="hub-empty">
                            "Select a workspace in the left rail. Use + Workspace to add one."
                        </div>
                    }.into_any();
                };
                let path = ws.workspace.clone();
                let bp_path = path.clone();
                let crons_path = path.clone();
                let mcp_path = path.clone();
                let hooks_path = path.clone();
                let tools_path = path.clone();
                let tg_path = path.clone();
                let review_path = path.clone();
                let cleanup_sessions_path = path.clone();
                let cleanup_runs_path = path.clone();
                let reset_path = path.clone();
                let remove_path = path.clone();
                let needs_crons = matches!(ws.discovery.crons_trust, TrustState::NeedsTrust);
                let needs_mcp = matches!(ws.discovery.mcp_trust, TrustState::NeedsTrust);
                let mcp_trusted = matches!(ws.discovery.mcp_trust, TrustState::Trusted);
                let needs_hooks = matches!(ws.discovery.hooks_trust, TrustState::NeedsTrust);
                let needs_tools = matches!(ws.discovery.tools_trust, TrustState::NeedsTrust);
                let needs_telegram = matches!(ws.discovery.telegram_trust, TrustState::NeedsTrust);
                let needs_bp = matches!(ws.discovery.hub_yml_trust, TrustState::NeedsTrust);
                let selected_path = selected.unwrap_or_default();
                let config_dir = crate::state::workspace_config_dir(&path);
                let d = &ws.discovery;
                let file_summary = [
                    d.has_agents_md.then_some("AGENTS.md"),
                    d.has_instructions_md.then_some("instructions.md"),
                    d.has_config_jsonc.then_some("config.jsonc"),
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
                                        {(!agent_states.is_empty()).then(|| {
                                            let active_agents = agent_states
                                                .iter()
                                                .filter(|st| **st == HubAgentState::Active)
                                                .count();
                                            let paused_agents = agent_states.len() - active_agents;
                                            let (cls, text) = if paused_agents == 0 {
                                                ("hub-badge ok", "Active".to_owned())
                                            } else if active_agents == 0 {
                                                ("hub-badge warn", "Paused".to_owned())
                                            } else {
                                                ("hub-badge warn", format!("{active_agents} active · {paused_agents} paused"))
                                            };
                                            view! { <span class=cls>{text}</span> }
                                        })}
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
                                    <span class={trust_badge_class(d.crons_trust)}>
                                        {format!("Crons: {}", trust_label(d.crons_trust))}
                                    </span>
                                    <span class={trust_badge_class(d.mcp_trust)}>
                                        {format!("MCP: {}", trust_label(d.mcp_trust))}
                                    </span>
                                    <span class={trust_badge_class(d.hooks_trust)}>
                                        {format!("Hooks: {}", trust_label(d.hooks_trust))}
                                    </span>
                                    <span class={trust_badge_class(d.tools_trust)}>
                                        {format!("Tools: {}", trust_label(d.tools_trust))}
                                    </span>
                                    <span class={trust_badge_class(d.telegram_trust)}>
                                        {format!("Telegram: {}", trust_label(d.telegram_trust))}
                                    </span>
                                    <span class={trust_badge_class(d.hub_yml_trust)}>
                                        {format!("hub.yml: {}", trust_label(d.hub_yml_trust))}
                                    </span>
                                </div>
                                <div class="hub-settings-card-actions">
                                    <button
                                        type="button"
                                        class="btn small"
                                        on:click=move |_| {
                                            let target = review_path.clone();
                                            store.update(move |s| open_hub_trust_review(s, target));
                                        }
                                    >
                                        "Review trust"
                                    </button>
                                    {needs_crons.then(|| view! {
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                        workspace: crons_path.clone(),
                                                        kind: TrustTargetKind::Crons,
                                                    });
                                                }
                                            }
                                        >
                                            "Trust crons"
                                        </button>
                                    })}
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
                                    {needs_tools.then(|| view! {
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                        workspace: tools_path.clone(),
                                                        kind: TrustTargetKind::Tools,
                                                    });
                                                }
                                            }
                                        >
                                            "Trust tools"
                                        </button>
                                    })}
                                    {needs_telegram.then(|| view! {
                                        <button
                                            type="button"
                                            class="btn small primary"
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                        workspace: tg_path.clone(),
                                                        kind: TrustTargetKind::Telegram,
                                                    });
                                                }
                                            }
                                        >
                                            "Trust Telegram"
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

                            {(needs_crons || needs_mcp || needs_hooks || needs_tools || needs_telegram || needs_bp).then(|| view! {
                                <p class="hub-field-hint">
                                    "Pre-existing project crons, MCP configs, hooks, custom tools, Telegram configs, and blueprints require explicit trust and bind to SHA-256 bytes."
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
                        <HubWorkspaceBudgetCard store=store />
                        <HubWorkspaceNetworkCard store=store />
                        <HubWorkspaceMcpCard store=store />
                        <HubWorkspaceTelegramCard store=store />
                        <HubWorkspaceSubagentsCard store=store />
                        <HubWorkspaceToolsCard store=store />
                        <HubWorkspaceEnvCard store=store />
                        <HubWorkspaceExternalDirsCard store=store />
                        <HubDirectoryView store=store />
                    </>
                }.into_any()
            }}
        </div>
    }
    .into_any()
}

#[component]
fn HubWorkspaceBudgetCard(store: StoreHandle) -> impl IntoView {
    let ws_memo =
        Memo::new(move |_| store.with(|s| s.hub.selected_workspace.clone().unwrap_or_default()));
    let max_cost_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.budget_form.max_cost_usd.text.clone()));
    let window_memo = Memo::new(move |_| store.with(|s| s.hub.settings.budget_form.cost_window));
    let busy_memo = Memo::new(move |_| store.with(|s| s.hub.settings.budget_form.busy));
    let error_memo = Memo::new(move |_| store.with(|s| s.hub.settings.budget_form.error.clone()));

    view! {
        {move || {
            let workspace = ws_memo.get();
            if workspace.is_empty() {
                return view! { <span></span> }.into_any();
            }
            let ws_save = workspace;
            view! {
                <div class="hub-card hub-settings-card">
                    <div class="hub-settings-card-head">
                        <div class="hub-settings-card-title-group">
                            <h4>"Workspace Spend Budget"</h4>
                            <p class="hub-settings-card-desc">
                                "Rolling ceiling summed across all runs in this workspace (in addition to per-agent caps)."
                            </p>
                        </div>
                    </div>
                    {move || error_memo.get().map(|err| view! {
                        <div class="banner error" role="alert">{err}</div>
                    })}
                    <div class="hub-form-two">
                        <div>
                            <label class="hub-label" for="hub-ws-budget-usd">"Max workspace spend (USD)"</label>
                            <input
                                id="hub-ws-budget-usd"
                                type="text"
                                class="input"
                                placeholder="Unlimited (leave blank) or e.g. 25.00"
                                prop:value=move || max_cost_memo.get()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| {
                                        s.hub.settings.budget_form.max_cost_usd.replace_text(v);
                                        s.hub.settings.budget_form.error = None;
                                    });
                                }
                            />
                        </div>
                        <div>
                            <label class="hub-label" for="hub-ws-budget-window">"Budget window"</label>
                            <select
                                id="hub-ws-budget-window"
                                class="input"
                                on:change=move |ev| {
                                    let w = match event_target_value(&ev).as_str() {
                                        "daily" => meerai_web_protocol::hub::HubCostWindow::Daily,
                                        "monthly" => meerai_web_protocol::hub::HubCostWindow::Monthly,
                                        _ => meerai_web_protocol::hub::HubCostWindow::Lifetime,
                                    };
                                    store.update(|s| {
                                        s.hub.settings.budget_form.cost_window = w;
                                        s.hub.settings.budget_form.error = None;
                                    });
                                }
                            >
                                <option
                                    value="lifetime"
                                    prop:selected=move || window_memo.get() == meerai_web_protocol::hub::HubCostWindow::Lifetime
                                >
                                    "Lifetime"
                                </option>
                                <option
                                    value="daily"
                                    prop:selected=move || window_memo.get() == meerai_web_protocol::hub::HubCostWindow::Daily
                                >
                                    "Daily (UTC day)"
                                </option>
                                <option
                                    value="monthly"
                                    prop:selected=move || window_memo.get() == meerai_web_protocol::hub::HubCostWindow::Monthly
                                >
                                    "Monthly (UTC month)"
                                </option>
                            </select>
                        </div>
                    </div>
                    <div class="hub-settings-card-actions">
                        <button
                            type="button"
                            class="btn small primary"
                            prop:disabled=move || busy_memo.get()
                            on:click=move |_| {
                                let snapshot = store.with(|s| s.hub.settings.budget_form.clone());
                                let raw = snapshot.max_cost_usd.text.trim();
                                let max_cost = if raw.is_empty() {
                                    None
                                } else {
                                    match raw.parse::<f64>() {
                                        Ok(v) if v.is_finite() && v >= 0.0 => Some(v),
                                        _ => {
                                            store.update(|s| {
                                                s.hub.settings.budget_form.error = Some(
                                                    "Max spend must be a non-negative number."
                                                        .to_owned(),
                                                );
                                            });
                                            return;
                                        }
                                    }
                                };
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_update_workspace_budget(
                                        meerai_web_protocol::hub::UpdateWorkspaceBudgetRequest {
                                            workspace: ws_save.clone(),
                                            max_cost_usd: Some(max_cost),
                                            cost_window: Some(snapshot.cost_window),
                                        },
                                    );
                                }
                            }
                        >
                            {move || if busy_memo.get() { "Saving..." } else { "Save workspace budget" }}
                        </button>
                    </div>
                </div>
            }
            .into_any()
        }}
    }
}

#[component]
fn HubWorkspaceNetworkCard(store: StoreHandle) -> impl IntoView {
    let ws_memo =
        Memo::new(move |_| store.with(|s| s.hub.selected_workspace.clone().unwrap_or_default()));
    let mode_memo = Memo::new(move |_| store.with(|s| s.hub.settings.network_form.mode));
    let allowlist_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.network_form.allowlist.text.clone()));
    let busy_memo = Memo::new(move |_| store.with(|s| s.hub.settings.network_form.busy));
    let error_memo = Memo::new(move |_| store.with(|s| s.hub.settings.network_form.error.clone()));

    view! {
        {move || {
            let workspace = ws_memo.get();
            if workspace.is_empty() {
                return view! { <span></span> }.into_any();
            }
            let ws_save = workspace;
            view! {
                <div class="hub-card hub-settings-card">
                    <div class="hub-settings-card-head">
                        <div class="hub-settings-card-title-group">
                            <div class="hub-settings-card-title">
                                <h4>"Network Sandbox"</h4>
                                {move || {
                                    let mode = mode_memo.get();
                                    let count = crate::state::parse_allowlist_lines(&allowlist_memo.get()).len();
                                    let (cls, text) = match mode {
                                        meerai_web_protocol::NetworkAccessMode::Deny => {
                                            ("hub-badge", "Disabled (deny all)".to_owned())
                                        }
                                        meerai_web_protocol::NetworkAccessMode::Allowlist => (
                                            "hub-badge ok",
                                            if count == 1 {
                                                "Allowlist (1 regex)".to_owned()
                                            } else {
                                                format!("Allowlist ({count} regexes)")
                                            },
                                        ),
                                        meerai_web_protocol::NetworkAccessMode::AllowAll => {
                                            ("hub-badge warn", "Allow all".to_owned())
                                        }
                                    };
                                    view! { <span class=cls>{text}</span> }
                                }}
                            </div>
                            <p class="hub-settings-card-desc">
                                "Workspace default outbound network policy for sandboxed shell and script runs. Workers can override or tighten this in Team."
                            </p>
                        </div>
                    </div>
                    {move || error_memo.get().map(|err| view! {
                        <div class="banner error" role="alert">{err}</div>
                    })}
                    <div>
                        <label class="hub-label" for="hub-ws-network-mode">"Outbound network access"</label>
                        <select
                            id="hub-ws-network-mode"
                            class="input"
                            on:change=move |ev| {
                                let mode = match event_target_value(&ev).as_str() {
                                    "allowlist" => meerai_web_protocol::NetworkAccessMode::Allowlist,
                                    "allow_all" => meerai_web_protocol::NetworkAccessMode::AllowAll,
                                    _ => meerai_web_protocol::NetworkAccessMode::Deny,
                                };
                                store.update(|s| {
                                    s.hub.settings.network_form.mode = mode;
                                    s.hub.settings.network_form.error = None;
                                });
                            }
                        >
                            <option
                                value="deny"
                                prop:selected=move || mode_memo.get() == meerai_web_protocol::NetworkAccessMode::Deny
                            >
                                "Disabled (deny all)"
                            </option>
                            <option
                                value="allowlist"
                                prop:selected=move || mode_memo.get() == meerai_web_protocol::NetworkAccessMode::Allowlist
                            >
                                "Allowlist (regex)"
                            </option>
                            <option
                                value="allow_all"
                                prop:selected=move || mode_memo.get() == meerai_web_protocol::NetworkAccessMode::AllowAll
                            >
                                "Enabled (allow all)"
                            </option>
                        </select>
                    </div>
                    {move || (mode_memo.get() == meerai_web_protocol::NetworkAccessMode::Allowlist).then(|| view! {
                        <div>
                            <label class="hub-label" for="hub-ws-network-allowlist">"Allowed host regexes (one per line)"</label>
                            <textarea
                                id="hub-ws-network-allowlist"
                                class="input hub-textarea"
                                rows="4"
                                placeholder="^graph\\.facebook\\.com$"
                                prop:value=move || allowlist_memo.get()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| {
                                        s.hub.settings.network_form.allowlist.replace_text(v);
                                        s.hub.settings.network_form.error = None;
                                    });
                                }
                            ></textarea>
                            <span class="hub-field-hint">
                                "Anchored full-host regex match (case-insensitive). Optionally match port with :port, e.g. ^graph\\.facebook\\.com:443$."
                            </span>
                        </div>
                    })}
                    <div class="hub-settings-card-actions">
                        <button
                            type="button"
                            class="btn small primary"
                            prop:disabled=move || busy_memo.get()
                            on:click=move |_| {
                                let snapshot = store.with(|s| s.hub.settings.network_form.clone());
                                let allowlist = if snapshot.mode == meerai_web_protocol::NetworkAccessMode::Allowlist {
                                    crate::state::parse_allowlist_lines(&snapshot.allowlist.text)
                                } else {
                                    Vec::new()
                                };
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_update_workspace_network(
                                        meerai_web_protocol::hub::UpdateWorkspaceNetworkRequest {
                                            workspace: ws_save.clone(),
                                            network_policy: meerai_web_protocol::hub::HubNetworkPolicy {
                                                mode: snapshot.mode,
                                                allowlist,
                                            },
                                        },
                                    );
                                }
                            }
                        >
                            {move || if busy_memo.get() { "Saving..." } else { "Save network policy" }}
                        </button>
                    </div>
                </div>
            }
            .into_any()
        }}
    }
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
