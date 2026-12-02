use leptos::ev::MouseEvent;
use leptos::prelude::*;

use super::icons::IconSend;

pub(super) fn tool(
    label: impl Into<String>,
    title: impl Into<String>,
    class: impl Into<String>,
    disabled: bool,
    action: impl FnMut(MouseEvent) + 'static,
) -> impl IntoView {
    view! {
        <button type="button" class=class.into() title=title.into() disabled=disabled on:click=action>
            <span class="composer-tool-text">{label.into()}</span>
        </button>
    }
}

pub(super) fn stop(
    label: impl Into<String>,
    title: &'static str,
    waiting: bool,
    action: impl FnMut(MouseEvent) + 'static,
) -> impl IntoView {
    view! {
        <button type="button" class="composer-status" class:waiting=waiting
            title=title aria-label=title on:click=action>
            <span class="working-dots" class:waiting=waiting aria-hidden="true">
                <span></span><span></span><span></span>
            </span>
            <span class="composer-status-text">{label.into()}</span>
        </button>
    }
}

pub(super) fn submit(ready: bool, queue: bool) -> impl IntoView {
    view! {
        <button type="submit" class="composer-action send" class:queue=queue disabled=!ready
            title=if queue { "Queue prompt (Enter)" } else { "Send message (Enter)" }
            aria-label=if queue { "Queue prompt" } else { "Send message" }>
            {queue.then(|| view! { <span class="action-label">"Queue"</span> })}
            <IconSend />
        </button>
    }
}

pub(super) fn hints(agent: bool) -> impl IntoView {
    view! {
        <div class="composer-hint">
            <kbd>"/"</kbd>" commands"
            {agent.then(|| view! {
                <span class="hint-sep">"·"</span><kbd>"@"</kbd>" mentions"
                <span class="hint-sep">"·"</span><kbd>"!"</kbd>" shell"
            })}
            <span class="hint-sep">"·"</span><kbd>"Shift+Enter"</kbd>" newline"
        </div>
    }
}

pub(crate) fn is_submit_key(ev: &web_sys::KeyboardEvent) -> bool {
    ev.key() == "Enter"
        && !ev.shift_key()
        && !ev.alt_key()
        && !ev.ctrl_key()
        && !ev.meta_key()
        && !ev.is_composing()
}
