use super::*;
use meerai_web_protocol::hub::{TrustState, TrustTargetKind, TrustWorkspaceRequest};

use crate::state::{close_hub_trust_review, discovery_has_untrusted_items};

fn trust_badge(state: TrustState) -> (&'static str, &'static str) {
    match state {
        TrustState::Absent => ("hub-badge", "absent"),
        TrustState::NeedsTrust => ("hub-badge warn", "needs trust"),
        TrustState::Trusted => ("hub-badge ok", "trusted"),
    }
}

fn trust_item_row(
    label: &'static str,
    path_hint: &'static str,
    detail: &'static str,
    state: TrustState,
    action: Option<AnyView>,
) -> AnyView {
    let (badge_class, badge_label) = trust_badge(state);
    view! {
        <div class="hub-confirm-row">
            <div class="hub-settings-card-title-group">
                <div class="hub-settings-card-title">
                    <strong>{label}</strong>
                    <span class=badge_class>{badge_label}</span>
                </div>
                <div class="hub-kv-value mono">{path_hint}</div>
                <p class="hub-settings-card-desc">{detail}</p>
            </div>
            {action.unwrap_or_else(|| view! { <span></span> }.into_any())}
        </div>
    }
    .into_any()
}

fn trust_target_button(workspace: String, kind: TrustTargetKind, label: &'static str) -> AnyView {
    view! {
        <button
            type="button"
            class="btn small primary"
            on:click=move |_| {
                if let Some(transport) = crate::transport::current() {
                    transport.hub_trust_workspace(TrustWorkspaceRequest {
                        workspace: workspace.clone(),
                        kind,
                    });
                }
            }
        >
            {label}
        </button>
    }
    .into_any()
}

#[component]
pub(super) fn HubTrustReviewModal(store: StoreHandle) -> impl IntoView {
    let modal_memo = Memo::new(move |_| {
        store.with(|s| match &s.modal {
            Some(ActiveModal::HubTrustReview { workspace }) => {
                let overview = s
                    .hub
                    .workspaces
                    .iter()
                    .find(|w| &w.workspace == workspace)
                    .cloned();
                Some((workspace.clone(), overview))
            }
            _ => None,
        })
    });

    let title = move || match modal_memo.get() {
        Some((ws, _)) => {
            let short = ws.rsplit('/').find(|seg| !seg.is_empty()).unwrap_or(&ws);
            format!("Review workspace trust · {short}")
        }
        None => "Review workspace trust".to_owned(),
    };

    let body = view! {
        {move || {
            let Some((workspace, overview)) = modal_memo.get() else {
                return view! { <span></span> }.into_any();
            };
            let Some(ws) = overview else {
                return view! {
                    <p class="hub-confirm-summary">"Loading workspace discovery…"</p>
                }
                .into_any();
            };
            let d = ws.discovery;
            let any_pending = discovery_has_untrusted_items(&d);
            let agents_summary = if d.agent_definitions.is_empty() {
                "none".to_owned()
            } else {
                d.agent_definitions.join(", ")
            };
            let skills_summary = if d.skills.is_empty() {
                "none".to_owned()
            } else {
                d.skills.join(", ")
            };

            let crons_btn = matches!(d.crons_trust, TrustState::NeedsTrust)
                .then(|| trust_target_button(workspace.clone(), TrustTargetKind::Crons, "Trust crons"));
            let mcp_btn = matches!(d.mcp_trust, TrustState::NeedsTrust)
                .then(|| trust_target_button(workspace.clone(), TrustTargetKind::Mcp, "Trust MCP"));
            let hooks_btn = matches!(d.hooks_trust, TrustState::NeedsTrust)
                .then(|| trust_target_button(workspace.clone(), TrustTargetKind::Hooks, "Trust hooks"));
            let tools_btn = matches!(d.tools_trust, TrustState::NeedsTrust)
                .then(|| trust_target_button(workspace.clone(), TrustTargetKind::Tools, "Trust tools"));
            let telegram_btn = matches!(d.telegram_trust, TrustState::NeedsTrust)
                .then(|| trust_target_button(workspace.clone(), TrustTargetKind::Telegram, "Trust Telegram"));
            let bp_ws = workspace.clone();
            let bp_btn = matches!(d.hub_yml_trust, TrustState::NeedsTrust).then(|| {
                view! {
                    <button
                        type="button"
                        class="btn small"
                        on:click=move |_| {
                            if let Some(transport) = crate::transport::current() {
                                transport.hub_import_blueprint(bp_ws.clone());
                            }
                        }
                    >
                        "Import & trust"
                    </button>
                }
                .into_any()
            });

            view! {
                <>
                    <div class="hub-confirm-body">
                        <p class="hub-confirm-summary">
                            {if any_pending {
                                "Existing workspace configuration was found in this repository. Untrusted items stay disabled until approved by SHA-256 hash."
                            } else {
                                "All discovered workspace execution items are trusted or absent."
                            }}
                        </p>
                        <div class="hub-confirm-target">{workspace}</div>
                        <div class="hub-trust-list">
                            {trust_item_row(
                                "Scheduled crons",
                                ".meerai/config.jsonc",
                                "Recurring schedules execute automatically when trusted.",
                                d.crons_trust,
                                crons_btn,
                            )}
                            {trust_item_row(
                                "MCP servers",
                                ".mcp.json / .meerai/mcp.json",
                                "External tool servers discovered in the repository.",
                                d.mcp_trust,
                                mcp_btn,
                            )}
                            {trust_item_row(
                                "Workspace hooks",
                                ".meerai/hooks/*",
                                "Unsandboxed shell hooks triggered during agent turns.",
                                d.hooks_trust,
                                hooks_btn,
                            )}
                            {trust_item_row(
                                "Custom YAML tools",
                                ".meerai/tools/*.yml",
                                "Shell-backed tool definitions exposed to workers.",
                                d.tools_trust,
                                tools_btn,
                            )}
                            {trust_item_row(
                                "Telegram bridge",
                                ".meerai/telegram.yml",
                                "Inbound and outbound Telegram bot routing configuration.",
                                d.telegram_trust,
                                telegram_btn,
                            )}
                            {trust_item_row(
                                "Hub blueprint",
                                ".meerai/hub.yml",
                                "Declarative worker/agent blueprint for workspace initialization.",
                                d.hub_yml_trust,
                                bp_btn,
                            )}
                            <div class="hub-confirm-row">
                                <div class="hub-settings-card-title-group">
                                    <div class="hub-settings-card-title">
                                        <strong>"Read-only prompts & skills"</strong>
                                        <span class="hub-badge">"read-only"</span>
                                    </div>
                                    <p class="hub-settings-card-desc">
                                        {format!(
                                            "Agents ({}): {} · Skills ({}): {} — supply prompt text only and can never grant permissions.",
                                            d.agent_definitions.len(),
                                            agents_summary,
                                            d.skills.len(),
                                            skills_summary
                                        )}
                                    </p>
                                </div>
                            </div>
                        </div>
                    </div>
                </>
            }
            .into_any()
        }}
    }
    .into_any();

    let actions = view! {
        {move || {
            let Some((workspace, overview)) = modal_memo.get() else {
                return view! { <span></span> }.into_any();
            };
            let pending_targets: Vec<TrustTargetKind> = overview
                .as_ref()
                .map(|ws| {
                    let d = &ws.discovery;
                    [
                        (matches!(d.crons_trust, TrustState::NeedsTrust), TrustTargetKind::Crons),
                        (matches!(d.mcp_trust, TrustState::NeedsTrust), TrustTargetKind::Mcp),
                        (matches!(d.hooks_trust, TrustState::NeedsTrust), TrustTargetKind::Hooks),
                        (matches!(d.tools_trust, TrustState::NeedsTrust), TrustTargetKind::Tools),
                        (matches!(d.telegram_trust, TrustState::NeedsTrust), TrustTargetKind::Telegram),
                    ]
                    .into_iter()
                    .filter_map(|(pending, kind)| pending.then_some(kind))
                    .collect()
                })
                .unwrap_or_default();
            let has_pending_targets = !pending_targets.is_empty();
            let close_label = if has_pending_targets {
                "Keep untrusted"
            } else {
                "Done"
            };
            view! {
                <>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| store.update(close_hub_trust_review)
                    >
                        {close_label}
                    </button>
                    {has_pending_targets.then(|| view! {
                        <button
                            type="button"
                            class="btn primary"
                            on:click=move |_| {
                                if let Some(transport) = crate::transport::current() {
                                    for kind in pending_targets.iter().copied() {
                                        transport.hub_trust_workspace(TrustWorkspaceRequest {
                                            workspace: workspace.clone(),
                                            kind,
                                        });
                                    }
                                }
                                store.update(close_hub_trust_review);
                            }
                        >
                            "Trust all"
                        </button>
                    })}
                </>
            }
            .into_any()
        }}
    }
    .into_any();

    shell_reactive(title, store, body, actions)
}
