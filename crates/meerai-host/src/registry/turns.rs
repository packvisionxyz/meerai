use super::*;

const MAX_ATTACHMENT_IMAGE_BYTES: usize = 20 * 1024 * 1024;

fn normalize_attachment_image(
    item: &PromptAttachment,
) -> Result<(Option<String>, Option<String>), HostError> {
    let (Some(encoded), Some(mime)) = (&item.image_base64, &item.mime_type) else {
        if item.image_base64.is_some() || item.mime_type.is_some() {
            return Err(HostError::InvalidInput(
                "attachment image requires both base64 data and a MIME type".to_string(),
            ));
        }
        return Ok((None, None));
    };
    if item.kind != PromptAttachmentKind::File {
        return Err(HostError::InvalidInput(
            "only file attachments may include image data".to_string(),
        ));
    }
    let mime = mime.trim().to_ascii_lowercase();
    let allowed = matches!(
        mime.as_str(),
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    );
    if !allowed {
        return Err(HostError::InvalidInput(
            "attachment image MIME type is not supported".to_string(),
        ));
    }
    let max_encoded_len = MAX_ATTACHMENT_IMAGE_BYTES.div_ceil(3) * 4;
    if encoded.len() > max_encoded_len {
        return Err(HostError::InvalidInput(
            "attachment image is too large".to_string(),
        ));
    }
    use base64::Engine;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| HostError::InvalidInput("attachment image is not valid base64".to_string()))?;
    if decoded.len() > MAX_ATTACHMENT_IMAGE_BYTES {
        return Err(HostError::InvalidInput(
            "attachment image is too large".to_string(),
        ));
    }
    Ok((Some(encoded.clone()), Some(mime)))
}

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
        let (image_base64, mime_type) = normalize_attachment_image(item)?;
        let entry = PromptAttachment {
            path: normalized,
            kind: item.kind,
            image_base64,
            mime_type,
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
                PromptAttachmentKind::File if item.image_base64.is_some() => "image",
                PromptAttachmentKind::File => "file",
                PromptAttachmentKind::Dir => "dir",
            };
            format!("- [{label}] {}", item.path)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn steer_attachments(attachments: Vec<PromptAttachment>) -> Vec<PromptAttachment> {
    attachments
        .into_iter()
        .filter_map(|mut item| {
            if item.image_base64.is_none() {
                return Some(item);
            }
            item.image_base64 = None;
            item.mime_type = None;
            std::path::Path::new(&item.path)
                .is_absolute()
                .then_some(item)
        })
        .collect()
}

pub fn attachment_images(attachments: &[PromptAttachment]) -> Vec<meerai_agents::PromptImage> {
    attachments
        .iter()
        .filter_map(|item| {
            let (encoded, mime) = (item.image_base64.as_ref()?, item.mime_type.as_ref()?);
            Some(meerai_agents::PromptImage {
                mime_type: mime.clone(),
                image_base64: encoded.clone(),
                name: Some(item.path.clone()),
            })
        })
        .collect()
}

fn has_mention_token(text: &str, path: &str) -> bool {
    let target = path.replace('\\', "/");
    let target = target.trim_end_matches('/');
    text.split_whitespace().any(|token| {
        let Some(mention) = token.strip_prefix('@') else {
            return false;
        };
        let mention = mention.replace('\\', "/");
        let mention = mention.trim_end_matches('/');
        if mention.is_empty() {
            return false;
        }
        if mention == target {
            return true;
        }
        mention.contains('/') && target.ends_with(&format!("/{mention}"))
    })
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
        self.submit_command_with_source(
            session_id,
            final_prompt,
            attachment_images(&normalized),
            Some(final_display),
            source,
        )
    }

    pub fn submit_command_with_images(
        &self,
        session_id: &SessionId,
        prompt: String,
        images: Vec<meerai_agents::PromptImage>,
        source: Option<PromptSourceKind>,
    ) -> Result<(), HostError> {
        self.submit_command_with_source(session_id, prompt, images, None, source)
    }

    pub fn submit_prompt_with_source(
        &self,
        session_id: &SessionId,
        prompt: String,
        display: Option<String>,
        source: Option<PromptSourceKind>,
    ) -> Result<(), HostError> {
        self.submit_command_with_source(session_id, prompt, Vec::new(), display, source)
    }

    fn submit_command_with_source(
        &self,
        session_id: &SessionId,
        raw_prompt: String,
        images: Vec<meerai_agents::PromptImage>,
        display: Option<String>,
        source: Option<PromptSourceKind>,
    ) -> Result<(), HostError> {
        let prompt = raw_prompt.trim().to_string();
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

        let command = if images.is_empty() {
            AgentCommand::SubmitPrompt(prompt)
        } else {
            AgentCommand::SubmitPromptWithImages { prompt, images }
        };
        cmd_tx.send(command).map_err(|_| HostError::WorkerClosed)
    }
    pub fn steer_prompt_with_attachments(
        &self,
        session_id: &SessionId,
        prompt: String,
        display: Option<String>,
        attachments: Vec<PromptAttachment>,
    ) -> Result<(), HostError> {
        let normalized = steer_attachments(normalize_prompt_attachments(&attachments)?);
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
            record.last_est_cost_usd = None;
            record.metrics = TurnMetricsSnapshot::default();
            record.turn_activity = None;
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
