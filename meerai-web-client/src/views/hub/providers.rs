use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::{AuthKindDto, ProviderItemDto};

use crate::state::{open_hub_provider_credential, select_hub_provider};
use crate::store::StoreHandle;

#[component]
pub fn HubProvidersView(store: StoreHandle) -> impl IntoView {
    let filter = RwSignal::new(String::new());
    let list_memo = Memo::new(move |_| {
        store.with(|s| {
            let providers = s.hub.providers.as_ref().map(|p| p.providers.clone());
            let active =
                (!s.hub.session.provider.is_empty()).then(|| s.hub.session.provider.clone());
            (providers, active)
        })
    });
    let model_memo = Memo::new(move |_| {
        store.with(|s| {
            let provider = s.hub.session.provider.clone();
            let badge = s.hub.providers.as_ref().and_then(|resp| {
                resp.providers
                    .iter()
                    .find(|p| p.id == provider)
                    .map(|p| (p.status_badge.clone(), p.configured))
            });
            let default_provider = s
                .hub
                .providers
                .as_ref()
                .and_then(|p| p.default_provider.clone());
            (
                provider,
                s.hub.session.model.clone(),
                s.hub.session.session_id.is_some(),
                badge,
                default_provider,
            )
        })
    });
    let reset_open_memo = Memo::new(move |_| store.with(|s| s.hub.provider_form.vault_reset_open));

    view! {
        <div class="settings-section">
            <h3>"Active model"</h3>
            {move || {
                let (provider, model, has_thread, active_badge, default_provider) = model_memo.get();
                let label = if provider.is_empty() && model.is_empty() {
                    "No model selected".to_owned()
                } else {
                    format!("{provider}/{model}")
                };
                view! {
                    <div class="settings-summary-card">
                        <div class="settings-summary-main">
                            <div class="settings-summary-title">
                                <strong>{label}</strong>
                                {active_badge.map(|(badge, configured)| view! {
                                    <span class=format!("badge {}", if configured { "ok" } else { "warn" })>
                                        {badge}
                                    </span>
                                })}
                            </div>
                            <div class="hint">
                                {if has_thread {
                                    "Model for the open Hub thread. Changes apply to the next run."
                                } else {
                                    "Open a Hub thread to change the model."
                                }}
                                {default_provider.map(|dp| format!(" · Host default provider: {dp}")).unwrap_or_default()}
                            </div>
                        </div>
                        <button
                            class="btn primary"
                            disabled=!has_thread
                            on:click=move |_| store.update(crate::state::open_hub_model_input)
                        >
                            "Choose model…"
                        </button>
                    </div>
                }
                .into_any()
            }}

            <div class="settings-section-head">
                <h3>"Providers"</h3>
                <button
                    type="button"
                    class="btn tiny"
                    title="Copy API keys and OAuth credentials from the Agent vault without overwriting keys already saved in Hub"
                    on:click=move |_| {
                        if let Some(transport) = crate::transport::current() {
                            transport.hub_copy_providers_from_agent();
                        }
                    }
                >
                    "Copy keys from Agent vault"
                </button>
            </div>
            <p class="hint">
                "Connect API keys, ChatGPT plan sign-in, or custom Base URLs. Credentials stay in the isolated Hub vault, separate from Agent mode."
            </p>
            <input
                class="input settings-filter-input"
                placeholder="Filter providers (name, id, status)…"
                prop:value=move || filter.get()
                on:input=move |ev| filter.set(event_target_value(&ev))
            />
            {move || {
                let (providers, active) = list_memo.get();
                let Some(providers) = providers else {
                    return view! { <div class="hint">"Loading Hub providers…"</div> }.into_any();
                };
                let query = filter.get().trim().to_ascii_lowercase();
                let filtered = if query.is_empty() {
                    providers
                } else {
                    providers
                        .into_iter()
                        .filter(|p| {
                            p.id.to_ascii_lowercase().contains(&query)
                                || p.display_name.to_ascii_lowercase().contains(&query)
                                || p.adapter.to_ascii_lowercase().contains(&query)
                                || p.status_badge.to_ascii_lowercase().contains(&query)
                        })
                        .collect()
                };
                if filtered.is_empty() {
                    return view! { <div class="hint">"No providers match this filter."</div> }.into_any();
                }
                let (configured, available): (Vec<_>, Vec<_>) =
                    filtered.into_iter().partition(|p| p.configured);
                view! {
                    <>
                        {hub_group(store, configured, active.clone(), "Configured")}
                        {hub_group(store, available, active, "Available")}
                    </>
                }
                .into_any()
            }}

            <h3>"Vault recovery"</h3>
            <p class="hint">
                "Erases saved credentials in the Hub vault only. The Agent vault is untouched."
            </p>
            <div class="settings-list">
                <div class="settings-row">
                    <div class="settings-field-label">
                        <span>"Reset Hub vault"</span>
                        <span class="settings-field-help">"Clears all Hub API keys, OAuth tokens, and webhook secrets."</span>
                    </div>
                    <button
                        type="button"
                        class="btn small danger"
                        on:click=move |_| store.update(|s| {
                            s.hub.provider_form.vault_reset_open = !s.hub.provider_form.vault_reset_open;
                        })
                    >
                        {move || if reset_open_memo.get() { "Cancel" } else { "Reset Hub vault" }}
                    </button>
                </div>
            </div>
            {move || {
                reset_open_memo.get().then(|| {
                    let confirm = store.with(|s| s.hub.provider_form.vault_reset_confirm.text.clone());
                    let can_confirm = confirm.trim() == "RESET";
                    view! {
                        <div class="hub-inline-add settings-vault-confirm">
                            <input
                                type="text"
                                class="input"
                                placeholder="Type RESET to confirm"
                                prop:value=confirm
                                on:input=move |ev| {
                                    let value = event_target_value(&ev);
                                    store.update(|s| s.hub.provider_form.vault_reset_confirm.replace_text(value));
                                }
                            />
                            <button
                                type="button"
                                class="btn small"
                                on:click=move |_| store.update(|s| s.hub.provider_form.vault_reset_open = false)
                            >
                                "Cancel"
                            </button>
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
                                "Confirm reset"
                            </button>
                        </div>
                    }
                })
            }}
        </div>
    }
}

fn hub_group(
    store: StoreHandle,
    providers: Vec<ProviderItemDto>,
    active: Option<String>,
    title: &'static str,
) -> AnyView {
    if providers.is_empty() {
        return view! { <span></span> }.into_any();
    }
    let rows = providers
        .into_iter()
        .map(|p| hub_provider_row(store, p, active.as_deref()))
        .collect::<Vec<_>>();
    view! {
        <div class="settings-group-title">{title}</div>
        {AnyView::from(Fragment::new(rows))}
    }
    .into_any()
}

fn hub_provider_row(
    store: StoreHandle,
    provider: ProviderItemDto,
    active: Option<&str>,
) -> AnyView {
    let is_active = active == Some(provider.id.as_str());
    let model_id = provider.id.clone();
    let cred_provider = provider.clone();
    let action_label = if !provider.configured {
        "Connect"
    } else if provider.auth_kind == AuthKindDto::None {
        "Base URL"
    } else {
        "Manage"
    };
    let mut meta_parts = vec![provider.id.clone(), provider.adapter.clone()];
    if let Some(url) = &provider.base_url
        && !url.is_empty()
    {
        meta_parts.push(url.clone());
    }
    if let Some(model) = &provider.default_model
        && !model.is_empty()
    {
        meta_parts.push(format!("default: {model}"));
    }
    if !provider.configured && !provider.env_vars.is_empty() {
        meta_parts.push(format!("env: {}", provider.env_vars.join(" / ")));
    }
    view! {
        <div class="settings-row settings-provider-row">
            <div class="settings-provider-info">
                <div class="settings-provider-head">
                    <strong>{provider.display_name.clone()}</strong>
                    {is_active.then(|| view! { <span class="badge ok">"active"</span> }.into_any())}
                    {provider.is_custom.then(|| view! { <span class="badge">"custom"</span> }.into_any())}
                    <span class=format!("badge {}", if provider.configured { "ok" } else { "muted" })>
                        {provider.status_badge.clone()}
                    </span>
                </div>
                <div class="hint">{meta_parts.join(" · ")}</div>
            </div>
            <div class="settings-provider-actions">
                <button
                    class="btn tiny"
                    disabled=!provider.configured
                    title="Browse or set Hub models for this provider"
                    on:click=move |_| {
                        let id = model_id.clone();
                        store.update(|s| select_hub_provider(s, &id));
                        store.update(crate::state::open_hub_model_input);
                    }
                >"Models"</button>
                <button
                    class="btn tiny"
                    on:click=move |_| {
                        let provider = cred_provider.clone();
                        store.update(|s| open_hub_provider_credential(s, &provider));
                    }
                >{action_label}</button>
            </div>
        </div>
    }
    .into_any()
}
