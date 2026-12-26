use meerai_core::network::{
    NetworkAccessMode, NetworkPolicy, compile_network_allowlist_pattern, validate_network_allowlist,
};
use meerai_store::{
    NewStudioPermissionRequest, StudioNetworkPolicy, StudioPermissionKind, StudioPermissionRequest,
    StudioPermissionStatus,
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
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(StudioError::InvalidInput(
            "network target cannot be empty".to_string(),
        ));
    }
    let looks_like_regex = trimmed.starts_with('^')
        || trimmed.ends_with('$')
        || trimmed.contains('\\')
        || trimmed.contains('*')
        || trimmed.contains('[')
        || trimmed.contains('(');
    let candidate = if looks_like_regex {
        trimmed.to_string()
    } else {
        let host = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .unwrap_or(trimmed)
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches('.');
        if host.is_empty() {
            return Err(StudioError::InvalidInput(
                "invalid network host target".to_string(),
            ));
        }
        format!("^{}$", host.replace('.', r"\."))
    };
    let _ = compile_network_allowlist_pattern(&candidate).map_err(StudioError::InvalidInput)?;
    Ok(candidate)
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
            StudioPermissionKind::Network => normalize_network_pattern(target)?,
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
                    let mut policy = self.get_project_network_policy(project_id)?;
                    let pattern = normalize_network_pattern(&req.target)?;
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use meerai_common::secrets::{MemorySecretStore, SecretStore};
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;

    use super::*;
    use crate::binaries::{executable_name, studio_cache_bin_dir, studio_project_bin_dir};
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};

    struct NoopOpener;

    #[async_trait::async_trait]
    impl SessionOpener for NoopOpener {
        async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> anyhow::Result<OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn create_session(&self) -> anyhow::Result<OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn fork_session(
            &self,
            _id: &SessionId,
            _turn: &TurnId,
        ) -> anyhow::Result<OpenedSession> {
            anyhow::bail!("unused")
        }
        async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
            Ok(false)
        }
    }

    fn make_engine(tmp: &tempfile::TempDir) -> StudioEngine {
        let store = Store::open(":memory:").unwrap();
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
        let opener: Arc<dyn SessionOpener> = Arc::new(NoopOpener);
        let registry = SessionRegistry::new();
        StudioEngine::new(
            StudioEngineConfig {
                config_dir: Some(tmp.path().join("cfg")),
                data_dir: Some(tmp.path().join("data")),
            },
            store,
            opener,
            registry,
            secrets,
        )
        .unwrap()
    }

    #[tokio::test]
    async fn approve_network_and_cached_binary_requests() {
        let tmp = tempfile::tempdir().unwrap();
        let engine = make_engine(&tmp);
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Perm Test".to_string(),
                root_path: tmp.path().join("proj"),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let initial_policy = engine.effective_project_network_policy(&proj.id);
        let NetworkPolicy::AllowHosts { allow_groups } = initial_policy else {
            panic!("expected default AllowHosts, got {initial_policy:?}");
        };
        let compiled_initial =
            meerai_core::network::CompiledNetworkAllowlist::compile(&allow_groups).unwrap();
        assert!(compiled_initial.is_allowed("registry.npmjs.org", 443));
        assert!(!compiled_initial.is_allowed("api.example.com", 443));

        let net_req = engine
            .request_permission(
                &proj.id,
                None,
                "product-manager",
                StudioPermissionKind::Network,
                "api.example.com",
                "fetch external spec",
            )
            .unwrap();
        assert_eq!(net_req.target, r"^api\.example\.com$");
        let decided_net = engine
            .decide_permission_request(&proj.id, &net_req.id, true, None)
            .await
            .unwrap();
        assert_eq!(decided_net.status, StudioPermissionStatus::Approved);
        let policy = engine.get_project_network_policy(&proj.id).unwrap();
        assert_eq!(policy.mode, NetworkAccessMode::Allowlist);
        assert!(
            policy
                .allowlist
                .contains(&r"^registry\.npmjs\.org$".to_string())
        );
        assert!(
            policy
                .allowlist
                .contains(&r"^api\.example\.com$".to_string())
        );

        engine
            .update_project_network_policy(&proj.id, NetworkAccessMode::Deny, Vec::new())
            .unwrap();
        assert!(
            engine
                .effective_project_network_policy(&proj.id)
                .is_denied()
        );

        let exe = executable_name("bun");
        let cached = studio_cache_bin_dir(&tmp.path().join("data")).join(&exe);
        fs::create_dir_all(cached.parent().unwrap()).unwrap();
        fs::write(&cached, b"fake-bun").unwrap();
        let bin_req = engine
            .request_permission(
                &proj.id,
                None,
                "dev",
                StudioPermissionKind::Binary,
                "bun",
                "need bun",
            )
            .unwrap();
        let decided_bin = engine
            .decide_permission_request(&proj.id, &bin_req.id, true, None)
            .await
            .unwrap();
        assert_eq!(decided_bin.status, StudioPermissionStatus::Approved);
        assert!(
            studio_project_bin_dir(std::path::Path::new(&proj.root_path))
                .join(&exe)
                .is_file()
        );
    }
}
