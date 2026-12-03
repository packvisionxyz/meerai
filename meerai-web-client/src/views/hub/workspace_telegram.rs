use leptos::prelude::*;
use meerai_web_protocol::hub::{
    ClearWorkspaceTelegramTokenRequest, SaveWorkspaceTelegramRequest, TestWorkspaceTelegramRequest,
    TrustState, TrustTargetKind, TrustWorkspaceRequest,
};

use crate::store::StoreHandle;

#[component]
pub fn HubWorkspaceTelegramCard(store: StoreHandle) -> impl IntoView {
    let ws_memo =
        Memo::new(move |_| store.with(|s| s.hub.selected_workspace.clone().unwrap_or_default()));
    let status_memo = Memo::new(move |_| {
        store.with(|s| {
            let workspace = s.hub.selected_workspace.as_deref().unwrap_or("");
            s.hub
                .workspace_catalog
                .as_ref()
                .filter(|c| c.workspace == workspace)
                .map(|c| c.telegram.clone())
                .unwrap_or_default()
        })
    });
    let enabled_memo = Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.enabled));
    let chat_id_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.chat_id.text.clone()));
    let allowed_users_memo = Memo::new(move |_| {
        store.with(|s| s.hub.settings.telegram_form.allowed_user_ids.text.clone())
    });
    let token_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.bot_token.text.clone()));
    let token_env_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.token_env.text.clone()));
    let api_base_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.api_base_url.text.clone()));
    let poll_memo = Memo::new(move |_| {
        store.with(|s| s.hub.settings.telegram_form.poll_timeout_secs.text.clone())
    });
    let notify_approvals_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.notify_approvals));
    let notify_permissions_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.notify_permissions));
    let notify_questions_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.notify_questions));
    let notify_failures_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.notify_failures));
    let notify_completions_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.notify_completions));
    let allow_chat_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.allow_chat));
    let busy_memo = Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.busy));
    let testing_memo = Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.testing));
    let form_error_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.error.clone()));
    let test_result_memo =
        Memo::new(move |_| store.with(|s| s.hub.settings.telegram_form.test_result.clone()));

    view! {
        {move || {
            let workspace = ws_memo.get();
            if workspace.is_empty() {
                return view! { <span></span> }.into_any();
            }
            let ws_save = workspace.clone();
            let ws_test = workspace.clone();
            let ws_clear = workspace;

            view! {
                <div class="hub-card hub-settings-card">
                    {move || {
                        let status = status_memo.get();
                        let ws_trust = ws_memo.get();
                        let trust_badge_cls = match status.trust_state {
                            TrustState::Absent => "hub-badge",
                            TrustState::Trusted => "hub-badge ok",
                            TrustState::NeedsTrust => "hub-badge warn",
                        };
                        let trust_badge_text = match status.trust_state {
                            TrustState::Absent => "trust: none",
                            TrustState::Trusted => "trust: trusted",
                            TrustState::NeedsTrust => "trust: needs trust",
                        };
                        let needs_trust = matches!(status.trust_state, TrustState::NeedsTrust);
                        view! {
                            <>
                                <div class="hub-settings-card-head">
                                    <div class="hub-settings-card-title-group">
                                        <div class="hub-settings-card-title">
                                            <h4>"Telegram Bot Bridge"</h4>
                                            <span class={if status.connected { "hub-badge ok" } else { "hub-badge" }}>
                                                {if status.connected {
                                                    "connected"
                                                } else if status.enabled {
                                                    "enabled"
                                                } else if status.configured {
                                                    "disabled"
                                                } else {
                                                    "not configured"
                                                }}
                                            </span>
                                            <span class={trust_badge_cls}>{trust_badge_text}</span>
                                            {status.bot_username.clone().map(|u| view! {
                                                <span class="hub-badge info">{format!("@{u}")}</span>
                                            })}
                                        </div>
                                        <p class="hub-settings-card-desc">
                                            "Outbound-only HTTPS long-polling (getUpdates). Config lives in <workspace>/.meerai/telegram.yml; bot token is stored encrypted in the Hub vault."
                                        </p>
                                    </div>
                                    <div class="hub-settings-card-actions">
                                        {needs_trust.then(|| view! {
                                            <button
                                                type="button"
                                                class="btn small primary"
                                                on:click=move |_| {
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_trust_workspace(TrustWorkspaceRequest {
                                                            workspace: ws_trust.clone(),
                                                            kind: TrustTargetKind::Telegram,
                                                        });
                                                    }
                                                }
                                            >
                                                "Trust Telegram config"
                                            </button>
                                        })}
                                    </div>
                                </div>

                                {status.last_error.map(|err| view! {
                                    <div class="banner error" role="alert">{format!("Bridge error: {err}")}</div>
                                })}
                            </>
                        }
                    }}

                    {move || form_error_memo.get().map(|err| view! {
                        <div class="banner error" role="alert">{err}</div>
                    })}

                    {move || test_result_memo.get().map(|res| view! {
                        <div class="hub-entry">{res}</div>
                    })}

                    <label class="hub-checkbox-label">
                        <input
                            type="checkbox"
                            prop:checked=move || enabled_memo.get()
                            on:change=move |ev| {
                                let checked = event_target_checked(&ev);
                                store.update(|s| {
                                    s.hub.settings.telegram_form.enabled = checked;
                                    s.hub.settings.telegram_form.error = None;
                                    s.hub.settings.telegram_form.test_result = None;
                                });
                            }
                        />
                        <span>"Enable Telegram bot for this workspace"</span>
                    </label>

                    <div class="hub-form-two">
                        <div>
                            <label class="hub-label" for="hub-tg-chat-id">"Chat ID"</label>
                            <input
                                id="hub-tg-chat-id"
                                type="text"
                                class="input"
                                placeholder="Private user ID or group chat ID (-100...)"
                                prop:value=move || chat_id_memo.get()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.chat_id.replace_text(v);
                                        s.hub.settings.telegram_form.error = None;
                                        s.hub.settings.telegram_form.test_result = None;
                                    });
                                }
                            />
                            <span class="hub-field-hint">
                                "Negative chat IDs (groups) require explicit Allowed User IDs."
                            </span>
                        </div>
                        <div>
                            <label class="hub-label" for="hub-tg-users">"Allowed user IDs"</label>
                            <input
                                id="hub-tg-users"
                                type="text"
                                class="input"
                                placeholder="Comma-separated numeric Telegram user IDs"
                                prop:value=move || allowed_users_memo.get()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.allowed_user_ids.replace_text(v);
                                        s.hub.settings.telegram_form.error = None;
                                        s.hub.settings.telegram_form.test_result = None;
                                    });
                                }
                            />
                        </div>
                    </div>

                    <div class="hub-form-two">
                        <div>
                            <label class="hub-label" for="hub-tg-token">"Bot token (vault)"</label>
                            <input
                                id="hub-tg-token"
                                type="password"
                                autocomplete="off"
                                class="input"
                                placeholder=move || if status_memo.get().token_stored {
                                    "Stored in vault — leave blank to keep"
                                } else {
                                    "123456:ABC-DEF... (stored encrypted in SQLite vault)"
                                }
                                prop:value=move || token_memo.get()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.bot_token.replace_text(v);
                                        s.hub.settings.telegram_form.error = None;
                                        s.hub.settings.telegram_form.test_result = None;
                                    });
                                }
                            />
                        </div>
                        <div>
                            <label class="hub-label" for="hub-tg-token-env">"Or environment variable name"</label>
                            <input
                                id="hub-tg-token-env"
                                type="text"
                                class="input"
                                placeholder="e.g. TELEGRAM_BOT_TOKEN"
                                prop:value=move || token_env_memo.get()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.token_env.replace_text(v);
                                        s.hub.settings.telegram_form.error = None;
                                        s.hub.settings.telegram_form.test_result = None;
                                    });
                                }
                            />
                        </div>
                    </div>

                    <div class="hub-form-two">
                        <div>
                            <label class="hub-label" for="hub-tg-base">"API base URL (optional)"</label>
                            <input
                                id="hub-tg-base"
                                type="text"
                                class="input"
                                placeholder="https://api.telegram.org"
                                prop:value=move || api_base_memo.get()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.api_base_url.replace_text(v);
                                        s.hub.settings.telegram_form.error = None;
                                        s.hub.settings.telegram_form.test_result = None;
                                    });
                                }
                            />
                        </div>
                        <div>
                            <label class="hub-label" for="hub-tg-poll">"Poll timeout (seconds)"</label>
                            <input
                                id="hub-tg-poll"
                                type="text"
                                class="input"
                                placeholder="25"
                                prop:value=move || poll_memo.get()
                                on:input=move |ev| {
                                    let v = event_target_value(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.poll_timeout_secs.replace_text(v);
                                        s.hub.settings.telegram_form.error = None;
                                        s.hub.settings.telegram_form.test_result = None;
                                    });
                                }
                            />
                        </div>
                    </div>

                    <div class="hub-picker-title-row">
                        <label class="hub-checkbox-label">
                            <input
                                type="checkbox"
                                prop:checked=move || notify_approvals_memo.get()
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.notify_approvals = v;
                                        s.hub.settings.telegram_form.error = None;
                                    });
                                }
                            />
                            <span>"Approvals"</span>
                        </label>
                        <label class="hub-checkbox-label">
                            <input
                                type="checkbox"
                                prop:checked=move || notify_permissions_memo.get()
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.notify_permissions = v;
                                        s.hub.settings.telegram_form.error = None;
                                    });
                                }
                            />
                            <span>"Permissions"</span>
                        </label>
                        <label class="hub-checkbox-label">
                            <input
                                type="checkbox"
                                prop:checked=move || notify_questions_memo.get()
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.notify_questions = v;
                                        s.hub.settings.telegram_form.error = None;
                                    });
                                }
                            />
                            <span>"Questions"</span>
                        </label>
                        <label class="hub-checkbox-label">
                            <input
                                type="checkbox"
                                prop:checked=move || notify_failures_memo.get()
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.notify_failures = v;
                                        s.hub.settings.telegram_form.error = None;
                                    });
                                }
                            />
                            <span>"Run failures"</span>
                        </label>
                        <label class="hub-checkbox-label">
                            <input
                                type="checkbox"
                                prop:checked=move || notify_completions_memo.get()
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.notify_completions = v;
                                        s.hub.settings.telegram_form.error = None;
                                    });
                                }
                            />
                            <span>"Completions"</span>
                        </label>
                        <label class="hub-checkbox-label">
                            <input
                                type="checkbox"
                                prop:checked=move || allow_chat_memo.get()
                                on:change=move |ev| {
                                    let v = event_target_checked(&ev);
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.allow_chat = v;
                                        s.hub.settings.telegram_form.error = None;
                                    });
                                }
                            />
                            <span>"Allow orchestrator chat"</span>
                        </label>
                    </div>

                    <div class="hub-settings-card-actions">
                        <button
                            type="button"
                            class="btn small primary"
                            prop:disabled=move || busy_memo.get() || testing_memo.get()
                            on:click=move |_| {
                                let snapshot = store.with(|s| s.hub.settings.telegram_form.clone());
                                let chat_raw = snapshot.chat_id.text.trim();
                                let chat_id = if !snapshot.enabled && chat_raw.is_empty() {
                                    0
                                } else {
                                    match chat_raw.parse::<i64>() {
                                        Ok(id) => id,
                                        Err(_) => {
                                            store.update(|s| {
                                                s.hub.settings.telegram_form.error =
                                                    Some("Chat ID must be a valid integer.".to_owned());
                                            });
                                            return;
                                        }
                                    }
                                };
                                if snapshot.enabled && chat_id == 0 {
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.error =
                                            Some("Chat ID must be non-zero when enabled.".to_owned());
                                    });
                                    return;
                                }
                                let mut allowed = Vec::new();
                                for part in snapshot.allowed_user_ids.text.split(',') {
                                    let trimmed = part.trim();
                                    if trimmed.is_empty() {
                                        continue;
                                    }
                                    match trimmed.parse::<i64>() {
                                        Ok(uid) if uid > 0 => allowed.push(uid),
                                        _ => {
                                            store.update(|s| {
                                                s.hub.settings.telegram_form.error = Some(format!(
                                                    "Invalid allowed user ID '{trimmed}'; expected positive integer."
                                                ));
                                            });
                                            return;
                                        }
                                    }
                                }
                                if chat_id < 0 && allowed.is_empty() {
                                    store.update(|s| {
                                        s.hub.settings.telegram_form.error = Some(
                                            "Group chats (negative chat ID) require at least one allowed user ID."
                                                .to_owned(),
                                        );
                                    });
                                    return;
                                }
                                let poll_raw = snapshot.poll_timeout_secs.text.trim();
                                let poll_timeout_secs = if poll_raw.is_empty() {
                                    25
                                } else {
                                    match poll_raw.parse::<u64>() {
                                        Ok(v) if (5..=50).contains(&v) => v,
                                        _ => {
                                            store.update(|s| {
                                                s.hub.settings.telegram_form.error = Some(
                                                    "Poll timeout must be between 5 and 50 seconds."
                                                        .to_owned(),
                                                );
                                            });
                                            return;
                                        }
                                    }
                                };
                                let bot_token = Some(snapshot.bot_token.text.trim().to_owned())
                                    .filter(|v| !v.is_empty());
                                let token_env = Some(snapshot.token_env.text.trim().to_owned())
                                    .filter(|v| !v.is_empty());
                                let api_base_url =
                                    Some(snapshot.api_base_url.text.trim().to_owned())
                                        .filter(|v| !v.is_empty());
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_save_workspace_telegram(
                                        SaveWorkspaceTelegramRequest {
                                            workspace: ws_save.clone(),
                                            enabled: snapshot.enabled,
                                            chat_id,
                                            allowed_user_ids: allowed,
                                            bot_token,
                                            token_env,
                                            api_base_url,
                                            notify_approvals: snapshot.notify_approvals,
                                            notify_permissions: snapshot.notify_permissions,
                                            notify_questions: snapshot.notify_questions,
                                            notify_failures: snapshot.notify_failures,
                                            notify_completions: snapshot.notify_completions,
                                            allow_chat: snapshot.allow_chat,
                                            poll_timeout_secs,
                                        },
                                    );
                                }
                            }
                        >
                            {move || if busy_memo.get() { "Saving..." } else { "Save Telegram config" }}
                        </button>
                        <button
                            type="button"
                            class="btn small"
                            prop:disabled=move || {
                                let status = status_memo.get();
                                testing_memo.get()
                                    || busy_memo.get()
                                    || !status.configured
                                    || status.trust_state != TrustState::Trusted
                            }
                            on:click=move |_| {
                                if let Some(transport) = crate::transport::current() {
                                    transport.hub_test_workspace_telegram(
                                        TestWorkspaceTelegramRequest {
                                            workspace: ws_test.clone(),
                                        },
                                    );
                                }
                            }
                        >
                            {move || if testing_memo.get() { "Testing..." } else { "Test connection" }}
                        </button>
                        {move || status_memo.get().token_stored.then(|| {
                            let ws_clear_btn = ws_clear.clone();
                            view! {
                                <button
                                    type="button"
                                    class="btn small danger"
                                    prop:disabled=move || busy_memo.get() || testing_memo.get()
                                    on:click=move |_| {
                                        if let Some(transport) = crate::transport::current() {
                                            transport.hub_clear_workspace_telegram_token(
                                                ClearWorkspaceTelegramTokenRequest {
                                                    workspace: ws_clear_btn.clone(),
                                                },
                                            );
                                        }
                                    }
                                >
                                    "Clear stored token"
                                </button>
                            }
                        })}
                    </div>
                </div>
            }
            .into_any()
        }}
    }
}
