use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context, Result};
use meerai_common::secrets::{Credential, OAuthCredential, SecretStore};
use tokio::sync::Mutex as AsyncMutex;

use crate::oauth::now_ms;
use crate::oauth::token::{TokenFailure, TokenPayload, expires_at_ms, refresh_tokens};
use crate::secrets::commit_refresh;

static REFRESH_LOCKS: OnceLock<Mutex<BTreeMap<String, Arc<AsyncMutex<()>>>>> = OnceLock::new();

fn refresh_lock(provider_id: &str) -> Arc<AsyncMutex<()>> {
    let locks = REFRESH_LOCKS.get_or_init(|| Mutex::new(BTreeMap::new()));
    let Ok(mut guard) = locks.lock() else {
        return Arc::new(AsyncMutex::new(()));
    };
    guard.entry(provider_id.to_string()).or_default().clone()
}

fn relogin_message(provider_id: &str) -> String {
    format!(
        "ChatGPT plan credential for '{provider_id}' needs sign-in. Run `meerai auth login {provider_id} --chatgpt`."
    )
}

pub async fn ensure_fresh_credential(store: &dyn SecretStore, provider_id: &str) -> Result<()> {
    let Some(Credential::OAuth(credential)) = store.read_credential(provider_id)? else {
        return Ok(());
    };
    if credential.needs_relogin {
        anyhow::bail!("{}", relogin_message(provider_id));
    }
    if !credential.needs_refresh(now_ms()) {
        return Ok(());
    }
    let lock = refresh_lock(provider_id);
    let _guard = lock.lock().await;
    refresh_locked(store, provider_id).await
}

async fn refresh_locked(store: &dyn SecretStore, provider_id: &str) -> Result<()> {
    let Some(Credential::OAuth(current)) = store.read_credential(provider_id)? else {
        return Ok(());
    };
    if current.needs_relogin {
        anyhow::bail!("{}", relogin_message(provider_id));
    }
    if !current.needs_refresh(now_ms()) {
        return Ok(());
    }

    let client_id = current.client_id.trim();
    if client_id.is_empty() {
        anyhow::bail!(
            "ChatGPT plan credential for '{provider_id}' has no issued client id. Run `meerai auth login {provider_id} --chatgpt`."
        );
    }
    let client_id = client_id.to_string();

    let result = refresh_tokens(&client_id, &current.refresh).await;
    finish_refresh(store, provider_id, current, &client_id, result)
}

fn finish_refresh(
    store: &dyn SecretStore,
    provider_id: &str,
    current: OAuthCredential,
    client_id: &str,
    result: std::result::Result<TokenPayload, TokenFailure>,
) -> Result<()> {
    let (replacement, terminal_code) = match result {
        Ok(payload) => (merge_refresh(current.clone(), payload, client_id)?, None),
        Err(TokenFailure::Terminal { code, .. }) => {
            let mut blocked = current.clone();
            blocked.needs_relogin = true;
            (blocked, Some(code))
        }
        Err(err) => return Err(err.into_error()),
    };

    if commit_refresh(store, provider_id, current, replacement)? {
        if let Some(code) = terminal_code {
            anyhow::bail!(
                "ChatGPT plan credential for '{provider_id}' expired ({code}). Run `meerai auth login {provider_id} --chatgpt`."
            );
        }
        return Ok(());
    }

    if let Some(Credential::OAuth(latest)) = store.read_credential(provider_id)? {
        if latest.needs_relogin {
            anyhow::bail!("{}", relogin_message(provider_id));
        }
        if latest.needs_refresh(now_ms()) {
            anyhow::bail!(
                "ChatGPT plan credential for '{provider_id}' changed during refresh. Retry the request."
            );
        }
    }
    Ok(())
}

fn merge_refresh(
    current: OAuthCredential,
    payload: TokenPayload,
    client_id: &str,
) -> Result<OAuthCredential> {
    let issued_client_id = payload
        .issued_client_id()
        .unwrap_or_else(|| client_id.to_string());
    let access = payload
        .access_token
        .context("OpenAI did not return a refreshed access token")?;
    let expires_in = payload
        .expires_in
        .context("OpenAI did not return a refreshed token expiry")?;
    let refresh = payload.refresh_token.unwrap_or(current.refresh);
    let scopes = match payload.scope {
        Some(scope) => scope.split_whitespace().map(str::to_string).collect(),
        None => current.scopes,
    };

    Ok(OAuthCredential {
        access,
        refresh,
        expires: expires_at_ms(expires_in, now_ms()),
        client_id: issued_client_id,
        scopes,
        account: current.account,
        needs_relogin: false,
    })
}
