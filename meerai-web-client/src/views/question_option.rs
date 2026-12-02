use leptos::ev::MouseEvent;
use leptos::prelude::*;

pub(super) fn question_option(
    label: String,
    description: Option<String>,
    multiple: bool,
    selected: bool,
    focused: bool,
    action: impl FnMut(MouseEvent) + 'static,
) -> impl IntoView {
    let indicator = match (multiple, selected) {
        (true, true) => "pick-indicator checkbox checked",
        (true, false) => "pick-indicator checkbox",
        (false, true) => "pick-indicator radio checked",
        (false, false) => "pick-indicator radio",
    };
    view! {
        <button type="button" class="pick-row" class:active=selected class:focused=focused
            aria-pressed=selected.to_string() on:click=action>
            <span class=indicator aria-hidden="true"></span>
            <span class="pick-title">{label}</span>
            {description.map(|text| view! { <span class="pick-meta">{text}</span> })}
        </button>
    }
}
