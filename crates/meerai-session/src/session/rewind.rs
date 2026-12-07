use super::*;

impl Session {
    pub async fn rewind(
        &self,
        turn_id: &TurnId,
        scope: RewindScope,
        restored: Vec<PathBuf>,
    ) -> Result<()> {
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
        self.append_batch(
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
        let events = self.events();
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
        let last_live = events
            .iter()
            .rev()
            .find(|logged| is_live(logged.seq))
            .map(|logged| logged.seq.0);
        let base = last_live.unwrap_or(start.saturating_sub(1));
        let end_inclusive = base + closing.len() as u64;
        if end_inclusive < start {
            self.append(SessionEvent::ConversationReset {
                replaced: SeqRange {
                    start: Seq(start),
                    end_inclusive: Seq(start),
                },
            })
            .await?;
            return Ok(());
        }
        let replaced = SeqRange {
            start: Seq(start),
            end_inclusive: Seq(end_inclusive),
        };
        self.append_batch(&closing, Some(SessionEvent::ConversationReset { replaced }))
            .await
    }

    pub async fn heal_dangling_tool_calls(&self) -> Result<()> {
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
        for call_id in pending {
            self.append(SessionEvent::ToolResult {
                call_id,
                output: ToolObservation::error(TOOL_INTERRUPTED),
            })
            .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod reset_tests {
    use crate::event::{ContentBlock, InputSource, PromptSection, SessionEvent, TurnTrigger};
    use crate::ids::TurnId;
    use crate::projection::derive_messages;
    use crate::session::*;

    async fn memory_session() -> Session {
        Session::memory(SessionId::new(), std::path::PathBuf::from("/tmp"))
    }

    fn system() -> SessionEvent {
        SessionEvent::SystemMessage {
            sections: vec![PromptSection {
                label: "section".to_string(),
                content: "you are meerai".to_string(),
            }],
            generation: 0,
        }
    }

    fn user(text: &str) -> SessionEvent {
        SessionEvent::UserMessage {
            source: InputSource::User,
            content: vec![ContentBlock::Text(text.to_string())],
        }
    }

    async fn one_turn(session: &Session, text: &str) {
        let turn = TurnId::new();
        session
            .append(SessionEvent::TurnStarted {
                turn_id: turn.clone(),
                trigger: TurnTrigger::UserPrompt,
            })
            .await
            .unwrap();
        session.append(user(text)).await.unwrap();
        session
            .append(SessionEvent::TurnEnded {
                turn_id: turn,
                reason: crate::event::TurnEndReason::Completed,
            })
            .await
            .unwrap();
    }

    fn texts(session: &Session) -> Vec<String> {
        derive_messages(&session.events(), &ProjectionPolicy::default())
            .iter()
            .filter_map(|m| m.content.first_text().map(str::to_owned))
            .collect()
    }

    #[tokio::test]
    async fn first_reset_drops_the_turns_after_the_system_prompt() {
        let session = memory_session().await;
        session.append(system()).await.unwrap();
        one_turn(&session, "first").await;
        session.reset_conversation().await.unwrap();

        let texts = texts(&session);
        assert!(
            !texts.iter().any(|t| t.contains("first")),
            "a single reset must drop the turn: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("you are meerai")),
            "the system prompt survives: {texts:?}"
        );
    }

    #[tokio::test]
    async fn second_reset_also_drops_the_turns_from_after_the_first_reset() {
        let session = memory_session().await;
        session.append(system()).await.unwrap();
        one_turn(&session, "first").await;
        session.reset_conversation().await.unwrap();
        one_turn(&session, "second").await;
        session.reset_conversation().await.unwrap();

        let texts = texts(&session);
        assert!(
            !texts.iter().any(|t| t.contains("second")),
            "the second reset must drop the turn made after the first reset: {texts:?}"
        );
        assert!(
            !texts.iter().any(|t| t.contains("first")),
            "the first reset content stays dropped: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("you are meerai")),
            "the system prompt survives every reset: {texts:?}"
        );
    }
}

#[cfg(test)]
mod sampling_persist_tests {
    use crate::session::*;

    fn config(root: &std::path::Path) -> SessionConfig {
        SessionConfig::with_root(root, "/tmp/project")
    }

    #[tokio::test]
    async fn sampling_survives_a_reopen() {
        let root = std::env::temp_dir().join(format!("meerai-sampling-{}", SessionId::new()));
        std::fs::create_dir_all(&root).unwrap();
        let cfg = config(&root);
        let id = SessionId::new();
        let cwd = std::path::PathBuf::from("/tmp/project");
        let session = Session::open_or_create(&cfg, id.clone(), cwd)
            .await
            .unwrap();
        session
            .set_sampling(Some("high".to_string()), Some(0.75))
            .await
            .unwrap();
        drop(session);

        let reopened = Session::open(&cfg, id, std::path::PathBuf::from("/tmp/project"))
            .await
            .unwrap();
        let meta = reopened.meta();
        assert_eq!(meta.effort.as_deref(), Some("high"));
        assert_eq!(meta.temperature, Some(0.75));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn changing_one_sampling_field_leaves_the_other_alone() {
        let session = Session::memory(SessionId::new(), std::path::PathBuf::from("/tmp"));
        session
            .set_sampling(Some("low".to_string()), Some(0.9))
            .await
            .unwrap();
        session
            .set_sampling(Some("max".to_string()), None)
            .await
            .unwrap();
        assert_eq!(session.meta().effort.as_deref(), Some("max"));
        assert_eq!(session.meta().temperature, Some(0.9));
        session.set_sampling(None, Some(0.1)).await.unwrap();
        assert_eq!(session.meta().effort.as_deref(), Some("max"));
        assert_eq!(session.meta().temperature, Some(0.1));
    }
}
