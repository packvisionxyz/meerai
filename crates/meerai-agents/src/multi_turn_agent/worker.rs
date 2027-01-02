use super::*;

use super::tools::LOOP_RESUME_BUSY;

struct QueuedPrompt {
    text: String,
    images: Vec<PromptImage>,
    model: Option<String>,
    is_auto_continuation: bool,
}

impl MultiTurnAgent {
    pub(super) async fn drain_inbox(
        &mut self,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
    ) -> bool {
        let Some(receiver) = inbox else {
            return false;
        };

        while let Ok(command) = receiver.try_recv() {
            match command {
                AgentCommand::Cancel | AgentCommand::Quit => return true,
                AgentCommand::Steer(_)
                | AgentCommand::SetPermissionMode(_)
                | AgentCommand::UpdatePolicy { .. }
                | AgentCommand::SetBudget { .. }
                | AgentCommand::Compact { .. }
                | AgentCommand::SetProjectionOverrides { .. }
                | AgentCommand::SetTurnPinned { .. }
                | AgentCommand::InspectContext
                | AgentCommand::ApplyAgent { .. }
                | AgentCommand::ApplySkill { .. }
                | AgentCommand::SetSampling { .. }
                | AgentCommand::Reload { .. }
                | AgentCommand::ResumeLoop => {
                    self.handle_live_command(command, event_tx).await;
                }
                AgentCommand::SetHooks(entries) => {
                    self.set_hooks(Arc::new(HookEngine::new(entries)));
                }
                AgentCommand::Approve { .. }
                | AgentCommand::AnswerQuestion { .. }
                | AgentCommand::Rewind { .. }
                | AgentCommand::SubmitPrompt(_)
                | AgentCommand::SubmitPromptWithImages { .. }
                | AgentCommand::SetModel { .. }
                | AgentCommand::SetPlanUsage { .. }
                | AgentCommand::SpawnSubagent { .. }
                | AgentCommand::CancelSubagent { .. }
                | AgentCommand::Reset => {}
            }
        }

        false
    }
}

pub fn spawn_worker(
    mut agent: MultiTurnAgent,
) -> (
    mpsc::UnboundedSender<AgentCommand>,
    mpsc::UnboundedReceiver<AgentEvent>,
) {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let (event_tx, event_rx) = mpsc::unbounded_channel();

    tokio::spawn(async move {
        let mut queued: VecDeque<QueuedPrompt> = VecDeque::new();
        let mut pending_spawns: VecDeque<AgentCommand> = VecDeque::new();
        let mut deferred: VecDeque<AgentCommand> = VecDeque::new();

        agent.start_session(&event_tx).await;

        'worker: loop {
            let cmd = match deferred.pop_front() {
                Some(cmd) => cmd,
                None => match cmd_rx.recv().await {
                    Some(cmd) => cmd,
                    None => break,
                },
            };
            match cmd {
                cmd @ (AgentCommand::SubmitPrompt(_)
                | AgentCommand::SubmitPromptWithImages { .. }
                | AgentCommand::Steer(_)
                | AgentCommand::ResumeLoop) => {
                    let initial = match cmd {
                        AgentCommand::SubmitPrompt(prompt) | AgentCommand::Steer(prompt) => {
                            QueuedPrompt {
                                text: prompt,
                                images: Vec::new(),
                                model: None,
                                is_auto_continuation: false,
                            }
                        }
                        AgentCommand::SubmitPromptWithImages { prompt, images } => QueuedPrompt {
                            text: prompt,
                            images,
                            model: None,
                            is_auto_continuation: false,
                        },
                        AgentCommand::ResumeLoop => {
                            let planned = agent
                                .loop_handle()
                                .ok_or(meerai_skills::LoopExhausted::Inactive)
                                .and_then(|handle| meerai_skills::resume_turn(&mut handle.lock()));
                            match planned {
                                Ok((turn, prompt)) => {
                                    agent.emit_loop_updated(&event_tx).await;
                                    let _ = event_tx.send(AgentEvent::LoopContinued {
                                        turn,
                                        max_turns: meerai_skills::MAX_LOOP_TURNS,
                                    });
                                    QueuedPrompt {
                                        text: prompt,
                                        images: Vec::new(),
                                        model: None,
                                        is_auto_continuation: false,
                                    }
                                }
                                Err(reason) => {
                                    let _ = event_tx.send(AgentEvent::Error {
                                        code: ErrorCode::Internal,
                                        message: reason.message().to_string(),
                                    });
                                    continue;
                                }
                            }
                        }
                        _ => unreachable!(),
                    };
                    queued.push_back(initial);
                    let mut recovery_attempts = 0usize;
                    let mut prompt_started = Instant::now();

                    while let Some(QueuedPrompt {
                        text: prompt,
                        images,
                        model: turn_model,
                        is_auto_continuation,
                    }) = queued.pop_front()
                    {
                        let max_turn_secs = agent.max_turn_secs();
                        if !is_auto_continuation {
                            recovery_attempts = 0;
                            prompt_started = Instant::now();
                        } else if turn_deadline_exceeded(
                            prompt_started,
                            max_turn_secs,
                            Instant::now(),
                        ) {
                            continue;
                        }
                        let harnessed = agent.harness.is_some();
                        let auto_recovery = agent.auto_recovery();
                        let cancel = CancellationToken::new();
                        let mut pending_quit = false;
                        let mut pending_reset = false;
                        let mut pending_model: Option<String> = None;
                        let mut pending_model_provider: Option<String> = None;
                        let mut pending_model_window: Option<u64> = None;
                        let mut pending_effort_levels: Option<Vec<EffortLevel>> = None;
                        let mut pending_plan_usage: Option<bool> = None;
                        let mut recovery: Option<QueuedPrompt> = None;
                        let mut turn_ok = false;
                        let mut budget_ended = false;
                        let recovery_model = agent
                            .harness
                            .as_ref()
                            .and_then(|harness| harness.config.recovery_model.clone());
                        let previous_model = turn_model.as_ref().map(|_| agent.model().to_string());
                        if let Some(model) = &turn_model {
                            agent.set_model(model.clone());
                        }
                        let (inbox_tx, mut inbox_rx) = mpsc::unbounded_channel();

                        {
                            let mut turn_fut = std::pin::pin!(agent.run_turn(
                                &prompt,
                                images,
                                &event_tx,
                                cancel.clone(),
                                Some(&mut inbox_rx),
                            ));

                            loop {
                                tokio::select! {
                                                    res = &mut turn_fut => {
                                                        let (turn_id, outcome) = res;
                                                        match outcome {
                                                            Ok((_, reason)) => {
                                                                turn_ok = matches!(
                                                                    reason,
                                                                    TurnEndReason::Completed
                                                                        | TurnEndReason::MaxTokens
                                                                );
                                                            }
                                                            Err(err) => {
                                                                budget_ended = err.stop_kind
                                                                    == TurnStopKind::StepLimit;
                                                                let message = err.message();
                                                                let recoverable = match err.code {
                                                                    ErrorCode::Provider => err.retryable,
                                                                    ErrorCode::LoopDetected => true,
                                                                    _ => false,
                                                                };
                                                                let deadline_exceeded =
                                                                    turn_deadline_exceeded(
                                                                        prompt_started,
                                                                        max_turn_secs,
                                                                        Instant::now(),
                                                                    );
                                                                let will_recover = recoverable
                                                                    && auto_recovery
                                                                    && recovery_attempts < MAX_RECOVERY_ATTEMPTS
                                                                    && !deadline_exceeded
                                                                    && !pending_quit
                                                                    && !pending_reset;
                                                                if will_recover {
                                                                    let _ = event_tx.send(
                                                                        AgentEvent::RecoveryStarted {
                                                                            attempt: recovery_attempts + 1,
                                                                        },
                                                                    );
                                                                }
                                                                let _ = event_tx.send(AgentEvent::Error {
                                                                    code: err.code,
                                                                    message: message.clone(),
                                                                });
                                                                let _ = event_tx.send(AgentEvent::TurnCompleted {
                                                                    turn_id,
                                                                    reason: TurnEndReason::Failed { error: message.clone() },
                                                                });
                                                                if will_recover {
                                                                    recovery_attempts += 1;
                                                                    recovery = Some(QueuedPrompt {
                                                                        text: recovery_prompt(&message),
                                                                        images: Vec::new(),
                                                                        model: recovery_model.clone(),
                                                                        is_auto_continuation: true,
                                                                    });
                                                                }
                                                            }
                                                        }
                                                        break;
                                                    }
                                                    maybe_cmd = cmd_rx.recv() => {
                                                        match maybe_cmd {
                                                            Some(AgentCommand::Cancel) => cancel.cancel(),
                                                            Some(AgentCommand::ResumeLoop) => {
                                                                let _ = event_tx.send(AgentEvent::Error {
                                                                    code: ErrorCode::Internal,
                                                                    message: LOOP_RESUME_BUSY.to_string(),
                                                                });
                                                            }
                                                            Some(AgentCommand::Quit) | None => {
                                                                cancel.cancel();
                                                                pending_quit = true;
                                                            }
                                                            Some(AgentCommand::Reset) => {
                                                                cancel.cancel();
                                                                pending_reset = true;
                                                            }
                                                            Some(AgentCommand::SetModel {
                                                                model,
                                                                provider,
                                                                context_window_tokens,
                                                                effort_levels,
                                                            }) => {
                                                                pending_model = Some(model);
                                                                pending_model_provider = provider;
                                                                pending_model_window = context_window_tokens;
                                                                pending_effort_levels = effort_levels;
                                                            }
                                                            Some(AgentCommand::SetPlanUsage { plan_usage }) => {
                                                                pending_plan_usage = Some(plan_usage);
                                                            }
                                                            Some(AgentCommand::SubmitPrompt(prompt)) => {
                                                                queued.push_back(QueuedPrompt {
                                                                    text: prompt,
                                                                    images: Vec::new(),
                                                                    model: None,
                                                                    is_auto_continuation: false,
                                                                });
                                                            }
                                                            Some(AgentCommand::SubmitPromptWithImages { prompt, images }) => {
                                                                queued.push_back(QueuedPrompt {
                                                                    text: prompt,
                                                                    images,
                                                                    model: None,
                                                                    is_auto_continuation: false,
                                                                });
                                                            }
                                                            Some(AgentCommand::Steer(text)) if !harnessed => {
                                                                queued.push_back(QueuedPrompt {
                                                                    text,
                                                                    images: Vec::new(),
                                                                    model: None,
                                                                    is_auto_continuation: false,
                                                                });
                                                            }
                                                            Some(command @ AgentCommand::Rewind { .. }) => {
                                                                deferred.push_back(command);
                                                            }
                                                            Some(
                                                                command @ (AgentCommand::SpawnSubagent { .. }
                                                                | AgentCommand::CancelSubagent { .. }),
                                                            ) => {
                                                                pending_spawns.push_back(command);
                                                            }
                                                            Some(
                                                                command @ (AgentCommand::Steer(_)
                                                                | AgentCommand::Approve { .. }
                                                                | AgentCommand::AnswerQuestion { .. }
                                                                | AgentCommand::SetPermissionMode(_)
                                                                | AgentCommand::UpdatePolicy { .. }
                                                                | AgentCommand::SetBudget { .. }
                                                                | AgentCommand::Compact { .. }
                                                                | AgentCommand::SetProjectionOverrides { .. }
                                | AgentCommand::SetTurnPinned { .. }
                                                                | AgentCommand::InspectContext
                                                                | AgentCommand::ApplyAgent { .. }
                                                                | AgentCommand::ApplySkill { .. }
                                                                | AgentCommand::SetSampling { .. }
                                                                | AgentCommand::Reload { .. }
                                                                | AgentCommand::SetHooks(_)),
                                                            ) => {
                                                                let _ = inbox_tx.send(command);
                                                            }
                                                        }
                                                    }
                                                }
                            }
                        }

                        let _ = agent.drain_inbox(&event_tx, Some(&mut inbox_rx)).await;

                        while let Ok(command) = cmd_rx.try_recv() {
                            match command {
                                AgentCommand::SetModel {
                                    model,
                                    provider,
                                    context_window_tokens,
                                    effort_levels,
                                } => {
                                    pending_model = Some(model);
                                    pending_model_provider = provider;
                                    pending_model_window = context_window_tokens;
                                    pending_effort_levels = effort_levels;
                                }
                                AgentCommand::Cancel => {
                                    cancel.cancel();
                                    queued.clear();
                                }
                                other => deferred.push_back(other),
                            }
                        }

                        if let Some(previous) = previous_model {
                            agent.set_model(previous);
                        }
                        if let Some(model) = pending_model {
                            agent.set_model(model);
                            if let Some(provider) = pending_model_provider.take() {
                                agent.set_provider(provider);
                            }
                            if let Some(tokens) = pending_model_window {
                                agent.set_context_window_tokens(tokens);
                            }
                            agent.set_effort_levels(pending_effort_levels.take());
                            agent.persist_model().await;
                        }
                        if let Some(plan_usage) = pending_plan_usage.take() {
                            agent.set_plan_usage(plan_usage);
                        }
                        if pending_reset {
                            queued.clear();
                            agent.end_session(&event_tx).await;
                            if let Err(err) = agent.reset_conversation().await {
                                let _ = event_tx.send(AgentEvent::Error {
                                    code: ErrorCode::Internal,
                                    message: format!("reset failed: {err:#}"),
                                });
                            }
                            agent.start_session(&event_tx).await;
                        }
                        let had_recovery = recovery.is_some();
                        if !pending_quit
                            && !pending_reset
                            && let Some(recovery) = recovery.take()
                        {
                            queued.push_front(recovery);
                        }
                        if !pending_quit
                            && !pending_reset
                            && !cancel.is_cancelled()
                            && !had_recovery
                            && agent.loop_auto_continue()
                            && !turn_deadline_exceeded(
                                prompt_started,
                                max_turn_secs,
                                Instant::now(),
                            )
                            && let Some(state) = agent.loop_handle()
                        {
                            let planned = {
                                let mut state = state.lock();
                                let outcome = if budget_ended {
                                    meerai_skills::TurnEndOutcome::BudgetEnded
                                } else if turn_ok {
                                    meerai_skills::TurnEndOutcome::Completed
                                } else {
                                    meerai_skills::TurnEndOutcome::Failed
                                };
                                meerai_skills::follow_up_turn(&mut state, outcome)
                            };
                            if let Some((turn, prompt)) = planned {
                                agent.emit_loop_updated(&event_tx).await;
                                let _ = event_tx.send(AgentEvent::LoopContinued {
                                    turn,
                                    max_turns: meerai_skills::MAX_LOOP_TURNS,
                                });
                                queued.push_front(QueuedPrompt {
                                    text: prompt,
                                    images: Vec::new(),
                                    model: None,
                                    is_auto_continuation: true,
                                });
                            }
                        }
                        if pending_quit {
                            break 'worker;
                        }
                    }

                    for command in pending_spawns.drain(..) {
                        match command {
                            AgentCommand::SpawnSubagent { spec } => {
                                agent
                                    .spawn_manual_subagent(
                                        spec,
                                        &event_tx,
                                        &mut cmd_rx,
                                        &mut deferred,
                                    )
                                    .await;
                            }
                            AgentCommand::CancelSubagent { item_id } => {
                                agent.cancel_subagent(&item_id);
                            }
                            _ => {}
                        }
                    }
                }
                AgentCommand::SetModel {
                    model,
                    provider,
                    context_window_tokens,
                    effort_levels,
                } => {
                    agent.set_model(model);
                    if let Some(provider) = provider {
                        agent.set_provider(provider);
                    }
                    if let Some(tokens) = context_window_tokens {
                        agent.set_context_window_tokens(tokens);
                    }
                    agent.set_effort_levels(effort_levels);
                    agent.persist_model().await;
                }
                AgentCommand::SetPlanUsage { plan_usage } => {
                    agent.set_plan_usage(plan_usage);
                }
                cmd @ (AgentCommand::SetPermissionMode(_) | AgentCommand::UpdatePolicy { .. }) => {
                    agent.handle_live_command(cmd, &event_tx).await;
                }
                AgentCommand::SetBudget {
                    max_session_tokens,
                    max_cost_usd,
                } => {
                    agent
                        .handle_live_command(
                            AgentCommand::SetBudget {
                                max_session_tokens,
                                max_cost_usd,
                            },
                            &event_tx,
                        )
                        .await;
                }
                AgentCommand::Compact {
                    focus,
                    from_turn_id,
                } => {
                    let cancel = CancellationToken::new();
                    let _ = agent
                        .run_compaction(
                            CompactionTrigger::Manual,
                            &event_tx,
                            &cancel,
                            None,
                            focus,
                            from_turn_id,
                        )
                        .await;
                }
                AgentCommand::ApplyAgent {
                    name,
                    instructions,
                    model,
                    context_window_tokens,
                    effort_levels,
                } => {
                    agent
                        .apply_agent_instructions(
                            &name,
                            &instructions,
                            model,
                            context_window_tokens,
                            effort_levels,
                            &event_tx,
                        )
                        .await;
                }
                AgentCommand::ApplySkill { name, instructions } => {
                    agent
                        .apply_skill_instructions(&name, &instructions, &event_tx)
                        .await;
                }
                AgentCommand::Reload {
                    rules,
                    context,
                    effort_levels,
                    system_prompt,
                } => agent.reload_config(rules, context, effort_levels, system_prompt),
                AgentCommand::SetHooks(entries) => {
                    agent.set_hooks(Arc::new(HookEngine::new(entries)));
                }
                AgentCommand::Rewind { turn_id, scope } => {
                    let outcome = agent.rewind(&turn_id, scope).await;
                    let (restored, error) = match outcome {
                        Ok(restored) => (restored, None),
                        Err(err) => (Vec::new(), Some(format!("{err:#}"))),
                    };
                    let _ = event_tx.send(AgentEvent::RewindCompleted {
                        turn_id,
                        scope,
                        restored,
                        error,
                    });
                }
                AgentCommand::Reset => {
                    agent.end_session(&event_tx).await;
                    if let Err(err) = agent.reset_conversation().await {
                        let _ = event_tx.send(AgentEvent::Error {
                            code: ErrorCode::Internal,
                            message: format!("reset failed: {err:#}"),
                        });
                    }
                    agent.start_session(&event_tx).await;
                }
                AgentCommand::InspectContext => agent.emit_context_updated(&event_tx),
                AgentCommand::SetTurnPinned { turn_id, pinned } => {
                    agent.set_turn_pinned(turn_id, pinned, &event_tx).await;
                }
                AgentCommand::SetProjectionOverrides {
                    verbatim_window_turns,
                    reasoning_pruning,
                    clear_old_tool_results,
                    pin_turns,
                } => {
                    agent
                        .apply_projection_overrides(
                            verbatim_window_turns,
                            reasoning_pruning,
                            clear_old_tool_results,
                            pin_turns,
                            &event_tx,
                        )
                        .await;
                }
                AgentCommand::SpawnSubagent { spec } => {
                    agent
                        .spawn_manual_subagent(spec, &event_tx, &mut cmd_rx, &mut deferred)
                        .await;
                }
                AgentCommand::CancelSubagent { item_id } => agent.cancel_subagent(&item_id),
                AgentCommand::SetSampling {
                    effort,
                    temperature,
                } => {
                    agent.set_sampling_and_emit(effort, temperature, &event_tx);
                }
                AgentCommand::Cancel => {}
                AgentCommand::Approve { .. } => {}
                AgentCommand::AnswerQuestion { .. } => {}
                AgentCommand::Quit => break,
            }
        }

        agent.end_session(&event_tx).await;
    });

    (cmd_tx, event_rx)
}

fn recovery_prompt(message: &str) -> String {
    meerai_core::prompt::recovery_prompt(message)
}
