use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use genai::chat::ChatOptions;
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden};
pub use meerai_common::providers::*;
pub use meerai_core::env::{MEERAI_USER_AGENT, generate_opencode_session_id, session_headers};

use crate::network::inference_builder;
pub use crate::network::inference_error;
use meerai_common::secrets::{Credential, SecretStore};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

const KEYLESS_PLACEHOLDER_KEY: &str = "meerai-local";

fn keyless_auth(provider: &ProviderInfo) -> Option<AuthData> {
    match LocalServerKind::for_provider(provider) {
        Some(LocalServerKind::Ollama) => None,
        _ => Some(AuthData::from_single(KEYLESS_PLACEHOLDER_KEY)),
    }
}

pub fn resolve_auth_data(
    provider: &ProviderInfo,
    secrets: &dyn SecretStore,
) -> std::result::Result<Option<AuthData>, String> {
    let credential = resolve_credential(provider, secrets).map_err(|err| {
        format!(
            "Failed to read credentials for provider '{}': {err:#}",
            provider.id
        )
    })?;
    match credential {
        Some(Credential::ApiKey(key)) => Ok(Some(AuthData::from_single(key))),
        Some(Credential::OAuth(oauth)) => {
            if oauth.needs_relogin {
                return Err(format!(
                    "ChatGPT plan credential for '{}' needs sign-in. Run `meerai auth login {} --chatgpt`.",
                    provider.id, provider.id
                ));
            }
            if oauth.access.trim().is_empty() || oauth.expires <= now_ms() {
                return Err(format!(
                    "ChatGPT plan credential for '{}' is expired. Run `meerai auth login {} --chatgpt`.",
                    provider.id, provider.id
                ));
            }
            Ok(Some(AuthData::from_single(oauth.access)))
        }
        None
        | Some(Credential::Webhook(_))
        | Some(Credential::Mcp(_))
        | Some(Credential::Env(_))
            if !provider.auth.requires_credential() =>
        {
            Ok(keyless_auth(provider))
        }
        None
        | Some(Credential::Webhook(_))
        | Some(Credential::Mcp(_))
        | Some(Credential::Env(_)) => Err(format!(
            "No credential configured for provider '{}'. Use /connect to sign in or save a key.",
            provider.id
        )),
    }
}

pub fn build_genai_client_for(
    runtime: Arc<RwLock<RuntimeProviderState>>,
    secrets: Arc<dyn SecretStore>,
    provider_id: String,
) -> Result<Client> {
    let transport = inference_builder(&runtime, &secrets, Some(&provider_id))?;
    let wireguard = transport._wireguard;
    let auth_runtime = runtime.clone();
    let auth_secrets = secrets.clone();
    let target_runtime = runtime;
    let target_secrets = secrets;
    let auth_provider = provider_id.clone();
    let target_provider = provider_id;
    let default_session_id = generate_opencode_session_id();
    let default_headers = session_headers(Some(&auth_provider), None, &default_session_id);

    let client = transport
        .builder
        .with_chat_options(ChatOptions::default().with_extra_headers(default_headers))
        .with_auth_resolver_fn(move |_model_iden: ModelIden| {
            let _wireguard = &wireguard;
            let state = auth_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("auth runtime poisoned".into()))?;
            let provider = state.catalog.provider_or_synthesized(&auth_provider);
            resolve_auth_data(&provider, auth_secrets.as_ref())
                .map_err(genai::resolver::Error::Custom)
        })
        .with_service_target_resolver_fn(move |mut target: genai::ServiceTarget| {
            let state = target_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("target runtime poisoned".into()))?;
            let provider = state.catalog.provider_or_synthesized(&target_provider);
            let plan_usage = matches!(
                resolve_credential(&provider, target_secrets.as_ref())
                    .ok()
                    .flatten(),
                Some(Credential::OAuth(_))
            );
            if let Some(url) = state.effective_base_url_with_plan(&provider, plan_usage) {
                let normalized = if url.ends_with('/') {
                    url
                } else {
                    format!("{url}/")
                };
                target.endpoint = Endpoint::from_owned(normalized);
            }
            Ok(target)
        })
        .build()?;

    Ok(client)
}

pub fn build_genai_client(
    runtime: Arc<RwLock<RuntimeProviderState>>,
    secrets: Arc<dyn SecretStore>,
) -> Result<Client> {
    let transport = inference_builder(&runtime, &secrets, None)?;
    let wireguard = transport._wireguard;
    let auth_runtime = runtime.clone();
    let auth_secrets = secrets;
    let target_runtime = runtime;
    let default_session_id = generate_opencode_session_id();
    let active_provider = auth_runtime
        .read()
        .ok()
        .map(|state| state.active_provider_info().id);
    let default_headers = session_headers(active_provider.as_deref(), None, &default_session_id);

    let client = transport
        .builder
        .with_chat_options(ChatOptions::default().with_extra_headers(default_headers))
        .with_auth_resolver_fn(move |_model_iden: ModelIden| {
            let _wireguard = &wireguard;
            let state = auth_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("auth runtime poisoned".into()))?;
            let provider = state.active_provider_info();
            resolve_auth_data(&provider, auth_secrets.as_ref())
                .map_err(genai::resolver::Error::Custom)
        })
        .with_service_target_resolver_fn(move |mut target: genai::ServiceTarget| {
            let state = target_runtime
                .read()
                .map(|guard| guard.clone())
                .map_err(|_| genai::resolver::Error::Custom("target runtime poisoned".into()))?;
            let provider = state.active_provider_info();
            if let Some(url) = state.effective_base_url(&provider) {
                let normalized = if url.ends_with('/') {
                    url
                } else {
                    format!("{url}/")
                };
                target.endpoint = Endpoint::from_owned(normalized);
            }
            Ok(target)
        })
        .build()?;

    Ok(client)
}
