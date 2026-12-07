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

    #[tokio::test]
    async fn reset_on_empty_and_system_only_sessions_does_not_shadow_future_turns() {
        let empty = memory_session().await;
        empty.reset_conversation().await.unwrap();
        assert!(empty.events().is_empty());

        let system_only = memory_session().await;
        system_only.append(system()).await.unwrap();
        system_only.reset_conversation().await.unwrap();
        one_turn(&system_only, "after-empty-reset").await;

        let texts = texts(&system_only);
        assert!(
            texts.iter().any(|t| t.contains("after-empty-reset")),
            "reset before any user turn must not shadow a future turn: {texts:?}"
        );
    }

    #[tokio::test]
    async fn repeated_reset_is_idempotent_and_does_not_shadow_next_turn() {
        let session = memory_session().await;
        session.append(system()).await.unwrap();
        one_turn(&session, "first").await;
        session.reset_conversation().await.unwrap();
        let after_first = session.events().len();
        session.reset_conversation().await.unwrap();
        assert_eq!(session.events().len(), after_first);

        one_turn(&session, "third").await;
        let texts = texts(&session);
        assert!(
            texts.iter().any(|t| t.contains("third")),
            "turn after repeated reset must remain live: {texts:?}"
        );
    }

    #[tokio::test]
    async fn turns_from_returns_live_turns_from_target_and_rejects_shadowed() {
        let session = memory_session().await;
        session.append(system()).await.unwrap();

        let t1 = TurnId::new();
        let t2 = TurnId::new();
        let t3 = TurnId::new();
        for (turn, msg) in [(&t1, "one"), (&t2, "two"), (&t3, "three")] {
            session
                .append(SessionEvent::TurnStarted {
                    turn_id: turn.clone(),
                    trigger: TurnTrigger::UserPrompt,
                })
                .await
                .unwrap();
            session.append(user(msg)).await.unwrap();
            session
                .append(SessionEvent::TurnEnded {
                    turn_id: turn.clone(),
                    reason: crate::event::TurnEndReason::Completed,
                })
                .await
                .unwrap();
        }

        assert_eq!(
            session.turns_from(&t1).unwrap(),
            vec![t1.clone(), t2.clone(), t3.clone()]
        );
        assert_eq!(
            session.turns_from(&t2).unwrap(),
            vec![t2.clone(), t3.clone()]
        );

        session
            .rewind(&t2, RewindScope::Conversation, Vec::new())
            .await
            .unwrap();
        assert_eq!(session.turns_from(&t1).unwrap(), vec![t1]);
        assert!(session.turns_from(&t2).is_err());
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
