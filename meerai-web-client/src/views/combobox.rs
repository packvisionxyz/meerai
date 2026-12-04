use std::cell::Cell;
use std::rc::Rc;

use leptos::ev;
use leptos::html;
use leptos::prelude::*;
use leptos::tachys::view::any_view::AnyView;

use crate::state::{
    ComboOption, blur_combo_commit_value, combo_display_text, custom_combo_candidate,
    filter_combo_options,
};

use super::icons::{IconCheck, IconChevronDown, IconClose};

static NEXT_COMBO_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[component]
pub fn AutocompleteSelect(
    #[prop(optional, into)] id: Option<String>,
    #[prop(optional, into)] aria_label: Option<String>,
    #[prop(optional, into)] class: String,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] options: Signal<Vec<ComboOption>>,
    #[prop(optional, into)] placeholder: Option<Signal<String>>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional)] allow_custom: bool,
    #[prop(optional)] commit_custom_on_blur: bool,
    #[prop(optional, default = true)] clearable: bool,
    on_select: Callback<String>,
    #[prop(optional)] on_input_custom: Option<Callback<String>>,
) -> impl IntoView {
    let listbox_id = format!(
        "combo-listbox-{}",
        NEXT_COMBO_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let wrap_ref = NodeRef::<html::Div>::new();
    let input_ref = NodeRef::<html::Input>::new();

    let open = RwSignal::new(false);
    let editing = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let highlighted = RwSignal::new(0usize);
    let open_up = RwSignal::new(false);
    let align_right = RwSignal::new(false);
    let just_focused = Rc::new(Cell::new(false));

    let compute_placement = move || {
        let (Some(window), Some(el)) = (web_sys::window(), wrap_ref.get_untracked()) else {
            return;
        };
        let rect = el.get_bounding_client_rect();
        let vh = window
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(800.0);
        let vw = window
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1200.0);
        let space_below = vh - rect.bottom();
        let space_above = rect.top();
        open_up.set(space_below < 260.0 && space_above > space_below);
        let space_right = vw - rect.left();
        align_right.set(space_right < 320.0 && rect.right() > space_right);
    };

    let filtered_memo = Memo::new(move |_| {
        let opts = options.get();
        if editing.get() {
            let q = query.get();
            let filtered = filter_combo_options(&opts, &q);
            let custom = custom_combo_candidate(&q, &opts, allow_custom);
            (filtered, custom)
        } else {
            (opts, None)
        }
    });

    let select_all_input = move || {
        if let Some(el) = input_ref.get_untracked()
            && !el.value().is_empty()
        {
            el.select();
        }
    };

    let display_text = move || {
        if editing.get() {
            query.get()
        } else {
            combo_display_text(&value.get(), &options.get())
        }
    };

    let has_value = move || !value.get().trim().is_empty();
    let show_clear = move || clearable && !disabled.get() && has_value();

    let placeholder_text = move || {
        if let Some(ph) = placeholder {
            ph.get()
        } else {
            options
                .get()
                .iter()
                .find(|o| o.is_reset)
                .map(|o| o.label.clone())
                .unwrap_or_else(|| "Select or type to filter…".to_owned())
        }
    };

    let commit_value = move |chosen: String| {
        open.set(false);
        editing.set(false);
        query.set(String::new());
        on_select.run(chosen);
    };

    let just_focused_focus = just_focused.clone();
    let just_focused_mouseup = just_focused.clone();
    let just_focused_blur = just_focused;

    let wrap_class = if class.is_empty() {
        "combo-wrap".to_owned()
    } else {
        format!("combo-wrap {class}")
    };

    view! {
        <div
            node_ref=wrap_ref
            class=wrap_class
            class:open=move || open.get()
            class:clearable=show_clear
        >
            <div class="combo-input-wrap">
                <input
                    node_ref=input_ref
                    id=id
                    type="text"
                    class="input combo-input"
                    role="combobox"
                    autocomplete="off"
                    spellcheck="false"
                    aria-label=aria_label
                    aria-autocomplete="list"
                    aria-controls=listbox_id.clone()
                    aria-expanded=move || open.get().to_string()
                    disabled=move || disabled.get()
                    placeholder=placeholder_text
                    prop:value=display_text
                    on:focus=move |_| {
                        if disabled.get_untracked() {
                            return;
                        }
                        compute_placement();
                        let cur = value.get_untracked();
                        let opts = options.get_untracked();
                        let active_idx = opts
                            .iter()
                            .position(|o| o.value == cur)
                            .unwrap_or(0);
                        highlighted.set(active_idx);
                        editing.set(false);
                        open.set(true);
                        just_focused_focus.set(true);
                        select_all_input();
                    }
                    on:mouseup=move |ev: ev::MouseEvent| {
                        if just_focused_mouseup.get() {
                            just_focused_mouseup.set(false);
                            ev.prevent_default();
                        } else if !open.get_untracked() && !disabled.get_untracked() {
                            compute_placement();
                            open.set(true);
                        }
                    }
                    on:blur=move |_| {
                        just_focused_blur.set(false);
                        if open.get_untracked() && editing.get_untracked() {
                            let q = query.get_untracked();
                            let opts = options.get_untracked();
                            let filtered = filter_combo_options(&opts, &q);
                            if let Some(commit) = blur_combo_commit_value(
                                &q,
                                &filtered,
                                &opts,
                                allow_custom,
                                commit_custom_on_blur,
                            ) {
                                on_select.run(commit);
                            }
                        }
                        open.set(false);
                        editing.set(false);
                        query.set(String::new());
                    }
                    on:input=move |ev| {
                        let next = event_target_value(&ev);
                        compute_placement();
                        editing.set(true);
                        query.set(next.clone());
                        highlighted.set(0);
                        open.set(true);
                        if let Some(cb) = on_input_custom {
                            cb.run(next);
                        }
                    }
                    on:keydown=move |ev: ev::KeyboardEvent| {
                        if ev.is_composing() || disabled.get_untracked() {
                            return;
                        }
                        let key = ev.key();
                        let is_open = open.get_untracked();
                        let (filtered, custom) = filtered_memo.get_untracked();
                        let total = filtered.len() + usize::from(custom.is_some());
                        match key.as_str() {
                            "ArrowDown" => {
                                ev.prevent_default();
                                ev.stop_propagation();
                                if !is_open {
                                    compute_placement();
                                    let cur = value.get_untracked();
                                    let active_idx = filtered
                                        .iter()
                                        .position(|o| o.value == cur)
                                        .unwrap_or(0);
                                    highlighted.set(active_idx);
                                    open.set(true);
                                } else if total > 0 {
                                    let next = (highlighted.get_untracked() + 1) % total;
                                    highlighted.set(next);
                                }
                            }
                            "ArrowUp" => {
                                ev.prevent_default();
                                ev.stop_propagation();
                                if !is_open {
                                    compute_placement();
                                    highlighted.set(total.saturating_sub(1));
                                    open.set(true);
                                } else if total > 0 {
                                    let cur = highlighted.get_untracked();
                                    let next = (cur + total - 1) % total;
                                    highlighted.set(next);
                                }
                            }
                            "Enter" => {
                                if is_open {
                                    ev.prevent_default();
                                    ev.stop_propagation();
                                    if total > 0 {
                                        let idx = highlighted.get_untracked().min(total - 1);
                                        if let Some(opt) = filtered.get(idx) {
                                            commit_value(opt.value.clone());
                                        } else if let Some(custom_val) = custom {
                                            commit_value(custom_val);
                                        }
                                    } else {
                                        open.set(false);
                                        editing.set(false);
                                    }
                                }
                            }
                            "Escape" => {
                                if is_open {
                                    ev.prevent_default();
                                    ev.stop_propagation();
                                    open.set(false);
                                    editing.set(false);
                                    query.set(String::new());
                                }
                            }
                            "Tab" => {
                                open.set(false);
                                editing.set(false);
                                query.set(String::new());
                            }
                            _ => {}
                        }
                    }
                />
                <div class="combo-actions">
                    {move || show_clear().then(|| view! {
                        <button
                            type="button"
                            class="combo-btn combo-clear"
                            tabindex="-1"
                            title="Clear selection"
                            aria-label="Clear selection"
                            on:mousedown=move |ev: ev::MouseEvent| {
                                ev.prevent_default();
                                ev.stop_propagation();
                            }
                            on:click=move |ev: ev::MouseEvent| {
                                ev.stop_propagation();
                                commit_value(String::new());
                            }
                        >
                            <IconClose />
                        </button>
                    })}
                    <button
                        type="button"
                        class="combo-btn combo-toggle"
                        tabindex="-1"
                        disabled=move || disabled.get()
                        aria-label="Toggle options"
                        on:mousedown=move |ev: ev::MouseEvent| {
                            ev.prevent_default();
                            ev.stop_propagation();
                        }
                        on:click=move |ev: ev::MouseEvent| {
                            ev.stop_propagation();
                            if disabled.get_untracked() {
                                return;
                            }
                            if open.get_untracked() {
                                open.set(false);
                                editing.set(false);
                            } else {
                                compute_placement();
                                let cur = value.get_untracked();
                                let opts = options.get_untracked();
                                let active_idx = opts
                                    .iter()
                                    .position(|o| o.value == cur)
                                    .unwrap_or(0);
                                highlighted.set(active_idx);
                                editing.set(false);
                                open.set(true);
                                if let Some(el) = input_ref.get_untracked() {
                                    let _ = el.focus();
                                }
                            }
                        }
                    >
                        <IconChevronDown />
                    </button>
                </div>
            </div>

            {move || open.get().then(|| {
                let (filtered, custom) = filtered_memo.get();
                let cur_value = value.get();
                let hi = highlighted.get();
                let filtered_len = filtered.len();
                let total = filtered_len + usize::from(custom.is_some());
                let clamped_hi = if total == 0 { 0 } else { hi.min(total - 1) };
                let up = open_up.get();
                let right = align_right.get();

                view! {
                    <div
                        id=listbox_id.clone()
                        class="combo-menu"
                        class:combo-menu-up=up
                        class:combo-menu-right=right
                        role="listbox"
                    >
                        {if total == 0 {
                            view! {
                                <div class="combo-empty">
                                    {if allow_custom {
                                        "No catalog matches. Type any custom model ID."
                                    } else {
                                        "No matches found."
                                    }}
                                </div>
                            }.into_any()
                        } else {
                            let mut rows: Vec<AnyView> = filtered
                                .into_iter()
                                .enumerate()
                                .map(|(idx, opt)| {
                                    let is_hi = idx == clamped_hi;
                                    let is_selected = opt.value == cur_value;
                                    let opt_val = opt.value.clone();
                                    let meta = opt.meta.clone();
                                    let badge = opt.badge.clone();
                                    let badge_cls = match opt.badge_tone {
                                        Some(tone) => format!("badge combo-badge {tone}"),
                                        None => "badge combo-badge".to_owned(),
                                    };
                                    view! {
                                        <button
                                            type="button"
                                            role="option"
                                            aria-selected=is_selected.to_string()
                                            class="combo-option"
                                            class:active=is_hi
                                            class:selected=is_selected
                                            class:reset=opt.is_reset
                                            on:mousedown=move |ev: ev::MouseEvent| {
                                                ev.prevent_default();
                                                ev.stop_propagation();
                                            }
                                            on:mouseenter=move |_| highlighted.set(idx)
                                            on:click=move |ev: ev::MouseEvent| {
                                                ev.stop_propagation();
                                                commit_value(opt_val.clone());
                                            }
                                        >
                                            <span class="combo-option-main">
                                                <span class="combo-option-label">{opt.label}</span>
                                                {meta.map(|m| view! { <span class="combo-option-meta">{m}</span> })}
                                            </span>
                                            <span class="combo-option-tail">
                                                {badge.map(|b| view! { <span class=badge_cls>{b}</span> })}
                                                {is_selected.then(|| view! { <span class="combo-check"><IconCheck /></span> })}
                                            </span>
                                        </button>
                                    }.into_any()
                                })
                                .collect();

                            if let Some(custom_val) = custom {
                                let is_hi = clamped_hi == filtered_len;
                                let cv = custom_val.clone();
                                rows.push(view! {
                                    <button
                                        type="button"
                                        role="option"
                                        aria-selected="false"
                                        class="combo-option combo-option-custom"
                                        class:active=is_hi
                                        on:mousedown=move |ev: ev::MouseEvent| {
                                            ev.prevent_default();
                                            ev.stop_propagation();
                                        }
                                        on:mouseenter=move |_| highlighted.set(filtered_len)
                                        on:click=move |ev: ev::MouseEvent| {
                                            ev.stop_propagation();
                                            commit_value(cv.clone());
                                        }
                                    >
                                        <span class="combo-option-main">
                                            <span class="combo-option-label">{format!("Use custom ID \"{custom_val}\"")}</span>
                                            <span class="combo-option-meta">"Custom model identifier"</span>
                                        </span>
                                        <span class="combo-option-tail">
                                            <span class="badge combo-badge info">"custom"</span>
                                        </span>
                                    </button>
                                }.into_any());
                            }
                            AnyView::from(Fragment::new(rows))
                        }}
                    </div>
                }
            })}
        </div>
    }
}
