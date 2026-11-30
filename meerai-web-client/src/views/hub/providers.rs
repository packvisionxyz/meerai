use leptos::prelude::*;
use meerai_web_protocol::AuthKindDto;

use crate::state::select_hub_provider;
use crate::store::{StoreHandle, copy_text};

#[component]
pub fn HubProvidersView(store: StoreHandle) -> impl IntoView {
    let prov_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.providers.clone(),
                s.hub.provider_form.selected_provider_id.clone(),
                s.hub.provider_form.chatgpt_attempt.clone(),
                s.hub.provider_form.vault_reset_open,
            )
        })
    });

    view! {
        <div class="hub-section">
            <div class="hub-section-head">
                <div>
                    <h3>"Hub Providers"</h3>
                    <p class="hub-muted">
                        "Credentials and endpoints below live in the isolated Hub vault and Hub config, separate from Agent mode."
                    </p>
                </div>
                <button
                    type="button"
                    class="btn small"
                    on:click=move |_| {
                        if let Some(transport) = crate::transport::current() {
                            transport.hub_fetch_providers();
                        }
                    }
                >
                    "Refresh"
                </button>
            </div>

            {move || {
                let (providers_opt, selected_id, oauth_attempt, reset_open) = prov_memo.get();
                let Some(providers) = providers_opt else {
                    return view! { <div class="hub-empty">"Loading Hub providers…"</div> }.into_any();
                };
                let current_provider = selected_id
                    .as_ref()
                    .and_then(|id| providers.providers.iter().find(|p| &p.id == id))
                    .cloned()
                    .or_else(|| providers.providers.first().cloned());

                view! {
                    <>
                        <div class="hub-provider-layout">
                            <div class="hub-provider-list">
                                {providers.providers.iter().map(|p| {
                                    let pid = p.id.clone();
                                    let click_pid = p.id.clone();
                                    let is_sel = current_provider.as_ref().is_some_and(|c| c.id == pid);
                                    view! {
                                        <button
                                            type="button"
                                            class="hub-ws-item"
                                            class:active=is_sel
                                            on:click=move |_| store.update(|s| select_hub_provider(s, &click_pid))
                                        >
                                            <div class="hub-ws-title">{p.display_name.clone()}</div>
                                            <div class="hub-ws-meta">
                                                <span class="hub-badge" class:ok=p.configured>{p.status_badge.clone()}</span>
                                                <span class="hub-muted">{p.adapter.clone()}</span>
                                            </div>
                                        </button>
                                    }
                                }).collect_view()}
                            </div>

                            {current_provider.map(|p| {
                                let pid_key = p.id.clone();
                                let pid_del = p.id.clone();
                                let pid_url = p.id.clone();
                                let pid_clear_url = p.id.clone();
                                let pid_oauth = p.id.clone();
                                let api_key_val = store.with(|s| s.hub.provider_form.api_key.text.clone());
                                let base_url_val = store.with(|s| s.hub.provider_form.base_url.text.clone());
                                let paste_val = store.with(|s| s.hub.provider_form.chatgpt_paste.text.clone());
                                let supports_oauth = matches!(p.auth_kind, AuthKindDto::OAuth | AuthKindDto::Either);
                                let attempt_for_this = oauth_attempt.as_ref().filter(|a| a.provider_id == p.id).cloned();

                                view! {
                                    <div class="hub-card hub-form-grid">
                                        <div class="hub-card-head">
                                            <div>
                                                <strong>{p.display_name}</strong>
                                                <span class="hub-badge" class:ok=p.configured>{p.status_badge}</span>
                                            </div>
                                            {p.default_model.map(|m| view! { <span class="hub-muted">{format!("default: {m}")}</span> })}
                                        </div>
                                        {(!p.env_vars.is_empty()).then(|| view! {
                                            <div class="hub-muted">{format!("Env vars: {}", p.env_vars.join(", "))}</div>
                                        })}

                                        <label class="hub-label">"API Key"</label>
                                        <div class="hub-inline-row">
                                            <input
                                                type="password"
                                                class="input"
                                                placeholder="Enter API key for Hub vault"
                                                prop:value=api_key_val
                                                on:input=move |ev| {
                                                    let v = event_target_value(&ev);
                                                    store.update(|s| s.hub.provider_form.api_key.replace_text(v));
                                                }
                                            />
                                            <button
                                                type="button"
                                                class="btn small primary"
                                                on:click=move |_| {
                                                    let key = store.with(|s| s.hub.provider_form.api_key.text.trim().to_owned());
                                                    if !key.is_empty() && let Some(transport) = crate::transport::current() {
                                                        transport.hub_set_api_key(pid_key.clone(), key);
                                                    }
                                                }
                                            >
                                                "Save key"
                                            </button>
                                            <button
                                                type="button"
                                                class="btn small danger"
                                                on:click=move |_| {
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_delete_credential(pid_del.clone());
                                                    }
                                                }
                                            >
                                                "Remove"
                                            </button>
                                        </div>

                                        <label class="hub-label">"Base URL override"</label>
                                        <div class="hub-inline-row">
                                            <input
                                                type="text"
                                                class="input"
                                                placeholder="Optional custom endpoint URL"
                                                prop:value=base_url_val
                                                on:input=move |ev| {
                                                    let v = event_target_value(&ev);
                                                    store.update(|s| s.hub.provider_form.base_url.replace_text(v));
                                                }
                                            />
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| {
                                                    let url = store.with(|s| {
                                                        let u = s.hub.provider_form.base_url.text.trim().to_owned();
                                                        (!u.is_empty()).then_some(u)
                                                    });
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_set_base_url(pid_url.clone(), url);
                                                    }
                                                }
                                            >
                                                "Save URL"
                                            </button>
                                            <button
                                                type="button"
                                                class="btn small"
                                                on:click=move |_| {
                                                    store.update(|s| s.hub.provider_form.base_url.replace_text(String::new()));
                                                    if let Some(transport) = crate::transport::current() {
                                                        transport.hub_set_base_url(pid_clear_url.clone(), None);
                                                    }
                                                }
                                            >
                                                "Clear"
                                            </button>
                                        </div>

                                        {supports_oauth.then(|| view! {
                                            <div class="hub-oauth-box">
                                                <button
                                                    type="button"
                                                    class="btn small"
                                                    on:click=move |_| {
                                                        if let Some(transport) = crate::transport::current() {
                                                            transport.hub_start_chatgpt_login(pid_oauth.clone());
                                                        }
                                                    }
                                                >
                                                    "Sign in via browser OAuth"
                                                </button>
                                                {attempt_for_this.map(|attempt| {
                                                    let url_copy = attempt.url.clone();
                                                    let p_paste = attempt.provider_id.clone();
                                                    let a_paste = attempt.attempt_id.clone();
                                                    let p_cancel = attempt.provider_id.clone();
                                                    let a_cancel = attempt.attempt_id.clone();
                                                    view! {
                                                        <div class="hub-form-grid">
                                                            <div class="hub-inline-row">
                                                                <code class="hub-muted">{attempt.url}</code>
                                                                <button
                                                                    type="button"
                                                                    class="btn small"
                                                                    on:click=move |_| copy_text(url_copy.clone())
                                                                >
                                                                    "Copy URL"
                                                                </button>
                                                            </div>
                                                            <div class="hub-inline-row">
                                                                <input
                                                                    type="text"
                                                                    class="input"
                                                                    placeholder="Paste redirect URL or code..."
                                                                    prop:value=paste_val.clone()
                                                                    on:input=move |ev| {
                                                                        let v = event_target_value(&ev);
                                                                        store.update(|s| s.hub.provider_form.chatgpt_paste.replace_text(v));
                                                                    }
                                                                />
                                                                <button
                                                                    type="button"
                                                                    class="btn small primary"
                                                                    on:click=move |_| {
                                                                        let input = store.with(|s| s.hub.provider_form.chatgpt_paste.text.trim().to_owned());
                                                                        if !input.is_empty() && let Some(transport) = crate::transport::current() {
                                                                            transport.hub_paste_chatgpt_login(p_paste.clone(), a_paste.clone(), input);
                                                                        }
                                                                    }
                                                                >
                                                                    "Submit"
                                                                </button>
                                                                <button
                                                                    type="button"
                                                                    class="btn small"
                                                                    on:click=move |_| {
                                                                        if let Some(transport) = crate::transport::current() {
                                                                            transport.hub_cancel_chatgpt_login(p_cancel.clone(), a_cancel.clone());
                                                                        }
                                                                    }
                                                                >
                                                                    "Cancel"
                                                                </button>
                                                            </div>
                                                        </div>
                                                    }
                                                })}
                                            </div>
                                        })}
                                    </div>
                                }
                            })}
                        </div>

                        <div class="hub-card">
                            <div class="hub-card-head">
                                <div>
                                    <strong>"Hub Vault Recovery"</strong>
                                    <p class="hub-muted">"Erases saved credentials in the Hub vault only; Agent vault is untouched."</p>
                                </div>
                                <button
                                    type="button"
                                    class="btn small danger"
                                    on:click=move |_| store.update(|s| {
                                        s.hub.provider_form.vault_reset_open = !s.hub.provider_form.vault_reset_open;
                                    })
                                >
                                    "Reset Hub vault"
                                </button>
                            </div>
                            {reset_open.then(|| {
                                let confirm_val = store.with(|s| s.hub.provider_form.vault_reset_confirm.text.clone());
                                let can_confirm = confirm_val.trim() == "RESET";
                                view! {
                                    <div class="hub-inline-row">
                                        <input
                                            type="text"
                                            class="input"
                                            placeholder="Type RESET to confirm"
                                            prop:value=confirm_val
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                store.update(|s| s.hub.provider_form.vault_reset_confirm.replace_text(v));
                                            }
                                        />
                                        <button
                                            type="button"
                                            class="btn small danger"
                                            disabled=!can_confirm
                                            on:click=move |_| {
                                                if let Some(transport) = crate::transport::current() {
                                                    transport.hub_reset_vault();
                                                }
                                            }
                                        >
                                            "Confirm Hub vault reset"
                                        </button>
                                    </div>
                                }
                            })}
                        </div>
                    </>
                }.into_any()
            }}
        </div>
    }
}
