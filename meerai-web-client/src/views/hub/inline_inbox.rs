use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;

use crate::store::StoreHandle;

use super::inbox::render_inbox_item;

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
