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
    let initial = store.with(|s| match (scope, &s.modal) {
        (AppearanceScope::Agent, Some(ActiveModal::Settings(form))) => form.color_scheme.clone(),
        (AppearanceScope::Hub, _) => None,
        _ => None,
    });
    let appearance = expect_context::<RwSignal<BrowserTheme>>();

    view! {
        <div class="settings-section">
            <h3>"Browser appearance"</h3>
            <p class="hint">
                "The browser color scheme is shared by Agent and Hub mode. It applies immediately."
            </p>
            <label class="settings-row settings-field">
                <span>"Color scheme"</span>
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
                        store.update(|s| match (scope, &mut s.modal) {
                            (AppearanceScope::Agent, Some(ActiveModal::Settings(form))) => {
                                form.color_scheme = Some(scheme_key.clone());
                            }
                            _ => {}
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
                            let active = initial
                                .as_deref()
                                .is_some_and(|key| key == theme.key());
                            view! {
                                <option value=theme.key() prop:selected=active>{label}</option>
                            }
                        })
                        .collect::<Vec<_>>()}
                </select>
            </label>
            <p class="hint">
                "Host theme colors, context limits, retention, sandbox, and permissions stay in Agent settings."
            </p>
        </div>
    }
}
