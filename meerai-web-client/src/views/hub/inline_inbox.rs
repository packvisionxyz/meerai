use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;

use crate::state::{
    hub_workspace_env_requests, hub_workspace_pending_requests, hub_workspace_permission_requests,
};
use crate::store::StoreHandle;

use super::inbox::{render_env_request, render_inbox_item, render_permission_request};

pub(crate) fn inbox_cards(store: StoreHandle, session_id: Option<String>) -> AnyView {
    let items = store.with(|s| {
        s.hub
            .inbox
            .iter()
            .filter(|item| Some(item.session_id.as_str()) == session_id.as_deref())
            .cloned()
            .collect::<Vec<_>>()
    });
    items
        .into_iter()
        .map(|item| render_inbox_item(store, item))
        .collect_view()
        .into_any()
}

#[component]
pub fn HubChatRequestsPanel(store: StoreHandle) -> impl IntoView {
    let requests_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                hub_workspace_pending_requests(&s.hub),
                hub_workspace_permission_requests(&s.hub),
                hub_workspace_env_requests(&s.hub),
            )
        })
    });

    view! {
        <aside class="hub-chat-requests" aria-label="Pending requests and permission requests">
            {move || {
                let (pending, perms, envs) = requests_memo.get();
                let total = pending.len() + perms.len() + envs.len();
                view! {
                    <>
                        <div class="hub-chat-requests-head">
                            <h3>"Requests"</h3>
                            {(total > 0).then(|| view! {
                                <span class="hub-badge warn">{total}</span>
                            })}
                        </div>

                        <section class="hub-chat-requests-section">
                            <div class="hub-chat-requests-subhead">
                                <h4>{format!("Pending requests ({})", pending.len())}</h4>
                            </div>
                            {if pending.is_empty() {
                                view! {
                                    <p class="hub-muted hub-requests-empty">
                                        "No pending approvals or questions."
                                    </p>
                                }.into_any()
                            } else {
                                view! {
                                    <div class="hub-chat-requests-list">
                                        {pending
                                            .into_iter()
                                            .map(|item| render_inbox_item(store, item))
                                            .collect_view()}
                                    </div>
                                }.into_any()
                            }}
                        </section>

                        <section class="hub-chat-requests-section">
                            <div class="hub-chat-requests-subhead">
                                <h4>{format!("Env requests ({})", envs.len())}</h4>
                            </div>
                            {if envs.is_empty() {
                                view! {
                                    <p class="hub-muted hub-requests-empty">
                                        "No pending env value or access requests."
                                    </p>
                                }.into_any()
                            } else {
                                view! {
                                    <div class="hub-chat-requests-list">
                                        {envs
                                            .into_iter()
                                            .map(|req| render_env_request(store, req))
                                            .collect_view()}
                                    </div>
                                }.into_any()
                            }}
                        </section>

                        <section class="hub-chat-requests-section">
                            <div class="hub-chat-requests-subhead">
                                <h4>{format!("Permission requests ({})", perms.len())}</h4>
                            </div>
                            {if perms.is_empty() {
                                view! {
                                    <p class="hub-muted hub-requests-empty">
                                        "No pending worker permission requests."
                                    </p>
                                }.into_any()
                            } else {
                                view! {
                                    <div class="hub-chat-requests-list">
                                        {perms
                                            .into_iter()
                                            .map(|req| render_permission_request(store, req))
                                            .collect_view()}
                                    </div>
                                }.into_any()
                            }}
                        </section>
                    </>
                }
            }}
        </aside>
    }
}
