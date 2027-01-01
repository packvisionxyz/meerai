use std::path::Path;

use meerai_session::SessionId;
use meerai_store::{
    HubAgentPatch, HubAgentRole, HubAgentState, HubCostWindow, HubDirPermission, HubNotifyMode,
    HubToolProfile, HubWorkspaceDir, HubWorkspaceIsolation, HubWorkspacePatch, HubWorkspaceState,
    NewHubAgent, NewHubWorkspace,
};

use crate::discovery::{
    canonicalize_workspace, default_orchestrator_name, resolve_stored_workspace_path,
    scaffold_workspace_config_with_defaults, trust_workspace_mcp_in_store,
};
use crate::dto::{
    CleanupWorkspaceRequest, CleanupWorkspaceResponse, HubCleanupScope, HubCreateWorkspaceRequest,
    HubDirPermissionDto, HubSseEvent, HubWorkspaceDto, ResetWorkspaceCounts,
    ResetWorkspaceResponse,
};
use crate::error::HubError;
use crate::runner::{DEFAULT_DEADLINE_SECS, HubRunner};

const HUB_GITIGNORE: &str = "\
node_modules/
dist/
.DS_Store
*.log
.env
.env.*
!.env.example
.meerai/artifacts/
.meerai/bin/
.meerai/cache/
.meerai/tmp/
.meerai/checkpoints/
.meerai/notifications.jsonc
";

impl HubRunner {
    pub fn start_workspace(&self, workspace: &str) -> Result<HubWorkspaceDto, HubError> {
        self.set_workspace_lifecycle(workspace, HubWorkspaceState::Active)
    }

    pub fn stop_workspace(&self, workspace: &str) -> Result<HubWorkspaceDto, HubError> {
        self.set_workspace_lifecycle(workspace, HubWorkspaceState::Stopped)
    }

    fn set_workspace_lifecycle(
        &self,
        workspace: &str,
        state: HubWorkspaceState,
    ) -> Result<HubWorkspaceDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        let agent_state = match state {
            HubWorkspaceState::Active => HubAgentState::Active,
            HubWorkspaceState::Stopped => HubAgentState::Paused,
        };
        for agent in hub.list_agents(Some(&canonical))? {
            if agent.state != agent_state {
                let updated = hub.update_agent(
                    &agent.id,
                    &HubAgentPatch {
                        state: Some(agent_state),
                        ..Default::default()
                    },
                )?;
                if let Some(updated) = updated {
                    self.emit_sse(HubSseEvent::AgentUpdated {
                        agent: Box::new(updated),
                    });
                }
            }
        }
        let triggers_enabled = matches!(state, HubWorkspaceState::Active);
        for trigger in hub.list_triggers_for_workspace(&canonical)? {
            if trigger.enabled != triggers_enabled {
                let _ =
                    hub.set_trigger_enabled(&trigger.id, triggers_enabled, trigger.next_fire_ms)?;
            }
        }
        if let Ok(Some(mut cfg)) =
            crate::workspace_config::load_workspace_config(Path::new(&canonical))
        {
            let ws_path = Path::new(&canonical);
            let was_trusted = matches!(
                crate::workspace_config::workspace_crons_trust_state(ws_path, Some(&self.store)),
                crate::discovery::TrustState::Trusted | crate::discovery::TrustState::Absent
            );
            let enabled = matches!(state, HubWorkspaceState::Active);
            let mut changed = false;
            for cron in &mut cfg.crons {
                if cron.enabled != enabled {
                    cron.enabled = enabled;
                    changed = true;
                }
            }
            if changed
                && crate::workspace_config::save_workspace_config(ws_path, &cfg).is_ok()
                && was_trusted
            {
                let _ =
                    crate::workspace_config::trust_workspace_crons_in_store(ws_path, &self.store);
            }
        }
        let updated = hub
            .get_workspace_by_path(&canonical)?
            .map(|workspace| {
                hub.update_workspace(
                    &workspace.id,
                    &HubWorkspacePatch {
                        state: Some(state),
                        ..Default::default()
                    },
                )
            })
            .transpose()?
            .flatten();
        match state {
            HubWorkspaceState::Active => self.reload_connector_workspace(&canonical),
            HubWorkspaceState::Stopped => self.stop_connector_workspace(&canonical),
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        match updated {
            Some(workspace) => Ok(workspace.into()),
            None => self
                .workspace_view(&canonical)?
                .ok_or_else(|| HubError::NotFound(format!("workspace {canonical} not found"))),
        }
    }

    pub fn reset_workspace(&self, workspace: &str) -> Result<ResetWorkspaceResponse, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        let agents = hub.list_agents_including_terminated(Some(&canonical))?;
        let mut cleared = ResetWorkspaceCounts::default();
        for agent in &agents {
            self.supervisor().clear_agent_runtime_state(&agent.id);
            for thread in hub.list_agent_threads(&agent.id).unwrap_or_default() {
                let _ = self
                    .registry()
                    .close_if_idle(&SessionId::from(thread.session_id.as_str()));
            }
            cleared.runs += hub.clear_runs_for_agent(&agent.id)?;
            cleared.tasks += hub.clear_tasks_for_agent(&agent.id)?;
            cleared.sessions += hub.clear_sessions_for_agent(&agent.id)?;
        }
        if let Some(workspace) = hub.get_workspace_by_path(&canonical)? {
            let _ = hub.update_workspace(
                &workspace.id,
                &HubWorkspacePatch {
                    state: Some(HubWorkspaceState::Active),
                    ..Default::default()
                },
            )?;
            for agent in &agents {
                if agent.state != HubAgentState::Terminated {
                    let _ = hub.update_agent(
                        &agent.id,
                        &HubAgentPatch {
                            state: Some(HubAgentState::Active),
                            ..Default::default()
                        },
                    )?;
                }
            }
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical,
        });
        Ok(ResetWorkspaceResponse { cleared })
    }

    pub fn delete_workspace(&self, workspace: &str) -> Result<bool, HubError> {
        let canonical = resolve_stored_workspace_path(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        self.stop_connector_workspace(&canonical);
        let hub = self.store.hub();
        if let Ok(entries) = hub.list_env_entries(&canonical) {
            for entry in entries {
                let _ = self
                    .secrets
                    .delete_credential(&crate::env::env_vault_key(&canonical, &entry.key));
            }
        }
        if let Ok(triggers) = hub.list_triggers_for_workspace(&canonical) {
            for trigger in triggers {
                let _ = self
                    .secrets
                    .delete_credential(&crate::webhook::webhook_vault_key(&trigger.id));
            }
        }
        let mut deleted_agents = false;
        let base_dir = crate::threads::thread_base_dir(self.data_dir(), &canonical);
        for agent in hub.list_agents_including_terminated(Some(&canonical))? {
            self.supervisor().clear_agent_runtime_state(&agent.id);
            for thread in hub.list_agent_threads(&agent.id).unwrap_or_default() {
                let _ = self
                    .registry()
                    .close_if_idle(&SessionId::from(thread.session_id.as_str()));
            }
            if agent.workspace_isolation == HubWorkspaceIsolation::GitWorktree {
                crate::worktree::remove_agent_worktree(&base_dir, Path::new(&canonical), &agent.id);
            }
            if hub.delete_agent(&agent.id)? {
                deleted_agents = true;
            }
        }
        let mut deleted_record = false;
        if let Some(record) = hub.get_workspace_by_path(&canonical)? {
            deleted_record = hub.delete_workspace(&record.id)?;
        }
        let _ = self.store.hub_signals().delete_for_workspace(&canonical);
        let removed = hub.remove_workspace(&canonical)?;
        self.emit_sse(HubSseEvent::WorkspaceRemoved {
            workspace: canonical.clone(),
        });
        Ok(removed || deleted_record || deleted_agents)
    }

    fn workspace_view(&self, workspace: &str) -> Result<Option<HubWorkspaceDto>, HubError> {
        Ok(self
            .store
            .hub()
            .get_workspace_by_path(workspace)?
            .map(Into::into))
    }

    pub fn create_workspace(
        &self,
        req: HubCreateWorkspaceRequest,
    ) -> Result<HubWorkspaceDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.path))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let canonical_path = Path::new(&canonical);
        let preexisting_mcp = canonical_path.join(".mcp.json").is_file()
            || canonical_path.join(".meerai").join("mcp.json").is_file();
        let preexisting_config =
            crate::workspace_config::workspace_config_path(canonical_path).is_file();
        if let Err(err) = scaffold_workspace_config_with_defaults(
            canonical_path,
            req.provider.as_deref(),
            req.model.as_deref(),
        ) {
            return Err(HubError::BadRequest(format!(
                "cannot create the workspace .meerai directory: {err:#}"
            )));
        }
        meerai_host::ensure_gitkeep_if_empty(
            &canonical_path.join(crate::templates::WORKER_PROMPTS_DIR),
        );
        let git_author = meerai_host::WorkspaceGitAuthor {
            name: req.git_user_name,
            email: req.git_user_email,
        };
        let _ = meerai_host::init_workspace_git_repo(
            canonical_path,
            Some(HUB_GITIGNORE),
            Some(&git_author),
            "Meerai Hub",
            "hub@meerai.local",
            "Initial Hub workspace",
        );
        if !preexisting_mcp {
            let _ = trust_workspace_mcp_in_store(canonical_path, &self.store);
        }
        if !preexisting_config {
            let _ = crate::workspace_config::trust_workspace_config_settings_in_store(
                canonical_path,
                &self.store,
            );
        }
        let disk_cfg = if crate::workspace_config::workspace_config_settings_is_trusted(
            canonical_path,
            &self.store,
        ) {
            crate::workspace_config::load_workspace_config(canonical_path)
                .ok()
                .flatten()
        } else {
            None
        };
        let effective_provider = req
            .provider
            .clone()
            .or_else(|| disk_cfg.as_ref().and_then(|c| c.default_provider.clone()));
        let effective_model = req
            .model
            .clone()
            .or_else(|| disk_cfg.as_ref().and_then(|c| c.default_model.clone()));
        let effective_effort = disk_cfg.as_ref().and_then(|c| c.default_effort.clone());
        let effective_temperature = disk_cfg.as_ref().and_then(|c| c.default_temperature);
        let effective_budget = disk_cfg.as_ref().and_then(|c| c.budget.as_ref());
        let hub = self.store.hub();
        hub.register_workspace(&canonical)?;
        let record = hub.create_workspace(&NewHubWorkspace {
            name: req.name,
            path: canonical.clone(),
            orchestrator_provider: effective_provider.clone(),
            orchestrator_model: effective_model.clone(),
            default_effort: effective_effort,
            default_temperature: effective_temperature,
            max_cost_usd: effective_budget.and_then(|b| b.max_cost_usd),
            cost_window: effective_budget
                .map(|b| HubCostWindow::from(b.cost_window))
                .unwrap_or(HubCostWindow::Lifetime),
            network_policy: None,
            dirs: req
                .dirs
                .into_iter()
                .map(|dir| HubWorkspaceDir {
                    path: dir.path,
                    permission: match dir.permission {
                        HubDirPermissionDto::Read => HubDirPermission::Read,
                        HubDirPermissionDto::Edit => HubDirPermission::Edit,
                    },
                })
                .collect(),
        })?;
        let has_orchestrator = hub
            .list_agents(Some(&canonical))?
            .iter()
            .any(|agent| agent.role == HubAgentRole::Orchestrator);
        if !has_orchestrator {
            let base_name = default_orchestrator_name(Path::new(&canonical));
            let name = self.unique_agent_name(&base_name)?;
            let agent = hub.create_agent(&NewHubAgent {
                name,
                workspace: canonical.clone(),
                role: HubAgentRole::Orchestrator,
                worker_type: None,
                lifecycle: meerai_store::HubAgentLifecycle::Orchestrator,
                state: HubAgentState::Active,
                idle_ttl_secs: None,
                managed_by: None,
                agent_definition: None,
                instructions: req.orchestrator_instructions,
                provider: effective_provider.clone(),
                model: effective_model.clone(),
                approval_mode: "auto".to_string(),
                tool_profile: HubToolProfile::Full,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::Always,
                run_deadline_secs: DEFAULT_DEADLINE_SECS,
                max_cost_usd: None,
                cost_window: HubCostWindow::Lifetime,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })?;
            self.emit_sse(HubSseEvent::AgentUpdated {
                agent: Box::new(agent),
            });
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical,
        });
        Ok(record.into())
    }

    pub async fn cleanup_workspace(
        &self,
        req: CleanupWorkspaceRequest,
    ) -> Result<CleanupWorkspaceResponse, HubError> {
        let canonical = resolve_stored_workspace_path(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        let target_agent = req
            .agent_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        if let Some(agent_id) = target_agent {
            let Some(agent) = hub.get_agent(agent_id)? else {
                return Err(HubError::NotFound(format!("agent {agent_id} not found")));
            };
            if agent.workspace != canonical {
                return Err(HubError::BadRequest(format!(
                    "agent {agent_id} does not belong to workspace {canonical}"
                )));
            }
        }
        let resp = match req.scope {
            HubCleanupScope::FinishedRuns => {
                let deleted_runs = hub.delete_finished_runs_for_workspace(&canonical)?;
                CleanupWorkspaceResponse {
                    deleted_sessions: 0,
                    deleted_runs,
                }
            }
            HubCleanupScope::IdleSessions => {
                let active_sids = hub.list_active_run_session_ids(&canonical)?;
                let agents = hub.list_agents_including_terminated(Some(&canonical))?;
                let mut deleted_sessions = 0usize;
                for agent in agents {
                    if let Some(target_id) = target_agent
                        && agent.id != target_id
                    {
                        continue;
                    }
                    let threads = hub.list_agent_threads(&agent.id)?;
                    for thread in threads {
                        if active_sids.contains(&thread.session_id) {
                            continue;
                        }
                        let sid = SessionId::from(thread.session_id.as_str());
                        self.supervisor().remove_session_queue(&sid);
                        let _ = self.registry().close_and_wait_session(&sid).await;
                        if hub.delete_thread(&thread.session_id)? {
                            deleted_sessions += 1;
                        }
                        let _ = self.opener.delete_session(&sid).await;
                    }
                }
                CleanupWorkspaceResponse {
                    deleted_sessions,
                    deleted_runs: 0,
                }
            }
        };
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical,
        });
        Ok(resp)
    }
}
