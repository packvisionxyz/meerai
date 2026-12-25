use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use meerai_host::{HostMcpAuthStatus, HostMcpOAuthStart, HostMcpServerInfo, HostMcpStatus};
use meerai_mcp::config::{WORKSPACE_MCP_CONFIG_FILE, validate_server_name};
use meerai_studio_core::kernel::{StudioMcpPreset, built_in_mcp_presets};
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
    pub project_id: String,
    pub enabled: bool,
    pub transport: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub url: Option<String>,
    pub env: BTreeMap<String, String>,
}

impl StudioEngine {
    pub async fn list_mcp_catalog(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<StudioMcpCatalogEntry>, StudioError> {
        let presets = built_in_mcp_presets();
        let (server_infos, auth_statuses, configured_map) = match project_id {
            Some(pid) => {
                let project = self.get_project(pid)?;
                let root = PathBuf::from(&project.root_path);
                let infos = self.opener().mcp_servers(&root).await.unwrap_or_default();
                let auths = self
                    .opener()
                    .mcp_auth_status(&root, None, false)
                    .await
                    .unwrap_or_default();
                let map = read_mcp_json_servers(&root);
                (infos, auths, map)
            }
            None => (Vec::new(), Vec::new(), BTreeMap::new()),
        };

        let out = presets
            .into_iter()
            .map(|preset| {
                let info = server_infos.iter().find(|s| s.name == preset.id);
                let auth = auth_statuses.iter().find(|a| a.server == preset.id);
                let configured_enabled = configured_map.get(&preset.id).copied();
                let configured = configured_enabled.is_some() || info.is_some();
                let enabled = info
                    .map(|s| s.enabled)
                    .or(configured_enabled)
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
        Ok(out)
    }

    pub async fn upsert_mcp_server_config(
        &self,
        server: &str,
        input: UpdateStudioMcpConfigInput,
    ) -> Result<(), StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let project = self.get_project(&input.project_id)?;
        let root = PathBuf::from(&project.root_path);
        let config_path = root.join(WORKSPACE_MCP_CONFIG_FILE);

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
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(())
    }

    pub async fn store_mcp_bearer(
        &self,
        project_id: &str,
        server: &str,
        token: &str,
    ) -> Result<HostMcpAuthStatus, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let project = self.get_project(project_id)?;
        let status = self
            .opener()
            .mcp_auth_store_bearer(Path::new(&project.root_path), server, token)
            .await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(status)
    }

    pub async fn store_mcp_env(
        &self,
        project_id: &str,
        server: &str,
        values: BTreeMap<String, String>,
    ) -> Result<HostMcpAuthStatus, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let project = self.get_project(project_id)?;
        let status = self
            .opener()
            .mcp_auth_store_env(Path::new(&project.root_path), server, values)
            .await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(status)
    }

    pub async fn clear_mcp_credentials(
        &self,
        project_id: &str,
        server: &str,
    ) -> Result<HostMcpAuthStatus, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let project = self.get_project(project_id)?;
        let status = self
            .opener()
            .mcp_auth_clear(Path::new(&project.root_path), server)
            .await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(status)
    }

    pub async fn start_mcp_oauth(
        &self,
        project_id: &str,
        server: &str,
    ) -> Result<HostMcpOAuthStart, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let project = self.get_project(project_id)?;
        Ok(self
            .opener()
            .mcp_auth_start(Path::new(&project.root_path), server)
            .await?)
    }

    pub async fn complete_mcp_oauth(
        &self,
        project_id: &str,
        server: &str,
        callback_input: &str,
    ) -> Result<HostMcpAuthStatus, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let project = self.get_project(project_id)?;
        let status = self
            .opener()
            .mcp_auth_complete(Path::new(&project.root_path), server, callback_input)
            .await?;
        self.emit(StudioEvent::McpConfigUpdated {
            server: server.to_string(),
        });
        Ok(status)
    }

    pub async fn test_mcp_server(
        &self,
        project_id: &str,
        server: &str,
    ) -> Result<Vec<HostMcpAuthStatus>, StudioError> {
        validate_server_name(server).map_err(StudioError::InvalidInput)?;
        let project = self.get_project(project_id)?;
        Ok(self
            .opener()
            .mcp_auth_status(Path::new(&project.root_path), Some(server), true)
            .await?)
    }

    pub async fn trust_project_mcp(&self, project_id: &str) -> Result<String, StudioError> {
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

fn read_mcp_json_servers(root: &Path) -> BTreeMap<String, bool> {
    let mut map = BTreeMap::new();
    let path = root.join(WORKSPACE_MCP_CONFIG_FILE);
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
            map.insert(name.clone(), enabled);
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
