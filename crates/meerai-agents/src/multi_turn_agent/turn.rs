use super::tools::StepChannel;
use super::*;
use meerai_common::settings::EffortLevel;
use meerai_core::ToolDefinition;
use meerai_core::prompt::REPEATED_BATCH_NOTICE;

fn effort_level(effort: EffortLevel) -> genai::chat::ReasoningEffort {
    match effort {
        EffortLevel::Low => genai::chat::ReasoningEffort::Low,
        EffortLevel::Medium => genai::chat::ReasoningEffort::Medium,
        EffortLevel::High => genai::chat::ReasoningEffort::High,
        EffortLevel::ExtraHigh => genai::chat::ReasoningEffort::XHigh,
        EffortLevel::Max => genai::chat::ReasoningEffort::Max,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FlexWireMode {
    Unsupported,
    OpenAiChat,
    OpenAiResponses,
    Gemini,
}

pub(super) fn flex_wire_mode(provider: Option<&str>, model: &str) -> FlexWireMode {
    let namespace = model
        .split_once("::")
        .map(|(ns, _)| ns.to_ascii_lowercase());
    let canonical = provider.map(meerai_common::providers::canonical_provider_id);
    if let Some(provider_id) = canonical.as_deref()
        && !matches!(provider_id, "openai" | "openrouter" | "gemini")
    {
        return FlexWireMode::Unsupported;
    }
    if canonical.as_deref() == Some("openrouter")
        || (canonical.is_none() && namespace.as_deref() == Some("open_router"))
    {
        return FlexWireMode::OpenAiChat;
    }
    if canonical.as_deref() == Some("gemini")
        || (canonical.is_none() && namespace.as_deref() == Some("gemini"))
    {
        return FlexWireMode::Gemini;
    }
    if canonical.as_deref() == Some("openai")
        || (canonical.is_none() && matches!(namespace.as_deref(), Some("openai" | "openai_resp")))
    {
        return if namespace.as_deref() == Some("openai_resp") {
            FlexWireMode::OpenAiResponses
        } else {
            FlexWireMode::OpenAiChat
        };
    }
    FlexWireMode::Unsupported
}

fn merge_extra_body_field(options: &mut ChatOptions, key: &str, value: &str) {
    match options.extra_body.as_mut() {
        Some(serde_json::Value::Object(map)) => {
            map.insert(
                key.to_string(),
                serde_json::Value::String(value.to_string()),
            );
        }
        _ => {
            options.extra_body = Some(serde_json::json!({ key: value }));
        }
    }
}

pub(super) fn apply_flex_options(mut options: ChatOptions, mode: FlexWireMode) -> ChatOptions {
    match mode {
        FlexWireMode::Unsupported => return options,
        FlexWireMode::OpenAiChat => {
            options = options.with_service_tier(genai::chat::ServiceTier::Flex);
        }
        FlexWireMode::OpenAiResponses => {
            merge_extra_body_field(&mut options, "service_tier", "flex");
        }
        FlexWireMode::Gemini => {
            merge_extra_body_field(&mut options, "serviceTier", "flex");
        }
    }
    options
        .with_stream_header_timeout(FLEX_STREAM_HEADER_TIMEOUT)
        .with_stream_read_timeout(FLEX_STREAM_READ_TIMEOUT)
}

pub(super) fn is_flex_unsupported_error(status: Option<u16>, message: &str) -> bool {
    let lowered = message.to_lowercase();
    let bad_request = matches!(status, Some(400 | 422))
        || (status.is_none()
            && [
                "400",
                "invalid_request_error",
                "bad request",
                "invalid_argument",
            ]
            .iter()
            .any(|marker| lowered.contains(marker)));
    if !bad_request {
        return false;
    }
    lowered.contains("service_tier")
        || lowered.contains("servicetier")
        || (lowered.contains("flex")
            && ["tier", "not support", "unsupported", "invalid"]
                .iter()
                .any(|marker| lowered.contains(marker)))
}

fn is_context_overflow(message: &str) -> bool {
    let lowered = message.to_lowercase();
    OVERFLOW_MARKERS
        .iter()
        .any(|marker| lowered.contains(marker))
}

pub(super) fn provider_error_status(error: &anyhow::Error) -> Option<u16> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<genai::Error>())
        .and_then(genai_error_status)
}

fn genai_error_status(error: &genai::Error) -> Option<u16> {
    if let Some(status) = error.status() {
        return Some(status.as_u16());
    }
    match error {
        genai::Error::WebStream { error, .. } => error
            .downcast_ref::<genai::Error>()
            .and_then(genai_error_status),
        _ => None,
    }
}

pub(super) fn status_is_transient(status: u16) -> bool {
    matches!(status, 408 | 409 | 425 | 429) || (500..=599).contains(&status)
}

pub(super) fn is_terminal_plan_usage_error(message: &str) -> bool {
    let lowered = message.to_lowercase();
    PLAN_USAGE_TERMINAL_CODES
        .iter()
        .any(|code| lowered.contains(code))
}

pub(super) fn is_transient_provider_error_with_status(status: Option<u16>, message: &str) -> bool {
    if is_terminal_plan_usage_error(message) {
        return false;
    }
    match status {
        Some(status) => status_is_transient(status),
        None => {
            let message = message.to_lowercase();
            let credential_error = message.contains("no credential configured for provider")
                || (message.contains("chatgpt plan credential for")
                    && ["expired", "needs sign-in", "has no issued client id"]
                        .iter()
                        .any(|marker| message.contains(marker)));
            !credential_error
                && !NON_TRANSIENT_ERROR_MARKERS
                    .iter()
                    .any(|marker| message.contains(marker))
        }
    }
}

fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn write_call_summary(tool_calls: &[ToolCall], tools: &[Box<dyn Toolset>]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for call in tool_calls {
        let args = call.fn_arguments.to_string();
        let is_write = tools.iter().any(|tool| {
            tool.contain(&call.fn_name)
                && tool.effect_of_call(&call.fn_name, &args) == EffectClass::Write
        });
        if !is_write {
            continue;
        }
        let target = call
            .fn_arguments
            .get("path")
            .and_then(serde_json::Value::as_str)
            .or_else(|| {
                call.fn_arguments
                    .get("command")
                    .and_then(serde_json::Value::as_str)
            });
        let label = match target {
            Some(target) => format!("{} {}", call.fn_name, shorten(target, 80)),
            None => call.fn_name.clone(),
        };
        if !parts.contains(&label) {
            parts.push(label);
        }
    }
    match parts.len() {
        0 => String::new(),
        1 => parts[0].clone(),
        2..=3 => parts.join(", "),
        count => format!("{} (+{} more)", parts[0], count - 1),
    }
}

fn is_transient_provider_error(error: &anyhow::Error, message: &str) -> bool {
    !error.is::<meerai_common::llm_network::InferenceBlocked>()
        && is_transient_provider_error_with_status(provider_error_status(error), message)
}

fn stop_reason_text(reason: &StopReason) -> String {
    let (label, raw) = match reason {
        StopReason::Completed(raw) => ("completed", raw),
        StopReason::MaxTokens(raw) => ("max_tokens", raw),
        StopReason::ToolCall(raw) => ("tool_call", raw),
        StopReason::ContentFilter(raw) => ("content_filter", raw),
        StopReason::StopSequence(raw) => ("stop_sequence", raw),
        StopReason::Other(raw) => ("other", raw),
    };
    if raw.is_empty() {
        label.to_string()
    } else {
        format!("{label}({raw})")
    }
}

fn empty_stream_report(
    model: &str,
    stop_reason: Option<&StopReason>,
    events: usize,
    elapsed: Duration,
) -> (String, bool) {
    let (summary, retryable, hint) = match stop_reason {
        Some(StopReason::ContentFilter(_)) => (
            "provider blocked the response with a content filter before returning content",
            false,
            "Rephrase the prompt or remove content that trips the provider safety filter.",
        ),
        Some(StopReason::MaxTokens(_)) => (
            "provider reached the output token limit before returning content",
            false,
            "Raise the model output limit or shorten the prompt.",
        ),
        Some(StopReason::StopSequence(_)) => (
            "provider stopped at a stop sequence before returning content",
            false,
            "Check the configured stop sequences and retry.",
        ),
        _ => (
            EMPTY_STREAM_ERROR,
            true,
            "Check the provider status, network proxy or VPN, and the selected model.",
        ),
    };
    let reason = stop_reason
        .map(stop_reason_text)
        .unwrap_or_else(|| "none".to_string());
    (
        format!(
            "{summary}\n  provider={} model={model} stop_reason={reason} events={events} elapsed={:.1}s\n  hint: {hint}",
            provider_of(model),
            elapsed.as_secs_f64(),
        ),
        retryable,
    )
}

pub(super) fn provider_backoff_after(failures: usize) -> Duration {
    let factor = 1u64 << failures.saturating_sub(1).min(8);
    Duration::from_millis(PROVIDER_BACKOFF_MS.saturating_mul(factor))
}

pub(super) fn provider_backoff_with_jitter(failures: usize) -> Duration {
    let base = provider_backoff_after(failures);
    let cap = (base.as_millis() as u64 / 2).max(1);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos())
        .unwrap_or(0);
    base + Duration::from_millis(u64::from(nanos) % cap)
}

fn parse_duration_token(raw: &str) -> Option<Duration> {
    let trimmed = raw
        .trim()
        .trim_matches(|ch: char| matches!(ch, '"' | '\'' | ',' | '.' | ';' | ')' | ']'));
    if let Some(ms_str) = trimmed.strip_suffix("ms") {
        let ms: f64 = ms_str.trim().parse().ok()?;
        if ms.is_finite() && ms >= 0.0 {
            return Some(Duration::from_secs_f64(ms / 1_000.0));
        }
        return None;
    }
    if let Some(secs_str) = trimmed.strip_suffix('s') {
        let secs: f64 = secs_str.trim().parse().ok()?;
        if secs.is_finite() && secs >= 0.0 {
            return Some(Duration::from_secs_f64(secs));
        }
        return None;
    }
    let secs: f64 = trimmed.parse().ok()?;
    if secs.is_finite() && secs >= 0.0 {
        Some(Duration::from_secs_f64(secs))
    } else {
        None
    }
}

pub(super) fn parse_retry_delay_hint(message: &str) -> Option<Duration> {
    let lowered = message.to_lowercase();
    for marker in [
        "\"retrydelay\":",
        "\"retry_delay\":",
        "retry-after:",
        "retry after ",
        "retry in ",
    ] {
        let mut search_from = 0;
        while let Some(offset) = lowered[search_from..].find(marker) {
            let start = search_from + offset + marker.len();
            let rest = message[start..].trim_start();
            let token_end = rest
                .find(|ch: char| ch.is_whitespace() || matches!(ch, ',' | '}' | ')'))
                .unwrap_or(rest.len());
            if let Some(parsed) = parse_duration_token(&rest[..token_end]) {
                return Some(parsed);
            }
            search_from = start;
        }
    }
    None
}

pub(super) fn provider_retry_delay(
    status: Option<u16>,
    message: &str,
    failures: usize,
) -> Duration {
    let jittered = provider_backoff_with_jitter(failures);
    let is_rate_limit = status == Some(429)
        || message.to_lowercase().contains("429 too many requests")
        || message.to_lowercase().contains("rate limit")
        || message.to_lowercase().contains("quota exceeded");
    let min_delay = if is_rate_limit {
        let factor = 1u64 << failures.saturating_sub(1).min(5);
        let rate_base = Duration::from_millis(RATE_LIMIT_BACKOFF_MS.saturating_mul(factor));
        let extra = jittered.saturating_sub(provider_backoff_after(failures));
        jittered.max(rate_base + extra)
    } else {
        jittered
    };
    if let Some(hint) = parse_retry_delay_hint(message) {
        let padded = hint.saturating_add(Duration::from_millis(250));
        return min_delay.max(padded).min(MAX_RATE_LIMIT_RETRY_DELAY);
    }
    min_delay.min(MAX_RATE_LIMIT_RETRY_DELAY)
}

impl MultiTurnAgent {
    pub(super) fn tool_definitions(&self, plan_mode: bool) -> Vec<ToolDefinition> {
        self.tools
            .iter()
            .flat_map(|tool| {
                tool.definition().into_iter().filter(|definition| {
                    !plan_mode || tool.effect_of(&definition.name) == EffectClass::Read
                })
            })
            .collect()
    }

    pub(super) async fn run_turn(
        &mut self,
        prompt: &str,
        images: Vec<PromptImage>,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: CancellationToken,
        inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
    ) -> (TurnId, Result<(String, TurnEndReason), TurnError>) {
        let turn_id = TurnId::new();
        self.injected_instruction_dirs.clear();
        let title_plan = self.auto_title_plan(prompt);
        let _ = event_tx.send(AgentEvent::TurnStarted {
            turn_id: turn_id.clone(),
            model: self.model.clone(),
        });
        self.turn_activity = Some(activity::TurnActivityTracker::new(turn_id.clone()));
        self.log_event(
            event_tx,
            SessionEvent::TurnStarted {
                turn_id: turn_id.clone(),
                trigger: TurnTrigger::UserPrompt,
            },
        )
        .await;
        let prompt_report = self
            .run_hook(
                HookEvent::UserPromptSubmit,
                HookArgs {
                    turn_id: Some(&turn_id),
                    tool_input: Some(prompt),
                    prompt: Some(prompt),
                    ..HookArgs::default()
                },
                event_tx,
            )
            .await;
        if matches!(
            prompt_report.decision,
            crate::hooks::HookDecision::Deny | crate::hooks::HookDecision::Block
        ) {
            let reason = prompt_report
                .reason()
                .unwrap_or("blocked by hook")
                .to_string();
            self.log_event(
                event_tx,
                SessionEvent::Error {
                    code: ErrorCode::Config,
                    message: reason.clone(),
                    retryable: false,
                },
            )
            .await;
            self.log_event(
                event_tx,
                SessionEvent::TurnEnded {
                    turn_id: turn_id.clone(),
                    reason: TurnEndReason::Failed {
                        error: reason.clone(),
                    },
                },
            )
            .await;
            self.finish_turn_activity(event_tx);
            return (turn_id, Err(TurnError::config(anyhow!(reason))));
        }
        self.sync_system_message(event_tx).await;
        let user_content = self.user_message_content(prompt, &images, event_tx).await;
        self.log_event(
            event_tx,
            SessionEvent::UserMessage {
                source: InputSource::User,
                content: user_content,
            },
        )
        .await;
        if let Some(title) = title_plan.provisional_to_write
            && let Some(harness) = &self.harness
        {
            let _ = harness.session.set_title(title).await;
        }

        let outcome = self
            .stream_turn(prompt, images, &turn_id, event_tx, cancel, inbox)
            .await;
        self.finish_turn_activity(event_tx);
        self.emit_loop_updated(event_tx).await;
        let outcome = match outcome {
            Ok((text, reason)) => {
                self.heal_before_turn_end(event_tx).await;
                self.log_event(
                    event_tx,
                    SessionEvent::TurnEnded {
                        turn_id: turn_id.clone(),
                        reason: reason.clone(),
                    },
                )
                .await;
                if matches!(reason, TurnEndReason::Completed)
                    && let Some(expected_title) = title_plan.summarize_expected_title
                {
                    self.spawn_auto_title(prompt, &text, expected_title, event_tx.clone());
                }
                Ok((text, reason))
            }
            Err(err) => {
                let message = err.message();
                self.log_event(
                    event_tx,
                    SessionEvent::Error {
                        code: err.code,
                        message: message.clone(),
                        retryable: err.retryable,
                    },
                )
                .await;
                self.run_hook_with_error(
                    HookEvent::TurnFailed,
                    HookArgs {
                        turn_id: Some(&turn_id),
                        error: Some(&message),
                        ..HookArgs::default()
                    },
                    event_tx,
                )
                .await;
                self.heal_before_turn_end(event_tx).await;
                self.log_event(
                    event_tx,
                    SessionEvent::TurnEnded {
                        turn_id: turn_id.clone(),
                        reason: TurnEndReason::Failed {
                            error: message.clone(),
                        },
                    },
                )
                .await;
                Err(err)
            }
        };
        if let Some(harness) = &self.harness {
            harness.policy.clear_scoped_grants(GrantScope::Turn);
        }
        self.outside_grants
            .retain_scope(|scope| scope != GrantScope::Turn);
        self.outside_grants.sync_to(&self.tools, &[]);
        self.sandbox_escape_grants
            .retain(|_, scope| *scope != GrantScope::Turn);
        (turn_id, outcome)
    }

    async fn heal_before_turn_end(&mut self, event_tx: &mpsc::UnboundedSender<AgentEvent>) {
        if let Some(harness) = &self.harness {
            if let Err(error) = harness.session.heal_dangling_tool_calls().await {
                self.log_event(
                    event_tx,
                    SessionEvent::Error {
                        code: ErrorCode::Internal,
                        message: format!("failed to repair dangling tool calls: {error:#}"),
                        retryable: false,
                    },
                )
                .await;
            }
            self.projection_cache = None;
        } else {
            self.heal_chat_history_dangling_tool_calls();
        }
    }

    async fn user_message_content(
        &self,
        prompt: &str,
        images: &[PromptImage],
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Vec<ContentBlock> {
        let mut content = vec![ContentBlock::Text(prompt.to_string())];
        let Some(harness) = &self.harness else {
            return content;
        };
        for image in images {
            let label = image.name.as_deref().unwrap_or("image");
            let Some(mime_type) = ImageMime::parse(&image.mime_type) else {
                content.push(ContentBlock::Text(format!(
                    "[image attachment {label} was not sent: unsupported type {}]",
                    image.mime_type
                )));
                continue;
            };
            match harness
                .session
                .put_image(image.image_base64.clone(), mime_type)
                .await
            {
                Ok(blob_key) => content.push(ContentBlock::Image(ImageRef {
                    blob_key,
                    mime_type,
                    name: image.name.clone(),
                })),
                Err(error) => {
                    let _ = event_tx.send(AgentEvent::Error {
                        code: ErrorCode::Internal,
                        message: format!("failed to store image attachment {label}: {error:#}"),
                    });
                    content.push(ContentBlock::Text(format!(
                        "[image attachment {label} could not be stored and was not sent]"
                    )));
                }
            }
        }
        content
    }

    async fn stream_turn(
        &mut self,
        prompt: &str,
        images: Vec<PromptImage>,
        turn_id: &TurnId,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: CancellationToken,
        mut inbox: Option<&mut mpsc::UnboundedReceiver<AgentCommand>>,
    ) -> Result<(String, TurnEndReason), TurnError> {
        self.failure_tracker = FailureTracker::default();
        self.read_tracker = ReadTracker::default();
        if images.is_empty() {
            self.chat_history.push(ChatMessage::user(prompt));
        } else {
            let mut parts = Vec::with_capacity(images.len() + 1);
            parts.push(genai::chat::ContentPart::Text(prompt.to_string()));
            parts.extend(images.into_iter().map(|image| {
                genai::chat::ContentPart::from_binary_base64(
                    image.mime_type,
                    image.image_base64,
                    image.name,
                )
            }));
            self.chat_history
                .push(ChatMessage::user(genai::chat::MessageContent::from_parts(
                    parts,
                )));
        }

        let mut plan_mode = self
            .harness
            .as_ref()
            .is_some_and(|harness| harness.policy.mode() == ApprovalMode::Plan);
        let mut prev_plan_mode = plan_mode;
        let (mut genai_tools, schema_tokens) = self.resolved_tool_schemas(plan_mode);
        self.tool_schema_tokens = schema_tokens;

        let plan_usage = self
            .harness
            .as_ref()
            .is_some_and(|harness| harness.config.plan_usage);
        let flex_mode = flex_wire_mode(self.provider.as_deref(), &self.model);
        let mut flex_allowed = !plan_usage
            && self
                .harness
                .as_ref()
                .is_some_and(|harness| harness.config.service_tier.is_flex())
            && flex_mode != FlexWireMode::Unsupported;
        let session_effort = self
            .harness
            .as_ref()
            .and_then(|harness| harness.config.effort);
        let effective_temperature = self
            .harness
            .as_ref()
            .and_then(|harness| harness.config.temperature)
            .or_else(|| session_effort.map(|effort| effort.default_temperature()));
        let mut options = ChatOptions::default()
            .with_capture_content(true)
            .with_capture_tool_calls(true)
            .with_capture_usage(true)
            .with_capture_reasoning_content(true)
            .with_stream_header_timeout(STREAM_HEADER_TIMEOUT)
            .with_stream_read_timeout(STREAM_READ_TIMEOUT)
            .with_extra_headers(session_headers(
                self.provider.as_deref(),
                Some(&self.model),
                &self.session_id,
            ));
        if !plan_usage
            && self
                .harness
                .as_ref()
                .is_none_or(|harness| harness.config.prompt_caching)
        {
            options = options.with_cache_control(CacheControl::Ephemeral);
        }
        if !plan_usage && let Some(temperature) = effective_temperature {
            options = options.with_temperature(temperature as f64);
        }
        let route = self
            .harness
            .as_ref()
            .and_then(|harness| harness.config.routing.route(&self.task_type))
            .cloned();
        let route_effort = route
            .as_ref()
            .and_then(|route| route.effort.as_deref())
            .and_then(crate::routing::parse_effort);
        let effort_levels = self
            .harness
            .as_ref()
            .and_then(|harness| harness.config.effort_levels.clone());
        let effort = match (route_effort, effort_levels.as_deref()) {
            (Some(route_effort), _) => Some(route_effort),
            (None, Some([])) => None,
            (None, Some(levels)) => session_effort.map(|effort| effort.clamp_to(levels)),
            (None, None) => session_effort,
        };
        if !plan_usage && let Some(effort) = effort {
            options = options.with_reasoning_effort(effort_level(effort));
        }
        if let Some(max_tokens) = route
            .as_ref()
            .and_then(|route| route.max_tokens_per_turn)
            .and_then(|max_tokens| u32::try_from(max_tokens).ok())
        {
            options = options.with_max_tokens(max_tokens);
        }

        let harnessed = self.harness.is_some();
        let step_cap = match self
            .harness
            .as_ref()
            .map(|harness| harness.config.max_steps_per_turn)
        {
            Some(0) => None,
            Some(cap) => Some(cap.max(1)),
            None => Some(self.config.max_cycles.max(1)),
        };
        let max_steps = step_cap.unwrap_or(usize::MAX);
        let continuations = if harnessed {
            self.harness
                .as_ref()
                .map_or(0, |harness| harness.config.step_limit_continuations)
        } else {
            0
        };
        let total_steps = step_cap.map_or(usize::MAX, |cap| {
            cap.saturating_mul(continuations.saturating_add(1))
        });
        let max_turn_secs = self
            .harness
            .as_ref()
            .map_or(0, |harness| harness.config.max_turn_secs);
        let turn_started = Instant::now();
        let mut clock = TurnClock::new(turn_started, max_turn_secs);
        let mut pressure_compactions = 0usize;
        let mut pressure_step: Option<usize> = None;
        let progress_tracking = self
            .harness
            .as_ref()
            .is_some_and(|harness| harness.policy.mode() != ApprovalMode::Plan)
            && self.tools.iter().any(|tool| {
                tool.definition()
                    .iter()
                    .any(|definition| tool.effect_of(&definition.name) == EffectClass::Write)
            });
        let mut no_progress_steps = 0usize;
        let mut no_progress_diagnosed = false;
        let no_progress_fail_steps = self
            .harness
            .as_ref()
            .map_or(NO_PROGRESS_FAIL_STEPS, |harness| {
                harness.config.no_progress_fail_steps
            })
            .max(3);
        let no_progress_diagnostic_steps = (no_progress_fail_steps * 2 / 3).max(1);
        let read_only_drift_fail_steps = self
            .harness
            .as_ref()
            .map_or(DEFAULT_READ_ONLY_DRIFT_FAIL_STEPS, |harness| {
                harness.config.read_only_drift_fail_steps
            })
            .max(3);
        let read_only_drift_diagnostic_steps = (read_only_drift_fail_steps * 3 / 5)
            .max(1)
            .min(read_only_drift_fail_steps - 1);
        let redundant_read_fail_steps = self
            .harness
            .as_ref()
            .map_or(DEFAULT_REDUNDANT_READ_FAIL_STEPS, |harness| {
                harness.config.redundant_read_fail_steps
            })
            .max(3);
        let redundant_read_diagnostic_steps = (redundant_read_fail_steps * 3 / 5)
            .max(1)
            .min(redundant_read_fail_steps - 1);
        let mut stop_hook_used = false;
        let mut batch_cycles = super::tools::BatchCycleTracker::default();
        let mut toolless_text_tracker = super::repetition::ToollessStepRepetitionTracker::default();

        for step_index in 0..total_steps {
            self.set_activity_step(step_index + 1);
            if cancel.is_cancelled() {
                self.finish_turn_activity(event_tx);
                return Ok(aborted(event_tx, turn_id));
            }
            if let Some(ended) = self.enforce_turn_deadline(&clock, turn_id, event_tx).await {
                return Ok(ended);
            }
            if self.drain_inbox(event_tx, inbox.as_deref_mut()).await {
                cancel.cancel();
                self.finish_turn_activity(event_tx);
                return Ok(aborted(event_tx, turn_id));
            }
            if let Some(pending) = self.pending_compact.take() {
                self.run_compaction(
                    CompactionTrigger::Manual,
                    event_tx,
                    &cancel,
                    Some(clock),
                    pending.focus,
                    pending.from_turn_id,
                )
                .await?;
            }
            self.apply_pending_steers(event_tx).await;

            let final_step = harnessed && step_index + 1 == total_steps;
            let continuation_boundary =
                harnessed && step_index > 0 && step_index % max_steps == 0 && !final_step;
            let mut plan = StepPlan {
                turn_id: turn_id.clone(),
                step_index,
                model: self.model.clone(),
                final_step,
                tool_count: self.tools.len(),
            };
            if let StepAction::Stop { reason } = self.run_before_step(&mut plan) {
                self.finish_turn_activity(event_tx);
                return Ok(completed(event_tx, turn_id, reason.unwrap_or_default()));
            }

            if harnessed {
                match self
                    .enforce_token_budget(
                        turn_id,
                        event_tx,
                        &cancel,
                        inbox.as_deref_mut(),
                        &mut clock,
                    )
                    .await
                {
                    BudgetOutcome::Continue => {}
                    BudgetOutcome::Cancelled => {
                        self.finish_turn_activity(event_tx);
                        return Ok(aborted(event_tx, turn_id));
                    }
                    BudgetOutcome::Declined { detail } => {
                        let _ = event_tx.send(AgentEvent::Error {
                            code: ErrorCode::Budget,
                            message: detail.clone(),
                        });
                        self.log_event(
                            event_tx,
                            SessionEvent::Error {
                                code: ErrorCode::Budget,
                                message: detail,
                                retryable: false,
                            },
                        )
                        .await;
                        self.finish_turn_activity(event_tx);
                        return Ok(failed(event_tx, turn_id, TOKEN_BUDGET_DECLINED.to_string()));
                    }
                }

                if let Some(coordinator) = self
                    .harness
                    .as_ref()
                    .and_then(|harness| harness.routing.clone())
                    && coordinator.over_cap()
                {
                    match self
                        .enforce_spend_cap(
                            turn_id,
                            &coordinator,
                            event_tx,
                            &cancel,
                            inbox.as_deref_mut(),
                            &mut clock,
                        )
                        .await
                    {
                        BudgetOutcome::Continue => {}
                        BudgetOutcome::Cancelled => {
                            self.finish_turn_activity(event_tx);
                            return Ok(aborted(event_tx, turn_id));
                        }
                        BudgetOutcome::Declined { detail } => {
                            let _ = event_tx.send(AgentEvent::Error {
                                code: ErrorCode::Budget,
                                message: detail.clone(),
                            });
                            self.finish_turn_activity(event_tx);
                            return Ok(failed(event_tx, turn_id, detail));
                        }
                    }
                }

                if !self.over_high_watermark() {
                    self.pressure_wasted = false;
                }
                if self.over_high_watermark()
                    && !self.pressure_wasted
                    && pressure_compactions < MAX_PRESSURE_COMPACTIONS_PER_TURN
                    && pressure_step != Some(step_index)
                {
                    pressure_step = Some(step_index);
                    match self
                        .run_compaction(
                            CompactionTrigger::Pressure,
                            event_tx,
                            &cancel,
                            Some(clock),
                            None,
                            None,
                        )
                        .await
                    {
                        Ok(true) => pressure_compactions += 1,
                        Ok(false) => {}
                        Err(error) => return Err(error),
                    }
                }

                if continuation_boundary {
                    self.log_event(
                        event_tx,
                        SessionEvent::UserMessage {
                            source: InputSource::RuntimeContext,
                            content: vec![ContentBlock::Text(STEP_CONTINUE_NOTICE.to_string())],
                        },
                    )
                    .await;
                }
                if final_step {
                    self.log_event(
                        event_tx,
                        SessionEvent::UserMessage {
                            source: InputSource::RuntimeContext,
                            content: vec![ContentBlock::Text(STEP_LIMIT_NOTICE.to_string())],
                        },
                    )
                    .await;
                }
            }

            let step_id = StepId::new();
            self.log_event(
                event_tx,
                SessionEvent::StepStarted {
                    step_id: step_id.clone(),
                    turn_id: turn_id.clone(),
                },
            )
            .await;
            let step_started = Instant::now();

            if step_index > 0 {
                plan_mode = self
                    .harness
                    .as_ref()
                    .is_some_and(|harness| harness.policy.mode() == ApprovalMode::Plan);
                let refreshed = self.tool_definitions(plan_mode);
                let unchanged = self.tool_schema_cache.as_ref().is_some_and(|cached| {
                    cached.plan_mode == plan_mode && cached.definitions == refreshed
                });
                if !unchanged {
                    let refreshed_tools: Vec<Tool> =
                        refreshed.iter().map(ToolDefinition::to_genai).collect();
                    let schema_tokens = sum_tool_schema_tokens(&refreshed);
                    if plan_mode != prev_plan_mode {
                        prev_plan_mode = plan_mode;
                        self.tool_schema_tokens = schema_tokens;
                        genai_tools = refreshed_tools;
                    } else if !super::tools::same_tool_names(&genai_tools, &refreshed_tools) {
                        let all_kept = genai_tools.iter().all(|existing| {
                            refreshed_tools
                                .iter()
                                .any(|candidate| candidate.name == existing.name)
                        });
                        if all_kept {
                            for tool in refreshed_tools {
                                if !genai_tools
                                    .iter()
                                    .any(|existing| existing.name == tool.name)
                                {
                                    genai_tools.push(tool);
                                }
                            }
                        } else {
                            genai_tools = refreshed_tools;
                        }
                        self.tool_schema_tokens = schema_tokens;
                    }
                    self.tool_schema_cache = Some(super::CachedToolSchemas {
                        plan_mode,
                        definitions: refreshed,
                        genai_tools: genai_tools.clone(),
                        schema_tokens: self.tool_schema_tokens,
                    });
                }
            }

            let collected = match self
                .request_step(
                    &genai_tools,
                    &options,
                    flex_mode,
                    &mut flex_allowed,
                    final_step,
                    event_tx,
                    &cancel,
                    &mut clock,
                )
                .await
            {
                Ok(collected) => collected,
                Err(StepFailure::Cancelled) => {
                    self.log_step_ended(
                        event_tx,
                        &step_id,
                        StepFinish::Aborted {
                            cause: AbortCause::User,
                        },
                    )
                    .await;
                    self.finish_turn_activity(event_tx);
                    return Ok(aborted(event_tx, turn_id));
                }
                Err(StepFailure::Error(error)) => {
                    self.log_step_ended(
                        event_tx,
                        &step_id,
                        StepFinish::Failed {
                            error: error.message(),
                        },
                    )
                    .await;
                    return Err(error);
                }
            };

            let end = collected.end;
            let mut step_usage = end
                .captured_usage
                .clone()
                .map(Usage::from)
                .unwrap_or_default();
            if collected.cache_read_reported && step_usage.cached_tokens.is_none() {
                step_usage.cached_tokens = Some(0);
            }
            if collected.cache_write_reported && step_usage.cache_creation_tokens.is_none() {
                step_usage.cache_creation_tokens = Some(0);
            }
            let step_speed =
                step_output_speed(step_usage.completion_tokens, collected.generation_ms);
            if end.captured_usage.is_some() {
                self.last_prompt_tokens = step_usage
                    .prompt_tokens
                    .and_then(|v| u64::try_from(v).ok())
                    .filter(|&v| v > 0);
                self.cumulative_usage.add(step_usage);
                let step_tokens = step_usage.total_tokens.unwrap_or(0).max(0) as u64;
                self.token_counter
                    .used()
                    .fetch_add(step_tokens, std::sync::atomic::Ordering::Relaxed);
                let step_cost_usd = self.estimated_cost(step_usage);
                let cumulative_cost_usd =
                    super::accumulate_cost(&mut self.cumulative_cost_usd, step_cost_usd);
                self.note_routing_cost(step_cost_usd);
                self.record_usage_row(Some(turn_id), &step_usage, step_cost_usd)
                    .await;
                let _ = event_tx.send(AgentEvent::UsageUpdated {
                    usage: step_usage,
                    cumulative: self.cumulative_usage,
                    est_cost_usd: cumulative_cost_usd,
                    tokens_per_sec: step_speed,
                });
            }

            let final_text = if collected.text.is_empty() {
                end.captured_first_text().unwrap_or_default().to_string()
            } else {
                collected.text
            };

            if !collected.reasoning.is_empty() {
                let _ = event_tx.send(AgentEvent::ItemCompleted {
                    item: SessionItem::Reasoning {
                        id: collected.reasoning_item_id.unwrap_or_default(),
                        summary: collected.reasoning.clone(),
                    },
                });
            }
            if !final_text.is_empty() {
                let _ = event_tx.send(AgentEvent::ItemCompleted {
                    item: SessionItem::AgentMessage {
                        id: collected.text_item_id.unwrap_or_default(),
                        text: final_text.clone(),
                    },
                });
            }

            let mut tool_calls: Vec<ToolCall> = collected.tool_calls;
            for call in end.captured_tool_calls().unwrap_or_default() {
                match tool_calls
                    .iter_mut()
                    .find(|existing| existing.call_id == call.call_id)
                {
                    Some(existing) => {
                        if !call.fn_name.is_empty() {
                            existing.fn_name = call.fn_name.clone();
                        }
                        if !call.fn_arguments.is_null() {
                            existing.fn_arguments = call.fn_arguments.clone();
                        }
                        if call.thought_signatures.is_some() {
                            existing.thought_signatures = call.thought_signatures.clone();
                        }
                    }
                    None => tool_calls.push(call.clone()),
                }
            }
            for call in &mut tool_calls {
                let normalized = meerai_core::lenient::normalize_tool_arguments(&call.fn_arguments);
                if normalized.is_object() {
                    call.fn_arguments = normalized;
                } else if normalized.is_null()
                    || normalized
                        .as_str()
                        .is_some_and(|text| text.trim().is_empty())
                {
                    call.fn_arguments = serde_json::Value::Object(serde_json::Map::new());
                }
            }
            let core_calls: Vec<meerai_core::ToolCall> =
                tool_calls.iter().map(meerai_core::ToolCall::from).collect();
            let call_signatures: Vec<Option<Vec<String>>> = tool_calls
                .iter()
                .map(|call| call.thought_signatures.clone())
                .collect();

            let mut content = Vec::new();
            if !final_text.is_empty() {
                content.push(ContentBlock::Text(final_text.clone()));
            }
            if !collected.reasoning.is_empty() {
                content.push(ContentBlock::Reasoning(collected.reasoning.clone()));
            }

            self.log_event(
                event_tx,
                SessionEvent::AssistantMessage {
                    provider: provider_of(&self.model),
                    model: self.model.clone(),
                    content,
                    tool_calls: core_calls,
                    call_signatures,
                    usage: step_usage,
                    stream_digest: StreamDigest {
                        final_text: final_text.clone(),
                        duration_ms: step_started.elapsed().as_millis() as u64,
                        usage: step_usage,
                    },
                },
            )
            .await;

            if tool_calls.is_empty() {
                if !final_text.is_empty() {
                    self.chat_history
                        .push(ChatMessage::assistant(final_text.clone()));
                }
            } else if let Some(mut assistant_msg) = end.into_assistant_message_for_tool_use() {
                let parts: Vec<genai::chat::ContentPart> = assistant_msg
                    .content
                    .into_parts()
                    .into_iter()
                    .map(|part| match part {
                        genai::chat::ContentPart::ToolCall(mut call) => {
                            call.fn_arguments =
                                meerai_core::lenient::tool_arguments_object_from_value(
                                    &call.fn_arguments,
                                );
                            genai::chat::ContentPart::ToolCall(call)
                        }
                        other => other,
                    })
                    .collect();
                assistant_msg.content = genai::chat::MessageContent::from_parts(parts);
                self.chat_history.push(assistant_msg);
            } else {
                let history_calls: Vec<ToolCall> = tool_calls
                    .iter()
                    .cloned()
                    .map(|mut call| {
                        call.fn_arguments = meerai_core::lenient::tool_arguments_object_from_value(
                            &call.fn_arguments,
                        );
                        call
                    })
                    .collect();
                self.chat_history.push(ChatMessage::from(history_calls));
            }

            if tool_calls.is_empty() {
                batch_cycles.reset();
            } else {
                toolless_text_tracker.reset();
                let edit_batch = tool_calls.iter().all(|call| {
                    matches!(call.fn_name.as_str(), "code-edit_file" | "code-write_file")
                });
                let all_read_only = tool_calls.iter().all(|call| {
                    let args = call.fn_arguments.to_string();
                    self.tools.iter().any(|tool| {
                        tool.contain(&call.fn_name)
                            && tool.effect_of_call(&call.fn_name, &args) == EffectClass::Read
                    })
                });
                let has_polling = tool_calls.iter().any(|call| {
                    super::tools::DYNAMIC_POLLING_TOOLS.contains(&call.fn_name.as_str())
                });
                let mut parts: Vec<String> = tool_calls
                    .iter()
                    .map(|call| {
                        format!(
                            "{}:{}",
                            call.fn_name,
                            crate::tool_args::canonical_json_value(&call.fn_arguments)
                        )
                    })
                    .collect();
                parts.sort();
                let signature = parts.join("|");
                let signal = batch_cycles.record(
                    signature,
                    !all_read_only && !has_polling,
                    tool_calls.len() > 1,
                );
                let offender_summary = || {
                    let mut names: Vec<&str> = tool_calls
                        .iter()
                        .map(|call| call.fn_name.as_str())
                        .collect();
                    names.sort_unstable();
                    names.dedup();
                    match names.len() {
                        0 => String::new(),
                        1 => names[0].to_string(),
                        2..=3 => names.join(", "),
                        count => format!("{} (+{} more)", names[0], count - 1),
                    }
                };
                match signal {
                    super::tools::BatchCycleSignal::None => {}
                    super::tools::BatchCycleSignal::DiagnoseIdentical => {
                        if edit_batch {
                            self.emit_circuit_breaker(
                                event_tx,
                                BreakerKind::RepeatedIdenticalEdit,
                                BreakerAction::DiagnosticInjected,
                                Some(offender_summary()),
                            )
                            .await;
                        }
                        self.log_event(
                            event_tx,
                            SessionEvent::UserMessage {
                                source: InputSource::RuntimeContext,
                                content: vec![ContentBlock::Text(
                                    REPEATED_BATCH_NOTICE.to_string(),
                                )],
                            },
                        )
                        .await;
                    }
                    super::tools::BatchCycleSignal::FailIdentical => {
                        let offender = offender_summary();
                        if edit_batch {
                            self.emit_circuit_breaker(
                                event_tx,
                                BreakerKind::RepeatedIdenticalEdit,
                                BreakerAction::TurnFailed,
                                Some(offender.clone()),
                            )
                            .await;
                        }
                        return Err(TurnError::loop_detected(anyhow!(
                            "loop detected: repeated identical tool calls ({offender})"
                        )));
                    }
                    super::tools::BatchCycleSignal::DiagnoseOscillation {
                        period,
                        repetitions,
                    } => {
                        let offender = offender_summary();
                        if edit_batch {
                            self.emit_circuit_breaker(
                                event_tx,
                                BreakerKind::RepeatedIdenticalEdit,
                                BreakerAction::DiagnosticInjected,
                                Some(format!("{offender}; period {period}, {repetitions} cycles")),
                            )
                            .await;
                        }
                        self.log_event(
                            event_tx,
                            SessionEvent::UserMessage {
                                source: InputSource::RuntimeContext,
                                content: vec![ContentBlock::Text(
                                    OSCILLATING_BATCH_NOTICE.to_string(),
                                )],
                            },
                        )
                        .await;
                    }
                    super::tools::BatchCycleSignal::FailOscillation {
                        period,
                        repetitions,
                    } => {
                        let offender = offender_summary();
                        if edit_batch {
                            self.emit_circuit_breaker(
                                event_tx,
                                BreakerKind::RepeatedIdenticalEdit,
                                BreakerAction::TurnFailed,
                                Some(format!("{offender}; period {period}, {repetitions} cycles")),
                            )
                            .await;
                        }
                        return Err(TurnError::loop_detected(anyhow!(
                            "loop detected: oscillating tool calls ({offender}; period {period}, {repetitions} cycles)"
                        )));
                    }
                }
            }

            let exec_summary = if tool_calls.is_empty() {
                super::tools::StepExecutionSummary {
                    stop_reason: None,
                    had_mutating_call: false,
                    succeeded_mutating_delegation: false,
                    succeeded_non_file_action: false,
                    attempted_file_edit: false,
                    attempted_execute_or_external: false,
                }
            } else {
                match self
                    .execute_tool_calls(
                        &tool_calls,
                        turn_id,
                        step_index,
                        StepChannel {
                            event_tx,
                            cancel: &cancel,
                            inbox: inbox.as_deref_mut(),
                        },
                        &mut clock,
                    )
                    .await
                {
                    Ok(summary) => summary,
                    Err(error) => {
                        self.log_step_ended(
                            event_tx,
                            &step_id,
                            StepFinish::Failed {
                                error: error.message(),
                            },
                        )
                        .await;
                        return Err(error);
                    }
                }
            };
            let stop_reason = exec_summary.stop_reason;

            self.log_event(
                event_tx,
                SessionEvent::UsageUpdated {
                    usage: step_usage,
                    cumulative: self.cumulative_usage,
                    tokens_per_sec: step_speed,
                },
            )
            .await;

            let finish = if cancel.is_cancelled() {
                StepFinish::Aborted {
                    cause: AbortCause::User,
                }
            } else {
                StepFinish::Completed
            };
            self.log_step_ended(event_tx, &step_id, finish).await;
            self.emit_context_updated(event_tx);
            self.emit_loop_updated(event_tx).await;

            if cancel.is_cancelled() {
                self.finish_turn_activity(event_tx);
                return Ok(aborted(event_tx, turn_id));
            }

            if let Some(ended) = self.enforce_turn_deadline(&clock, turn_id, event_tx).await {
                return Ok(ended);
            }
            clock.restart();

            if let Some(reason) = stop_reason {
                self.finish_turn_activity(event_tx);
                return Ok(completed(event_tx, turn_id, reason));
            }

            if exec_summary.had_mutating_call {
                self.read_tracker.invalidate_seen();
            }

            let enforce_read_only_drift = !plan_mode
                && self.harness.as_ref().is_none_or(|harness| {
                    harness.config.read_only_drift == crate::harness::ReadOnlyDriftPolicy::Enforce
                });
            if !tool_calls.is_empty() && enforce_read_only_drift {
                let read_only_step = tool_calls.iter().all(|call| {
                    let args = call.fn_arguments.to_string();
                    self.tools.iter().any(|tool| {
                        tool.contain(&call.fn_name)
                            && tool.effect_of_call(&call.fn_name, &args) == EffectClass::Read
                    })
                });
                let snapshot = self.read_tracker.record_step(read_only_step);
                if let Some(kind) = self.read_tracker.take_drift_diagnostic(
                    read_only_drift_diagnostic_steps,
                    redundant_read_diagnostic_steps,
                ) {
                    let evidence = self.read_tracker.evidence_summary();
                    let notice = match kind {
                        super::tools::ReadDriftDiagnosticKind::Redundant => {
                            REDUNDANT_READ_DRIFT_NOTICE
                        }
                        super::tools::ReadDriftDiagnosticKind::Exploration => {
                            READ_ONLY_DRIFT_NOTICE
                        }
                    };
                    self.emit_circuit_breaker(
                        event_tx,
                        BreakerKind::ReadOnlyDrift,
                        BreakerAction::DiagnosticInjected,
                        Some(format!(
                            "{} read-only steps ({evidence})",
                            snapshot.drift_steps
                        )),
                    )
                    .await;
                    self.log_event(
                        event_tx,
                        SessionEvent::UserMessage {
                            source: InputSource::RuntimeContext,
                            content: vec![ContentBlock::Text(notice.to_string())],
                        },
                    )
                    .await;
                }
                if snapshot.redundant_steps >= redundant_read_fail_steps
                    || snapshot.drift_steps >= read_only_drift_fail_steps
                {
                    let evidence = self.read_tracker.evidence_summary();
                    let msg = format!(
                        "loop detected: {} consecutive read-only steps without a change ({evidence})",
                        snapshot.drift_steps
                    );
                    self.emit_circuit_breaker(
                        event_tx,
                        BreakerKind::ReadOnlyDrift,
                        BreakerAction::TurnFailed,
                        Some(evidence),
                    )
                    .await;
                    return Err(TurnError::loop_detected(anyhow!(msg)));
                }
            }

            if !tool_calls.is_empty() && progress_tracking {
                if exec_summary.succeeded_mutating_delegation
                    || exec_summary.succeeded_non_file_action
                    || (exec_summary.attempted_file_edit && self.file_changes_this_step > 0)
                {
                    no_progress_steps = 0;
                    no_progress_diagnosed = false;
                } else if exec_summary.attempted_file_edit
                    || exec_summary.attempted_execute_or_external
                {
                    no_progress_steps += 1;
                    if no_progress_steps == no_progress_diagnostic_steps && !no_progress_diagnosed {
                        no_progress_diagnosed = true;
                        let offender = write_call_summary(&tool_calls, &self.tools);
                        let detail = if offender.is_empty() {
                            format!("{no_progress_steps} steps without progress")
                        } else {
                            format!("{no_progress_steps} steps without file change ({offender})")
                        };
                        self.emit_circuit_breaker(
                            event_tx,
                            BreakerKind::NoProgress,
                            BreakerAction::DiagnosticInjected,
                            Some(detail),
                        )
                        .await;
                        self.log_event(
                            event_tx,
                            SessionEvent::UserMessage {
                                source: InputSource::RuntimeContext,
                                content: vec![ContentBlock::Text(NO_PROGRESS_NOTICE.to_string())],
                            },
                        )
                        .await;
                    }
                    if no_progress_steps >= no_progress_fail_steps {
                        let offender = write_call_summary(&tool_calls, &self.tools);
                        let detail = if offender.is_empty() {
                            format!("{no_progress_steps} steps without progress")
                        } else {
                            format!(
                                "{no_progress_steps} write steps without file change ({offender})"
                            )
                        };
                        self.emit_circuit_breaker(
                            event_tx,
                            BreakerKind::NoProgress,
                            BreakerAction::TurnFailed,
                            Some(detail),
                        )
                        .await;
                        let message = if offender.is_empty() {
                            format!("no progress: {} steps without progress", no_progress_steps)
                        } else {
                            format!(
                                "no progress: {} write steps without a file change (last write: {offender})",
                                no_progress_steps
                            )
                        };
                        return Err(TurnError::loop_detected(anyhow!(message)));
                    }
                }
            }

            if tool_calls.is_empty() {
                if self.drain_inbox(event_tx, inbox.as_deref_mut()).await {
                    self.finish_turn_activity(event_tx);
                    return Ok(aborted(event_tx, turn_id));
                }
                if self.apply_pending_steers(event_tx).await {
                    continue;
                }
                let mut reason = None;
                let mut blocked = false;
                if !stop_hook_used {
                    let report = self
                        .run_hook(
                            HookEvent::Stop,
                            HookArgs {
                                turn_id: Some(turn_id),
                                ..HookArgs::default()
                            },
                            event_tx,
                        )
                        .await;
                    blocked = matches!(
                        report.decision,
                        crate::hooks::HookDecision::Deny | crate::hooks::HookDecision::Block
                    );
                    if blocked {
                        reason = Some(report.reason().unwrap_or("blocked by hook").to_string());
                    }
                }
                if reason.is_none() {
                    reason = self.run_turn_stopping(turn_id, step_index);
                    self.emit_loop_updated(event_tx).await;
                }
                if let Some(reason) = reason.as_mut() {
                    if let Some(sample) = toolless_text_tracker.record(&final_text) {
                        let detail = format!(
                            "repeated tool-less reply 3 times without progress (\"{sample}\")"
                        );
                        self.emit_circuit_breaker(
                            event_tx,
                            BreakerKind::StreamRepetition,
                            BreakerAction::TurnFailed,
                            Some(detail.clone()),
                        )
                        .await;
                        return Err(TurnError::loop_detected(anyhow!("loop detected: {detail}")));
                    }
                    if blocked {
                        stop_hook_used = true;
                        if let Some(notice) =
                            self.rollback_after_verify_failure(turn_id, event_tx).await
                        {
                            reason.push_str("\n\n");
                            reason.push_str(&notice);
                        }
                    }
                    self.log_event(
                        event_tx,
                        SessionEvent::UserMessage {
                            source: InputSource::RuntimeContext,
                            content: vec![ContentBlock::Text(reason.clone())],
                        },
                    )
                    .await;
                    continue;
                }
                self.finish_turn_activity(event_tx);
                return Ok(completed(event_tx, turn_id, final_text));
            }
        }

        let message = match self.harness {
            Some(_) => match step_cap {
                Some(_) => format!("Exceeded maximum number of steps per turn ({total_steps})"),
                None => "Exceeded maximum number of steps per turn".to_string(),
            },
            None => format!(
                "Exceeded maximum number of cycles ({})",
                self.config.max_cycles
            ),
        };
        Err(TurnError::step_limit(anyhow!(message)))
    }

    async fn collect_stream(
        &mut self,
        request: ChatRequest,
        options: &ChatOptions,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        clock: &mut TurnClock,
    ) -> Result<CollectedStream, StreamFailure> {
        let _routing_permit = match self
            .harness
            .as_ref()
            .and_then(|harness| harness.routing.clone())
        {
            Some(coordinator) => {
                let provider = crate::routing::provider_of(&self.model);
                self.enter_activity_phase(TurnPhase::RoutingWait, Some(provider.clone()), event_tx);
                let permit = tokio::select! {
                    _ = cancel.cancelled() => return Err(StreamFailure::Cancelled),
                    permit = coordinator.acquire(&provider) => permit,
                };
                match permit {
                    Some(permit) => Some(permit),
                    None => {
                        return Err(StreamFailure::Provider {
                            error: anyhow!("routing coordinator closed"),
                            items: Vec::new(),
                        });
                    }
                }
            }
            None => None,
        };
        let provider_label = self
            .provider
            .clone()
            .unwrap_or_else(|| provider_of(&self.model));
        if let Some(tracker) = &mut self.turn_activity {
            tracker.start_llm_request(provider_label, event_tx);
        }
        let (frame_tx, mut frame_rx) = mpsc::unbounded_channel();
        let wire_sink = Arc::new(activity::WireFrameSink::new(frame_tx));
        let stream_options = options.clone().with_raw_frame_sink_arc(wire_sink.clone());
        let started = Instant::now();
        let mut first_token_at: Option<Instant> = None;
        let mut generation_ms: Option<u64> = None;
        let mut text_detector = super::repetition::StreamRepetitionDetector::new(
            super::repetition::StreamChannel::Text,
        );
        let mut reasoning_detector = super::repetition::StreamRepetitionDetector::new(
            super::repetition::StreamChannel::Reasoning,
        );
        let streamer = self.streamer.clone();
        let mut stream = match clock.remaining() {
            Some(remaining) => tokio::select! {
                _ = cancel.cancelled() => return Err(StreamFailure::Cancelled),
                _ = tokio::time::sleep(remaining) => return Err(StreamFailure::WallClock),
                result = streamer.stream_chat(self.provider.as_deref(), &self.model, request, &stream_options) => {
                    result.map_err(|error| StreamFailure::Provider { error, items: Vec::new() })?
                }
            },
            None if clock.has_deadline() => return Err(StreamFailure::WallClock),
            None => tokio::select! {
                _ = cancel.cancelled() => return Err(StreamFailure::Cancelled),
                result = streamer.stream_chat(self.provider.as_deref(), &self.model, request, &stream_options) => {
                    result.map_err(|error| StreamFailure::Provider { error, items: Vec::new() })?
                }
            },
        };

        let mut text = String::new();
        let mut reasoning = String::new();
        let mut tool_calls: Vec<ToolCall> = Vec::new();
        let mut text_item_id: Option<ItemId> = None;
        let mut reasoning_item_id: Option<ItemId> = None;
        let mut end: Option<StreamEnd> = None;
        let mut events = 0usize;
        let mut frame_rx_closed = false;

        enum LoopPick {
            Stream(Option<Result<ChatStreamEvent>>),
            Frame(Option<activity::WireFrameSample>),
        }

        loop {
            let pick = match clock.remaining() {
                Some(remaining) => tokio::select! {
                    _ = cancel.cancelled() => return Err(StreamFailure::Cancelled),
                    _ = tokio::time::sleep(remaining) => return Err(StreamFailure::WallClock),
                    sample = frame_rx.recv(), if !frame_rx_closed => LoopPick::Frame(sample),
                    next_item = stream.next() => LoopPick::Stream(next_item),
                },
                None if clock.has_deadline() => return Err(StreamFailure::WallClock),
                None => tokio::select! {
                    _ = cancel.cancelled() => return Err(StreamFailure::Cancelled),
                    sample = frame_rx.recv(), if !frame_rx_closed => LoopPick::Frame(sample),
                    next_item = stream.next() => LoopPick::Stream(next_item),
                },
            };
            let next_item = match pick {
                LoopPick::Frame(Some(sample)) => {
                    if let Some(tracker) = &mut self.turn_activity {
                        tracker.note_raw_frame(sample, event_tx);
                    }
                    continue;
                }
                LoopPick::Frame(None) => {
                    frame_rx_closed = true;
                    continue;
                }
                LoopPick::Stream(item) => item,
            };
            match next_item {
                Some(Ok(event)) => {
                    clock.restart();
                    events += 1;
                    match event {
                        ChatStreamEvent::Chunk(chunk) => {
                            if !chunk.content.is_empty() {
                                first_token_at.get_or_insert_with(Instant::now);
                                if let Some(tracker) = &mut self.turn_activity {
                                    tracker.sync_stream_probe(wire_sink.snapshot(None));
                                    tracker.note_first_token(started.elapsed().as_millis() as u64);
                                    tracker.note_provider_event(
                                        TurnPhase::LlmStreaming,
                                        Some("text".to_string()),
                                        event_tx,
                                    );
                                }
                                text.push_str(&chunk.content);
                                if let Some(hit) = text_detector.push(&chunk.content) {
                                    let items = [reasoning_item_id.clone(), text_item_id.clone()]
                                        .into_iter()
                                        .flatten()
                                        .collect();
                                    return Err(StreamFailure::RepetitionLoop { hit, items });
                                }
                                let item_id =
                                    text_item_id.get_or_insert_with(|| start_text_item(event_tx));
                                let _ = event_tx.send(AgentEvent::ItemDelta {
                                    item_id: item_id.clone(),
                                    delta: ItemDelta::AgentText(chunk.content),
                                });
                            }
                        }
                        ChatStreamEvent::ReasoningChunk(chunk) => {
                            if !chunk.content.is_empty() {
                                first_token_at.get_or_insert_with(Instant::now);
                                if let Some(tracker) = &mut self.turn_activity {
                                    tracker.sync_stream_probe(wire_sink.snapshot(None));
                                    tracker.note_first_token(started.elapsed().as_millis() as u64);
                                    tracker.note_provider_event(
                                        TurnPhase::LlmStreaming,
                                        Some("reasoning".to_string()),
                                        event_tx,
                                    );
                                }
                                reasoning.push_str(&chunk.content);
                                if let Some(hit) = reasoning_detector.push(&chunk.content) {
                                    let items = [reasoning_item_id.clone(), text_item_id.clone()]
                                        .into_iter()
                                        .flatten()
                                        .collect();
                                    return Err(StreamFailure::RepetitionLoop { hit, items });
                                }
                                let item_id = reasoning_item_id
                                    .get_or_insert_with(|| start_reasoning_item(event_tx));
                                let _ = event_tx.send(AgentEvent::ItemDelta {
                                    item_id: item_id.clone(),
                                    delta: ItemDelta::ReasoningSummary(chunk.content),
                                });
                            }
                        }
                        ChatStreamEvent::End(stream_end) => {
                            generation_ms = first_token_at
                                .map(|at| at.elapsed().as_millis() as u64)
                                .or(generation_ms);
                            if let Some(tracker) = &mut self.turn_activity {
                                tracker.sync_stream_probe(wire_sink.snapshot(None));
                                if let Some(phase) = tracker.current_phase() {
                                    let detail = tracker.current_detail();
                                    tracker.note_provider_event(phase, detail, event_tx);
                                }
                            }
                            end = Some(stream_end);
                        }
                        ChatStreamEvent::ToolCallChunk(chunk) => {
                            first_token_at.get_or_insert_with(Instant::now);
                            if let Some(tracker) = &mut self.turn_activity {
                                tracker.sync_stream_probe(wire_sink.snapshot(None));
                                tracker.note_first_token(started.elapsed().as_millis() as u64);
                                let detail = (!chunk.tool_call.fn_name.is_empty())
                                    .then(|| chunk.tool_call.fn_name.clone());
                                tracker.note_provider_event(
                                    TurnPhase::LlmToolArgs,
                                    detail,
                                    event_tx,
                                );
                            }
                            if let Some(existing) = tool_calls
                                .iter_mut()
                                .find(|call| call.call_id == chunk.tool_call.call_id)
                            {
                                *existing = chunk.tool_call;
                            } else {
                                tool_calls.push(chunk.tool_call);
                            }
                        }
                        ChatStreamEvent::Start => {}
                        ChatStreamEvent::ThoughtSignatureChunk(_) | ChatStreamEvent::Heartbeat => {
                            if let Some(tracker) = &mut self.turn_activity {
                                let (phase, detail) = match tracker.current_phase() {
                                    None
                                    | Some(TurnPhase::LlmConnecting | TurnPhase::LlmWaiting) => {
                                        (TurnPhase::LlmWaiting, tracker.current_detail())
                                    }
                                    Some(active) => (active, tracker.current_detail()),
                                };
                                tracker.note_provider_event(phase, detail, event_tx);
                            }
                        }
                    }
                }
                Some(Err(error)) => {
                    let items = [reasoning_item_id.clone(), text_item_id.clone()]
                        .into_iter()
                        .flatten()
                        .collect();
                    return Err(StreamFailure::Provider { error, items });
                }
                None => {
                    generation_ms = first_token_at
                        .map(|at| at.elapsed().as_millis() as u64)
                        .or(generation_ms);
                    if let Some(tracker) = &mut self.turn_activity {
                        tracker.sync_stream_probe(wire_sink.snapshot(None));
                    }
                    break;
                }
            }
        }

        if let Some(hit) = text_detector
            .finish()
            .or_else(|| reasoning_detector.finish())
        {
            let items = [reasoning_item_id.clone(), text_item_id.clone()]
                .into_iter()
                .flatten()
                .collect();
            return Err(StreamFailure::RepetitionLoop { hit, items });
        }

        let end = end.unwrap_or_default();
        if reasoning.is_empty()
            && let Some(captured) = end.captured_reasoning_content.as_deref()
            && !captured.is_empty()
        {
            reasoning = captured.to_string();
        }
        let has_content = !text.is_empty()
            || !reasoning.is_empty()
            || !tool_calls.is_empty()
            || end
                .captured_first_text()
                .is_some_and(|text| !text.is_empty())
            || end
                .captured_tool_calls()
                .is_some_and(|calls| !calls.is_empty());
        let produced_completion_tokens = end
            .captured_usage
            .as_ref()
            .and_then(|usage| usage.completion_tokens)
            .is_some_and(|tokens| tokens > 0);
        if !has_content && !produced_completion_tokens {
            let (detail, retryable) = empty_stream_report(
                &self.model,
                end.captured_stop_reason.as_ref(),
                events,
                started.elapsed(),
            );
            return Err(StreamFailure::EmptyStream { detail, retryable });
        }

        let (cache_read_reported, cache_write_reported) = wire_sink.cache_reported();
        Ok(CollectedStream {
            end,
            text,
            reasoning,
            tool_calls,
            text_item_id,
            reasoning_item_id,
            generation_ms,
            cache_read_reported,
            cache_write_reported,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn request_step(
        &mut self,
        tools: &[Tool],
        options: &ChatOptions,
        flex_mode: FlexWireMode,
        flex_allowed: &mut bool,
        final_step: bool,
        event_tx: &mpsc::UnboundedSender<AgentEvent>,
        cancel: &CancellationToken,
        clock: &mut TurnClock,
    ) -> Result<CollectedStream, StepFailure> {
        let mut overflow_retried = false;
        let mut transient_failures = 0usize;
        let mut repetition_retries = 0usize;
        let mut use_flex = *flex_allowed;
        let mut flex_transient_failures = 0usize;

        loop {
            let mut messages = self.request_messages();
            if options.cache_control.is_some() {
                apply_rolling_cache_breakpoints(&mut messages);
            }
            let mut request = ChatRequest::new(messages);
            let system_prompt = self.effective_system_prompt();
            if !system_prompt.is_empty() {
                request = request.with_system(system_prompt);
            }
            if !final_step && !tools.is_empty() {
                request = request.with_tools(tools.to_vec());
            }
            let attempt_options = if use_flex {
                apply_flex_options(options.clone(), flex_mode)
            } else {
                options.clone()
            };

            let collected = self
                .collect_stream(request, &attempt_options, event_tx, cancel, clock)
                .await;

            match collected {
                Ok(collected) => return Ok(collected),
                Err(StreamFailure::Cancelled) => return Err(StepFailure::Cancelled),
                Err(StreamFailure::WallClock) => {
                    return Err(StepFailure::Error(clock.wall_clock_error()));
                }
                Err(StreamFailure::RepetitionLoop { hit, items }) => {
                    discard_partial_items(event_tx, &items);
                    let summary = hit.summary();
                    self.log_event(
                        event_tx,
                        SessionEvent::AssistantAttempt {
                            provider: provider_of(&self.model),
                            model: self.model.clone(),
                            error: summary.clone(),
                            usage: Usage::default(),
                        },
                    )
                    .await;
                    if repetition_retries == 0 {
                        repetition_retries += 1;
                        self.emit_circuit_breaker(
                            event_tx,
                            BreakerKind::StreamRepetition,
                            BreakerAction::DiagnosticInjected,
                            Some(summary),
                        )
                        .await;
                        if self.harness.is_some() {
                            self.log_event(
                                event_tx,
                                SessionEvent::UserMessage {
                                    source: InputSource::RuntimeContext,
                                    content: vec![ContentBlock::Text(
                                        STREAM_REPETITION_NOTICE.to_string(),
                                    )],
                                },
                            )
                            .await;
                        } else {
                            self.chat_history
                                .push(ChatMessage::user(STREAM_REPETITION_NOTICE));
                        }
                        continue;
                    }
                    self.emit_circuit_breaker(
                        event_tx,
                        BreakerKind::StreamRepetition,
                        BreakerAction::TurnFailed,
                        Some(summary.clone()),
                    )
                    .await;
                    return Err(StepFailure::Error(TurnError::loop_detected(anyhow!(
                        "loop detected: {summary}"
                    ))));
                }
                Err(StreamFailure::EmptyStream { detail, retryable }) => {
                    self.log_event(
                        event_tx,
                        SessionEvent::AssistantAttempt {
                            provider: provider_of(&self.model),
                            model: self.model.clone(),
                            error: detail.clone(),
                            usage: Usage::default(),
                        },
                    )
                    .await;

                    if retryable && transient_failures + 1 < MAX_PROVIDER_ATTEMPTS {
                        transient_failures += 1;
                        if use_flex {
                            flex_transient_failures += 1;
                            if flex_transient_failures >= 2 {
                                use_flex = false;
                            }
                        }
                        let delay = provider_backoff_with_jitter(transient_failures);
                        if let Some(tracker) = &mut self.turn_activity {
                            tracker.record_llm_retry(&detail);
                        }
                        self.enter_activity_phase(
                            TurnPhase::LlmRetrying,
                            Some(format!(
                                "{}/{MAX_PROVIDER_ATTEMPTS} ({:.1}s)",
                                transient_failures + 1,
                                delay.as_secs_f64()
                            )),
                            event_tx,
                        );
                        sleep_for_retry(delay, cancel, *clock).await?;
                        continue;
                    }

                    let error = anyhow::Error::msg(detail);
                    return Err(StepFailure::Error(if retryable {
                        TurnError::transient_provider(error)
                    } else {
                        TurnError::provider(error)
                    }));
                }
                Err(StreamFailure::Provider { error, items }) if items.is_empty() => {
                    let message = format!("{error:#}");
                    let status = provider_error_status(&error);
                    let recoverable = self.harness.is_some() && is_context_overflow(&message);
                    self.log_event(
                        event_tx,
                        SessionEvent::AssistantAttempt {
                            provider: provider_of(&self.model),
                            model: self.model.clone(),
                            error: message.clone(),
                            usage: Usage::default(),
                        },
                    )
                    .await;

                    if use_flex && is_flex_unsupported_error(status, &message) {
                        use_flex = false;
                        *flex_allowed = false;
                        continue;
                    }

                    if recoverable && !overflow_retried {
                        overflow_retried = true;
                        let compacted = match self
                            .run_compaction(
                                CompactionTrigger::ContextOverflow,
                                event_tx,
                                cancel,
                                Some(*clock),
                                None,
                                None,
                            )
                            .await
                        {
                            Ok(compacted) => compacted,
                            Err(error) => return Err(StepFailure::Error(error)),
                        };
                        if compacted {
                            continue;
                        }
                    }

                    let transient = !recoverable && is_transient_provider_error(&error, &message);
                    if transient && transient_failures + 1 < MAX_PROVIDER_ATTEMPTS {
                        transient_failures += 1;
                        if use_flex {
                            flex_transient_failures += 1;
                            if flex_transient_failures >= 2 {
                                use_flex = false;
                            }
                        }
                        let delay = provider_retry_delay(status, &message, transient_failures);
                        if let Some(tracker) = &mut self.turn_activity {
                            tracker.record_llm_retry(&message);
                        }
                        self.enter_activity_phase(
                            TurnPhase::LlmRetrying,
                            Some(format!(
                                "{}/{MAX_PROVIDER_ATTEMPTS} ({:.1}s)",
                                transient_failures + 1,
                                delay.as_secs_f64()
                            )),
                            event_tx,
                        );
                        sleep_for_retry(delay, cancel, *clock).await?;
                        continue;
                    }

                    let error = if recoverable {
                        TurnError::context_overflow(error)
                    } else if transient {
                        TurnError::transient_provider(error)
                    } else {
                        TurnError::provider(error)
                    };
                    return Err(StepFailure::Error(error));
                }
                Err(StreamFailure::Provider { error, items }) => {
                    let message = format!("{error:#}");
                    let status = provider_error_status(&error);
                    self.log_event(
                        event_tx,
                        SessionEvent::AssistantAttempt {
                            provider: provider_of(&self.model),
                            model: self.model.clone(),
                            error: message.clone(),
                            usage: Usage::default(),
                        },
                    )
                    .await;

                    let transient = is_transient_provider_error(&error, &message);
                    if transient {
                        discard_partial_items(event_tx, &items);
                        if transient_failures + 1 < MAX_PROVIDER_ATTEMPTS {
                            transient_failures += 1;
                            if use_flex {
                                flex_transient_failures += 1;
                                if flex_transient_failures >= 2 {
                                    use_flex = false;
                                }
                            }
                            let delay = provider_retry_delay(status, &message, transient_failures);
                            if let Some(tracker) = &mut self.turn_activity {
                                tracker.record_llm_retry(&message);
                            }
                            self.enter_activity_phase(
                                TurnPhase::LlmRetrying,
                                Some(format!(
                                    "{}/{MAX_PROVIDER_ATTEMPTS} ({:.1}s)",
                                    transient_failures + 1,
                                    delay.as_secs_f64()
                                )),
                                event_tx,
                            );
                            sleep_for_retry(delay, cancel, *clock).await?;
                            continue;
                        }
                    }

                    return Err(StepFailure::Error(if transient {
                        TurnError::transient_provider(error)
                    } else {
                        TurnError::provider(error)
                    }));
                }
            }
        }
    }
}

async fn sleep_for_retry(
    delay: Duration,
    cancel: &CancellationToken,
    clock: TurnClock,
) -> Result<(), StepFailure> {
    if let Some(remaining) = clock.remaining() {
        if remaining.is_zero() {
            return Err(StepFailure::Error(clock.wall_clock_error()));
        }
        let capped = delay.min(remaining);
        tokio::select! {
            _ = cancel.cancelled() => return Err(StepFailure::Cancelled),
            _ = tokio::time::sleep(capped) => {}
        }
        if delay >= remaining {
            return Err(StepFailure::Error(clock.wall_clock_error()));
        }
        return Ok(());
    }
    if clock.has_deadline() {
        return Err(StepFailure::Error(clock.wall_clock_error()));
    }
    tokio::select! {
        _ = cancel.cancelled() => Err(StepFailure::Cancelled),
        _ = tokio::time::sleep(delay) => Ok(()),
    }
}

fn sum_tool_schema_tokens(definitions: &[ToolDefinition]) -> u64 {
    definitions
        .iter()
        .map(|definition| {
            estimate_tokens(&definition.name)
                + estimate_tokens(&definition.description)
                + estimate_tokens(&definition.parameters.to_string())
        })
        .sum()
}

impl MultiTurnAgent {
    fn resolved_tool_schemas(&mut self, plan_mode: bool) -> (Vec<Tool>, u64) {
        let definitions = self.tool_definitions(plan_mode);
        if let Some(cached) = self
            .tool_schema_cache
            .as_ref()
            .filter(|cached| cached.plan_mode == plan_mode && cached.definitions == definitions)
        {
            return (cached.genai_tools.clone(), cached.schema_tokens);
        }
        let genai_tools: Vec<Tool> = definitions.iter().map(ToolDefinition::to_genai).collect();
        let schema_tokens = sum_tool_schema_tokens(&definitions);
        self.tool_schema_cache = Some(super::CachedToolSchemas {
            plan_mode,
            definitions,
            genai_tools: genai_tools.clone(),
            schema_tokens,
        });
        (genai_tools, schema_tokens)
    }
}

pub(super) fn apply_rolling_cache_breakpoints(messages: &mut [ChatMessage]) {
    let candidate_indices: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, msg)| matches!(msg.role, ChatRole::User | ChatRole::Tool))
        .map(|(idx, _)| idx)
        .collect();
    let start = candidate_indices.len().saturating_sub(2);
    for &idx in &candidate_indices[start..] {
        let options = messages[idx]
            .options
            .clone()
            .unwrap_or_default()
            .with_cache_control(CacheControl::Ephemeral);
        messages[idx].options = Some(options);
    }
}
