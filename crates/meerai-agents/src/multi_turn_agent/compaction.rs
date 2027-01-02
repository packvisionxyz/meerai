use super::tools::StepChannel;
use super::*;

fn message_text(message: &ChatMessage) -> String {
    message.content.texts().join("\n")
}

pub(super) fn estimate_context_tokens(messages: &[ChatMessage]) -> u64 {
    messages
        .iter()
        .map(|message| {
            let calls: u64 = message
                .content
                .tool_calls()
                .iter()
                .map(|call| estimate_tokens(&call.fn_arguments.to_string()))
                .sum();
            let results: u64 = message
                .content
                .tool_responses()
                .iter()
                .map(|response| estimate_tokens(&response.content))
                .sum();
            let images = message.content.binaries().len() as u64 * IMAGE_TOKEN_ESTIMATE;
            estimate_tokens(&message_text(message)) + calls + results + images
        })
        .sum()
}

pub(super) fn truncate_tokens(text: &str, max_tokens: u64) -> String {
    let limit = (max_tokens.saturating_mul(4)) as usize;
    if text.len() <= limit {
        return text.to_string();
    }

    let end = floor_char_boundary(text, limit);
    format!("{}\n... [truncated]", &text[..end])
}

fn role_label(role: &ChatRole) -> &'static str {
    match role {
        ChatRole::System => "system",
        ChatRole::User => "user",
        ChatRole::Assistant => "assistant",
        ChatRole::Tool => "tool",
    }
}

fn render_transcript(messages: &[ChatMessage], max_tokens: u64, total_budget: u64) -> String {
    let mut entries = Vec::with_capacity(messages.len());
    for message in messages {
        let mut entry = String::new();
        let label = role_label(&message.role);
        let text = message_text(message);
        if !text.is_empty() {
            entry.push_str(label);
            entry.push_str(": ");
            entry.push_str(&truncate_tokens(&text, max_tokens));
            entry.push('\n');
        }
        for call in message.content.tool_calls() {
            entry.push_str(&format!(
                "{label} tool_call {} {}\n",
                call.fn_name,
                truncate_tokens(&call.fn_arguments.to_string(), max_tokens)
            ));
        }
        for response in message.content.tool_responses() {
            entry.push_str(&format!(
                "{label} tool_result {}\n",
                truncate_tokens(&response.content, max_tokens)
            ));
        }
        if !entry.is_empty() {
            entries.push(entry);
        }
    }

    let mut total_tokens = 0u64;
    let mut kept_rev = Vec::new();
    let mut omitted = false;
    for entry in entries.into_iter().rev() {
        let tokens = estimate_tokens(&entry);
        if !kept_rev.is_empty() && total_tokens.saturating_add(tokens) > total_budget {
            omitted = true;
            break;
        }
        total_tokens = total_tokens.saturating_add(tokens);
        if tokens > total_budget {
            kept_rev.push(truncate_tokens(&entry, total_budget));
            omitted = true;
            break;
        }
        kept_rev.push(entry);
    }

    let mut out = String::new();
    if omitted {
        out.push_str("...[earlier messages omitted for compaction budget]\n");
    }
    for entry in kept_rev.into_iter().rev() {
        out.push_str(&entry);
    }
    out
}

impl MultiTurnAgent {
    pub(super) async fn run_compaction(
        &mut self,
        trigger: CompactionTrigger,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        clock: Option<TurnClock>,
        focus: Option<String>,
        from_turn_id: Option<TurnId>,
    ) -> Result<bool, TurnError> {
        let Some((events, verbatim_window_turns)) = self.harness.as_ref().map(|harness| {
            (
                harness.session.events(),
                harness.config.verbatim_window_turns,
            )
        }) else {
            return Ok(false);
        };

        if has_open_compaction(&events) {
            return Ok(false);
        }

        let compaction_id = CompactionId::new();
        self.log_event(
            event_tx,
            SessionEvent::CompactionStarted {
                compaction_id: compaction_id.clone(),
                trigger,
            },
        )
        .await;

        let pre_compact = self
            .run_hook(
                HookEvent::PreCompact,
                HookArgs {
                    turn_id: None,
                    ..HookArgs::default()
                },
                event_tx,
            )
            .await;
        if matches!(
            pre_compact.decision,
            crate::hooks::HookDecision::Deny | crate::hooks::HookDecision::Block
        ) {
            let reason = pre_compact
                .reason()
                .unwrap_or("blocked by hook")
                .to_string();
            self.log_event(
                event_tx,
                SessionEvent::CompactionEnded {
                    compaction_id,
                    result: CompactionResult::Skipped { reason },
                },
            )
            .await;
            self.run_hook(
                HookEvent::PostCompact,
                HookArgs {
                    turn_id: None,
                    ..HookArgs::default()
                },
                event_tx,
            )
            .await;
            return Ok(false);
        }

        let range = match &from_turn_id {
            Some(turn_id) => meerai_session::plan_compaction_boundary_from(&events, turn_id),
            None => plan_compaction_boundary(&events, verbatim_window_turns),
        };
        let Some(range) = range else {
            self.log_event(
                event_tx,
                SessionEvent::CompactionEnded {
                    compaction_id,
                    result: CompactionResult::Skipped {
                        reason: COMPACTION_EMPTY_SKIP.to_string(),
                    },
                },
            )
            .await;
            self.run_hook(
                HookEvent::PostCompact,
                HookArgs {
                    turn_id: None,
                    ..HookArgs::default()
                },
                event_tx,
            )
            .await;
            return Ok(false);
        };

        let end_index = events
            .iter()
            .position(|logged| logged.seq == range.end_inclusive)
            .map_or(events.len(), |index| index + 1);
        let projection_policy = self.projection_policy();
        let distinct_model = self
            .harness
            .as_ref()
            .is_some_and(|harness| harness.config.summarizer_model.is_some());
        let instruction = match focus.as_deref().map(str::trim) {
            Some(focus) if !focus.is_empty() => {
                format!("{SUMMARY_INSTRUCTION}\n\nFocus this summary on: {focus}")
            }
            _ => SUMMARY_INSTRUCTION.to_string(),
        };
        let request = if distinct_model || trigger == CompactionTrigger::ContextOverflow {
            let mut transcript_policy = projection_policy.clone();
            transcript_policy.clear_old_tool_results = false;
            let context_window = self
                .harness
                .as_ref()
                .map_or(100_000, |harness| harness.config.context_window_tokens);
            let transcript_budget = (context_window / 2).clamp(2_000, 32_000);
            let transcript = render_transcript(
                &derive_messages(&events[..end_index], &transcript_policy),
                SUMMARY_MESSAGE_TOKEN_LIMIT.min(transcript_budget),
                transcript_budget,
            );
            ChatRequest::new(vec![ChatMessage::user(transcript)]).with_system(instruction.clone())
        } else {
            let caching = self
                .harness
                .as_ref()
                .is_none_or(|harness| !harness.config.plan_usage && harness.config.prompt_caching);
            let mut messages = self.request_messages();
            if caching {
                super::turn::apply_rolling_cache_breakpoints(&mut messages);
            }
            messages.push(ChatMessage::user(instruction.clone()));
            let tools: Vec<Tool> = self
                .tools
                .iter()
                .flat_map(|tool| tool.definition())
                .map(|definition| definition.to_genai())
                .collect();
            let mut request = ChatRequest::new(messages);
            let system = self.effective_system_prompt();
            if !system.is_empty() {
                request = request.with_system(system);
            }
            if !tools.is_empty() {
                request = request.with_tools(tools);
            }
            request
        };
        let before = estimate_context_tokens(&self.request_messages());
        let trigger_label = match trigger {
            CompactionTrigger::Manual => "manual",
            CompactionTrigger::Pressure => "pressure",
            CompactionTrigger::ContextOverflow => "overflow",
        };
        self.enter_activity_phase(
            TurnPhase::Compacting,
            Some(trigger_label.to_string()),
            event_tx,
        );

        let mut budget_error: Option<TurnError> = None;
        let summary = match clock.and_then(|clock| clock.remaining().map(|left| (clock, left))) {
            Some((clock, remaining)) => {
                match tokio::time::timeout(remaining, self.summarize(request, cancel)).await {
                    Ok(result) => result,
                    Err(_) => {
                        let error = clock.wall_clock_error();
                        budget_error = Some(error);
                        Err(anyhow!("turn exceeded {}s", clock.limit_secs()))
                    }
                }
            }
            None => match clock {
                Some(clock) if clock.has_deadline() => {
                    let error = clock.wall_clock_error();
                    budget_error = Some(error);
                    Err(anyhow!("turn exceeded {}s", clock.limit_secs()))
                }
                _ => self.summarize(request, cancel).await,
            },
        };

        match summary {
            Ok((state_block, usage)) => {
                let auto_memory = self
                    .harness
                    .as_ref()
                    .is_some_and(|harness| harness.config.auto_memory);
                if auto_memory && let Some(capture) = &self.memory_capture {
                    capture.capture_summary(&state_block);
                }
                self.record_summary_usage(usage, event_tx).await;
                self.log_event(
                    event_tx,
                    SessionEvent::CompactionSummary {
                        compaction_id: compaction_id.clone(),
                        replaced: range,
                        summary: summary_message(&state_block),
                    },
                )
                .await;

                self.last_prompt_tokens = None;
                self.projection_cache = None;
                let after = estimate_context_tokens(&self.request_messages());
                let freed_tokens = before.saturating_sub(after);
                if trigger == CompactionTrigger::Pressure {
                    self.pressure_wasted = freed_tokens == 0;
                }
                let item_id = ItemId::new();
                let _ = event_tx.send(AgentEvent::ItemStarted {
                    item: SessionItem::Compaction {
                        id: item_id.clone(),
                        trigger,
                        freed_tokens: 0,
                    },
                });
                self.log_event(
                    event_tx,
                    SessionEvent::CompactionEnded {
                        compaction_id,
                        result: CompactionResult::Applied { freed_tokens },
                    },
                )
                .await;
                let _ = event_tx.send(AgentEvent::ItemCompleted {
                    item: SessionItem::Compaction {
                        id: item_id,
                        trigger,
                        freed_tokens,
                    },
                });
                self.run_hook(
                    HookEvent::PostCompact,
                    HookArgs {
                        turn_id: None,
                        ..HookArgs::default()
                    },
                    event_tx,
                )
                .await;
                self.emit_context_updated(event_tx);
                Ok(true)
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.log_event(
                    event_tx,
                    SessionEvent::CompactionEnded {
                        compaction_id,
                        result: CompactionResult::Failed {
                            error: message.clone(),
                        },
                    },
                )
                .await;
                self.run_hook(
                    HookEvent::PostCompact,
                    HookArgs {
                        turn_id: None,
                        ..HookArgs::default()
                    },
                    event_tx,
                )
                .await;
                if budget_error.is_none() {
                    self.log_event(
                        event_tx,
                        SessionEvent::Error {
                            code: ErrorCode::Internal,
                            message,
                            retryable: false,
                        },
                    )
                    .await;
                }
                match budget_error {
                    Some(error) => Err(error),
                    None => Ok(false),
                }
            }
        }
    }

    async fn summarize(
        &self,
        request: ChatRequest,
        cancel: &CancellationToken,
    ) -> Result<(String, Option<Usage>)> {
        let model = self
            .harness
            .as_ref()
            .and_then(|harness| harness.config.summarizer_model.clone())
            .or_else(|| {
                self.harness
                    .as_ref()
                    .and_then(|harness| {
                        harness
                            .config
                            .routing
                            .route(&meerai_common::settings::TaskType::Compact)
                    })
                    .map(|route| route.model_spec())
            })
            .unwrap_or_else(|| self.model.clone());
        let summary_provider = (model == self.model)
            .then_some(self.provider.as_deref())
            .flatten();
        let mut options = ChatOptions::default()
            .with_capture_content(true)
            .with_capture_usage(true)
            .with_stream_header_timeout(STREAM_HEADER_TIMEOUT)
            .with_stream_read_timeout(STREAM_READ_TIMEOUT)
            .with_extra_headers(session_headers(
                summary_provider,
                Some(&model),
                &self.session_id,
            ));
        let plan_usage = self
            .harness
            .as_ref()
            .is_some_and(|harness| harness.config.plan_usage);
        if !plan_usage
            && self
                .harness
                .as_ref()
                .is_none_or(|harness| harness.config.prompt_caching)
        {
            options = options.with_cache_control(CacheControl::Ephemeral);
        }
        let flex_mode = super::turn::flex_wire_mode(summary_provider, &model);
        let use_flex = !plan_usage
            && self
                .harness
                .as_ref()
                .is_some_and(|harness| harness.config.service_tier.is_flex())
            && flex_mode != super::turn::FlexWireMode::Unsupported;
        let _routing_permit = match self
            .harness
            .as_ref()
            .and_then(|harness| harness.routing.clone())
        {
            Some(coordinator) => {
                let provider = crate::routing::provider_of(&model);
                coordinator.acquire(&provider).await
            }
            None => None,
        };
        if use_flex {
            let flex_options = super::turn::apply_flex_options(options.clone(), flex_mode);
            match self
                .summarize_once(&model, request.clone(), &flex_options, cancel)
                .await
            {
                Ok(result) => return Ok(result),
                Err(error) if !cancel.is_cancelled() => {
                    let status = super::turn::provider_error_status(&error);
                    let message = format!("{error:#}");
                    if super::turn::is_flex_unsupported_error(status, &message)
                        || super::turn::is_transient_provider_error_with_status(status, &message)
                    {
                        return self.summarize_once(&model, request, &options, cancel).await;
                    }
                    return Err(error);
                }
                Err(error) => return Err(error),
            }
        }
        self.summarize_once(&model, request, &options, cancel).await
    }

    async fn summarize_once(
        &self,
        model: &str,
        request: ChatRequest,
        options: &ChatOptions,
        cancel: &CancellationToken,
    ) -> Result<(String, Option<Usage>)> {
        let streamer = self.streamer.clone();
        let mut stream = tokio::select! {
            _ = cancel.cancelled() => return Err(anyhow!("compaction cancelled")),
            result = streamer.stream_chat(self.provider.as_deref(), model, request, options) => result?,
        };

        let mut text = String::new();
        let mut end: Option<StreamEnd> = None;
        loop {
            tokio::select! {
                _ = cancel.cancelled() => return Err(anyhow!("compaction cancelled")),
                next_item = stream.next() => match next_item {
                    Some(Ok(ChatStreamEvent::Chunk(chunk))) => text.push_str(&chunk.content),
                    Some(Ok(ChatStreamEvent::End(stream_end))) => end = Some(stream_end),
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return Err(error),
                    None => break,
                }
            }
        }

        let usage = end
            .as_ref()
            .and_then(|end| end.captured_usage.clone())
            .map(Usage::from);

        if text.trim().is_empty()
            && let Some(end) = end
        {
            text = end.captured_first_text().unwrap_or_default().to_string();
        }
        if text.trim().is_empty() {
            return Err(anyhow!(COMPACTION_EMPTY_SUMMARY));
        }
        Ok((text, usage))
    }

    async fn record_summary_usage(
        &mut self,
        usage: Option<Usage>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) {
        let Some(usage) = usage else {
            return;
        };
        self.cumulative_usage.add(usage);
        let step_tokens = usage.total_tokens.unwrap_or(0).max(0) as u64;
        self.token_counter
            .used()
            .fetch_add(step_tokens, std::sync::atomic::Ordering::Relaxed);
        let step_cost_usd = self.estimated_cost(usage);
        let cumulative_cost_usd =
            super::accumulate_cost(&mut self.cumulative_cost_usd, step_cost_usd);
        self.note_routing_cost(step_cost_usd);
        self.record_usage_row(None, &usage, step_cost_usd).await;
        let _ = event_tx.send(AgentEvent::UsageUpdated {
            usage,
            cumulative: self.cumulative_usage,
            est_cost_usd: cumulative_cost_usd,
            tokens_per_sec: None,
        });
        self.log_event(
            event_tx,
            SessionEvent::UsageUpdated {
                usage,
                cumulative: self.cumulative_usage,
                tokens_per_sec: None,
            },
        )
        .await;
    }

    pub(super) fn over_high_watermark(&mut self) -> bool {
        let Some(threshold) = self.harness.as_ref().map(|harness| {
            harness
                .config
                .context_window_tokens
                .saturating_mul(u64::from(harness.config.high_watermark_pct))
                / 100
        }) else {
            return false;
        };
        let system_tokens = estimate_tokens(&self.effective_system_prompt());
        let messages = self.request_messages();
        let estimated =
            estimate_context_tokens(&messages) + system_tokens + self.tool_schema_tokens;
        estimated.max(self.last_prompt_tokens.unwrap_or(0)) > threshold
    }

    pub(super) async fn enforce_spend_cap(
        &mut self,
        turn_id: &TurnId,
        coordinator: &std::sync::Arc<crate::routing::RoutingCoordinator>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
        clock: &mut TurnClock,
    ) -> BudgetOutcome {
        let spent = coordinator.spent_usd();
        let cap = coordinator.cap().unwrap_or(0.0);
        let request_id = RequestId::new();
        let preview = ApprovalPreview {
            title: "Session spend cap reached".to_string(),
            detail: format!("session spent ${spent:.4} of the ${cap:.4} cap"),
        };
        let _ = event_tx.send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: request_id.clone(),
                turn_id: turn_id.clone(),
                kind: ApprovalKind::Spend,
                preview: preview.clone(),
                effect: None,
            },
        });
        self.log_event(
            event_tx,
            SessionEvent::ApprovalRequested {
                request_id: request_id.clone(),
                kind: ApprovalKind::Spend,
                preview,
            },
        )
        .await;

        self.enter_activity_phase(
            TurnPhase::WaitingApproval,
            Some("spend".to_string()),
            event_tx,
        );
        let outcome = self
            .await_decision(&request_id, event_tx, cancel, inbox, clock)
            .await;
        match outcome.decision {
            ApprovalDecision::Accept => {
                coordinator.set_cap(Some(spent + cap.max(1.0)));
                BudgetOutcome::Continue
            }
            ApprovalDecision::AcceptForSession => {
                coordinator.set_cap(None);
                BudgetOutcome::Continue
            }
            ApprovalDecision::Cancel => {
                cancel.cancel();
                BudgetOutcome::Cancelled
            }
            ApprovalDecision::Decline => BudgetOutcome::Declined {
                detail: SPEND_CAP_DECLINED.to_string(),
            },
            ApprovalDecision::DeclineWithReason(reason) => BudgetOutcome::Declined {
                detail: format!("{SPEND_CAP_DECLINED}: {reason}"),
            },
        }
    }

    pub(super) async fn enforce_token_budget(
        &mut self,
        turn_id: &TurnId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
        clock: &mut TurnClock,
    ) -> BudgetOutcome {
        let window = self
            .harness
            .as_ref()
            .map_or(0, |harness| harness.config.context_window_tokens);

        let shared_breach = match &self.token_counter {
            TokenBudgetCounter::SubagentShared {
                used,
                parent_cap: Some(cap),
            } if *cap > 0 => {
                let total = used.load(std::sync::atomic::Ordering::Relaxed);
                (total >= *cap).then_some((total, *cap))
            }
            _ => None,
        };
        if let Some((used, cap)) = shared_breach {
            let outcome = self
                .request_token_budget_decision(
                    turn_id,
                    used,
                    cap,
                    StepChannel {
                        event_tx,
                        cancel,
                        inbox,
                    },
                    clock,
                )
                .await;
            return match outcome {
                TokenBudgetDecision::Continue => {
                    if let TokenBudgetCounter::SubagentShared { parent_cap, .. } =
                        &mut self.token_counter
                    {
                        *parent_cap = Some(cap.saturating_add(window));
                    }
                    BudgetOutcome::Continue
                }
                TokenBudgetDecision::Unlimited => {
                    if let TokenBudgetCounter::SubagentShared { parent_cap, .. } =
                        &mut self.token_counter
                    {
                        *parent_cap = None;
                    }
                    BudgetOutcome::Continue
                }
                TokenBudgetDecision::Other(result) => result,
            };
        }

        let Some(cap) = self
            .harness
            .as_ref()
            .and_then(|harness| harness.config.max_session_tokens)
        else {
            return BudgetOutcome::Continue;
        };
        if cap == 0 {
            return BudgetOutcome::Continue;
        }

        let used = match &self.token_counter {
            TokenBudgetCounter::Local(shared) => self
                .cumulative_usage_tokens()
                .max(shared.load(std::sync::atomic::Ordering::Relaxed)),
            TokenBudgetCounter::SubagentShared { .. } => self.cumulative_usage_tokens(),
        };
        if used < cap {
            return BudgetOutcome::Continue;
        }

        match self
            .request_token_budget_decision(
                turn_id,
                used,
                cap,
                StepChannel {
                    event_tx,
                    cancel,
                    inbox,
                },
                clock,
            )
            .await
        {
            TokenBudgetDecision::Continue => {
                if let Some(harness) = &mut self.harness {
                    harness.config.max_session_tokens = Some(cap.saturating_add(window));
                }
                BudgetOutcome::Continue
            }
            TokenBudgetDecision::Unlimited => {
                if let Some(harness) = &mut self.harness {
                    harness.config.max_session_tokens = None;
                }
                BudgetOutcome::Continue
            }
            TokenBudgetDecision::Other(result) => result,
        }
    }

    async fn request_token_budget_decision(
        &mut self,
        turn_id: &TurnId,
        used: u64,
        cap: u64,
        channel: StepChannel<'_>,
        clock: &mut TurnClock,
    ) -> TokenBudgetDecision {
        let StepChannel {
            event_tx,
            cancel,
            inbox,
        } = channel;
        let request_id = RequestId::new();
        let preview = ApprovalPreview {
            title: "Session token budget reached".to_string(),
            detail: format!("session used {used} of {cap} tokens"),
        };
        let _ = event_tx.send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: request_id.clone(),
                turn_id: turn_id.clone(),
                kind: ApprovalKind::Spend,
                preview: preview.clone(),
                effect: None,
            },
        });
        self.log_event(
            event_tx,
            SessionEvent::ApprovalRequested {
                request_id: request_id.clone(),
                kind: ApprovalKind::Spend,
                preview,
            },
        )
        .await;

        self.enter_activity_phase(
            TurnPhase::WaitingApproval,
            Some("budget".to_string()),
            event_tx,
        );
        let outcome = self
            .await_decision(&request_id, event_tx, cancel, inbox, clock)
            .await;

        match outcome.decision {
            ApprovalDecision::Accept => TokenBudgetDecision::Continue,
            ApprovalDecision::AcceptForSession => TokenBudgetDecision::Unlimited,
            ApprovalDecision::Cancel => {
                cancel.cancel();
                TokenBudgetDecision::Other(BudgetOutcome::Cancelled)
            }
            ApprovalDecision::Decline => TokenBudgetDecision::Other(BudgetOutcome::Declined {
                detail: TOKEN_BUDGET_DECLINED.to_string(),
            }),
            ApprovalDecision::DeclineWithReason(reason) => {
                TokenBudgetDecision::Other(BudgetOutcome::Declined {
                    detail: format!("{TOKEN_BUDGET_DECLINED}: {reason}"),
                })
            }
        }
    }
}

enum TokenBudgetDecision {
    Continue,
    Unlimited,
    Other(BudgetOutcome),
}

const AUTO_TITLE_TIMEOUT: Duration = Duration::from_secs(15);
const AUTO_TITLE_PROMPT_MAX_CHARS: usize = 800;
const AUTO_TITLE_REPLY_MAX_CHARS: usize = 500;
const AUTO_TITLE_SYSTEM_PROMPT: &str = "Generate a concise 3 to 6 word title summarizing this conversation. Return only the title in plain text with no quotes, no markdown, no prefixes, and no trailing punctuation. Match the language of the user's request.";

fn truncate_chars(text: &str, max_chars: usize) -> &str {
    let trimmed = text.trim();
    match trimmed.char_indices().nth(max_chars) {
        Some((end, _)) => &trimmed[..end],
        None => trimmed,
    }
}

impl MultiTurnAgent {
    pub(super) fn spawn_auto_title(
        &self,
        prompt: &str,
        reply: &str,
        expected_title: Option<String>,
        event_tx: mpsc::UnboundedSender<AgentEvent>,
    ) {
        let Some(harness) = self.harness.as_ref() else {
            return;
        };
        if !harness.config.auto_title {
            return;
        }
        let prompt_excerpt = truncate_chars(prompt, AUTO_TITLE_PROMPT_MAX_CHARS);
        if prompt_excerpt.is_empty() {
            return;
        }
        let reply_excerpt = truncate_chars(reply, AUTO_TITLE_REPLY_MAX_CHARS);
        let user_content = if reply_excerpt.is_empty() {
            prompt_excerpt.to_string()
        } else {
            format!("{prompt_excerpt}\n\nAssistant reply:\n{reply_excerpt}")
        };
        let request = ChatRequest::from_system(AUTO_TITLE_SYSTEM_PROMPT)
            .append_message(ChatMessage::user(user_content));

        let model = harness
            .config
            .summarizer_model
            .clone()
            .or_else(|| {
                harness
                    .config
                    .routing
                    .route(&meerai_common::settings::TaskType::Compact)
                    .map(|route| route.model_spec())
            })
            .unwrap_or_else(|| self.model.clone());
        let title_provider = (model == self.model)
            .then_some(self.provider.as_deref())
            .flatten()
            .map(str::to_string);
        let mut options = ChatOptions::default()
            .with_capture_content(true)
            .with_stream_header_timeout(AUTO_TITLE_TIMEOUT)
            .with_stream_read_timeout(AUTO_TITLE_TIMEOUT)
            .with_extra_headers(session_headers(
                title_provider.as_deref(),
                Some(&model),
                &self.session_id,
            ));
        if !harness.config.plan_usage && harness.config.prompt_caching {
            options = options.with_cache_control(CacheControl::Ephemeral);
        }
        let streamer = self.streamer.clone();
        let session = harness.session.clone();
        let routing = harness.routing.clone();

        tokio::spawn(async move {
            let task = async {
                let _routing_permit = match routing {
                    Some(coordinator) => {
                        let provider = crate::routing::provider_of(&model);
                        coordinator.acquire(&provider).await
                    }
                    None => None,
                };
                let mut stream = streamer
                    .stream_chat(title_provider.as_deref(), &model, request, &options)
                    .await?;
                let mut text = String::new();
                let mut end: Option<StreamEnd> = None;
                while let Some(next_item) = stream.next().await {
                    match next_item {
                        Ok(ChatStreamEvent::Chunk(chunk)) => text.push_str(&chunk.content),
                        Ok(ChatStreamEvent::End(stream_end)) => end = Some(stream_end),
                        Ok(_) => {}
                        Err(error) => return Err(error),
                    }
                }
                if text.trim().is_empty()
                    && let Some(end) = end
                {
                    text = end.captured_first_text().unwrap_or_default().to_string();
                }
                Ok::<String, anyhow::Error>(text)
            };

            let Ok(Ok(raw_title)) = tokio::time::timeout(AUTO_TITLE_TIMEOUT, task).await else {
                return;
            };
            let Some(summary_title) = instructions::sanitize_llm_title(&raw_title) else {
                return;
            };
            if session.meta().title != expected_title {
                return;
            }
            if session.set_title(&summary_title).await.is_ok() {
                let _ = event_tx.send(AgentEvent::TitleUpdated {
                    title: summary_title,
                });
            }
        });
    }
}
