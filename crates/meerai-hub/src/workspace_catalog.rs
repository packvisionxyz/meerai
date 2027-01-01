use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures::future::join_all;
use meerai_agents::builtin_agents;
use meerai_common::definitions::{
    DefinitionSource, WorkspaceAgentDefinitionDraft, delete_workspace_agent_definition,
    load_workspace_only_definitions, save_workspace_agent_definition, set_workspace_agent_enabled,
};
use meerai_common::secrets::{Credential, McpCredential};
use meerai_common::settings::{
    AppSettings, load_project_settings, load_user_settings, save_project_settings,
};
use meerai_common::workspace_tools::{
    CustomToolEffect, CustomWorkspaceTool, delete_workspace_custom_tool,
    load_workspace_custom_tools, save_workspace_custom_tool, set_workspace_custom_tool_enabled,
};
use meerai_host::{HostMcpAuthKind, HostMcpAuthStatus, HostMcpStatus};
use meerai_mcp::{
    McpAuthConfig, McpError, McpServerConfig, McpTransport, ResolvedMcpAuth,
    callback_input_is_bare_code, check_http_auth_requirement, connect_with_auth, default_resolver,
    delete_workspace_server, exchange_oauth_code_with_resource, load_workspace_only_config,
    mcp_vault_key, parse_oauth_callback_input, refresh_oauth_token_with_resource,
    set_workspace_server_enabled, start_oauth_flow_with_probe_scopes, upsert_workspace_server,
    validate_oauth_callback, wait_for_oauth_callback_verified,
};
use meerai_store::{
    HubAgentPatch, HubAgentRole, HubAgentState, HubCostWindow, HubDirPermission, HubWorkspaceDir,
    HubWorkspacePatch,
};

use crate::discovery::{
    canonicalize_workspace, trust_workspace_mcp_in_store, trust_workspace_tools_in_store,
};
use crate::dto::{
    ClearWorkspaceMcpAuthRequest, CompleteWorkspaceMcpAuthRequest, DeleteWorkspaceMcpRequest,
    DeleteWorkspaceSubagentRequest, DeleteWorkspaceToolRequest, HubDirPermissionDto, HubSseEvent,
    HubWorkspaceDirDto, ReconnectWorkspaceMcpRequest, SaveWorkspaceMcpCredentialsRequest,
    StartWorkspaceMcpAuthRequest, StartWorkspaceMcpAuthResponse, ToggleWorkspaceMcpRequest,
    ToggleWorkspaceSubagentRequest, ToggleWorkspaceToolRequest, UpdateWorkspaceDirsRequest,
    UpdateWorkspaceModelsRequest, UpsertWorkspaceMcpRequest, UpsertWorkspaceSubagentRequest,
    UpsertWorkspaceToolRequest, WorkspaceCatalogDto, WorkspaceMcpAuthKind, WorkspaceMcpAuthStatus,
    WorkspaceMcpItemDto, WorkspaceMcpTransportKind, WorkspaceSubagentItemDto,
    WorkspaceToolCategory, WorkspaceToolEffect, WorkspaceToolItemDto,
};
use crate::error::HubError;
use crate::runner::HubRunner;
use crate::workspace_config::trust_workspace_config_settings_in_store;

const CATALOG_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug)]
pub(crate) struct PendingOAuthState {
    pub(crate) state: String,
    pub(crate) redirect_uri: String,
    pub(crate) code_verifier: String,
    pub(crate) client_id: String,
    pub(crate) token_endpoint: String,
    pub(crate) scopes: Vec<String>,
    pub(crate) resource: String,
    pub(crate) issuer: Option<String>,
    pub(crate) require_iss: bool,
}

const BUILTIN_TOOL_CATALOG: &[(&str, WorkspaceToolEffect, &str)] = &[
    (
        "code-read_file",
        WorkspaceToolEffect::Read,
        "Read files in the workspace and allowed external directories.",
    ),
    (
        "code-inspect_video",
        WorkspaceToolEffect::Read,
        "Probe a local video and sample bounded frames for visual inspection.",
    ),
    (
        "code-list_dir",
        WorkspaceToolEffect::Read,
        "List directory entries in the workspace and allowed external directories.",
    ),
    (
        "code-grep",
        WorkspaceToolEffect::Read,
        "Search file contents with regular expressions.",
    ),
    (
        "code-glob",
        WorkspaceToolEffect::Read,
        "Find files matching glob patterns.",
    ),
    (
        "code-write_file",
        WorkspaceToolEffect::Write,
        "Create or overwrite files.",
    ),
    (
        "code-edit_file",
        WorkspaceToolEffect::Write,
        "Apply targeted edits to existing files.",
    ),
    (
        "code-shell",
        WorkspaceToolEffect::Execute,
        "Run sandboxed shell commands in the workspace.",
    ),
    (
        "retrieval-repo_map",
        WorkspaceToolEffect::Read,
        "Build a compact repository symbol map.",
    ),
    (
        "lsp-go_to_definition",
        WorkspaceToolEffect::Read,
        "Jump to symbol definitions via language servers.",
    ),
    (
        "lsp-find_references",
        WorkspaceToolEffect::Read,
        "Find symbol references via language servers.",
    ),
    (
        "lsp-get_diagnostics",
        WorkspaceToolEffect::Read,
        "Inspect compiler and linter diagnostics.",
    ),
    (
        "sac-run_script",
        WorkspaceToolEffect::Execute,
        "Run search-as-code query scripts.",
    ),
    (
        "acp-run",
        WorkspaceToolEffect::External,
        "Delegate and manage external ACP coding agents (agy, claude, codex).",
    ),
    (
        "web-fetch",
        WorkspaceToolEffect::External,
        "Fetch content from external HTTP/HTTPS URLs.",
    ),
    (
        "web-search",
        WorkspaceToolEffect::External,
        "Search the web for documentation and references.",
    ),
    (
        "memory-search",
        WorkspaceToolEffect::Read,
        "Search persisted workspace memories.",
    ),
    (
        "memory-get",
        WorkspaceToolEffect::Read,
        "Fetch one persisted memory note by id.",
    ),
    (
        "memory-save",
        WorkspaceToolEffect::Write,
        "Save durable facts and conventions to workspace memory.",
    ),
    (
        "memory-delete",
        WorkspaceToolEffect::Write,
        "Remove outdated workspace memories.",
    ),
    (
        "history-search",
        WorkspaceToolEffect::Read,
        "Search past session history in this project.",
    ),
    (
        "history-get",
        WorkspaceToolEffect::Read,
        "Fetch the full text of one session history event.",
    ),
    (
        "skill-load",
        WorkspaceToolEffect::Read,
        "Load a skill definition and its supporting files.",
    ),
];

impl HubRunner {
    pub async fn workspace_catalog(
        &self,
        workspace: &str,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let _ = crate::runner::sync_workspace_settings_from_config(&self.store, &canonical);
        let ws_path = Path::new(&canonical);

        let project_settings = load_project_settings(ws_path)
            .ok()
            .flatten()
            .unwrap_or_default();

        let (mcp_config, mcp_hash, mut warnings, sources) = load_workspace_only_config(ws_path);
        let mcp_trusted = self.workspace_mcp_is_trusted(ws_path, mcp_hash.as_deref());
        let mcp_servers = if mcp_trusted {
            let probe_futures = mcp_config.servers.iter().map(|server| {
                let source = sources
                    .get(&server.name)
                    .copied()
                    .unwrap_or(".meerai/mcp.json")
                    .to_string();
                let canon = canonical.clone();
                async move { self.probe_workspace_mcp(&canon, server, source).await }
            });
            join_all(probe_futures).await
        } else {
            mcp_config
                .servers
                .iter()
                .map(|server| {
                    let source = sources
                        .get(&server.name)
                        .copied()
                        .unwrap_or(".meerai/mcp.json")
                        .to_string();
                    build_untrusted_workspace_mcp_item(server, source)
                })
                .collect()
        };

        let def_catalog = load_workspace_only_definitions(ws_path);
        warnings.extend(def_catalog.warnings);
        let mut subagents = Vec::new();
        for builtin in builtin_agents() {
            let disabled = project_settings
                .disabled_subagents
                .iter()
                .any(|d| d == builtin.id);
            subagents.push(WorkspaceSubagentItemDto {
                id: builtin.id.to_string(),
                source: "built-in".to_string(),
                description: Some(builtin.description.to_string()),
                model: None,
                prompt: None,
                read_only: builtin.read_only,
                enabled: !disabled,
                builtin: true,
                editable: false,
            });
        }
        for custom in def_catalog.agents {
            let disabled = project_settings
                .disabled_subagents
                .iter()
                .any(|d| d == &custom.id);
            let editable = custom.source == DefinitionSource::Meerai;
            subagents.push(WorkspaceSubagentItemDto {
                id: custom.id,
                source: custom.source.label(),
                description: custom.description,
                model: custom.model,
                prompt: editable.then_some(custom.prompt),
                read_only: false,
                enabled: custom.enabled && !disabled,
                builtin: false,
                editable,
            });
        }

        let mut tools = Vec::new();
        for (name, effect, desc) in BUILTIN_TOOL_CATALOG {
            let disabled = project_settings.disabled_tools.iter().any(|d| d == *name);
            tools.push(WorkspaceToolItemDto {
                name: (*name).to_string(),
                id: (*name).to_string(),
                category: WorkspaceToolCategory::Builtin,
                effect: *effect,
                description: (*desc).to_string(),
                enabled: !disabled,
                command: None,
                args: Vec::new(),
                timeout_ms: None,
            });
        }
        let (custom_tools, tool_warnings) = load_workspace_custom_tools(ws_path);
        warnings.extend(tool_warnings);
        for custom in custom_tools {
            let runtime_name = custom.runtime_name();
            let disabled = project_settings
                .disabled_tools
                .iter()
                .any(|d| d == &runtime_name);
            tools.push(WorkspaceToolItemDto {
                name: runtime_name,
                id: custom.id,
                category: WorkspaceToolCategory::Custom,
                effect: match custom.effect {
                    CustomToolEffect::Read => WorkspaceToolEffect::Read,
                    CustomToolEffect::Write => WorkspaceToolEffect::Write,
                    CustomToolEffect::Execute => WorkspaceToolEffect::Execute,
                    CustomToolEffect::External => WorkspaceToolEffect::External,
                },
                description: custom.description,
                enabled: custom.enabled && !disabled,
                command: Some(custom.command),
                args: custom.args,
                timeout_ms: Some(custom.timeout_ms),
            });
        }

        let external_dirs: Vec<HubWorkspaceDirDto> = self
            .workspace_dirs_for(&canonical)
            .into_iter()
            .filter(|dir| {
                let norm = crate::permissions::normalize_dir_path(&dir.path);
                !norm.is_empty() && norm != canonical
            })
            .map(|dir| HubWorkspaceDirDto {
                path: dir.path,
                permission: match dir.permission {
                    HubDirPermission::Read => HubDirPermissionDto::Read,
                    HubDirPermission::Edit => HubDirPermissionDto::Edit,
                },
            })
            .collect();

        let hub = self.store.hub();
        let hub_ws = hub.get_workspace_by_path(&canonical)?;
        let ws_agents = hub.list_agents(Some(&canonical))?;
        let orchestrator = ws_agents
            .iter()
            .find(|agent| {
                agent.role == HubAgentRole::Orchestrator && agent.state == HubAgentState::Active
            })
            .or_else(|| {
                ws_agents
                    .iter()
                    .find(|agent| agent.role == HubAgentRole::Orchestrator)
            });
        let default_provider = hub_ws
            .as_ref()
            .and_then(|ws| ws.orchestrator_provider.clone())
            .or_else(|| orchestrator.and_then(|o| o.provider.clone()));
        let default_model = hub_ws
            .as_ref()
            .and_then(|ws| ws.orchestrator_model.clone())
            .or_else(|| orchestrator.and_then(|o| o.model.clone()));
        let default_effort = hub_ws.as_ref().and_then(|ws| ws.default_effort.clone());
        let default_temperature = hub_ws.as_ref().and_then(|ws| ws.default_temperature);
        let max_cost_usd = hub_ws.as_ref().and_then(|ws| ws.max_cost_usd);
        let cost_window = hub_ws
            .as_ref()
            .map_or(HubCostWindow::Lifetime, |ws| ws.cost_window);
        let network_policy = Some(crate::runner::effective_workspace_network_policy(
            hub_ws.as_ref(),
        ));
        let dispatch_held = hub_ws.as_ref().is_some_and(|ws| ws.dispatch_held);
        let auto_commit = hub_ws.as_ref().is_none_or(|ws| ws.auto_commit);
        let connectors = self.workspace_connectors(&canonical);
        let connector_packs = self.workspace_connector_packs(&canonical);
        let env_vars = self.list_workspace_env_canonical(&canonical)?;

        Ok(WorkspaceCatalogDto {
            workspace: canonical,
            default_provider,
            default_model,
            default_effort,
            default_temperature,
            max_cost_usd,
            cost_window,
            network_policy,
            dispatch_held,
            auto_commit,
            connectors,
            connector_packs,
            mcp_servers,
            subagents,
            tools,
            env_vars,
            external_dirs,
            warnings,
        })
    }

    fn workspace_mcp_is_trusted(&self, ws_path: &Path, mcp_hash: Option<&str>) -> bool {
        let Some(current) = mcp_hash else {
            return false;
        };
        let Ok(settings) = load_user_settings(&self.store) else {
            return false;
        };
        let stored = settings.mcp.as_ref().and_then(|m| m.trusted_hash(ws_path));
        stored == Some(current)
    }

    async fn probe_workspace_mcp(
        &self,
        canonical_ws: &str,
        server: &McpServerConfig,
        source: String,
    ) -> WorkspaceMcpItemDto {
        let mut item = build_static_workspace_mcp_item(server, source);

        if !server.enabled {
            return item;
        }
        if matches!(server.transport, McpTransport::Unsupported { .. }) {
            item.auth_status = WorkspaceMcpAuthStatus::Failed;
            item.auth_detail = Some(format!("unsupported transport '{}'", server.kind()));
            return item;
        }

        let vault_key = mcp_vault_key(canonical_ws, &server.name);
        let mut stored_cred = self
            .secrets
            .read_credential(&vault_key)
            .ok()
            .flatten()
            .and_then(|c| c.mcp().cloned());

        if matches!(server.auth, McpAuthConfig::None)
            && let Some(cred) = &stored_cred
        {
            item.auth_kind = match cred {
                McpCredential::OAuth { .. } => WorkspaceMcpAuthKind::Oauth,
                McpCredential::Bearer { .. } => WorkspaceMcpAuthKind::Bearer,
                McpCredential::Env { .. } => WorkspaceMcpAuthKind::Env,
            };
        }

        let resource = match &server.transport {
            McpTransport::Http { url, .. } => Some(url.as_str()),
            _ => None,
        };

        if let Some(McpCredential::OAuth {
            expires_at_ms: Some(exp),
            refresh_token: Some(refresh),
            client_id: Some(cid),
            token_endpoint: Some(token_ep),
            scopes,
            ..
        }) = stored_cred.clone()
        {
            let now = meerai_core::env::now_millis();
            if exp <= now.saturating_add(60_000)
                && let Ok(refreshed) =
                    refresh_oauth_token_with_resource(&token_ep, &cid, &refresh, &scopes, resource)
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
                let _ = self
                    .secrets
                    .write_credential(&vault_key, &Credential::Mcp(next_cred.clone()));
                stored_cred = Some(next_cred);
            }
        }

        let mut resolved_auth = stored_cred
            .as_ref()
            .map(|cred| build_resolved_auth(server, cred));

        let mut probe_server = server.clone();
        probe_server.timeout_ms = probe_server
            .timeout_ms
            .min(CATALOG_PROBE_TIMEOUT.as_millis() as u64);

        let mut connect_attempt = connect_with_auth(
            &probe_server,
            default_resolver(),
            resolved_auth.as_ref(),
            Some(Path::new(canonical_ws)),
        )
        .await;

        if matches!(connect_attempt, Err(McpError::AuthRequired(_)))
            && let Some(McpCredential::OAuth {
                refresh_token: Some(refresh),
                client_id: Some(cid),
                token_endpoint: Some(token_ep),
                scopes,
                ..
            }) = stored_cred.clone()
            && let Ok(refreshed) =
                refresh_oauth_token_with_resource(&token_ep, &cid, &refresh, &scopes, resource)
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
            let _ = self
                .secrets
                .write_credential(&vault_key, &Credential::Mcp(next_cred.clone()));
            stored_cred = Some(next_cred);
            resolved_auth = stored_cred
                .as_ref()
                .map(|cred| build_resolved_auth(server, cred));
            connect_attempt = connect_with_auth(
                &probe_server,
                default_resolver(),
                resolved_auth.as_ref(),
                Some(Path::new(canonical_ws)),
            )
            .await;
        }

        match connect_attempt {
            Ok(conn) => {
                let discovered: Vec<meerai_store::CachedMcpTool> = conn
                    .tools()
                    .iter()
                    .map(|t| meerai_store::CachedMcpTool {
                        server: t.server.clone(),
                        name: t.name.clone(),
                        description: t.description.clone(),
                        schema: t.schema.clone(),
                        read_only: t.read_only,
                    })
                    .collect();
                let _ = self.store.mcp_cache().upsert_server_tools(
                    canonical_ws,
                    &server.name,
                    &discovered,
                );
                item.tools = conn.tools().iter().map(|t| t.runtime_name()).collect();
                item.auth_status = if stored_cred.is_some() {
                    WorkspaceMcpAuthStatus::Authenticated
                } else {
                    WorkspaceMcpAuthStatus::Ready
                };
                let _ = conn.shutdown().await;
            }
            Err(McpError::AuthRequired(detail)) => {
                if stored_cred.is_some() && meerai_mcp::is_http_unauthorized(&detail) {
                    let _ = self.secrets.delete_credential(&vault_key);
                    item.auth_status = WorkspaceMcpAuthStatus::NeedsAuth;
                    item.auth_detail = Some(
                        "Unauthorized (HTTP 401) — saved credentials cleared; reauthorize to reconnect"
                            .to_string(),
                    );
                } else {
                    item.auth_status = WorkspaceMcpAuthStatus::NeedsAuth;
                    item.auth_detail = Some(detail);
                }
            }
            Err(error) => {
                if let McpTransport::Http { url, headers } = &server.transport
                    && let meerai_mcp::HttpAuthProbe::NeedsAuth { detail, .. } =
                        check_http_auth_requirement(url, headers, resolved_auth.as_ref()).await
                {
                    if stored_cred.is_some() && meerai_mcp::is_http_unauthorized(&detail) {
                        let _ = self.secrets.delete_credential(&vault_key);
                        item.auth_status = WorkspaceMcpAuthStatus::NeedsAuth;
                        item.auth_detail = Some(
                            "Unauthorized (HTTP 401) — saved credentials cleared; reauthorize to reconnect"
                                .to_string(),
                        );
                    } else {
                        item.auth_status = WorkspaceMcpAuthStatus::NeedsAuth;
                        item.auth_detail = Some(detail);
                    }
                } else {
                    item.auth_status = WorkspaceMcpAuthStatus::Failed;
                    item.auth_detail = Some(error.to_string());
                }
            }
        }
        if item.tools.is_empty()
            && let Ok(Some(cached)) = self
                .store
                .mcp_cache()
                .get_server_tools(canonical_ws, &server.name)
        {
            item.tools = cached
                .into_iter()
                .map(|t| meerai_mcp::tool_name(&t.server, &t.name))
                .collect();
        }
        item
    }

    pub async fn upsert_workspace_mcp(
        &self,
        req: UpsertWorkspaceMcpRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let transport = match req.transport {
            WorkspaceMcpTransportKind::Stdio => {
                let cmd = req.command.unwrap_or_default().trim().to_string();
                if cmd.is_empty() {
                    return Err(HubError::BadRequest(
                        "stdio MCP server requires a command".to_string(),
                    ));
                }
                McpTransport::Stdio {
                    command: cmd,
                    args: req
                        .args
                        .into_iter()
                        .map(|a| a.trim().to_string())
                        .filter(|a| !a.is_empty())
                        .collect(),
                    env: req.env,
                    cwd: req
                        .cwd
                        .map(|c| c.trim().to_string())
                        .filter(|c| !c.is_empty()),
                }
            }
            WorkspaceMcpTransportKind::Http => {
                let url = req.url.unwrap_or_default().trim().to_string();
                if url.is_empty() {
                    return Err(HubError::BadRequest(
                        "http MCP server requires a URL".to_string(),
                    ));
                }
                McpTransport::Http {
                    url,
                    headers: req.headers,
                }
            }
            WorkspaceMcpTransportKind::Unsupported => {
                return Err(HubError::BadRequest(
                    "unsupported MCP transport".to_string(),
                ));
            }
        };

        let auth = match req.auth_kind {
            WorkspaceMcpAuthKind::None => McpAuthConfig::None,
            WorkspaceMcpAuthKind::Bearer => McpAuthConfig::Bearer {
                header_name: req
                    .auth_header
                    .map(|h| h.trim().to_string())
                    .filter(|h| !h.is_empty()),
            },
            WorkspaceMcpAuthKind::Env => McpAuthConfig::Env {
                keys: req
                    .auth_env_keys
                    .into_iter()
                    .map(|k| k.trim().to_string())
                    .filter(|k| !k.is_empty())
                    .collect(),
            },
            WorkspaceMcpAuthKind::Oauth => McpAuthConfig::OAuth {
                client_id: req
                    .oauth_client_id
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty()),
                redirect_uri: req
                    .oauth_redirect_uri
                    .map(|u| u.trim().to_string())
                    .filter(|u| !u.is_empty()),
                scopes: req
                    .oauth_scopes
                    .into_iter()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                authorization_url: req
                    .oauth_authorization_url
                    .map(|u| u.trim().to_string())
                    .filter(|u| !u.is_empty()),
                token_url: req
                    .oauth_token_url
                    .map(|u| u.trim().to_string())
                    .filter(|u| !u.is_empty()),
            },
        };

        let server = McpServerConfig {
            name: req.name.trim().to_string(),
            transport,
            enabled: req.enabled,
            read_only: req.read_only,
            timeout_ms: req.timeout_ms.clamp(1_000, 600_000),
            tools: None,
            auth,
        };
        let ws_path = Path::new(&canonical);
        upsert_workspace_server(ws_path, &server)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let _ = trust_workspace_mcp_in_store(ws_path, &self.store);
        if req.enabled {
            self.grant_workspace_mcp_to_orchestrator(&canonical)?;
        }
        self.opener.invalidate_mcp(ws_path).await;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn toggle_workspace_mcp(
        &self,
        req: ToggleWorkspaceMcpRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        set_workspace_server_enabled(ws_path, req.name.trim(), req.enabled)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let _ = trust_workspace_mcp_in_store(ws_path, &self.store);
        if req.enabled {
            self.grant_workspace_mcp_to_orchestrator(&canonical)?;
        }
        self.opener.invalidate_mcp(ws_path).await;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn delete_workspace_mcp(
        &self,
        req: DeleteWorkspaceMcpRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let name = req.name.trim();
        let removed = delete_workspace_server(ws_path, name)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        if !removed {
            return Err(HubError::NotFound(format!(
                "workspace MCP server '{name}' not found in .meerai/mcp.json"
            )));
        }
        let _ = self
            .secrets
            .delete_credential(&mcp_vault_key(&canonical, name));
        let _ = self.store.mcp_cache().delete_server_tools(&canonical, name);
        let _ = trust_workspace_mcp_in_store(ws_path, &self.store);
        self.revoke_workspace_mcp_from_orchestrator(&canonical, name)?;
        self.opener.invalidate_mcp(ws_path).await;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn start_workspace_mcp_oauth(
        &self,
        req: StartWorkspaceMcpAuthRequest,
    ) -> Result<StartWorkspaceMcpAuthResponse, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let name = req.name.trim().to_string();
        let ws_path = Path::new(&canonical);
        let (config, mcp_hash, _, _) = load_workspace_only_config(ws_path);
        if !self.workspace_mcp_is_trusted(ws_path, mcp_hash.as_deref()) {
            return Err(HubError::Forbidden(
                "workspace MCP configuration is not trusted yet; approve MCP trust before starting OAuth"
                    .to_string(),
            ));
        }
        let server = config
            .server(&name)
            .ok_or_else(|| HubError::NotFound(format!("MCP server '{name}' not found")))?;
        let McpTransport::Http { url, headers } = &server.transport else {
            return Err(HubError::BadRequest(
                "OAuth sign-in is only supported for HTTP MCP servers".to_string(),
            ));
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
        .await
        .map_err(|err| HubError::BadRequest(err.to_string()))?;

        let response = StartWorkspaceMcpAuthResponse {
            workspace: canonical.clone(),
            name: name.clone(),
            authorize_url: pending.authorize_url.clone(),
            state: pending.state.clone(),
            callback_url: pending.redirect_uri.clone(),
        };

        let pending_state = PendingOAuthState {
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
        self.pending_mcp_oauth
            .lock()
            .await
            .insert((canonical.clone(), name.clone()), pending_state.clone());
        self.emit_sse(HubSseEvent::McpOauthPending {
            workspace: canonical.clone(),
            server: name.clone(),
            authorize_url: pending.authorize_url.clone(),
            callback_url: pending.redirect_uri.clone(),
            state: pending.state.clone(),
        });

        if let Some(listener) = pending.listener {
            let secrets = Arc::clone(&self.secrets);
            let opener = Arc::clone(&self.opener);
            let sse_tx = self.sse_tx.clone();
            let pending_map = Arc::clone(&self.pending_mcp_oauth);
            tokio::spawn(async move {
                let result = tokio::time::timeout(
                    Duration::from_secs(300),
                    wait_for_oauth_callback_verified(
                        &listener,
                        &pending_state.state,
                        pending_state.issuer.as_deref(),
                        pending_state.require_iss,
                    ),
                )
                .await;
                let key = (canonical.clone(), name.clone());
                let remove_if_matching = || async {
                    let mut guard = pending_map.lock().await;
                    if guard
                        .get(&key)
                        .is_some_and(|entry| entry.state == pending_state.state)
                    {
                        guard.remove(&key);
                    }
                };
                match result {
                    Ok(Ok(query)) => match exchange_oauth_code_with_resource(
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
                            let vault_key = mcp_vault_key(&canonical, &name);
                            let saved = secrets
                                .write_credential(&vault_key, &Credential::Mcp(cred))
                                .is_ok();
                            remove_if_matching().await;
                            if saved {
                                let _ = opener.mcp_reload(Path::new(&canonical)).await;
                                let _ = sse_tx.send(HubSseEvent::McpOauthResolved {
                                    workspace: canonical.clone(),
                                    server: name,
                                    status: "completed".to_string(),
                                });
                                let _ = sse_tx.send(HubSseEvent::WorkspaceUpdated {
                                    workspace: canonical,
                                });
                            }
                        }
                        Err(_) => {
                            remove_if_matching().await;
                            let _ = sse_tx.send(HubSseEvent::McpOauthResolved {
                                workspace: canonical.clone(),
                                server: name,
                                status: "failed".to_string(),
                            });
                            let _ = sse_tx.send(HubSseEvent::WorkspaceUpdated {
                                workspace: canonical,
                            });
                        }
                    },
                    Ok(Err(_)) | Err(_) => {
                        remove_if_matching().await;
                    }
                }
            });
        }

        Ok(response)
    }

    pub async fn complete_workspace_mcp_oauth(
        &self,
        req: CompleteWorkspaceMcpAuthRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let name = req.name.trim().to_string();
        let pending = self
            .pending_mcp_oauth
            .lock()
            .await
            .remove(&(canonical.clone(), name.clone()))
            .ok_or_else(|| {
                HubError::Conflict(
                    "no active OAuth flow for this MCP server; start authentication first"
                        .to_string(),
                )
            })?;
        let parsed = parse_oauth_callback_input(&req.callback_input)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let require_state = !callback_input_is_bare_code(&req.callback_input);
        let require_iss = pending.require_iss && require_state;
        validate_oauth_callback(
            &parsed,
            &pending.state,
            pending.issuer.as_deref(),
            require_state,
            require_iss,
        )
        .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let tokens = exchange_oauth_code_with_resource(
            &pending.token_endpoint,
            &pending.client_id,
            &parsed.code,
            &pending.code_verifier,
            &pending.redirect_uri,
            &pending.scopes,
            Some(&pending.resource),
        )
        .await
        .map_err(|err| HubError::BadRequest(err.to_string()))?;

        let cred = McpCredential::OAuth {
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            expires_at_ms: tokens.expires_at_ms,
            client_id: Some(pending.client_id),
            token_endpoint: Some(pending.token_endpoint),
            scopes: tokens.scopes,
        };
        let vault_key = mcp_vault_key(&canonical, &name);
        self.secrets
            .write_credential(&vault_key, &Credential::Mcp(cred))
            .map_err(HubError::Internal)?;
        let _ = self.opener.mcp_reload(Path::new(&canonical)).await;
        self.emit_sse(HubSseEvent::McpOauthResolved {
            workspace: canonical.clone(),
            server: name,
            status: "completed".to_string(),
        });
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn save_workspace_mcp_credentials(
        &self,
        req: SaveWorkspaceMcpCredentialsRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let name = req.name.trim();
        let ws_path = Path::new(&canonical);
        let (config, mcp_hash, _, _) = load_workspace_only_config(ws_path);
        let was_trusted = self.workspace_mcp_is_trusted(ws_path, mcp_hash.as_deref());
        let Some(server) = config.server(name) else {
            return Err(HubError::NotFound(format!("MCP server '{name}' not found")));
        };
        if !was_trusted {
            return Err(HubError::Forbidden(
                "workspace MCP configuration is not trusted yet; approve MCP trust before storing credentials"
                    .to_string(),
            ));
        }
        let cred = if let Some(token) = req
            .bearer_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            McpCredential::Bearer {
                token: token.to_string(),
            }
        } else if !req.env_values.is_empty() {
            McpCredential::Env {
                values: req.env_values,
            }
        } else {
            return Err(HubError::BadRequest(
                "provide a bearer token or environment variable values".to_string(),
            ));
        };
        cred.validate()
            .map_err(|err| HubError::BadRequest(err.to_string()))?;

        if matches!(server.auth, McpAuthConfig::None) {
            let mut updated = server.clone();
            updated.auth = match &cred {
                McpCredential::Bearer { .. } => McpAuthConfig::Bearer { header_name: None },
                McpCredential::Env { values } => McpAuthConfig::Env {
                    keys: values.keys().cloned().collect(),
                },
                McpCredential::OAuth { .. } => McpAuthConfig::None,
            };
            upsert_workspace_server(ws_path, &updated)
                .map_err(|err| HubError::BadRequest(err.to_string()))?;
            if was_trusted {
                let _ = trust_workspace_mcp_in_store(ws_path, &self.store);
            }
        }

        let vault_key = mcp_vault_key(&canonical, name);
        self.secrets
            .write_credential(&vault_key, &Credential::Mcp(cred))
            .map_err(HubError::Internal)?;
        let _ = self.opener.mcp_reload(ws_path).await;
        self.emit_sse(HubSseEvent::McpOauthResolved {
            workspace: canonical.clone(),
            server: name.to_string(),
            status: "completed".to_string(),
        });
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn clear_workspace_mcp_credentials(
        &self,
        req: ClearWorkspaceMcpAuthRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let name = req.name.trim().to_string();
        self.pending_mcp_oauth
            .lock()
            .await
            .remove(&(canonical.clone(), name.clone()));
        let vault_key = mcp_vault_key(&canonical, &name);
        self.secrets
            .delete_credential(&vault_key)
            .map_err(HubError::Internal)?;
        let _ = self
            .store
            .mcp_cache()
            .delete_server_tools(&canonical, &name);
        self.opener.invalidate_mcp(Path::new(&canonical)).await;
        self.emit_sse(HubSseEvent::McpOauthResolved {
            workspace: canonical.clone(),
            server: name,
            status: "cleared".to_string(),
        });
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn reconnect_workspace_mcp(
        &self,
        req: ReconnectWorkspaceMcpRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let (config, mcp_hash, _, _) = load_workspace_only_config(ws_path);
        if !self.workspace_mcp_is_trusted(ws_path, mcp_hash.as_deref()) {
            return Err(HubError::Forbidden(
                "workspace MCP configuration is not trusted yet; approve MCP trust before reconnecting"
                    .to_string(),
            ));
        }
        let target = req.name.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(name) = target {
            if !config.servers.iter().any(|s| s.name == name) {
                return Err(HubError::NotFound(format!("MCP server '{name}' not found")));
            }
            let _ = self.store.mcp_cache().delete_server_tools(&canonical, name);
        } else {
            let _ = self.store.mcp_cache().delete_workspace_tools(&canonical);
        }
        self.opener.invalidate_mcp(ws_path).await;
        let _ = self.opener.mcp_reload(ws_path).await;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn workspace_mcp_auth_status(
        &self,
        workspace: &str,
        server_filter: Option<&str>,
        refresh: bool,
    ) -> Result<Vec<HostMcpAuthStatus>, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let (config, mcp_hash, _, sources) = load_workspace_only_config(ws_path);
        let mcp_trusted = self.workspace_mcp_is_trusted(ws_path, mcp_hash.as_deref());
        if refresh && !mcp_trusted {
            return Err(HubError::Forbidden(
                "workspace MCP configuration is not trusted yet; approve MCP trust before refreshing MCP status"
                    .to_string(),
            ));
        }
        let filter = server_filter.map(str::trim).filter(|s| !s.is_empty());
        let servers: Vec<McpServerConfig> = config
            .servers
            .iter()
            .filter(|s| filter.is_none_or(|target| s.name == target))
            .cloned()
            .collect();
        if let Some(target) = filter
            && servers.is_empty()
        {
            return Err(HubError::NotFound(format!(
                "MCP server '{target}' not found"
            )));
        }

        let mut results = Vec::with_capacity(servers.len());
        let mut reloaded_needed = false;
        let now = meerai_core::env::now_millis();

        for server in &servers {
            let vault_key = mcp_vault_key(&canonical, &server.name);
            let before_cred = self
                .secrets
                .read_credential(&vault_key)
                .ok()
                .flatten()
                .and_then(|c| c.mcp().cloned());

            let probed = if refresh && mcp_trusted {
                let source = sources
                    .get(&server.name)
                    .map(ToString::to_string)
                    .unwrap_or_else(|| ".mcp.json".to_string());
                Some(self.probe_workspace_mcp(&canonical, server, source).await)
            } else {
                None
            };

            let after_cred = self
                .secrets
                .read_credential(&vault_key)
                .ok()
                .flatten()
                .and_then(|c| c.mcp().cloned());
            let refreshed = before_cred != after_cred && after_cred.is_some();
            if refreshed
                || probed
                    .as_ref()
                    .is_some_and(|p| p.auth_status == WorkspaceMcpAuthStatus::Authenticated)
            {
                reloaded_needed = true;
            }

            let configured_auth = match &server.auth {
                McpAuthConfig::None => HostMcpAuthKind::None,
                McpAuthConfig::Bearer { .. } => HostMcpAuthKind::Bearer,
                McpAuthConfig::Env { .. } => HostMcpAuthKind::Env,
                McpAuthConfig::OAuth { .. } => HostMcpAuthKind::Oauth,
            };
            let (
                stored_auth,
                has_token,
                has_refresh_token,
                expired,
                expires_at_ms,
                scopes,
                env_keys,
            ) = match &after_cred {
                None => (
                    HostMcpAuthKind::None,
                    false,
                    false,
                    false,
                    None,
                    match &server.auth {
                        McpAuthConfig::OAuth { scopes, .. } => scopes.clone(),
                        _ => Vec::new(),
                    },
                    match &server.auth {
                        McpAuthConfig::Env { keys } => keys.clone(),
                        _ => Vec::new(),
                    },
                ),
                Some(McpCredential::Bearer { token }) => (
                    HostMcpAuthKind::Bearer,
                    !token.trim().is_empty(),
                    false,
                    false,
                    None,
                    Vec::new(),
                    Vec::new(),
                ),
                Some(McpCredential::Env { values }) => (
                    HostMcpAuthKind::Env,
                    values.values().any(|v| !v.is_empty()),
                    false,
                    false,
                    None,
                    Vec::new(),
                    values.keys().cloned().collect(),
                ),
                Some(McpCredential::OAuth {
                    access_token,
                    refresh_token,
                    expires_at_ms,
                    scopes,
                    ..
                }) => (
                    HostMcpAuthKind::Oauth,
                    !access_token.trim().is_empty(),
                    refresh_token
                        .as_ref()
                        .is_some_and(|rt| !rt.trim().is_empty()),
                    expires_at_ms.is_some_and(|exp| exp <= now),
                    *expires_at_ms,
                    scopes.clone(),
                    Vec::new(),
                ),
            };

            let status = if !server.enabled {
                HostMcpStatus::Disabled
            } else if let Some(probed_item) = &probed {
                match probed_item.auth_status {
                    WorkspaceMcpAuthStatus::Authenticated => HostMcpStatus::Connected,
                    WorkspaceMcpAuthStatus::Ready => {
                        if probed_item.tools.is_empty() {
                            HostMcpStatus::Configured
                        } else {
                            HostMcpStatus::Connected
                        }
                    }
                    WorkspaceMcpAuthStatus::NeedsAuth => HostMcpStatus::NeedsAuth,
                    WorkspaceMcpAuthStatus::Disabled => HostMcpStatus::Disabled,
                    WorkspaceMcpAuthStatus::Failed => HostMcpStatus::Failed,
                }
            } else if matches!(
                &server.auth,
                McpAuthConfig::Bearer { .. }
                    | McpAuthConfig::OAuth { .. }
                    | McpAuthConfig::Env { .. }
            ) && !has_token
            {
                HostMcpStatus::NeedsAuth
            } else {
                HostMcpStatus::Configured
            };

            results.push(HostMcpAuthStatus {
                server: server.name.clone(),
                kind: server.kind().to_string(),
                enabled: server.enabled,
                status,
                configured_auth,
                stored_auth,
                has_token,
                has_refresh_token,
                expired,
                refreshed,
                expires_at_ms,
                scopes,
                env_keys,
                tools: probed.as_ref().map(|p| p.tools.clone()).unwrap_or_default(),
                detail: probed.and_then(|p| p.auth_detail),
            });
        }

        if reloaded_needed && mcp_trusted {
            let _ = self.opener.mcp_reload(ws_path).await;
        }

        Ok(results)
    }

    pub async fn upsert_workspace_subagent(
        &self,
        req: UpsertWorkspaceSubagentRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        save_workspace_agent_definition(
            ws_path,
            &WorkspaceAgentDefinitionDraft {
                id: req.id.clone(),
                description: req.description,
                model: req.model,
                enabled: req.enabled,
                prompt: req.prompt,
            },
        )
        .map_err(|err| HubError::BadRequest(err.to_string()))?;
        set_disabled_subagent(ws_path, req.id.trim(), !req.enabled)?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn toggle_workspace_subagent(
        &self,
        req: ToggleWorkspaceSubagentRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let id = req.id.trim();
        let _ = set_workspace_agent_enabled(ws_path, id, req.enabled);
        set_disabled_subagent(ws_path, id, !req.enabled)?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn delete_workspace_subagent(
        &self,
        req: DeleteWorkspaceSubagentRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let id = req.id.trim();
        let removed = delete_workspace_agent_definition(ws_path, id)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        if !removed {
            return Err(HubError::NotFound(format!(
                "workspace subagent '{id}' not found in .meerai/agents"
            )));
        }
        set_disabled_subagent(ws_path, id, false)?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn upsert_workspace_tool(
        &self,
        req: UpsertWorkspaceToolRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let tool = CustomWorkspaceTool {
            id: req.id.trim().to_string(),
            description: req.description,
            command: req.command,
            args: req
                .args
                .into_iter()
                .map(|a| a.trim().to_string())
                .filter(|a| !a.is_empty())
                .collect(),
            enabled: req.enabled,
            effect: match req.effect {
                WorkspaceToolEffect::Read => CustomToolEffect::Read,
                WorkspaceToolEffect::Write => CustomToolEffect::Write,
                WorkspaceToolEffect::Execute => CustomToolEffect::Execute,
                WorkspaceToolEffect::External => CustomToolEffect::External,
            },
            timeout_ms: req.timeout_ms,
            parameters: None,
        };
        save_workspace_custom_tool(ws_path, &tool)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let _ = trust_workspace_tools_in_store(ws_path, &self.store);
        set_disabled_tool(ws_path, &tool.runtime_name(), !req.enabled)?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn toggle_workspace_tool(
        &self,
        req: ToggleWorkspaceToolRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let name = req.name.trim();
        if let Some(custom_id) = name.strip_prefix("custom-") {
            let _ = set_workspace_custom_tool_enabled(ws_path, custom_id, req.enabled);
            let _ = trust_workspace_tools_in_store(ws_path, &self.store);
        }
        set_disabled_tool(ws_path, name, !req.enabled)?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn delete_workspace_tool(
        &self,
        req: DeleteWorkspaceToolRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let id = req.id.trim();
        let removed = delete_workspace_custom_tool(ws_path, id)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        if !removed {
            return Err(HubError::NotFound(format!(
                "workspace tool '{id}' not found in .meerai/tools"
            )));
        }
        let _ = trust_workspace_tools_in_store(ws_path, &self.store);
        set_disabled_tool(ws_path, &format!("custom-{id}"), false)?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn update_workspace_dirs(
        &self,
        req: UpdateWorkspaceDirsRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        let mut next_dirs = vec![HubWorkspaceDir {
            path: canonical.clone(),
            permission: HubDirPermission::Edit,
        }];
        for dir in req.dirs {
            let trimmed = dir.path.trim();
            if trimmed.is_empty() {
                continue;
            }
            let norm = canonicalize_workspace(Path::new(trimmed))
                .map_err(|err| HubError::BadRequest(err.to_string()))?;
            if norm == canonical || next_dirs.iter().any(|d| d.path == norm) {
                continue;
            }
            next_dirs.push(HubWorkspaceDir {
                path: norm,
                permission: match dir.permission {
                    HubDirPermissionDto::Read => HubDirPermission::Read,
                    HubDirPermissionDto::Edit => HubDirPermission::Edit,
                },
            });
        }
        if let Some(existing) = hub.get_workspace_by_path(&canonical)? {
            hub.update_workspace(
                &existing.id,
                &HubWorkspacePatch {
                    dirs: Some(next_dirs),
                    ..Default::default()
                },
            )?;
        } else {
            let name = Path::new(&canonical)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("workspace")
                .to_string();
            hub.create_workspace(&meerai_store::NewHubWorkspace {
                name,
                path: canonical.clone(),
                orchestrator_provider: None,
                orchestrator_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: None,
                cost_window: HubCostWindow::Lifetime,
                network_policy: None,
                dirs: next_dirs,
            })?;
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn update_workspace_models(
        &self,
        req: UpdateWorkspaceModelsRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let default_provider = req
            .default_provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let default_model = req
            .default_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let default_effort = crate::runner::normalize_effort(req.default_effort.as_deref())?;
        let default_temperature = crate::runner::normalize_temperature(req.default_temperature)?;

        let hub = self.store.hub();
        hub.register_workspace(&canonical)?;
        let updated_ws = if let Some(existing) = hub.get_workspace_by_path(&canonical)? {
            hub.update_workspace(
                &existing.id,
                &HubWorkspacePatch {
                    orchestrator_provider: Some(default_provider.clone()),
                    orchestrator_model: Some(default_model.clone()),
                    default_effort: Some(default_effort.clone()),
                    default_temperature: Some(default_temperature),
                    ..Default::default()
                },
            )?
            .unwrap_or(existing)
        } else {
            let name = Path::new(&canonical)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("workspace")
                .to_string();
            hub.create_workspace(&meerai_store::NewHubWorkspace {
                name,
                path: canonical.clone(),
                orchestrator_provider: default_provider.clone(),
                orchestrator_model: default_model.clone(),
                default_effort: default_effort.clone(),
                default_temperature,
                max_cost_usd: None,
                cost_window: HubCostWindow::Lifetime,
                network_policy: None,
                dirs: Vec::new(),
            })?
        };

        let agents = hub.list_agents(Some(&canonical))?;
        for agent in agents {
            if req.apply_to_agents {
                if let Some(updated) = hub.update_agent(
                    &agent.id,
                    &HubAgentPatch {
                        provider: Some(None),
                        model: Some(None),
                        effort: Some(None),
                        temperature: Some(None),
                        ..Default::default()
                    },
                )? {
                    self.sync_live_agent(&updated, true);
                    self.emit_sse(HubSseEvent::AgentUpdated {
                        agent: Box::new(updated),
                    });
                }
            } else if agent.provider.is_none()
                || agent.model.is_none()
                || agent.effort.is_none()
                || agent.temperature.is_none()
            {
                self.sync_live_agent(&agent, true);
            }
        }

        let _ = crate::runner::update_workspace_config_settings(Path::new(&canonical), &updated_ws);
        let _ = trust_workspace_config_settings_in_store(Path::new(&canonical), &self.store);
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }
}

fn build_resolved_auth(server: &McpServerConfig, cred: &McpCredential) -> ResolvedMcpAuth {
    match cred {
        McpCredential::Bearer { token } => {
            let header_name = match &server.auth {
                McpAuthConfig::Bearer {
                    header_name: Some(name),
                } if !name.trim().is_empty() => name.trim().to_string(),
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

fn set_disabled_tool(workspace: &Path, name: &str, disabled: bool) -> Result<(), HubError> {
    let mut settings: AppSettings = load_project_settings(workspace)
        .map_err(|err| HubError::BadRequest(err.to_string()))?
        .unwrap_or_default();
    if disabled {
        if !settings.disabled_tools.iter().any(|t| t == name) {
            settings.disabled_tools.push(name.to_string());
            settings.disabled_tools.sort();
        }
    } else {
        settings.disabled_tools.retain(|t| t != name);
    }
    save_project_settings(workspace, &settings).map_err(|err| HubError::BadRequest(err.to_string()))
}

fn build_static_workspace_mcp_item(
    server: &McpServerConfig,
    source: String,
) -> WorkspaceMcpItemDto {
    let (transport, command, args, env_keys, url, header_keys) = match &server.transport {
        McpTransport::Stdio {
            command, args, env, ..
        } => (
            WorkspaceMcpTransportKind::Stdio,
            Some(command.clone()),
            args.clone(),
            env.keys().cloned().collect(),
            None,
            Vec::new(),
        ),
        McpTransport::Http { url, headers } => (
            WorkspaceMcpTransportKind::Http,
            None,
            Vec::new(),
            Vec::new(),
            Some(url.clone()),
            headers.keys().cloned().collect(),
        ),
        McpTransport::Unsupported { .. } => (
            WorkspaceMcpTransportKind::Unsupported,
            None,
            Vec::new(),
            Vec::new(),
            None,
            Vec::new(),
        ),
    };

    let (
        auth_kind,
        auth_header,
        auth_env_keys,
        oauth_client_id,
        oauth_redirect_uri,
        oauth_scopes,
        oauth_authorization_url,
        oauth_token_url,
    ) = match &server.auth {
        McpAuthConfig::None => (
            WorkspaceMcpAuthKind::None,
            None,
            Vec::new(),
            None,
            None,
            Vec::new(),
            None,
            None,
        ),
        McpAuthConfig::Bearer { header_name } => (
            WorkspaceMcpAuthKind::Bearer,
            header_name.clone(),
            Vec::new(),
            None,
            None,
            Vec::new(),
            None,
            None,
        ),
        McpAuthConfig::Env { keys } => (
            WorkspaceMcpAuthKind::Env,
            None,
            keys.clone(),
            None,
            None,
            Vec::new(),
            None,
            None,
        ),
        McpAuthConfig::OAuth {
            client_id,
            redirect_uri,
            scopes,
            authorization_url,
            token_url,
        } => (
            WorkspaceMcpAuthKind::Oauth,
            None,
            Vec::new(),
            client_id.clone(),
            redirect_uri.clone(),
            scopes.clone(),
            authorization_url.clone(),
            token_url.clone(),
        ),
    };

    WorkspaceMcpItemDto {
        name: server.name.clone(),
        transport,
        enabled: server.enabled,
        read_only: server.read_only,
        timeout_ms: server.timeout_ms,
        source,
        command,
        args,
        env_keys,
        url,
        header_keys,
        auth_kind,
        auth_header,
        auth_env_keys,
        oauth_client_id,
        oauth_redirect_uri,
        oauth_scopes,
        oauth_authorization_url,
        oauth_token_url,
        auth_status: if server.enabled {
            WorkspaceMcpAuthStatus::Ready
        } else {
            WorkspaceMcpAuthStatus::Disabled
        },
        auth_detail: None,
        tools: Vec::new(),
    }
}

fn build_untrusted_workspace_mcp_item(
    server: &McpServerConfig,
    source: String,
) -> WorkspaceMcpItemDto {
    let mut item = build_static_workspace_mcp_item(server, source);
    if !server.enabled {
        return item;
    }
    if matches!(server.transport, McpTransport::Unsupported { .. }) {
        item.auth_status = WorkspaceMcpAuthStatus::Failed;
        item.auth_detail = Some(format!("unsupported transport '{}'", server.kind()));
        return item;
    }
    if matches!(
        &server.auth,
        McpAuthConfig::Bearer { .. } | McpAuthConfig::Env { .. } | McpAuthConfig::OAuth { .. }
    ) {
        item.auth_status = WorkspaceMcpAuthStatus::NeedsAuth;
    }
    item.auth_detail = Some(
        "Workspace MCP configuration requires trust approval before probing or connecting."
            .to_string(),
    );
    item
}

fn set_disabled_subagent(workspace: &Path, id: &str, disabled: bool) -> Result<(), HubError> {
    let mut settings: AppSettings = load_project_settings(workspace)
        .map_err(|err| HubError::BadRequest(err.to_string()))?
        .unwrap_or_default();
    if disabled {
        if !settings.disabled_subagents.iter().any(|s| s == id) {
            settings.disabled_subagents.push(id.to_string());
            settings.disabled_subagents.sort();
        }
    } else {
        settings.disabled_subagents.retain(|s| s != id);
    }
    save_project_settings(workspace, &settings).map_err(|err| HubError::BadRequest(err.to_string()))
}
