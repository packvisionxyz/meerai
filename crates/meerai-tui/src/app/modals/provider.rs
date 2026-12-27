use super::*;

impl AppState {
    pub(crate) fn reopen_provider_select_for(&mut self, provider_id: &str) {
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
    }
    pub(crate) fn activate_provider_at(&mut self, filter: &str, selected: usize) {
        let providers = self.filtered_providers(filter);
        if let Some((provider, status)) = providers.get(selected) {
            self.open_provider_connect(provider, status);
        } else {
            self.modal = Some(ActiveModal::ProviderSelect {
                filter: TextInput::new(filter),
                selected,
            });
        }
    }
    pub(crate) fn provider_connection_options(
        &self,
        provider_id: &str,
        status: &KeyStatus,
    ) -> Vec<ProviderConnectionAction> {
        let is_custom = !meerai_common::providers::is_bundled_provider(provider_id);
        let requires_credential = {
            let rt = self.runtime.read().unwrap();
            rt.catalog
                .provider(provider_id)
                .is_none_or(|p| p.auth.requires_credential())
        };
        ProviderConnectionAction::options_for(status, is_custom, requires_credential)
    }

    pub(crate) fn open_provider_connect(&mut self, provider: &ProviderInfo, status: &KeyStatus) {
        let is_custom = !meerai_common::providers::is_bundled_provider(&provider.id);
        if is_custom || (status.is_configured() && provider.auth.requires_credential()) {
            self.modal = Some(ActiveModal::ProviderConnection {
                provider_id: provider.id.clone(),
                provider_name: provider.display_name.clone(),
                status: status.clone(),
                selected: 0,
            });
            return;
        }
        match provider.auth {
            ProviderAuthKind::None => {
                self.activate_provider_only(&provider.id);
                self.open_model_input();
            }
            ProviderAuthKind::ApiKey => self.open_api_key_input(provider, status),
            ProviderAuthKind::OAuth => self.begin_chatgpt_login(provider),
            ProviderAuthKind::Either => {
                self.modal = Some(ActiveModal::AuthMethodSelect {
                    provider_id: provider.id.clone(),
                    provider_name: provider.display_name.clone(),
                    selected: 0,
                });
            }
        }
    }
    pub(crate) fn apply_provider_connection_action(
        &mut self,
        provider_id: &str,
        provider_name: &str,
        status: &KeyStatus,
        selected: usize,
    ) {
        let Some(action) = self
            .provider_connection_options(provider_id, status)
            .get(selected)
            .copied()
        else {
            return;
        };
        match action {
            ProviderConnectionAction::Next => {
                self.activate_provider_only(provider_id);
                self.open_model_input();
            }
            ProviderConnectionAction::EditCustom => {
                let provider = {
                    let rt = self.runtime.read().unwrap();
                    rt.catalog.provider(provider_id).cloned()
                };
                self.open_custom_provider(provider.as_ref());
            }
            ProviderConnectionAction::DeleteCustom => {
                self.modal = Some(ActiveModal::CustomProviderDeleteConfirm {
                    provider_id: provider_id.to_string(),
                    provider_name: provider_name.to_string(),
                });
            }
            ProviderConnectionAction::Update => {
                let provider = {
                    let rt = self.runtime.read().unwrap();
                    rt.catalog.provider(provider_id).cloned()
                };
                let Some(provider) = provider else {
                    self.modal = None;
                    return;
                };
                match provider.auth {
                    ProviderAuthKind::ApiKey => self.open_api_key_input(&provider, status),
                    ProviderAuthKind::OAuth => self.begin_chatgpt_login(&provider),
                    ProviderAuthKind::Either => {
                        self.modal = Some(ActiveModal::AuthMethodSelect {
                            provider_id: provider.id.clone(),
                            provider_name: provider.display_name.clone(),
                            selected: 0,
                        });
                    }
                    ProviderAuthKind::None => self.open_model_input(),
                }
            }
            ProviderConnectionAction::Remove => match self.secrets.delete_credential(provider_id) {
                Ok(()) => {
                    self.invalidate_key_status();
                    self.status_notice = Some(format!("Removed credential for {provider_id}"));
                    self.reopen_provider_select_for(provider_id);
                }
                Err(error) => {
                    self.status_notice = Some(format!("Failed to remove credential: {error:#}"));
                    self.modal = Some(ActiveModal::ProviderConnection {
                        provider_id: provider_id.to_string(),
                        provider_name: provider_name.to_string(),
                        status: status.clone(),
                        selected,
                    });
                }
            },
        }
    }
    pub(crate) fn open_api_key_input(&mut self, provider: &ProviderInfo, status: &KeyStatus) {
        let saved_url = {
            let rt = self.runtime.read().unwrap();
            rt.base_urls.get(&provider.id).cloned().unwrap_or_default()
        };
        self.modal = Some(ActiveModal::ApiKeyInput {
            provider_id: provider.id.clone(),
            provider_name: provider.display_name.clone(),
            api_key: TextInput::default(),
            base_url: TextInput::new(saved_url),
            editing_base_url: false,
            existing_key_status: status.clone(),
            error: None,
        });
    }
    pub(crate) fn choose_auth_method(&mut self, provider_id: &str, selected: usize) {
        if selected == 0 {
            let provider = {
                let rt = self.runtime.read().unwrap();
                rt.catalog.provider(provider_id).cloned()
            };
            let Some(provider) = provider else {
                self.modal = None;
                return;
            };
            self.begin_chatgpt_login(&provider);
            return;
        }
        let provider = {
            let rt = self.runtime.read().unwrap();
            rt.catalog.provider(provider_id).cloned()
        };
        let Some(provider) = provider else {
            self.modal = None;
            return;
        };
        let status = self.cached_key_status(&provider);
        self.open_api_key_input(&provider, &status);
    }
    pub(crate) fn begin_chatgpt_login(&mut self, provider: &ProviderInfo) {
        self.activate_provider_only(&provider.id);
        self.modal = Some(ActiveModal::ChatGptLogin {
            provider_id: provider.id.clone(),
            provider_name: provider.display_name.clone(),
            url: None,
            input: TextInput::default(),
            error: None,
            busy: true,
        });
        self.pending_login_request = Some(provider.id.clone());
    }
    pub fn apply_login_started(&mut self, url: String) {
        if let Some(ActiveModal::ChatGptLogin {
            url: slot, busy, ..
        }) = &mut self.modal
        {
            *slot = Some(url);
            *busy = false;
        }
    }
    pub fn apply_login_failed(&mut self, message: String) {
        self.login_input = None;
        self.login_cancel = None;
        self.status_notice = Some(message.clone());
        if let Some(ActiveModal::ChatGptLogin { error, busy, .. }) = &mut self.modal {
            *error = Some(message);
            *busy = false;
        }
    }
    pub fn apply_login_succeeded(&mut self, provider_id: &str, account: Option<String>) {
        self.login_input = None;
        self.login_cancel = None;
        self.modal = None;
        self.invalidate_key_status();
        self.reload_settings_from_disk();
        self.activate_provider_only(provider_id);
        self.settings.active_provider = Some(provider_id.to_string());
        self.open_model_input();
        self.status_notice = Some(match account {
            Some(account) => format!("Signed in with ChatGPT as {account}"),
            None => "Signed in with ChatGPT".to_string(),
        });
    }
    pub(crate) fn cancel_chatgpt_login(&mut self) {
        self.pending_login_request = None;
        self.login_input = None;
        self.login_cancel = None;
        self.modal = None;
        self.status_notice = Some("ChatGPT sign-in cancelled".to_string());
    }
    pub(crate) fn activate_provider_only(&mut self, provider_id: &str) {
        let canonical = canonical_provider_id(provider_id);
        let current_model = self.tab().model.clone();
        let switching_provider = self.tab().active_provider != canonical;
        self.tab_mut().active_provider = canonical.clone();
        self.settings.active_provider = Some(canonical.clone());

        let (spec, next_model) = {
            let mut rt = self.runtime.write().unwrap();
            rt.active_provider = canonical.clone();

            let candidate = self
                .settings
                .provider_model(&canonical)
                .map(str::to_string)
                .or_else(|| rt.catalog.default_model_for_provider(&canonical))
                .or_else(|| {
                    (!switching_provider && !current_model.trim().is_empty())
                        .then_some(current_model)
                })
                .unwrap_or_default();

            let spec = (!candidate.is_empty())
                .then(|| rt.catalog.format_genai_spec(&canonical, &candidate));
            (spec, candidate)
        };

        let context_window_tokens = self.model_context_window(&canonical, &next_model);
        let effort_levels = {
            let rt = self.runtime.read().unwrap();
            rt.catalog.effort_levels_for(&canonical, &next_model)
        };

        self.tab_mut().model = next_model.clone();
        self.settings.active_model = (!next_model.is_empty()).then_some(next_model.clone());
        self.sync_completion_models();
        self.persist_settings();
        if canonical == "llama-cpp"
            && !next_model.is_empty()
            && let Some(dir) = self.config_dir.as_deref()
            && let Err(err) = meerai_common::llama_cpp::mark_model_load_on_startup(dir, &next_model)
        {
            self.status_notice = Some(format!(
                "Failed to mark {next_model} load-on-startup: {err}"
            ));
        }
        if let Some(spec) = spec {
            let _ = self.tab().cmd_tx.send(AgentCommand::SetModel {
                model: spec,
                provider: Some(canonical.clone()),
                context_window_tokens,
                effort_levels,
            });
        }
        self.send_plan_usage(&canonical);
    }
    pub(crate) fn select_provider_and_model(&mut self, provider_id: &str, model_id: &str) {
        let canonical = canonical_provider_id(provider_id);
        let clean_model = model_id.trim().to_string();
        self.tab_mut().active_provider = canonical.clone();
        self.tab_mut().model = clean_model.clone();
        self.settings
            .record_provider_model(&canonical, &clean_model);
        self.settings.active_model = Some(clean_model.clone());

        let spec = {
            let mut rt = self.runtime.write().unwrap();
            rt.active_provider = canonical.clone();
            rt.catalog.format_genai_spec(&canonical, &clean_model)
        };

        self.sync_completion_models();
        self.persist_settings();
        if canonical == "llama-cpp"
            && let Some(dir) = self.config_dir.as_deref()
            && let Err(err) =
                meerai_common::llama_cpp::mark_model_load_on_startup(dir, &clean_model)
        {
            self.status_notice = Some(format!(
                "Failed to mark {clean_model} load-on-startup: {err}"
            ));
        }
        let context_window_tokens = self.model_context_window(&canonical, &clean_model);
        let effort_levels = {
            let rt = self.runtime.read().unwrap();
            rt.catalog.effort_levels_for(&canonical, &clean_model)
        };
        let _ = self.tab().cmd_tx.send(AgentCommand::SetModel {
            model: spec.clone(),
            provider: Some(canonical.clone()),
            context_window_tokens,
            effort_levels,
        });
        self.send_plan_usage(&canonical);
        let session_id = {
            let tab = self.tab_mut();
            tab.transcript.push(TranscriptEntry::System {
                text: format!("Active model: {canonical}/{clean_model}"),
            });
            tab.session_id.clone()
        };
        if let Some(reg) = &self.registry {
            reg.note_tui_model(&session_id, &canonical, &spec);
        }
    }
    pub(crate) fn open_provider_select(&mut self) {
        let active_provider = self.tab().active_provider.clone();
        let selected = {
            let rt = self.runtime.read().unwrap();
            rt.catalog
                .providers()
                .iter()
                .position(|p| p.id == active_provider)
                .unwrap_or(0)
        };
        self.modal = Some(ActiveModal::ProviderSelect {
            filter: TextInput::default(),
            selected,
        });
    }

    pub(crate) fn open_custom_provider(&mut self, editing: Option<&ProviderInfo>) {
        let effort = self
            .tab()
            .sampling_effort
            .or(self.context_effort)
            .or_else(|| self.settings.context.as_ref().and_then(|c| c.effort))
            .unwrap_or_default();
        let temp = self
            .settings
            .context
            .as_ref()
            .and_then(|c| c.temperature)
            .map(|t| format!("{:.2}", t.value()))
            .unwrap_or_default();

        let panel = if let Some(provider) = editing {
            let saved_url = {
                let rt = self.runtime.read().unwrap();
                rt.effective_base_url(provider).unwrap_or_default()
            };
            let adapter_idx = meerai_common::providers::CUSTOM_PROVIDER_ADAPTERS
                .iter()
                .position(|(id, _)| *id == provider.adapter)
                .unwrap_or(0);
            let model = self
                .current_or_default_model(&provider.id)
                .unwrap_or_default();
            let context_window = self
                .settings
                .model_context_window(&provider.id, &model)
                .map(|tokens| tokens.to_string())
                .unwrap_or_default();
            CustomProviderPanel {
                editing_id: Some(provider.id.clone()),
                name: TextInput::new(&provider.display_name),
                base_url: TextInput::new(saved_url),
                adapter_idx,
                api_key: TextInput::default(),
                model: TextInput::new(model),
                context_window: TextInput::new(context_window),
                effort,
                temperature: TextInput::new(temp),
                field: 0,
                error: None,
            }
        } else {
            CustomProviderPanel {
                editing_id: None,
                name: TextInput::default(),
                base_url: TextInput::default(),
                adapter_idx: 0,
                api_key: TextInput::default(),
                model: TextInput::default(),
                context_window: TextInput::default(),
                effort,
                temperature: TextInput::new(temp),
                field: 0,
                error: None,
            }
        };
        self.modal = Some(ActiveModal::CustomProvider(Box::new(panel)));
    }

    pub(crate) fn save_custom_provider_panel(
        &mut self,
        panel: &CustomProviderPanel,
    ) -> std::result::Result<(), String> {
        let temp_str = panel.temperature.trim();
        let parsed_temp = if temp_str.is_empty() || temp_str.eq_ignore_ascii_case("default") {
            None
        } else {
            Some(
                temp_str
                    .parse::<f32>()
                    .map_err(|_| "Temperature must be a number from 0.0 to 2.0.".to_string())?,
            )
        };
        let parsed_window =
            meerai_common::providers::parse_context_window_tokens(panel.context_window.trim())
                .map_err(|err| err.to_string())?;
        let adapter = meerai_common::providers::CUSTOM_PROVIDER_ADAPTERS
            .get(panel.adapter_idx)
            .map(|(id, _)| *id)
            .unwrap_or("openai")
            .to_string();
        let candidate_id = match panel.editing_id.as_deref() {
            Some(id) => id.to_string(),
            None => meerai_common::providers::normalize_custom_provider_id(panel.name.trim())
                .map_err(|err| err.to_string())?,
        };
        let has_existing_credential = self
            .secrets
            .read_credential(&candidate_id)
            .ok()
            .flatten()
            .is_some()
            || self.settings.provider_api_key(&candidate_id).is_some();

        let requires_api_key = if !panel.api_key.trim().is_empty() {
            Some(true)
        } else if let Some(id) = panel.editing_id.as_deref() {
            let rt = self.runtime.read().unwrap();
            Some(
                rt.catalog
                    .provider(id)
                    .is_some_and(|p| p.auth.requires_credential()),
            )
        } else {
            Some(false)
        };

        let validated = meerai_common::providers::validate_custom_provider_spec(
            meerai_common::providers::CustomProviderSpec {
                id: panel.editing_id.clone(),
                display_name: panel.name.text.clone(),
                adapter,
                base_url: panel.base_url.text.clone(),
                api_key: (!panel.api_key.trim().is_empty())
                    .then(|| panel.api_key.trim().to_string()),
                requires_api_key,
                model: (!panel.model.trim().is_empty()).then(|| panel.model.trim().to_string()),
                context_window_tokens: parsed_window,
                effort: Some(panel.effort),
                temperature: parsed_temp,
            },
            has_existing_credential,
        )
        .map_err(|err| err.to_string())?;

        let provider_id = validated.info.id.clone();
        if let Some(ref api_key) = validated.api_key {
            self.secrets
                .set_key(&provider_id, api_key)
                .map_err(|err| format!("{err:#}"))?;
            self.invalidate_key_status();
        }
        self.settings.upsert_custom_provider(
            &provider_id,
            Some(validated.info.display_name.clone()),
            Some(validated.info.adapter.clone()),
            Some(validated.base_url.clone()),
            Some(validated.requires_api_key),
            validated.model.as_deref(),
        );
        if let Some(model) = validated.model.as_deref() {
            self.settings.set_model_context_window(
                &provider_id,
                model,
                validated.context_window_tokens,
            );
        }
        {
            let context = self.settings.context.get_or_insert_with(Default::default);
            context.effort = validated.effort;
            context.temperature = validated.temperature;
        }
        {
            let mut rt = self.runtime.write().unwrap();
            rt.apply_custom_provider(validated.info.clone(), validated.base_url.clone());
            if let Some(model) = validated.model.as_deref() {
                rt.set_model_context_window(&provider_id, model, validated.context_window_tokens);
            }
        }
        self.persist_settings();

        if let Some(ref model) = validated.model {
            self.select_provider_and_model(&provider_id, model);
        } else {
            self.activate_provider_only(&provider_id);
        }

        let effort = validated.effort.unwrap_or(panel.effort);
        let effective_temp = validated
            .temperature
            .and_then(|t| t.effective())
            .unwrap_or_else(|| effort.default_temperature());
        self.context_effort = Some(effort);
        self.context_temperature = Some(effective_temp);
        self.tab_mut().sampling_effort = Some(effort);
        self.tab_mut().sampling_temperature = Some(effective_temp);
        let tab_id = self.tab().tab_id;
        self.pending_session_actions
            .push(PendingSessionAction::SetSampling {
                tab_id,
                effort: Some(effort),
                temperature: validated.temperature.and_then(|t| t.effective()),
            });
        self.pending_session_actions
            .push(PendingSessionAction::SyncContext);
        self.status_notice = Some(match validated.model.as_deref() {
            Some(model) => format!(
                "Saved {provider_id}/{model} · {} · temp {effective_temp:.2}",
                effort.label()
            ),
            None => format!(
                "Saved custom provider {provider_id} · {} · temp {effective_temp:.2}",
                effort.label()
            ),
        });
        Ok(())
    }

    pub(crate) fn delete_custom_provider(&mut self, provider_id: &str) {
        let canonical = canonical_provider_id(provider_id);
        if meerai_common::providers::is_bundled_provider(&canonical) {
            self.status_notice = Some(format!("Cannot delete built-in provider {canonical}"));
            self.reopen_provider_select_for(&canonical);
            return;
        }
        let _ = self.secrets.delete_credential(&canonical);
        self.invalidate_key_status();
        self.settings.remove_custom_provider(&canonical);
        let fallback_provider = {
            let mut rt = self.runtime.write().unwrap();
            rt.remove_custom_provider(&canonical);
            rt.active_provider.clone()
        };
        if self.tab().active_provider == canonical {
            self.activate_provider_only(&fallback_provider);
        } else {
            self.persist_settings();
        }
        self.status_notice = Some(format!("Deleted custom provider {canonical}"));
        self.open_provider_select();
    }
}
