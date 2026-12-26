use std::collections::BTreeMap;
use std::path::Path;

use meerai_common::secrets::Credential;
use meerai_core::redact::is_sensitive_env_with;
use meerai_session::SessionId;
use meerai_store::{
    HubAgent, HubAgentRole, HubAgentState, HubEnvEntry, HubEnvRequest, HubEnvRequestKind,
    HubEnvRequestStatus, HubPermissionLevel, NewHubEnvEntry, NewHubEnvRequest,
};
use serde::Serialize;
use tokio::sync::oneshot;

use crate::discovery::canonicalize_workspace;
use crate::dto::{
    DecideHubEnvRequest, DeleteWorkspaceEnvRequest, HubSseEvent, PermissionDecisionAction,
    ProvideHubEnvRequest, SetWorkspaceEnvRequest, UpdateAgentRequest, WorkspaceEnvEntryDto,
};
use crate::error::HubError;
use crate::permissions::{
    OrchestratorCeiling, clamp_worker_capabilities_with_workspace_network, match_env_permission,
    upsert_env_grant,
};
use crate::runner::HubRunner;

const MAX_ENV_KEY_CHARS: usize = 128;

pub(crate) enum EnvWaitDecision {
    Approved,
    Denied(Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HubEnvGetOutcome {
    pub status: String,
    pub key: String,
    pub is_secret: bool,
    pub injected_in_shell: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HubEnvSetOutcome {
    pub status: String,
    pub key: String,
    pub is_secret: bool,
    pub granted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

pub fn validate_env_key(raw: &str) -> Result<String, HubError> {
    let trimmed = raw.trim().to_ascii_uppercase();
    if trimmed.is_empty() {
        return Err(HubError::BadRequest("env key cannot be empty".to_string()));
    }
    if trimmed.len() > MAX_ENV_KEY_CHARS {
        return Err(HubError::BadRequest(format!(
            "env key '{trimmed}' exceeds {MAX_ENV_KEY_CHARS} characters"
        )));
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return Err(HubError::BadRequest("env key cannot be empty".to_string()));
    };
    if !(first.is_ascii_uppercase() || first == '_')
        || !chars.all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
    {
        return Err(HubError::BadRequest(format!(
            "env key '{trimmed}' must match [A-Z_][A-Z0-9_]*"
        )));
    }
    Ok(trimmed)
}

fn agent_allows_env(agent: &HubAgent, key: &str) -> bool {
    if agent.tool_profile == meerai_store::HubToolProfile::Readonly
        || agent.approval_mode.eq_ignore_ascii_case("plan")
    {
        return false;
    }
    match agent.role {
        HubAgentRole::Orchestrator => {
            OrchestratorCeiling::from_agent(agent, &[]).env_ceiling(key)
                == HubPermissionLevel::Allow
        }
        HubAgentRole::Worker => agent.capabilities.as_ref().is_some_and(|caps| {
            match_env_permission(&caps.env_vars, key) == Some(HubPermissionLevel::Allow)
        }),
    }
}

pub fn default_is_secret(key: &str) -> bool {
    let upper = key.trim().to_ascii_uppercase();
    is_sensitive_env_with(&upper, &[])
        || upper.ends_with("_TOKEN")
        || upper.ends_with("_KEY")
        || upper.ends_with("_SECRET")
}

pub fn env_vault_key(canonical_workspace: &str, key: &str) -> String {
    format!("env:{canonical_workspace}:{key}")
}

struct EnvWaitGuard<'a> {
    runner: &'a HubRunner,
    session_id: Option<SessionId>,
    request_id: String,
    armed: bool,
}

impl<'a> EnvWaitGuard<'a> {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for EnvWaitGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Ok(mut waiters) = self.runner.env_waiters.lock() {
            waiters.remove(&self.request_id);
        }
        if let Some(sid) = &self.session_id {
            self.runner.supervisor().abandon_wait(sid, &self.request_id);
        }
    }
}

impl HubRunner {
    pub fn list_workspace_env(
        &self,
        workspace: &str,
    ) -> Result<Vec<WorkspaceEnvEntryDto>, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        self.list_workspace_env_canonical(&canonical)
    }

    pub(crate) fn list_workspace_env_canonical(
        &self,
        canonical_ws: &str,
    ) -> Result<Vec<WorkspaceEnvEntryDto>, HubError> {
        let entries = self.store.hub().list_env_entries(canonical_ws)?;
        let mut out = Vec::with_capacity(entries.len());
        for entry in entries {
            let is_set = self.has_stored_env_value(canonical_ws, &entry.key);
            out.push(WorkspaceEnvEntryDto {
                key: entry.key,
                description: entry.description,
                is_secret: entry.is_secret,
                is_set,
                updated_at_ms: entry.updated_at_ms,
            });
        }
        Ok(out)
    }

    fn has_stored_env_value(&self, canonical_ws: &str, key: &str) -> bool {
        let vk = env_vault_key(canonical_ws, key);
        self.secrets
            .read_credential(&vk)
            .ok()
            .flatten()
            .and_then(|c| c.env().map(|v| !v.is_empty()))
            .unwrap_or(false)
    }

    fn read_stored_env_value(&self, canonical_ws: &str, key: &str) -> Option<String> {
        let vk = env_vault_key(canonical_ws, key);
        self.secrets
            .read_credential(&vk)
            .ok()
            .flatten()
            .and_then(|c| c.env().map(ToOwned::to_owned))
            .filter(|v| !v.is_empty())
    }

    pub fn resolve_agent_env_map(&self, agent_id: &str) -> BTreeMap<String, String> {
        let hub = self.store.hub();
        let Ok(Some(agent)) = hub.get_agent(agent_id) else {
            return BTreeMap::new();
        };
        if agent.tool_profile == meerai_store::HubToolProfile::Readonly
            || agent.approval_mode.eq_ignore_ascii_case("plan")
        {
            return BTreeMap::new();
        }
        let Ok(entries) = hub.list_env_entries(&agent.workspace) else {
            return BTreeMap::new();
        };
        let mut map = BTreeMap::new();
        for entry in entries {
            if agent_allows_env(&agent, &entry.key)
                && let Some(value) = self.read_stored_env_value(&agent.workspace, &entry.key)
            {
                map.insert(entry.key, value);
            }
        }
        map
    }

    pub fn resolve_agent_runtime_env_map(&self, agent_id: &str) -> BTreeMap<String, String> {
        let hub = self.store.hub();
        let Ok(Some(agent)) = hub.get_agent(agent_id) else {
            return BTreeMap::new();
        };
        let writable = agent.tool_profile != meerai_store::HubToolProfile::Readonly
            && !agent.approval_mode.eq_ignore_ascii_case("plan");
        let mut map = if writable {
            self.resolve_agent_env_map(agent_id)
        } else {
            BTreeMap::new()
        };
        let ws_path = Path::new(&agent.workspace);
        if writable && ws_path.is_dir() {
            let _ = meerai_host::binaries::ensure_workspace_tmp_dir(
                ws_path,
                crate::binaries::HUB_GITIGNORE_ENTRIES,
            );
        }
        let tmp_mode = if writable {
            meerai_host::binaries::ShellTmpMode::WorkspaceTmpAndCaches
        } else {
            meerai_host::binaries::ShellTmpMode::Disabled
        };
        let shell_env =
            meerai_host::binaries::workspace_shell_env(ws_path, self.data_dir(), tmp_mode);
        for (key, value) in shell_env {
            if key == "UV_CACHE_DIR" || key == "BUN_INSTALL_CACHE_DIR" {
                map.entry(key).or_insert(value);
            } else {
                map.insert(key, value);
            }
        }
        map
    }

    pub fn resolve_agent_secret_values(&self, agent_id: &str) -> Vec<String> {
        let hub = self.store.hub();
        let Ok(Some(agent)) = hub.get_agent(agent_id) else {
            return Vec::new();
        };
        if agent.tool_profile == meerai_store::HubToolProfile::Readonly
            || agent.approval_mode.eq_ignore_ascii_case("plan")
        {
            return Vec::new();
        }
        let Ok(entries) = hub.list_env_entries(&agent.workspace) else {
            return Vec::new();
        };
        let mut values = Vec::new();
        for entry in entries {
            if (entry.is_secret || is_sensitive_env_with(&entry.key, &[]))
                && agent_allows_env(&agent, &entry.key)
                && let Some(value) = self.read_stored_env_value(&agent.workspace, &entry.key)
            {
                values.push(value);
            }
        }
        values
    }

    pub fn set_workspace_env(
        &self,
        req: SetWorkspaceEnvRequest,
    ) -> Result<WorkspaceEnvEntryDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let key = validate_env_key(&req.key)?;
        if req.value.is_empty() {
            return Err(HubError::BadRequest(
                "env value cannot be empty".to_string(),
            ));
        }
        let existing = self.store.hub().get_env_entry(&canonical, &key)?;
        let is_secret = req
            .is_secret
            .or_else(|| existing.as_ref().map(|e| e.is_secret))
            .unwrap_or_else(|| default_is_secret(&key));
        let description = req
            .description
            .as_deref()
            .map(str::trim)
            .map(ToOwned::to_owned)
            .or_else(|| existing.as_ref().map(|e| e.description.clone()))
            .unwrap_or_default();

        let vk = env_vault_key(&canonical, &key);
        self.secrets
            .write_credential(&vk, &Credential::Env(req.value))
            .map_err(HubError::Internal)?;
        let saved: HubEnvEntry = self.store.hub().upsert_env_entry(&NewHubEnvEntry {
            workspace: canonical.clone(),
            key: key.clone(),
            description,
            is_secret,
        })?;

        let pending = self
            .store
            .hub()
            .list_env_requests(Some(&canonical), Some(HubEnvRequestStatus::PendingUser))?;
        for open_req in pending {
            if open_req.key != key {
                continue;
            }
            if open_req.kind == HubEnvRequestKind::ProvideAndGrant {
                let target_id = open_req
                    .target_agent_id
                    .as_deref()
                    .unwrap_or(&open_req.worker_id);
                let _ = self.grant_env_to_agent(&canonical, target_id, &key);
            }
            let _ = self.store.hub().update_env_request(
                &open_req.id,
                HubEnvRequestStatus::Approved,
                Some(is_secret),
                Some("set via workspace settings"),
                Some("operator"),
            );
            self.wake_env_waiter(&open_req.id, EnvWaitDecision::Approved);
        }

        self.reload_connectors_for_secret(&canonical, &key);
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical,
        });
        self.emit_sse(HubSseEvent::InboxUpdated);

        Ok(WorkspaceEnvEntryDto {
            key: saved.key,
            description: saved.description,
            is_secret: saved.is_secret,
            is_set: true,
            updated_at_ms: saved.updated_at_ms,
        })
    }

    pub fn delete_workspace_env(&self, req: DeleteWorkspaceEnvRequest) -> Result<bool, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let key = validate_env_key(&req.key)?;
        let vk = env_vault_key(&canonical, &key);
        self.secrets
            .delete_credential(&vk)
            .map_err(HubError::Internal)?;
        let deleted = self.store.hub().delete_env_entry(&canonical, &key)?;
        self.reload_connectors_for_secret(&canonical, &key);
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical,
        });
        Ok(deleted)
    }

    pub fn list_env_requests(
        &self,
        workspace: Option<&str>,
        status: Option<HubEnvRequestStatus>,
    ) -> Result<Vec<HubEnvRequest>, HubError> {
        Ok(self.store.hub().list_env_requests(workspace, status)?)
    }

    pub async fn request_env_set_from_agent(
        &self,
        agent_id: &str,
        session_id: Option<&str>,
        key: String,
        description: String,
        is_secret: Option<bool>,
        target_agent_id: Option<String>,
    ) -> Result<HubEnvSetOutcome, HubError> {
        let key = validate_env_key(&key)?;
        let hub = self.store.hub();
        let agent = hub
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {agent_id} not found")))?;
        let existing = hub.get_env_entry(&agent.workspace, &key)?;
        let effective_secret = is_secret
            .or_else(|| existing.as_ref().map(|e| e.is_secret))
            .unwrap_or_else(|| default_is_secret(&key));
        let clean_desc = if description.trim().is_empty() {
            format!("Provide value for workspace environment variable {key}")
        } else {
            description.trim().to_string()
        };

        let target_worker = match target_agent_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(tid) => {
                let target = hub
                    .get_agent(tid)?
                    .ok_or_else(|| HubError::NotFound(format!("target agent {tid} not found")))?;
                if target.workspace != agent.workspace {
                    return Err(HubError::Forbidden(
                        "cross-workspace env target denied".to_string(),
                    ));
                }
                Some(target.id)
            }
            None if agent.role == HubAgentRole::Worker
                || (agent.role == HubAgentRole::Orchestrator
                    && !agent_allows_env(&agent, &key)) =>
            {
                Some(agent.id.clone())
            }
            None => None,
        };

        let kind = if target_worker.is_some() {
            HubEnvRequestKind::ProvideAndGrant
        } else {
            HubEnvRequestKind::ProvideValue
        };
        let created = hub.create_env_request(&NewHubEnvRequest {
            workspace: agent.workspace.clone(),
            worker_id: agent.id.clone(),
            worker_name: agent.name.clone(),
            session_id: session_id.map(ToOwned::to_owned),
            key: key.clone(),
            description: clean_desc.clone(),
            is_secret: effective_secret,
            kind,
            reason: clean_desc,
            status: HubEnvRequestStatus::PendingUser,
            target_agent_id: target_worker.clone(),
        })?;
        self.emit_sse(HubSseEvent::InboxUpdated);

        let decision = self
            .await_env_request(&created, session_id, format!("waiting for user env {key}"))
            .await?;
        match decision {
            EnvWaitDecision::Approved => {
                let entry = hub.get_env_entry(&agent.workspace, &key)?;
                Ok(HubEnvSetOutcome {
                    status: "set".to_string(),
                    key,
                    is_secret: entry.map(|e| e.is_secret).unwrap_or(effective_secret),
                    granted: target_worker.is_some(),
                    note: None,
                })
            }
            EnvWaitDecision::Denied(note) => Ok(HubEnvSetOutcome {
                status: "denied".to_string(),
                key,
                is_secret: effective_secret,
                granted: false,
                note,
            }),
        }
    }

    pub async fn request_or_get_env_for_worker(
        &self,
        worker_id: &str,
        session_id: Option<&str>,
        key: String,
        reason: String,
    ) -> Result<HubEnvGetOutcome, HubError> {
        let key = validate_env_key(&key)?;
        let hub = self.store.hub();
        let worker = hub
            .get_agent(worker_id)?
            .ok_or_else(|| HubError::NotFound(format!("worker {worker_id} not found")))?;

        if worker.tool_profile == meerai_store::HubToolProfile::Readonly
            || worker.approval_mode.eq_ignore_ascii_case("plan")
        {
            return Ok(HubEnvGetOutcome {
                status: "denied".to_string(),
                key,
                is_secret: true,
                injected_in_shell: false,
                value: None,
                note: Some("readonly/plan workers cannot access workspace env vars".to_string()),
            });
        }

        let perm = worker
            .capabilities
            .as_ref()
            .and_then(|caps| match_env_permission(&caps.env_vars, &key));
        if perm == Some(HubPermissionLevel::Deny) {
            return Ok(HubEnvGetOutcome {
                status: "denied".to_string(),
                key,
                is_secret: true,
                injected_in_shell: false,
                value: None,
                note: Some("access to this env variable is denied for this worker".to_string()),
            });
        }

        let entry = hub.get_env_entry(&worker.workspace, &key)?;
        let stored = self.read_stored_env_value(&worker.workspace, &key);
        if let (Some(entry), Some(value)) = (&entry, &stored)
            && agent_allows_env(&worker, &key)
        {
            return Ok(build_available_env_outcome(entry, value));
        }

        let reason_text = if reason.trim().is_empty() {
            let role_label = if worker.role == HubAgentRole::Orchestrator {
                "Orchestrator"
            } else {
                "Worker"
            };
            format!("{role_label} '{}' needs env var {key}", worker.name)
        } else {
            reason.trim().to_string()
        };

        let missing_value = entry.is_none() || stored.is_none();
        let orch = if worker.role == HubAgentRole::Worker {
            hub.active_orchestrator_for_workspace(&worker.workspace)?
        } else {
            None
        };
        let (kind, status, is_secret, desc) = if missing_value {
            (
                HubEnvRequestKind::ProvideAndGrant,
                HubEnvRequestStatus::PendingUser,
                entry
                    .as_ref()
                    .map(|e| e.is_secret)
                    .unwrap_or_else(|| default_is_secret(&key)),
                entry
                    .as_ref()
                    .map(|e| e.description.clone())
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(|| reason_text.clone()),
            )
        } else {
            let e = entry.as_ref();
            (
                HubEnvRequestKind::RequestAccess,
                if orch.is_some() {
                    HubEnvRequestStatus::PendingOrchestrator
                } else {
                    HubEnvRequestStatus::Escalated
                },
                e.map(|item| item.is_secret)
                    .unwrap_or_else(|| default_is_secret(&key)),
                e.map(|item| item.description.clone()).unwrap_or_default(),
            )
        };

        let created = hub.create_env_request(&NewHubEnvRequest {
            workspace: worker.workspace.clone(),
            worker_id: worker.id.clone(),
            worker_name: worker.name.clone(),
            session_id: session_id.map(ToOwned::to_owned),
            key: key.clone(),
            description: desc,
            is_secret,
            kind,
            reason: reason_text.clone(),
            status,
            target_agent_id: Some(worker.id.clone()),
        })?;

        if kind == HubEnvRequestKind::RequestAccess
            && let Some(orch) = orch
        {
            let ceiling =
                OrchestratorCeiling::from_agent(&orch, &self.workspace_dirs_for(&worker.workspace));
            let within = ceiling.env_ceiling(&key) >= HubPermissionLevel::Allow;
            let hint = if within {
                "within your ceiling — call hub-decide_env_request(decision='grant'), 'deny', or 'ask_user'"
            } else {
                "exceeds your ceiling — call hub-decide_env_request(decision='ask_user') to ask the operator, or 'deny'"
            };
            let line = format!(
                "Worker '{}' ({}) requested env '{}' (id={}, reason='{}'; {hint}).",
                worker.name, worker.id, key, created.id, reason_text
            );
            self.supervisor()
                .notify_permission_request(worker.workspace.clone(), line);
        }
        self.emit_sse(HubSseEvent::InboxUpdated);

        let decision = self
            .await_env_request(
                &created,
                session_id,
                format!("waiting for env {key} ({})", status.as_str()),
            )
            .await?;

        match decision {
            EnvWaitDecision::Denied(note) => Ok(HubEnvGetOutcome {
                status: "denied".to_string(),
                key,
                is_secret,
                injected_in_shell: false,
                value: None,
                note,
            }),
            EnvWaitDecision::Approved => {
                let Some(entry) = hub.get_env_entry(&worker.workspace, &key)? else {
                    return Ok(HubEnvGetOutcome {
                        status: "missing".to_string(),
                        key,
                        is_secret,
                        injected_in_shell: false,
                        value: None,
                        note: Some("env entry no longer exists".to_string()),
                    });
                };
                let Some(value) = self.read_stored_env_value(&worker.workspace, &key) else {
                    return Ok(HubEnvGetOutcome {
                        status: "missing".to_string(),
                        key,
                        is_secret: entry.is_secret,
                        injected_in_shell: false,
                        value: None,
                        note: Some("env value missing from vault".to_string()),
                    });
                };
                Ok(build_available_env_outcome(&entry, &value))
            }
        }
    }

    async fn await_env_request(
        &self,
        req: &HubEnvRequest,
        session_id: Option<&str>,
        detail: String,
    ) -> Result<EnvWaitDecision, HubError> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut waiters) = self.env_waiters.lock() {
            waiters.insert(req.id.clone(), tx);
        }
        if let Ok(Some(current)) = self.store.hub().get_env_request(&req.id) {
            match current.status {
                HubEnvRequestStatus::Approved => {
                    if let Ok(mut waiters) = self.env_waiters.lock() {
                        waiters.remove(&req.id);
                    }
                    return Ok(EnvWaitDecision::Approved);
                }
                HubEnvRequestStatus::Denied => {
                    if let Ok(mut waiters) = self.env_waiters.lock() {
                        waiters.remove(&req.id);
                    }
                    return Ok(EnvWaitDecision::Denied(current.decision_note));
                }
                _ => {}
            }
        }
        let sid = session_id.map(SessionId::from);
        if let Some(sid) = &sid {
            self.supervisor().park_for_wait(
                sid,
                meerai_store::HubParkedReason::Env,
                &req.id,
                detail,
            );
        }
        let mut guard = EnvWaitGuard {
            runner: self,
            session_id: sid.clone(),
            request_id: req.id.clone(),
            armed: true,
        };
        let decision = match rx.await {
            Ok(decision) => decision,
            Err(_) => EnvWaitDecision::Denied(Some("env request waiter dropped".to_string())),
        };
        guard.disarm();
        if let Some(sid) = &sid
            && let Some(resume_rx) = self.supervisor().release_wait(sid, &req.id)
        {
            let _ = resume_rx.await;
        }
        Ok(decision)
    }

    pub fn provide_env_request(
        &self,
        request_id: &str,
        req_body: ProvideHubEnvRequest,
    ) -> Result<HubEnvRequest, HubError> {
        if req_body.value.is_empty() {
            return Err(HubError::BadRequest(
                "env value cannot be empty".to_string(),
            ));
        }
        let hub = self.store.hub();
        let req = hub
            .get_env_request(request_id)?
            .ok_or_else(|| HubError::NotFound(format!("env request {request_id} not found")))?;
        if matches!(
            req.status,
            HubEnvRequestStatus::Approved | HubEnvRequestStatus::Denied
        ) {
            return Err(HubError::Conflict(format!(
                "env request {request_id} is already {}",
                req.status.as_str()
            )));
        }

        let is_secret = req_body.is_secret.unwrap_or(req.is_secret);
        let vk = env_vault_key(&req.workspace, &req.key);
        self.secrets
            .write_credential(&vk, &Credential::Env(req_body.value))
            .map_err(HubError::Internal)?;
        hub.upsert_env_entry(&NewHubEnvEntry {
            workspace: req.workspace.clone(),
            key: req.key.clone(),
            description: req.description.clone(),
            is_secret,
        })?;

        if req_body.grant_to_worker
            && matches!(
                req.kind,
                HubEnvRequestKind::ProvideAndGrant | HubEnvRequestKind::RequestAccess
            )
        {
            let target_id = req.target_agent_id.as_deref().unwrap_or(&req.worker_id);
            self.grant_env_to_agent(&req.workspace, target_id, &req.key)?;
        }

        let updated = hub
            .update_env_request(
                request_id,
                HubEnvRequestStatus::Approved,
                Some(is_secret),
                req_body.note.as_deref(),
                Some("operator"),
            )?
            .ok_or_else(|| HubError::NotFound(format!("env request {request_id} not found")))?;
        self.wake_env_waiter(request_id, EnvWaitDecision::Approved);
        self.reload_connectors_for_secret(&req.workspace, &req.key);
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: req.workspace,
        });
        self.emit_sse(HubSseEvent::InboxUpdated);
        Ok(updated)
    }

    pub fn decide_env_request_as_orchestrator(
        &self,
        orchestrator_id: &str,
        request_id: &str,
        decision: PermissionDecisionAction,
        note: Option<String>,
    ) -> Result<HubEnvRequest, HubError> {
        let hub = self.store.hub();
        let orch = hub.get_agent(orchestrator_id)?.ok_or_else(|| {
            HubError::NotFound(format!("orchestrator {orchestrator_id} not found"))
        })?;
        if orch.role != HubAgentRole::Orchestrator || orch.state != HubAgentState::Active {
            return Err(HubError::Forbidden(
                "active orchestrator required to decide env requests".to_string(),
            ));
        }
        let req = hub
            .get_env_request(request_id)?
            .ok_or_else(|| HubError::NotFound(format!("env request {request_id} not found")))?;
        if req.workspace != orch.workspace {
            return Err(HubError::Forbidden(
                "cross-workspace env request access denied".to_string(),
            ));
        }
        if matches!(
            req.status,
            HubEnvRequestStatus::Approved | HubEnvRequestStatus::Denied
        ) {
            return Err(HubError::Conflict(format!(
                "env request {request_id} is already {}",
                req.status.as_str()
            )));
        }

        match decision {
            PermissionDecisionAction::Deny => {
                let updated = hub
                    .update_env_request(
                        request_id,
                        HubEnvRequestStatus::Denied,
                        None,
                        note.as_deref(),
                        Some("orchestrator"),
                    )?
                    .ok_or_else(|| {
                        HubError::NotFound(format!("env request {request_id} not found"))
                    })?;
                self.wake_env_waiter(request_id, EnvWaitDecision::Denied(note));
                self.emit_sse(HubSseEvent::InboxUpdated);
                Ok(updated)
            }
            PermissionDecisionAction::AskUser => {
                let next_status = if req.kind == HubEnvRequestKind::RequestAccess {
                    HubEnvRequestStatus::Escalated
                } else {
                    HubEnvRequestStatus::PendingUser
                };
                let updated = hub
                    .update_env_request(
                        request_id,
                        next_status,
                        None,
                        note.as_deref(),
                        Some("orchestrator"),
                    )?
                    .ok_or_else(|| {
                        HubError::NotFound(format!("env request {request_id} not found"))
                    })?;
                self.emit_sse(HubSseEvent::InboxUpdated);
                Ok(updated)
            }
            PermissionDecisionAction::Grant => {
                if req.kind != HubEnvRequestKind::RequestAccess
                    || !self.has_stored_env_value(&req.workspace, &req.key)
                {
                    return Err(HubError::BadRequest(format!(
                        "env '{}' has no stored value yet; user input is required",
                        req.key
                    )));
                }
                let ceiling = OrchestratorCeiling::from_agent(
                    &orch,
                    &self.workspace_dirs_for(&orch.workspace),
                );
                if ceiling.env_ceiling(&req.key) < HubPermissionLevel::Allow {
                    return Err(HubError::Forbidden(format!(
                        "orchestrator ceiling denies granting env '{}'; use decision='ask_user'",
                        req.key
                    )));
                }
                let target_id = req.target_agent_id.as_deref().unwrap_or(&req.worker_id);
                self.grant_env_to_agent(&orch.workspace, target_id, &req.key)?;
                let updated = hub
                    .update_env_request(
                        request_id,
                        HubEnvRequestStatus::Approved,
                        None,
                        note.as_deref(),
                        Some("orchestrator"),
                    )?
                    .ok_or_else(|| {
                        HubError::NotFound(format!("env request {request_id} not found"))
                    })?;
                self.wake_env_waiter(request_id, EnvWaitDecision::Approved);
                self.emit_sse(HubSseEvent::InboxUpdated);
                Ok(updated)
            }
        }
    }

    pub fn decide_env_request_as_operator(
        &self,
        request_id: &str,
        req_body: DecideHubEnvRequest,
    ) -> Result<HubEnvRequest, HubError> {
        let hub = self.store.hub();
        let req = hub
            .get_env_request(request_id)?
            .ok_or_else(|| HubError::NotFound(format!("env request {request_id} not found")))?;
        if matches!(
            req.status,
            HubEnvRequestStatus::Approved | HubEnvRequestStatus::Denied
        ) {
            return Err(HubError::Conflict(format!(
                "env request {request_id} is already {}",
                req.status.as_str()
            )));
        }
        if !req_body.approve {
            let updated = hub
                .update_env_request(
                    request_id,
                    HubEnvRequestStatus::Denied,
                    None,
                    req_body.note.as_deref(),
                    Some("operator"),
                )?
                .ok_or_else(|| HubError::NotFound(format!("env request {request_id} not found")))?;
            self.wake_env_waiter(request_id, EnvWaitDecision::Denied(req_body.note));
            self.emit_sse(HubSseEvent::InboxUpdated);
            return Ok(updated);
        }

        if !self.has_stored_env_value(&req.workspace, &req.key) {
            return Err(HubError::BadRequest(format!(
                "env '{}' has no stored value; use provide endpoint",
                req.key
            )));
        }
        let target_id = req.target_agent_id.as_deref().unwrap_or(&req.worker_id);
        self.grant_env_to_agent(&req.workspace, target_id, &req.key)?;
        let updated = hub
            .update_env_request(
                request_id,
                HubEnvRequestStatus::Approved,
                None,
                req_body.note.as_deref(),
                Some("operator"),
            )?
            .ok_or_else(|| HubError::NotFound(format!("env request {request_id} not found")))?;
        self.wake_env_waiter(request_id, EnvWaitDecision::Approved);
        self.emit_sse(HubSseEvent::InboxUpdated);
        Ok(updated)
    }

    fn grant_env_to_agent(
        &self,
        workspace: &str,
        agent_id: &str,
        key: &str,
    ) -> Result<(), HubError> {
        let hub = self.store.hub();
        let agent = hub
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {agent_id} not found")))?;
        if agent.workspace != workspace {
            return Err(HubError::Forbidden(
                "cross-workspace env grant denied".to_string(),
            ));
        }
        if let Some(orch) = hub.active_orchestrator_for_workspace(workspace)?
            && orch.id != agent.id
        {
            let ws_dirs = self.workspace_dirs_for(workspace);
            let ceiling = OrchestratorCeiling::from_agent(&orch, &ws_dirs);
            if ceiling.env_ceiling(key) < HubPermissionLevel::Allow {
                let mut orch_caps = orch.capabilities.clone().unwrap_or_default();
                upsert_env_grant(
                    &mut orch_caps.env_vars,
                    key.to_string(),
                    HubPermissionLevel::Allow,
                );
                let next_mode = if orch.approval_mode.eq_ignore_ascii_case("plan") {
                    Some("auto".to_string())
                } else {
                    None
                };
                self.update_agent(
                    &orch.id,
                    UpdateAgentRequest {
                        approval_mode: next_mode,
                        capabilities: Some(Some(orch_caps)),
                        ..Default::default()
                    },
                )?;
            }
        }

        if agent.role == HubAgentRole::Orchestrator && agent_allows_env(&agent, key) {
            return Ok(());
        }

        let mut caps = agent.capabilities.clone().unwrap_or_default();
        upsert_env_grant(
            &mut caps.env_vars,
            key.to_string(),
            HubPermissionLevel::Allow,
        );
        let final_caps = if agent.role == HubAgentRole::Worker {
            if let Some(orch) = hub.active_orchestrator_for_workspace(workspace)? {
                let ws_dirs = self.workspace_dirs_for(workspace);
                let ws_net = self.workspace_network_for(workspace);
                clamp_worker_capabilities_with_workspace_network(
                    &caps,
                    &orch,
                    &ws_dirs,
                    ws_net,
                    agent.tool_profile,
                    &agent.approval_mode,
                )
            } else {
                caps
            }
        } else {
            caps
        };
        let _ = self.update_agent(
            &agent.id,
            UpdateAgentRequest {
                capabilities: Some(Some(final_caps)),
                ..Default::default()
            },
        )?;
        Ok(())
    }

    fn wake_env_waiter(&self, request_id: &str, decision: EnvWaitDecision) {
        if let Ok(mut waiters) = self.env_waiters.lock()
            && let Some(tx) = waiters.remove(request_id)
        {
            let _ = tx.send(decision);
        }
    }
}

fn build_available_env_outcome(entry: &HubEnvEntry, value: &str) -> HubEnvGetOutcome {
    if entry.is_secret {
        HubEnvGetOutcome {
            status: "available".to_string(),
            key: entry.key.clone(),
            is_secret: true,
            injected_in_shell: true,
            value: None,
            note: Some(format!(
                "Secret '{}' is injected as ${} in code-shell and custom tools. Raw value is redacted from chat logs; never print or echo ${}.",
                entry.key, entry.key, entry.key
            )),
        }
    } else {
        HubEnvGetOutcome {
            status: "available".to_string(),
            key: entry.key.clone(),
            is_secret: false,
            injected_in_shell: true,
            value: Some(value.to_string()),
            note: Some(format!(
                "Injected as ${} in code-shell and custom tools.",
                entry.key
            )),
        }
    }
}
