use leptos::prelude::*;
use meerai_web_protocol::AuthKindDto;

use crate::state::ActiveModal;
use crate::store::StoreHandle;

use super::super::modals::modal_shell;
use super::super::provider_fields as fields;

#[component]
pub fn HubCredentialModal(store: StoreHandle) -> impl IntoView {
    let form_memo = Memo::new(move |_| {
        store.with(|s| match &s.modal {
            Some(ActiveModal::HubCredential(form)) => Some(form.clone()),
            _ => None,
        })
    });

    let title = form_memo
        .get_untracked()
        .map(|form| {
            if form.provider.configured {
                format!("Configure {}", form.provider.display_name)
            } else {
                format!("Connect {}", form.provider.display_name)
            }
        })
        .unwrap_or_else(|| "Hub provider".to_owned());

    let initial_key = form_memo
        .get_untracked()
        .map(|f| f.api_key.text)
        .unwrap_or_default();
    let initial_base = form_memo
        .get_untracked()
        .map(|f| f.base_url.text)
        .unwrap_or_default();

    let body = view! {
        {move || {
            let Some(form) = form_memo.get() else {
                return view! { <span></span> }.into_any();
            };
            let provider = form.provider;
            let needs_key = provider.auth_kind != AuthKindDto::None;
            let key_placeholder = if provider.configured {
                "Leave blank to keep existing credential"
            } else {
                "sk-…"
            };
            let env_hint = (!provider.env_vars.is_empty()).then(|| {
                format!(
                    "Stored in the encrypted Hub vault. Alternatively set {} in the Hub environment.",
                    provider.env_vars.join(" or ")
                )
            });
            let supports_oauth = matches!(
                provider.auth_kind,
                AuthKindDto::OAuth | AuthKindDto::Either
            );
            view! {
                <div class="modal-form">
                    <div class="kv">
                        <span>"Provider"</span>
                        <strong>{format!("{} ({})", provider.display_name, provider.id)}</strong>
                    </div>
                    <div class="kv">
                        <span>"Status"</span>
                        <span class=format!("badge {}", if provider.configured { "ok" } else { "muted" })>
                            {provider.status_badge.clone()}
                        </span>
                    </div>
                    <div class="hint">
                        "This credential lives in the Hub vault and never reaches the Agent vault."
                    </div>
                    {needs_key.then(|| view! {
                        <label class="field">
                            <span class="field-label">"API key"</span>
                            {fields::input("API key", "password", key_placeholder, initial_key.clone(), move |value| {
                                store.update(|s| {
                                    if let Some(ActiveModal::HubCredential(form)) = &mut s.modal {
                                        form.api_key.replace_text(value);
                                    }
                                });
                            })}
                            {env_hint.map(|hint| view! { <span class="hint">{hint}</span> }.into_any())}
                        </label>
                    }.into_any())}
                    <label class="field">
                        <span class="field-label">"Base URL (optional)"</span>
                        {fields::input("Base URL", "text", "Provider default (e.g. https://api.example.com/v1)", initial_base.clone(), move |value| {
                            store.update(|s| {
                                if let Some(ActiveModal::HubCredential(form)) = &mut s.modal {
                                    form.base_url.replace_text(value);
                                }
                            });
                        })}
                        <span class="hint">"Leave blank to use the provider's default endpoint."</span>
                    </label>
                    {supports_oauth.then(|| view! {
                        <div class="hub-inline-row">
                            <button
                                class="btn"
                                on:click=move |_| {
                                    if let Some(form) = form_memo.get_untracked()
                                        && let Some(transport) = crate::transport::current()
                                    {
                                        transport.hub_start_chatgpt_login(form.provider.id.clone());
                                    }
                                }
                            >
                                "Sign in via browser OAuth"
                            </button>
                        </div>
                    })}
                </div>
            }
            .into_any()
        }}
    }
    .into_any();

    let actions = view! {
        {move || {
            let Some(form) = form_memo.get() else {
                return view! { <span></span> }.into_any();
            };
            let provider = form.provider;
            let removable = provider.configured;
            let save_id = provider.id.clone();
            let remove_id = provider.id.clone();
            view! {
                <>
                    {removable.then(|| {
                        let id = remove_id.clone();
                        view! {
                            <button
                                class="btn danger"
                                on:click=move |_| {
                                    if let Some(transport) = crate::transport::current() {
                                        transport.hub_delete_credential(id.clone());
                                    }
                                    store.update(|s| s.modal = None);
                                }
                            >"Remove saved key"</button>
                        }
                    })}
                    <button class="btn" on:click=move |_| store.update(|s| s.modal = None)>"Cancel"</button>
                    <button
                        class="btn primary"
                        on:click=move |_| {
                            let (key, base) = store.with(|s| match &s.modal {
                                Some(ActiveModal::HubCredential(form)) => (
                                    form.api_key.text.trim().to_owned(),
                                    form.base_url.text.trim().to_owned(),
                                ),
                                _ => (String::new(), String::new()),
                            });
                            if let Some(transport) = crate::transport::current() {
                                if !key.is_empty() {
                                    transport.hub_set_api_key(save_id.clone(), key);
                                }
                                let base = (!base.is_empty()).then_some(base);
                                transport.hub_set_base_url(save_id.clone(), base);
                            }
                            store.update(|s| s.modal = None);
                        }
                    >"Save"</button>
                </>
            }
            .into_any()
        }}
    }
    .into_any();

    modal_shell(&title, store, body, actions)
}
