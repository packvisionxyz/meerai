use std::path::Path;

use anyhow::{Context, Result};
use async_trait::async_trait;
use meerai_common::secrets::{Credential, OAuthCredential, SecretStore};

use crate::oauth::authorize::{AuthorizeParams, authorize_url};
use crate::oauth::callback::{
    bind_listener, callback_redirect_uri, parse_callback_input, verify_state, wait_for_redirect,
};
use crate::oauth::host::load_or_create_host_id;
use crate::oauth::pkce::{challenge_for, code_verifier, random_token};
use crate::oauth::token::{TokenPayload, exchange_code, expires_at_ms, validate_id_token};
use crate::oauth::{AGENT_NAME_HINT, DYNAMIC_CLIENT_ID, PLAN_SCOPE, now_ms};

#[async_trait]
pub trait LoginInteraction: Send + Sync {
    async fn present_url(&self, url: &str) -> Result<()>;
    async fn read_pasted_input(&self) -> Result<String>;
}

enum ClientRegistration {
    New,
    Existing(String),
}

impl ClientRegistration {
    fn requested_client_id(&self) -> &str {
        match self {
            Self::New => DYNAMIC_CLIENT_ID,
            Self::Existing(id) => id.as_str(),
        }
    }

    fn is_new(&self) -> bool {
        matches!(self, Self::New)
    }
}

pub async fn login_chatgpt(
    store: &dyn SecretStore,
    provider_id: &str,
    data_dir: &Path,
    interaction: &dyn LoginInteraction,
) -> Result<OAuthCredential> {
    let host_id = load_or_create_host_id(data_dir)?;
    let registration = match stored_client_id(store, provider_id)? {
        Some(id) => ClientRegistration::Existing(id),
        None => ClientRegistration::New,
    };
    let requested_client_id = registration.requested_client_id();

    let (listener, port) = bind_listener().await?;
    let redirect_uri = callback_redirect_uri(port);
    let verifier = code_verifier()?;
    let challenge = challenge_for(&verifier);
    let state = random_token()?;
    let nonce = random_token()?;

    let url = authorize_url(&AuthorizeParams {
        client_id: requested_client_id,
        redirect_uri: &redirect_uri,
        state: &state,
        nonce: &nonce,
        code_challenge: &challenge,
        host_id: &host_id,
        agent_name_hint: registration.is_new().then_some(AGENT_NAME_HINT),
    });
    interaction.present_url(&url).await?;

    let callback = tokio::select! {
        result = wait_for_redirect(&listener, &state) => result?,
        pasted = interaction.read_pasted_input() => parse_callback_input(&pasted?)?,
    };
    verify_state(&state, callback.state.as_deref())?;

    let exchange_client_id = match (&registration, callback.client_id) {
        (ClientRegistration::New, None) => {
            anyhow::bail!(
                "sign-in callback did not include the issued client id; start a new sign-in"
            );
        }
        (ClientRegistration::Existing(expected), Some(returned)) if returned != *expected => {
            anyhow::bail!(
                "sign-in callback returned a different client id; sign out and start a new sign-in"
            );
        }
        (_, Some(returned)) => returned,
        (ClientRegistration::Existing(expected), None) => expected.clone(),
    };
    let payload = exchange_code(
        &exchange_client_id,
        &callback.code,
        &verifier,
        &redirect_uri,
    )
    .await?;
    finish_login(payload, &exchange_client_id, &nonce).await
}

async fn finish_login(
    payload: TokenPayload,
    exchange_client_id: &str,
    nonce: &str,
) -> Result<OAuthCredential> {
    let parts = finish_login_parts(payload, exchange_client_id)?;
    let current_ms = now_ms();
    let account =
        validate_id_token(&parts.id_token, &parts.issued_client_id, nonce, current_ms).await?;
    Ok(build_credential(parts, account, current_ms))
}

struct LoginParts {
    access: String,
    refresh: String,
    expires_in: u64,
    id_token: String,
    scope: String,
    issued_client_id: String,
}

fn finish_login_parts(payload: TokenPayload, exchange_client_id: &str) -> Result<LoginParts> {
    let TokenPayload {
        access_token,
        refresh_token,
        expires_in,
        id_token,
        scope,
        client_id,
    } = payload;

    let access = access_token.context("OpenAI did not return an access token")?;
    let refresh = refresh_token.context("OpenAI did not return a refresh token")?;
    let expires_in = expires_in.context("OpenAI did not return a token expiry")?;
    let id_token = id_token.context("OpenAI did not return an ID token")?;
    let scope = scope.context("OpenAI did not return the granted scopes")?;

    if !scope
        .split_whitespace()
        .any(|granted| granted == PLAN_SCOPE)
    {
        anyhow::bail!(
            "ChatGPT did not grant plan usage ({PLAN_SCOPE}). Sign in again, or connect an OpenAI API key."
        );
    }

    Ok(LoginParts {
        access,
        refresh,
        expires_in,
        id_token,
        scope,
        issued_client_id: client_id.unwrap_or_else(|| exchange_client_id.to_string()),
    })
}

fn build_credential(parts: LoginParts, account: String, current_ms: u64) -> OAuthCredential {
    OAuthCredential {
        access: parts.access,
        refresh: parts.refresh,
        expires: expires_at_ms(parts.expires_in, current_ms),
        client_id: parts.issued_client_id,
        scopes: parts.scope.split_whitespace().map(str::to_string).collect(),
        account: Some(account),
        needs_relogin: false,
    }
}

fn stored_client_id(store: &dyn SecretStore, provider_id: &str) -> Result<Option<String>> {
    let Some(Credential::OAuth(oauth)) = store.read_credential(provider_id)? else {
        return Ok(None);
    };
    let client_id = oauth.client_id.trim();
    Ok((!client_id.is_empty()).then(|| client_id.to_string()))
}
