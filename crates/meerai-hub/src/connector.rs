use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use meerai_common::workspace_tools::validate_custom_tool_id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::discovery::{TrustState, canonical_trust_key};

pub const WORKSPACE_CONNECTORS_DIR: &str = ".meerai/connectors";
const HUB_TRUSTED_CONNECTORS_V2_KEY: &str = "hub_trusted_connectors_v2";
const MAX_CONNECTOR_BYTES: usize = 64 * 1024;
const MAX_ASSET_FILES: usize = 512;
const MAX_ASSET_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PANEL_ROWS: usize = 48;
const MAX_SELECT_OPTIONS: usize = 100;
const MAX_SECRETS: usize = 16;
const MAX_CONFIG: usize = 32;
const MIN_POLL_INTERVAL_SECS: u64 = 1;
const MAX_POLL_INTERVAL_SECS: u64 = 3600;
const MIN_STARTUP_TIMEOUT_SECS: u64 = 2;
const MAX_STARTUP_TIMEOUT_SECS: u64 = 120;
const IGNORED_ASSET_ENTRIES: &[&str] = &[
    ".venv",
    "venv",
    "__pycache__",
    "node_modules",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".uv-cache",
    ".git",
    ".DS_Store",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorTransport {
    Push,
    #[default]
    Poll,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorProtocol {
    #[default]
    #[serde(rename = "hub_v1")]
    HubV1,
    Http,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorRestartPolicy {
    Never,
    #[default]
    OnFailure,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorServerSpec {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default = "default_health_path")]
    pub health_path: String,
    #[serde(default = "default_startup_timeout_secs")]
    pub startup_timeout_secs: u64,
    #[serde(default)]
    pub restart_policy: ConnectorRestartPolicy,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorAuthSpec {
    #[serde(default = "default_auth_header")]
    pub header: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorSecretSpec {
    pub key: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub is_secret: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorConfigSpec {
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub default: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub placeholder: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorCursorSource {
    #[default]
    ItemField,
    ResponsePath,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorCursorAdvance {
    #[default]
    Replace,
    Increment,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorCursorSpec {
    #[serde(default)]
    pub source: ConnectorCursorSource,
    pub path: String,
    #[serde(default)]
    pub advance: ConnectorCursorAdvance,
    #[serde(default)]
    pub initial: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorPollSpec {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default = "default_get_method")]
    pub method: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default = "default_poll_interval_secs")]
    pub interval_secs: u64,
    #[serde(default = "default_long_poll_secs")]
    pub long_poll_secs: u64,
    #[serde(default = "default_poll_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default = "default_poll_limit")]
    pub limit: usize,
    #[serde(default)]
    pub items_path: Option<String>,
    #[serde(default)]
    pub cursor_field: Option<String>,
    #[serde(default)]
    pub cursor: Option<ConnectorCursorSpec>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorSenderPolicy {
    #[default]
    Allowlist,
    Open,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorReplyMode {
    None,
    #[default]
    Final,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorInboundSpec {
    #[serde(default)]
    pub sender_policy: ConnectorSenderPolicy,
    #[serde(default)]
    pub allowed_senders: Vec<String>,
    #[serde(default)]
    pub allowed_senders_config: Option<String>,
    #[serde(default)]
    pub allowed_chats: Vec<String>,
    #[serde(default)]
    pub allowed_chats_config: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "Target agent name or id in this workspace; omit or set null to route to the active orchestrator."
    )]
    pub target_agent: Option<String>,
    #[serde(default)]
    pub reply_mode: ConnectorReplyMode,
    #[serde(default)]
    pub event_key: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub thread_key: Option<String>,
    #[serde(default)]
    pub sender_id: Option<String>,
    #[serde(default)]
    pub chat_id: Option<String>,
    #[serde(default)]
    pub action_data: Option<String>,
    #[serde(default)]
    pub action_chat: Option<String>,
    #[serde(default)]
    pub action_sender: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorNotifyKind {
    Approval,
    Question,
    Permission,
    FailedRun,
    Completion,
    Reply,
    Message,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorActionDecision {
    Accept,
    AcceptSession,
    Decline,
    Grant,
    Deny,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorActionSpec {
    pub id: String,
    pub label: String,
    pub decision: ConnectorActionDecision,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorOutboundSpec {
    #[serde(default)]
    pub notify: Vec<ConnectorNotifyKind>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub resolved_path: Option<String>,
    #[serde(default = "default_post_method")]
    pub method: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub chat_id: Option<String>,
    #[serde(default)]
    pub message_id_path: Option<String>,
    #[serde(default)]
    pub chat_id_path: Option<String>,
    #[serde(default)]
    pub actions_template: Option<String>,
    #[serde(default)]
    pub actions: Vec<ConnectorActionSpec>,
}

impl Default for ConnectorOutboundSpec {
    fn default() -> Self {
        Self {
            notify: Vec::new(),
            path: None,
            resolved_path: None,
            method: default_post_method(),
            headers: BTreeMap::new(),
            query: BTreeMap::new(),
            body: None,
            chat_id: None,
            message_id_path: None,
            chat_id_path: None,
            actions_template: None,
            actions: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorPanelTone {
    #[default]
    Neutral,
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorSelectOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorPanelKind {
    Status,
    Info,
    Secret,
    Config,
    Textarea,
    Select,
    Toggle,
    Action,
    Notice,
    Link,
    Copy,
    Stats,
    Logs,
    Section,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorActionEndpoint {
    Test,
    RestartServer,
    ResetCursor,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorPanelRow {
    pub kind: ConnectorPanelKind,
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options_source: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<ConnectorSelectOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<ConnectorActionEndpoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<ConnectorPanelTone>,
}

impl ConnectorPanelRow {
    pub fn new(kind: ConnectorPanelKind, label: impl Into<String>) -> Self {
        Self {
            kind,
            label: label.into(),
            key: None,
            source: None,
            options_source: None,
            options: Vec::new(),
            endpoint: None,
            action_id: None,
            confirm: None,
            text: None,
            url: None,
            placeholder: None,
            description: None,
            tone: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorPackRef {
    pub id: String,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorUiSpec {
    #[serde(default)]
    pub panel: Vec<ConnectorPanelRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectorManifest {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<ConnectorPackRef>,
    #[serde(default)]
    pub transport: ConnectorTransport,
    #[serde(default)]
    pub protocol: ConnectorProtocol,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub server: Option<ConnectorServerSpec>,
    #[serde(default)]
    pub auth: Option<ConnectorAuthSpec>,
    #[serde(default)]
    pub secrets: Vec<ConnectorSecretSpec>,
    #[serde(default)]
    pub config: Vec<ConnectorConfigSpec>,
    #[serde(default)]
    pub poll: Option<ConnectorPollSpec>,
    #[serde(default)]
    pub inbound: ConnectorInboundSpec,
    #[serde(default)]
    pub outbound: ConnectorOutboundSpec,
    #[serde(default)]
    pub ui: ConnectorUiSpec,
}

fn default_true() -> bool {
    true
}

fn default_get_method() -> String {
    "GET".to_string()
}

fn default_post_method() -> String {
    "POST".to_string()
}

fn default_health_path() -> String {
    "/health".to_string()
}

fn default_startup_timeout_secs() -> u64 {
    15
}

fn default_auth_header() -> String {
    "Authorization".to_string()
}

fn default_poll_interval_secs() -> u64 {
    2
}

fn default_long_poll_secs() -> u64 {
    25
}

fn default_poll_timeout_secs() -> u64 {
    35
}

fn default_poll_limit() -> usize {
    50
}

pub fn workspace_connectors_dir(workspace: &Path) -> PathBuf {
    workspace.join(WORKSPACE_CONNECTORS_DIR)
}

pub fn connector_path(workspace: &Path, id: &str) -> PathBuf {
    workspace_connectors_dir(workspace).join(format!("{id}.yml"))
}

pub fn connector_assets_dir(workspace: &Path, id: &str) -> PathBuf {
    workspace_connectors_dir(workspace).join(id)
}

fn valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_uppercase() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
}

fn valid_server_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn valid_config_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

pub fn is_safe_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('\r')
        || trimmed.contains('\n')
        || trimmed.contains('\0')
    {
        return false;
    }
    let Ok(parsed) = reqwest::Url::parse(trimmed) else {
        return false;
    };
    matches!(parsed.scheme(), "https" | "http")
        && parsed.host_str().is_some_and(|host| !host.is_empty())
}

fn trim_optional_string(slot: &mut Option<String>) {
    if let Some(value) = slot.as_mut() {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            *slot = None;
        } else {
            *value = trimmed;
        }
    }
}

fn is_ui_source(source: &str) -> bool {
    source.starts_with("ui.") && source.len() > 3
}

fn is_config_source(source: &str) -> bool {
    source.starts_with("config.") && source.len() > 7
}

fn is_runtime_source(source: &str) -> bool {
    source.starts_with("runtime.") && source.len() > 8
}

pub fn default_panel_rows(manifest: &ConnectorManifest) -> Vec<ConnectorPanelRow> {
    let mut rows = Vec::new();
    let mut status = ConnectorPanelRow::new(ConnectorPanelKind::Status, "Connected");
    status.source = Some("runtime.connected".to_string());
    rows.push(status);

    let mut toggle = ConnectorPanelRow::new(ConnectorPanelKind::Toggle, "Enabled");
    toggle.source = Some("config.enabled".to_string());
    rows.push(toggle);

    if manifest.server.is_some() {
        let mut srv = ConnectorPanelRow::new(ConnectorPanelKind::Info, "Server");
        srv.source = Some("runtime.server_state".to_string());
        rows.push(srv);
    }

    for secret in &manifest.secrets {
        let mut row = ConnectorPanelRow::new(ConnectorPanelKind::Secret, &secret.key);
        row.key = Some(secret.key.clone());
        if !secret.description.is_empty() {
            row.description = Some(secret.description.clone());
        }
        rows.push(row);
    }

    for cfg in &manifest.config {
        let label = if cfg.label.is_empty() {
            cfg.key.as_str()
        } else {
            cfg.label.as_str()
        };
        let mut row = ConnectorPanelRow::new(ConnectorPanelKind::Config, label);
        row.key = Some(cfg.key.clone());
        if !cfg.placeholder.is_empty() {
            row.placeholder = Some(cfg.placeholder.clone());
        }
        if !cfg.description.is_empty() {
            row.description = Some(cfg.description.clone());
        }
        rows.push(row);
    }

    let mut test_action = ConnectorPanelRow::new(ConnectorPanelKind::Action, "Test connection");
    test_action.endpoint = Some(ConnectorActionEndpoint::Test);
    rows.push(test_action);

    if manifest.server.is_some() {
        let mut restart_action =
            ConnectorPanelRow::new(ConnectorPanelKind::Action, "Restart server");
        restart_action.endpoint = Some(ConnectorActionEndpoint::RestartServer);
        rows.push(restart_action);

        rows.push(ConnectorPanelRow::new(
            ConnectorPanelKind::Logs,
            "Server logs",
        ));
    }

    if manifest.transport == ConnectorTransport::Poll {
        let mut reset_action = ConnectorPanelRow::new(ConnectorPanelKind::Action, "Reset cursor");
        reset_action.endpoint = Some(ConnectorActionEndpoint::ResetCursor);
        reset_action.confirm = Some("Reset the stored poll cursor for this connector?".to_string());
        rows.push(reset_action);
    }

    rows
}

fn validate_base_url(url: &str) -> Result<()> {
    let parsed =
        reqwest::Url::parse(url).map_err(|err| anyhow::anyhow!("invalid base_url: {err}"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("base_url cannot contain username or password");
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        bail!("base_url cannot contain query or fragment");
    }
    let host = parsed.host_str().unwrap_or("");
    let allowed = match parsed.scheme() {
        "https" => !host.is_empty(),
        "http" => matches!(host, "127.0.0.1" | "localhost" | "[::1]"),
        _ => false,
    };
    if !allowed {
        bail!("base_url must use https:// (or http://127.0.0.1 / http://localhost / http://[::1])");
    }
    Ok(())
}

fn validate_path(path: &str, field: &str) -> Result<()> {
    ensure!(!path.trim().is_empty(), "{field} must not be empty");
    ensure!(path.starts_with('/'), "{field} must start with '/'");
    ensure!(
        !path.contains("..")
            && !path.contains('\n')
            && !path.contains('\r')
            && !path.contains('\0'),
        "{field} contains an invalid sequence"
    );
    Ok(())
}

fn validate_method(method: &str, field: &str) -> Result<()> {
    ensure!(
        matches!(method, "GET" | "POST" | "PUT" | "PATCH" | "DELETE"),
        "{field} must be GET, POST, PUT, PATCH, or DELETE"
    );
    Ok(())
}

fn validate_headers(headers: &BTreeMap<String, String>, field: &str) -> Result<()> {
    for (name, value) in headers {
        let trimmed = name.trim();
        ensure!(
            !trimmed.is_empty()
                && !trimmed.contains(':')
                && !trimmed
                    .bytes()
                    .any(|b| b <= 0x20 || b == 0x7f || !b.is_ascii()),
            "{field} header name '{name}' is invalid"
        );
        ensure!(
            !value.contains('\r') && !value.contains('\n') && !value.contains('\0'),
            "{field} header '{name}' value contains control characters"
        );
    }
    Ok(())
}

fn validate_relative_cwd(cwd: &str) -> Result<()> {
    let trimmed = cwd.trim();
    ensure!(!trimmed.is_empty(), "server.cwd must not be empty");
    ensure!(
        !trimmed.contains('\0') && !trimmed.contains('\r') && !trimmed.contains('\n'),
        "server.cwd contains invalid characters"
    );
    let path = Path::new(trimmed);
    ensure!(!path.is_absolute(), "server.cwd must be workspace-relative");
    for comp in path.components() {
        ensure!(
            matches!(comp, Component::Normal(_) | Component::CurDir),
            "server.cwd cannot escape workspace"
        );
    }
    Ok(())
}

fn validate_server_spec(server: &mut ConnectorServerSpec) -> Result<()> {
    server.command = server.command.trim().to_string();
    ensure!(
        !server.command.is_empty()
            && !server.command.contains('\0')
            && !server.command.contains('\r')
            && !server.command.contains('\n'),
        "server.command must be non-empty and single-line"
    );
    if let Some(cwd) = server.cwd.as_mut() {
        let trimmed = cwd.trim().to_string();
        if trimmed.is_empty() {
            server.cwd = None;
        } else {
            validate_relative_cwd(&trimmed)?;
            *cwd = trimmed;
        }
    }
    server.health_path = server.health_path.trim().to_string();
    if server.health_path.is_empty() {
        server.health_path = default_health_path();
    }
    validate_path(&server.health_path, "server.health_path")?;
    server.startup_timeout_secs = server
        .startup_timeout_secs
        .clamp(MIN_STARTUP_TIMEOUT_SECS, MAX_STARTUP_TIMEOUT_SECS);
    for (key, value) in &server.env {
        ensure!(
            valid_server_env_key(key),
            "server.env key '{key}' must match [A-Za-z_][A-Za-z0-9_]*"
        );
        ensure!(
            !value.contains('\0') && !value.contains('\r') && !value.contains('\n'),
            "server.env value for '{key}' contains invalid control characters"
        );
    }
    Ok(())
}

pub fn normalize_connector_manifest(mut manifest: ConnectorManifest) -> Result<ConnectorManifest> {
    manifest.id = validate_custom_tool_id(&manifest.id)?;
    manifest.title = manifest.title.trim().to_string();
    ensure!(
        !manifest.title.is_empty(),
        "connector title must not be empty"
    );
    manifest.description = manifest.description.trim().to_string();
    if let Some(pack) = manifest.pack.as_mut() {
        let trimmed_id = pack.id.trim().to_string();
        let trimmed_version = pack.version.trim().to_string();
        if trimmed_id.is_empty() && trimmed_version.is_empty() {
            manifest.pack = None;
        } else {
            pack.id = validate_custom_tool_id(&trimmed_id)?;
            ensure!(
                !trimmed_version.is_empty(),
                "pack.version must not be empty"
            );
            pack.version = trimmed_version;
        }
    }

    if let Some(base_url) = manifest.base_url.as_mut() {
        let trimmed = base_url.trim().trim_end_matches('/').to_string();
        if trimmed.is_empty() {
            manifest.base_url = None;
        } else {
            validate_base_url(&trimmed)?;
            *base_url = trimmed;
        }
    }
    if let Some(server) = manifest.server.as_mut() {
        validate_server_spec(server)?;
    }
    ensure!(
        manifest.base_url.is_some() ^ manifest.server.is_some(),
        "connector must specify exactly one of base_url or server"
    );

    if let Some(auth) = manifest.auth.as_mut() {
        auth.header = auth.header.trim().to_string();
        if auth.header.is_empty() {
            auth.header = default_auth_header();
        }
        let mut map = BTreeMap::new();
        map.insert(auth.header.clone(), auth.value.clone());
        validate_headers(&map, "auth")?;
    }

    ensure!(
        manifest.secrets.len() <= MAX_SECRETS,
        "connector declares more than {MAX_SECRETS} secrets"
    );
    let mut secret_keys = BTreeSet::new();
    for secret in &mut manifest.secrets {
        secret.key = secret.key.trim().to_string();
        ensure!(
            valid_env_key(&secret.key),
            "secret key '{}' must match [A-Z_][A-Z0-9_]*",
            secret.key
        );
        ensure!(
            secret_keys.insert(secret.key.clone()),
            "duplicate secret key '{}'",
            secret.key
        );
        secret.description = secret.description.trim().to_string();
    }

    ensure!(
        manifest.config.len() <= MAX_CONFIG,
        "connector declares more than {MAX_CONFIG} config entries"
    );
    let mut config_keys = BTreeSet::new();
    for entry in &mut manifest.config {
        entry.key = entry.key.trim().to_string();
        ensure!(
            valid_config_key(&entry.key),
            "config key '{}' must match [a-z_][a-z0-9_]*",
            entry.key
        );
        ensure!(
            config_keys.insert(entry.key.clone()),
            "duplicate config key '{}'",
            entry.key
        );
        entry.label = entry.label.trim().to_string();
        entry.description = entry.description.trim().to_string();
        entry.placeholder = entry.placeholder.trim().to_string();
    }

    match manifest.transport {
        ConnectorTransport::Push => {
            ensure!(
                manifest.poll.is_none(),
                "push transport must not declare a poll section"
            );
        }
        ConnectorTransport::Poll => {
            if manifest.protocol == ConnectorProtocol::HubV1 && manifest.poll.is_none() {
                manifest.poll = Some(ConnectorPollSpec {
                    path: Some("/events".to_string()),
                    method: default_get_method(),
                    headers: BTreeMap::new(),
                    query: BTreeMap::new(),
                    body: None,
                    interval_secs: default_poll_interval_secs(),
                    long_poll_secs: default_long_poll_secs(),
                    timeout_secs: default_poll_timeout_secs(),
                    limit: default_poll_limit(),
                    items_path: None,
                    cursor_field: None,
                    cursor: None,
                });
            }
            let poll = manifest
                .poll
                .as_mut()
                .ok_or_else(|| anyhow::anyhow!("poll transport requires a poll section"))?;
            match manifest.protocol {
                ConnectorProtocol::HubV1 => {
                    let path = poll
                        .path
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("/events")
                        .to_string();
                    validate_path(&path, "poll.path")?;
                    poll.path = Some(path);
                }
                ConnectorProtocol::Http => {
                    let path = poll
                        .path
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| anyhow::anyhow!("http poll requires poll.path"))?
                        .to_string();
                    validate_path(&path, "poll.path")?;
                    poll.path = Some(path);
                }
            }
            poll.method = poll.method.trim().to_ascii_uppercase();
            ensure!(
                matches!(poll.method.as_str(), "GET" | "POST"),
                "poll.method must be GET or POST"
            );
            validate_headers(&poll.headers, "poll.headers")?;
            poll.interval_secs = poll
                .interval_secs
                .clamp(MIN_POLL_INTERVAL_SECS, MAX_POLL_INTERVAL_SECS);
            poll.long_poll_secs = poll.long_poll_secs.min(60);
            let min_timeout = 5.max(poll.long_poll_secs + 5);
            poll.timeout_secs = poll.timeout_secs.clamp(min_timeout, 90);
            poll.limit = poll.limit.clamp(1, 200);
            if let Some(cursor) = poll.cursor.as_mut() {
                cursor.path = cursor.path.trim().to_string();
                ensure!(
                    !cursor.path.is_empty(),
                    "poll.cursor.path must not be empty"
                );
            }
        }
    }

    match manifest.protocol {
        ConnectorProtocol::HubV1 => {
            let path = manifest
                .outbound
                .path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("/messages")
                .to_string();
            validate_path(&path, "outbound.path")?;
            manifest.outbound.path = Some(path);

            let resolved_path = manifest
                .outbound
                .resolved_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("/resolved")
                .to_string();
            validate_path(&resolved_path, "outbound.resolved_path")?;
            manifest.outbound.resolved_path = Some(resolved_path);
        }
        ConnectorProtocol::Http => {
            let path = manifest
                .outbound
                .path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("http outbound requires outbound.path"))?
                .to_string();
            validate_path(&path, "outbound.path")?;
            manifest.outbound.path = Some(path);
            let body_empty = manifest
                .outbound
                .body
                .as_deref()
                .is_none_or(|b| b.trim().is_empty());
            ensure!(!body_empty, "http outbound.body must not be empty");
        }
    }
    manifest.outbound.method = manifest.outbound.method.trim().to_ascii_uppercase();
    validate_method(&manifest.outbound.method, "outbound.method")?;
    validate_headers(&manifest.outbound.headers, "outbound.headers")?;
    ensure!(
        manifest.outbound.actions.len() <= 8,
        "connector declares more than 8 outbound actions"
    );
    let mut action_ids = BTreeSet::new();
    for action in &mut manifest.outbound.actions {
        action.id = action.id.trim().to_string();
        action.label = action.label.trim().to_string();
        ensure!(
            !action.id.is_empty() && !action.id.contains(':'),
            "outbound action id must be non-empty and must not contain ':'"
        );
        ensure!(
            action_ids.insert(action.id.clone()),
            "duplicate outbound action id '{}'",
            action.id
        );
        ensure!(
            !action.label.is_empty(),
            "outbound action label must not be empty"
        );
    }

    if let Some(key) = manifest.inbound.allowed_senders_config.as_mut() {
        *key = key.trim().to_string();
        if key.is_empty() {
            manifest.inbound.allowed_senders_config = None;
        } else {
            ensure!(
                config_keys.contains(key.as_str()),
                "inbound.allowed_senders_config '{key}' is not declared in config"
            );
        }
    }
    if let Some(key) = manifest.inbound.allowed_chats_config.as_mut() {
        *key = key.trim().to_string();
        if key.is_empty() {
            manifest.inbound.allowed_chats_config = None;
        } else {
            ensure!(
                config_keys.contains(key.as_str()),
                "inbound.allowed_chats_config '{key}' is not declared in config"
            );
        }
    }
    if let Some(agent) = manifest.inbound.target_agent.as_mut() {
        let trimmed = agent.trim().to_string();
        if trimmed.is_empty() {
            manifest.inbound.target_agent = None;
        } else {
            *agent = trimmed;
        }
    }

    ensure!(
        manifest.ui.panel.len() <= MAX_PANEL_ROWS,
        "connector declares more than {MAX_PANEL_ROWS} panel rows"
    );
    for row in &mut manifest.ui.panel {
        row.label = row.label.trim().to_string();
        trim_optional_string(&mut row.key);
        trim_optional_string(&mut row.source);
        trim_optional_string(&mut row.options_source);
        trim_optional_string(&mut row.action_id);
        trim_optional_string(&mut row.confirm);
        trim_optional_string(&mut row.text);
        trim_optional_string(&mut row.url);
        trim_optional_string(&mut row.placeholder);
        trim_optional_string(&mut row.description);

        match row.kind {
            ConnectorPanelKind::Status => {
                let source = row
                    .source
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("panel row of kind Status requires a source"))?;
                ensure!(
                    source == "runtime.connected" || is_ui_source(source),
                    "Status panel row source '{source}' must be 'runtime.connected' or 'ui.<key>'"
                );
            }
            ConnectorPanelKind::Info => {
                let source = row
                    .source
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("panel row of kind Info requires a source"))?;
                ensure!(
                    is_runtime_source(source) || is_config_source(source) || is_ui_source(source),
                    "Info panel row source '{source}' must start with runtime., config., or ui."
                );
            }
            ConnectorPanelKind::Secret => {
                let key = row
                    .key
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("panel row of kind Secret requires a key"))?;
                ensure!(
                    secret_keys.contains(key),
                    "Secret panel row key '{key}' is not declared in secrets"
                );
            }
            ConnectorPanelKind::Config | ConnectorPanelKind::Textarea => {
                let key = row.key.as_deref().ok_or_else(|| {
                    anyhow::anyhow!("panel row of kind {:?} requires a key", row.kind)
                })?;
                ensure!(
                    config_keys.contains(key),
                    "{:?} panel row key '{key}' is not declared in config",
                    row.kind
                );
            }
            ConnectorPanelKind::Select => {
                let key = row
                    .key
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("panel row of kind Select requires a key"))?;
                ensure!(
                    config_keys.contains(key),
                    "Select panel row key '{key}' is not declared in config"
                );
                ensure!(
                    row.options.len() <= MAX_SELECT_OPTIONS,
                    "Select panel row declares more than {MAX_SELECT_OPTIONS} options"
                );
                for option in &mut row.options {
                    option.value = option.value.trim().to_string();
                    option.label = option.label.trim().to_string();
                    ensure!(
                        !option.value.is_empty(),
                        "Select option value must not be empty"
                    );
                    if option.label.is_empty() {
                        option.label = option.value.clone();
                    }
                }
                let has_dynamic = row.options_source.as_deref().is_some_and(is_ui_source);
                if let Some(src) = row.options_source.as_deref() {
                    ensure!(
                        is_ui_source(src),
                        "Select options_source '{src}' must use 'ui.<key>'"
                    );
                }
                ensure!(
                    !row.options.is_empty() || has_dynamic,
                    "Select panel row requires static options or ui.<key> options_source"
                );
            }
            ConnectorPanelKind::Toggle => {
                if row.source.as_deref() == Some("config.enabled") {
                    continue;
                }
                let key = row.key.as_deref().ok_or_else(|| {
                    anyhow::anyhow!(
                        "Toggle panel row requires source 'config.enabled' or a declared config key"
                    )
                })?;
                ensure!(
                    config_keys.contains(key),
                    "Toggle panel row key '{key}' is not declared in config"
                );
            }
            ConnectorPanelKind::Action => {
                let endpoint = row.endpoint.ok_or_else(|| {
                    anyhow::anyhow!("panel row of kind Action requires an endpoint")
                })?;
                if endpoint == ConnectorActionEndpoint::Custom {
                    ensure!(
                        manifest.protocol == ConnectorProtocol::HubV1,
                        "custom panel actions require hub_v1 protocol"
                    );
                    let action_id = row.action_id.as_deref().ok_or_else(|| {
                        anyhow::anyhow!("custom Action panel row requires action_id")
                    })?;
                    row.action_id = Some(validate_custom_tool_id(action_id)?);
                }
            }
            ConnectorPanelKind::Notice | ConnectorPanelKind::Copy => {
                let valid = row.text.is_some()
                    || row.source.as_deref().is_some_and(|s| {
                        is_runtime_source(s) || is_config_source(s) || is_ui_source(s)
                    });
                ensure!(
                    valid,
                    "panel row of kind {:?} requires text or a runtime./config./ui. source",
                    row.kind
                );
            }
            ConnectorPanelKind::Link => {
                if let Some(url) = row.url.as_deref() {
                    ensure!(
                        is_safe_http_url(url),
                        "Link panel row url must use http:// or https://"
                    );
                }
                let valid_source = row
                    .source
                    .as_deref()
                    .is_some_and(|s| is_ui_source(s) || is_config_source(s));
                ensure!(
                    row.url.is_some() || valid_source,
                    "Link panel row requires url or a ui./config. source"
                );
            }
            ConnectorPanelKind::Stats => {
                if let Some(src) = row.source.as_deref() {
                    ensure!(
                        is_ui_source(src),
                        "Stats panel row source '{src}' must use 'ui.<key>'"
                    );
                }
            }
            ConnectorPanelKind::Logs => {}
            ConnectorPanelKind::Section => {
                ensure!(!row.label.is_empty(), "Section panel row requires a label");
            }
        }
    }

    Ok(manifest)
}

pub fn connector_schema_json() -> serde_json::Value {
    serde_json::json!({
        "manifest_schema": schemars::schema_for!(ConnectorManifest),
        "hub_v1": {
            "health": "GET /health -> { ok: true, protocol: 'hub_v1', ready: true, detail? }",
            "messages": "POST /messages <- { protocol, event, workspace, workspace_name, connector_id, item_id, thread_key, chat_id, title, text, detail, actions, question?, questions? } -> { ok?, chat_id?, message_id? }",
            "resolved": "POST /resolved <- { protocol, item_id, external_message_id, chat_id, status }",
            "events": "GET /events?cursor=&wait_secs=&limit= -> { next_cursor, events: [{ event_key, kind: 'message'|'action', chat_id, thread_key?, sender_id?, sender_name?, text?, action_data?, answer_text?, answers?: [{ header, selected: [string] }] }] }",
            "ui": "GET /ui (optional) -> { fields?: {key: string}, statuses?: {key: {label, tone?}}, options?: {key: [{value, label}]}, stats?: {key: [{label, value, tone?}]} }",
            "actions": "POST /actions (optional, for panel endpoint=custom) <- { protocol, workspace, connector_id, action_id, config } -> { ok, detail?, error?, ui? }",
            "action_payload": {
                "id": "string matching manifest.outbound.actions[].id",
                "label": "button label string",
                "decision": "accept | accept_session | decline | grant | deny",
                "callback": "string '<prefix>:<short_id>:<action_id>' to send back as event.action_data"
            },
            "question_payload": {
                "header": "string",
                "prompt": "string",
                "options": ["string"],
                "multi_select": "boolean"
            },
            "callbacks": {
                "format": "<prefix>:<short_id>:<action_id>",
                "prefixes": {
                    "approval": "ap",
                    "question": "ap",
                    "permission_request": "pm"
                },
                "validation": "action_id must match manifest.outbound.actions[].id, except question items accept 'ap:<short_id>:answers' with validated answers[]; chat_id must match recorded external_chat when non-empty"
            },
            "decisions_by_kind": {
                "approval": ["accept", "accept_session", "decline"],
                "question": ["accept", "decline"],
                "permission_request": ["grant", "deny"]
            },
            "answer_text": {
                "approval": "for decision='decline', non-empty answer_text resolves as decline_with_reason(answer_text); empty/omitted resolves as decline",
                "question": "for structured multi-question / option-based questionnaires, Hub sends questions[] with empty actions[] and accepts action_data='ap:<short_id>:answers' + answers=[{header, selected:[...]}]; non-empty answer_text is submitted as a single answer; otherwise decision 'accept' -> 'yes', 'decline' -> 'no'",
                "permission_request": "non-empty answer_text is appended to the operator decision note"
            },
            "managed_server_layout": {
                "manifest_path": ".meerai/connectors/<id>.yml",
                "assets_dir": ".meerai/connectors/<id>/",
                "extensions_config": ".meerai/connectors/<id>/extensions.yml (workspace-owned, preserved across official pack updates)",
                "extensions_dir": ".meerai/connectors/<id>/extensions/ (workspace-owned Python plugins with EXT_API_VERSION = 1 and optional requirements.txt, preserved across pack updates; hashed into connector_sha256)",
                "trust": "manifest and assets_dir are SHA-256 hashed together; create or update resets trust until operator re-trusts"
            },
            "extensions_contract": {
                "api_version": 1,
                "declarative_yml": {
                    "version": 1,
                    "suppress_events": "list or comma-separated event names",
                    "commands": "[{ command, description?, mode: 'orchestrator'|'local', prompt_prefix?, prompt_template?, thread_key?, reply? }]",
                    "outbound_routes": "[{ match: { event?, text_contains?, title_contains?, thread_key? }, chat_id?, message_thread_id?, suppress?, title_prefix? }]"
                },
                "python_hooks": {
                    "required_constant": "EXT_API_VERSION = 1",
                    "register_commands": "(ctx) -> list[{command, description} | (command, description)]",
                    "on_inbound": "(ctx, event) -> None | {action: 'pass'|'drop'} | {action: 'reply', text, title?, markdown?} | {action: 'rewrite', event?: {...}, text?, answer_text?, thread_key?}",
                    "on_outbound": "(ctx, payload) -> None | {action: 'drop'} | {suppress: true} | replacement payload dict",
                    "on_action": "(ctx, action_id, payload) -> None | result dict"
                },
                "context": [
                    "api_version",
                    "connector_id",
                    "workspace",
                    "default_chat_id",
                    "config (read-only snapshot excluding keys containing token or secret)",
                    "log(message)",
                    "is_allowed(chat_id, sender_id='')",
                    "await send_message(text, chat_id=None, title='', markdown=True, message_thread_id=None)",
                    "await send_typing(chat_id)"
                ],
                "secrets": "no general vault access; only keys declared in manifest.secrets are injected as env vars into the managed server process",
                "network_and_deps": "outbound HTTP is allowed; optional extensions/requirements.txt is installed by uv",
                "schedules": "no built-in scheduler; use Hub schedule triggers with hub-connector_send",
                "trust": "editing extensions.yml or extensions/*.py updates connector_sha256 and resets trust until operator re-trusts",
                "sample_extensions_yml": "version: 1\ncommands:\n  - command: alerts\n    description: Summarize open incidents\n    mode: orchestrator\n    prompt_template: \"Summarize active alerts. Focus: {args}\"\n    thread_key: ops-alerts\n  - command: runbook\n    description: Show quick runbook link\n    mode: local\n    reply: \"Runbook: see docs/runbook.md ({args})\"\noutbound_routes:\n  - match:\n      event: message\n      title_contains: \"[CRITICAL]\"\n    title_prefix: \"URGENT \"\n",
                "sample_plugin_py": "EXT_API_VERSION = 1\n\ndef register_commands(ctx):\n    return [{\"command\": \"extping\", \"description\": \"Check extension status\"}]\n\nasync def on_inbound(ctx, event):\n    text = str(event.get(\"text\") or \"\").strip()\n    if text == \"/extping\":\n        return {\"action\": \"reply\", \"text\": f\"ok from {ctx.connector_id}\"}\n    if text.startswith(\"/note \"):\n        return {\"action\": \"rewrite\", \"text\": f\"[Note] {text[6:].strip()}\", \"thread_key\": \"ops-notes\"}\n    return {\"action\": \"pass\"}\n\ndef on_outbound(ctx, payload):\n    if payload.get(\"event\") == \"message\" and \"[SILENT]\" in str(payload.get(\"text\") or \"\"):\n        return {\"action\": \"drop\"}\n    return None\n",
                "docs": "docs/hub-connectors.md"
            },
            "managed_server_env": [
                "MEERAI_CONNECTOR_HOST",
                "MEERAI_CONNECTOR_PORT",
                "MEERAI_CONNECTOR_TOKEN",
                "MEERAI_CONNECTOR_ID",
                "MEERAI_WORKSPACE",
                "MEERAI_CONFIG_JSON"
            ]
        },
        "panel_sources": [
            "runtime.connected",
            "runtime.server_state",
            "runtime.last_poll_at",
            "runtime.last_error",
            "config.enabled",
            "config.<key>",
            "ui.<key>"
        ],
        "http_placeholders": [
            "{secret:KEY}",
            "{config:KEY}",
            "{cursor}",
            "{text}",
            "{title}",
            "{workspace}",
            "{detail}",
            "{chat_id}",
            "{thread_key}",
            "{actions}"
        ],
        "actions_template_placeholders": [
            "{id}",
            "{label}",
            "{decision}",
            "{callback}"
        ],
        "inbound_routing": {
            "target_agent": "agent name or id in this workspace; null/omitted routes to the active workspace orchestrator"
        },
        "tools": {
            "hub-connector_schema": "authoritative schema and runtime contract (complete; do not inspect external source trees)",
            "hub-connector_list": "list configured workspace connectors with trust and runtime status",
            "hub-connector_create": "create connector manifest in .meerai/connectors/<id>.yml (requires trust)",
            "hub-connector_update": "update enabled flag, merge non-secret config, or replace manifest (resets trust)",
            "hub-connector_install_pack": "install or update an official connector pack into .meerai/connectors/<id> (resets trust)",
            "hub-connector_test": "probe connector endpoint with stored secrets",
            "hub-connector_send": "send an on-demand message through a trusted, enabled connector (chat_id overrides must match configured chat_id or allowed_chats)",
            "hub-connector_remove": "delete connector manifest and stop runtime task"
        }
    })
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(true)
}

pub fn load_workspace_connectors(workspace: &Path) -> (Vec<ConnectorManifest>, Vec<String>) {
    let dir = workspace_connectors_dir(workspace);
    if !dir.is_dir() || is_symlink(&dir) {
        return (Vec::new(), Vec::new());
    }
    let mut warnings = Vec::new();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            return (Vec::new(), vec![format!("read {}: {error}", dir.display())]);
        }
    };

    let mut paths = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        if !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| matches!(ext, "yml" | "yaml"))
        {
            continue;
        }
        if is_symlink(&path) {
            warnings.push(format!("ignoring symlink connector {}", path.display()));
            continue;
        }
        if path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();

    let mut connectors = Vec::new();
    for path in paths {
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(error) => {
                warnings.push(format!("read {}: {error}", path.display()));
                continue;
            }
        };
        if raw.len() > MAX_CONNECTOR_BYTES {
            warnings.push(format!(
                "ignoring {}: manifest exceeds {MAX_CONNECTOR_BYTES} bytes",
                path.display()
            ));
            continue;
        }
        let mut parsed: ConnectorManifest = match serde_yaml::from_str(&raw) {
            Ok(parsed) => parsed,
            Err(error) => {
                warnings.push(format!("parse {}: {error}", path.display()));
                continue;
            }
        };
        if parsed.id.trim().is_empty()
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            parsed.id = stem.to_string();
        }
        match normalize_connector_manifest(parsed) {
            Ok(connector) => {
                if connectors
                    .iter()
                    .any(|existing: &ConnectorManifest| existing.id == connector.id)
                {
                    warnings.push(format!(
                        "ignoring duplicate connector '{}' at {}",
                        connector.id,
                        path.display()
                    ));
                } else {
                    connectors.push(connector);
                }
            }
            Err(error) => warnings.push(format!("ignoring {}: {error}", path.display())),
        }
    }
    connectors.sort_by(|left, right| left.id.cmp(&right.id));
    (connectors, warnings)
}

pub fn load_workspace_connector(workspace: &Path, id: &str) -> Result<Option<ConnectorManifest>> {
    let clean_id = validate_custom_tool_id(id)?;
    let (connectors, _) = load_workspace_connectors(workspace);
    Ok(connectors.into_iter().find(|c| c.id == clean_id))
}

pub fn save_workspace_connector(workspace: &Path, manifest: &ConnectorManifest) -> Result<()> {
    let normalized = normalize_connector_manifest(manifest.clone())?;
    let dir = workspace_connectors_dir(workspace);
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let path = dir.join(format!("{}.yml", normalized.id));
    let yaml = serde_yaml::to_string(&normalized).context("encode connector manifest")?;
    fs::write(&path, yaml).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub fn delete_workspace_connector(workspace: &Path, id: &str) -> Result<bool> {
    let clean_id = validate_custom_tool_id(id)?;
    let dir = workspace_connectors_dir(workspace);
    let mut removed = false;
    for ext in ["yml", "yaml"] {
        let path = dir.join(format!("{clean_id}.{ext}"));
        if fs::symlink_metadata(&path).is_ok() {
            fs::remove_file(&path).with_context(|| format!("remove {}", path.display()))?;
            removed = true;
        }
    }
    Ok(removed)
}

fn find_manifest_file(workspace: &Path, clean_id: &str) -> Option<PathBuf> {
    let dir = workspace_connectors_dir(workspace);
    if !dir.is_dir() || is_symlink(&dir) {
        return None;
    }
    for ext in ["yml", "yaml"] {
        let path = dir.join(format!("{clean_id}.{ext}"));
        if fs::symlink_metadata(&path).is_ok_and(|m| !m.file_type().is_symlink() && m.is_file()) {
            return Some(path);
        }
    }
    None
}

fn collect_asset_files(
    root: &Path,
    current: &Path,
    out: &mut Vec<(String, PathBuf)>,
    total_bytes: &mut u64,
) -> Option<()> {
    let entries = fs::read_dir(current).ok()?;
    for entry in entries {
        let entry = entry.ok()?;
        let path = entry.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| IGNORED_ASSET_ENTRIES.contains(&name))
        {
            continue;
        }
        let meta = fs::symlink_metadata(&path).ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
        if meta.is_dir() {
            collect_asset_files(root, &path, out, total_bytes)?;
        } else if meta.is_file() {
            if out.len() >= MAX_ASSET_FILES {
                return None;
            }
            *total_bytes = total_bytes.checked_add(meta.len())?;
            if *total_bytes > MAX_ASSET_BYTES {
                return None;
            }
            let rel = path
                .strip_prefix(root)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
    Some(())
}

pub fn connector_sha256(workspace: &Path, id: &str) -> Option<String> {
    let clean_id = validate_custom_tool_id(id).ok()?;
    let manifest_path = find_manifest_file(workspace, &clean_id)?;
    let manifest_bytes = fs::read(&manifest_path).ok()?;
    let mut hasher = Sha256::new();
    if let Some(name) = manifest_path.file_name().and_then(|n| n.to_str()) {
        hasher.update(name.as_bytes());
        hasher.update([0u8]);
    }
    hasher.update(manifest_bytes.len().to_le_bytes());
    hasher.update(&manifest_bytes);

    let assets_dir = connector_assets_dir(workspace, &clean_id);
    if let Ok(meta) = fs::symlink_metadata(&assets_dir) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return None;
        }
        let mut files = Vec::new();
        let mut total_bytes = 0u64;
        collect_asset_files(&assets_dir, &assets_dir, &mut files, &mut total_bytes)?;
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (rel, path) in files {
            let bytes = fs::read(&path).ok()?;
            hasher.update(rel.as_bytes());
            hasher.update([0u8]);
            hasher.update(bytes.len().to_le_bytes());
            hasher.update(&bytes);
        }
    }

    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    Some(out)
}

fn trust_entry_key(workspace: &Path, connector_id: &str) -> String {
    format!("{}\0{connector_id}", canonical_trust_key(workspace))
}

pub fn connector_trust_state(
    workspace: &Path,
    id: &str,
    store: Option<&meerai_store::Store>,
) -> TrustState {
    let Ok(clean_id) = validate_custom_tool_id(id) else {
        return TrustState::Absent;
    };
    let Some(current_hash) = connector_sha256(workspace, &clean_id) else {
        let manifest_exists = find_manifest_file(workspace, &clean_id).is_some();
        return if manifest_exists {
            TrustState::NeedsTrust
        } else {
            TrustState::Absent
        };
    };
    let key = trust_entry_key(workspace, &clean_id);
    let trusted = store
        .and_then(|s| {
            s.config()
                .get::<BTreeMap<String, String>>(HUB_TRUSTED_CONNECTORS_V2_KEY)
                .ok()
                .flatten()
        })
        .and_then(|map| map.get(&key).cloned());
    if trusted.as_deref() == Some(current_hash.as_str()) {
        TrustState::Trusted
    } else {
        TrustState::NeedsTrust
    }
}

pub fn trust_workspace_connector_in_store(
    workspace: &Path,
    id: &str,
    store: &meerai_store::Store,
) -> Result<bool> {
    let clean_id = validate_custom_tool_id(id)?;
    let Some(hash) = connector_sha256(workspace, &clean_id) else {
        return Ok(false);
    };
    let key = trust_entry_key(workspace, &clean_id);
    let mut map: BTreeMap<String, String> = store
        .config()
        .get(HUB_TRUSTED_CONNECTORS_V2_KEY)?
        .unwrap_or_default();
    let changed = map.get(&key).map(String::as_str) != Some(hash.as_str());
    if changed {
        map.insert(key, hash);
        store.config().set(HUB_TRUSTED_CONNECTORS_V2_KEY, &map)?;
    }
    Ok(changed)
}

pub fn untrust_workspace_connector_in_store(
    workspace: &Path,
    id: &str,
    store: &meerai_store::Store,
) -> Result<bool> {
    let clean_id = validate_custom_tool_id(id)?;
    let key = trust_entry_key(workspace, &clean_id);
    let mut map: BTreeMap<String, String> = store
        .config()
        .get(HUB_TRUSTED_CONNECTORS_V2_KEY)?
        .unwrap_or_default();
    let removed = map.remove(&key).is_some();
    if removed {
        store.config().set(HUB_TRUSTED_CONNECTORS_V2_KEY, &map)?;
    }
    Ok(removed)
}

pub fn workspace_connectors_trust_state(
    workspace: &Path,
    store: Option<&meerai_store::Store>,
) -> TrustState {
    let dir = workspace_connectors_dir(workspace);
    if !dir.is_dir() {
        return TrustState::Absent;
    }
    if is_symlink(&dir) {
        return TrustState::NeedsTrust;
    }
    let has_any_yaml = fs::read_dir(&dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .any(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| matches!(ext, "yml" | "yaml"))
        });
    if !has_any_yaml {
        return TrustState::Absent;
    }
    let (connectors, warnings) = load_workspace_connectors(workspace);
    if !warnings.is_empty() || connectors.is_empty() {
        return TrustState::NeedsTrust;
    }
    if connectors
        .iter()
        .all(|c| connector_trust_state(workspace, &c.id, store) == TrustState::Trusted)
    {
        TrustState::Trusted
    } else {
        TrustState::NeedsTrust
    }
}

pub fn trust_workspace_connectors_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let (connectors, _) = load_workspace_connectors(workspace);
    if connectors.is_empty() {
        return Ok(false);
    }
    let mut any_changed = false;
    for manifest in connectors {
        if trust_workspace_connector_in_store(workspace, &manifest.id, store)? {
            any_changed = true;
        }
    }
    Ok(any_changed)
}

pub fn untrust_workspace_connectors_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let prefix = format!("{}\0", canonical_trust_key(workspace));
    let mut map: BTreeMap<String, String> = store
        .config()
        .get(HUB_TRUSTED_CONNECTORS_V2_KEY)?
        .unwrap_or_default();
    let before = map.len();
    map.retain(|key, _| !key.starts_with(&prefix));
    let changed = map.len() != before;
    if changed {
        store.config().set(HUB_TRUSTED_CONNECTORS_V2_KEY, &map)?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_store::Store;
    use tempfile::TempDir;

    fn sample_hub_v1_manifest(id: &str) -> ConnectorManifest {
        ConnectorManifest {
            id: id.to_string(),
            title: "Generic Bridge".to_string(),
            description: "Two-way bridge server".to_string(),
            enabled: true,
            pack: None,
            transport: ConnectorTransport::Poll,
            protocol: ConnectorProtocol::HubV1,
            base_url: None,
            server: Some(ConnectorServerSpec {
                command: "node".to_string(),
                args: vec![format!(".meerai/connectors/{id}/server.mjs")],
                cwd: Some(format!(".meerai/connectors/{id}")),
                health_path: "/health".to_string(),
                startup_timeout_secs: 15,
                restart_policy: ConnectorRestartPolicy::OnFailure,
                env: BTreeMap::new(),
            }),
            auth: None,
            secrets: vec![ConnectorSecretSpec {
                key: "BRIDGE_TOKEN".to_string(),
                description: "Bridge token".to_string(),
                is_secret: true,
            }],
            config: vec![ConnectorConfigSpec {
                key: "allowed_senders".to_string(),
                label: "Allowed senders".to_string(),
                default: String::new(),
                description: String::new(),
                placeholder: String::new(),
            }],
            poll: None,
            inbound: ConnectorInboundSpec {
                allowed_senders_config: Some("allowed_senders".to_string()),
                ..Default::default()
            },
            outbound: ConnectorOutboundSpec {
                notify: vec![ConnectorNotifyKind::Approval, ConnectorNotifyKind::Reply],
                ..Default::default()
            },
            ui: ConnectorUiSpec {
                panel: vec![
                    ConnectorPanelRow {
                        source: Some("runtime.connected".to_string()),
                        ..ConnectorPanelRow::new(ConnectorPanelKind::Status, "Connected")
                    },
                    ConnectorPanelRow {
                        endpoint: Some(ConnectorActionEndpoint::Test),
                        ..ConnectorPanelRow::new(ConnectorPanelKind::Action, "Test")
                    },
                ],
            },
        }
    }

    fn sample_http_push_manifest(id: &str) -> ConnectorManifest {
        ConnectorManifest {
            id: id.to_string(),
            title: "Ops Alerts".to_string(),
            description: "Push alerts".to_string(),
            enabled: true,
            pack: None,
            transport: ConnectorTransport::Push,
            protocol: ConnectorProtocol::Http,
            base_url: Some("https://api.example.com".to_string()),
            server: None,
            auth: None,
            secrets: vec![ConnectorSecretSpec {
                key: "OPS_TOKEN".to_string(),
                description: "Token".to_string(),
                is_secret: true,
            }],
            config: Vec::new(),
            poll: None,
            inbound: ConnectorInboundSpec::default(),
            outbound: ConnectorOutboundSpec {
                notify: vec![ConnectorNotifyKind::FailedRun],
                path: Some("/v1/messages".to_string()),
                body: Some(r#"{"text":"{text}"}"#.to_string()),
                ..Default::default()
            },
            ui: ConnectorUiSpec::default(),
        }
    }

    #[test]
    fn hub_v1_and_http_push_manifests_normalize() {
        let hub_v1 = normalize_connector_manifest(sample_hub_v1_manifest("chat-bridge")).unwrap();
        assert_eq!(hub_v1.transport, ConnectorTransport::Poll);
        assert_eq!(hub_v1.protocol, ConnectorProtocol::HubV1);
        assert_eq!(
            hub_v1.poll.as_ref().and_then(|p| p.path.as_deref()),
            Some("/events")
        );
        assert_eq!(hub_v1.outbound.path.as_deref(), Some("/messages"));
        assert_eq!(hub_v1.outbound.resolved_path.as_deref(), Some("/resolved"));

        let push = normalize_connector_manifest(sample_http_push_manifest("ops-alerts")).unwrap();
        assert_eq!(push.transport, ConnectorTransport::Push);
        assert_eq!(push.protocol, ConnectorProtocol::Http);
        assert!(push.poll.is_none());
    }

    #[test]
    fn rejects_invalid_manifest_combinations() {
        let mut both = sample_hub_v1_manifest("both");
        both.base_url = Some("https://example.com".to_string());
        assert!(normalize_connector_manifest(both).is_err());

        let mut neither = sample_http_push_manifest("neither");
        neither.base_url = None;
        assert!(normalize_connector_manifest(neither).is_err());

        let mut plain_http = sample_http_push_manifest("plain");
        plain_http.base_url = Some("http://example.com".to_string());
        assert!(normalize_connector_manifest(plain_http).is_err());

        let mut bad_cwd = sample_hub_v1_manifest("bad-cwd");
        bad_cwd.server.as_mut().unwrap().cwd = Some("../outside".to_string());
        assert!(normalize_connector_manifest(bad_cwd).is_err());

        let mut bad_header = sample_http_push_manifest("bad-hdr");
        bad_header
            .outbound
            .headers
            .insert("X-Test".to_string(), "line1\nline2".to_string());
        assert!(normalize_connector_manifest(bad_header).is_err());

        let mut push_with_poll = sample_http_push_manifest("push-poll");
        push_with_poll.poll = Some(ConnectorPollSpec {
            path: Some("/poll".to_string()),
            method: "GET".to_string(),
            headers: BTreeMap::new(),
            query: BTreeMap::new(),
            body: None,
            interval_secs: 5,
            long_poll_secs: 0,
            timeout_secs: 10,
            limit: 10,
            items_path: None,
            cursor_field: None,
            cursor: None,
        });
        assert!(normalize_connector_manifest(push_with_poll).is_err());
    }

    #[test]
    fn per_connector_trust_is_isolated_and_hashes_asset_dir() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("ws");
        fs::create_dir_all(&ws).unwrap();
        let store = Store::open(dir.path().join("store.db")).unwrap();

        let alpha = sample_hub_v1_manifest("alpha");
        let beta = sample_http_push_manifest("beta");
        save_workspace_connector(&ws, &alpha).unwrap();
        save_workspace_connector(&ws, &beta).unwrap();

        let asset_dir = connector_assets_dir(&ws, "alpha");
        fs::create_dir_all(&asset_dir).unwrap();
        fs::write(asset_dir.join("server.mjs"), "console.log('v1');").unwrap();

        assert_eq!(
            connector_trust_state(&ws, "alpha", Some(&store)),
            TrustState::NeedsTrust
        );
        assert_eq!(
            connector_trust_state(&ws, "beta", Some(&store)),
            TrustState::NeedsTrust
        );

        assert!(trust_workspace_connector_in_store(&ws, "alpha", &store).unwrap());
        assert_eq!(
            connector_trust_state(&ws, "alpha", Some(&store)),
            TrustState::Trusted
        );
        assert_eq!(
            connector_trust_state(&ws, "beta", Some(&store)),
            TrustState::NeedsTrust
        );
        assert_eq!(
            workspace_connectors_trust_state(&ws, Some(&store)),
            TrustState::NeedsTrust
        );

        fs::write(asset_dir.join("server.mjs"), "console.log('v2');").unwrap();
        assert_eq!(
            connector_trust_state(&ws, "alpha", Some(&store)),
            TrustState::NeedsTrust
        );

        assert!(trust_workspace_connector_in_store(&ws, "alpha", &store).unwrap());
        assert!(untrust_workspace_connector_in_store(&ws, "alpha", &store).unwrap());
        assert_eq!(
            connector_trust_state(&ws, "alpha", Some(&store)),
            TrustState::NeedsTrust
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_in_connector_dir_fail_trust_check() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("ws");
        fs::create_dir_all(&ws).unwrap();
        let store = Store::open(dir.path().join("store.db")).unwrap();

        let alpha = sample_hub_v1_manifest("alpha");
        save_workspace_connector(&ws, &alpha).unwrap();
        let asset_dir = connector_assets_dir(&ws, "alpha");
        fs::create_dir_all(&asset_dir).unwrap();
        let target = dir.path().join("outside.txt");
        fs::write(&target, "outside").unwrap();
        std::os::unix::fs::symlink(&target, asset_dir.join("link.txt")).unwrap();

        assert!(connector_sha256(&ws, "alpha").is_none());
        assert_eq!(
            connector_trust_state(&ws, "alpha", Some(&store)),
            TrustState::NeedsTrust
        );
    }

    #[test]
    fn schema_export_includes_manifest_and_hub_v1() {
        let schema = connector_schema_json();
        assert!(schema.get("manifest_schema").is_some());
        let hub_v1 = schema.get("hub_v1").expect("hub_v1 schema");
        assert!(hub_v1.get("action_payload").is_some());
        assert!(hub_v1.get("question_payload").is_some());
        assert!(hub_v1.get("callbacks").is_some());
        assert!(hub_v1.get("decisions_by_kind").is_some());
        assert!(hub_v1.get("answer_text").is_some());
        assert!(hub_v1.get("managed_server_layout").is_some());
        assert!(schema.get("panel_sources").is_some());
        assert!(schema.get("http_placeholders").is_some());
        assert!(schema.get("actions_template_placeholders").is_some());
        assert!(schema.get("tools").is_some());
    }

    #[test]
    fn expanded_panel_rows_validate_and_reject_unsafe_inputs() {
        let mut m = sample_hub_v1_manifest("rich-panel");
        m.config.push(ConnectorConfigSpec {
            key: "mode".to_string(),
            label: "Mode".to_string(),
            default: "auto".to_string(),
            description: "Delivery mode".to_string(),
            placeholder: String::new(),
        });
        m.config.push(ConnectorConfigSpec {
            key: "mention_only".to_string(),
            label: "Mention only".to_string(),
            default: "false".to_string(),
            description: String::new(),
            placeholder: String::new(),
        });
        m.ui.panel = vec![
            ConnectorPanelRow::new(ConnectorPanelKind::Section, "Authentication"),
            ConnectorPanelRow {
                key: Some("BRIDGE_TOKEN".to_string()),
                ..ConnectorPanelRow::new(ConnectorPanelKind::Secret, "Bridge token")
            },
            ConnectorPanelRow {
                key: Some("allowed_senders".to_string()),
                ..ConnectorPanelRow::new(ConnectorPanelKind::Textarea, "Allowed senders")
            },
            ConnectorPanelRow {
                key: Some("mode".to_string()),
                options_source: Some("ui.modes".to_string()),
                options: vec![ConnectorSelectOption {
                    value: "auto".to_string(),
                    label: String::new(),
                }],
                ..ConnectorPanelRow::new(ConnectorPanelKind::Select, "Mode")
            },
            ConnectorPanelRow {
                key: Some("mention_only".to_string()),
                ..ConnectorPanelRow::new(ConnectorPanelKind::Toggle, "Mention only")
            },
            ConnectorPanelRow {
                endpoint: Some(ConnectorActionEndpoint::Custom),
                action_id: Some("sync_channels".to_string()),
                confirm: Some("Sync now?".to_string()),
                ..ConnectorPanelRow::new(ConnectorPanelKind::Action, "Sync")
            },
            ConnectorPanelRow {
                text: Some("Authorize via OAuth".to_string()),
                tone: Some(ConnectorPanelTone::Info),
                ..ConnectorPanelRow::new(ConnectorPanelKind::Notice, "Note")
            },
            ConnectorPanelRow {
                url: Some("https://discord.com/developers".to_string()),
                ..ConnectorPanelRow::new(ConnectorPanelKind::Link, "Open portal")
            },
            ConnectorPanelRow {
                source: Some("ui.callback_url".to_string()),
                ..ConnectorPanelRow::new(ConnectorPanelKind::Copy, "Callback")
            },
            ConnectorPanelRow {
                source: Some("ui.stats".to_string()),
                ..ConnectorPanelRow::new(ConnectorPanelKind::Stats, "Usage")
            },
            ConnectorPanelRow::new(ConnectorPanelKind::Logs, "Server logs"),
        ];
        let normalized = normalize_connector_manifest(m.clone()).unwrap();
        assert_eq!(normalized.ui.panel[3].options[0].label, "auto");

        let mut bad_link = m.clone();
        bad_link.ui.panel = vec![ConnectorPanelRow {
            url: Some("javascript:alert(1)".to_string()),
            ..ConnectorPanelRow::new(ConnectorPanelKind::Link, "XSS")
        }];
        assert!(normalize_connector_manifest(bad_link).is_err());

        let mut bad_toggle = m.clone();
        bad_toggle.ui.panel = vec![ConnectorPanelRow {
            key: Some("undeclared_flag".to_string()),
            ..ConnectorPanelRow::new(ConnectorPanelKind::Toggle, "Flag")
        }];
        assert!(normalize_connector_manifest(bad_toggle).is_err());

        let mut bad_http_custom = sample_http_push_manifest("http-custom");
        bad_http_custom.ui.panel = vec![ConnectorPanelRow {
            endpoint: Some(ConnectorActionEndpoint::Custom),
            action_id: Some("sync".to_string()),
            ..ConnectorPanelRow::new(ConnectorPanelKind::Action, "Sync")
        }];
        assert!(normalize_connector_manifest(bad_http_custom).is_err());

        let mut missing_action_id = m;
        missing_action_id.ui.panel = vec![ConnectorPanelRow {
            endpoint: Some(ConnectorActionEndpoint::Custom),
            ..ConnectorPanelRow::new(ConnectorPanelKind::Action, "Sync")
        }];
        assert!(normalize_connector_manifest(missing_action_id).is_err());
    }

    #[test]
    fn default_panel_rows_cover_secrets_config_actions_and_logs() {
        let mut m = sample_hub_v1_manifest("auto-panel");
        m.ui.panel.clear();
        let rows = default_panel_rows(&m);
        let kinds: Vec<ConnectorPanelKind> = rows.iter().map(|r| r.kind).collect();
        assert!(kinds.contains(&ConnectorPanelKind::Status));
        assert!(kinds.contains(&ConnectorPanelKind::Toggle));
        assert!(kinds.contains(&ConnectorPanelKind::Info));
        assert!(kinds.contains(&ConnectorPanelKind::Secret));
        assert!(kinds.contains(&ConnectorPanelKind::Config));
        assert!(kinds.contains(&ConnectorPanelKind::Action));
        assert!(kinds.contains(&ConnectorPanelKind::Logs));
    }

    #[cfg(unix)]
    #[test]
    fn connector_sha256_ignores_venv_and_pycache_including_nested_symlinks() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("ws");
        fs::create_dir_all(&ws).unwrap();
        let store = Store::open(dir.path().join("store.db")).unwrap();

        let alpha = sample_hub_v1_manifest("alpha");
        save_workspace_connector(&ws, &alpha).unwrap();
        let asset_dir = connector_assets_dir(&ws, "alpha");
        fs::create_dir_all(&asset_dir).unwrap();
        fs::write(asset_dir.join("server.py"), "print('ok')").unwrap();
        fs::write(asset_dir.join("pyproject.toml"), "[project]\nname='a'\n").unwrap();

        let base_hash = connector_sha256(&ws, "alpha").expect("base hash");
        assert!(trust_workspace_connector_in_store(&ws, "alpha", &store).unwrap());

        let venv_bin = asset_dir.join(".venv/bin");
        fs::create_dir_all(&venv_bin).unwrap();
        let pycache = asset_dir.join("__pycache__");
        fs::create_dir_all(&pycache).unwrap();
        fs::write(pycache.join("server.cpython-312.pyc"), b"compiled").unwrap();
        let target = dir.path().join("python3");
        fs::write(&target, "bin").unwrap();
        std::os::unix::fs::symlink(&target, venv_bin.join("python3")).unwrap();

        assert_eq!(
            connector_sha256(&ws, "alpha").as_deref(),
            Some(base_hash.as_str())
        );
        assert_eq!(
            connector_trust_state(&ws, "alpha", Some(&store)),
            TrustState::Trusted
        );

        fs::write(asset_dir.join("server.py"), "print('changed')").unwrap();
        assert_ne!(
            connector_sha256(&ws, "alpha").as_deref(),
            Some(base_hash.as_str())
        );
        assert_eq!(
            connector_trust_state(&ws, "alpha", Some(&store)),
            TrustState::NeedsTrust
        );
    }

    #[test]
    fn connector_pack_ref_normalizes_and_validates() {
        let mut m = sample_hub_v1_manifest("telegram");
        m.pack = Some(ConnectorPackRef {
            id: "  telegram ".to_string(),
            version: " 1.0.0 ".to_string(),
        });
        let normalized = normalize_connector_manifest(m).unwrap();
        assert_eq!(
            normalized.pack,
            Some(ConnectorPackRef {
                id: "telegram".to_string(),
                version: "1.0.0".to_string(),
            })
        );

        let mut bad = sample_hub_v1_manifest("telegram");
        bad.pack = Some(ConnectorPackRef {
            id: "telegram".to_string(),
            version: "   ".to_string(),
        });
        assert!(normalize_connector_manifest(bad).is_err());
    }
}
