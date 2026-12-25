use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::secrets::{Credential, McpCredential, SecretStore};
use meerai_common::settings::{AppSettings, load_user_settings};
use meerai_core::env::now_millis;
use meerai_core::prompt::MCP_AUTH_CHAT_RULE;
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    ToolRun, Toolset, async_trait,
};
use meerai_mcp::{
    McpAuthConfig, McpAuthResolver, McpError, McpRegistry, McpServerConfig, McpSetupReport,
    McpTool, McpToolset, McpTransport, ResolvedMcpAuth, ServerReport, ServerStatus,
    build_hub_workspace_setup, build_setup, callback_input_is_bare_code,
    check_http_auth_requirement, connect_with_auth, default_resolver,
    exchange_oauth_code_with_resource, mcp_vault_key, parse_oauth_callback_input,
    refresh_oauth_token_with_resource, start_oauth_flow_with_probe_scopes, validate_oauth_callback,
    wait_for_oauth_callback_verified,
};
use meerai_store::{CachedMcpTool, HubMcpGrant, HubPermissionLevel};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, broadcast};

pub const TOOL_MCP_SEARCH: &str = "mcp-search";
pub const MCP_SEARCH_ALL_RESOURCE: &str = "_all/mcp-search";
pub const TOOL_MCP_AUTH_STATUS: &str = "mcp-auth_status";
pub const TOOL_MCP_AUTH_START: &str = "mcp-auth_start";
pub const TOOL_MCP_AUTH_COMPLETE: &str = "mcp-auth_complete";
pub const TOOL_MCP_AUTH_STORE: &str = "mcp-auth_store";
pub const TOOL_MCP_AUTH_CLEAR: &str = "mcp-auth_clear";

const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const OAUTH_WAIT_TIMEOUT: Duration = Duration::from_secs(300);
const OAUTH_REFRESH_MARGIN_MS: u64 = 60_000;

#[derive(Clone, Debug)]
pub struct PendingMcpOAuthState {
    pub state: String,
    pub redirect_uri: String,
    pub code_verifier: String,
    pub client_id: String,
    pub token_endpoint: String,
    pub scopes: Vec<String>,
    pub resource: String,
    pub issuer: Option<String>,
    pub require_iss: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum McpAuthNotice {
    Started {
        server: String,
        authorize_url: String,
        callback_url: String,
        state: String,
    },
    Completed {
        server: String,
    },
    Failed {
        server: String,
        message: String,
    },
    Cleared {
        server: String,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineMcpAuthKind {
    #[default]
    None,
    Bearer,
    Env,
    Oauth,
}

impl EngineMcpAuthKind {
    pub fn from_config(cfg: &McpAuthConfig) -> Self {
        match cfg {
            McpAuthConfig::None => Self::None,
            McpAuthConfig::Bearer { .. } => Self::Bearer,
            McpAuthConfig::Env { .. } => Self::Env,
            McpAuthConfig::OAuth { .. } => Self::Oauth,
        }
    }

    pub fn from_credential(cred: &McpCredential) -> Self {
        match cred {
            McpCredential::Bearer { .. } => Self::Bearer,
            McpCredential::Env { .. } => Self::Env,
            McpCredential::OAuth { .. } => Self::Oauth,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineMcpAuthStatus {
    pub server: String,
    pub kind: String,
    pub enabled: bool,
    pub status: String,
    pub configured_auth: EngineMcpAuthKind,
    pub stored_auth: EngineMcpAuthKind,
    pub has_token: bool,
    pub has_refresh_token: bool,
    pub expired: bool,
    pub refreshed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineMcpOAuthStart {
    pub server: String,
    pub authorize_url: String,
    pub callback_url: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineMcpSearchServer {
    pub server: String,
    pub status: String,
    pub auth_required: bool,
    pub callable_now: bool,
    pub cached_tools: usize,
    pub live_tools: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineMcpToolMatch {
    pub server: String,
    pub name: String,
    pub runtime_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub read_only: bool,
    pub callable_now: bool,
    pub auth_required: bool,
    pub source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineMcpSearchResponse {
    pub servers: Vec<EngineMcpSearchServer>,
    pub matches: Vec<EngineMcpToolMatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
}

pub type ProbeStatusMap = BTreeMap<(PathBuf, String), (ServerStatus, Option<String>)>;

#[derive(Debug)]
pub struct McpAuthRuntime {
    pub pending_oauth: Mutex<BTreeMap<(String, String), PendingMcpOAuthState>>,
    pub live_toolsets: RwLock<BTreeMap<PathBuf, Vec<Arc<McpToolset>>>>,
    pub tool_cache: RwLock<BTreeMap<(PathBuf, String), Vec<McpTool>>>,
    pub probe_statuses: RwLock<ProbeStatusMap>,
    pub events_tx: broadcast::Sender<McpAuthNotice>,
}

impl Default for McpAuthRuntime {
    fn default() -> Self {
        let (events_tx, _) = broadcast::channel(64);
        Self {
            pending_oauth: Mutex::new(BTreeMap::new()),
            live_toolsets: RwLock::new(BTreeMap::new()),
            tool_cache: RwLock::new(BTreeMap::new()),
            probe_statuses: RwLock::new(BTreeMap::new()),
            events_tx,
        }
    }
}

impl McpAuthRuntime {
    pub fn subscribe(&self) -> broadcast::Receiver<McpAuthNotice> {
        self.events_tx.subscribe()
    }

    pub fn update_live_toolsets(&self, project_root: &Path, toolsets: Vec<Arc<McpToolset>>) {
        let key = canonical_path_buf(project_root);
        let mut guard = self
            .live_toolsets
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert(key, toolsets);
    }

    pub fn merge_live_toolset(&self, project_root: &Path, toolset: Arc<McpToolset>) {
        let key = canonical_path_buf(project_root);
        let mut guard = self
            .live_toolsets
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let list = guard.entry(key).or_default();
        if let Some(pos) = list
            .iter()
            .position(|existing| existing.server_name() == toolset.server_name())
        {
            list[pos] = toolset;
        } else {
            list.push(toolset);
        }
    }

    pub fn remove_live_toolsets(&self, project_root: &Path) {
        let key = canonical_path_buf(project_root);
        let mut guard = self
            .live_toolsets
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.remove(project_root);
        guard.remove(&key);
    }

    pub fn clear_project_state(&self, project_root: &Path) {
        let key = canonical_path_buf(project_root);
        {
            let mut guard = self
                .live_toolsets
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.remove(project_root);
            guard.remove(&key);
        }
        {
            let mut guard = self
                .tool_cache
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.retain(|(root, _), _| root != project_root && root != &key);
        }
        {
            let mut guard = self
                .probe_statuses
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.retain(|(root, _), _| root != project_root && root != &key);
        }
    }

    pub fn clear_live_toolsets(&self) {
        let mut guard = self
            .live_toolsets
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.clear();
    }

    pub fn record_cached_tools(&self, project_root: &Path, server: &str, tools: &[McpTool]) {
        let key = (canonical_path_buf(project_root), server.to_string());
        let mut guard = self
            .tool_cache
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert(key, tools.to_vec());
    }

    pub fn cached_tools(&self, project_root: &Path, server: Option<&str>) -> Vec<McpTool> {
        let key = canonical_path_buf(project_root);
        let guard = self
            .tool_cache
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .iter()
            .filter(|((root, srv), _)| root == &key && server.is_none_or(|target| srv == target))
            .flat_map(|(_, tools)| tools.iter().cloned())
            .collect()
    }

    pub fn set_probe_status(
        &self,
        project_root: &Path,
        server: &str,
        status: ServerStatus,
        detail: Option<String>,
    ) {
        let key = (canonical_path_buf(project_root), server.to_string());
        let mut guard = self
            .probe_statuses
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert(key, (status, detail));
    }

    pub fn probe_status(
        &self,
        project_root: &Path,
        server: &str,
    ) -> Option<(ServerStatus, Option<String>)> {
        let key = (canonical_path_buf(project_root), server.to_string());
        self.probe_statuses
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&key)
            .cloned()
    }

    pub fn clear_probe_statuses(&self) {
        self.probe_statuses
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
}

pub struct LiveMcpToolset {
    runtime: Arc<McpAuthRuntime>,
    project_key: PathBuf,
    grants_filter: Option<Vec<HubMcpGrant>>,
}

impl LiveMcpToolset {
    pub fn new(
        runtime: Arc<McpAuthRuntime>,
        project_root: &Path,
        grants_filter: Option<Vec<HubMcpGrant>>,
    ) -> Self {
        Self {
            runtime,
            project_key: canonical_path_buf(project_root),
            grants_filter,
        }
    }

    fn server_allowed(&self, server: &str) -> bool {
        let Some(grants) = &self.grants_filter else {
            return true;
        };
        let mut matched: Option<HubPermissionLevel> = None;
        for grant in grants {
            if grant.server == "*" || grant.server == server {
                matched = Some(grant.permission);
            }
        }
        matches!(
            matched,
            Some(HubPermissionLevel::Ask | HubPermissionLevel::Allow)
        )
    }

    fn active_toolsets(&self) -> Vec<Arc<McpToolset>> {
        let guard = self
            .runtime
            .live_toolsets
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(entries) = guard.get(&self.project_key) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter(|toolset| self.server_allowed(toolset.server_name()))
            .cloned()
            .collect()
    }

    fn find_owner(&self, fn_name: &str) -> Option<Arc<McpToolset>> {
        self.active_toolsets()
            .into_iter()
            .find(|toolset| toolset.contain(fn_name))
    }
}

#[async_trait]
impl meerai_core::Toolset for LiveMcpToolset {
    fn name(&self) -> String {
        "mcp".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        self.active_toolsets()
            .into_iter()
            .flat_map(|toolset| toolset.definition())
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        self.find_owner(fn_name).is_some()
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        self.find_owner(fn_name)
            .map_or(EffectClass::External, |toolset| toolset.effect_of(fn_name))
    }

    fn effect_of_call(&self, fn_name: &str, args: &str) -> EffectClass {
        self.find_owner(fn_name)
            .map_or(EffectClass::External, |toolset| {
                toolset.effect_of_call(fn_name, args)
            })
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        let Some(toolset) = self.find_owner(fn_name) else {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        };
        toolset.invoke(fn_name, args).await
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        let Some(toolset) = self.find_owner(fn_name) else {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        };
        toolset.invoke_structured(fn_name, args).await
    }

    async fn invoke_structured_unsandboxed(
        &self,
        fn_name: &str,
        args: &str,
    ) -> Result<ToolRun, ToolError> {
        let Some(toolset) = self.find_owner(fn_name) else {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        };
        toolset.invoke_structured_unsandboxed(fn_name, args).await
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        self.find_owner(fn_name)
            .and_then(|toolset| toolset.permission_spec(fn_name))
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        self.find_owner(fn_name)
            .and_then(|toolset| toolset.permission_resource(fn_name, args))
    }

    fn should_spill_output(&self, fn_name: &str) -> bool {
        self.find_owner(fn_name)
            .is_some_and(|toolset| toolset.should_spill_output(fn_name))
    }

    fn grant_path_root(&self, root: &Path) {
        for toolset in self.active_toolsets() {
            toolset.grant_path_root(root);
        }
    }

    fn grant_read_path_root(&self, root: &Path) {
        for toolset in self.active_toolsets() {
            toolset.grant_read_path_root(root);
        }
    }

    fn grant_write_path_root(&self, root: &Path) {
        for toolset in self.active_toolsets() {
            toolset.grant_write_path_root(root);
        }
    }

    fn replace_extra_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        for toolset in self.active_toolsets() {
            toolset.replace_extra_path_roots(read_roots, write_roots);
        }
    }

    fn replace_policy_path_roots(&self, read_roots: &[PathBuf], write_roots: &[PathBuf]) {
        for toolset in self.active_toolsets() {
            toolset.replace_policy_path_roots(read_roots, write_roots);
        }
    }
}

#[derive(Clone)]
pub struct McpAuthService {
    pub paths: RuntimePaths,
    pub secrets: Arc<dyn SecretStore>,
    pub mcp: Arc<Mutex<BTreeMap<PathBuf, McpRegistry>>>,
    pub runtime: Arc<McpAuthRuntime>,
    pub fallback_settings: AppSettings,
}

impl McpAuthService {
    pub fn vault_scope(&self, project_root: &Path) -> String {
        match self.paths.profile {
            RuntimeProfile::Hub | RuntimeProfile::Studio => canonical_path_string(project_root),
            RuntimeProfile::Agent => self
                .paths
                .config_dir
                .as_deref()
                .map(canonical_path_string)
                .unwrap_or_else(|| canonical_path_string(project_root)),
        }
    }

    fn vault_keys(&self, project_root: &Path, server_name: &str) -> Vec<String> {
        let primary_scope = self.vault_scope(project_root);
        let primary = mcp_vault_key(&primary_scope, server_name);
        if self.paths.profile == RuntimeProfile::Agent {
            let project_scope = canonical_path_string(project_root);
            if project_scope != primary_scope {
                return vec![primary, mcp_vault_key(&project_scope, server_name)];
            }
        }
        vec![primary]
    }

    pub fn read_stored_cred(
        &self,
        project_root: &Path,
        server_name: &str,
    ) -> Option<McpCredential> {
        for key in self.vault_keys(project_root, server_name) {
            if let Some(cred) = self
                .secrets
                .read_credential(&key)
                .ok()
                .flatten()
                .and_then(|c| c.mcp().cloned())
            {
                return Some(cred);
            }
        }
        None
    }

    pub fn write_stored_cred(
        &self,
        project_root: &Path,
        server_name: &str,
        cred: McpCredential,
    ) -> Result<()> {
        let key = mcp_vault_key(&self.vault_scope(project_root), server_name);
        self.secrets
            .write_credential(&key, &Credential::Mcp(cred))
            .map_err(|e| anyhow!("{e}"))
    }

    pub fn delete_stored_cred(&self, project_root: &Path, server_name: &str) -> Result<()> {
        for key in self.vault_keys(project_root, server_name) {
            self.secrets
                .delete_credential(&key)
                .map_err(|e| anyhow!("{e}"))?;
        }
        Ok(())
    }

    fn trusted_hash(&self, project_root: &Path) -> Option<String> {
        let user = self
            .paths
            .open_store()
            .ok()
            .and_then(|store| load_user_settings(&store).ok())
            .unwrap_or_else(|| self.fallback_settings.clone());
        user.mcp
            .as_ref()
            .and_then(|mcp| mcp.trusted_hash(project_root))
            .map(ToOwned::to_owned)
    }

    pub fn setup_report(&self, project_root: &Path) -> McpSetupReport {
        let trusted = self.trusted_hash(project_root);
        if self.paths.profile.is_workspace_agnostic() {
            build_hub_workspace_setup(project_root, trusted.as_deref())
        } else {
            build_setup(
                self.paths.config_dir.as_deref(),
                project_root,
                trusted.as_deref(),
            )
        }
    }

    pub async fn refresh_expiring_tokens(
        &self,
        project_root: &Path,
        configs: &[McpServerConfig],
        force_expired: bool,
    ) -> BTreeMap<String, bool> {
        let now = now_millis();
        let mut refreshed_map = BTreeMap::new();
        for server in configs {
            let McpTransport::Http { url, .. } = &server.transport else {
                continue;
            };
            let Some(McpCredential::OAuth {
                expires_at_ms: Some(exp),
                refresh_token: Some(refresh),
                client_id: Some(cid),
                token_endpoint: Some(token_ep),
                scopes,
                ..
            }) = self.read_stored_cred(project_root, &server.name)
            else {
                continue;
            };
            let margin = if force_expired {
                0
            } else {
                OAUTH_REFRESH_MARGIN_MS
            };
            let should_refresh = exp <= now.saturating_add(margin);
            if !should_refresh {
                continue;
            }
            if let Ok(refreshed) =
                refresh_oauth_token_with_resource(&token_ep, &cid, &refresh, &scopes, Some(url))
                    .await
            {
                let next_cred = McpCredential::OAuth {
                    access_token: refreshed.access_token,
                    refresh_token: refreshed.refresh_token.or(Some(refresh)),
                    expires_at_ms: refreshed.expires_at_ms,
                    client_id: Some(cid),
                    token_endpoint: Some(token_ep),
                    scopes: refreshed.scopes,
                };
                if self
                    .write_stored_cred(project_root, &server.name, next_cred)
                    .is_ok()
                {
                    refreshed_map.insert(server.name.clone(), true);
                }
            }
        }
        refreshed_map
    }

    pub fn build_auth_resolver(
        &self,
        project_root: &Path,
        configs: &[McpServerConfig],
    ) -> McpAuthResolver {
        let service = self.clone();
        let project_root = project_root.to_path_buf();
        let configs = configs.to_vec();
        Arc::new(move |server_name: &str| -> Option<ResolvedMcpAuth> {
            let mcp_cred = service.read_stored_cred(&project_root, server_name)?;
            let server_cfg = configs.iter().find(|s| s.name == server_name);
            Some(resolve_mcp_auth_from_cred(server_cfg, &mcp_cred))
        })
    }

    pub fn record_discovered_tools(&self, project_root: &Path, server: &str, tools: &[McpTool]) {
        let canonical = canonical_path_buf(project_root);
        self.runtime.record_cached_tools(&canonical, server, tools);
        if let Ok(store) = self.paths.open_store() {
            let ws = canonical_path_string(&canonical);
            let entries: Vec<CachedMcpTool> = tools
                .iter()
                .map(|tool| CachedMcpTool {
                    server: tool.server.clone(),
                    name: tool.name.clone(),
                    description: tool.description.clone(),
                    schema: tool.schema.clone(),
                    read_only: tool.read_only,
                })
                .collect();
            let _ = store.mcp_cache().upsert_server_tools(&ws, server, &entries);
        }
    }

    pub fn read_cached_tools(&self, project_root: &Path, server: Option<&str>) -> Vec<McpTool> {
        let canonical = canonical_path_buf(project_root);
        let mut by_key: BTreeMap<(String, String), McpTool> = BTreeMap::new();
        if let Ok(store) = self.paths.open_store() {
            let ws = canonical_path_string(&canonical);
            if let Ok(entries) = store.mcp_cache().list_workspace_tools(&ws, server) {
                for entry in entries {
                    by_key.insert(
                        (entry.server.clone(), entry.name.clone()),
                        McpTool {
                            server: entry.server,
                            name: entry.name,
                            description: entry.description,
                            schema: entry.schema,
                            read_only: entry.read_only,
                        },
                    );
                }
            }
        }
        for tool in self.runtime.cached_tools(&canonical, server) {
            by_key.insert((tool.server.clone(), tool.name.clone()), tool);
        }
        by_key.into_values().collect()
    }

    pub fn overlay_cached_reports(
        &self,
        project_root: &Path,
        mut reports: Vec<ServerReport>,
    ) -> Vec<ServerReport> {
        let canonical = canonical_path_buf(project_root);
        let setup = self.setup_report(&canonical);
        let cached = self.read_cached_tools(&canonical, None);
        let mut cached_by_server: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for tool in cached {
            cached_by_server
                .entry(tool.server.clone())
                .or_default()
                .push(tool.runtime_name());
        }
        let now = now_millis();

        for report in &mut reports {
            if report.tools.is_empty()
                && let Some(names) = cached_by_server.get(&report.name)
            {
                report.tools = names.clone();
            }
            if matches!(
                report.status,
                ServerStatus::Connected
                    | ServerStatus::Disabled
                    | ServerStatus::Unsupported
                    | ServerStatus::Untrusted
                    | ServerStatus::Undeclared
            ) {
                continue;
            }
            if let Some((probed_status, probed_detail)) =
                self.runtime.probe_status(&canonical, &report.name)
            {
                report.status = probed_status;
                if probed_detail.is_some() {
                    report.detail = probed_detail;
                }
                continue;
            }
            let cfg = setup.configs.iter().find(|c| c.name == report.name);
            let cred = self.read_stored_cred(&canonical, &report.name);
            let configured_auth = cfg
                .map(|c| EngineMcpAuthKind::from_config(&c.auth))
                .unwrap_or_default();
            let (_, has_token, has_refresh, expired, _, _, _) =
                summarize_cred(cred.as_ref(), cfg, now);
            if (configured_auth != EngineMcpAuthKind::None && !has_token)
                || (expired && !has_refresh)
            {
                report.status = ServerStatus::NeedsAuth;
                if report.detail.is_none() {
                    report.detail = Some("authorization required".to_string());
                }
            }
        }
        reports
    }

    pub async fn invalidate(&self, project_root: &Path) {
        let canonical = canonical_path_buf(project_root);
        let mut guard = self.mcp.lock().await;
        if let Some(reg) = guard.remove(project_root) {
            reg.retire();
        }
        if let Some(reg) = guard.remove(&canonical) {
            reg.retire();
        }
        drop(guard);
        self.runtime.clear_project_state(project_root);
    }

    pub async fn reload_registry_and_live(&self, project_root: &Path) -> McpRegistry {
        let canonical = canonical_path_buf(project_root);
        self.invalidate(&canonical).await;
        let report = self.setup_report(&canonical);
        let _ = self
            .refresh_expiring_tokens(&canonical, &report.configs, false)
            .await;
        let resolver = self.build_auth_resolver(&canonical, &report.configs);
        let registry = McpRegistry::new(report.configs, &canonical).with_auth_resolver(resolver);
        let connected = registry.toolsets_filtered(false).await;
        let mut live: Vec<Arc<McpToolset>> = Vec::new();
        for (name, conn) in connected {
            self.record_discovered_tools(&canonical, &name, conn.tools());
            self.runtime
                .set_probe_status(&canonical, &name, ServerStatus::Connected, None);
            if let Some(cfg) = registry.server(&name) {
                live.push(Arc::new(McpRegistry::build_toolset(conn, cfg.timeout_ms)));
            }
        }
        for srv in registry.servers() {
            if registry.cached(&srv.name).is_some() {
                continue;
            }
            if let Some(detail) = registry.needs_auth_detail(&srv.name) {
                self.runtime.set_probe_status(
                    &canonical,
                    &srv.name,
                    ServerStatus::NeedsAuth,
                    Some(detail),
                );
            } else if let Some(detail) = registry.failure(&srv.name) {
                self.runtime.set_probe_status(
                    &canonical,
                    &srv.name,
                    ServerStatus::Failed,
                    Some(detail),
                );
            }
        }
        self.runtime.update_live_toolsets(&canonical, live);
        let mut guard = self.mcp.lock().await;
        guard.insert(canonical, registry.clone());
        registry
    }

    pub async fn auth_status(
        &self,
        project_root: &Path,
        server_filter: Option<&str>,
        refresh: bool,
    ) -> Result<Vec<EngineMcpAuthStatus>> {
        let canonical = canonical_path_buf(project_root);
        let report = self.setup_report(&canonical);
        let filter = server_filter.map(str::trim).filter(|name| !name.is_empty());
        let configs_to_check: Vec<McpServerConfig> = report
            .configs
            .iter()
            .filter(|cfg| filter.is_none_or(|name| cfg.name == name))
            .cloned()
            .collect();
        let refreshed_map = if refresh {
            self.refresh_expiring_tokens(&canonical, &configs_to_check, false)
                .await
        } else {
            BTreeMap::new()
        };
        if !refreshed_map.is_empty() {
            self.invalidate(&canonical).await;
        }

        let cached_registry = {
            let guard = self.mcp.lock().await;
            guard
                .get(&canonical)
                .or_else(|| guard.get(project_root))
                .filter(|reg| !reg.is_retired())
                .cloned()
        };

        let mut results = Vec::new();
        let mut live_updated = false;
        let resolver = self.build_auth_resolver(&canonical, &report.configs);

        for srv in report.servers {
            if filter.is_some_and(|name| srv.name != name) {
                continue;
            }
            let server_cfg = report.configs.iter().find(|cfg| cfg.name == srv.name);
            let mut cred = self.read_stored_cred(&canonical, &srv.name);
            let mut refreshed = refreshed_map.get(&srv.name).copied().unwrap_or(false);
            let mut status = srv.status;
            let mut tools = srv.tools.clone();
            let mut detail = srv.detail.clone();

            if let Some(reg) = &cached_registry {
                if let Some(conn) = reg.cached(&srv.name) {
                    status = ServerStatus::Connected;
                    self.record_discovered_tools(&canonical, &srv.name, conn.tools());
                    tools = conn.tools().iter().map(|t| t.runtime_name()).collect();
                    detail = if conn.warnings().is_empty() {
                        None
                    } else {
                        Some(conn.warnings().join("; "))
                    };
                } else if let Some(msg) = reg.needs_auth_detail(&srv.name) {
                    status = ServerStatus::NeedsAuth;
                    detail = Some(msg);
                } else if let Some(msg) = reg.failure(&srv.name) {
                    status = ServerStatus::Failed;
                    detail = Some(msg);
                }
            }

            if let Some(cfg) = server_cfg
                && cfg.is_connectable()
                && status != ServerStatus::Connected
                && (cred.is_some() || refresh)
            {
                let resolved = resolver(&cfg.name);
                match &cfg.transport {
                    McpTransport::Http { url, headers } if cred.is_none() => {
                        match check_http_auth_requirement(url, headers, None).await {
                            meerai_mcp::HttpAuthProbe::NeedsAuth { detail: msg, .. } => {
                                status = ServerStatus::NeedsAuth;
                                detail = Some(msg);
                            }
                            meerai_mcp::HttpAuthProbe::Ready => {
                                if let Ok(Ok(conn)) = tokio::time::timeout(
                                    PROBE_TIMEOUT,
                                    connect_with_auth(
                                        cfg,
                                        default_resolver(),
                                        None,
                                        Some(&canonical),
                                    ),
                                )
                                .await
                                {
                                    status = ServerStatus::Connected;
                                    self.record_discovered_tools(
                                        &canonical,
                                        &cfg.name,
                                        conn.tools(),
                                    );
                                    tools = conn.tools().iter().map(|t| t.runtime_name()).collect();
                                    detail = None;
                                    live_updated = true;
                                }
                            }
                            meerai_mcp::HttpAuthProbe::Unreachable(msg) => {
                                status = ServerStatus::Failed;
                                detail = Some(msg);
                            }
                        }
                    }
                    _ if cred.is_some() => {
                        match tokio::time::timeout(
                            PROBE_TIMEOUT,
                            connect_with_auth(
                                cfg,
                                default_resolver(),
                                resolved.as_ref(),
                                Some(&canonical),
                            ),
                        )
                        .await
                        {
                            Ok(Ok(conn)) => {
                                status = ServerStatus::Connected;
                                self.record_discovered_tools(&canonical, &cfg.name, conn.tools());
                                tools = conn.tools().iter().map(|t| t.runtime_name()).collect();
                                detail = None;
                                live_updated = true;
                            }
                            Ok(Err(McpError::AuthRequired(msg))) => {
                                let mut retry_ok = false;
                                if refresh
                                    && let McpTransport::Http { url, .. } = &cfg.transport
                                    && let Some(McpCredential::OAuth {
                                        refresh_token: Some(rt),
                                        client_id: Some(cid),
                                        token_endpoint: Some(ep),
                                        scopes,
                                        ..
                                    }) = cred.clone()
                                    && let Ok(next_tok) = refresh_oauth_token_with_resource(
                                        &ep,
                                        &cid,
                                        &rt,
                                        &scopes,
                                        Some(url),
                                    )
                                    .await
                                {
                                    let next_cred = McpCredential::OAuth {
                                        access_token: next_tok.access_token,
                                        refresh_token: next_tok.refresh_token.or(Some(rt)),
                                        expires_at_ms: next_tok.expires_at_ms,
                                        client_id: Some(cid),
                                        token_endpoint: Some(ep),
                                        scopes: next_tok.scopes,
                                    };
                                    if self
                                        .write_stored_cred(&canonical, &cfg.name, next_cred.clone())
                                        .is_ok()
                                    {
                                        cred = Some(next_cred.clone());
                                        refreshed = true;
                                        let next_resolved =
                                            resolve_mcp_auth_from_cred(Some(cfg), &next_cred);
                                        if let Ok(Ok(conn)) = tokio::time::timeout(
                                            PROBE_TIMEOUT,
                                            connect_with_auth(
                                                cfg,
                                                default_resolver(),
                                                Some(&next_resolved),
                                                Some(&canonical),
                                            ),
                                        )
                                        .await
                                        {
                                            status = ServerStatus::Connected;
                                            self.record_discovered_tools(
                                                &canonical,
                                                &cfg.name,
                                                conn.tools(),
                                            );
                                            tools = conn
                                                .tools()
                                                .iter()
                                                .map(|t| t.runtime_name())
                                                .collect();
                                            detail = None;
                                            live_updated = true;
                                            retry_ok = true;
                                        }
                                    }
                                }
                                if !retry_ok {
                                    status = ServerStatus::NeedsAuth;
                                    detail = Some(msg);
                                }
                            }
                            Ok(Err(err)) => {
                                status = ServerStatus::Failed;
                                detail = Some(err.to_string());
                            }
                            Err(_) => {
                                status = ServerStatus::Failed;
                                detail = Some("connection timed out".to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }

            if status != ServerStatus::Connected
                && let Some((probed_status, probed_detail)) =
                    self.runtime.probe_status(&canonical, &srv.name)
                && !refresh
            {
                status = probed_status;
                if probed_detail.is_some() {
                    detail = probed_detail;
                }
            }

            if matches!(
                status,
                ServerStatus::Connected | ServerStatus::NeedsAuth | ServerStatus::Failed
            ) {
                self.runtime
                    .set_probe_status(&canonical, &srv.name, status, detail.clone());
            }

            if tools.is_empty() {
                tools = self
                    .read_cached_tools(&canonical, Some(&srv.name))
                    .into_iter()
                    .map(|t| t.runtime_name())
                    .collect();
            }

            if let Some(name) = filter
                && srv.name != name
            {
                continue;
            }
            let configured_auth = server_cfg
                .map(|cfg| EngineMcpAuthKind::from_config(&cfg.auth))
                .unwrap_or_default();
            let now = now_millis();
            let (
                stored_auth,
                has_token,
                has_refresh_token,
                expired,
                expires_at_ms,
                scopes,
                env_keys,
            ) = summarize_cred(cred.as_ref(), server_cfg, now);
            results.push(EngineMcpAuthStatus {
                server: srv.name,
                kind: srv.kind,
                enabled: srv.enabled,
                status: status.label().to_string(),
                configured_auth,
                stored_auth,
                has_token,
                has_refresh_token,
                expired,
                refreshed,
                expires_at_ms,
                scopes,
                env_keys,
                tools,
                detail,
            });
        }

        if live_updated {
            let _ = self.reload_registry_and_live(&canonical).await;
        }

        if let Some(name) = filter
            && results.is_empty()
        {
            bail!("MCP server '{name}' not found");
        }

        Ok(results)
    }

    pub async fn auth_start(
        &self,
        project_root: &Path,
        server_name: &str,
    ) -> Result<EngineMcpOAuthStart> {
        let canonical = canonical_path_buf(project_root);
        let name = server_name.trim().to_string();
        if name.is_empty() {
            bail!("MCP server name is required");
        }
        let report = self.setup_report(&canonical);
        let server = report.configs.iter().find(|s| s.name == name);
        let Some(server) = server else {
            if let Some(rep) = report.servers.iter().find(|s| s.name == name) {
                match rep.status {
                    ServerStatus::Untrusted => {
                        bail!(
                            "MCP server '{name}' belongs to an untrusted project .mcp.json; run `/mcp trust` first"
                        );
                    }
                    ServerStatus::Undeclared => {
                        bail!(
                            "MCP server '{name}' must be declared in your user .mcp.json before connecting"
                        );
                    }
                    _ => {}
                }
            }
            bail!("MCP server '{name}' not found");
        };
        if !server.enabled {
            bail!("MCP server '{name}' is disabled");
        }
        let McpTransport::Http { url, headers } = &server.transport else {
            bail!("OAuth sign-in is only supported for HTTP MCP servers");
        };
        let (resource_metadata_url, probe_scopes) =
            match check_http_auth_requirement(url, headers, None).await {
                meerai_mcp::HttpAuthProbe::NeedsAuth {
                    resource_metadata_url,
                    scope,
                    ..
                } => (resource_metadata_url, scope),
                _ => (None, None),
            };
        let pending = start_oauth_flow_with_probe_scopes(
            url,
            &server.auth,
            resource_metadata_url.as_deref(),
            probe_scopes.as_deref(),
        )
        .await?;

        let start_info = EngineMcpOAuthStart {
            server: name.clone(),
            authorize_url: pending.authorize_url.clone(),
            callback_url: pending.redirect_uri.clone(),
            state: pending.state.clone(),
        };
        let pending_state = PendingMcpOAuthState {
            state: pending.state.clone(),
            redirect_uri: pending.redirect_uri.clone(),
            code_verifier: pending.code_verifier.clone(),
            client_id: pending.client_id.clone(),
            token_endpoint: pending.token_endpoint.clone(),
            scopes: pending.scopes.clone(),
            resource: pending.resource.clone(),
            issuer: pending.issuer.clone(),
            require_iss: pending.require_iss,
        };
        let scope_key = self.vault_scope(&canonical);
        self.runtime
            .pending_oauth
            .lock()
            .await
            .insert((scope_key.clone(), name.clone()), pending_state.clone());

        let _ = self.runtime.events_tx.send(McpAuthNotice::Started {
            server: start_info.server.clone(),
            authorize_url: start_info.authorize_url.clone(),
            callback_url: start_info.callback_url.clone(),
            state: start_info.state.clone(),
        });

        if let Some(listener) = pending.listener {
            let bg_service = self.clone();
            let bg_root = canonical.clone();
            let bg_name = name.clone();
            let bg_scope = scope_key;
            tokio::spawn(async move {
                let result = tokio::time::timeout(
                    OAUTH_WAIT_TIMEOUT,
                    wait_for_oauth_callback_verified(
                        &listener,
                        &pending_state.state,
                        pending_state.issuer.as_deref(),
                        pending_state.require_iss,
                    ),
                )
                .await;
                if let Ok(Ok(query)) = result {
                    match exchange_oauth_code_with_resource(
                        &pending_state.token_endpoint,
                        &pending_state.client_id,
                        &query.code,
                        &pending_state.code_verifier,
                        &pending_state.redirect_uri,
                        &pending_state.scopes,
                        Some(&pending_state.resource),
                    )
                    .await
                    {
                        Ok(tokens) => {
                            let cred = McpCredential::OAuth {
                                access_token: tokens.access_token,
                                refresh_token: tokens.refresh_token,
                                expires_at_ms: tokens.expires_at_ms,
                                client_id: Some(pending_state.client_id),
                                token_endpoint: Some(pending_state.token_endpoint),
                                scopes: tokens.scopes,
                            };
                            if bg_service
                                .write_stored_cred(&bg_root, &bg_name, cred)
                                .is_ok()
                            {
                                bg_service
                                    .runtime
                                    .pending_oauth
                                    .lock()
                                    .await
                                    .remove(&(bg_scope, bg_name.clone()));
                                let _ = bg_service.reload_registry_and_live(&bg_root).await;
                                let _ = bg_service
                                    .runtime
                                    .events_tx
                                    .send(McpAuthNotice::Completed { server: bg_name });
                            }
                        }
                        Err(err) => {
                            bg_service
                                .runtime
                                .pending_oauth
                                .lock()
                                .await
                                .remove(&(bg_scope, bg_name.clone()));
                            let _ = bg_service.runtime.events_tx.send(McpAuthNotice::Failed {
                                server: bg_name,
                                message: err.to_string(),
                            });
                        }
                    }
                }
            });
        }

        Ok(start_info)
    }

    pub async fn auth_complete(
        &self,
        project_root: &Path,
        server_name: &str,
        callback_input: &str,
    ) -> Result<EngineMcpAuthStatus> {
        let canonical = canonical_path_buf(project_root);
        let name = server_name.trim().to_string();
        let scope_key = self.vault_scope(&canonical);
        let pending = self
            .runtime
            .pending_oauth
            .lock()
            .await
            .remove(&(scope_key, name.clone()))
            .ok_or_else(|| {
                anyhow!("no active OAuth flow for MCP server '{name}'; start authentication first")
            })?;
        let parsed = parse_oauth_callback_input(callback_input)?;
        let require_state = !callback_input_is_bare_code(callback_input);
        let require_iss = pending.require_iss && require_state;
        validate_oauth_callback(
            &parsed,
            &pending.state,
            pending.issuer.as_deref(),
            require_state,
            require_iss,
        )?;
        let tokens = exchange_oauth_code_with_resource(
            &pending.token_endpoint,
            &pending.client_id,
            &parsed.code,
            &pending.code_verifier,
            &pending.redirect_uri,
            &pending.scopes,
            Some(&pending.resource),
        )
        .await?;
        let cred = McpCredential::OAuth {
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            expires_at_ms: tokens.expires_at_ms,
            client_id: Some(pending.client_id),
            token_endpoint: Some(pending.token_endpoint),
            scopes: tokens.scopes,
        };
        self.write_stored_cred(&canonical, &name, cred)?;
        let _ = self.reload_registry_and_live(&canonical).await;
        let _ = self.runtime.events_tx.send(McpAuthNotice::Completed {
            server: name.clone(),
        });
        self.single_status(&canonical, &name, false).await
    }

    pub async fn auth_store_bearer(
        &self,
        project_root: &Path,
        server_name: &str,
        token: &str,
    ) -> Result<EngineMcpAuthStatus> {
        let canonical = canonical_path_buf(project_root);
        let name = server_name.trim().to_string();
        let report = self.setup_report(&canonical);
        if !report.configs.iter().any(|s| s.name == name) {
            bail!("MCP server '{name}' not found or untrusted");
        }
        let cred = McpCredential::Bearer {
            token: token.trim().to_string(),
        };
        cred.validate()?;
        self.write_stored_cred(&canonical, &name, cred)?;
        let _ = self.reload_registry_and_live(&canonical).await;
        let _ = self.runtime.events_tx.send(McpAuthNotice::Completed {
            server: name.clone(),
        });
        self.single_status(&canonical, &name, false).await
    }

    pub async fn auth_store_env(
        &self,
        project_root: &Path,
        server_name: &str,
        values: BTreeMap<String, String>,
    ) -> Result<EngineMcpAuthStatus> {
        let canonical = canonical_path_buf(project_root);
        let name = server_name.trim().to_string();
        let report = self.setup_report(&canonical);
        if !report.configs.iter().any(|s| s.name == name) {
            bail!("MCP server '{name}' not found or untrusted");
        }
        let cred = McpCredential::Env { values };
        cred.validate()?;
        self.write_stored_cred(&canonical, &name, cred)?;
        let _ = self.reload_registry_and_live(&canonical).await;
        let _ = self.runtime.events_tx.send(McpAuthNotice::Completed {
            server: name.clone(),
        });
        self.single_status(&canonical, &name, false).await
    }

    pub async fn auth_clear(
        &self,
        project_root: &Path,
        server_name: &str,
    ) -> Result<EngineMcpAuthStatus> {
        let canonical = canonical_path_buf(project_root);
        let name = server_name.trim().to_string();
        let scope_key = self.vault_scope(&canonical);
        self.runtime
            .pending_oauth
            .lock()
            .await
            .remove(&(scope_key, name.clone()));
        self.delete_stored_cred(&canonical, &name)?;
        self.invalidate(&canonical).await;
        self.runtime.set_probe_status(
            &canonical,
            &name,
            ServerStatus::NeedsAuth,
            Some("credentials cleared".to_string()),
        );
        let _ = self.runtime.events_tx.send(McpAuthNotice::Cleared {
            server: name.clone(),
        });
        self.single_status(&canonical, &name, false).await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn search_tools(
        &self,
        project_root: &Path,
        query: Option<&str>,
        server_filter: Option<&str>,
        grants_filter: Option<&[HubMcpGrant]>,
        read_only_only: bool,
        connect: bool,
        include_schema: bool,
    ) -> Result<EngineMcpSearchResponse> {
        let canonical = canonical_path_buf(project_root);
        let report = self.setup_report(&canonical);
        let server_filter = server_filter
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let query_terms: Vec<String> = query
            .unwrap_or_default()
            .split_whitespace()
            .map(|term| term.trim().to_ascii_lowercase())
            .filter(|term| !term.is_empty())
            .collect();

        let registry = {
            let resolver = self.build_auth_resolver(&canonical, &report.configs);
            let mut guard = self.mcp.lock().await;
            if let Some(existing) = guard
                .get(&canonical)
                .or_else(|| guard.get(project_root))
                .filter(|reg| !reg.is_retired())
                .cloned()
            {
                existing
            } else {
                let reg = McpRegistry::new(report.configs.clone(), &canonical)
                    .with_auth_resolver(resolver);
                guard.insert(canonical.clone(), reg.clone());
                reg
            }
        };

        let allowed_servers: BTreeSet<String> = report
            .configs
            .iter()
            .filter(|cfg| cfg.enabled && cfg.is_connectable())
            .filter(|cfg| !read_only_only || cfg.read_only)
            .filter(|cfg| grant_allows_server(grants_filter, &cfg.name))
            .filter(|cfg| server_filter.is_none_or(|name| cfg.name == name))
            .map(|cfg| cfg.name.clone())
            .collect();

        let mut live_by_server: BTreeMap<String, Vec<McpTool>> = BTreeMap::new();
        let mut to_connect = Vec::new();
        for cfg in report
            .configs
            .iter()
            .filter(|c| allowed_servers.contains(&c.name))
        {
            if let Some(conn) = registry.cached(&cfg.name) {
                let tools = conn.tools().to_vec();
                self.record_discovered_tools(&canonical, &cfg.name, &tools);
                self.runtime
                    .set_probe_status(&canonical, &cfg.name, ServerStatus::Connected, None);
                live_by_server.insert(cfg.name.clone(), tools);
                continue;
            }
            if !connect {
                continue;
            }
            if matches!(
                self.runtime.probe_status(&canonical, &cfg.name),
                Some((ServerStatus::NeedsAuth, _))
            ) && self.read_stored_cred(&canonical, &cfg.name).is_none()
            {
                continue;
            }
            let has_cred = self.read_stored_cred(&canonical, &cfg.name).is_some();
            to_connect.push((cfg.clone(), has_cred));
        }

        if !to_connect.is_empty() {
            use futures::stream::{self, StreamExt};

            enum ConnectOutcome {
                Connected(Arc<meerai_mcp::McpConnection>),
                NeedsAuth(String),
                Failed(String),
            }

            let results: Vec<(McpServerConfig, ConnectOutcome)> = stream::iter(to_connect)
                .map(|(cfg, has_cred)| {
                    let registry = registry.clone();
                    async move {
                        if let McpTransport::Http { url, headers } = &cfg.transport
                            && !has_cred
                        {
                            match check_http_auth_requirement(url, headers, None).await {
                                meerai_mcp::HttpAuthProbe::NeedsAuth { detail, .. } => {
                                    return (cfg, ConnectOutcome::NeedsAuth(detail));
                                }
                                meerai_mcp::HttpAuthProbe::Unreachable(detail) => {
                                    return (cfg, ConnectOutcome::Failed(detail));
                                }
                                meerai_mcp::HttpAuthProbe::Ready => {}
                            }
                        }
                        let outcome = match registry.ensure(&cfg.name).await {
                            Ok(conn) => ConnectOutcome::Connected(conn),
                            Err(McpError::AuthRequired(detail)) => {
                                ConnectOutcome::NeedsAuth(detail)
                            }
                            Err(error) => ConnectOutcome::Failed(error.to_string()),
                        };
                        (cfg, outcome)
                    }
                })
                .buffer_unordered(8)
                .collect()
                .await;

            for (cfg, outcome) in results {
                match outcome {
                    ConnectOutcome::Connected(conn) => {
                        let tools = conn.tools().to_vec();
                        self.record_discovered_tools(&canonical, &cfg.name, &tools);
                        self.runtime.set_probe_status(
                            &canonical,
                            &cfg.name,
                            ServerStatus::Connected,
                            None,
                        );
                        let toolset = Arc::new(McpRegistry::build_toolset(conn, cfg.timeout_ms));
                        self.runtime.merge_live_toolset(&canonical, toolset);
                        live_by_server.insert(cfg.name, tools);
                    }
                    ConnectOutcome::NeedsAuth(detail) => {
                        self.runtime.set_probe_status(
                            &canonical,
                            &cfg.name,
                            ServerStatus::NeedsAuth,
                            Some(detail),
                        );
                    }
                    ConnectOutcome::Failed(detail) => {
                        self.runtime.set_probe_status(
                            &canonical,
                            &cfg.name,
                            ServerStatus::Failed,
                            Some(detail),
                        );
                    }
                }
            }
        }

        let cached_all = self.read_cached_tools(&canonical, server_filter);
        let mut cached_by_server: BTreeMap<String, Vec<McpTool>> = BTreeMap::new();
        for tool in cached_all {
            if allowed_servers.contains(&tool.server) {
                cached_by_server
                    .entry(tool.server.clone())
                    .or_default()
                    .push(tool);
            }
        }

        let now = now_millis();
        let mut server_rows = Vec::new();
        let mut auth_required_by_server: BTreeMap<String, bool> = BTreeMap::new();
        let mut callable_by_server: BTreeMap<String, bool> = BTreeMap::new();

        for srv in &report.servers {
            if !grant_allows_server(grants_filter, &srv.name)
                || server_filter.is_some_and(|target| srv.name != target)
            {
                continue;
            }
            let cfg = report.configs.iter().find(|c| c.name == srv.name);
            let live_count = live_by_server.get(&srv.name).map_or(0, Vec::len);
            let cached_count = cached_by_server.get(&srv.name).map_or(0, Vec::len);
            let mut status = if live_count > 0 {
                ServerStatus::Connected
            } else {
                srv.status
            };
            if status != ServerStatus::Connected
                && let Some((probed, _)) = self.runtime.probe_status(&canonical, &srv.name)
            {
                status = probed;
            } else if status == ServerStatus::Configured {
                let cred = self.read_stored_cred(&canonical, &srv.name);
                let configured_auth = cfg
                    .map(|c| EngineMcpAuthKind::from_config(&c.auth))
                    .unwrap_or_default();
                let (_, has_token, has_refresh, expired, _, _, _) =
                    summarize_cred(cred.as_ref(), cfg, now);
                if (configured_auth != EngineMcpAuthKind::None && !has_token)
                    || (expired && !has_refresh)
                {
                    status = ServerStatus::NeedsAuth;
                }
            }
            let auth_required = status == ServerStatus::NeedsAuth;
            let callable_now = live_count > 0 && !auth_required;
            auth_required_by_server.insert(srv.name.clone(), auth_required);
            callable_by_server.insert(srv.name.clone(), callable_now);
            server_rows.push(EngineMcpSearchServer {
                server: srv.name.clone(),
                status: status.label().to_string(),
                auth_required,
                callable_now,
                cached_tools: cached_count,
                live_tools: live_count,
            });
        }

        let mut merged: BTreeMap<(String, String), (McpTool, bool)> = BTreeMap::new();
        for tools in cached_by_server.values() {
            for tool in tools {
                merged.insert(
                    (tool.server.clone(), tool.name.clone()),
                    (tool.clone(), false),
                );
            }
        }
        for tools in live_by_server.values() {
            for tool in tools {
                merged.insert(
                    (tool.server.clone(), tool.name.clone()),
                    (tool.clone(), true),
                );
            }
        }

        let mut matches = Vec::new();
        for ((_, _), (tool, is_live)) in merged {
            if read_only_only && !tool.read_only {
                continue;
            }
            if !tool_matches_query(&tool, &query_terms) {
                continue;
            }
            let auth_required = auth_required_by_server
                .get(&tool.server)
                .copied()
                .unwrap_or(false);
            let callable_now = callable_by_server
                .get(&tool.server)
                .copied()
                .unwrap_or(false);
            let params = schema_param_names(&tool.schema);
            matches.push(EngineMcpToolMatch {
                server: tool.server.clone(),
                name: tool.name.clone(),
                runtime_name: tool.runtime_name(),
                description: tool.description.clone(),
                read_only: tool.read_only,
                callable_now,
                auth_required,
                source: if is_live {
                    "live".to_string()
                } else {
                    "cached".to_string()
                },
                params,
                schema: include_schema.then_some(tool.schema.clone()),
            });
        }

        let live_guard = self
            .runtime
            .live_toolsets
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(toolsets) = live_guard.get(&canonical) {
            for matched in &matches {
                if !matched.callable_now {
                    continue;
                }
                if let Some(ts) = toolsets
                    .iter()
                    .find(|ts| ts.server_name() == matched.server)
                {
                    let _ = ts.admit_tool(&matched.runtime_name);
                }
            }
        }
        drop(live_guard);

        let needs_auth_servers: Vec<&str> = server_rows
            .iter()
            .filter(|s| s.auth_required)
            .map(|s| s.server.as_str())
            .collect();
        let instruction = if !needs_auth_servers.is_empty() {
            Some(format!(
                "Authorization needed for: {}. Briefly tell the user to click Authorize in the sidebar. Do not print OAuth URLs or callback steps in chat.",
                needs_auth_servers.join(", ")
            ))
        } else {
            None
        };

        Ok(EngineMcpSearchResponse {
            servers: server_rows,
            matches,
            instruction,
        })
    }

    async fn single_status(
        &self,
        canonical: &Path,
        name: &str,
        refresh: bool,
    ) -> Result<EngineMcpAuthStatus> {
        self.auth_status(canonical, Some(name), refresh)
            .await?
            .into_iter()
            .next()
            .context("MCP server status missing")
    }
}

pub struct McpSearchToolset {
    service: McpAuthService,
    project_root: PathBuf,
    grants_filter: Option<Vec<HubMcpGrant>>,
    read_only_only: bool,
}

impl McpSearchToolset {
    pub fn new(
        service: McpAuthService,
        project_root: PathBuf,
        grants_filter: Option<Vec<HubMcpGrant>>,
        read_only_only: bool,
    ) -> Self {
        Self {
            service,
            project_root,
            grants_filter,
            read_only_only,
        }
    }

    fn visible_server_names(&self) -> Vec<String> {
        let report = self.service.setup_report(&self.project_root);
        report
            .servers
            .into_iter()
            .filter(|srv| {
                srv.enabled && grant_allows_server(self.grants_filter.as_deref(), &srv.name)
            })
            .map(|srv| srv.name)
            .collect()
    }
}

#[async_trait]
impl meerai_core::Toolset for McpSearchToolset {
    fn name(&self) -> String {
        "mcp_search".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        let names = self.visible_server_names();
        let summary = if names.is_empty() {
            "none configured".to_string()
        } else {
            names.join(", ")
        };
        vec![def(
            TOOL_MCP_SEARCH,
            &format!(
                "Search configured and cached MCP tools lazily across servers ({summary}). Cached tools remain searchable when a server is unauthorized or disconnected, and ready servers connect on demand. If a matching server requires authorization, briefly ask the user to click Authorize in the sidebar (never print OAuth URLs or steps)."
            ),
            serde_json::json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional keyword query matching server, tool name, description, or parameter names." },
                    "server": { "type": "string", "description": "Optional MCP server name filter." },
                    "connect": { "type": "boolean", "description": "Connect ready servers lazily on demand (default true)." },
                    "include_schema": { "type": "boolean", "description": "Include full JSON schemas in results (default false)." }
                }
            }),
        )]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == TOOL_MCP_SEARCH
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    fn effect_of_call(&self, fn_name: &str, args: &str) -> EffectClass {
        if fn_name != TOOL_MCP_SEARCH {
            return EffectClass::Read;
        }
        let connect = serde_json::from_str::<serde_json::Value>(args)
            .ok()
            .and_then(|v| v.get("connect").and_then(|b| b.as_bool()))
            .unwrap_or(true);
        if connect {
            EffectClass::External
        } else {
            EffectClass::Read
        }
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        (fn_name == TOOL_MCP_SEARCH).then_some(ToolPermissionSpec {
            action: PermissionAction::Mcp,
            resource_arg: Some("server"),
        })
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        if fn_name != TOOL_MCP_SEARCH {
            return None;
        }
        let requested_server = serde_json::from_str::<serde_json::Value>(args)
            .ok()
            .and_then(|v| {
                v.get("server")
                    .and_then(|s| s.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            });
        if let Some(server) = requested_server {
            return Some(format!("{server}/{TOOL_MCP_SEARCH}"));
        }
        if let Some(grants) = self.grants_filter.as_deref() {
            let active: Vec<&str> = grants
                .iter()
                .filter(|g| g.permission != HubPermissionLevel::Deny)
                .map(|g| g.server.trim())
                .filter(|s| !s.is_empty())
                .collect();
            if active.len() == 1 && active[0] != "*" {
                return Some(format!("{}/{TOOL_MCP_SEARCH}", active[0]));
            }
        }
        Some(MCP_SEARCH_ALL_RESOURCE.to_string())
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        false
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if fn_name != TOOL_MCP_SEARCH {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            query: Option<String>,
            #[serde(default)]
            server: Option<String>,
            #[serde(default)]
            connect: Option<bool>,
            #[serde(default)]
            include_schema: Option<bool>,
        }
        let parsed: Args = parse_args(args)?;
        let mut res = self
            .service
            .search_tools(
                &self.project_root,
                parsed.query.as_deref(),
                parsed.server.as_deref(),
                self.grants_filter.as_deref(),
                self.read_only_only,
                parsed.connect.unwrap_or(true),
                parsed.include_schema.unwrap_or(false),
            )
            .await
            .map_err(ToolError::Unknown)?;
        cap_mcp_search_response(&mut res, meerai_mcp::client::MAX_INLINE_RESULT_CHARS);
        json_out(&res)
    }
}

fn cap_mcp_search_response(res: &mut EngineMcpSearchResponse, max_bytes: usize) {
    let fits = |resp: &EngineMcpSearchResponse| {
        serde_json::to_string(resp).is_ok_and(|json| json.len() <= max_bytes)
    };
    if fits(res) {
        return;
    }
    for m in &mut res.matches {
        m.schema = None;
    }
    let mut trimmed = 0usize;
    while !fits(res) && !res.matches.is_empty() {
        res.matches.pop();
        trimmed += 1;
    }
    if trimmed > 0 {
        let note = format!(
            "Results truncated ({trimmed} matches omitted to stay within output cap; narrow your query or filter by server)."
        );
        res.instruction = Some(match res.instruction.take() {
            Some(existing) => format!("{existing} {note}"),
            None => note,
        });
    }
}

pub struct McpAuthToolset {
    service: McpAuthService,
    project_root: PathBuf,
}

impl McpAuthToolset {
    pub fn new(service: McpAuthService, project_root: PathBuf) -> Self {
        Self {
            service,
            project_root,
        }
    }
}

#[async_trait]
impl meerai_core::Toolset for McpAuthToolset {
    fn name(&self) -> String {
        "mcp_auth".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![
            def(
                TOOL_MCP_AUTH_STATUS,
                "Check MCP server auth status and refresh expiring tokens.",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "server": { "type": "string", "description": "Server name; checks all when omitted" },
                        "refresh": { "type": "boolean", "description": "Refresh tokens and probe connections", "default": true }
                    }
                }),
            ),
            def(
                TOOL_MCP_AUTH_START,
                &format!("Start OAuth for an HTTP MCP server. {}", MCP_AUTH_CHAT_RULE),
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "server": { "type": "string", "description": "HTTP MCP server name" }
                    },
                    "required": ["server"]
                }),
            ),
            def(
                TOOL_MCP_AUTH_COMPLETE,
                "Complete a pending MCP OAuth flow from a pasted redirect URL or code.",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "server": { "type": "string", "description": "HTTP MCP server name" },
                        "callback_input": { "type": "string", "description": "Redirect URL or authorization code" }
                    },
                    "required": ["server", "callback_input"]
                }),
            ),
            def(
                TOOL_MCP_AUTH_STORE,
                "Store a bearer token or env map for an MCP server in the vault.",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "server": { "type": "string", "description": "MCP server name" },
                        "auth_type": { "type": "string", "enum": ["bearer", "env"] },
                        "token": { "type": "string", "description": "Bearer token when auth_type is bearer" },
                        "env": {
                            "type": "object",
                            "additionalProperties": { "type": "string" },
                            "description": "Env map when auth_type is env"
                        }
                    },
                    "required": ["server", "auth_type"]
                }),
            ),
            def(
                TOOL_MCP_AUTH_CLEAR,
                "Remove stored credentials for an MCP server.",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "server": { "type": "string", "description": "MCP server name" }
                    },
                    "required": ["server"]
                }),
            ),
        ]
    }

    fn contain(&self, fn_name: &str) -> bool {
        matches!(
            fn_name,
            TOOL_MCP_AUTH_STATUS
                | TOOL_MCP_AUTH_START
                | TOOL_MCP_AUTH_COMPLETE
                | TOOL_MCP_AUTH_STORE
                | TOOL_MCP_AUTH_CLEAR
        )
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        match fn_name {
            TOOL_MCP_AUTH_STATUS => EffectClass::Read,
            TOOL_MCP_AUTH_START => EffectClass::External,
            _ => EffectClass::Write,
        }
    }

    fn effect_of_call(&self, fn_name: &str, args: &str) -> EffectClass {
        if fn_name == TOOL_MCP_AUTH_STATUS {
            let refresh = serde_json::from_str::<serde_json::Value>(args)
                .ok()
                .and_then(|v| v.get("refresh").and_then(|b| b.as_bool()))
                .unwrap_or(true);
            if refresh {
                EffectClass::External
            } else {
                EffectClass::Read
            }
        } else {
            self.effect_of(fn_name)
        }
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        self.contain(fn_name).then_some(ToolPermissionSpec {
            action: PermissionAction::Mcp,
            resource_arg: Some("server"),
        })
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        false
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        match fn_name {
            TOOL_MCP_AUTH_STATUS => {
                #[derive(Deserialize)]
                struct Args {
                    #[serde(default)]
                    server: Option<String>,
                    #[serde(default)]
                    refresh: Option<bool>,
                }
                let parsed: Args = parse_args(args)?;
                let statuses = self
                    .service
                    .auth_status(
                        &self.project_root,
                        parsed.server.as_deref(),
                        parsed.refresh.unwrap_or(true),
                    )
                    .await
                    .map_err(ToolError::Unknown)?;
                json_out(&statuses)
            }
            TOOL_MCP_AUTH_START => {
                #[derive(Deserialize)]
                struct Args {
                    server: String,
                }
                let parsed: Args = parse_args(args)?;
                let started = self
                    .service
                    .auth_start(&self.project_root, &parsed.server)
                    .await
                    .map_err(ToolError::Unknown)?;
                json_out(&serde_json::json!({
                    "status": "pending_user_click",
                    "server": started.server,
                    "authorize_url": started.authorize_url,
                    "callback_url": started.callback_url,
                    "state": started.state,
                    "instruction": "Do not print authorize_url or callback steps in chat. Briefly inform the user that the server requires authorization via the sidebar Authorize button (or /mcp in TUI)."
                }))
            }
            TOOL_MCP_AUTH_COMPLETE => {
                #[derive(Deserialize)]
                struct Args {
                    server: String,
                    callback_input: String,
                }
                let parsed: Args = parse_args(args)?;
                let status = self
                    .service
                    .auth_complete(&self.project_root, &parsed.server, &parsed.callback_input)
                    .await
                    .map_err(ToolError::Unknown)?;
                json_out(&status)
            }
            TOOL_MCP_AUTH_STORE => {
                #[derive(Deserialize)]
                struct Args {
                    server: String,
                    auth_type: String,
                    #[serde(default)]
                    token: Option<String>,
                    #[serde(default)]
                    env: Option<BTreeMap<String, String>>,
                }
                let parsed: Args = parse_args(args)?;
                let status = match parsed.auth_type.as_str() {
                    "bearer" => {
                        let Some(token) = parsed.token else {
                            return Ok(ToolOutput::Fail(
                                "token is required when auth_type is 'bearer'".to_string(),
                            ));
                        };
                        self.service
                            .auth_store_bearer(&self.project_root, &parsed.server, &token)
                            .await
                    }
                    "env" => {
                        let Some(values) = parsed.env else {
                            return Ok(ToolOutput::Fail(
                                "env map is required when auth_type is 'env'".to_string(),
                            ));
                        };
                        self.service
                            .auth_store_env(&self.project_root, &parsed.server, values)
                            .await
                    }
                    other => {
                        return Ok(ToolOutput::Fail(format!(
                            "unsupported auth_type '{other}'; expected 'bearer' or 'env'"
                        )));
                    }
                }
                .map_err(ToolError::Unknown)?;
                json_out(&status)
            }
            TOOL_MCP_AUTH_CLEAR => {
                #[derive(Deserialize)]
                struct Args {
                    server: String,
                }
                let parsed: Args = parse_args(args)?;
                let status = self
                    .service
                    .auth_clear(&self.project_root, &parsed.server)
                    .await
                    .map_err(ToolError::Unknown)?;
                json_out(&status)
            }
            _ => Err(ToolError::InvalidFunctionName(fn_name.to_string())),
        }
    }
}

pub fn summarize_cred(
    cred: Option<&McpCredential>,
    server_cfg: Option<&McpServerConfig>,
    now_ms: u64,
) -> (
    EngineMcpAuthKind,
    bool,
    bool,
    bool,
    Option<u64>,
    Vec<String>,
    Vec<String>,
) {
    let mut env_keys = match server_cfg.map(|s| &s.auth) {
        Some(McpAuthConfig::Env { keys }) => keys.clone(),
        _ => Vec::new(),
    };
    let mut scopes = match server_cfg.map(|s| &s.auth) {
        Some(McpAuthConfig::OAuth { scopes, .. }) => scopes.clone(),
        _ => Vec::new(),
    };
    let Some(cred) = cred else {
        return (
            EngineMcpAuthKind::None,
            false,
            false,
            false,
            None,
            scopes,
            env_keys,
        );
    };
    match cred {
        McpCredential::Bearer { token } => (
            EngineMcpAuthKind::Bearer,
            !token.trim().is_empty(),
            false,
            false,
            None,
            scopes,
            env_keys,
        ),
        McpCredential::Env { values } => {
            if env_keys.is_empty() {
                env_keys = values.keys().cloned().collect();
            }
            (
                EngineMcpAuthKind::Env,
                values.values().any(|v| !v.is_empty()),
                false,
                false,
                None,
                scopes,
                env_keys,
            )
        }
        McpCredential::OAuth {
            access_token,
            refresh_token,
            expires_at_ms,
            scopes: cred_scopes,
            ..
        } => {
            if !cred_scopes.is_empty() {
                scopes = cred_scopes.clone();
            }
            let expired = expires_at_ms.is_some_and(|exp| exp <= now_ms);
            (
                EngineMcpAuthKind::Oauth,
                !access_token.trim().is_empty(),
                refresh_token
                    .as_ref()
                    .is_some_and(|rt| !rt.trim().is_empty()),
                expired,
                *expires_at_ms,
                scopes,
                env_keys,
            )
        }
    }
}

pub fn resolve_mcp_auth_from_cred(
    server_cfg: Option<&McpServerConfig>,
    cred: &McpCredential,
) -> ResolvedMcpAuth {
    match cred {
        McpCredential::Bearer { token } => {
            let header_name = match server_cfg.map(|s| &s.auth) {
                Some(McpAuthConfig::Bearer {
                    header_name: Some(name),
                }) if !name.trim().is_empty() => name.trim().to_string(),
                _ => "Authorization".to_string(),
            };
            let header_value = if header_name.eq_ignore_ascii_case("authorization")
                && !token.to_ascii_lowercase().starts_with("bearer ")
            {
                format!("Bearer {token}")
            } else {
                token.clone()
            };
            ResolvedMcpAuth {
                bearer_header: Some((header_name, header_value)),
                extra_env: BTreeMap::new(),
            }
        }
        McpCredential::OAuth { access_token, .. } => ResolvedMcpAuth {
            bearer_header: Some((
                "Authorization".to_string(),
                format!("Bearer {access_token}"),
            )),
            extra_env: BTreeMap::new(),
        },
        McpCredential::Env { values } => ResolvedMcpAuth {
            bearer_header: None,
            extra_env: values.clone(),
        },
    }
}

fn grant_allows_server(grants: Option<&[HubMcpGrant]>, server: &str) -> bool {
    let Some(grants) = grants else {
        return true;
    };
    let mut matched: Option<HubPermissionLevel> = None;
    for grant in grants {
        if grant.server == "*" || grant.server == server {
            matched = Some(grant.permission);
        }
    }
    matches!(
        matched,
        Some(HubPermissionLevel::Ask | HubPermissionLevel::Allow)
    )
}

fn schema_param_names(schema: &serde_json::Value) -> Vec<String> {
    schema
        .get("properties")
        .and_then(|value| value.as_object())
        .map(|props| props.keys().cloned().collect())
        .unwrap_or_default()
}

fn tool_matches_query(tool: &McpTool, terms: &[String]) -> bool {
    if terms.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {} {} {}",
        tool.server,
        tool.name,
        tool.runtime_name(),
        tool.description,
        schema_param_names(&tool.schema).join(" ")
    )
    .to_ascii_lowercase();
    terms.iter().all(|term| haystack.contains(term))
}

pub fn canonical_path_buf(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn canonical_path_string(path: &Path) -> String {
    let raw = canonical_path_buf(path)
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_string();
    if raw.is_empty() { "/".to_string() } else { raw }
}

fn def(name: &str, description: &str, parameters: serde_json::Value) -> ToolDefinition {
    ToolDefinition {
        r#type: "function".to_string(),
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

fn parse_args<T: for<'de> Deserialize<'de>>(args: &str) -> Result<T, ToolError> {
    let trimmed = args.trim();
    let raw = if trimmed.is_empty() { "{}" } else { trimmed };
    Ok(serde_json::from_str(raw)?)
}

fn json_out<T: Serialize>(value: &T) -> Result<ToolOutput, ToolError> {
    serde_json::to_string_pretty(value)
        .map(ToolOutput::Text)
        .map_err(|e| ToolError::Unknown(anyhow!("serialize tool output failed: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_common::secrets::MemorySecretStore;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn mcp_auth_toolset_status_store_and_clear_with_agent_vault() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_dir = dir.path().join("config");
        let project_dir = dir.path().join("project");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::write(
            cfg_dir.join(".mcp.json"),
            r#"{"mcpServers":{"demo":{"type":"http","url":"http://127.0.0.1:9/mcp"}}}"#,
        )
        .unwrap();

        let service = McpAuthService {
            paths: RuntimePaths::for_dirs(RuntimeProfile::Agent, Some(cfg_dir), None, None),
            secrets: Arc::new(MemorySecretStore::new()),
            mcp: Arc::new(Mutex::new(BTreeMap::new())),
            runtime: Arc::new(McpAuthRuntime::default()),
            fallback_settings: AppSettings::default(),
        };
        let toolset = McpAuthToolset::new(service.clone(), project_dir.clone());
        let mut rx = service.runtime.subscribe();

        let status_out = toolset
            .invoke(TOOL_MCP_AUTH_STATUS, r#"{"server":"demo","refresh":false}"#)
            .await
            .unwrap();
        let ToolOutput::Text(status_text) = status_out else {
            panic!("expected text output");
        };
        assert!(status_text.contains(r#""has_token": false"#));

        let store_out = toolset
            .invoke(
                TOOL_MCP_AUTH_STORE,
                r#"{"server":"demo","auth_type":"bearer","token":"secret-bearer-xyz-123"}"#,
            )
            .await
            .unwrap();
        let ToolOutput::Text(store_text) = store_out else {
            panic!("expected text output");
        };
        assert!(store_text.contains(r#""has_token": true"#));
        assert!(store_text.contains(r#""stored_auth": "bearer""#));
        assert!(!store_text.contains("secret-bearer-xyz-123"));

        let stored = service.read_stored_cred(&project_dir, "demo");
        assert!(matches!(
            stored,
            Some(McpCredential::Bearer { ref token }) if token == "secret-bearer-xyz-123"
        ));
        assert!(matches!(
            rx.recv().await.unwrap(),
            McpAuthNotice::Completed { ref server } if server == "demo"
        ));

        let clear_out = toolset
            .invoke(TOOL_MCP_AUTH_CLEAR, r#"{"server":"demo"}"#)
            .await
            .unwrap();
        let ToolOutput::Text(clear_text) = clear_out else {
            panic!("expected text output");
        };
        assert!(clear_text.contains(r#""has_token": false"#));
        assert!(service.read_stored_cred(&project_dir, "demo").is_none());
        assert!(matches!(
            rx.recv().await.unwrap(),
            McpAuthNotice::Cleared { ref server } if server == "demo"
        ));
    }

    #[tokio::test]
    async fn agent_mode_generic_http_oauth_discovers_stores_retrieves_and_connects() {
        let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
            Ok(listener) => listener,
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                eprintln!("skipping: the sandbox denies loopback bind ({err})");
                return;
            }
            Err(err) => panic!("bind loopback listener: {err}"),
        };
        let addr = listener.local_addr().unwrap();
        let origin = format!("http://{addr}");
        let origin_bg = origin.clone();

        let server_task = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let origin_req = origin_bg.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 8192];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("");
                    let lower = req.to_ascii_lowercase();
                    let authed = lower.contains("authorization: bearer agent-tok-1");

                    let (status, content_type, headers, body) = if path == "/mcp" && !authed {
                        (
                            "401 Unauthorized",
                            "application/json",
                            format!(
                                "WWW-Authenticate: Bearer resource_metadata=\"{origin_req}/.well-known/oauth-protected-resource\"\r\n"
                            ),
                            r#"{"error":"unauthorized"}"#.to_string(),
                        )
                    } else if path == "/.well-known/oauth-protected-resource"
                        || path == "/.well-known/oauth-protected-resource/mcp"
                    {
                        (
                            "200 OK",
                            "application/json",
                            String::new(),
                            serde_json::json!({
                                "resource": format!("{origin_req}/mcp"),
                                "authorization_servers": [origin_req],
                                "scopes_supported": ["read:mcp"]
                            })
                            .to_string(),
                        )
                    } else if path == "/.well-known/oauth-authorization-server" {
                        (
                            "200 OK",
                            "application/json",
                            String::new(),
                            serde_json::json!({
                                "issuer": origin_req,
                                "authorization_endpoint": format!("{origin_req}/authorize"),
                                "token_endpoint": format!("{origin_req}/token"),
                                "registration_endpoint": format!("{origin_req}/register"),
                                "code_challenge_methods_supported": ["S256"]
                            })
                            .to_string(),
                        )
                    } else if path == "/register" && method == "POST" {
                        (
                            "201 Created",
                            "application/json",
                            String::new(),
                            r#"{"client_id":"agent-dyn-client"}"#.to_string(),
                        )
                    } else if path == "/token" && method == "POST" {
                        (
                            "200 OK",
                            "application/json",
                            String::new(),
                            r#"{"access_token":"agent-tok-1","refresh_token":"agent-rt-1","expires_in":3600,"scope":"read:mcp"}"#.to_string(),
                        )
                    } else {
                        (
                            "404 Not Found",
                            "text/plain",
                            String::new(),
                            "not found".to_string(),
                        )
                    };
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let cfg_dir = dir.path().join("config");
        let project_dir = dir.path().join("project");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::write(
            cfg_dir.join(".mcp.json"),
            format!(r#"{{"mcpServers":{{"packvision":{{"type":"http","url":"{origin}/mcp"}}}}}}"#),
        )
        .unwrap();

        let service = McpAuthService {
            paths: RuntimePaths::for_dirs(RuntimeProfile::Agent, Some(cfg_dir), None, None),
            secrets: Arc::new(MemorySecretStore::new()),
            mcp: Arc::new(Mutex::new(BTreeMap::new())),
            runtime: Arc::new(McpAuthRuntime::default()),
            fallback_settings: AppSettings::default(),
        };
        let toolset = McpAuthToolset::new(service.clone(), project_dir.clone());
        let mut rx = service.runtime.subscribe();

        let checked = toolset
            .invoke(TOOL_MCP_AUTH_STATUS, r#"{"server":"packvision"}"#)
            .await
            .unwrap();
        let ToolOutput::Text(checked_json) = checked else {
            panic!("expected text output");
        };
        assert!(checked_json.contains(r#""status": "needs auth""#));

        let started_out = toolset
            .invoke(TOOL_MCP_AUTH_START, r#"{"server":"packvision"}"#)
            .await
            .unwrap();
        let ToolOutput::Text(started_json) = started_out else {
            panic!("expected text output");
        };
        let started: serde_json::Value = serde_json::from_str(&started_json).unwrap();
        let state = started["state"].as_str().unwrap().to_string();
        let cb_url = started["callback_url"].as_str().unwrap().to_string();
        assert!(matches!(
            rx.recv().await.unwrap(),
            McpAuthNotice::Started { ref server, .. } if server == "packvision"
        ));

        let complete_args = serde_json::json!({
            "server": "packvision",
            "callback_input": format!("{cb_url}?code=code-1&state={state}")
        })
        .to_string();
        let completed_out = toolset
            .invoke(TOOL_MCP_AUTH_COMPLETE, &complete_args)
            .await
            .unwrap();
        let ToolOutput::Text(completed_json) = completed_out else {
            panic!("expected text output");
        };
        assert!(completed_json.contains(r#""has_token": true"#));
        assert!(completed_json.contains(r#""has_refresh_token": true"#));
        assert!(!completed_json.contains("agent-tok-1"));
        assert!(matches!(
            rx.recv().await.unwrap(),
            McpAuthNotice::Completed { ref server } if server == "packvision"
        ));

        server_task.abort();
    }

    #[tokio::test]
    async fn mcp_search_caches_tools_and_finds_unauthorized_servers() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_dir = dir.path().join("config");
        let data_dir = dir.path().join("data");
        let project_dir = dir.path().join("project");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::write(
            cfg_dir.join(".mcp.json"),
            r#"{"mcpServers":{"packvision":{"type":"http","url":"http://127.0.0.1:9/mcp","auth":{"type":"bearer","data":{}}}}}"#,
        )
        .unwrap();

        let service = McpAuthService {
            paths: RuntimePaths::for_dirs(
                RuntimeProfile::Agent,
                Some(cfg_dir.clone()),
                Some(data_dir.clone()),
                None,
            ),
            secrets: Arc::new(MemorySecretStore::new()),
            mcp: Arc::new(Mutex::new(BTreeMap::new())),
            runtime: Arc::new(McpAuthRuntime::default()),
            fallback_settings: AppSettings::default(),
        };
        service.record_discovered_tools(
            &project_dir,
            "packvision",
            &[McpTool {
                server: "packvision".to_string(),
                name: "ops_summary".to_string(),
                description: "Read workspace ops summary".to_string(),
                schema: serde_json::json!({
                    "type": "object",
                    "properties": { "workspace": { "type": "string" } }
                }),
                read_only: true,
            }],
        );

        let cold_service = McpAuthService {
            paths: RuntimePaths::for_dirs(
                RuntimeProfile::Agent,
                Some(cfg_dir),
                Some(data_dir),
                None,
            ),
            secrets: Arc::new(MemorySecretStore::new()),
            mcp: Arc::new(Mutex::new(BTreeMap::new())),
            runtime: Arc::new(McpAuthRuntime::default()),
            fallback_settings: AppSettings::default(),
        };
        let search_toolset = McpSearchToolset::new(cold_service, project_dir.clone(), None, false);
        let out = search_toolset
            .invoke(TOOL_MCP_SEARCH, r#"{"query":"ops","connect":false}"#)
            .await
            .unwrap();
        let ToolOutput::Text(json_text) = out else {
            panic!("expected text output");
        };
        let parsed: EngineMcpSearchResponse = serde_json::from_str(&json_text).unwrap();
        assert_eq!(parsed.matches.len(), 1);
        assert_eq!(
            parsed.matches[0].runtime_name,
            "mcp__packvision__ops_summary"
        );
        assert_eq!(parsed.matches[0].source, "cached");
        assert!(parsed.matches[0].auth_required);
        assert!(!parsed.matches[0].callable_now);
        assert!(
            parsed
                .instruction
                .as_deref()
                .is_some_and(|msg| msg.contains("packvision"))
        );
    }

    #[test]
    fn mcp_search_and_auth_declare_mcp_permission_spec_and_dynamic_effects() {
        let dir = tempfile::tempdir().unwrap();
        let service = McpAuthService {
            paths: RuntimePaths::for_dirs(
                RuntimeProfile::Agent,
                Some(dir.path().join("cfg")),
                Some(dir.path().join("data")),
                None,
            ),
            secrets: Arc::new(MemorySecretStore::new()),
            mcp: Arc::new(Mutex::new(BTreeMap::new())),
            runtime: Arc::new(McpAuthRuntime::default()),
            fallback_settings: AppSettings::default(),
        };
        let search = McpSearchToolset::new(service.clone(), dir.path().to_path_buf(), None, false);
        assert_eq!(
            search.permission_spec(TOOL_MCP_SEARCH),
            Some(ToolPermissionSpec {
                action: PermissionAction::Mcp,
                resource_arg: Some("server"),
            })
        );
        assert_eq!(
            search.effect_of_call(TOOL_MCP_SEARCH, r#"{"query":"issue"}"#),
            EffectClass::External
        );
        assert_eq!(
            search.effect_of_call(TOOL_MCP_SEARCH, r#"{"connect":false}"#),
            EffectClass::Read
        );

        let auth = McpAuthToolset::new(service, dir.path().to_path_buf());
        assert_eq!(
            auth.permission_spec(TOOL_MCP_AUTH_STATUS),
            Some(ToolPermissionSpec {
                action: PermissionAction::Mcp,
                resource_arg: Some("server"),
            })
        );
        assert_eq!(
            auth.effect_of_call(TOOL_MCP_AUTH_STATUS, r#"{}"#),
            EffectClass::External
        );
        assert_eq!(
            auth.effect_of_call(TOOL_MCP_AUTH_STATUS, r#"{"refresh":false}"#),
            EffectClass::Read
        );
        assert_eq!(
            auth.effect_of_call(TOOL_MCP_AUTH_STORE, r#"{"server":"github"}"#),
            EffectClass::Write
        );
    }

    #[test]
    fn mcp_search_permission_resource_and_policy_matching() {
        use meerai_core::{GrantScope, Toolset};
        use meerai_policy::{
            ActionSelector, ApprovalMode, Decision, Effect, Grant, PermissionCheck, PermissionRule,
            PolicyEngine,
        };

        let dir = tempfile::tempdir().unwrap();
        let service = McpAuthService {
            paths: RuntimePaths::for_dirs(
                RuntimeProfile::Agent,
                Some(dir.path().join("cfg")),
                Some(dir.path().join("data")),
                None,
            ),
            secrets: Arc::new(MemorySecretStore::new()),
            mcp: Arc::new(Mutex::new(BTreeMap::new())),
            runtime: Arc::new(McpAuthRuntime::default()),
            fallback_settings: AppSettings::default(),
        };

        let unfiltered =
            McpSearchToolset::new(service.clone(), dir.path().to_path_buf(), None, false);
        assert_eq!(
            unfiltered.permission_resource(TOOL_MCP_SEARCH, r#"{"query":"issue"}"#),
            Some(MCP_SEARCH_ALL_RESOURCE.to_string())
        );
        assert_eq!(
            unfiltered.permission_resource(TOOL_MCP_SEARCH, r#"{"server":"github"}"#),
            Some("github/mcp-search".to_string())
        );

        let single_grant = McpSearchToolset::new(
            service,
            dir.path().to_path_buf(),
            Some(vec![HubMcpGrant {
                server: "github".to_string(),
                permission: HubPermissionLevel::Allow,
            }]),
            false,
        );
        assert_eq!(
            single_grant.permission_resource(TOOL_MCP_SEARCH, r#"{"query":"issue"}"#),
            Some("github/mcp-search".to_string())
        );

        let wildcard_engine =
            PolicyEngine::new(ApprovalMode::Ask).with_capability_allows(vec![PermissionRule {
                action: ActionSelector::Action(PermissionAction::Mcp),
                resource: "*/*".to_string(),
                effect: Effect::Allow,
            }]);
        for resource in [MCP_SEARCH_ALL_RESOURCE, "github/mcp-search"] {
            assert_eq!(
                wildcard_engine.decide(&PermissionCheck {
                    action: PermissionAction::Mcp,
                    resource: resource.to_string(),
                    effect: EffectClass::External,
                    tool_name: TOOL_MCP_SEARCH.to_string(),
                }),
                Decision::Allow
            );
        }

        let scoped_engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_rules(vec![PermissionRule {
                action: ActionSelector::Action(PermissionAction::Mcp),
                resource: "blocked/*".to_string(),
                effect: Effect::Deny,
            }])
            .with_capability_allows(vec![PermissionRule {
                action: ActionSelector::Action(PermissionAction::Mcp),
                resource: "github/*".to_string(),
                effect: Effect::Allow,
            }]);
        assert_eq!(
            scoped_engine.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                resource: "github/mcp-search".to_string(),
                effect: EffectClass::External,
                tool_name: TOOL_MCP_SEARCH.to_string(),
            }),
            Decision::Allow
        );
        assert_eq!(
            scoped_engine.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                resource: MCP_SEARCH_ALL_RESOURCE.to_string(),
                effect: EffectClass::External,
                tool_name: TOOL_MCP_SEARCH.to_string(),
            }),
            Decision::Ask
        );
        assert!(matches!(
            scoped_engine.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                resource: "blocked/mcp-search".to_string(),
                effect: EffectClass::External,
                tool_name: TOOL_MCP_SEARCH.to_string(),
            }),
            Decision::Deny { .. }
        ));

        let grant_engine = PolicyEngine::new(ApprovalMode::Ask);
        grant_engine.record_grant(Grant {
            action: PermissionAction::Mcp,
            resource: MCP_SEARCH_ALL_RESOURCE.to_string(),
            scope: GrantScope::Session,
        });
        assert_eq!(
            grant_engine.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                resource: MCP_SEARCH_ALL_RESOURCE.to_string(),
                effect: EffectClass::External,
                tool_name: TOOL_MCP_SEARCH.to_string(),
            }),
            Decision::Allow
        );
        assert_eq!(
            grant_engine.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                resource: "other/mcp-search".to_string(),
                effect: EffectClass::External,
                tool_name: TOOL_MCP_SEARCH.to_string(),
            }),
            Decision::Ask
        );

        let multi_engine = PolicyEngine::new(ApprovalMode::Ask)
            .with_rules(vec![PermissionRule {
                action: ActionSelector::Action(PermissionAction::Mcp),
                resource: "blocked/*".to_string(),
                effect: Effect::Deny,
            }])
            .with_capability_allows(vec![
                PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Mcp),
                    resource: "github/*".to_string(),
                    effect: Effect::Allow,
                },
                PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Mcp),
                    resource: "linear/*".to_string(),
                    effect: Effect::Allow,
                },
                PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Mcp),
                    resource: MCP_SEARCH_ALL_RESOURCE.to_string(),
                    effect: Effect::Allow,
                },
            ]);
        for allowed in [
            MCP_SEARCH_ALL_RESOURCE,
            "github/mcp-search",
            "linear/mcp-search",
        ] {
            assert_eq!(
                multi_engine.decide(&PermissionCheck {
                    action: PermissionAction::Mcp,
                    resource: allowed.to_string(),
                    effect: EffectClass::External,
                    tool_name: TOOL_MCP_SEARCH.to_string(),
                }),
                Decision::Allow
            );
        }
        assert_eq!(
            multi_engine.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                resource: "admin/mcp-search".to_string(),
                effect: EffectClass::External,
                tool_name: TOOL_MCP_SEARCH.to_string(),
            }),
            Decision::Ask
        );
        assert!(matches!(
            multi_engine.decide(&PermissionCheck {
                action: PermissionAction::Mcp,
                resource: "blocked/mcp-search".to_string(),
                effect: EffectClass::External,
                tool_name: TOOL_MCP_SEARCH.to_string(),
            }),
            Decision::Deny { .. }
        ));
    }
}
