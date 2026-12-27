use super::*;

impl Session {
    pub fn turns_from(&self, turn_id: &TurnId) -> Result<Vec<TurnId>> {
        let events = self.events();
        let shadowed = shadowed_ranges(&events);
        let mut live_turns = Vec::new();
        for logged in &events {
            if shadowed.iter().any(|range| range.contains(logged.seq)) {
                continue;
            }
            if let SessionEvent::TurnStarted { turn_id: id, .. } = &logged.event
                && !live_turns.contains(id)
            {
                live_turns.push(id.clone());
            }
        }
        let pos = live_turns
            .iter()
            .position(|id| id == turn_id)
            .ok_or_else(|| anyhow::anyhow!("unknown turn: {turn_id}"))?;
        Ok(live_turns.split_off(pos))
    }

    pub async fn rewind(
        &self,
        turn_id: &TurnId,
        scope: RewindScope,
        restored: Vec<PathBuf>,
    ) -> Result<()> {
        let guard = self.lock_writes().await;
        let events = self.events();
        let start = turn_start(&events, turn_id)
            .ok_or_else(|| anyhow::anyhow!("unknown turn: {turn_id}"))?;
        let close_conversation = matches!(scope, RewindScope::Both | RewindScope::Conversation);
        let closing: Vec<SessionEvent> = if close_conversation {
            open_turns(&events)
                .into_iter()
                .map(|open| SessionEvent::TurnEnded {
                    turn_id: open,
                    reason: TurnEndReason::Aborted {
                        cause: AbortCause::User,
                    },
                })
                .collect()
        } else {
            Vec::new()
        };
        let replaced = close_conversation.then(|| SeqRange {
            start,
            end_inclusive: Seq(
                events.last().map_or(start.0, |logged| logged.seq.0) + closing.len() as u64
            ),
        });
        // One batch: the closing turns and the rewind marker land together or not at all.
        self.append_batch_locked(
            guard,
            &closing,
            Some(SessionEvent::RewindApplied {
                turn_id: turn_id.clone(),
                scope,
                restored,
                replaced,
            }),
        )
        .await
    }
    /// Clears the conversation for the next request without deleting any event.
    ///
    /// The shadow range covers the live events after the newest `SystemMessage`, so the current
    /// system prompt survives the reset; hiding it would leave the next request with no
    /// instructions at all. A reset never deletes events, so it stays reversible on disk.
    pub async fn reset_conversation(&self) -> Result<()> {
        let guard = self.lock_writes().await;
        let events = self.events();
        let Some(last_seq) = events.last().map(|logged| logged.seq.0) else {
            return Ok(());
        };
        let shadowed = shadowed_ranges(&events);
        let is_live = |seq: Seq| !shadowed.iter().any(|range| range.contains(seq));
        let prompt_seq = events
            .iter()
            .rev()
            .find(|logged| {
                is_live(logged.seq) && matches!(logged.event, SessionEvent::SystemMessage { .. })
            })
            .map(|logged| logged.seq);
        let start = match prompt_seq {
            Some(seq) => seq.0 + 1,
            None => events.first().map_or(0, |logged| logged.seq.0),
        };
        let closing: Vec<SessionEvent> = open_turns(&events)
            .into_iter()
            .map(|open| SessionEvent::TurnEnded {
                turn_id: open,
                reason: TurnEndReason::Aborted {
                    cause: AbortCause::User,
                },
            })
            .collect();
        let has_live_content = events.iter().any(|logged| {
            logged.seq.0 >= start
                && is_live(logged.seq)
                && !matches!(logged.event, SessionEvent::ConversationReset { .. })
        });
        if closing.is_empty() && !has_live_content {
            return Ok(());
        }
        let end_inclusive = last_seq + closing.len() as u64;
        if end_inclusive < start {
            return Ok(());
        }
        let replaced = SeqRange {
            start: Seq(start),
            end_inclusive: Seq(end_inclusive),
        };
        self.append_batch_locked(
            guard,
            &closing,
            Some(SessionEvent::ConversationReset { replaced }),
        )
        .await
    }

    pub async fn heal_dangling_tool_calls(&self) -> Result<()> {
        let guard = self.lock_writes().await;
        let events = self.events();
        let shadowed = shadowed_ranges(&events);
        let mut pending: Vec<CallId> = Vec::new();
        for logged in &events {
            if shadowed.iter().any(|range| range.contains(logged.seq)) {
                continue;
            }
            match &logged.event {
                SessionEvent::AssistantMessage { tool_calls, .. } => {
                    pending = tool_calls
                        .iter()
                        .map(|call| CallId::from(call.id.as_str()))
                        .collect();
                }
                SessionEvent::ToolResult { call_id, .. } => {
                    pending.retain(|id| id != call_id);
                }
                _ => {}
            }
        }
        if pending.is_empty() {
            return Ok(());
        }
        let synthetic: Vec<SessionEvent> = pending
            .into_iter()
            .map(|call_id| SessionEvent::ToolResult {
                call_id,
                output: ToolObservation::error(TOOL_INTERRUPTED),
            })
            .collect();
        self.append_batch_locked(guard, &synthetic, None).await
    }
}
