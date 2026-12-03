use leptos::prelude::*;
use meerai_web_protocol::ThemeOverrideDto;

use crate::state::{ActiveModal, ConnectionState};
use crate::store::StoreHandle;
use crate::theme::BrowserTheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearanceScope {
    Agent,
    Hub,
}

#[component]
pub fn AppearanceSection(store: StoreHandle, scope: AppearanceScope) -> impl IntoView {
    let appearance = expect_context::<RwSignal<BrowserTheme>>();

    view! {
        <>
            <h3>"Browser appearance"</h3>
            <p class="hint">
                "The browser color scheme is shared by Agent and Hub mode. It applies immediately."
            </p>
            <div class="settings-list">
                <label class="settings-row settings-field">
                    <div class="settings-field-label">
                        <span>"Color scheme"</span>
                        <span class="settings-field-help">
                            "Choose light, dark, system, or follow the host terminal theme."
                        </span>
                    </div>
                    <select
                        class="input"
                        on:change=move |ev| {
                            let theme = BrowserTheme::from_key(&event_target_value(&ev));
                            appearance.set(theme);
                            theme.save();
                            let scheme_key = theme.key().to_owned();
                            let can_persist = store.with(|s| {
                                s.host_info.settings.config_writable
                                    && s.connection == ConnectionState::Connected
                            });
                            store.update(|s| {
                                if scope == AppearanceScope::Agent
                                    && let Some(ActiveModal::Settings(form)) = &mut s.modal
                                {
                                    form.color_scheme = Some(scheme_key.clone());
                                }
                            });
                            if can_persist && let Some(t) = crate::transport::current() {
                                t.update_settings(meerai_web_protocol::UpdateSettingsRequest {
                                    reset_theme: false,
                                    theme: Some(ThemeOverrideDto {
                                        color_scheme: Some(scheme_key),
                                        ..ThemeOverrideDto::default()
                                    }),
                                    context: None,
                                    session: None,
                                    sandbox: None,
                                    forget_model: None,
                                });
                            }
                        }
                    >
                        {BrowserTheme::OPTIONS
                            .into_iter()
                            .map(|(theme, label)| {
                                view! {
                                    <option
                                        value=theme.key()
                                        prop:selected=move || appearance.get() == theme
                                    >
                                        {label}
                                    </option>
                                }
                            })
                            .collect::<Vec<_>>()}
                    </select>
                </label>
            </div>
            {(scope == AppearanceScope::Hub).then(|| view! {
                <p class="hint">
                    "Host theme colors, context limits, retention, sandbox, and permissions stay in Agent settings."
                </p>
            })}
        </>
    }
}
