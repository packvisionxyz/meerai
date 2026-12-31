use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use meerai_host::{HostMcpAuthStatus, HostMcpOAuthStart, HostMcpServerInfo, HostMcpStatus};
use meerai_mcp::config::{WORKSPACE_MCP_CONFIG_FILE, validate_server_name};
use meerai_studio_core::kernel::{
    StudioMcpAuthMode, StudioMcpCategory, StudioMcpKind, StudioMcpPreset, StudioMcpTransportKind,
    built_in_mcp_presets,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioMcpCatalogEntry {
    pub preset: StudioMcpPreset,
    pub enabled: bool,
    pub configured: bool,
    pub trusted: bool,
    pub status: String,
    pub has_credentials: bool,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateStudioMcpConfigInput {
    pub project_id: Option<String>,
    pub enabled: bool,
    pub transport: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub url: Option<String>,
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StudioMcpServerState {
    Configured,
    Untrusted,
    Disabled,
}

impl StudioEngine {
    fn resolve_mcp_target(
        &self,
        project_id: Option<&str>,
        scope: Option<&str>,
    ) -> Result<(Option<PathBuf>, Option<PathBuf>), StudioError> {
        let wants_global = scope
            .map(|s| s.trim().eq_ignore_ascii_case("global"))
            .unwrap_or(false)
            || project_id.is_none_or(|s| s.trim().is_empty());
        if wants_global {
            let Some(cfg_dir) = self.config_dir() else {
                return Ok((None, None));
            };
            return Ok((Some(cfg_dir.to_path_buf()), Some(cfg_dir.join("mcp.json"))));
        }
        let pid = project_id.unwrap().trim();
        let project = self.get_project(pid)?;
        let root = PathBuf::from(&project.root_path);
        let cfg = root.join(WORKSPACE_MCP_CONFIG_FILE);
        Ok((Some(root), Some(cfg)))
    }

    pub(crate) fn configured_mcp_server_states(
        &self,
        project_id: &str,
    ) -> BTreeMap<String, StudioMcpServerState> {
        let mut states = BTreeMap::new();
        if let Some(cfg_dir) = self.config_dir() {
            for (name, (enabled, _)) in read_mcp_json_servers(&cfg_dir.join("mcp.json")) {
                states.insert(
                    name,
                    if enabled {
                        StudioMcpServerState::Configured
                    } else {
                        StudioMcpServerState::Disabled
                    },
                );
            }
        }
        if let Ok(project) = self.get_project(project_id) {
            let root = PathBuf::from(&project.root_path);
            let workspace_mcp_trusted = match meerai_mcp::load_workspace_only_config(&root) {
                (_, Some(hash), _, sources) if !sources.is_empty() => {
                    meerai_common::settings::load_user_settings(self.store())
                        .ok()
                        .and_then(|s| s.mcp.and_then(|m| m.trusted_hash(&root).map(str::to_owned)))
                        .is_some_and(|saved| saved == hash)
                }
                _ => true,
            };
            let project_cfg = root.join(WORKSPACE_MCP_CONFIG_FILE);
            for (name, (enabled, _)) in read_mcp_json_servers(&project_cfg) {
                let state = if !enabled {
                    StudioMcpServerState::Disabled
                } else if !workspace_mcp_trusted {
                    StudioMcpServerState::Untrusted
                } else {
                    StudioMcpServerState::Configured
                };
                states.insert(name, state);
            }
        }
        states
    }

    pub async fn list_mcp_catalog(
        &self,
        project_id: Option<&str>,
        scope: Option<&str>,
    ) -> Result<Vec<StudioMcpCatalogEntry>, StudioError> {
        let presets = built_in_mcp_presets();
        let (root_opt, config_path_opt) = self.resolve_mcp_target(project_id, scope)?;
        let (server_infos, auth_statuses, configured_map) = match (root_opt, config_path_opt) {
            (Some(root), Some(config_path)) => {
                let infos = self.opener().mcp_servers(&root).await.unwrap_or_default();
                let auths = self
                    .opener()
                    .mcp_auth_status(&root, None, false)
                    .await
                    .unwrap_or_default();
                let map = read_mcp_json_servers(&config_path);
                (infos, auths, map)
            }
            _ => (Vec::new(), Vec::new(), BTreeMap::new()),
        };

        let mut seen = HashSet::new();
        let mut out: Vec<StudioMcpCatalogEntry> = presets
            .into_iter()
            .map(|preset| {
                seen.insert(preset.id.clone());
                let info = server_infos.iter().find(|s| s.name == preset.id);
                let auth = auth_statuses.iter().find(|a| a.server == preset.id);
                let configured_meta = configured_map.get(&preset.id);
                let configured = configured_meta.is_some() || info.is_some();
                let enabled = info
                    .map(|s| s.enabled)
                    .or_else(|| configured_meta.map(|m| m.0))
                    .unwrap_or(preset.default_enabled);
                let trusted = info.is_some_and(|s| {
                    !matches!(
                        s.status,
                        HostMcpStatus::Untrusted | HostMcpStatus::Undeclared
                    )
                });
                let status = info
                    .map(host_mcp_status_label)
                    .unwrap_or(if enabled { "configured" } else { "disabled" })
                    .to_string();
                let has_credentials = auth.is_some_and(|a| a.has_token || !a.env_keys.is_empty());
                let detail = info.and_then(|s| s.detail.clone());
                StudioMcpCatalogEntry {
                    preset,
                    enabled,
                    configured,
                    trusted,
                    status,
                    has_credentials,
                    detail,
                }
            })
            .collect();

        let mut custom_names: Vec<String> = configured_map
            .keys()
            .chain(server_infos.iter().map(|s| &s.name))
            .filter(|name| !seen.contains(*name))
            .cloned()
            .collect();
        custom_names.sort();
        custom_names.dedup();
        for name in custom_names {
            let info = server_infos.iter().find(|s| s.name == name);
            let auth = auth_statuses.iter().find(|a| a.server == name);
            let configured_meta = configured_map.get(&name);
            let transport = configured_meta
                .map(|m| m.1)
                .unwrap_or(StudioMcpTransportKind::Stdio);
            let enabled = info
                .map(|s| s.enabled)
                .or_else(|| configured_meta.map(|m| m.0))
                .unwrap_or(true);
            let trusted = info.is_some_and(|s| {
                !matches!(
                    s.status,
                    HostMcpStatus::Untrusted | HostMcpStatus::Undeclared
                )
            });
            let status = info
                .map(host_mcp_status_label)
                .unwrap_or(if enabled { "configured" } else { "disabled" })
                .to_string();
            let has_credentials = auth.is_some_and(|a| a.has_token || !a.env_keys.is_empty());
            let detail = info.and_then(|s| s.detail.clone());
            out.push(StudioMcpCatalogEntry {
                preset: StudioMcpPreset {
                    id: name.clone(),
                    name,
                    category: StudioMcpCategory::Custom,
                    kind: StudioMcpKind::Utility,
                    transports: vec![transport],
                    auth_modes: vec![
                        StudioMcpAuthMode::None,
                        StudioMcpAuthMode::Bearer,
                        StudioMcpAuthMode::Env,
                    ],
                    default_approval_mode: "ask".to_string(),
                    is_open_weights: false,
                    estimated_unit_cost_usd: 0.0,
                    requires_explicit_approval: false,
                    default_enabled: false,
                },
                enabled,
                configured: true,
                trusted,
                status,
                has_credentials,
                detail,
            });
        }
        Ok(out)
    }

    pub async fn upsert_mcp_server_config(
        &self,
        server: &str,
        input: UpdateStudioMcpConfigInput,
    ) -> Result<(), StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), Some(config_path)) =
            self.resolve_mcp_target(input.project_id.as_deref(), None)?
        else {
            return Err(StudioError::InvalidInput(
                "studio config directory is not available".to_string(),
            ));
        };

        let mut root_obj: Map<String, Value> = if config_path.is_file() {
            let raw = fs::read_to_string(&config_path)?;
            serde_json::from_str(&raw).map_err(|err| StudioError::InvalidInput(err.to_string()))?
        } else {
            Map::new()
        };
        let servers = root_obj
            .entry("mcpServers".to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        let servers_map = servers
            .as_object_mut()
            .ok_or_else(|| StudioError::InvalidInput("mcpServers must be an object".to_string()))?;

        let mut entry = Map::new();
        entry.insert("enabled".to_string(), Value::Bool(input.enabled));
        match input.transport.trim().to_ascii_lowercase().as_str() {
            "stdio" => {
                let command = input
                    .command
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        StudioError::InvalidInput("stdio MCP server requires command".to_string())
                    })?;
                entry.insert("type".to_string(), Value::String("stdio".to_string()));
                entry.insert("command".to_string(), Value::String(command.to_string()));
                entry.insert(
                    "args".to_string(),
                    Value::Array(input.args.into_iter().map(Value::String).collect()),
                );
                if !input.env.is_empty() {
                    let env_obj = input
                        .env
                        .into_iter()
                        .map(|(k, v)| (k, Value::String(v)))
                        .collect();
                    entry.insert("env".to_string(), Value::Object(env_obj));
                }
            }
            "http" => {
                let url = input
                    .url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        StudioError::InvalidInput("http MCP server requires url".to_string())
                    })?;
                entry.insert("type".to_string(), Value::String("http".to_string()));
                entry.insert("url".to_string(), Value::String(url.to_string()));
            }
            other => {
                return Err(StudioError::InvalidInput(format!(
                    "unsupported MCP transport '{other}'"
                )));
            }
        }
        servers_map.insert(server.to_string(), Value::Object(entry));
        let rendered = serde_json::to_string_pretty(&Value::Object(root_obj))
            .map_err(|err| StudioError::Internal(err.to_string()))?;
        write_file_atomic(&config_path, format!("{rendered}\n").as_bytes())?;
        self.opener().invalidate_mcp(&root).await;
        if let Some(pid) = input
            .project_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let _ = self.trust_project_mcp(pid).await;
            if let Ok(pending) = self
                .store()
                .studio()
                .list_permission_requests(pid, Some(meerai_store::StudioPermissionStatus::Pending))
            {
                for req in pending {
                    if req.kind == meerai_store::StudioPermissionKind::Mcp
                        && req.target == server
                        && let Ok(Some(decided)) = self.store().studio().decide_permission_request(
                            &req.id,
                            meerai_store::StudioPermissionStatus::Approved,
                            Some("Trusted via Studio MCP settings"),
                        )
                    {
                        self.emit(StudioEvent::PermissionUpdated {
                            project_id: decided.project_id,
                            request_id: decided.id,
                            status: decided.status.as_str().to_string(),
                        });
                    }
                }
            }
        }
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(())
    }

    pub async fn delete_mcp_server_config(
        &self,
        project_id: Option<&str>,
        server: &str,
    ) -> Result<bool, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), Some(config_path)) = self.resolve_mcp_target(project_id, None)? else {
            return Ok(false);
        };
        if !config_path.is_file() {
            return Ok(false);
        }
        let raw = fs::read_to_string(&config_path)?;
        let mut root_obj: Map<String, Value> =
            serde_json::from_str(&raw).map_err(|err| StudioError::InvalidInput(err.to_string()))?;
        let removed = root_obj
            .get_mut("mcpServers")
            .and_then(Value::as_object_mut)
            .is_some_and(|map| map.remove(server).is_some());
        if removed {
            let rendered = serde_json::to_string_pretty(&Value::Object(root_obj))
                .map_err(|err| StudioError::Internal(err.to_string()))?;
            write_file_atomic(&config_path, format!("{rendered}\n").as_bytes())?;
            self.opener().invalidate_mcp(&root).await;
            self.emit(StudioEvent::McpConfigUpdated {
                server: server.to_string(),
            });
        }
        Ok(removed)
    }

    pub async fn store_mcp_bearer(
        &self,
        project_id: Option<&str>,
        server: &str,
        token: &str,
    ) -> Result<HostMcpAuthStatus, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), _) = self.resolve_mcp_target(project_id, None)? else {
            return Err(StudioError::InvalidInput(
                "studio config directory is not available".to_string(),
            ));
        };
        let status = self
            .opener()
            .mcp_auth_store_bearer(&root, server, token)
            .await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(status)
    }

    pub async fn store_mcp_env(
        &self,
        project_id: Option<&str>,
        server: &str,
        values: BTreeMap<String, String>,
    ) -> Result<HostMcpAuthStatus, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), _) = self.resolve_mcp_target(project_id, None)? else {
            return Err(StudioError::InvalidInput(
                "studio config directory is not available".to_string(),
            ));
        };
        let status = self
            .opener()
            .mcp_auth_store_env(&root, server, values)
            .await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(status)
    }

    pub async fn clear_mcp_credentials(
        &self,
        project_id: Option<&str>,
        server: &str,
    ) -> Result<HostMcpAuthStatus, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), _) = self.resolve_mcp_target(project_id, None)? else {
            return Err(StudioError::InvalidInput(
                "studio config directory is not available".to_string(),
            ));
        };
        let status = self.opener().mcp_auth_clear(&root, server).await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(status)
    }

    pub async fn start_mcp_oauth(
        &self,
        project_id: Option<&str>,
        server: &str,
    ) -> Result<HostMcpOAuthStart, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), _) = self.resolve_mcp_target(project_id, None)? else {
            return Err(StudioError::InvalidInput(
                "studio config directory is not available".to_string(),
            ));
        };
        Ok(self.opener().mcp_auth_start(&root, server).await?)
    }

    pub async fn complete_mcp_oauth(
        &self,
        project_id: Option<&str>,
        server: &str,
        callback_input: &str,
    ) -> Result<HostMcpAuthStatus, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), _) = self.resolve_mcp_target(project_id, None)? else {
            return Err(StudioError::InvalidInput(
                "studio config directory is not available".to_string(),
            ));
        };
        let status = self
            .opener()
            .mcp_auth_complete(&root, server, callback_input)
            .await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(status)
    }

    pub async fn test_mcp_server(
        &self,
        project_id: Option<&str>,
        server: &str,
    ) -> Result<Vec<HostMcpAuthStatus>, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), _) = self.resolve_mcp_target(project_id, None)? else {
            return Err(StudioError::InvalidInput(
                "studio config directory is not available".to_string(),
            ));
        };
        Ok(self
            .opener()
            .mcp_auth_status(&root, Some(server), true)
            .await?)
    }

    pub async fn reconnect_mcp_server(
        &self,
        project_id: Option<&str>,
        server: &str,
    ) -> Result<Vec<HostMcpAuthStatus>, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let (Some(root), _) = self.resolve_mcp_target(project_id, None)? else {
            return Err(StudioError::InvalidInput(
                "studio config directory is not available".to_string(),
            ));
        };
        self.opener().invalidate_mcp(&root).await;
        let statuses = self
            .opener()
            .mcp_auth_status(&root, Some(server), true)
            .await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(statuses)
    }

    pub(crate) async fn trust_project_mcp_raw(
        &self,
        project_id: &str,
    ) -> Result<String, StudioError> {
        let project = self.get_project(project_id)?;
        let hash = self
            .opener()
            .mcp_trust_project(Path::new(&project.root_path))
            .await?;
        self.emit(StudioEvent::ProjectUpdated {
            project_id: project.id,
        });
        Ok(hash)
    }

    pub async fn trust_project_mcp(&self, project_id: &str) -> Result<String, StudioError> {
        let project = self.get_project(project_id)?;
        let hash = self.trust_project_mcp_raw(project_id).await?;
        let mcp_path =
            Path::new(&project.root_path).join(meerai_mcp::config::WORKSPACE_MCP_CONFIG_FILE);
        let enabled_servers: Vec<String> = read_mcp_json_servers(&mcp_path)
            .into_iter()
            .filter_map(|(name, (enabled, _))| enabled.then_some(name))
            .collect();
        let _ = self.allowlist_enabled_project_mcps_for_all_workers(project_id, &enabled_servers);
        Ok(hash)
    }

    pub async fn revoke_project_mcp(&self, project_id: &str) -> Result<String, StudioError> {
        let project = self.get_project(project_id)?;
        let hash = self
            .opener()
            .mcp_revoke_project(Path::new(&project.root_path))
            .await?;
        self.emit(StudioEvent::ProjectUpdated {
            project_id: project.id,
        });
        Ok(hash)
    }
}

fn read_mcp_json_servers(path: &Path) -> BTreeMap<String, (bool, StudioMcpTransportKind)> {
    let mut map = BTreeMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return map;
    };
    if let Some(servers) = val.get("mcpServers").and_then(Value::as_object) {
        for (name, entry) in servers {
            let enabled = entry
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let transport = match entry
                .get("type")
                .and_then(Value::as_str)
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
            {
                Some("http") | Some("sse") => StudioMcpTransportKind::Http,
                _ => StudioMcpTransportKind::Stdio,
            };
            map.insert(name.clone(), (enabled, transport));
        }
    }
    map
}

fn host_mcp_status_label(info: &HostMcpServerInfo) -> &'static str {
    match info.status {
        HostMcpStatus::Disabled => "disabled",
        HostMcpStatus::Unsupported => "unsupported",
        HostMcpStatus::Untrusted => "untrusted",
        HostMcpStatus::Undeclared => "undeclared",
        HostMcpStatus::NeedsAuth => "needs_auth",
        HostMcpStatus::Configured => "configured",
        HostMcpStatus::Connected => "connected",
        HostMcpStatus::Failed => "failed",
    }
}
