use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use meerai_common::secrets::{Credential, SecretStore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::discovery::{TrustState, canonical_trust_key, file_sha256};

pub const WORKSPACE_TELEGRAM_CONFIG_FILE: &str = ".meerai/telegram.yml";
pub const DEFAULT_TELEGRAM_API_BASE_URL: &str = "https://api.telegram.org";
const HUB_TRUSTED_TELEGRAM_KEY: &str = "hub_trusted_telegram";
const DEFAULT_POLL_TIMEOUT_SECS: u64 = 25;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceTelegramConfig {
    #[serde(default)]
    pub enabled: bool,
    pub chat_id: i64,
    #[serde(default)]
    pub allowed_user_ids: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_base_url: Option<String>,
    #[serde(default = "default_true")]
    pub notify_approvals: bool,
    #[serde(default = "default_true")]
    pub notify_permissions: bool,
    #[serde(default = "default_true")]
    pub notify_questions: bool,
    #[serde(default = "default_true")]
    pub notify_failures: bool,
    #[serde(default)]
    pub notify_completions: bool,
    #[serde(default = "default_true")]
    pub allow_chat: bool,
    #[serde(default = "default_poll_timeout_secs")]
    pub poll_timeout_secs: u64,
}

impl Default for WorkspaceTelegramConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            chat_id: 0,
            allowed_user_ids: Vec::new(),
            token_env: None,
            api_base_url: None,
            notify_approvals: true,
            notify_permissions: true,
            notify_questions: true,
            notify_failures: true,
            notify_completions: false,
            allow_chat: true,
            poll_timeout_secs: DEFAULT_POLL_TIMEOUT_SECS,
        }
    }
}

impl WorkspaceTelegramConfig {
    pub fn effective_base_url(&self) -> &str {
        self.api_base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_TELEGRAM_API_BASE_URL)
    }

    pub fn effective_poll_timeout_secs(&self) -> u64 {
        self.poll_timeout_secs.clamp(5, 50)
    }

    pub fn is_sender_authorized(&self, chat_id: i64, user_id: Option<i64>) -> bool {
        if chat_id != self.chat_id {
            return false;
        }
        let Some(uid) = user_id else {
            return false;
        };
        if self.allowed_user_ids.is_empty() {
            self.chat_id > 0 && uid == self.chat_id
        } else {
            self.allowed_user_ids.contains(&uid)
        }
    }
}

pub fn workspace_telegram_config_path(workspace: &Path) -> PathBuf {
    workspace.join(WORKSPACE_TELEGRAM_CONFIG_FILE)
}

pub fn telegram_vault_key(canonical_workspace: &str) -> String {
    let digest = Sha256::digest(canonical_workspace.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    format!("hub:telegram:{hex}")
}

pub fn validate_telegram_config(cfg: &WorkspaceTelegramConfig) -> Result<(), String> {
    if cfg.enabled && cfg.chat_id == 0 {
        return Err("Telegram chat_id must be non-zero when enabled".to_string());
    }
    if cfg.chat_id < 0 && cfg.allowed_user_ids.is_empty() {
        return Err(
            "Group or supergroup Telegram chats (chat_id < 0) require at least one allowed_user_ids entry"
                .to_string(),
        );
    }
    if let Some(env_name) = cfg
        .token_env
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let valid = env_name
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
            && env_name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
        if !valid {
            return Err(format!("invalid token_env variable name '{env_name}'"));
        }
    }
    if let Some(url) = cfg
        .api_base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let parsed = reqwest::Url::parse(url)
            .map_err(|err| format!("invalid Telegram api_base_url: {err}"))?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err("Telegram api_base_url cannot contain username or password".to_string());
        }
        if parsed.query().is_some() || parsed.fragment().is_some() {
            return Err("Telegram api_base_url cannot contain query or fragment".to_string());
        }
        let host = parsed.host_str().unwrap_or("");
        let allowed = match parsed.scheme() {
            "https" => !host.is_empty(),
            "http" => matches!(host, "127.0.0.1" | "localhost" | "[::1]"),
            _ => false,
        };
        if !allowed {
            return Err(
                "Telegram api_base_url must use https:// (or http://127.0.0.1 / http://localhost / http://[::1])"
                    .to_string(),
            );
        }
    }
    Ok(())
}

pub fn normalize_telegram_config(
    mut cfg: WorkspaceTelegramConfig,
) -> Result<WorkspaceTelegramConfig, String> {
    cfg.allowed_user_ids.retain(|id| *id != 0);
    cfg.allowed_user_ids.sort_unstable();
    cfg.allowed_user_ids.dedup();
    cfg.token_env = cfg
        .token_env
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    cfg.api_base_url = cfg
        .api_base_url
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty());
    cfg.poll_timeout_secs = cfg.effective_poll_timeout_secs();
    validate_telegram_config(&cfg)?;
    Ok(cfg)
}

pub fn load_workspace_telegram_config(
    workspace: &Path,
) -> Result<Option<WorkspaceTelegramConfig>, String> {
    let path = workspace_telegram_config_path(workspace);
    if !path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let parsed: WorkspaceTelegramConfig =
        serde_yaml::from_str(&raw).map_err(|err| format!("parse {}: {err}", path.display()))?;
    normalize_telegram_config(parsed).map(Some)
}

pub fn save_workspace_telegram_config(
    workspace: &Path,
    cfg: &WorkspaceTelegramConfig,
) -> Result<(), String> {
    let normalized = normalize_telegram_config(cfg.clone())?;
    let path = workspace_telegram_config_path(workspace);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("create {}: {err}", parent.display()))?;
    }
    let yaml = serde_yaml::to_string(&normalized)
        .map_err(|err| format!("serialize telegram config: {err}"))?;
    fs::write(&path, yaml).map_err(|err| format!("write {}: {err}", path.display()))
}

pub fn telegram_config_sha256(workspace: &Path) -> Option<String> {
    file_sha256(&workspace_telegram_config_path(workspace))
}

pub fn workspace_telegram_trust_state(
    workspace: &Path,
    store: Option<&meerai_store::Store>,
) -> TrustState {
    let Some(current_hash) = telegram_config_sha256(workspace) else {
        return TrustState::Absent;
    };
    let ws_key = canonical_trust_key(workspace);
    let trusted = store
        .and_then(|s| {
            s.config()
                .get::<BTreeMap<String, String>>(HUB_TRUSTED_TELEGRAM_KEY)
                .ok()
                .flatten()
        })
        .and_then(|map| map.get(&ws_key).cloned());
    if trusted.as_deref() == Some(current_hash.as_str()) {
        TrustState::Trusted
    } else {
        TrustState::NeedsTrust
    }
}

pub fn trust_workspace_telegram_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let Some(hash) = telegram_config_sha256(workspace) else {
        return Ok(false);
    };
    let ws_key = canonical_trust_key(workspace);
    let mut map: BTreeMap<String, String> = store
        .config()
        .get(HUB_TRUSTED_TELEGRAM_KEY)?
        .unwrap_or_default();
    let changed = map.get(&ws_key).map(String::as_str) != Some(hash.as_str());
    if changed {
        map.insert(ws_key, hash);
        store.config().set(HUB_TRUSTED_TELEGRAM_KEY, &map)?;
    }
    Ok(changed)
}

pub fn resolve_telegram_bot_token(
    canonical_workspace: &str,
    cfg: &WorkspaceTelegramConfig,
    secrets: &dyn SecretStore,
) -> Option<String> {
    if let Ok(Some(Credential::Telegram(token))) =
        secrets.read_credential(&telegram_vault_key(canonical_workspace))
    {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(env_var) = cfg
        .token_env
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Ok(val) = std::env::var(env_var)
    {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

pub fn has_stored_telegram_token(canonical_workspace: &str, secrets: &dyn SecretStore) -> bool {
    matches!(
        secrets.read_credential(&telegram_vault_key(canonical_workspace)),
        Ok(Some(Credential::Telegram(ref token))) if !token.trim().is_empty()
    )
}

fn default_true() -> bool {
    true
}

fn default_poll_timeout_secs() -> u64 {
    DEFAULT_POLL_TIMEOUT_SECS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_chat_requires_non_empty_allowed_user_ids() {
        let cfg = WorkspaceTelegramConfig {
            enabled: true,
            chat_id: -100123456,
            allowed_user_ids: Vec::new(),
            ..Default::default()
        };
        assert!(validate_telegram_config(&cfg).is_err());

        let valid_group = WorkspaceTelegramConfig {
            allowed_user_ids: vec![42],
            ..cfg
        };
        assert!(validate_telegram_config(&valid_group).is_ok());
        assert!(valid_group.is_sender_authorized(-100123456, Some(42)));
        assert!(!valid_group.is_sender_authorized(-100123456, Some(99)));
        assert!(!valid_group.is_sender_authorized(-100123456, None));
    }

    #[test]
    fn private_chat_defaults_to_chat_id_when_allowlist_empty() {
        let cfg = WorkspaceTelegramConfig {
            enabled: true,
            chat_id: 777,
            allowed_user_ids: Vec::new(),
            ..Default::default()
        };
        assert!(validate_telegram_config(&cfg).is_ok());
        assert!(cfg.is_sender_authorized(777, Some(777)));
        assert!(!cfg.is_sender_authorized(777, Some(888)));
        assert!(!cfg.is_sender_authorized(999, Some(777)));
    }
}
