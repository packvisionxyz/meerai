use super::completion::*;
use super::forms::*;
use super::misc::*;
use super::settings::*;
use super::types::*;
use super::views::*;
use super::*;

pub fn apply_providers_response(state: &mut AppState, providers: ProvidersResponse) {
    state.providers = Some(providers);
    update_completion(state);
}

pub fn forget_model(state: &mut AppState, provider: &str, model: &str) {
    if let Some(providers) = state.providers.as_mut()
        && let Some(list) = providers.recent_models.get_mut(provider)
    {
        list.retain(|m| m != model);
        if list.is_empty() {
            providers.recent_models.remove(provider);
        }
    }
    if let Some(t) = crate::transport::current() {
        t.update_settings(UpdateSettingsRequest {
            reset_theme: false,
            theme: None,
            context: None,
            session: None,
            sandbox: None,
            forget_model: Some(meerai_web_protocol::ForgetModelDto {
                provider: provider.to_owned(),
                model: model.to_owned(),
            }),
        });
    }
    set_status_notice(state, format!("Removed {provider}/{model}"));
}

pub fn open_provider_select(state: &mut AppState) {
    if let Some(t) = crate::transport::current() {
        t.fetch_providers();
    }
    state.modal = Some(ActiveModal::ProviderSelect {
        filter: TextBuffer::new(""),
        selected: 0,
    });
}

pub fn open_model_input(state: &mut AppState) {
    open_model_input_for(state, None, ProviderModalReturn::Close);
}

pub fn open_model_input_for(
    state: &mut AppState,
    provider_id: Option<String>,
    return_to: ProviderModalReturn,
) {
    if let Some(t) = crate::transport::current() {
        t.fetch_providers();
    }
    state.modal = Some(ActiveModal::ModelInput {
        filter: TextBuffer::new(""),
        provider_id,
        selected: 0,
        return_to,
        scope: ModelScope::Agent,
    });
}

pub fn open_hub_model_input(state: &mut AppState) {
    if let Some(t) = crate::transport::current() {
        t.hub_fetch_providers();
    }
    let provider_id =
        (!state.hub.session.provider.is_empty()).then(|| state.hub.session.provider.clone());
    state.modal = Some(ActiveModal::ModelInput {
        filter: TextBuffer::new(""),
        provider_id,
        selected: 0,
        return_to: ProviderModalReturn::Close,
        scope: ModelScope::Hub,
    });
}

pub type ModelPickerScope = (
    Option<String>,
    Vec<ProviderItemDto>,
    Option<(String, String)>,
    ProviderModalReturn,
);

pub fn model_scope(state: &AppState) -> ModelPickerScope {
    let (provider_id, return_to, scope) = match &state.modal {
        Some(ActiveModal::ModelInput {
            provider_id,
            return_to,
            scope,
            ..
        }) => (provider_id.clone(), *return_to, *scope),
        _ => (None, ProviderModalReturn::Close, ModelScope::Agent),
    };
    let (catalog, active_pair) = match scope {
        ModelScope::Hub => {
            let pair = (
                state.hub.session.provider.clone(),
                state.hub.session.model.clone(),
            );
            let pair = (!pair.0.is_empty() || !pair.1.is_empty()).then_some(pair);
            (state.hub.providers.as_ref(), pair)
        }
        ModelScope::Agent => (
            state.providers.as_ref(),
            state
                .active_session()
                .map(|session| (session.provider.clone(), session.model.clone())),
        ),
    };
    (
        provider_id,
        catalog.map(|c| c.providers.clone()).unwrap_or_default(),
        active_pair,
        return_to,
    )
}

pub fn use_model_choice(store: crate::store::StoreHandle, target: Option<(String, String)>) {
    let (scope, session, workspace, effort, temperature, ws_sampling) =
        store.with(|s| match &s.modal {
            Some(ActiveModal::ModelInput {
                scope: ModelScope::Hub,
                ..
            }) => {
                let ws_sampling = s
                    .hub
                    .selected_workspace
                    .as_deref()
                    .map(|ws| crate::state::workspace_default_sampling(&s.hub, ws))
                    .unwrap_or((None, None));
                (
                    ModelScope::Hub,
                    s.hub.session.session_id.clone(),
                    s.hub.selected_workspace.clone(),
                    s.hub.session.effort,
                    s.hub.session.temperature,
                    ws_sampling,
                )
            }
            _ => (
                ModelScope::Agent,
                s.active_session_id.clone(),
                None,
                None,
                None,
                (None, None),
            ),
        });
    if let (Some((provider, model)), Some(t)) = (target, crate::transport::current()) {
        match scope {
            ModelScope::Hub => {
                if let Some(id) = session {
                    t.hub_set_session_model(id, provider, model, effort, temperature);
                } else if let Some(ws) = workspace {
                    store.update(|s| {
                        s.hub.session.provider = provider.clone();
                        s.hub.session.model = model.clone();
                        s.hub.session.version = s.hub.session.version.wrapping_add(1);
                    });
                    t.hub_update_workspace_models(
                        meerai_web_protocol::hub::UpdateWorkspaceModelsRequest {
                            workspace: ws,
                            default_provider: Some(provider),
                            default_model: Some(model),
                            default_effort: ws_sampling.0,
                            default_temperature: ws_sampling.1,
                            apply_to_agents: false,
                        },
                    );
                }
            }
            ModelScope::Agent => {
                if let Some(id) = session {
                    t.set_model(id, provider, model);
                }
            }
        }
    }
    store.update(|s| s.modal = None);
}

pub fn return_from_provider_modal(state: &mut AppState, return_to: ProviderModalReturn) {
    match return_to {
        ProviderModalReturn::Close => state.modal = None,
        ProviderModalReturn::ProviderSelect => open_provider_select(state),
        ProviderModalReturn::SettingsConnections => {
            open_settings(state, Some(SettingsSection::Connections));
        }
    }
}

pub fn activate_provider_from_modal(
    state: &mut AppState,
    provider: ProviderItemDto,
    return_to: ProviderModalReturn,
) {
    if provider.configured {
        state.modal = Some(ActiveModal::ProviderConnection {
            provider_id: provider.id,
            provider_name: provider.display_name,
            auth_kind: provider.auth_kind,
            status_badge: provider.status_badge,
            configured: provider.configured,
            base_url: provider.base_url,
            env_vars: provider.env_vars,
            default_model: provider.default_model,
            return_to,
            selected: 0,
        });
        return;
    }
    match provider.auth_kind {
        meerai_web_protocol::AuthKindDto::None => {
            open_model_input_for(state, Some(provider.id), return_to);
        }
        meerai_web_protocol::AuthKindDto::ApiKey => {
            open_api_key_modal(state, &provider, return_to);
        }
        meerai_web_protocol::AuthKindDto::OAuth => {
            start_oauth_modal(state, &provider, return_to);
        }
        meerai_web_protocol::AuthKindDto::Either => {
            state.modal = Some(ActiveModal::AuthMethodSelect {
                provider_id: provider.id,
                provider_name: provider.display_name,
                return_to,
                selected: 0,
            });
        }
    }
}

pub fn open_provider_model_select(
    state: &mut AppState,
    provider_id: String,
    return_to: ProviderModalReturn,
) {
    open_model_input_for(state, Some(provider_id), return_to);
}

pub fn open_provider_credential_update(
    state: &mut AppState,
    provider: &ProviderItemDto,
    return_to: ProviderModalReturn,
) {
    match provider.auth_kind {
        meerai_web_protocol::AuthKindDto::None | meerai_web_protocol::AuthKindDto::ApiKey => {
            open_api_key_modal(state, provider, return_to);
        }
        meerai_web_protocol::AuthKindDto::OAuth => {
            start_oauth_modal(state, provider, return_to);
        }
        meerai_web_protocol::AuthKindDto::Either => {
            state.modal = Some(ActiveModal::AuthMethodSelect {
                provider_id: provider.id.clone(),
                provider_name: provider.display_name.clone(),
                return_to,
                selected: 0,
            });
        }
    }
}

pub fn is_removable_credential_badge(badge: &str) -> bool {
    matches!(badge, "saved" | "plan")
}

pub fn provider_for_model<'a>(
    providers: Option<&'a ProvidersResponse>,
    provider_id: &str,
) -> Option<&'a ProviderItemDto> {
    providers.and_then(|resp| resp.providers.iter().find(|p| p.id == provider_id))
}

pub fn is_recent_model(
    providers: Option<&ProvidersResponse>,
    provider_id: &str,
    model_id: &str,
) -> bool {
    providers
        .and_then(|resp| resp.recent_models.get(provider_id))
        .is_some_and(|list| list.iter().any(|m| m == model_id))
}

pub fn filtered_providers(
    providers: Option<&ProvidersResponse>,
    filter: &str,
) -> Vec<ProviderItemDto> {
    filtered_providers_sorted(providers, None, filter)
}

pub fn filtered_providers_sorted(
    providers: Option<&ProvidersResponse>,
    active_provider: Option<&str>,
    filter: &str,
) -> Vec<ProviderItemDto> {
    let Some(resp) = providers else {
        return Vec::new();
    };
    let q = filter.trim().to_ascii_lowercase();
    let mut items: Vec<ProviderItemDto> = resp
        .providers
        .iter()
        .filter(|p| {
            q.is_empty()
                || p.id.to_ascii_lowercase().contains(&q)
                || p.display_name.to_ascii_lowercase().contains(&q)
                || p.adapter.to_ascii_lowercase().contains(&q)
                || p.status_badge.to_ascii_lowercase().contains(&q)
        })
        .cloned()
        .collect();
    items.sort_by_key(|p| {
        let is_active = active_provider.is_some_and(|a| a == p.id);
        let is_default = resp.default_provider.as_deref() == Some(p.id.as_str());
        (!is_active, !p.configured, !is_default)
    });
    items
}

pub fn filtered_models(
    providers: Option<&ProvidersResponse>,
    provider_filter: Option<&str>,
    filter: &str,
) -> Vec<ModelItemDto> {
    filtered_models_sorted(providers, provider_filter, None, filter)
}

pub fn complete_model_filter(state: &mut AppState, model_id: &str) {
    if let Some(ActiveModal::ModelInput {
        filter, selected, ..
    }) = &mut state.modal
    {
        filter.replace_text(model_id.to_string());
        *selected = 0;
    }
}

pub fn filtered_models_sorted(
    providers: Option<&ProvidersResponse>,
    provider_filter: Option<&str>,
    active_provider: Option<&str>,
    filter: &str,
) -> Vec<ModelItemDto> {
    let Some(resp) = providers else {
        return Vec::new();
    };
    let mut combined = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    for m in &resp.models {
        if seen.insert((m.provider.clone(), m.id.clone())) {
            combined.push(m.clone());
        }
    }
    for (provider, recent) in &resp.recent_models {
        for model_id in recent {
            if seen.insert((provider.clone(), model_id.clone())) {
                combined.push(ModelItemDto {
                    id: model_id.clone(),
                    provider: provider.clone(),
                    display_name: model_id.clone(),
                    context_window_tokens: None,
                    max_output_tokens: None,
                    supports_reasoning: true,
                    supports_vision: false,
                    supports_tools: true,
                    is_custom: true,
                });
            }
        }
    }
    for provider in &resp.providers {
        if let Some(model_id) = &provider.default_model
            && !model_id.trim().is_empty()
            && seen.insert((provider.id.clone(), model_id.clone()))
        {
            combined.push(ModelItemDto {
                id: model_id.clone(),
                provider: provider.id.clone(),
                display_name: model_id.clone(),
                context_window_tokens: None,
                max_output_tokens: None,
                supports_reasoning: true,
                supports_vision: false,
                supports_tools: true,
                is_custom: false,
            });
        }
    }

    let q = filter.trim().to_ascii_lowercase();
    let mut items: Vec<ModelItemDto> = combined
        .into_iter()
        .filter(|m| {
            provider_filter.is_none_or(|p| m.provider == p || q.contains('/'))
                && (q.is_empty()
                    || m.id.to_ascii_lowercase().contains(&q)
                    || m.display_name.to_ascii_lowercase().contains(&q)
                    || format!("{}/{}", m.provider, m.id)
                        .to_ascii_lowercase()
                        .contains(&q))
        })
        .collect();

    let configured_map: HashMap<&str, bool> = resp
        .providers
        .iter()
        .map(|p| (p.id.as_str(), p.configured))
        .collect();
    let default_map: HashMap<&str, &str> = resp
        .providers
        .iter()
        .filter_map(|p| p.default_model.as_deref().map(|d| (p.id.as_str(), d)))
        .collect();

    items.sort_by_key(|m| {
        let scope_tier = match provider_filter {
            Some(p) => {
                if m.provider == p {
                    0u8
                } else {
                    1
                }
            }
            None => {
                let is_active = active_provider.is_some_and(|a| a == m.provider);
                let is_configured = configured_map
                    .get(m.provider.as_str())
                    .copied()
                    .unwrap_or(false);
                if is_active {
                    0
                } else if is_configured {
                    1
                } else {
                    2
                }
            }
        };
        let recent_rank = resp
            .recent_models
            .get(&m.provider)
            .and_then(|list| list.iter().position(|r| r == &m.id))
            .unwrap_or(usize::MAX);
        let is_default = default_map
            .get(m.provider.as_str())
            .is_some_and(|d| *d == m.id);
        let query_rank = if q.is_empty() || m.id.to_ascii_lowercase().starts_with(&q) {
            0u8
        } else {
            1
        };
        (query_rank, scope_tier, recent_rank, !is_default)
    });
    items
}

pub fn resolve_model_input_target(
    state: &AppState,
    provider_scope: Option<&str>,
    raw: &str,
) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let fallback = provider_scope
        .map(str::to_owned)
        .or_else(|| state.active_session().map(|s| s.provider.clone()))
        .or_else(|| {
            state
                .providers
                .as_ref()
                .and_then(|p| p.default_provider.clone())
        })
        .unwrap_or_else(|| "openai".to_owned());
    Some(parse_provider_model_arg(trimmed, &fallback))
}

pub fn custom_model_candidate(
    state: &AppState,
    provider_scope: Option<&str>,
    filter: &str,
    models: &[ModelItemDto],
) -> Option<(String, String)> {
    let (provider, model) = resolve_model_input_target(state, provider_scope, filter)?;
    let exact = models
        .iter()
        .any(|m| m.provider == provider && m.id == model);
    (!exact).then_some((provider, model))
}

pub fn custom_model_candidate_for(
    providers: Option<&ProvidersResponse>,
    provider_scope: Option<&str>,
    active_provider: Option<&str>,
    raw: &str,
    models: &[ModelItemDto],
) -> Option<(String, String)> {
    let trimmed = raw.trim();
    let (provider, model) = if let Some((p, m)) = trimmed.split_once('/')
        && !p.trim().is_empty()
        && !m.trim().is_empty()
    {
        (p.trim().to_owned(), m.trim().to_owned())
    } else if !trimmed.is_empty() {
        let fallback = provider_scope
            .map(str::to_owned)
            .or_else(|| active_provider.map(str::to_owned))
            .or_else(|| providers.and_then(|p| p.default_provider.clone()))
            .unwrap_or_else(|| "openai".to_owned());
        (fallback, trimmed.to_owned())
    } else {
        return None;
    };
    let exact = models
        .iter()
        .any(|m| m.provider == provider && m.id == model);
    (!exact).then_some((provider, model))
}

pub fn parse_provider_model_arg(raw: &str, fallback_provider: &str) -> (String, String) {
    let trimmed = raw.trim();
    if let Some((p, m)) = trimmed.split_once('/') {
        let p = p.trim();
        let m = m.trim();
        if !p.is_empty() && !m.is_empty() {
            return (p.to_owned(), m.to_owned());
        }
    }
    (fallback_provider.to_owned(), trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(id: &str) -> ProviderItemDto {
        ProviderItemDto {
            id: id.to_owned(),
            display_name: id.to_owned(),
            adapter: id.to_owned(),
            auth_kind: meerai_web_protocol::AuthKindDto::ApiKey,
            configured: true,
            status_badge: "ready".to_owned(),
            env_vars: Vec::new(),
            default_model: None,
            base_url: None,
            is_custom: false,
        }
    }

    #[test]
    fn model_scope_reads_the_hub_catalog_for_a_hub_picker() {
        let mut state = AppState::default();
        state.hub.providers = Some(ProvidersResponse {
            providers: vec![provider("qwen-cloud")],
            ..Default::default()
        });
        state.hub.session.provider = "qwen-cloud".to_owned();
        state.hub.session.model = "deepseek-v4.1".to_owned();
        state.modal = Some(ActiveModal::ModelInput {
            filter: TextBuffer::new(""),
            provider_id: None,
            selected: 0,
            return_to: ProviderModalReturn::Close,
            scope: ModelScope::Hub,
        });
        state.providers = Some(ProvidersResponse {
            providers: vec![provider("openai")],
            ..Default::default()
        });

        let (provider_id, providers, active_pair, _) = model_scope(&state);
        assert_eq!(provider_id, None);
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].id, "qwen-cloud");
        assert_eq!(
            active_pair,
            Some(("qwen-cloud".to_owned(), "deepseek-v4.1".to_owned()))
        );
    }
}
