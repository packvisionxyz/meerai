use std::path::Path;

use meerai_store::{
    HubAgentPatch, HubAgentRole, HubAgentState, HubDirPermission, HubNotifyMode, HubToolProfile,
    HubWorkspaceDir, HubWorkspaceIsolation, HubWorkspacePatch, HubWorkspaceState, NewHubAgent,
    NewHubWorkspace,
};

use crate::discovery::{canonicalize_workspace, default_orchestrator_name};
use crate::dto::{
    HubCreateWorkspaceRequest, HubDirPermissionDto, HubSseEvent, HubWorkspaceDto,
    ResetWorkspaceCounts, ResetWorkspaceResponse,
};
use crate::error::HubError;
use crate::runner::{DEFAULT_DEADLINE_SECS, HubRunner};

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
                    self.emit_sse(HubSseEvent::AgentUpdated { agent: updated });
                }
            }
            for trigger in hub.list_triggers(Some(&agent.id))? {
                let enabled = matches!(state, HubWorkspaceState::Active);
                if trigger.enabled != enabled {
                    let _ = hub.set_trigger_enabled(&trigger.id, enabled, trigger.next_fire_ms)?;
                }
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
        let agents = hub.list_agents(Some(&canonical))?;
        let mut cleared = ResetWorkspaceCounts::default();
        for agent in &agents {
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
                let _ = hub.update_agent(
                    &agent.id,
                    &HubAgentPatch {
                        state: Some(HubAgentState::Active),
                        ..Default::default()
                    },
                )?;
            }
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical,
        });
        Ok(ResetWorkspaceResponse { cleared })
    }

    pub fn delete_workspace(&self, workspace: &str) -> Result<bool, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        for agent in hub.list_agents(Some(&canonical))? {
            hub.delete_agent(&agent.id)?;
        }
        if let Some(record) = hub.get_workspace_by_path(&canonical)? {
            hub.delete_workspace(&record.id)?;
        }
        let removed = hub.remove_workspace(&canonical)?;
        self.emit_sse(HubSseEvent::WorkspaceRemoved {
            workspace: canonical,
        });
        Ok(removed)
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
        if let Err(err) = crate::discovery::scaffold_workspace_config(Path::new(&canonical)) {
            return Err(HubError::BadRequest(format!(
                "cannot create the workspace .meerai directory: {err:#}"
            )));
        }
        let _ = crate::discovery::trust_workspace_mcp_in_store(Path::new(&canonical), &self.store);
        let hub = self.store.hub();
        hub.register_workspace(&canonical)?;
        let record = hub.create_workspace(&NewHubWorkspace {
            name: req.name,
            path: canonical.clone(),
            orchestrator_provider: req.provider.clone(),
            orchestrator_model: req.model.clone(),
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
                state: HubAgentState::Active,
                managed_by: None,
                agent_definition: None,
                instructions: req.orchestrator_instructions,
                provider: req.provider.clone(),
                model: req.model.clone(),
                approval_mode: "auto".to_string(),
                tool_profile: HubToolProfile::Full,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::Always,
                run_deadline_secs: DEFAULT_DEADLINE_SECS,
                max_cost_usd: None,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })?;
            self.emit_sse(HubSseEvent::AgentUpdated { agent });
        }
        let has_workers = hub
            .list_agents(Some(&canonical))?
            .iter()
            .any(|agent| agent.role == HubAgentRole::Worker);
        if !has_workers {
            let _ = self.seed_starter_workers(
                &canonical,
                req.provider.as_deref(),
                req.model.as_deref(),
            )?;
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical,
        });
        Ok(record.into())
    }
}
