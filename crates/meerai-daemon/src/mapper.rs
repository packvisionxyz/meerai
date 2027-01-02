use std::collections::BTreeMap;

use http::StatusCode;
use meerai_agents::{
    ApprovalRequest, QuestionAnswer, QuestionPrompt, QuestionRequest, RewindScope,
};
use meerai_common::settings::{
    ContextSettings, EffortLevel, SandboxSettings, ServiceTier, SessionSettings, Temperature,
    ThemeSettings,
};
use meerai_core::EffectClass;
use meerai_host::{
    Backend, ChatGptLoginStatus, DiffRowKind, FileChangeEntry, FileDiffView, ForgetModel,
    HostAuthKind, HostDefinitionsDiagnostics, HostError, HostInfoSnapshot, HostMcpAuthEvent,
    HostMcpAuthKind, HostMcpAuthStatus, HostMcpServerInfo, HostProvidersSnapshot,
    HostSettingsUpdate, InstalledPack, LiveEntry, LiveSessionDetail, LiveSessionSummary,
    ModelRoute, ProjectMemory, PromptSourceKind, RegistryEventKind, RegistrySnapshot,
    ResolvedThemeHex, SearchMatch, SearchMode, SearchPreview, SessionStatus as HostSessionStatus,
    StreamProbe, TurnActivity, TurnMetricsSnapshot, TurnPhase, UnifiedLine, UnifiedLineKind,
    UsageStatsSnapshot,
};
use meerai_policy::ApprovalMode;
use meerai_protocol::{
    AcpPresetDto, AgentInfoDto, ApiError, ApiErrorCode, ApprovalDecisionDto, ApprovalKindDto,
    ApprovalModeDto, ApprovalRequestDto, AuthKindDto, BackendKind, ChatGptLoginStateDto,
    ContextBreakdownDto, ContextSettingsDto, DefinitionInfoDto, DefinitionsDiagnosticsDto,
    DiffCellDto, DiffRowDto, DiffRowKindDto, EffectClassDto, EffortDto, FileChangeDto,
    FileDiffResponse, GpuDeviceInfoDto, GrantScopeDto, HfDownloadDetectedFilesDto,
    HfDownloadProgressDto, HfDownloadStatusDto, HfGgufVariantDto, HfLibraryResponse,
    HfLocalModelDto, HfMmprojFileDto, HfRepoInspectionDto, HostInfoDto, LlamaServerConfigResponse,
    LlamaServerPresetModelDto, LlamaServerStatusDto, LocalRuntimeAvailabilityDto, LoopDto,
    LoopItemDto, LoopItemStatusDto, LoopPhaseDto, McpAuthKindDto, McpAuthStateDto,
    McpAuthStatusDto, McpServerInfoDto, MemoryDto, MlxKvQuantDto, MlxServerOptionsDto,
    MlxServerStatusDto, ModelItemDto, OpenRouterConfigDto, OpenRouterSortDto, PackDto,
    ProbedModelDto, PromptSourceKindDto, ProviderExtensionDto, ProviderItemDto, ProvidersResponse,
    QuestionAnswerDto, QuestionOptionDto, QuestionPromptDto, QuestionRequestDto, RewindScopeDto,
    RouteDto, SandboxNetworkSettingsDto, SandboxSettingsDto, SearchModeDto, ServiceTierDto,
    SessionDetailDto, SessionSettingsDto, SessionStatus, SessionSummaryDto, SettingsSnapshotDto,
    ShadowedDefinitionDto, ShellRunDto, SkillInfoDto, SnapshotResponse, StreamProbeDto,
    SystemHardwareProfileDto, ThemeOverrideDto, ThemeTokensDto, TranscriptEntryDto,
    TurnActivityDto, TurnMetricsDto, TurnPhaseDto, UnifiedLineDto, UnifiedLineKindDto,
    UpdateSettingsRequest, UsageDto, ViewEvent, WorkspacePreviewLineDto, WorkspacePreviewResponse,
    WorkspaceSearchMatchDto, WorkspaceSearchResponse,
};
use meerai_session::replay::{
    ReplayEntry, ToolCallStatus, replay_from_events, session_timing_from_events,
    session_usage_from_events,
};
use meerai_session::{ApprovalDecision, ApprovalKind, GrantScope, LoggedEvent};

pub fn map_snapshot(
    snapshot: RegistrySnapshot,
    host_info: Option<HostInfoSnapshot>,
) -> SnapshotResponse {
    SnapshotResponse {
        event_id: snapshot.event_id,
        active_session_id: snapshot.active_session_id.map(|id| id.to_string()),
        sessions: snapshot.sessions.into_iter().map(map_summary).collect(),
        active_session: snapshot.active_session.map(map_detail),
        file_changes: snapshot
            .file_changes
            .into_iter()
            .map(map_file_change)
            .collect(),
        host_info: host_info.map(map_host_info),
    }
}

pub fn map_summary(summary: LiveSessionSummary) -> SessionSummaryDto {
    SessionSummaryDto {
        id: summary.session_id.to_string(),
        title: summary.title,
        backend: map_backend(summary.backend),
        provider: summary.provider,
        model: summary.model,
        approval_mode: map_approval_mode(summary.approval_mode),
        status: map_status(summary.status),
        active_turn_id: summary.active_turn_id.map(|id| id.to_string()),
        active_tool: summary.active_tool,
        turn_started_at_ms: summary.turn_started_at_ms,
        user_shell_running: summary.user_shell_running,
        effort: summary.effort.map(map_effort),
        temperature: summary
            .temperature
            .and_then(meerai_common::settings::Temperature::effective),
        transient: summary.transient,
        shell_runs: summary
            .shell_runs
            .into_iter()
            .map(|run| ShellRunDto {
                id: run.id,
                command: run.command,
                started_at_ms: run.started_at_ms,
            })
            .collect(),
        cwd: summary.cwd,
    }
}

pub fn map_detail(detail: LiveSessionDetail) -> SessionDetailDto {
    SessionDetailDto {
        summary: map_summary(detail.summary),
        entries: detail.entries.into_iter().map(map_entry).collect(),
        streaming_item_id: detail.streaming_item_id,
        streaming_text: detail.streaming_text,
        streaming_reasoning: detail.streaming_reasoning,
        pending_approvals: detail
            .pending_approvals
            .into_iter()
            .map(map_approval_request)
            .collect(),
        pending_questions: detail
            .pending_questions
            .into_iter()
            .map(map_question_request)
            .collect(),
        usage: map_usage(detail.usage),
        metrics: map_metrics(detail.metrics),
        context: detail.context.map(map_context_breakdown),
        loop_state: detail.loop_state.map(map_loop),
        turn_activity: detail.turn_activity.map(map_turn_activity),
    }
}

pub(crate) fn map_loop(state: meerai_session::LoopState) -> LoopDto {
    LoopDto {
        objective: state.objective,
        done_when: state.done_when,
        constraints: state.constraints,
        items: state
            .items
            .into_iter()
            .map(|item| LoopItemDto {
                id: item.id,
                text: item.text,
                expect: item.expect,
                status: match item.status {
                    meerai_session::LoopItemStatus::Open => LoopItemStatusDto::Open,
                    meerai_session::LoopItemStatus::Done => LoopItemStatusDto::Done,
                    meerai_session::LoopItemStatus::Failed => LoopItemStatusDto::Failed,
                },
                action: item.action,
                observation: item.observation,
            })
            .collect(),
        phase: match state.phase {
            meerai_session::LoopPhase::Plan => LoopPhaseDto::Plan,
            meerai_session::LoopPhase::Act => LoopPhaseDto::Act,
            meerai_session::LoopPhase::Observe => LoopPhaseDto::Observe,
            meerai_session::LoopPhase::Adjust => LoopPhaseDto::Adjust,
        },
        current: state.current,
        rounds: state.rounds,
        turns: state.turns,
    }
}

pub fn map_memory(memory: ProjectMemory) -> MemoryDto {
    MemoryDto {
        id: memory.id,
        project_root: memory.project_root,
        kind: memory.kind.as_str().to_string(),
        title: memory.title,
        body: memory.body,
        source_session_id: memory.source_session_id,
        pinned: memory.pinned,
        created_at_ms: memory.created_at_ms,
        updated_at_ms: memory.updated_at_ms,
    }
}

pub fn map_route(route: ModelRoute) -> RouteDto {
    RouteDto {
        task_type: route.task_type.as_key(),
        provider: route.provider,
        model: route.model,
        effort: route.effort,
        max_tokens_per_turn: route.max_tokens_per_turn,
        max_cost_usd: route.max_cost_usd,
        max_concurrency: route.max_concurrency,
    }
}

pub fn map_pack(pack: InstalledPack) -> PackDto {
    PackDto {
        id: pack.id,
        source_kind: pack.source_kind.as_str().to_string(),
        source_uri: pack.source_uri,
        pinned_rev: pack.pinned_rev,
        enabled: pack.enabled,
        trusted: pack.trusted,
    }
}

pub fn map_definitions(diagnostics: HostDefinitionsDiagnostics) -> DefinitionsDiagnosticsDto {
    let map = |info: meerai_host::HostDefinitionInfo| DefinitionInfoDto {
        id: info.id,
        kind: info.kind,
        source: info.source,
        path: info.path,
        description: info.description,
        model_invocable: info.model_invocable,
        mode: info.mode,
        token_estimate: info.token_estimate,
        warnings: info.warnings,
        supporting_files: info.supporting_files,
    };
    DefinitionsDiagnosticsDto {
        agents: diagnostics.agents.into_iter().map(map).collect(),
        skills: diagnostics.skills.into_iter().map(map).collect(),
        warnings: diagnostics.warnings,
        shadows: diagnostics
            .shadows
            .into_iter()
            .map(|shadow| ShadowedDefinitionDto {
                id: shadow.id,
                kind: shadow.kind,
                source: shadow.source,
                path: shadow.path,
                kept_source: shadow.kept_source,
                kept_path: shadow.kept_path,
            })
            .collect(),
    }
}

pub fn map_context_breakdown(breakdown: meerai_session::ContextBreakdown) -> ContextBreakdownDto {
    ContextBreakdownDto {
        context_window_tokens: breakdown.context_window_tokens,
        high_watermark_tokens: breakdown.high_watermark_tokens,
        estimated_total_tokens: breakdown.estimated_total_tokens,
        system_prompt_tokens: breakdown.system_prompt_tokens,
        tool_schemas_tokens: breakdown.tool_schemas_tokens,
        memory_tokens: breakdown.memory_tokens,
        user_messages_tokens: breakdown.user_messages_tokens,
        assistant_tokens: breakdown.assistant_tokens,
        tool_results_tokens: breakdown.tool_results_tokens,
        reasoning_tokens: breakdown.reasoning_tokens,
        compaction_summary_tokens: breakdown.compaction_summary_tokens,
        spilled_blob_count: breakdown.spilled_blob_count,
        cleared_tool_results_count: breakdown.cleared_tool_results_count,
        pinned_turn_ids: breakdown
            .pinned_turn_ids
            .into_iter()
            .map(|turn| turn.to_string())
            .collect(),
        turns_in_verbatim_window: breakdown.turns_in_verbatim_window,
        turn_ids: breakdown
            .turn_ids
            .into_iter()
            .map(|turn| turn.to_string())
            .collect(),
        verbatim_window_turns: breakdown.verbatim_window_turns,
        reasoning_pruning: breakdown.reasoning_pruning,
        clear_old_tool_results: breakdown.clear_old_tool_results,
        spilled_blobs: breakdown.spilled_blobs,
        last_prompt_cached_tokens: breakdown.last_prompt_cached_tokens,
    }
}

fn map_prompt_source(source: Option<PromptSourceKind>) -> Option<PromptSourceKindDto> {
    source.map(|s| match s {
        PromptSourceKind::User => PromptSourceKindDto::User,
        PromptSourceKind::Chain => PromptSourceKindDto::Chain,
        PromptSourceKind::Schedule => PromptSourceKindDto::Schedule,
        PromptSourceKind::Webhook => PromptSourceKindDto::Webhook,
    })
}

pub fn map_entry(entry: LiveEntry) -> TranscriptEntryDto {
    match entry {
        LiveEntry::User {
            id,
            turn_id,
            text,
            at_ms,
            source,
        } => TranscriptEntryDto::User {
            id,
            turn_id: turn_id.map(|t| t.to_string()),
            text,
            at_ms,
            source: map_prompt_source(source),
        },
        LiveEntry::Assistant {
            id,
            text,
            reasoning,
            at_ms,
        } => TranscriptEntryDto::Assistant {
            id,
            text,
            reasoning,
            at_ms,
        },
        LiveEntry::System { id, text } => TranscriptEntryDto::System { id, text },
        LiveEntry::Error { id, message } => TranscriptEntryDto::Error { id, message },
        LiveEntry::ToolCall {
            id,
            name,
            args,
            status,
            output,
            edit_diff,
        } => TranscriptEntryDto::ToolCall {
            id,
            name,
            args,
            status,
            output,
            edit_diff: edit_diff.map(|lines| lines.into_iter().map(map_unified_line).collect()),
        },
        LiveEntry::Subagent {
            id,
            name,
            agent,
            status,
            report,
            child_session_id,
            model,
            approval_mode,
            steps_used,
            max_steps,
            usage,
            est_cost_usd,
            active_tool,
        } => TranscriptEntryDto::Subagent {
            id,
            name,
            agent,
            status,
            report,
            child_session_id,
            model,
            approval_mode,
            steps_used,
            max_steps,
            usage: UsageDto {
                prompt_tokens: usage.prompt_tokens,
                completion_tokens: usage.completion_tokens,
                total_tokens: usage.total_tokens,
                cached_tokens: usage.cached_tokens,
                cache_creation_tokens: usage.cache_creation_tokens,
                est_cost_usd,
            },
            est_cost_usd,
            active_tool,
        },
        LiveEntry::Question {
            id,
            questions,
            answers,
            resolved,
        } => TranscriptEntryDto::Question {
            id,
            questions: questions.into_iter().map(map_question_prompt).collect(),
            answers: answers.map(|list| list.into_iter().map(map_question_answer).collect()),
            resolved,
        },
    }
}

pub fn map_stored_events(
    events: &[LoggedEvent],
) -> (Vec<TranscriptEntryDto>, UsageDto, TurnMetricsDto) {
    let entries = replay_from_events(events)
        .into_iter()
        .enumerate()
        .map(|(idx, entry)| match entry {
            ReplayEntry::User { text, at_ms } => TranscriptEntryDto::User {
                id: format!("stored-{idx}"),
                turn_id: None,
                text,
                at_ms,
                source: None,
            },
            ReplayEntry::Assistant {
                text,
                reasoning,
                at_ms,
            } => TranscriptEntryDto::Assistant {
                id: format!("stored-{idx}"),
                text,
                reasoning,
                at_ms,
            },
            ReplayEntry::ToolCall(tc) => TranscriptEntryDto::ToolCall {
                id: tc.call_id,
                edit_diff: meerai_host::diff::tool_edit_diff(
                    &tc.name,
                    &tc.args,
                    tc.output.as_deref(),
                )
                .map(|lines| lines.into_iter().map(map_unified_line).collect()),
                name: tc.name,
                args: tc.args,
                status: match tc.status {
                    ToolCallStatus::Proposed => "proposed",
                    ToolCallStatus::Running => "running",
                    ToolCallStatus::Succeeded => "succeeded",
                    ToolCallStatus::Failed => "failed",
                    ToolCallStatus::Stopped => "stopped",
                    ToolCallStatus::Cancelled => "cancelled",
                }
                .to_string(),
                output: tc.output,
            },
            ReplayEntry::Subagent(sub) => TranscriptEntryDto::Subagent {
                id: sub.id,
                name: sub.name,
                agent: sub.agent,
                status: match sub.status {
                    ToolCallStatus::Proposed => "proposed",
                    ToolCallStatus::Running => "running",
                    ToolCallStatus::Succeeded => "succeeded",
                    ToolCallStatus::Failed => "failed",
                    ToolCallStatus::Stopped => "stopped",
                    ToolCallStatus::Cancelled => "cancelled",
                }
                .to_string(),
                report: sub.report,
                child_session_id: sub.child_session_id,
                model: None,
                approval_mode: "ask".to_string(),
                steps_used: 0,
                max_steps: 0,
                usage: UsageDto::default(),
                est_cost_usd: None,
                active_tool: None,
            },
            ReplayEntry::Question(q) => {
                let (answers, resolved) = match q.state {
                    meerai_session::QuestionResolution::Pending => (None, false),
                    meerai_session::QuestionResolution::Answered(list) => (
                        Some(list.into_iter().map(map_question_answer).collect()),
                        true,
                    ),
                    meerai_session::QuestionResolution::Dismissed => (None, true),
                };
                TranscriptEntryDto::Question {
                    id: q.request_id,
                    questions: q.questions.into_iter().map(map_question_prompt).collect(),
                    answers,
                    resolved,
                }
            }
            ReplayEntry::System { text } => TranscriptEntryDto::System {
                id: format!("stored-{idx}"),
                text,
            },
        })
        .collect();
    let usage = match session_usage_from_events(events) {
        Some(u) => UsageDto {
            prompt_tokens: u.prompt_tokens,
            completion_tokens: u.completion_tokens,
            total_tokens: u.total_tokens,
            cached_tokens: u.cached_tokens,
            cache_creation_tokens: u.cache_creation_tokens,
            est_cost_usd: None,
        },
        None => UsageDto::default(),
    };
    let (last_turn_ms, tokens_per_sec) = session_timing_from_events(events);
    let metrics = TurnMetricsDto {
        session_prompt_tokens: usage.prompt_tokens.unwrap_or(0).max(0) as u64,
        session_completion_tokens: usage.completion_tokens.unwrap_or(0).max(0) as u64,
        session_total_tokens: usage
            .total_tokens
            .map(|total| total.max(0) as u64)
            .unwrap_or(
                usage.prompt_tokens.unwrap_or(0).max(0) as u64
                    + usage.completion_tokens.unwrap_or(0).max(0) as u64,
            ),
        session_cached_tokens: usage.cached_tokens.unwrap_or(0).max(0) as u64,
        session_cache_creation_tokens: usage.cache_creation_tokens.unwrap_or(0).max(0) as u64,
        last_turn_ms,
        tokens_per_sec,
        ..TurnMetricsDto::default()
    };
    (entries, usage, metrics)
}

pub fn map_view_event(kind: RegistryEventKind) -> ViewEvent {
    match kind {
        RegistryEventKind::SessionOpened { session } => ViewEvent::SessionOpened {
            session: map_summary(session),
        },
        RegistryEventKind::SessionUpdated { session } => ViewEvent::SessionUpdated {
            session: map_summary(session),
        },
        RegistryEventKind::WorkspaceChanged {
            session_id,
            path,
            carry,
        } => ViewEvent::WorkspaceChanged {
            session_id: session_id.to_string(),
            path,
            carry,
        },
        RegistryEventKind::ContextUpdated {
            session_id,
            breakdown,
        } => ViewEvent::ContextUpdated {
            session_id: session_id.to_string(),
            breakdown: map_context_breakdown(breakdown),
        },
        RegistryEventKind::LoopUpdated { session_id, state } => ViewEvent::LoopUpdated {
            session_id: session_id.to_string(),
            state: map_loop(state),
        },
        RegistryEventKind::TurnActivityUpdated {
            session_id,
            activity,
        } => ViewEvent::TurnActivityUpdated {
            session_id: session_id.to_string(),
            activity: map_turn_activity(activity),
        },
        RegistryEventKind::SessionActivated { session_id } => ViewEvent::SessionActivated {
            session_id: session_id.to_string(),
        },
        RegistryEventKind::SessionClosed {
            session_id,
            next_active_session_id,
        } => ViewEvent::SessionClosed {
            session_id: session_id.to_string(),
            next_active_session_id: next_active_session_id.map(|id| id.to_string()),
        },
        RegistryEventKind::SessionReset { session_id } => ViewEvent::SessionReset {
            session_id: session_id.to_string(),
        },
        RegistryEventKind::SessionRewound {
            session_id,
            turn_id,
            scope,
            restored,
            error,
            entries,
            restored_prompt,
        } => ViewEvent::SessionRewound {
            session_id: session_id.to_string(),
            turn_id: turn_id.to_string(),
            scope: map_rewind_scope(scope),
            restored,
            error,
            entries: entries.map(|list| list.into_iter().map(map_entry).collect()),
            restored_prompt,
        },
        RegistryEventKind::TurnStarted {
            session_id,
            turn_id,
            model,
        } => ViewEvent::TurnStarted {
            session_id: session_id.to_string(),
            turn_id: turn_id.to_string(),
            model,
        },
        RegistryEventKind::UserPromptSubmitted {
            session_id,
            entry_id,
            text,
            source,
        } => ViewEvent::UserPromptSubmitted {
            session_id: session_id.to_string(),
            entry_id,
            text,
            source: map_prompt_source(source),
        },
        RegistryEventKind::TextDelta {
            session_id,
            item_id,
            delta,
        } => ViewEvent::TextDelta {
            session_id: session_id.to_string(),
            item_id,
            delta,
        },
        RegistryEventKind::ReasoningDelta {
            session_id,
            item_id,
            delta,
        } => ViewEvent::ReasoningDelta {
            session_id: session_id.to_string(),
            item_id,
            delta,
        },
        RegistryEventKind::StreamDiscarded { session_id } => ViewEvent::StreamDiscarded {
            session_id: session_id.to_string(),
        },
        RegistryEventKind::EntryCompleted { session_id, entry } => ViewEvent::EntryCompleted {
            session_id: session_id.to_string(),
            entry: map_entry(entry),
        },
        RegistryEventKind::EntryUpdated { session_id, entry } => ViewEvent::EntryUpdated {
            session_id: session_id.to_string(),
            entry: map_entry(entry),
        },
        RegistryEventKind::ApprovalRequested {
            session_id,
            request,
        } => ViewEvent::ApprovalRequested {
            session_id: session_id.to_string(),
            request: map_approval_request(request),
        },
        RegistryEventKind::ApprovalResolved {
            session_id,
            request_id,
        } => ViewEvent::ApprovalResolved {
            session_id: session_id.to_string(),
            request_id: request_id.to_string(),
        },
        RegistryEventKind::QuestionAsked {
            session_id,
            request,
        } => ViewEvent::QuestionAsked {
            session_id: session_id.to_string(),
            request: map_question_request(request),
        },
        RegistryEventKind::QuestionResolved {
            session_id,
            request_id,
        } => ViewEvent::QuestionResolved {
            session_id: session_id.to_string(),
            request_id: request_id.to_string(),
        },
        RegistryEventKind::UsageUpdated {
            session_id,
            usage,
            metrics,
        } => ViewEvent::UsageUpdated {
            session_id: session_id.to_string(),
            usage: map_usage(usage),
            metrics: map_metrics(metrics),
        },
        RegistryEventKind::TurnCompleted {
            session_id,
            turn_id,
            reason,
        } => ViewEvent::TurnCompleted {
            session_id: session_id.to_string(),
            turn_id: turn_id.to_string(),
            reason: format_turn_end_reason(&reason),
        },
        RegistryEventKind::Error {
            session_id,
            code,
            message,
        } => ViewEvent::Error {
            session_id: session_id.to_string(),
            code: format_error_code(code),
            message,
        },
        RegistryEventKind::FileChangesUpdated { changes } => ViewEvent::FileChangesUpdated {
            changes: changes.into_iter().map(map_file_change).collect(),
        },
        RegistryEventKind::Reloaded {
            host_info,
            warnings,
        } => ViewEvent::Reloaded {
            host_info: Box::new(map_host_info(*host_info)),
            warnings,
        },
        RegistryEventKind::ProvidersUpdated => ViewEvent::ProvidersUpdated,
        RegistryEventKind::ChatGptLoginUpdated(status) => match status {
            ChatGptLoginStatus::Started {
                attempt_id,
                provider_id,
                url,
            } => ViewEvent::ChatGptLoginUpdated {
                attempt_id,
                provider_id,
                state: ChatGptLoginStateDto::Started,
                url: Some(url),
                account: None,
                message: None,
            },
            ChatGptLoginStatus::Completed {
                attempt_id,
                provider_id,
                account,
            } => ViewEvent::ChatGptLoginUpdated {
                attempt_id,
                provider_id,
                state: ChatGptLoginStateDto::Completed,
                url: None,
                account,
                message: None,
            },
            ChatGptLoginStatus::Failed {
                attempt_id,
                provider_id,
                message,
            } => ViewEvent::ChatGptLoginUpdated {
                attempt_id,
                provider_id,
                state: ChatGptLoginStateDto::Failed,
                url: None,
                account: None,
                message: Some(message),
            },
            ChatGptLoginStatus::Cancelled {
                attempt_id,
                provider_id,
            } => ViewEvent::ChatGptLoginUpdated {
                attempt_id,
                provider_id,
                state: ChatGptLoginStateDto::Cancelled,
                url: None,
                account: None,
                message: None,
            },
        },
        RegistryEventKind::McpAuthUpdated { event, mcp_servers } => {
            let mapped_servers = mcp_servers.into_iter().map(map_mcp_server_info).collect();
            match event {
                HostMcpAuthEvent::Started {
                    server,
                    authorize_url,
                    callback_url,
                    state: _,
                } => ViewEvent::McpAuthUpdated {
                    server,
                    state: McpAuthStateDto::Started,
                    authorize_url: Some(authorize_url),
                    callback_url: Some(callback_url),
                    message: None,
                    mcp_servers: mapped_servers,
                },
                HostMcpAuthEvent::Completed { server } => ViewEvent::McpAuthUpdated {
                    server,
                    state: McpAuthStateDto::Completed,
                    authorize_url: None,
                    callback_url: None,
                    message: None,
                    mcp_servers: mapped_servers,
                },
                HostMcpAuthEvent::Failed { server, message } => ViewEvent::McpAuthUpdated {
                    server,
                    state: McpAuthStateDto::Failed,
                    authorize_url: None,
                    callback_url: None,
                    message: Some(message),
                    mcp_servers: mapped_servers,
                },
                HostMcpAuthEvent::Cleared { server } => ViewEvent::McpAuthUpdated {
                    server,
                    state: McpAuthStateDto::Cleared,
                    authorize_url: None,
                    callback_url: None,
                    message: None,
                    mcp_servers: mapped_servers,
                },
                HostMcpAuthEvent::Unauthorized { server, message } => ViewEvent::McpAuthUpdated {
                    server,
                    state: McpAuthStateDto::Unauthorized,
                    authorize_url: None,
                    callback_url: None,
                    message: Some(message),
                    mcp_servers: mapped_servers,
                },
            }
        }
        RegistryEventKind::HostDisconnected => ViewEvent::HostDisconnected,
    }
}

pub fn map_mcp_server_info(server: HostMcpServerInfo) -> McpServerInfoDto {
    McpServerInfoDto {
        name: server.name,
        kind: server.kind,
        enabled: server.enabled,
        status: server.status.label().to_string(),
        tools: server.tools,
        detail: server.detail,
    }
}

fn map_mcp_auth_kind(kind: HostMcpAuthKind) -> McpAuthKindDto {
    match kind {
        HostMcpAuthKind::None => McpAuthKindDto::None,
        HostMcpAuthKind::Bearer => McpAuthKindDto::Bearer,
        HostMcpAuthKind::Env => McpAuthKindDto::Env,
        HostMcpAuthKind::Oauth => McpAuthKindDto::Oauth,
    }
}

pub fn map_mcp_auth_status(item: HostMcpAuthStatus) -> McpAuthStatusDto {
    McpAuthStatusDto {
        server: item.server,
        kind: item.kind,
        enabled: item.enabled,
        status: item.status.label().to_string(),
        configured_auth: map_mcp_auth_kind(item.configured_auth),
        stored_auth: map_mcp_auth_kind(item.stored_auth),
        has_token: item.has_token,
        has_refresh_token: item.has_refresh_token,
        expired: item.expired,
        refreshed: item.refreshed,
        expires_at_ms: item.expires_at_ms,
        scopes: item.scopes,
        env_keys: item.env_keys,
        tools: item.tools,
        detail: item.detail,
    }
}

pub fn map_host_error(err: HostError) -> (StatusCode, ApiError) {
    let (status, code) = match &err {
        HostError::EmptyPrompt | HostError::InvalidInput(_) | HostError::NotRunning => {
            (StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest)
        }
        HostError::SessionNotFound(_) => (StatusCode::NOT_FOUND, ApiErrorCode::NotFound),
        HostError::Busy => (StatusCode::CONFLICT, ApiErrorCode::ConflictBusy),
        HostError::StaleRequest(_) | HostError::WorkerClosed => {
            (StatusCode::CONFLICT, ApiErrorCode::ConflictStale)
        }
        HostError::UnsupportedBackend(_) => {
            (StatusCode::BAD_REQUEST, ApiErrorCode::UnsupportedBackend)
        }
        HostError::Poisoned => (StatusCode::INTERNAL_SERVER_ERROR, ApiErrorCode::Internal),
    };
    (
        status,
        ApiError {
            code,
            message: err.to_string(),
        },
    )
}

pub fn map_host_info(info: HostInfoSnapshot) -> HostInfoDto {
    HostInfoDto {
        workspace_root: info.workspace_root,
        git_branch: info.git_branch,
        acp_presets: info
            .acp_presets
            .into_iter()
            .map(|p| AcpPresetDto {
                id: p.id,
                label: p.label,
                command: p.command,
            })
            .collect(),
        agents: info
            .agents
            .into_iter()
            .map(|a| AgentInfoDto {
                id: a.id,
                source: a.source,
                description: a.description,
                model: a.model,
            })
            .collect(),
        skills: info
            .skills
            .into_iter()
            .map(|s| SkillInfoDto {
                id: s.id,
                source: s.source,
                description: s.description,
            })
            .collect(),
        mcp_servers: info
            .mcp_servers
            .into_iter()
            .map(|m| McpServerInfoDto {
                name: m.name,
                kind: m.kind,
                enabled: m.enabled,
                status: m.status.label().to_string(),
                tools: m.tools,
                detail: m.detail,
            })
            .collect(),
        enabled_tools: info.enabled_tools,
        hooks_count: info.hooks_count,
        update_available: info.update_available,
        install_hint: info.install_hint,
        settings: SettingsSnapshotDto {
            theme: map_theme_tokens(info.settings.theme, &info.settings.raw_theme),
            raw_theme: map_theme_override(&info.settings.raw_theme),
            context: ContextSettingsDto {
                context_window_tokens: info.settings.context.context_window_tokens,
                high_watermark_pct: info.settings.context.high_watermark_pct,
                spill_max_inline_tokens: info.settings.context.spill_max_inline_tokens,
                verbatim_window_turns: info.settings.context.verbatim_window_turns,
                reasoning_pruning: info.settings.context.reasoning_pruning,
                prompt_caching: info.settings.context.prompt_caching,
                service_tier: info.settings.context.service_tier.map(|t| match t {
                    ServiceTier::Standard => ServiceTierDto::Standard,
                    ServiceTier::Flex => ServiceTierDto::Flex,
                }),
                rollback_on_verify_failure: info.settings.context.rollback_on_verify_failure,
                recovery_model: info.settings.context.recovery_model,
                max_steps_per_turn: info.settings.context.max_steps_per_turn,
                no_progress_fail_steps: info.settings.context.no_progress_fail_steps,
                read_only_drift_fail_steps: info.settings.context.read_only_drift_fail_steps,
                redundant_read_fail_steps: info.settings.context.redundant_read_fail_steps,
                step_limit_continuations: info.settings.context.step_limit_continuations,
                tool_timeout_ms: info.settings.context.tool_timeout_ms,
                max_session_tokens: info.settings.context.max_session_tokens,
                max_turn_secs: info.settings.context.max_turn_secs,
                summarizer_model: info.settings.context.summarizer_model,
                post_edit_diagnostics: info.settings.context.post_edit_diagnostics,
                auto_memory: info.settings.context.auto_memory,
                memory_prompt_bytes: info.settings.context.memory_prompt_bytes,
                temperature: info.settings.context.temperature.map(|t| t.value()),
                effort: info.settings.context.effort.map(|e| match e {
                    EffortLevel::Low => EffortDto::Low,
                    EffortLevel::Medium => EffortDto::Medium,
                    EffortLevel::High => EffortDto::High,
                    EffortLevel::ExtraHigh => EffortDto::ExtraHigh,
                    EffortLevel::Max => EffortDto::Max,
                }),
                effort_levels: info
                    .settings
                    .effort_levels
                    .iter()
                    .map(|level| match level {
                        EffortLevel::Low => EffortDto::Low,
                        EffortLevel::Medium => EffortDto::Medium,
                        EffortLevel::High => EffortDto::High,
                        EffortLevel::ExtraHigh => EffortDto::ExtraHigh,
                        EffortLevel::Max => EffortDto::Max,
                    })
                    .collect(),
            },
            session: SessionSettingsDto {
                auto_prune_days: info.settings.session.auto_prune_days,
                keep: info.settings.session.keep,
            },
            sandbox: SandboxSettingsDto {
                require_for_scripts: info.settings.sandbox.require_for_scripts,
                require_for_shell: info.settings.sandbox.require_for_shell,
                strict_env: info.settings.sandbox.strict_env,
                network: info
                    .settings
                    .sandbox
                    .network
                    .map(|n| SandboxNetworkSettingsDto {
                        mode: match n.mode {
                            meerai_core::network::NetworkAccessMode::Deny => {
                                meerai_protocol::NetworkAccessMode::Deny
                            }
                            meerai_core::network::NetworkAccessMode::Allowlist => {
                                meerai_protocol::NetworkAccessMode::Allowlist
                            }
                            meerai_core::network::NetworkAccessMode::AllowAll => {
                                meerai_protocol::NetworkAccessMode::AllowAll
                            }
                        },
                        allowlist: n.allowlist,
                    }),
            },
            permissions_summary: info.settings.permissions_summary,
            config_writable: info.settings.config_writable,
        },
    }
}

pub fn map_providers(snapshot: HostProvidersSnapshot) -> ProvidersResponse {
    ProvidersResponse {
        default_provider: snapshot.default_provider,
        default_model: snapshot.default_model,
        default_effort: snapshot.default_effort.map(map_effort),
        default_temperature: snapshot.default_temperature,
        providers: snapshot
            .providers
            .into_iter()
            .map(|p| ProviderItemDto {
                id: p.id,
                display_name: p.display_name,
                adapter: p.adapter,
                auth_kind: match p.auth_kind {
                    HostAuthKind::ApiKey => AuthKindDto::ApiKey,
                    HostAuthKind::OAuth => AuthKindDto::OAuth,
                    HostAuthKind::Either => AuthKindDto::Either,
                    HostAuthKind::None => AuthKindDto::None,
                },
                configured: p.configured,
                status_badge: p.status_badge,
                env_vars: p.env_vars,
                default_model: p.default_model,
                base_url: p.base_url,
                extension: p.extension.map(map_provider_extension),
                is_custom: p.is_custom,
            })
            .collect(),
        models: snapshot
            .models
            .into_iter()
            .map(|m| ModelItemDto {
                id: m.id,
                provider: m.provider,
                display_name: m.display_name,
                context_window_tokens: m.context_window_tokens,
                max_output_tokens: m.max_output_tokens,
                supports_reasoning: m.supports_reasoning,
                supports_vision: m.supports_vision,
                supports_tools: m.supports_tools,
                effort_levels: m
                    .effort_levels
                    .unwrap_or_default()
                    .into_iter()
                    .map(map_effort)
                    .collect(),
                load_state: match m.load_state {
                    meerai_common::providers::ModelLoadState::Unknown => None,
                    other => Some(other.as_str().to_string()),
                },
                is_custom: m.is_custom,
            })
            .collect(),
        recent_models: snapshot
            .recent_models
            .into_iter()
            .collect::<BTreeMap<_, _>>(),
    }
}

pub fn map_probed_model(m: meerai_common::providers::ProbedModelInfo) -> ProbedModelDto {
    ProbedModelDto {
        id: m.id,
        load_state: match m.load_state {
            meerai_common::providers::ModelLoadState::Unknown => None,
            other => Some(other.as_str().to_string()),
        },
        context_window: m.context_window,
        n_ctx_train: m.n_ctx_train,
        effort_levels: m
            .effort_levels
            .unwrap_or_default()
            .into_iter()
            .map(map_effort)
            .collect(),
        supports_vision: m.supports_vision,
        supports_tools: m.supports_tools,
        default_temperature: m.default_temperature,
        default_top_p: m.default_top_p,
        default_top_k: m.default_top_k,
    }
}

pub fn map_llama_server_status(
    status: meerai_common::llama_cpp::LlamaServerStatus,
) -> LlamaServerStatusDto {
    LlamaServerStatusDto {
        state: status.state.as_str().to_string(),
        base_url: status.base_url,
        config_path: status.config_path,
        config_exists: status.config_exists,
        binary_found: status.binary_found,
        pid: status.pid,
        last_error: status.last_error,
        recent_logs: status.recent_logs,
        cache_dir: status.cache_dir,
        cache_source: status.cache_source.map(|s| s.as_str().to_string()),
        cache_dir_override: status.cache_dir_override,
    }
}

pub fn map_llama_server_config(
    cfg: meerai_host::HostLlamaServerConfig,
) -> LlamaServerConfigResponse {
    LlamaServerConfigResponse {
        path: cfg.path,
        exists: cfg.exists,
        content: cfg.content,
        models: cfg
            .models
            .into_iter()
            .map(|m| LlamaServerPresetModelDto {
                id: m.id,
                model: m.model,
                model_draft: m.model_draft,
                shard: m.shard,
                mmproj: m.mmproj,
                hf_repo: m.hf_repo,
                hf_file: m.hf_file,
                load_on_startup: m.load_on_startup,
                ctx_size: m.ctx_size,
                image_max_tokens: m.image_max_tokens,
                temp: m.temp,
                top_p: m.top_p,
                top_k: m.top_k,
                n_gpu_layers: m.n_gpu_layers,
                flash_attn: m.flash_attn,
                cache_type_k: m.cache_type_k,
                cache_type_v: m.cache_type_v,
            })
            .collect(),
    }
}

fn map_mlx_kv_quant(kv: meerai_common::mlx::MlxKvQuant) -> MlxKvQuantDto {
    match kv {
        meerai_common::mlx::MlxKvQuant::Off => MlxKvQuantDto::Off,
        meerai_common::mlx::MlxKvQuant::Q4 => MlxKvQuantDto::Q4,
        meerai_common::mlx::MlxKvQuant::Q8 => MlxKvQuantDto::Q8,
        meerai_common::mlx::MlxKvQuant::Sym8Gs16 => MlxKvQuantDto::Sym8Gs16,
    }
}

fn unmap_mlx_kv_quant(dto: MlxKvQuantDto) -> meerai_common::mlx::MlxKvQuant {
    match dto {
        MlxKvQuantDto::Off => meerai_common::mlx::MlxKvQuant::Off,
        MlxKvQuantDto::Q4 => meerai_common::mlx::MlxKvQuant::Q4,
        MlxKvQuantDto::Q8 => meerai_common::mlx::MlxKvQuant::Q8,
        MlxKvQuantDto::Sym8Gs16 => meerai_common::mlx::MlxKvQuant::Sym8Gs16,
    }
}

pub fn map_mlx_server_options(opts: meerai_common::mlx::MlxServerOptions) -> MlxServerOptionsDto {
    MlxServerOptionsDto {
        ctx_size: opts.ctx_size,
        max_tokens: opts.max_tokens,
        temp: opts.temp,
        kv_quant: opts.kv_quant.map(map_mlx_kv_quant),
        prefix_cache_mem: opts.prefix_cache_mem,
        prefix_cache_disk: opts.prefix_cache_disk,
        no_splash: opts.no_splash,
    }
}

pub fn unmap_mlx_server_options(dto: MlxServerOptionsDto) -> meerai_common::mlx::MlxServerOptions {
    meerai_common::mlx::MlxServerOptions {
        ctx_size: dto.ctx_size,
        max_tokens: dto.max_tokens,
        temp: dto.temp,
        kv_quant: dto.kv_quant.map(unmap_mlx_kv_quant),
        prefix_cache_mem: dto.prefix_cache_mem,
        prefix_cache_disk: dto.prefix_cache_disk,
        no_splash: dto.no_splash,
    }
}

pub fn map_mlx_server_status(status: meerai_common::mlx::MlxServerStatus) -> MlxServerStatusDto {
    MlxServerStatusDto {
        state: status.state.as_str().to_string(),
        base_url: status.base_url,
        binary_found: status.binary_found,
        model: status.model,
        pid: status.pid,
        last_error: status.last_error,
        recent_logs: status.recent_logs,
        hf_home: status.hf_home,
        options: map_mlx_server_options(status.options),
    }
}

fn map_runtime_availability(
    r: meerai_common::system_probe::LocalRuntimeAvailability,
) -> LocalRuntimeAvailabilityDto {
    LocalRuntimeAvailabilityDto {
        binary_found: r.binary_found,
        running: r.running,
        base_url: r.base_url,
        install_hint: r.install_hint,
    }
}

pub fn map_system_hardware(
    hw: meerai_common::system_probe::SystemHardwareProfile,
) -> SystemHardwareProfileDto {
    SystemHardwareProfileDto {
        os: hw.os,
        arch: hw.arch,
        cpu_brand: hw.cpu_brand,
        cpu_cores: hw.cpu_cores,
        is_apple_silicon: hw.is_apple_silicon,
        total_ram_bytes: hw.total_ram_bytes,
        available_ram_bytes: hw.available_ram_bytes,
        recommended_model_memory_bytes: hw.recommended_model_memory_bytes,
        gpus: hw
            .gpus
            .into_iter()
            .map(|g| GpuDeviceInfoDto {
                name: g.name,
                vendor: match g.vendor {
                    meerai_common::system_probe::GpuVendor::Apple => "apple",
                    meerai_common::system_probe::GpuVendor::Nvidia => "nvidia",
                    meerai_common::system_probe::GpuVendor::Amd => "amd",
                    meerai_common::system_probe::GpuVendor::Intel => "intel",
                    meerai_common::system_probe::GpuVendor::Unknown => "unknown",
                }
                .to_string(),
                vram_bytes: g.vram_bytes,
                unified_memory: g.unified_memory,
            })
            .collect(),
        download_root: hw.download_root,
        free_disk_bytes: hw.free_disk_bytes,
        llama_cpp: map_runtime_availability(hw.llama_cpp),
        mlx: map_runtime_availability(hw.mlx),
        ollama: map_runtime_availability(hw.ollama),
        hf_cli: map_runtime_availability(hw.hf_cli),
        preferred_backend: hw.preferred_backend.as_str().to_string(),
        notes: hw.notes,
    }
}

pub fn map_hf_repo_inspection(info: meerai_common::hf::HfRepoInspection) -> HfRepoInspectionDto {
    HfRepoInspectionDto {
        repo_id: info.repo_id,
        revision: info.revision,
        format: match info.format {
            meerai_common::hf::HfRepoFormat::Gguf => "gguf",
            meerai_common::hf::HfRepoFormat::Mlx => "mlx",
            meerai_common::hf::HfRepoFormat::Safetensors => "safetensors",
            meerai_common::hf::HfRepoFormat::Unknown => "unknown",
        }
        .to_string(),
        gated: info.gated,
        max_context_length: info.max_context_length,
        gguf_variants: info
            .gguf_variants
            .into_iter()
            .map(|v| HfGgufVariantDto {
                id: v.id,
                quant: v.quant,
                files: v.files,
                include_patterns: v.include_patterns,
                total_bytes: v.total_bytes,
                split_count: v.split_count,
                fit: v.fit.as_str().to_string(),
                recommended: v.recommended,
            })
            .collect(),
        mmproj_files: info
            .mmproj_files
            .into_iter()
            .map(|m| HfMmprojFileDto {
                path: m.path,
                size_bytes: m.size_bytes,
                precision: m.precision,
            })
            .collect(),
        draft_files: info.draft_files,
        mlx_total_bytes: info.mlx_total_bytes,
        mlx_file_count: info.mlx_file_count,
        mlx_fit: info.mlx_fit.as_str().to_string(),
        recommended_backend: info.recommended_backend.map(|b| b.as_str().to_string()),
        recommended_ctx_sizes: info.recommended_ctx_sizes,
        recommended_quant: info.recommended_quant,
        warnings: info.warnings,
    }
}

pub fn map_hf_local_model(model: meerai_common::hf::HfLocalModel) -> HfLocalModelDto {
    HfLocalModelDto {
        id: model.id,
        repo_id: model.repo_id,
        quant: model.quant,
        ollama_ref: model.ollama_ref,
        source: model.source.as_str().to_string(),
        format: model.format.as_str().to_string(),
        local_dir: model.local_dir,
        model_path: model.model_path,
        shards: model.shards,
        draft_path: model.draft_path,
        mmproj_path: model.mmproj_path,
        size_bytes: model.size_bytes,
    }
}

pub fn map_hf_library(snapshot: meerai_common::hf::HfLibrarySnapshot) -> HfLibraryResponse {
    HfLibraryResponse {
        download_root: snapshot.download_root,
        download_root_source: snapshot
            .download_root_source
            .map(|s| s.as_str().to_string()),
        download_dir_override: snapshot.download_dir_override,
        models: snapshot
            .models
            .into_iter()
            .map(map_hf_local_model)
            .collect(),
    }
}

pub fn map_hf_download_status(status: meerai_common::hf::HfDownloadStatus) -> HfDownloadStatusDto {
    HfDownloadStatusDto {
        state: status.state.as_str().to_string(),
        binary_found: status.binary_found,
        binary_name: status.binary_name,
        repo_id: status.repo_id,
        include: status.include,
        download_root: status.download_root,
        download_root_source: status.download_root_source.map(|s| s.as_str().to_string()),
        local_dir: status.local_dir,
        pid: status.pid,
        last_error: status.last_error,
        recent_logs: status.recent_logs,
        detected: status.detected.map(|d| HfDownloadDetectedFilesDto {
            preset_id: d.preset_id,
            model: d.model,
            shards: d.shards,
            draft: d.draft,
            mmproj: d.mmproj,
        }),
        registered_preset: status.registered_preset,
        progress: status.progress.map(|p| HfDownloadProgressDto {
            percent: p.percent,
            transferred: p.transferred,
            total: p.total,
            speed: p.speed,
            eta: p.eta,
            current_file: p.current_file,
            summary_line: p.summary_line,
        }),
        discovered_models: status
            .discovered_models
            .into_iter()
            .map(map_hf_local_model)
            .collect(),
    }
}

pub fn map_file_change(entry: FileChangeEntry) -> FileChangeDto {
    FileChangeDto {
        status: entry.status,
        path: entry.path,
        staged: entry.staged,
        unstaged: entry.unstaged,
    }
}

pub fn map_file_diff(view: FileDiffView) -> FileDiffResponse {
    FileDiffResponse {
        path: view.path,
        status: view.status,
        additions: view.additions,
        deletions: view.deletions,
        rows: view
            .rows
            .into_iter()
            .map(|row| DiffRowDto {
                kind: match row.kind {
                    DiffRowKind::HunkHeader(text) => DiffRowKindDto::HunkHeader { text },
                    DiffRowKind::Context => DiffRowKindDto::Context,
                    DiffRowKind::Modified => DiffRowKindDto::Modified,
                    DiffRowKind::Added => DiffRowKindDto::Added,
                    DiffRowKind::Removed => DiffRowKindDto::Removed,
                },
                left: row.left.map(|cell| DiffCellDto {
                    line_no: cell.line_no,
                    text: cell.text,
                }),
                right: row.right.map(|cell| DiffCellDto {
                    line_no: cell.line_no,
                    text: cell.text,
                }),
            })
            .collect(),
    }
}

pub fn map_search_results(
    mode: SearchMode,
    query: String,
    matches: Vec<SearchMatch>,
) -> WorkspaceSearchResponse {
    WorkspaceSearchResponse {
        mode: match mode {
            SearchMode::Files => SearchModeDto::Files,
            SearchMode::Content => SearchModeDto::Content,
        },
        query,
        matches: matches
            .into_iter()
            .map(|m| WorkspaceSearchMatchDto {
                path: m.path,
                line: m.line,
                column: m.column,
                snippet: m.snippet,
            })
            .collect(),
    }
}

pub fn map_search_preview(preview: SearchPreview) -> WorkspacePreviewResponse {
    WorkspacePreviewResponse {
        title: preview.title,
        lines: preview
            .lines
            .into_iter()
            .map(|(line_no, text, highlighted)| WorkspacePreviewLineDto {
                line_no,
                text,
                highlighted,
            })
            .collect(),
        scroll: preview.scroll,
    }
}

fn normalize_color_scheme(value: Option<String>) -> Option<String> {
    let raw = value?.trim().to_ascii_lowercase();
    match raw.as_str() {
        "host" | "system" | "light" | "dark" => Some(raw),
        _ => None,
    }
}

pub fn map_settings_update(req: UpdateSettingsRequest) -> HostSettingsUpdate {
    HostSettingsUpdate {
        reset_theme: req.reset_theme,
        theme: req.theme.map(|t| ThemeSettings {
            color_scheme: normalize_color_scheme(t.color_scheme),
            background: t.background,
            surface: t.surface,
            surface_high: t.surface_high,
            text: t.text,
            muted: t.muted,
            faint: t.faint,
            accent: t.accent,
            interactive: t.interactive,
            border: t.border,
            error: t.error,
            warning: t.warning,
            success: t.success,
            info: t.info,
            diff_added: t.diff_added,
            diff_removed: t.diff_removed,
            diff_context: t.diff_context,
            code_function: t.code_function,
        }),
        context: req.context.map(|c| ContextSettings {
            context_window_tokens: c.context_window_tokens,
            high_watermark_pct: c.high_watermark_pct,
            spill_max_inline_tokens: c.spill_max_inline_tokens,
            verbatim_window_turns: c.verbatim_window_turns,
            reasoning_pruning: c.reasoning_pruning,
            prompt_caching: c.prompt_caching,
            service_tier: c.service_tier.map(|t| match t {
                ServiceTierDto::Standard => ServiceTier::Standard,
                ServiceTierDto::Flex => ServiceTier::Flex,
            }),
            rollback_on_verify_failure: c.rollback_on_verify_failure,
            recovery_model: c.recovery_model,
            max_steps_per_turn: c.max_steps_per_turn,
            no_progress_fail_steps: c.no_progress_fail_steps,
            read_only_drift_fail_steps: c.read_only_drift_fail_steps,
            redundant_read_fail_steps: c.redundant_read_fail_steps,
            step_limit_continuations: c.step_limit_continuations,
            tool_timeout_ms: c.tool_timeout_ms,
            max_session_tokens: c.max_session_tokens,
            max_turn_secs: c.max_turn_secs,
            summarizer_model: c.summarizer_model,
            post_edit_diagnostics: c.post_edit_diagnostics,
            auto_memory: c.auto_memory,
            memory_prompt_bytes: c.memory_prompt_bytes,
            temperature: c.temperature.map(Temperature::new),
            effort: c.effort.map(|e| match e {
                EffortDto::Low => EffortLevel::Low,
                EffortDto::Medium => EffortLevel::Medium,
                EffortDto::High => EffortLevel::High,
                EffortDto::ExtraHigh => EffortLevel::ExtraHigh,
                EffortDto::Max => EffortLevel::Max,
            }),
        }),
        session: req.session.map(|s| SessionSettings {
            auto_prune_days: s.auto_prune_days,
            keep: s.keep,
        }),
        sandbox: req.sandbox.map(|s| SandboxSettings {
            require_for_scripts: s.require_for_scripts,
            require_for_shell: s.require_for_shell,
            strict_env: s.strict_env,
            network: s
                .network
                .map(|n| meerai_common::settings::SandboxNetworkSettings {
                    mode: match n.mode {
                        meerai_protocol::NetworkAccessMode::Deny => {
                            meerai_core::network::NetworkAccessMode::Deny
                        }
                        meerai_protocol::NetworkAccessMode::Allowlist => {
                            meerai_core::network::NetworkAccessMode::Allowlist
                        }
                        meerai_protocol::NetworkAccessMode::AllowAll => {
                            meerai_core::network::NetworkAccessMode::AllowAll
                        }
                    },
                    allowlist: n.allowlist,
                    extra_allow_groups: Vec::new(),
                }),
        }),
        forget_model: req.forget_model.map(|f| ForgetModel {
            provider: f.provider,
            model: f.model,
        }),
    }
}

pub fn unmap_approval_decision(dto: ApprovalDecisionDto) -> ApprovalDecision {
    match dto {
        ApprovalDecisionDto::Accept => ApprovalDecision::Accept,
        ApprovalDecisionDto::AcceptForSession => ApprovalDecision::AcceptForSession,
        ApprovalDecisionDto::Decline => ApprovalDecision::Decline,
        ApprovalDecisionDto::DeclineWithReason { reason } => {
            ApprovalDecision::DeclineWithReason(reason)
        }
        ApprovalDecisionDto::Cancel => ApprovalDecision::Cancel,
    }
}

pub fn unmap_grant_scope(dto: GrantScopeDto) -> GrantScope {
    match dto {
        GrantScopeDto::Turn => GrantScope::Turn,
        GrantScopeDto::Session => GrantScope::Session,
    }
}

pub fn unmap_approval_mode(dto: ApprovalModeDto) -> ApprovalMode {
    match dto {
        ApprovalModeDto::Ask => ApprovalMode::Ask,
        ApprovalModeDto::Auto => ApprovalMode::Auto,
        ApprovalModeDto::Plan => ApprovalMode::Plan,
    }
}

pub fn unmap_effort(dto: EffortDto) -> meerai_common::settings::EffortLevel {
    match dto {
        EffortDto::Low => meerai_common::settings::EffortLevel::Low,
        EffortDto::Medium => meerai_common::settings::EffortLevel::Medium,
        EffortDto::High => meerai_common::settings::EffortLevel::High,
        EffortDto::ExtraHigh => meerai_common::settings::EffortLevel::ExtraHigh,
        EffortDto::Max => meerai_common::settings::EffortLevel::Max,
    }
}

pub fn map_effort(level: meerai_common::settings::EffortLevel) -> EffortDto {
    match level {
        meerai_common::settings::EffortLevel::Low => EffortDto::Low,
        meerai_common::settings::EffortLevel::Medium => EffortDto::Medium,
        meerai_common::settings::EffortLevel::High => EffortDto::High,
        meerai_common::settings::EffortLevel::ExtraHigh => EffortDto::ExtraHigh,
        meerai_common::settings::EffortLevel::Max => EffortDto::Max,
    }
}

pub fn map_provider_extension(
    ext: meerai_common::provider_extension::ProviderExtension,
) -> ProviderExtensionDto {
    match ext {
        meerai_common::provider_extension::ProviderExtension::OpenRouter(config) => {
            ProviderExtensionDto::OpenRouter(OpenRouterConfigDto {
                order: config.order,
                only: config.only,
                ignore: config.ignore,
                allow_fallbacks: config.allow_fallbacks,
                sort: config.sort.map(|sort| match sort {
                    meerai_common::openrouter::OpenRouterSort::Price => OpenRouterSortDto::Price,
                    meerai_common::openrouter::OpenRouterSort::Throughput => {
                        OpenRouterSortDto::Throughput
                    }
                    meerai_common::openrouter::OpenRouterSort::Latency => {
                        OpenRouterSortDto::Latency
                    }
                }),
            })
        }
    }
}

pub fn unmap_provider_extension(
    dto: ProviderExtensionDto,
) -> meerai_common::provider_extension::ProviderExtension {
    match dto {
        ProviderExtensionDto::OpenRouter(config) => {
            meerai_common::provider_extension::ProviderExtension::OpenRouter(
                meerai_common::openrouter::OpenRouterConfig {
                    order: config.order,
                    only: config.only,
                    ignore: config.ignore,
                    allow_fallbacks: config.allow_fallbacks,
                    sort: config.sort.map(|sort| match sort {
                        OpenRouterSortDto::Price => {
                            meerai_common::openrouter::OpenRouterSort::Price
                        }
                        OpenRouterSortDto::Throughput => {
                            meerai_common::openrouter::OpenRouterSort::Throughput
                        }
                        OpenRouterSortDto::Latency => {
                            meerai_common::openrouter::OpenRouterSort::Latency
                        }
                    }),
                },
            )
        }
    }
}

pub fn unmap_rewind_scope(dto: RewindScopeDto) -> RewindScope {
    match dto {
        RewindScopeDto::Both => RewindScope::Both,
        RewindScopeDto::Code => RewindScope::Code,
        RewindScopeDto::Conversation => RewindScope::Conversation,
    }
}

pub fn unmap_question_answers(list: Vec<QuestionAnswerDto>) -> Vec<QuestionAnswer> {
    list.into_iter()
        .map(|a| QuestionAnswer {
            header: a.header,
            selected: a.selected,
        })
        .collect()
}

fn map_approval_mode(mode: ApprovalMode) -> ApprovalModeDto {
    match mode {
        ApprovalMode::Ask => ApprovalModeDto::Ask,
        ApprovalMode::Auto => ApprovalModeDto::Auto,
        ApprovalMode::Plan => ApprovalModeDto::Plan,
    }
}

fn map_rewind_scope(scope: RewindScope) -> RewindScopeDto {
    match scope {
        RewindScope::Both => RewindScopeDto::Both,
        RewindScope::Code => RewindScopeDto::Code,
        RewindScope::Conversation => RewindScopeDto::Conversation,
    }
}

fn map_approval_request(req: ApprovalRequest) -> ApprovalRequestDto {
    ApprovalRequestDto {
        request_id: req.request_id.to_string(),
        turn_id: req.turn_id.to_string(),
        kind: match req.kind {
            ApprovalKind::ToolCall => ApprovalKindDto::ToolCall,
            ApprovalKind::Spend => ApprovalKindDto::Spend,
            ApprovalKind::SandboxEscape => ApprovalKindDto::SandboxEscape,
            ApprovalKind::ExternalAgent => ApprovalKindDto::ExternalAgent,
        },
        title: req.preview.title,
        detail: req.preview.detail,
        effect: req.effect.map(|e| match e {
            EffectClass::Read => EffectClassDto::Read,
            EffectClass::Write => EffectClassDto::Write,
            EffectClass::Execute => EffectClassDto::Execute,
            EffectClass::External => EffectClassDto::External,
        }),
    }
}

fn map_question_request(req: QuestionRequest) -> QuestionRequestDto {
    QuestionRequestDto {
        request_id: req.request_id.to_string(),
        turn_id: req.turn_id.to_string(),
        questions: req.questions.into_iter().map(map_question_prompt).collect(),
    }
}

fn map_question_prompt(p: QuestionPrompt) -> QuestionPromptDto {
    QuestionPromptDto {
        header: p.header,
        question: p.question,
        options: p
            .options
            .into_iter()
            .map(|o| QuestionOptionDto {
                label: o.label,
                description: o.description,
            })
            .collect(),
        multiple: p.multiple,
    }
}

fn map_question_answer(a: QuestionAnswer) -> QuestionAnswerDto {
    QuestionAnswerDto {
        header: a.header,
        selected: a.selected,
    }
}

pub(crate) fn map_unified_line(line: UnifiedLine) -> UnifiedLineDto {
    UnifiedLineDto {
        kind: match line.kind {
            UnifiedLineKind::FileHeader => UnifiedLineKindDto::FileHeader,
            UnifiedLineKind::HunkHeader => UnifiedLineKindDto::HunkHeader,
            UnifiedLineKind::Context => UnifiedLineKindDto::Context,
            UnifiedLineKind::Added => UnifiedLineKindDto::Added,
            UnifiedLineKind::Removed => UnifiedLineKindDto::Removed,
        },
        text: line.text,
    }
}

pub fn map_usage(usage: UsageStatsSnapshot) -> UsageDto {
    UsageDto {
        prompt_tokens: usage.prompt_tokens,
        completion_tokens: usage.completion_tokens,
        total_tokens: usage.total_tokens,
        cached_tokens: usage.cached_tokens,
        cache_creation_tokens: usage.cache_creation_tokens,
        est_cost_usd: usage.est_cost_usd,
    }
}

pub fn map_turn_phase(phase: TurnPhase) -> TurnPhaseDto {
    match phase {
        TurnPhase::RoutingWait => TurnPhaseDto::RoutingWait,
        TurnPhase::LlmConnecting => TurnPhaseDto::LlmConnecting,
        TurnPhase::LlmWaiting => TurnPhaseDto::LlmWaiting,
        TurnPhase::LlmStreaming => TurnPhaseDto::LlmStreaming,
        TurnPhase::LlmToolArgs => TurnPhaseDto::LlmToolArgs,
        TurnPhase::LlmRetrying => TurnPhaseDto::LlmRetrying,
        TurnPhase::Compacting => TurnPhaseDto::Compacting,
        TurnPhase::WaitingApproval => TurnPhaseDto::WaitingApproval,
        TurnPhase::WaitingQuestion => TurnPhaseDto::WaitingQuestion,
        TurnPhase::RunningTools => TurnPhaseDto::RunningTools,
        TurnPhase::RunningHook => TurnPhaseDto::RunningHook,
    }
}

pub fn map_stream_probe(probe: StreamProbe) -> StreamProbeDto {
    StreamProbeDto {
        raw_frames: probe.raw_frames,
        first_frame_ms: probe.first_frame_ms,
        first_token_ms: probe.first_token_ms,
        first_frame_event: probe.first_frame_event,
        last_frame_event: probe.last_frame_event,
    }
}

pub fn map_turn_activity(activity: TurnActivity) -> TurnActivityDto {
    TurnActivityDto {
        turn_id: activity.turn_id.to_string(),
        step: activity.step,
        phase: map_turn_phase(activity.phase),
        detail: activity.detail,
        phase_started_at_ms: activity.phase_started_at_ms,
        llm_ms: activity.llm_ms,
        tool_ms: activity.tool_ms,
        llm_requests: activity.llm_requests,
        llm_retries: activity.llm_retries,
        tool_calls: activity.tool_calls,
        last_provider_event_at_ms: activity.last_provider_event_at_ms,
        last_retry_error: activity.last_retry_error,
        stream: activity.stream.map(map_stream_probe),
    }
}

pub fn map_metrics(metrics: TurnMetricsSnapshot) -> TurnMetricsDto {
    TurnMetricsDto {
        turn_count: metrics.turn_count,
        tool_calls: metrics.tool_calls,
        session_prompt_tokens: metrics.session_prompt_tokens,
        session_completion_tokens: metrics.session_completion_tokens,
        session_total_tokens: metrics.session_total_tokens,
        session_cached_tokens: metrics.session_cached_tokens,
        session_cache_creation_tokens: metrics.session_cache_creation_tokens,
        last_turn_ms: metrics.last_turn_ms,
        tokens_per_sec: metrics.tokens_per_sec,
    }
}

fn map_theme_tokens(tokens: ResolvedThemeHex, overrides: &ThemeSettings) -> ThemeTokensDto {
    let defaults = ThemeTokensDto::default();
    macro_rules! token {
        ($field:ident) => {
            if overrides.$field.is_some() {
                tokens.$field
            } else {
                defaults.$field
            }
        };
    }
    ThemeTokensDto {
        background: token!(background),
        surface: token!(surface),
        surface_high: token!(surface_high),
        text: token!(text),
        muted: token!(muted),
        faint: token!(faint),
        accent: token!(accent),
        interactive: token!(interactive),
        border: token!(border),
        error: token!(error),
        warning: token!(warning),
        success: token!(success),
        info: token!(info),
        diff_added: token!(diff_added),
        diff_removed: token!(diff_removed),
        diff_context: token!(diff_context),
        code_function: token!(code_function),
    }
}

fn map_theme_override(settings: &ThemeSettings) -> ThemeOverrideDto {
    ThemeOverrideDto {
        color_scheme: settings.color_scheme.clone(),
        background: settings.background.clone(),
        surface: settings.surface.clone(),
        surface_high: settings.surface_high.clone(),
        text: settings.text.clone(),
        muted: settings.muted.clone(),
        faint: settings.faint.clone(),
        accent: settings.accent.clone(),
        interactive: settings.interactive.clone(),
        border: settings.border.clone(),
        error: settings.error.clone(),
        warning: settings.warning.clone(),
        success: settings.success.clone(),
        info: settings.info.clone(),
        diff_added: settings.diff_added.clone(),
        diff_removed: settings.diff_removed.clone(),
        diff_context: settings.diff_context.clone(),
        code_function: settings.code_function.clone(),
    }
}

fn map_backend(backend: Backend) -> BackendKind {
    match backend {
        Backend::Native => BackendKind::Native,
        Backend::Acp {
            preset,
            remote_session_id,
        } => BackendKind::Acp {
            preset,
            remote_session_id,
        },
    }
}

pub fn map_status(status: HostSessionStatus) -> SessionStatus {
    match status {
        HostSessionStatus::Idle => SessionStatus::Idle,
        HostSessionStatus::Running => SessionStatus::Running,
        HostSessionStatus::WaitingApproval => SessionStatus::WaitingApproval,
        HostSessionStatus::WaitingQuestion => SessionStatus::WaitingQuestion,
    }
}

fn format_turn_end_reason(reason: &meerai_session::TurnEndReason) -> String {
    match reason {
        meerai_session::TurnEndReason::Completed => "completed".to_string(),
        meerai_session::TurnEndReason::Aborted { cause } => {
            let cause = match cause {
                meerai_session::AbortCause::User => "user",
                meerai_session::AbortCause::Cancelled => "cancelled",
                meerai_session::AbortCause::Shutdown => "shutdown",
                meerai_session::AbortCause::Timeout => "timeout",
            };
            format!("aborted:{cause}")
        }
        meerai_session::TurnEndReason::Failed { error } => format!("failed: {error}"),
        meerai_session::TurnEndReason::MaxTokens => "maxTokens".to_string(),
        meerai_session::TurnEndReason::Interrupted => "interrupted".to_string(),
    }
}

fn format_error_code(code: meerai_session::ErrorCode) -> String {
    match code {
        meerai_session::ErrorCode::Provider => "provider",
        meerai_session::ErrorCode::Tool => "tool",
        meerai_session::ErrorCode::Config => "config",
        meerai_session::ErrorCode::ContextOverflow => "contextOverflow",
        meerai_session::ErrorCode::Budget => "budget",
        meerai_session::ErrorCode::LoopDetected => "loopDetected",
        meerai_session::ErrorCode::Unsupported => "unsupported",
        meerai_session::ErrorCode::Internal => "internal",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_session::{RequestId, SessionId};

    #[test]
    fn every_host_error_maps_to_a_non_success_status() {
        let errors = vec![
            HostError::EmptyPrompt,
            HostError::InvalidInput("bad".to_string()),
            HostError::NotRunning,
            HostError::SessionNotFound(SessionId::new()),
            HostError::Busy,
            HostError::StaleRequest(RequestId::new()),
            HostError::WorkerClosed,
            HostError::UnsupportedBackend("x".to_string()),
            HostError::Poisoned,
        ];
        for err in errors {
            let (status, api) = map_host_error(err);
            assert!(
                status.is_client_error() || status.is_server_error(),
                "{status} must not be a success"
            );
            assert!(!api.message.is_empty(), "the message must survive");
        }
    }

    #[test]
    fn host_error_statuses_match_their_cause() {
        let cases = vec![
            (HostError::EmptyPrompt, StatusCode::BAD_REQUEST),
            (
                HostError::InvalidInput("x".to_string()),
                StatusCode::BAD_REQUEST,
            ),
            (HostError::NotRunning, StatusCode::BAD_REQUEST),
            (
                HostError::UnsupportedBackend("x".to_string()),
                StatusCode::BAD_REQUEST,
            ),
            (
                HostError::SessionNotFound(SessionId::new()),
                StatusCode::NOT_FOUND,
            ),
            (HostError::Busy, StatusCode::CONFLICT),
            (
                HostError::StaleRequest(RequestId::new()),
                StatusCode::CONFLICT,
            ),
            (HostError::WorkerClosed, StatusCode::CONFLICT),
        ];
        for (err, expected) in cases {
            let (status, _) = map_host_error(err);
            assert_eq!(status, expected);
        }
    }
}
