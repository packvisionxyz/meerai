use std::path::{Path, PathBuf};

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

const WORKSPACE_HOOKS_REL_PATH: &str = ".meerai/hooks.json";

fn should_skip_trust_notification(
    existing: &[StudioPermissionRequest],
    kind: StudioPermissionKind,
    target: &str,
    hash_tag: &str,
) -> bool {
    if existing.iter().any(|req| {
        req.kind == kind && req.target == target && req.status == StudioPermissionStatus::Pending
    }) {
        return true;
    }
    existing
        .iter()
        .find(|req| {
            req.kind == kind
                && req.target == target
                && req.status != StudioPermissionStatus::Pending
        })
        .is_some_and(|req| {
            req.status == StudioPermissionStatus::Denied && req.reason.contains(hash_tag)
        })
}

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
                        "unsupported binary '{target}'; choose one of bun, uv, ffmpeg, ffprobe, sculta, rg, just"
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
            StudioPermissionKind::Hooks => {
                let trimmed = target.trim().replace('\\', "/");
                if trimmed.is_empty()
                    || trimmed == WORKSPACE_HOOKS_REL_PATH
                    || trimmed == "hooks.json"
                {
                    WORKSPACE_HOOKS_REL_PATH.to_string()
                } else {
                    return Err(StudioError::InvalidInput(format!(
                        "unsupported hooks target '{target}'; expected '{WORKSPACE_HOOKS_REL_PATH}'"
                    )));
                }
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
                    let root = Path::new(&project.root_path);
                    let cfg_path = root.join(meerai_mcp::config::WORKSPACE_MCP_CONFIG_FILE);
                    let cfg_exists = cfg_path.is_file();
                    if cfg_exists
                        && let Ok(raw) = std::fs::read_to_string(&cfg_path)
                        && let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(&raw)
                        && let Some(entry) = doc
                            .get_mut("mcpServers")
                            .and_then(|s| s.get_mut(&req.target))
                            .and_then(serde_json::Value::as_object_mut)
                        && entry.get("enabled").and_then(serde_json::Value::as_bool) == Some(false)
                    {
                        entry.insert("enabled".to_string(), serde_json::Value::Bool(true));
                        if let Ok(rendered) = serde_json::to_string_pretty(&doc) {
                            let _ = write_file_atomic(&cfg_path, rendered.as_bytes());
                        }
                    }
                    if cfg_exists {
                        let _ = self.trust_project_mcp_raw(project_id).await?;
                    } else {
                        let _ = self.trust_project_mcp_raw(project_id).await;
                    }
                    self.opener().invalidate_mcp(root).await;
                    let policy = self
                        .get_project_automation_policy(project_id)
                        .unwrap_or_default();
                    let mut role_ids: Vec<String> = Vec::new();
                    if req.role_id == "workspace" {
                        for worker in self.list_workers(project_id).unwrap_or_default() {
                            if !role_ids.contains(&worker.role_id) {
                                role_ids.push(worker.role_id);
                            }
                        }
                    } else {
                        role_ids.push(req.role_id.clone());
                    }
                    if !policy.reviewer_role.trim().is_empty()
                        && !role_ids.contains(&policy.reviewer_role)
                    {
                        role_ids.push(policy.reviewer_role);
                    }
                    for role_id in role_ids {
                        let _ = self.allowlist_mcp_for_role(project_id, &role_id, &req.target)?;
                    }
                }
                StudioPermissionKind::Hooks => {
                    let _ = self.trust_project_hooks(project_id).await?;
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

    pub async fn trust_project_hooks(&self, project_id: &str) -> Result<String, StudioError> {
        let project = self.get_project(project_id)?;
        let outcome = self
            .opener()
            .hooks_trust_project(Path::new(&project.root_path))
            .await?;
        self.emit(StudioEvent::ProjectUpdated {
            project_id: project.id,
        });
        Ok(outcome)
    }

    pub(crate) fn allowlist_enabled_project_mcps_for_all_workers(
        &self,
        project_id: &str,
        servers: &[String],
    ) -> Result<(), StudioError> {
        if servers.is_empty() {
            return Ok(());
        }
        let policy = self
            .get_project_automation_policy(project_id)
            .unwrap_or_default();
        let mut role_ids: Vec<String> = self
            .list_workers(project_id)
            .unwrap_or_default()
            .into_iter()
            .map(|w| w.role_id)
            .collect();
        if !policy.reviewer_role.trim().is_empty() && !role_ids.contains(&policy.reviewer_role) {
            role_ids.push(policy.reviewer_role);
        }
        for role_id in role_ids {
            for server in servers {
                let _ = self.allowlist_mcp_for_role(project_id, &role_id, server)?;
            }
        }
        Ok(())
    }

    pub(crate) fn allowlist_mcp_for_role(
        &self,
        project_id: &str,
        role_id: &str,
        server: &str,
    ) -> Result<bool, StudioError> {
        let Ok(spec) = self.resolve_worker_role(project_id, role_id) else {
            return Ok(false);
        };
        let saved = self
            .store()
            .studio()
            .get_worker_config(project_id, &spec.role_id)?;
        let mut mcp_servers = saved
            .as_ref()
            .map(|c| c.mcp_servers.clone())
            .unwrap_or_else(|| spec.default_mcps.clone());
        if mcp_servers.iter().any(|s| s == "*" || s == server) {
            return Ok(false);
        }
        mcp_servers.push(server.to_string());
        let tool_profile = saved
            .as_ref()
            .map(|c| c.tool_profile)
            .or_else(|| StudioToolProfile::parse(&spec.default_tool_profile).ok())
            .unwrap_or(StudioToolProfile::Creative);
        let approval_mode = saved
            .as_ref()
            .map(|c| c.approval_mode)
            .or_else(|| StudioApprovalMode::parse(&spec.default_approval_mode).ok())
            .unwrap_or(StudioApprovalMode::Auto);
        let _ = self
            .store()
            .studio()
            .upsert_worker_config(UpsertStudioWorkerConfig {
                project_id: project_id.to_string(),
                role_id: spec.role_id.clone(),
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
            })?;
        self.emit(StudioEvent::WorkerConfigUpdated {
            project_id: project_id.to_string(),
            role_id: spec.role_id,
        });
        Ok(true)
    }

    pub async fn sync_untrusted_workspace_permissions(
        &self,
        project_id: &str,
        actor_role: Option<&str>,
        context: Option<&str>,
    ) -> Result<Vec<StudioPermissionRequest>, StudioError> {
        let project = self.get_project(project_id)?;
        let root = PathBuf::from(&project.root_path);
        let mut existing = self
            .store()
            .studio()
            .list_permission_requests(project_id, None)?;
        let role_id = actor_role
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("workspace");
        let ctx_suffix = context
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|ctx| format!(" ({ctx})"))
            .unwrap_or_default();
        let mut created = Vec::new();

        let (cfg, hash_opt, _warnings, sources) = meerai_mcp::load_workspace_only_config(&root);
        if !sources.is_empty()
            && let Some(hash) = hash_opt
            && !self.opener().mcp_is_trusted(&root).await.unwrap_or(false)
        {
            let short = hash.trim_start_matches("sha256:");
            let short = &short[..short.len().min(12)];
            let hash_tag = format!("[sha256:{short}]");
            for server in cfg.servers {
                if !server.enabled {
                    continue;
                }
                if should_skip_trust_notification(
                    &existing,
                    StudioPermissionKind::Mcp,
                    &server.name,
                    &hash_tag,
                ) {
                    continue;
                }
                let reason = format!(
                    "Untrusted project MCP server '{}' in .meerai/mcp.json{}. Approve to trust and enable it. {}",
                    server.name, ctx_suffix, hash_tag
                );
                let req = self.request_permission(
                    project_id,
                    None,
                    role_id,
                    StudioPermissionKind::Mcp,
                    &server.name,
                    &reason,
                )?;
                existing.push(req.clone());
                created.push(req);
            }
        }

        let hooks_path = root.join(".meerai").join("hooks.json");
        if hooks_path.is_file()
            && std::fs::read_to_string(&hooks_path)
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
            && let Some(hash) = meerai_common::hooks::project_hooks_sha256(&root)
            && !self.opener().hooks_is_trusted(&root).await.unwrap_or(false)
        {
            let short = &hash[..hash.len().min(12)];
            let hash_tag = format!("[sha256:{short}]");
            if !should_skip_trust_notification(
                &existing,
                StudioPermissionKind::Hooks,
                WORKSPACE_HOOKS_REL_PATH,
                &hash_tag,
            ) {
                let reason = format!(
                    "Untrusted project hooks file .meerai/hooks.json{}. Approve to trust project hooks. {}",
                    ctx_suffix, hash_tag
                );
                let req = self.request_permission(
                    project_id,
                    None,
                    role_id,
                    StudioPermissionKind::Hooks,
                    WORKSPACE_HOOKS_REL_PATH,
                    &reason,
                )?;
                existing.push(req.clone());
                created.push(req);
            }
        }

        Ok(created)
    }

    pub fn spawn_sync_untrusted_workspace_permissions(
        &self,
        project_id: &str,
        actor_role: Option<String>,
        context: Option<String>,
    ) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let engine = self.clone();
        let pid = project_id.to_string();
        handle.spawn(async move {
            let _ = engine
                .sync_untrusted_workspace_permissions(
                    &pid,
                    actor_role.as_deref(),
                    context.as_deref(),
                )
                .await;
        });
    }
}
