use super::*;

pub fn normalize_prompt_attachments(
    attachments: &[PromptAttachment],
) -> Result<Vec<PromptAttachment>, HostError> {
    let mut out = Vec::with_capacity(attachments.len());
    let mut seen = std::collections::HashSet::new();
    for item in attachments {
        let trimmed = item.path.trim();
        if trimmed.is_empty() || trimmed.contains(['\0', '\r', '\n']) {
            return Err(HostError::InvalidInput(
                "attachment path must be a non-empty single-line path".to_string(),
            ));
        }
        let mut normalized = trimmed.replace('\\', "/");
        if item.kind == PromptAttachmentKind::Dir && normalized.len() > 1 {
            normalized = normalized.trim_end_matches('/').to_string();
        }
        if normalized.is_empty() {
            return Err(HostError::InvalidInput(
                "attachment path must not be empty".to_string(),
            ));
        }
        let entry = PromptAttachment {
            path: normalized,
            kind: item.kind,
        };
        if seen.insert(entry.clone()) {
            out.push(entry);
        }
    }
    Ok(out)
}

fn format_attachment_lines(attachments: &[PromptAttachment]) -> String {
    attachments
        .iter()
        .map(|item| {
            let label = match item.kind {
                PromptAttachmentKind::File => "file",
                PromptAttachmentKind::Dir => "dir",
            };
            format!("- [{label}] {}", item.path)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn has_mention_token(text: &str, path: &str) -> bool {
    let target = format!("@{path}");
    let target_slash = format!("@{path}/");
    text.split_whitespace()
        .any(|token| token == target || token == target_slash)
}

pub fn format_prompt_with_attachments(prompt: &str, attachments: &[PromptAttachment]) -> String {
    let trimmed = prompt.trim();
    if attachments.is_empty() {
        return trimmed.to_string();
    }
    let lines = format_attachment_lines(attachments);
    if trimmed.is_empty() {
        format!("Inspect the attached context:\n{lines}")
    } else {
        format!("{trimmed}\n\nAttached context:\n{lines}")
    }
}

pub fn format_display_with_attachments(
    display: Option<&str>,
    prompt: &str,
    attachments: &[PromptAttachment],
) -> String {
    let base = display
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| prompt.trim());
    if attachments.is_empty() {
        return base.to_string();
    }
    let unmentioned: Vec<PromptAttachment> = attachments
        .iter()
        .filter(|item| !has_mention_token(base, &item.path))
        .cloned()
        .collect();
    if unmentioned.is_empty() {
        return base.to_string();
    }
    let lines = format_attachment_lines(&unmentioned);
    if base.is_empty() {
        format!("Attached context:\n{lines}")
    } else {
        format!("{base}\n\nAttached context:\n{lines}")
    }
}

impl SessionRegistry {
    pub fn submit_prompt(
        &self,
        session_id: &SessionId,
        prompt: String,
        display: Option<String>,
    ) -> Result<(), HostError> {
        self.submit_prompt_with_source(session_id, prompt, display, None)
    }

    pub fn submit_prompt_with_attachments(
        &self,
        session_id: &SessionId,
        prompt: String,
        display: Option<String>,
        attachments: Vec<PromptAttachment>,
    ) -> Result<(), HostError> {
        self.submit_prompt_with_source_and_attachments(
            session_id,
            prompt,
            display,
            None,
            attachments,
        )
    }

    pub fn submit_prompt_with_source_and_attachments(
        &self,
        session_id: &SessionId,
        prompt: String,
        display: Option<String>,
        source: Option<PromptSourceKind>,
        attachments: Vec<PromptAttachment>,
    ) -> Result<(), HostError> {
        let normalized = normalize_prompt_attachments(&attachments)?;
        if prompt.trim().is_empty() && normalized.is_empty() {
            return Err(HostError::EmptyPrompt);
        }
        let final_prompt = format_prompt_with_attachments(&prompt, &normalized);
        let final_display =
            format_display_with_attachments(display.as_deref(), &prompt, &normalized);
        self.submit_prompt_with_source(session_id, final_prompt, Some(final_display), source)
    }

    pub fn submit_prompt_with_source(
        &self,
        session_id: &SessionId,
        prompt: String,
        display: Option<String>,
        source: Option<PromptSourceKind>,
    ) -> Result<(), HostError> {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() {
            return Err(HostError::EmptyPrompt);
        }
        let display = display_text(display, &prompt);

        let cmd_tx = {
            let mut state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.summary.status != SessionStatus::Idle || record.recovery_pending {
                return Err(HostError::Busy);
            }
            if record.cmd_tx.is_closed() {
                return Err(HostError::WorkerClosed);
            }

            let entry_id = state.next_entry_id();
            let live_window = state.live_window_entries;
            let (summary, cmd_tx) = {
                let Some(record) = state.sessions.get_mut(session_id) else {
                    return Err(HostError::SessionNotFound(session_id.clone()));
                };
                record.summary.status = SessionStatus::Running;
                record.summary.turn_started_at_ms = Some(now_millis());
                record.turn_started_instant = Some(Instant::now());
                if record.summary.title.is_none() {
                    record.summary.title = normalize_title(&prompt);
                }
                record.entries.push(LiveEntry::User {
                    id: entry_id.clone(),
                    turn_id: None,
                    text: display.clone(),
                    at_ms: now_millis(),
                    source,
                });
                record.trim_entries(live_window);
                (record.summary.clone(), record.cmd_tx.clone())
            };

            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::UserPromptSubmitted {
                    session_id: session_id.clone(),
                    entry_id,
                    text: display,
                    source,
                },
            );
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::SessionUpdated { session: summary },
            );
            cmd_tx
        };

        cmd_tx
            .send(AgentCommand::SubmitPrompt(prompt))
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn steer_prompt_with_attachments(
        &self,
        session_id: &SessionId,
        prompt: String,
        display: Option<String>,
        attachments: Vec<PromptAttachment>,
    ) -> Result<(), HostError> {
        let normalized = normalize_prompt_attachments(&attachments)?;
        if prompt.trim().is_empty() && normalized.is_empty() {
            return Err(HostError::EmptyPrompt);
        }
        let final_prompt = format_prompt_with_attachments(&prompt, &normalized);
        let final_display =
            format_display_with_attachments(display.as_deref(), &prompt, &normalized);
        self.steer_prompt(session_id, final_prompt, Some(final_display))
    }

    pub fn steer_prompt(
        &self,
        session_id: &SessionId,
        prompt: String,
        display: Option<String>,
    ) -> Result<(), HostError> {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() {
            return Err(HostError::EmptyPrompt);
        }
        let display = display_text(display, &prompt);

        let cmd_tx = {
            let mut state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "steering mid-turn is not supported for ACP sessions".to_string(),
                ));
            }
            if record.summary.status == SessionStatus::Idle {
                return Err(HostError::NotRunning);
            }
            if record.cmd_tx.is_closed() {
                return Err(HostError::WorkerClosed);
            }
            let entry_id = state.next_entry_id();
            let live_window = state.live_window_entries;
            let Some(record) = state.sessions.get_mut(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            record.entries.push(LiveEntry::User {
                id: entry_id.clone(),
                turn_id: record.summary.active_turn_id.clone(),
                text: display.clone(),
                at_ms: now_millis(),
                source: None,
            });
            record.trim_entries(live_window);
            let cmd_tx = record.cmd_tx.clone();
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::UserPromptSubmitted {
                    session_id: session_id.clone(),
                    entry_id,
                    text: display,
                    source: None,
                },
            );
            cmd_tx
        };

        cmd_tx
            .send(AgentCommand::Steer(prompt))
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn cancel_turn(&self, session_id: &SessionId) -> Result<(), HostError> {
        let state = self.lock_state()?;
        let Some(record) = state.sessions.get(session_id) else {
            return Err(HostError::SessionNotFound(session_id.clone()));
        };
        if record.summary.status == SessionStatus::Idle {
            return Err(HostError::NotRunning);
        }
        record
            .cmd_tx
            .send(AgentCommand::Cancel)
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn compact(&self, session_id: &SessionId) -> Result<(), HostError> {
        self.compact_with_focus(session_id, None)
    }
    pub fn compact_with_focus(
        &self,
        session_id: &SessionId,
        focus: Option<String>,
    ) -> Result<(), HostError> {
        let cmd_tx = {
            let state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "compaction is not supported for ACP sessions".to_string(),
                ));
            }
            if record.summary.status != SessionStatus::Idle {
                return Err(HostError::Busy);
            }
            record.cmd_tx.clone()
        };
        cmd_tx
            .send(AgentCommand::Compact {
                focus,
                from_turn_id: None,
            })
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn reset(&self, session_id: &SessionId) -> Result<(), HostError> {
        let cmd_tx = {
            let mut state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "reset is not supported for ACP sessions".to_string(),
                ));
            }
            if record.summary.status != SessionStatus::Idle {
                return Err(HostError::Busy);
            }
            if record.cmd_tx.is_closed() {
                return Err(HostError::WorkerClosed);
            }
            let Some(record) = state.sessions.get_mut(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            record.entries.clear();
            record.streaming_item_id = None;
            record.streaming_text.clear();
            record.streaming_reasoning.clear();
            record.pending_approvals.clear();
            record.pending_questions.clear();
            record.usage = UsageStatsSnapshot::default();
            record.metrics = TurnMetricsSnapshot::default();
            record.summary.active_turn_id = None;
            record.summary.active_tool = None;
            record.summary.turn_started_at_ms = None;
            let cmd_tx = record.cmd_tx.clone();
            state.push_event(
                &self.inner.broadcast_tx,
                RegistryEventKind::SessionReset {
                    session_id: session_id.clone(),
                },
            );
            cmd_tx
        };
        cmd_tx
            .send(AgentCommand::Reset)
            .map_err(|_| HostError::WorkerClosed)
    }
    pub fn rewind(
        &self,
        session_id: &SessionId,
        turn_id: TurnId,
        scope: RewindScope,
    ) -> Result<Option<String>, HostError> {
        let (cmd_tx, restored_prompt) = {
            let state = self.lock_state()?;
            let Some(record) = state.sessions.get(session_id) else {
                return Err(HostError::SessionNotFound(session_id.clone()));
            };
            if record.is_acp() {
                return Err(HostError::UnsupportedBackend(
                    "rewind is not supported for ACP sessions".to_string(),
                ));
            }
            if record.summary.status != SessionStatus::Idle {
                return Err(HostError::Busy);
            }
            let prompt = if matches!(scope, RewindScope::Both | RewindScope::Conversation) {
                record.entries.iter().find_map(|entry| match entry {
                    LiveEntry::User {
                        turn_id: Some(tid),
                        text,
                        ..
                    } if tid == &turn_id => Some(text.clone()),
                    _ => None,
                })
            } else {
                None
            };
            (record.cmd_tx.clone(), prompt)
        };
        cmd_tx
            .send(AgentCommand::Rewind { turn_id, scope })
            .map_err(|_| HostError::WorkerClosed)?;
        Ok(restored_prompt)
    }
}
