use meerai_core::network::{
    NetworkAccessMode, NetworkPolicy, normalize_network_allowlist_entry,
    suggest_network_url_pattern, validate_network_allowlist,
};
use meerai_store::{
    NewStudioPermissionRequest, StudioApprovalMode, StudioNetworkPolicy, StudioPermissionKind,
    StudioPermissionRequest, StudioPermissionStatus, StudioToolProfile, UpsertStudioWorkerConfig,
};

use crate::binaries::find_binary_spec;
use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

fn new_permission_request_id() -> Result<String, StudioError> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|e| StudioError::Internal(e.to_string()))?;
    Ok(format!(
        "sperm_{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}

fn normalize_network_pattern(raw: &str) -> Result<String, StudioError> {
    normalize_network_allowlist_entry(raw).map_err(StudioError::InvalidInput)
}

fn normalize_requested_network_target(raw: &str) -> Result<String, StudioError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(StudioError::InvalidInput(
            "network target cannot be empty".to_string(),
        ));
    }
    let looks_like_regex = trimmed.starts_with('^') || trimmed.contains(['\\', '[', '(', '|']);
    if looks_like_regex {
        normalize_network_pattern(trimmed)
    } else {
        suggest_network_url_pattern(trimmed).map_err(StudioError::InvalidInput)
    }
}

impl StudioEngine {
    pub fn get_project_network_policy(
        &self,
        project_id: &str,
    ) -> Result<StudioNetworkPolicy, StudioError> {
        let project = self.get_project(project_id)?;
        Ok(project
            .network_policy
            .unwrap_or_else(StudioNetworkPolicy::default_trusted))
    }

    pub fn effective_project_network_policy(&self, project_id: &str) -> NetworkPolicy {
        self.get_project_network_policy(project_id)
            .map(|policy| policy.to_network_policy())
            .unwrap_or(NetworkPolicy::Deny)
    }

    pub fn update_project_network_policy(
        &self,
        project_id: &str,
        mode: NetworkAccessMode,
        allowlist: Vec<String>,
    ) -> Result<StudioNetworkPolicy, StudioError> {
        let _ = self.get_project(project_id)?;
        let validated =
            validate_network_allowlist(&allowlist).map_err(StudioError::InvalidInput)?;
        let policy = StudioNetworkPolicy {
            mode,
            allowlist: validated,
        };
        let _ = self
            .store()
            .studio()
            .set_project_network_policy(project_id, &policy)?;
        self.emit(StudioEvent::ProjectUpdated {
            project_id: project_id.to_string(),
        });
        Ok(policy)
    }

    pub fn request_permission(
        &self,
        project_id: &str,
        thread_id: Option<&str>,
        role_id: &str,
        kind: StudioPermissionKind,
        target: &str,
        reason: &str,
    ) -> Result<StudioPermissionRequest, StudioError> {
        let _ = self.get_project(project_id)?;
        let normalized_target = match kind {
            StudioPermissionKind::Network => normalize_requested_network_target(target)?,
            StudioPermissionKind::Binary => {
                let id = target.trim().to_ascii_lowercase();
                if find_binary_spec(&id).is_none() {
                    return Err(StudioError::InvalidInput(format!(
                        "unsupported binary '{target}'; choose one of bun, uv, ffmpeg, rg, just"
                    )));
                }
                id
            }
            StudioPermissionKind::Mcp => {
                let server = target.trim().to_string();
                if server.is_empty() {
                    return Err(StudioError::InvalidInput(
                        "mcp server name cannot be empty".to_string(),
                    ));
                }
                server
            }
        };
        let req = self
            .store()
            .studio()
            .create_permission_request(NewStudioPermissionRequest {
                id: new_permission_request_id()?,
                project_id: project_id.to_string(),
                thread_id: thread_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from),
                role_id: if role_id.trim().is_empty() {
                    "director".to_string()
                } else {
                    role_id.trim().to_string()
                },
                kind,
                target: normalized_target,
                reason: reason.trim().to_string(),
            })?;
        self.emit(StudioEvent::PermissionRequested {
            project_id: req.project_id.clone(),
            request_id: req.id.clone(),
            role_id: req.role_id.clone(),
            kind: req.kind.as_str().to_string(),
            target: req.target.clone(),
            reason: req.reason.clone(),
        });
        Ok(req)
    }

    pub fn list_permission_requests(
        &self,
        project_id: &str,
        pending_only: bool,
    ) -> Result<Vec<StudioPermissionRequest>, StudioError> {
        let _ = self.get_project(project_id)?;
        let filter = pending_only.then_some(StudioPermissionStatus::Pending);
        Ok(self
            .store()
            .studio()
            .list_permission_requests(project_id, filter)?)
    }

    pub async fn decide_permission_request(
        &self,
        project_id: &str,
        request_id: &str,
        approve: bool,
        target_override: Option<&str>,
        note: Option<&str>,
    ) -> Result<StudioPermissionRequest, StudioError> {
        let _ = self.get_project(project_id)?;
        let req = self
            .store()
            .studio()
            .get_permission_request(request_id)?
            .filter(|r| r.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("permission request '{request_id}'")))?;

        if approve {
            match req.kind {
                StudioPermissionKind::Network => {
                    let effective = target_override
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&req.target);
                    let mut policy = self.get_project_network_policy(project_id)?;
                    let pattern = normalize_network_pattern(effective)?;
                    policy.add_host_pattern(pattern);
                    let _ = self
                        .store()
                        .studio()
                        .set_project_network_policy(project_id, &policy)?;
                }
                StudioPermissionKind::Binary => {
                    let _ = self.install_project_binary(project_id, &req.target).await?;
                }
                StudioPermissionKind::Mcp => {
                    let project = self.get_project(project_id)?;
                    let cfg_path = std::path::Path::new(&project.root_path)
                        .join(meerai_mcp::config::WORKSPACE_MCP_CONFIG_FILE);
                    if let Ok(raw) = std::fs::read_to_string(&cfg_path)
                        && let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(&raw)
                        && let Some(entry) = doc
                            .get_mut("mcpServers")
                            .and_then(|s| s.get_mut(&req.target))
                            .and_then(serde_json::Value::as_object_mut)
                    {
                        entry.insert("enabled".to_string(), serde_json::Value::Bool(true));
                        if let Ok(rendered) = serde_json::to_string_pretty(&doc) {
                            let _ = write_file_atomic(&cfg_path, rendered.as_bytes());
                        }
                    }
                    let _ = self.trust_project_mcp(project_id).await;
                    if let Ok(spec) = self.resolve_worker_role(project_id, &req.role_id) {
                        let saved = self
                            .store()
                            .studio()
                            .get_worker_config(project_id, &spec.role_id)?;
                        let mut mcp_servers = saved
                            .as_ref()
                            .map(|c| c.mcp_servers.clone())
                            .unwrap_or_else(|| spec.default_mcps.clone());
                        if !mcp_servers.iter().any(|s| s == "*" || s == &req.target) {
                            mcp_servers.push(req.target.clone());
                            let tool_profile = saved
                                .as_ref()
                                .map(|c| c.tool_profile)
                                .or_else(|| {
                                    StudioToolProfile::parse(&spec.default_tool_profile).ok()
                                })
                                .unwrap_or(StudioToolProfile::Creative);
                            let approval_mode = saved
                                .as_ref()
                                .map(|c| c.approval_mode)
                                .or_else(|| {
                                    StudioApprovalMode::parse(&spec.default_approval_mode).ok()
                                })
                                .unwrap_or(StudioApprovalMode::Auto);
                            let _ = self.store().studio().upsert_worker_config(
                                UpsertStudioWorkerConfig {
                                    project_id: project_id.to_string(),
                                    role_id: spec.role_id,
                                    provider: saved.as_ref().and_then(|c| c.provider.clone()),
                                    model: saved.as_ref().and_then(|c| c.model.clone()),
                                    effort: saved.as_ref().and_then(|c| c.effort.clone()),
                                    acp_preset: saved.as_ref().and_then(|c| c.acp_preset.clone()),
                                    mcp_servers,
                                    tool_profile,
                                    approval_mode,
                                    max_cost_usd: saved
                                        .as_ref()
                                        .and_then(|c| c.max_cost_usd)
                                        .or(Some(spec.default_max_cost_usd)),
                                },
                            )?;
                        }
                    }
                }
            }
        }

        let status = if approve {
            StudioPermissionStatus::Approved
        } else {
            StudioPermissionStatus::Denied
        };
        let decided = self
            .store()
            .studio()
            .decide_permission_request(request_id, status, note)?
            .ok_or_else(|| StudioError::NotFound(format!("permission request '{request_id}'")))?;
        self.emit(StudioEvent::PermissionUpdated {
            project_id: decided.project_id.clone(),
            request_id: decided.id.clone(),
            status: decided.status.as_str().to_string(),
        });
        self.emit(StudioEvent::ProjectUpdated {
            project_id: decided.project_id.clone(),
        });
        Ok(decided)
    }
}
