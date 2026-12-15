use super::*;

impl AppState {
    pub(crate) fn keys_provider(
        &mut self,
        modal: ActiveModal,
        key: KeyEvent,
        has_ctrl: bool,
        has_alt: bool,
    ) -> bool {
        match modal {
            ActiveModal::ProviderSelect {
                mut filter,
                mut selected,
            } => {
                let providers = self.filtered_providers(&filter);
                match key.code {
                    KeyCode::Esc => {
                        self.modal = None;
                    }
                    KeyCode::Char('n') if has_ctrl => {
                        self.open_custom_provider(None);
                    }
                    KeyCode::Char('e') if has_ctrl => {
                        let highlighted = providers
                            .get(selected.min(providers.len().saturating_sub(1)))
                            .map(|(p, _)| p.clone());
                        match highlighted {
                            Some(provider)
                                if !meerai_common::providers::is_bundled_provider(&provider.id) =>
                            {
                                self.open_custom_provider(Some(&provider));
                            }
                            Some(provider) => {
                                self.status_notice = Some(format!(
                                    "{} is built-in; press Enter to configure key/URL",
                                    provider.display_name
                                ));
                                self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                            }
                            None => {
                                self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                            }
                        }
                    }
                    KeyCode::Char('d') if has_ctrl => {
                        let highlighted = providers
                            .get(selected.min(providers.len().saturating_sub(1)))
                            .map(|(p, _)| p.clone());
                        match highlighted {
                            Some(provider)
                                if !meerai_common::providers::is_bundled_provider(&provider.id) =>
                            {
                                self.modal = Some(ActiveModal::CustomProviderDeleteConfirm {
                                    provider_id: provider.id,
                                    provider_name: provider.display_name,
                                });
                            }
                            Some(provider) => {
                                self.status_notice = Some(format!(
                                    "Cannot delete built-in provider {}",
                                    provider.display_name
                                ));
                                self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                            }
                            None => {
                                self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                            }
                        }
                    }
                    KeyCode::Up | KeyCode::Char('p') if key.code == KeyCode::Up || has_ctrl => {
                        if !providers.is_empty() {
                            selected = if selected == 0 {
                                providers.len() - 1
                            } else {
                                selected - 1
                            };
                        }
                        self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                    }
                    KeyCode::Down | KeyCode::Char('n') if key.code == KeyCode::Down || has_ctrl => {
                        if !providers.is_empty() {
                            selected = (selected + 1) % providers.len();
                        }
                        self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                    }
                    _ => match handle_text_key(&mut filter, key, 40, false, false) {
                        TextAction::Submit => {
                            if let Some((provider, status)) = providers.get(selected) {
                                self.open_provider_connect(provider, status);
                            } else {
                                self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                            }
                        }
                        TextAction::Edited => {
                            selected = 0;
                            self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                        }
                        TextAction::Ignored => {
                            self.modal = Some(ActiveModal::ProviderSelect { filter, selected });
                        }
                    },
                }
                true
            }
            ActiveModal::AuthMethodSelect {
                provider_id,
                provider_name,
                mut selected,
            } => {
                const AUTH_METHODS: usize = 2;
                match key.code {
                    KeyCode::Esc => self.reopen_provider_select_for(&provider_id),
                    KeyCode::Up | KeyCode::Char('p') if key.code == KeyCode::Up || has_ctrl => {
                        selected = if selected == 0 {
                            AUTH_METHODS - 1
                        } else {
                            selected - 1
                        };
                        self.modal = Some(ActiveModal::AuthMethodSelect {
                            provider_id,
                            provider_name,
                            selected,
                        });
                    }
                    KeyCode::Down | KeyCode::Char('n') if key.code == KeyCode::Down || has_ctrl => {
                        selected = (selected + 1) % AUTH_METHODS;
                        self.modal = Some(ActiveModal::AuthMethodSelect {
                            provider_id,
                            provider_name,
                            selected,
                        });
                    }
                    KeyCode::Enter => self.choose_auth_method(&provider_id, selected),
                    _ => {
                        self.modal = Some(ActiveModal::AuthMethodSelect {
                            provider_id,
                            provider_name,
                            selected,
                        });
                    }
                }
                true
            }
            ActiveModal::ProviderConnection {
                provider_id,
                provider_name,
                status,
                mut selected,
            } => {
                let count = self
                    .provider_connection_options(&provider_id, &status)
                    .len()
                    .max(1);
                match key.code {
                    KeyCode::Esc => self.reopen_provider_select_for(&provider_id),
                    KeyCode::Up | KeyCode::Char('p') if key.code == KeyCode::Up || has_ctrl => {
                        selected = if selected == 0 {
                            count - 1
                        } else {
                            selected - 1
                        };
                        self.modal = Some(ActiveModal::ProviderConnection {
                            provider_id,
                            provider_name,
                            status,
                            selected,
                        });
                    }
                    KeyCode::Down | KeyCode::Char('n') if key.code == KeyCode::Down || has_ctrl => {
                        selected = (selected + 1) % count;
                        self.modal = Some(ActiveModal::ProviderConnection {
                            provider_id,
                            provider_name,
                            status,
                            selected,
                        });
                    }
                    KeyCode::Enter => {
                        self.apply_provider_connection_action(
                            &provider_id,
                            &provider_name,
                            &status,
                            selected,
                        );
                    }
                    _ => {
                        self.modal = Some(ActiveModal::ProviderConnection {
                            provider_id,
                            provider_name,
                            status,
                            selected,
                        });
                    }
                }
                true
            }
            ActiveModal::ChatGptLogin {
                provider_id,
                provider_name,
                mut url,
                mut input,
                mut error,
                mut busy,
            } => {
                match key.code {
                    KeyCode::Esc => {
                        self.cancel_chatgpt_login();
                        return true;
                    }
                    KeyCode::Char('y') if has_ctrl => {
                        if let Some(link) = url.as_deref() {
                            self.copy_text_to_clipboard(link);
                            self.status_notice =
                                Some("Authorize URL copied to clipboard".to_string());
                        }
                    }
                    _ => match handle_text_key(&mut input, key, 64, false, false) {
                        TextAction::Submit => {
                            if error.is_some() {
                                self.login_input = None;
                                self.login_cancel = None;
                                self.pending_login_request = Some(provider_id.clone());
                                input.clear();
                                error = None;
                                busy = true;
                                url = None;
                            } else {
                                let trimmed = input.trim().to_string();
                                if !trimmed.is_empty()
                                    && let Some(tx) = &self.login_input
                                {
                                    let _ = tx.send(trimmed);
                                    input.clear();
                                    error = None;
                                    busy = true;
                                }
                            }
                        }
                        TextAction::Edited => {
                            error = None;
                        }
                        TextAction::Ignored => {}
                    },
                }
                self.modal = Some(ActiveModal::ChatGptLogin {
                    provider_id,
                    provider_name,
                    url,
                    input,
                    error,
                    busy,
                });
                true
            }
            ActiveModal::McpOAuth {
                server,
                url,
                callback_url,
                mut input,
                mut error,
                mut busy,
            } => {
                match key.code {
                    KeyCode::Esc => {
                        self.modal = None;
                        return true;
                    }
                    KeyCode::Char('y') if has_ctrl => {
                        self.copy_text_to_clipboard(&url);
                        self.status_notice =
                            Some("MCP authorize URL copied to clipboard".to_string());
                    }
                    KeyCode::Char('o') if !has_alt && (has_ctrl || input.is_empty()) => {
                        if let Err(err) = meerai_host::open_external_url(&url) {
                            error = Some(format!("Could not open browser: {err}"));
                        } else {
                            self.status_notice =
                                Some(format!("Opened browser for MCP \"{server}\""));
                        }
                    }
                    _ => match handle_text_key(&mut input, key, 64, false, false) {
                        TextAction::Submit => {
                            let trimmed = input.trim().to_string();
                            if !trimmed.is_empty() && !busy {
                                busy = true;
                                error = None;
                                self.handle_slash_command(&format!("/mcp auth {server} {trimmed}"));
                                input.clear();
                            }
                        }
                        TextAction::Edited => {
                            error = None;
                        }
                        TextAction::Ignored => {}
                    },
                }
                self.modal = Some(ActiveModal::McpOAuth {
                    server,
                    url,
                    callback_url,
                    input,
                    error,
                    busy,
                });
                true
            }
            ActiveModal::ApiKeyInput {
                provider_id,
                provider_name,
                mut api_key,
                mut base_url,
                mut editing_base_url,
                mut existing_key_status,
                mut error,
            } => {
                let action = match key.code {
                    KeyCode::Esc => {
                        let selected = {
                            let rt = self.runtime.read().unwrap();
                            rt.catalog
                                .providers()
                                .iter()
                                .position(|p| p.id == provider_id)
                                .unwrap_or(0)
                        };
                        self.modal = Some(ActiveModal::ProviderSelect {
                            filter: TextInput::default(),
                            selected,
                        });
                        return true;
                    }
                    KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down => {
                        editing_base_url = !editing_base_url;
                        TextAction::Ignored
                    }
                    KeyCode::Char('d') if has_ctrl => {
                        match self.secrets.delete_credential(&provider_id) {
                            Ok(()) => {
                                api_key.clear();
                                self.invalidate_key_status();
                                let provider_info = {
                                    let rt = self.runtime.read().unwrap();
                                    rt.catalog.provider(&provider_id).cloned()
                                };
                                if let Some(info) = provider_info {
                                    existing_key_status = self.cached_key_status(&info);
                                } else {
                                    existing_key_status = KeyStatus::Missing;
                                }
                                error = None;
                                self.status_notice =
                                    Some(format!("Removed credential for {provider_id}"));
                            }
                            Err(err) => {
                                error = Some(format!("{err:#}"));
                            }
                        }
                        TextAction::Edited
                    }
                    _ => {
                        let field = if editing_base_url {
                            &mut base_url
                        } else {
                            &mut api_key
                        };
                        handle_text_key(field, key, 64, false, false)
                    }
                };
                if action == TextAction::Submit {
                    let trimmed_key = api_key.trim();
                    if !trimmed_key.is_empty() {
                        if let Err(err) = self.secrets.set_key(&provider_id, trimmed_key) {
                            self.modal = Some(ActiveModal::ApiKeyInput {
                                provider_id,
                                provider_name,
                                api_key,
                                base_url,
                                editing_base_url,
                                existing_key_status,
                                error: Some(format!("{err:#}")),
                            });
                            return true;
                        }
                        self.invalidate_key_status();
                    } else if !existing_key_status.is_configured() {
                        self.modal = Some(ActiveModal::ApiKeyInput {
                            provider_id,
                            provider_name,
                            api_key,
                            base_url,
                            editing_base_url,
                            existing_key_status,
                            error: Some("API key is required".to_string()),
                        });
                        return true;
                    }

                    let clean_url = base_url.trim().to_string();
                    {
                        let mut rt = self.runtime.write().unwrap();
                        if clean_url.is_empty() {
                            rt.base_urls.remove(&provider_id);
                        } else {
                            rt.base_urls.insert(provider_id.clone(), clean_url.clone());
                        }
                    }
                    self.settings.set_provider_base_url(
                        &provider_id,
                        (!clean_url.is_empty()).then_some(clean_url),
                    );

                    self.activate_provider_only(&provider_id);
                    self.status_notice = Some(format!("Connected {provider_id}"));
                    self.open_model_input();
                    return true;
                }
                if action == TextAction::Edited {
                    error = None;
                }
                self.modal = Some(ActiveModal::ApiKeyInput {
                    provider_id,
                    provider_name,
                    api_key,
                    base_url,
                    editing_base_url,
                    existing_key_status,
                    error,
                });
                true
            }
            ActiveModal::CustomProvider(mut panel) => {
                const FIELDS: usize = 8;
                let adapter_count = meerai_common::providers::CUSTOM_PROVIDER_ADAPTERS.len();
                match key.code {
                    KeyCode::Esc => {
                        self.open_provider_select();
                    }
                    KeyCode::Char('d') if has_ctrl && panel.editing_id.is_some() => {
                        if let Some(provider_id) = panel.editing_id.clone() {
                            let provider_name = if panel.name.trim().is_empty() {
                                provider_id.clone()
                            } else {
                                panel.name.trim().to_string()
                            };
                            self.modal = Some(ActiveModal::CustomProviderDeleteConfirm {
                                provider_id,
                                provider_name,
                            });
                        }
                    }
                    KeyCode::Tab | KeyCode::Down => {
                        panel.field = (panel.field + 1) % FIELDS;
                        panel.error = None;
                        self.modal = Some(ActiveModal::CustomProvider(panel));
                    }
                    KeyCode::BackTab | KeyCode::Up => {
                        panel.field = (panel.field + FIELDS - 1) % FIELDS;
                        panel.error = None;
                        self.modal = Some(ActiveModal::CustomProvider(panel));
                    }
                    KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')
                        if panel.field == 2
                            && !key
                                .modifiers
                                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        if key.code == KeyCode::Left {
                            panel.adapter_idx =
                                (panel.adapter_idx + adapter_count - 1) % adapter_count;
                        } else {
                            panel.adapter_idx = (panel.adapter_idx + 1) % adapter_count;
                        }
                        panel.error = None;
                        self.modal = Some(ActiveModal::CustomProvider(panel));
                    }
                    KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')
                        if panel.field == 6
                            && !key
                                .modifiers
                                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        panel.effort = if key.code == KeyCode::Left {
                            panel.effort.cycle_back()
                        } else {
                            panel.effort.cycle()
                        };
                        panel.error = None;
                        self.modal = Some(ActiveModal::CustomProvider(panel));
                    }
                    KeyCode::Char(c @ ('l' | 'm' | 'h' | 'x'))
                        if panel.field == 6
                            && !key
                                .modifiers
                                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        panel.effort = match c {
                            'l' => EffortLevel::Low,
                            'h' => EffortLevel::High,
                            'x' => EffortLevel::ExtraHigh,
                            _ => EffortLevel::Medium,
                        };
                        panel.error = None;
                        self.modal = Some(ActiveModal::CustomProvider(panel));
                    }
                    KeyCode::Enter => match self.save_custom_provider_panel(&panel) {
                        Ok(()) => self.modal = None,
                        Err(message) => {
                            panel.error = Some(message);
                            self.modal = Some(ActiveModal::CustomProvider(panel));
                        }
                    },
                    _ => {
                        let target = match panel.field {
                            0 => Some(&mut panel.name),
                            1 => Some(&mut panel.base_url),
                            3 => Some(&mut panel.api_key),
                            4 => Some(&mut panel.model),
                            5 => Some(&mut panel.context_window),
                            7 => Some(&mut panel.temperature),
                            _ => None,
                        };
                        if let Some(input) = target {
                            match handle_text_key(input, key, 64, false, false) {
                                TextAction::Submit => match self.save_custom_provider_panel(&panel)
                                {
                                    Ok(()) => self.modal = None,
                                    Err(message) => {
                                        panel.error = Some(message);
                                        self.modal = Some(ActiveModal::CustomProvider(panel));
                                    }
                                },
                                TextAction::Edited => {
                                    if panel.field == 5 {
                                        panel.context_window.text.retain(|c| c.is_ascii_digit());
                                        panel.context_window.cursor = panel
                                            .context_window
                                            .cursor
                                            .min(panel.context_window.text.len());
                                    }
                                    if panel.field == 7 {
                                        panel
                                            .temperature
                                            .text
                                            .retain(|c| c.is_ascii_alphanumeric() || c == '.');
                                        panel.temperature.cursor = panel
                                            .temperature
                                            .cursor
                                            .min(panel.temperature.text.len());
                                    }
                                    panel.error = None;
                                    self.modal = Some(ActiveModal::CustomProvider(panel));
                                }
                                TextAction::Ignored => {
                                    self.modal = Some(ActiveModal::CustomProvider(panel));
                                }
                            }
                        } else {
                            self.modal = Some(ActiveModal::CustomProvider(panel));
                        }
                    }
                }
                true
            }
            ActiveModal::CustomProviderDeleteConfirm {
                provider_id,
                provider_name,
            } => {
                match key.code {
                    KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
                        self.delete_custom_provider(&provider_id);
                    }
                    KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                        self.reopen_provider_select_for(&provider_id);
                    }
                    _ => {
                        self.modal = Some(ActiveModal::CustomProviderDeleteConfirm {
                            provider_id,
                            provider_name,
                        });
                    }
                }
                true
            }
            ActiveModal::ModelInput {
                mut input,
                mut selected,
                mut error,
                mut context_window,
                mut editing_context,
            } => {
                let matches = self.model_candidates(&input);
                let highlighted = selected.and_then(|index| matches.get(index)).cloned();
                let mut submit = false;
                let mut close = false;
                match key.code {
                    KeyCode::Esc => {
                        close = true;
                    }
                    KeyCode::BackTab => {
                        editing_context = !editing_context;
                        error = None;
                    }
                    KeyCode::Char('u') if has_ctrl && !editing_context => {
                        input.clear();
                        selected = None;
                        error = None;
                    }
                    KeyCode::Char('d') if has_ctrl && !editing_context => {
                        let target = highlighted.clone().or_else(|| {
                            let typed = input.trim();
                            (!typed.is_empty()).then(|| typed.to_string())
                        });
                        if let Some(model) = target {
                            let provider = self.tab().active_provider.clone();
                            let (target_provider, target_model) = self.resolve_model_target(&model);
                            let provider_id = if target_provider.is_empty() {
                                provider
                            } else {
                                target_provider
                            };
                            self.settings
                                .forget_provider_model(&provider_id, &target_model);
                            self.persist_settings();
                            input.clear();
                            selected = None;
                            error = None;
                            self.status_notice =
                                Some(format!("Removed {provider_id}/{target_model}"));
                        }
                    }
                    KeyCode::Up | KeyCode::Char('p')
                        if !editing_context && (key.code == KeyCode::Up || has_ctrl) =>
                    {
                        if !matches.is_empty() {
                            selected = Some(match selected {
                                None | Some(0) => matches.len() - 1,
                                Some(index) => index.min(matches.len() - 1).saturating_sub(1),
                            });
                            error = None;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('n')
                        if !editing_context && (key.code == KeyCode::Down || has_ctrl) =>
                    {
                        if !matches.is_empty() {
                            selected = Some(match selected {
                                None => 0,
                                Some(index) => (index + 1) % matches.len(),
                            });
                            error = None;
                        }
                    }
                    KeyCode::Tab if !editing_context => {
                        if let Some(model) =
                            highlighted.clone().or_else(|| matches.first().cloned())
                        {
                            input.set_text(model);
                            selected = Some(0);
                            error = None;
                        }
                    }
                    KeyCode::Tab => {
                        editing_context = false;
                        error = None;
                    }
                    _ => {
                        let field = if editing_context {
                            &mut context_window
                        } else {
                            &mut input
                        };
                        match handle_text_key(field, key, 60, false, false) {
                            TextAction::Submit => submit = true,
                            TextAction::Edited => {
                                if editing_context {
                                    context_window.text.retain(|c| c.is_ascii_digit());
                                    context_window.cursor =
                                        context_window.cursor.min(context_window.text.len());
                                } else {
                                    selected = None;
                                }
                                error = None;
                            }
                            TextAction::Ignored => {}
                        }
                    }
                }
                if submit {
                    let typed = input.trim().to_string();
                    let target = if let Some(model) = highlighted {
                        Some(model)
                    } else if !typed.is_empty() {
                        Some(typed)
                    } else {
                        let provider = self.tab().active_provider.clone();
                        self.current_or_default_model(&provider)
                    };
                    let window_text = context_window.trim().to_string();
                    let parsed_window = if window_text.is_empty() {
                        Ok(None)
                    } else {
                        window_text
                            .parse::<u64>()
                            .map_err(|_| {
                                "Max context must be a whole number of tokens.".to_string()
                            })
                            .and_then(|tokens| {
                                if tokens == 0 {
                                    Err("Max context must be greater than 0.".to_string())
                                } else {
                                    Ok(Some(tokens))
                                }
                            })
                    };
                    match (target, parsed_window) {
                        (Some(model), Ok(window)) => {
                            let (target_provider, target_model) = self.resolve_model_target(&model);
                            if target_model.is_empty() {
                                error = Some("Model name is required".to_string());
                            } else {
                                self.settings.set_model_context_window(
                                    &target_provider,
                                    &target_model,
                                    window,
                                );
                                {
                                    let mut rt = self.runtime.write().unwrap();
                                    rt.set_model_context_window(
                                        &target_provider,
                                        &target_model,
                                        window,
                                    );
                                }
                                self.select_provider_and_model(&target_provider, &target_model);
                                close = true;
                            }
                        }
                        (None, Ok(_)) => {
                            error = Some("Model name is required".to_string());
                        }
                        (_, Err(message)) => {
                            error = Some(message);
                        }
                    }
                }
                if close {
                    self.modal = None;
                } else {
                    self.modal = Some(ActiveModal::ModelInput {
                        input,
                        selected,
                        error,
                        context_window,
                        editing_context,
                    });
                }
                true
            }
            _ => false,
        }
    }
}
