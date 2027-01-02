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
                    KeyCode::Char('f') if has_ctrl => {
                        self.open_hf_models(None, HfModalReturn::ProviderSelect);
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
                            let rt = self.runtime_read();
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
                                    let rt = self.runtime_read();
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
                        let mut rt = self.runtime_write();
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
                                        panel.context_window.text.retain(|c| {
                                            c.is_ascii_digit() || matches!(c, 'k' | 'K' | 'm' | 'M')
                                        });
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
            ActiveModal::LocalServers {
                mut selected,
                return_to,
            } => {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => match return_to {
                        LocalServersReturn::ModelInput => self.open_model_input(),
                        LocalServersReturn::None => self.modal = None,
                    },
                    KeyCode::Up | KeyCode::Char('k') => {
                        selected = selected.saturating_sub(1);
                        self.modal = Some(ActiveModal::LocalServers {
                            selected,
                            return_to,
                        });
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        selected = (selected + 1).min(1);
                        self.modal = Some(ActiveModal::LocalServers {
                            selected,
                            return_to,
                        });
                    }
                    KeyCode::Char('r') => {
                        self.pending_session_actions
                            .push(PendingSessionAction::LoadLlamaServerStatus);
                        self.pending_session_actions
                            .push(PendingSessionAction::LoadMlxServerStatus);
                        self.status_notice = Some("Refreshing local server status...".to_string());
                        self.modal = Some(ActiveModal::LocalServers {
                            selected,
                            return_to,
                        });
                    }
                    KeyCode::Char('s') | KeyCode::Enter => {
                        if selected == 0 {
                            if !self.llama_server_busy {
                                match self.llama_server_status.as_ref().map(|s| s.state) {
                                    Some(
                                        meerai_common::llama_cpp::LlamaServerRunState::RunningManaged,
                                    ) => {
                                        self.modal = Some(ActiveModal::LlamaServerStopConfirm);
                                        return true;
                                    }
                                    Some(
                                        meerai_common::llama_cpp::LlamaServerRunState::RunningExternal,
                                    ) => {
                                        self.status_notice = Some(
                                            "llama-server is running externally; stop it in its own terminal"
                                                .to_string(),
                                        );
                                    }
                                    _ => {
                                        self.llama_server_busy = true;
                                        self.pending_session_actions
                                            .push(PendingSessionAction::StartLlamaServer);
                                        self.status_notice =
                                            Some("Starting llama-server...".to_string());
                                    }
                                }
                            }
                        } else if !self.mlx_server_busy {
                            match self.mlx_server_status.as_ref().map(|s| s.state) {
                                Some(meerai_common::mlx::MlxServerRunState::RunningManaged) => {
                                    self.modal = Some(ActiveModal::MlxServerStopConfirm);
                                    return true;
                                }
                                Some(meerai_common::mlx::MlxServerRunState::RunningExternal) => {
                                    self.status_notice = Some(
                                        "mlx-serve is running externally; stop it in its own terminal"
                                            .to_string(),
                                    );
                                }
                                _ => {
                                    self.mlx_server_busy = true;
                                    self.pending_session_actions
                                        .push(PendingSessionAction::StartMlxServer { model: None });
                                    self.status_notice = Some("Starting mlx-serve...".to_string());
                                }
                            }
                        }
                        self.modal = Some(ActiveModal::LocalServers {
                            selected,
                            return_to,
                        });
                    }
                    KeyCode::Char('l') => {
                        if selected == 0 {
                            self.pending_session_actions
                                .push(PendingSessionAction::LoadLlamaServerStatus);
                            self.modal = Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX });
                        } else {
                            self.pending_session_actions
                                .push(PendingSessionAction::LoadMlxServerStatus);
                            self.modal = Some(ActiveModal::MlxServerLogs { scroll: usize::MAX });
                        }
                    }
                    KeyCode::Char('c') if selected == 0 => {
                        let existing = self
                            .llama_server_status
                            .as_ref()
                            .and_then(|s| s.cache_dir_override.clone())
                            .unwrap_or_default();
                        self.modal = Some(ActiveModal::LlamaServerCacheInput {
                            input: TextInput::new(existing),
                            error: None,
                        });
                    }
                    KeyCode::Char('d') if selected == 0 => {
                        self.modal = Some(ActiveModal::LlamaServerCacheCleanConfirm);
                    }
                    KeyCode::Char('f') => {
                        self.open_hf_models(None, HfModalReturn::None);
                    }
                    _ => {
                        self.modal = Some(ActiveModal::LocalServers {
                            selected,
                            return_to,
                        });
                    }
                }
                true
            }
            ActiveModal::LlamaServerStopConfirm => {
                match key.code {
                    KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
                        self.llama_server_busy = true;
                        self.pending_session_actions
                            .push(PendingSessionAction::StopLocalServer(
                                ManagedLocalServerKind::LlamaCpp,
                            ));
                        self.open_local_servers(LocalServersReturn::None);
                    }
                    KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                        self.open_local_servers(LocalServersReturn::None);
                    }
                    _ => {
                        self.modal = Some(ActiveModal::LlamaServerStopConfirm);
                    }
                }
                true
            }
            ActiveModal::MlxServerStopConfirm => {
                match key.code {
                    KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
                        self.mlx_server_busy = true;
                        self.pending_session_actions
                            .push(PendingSessionAction::StopLocalServer(
                                ManagedLocalServerKind::Mlx,
                            ));
                        self.open_local_servers(LocalServersReturn::None);
                    }
                    KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                        self.open_local_servers(LocalServersReturn::None);
                    }
                    _ => {
                        self.modal = Some(ActiveModal::MlxServerStopConfirm);
                    }
                }
                true
            }
            ActiveModal::MlxServerLogs { mut scroll } => {
                let max_fallback = self
                    .mlx_server_status
                    .as_ref()
                    .map(|status| status.recent_logs.len().saturating_sub(1))
                    .unwrap_or(0);
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.open_local_servers(LocalServersReturn::None);
                    }
                    KeyCode::Char('r') => {
                        self.pending_session_actions
                            .push(PendingSessionAction::LoadMlxServerStatus);
                        self.modal = Some(ActiveModal::MlxServerLogs { scroll });
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        scroll = scroll.min(max_fallback).saturating_sub(1);
                        self.modal = Some(ActiveModal::MlxServerLogs { scroll });
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        scroll = scroll.saturating_add(1).min(max_fallback);
                        self.modal = Some(ActiveModal::MlxServerLogs { scroll });
                    }
                    KeyCode::Home | KeyCode::Char('g') => {
                        self.modal = Some(ActiveModal::MlxServerLogs { scroll: 0 });
                    }
                    KeyCode::End | KeyCode::Char('G') => {
                        self.modal = Some(ActiveModal::MlxServerLogs { scroll: usize::MAX });
                    }
                    _ => {
                        self.modal = Some(ActiveModal::MlxServerLogs { scroll });
                    }
                }
                true
            }
            ActiveModal::LlamaServerLogs { mut scroll } => {
                let max_fallback = self
                    .llama_server_status
                    .as_ref()
                    .map(|status| status.recent_logs.len().saturating_sub(1))
                    .unwrap_or(0);
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.open_local_servers(LocalServersReturn::None);
                    }
                    KeyCode::Char('r') => {
                        self.pending_session_actions
                            .push(PendingSessionAction::LoadLlamaServerStatus);
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll });
                    }
                    KeyCode::Char('o') => {
                        if let Some(dir) = self
                            .llama_server_status
                            .as_ref()
                            .and_then(|s| s.cache_dir.as_deref())
                        {
                            match meerai_host::open_local_directory(std::path::Path::new(dir)) {
                                Ok(()) => {
                                    self.status_notice = Some(format!("Opened {dir}"));
                                }
                                Err(err) => {
                                    self.status_notice =
                                        Some(format!("Could not open cache folder: {err}"));
                                }
                            }
                        } else {
                            self.status_notice =
                                Some("Cache directory is not available".to_string());
                        }
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll });
                    }
                    KeyCode::Char('c') => {
                        let initial = self
                            .llama_server_status
                            .as_ref()
                            .and_then(|s| s.cache_dir_override.as_deref())
                            .unwrap_or("")
                            .to_string();
                        self.modal = Some(ActiveModal::LlamaServerCacheInput {
                            input: TextInput::new(initial),
                            error: None,
                        });
                    }
                    KeyCode::Char('x') => {
                        self.modal = Some(ActiveModal::LlamaServerCacheCleanConfirm);
                    }
                    KeyCode::Char('d') => {
                        self.open_hf_models(None, HfModalReturn::LlamaServerLogs);
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        scroll = scroll.min(max_fallback).saturating_sub(1);
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll });
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        scroll = scroll.min(max_fallback).saturating_add(1);
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll });
                    }
                    KeyCode::PageUp => {
                        scroll = scroll.min(max_fallback).saturating_sub(10);
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll });
                    }
                    KeyCode::PageDown => {
                        scroll = scroll.min(max_fallback).saturating_add(10);
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll });
                    }
                    KeyCode::Home | KeyCode::Char('g') => {
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll: 0 });
                    }
                    KeyCode::End | KeyCode::Char('G') => {
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX });
                    }
                    _ => {
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll });
                    }
                }
                true
            }
            ActiveModal::LlamaServerCacheInput {
                mut input,
                mut error,
            } => {
                match key.code {
                    KeyCode::Esc => {
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX });
                    }
                    _ => match handle_text_key(&mut input, key, 256, false, false) {
                        TextAction::Submit => {
                            let raw = input.trim();
                            let arg = (!raw.is_empty()).then_some(raw);
                            match meerai_common::llama_cpp::validate_cache_dir_override(arg) {
                                Ok(normalized) => {
                                    let notice = if normalized.is_some() {
                                        "Saving LLAMA_CACHE override..."
                                    } else {
                                        "Clearing LLAMA_CACHE override..."
                                    };
                                    self.pending_session_actions.push(
                                        PendingSessionAction::SetLlamaServerCacheDir {
                                            cache_dir: normalized,
                                        },
                                    );
                                    self.status_notice = Some(notice.to_string());
                                    self.modal =
                                        Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX });
                                }
                                Err(err) => {
                                    error = Some(err.to_string());
                                    self.modal =
                                        Some(ActiveModal::LlamaServerCacheInput { input, error });
                                }
                            }
                        }
                        TextAction::Edited => {
                            error = None;
                            self.modal = Some(ActiveModal::LlamaServerCacheInput { input, error });
                        }
                        TextAction::Ignored => {
                            self.modal = Some(ActiveModal::LlamaServerCacheInput { input, error });
                        }
                    },
                }
                true
            }
            ActiveModal::LlamaServerCacheCleanConfirm => {
                match key.code {
                    KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
                        self.pending_session_actions
                            .push(PendingSessionAction::CleanLlamaServerCache);
                        self.status_notice = Some("Cleaning llama-server cache...".to_string());
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX });
                    }
                    KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                        self.modal = Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX });
                    }
                    _ => {
                        self.modal = Some(ActiveModal::LlamaServerCacheCleanConfirm);
                    }
                }
                true
            }
            ActiveModal::LlamaPresetDeleteConfirm { model_id } => {
                match key.code {
                    KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
                        self.pending_session_actions.push(
                            PendingSessionAction::RemoveLlamaServerModel {
                                model_id: model_id.clone(),
                            },
                        );
                        self.status_notice =
                            Some(format!("Removing [{model_id}] from models.ini..."));
                        self.open_model_input();
                    }
                    KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                        self.open_model_input();
                    }
                    _ => {
                        self.modal = Some(ActiveModal::LlamaPresetDeleteConfirm { model_id });
                    }
                }
                true
            }
            ActiveModal::HfDirInput {
                mut input,
                mut error,
                return_to,
            } => {
                match key.code {
                    KeyCode::Esc => {
                        self.open_hf_models(None, return_to);
                    }
                    _ => match handle_text_key(&mut input, key, 256, false, false) {
                        TextAction::Submit => {
                            let raw = input.trim();
                            let arg = (!raw.is_empty()).then_some(raw);
                            match meerai_common::hf::validate_dir_override(arg) {
                                Ok(normalized) => {
                                    let notice = if normalized.is_some() {
                                        "Saving HF download directory override..."
                                    } else {
                                        "Clearing HF download directory override..."
                                    };
                                    self.pending_session_actions.push(
                                        PendingSessionAction::SetHfDownloadDir {
                                            download_dir: normalized,
                                        },
                                    );
                                    self.status_notice = Some(notice.to_string());
                                    self.open_hf_models(None, return_to);
                                }
                                Err(err) => {
                                    error = Some(err.to_string());
                                    self.modal = Some(ActiveModal::HfDirInput {
                                        input,
                                        error,
                                        return_to,
                                    });
                                }
                            }
                        }
                        TextAction::Edited => {
                            error = None;
                            self.modal = Some(ActiveModal::HfDirInput {
                                input,
                                error,
                                return_to,
                            });
                        }
                        TextAction::Ignored => {
                            self.modal = Some(ActiveModal::HfDirInput {
                                input,
                                error,
                                return_to,
                            });
                        }
                    },
                }
                true
            }
            ActiveModal::HfModelDeleteConfirm {
                repo_id,
                model_id,
                return_to,
            } => {
                match key.code {
                    KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
                        self.pending_session_actions
                            .push(PendingSessionAction::DeleteHfModel {
                                repo_id: repo_id.clone(),
                            });
                        self.status_notice = Some(format!("Deleting local HF repo {repo_id}..."));
                        self.open_hf_models(None, return_to);
                    }
                    KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                        self.open_hf_models(None, return_to);
                    }
                    _ => {
                        self.modal = Some(ActiveModal::HfModelDeleteConfirm {
                            repo_id,
                            model_id,
                            return_to,
                        });
                    }
                }
                true
            }
            ActiveModal::HfModels {
                mut tab,
                mut selected,
                mut repo,
                mut include,
                mut target_dir,
                mut field,
                mut error,
                mut scroll,
                return_to,
            } => {
                let running = self
                    .hf_download_status
                    .as_ref()
                    .is_some_and(|s| s.state.is_running());
                let models: Vec<meerai_common::hf::HfLocalModel> = self
                    .hf_library
                    .as_ref()
                    .map(|l| l.models.clone())
                    .unwrap_or_default();
                let close_or_return = |app: &mut AppState| match return_to {
                    HfModalReturn::None => app.modal = None,
                    HfModalReturn::ProviderSelect => app.open_provider_select(),
                    HfModalReturn::ModelInput => app.open_model_input(),
                    HfModalReturn::LlamaServerLogs => {
                        app.modal = Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX });
                    }
                };

                if tab == HfModalTab::Download && running {
                    let max_fallback = self
                        .hf_download_status
                        .as_ref()
                        .map(|s| s.recent_logs.len().saturating_sub(1))
                        .unwrap_or(0);
                    match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => {
                            close_or_return(self);
                            return true;
                        }
                        KeyCode::Char('1') => {
                            tab = HfModalTab::Library;
                        }
                        KeyCode::Char('r') => {
                            self.pending_session_actions
                                .push(PendingSessionAction::LoadHfDownloadStatus);
                        }
                        KeyCode::Char('x') => {
                            self.pending_session_actions
                                .push(PendingSessionAction::CancelHfDownload);
                            self.status_notice =
                                Some("Cancelling Hugging Face download...".to_string());
                            scroll = usize::MAX;
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            scroll = scroll.min(max_fallback).saturating_sub(1);
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            scroll = scroll.min(max_fallback).saturating_add(1);
                        }
                        KeyCode::PageUp => {
                            scroll = scroll.min(max_fallback).saturating_sub(10);
                        }
                        KeyCode::PageDown => {
                            scroll = scroll.min(max_fallback).saturating_add(10);
                        }
                        KeyCode::Home | KeyCode::Char('g') => {
                            scroll = 0;
                        }
                        KeyCode::End | KeyCode::Char('G') => {
                            scroll = usize::MAX;
                        }
                        _ => {}
                    }
                    self.modal = Some(ActiveModal::HfModels {
                        tab,
                        selected,
                        repo,
                        include,
                        target_dir,
                        field,
                        error,
                        scroll,
                        return_to,
                    });
                    return true;
                }

                if tab == HfModalTab::Library {
                    let clamped_sel = if models.is_empty() {
                        0
                    } else {
                        selected.min(models.len() - 1)
                    };
                    match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => {
                            close_or_return(self);
                            return true;
                        }
                        KeyCode::Char('d') | KeyCode::Char('2') | KeyCode::Tab => {
                            tab = HfModalTab::Download;
                            error = None;
                        }
                        KeyCode::Char('r') => {
                            self.pending_session_actions
                                .push(PendingSessionAction::LoadHfModels);
                            self.pending_session_actions
                                .push(PendingSessionAction::LoadHfDownloadStatus);
                        }
                        KeyCode::Char('c') => {
                            let initial = self
                                .hf_library
                                .as_ref()
                                .and_then(|l| l.download_dir_override.clone())
                                .unwrap_or_default();
                            self.modal = Some(ActiveModal::HfDirInput {
                                input: TextInput::new(initial),
                                error: None,
                                return_to,
                            });
                            return true;
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            if !models.is_empty() {
                                selected = if clamped_sel == 0 {
                                    models.len() - 1
                                } else {
                                    clamped_sel - 1
                                };
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if !models.is_empty() {
                                selected = (clamped_sel + 1) % models.len();
                            }
                        }
                        KeyCode::Char('a') => {
                            if let Some(model) = models.get(clamped_sel) {
                                if model.format == meerai_common::hf::HfModelFormat::Mlx {
                                    self.mlx_server_busy = true;
                                    self.pending_session_actions.push(
                                        PendingSessionAction::StartMlxServer {
                                            model: Some(model.model_path.clone()),
                                        },
                                    );
                                    self.status_notice =
                                        Some(format!("Starting mlx-serve with {}...", model.id));
                                } else {
                                    let preset = meerai_common::llama_cpp::LlamaCppModelPreset {
                                        id: model.id.clone(),
                                        model: Some(model.model_path.clone()),
                                        model_draft: model.draft_path.clone(),
                                        shard: (!model.shards.is_empty())
                                            .then(|| model.shards.join(",")),
                                        mmproj: model.mmproj_path.clone(),
                                        ..Default::default()
                                    };
                                    self.pending_session_actions.push(
                                        PendingSessionAction::UpsertLlamaServerModel { preset },
                                    );
                                    self.status_notice = Some(format!(
                                        "Added [{}] to llama-cpp models.ini",
                                        model.id
                                    ));
                                }
                            }
                        }
                        KeyCode::Char('o') => {
                            if let Some(model) = models.get(clamped_sel) {
                                self.select_provider_and_model("ollama", &model.ollama_ref);
                                self.status_notice = Some(format!(
                                    "Selected ollama/{} (ensure pulled/served)",
                                    model.ollama_ref
                                ));
                                self.modal = None;
                                return true;
                            }
                        }
                        KeyCode::Char('u') | KeyCode::Enter => {
                            if let Some(model) = models.get(clamped_sel) {
                                let active_provider = self.tab().active_provider.clone();
                                let is_ollama = active_provider == "ollama"
                                    || self
                                        .runtime
                                        .read()
                                        .ok()
                                        .and_then(|rt| {
                                            rt.catalog
                                                .provider(&active_provider)
                                                .map(|p| p.adapter == "ollama")
                                        })
                                        .unwrap_or(false);
                                if is_ollama {
                                    self.select_provider_and_model(
                                        &active_provider,
                                        &model.ollama_ref,
                                    );
                                } else {
                                    self.select_provider_and_model(&active_provider, &model.id);
                                }
                                self.modal = None;
                                return true;
                            }
                        }
                        KeyCode::Char('x') => {
                            if let Some(model) = models.get(clamped_sel) {
                                if model.source == meerai_common::hf::HfModelSource::LocalDir {
                                    self.modal = Some(ActiveModal::HfModelDeleteConfirm {
                                        repo_id: model.repo_id.clone(),
                                        model_id: model.id.clone(),
                                        return_to,
                                    });
                                    return true;
                                }
                                error = Some(
                                    "Only local-models downloads can be deleted here.".to_string(),
                                );
                            }
                        }
                        _ => {}
                    }
                    self.modal = Some(ActiveModal::HfModels {
                        tab,
                        selected,
                        repo,
                        include,
                        target_dir,
                        field,
                        error,
                        scroll,
                        return_to,
                    });
                    return true;
                }

                match key.code {
                    KeyCode::Esc => {
                        if running {
                            close_or_return(self);
                        } else {
                            tab = HfModalTab::Library;
                            error = None;
                            self.modal = Some(ActiveModal::HfModels {
                                tab,
                                selected,
                                repo,
                                include,
                                target_dir,
                                field,
                                error,
                                scroll,
                                return_to,
                            });
                        }
                        return true;
                    }
                    KeyCode::Tab => {
                        field = (field + 1) % 3;
                    }
                    KeyCode::BackTab => {
                        field = (field + 2) % 3;
                    }
                    KeyCode::Char('l') if has_ctrl => {
                        tab = HfModalTab::Library;
                        error = None;
                    }
                    _ => {
                        let active = match field {
                            0 => &mut repo,
                            1 => &mut include,
                            _ => &mut target_dir,
                        };
                        match handle_text_key(active, key, 256, false, false) {
                            TextAction::Submit => {
                                let include_pats: Vec<String> = include
                                    .text
                                    .split(|c: char| c == ',' || c.is_whitespace())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string)
                                    .collect();
                                let td = target_dir.trim();
                                let req = meerai_common::hf::HfDownloadRequest {
                                    repo_id: repo.trim().to_string(),
                                    include: include_pats,
                                    revision: None,
                                    target_dir: (!td.is_empty()).then(|| td.to_string()),
                                };
                                match meerai_common::hf::validate_hf_download_request(&req) {
                                    Ok(valid) => {
                                        self.pending_session_actions.push(
                                            PendingSessionAction::StartHfDownload {
                                                request: valid,
                                            },
                                        );
                                        self.status_notice =
                                            Some("Starting Hugging Face download...".to_string());
                                        error = None;
                                        scroll = usize::MAX;
                                    }
                                    Err(err) => {
                                        error = Some(err.to_string());
                                    }
                                }
                            }
                            TextAction::Edited => {
                                error = None;
                            }
                            TextAction::Ignored => {}
                        }
                    }
                }
                self.modal = Some(ActiveModal::HfModels {
                    tab,
                    selected,
                    repo,
                    include,
                    target_dir,
                    field,
                    error,
                    scroll,
                    return_to,
                });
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
                    KeyCode::Char('r') if has_ctrl => {
                        let provider = self.tab().active_provider.clone();
                        let can_probe = self
                            .runtime
                            .read()
                            .ok()
                            .is_some_and(|rt| rt.can_probe_provider(&provider));
                        if can_probe {
                            self.model_probe = ModelProbeState::Probing;
                            self.pending_session_actions.push(
                                PendingSessionAction::ProbeProviderModels {
                                    provider_id: provider.clone(),
                                },
                            );
                            if provider == "llama-cpp" {
                                self.pending_session_actions
                                    .push(PendingSessionAction::LoadLlamaServerStatus);
                            }
                            if provider == "mlx" {
                                self.pending_session_actions
                                    .push(PendingSessionAction::LoadMlxServerStatus);
                            }
                            self.status_notice = Some(format!("Probing {provider}..."));
                        }
                    }
                    KeyCode::Char('l')
                        if has_ctrl
                            && matches!(
                                self.tab().active_provider.as_str(),
                                "llama-cpp" | "mlx"
                            ) =>
                    {
                        self.open_local_servers(LocalServersReturn::ModelInput);
                        return true;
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
                            if provider_id == "llama-cpp" {
                                self.modal = Some(ActiveModal::LlamaPresetDeleteConfirm {
                                    model_id: target_model,
                                });
                                return true;
                            }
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
                                    context_window.text.retain(|c| {
                                        c.is_ascii_digit() || matches!(c, 'k' | 'K' | 'm' | 'M')
                                    });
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
                    let parsed_window = meerai_common::providers::parse_context_window_tokens(
                        context_window.trim(),
                    )
                    .map_err(|err| err.to_string());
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
                                let probed_window = self
                                    .probed_models
                                    .get(&target_provider)
                                    .and_then(|list| list.iter().find(|m| m.id == target_model))
                                    .and_then(|m| m.context_window.or(m.n_ctx_train));
                                {
                                    let mut rt = self.runtime_write();
                                    rt.set_model_context_window(
                                        &target_provider,
                                        &target_model,
                                        window.or(probed_window),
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
