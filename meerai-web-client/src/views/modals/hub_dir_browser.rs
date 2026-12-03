use super::*;

use crate::state::{
    HubDirPickerTarget, close_dir_browser, open_dir_browser, select_dir_browser_path,
};

pub fn trigger_dir_browser(store: StoreHandle, target: HubDirPickerTarget, initial_path: String) {
    let trimmed = initial_path.trim().to_owned();
    let req_path = (!trimmed.is_empty()).then_some(trimmed.clone());
    store.update(|s| open_dir_browser(s, target, trimmed));
    if let Some(transport) = crate::transport::current() {
        transport.hub_browse_dirs(req_path);
    }
}

#[component]
pub(super) fn HubDirBrowserModal(store: StoreHandle) -> impl IntoView {
    let browser_memo = Memo::new(move |_| {
        store.with(|s| {
            (
                s.hub.dir_browser.clone(),
                s.hub
                    .workspaces
                    .iter()
                    .map(|w| w.workspace.clone())
                    .collect::<Vec<_>>(),
            )
        })
    });

    move || {
        let (maybe_browser, known_workspaces) = browser_memo.get();
        let Some(browser) = maybe_browser else {
            return view! { <span></span> }.into_any();
        };
        let title = browser.target.title();
        let subtitle = browser.target.subtitle();
        let current = browser.current_path.clone();
        let current_select = current.clone();
        let parent = browser.parent_path.clone();
        let home = browser.home_path.clone();
        let filter_val = browser.filter.text.clone();
        let filter_query = filter_val.trim().to_ascii_lowercase();
        let show_hidden = browser.show_hidden;
        let loading = browser.loading;
        let error = browser.error.clone();
        let visible_entries = browser
            .entries
            .into_iter()
            .filter(|entry| show_hidden || !entry.name.starts_with('.'))
            .filter(|entry| {
                filter_query.is_empty() || entry.name.to_ascii_lowercase().contains(&filter_query)
            })
            .collect::<Vec<_>>();
        let is_link_target = matches!(
            browser.target,
            HubDirPickerTarget::CrossWorkspaceLinkFrom | HubDirPickerTarget::CrossWorkspaceLinkTo
        );

        view! {
            <div
                class="modal-backdrop hub-picker-backdrop"
                on:click=move |ev| {
                    if ev.target() == ev.current_target() {
                        store.update(close_dir_browser);
                    }
                }
            >
                <div class="modal hub-picker-modal" role="dialog" aria-modal="true">
                    <div class="modal-head">
                        <h2>{title}</h2>
                        <button
                            type="button"
                            class="modal-close"
                            aria-label="Close directory browser"
                            on:click=move |_| store.update(close_dir_browser)
                        >
                            <crate::views::icons::IconClose />
                        </button>
                    </div>
                    <div class="modal-body hub-picker-body">
                        <p class="hub-muted">{subtitle}</p>

                        <div class="hub-dir-nav">
                            <button
                                type="button"
                                class="btn small"
                                disabled=loading || parent.is_none()
                                on:click=move |_| {
                                    if let Some(p) = parent.clone()
                                        && let Some(t) = crate::transport::current()
                                    {
                                        t.hub_browse_dirs(Some(p));
                                    }
                                }
                            >
                                "Up"
                            </button>
                            <button
                                type="button"
                                class="btn small"
                                disabled=loading
                                on:click=move |_| {
                                    if let Some(t) = crate::transport::current() {
                                        t.hub_browse_dirs(home.clone());
                                    }
                                }
                            >
                                "Home"
                            </button>
                            <code class="hub-dir-current">
                                {if current.is_empty() { "Resolving directory...".to_owned() } else { current.clone() }}
                            </code>
                        </div>

                        {(is_link_target && !known_workspaces.is_empty()).then(|| view! {
                            <div class="hub-chip-row">
                                {known_workspaces.into_iter().map(|ws_path| {
                                    let jump_path = ws_path.clone();
                                    let label = ws_path
                                        .trim_end_matches(['/', '\\'])
                                        .rsplit(['/', '\\'])
                                        .next()
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or(&ws_path)
                                        .to_owned();
                                    view! {
                                        <button
                                            type="button"
                                            class="btn tiny"
                                            title=ws_path
                                            on:click=move |_| {
                                                if let Some(t) = crate::transport::current() {
                                                    t.hub_browse_dirs(Some(jump_path.clone()));
                                                }
                                            }
                                        >
                                            {label}
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        })}

                        <div class="hub-inline-add">
                            <input
                                type="search"
                                class="input"
                                placeholder="Filter subdirectories..."
                                prop:value=filter_val
                                on:input=move |ev| {
                                    let val = event_target_value(&ev);
                                    store.update(|s| {
                                        if let Some(b) = s.hub.dir_browser.as_mut() {
                                            b.filter.replace_text(val);
                                        }
                                    });
                                }
                            />
                            <label class="hub-checkbox-label">
                                <input
                                    type="checkbox"
                                    prop:checked=show_hidden
                                    on:change=move |ev| {
                                        let checked = event_target_checked(&ev);
                                        store.update(|s| {
                                            if let Some(b) = s.hub.dir_browser.as_mut() {
                                                b.show_hidden = checked;
                                            }
                                        });
                                    }
                                />
                                <span>"Show hidden"</span>
                            </label>
                        </div>

                        {error.map(|err| view! { <div class="hub-banner error">{err}</div> })}

                        {if loading {
                            view! { <div class="hub-empty">"Reading host directories..."</div> }.into_any()
                        } else if visible_entries.is_empty() {
                            view! {
                                <div class="hub-empty">
                                    "No matching subdirectories inside this folder. Click Select this folder below to choose it."
                                </div>
                            }.into_any()
                        } else {
                            view! {
                                <div class="hub-settings-list scrollable">
                                    {visible_entries.into_iter().map(|entry| {
                                        let open_path = entry.path.clone();
                                        let open_path_btn = entry.path.clone();
                                        let pick_path = entry.path.clone();
                                        view! {
                                            <div class="hub-catalog-row">
                                                <div class="hub-catalog-row-main">
                                                    <button
                                                        type="button"
                                                        class="hub-dir-item-btn"
                                                        on:click=move |_| {
                                                            if let Some(t) = crate::transport::current() {
                                                                t.hub_browse_dirs(Some(open_path.clone()));
                                                            }
                                                        }
                                                    >
                                                        <span>{format!("{}/", entry.name)}</span>
                                                    </button>
                                                    <span class="hub-muted">{entry.path}</span>
                                                </div>
                                                <div class="hub-row-actions">
                                                    <button
                                                        type="button"
                                                        class="btn small"
                                                        on:click=move |_| {
                                                            if let Some(t) = crate::transport::current() {
                                                                t.hub_browse_dirs(Some(open_path_btn.clone()));
                                                            }
                                                        }
                                                    >
                                                        "Open"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn small primary"
                                                        on:click=move |_| {
                                                            let p = pick_path.clone();
                                                            store.update(move |s| select_dir_browser_path(s, p));
                                                        }
                                                    >
                                                        "Select"
                                                    </button>
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }}
                    </div>
                    <div class="modal-actions">
                        <button
                            type="button"
                            class="btn"
                            on:click=move |_| store.update(close_dir_browser)
                        >
                            "Cancel"
                        </button>
                        <button
                            type="button"
                            class="btn primary"
                            disabled=current_select.is_empty()
                            on:click=move |_| {
                                let p = current_select.clone();
                                store.update(move |s| select_dir_browser_path(s, p));
                            }
                        >
                            "Select this folder"
                        </button>
                    </div>
                </div>
            </div>
        }
        .into_any()
    }
}
