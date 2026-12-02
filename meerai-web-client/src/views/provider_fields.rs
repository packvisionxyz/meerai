use leptos::prelude::*;

use crate::store::{StoreHandle, copy_text};

pub(super) fn input(
    label: &'static str,
    kind: &'static str,
    placeholder: &'static str,
    value: String,
    mut on_input: impl FnMut(String) + 'static,
) -> impl IntoView {
    view! {
        <input class="input" type=kind aria-label=label placeholder=placeholder prop:value=value
            on:input=move |ev| on_input(event_target_value(&ev)) />
    }
}

pub(super) fn oauth_links(store: StoreHandle, url: String) -> impl IntoView {
    let copy_url = url.clone();
    view! {
        <code class="url-box">{url.clone()}</code>
        <div class="oauth-links">
            <a class="btn primary" href=url target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer">"Open sign-in page"</a>
            <button type="button" class="btn" on:click=move |_| {
                copy_text(copy_url.clone());
                store.update(|s| crate::state::set_status_notice(s, "Copied sign-in URL"));
            }>"Copy URL"</button>
        </div>
    }
}
