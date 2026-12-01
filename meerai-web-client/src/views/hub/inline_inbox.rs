use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;
use meerai_web_protocol::hub::{
    DecideApprovalRequest, HubApprovalDecision, HubGrantScope, InboxItemDto, InboxItemKind,
};

use crate::store::StoreHandle;

pub(crate) fn inbox_cards(store: StoreHandle, session_id: Option<String>) -> AnyView {
    let Some(sid) = session_id else {
        return view! { <span></span> }.into_any();
    };
    let items: Vec<InboxItemDto> = store.with(|s| {
        s.hub
            .inbox
            .iter()
            .filter(|i| i.session_id == sid)
            .cloned()
            .collect()
    });
    if items.is_empty() {
        return view! { <span></span> }.into_any();
    }
    let cards: Vec<AnyView> = items.into_iter().map(render_card).collect();
    AnyView::from(Fragment::new(cards))
}

fn render_card(item: InboxItemDto) -> AnyView {
    let is_approval = item.kind == InboxItemKind::Approval;
    let (title, detail) = item
        .preview
        .as_ref()
        .map(|p| (p.title.clone(), p.detail.clone()))
        .unwrap_or_default();
    let prompt = item
        .questions
        .as_ref()
        .and_then(|q| q.first().map(|first| first.question.clone()))
        .unwrap_or_default();
    let body = if detail.is_empty() { prompt } else { detail };
    let kind_label = if is_approval { "approval" } else { "question" };
    let sid_once = item.session_id.clone();
    let rid_once = item.request_id.clone();
    let sid_all = item.session_id.clone();
    let rid_all = item.request_id.clone();
    let sid_no = item.session_id.clone();
    let rid_no = item.request_id.clone();
    view! {
        <article class="hub-card hub-approval-card">
            <div class="hub-card-head">
                <div class="hub-approval-who">
                    <strong>{item.agent_name.clone()}</strong>
                    <span class="hub-badge warn">{kind_label}</span>
                </div>
            </div>
            <div class="hub-card-title">{title}</div>
            {(!body.is_empty()).then(|| view! { <pre class="hub-pre">{body.clone()}</pre> })}
            {is_approval.then(|| {
                view! {
                    <div class="hub-card-actions">
                        <button
                            type="button"
                            class="btn small primary"
                            on:click=move |_| send(&sid_once, &rid_once, HubApprovalDecision::Accept, Some(HubGrantScope::Turn))
                        >
                            "Allow once"
                        </button>
                        <button
                            type="button"
                            class="btn small"
                            on:click=move |_| send(&sid_all, &rid_all, HubApprovalDecision::Accept, Some(HubGrantScope::Session))
                        >
                            "Allow session"
                        </button>
                        <button
                            type="button"
                            class="btn small danger"
                            on:click=move |_| send(&sid_no, &rid_no, HubApprovalDecision::Decline, None)
                        >
                            "Decline"
                        </button>
                    </div>
                }
            })}
        </article>
    }
    .into_any()
}

fn send(
    session_id: &str,
    request_id: &str,
    decision: HubApprovalDecision,
    scope: Option<HubGrantScope>,
) {
    if let Some(transport) = crate::transport::current() {
        transport.hub_decide_approval(
            session_id.to_owned(),
            request_id.to_owned(),
            DecideApprovalRequest {
                decision,
                scope,
                rerun: false,
                prompt: None,
            },
        );
    }
}
