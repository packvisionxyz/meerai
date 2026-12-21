use super::*;

#[derive(Clone, Debug, Default)]
pub struct ModelSampling {
    pub effort: Option<meerai_common::settings::EffortLevel>,
    pub effort_levels: Option<Vec<meerai_common::settings::EffortLevel>>,
    pub temperature: Option<meerai_common::settings::Temperature>,
}

impl SessionRegistry {
    pub fn set_model(
        &self,
        session_id: &SessionId,
        provider: String,
        display_model: String,
        command_model: String,
        context_window_tokens: Option<u64>,
        sampling: ModelSampling,
    ) -> Result<(), HostError> {
        let (cmd_tx, next_temp) = {
            let mut state = self.lock_state()?;
            let Some(record) = state.sessions.get_mut(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "changing models is not supported for ACP sessions".to_string(),
                ));
            }
            if record.summary.status != SessionStatus::Idle {
                return Err(HostError::Busy);
            }
            record.summary.provider = provider.clone();
            record.summary.model = display_model.clone();
            if let Some(effort) = sampling.effort {
                record.summary.effort = Some(effort);
            }
            if sampling.temperature.is_some() {
                record.summary.temperature = sampling.temperature;
            }
            let next_temp = sampling.temperature.or(record.summary.temperature);
            let summary = record.summary.clone();
            let cmd_tx = record.cmd_tx.clone();
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::SessionUpdated { session: summary },
            );
            (cmd_tx, next_temp)
        };
        cmd_tx
            .send(AgentCommand::SetModel {
                model: command_model,
                provider: Some(provider),
                context_window_tokens,
                effort_levels: sampling.effort_levels,
            })
            .map_err(|_| HostError::WorkerClosed)?;
        if sampling.effort.is_some() || sampling.temperature.is_some() {
            let _ = cmd_tx.send(AgentCommand::SetSampling {
                effort: sampling.effort,
                temperature: next_temp.and_then(|value| value.effective()),
            });
        }
        Ok(())
    }

    pub fn set_sampling(
        &self,
        session_id: &SessionId,
        effort: Option<meerai_common::settings::EffortLevel>,
        temperature: Option<meerai_common::settings::Temperature>,
    ) -> Result<(), HostError> {
        self.set_sampling_with_clear(session_id, effort, temperature, false)
    }

    pub fn set_sampling_with_clear(
        &self,
        session_id: &SessionId,
        effort: Option<meerai_common::settings::EffortLevel>,
        temperature: Option<meerai_common::settings::Temperature>,
        clear_temperature: bool,
    ) -> Result<(), HostError> {
        let (cmd_tx, next_temperature) = {
            let mut state = self.lock_state()?;
            let Some(record) = state.sessions.get_mut(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "changing sampling is not supported for ACP sessions".to_string(),
                ));
            }
            if let Some(effort) = effort {
                record.summary.effort = Some(effort);
            }
            if clear_temperature {
                record.summary.temperature = None;
            } else if temperature.is_some() {
                record.summary.temperature = temperature;
            }
            let next_temperature = if clear_temperature {
                None
            } else {
                temperature.or(record.summary.temperature)
            };
            let summary = record.summary.clone();
            let cmd_tx = record.cmd_tx.clone();
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::SessionUpdated { session: summary },
            );
            (cmd_tx, next_temperature)
        };
        cmd_tx
            .send(AgentCommand::SetSampling {
                effort,
                temperature: next_temperature.and_then(|value| value.effective()),
            })
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn set_approval_mode(
        &self,
        session_id: &SessionId,
        mode: ApprovalMode,
    ) -> Result<(), HostError> {
        let cmd_tx = {
            let mut state = self.lock_state()?;
            let Some(record) = state.sessions.get_mut(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "changing approval mode is not supported for ACP sessions".to_string(),
                ));
            }
            record.summary.approval_mode = mode;
            let summary = record.summary.clone();
            let cmd_tx = record.cmd_tx.clone();
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::SessionUpdated { session: summary },
            );
            cmd_tx
        };
        cmd_tx
            .send(AgentCommand::SetPermissionMode(mode))
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn update_policy(
        &self,
        session_id: &SessionId,
        extra_workspace_roots: Vec<std::path::PathBuf>,
        dir_rules: Vec<meerai_policy::DirPermissionRule>,
        tool_rules: Vec<meerai_policy::ToolPermissionRule>,
        capability_allows: Vec<meerai_policy::PermissionRule>,
        agent_rules: Vec<meerai_policy::PermissionRule>,
    ) -> Result<(), HostError> {
        let cmd_tx = {
            let state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "updating policy is not supported for ACP sessions".to_string(),
                ));
            }
            record.cmd_tx.clone()
        };
        cmd_tx
            .send(AgentCommand::UpdatePolicy {
                extra_workspace_roots,
                dir_rules,
                tool_rules,
                capability_allows,
                agent_rules,
            })
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn set_budget(
        &self,
        session_id: &SessionId,
        max_session_tokens: Option<u64>,
        max_cost_usd: Option<f64>,
    ) -> Result<(), HostError> {
        let cmd_tx = {
            let state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "changing budget is not supported for ACP sessions".to_string(),
                ));
            }
            record.cmd_tx.clone()
        };
        cmd_tx
            .send(AgentCommand::SetBudget {
                max_session_tokens,
                max_cost_usd,
            })
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn apply_agent(
        &self,
        session_id: &SessionId,
        app: ResolvedAgentApplication,
    ) -> Result<(), HostError> {
        let (cmd_tx, notice) = {
            let mut state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "agents are not supported for ACP sessions".to_string(),
                ));
            }
            if record.summary.status != SessionStatus::Idle {
                return Err(HostError::Busy);
            }
            let entry_id = state.next_entry_id();
            let notice = match &app.model {
                Some(model) => format!("Applied agent @{} (model: {model})", app.name),
                None => format!("Applied agent @{}", app.name),
            };
            let entry = LiveEntry::System {
                id: entry_id,
                text: notice.clone(),
            };
            let Some(record) = state.sessions.get_mut(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if let Some(model) = &app.model {
                record.summary.model = display_model(model);
            }
            record.entries.push(entry.clone());
            let summary = record.summary.clone();
            let cmd_tx = record.cmd_tx.clone();
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::EntryCompleted {
                    session_id: session_id.clone(),
                    entry,
                },
            );
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::SessionUpdated { session: summary },
            );
            (cmd_tx, notice)
        };
        let _ = notice;
        cmd_tx
            .send(AgentCommand::ApplyAgent {
                name: app.name,
                instructions: app.instructions,
                model: app.model,
                context_window_tokens: app.context_window_tokens,
                effort_levels: app.effort_levels,
            })
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn apply_skill(
        &self,
        session_id: &SessionId,
        app: ResolvedSkillApplication,
    ) -> Result<(), HostError> {
        let cmd_tx = {
            let mut state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "skills are not supported for ACP sessions".to_string(),
                ));
            }
            if record.summary.status != SessionStatus::Idle {
                return Err(HostError::Busy);
            }
            let entry_id = state.next_entry_id();
            let entry = LiveEntry::System {
                id: entry_id,
                text: format!("Loaded skill @{}", app.name),
            };
            let Some(record) = state.sessions.get_mut(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            record.entries.push(entry.clone());
            let cmd_tx = record.cmd_tx.clone();
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::EntryCompleted {
                    session_id: session_id.clone(),
                    entry,
                },
            );
            cmd_tx
        };
        cmd_tx
            .send(AgentCommand::ApplySkill {
                name: app.name,
                instructions: app.instructions,
            })
            .map_err(|_| HostError::WorkerClosed)
    }
}
