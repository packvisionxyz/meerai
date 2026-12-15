use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::Result;
use serde::{Deserialize, Serialize};

const AUTH_FILE_NAME: &str = "auth.json";
pub const OAUTH_REFRESH_MARGIN_MS: u64 = 3 * 60 * 1000;

pub fn auth_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(AUTH_FILE_NAME)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialKind {
    ApiKey,
    OAuth,
    Webhook,
    Mcp,
    Telegram,
    Env,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum McpCredential {
    Bearer {
        token: String,
    },
    Env {
        values: std::collections::BTreeMap<String, String>,
    },
    OAuth {
        access_token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refresh_token: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_at_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token_endpoint: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        scopes: Vec<String>,
    },
}

impl McpCredential {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Bearer { token } => {
                anyhow::ensure!(!token.trim().is_empty(), "MCP bearer token cannot be empty");
            }
            Self::Env { values } => {
                anyhow::ensure!(
                    values
                        .iter()
                        .any(|(k, v)| !k.trim().is_empty() && !v.is_empty()),
                    "MCP env credentials must contain at least one non-empty entry"
                );
            }
            Self::OAuth { access_token, .. } => {
                anyhow::ensure!(
                    !access_token.trim().is_empty(),
                    "MCP OAuth access token cannot be empty"
                );
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthCredential {
    pub access: String,
    pub refresh: String,
    #[serde(default)]
    pub expires: u64,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_relogin: bool,
}

impl OAuthCredential {
    pub fn needs_refresh(&self, now_ms: u64) -> bool {
        self.expires.saturating_sub(now_ms) < OAUTH_REFRESH_MARGIN_MS
    }

    pub fn has_plan_scope(&self) -> bool {
        self.scopes
            .iter()
            .any(|scope| scope == "chatgpt.tokens.use.direct")
    }

    pub fn usable(&self, now_ms: u64) -> bool {
        !self.needs_relogin && !self.access.is_empty() && self.expires > now_ms
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Credential {
    ApiKey(String),
    OAuth(OAuthCredential),
    Webhook(String),
    Mcp(McpCredential),
    Telegram(String),
    Env(String),
}

impl Credential {
    pub fn kind(&self) -> CredentialKind {
        match self {
            Self::ApiKey(_) => CredentialKind::ApiKey,
            Self::OAuth(_) => CredentialKind::OAuth,
            Self::Webhook(_) => CredentialKind::Webhook,
            Self::Mcp(_) => CredentialKind::Mcp,
            Self::Telegram(_) => CredentialKind::Telegram,
            Self::Env(_) => CredentialKind::Env,
        }
    }

    pub fn api_key(&self) -> Option<&str> {
        match self {
            Self::ApiKey(key) => Some(key),
            Self::OAuth(_) | Self::Webhook(_) | Self::Mcp(_) | Self::Telegram(_) | Self::Env(_) => {
                None
            }
        }
    }

    pub fn oauth(&self) -> Option<&OAuthCredential> {
        match self {
            Self::OAuth(credential) => Some(credential),
            Self::ApiKey(_)
            | Self::Webhook(_)
            | Self::Mcp(_)
            | Self::Telegram(_)
            | Self::Env(_) => None,
        }
    }

    pub fn webhook(&self) -> Option<&str> {
        match self {
            Self::Webhook(token) => Some(token),
            Self::ApiKey(_) | Self::OAuth(_) | Self::Mcp(_) | Self::Telegram(_) | Self::Env(_) => {
                None
            }
        }
    }

    pub fn mcp(&self) -> Option<&McpCredential> {
        match self {
            Self::Mcp(credential) => Some(credential),
            Self::ApiKey(_)
            | Self::OAuth(_)
            | Self::Webhook(_)
            | Self::Telegram(_)
            | Self::Env(_) => None,
        }
    }

    pub fn telegram(&self) -> Option<&str> {
        match self {
            Self::Telegram(token) => Some(token),
            Self::ApiKey(_) | Self::OAuth(_) | Self::Webhook(_) | Self::Mcp(_) | Self::Env(_) => {
                None
            }
        }
    }

    pub fn env(&self) -> Option<&str> {
        match self {
            Self::Env(value) => Some(value),
            Self::ApiKey(_)
            | Self::OAuth(_)
            | Self::Webhook(_)
            | Self::Mcp(_)
            | Self::Telegram(_) => None,
        }
    }
}

pub trait SecretStore: Send + Sync {
    fn get_key(&self, provider_id: &str) -> Result<Option<String>>;
    fn set_key(&self, provider_id: &str, api_key: &str) -> Result<()>;
    fn delete_key(&self, provider_id: &str) -> Result<()>;
    fn list_providers(&self) -> Result<Vec<String>>;

    fn read_wireguard_config(&self) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        anyhow::bail!("no WireGuard configuration in this profile vault")
    }

    fn read_credential(&self, provider_id: &str) -> Result<Option<Credential>> {
        Ok(self.get_key(provider_id)?.map(Credential::ApiKey))
    }

    fn write_credential(&self, provider_id: &str, credential: &Credential) -> Result<()> {
        match credential {
            Credential::ApiKey(key) => self.set_key(provider_id, key),
            Credential::OAuth(_) => {
                anyhow::bail!("this credential store cannot persist OAuth credentials")
            }
            Credential::Webhook(_) => {
                anyhow::bail!("this credential store cannot persist webhook tokens")
            }
            Credential::Mcp(_) => {
                anyhow::bail!("this credential store cannot persist MCP credentials")
            }
            Credential::Telegram(_) => {
                anyhow::bail!("this credential store cannot persist Telegram credentials")
            }
            Credential::Env(_) => {
                anyhow::bail!("this credential store cannot persist env variables")
            }
        }
    }

    fn delete_credential(&self, provider_id: &str) -> Result<()> {
        self.delete_key(provider_id)
    }

    fn auth_lock_path(&self) -> Option<PathBuf> {
        None
    }

    fn write_credential_unlocked(&self, provider_id: &str, credential: &Credential) -> Result<()> {
        self.write_credential(provider_id, credential)
    }

    fn reset_vault(&self) -> Result<usize> {
        anyhow::bail!("this credential store cannot reset a vault")
    }

    fn list_credentials(&self) -> Result<Vec<(String, CredentialKind)>> {
        Ok(self
            .list_providers()?
            .into_iter()
            .map(|provider| (provider, CredentialKind::ApiKey))
            .collect())
    }
}

#[derive(Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, Credential>>,
    wireguard: Mutex<Option<zeroize::Zeroizing<Vec<u8>>>>,
}

impl fmt::Debug for MemorySecretStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemorySecretStore")
            .field("entries", &self.entries)
            .field("wireguard", &"<redacted>")
            .finish()
    }
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn entries(&self) -> Result<std::sync::MutexGuard<'_, HashMap<String, Credential>>> {
        self.entries
            .lock()
            .map_err(|_| anyhow::anyhow!("secret store lock was poisoned"))
    }

    pub fn set_credential(&self, provider_id: &str, credential: Credential) -> Result<()> {
        self.entries()?.insert(provider_id.to_string(), credential);
        Ok(())
    }

    pub fn set_wireguard_config(&self, config: impl Into<Vec<u8>>) -> Result<()> {
        let mut guard = self
            .wireguard
            .lock()
            .map_err(|_| anyhow::anyhow!("wireguard store lock was poisoned"))?;
        *guard = Some(zeroize::Zeroizing::new(config.into()));
        Ok(())
    }
}

impl SecretStore for MemorySecretStore {
    fn read_wireguard_config(&self) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        let guard = self
            .wireguard
            .lock()
            .map_err(|_| anyhow::anyhow!("wireguard store lock was poisoned"))?;
        guard
            .as_ref()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no WireGuard configuration in this profile vault"))
    }

    fn get_key(&self, provider_id: &str) -> Result<Option<String>> {
        let guard = self.entries()?;
        Ok(guard
            .get(provider_id)
            .and_then(|credential| credential.api_key().map(str::to_string)))
    }

    fn set_key(&self, provider_id: &str, api_key: &str) -> Result<()> {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            anyhow::bail!("API key cannot be empty");
        }
        let mut guard = self.entries()?;
        guard.insert(
            provider_id.to_string(),
            Credential::ApiKey(trimmed.to_string()),
        );
        Ok(())
    }

    fn delete_key(&self, provider_id: &str) -> Result<()> {
        let mut guard = self.entries()?;
        guard.remove(provider_id);
        Ok(())
    }

    fn list_providers(&self) -> Result<Vec<String>> {
        let guard = self.entries()?;
        let mut keys: Vec<String> = guard
            .iter()
            .filter(|(_, credential)| credential.api_key().is_some())
            .map(|(provider, _)| provider.clone())
            .collect();
        keys.sort();
        Ok(keys)
    }

    fn read_credential(&self, provider_id: &str) -> Result<Option<Credential>> {
        Ok(self.entries()?.get(provider_id).cloned())
    }

    fn write_credential(&self, provider_id: &str, credential: &Credential) -> Result<()> {
        let normalized = match credential {
            Credential::ApiKey(key) if key.trim().is_empty() => {
                anyhow::bail!("API key cannot be empty");
            }
            Credential::Webhook(token) if token.trim().is_empty() => {
                anyhow::bail!("webhook token cannot be empty");
            }
            Credential::Telegram(token) => {
                let trimmed = token.trim();
                if trimmed.is_empty() {
                    anyhow::bail!("Telegram bot token cannot be empty");
                }
                Credential::Telegram(trimmed.to_string())
            }
            Credential::Env(value) => {
                if value.is_empty() {
                    anyhow::bail!("environment variable value cannot be empty");
                }
                Credential::Env(value.clone())
            }
            Credential::Mcp(mcp) => {
                mcp.validate()?;
                credential.clone()
            }
            _ => credential.clone(),
        };
        self.set_credential(provider_id, normalized)
    }

    fn delete_credential(&self, provider_id: &str) -> Result<()> {
        self.entries()?.remove(provider_id);
        Ok(())
    }

    fn reset_vault(&self) -> Result<usize> {
        let mut guard = self.entries()?;
        let removed = guard.len();
        guard.clear();
        let mut wg = self
            .wireguard
            .lock()
            .map_err(|_| anyhow::anyhow!("wireguard store lock was poisoned"))?;
        let wg_removed = usize::from(wg.take().is_some());
        Ok(removed + wg_removed)
    }

    fn list_credentials(&self) -> Result<Vec<(String, CredentialKind)>> {
        let guard = self.entries()?;
        let mut entries: Vec<(String, CredentialKind)> = guard
            .iter()
            .map(|(provider, credential)| (provider.clone(), credential.kind()))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oauth() -> OAuthCredential {
        OAuthCredential {
            access: "access-token".to_string(),
            refresh: "refresh-token".to_string(),
            expires: 1_800_000_000_000,
            client_id: "oaiapp_test".to_string(),
            scopes: vec!["chatgpt.tokens.use.direct".to_string()],
            account: Some("user@example.com".to_string()),
            needs_relogin: false,
        }
    }

    #[test]
    fn memory_secret_store_roundtrip() {
        let store = MemorySecretStore::new();
        assert_eq!(store.get_key("openai").unwrap(), None);

        store.set_key("openai", "  sk-test-123  ").unwrap();
        assert_eq!(
            store.get_key("openai").unwrap().as_deref(),
            Some("sk-test-123")
        );

        assert!(store.set_key("openai", "   ").is_err());

        store.delete_key("openai").unwrap();
        assert_eq!(store.get_key("openai").unwrap(), None);
    }

    #[test]
    fn memory_store_keeps_oauth_and_api_keys_apart() {
        let store = MemorySecretStore::new();
        store.set_key("openai", "sk-test").unwrap();
        store
            .write_credential("anthropic", &Credential::OAuth(oauth()))
            .unwrap();

        assert_eq!(store.get_key("openai").unwrap().as_deref(), Some("sk-test"));
        assert_eq!(store.get_key("anthropic").unwrap(), None);
        assert_eq!(
            store.read_credential("anthropic").unwrap(),
            Some(Credential::OAuth(oauth()))
        );
        assert_eq!(store.list_providers().unwrap(), vec!["openai".to_string()]);
        assert_eq!(
            store.list_credentials().unwrap(),
            vec![
                ("anthropic".to_string(), CredentialKind::OAuth),
                ("openai".to_string(), CredentialKind::ApiKey),
            ]
        );

        store.delete_credential("anthropic").unwrap();
        assert_eq!(store.read_credential("anthropic").unwrap(), None);
    }

    #[test]
    fn oauth_scope_and_expiry_rules() {
        let credential = oauth();
        assert!(credential.has_plan_scope());
        assert!(credential.usable(1_700_000_000_000));
        assert!(!credential.needs_refresh(1_700_000_000_000));
        assert!(credential.needs_refresh(1_800_000_000_000 - 1000));
        assert!(!credential.usable(1_800_000_000_000));

        let mut blocked = credential.clone();
        blocked.needs_relogin = true;
        assert!(!blocked.usable(1_700_000_000_000));

        let mut no_scope = credential;
        no_scope.scopes.clear();
        assert!(!no_scope.has_plan_scope());
    }

    #[test]
    fn memory_store_persists_mcp_credentials_apart_from_providers() {
        let store = MemorySecretStore::new();
        let mcp = McpCredential::Bearer {
            token: "tok-secret".to_string(),
        };
        store
            .write_credential("hub:mcp:abc:github", &Credential::Mcp(mcp.clone()))
            .unwrap();
        assert_eq!(
            store
                .read_credential("hub:mcp:abc:github")
                .unwrap()
                .and_then(|c| c.mcp().cloned()),
            Some(mcp)
        );
        assert!(store.list_providers().unwrap().is_empty());
        assert!(
            store
                .write_credential(
                    "hub:mcp:abc:empty",
                    &Credential::Mcp(McpCredential::Bearer {
                        token: "   ".to_string()
                    })
                )
                .is_err()
        );
    }

    #[test]
    fn memory_store_persists_telegram_tokens_apart_from_providers() {
        let store = MemorySecretStore::new();
        store
            .write_credential("hub:telegram:ws1", &Credential::Telegram("123:abc".into()))
            .unwrap();
        assert_eq!(
            store
                .read_credential("hub:telegram:ws1")
                .unwrap()
                .and_then(|c| c.telegram().map(str::to_string)),
            Some("123:abc".to_string())
        );
        assert!(store.list_providers().unwrap().is_empty());
        assert!(
            store
                .write_credential("hub:telegram:empty", &Credential::Telegram("   ".into()))
                .is_err()
        );
    }
}
