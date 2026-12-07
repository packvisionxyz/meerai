use std::collections::BTreeMap;

use crate::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "type",
    content = "data"
)]
pub enum BackendKind {
    Native,
    Acp {
        preset: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remote_session_id: Option<String>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AcpPresetDto {
    pub id: String,
    pub label: String,
    pub command: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AgentInfoDto {
    pub id: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SkillInfoDto {
    pub id: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpServerInfoDto {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum McpAuthKindDto {
    #[default]
    None,
    Bearer,
    Env,
    Oauth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum McpAuthStateDto {
    Started,
    Completed,
    Failed,
    Cleared,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpAuthStatusDto {
    pub server: String,
    pub kind: String,
    pub enabled: bool,
    pub status: String,
    pub configured_auth: McpAuthKindDto,
    pub stored_auth: McpAuthKindDto,
    pub has_token: bool,
    pub has_refresh_token: bool,
    pub expired: bool,
    pub refreshed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub env_keys: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpAuthStatusResponse {
    pub servers: Vec<McpAuthStatusDto>,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerInfoDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpOAuthStartRequest {
    pub server: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpOAuthStartResponse {
    pub server: String,
    pub authorize_url: String,
    pub callback_url: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpOAuthCompleteRequest {
    pub server: String,
    pub callback_input: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpAuthStoreRequest {
    pub server: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearer_token: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpAuthClearRequest {
    pub server: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct McpAuthActionResponse {
    pub server: McpAuthStatusDto,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerInfoDto>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HostInfoDto {
    pub workspace_root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub acp_presets: Vec<AcpPresetDto>,
    #[serde(default)]
    pub agents: Vec<AgentInfoDto>,
    #[serde(default)]
    pub skills: Vec<SkillInfoDto>,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerInfoDto>,
    #[serde(default)]
    pub enabled_tools: Vec<String>,
    #[serde(default)]
    pub hooks_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_available: Option<String>,
    #[serde(default)]
    pub install_hint: String,
    #[serde(default)]
    pub settings: SettingsSnapshotDto,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SnapshotResponse {
    pub event_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_session_id: Option<String>,
    pub sessions: Vec<SessionSummaryDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_session: Option<SessionDetailDto>,
    #[serde(default)]
    pub file_changes: Vec<FileChangeDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_info: Option<HostInfoDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    pub status: String,
    pub exposure: String,
    pub port: u16,
    pub hub_enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DaemonStatusResponse {
    pub pid: u32,
    pub version: String,
    pub exposure: String,
    pub bind_addr: String,
    pub port: u16,
    #[serde(default)]
    pub public_origins: Vec<String>,
    pub auth_mode: String,
    pub cloudflare_access_enabled: bool,
    pub hub_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_root: Option<String>,
    pub started_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_data_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_data_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_vault_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_vault_mode: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct BootstrapTokenResponse {
    pub token: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AuthLoginRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    pub password: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AuthStatusResponse {
    pub authenticated: bool,
    pub exposure: String,
    pub auth_mode: String,
    pub cloudflare_access_enabled: bool,
    #[serde(default)]
    pub public_origins: Vec<String>,
}
