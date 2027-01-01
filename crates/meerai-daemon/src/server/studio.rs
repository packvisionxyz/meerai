use meerai_protocol::studio::{
    AddStudioReviewCommentRequest, AiSdkCodegenRequest, AiSdkCodegenResponse,
    AnswerStudioQuestionRequest, ApplyStudioChangeRequestRequest, ApplyStudioChatSkillRequest,
    ApproveStudioChatRequest, ArenaDiffLineDto, ArenaModelOutputDto, AtlasPageDto,
    AtlasPlacementDto, AudioBounceRequest, AudioBounceResponse, AudioWaveformResponse,
    AuditDesignRequest, AuditDesignResponse, CodegenFileDto, CodegenPreviewRequest,
    CodegenPreviewResponse, CompactReplaceStudioThreadRequest, CompactReplaceStudioThreadResponse,
    ComputedRectDto, ContinueStudioCrRequest, ConvertSubtitlesRequest, ConvertSubtitlesResponse,
    CopyStudioProvidersResponse, CreateStudioBoardColumnRequest, CreateStudioChangeRequestRequest,
    CreateStudioCrFromReviewRequest, CreateStudioCrSubtaskRequest, CreateStudioEpicRequest,
    CreateStudioMilestoneRequest, CreateStudioProjectLinkRequest, CreateStudioProjectRequest,
    CreateStudioReviewRequest, CreateStudioThreadRequest, DecideStudioPermissionRequest,
    DesignAuditIssueDto, DispatchStudioWorkerRequest, DotLottieStepRequest, DotLottieStepResponse,
    ExecuteStudioCrRequest, ExportDesignCodeRequest, ExportDesignCodeResponse,
    ExportDesignTokensRequest, ExportDesignTokensResponse, InspectOtelTraceResponse,
    LayoutScreenRequest, LayoutScreenResponse, McpLabProbeRequest, McpLabProbeResponse,
    McpLabToolBudgetDto, MigrateStudioProjectRequest, MigrateStudioProjectResponse,
    MotionReframeRequest, MotionReframeResponse, MoveStudioCrSubtaskRequest,
    OpenStudioProjectRequest, OpenStudioProjectResponse, OpenStudioProjectStatus, OtelSpanDto,
    PackAtlasRequest, PackAtlasResponse, PhysicsBodyStateDto, PhysicsSimulateRequest,
    PhysicsSimulateResponse, PixelDiffBoxDto, ProposeStudioConstitutionRequest,
    ProposeStudioConstitutionResponse, ReframedElementDto, RejectedStudioPackDto,
    RenameStudioProjectRequest, ReorderStudioChangeRequestsRequest, RequestStudioCrChangesRequest,
    ResetStudioChatRequest, RetryStudioCrSubtaskRequest, RetryStudioCrSubtaskResponse,
    RevertStudioCrRequest, RunEvalSuiteRequest, RunPromptArenaRequest, RunPromptArenaResponse,
    SaveStudioMediaProviderRequest, SendStudioChatPromptRequest, SliceSpritesheetRequest,
    SliceSpritesheetResponse, SnapshotDiffRequest, SnapshotDiffResponse, SpineBonePoseDto,
    SpineEvalRequest, SpineEvalResponse, SpriteSliceRectDto, StartPlaytestRequest,
    SteerStudioCrRequest, SteerStudioCrResponse, StopPlaytestRequest,
    StoreStudioMcpCredentialsRequest, StudioAssetDto, StudioAssetEdgeDto, StudioAssetsResponse,
    StudioAutomationPolicyDto, StudioBinariesResponse, StudioBinaryStatusDto, StudioBoardColumnDto,
    StudioBoardColumnsResponse, StudioChangeRequestDetailResponse, StudioChangeRequestDto,
    StudioChangeRequestsResponse, StudioChatApprovalDto, StudioChatEntryDto, StudioChatQuestionDto,
    StudioChatQuestionOptionDto, StudioChatQuestionPromptDto, StudioChatStateResponse,
    StudioConstitutionResponse, StudioCrDiffResponse, StudioCrLogEntryDto, StudioCrSubtaskDto,
    StudioCustomRoleRequest, StudioCustomToolDto, StudioCustomToolsResponse,
    StudioDocumentResponse, StudioEpicDto, StudioEpicsResponse, StudioEvalRunDto,
    StudioEvalRunsResponse, StudioFileEntryDto, StudioFileReadResponse, StudioFileWriteRequest,
    StudioGitChangesResponse, StudioGitCommitRequest, StudioGitCommitResponse,
    StudioGitDefaultsResponse, StudioGitStageRequest, StudioGraphResponse,
    StudioHistoryDocumentResponse, StudioHistorySearchHitDto, StudioHistorySearchResponse,
    StudioIndexSummaryDto, StudioJobActivityDto, StudioJobDto, StudioJobsResponse,
    StudioLogRetentionDto, StudioManifestResponse, StudioMcpAuthStatusDto,
    StudioMcpCatalogResponse, StudioMcpOAuthCompleteRequest, StudioMcpOAuthStartDto,
    StudioMcpPresetDto, StudioMcpProjectRequest, StudioMediaProviderDto,
    StudioMediaProvidersResponse, StudioMigrationActionDto, StudioMigrationItemDto,
    StudioMigrationReportDto, StudioMilestoneDto, StudioMilestonesResponse,
    StudioNeedsReviewApprovalDto, StudioNeedsReviewChangeRequestDto, StudioNeedsReviewQuestionDto,
    StudioNeedsReviewResponse, StudioNetworkPolicyDto, StudioPacksResponse,
    StudioPermissionRequestDto, StudioPermissionRequestsResponse, StudioPlaytestLogsResponse,
    StudioPlaytestRunDto, StudioProjectDto, StudioProjectFilesResponse,
    StudioProjectGovernanceRequest, StudioProjectLinkDto, StudioProjectLinksResponse,
    StudioProjectsResponse, StudioReviewCommentDto, StudioReviewCommentsResponse, StudioReviewDto,
    StudioReviewsResponse, StudioRoleInstructionsResponse, StudioSkillDto, StudioSkillsResponse,
    StudioSnapshotDto, StudioSseEvent, StudioStarterOptionDto, StudioStarterPromptDto,
    StudioTemplateDto, StudioTemplatesResponse, StudioThreadDto, StudioThreadsResponse,
    StudioTicketCommitDto, StudioTicketHistoryEntryDto, StudioWorkbenchPanelDto, StudioWorkerDto,
    StudioWorkersResponse, TimelineOtioRequest, TimelineOtioResponse, TimelineRenderPlanRequest,
    TimelineRenderPlanResponse, TranscriptCutRequest, TranscriptCutResponse,
    TurntableCaptureRequest, TurntableCaptureResponse, UpdateStudioAutomationPolicyRequest,
    UpdateStudioBoardColumnRequest, UpdateStudioChangeRequestRequest,
    UpdateStudioConstitutionRequest, UpdateStudioCrSubtaskRequest, UpdateStudioDocumentRequest,
    UpdateStudioEpicRequest, UpdateStudioLogRetentionRequest, UpdateStudioManifestRequest,
    UpdateStudioMcpConfigRequest, UpdateStudioMilestoneRequest, UpdateStudioModulesRequest,
    UpdateStudioNetworkPolicyRequest, UpdateStudioProjectDefaultsRequest,
    UpdateStudioReviewStatusRequest, UpdateStudioRoleInstructionsRequest,
    UpdateStudioThreadRequest, UpdateStudioWorkerRequest, UploadSnapshotRequest,
    ValidateA2aCardRequest, ValidateA2aCardResponse,
};
use meerai_store::{
    StudioApprovalMode, StudioAssetEdge, StudioAssetKind, StudioAssetRecord, StudioEvalRun,
    StudioGenerationJob, StudioJobKind, StudioKind, StudioModule, StudioPlaytestRun, StudioProject,
    StudioProjectLink, StudioSnapshotRecord, StudioSnapshotSource, StudioToolProfile,
};
use meerai_studio::{
    AiSdkTarget, ArenaModelTarget, ArenaRunInput, AtlasPackRequest, AtlasSpriteInput,
    CreateStudioProjectInput, DesignCodegenTarget, DiffLineKind, DispatchWorkerInput, EvalRunInput,
    McpLabProbeInput, McpToolSpec, OpenStudioProjectOutcome, PLAYTEST_NON_SANDBOXED_DISCLOSURE,
    SaveStudioMediaProviderInput, Scene3dNode, Scene3dSpec, StudioAnchorKind, StudioAuthorKind,
    StudioChangeRequest, StudioChangeRequestPatch, StudioChangeRequestStatus, StudioCrSubtask,
    StudioCrSubtaskPatch, StudioEpic, StudioEpicPatch, StudioEpicStatus, StudioError, StudioEvent,
    StudioExecutionMode, StudioGitAuthor, StudioIssuePriority, StudioMigrateOptions,
    StudioMigrationAction, StudioMigrationItemKind, StudioMigrationReport, StudioMilestone,
    StudioMilestonePatch, StudioMilestoneStatus, StudioReview, StudioReviewComment,
    StudioReviewSeverity, StudioReviewStatus, StudioSubtaskStatus, StudioTemplateCategory,
    StudioWorkerView, UpdateStudioMcpConfigInput, UpdateStudioWorkerInput, WcagTarget,
    detect_default_git_author,
};
use tokio::sync::{broadcast, mpsc, watch};

use super::*;

const STUDIO_PREVIEW_HTML: &str = include_str!("studio_preview.html");
const STUDIO_PREVIEW_CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self' http://127.0.0.1:* http://localhost:*; frame-src http://127.0.0.1:* http://localhost:*";

async fn blocking_studio<T, F>(f: F) -> Result<T, StudioError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, StudioError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|err| StudioError::Internal(format!("studio blocking task failed: {err}")))?
}

pub(super) async fn dispatch_studio_api(
    state: &Arc<AppState>,
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    method: &Method,
    path: &str,
) -> Response<RespBody> {
    let req = match providers::try_dispatch_provider_route(
        state,
        &mount.opener,
        &mount.registry,
        providers::ProviderRouteStyle::Studio,
        method,
        path,
        req,
    )
    .await
    {
        Ok(resp) => return resp,
        Err(req) => req,
    };
    match *method {
        Method::GET => dispatch_get(state, mount, req, path).await,
        Method::POST => dispatch_post(state, mount, req, path).await,
        Method::PUT => dispatch_put(mount, req, path).await,
        Method::PATCH => dispatch_patch(mount, req, path).await,
        Method::DELETE => dispatch_delete(mount, req, path).await,
        _ => method_not_allowed(),
    }
}

async fn dispatch_get(
    state: &Arc<AppState>,
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    let query = parse_query_params(req.uri().query());
    match path {
        "/api/studio/templates" => {
            let (packs, _) = mount.engine.list_packs();
            let templates = packs.into_iter().map(map_pack_to_dto).collect();
            json_response(StatusCode::OK, &StudioTemplatesResponse { templates })
        }
        "/api/studio/packs" => {
            let (packs, rejected) = mount.engine.list_packs();
            json_response(
                StatusCode::OK,
                &StudioPacksResponse {
                    packs: packs.into_iter().map(map_pack_to_dto).collect(),
                    rejected: rejected
                        .into_iter()
                        .map(|r| RejectedStudioPackDto {
                            id: r.id,
                            path: r.path,
                            reasons: r.reasons,
                        })
                        .collect(),
                },
            )
        }
        "/api/studio/toolchains" => {
            let engine = mount.engine.clone();
            let toolchains = tokio::task::spawn_blocking(move || engine.probe_host_toolchains())
                .await
                .unwrap_or_default()
                .into_iter()
                .map(map_toolchain_status)
                .collect();
            json_response(
                StatusCode::OK,
                &meerai_protocol::studio::StudioHostToolchainsResponse { toolchains },
            )
        }
        "/api/studio/projects" => match mount.engine.list_projects() {
            Ok(projects) => json_response(
                StatusCode::OK,
                &StudioProjectsResponse {
                    projects: projects.into_iter().map(map_project).collect(),
                },
            ),
            Err(err) => studio_err_response(err),
        },
        "/api/studio/media-providers" => match mount.engine.list_media_providers() {
            Ok(list) => json_response(
                StatusCode::OK,
                &StudioMediaProvidersResponse {
                    providers: list
                        .into_iter()
                        .map(|p| StudioMediaProviderDto {
                            id: p.id,
                            name: p.name,
                            modality: p.modality,
                            base_url: p.base_url,
                            default_model: p.default_model,
                            has_api_key: p.has_api_key,
                        })
                        .collect(),
                },
            ),
            Err(err) => studio_err_response(err),
        },
        "/api/studio/mcp/catalog" => {
            let project_id = query.get("projectId").map(String::as_str);
            let scope = query.get("scope").map(String::as_str);
            match mount.engine.list_mcp_catalog(project_id, scope).await {
                Ok(entries) => json_response(
                    StatusCode::OK,
                    &StudioMcpCatalogResponse {
                        presets: entries
                            .into_iter()
                            .map(|e| StudioMcpPresetDto {
                                id: e.preset.id,
                                name: e.preset.name,
                                category: e.preset.category.as_str().to_string(),
                                kind: e.preset.kind.as_str().to_string(),
                                transports: e
                                    .preset
                                    .transports
                                    .into_iter()
                                    .map(|t| t.as_str().to_string())
                                    .collect(),
                                auth_modes: e
                                    .preset
                                    .auth_modes
                                    .into_iter()
                                    .map(|a| a.as_str().to_string())
                                    .collect(),
                                default_approval_mode: e.preset.default_approval_mode,
                                is_open_weights: e.preset.is_open_weights,
                                estimated_unit_cost_usd: e.preset.estimated_unit_cost_usd,
                                requires_explicit_approval: e.preset.requires_explicit_approval,
                                enabled: e.enabled,
                                configured: e.configured,
                                trusted: e.trusted,
                                status: e.status,
                                has_credentials: e.has_credentials,
                                detail: e.detail,
                            })
                            .collect(),
                    },
                ),
                Err(err) => studio_err_response(err),
            }
        }
        "/api/studio/events" => handle_events(state, mount),
        "/api/studio/browser/status" => {
            json_response(StatusCode::OK, &mount.engine.browser_status())
        }
        "/api/studio/git/defaults" => {
            let defaults = detect_default_git_author();
            json_response(
                StatusCode::OK,
                &StudioGitDefaultsResponse {
                    user_name: defaults.name,
                    user_email: defaults.email,
                },
            )
        }
        _ => {
            if let Some((project_id, run_id)) = extract_project_pair(path, "/dev/evals/", "") {
                return match mount.engine.get_eval_run(project_id, run_id) {
                    Ok(run) => json_response(StatusCode::OK, &map_eval_run(run)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/dev/evals") {
                let limit = query
                    .get("limit")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(50);
                return match mount.engine.list_eval_runs(id, limit) {
                    Ok(runs) => json_response(
                        StatusCode::OK,
                        &StudioEvalRunsResponse {
                            runs: runs.into_iter().map(map_eval_run).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, asset_id)) = extract_project_pair(path, "/dev/traces/", "") {
                return match mount.engine.inspect_otel_trace(project_id, asset_id) {
                    Ok(insp) => json_response(
                        StatusCode::OK,
                        &InspectOtelTraceResponse {
                            trace_id: insp.summary.trace_id,
                            span_count: insp.summary.span_count,
                            total_duration_ms: insp.summary.total_duration_ms,
                            input_tokens: insp.summary.input_tokens,
                            output_tokens: insp.summary.output_tokens,
                            cache_read_tokens: insp.summary.cache_read_tokens,
                            cache_hit_pct: insp.summary.cache_hit_pct,
                            models_used: insp.summary.models_used,
                            spans: insp
                                .trace
                                .spans
                                .into_iter()
                                .map(|s| OtelSpanDto {
                                    trace_id: s.trace_id,
                                    span_id: s.span_id,
                                    parent_span_id: s.parent_span_id,
                                    name: s.name,
                                    start_time_ms: s.start_time_ms,
                                    end_time_ms: s.end_time_ms,
                                    attributes: s.attributes,
                                })
                                .collect(),
                            exported_json: insp.exported_json,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, asset_id)) = extract_project_pair(path, "/audio/", "/waveform")
            {
                return match mount.engine.analyze_audio_asset(project_id, asset_id) {
                    Ok(report) => json_response(
                        StatusCode::OK,
                        &AudioWaveformResponse {
                            sample_rate: report.sample_rate,
                            channels: report.channels,
                            duration_ms: report.duration_ms,
                            integrated_lufs: report.integrated_lufs,
                            true_peak_dbtp: report.true_peak_dbtp,
                            waveform_peaks: report.waveform_peaks,
                            spectrogram_bins: report.spectrogram_bins,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, asset_id)) = extract_project_pair(path, "/assets/", "/file") {
                return handle_get_asset_file(state, mount, project_id, asset_id);
            }
            if let Some((project_id, asset_id)) =
                extract_project_pair(path, "/shaders/", "/validate")
            {
                let stage = query.get("stage").map(String::as_str);
                return match mount
                    .engine
                    .validate_shader_asset(project_id, asset_id, stage)
                {
                    Ok(report) => json_response(StatusCode::OK, &report),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, asset_id)) =
                extract_project_pair(path, "/assets/", "/document")
            {
                return match mount.engine.read_asset_document(project_id, asset_id) {
                    Ok(doc) => json_response(
                        StatusCode::OK,
                        &StudioDocumentResponse {
                            project_id: doc.project_id,
                            asset_id: doc.asset_id,
                            rel_path: doc.rel_path,
                            content: doc.content,
                            sha256: doc.sha256,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, asset_id)) = extract_project_pair(path, "/assets/", "") {
                return match mount.engine.get_asset(project_id, asset_id) {
                    Ok(asset) => json_response(StatusCode::OK, &map_asset(asset)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/assets") {
                let kind_filter = match query.get("kind").map(String::as_str) {
                    Some(raw) => match StudioAssetKind::parse(raw) {
                        Ok(kind) => Some(kind),
                        Err(err) => {
                            return json_error(
                                StatusCode::BAD_REQUEST,
                                ApiErrorCode::BadRequest,
                                &err.to_string(),
                            );
                        }
                    },
                    None => None,
                };
                return match mount.engine.list_assets(id, kind_filter) {
                    Ok(assets) => json_response(
                        StatusCode::OK,
                        &StudioAssetsResponse {
                            assets: assets.into_iter().map(map_asset).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/graph") {
                return match mount.engine.get_graph(id) {
                    Ok(graph) => json_response(
                        StatusCode::OK,
                        &StudioGraphResponse {
                            project_id: graph.project_id,
                            assets: graph.assets.into_iter().map(map_asset).collect(),
                            edges: graph.edges.into_iter().map(map_edge).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/constitution") {
                return match mount.engine.read_constitution(id) {
                    Ok(doc) => json_response(
                        StatusCode::OK,
                        &StudioConstitutionResponse {
                            project_id: doc.project_id,
                            rel_path: doc.rel_path,
                            content: doc.content,
                            sha256: doc.sha256,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/workers") {
                return match mount.engine.list_workers(id) {
                    Ok(workers) => json_response(
                        StatusCode::OK,
                        &StudioWorkersResponse {
                            workers: workers.into_iter().map(map_worker).collect(),
                            acp_presets: meerai_host::BUILTIN_ACP_PRESET_IDS
                                .iter()
                                .map(|id| (*id).to_string())
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/jobs") {
                let limit = query
                    .get("limit")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(100);
                return match mount.engine.list_jobs(id, limit) {
                    Ok(jobs) => json_response(
                        StatusCode::OK,
                        &StudioJobsResponse {
                            jobs: jobs
                                .into_iter()
                                .map(|job| {
                                    let activity = mount.engine.job_activity(&job.id);
                                    map_job(job, activity)
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/manifest") {
                return match mount.engine.read_manifest(id) {
                    Ok(doc) => json_response(StatusCode::OK, &map_manifest(doc)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/migration") {
                let engine = mount.engine.clone();
                let project_id = id.to_string();
                let res = tokio::task::spawn_blocking(move || {
                    engine.check_project_migration(&project_id)
                })
                .await;
                return match res {
                    Ok(Ok(report)) => json_response(StatusCode::OK, &map_migration_report(report)),
                    Ok(Err(err)) => studio_err_response(err),
                    Err(err) => internal_error(&format!("migration check task failed: {err}")),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/chat") {
                return match mount.engine.get_chat_state(id) {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/threads") {
                return match mount.engine.list_threads(id) {
                    Ok(threads) => json_response(
                        StatusCode::OK,
                        &StudioThreadsResponse {
                            threads: threads.into_iter().map(map_thread).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) = extract_project_pair(path, "/threads/", "") {
                return match mount.engine.get_thread_state(project_id, thread_id).await {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/network") {
                return match mount.engine.get_project_network_policy(id) {
                    Ok(policy) => json_response(
                        StatusCode::OK,
                        &StudioNetworkPolicyDto {
                            mode: policy.mode.as_str().to_string(),
                            allowlist: policy.allowlist,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/automation") {
                return match mount.engine.get_project_automation_policy(id) {
                    Ok(policy) => json_response(
                        StatusCode::OK,
                        &StudioAutomationPolicyDto {
                            mode: policy.mode.as_str().to_string(),
                            auto_commit: policy.auto_commit,
                            max_review_rounds: policy.max_review_rounds,
                            reviewer_role: policy.reviewer_role,
                            verify_commands: policy.verify_commands,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/retention") {
                return match mount.engine.get_project_log_retention(id) {
                    Ok(retention_days_info) => json_response(
                        StatusCode::OK,
                        &StudioLogRetentionDto {
                            retention_days_info,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/history/search") {
                let q = query.get("q").map(String::as_str).unwrap_or("");
                let status = query.get("status").map(String::as_str);
                let cr_id = query.get("crId").map(String::as_str);
                let limit = query
                    .get("limit")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(20)
                    .clamp(1, 50);
                return match mount
                    .engine
                    .search_history(id, q, status, cr_id, limit, false)
                {
                    Ok(hits) => json_response(
                        StatusCode::OK,
                        &StudioHistorySearchResponse {
                            hits: hits
                                .into_iter()
                                .map(|h| StudioHistorySearchHitDto {
                                    issue_key: h.issue_key,
                                    cr_id: h.cr_id,
                                    title: h.title,
                                    source: h.source.as_str().to_string(),
                                    status: h.status,
                                    level: h.level,
                                    snippet: h.snippet,
                                    timestamp_ms: h.timestamp_ms,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, issue_key)) = extract_project_pair(path, "/history/", "") {
                return match mount.engine.get_history_document(
                    project_id,
                    issue_key,
                    meerai_studio::MAX_HISTORY_READ_BYTES_API,
                ) {
                    Ok(doc) => json_response(
                        StatusCode::OK,
                        &StudioHistoryDocumentResponse {
                            issue_key: doc.issue_key,
                            title: doc.title,
                            status: doc.status,
                            content: doc.content,
                            truncated: doc.truncated,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/binaries") {
                return match mount.engine.list_project_binaries(id) {
                    Ok(binaries) => json_response(
                        StatusCode::OK,
                        &StudioBinariesResponse {
                            binaries: binaries.into_iter().map(map_binary_status).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/permissions") {
                let pending_only = parse_query_params(req.uri().query())
                    .get("pending")
                    .is_some_and(|v| v == "true" || v == "1");
                let _ = mount
                    .engine
                    .sync_untrusted_workspace_permissions(id, None, None)
                    .await;
                return match mount.engine.list_permission_requests(id, pending_only) {
                    Ok(requests) => json_response(
                        StatusCode::OK,
                        &StudioPermissionRequestsResponse {
                            requests: requests.into_iter().map(map_permission_request).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/needs-review") {
                let _ = mount
                    .engine
                    .sync_untrusted_workspace_permissions(id, None, None)
                    .await;
                return match mount.engine.list_needs_review(id) {
                    Ok(nr) => json_response(
                        StatusCode::OK,
                        &StudioNeedsReviewResponse {
                            approvals: nr
                                .approvals
                                .into_iter()
                                .map(|a| StudioNeedsReviewApprovalDto {
                                    project_id: a.project_id,
                                    thread_id: a.thread_id,
                                    job_id: a.job_id,
                                    session_id: a.session_id,
                                    role_id: a.role_id,
                                    request_id: a.request_id,
                                    tool_name: a.tool_name,
                                    summary: a.summary,
                                    effect: a.effect,
                                })
                                .collect(),
                            questions: nr
                                .questions
                                .into_iter()
                                .map(|q| StudioNeedsReviewQuestionDto {
                                    project_id: q.project_id,
                                    thread_id: q.thread_id,
                                    job_id: q.job_id,
                                    session_id: q.session_id,
                                    role_id: q.role_id,
                                    request_id: q.request_id,
                                    questions: map_question_prompt_dtos(q.questions),
                                })
                                .collect(),
                            change_requests_in_review: nr.change_requests_in_review,
                            change_requests: nr
                                .change_requests
                                .into_iter()
                                .map(|cr| StudioNeedsReviewChangeRequestDto {
                                    id: cr.id,
                                    issue_key: cr.issue_key,
                                    title: cr.title,
                                    status: cr.status,
                                    attention_reason: cr.attention_reason,
                                    execution_mode: cr.execution_mode,
                                    review_round: cr.review_round,
                                    max_review_rounds: cr.max_review_rounds,
                                    reviewer_running: cr.reviewer_running,
                                    last_review_verdict: cr.last_review_verdict,
                                    last_review_summary: cr.last_review_summary,
                                    subtasks_completed: cr.subtasks_completed,
                                    subtasks_total: cr.subtasks_total,
                                    files_changed: cr.files_changed,
                                    updated_at_ms: cr.updated_at_ms,
                                })
                                .collect(),
                            permission_requests: nr
                                .permission_requests
                                .into_iter()
                                .map(map_permission_request)
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, role_id)) =
                extract_project_pair(path, "/workers/", "/instructions")
            {
                return match mount.engine.read_role_instructions(project_id, role_id) {
                    Ok(doc) => json_response(
                        StatusCode::OK,
                        &StudioRoleInstructionsResponse {
                            project_id: doc.project_id,
                            role_id: doc.role_id,
                            rel_path: doc.rel_path,
                            content: doc.content,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/tools") {
                return match mount.engine.list_project_custom_tools(id) {
                    Ok(tools) => json_response(
                        StatusCode::OK,
                        &StudioCustomToolsResponse {
                            tools: tools
                                .into_iter()
                                .map(|t| StudioCustomToolDto {
                                    id: t.id,
                                    description: t.description,
                                    command: t.command,
                                    args: t.args,
                                    enabled: t.enabled,
                                    effect: format!("{:?}", t.effect).to_ascii_lowercase(),
                                    timeout_ms: t.timeout_ms,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/skills") {
                return match mount.engine.list_project_skills(id) {
                    Ok(skills) => json_response(
                        StatusCode::OK,
                        &StudioSkillsResponse {
                            skills: skills
                                .into_iter()
                                .map(|s| StudioSkillDto {
                                    id: s.id,
                                    source: s.source,
                                    description: s.description,
                                    rel_path: s.rel_path,
                                    model_invocable: s.model_invocable,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/links") {
                return match mount.engine.list_project_links(id) {
                    Ok(links) => json_response(
                        StatusCode::OK,
                        &StudioProjectLinksResponse {
                            links: links.into_iter().map(map_project_link).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, checkpoint_id)) =
                extract_project_pair(path, "/checkpoints/", "/diff")
            {
                let to_ref = query
                    .get("to")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let repo = query
                    .get("repo")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let include_patch =
                    matches!(query.get("patch").map(String::as_str), Some("true" | "1"));
                let engine = mount.engine.clone();
                let pid = project_id.to_string();
                let cid = checkpoint_id.to_string();
                return match tokio::task::spawn_blocking(move || {
                    engine.diff_checkpoint_in_repo(
                        &pid,
                        repo.as_deref(),
                        &cid,
                        to_ref.as_deref(),
                        include_patch,
                    )
                })
                .await
                {
                    Ok(Ok(diff)) => {
                        json_response(StatusCode::OK, &checkpoints::map_checkpoint_diff(diff))
                    }
                    Ok(Err(err)) => studio_err_response(err),
                    Err(err) => studio_err_response(StudioError::Internal(err.to_string())),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/checkpoints") {
                let limit = query
                    .get("limit")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(50);
                let repo = query
                    .get("repo")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let engine = mount.engine.clone();
                let pid = id.to_string();
                return match tokio::task::spawn_blocking(move || {
                    engine.list_checkpoints_in_repo(&pid, repo.as_deref(), limit)
                })
                .await
                {
                    Ok(Ok(list)) => json_response(
                        StatusCode::OK,
                        &meerai_protocol::WorkspaceCheckpointsResponse {
                            checkpoints: list
                                .into_iter()
                                .map(checkpoints::map_checkpoint_summary)
                                .collect(),
                        },
                    ),
                    Ok(Err(err)) => studio_err_response(err),
                    Err(err) => studio_err_response(StudioError::Internal(err.to_string())),
                };
            }
            if let Some((project_id, review_id)) =
                extract_project_pair(path, "/reviews/", "/comments")
            {
                return match mount.engine.list_review_comments(project_id, review_id) {
                    Ok(comments) => json_response(
                        StatusCode::OK,
                        &StudioReviewCommentsResponse {
                            comments: comments.into_iter().map(map_review_comment).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/reviews") {
                let status = match query.get("status").map(String::as_str) {
                    Some(raw) if !raw.is_empty() => match StudioReviewStatus::parse(raw) {
                        Ok(s) => Some(s),
                        Err(err) => {
                            return json_error(
                                StatusCode::BAD_REQUEST,
                                ApiErrorCode::BadRequest,
                                &err.to_string(),
                            );
                        }
                    },
                    _ => None,
                };
                return match mount.engine.list_reviews(id, status) {
                    Ok(reviews) => json_response(
                        StatusCode::OK,
                        &StudioReviewsResponse {
                            reviews: reviews.into_iter().map(map_review).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/repos/graph") {
                return match mount.engine.get_project_repo_graph(id) {
                    Ok(graph) => json_response(StatusCode::OK, &map_repo_graph(graph)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/repos") {
                return match mount.engine.list_project_repos(id) {
                    Ok(repos) => json_response(
                        StatusCode::OK,
                        &meerai_protocol::studio::StudioProjectReposResponse {
                            project_id: id.to_string(),
                            repos: repos.into_iter().map(map_project_repo).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/files/read") {
                let rel_path = query.get("path").map(String::as_str).unwrap_or("");
                let repo = query.get("repo").map(String::as_str);
                return match mount
                    .engine
                    .read_project_text_file_in_repo(id, repo, rel_path)
                {
                    Ok(file) => json_response(
                        StatusCode::OK,
                        &StudioFileReadResponse {
                            project_id: file.project_id,
                            rel_path: file.rel_path,
                            content: file.content,
                            sha256: file.sha256,
                            truncated: file.truncated,
                            size_bytes: file.size_bytes,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/files") {
                let rel_dir = query.get("path").map(String::as_str).unwrap_or("");
                let repo = query.get("repo").map(String::as_str);
                let show_hidden =
                    matches!(query.get("hidden").map(String::as_str), Some("true" | "1"));
                return match mount
                    .engine
                    .list_project_dir_in_repo(id, repo, rel_dir, show_hidden)
                {
                    Ok(listing) => json_response(
                        StatusCode::OK,
                        &StudioProjectFilesResponse {
                            project_id: listing.project_id,
                            root_path: listing.root_path,
                            rel_path: listing.rel_path,
                            parent_rel_path: listing.parent_rel_path,
                            entries: listing
                                .entries
                                .into_iter()
                                .map(|e| StudioFileEntryDto {
                                    name: e.name,
                                    rel_path: e.rel_path,
                                    is_dir: e.is_dir,
                                    size_bytes: e.size_bytes,
                                    modified_ms: e.modified_ms,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/board/columns") {
                return match mount.engine.list_board_columns(id) {
                    Ok(items) => json_response(
                        StatusCode::OK,
                        &StudioBoardColumnsResponse {
                            columns: items
                                .into_iter()
                                .map(|c| StudioBoardColumnDto {
                                    id: c.id,
                                    label: c.label,
                                    sort_order: c.sort_order,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/milestones")
                .or_else(|| extract_segment(path, "/api/studio/projects/", "/initiatives"))
            {
                return match mount.engine.list_milestones(id) {
                    Ok(items) => json_response(
                        StatusCode::OK,
                        &StudioMilestonesResponse {
                            milestones: items.into_iter().map(map_milestone).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/epics") {
                let milestone_id = query
                    .get("milestoneId")
                    .or_else(|| query.get("milestone_id"))
                    .map(String::as_str);
                return match mount.engine.list_epics(id, milestone_id) {
                    Ok(items) => json_response(
                        StatusCode::OK,
                        &StudioEpicsResponse {
                            epics: items.into_iter().map(map_epic).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/diff")
            {
                let include_patch = matches!(
                    query.get("includePatch").map(String::as_str),
                    Some("true" | "1")
                );
                let engine = mount.engine.clone();
                let pid = project_id.to_string();
                let cid = cr_id.to_string();
                return match blocking_studio(move || {
                    engine.diff_change_request(&pid, &cid, include_patch)
                })
                .await
                {
                    Ok(diff) => json_response(
                        StatusCode::OK,
                        &StudioCrDiffResponse {
                            change_request_id: diff.change_request_id,
                            execution_mode: diff.execution_mode,
                            worktree_path: diff.worktree_path,
                            files_changed: diff.files_changed,
                            files: diff
                                .files
                                .into_iter()
                                .map(checkpoints::map_checkpoint_diff_entry)
                                .collect(),
                            patch: diff.patch,
                            patch_truncated: diff.patch_truncated,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) = extract_project_pair(path, "/change-requests/", "") {
                return match mount.engine.get_change_request_detail(project_id, cr_id) {
                    Ok((cr, subtasks)) => {
                        let jobs = mount
                            .engine
                            .list_cr_jobs(project_id, cr_id)
                            .unwrap_or_default()
                            .into_iter()
                            .map(|job| {
                                let activity = mount.engine.job_activity(&job.id);
                                map_job(job, activity)
                            })
                            .collect();
                        let log_limit = query.get("logLimit").and_then(|s| s.parse::<usize>().ok());
                        let log_before = query.get("logBefore").and_then(|raw| {
                            if let Some((ts_s, id_s)) = raw.split_once(':') {
                                Some(meerai_store::StudioCrLogCursor {
                                    timestamp_ms: ts_s.parse::<i64>().ok()?,
                                    id: id_s.parse::<i64>().ok()?,
                                })
                            } else {
                                Some(meerai_store::StudioCrLogCursor {
                                    timestamp_ms: raw.parse::<i64>().ok()?,
                                    id: i64::MAX,
                                })
                            }
                        });
                        let log_page = mount
                            .engine
                            .list_cr_logs(project_id, cr_id, log_limit, log_before)
                            .unwrap_or(meerai_studio::StudioCrLogPageView {
                                entries: Vec::new(),
                                has_more: false,
                                total_count: 0,
                            });
                        let logs = log_page
                            .entries
                            .into_iter()
                            .map(|entry| StudioCrLogEntryDto {
                                id: entry.id,
                                timestamp_ms: entry.timestamp_ms,
                                level: entry.level,
                                source: entry.source,
                                message: entry.message,
                                job_id: entry.job_id,
                                subtask_id: entry.subtask_id,
                            })
                            .collect();
                        let history = cr
                            .history
                            .iter()
                            .map(|h| StudioTicketHistoryEntryDto {
                                timestamp_ms: h.timestamp_ms,
                                actor: h.actor.clone(),
                                kind: h.kind.clone(),
                                summary: h.summary.clone(),
                            })
                            .collect();
                        let mut change_request =
                            map_change_request_with_subtasks(cr, subtasks.clone());
                        change_request.subtasks = subtasks
                            .iter()
                            .cloned()
                            .map(|st| map_cr_subtask_for_mount(mount, st))
                            .collect();
                        change_request.review_queue_position =
                            mount.engine.review_queue_position(project_id, cr_id);
                        json_response(
                            StatusCode::OK,
                            &StudioChangeRequestDetailResponse {
                                change_request,
                                subtasks: subtasks
                                    .into_iter()
                                    .map(|st| map_cr_subtask_for_mount(mount, st))
                                    .collect(),
                                jobs,
                                logs,
                                has_more_logs: log_page.has_more,
                                total_log_count: log_page.total_count,
                                history,
                            },
                        )
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/change-requests") {
                let milestone_id = query
                    .get("milestoneId")
                    .or_else(|| query.get("milestone_id"))
                    .map(String::as_str);
                let epic_id = query
                    .get("epicId")
                    .or_else(|| query.get("epic_id"))
                    .map(String::as_str);
                let status = match query.get("status").map(String::as_str) {
                    Some(raw) if !raw.trim().is_empty() => {
                        match StudioChangeRequestStatus::parse(raw) {
                            Ok(s) => Some(s),
                            Err(err) => {
                                return json_error(
                                    StatusCode::BAD_REQUEST,
                                    ApiErrorCode::BadRequest,
                                    &err.to_string(),
                                );
                            }
                        }
                    }
                    _ => None,
                };
                return match mount.engine.list_change_requests_filtered(
                    id,
                    milestone_id,
                    epic_id,
                    status,
                ) {
                    Ok(items) => json_response(
                        StatusCode::OK,
                        &StudioChangeRequestsResponse {
                            change_requests: items
                                .into_iter()
                                .map(|cr| map_change_request_for_mount(mount, cr))
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, run_id)) = extract_project_pair(path, "/playtest/", "/logs") {
                return match mount.engine.get_playtest_logs(project_id, run_id) {
                    Ok(lines) => json_response(
                        StatusCode::OK,
                        &StudioPlaytestLogsResponse {
                            run_id: run_id.to_string(),
                            lines,
                            disclosure: PLAYTEST_NON_SANDBOXED_DISCLOSURE.to_string(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/changes/diff") {
                let engine = mount.engine.clone();
                let id_owned = id.to_string();
                let rel_path = query.get("path").cloned().unwrap_or_default();
                let status = query.get("status").cloned();
                let repo = query.get("repo").cloned();
                return match blocking_studio(move || {
                    engine.diff_project_git_file_in_repo(
                        &id_owned,
                        repo.as_deref(),
                        &rel_path,
                        status.as_deref(),
                    )
                })
                .await
                {
                    Ok(view) => {
                        json_response(StatusCode::OK, &checkpoints::map_git_file_diff(view))
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/changes") {
                let engine = mount.engine.clone();
                let id_owned = id.to_string();
                let repo = query.get("repo").cloned();
                return match blocking_studio(move || {
                    engine.list_project_git_changes_in_repo(&id_owned, repo.as_deref())
                })
                .await
                {
                    Ok(report) => json_response(
                        StatusCode::OK,
                        &StudioGitChangesResponse {
                            project_id: report.project_id,
                            is_git_repo: report.is_git_repo,
                            entries: report
                                .entries
                                .into_iter()
                                .map(checkpoints::map_git_change_entry)
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/environment") {
                let engine = mount.engine.clone();
                let id_owned = id.to_string();
                return match blocking_studio(move || engine.inspect_environment(&id_owned)).await {
                    Ok(report) => json_response(
                        StatusCode::OK,
                        &meerai_protocol::studio::StudioEnvironmentReportDto {
                            project_id: report.project_id,
                            root_path: report.root_path,
                            toolchains: report
                                .toolchains
                                .into_iter()
                                .map(map_toolchain_status)
                                .collect(),
                            docker: meerai_protocol::studio::StudioDockerDaemonStatusDto {
                                cli_installed: report.docker.cli_installed,
                                daemon_running: report.docker.daemon_running,
                                server_version: report.docker.server_version,
                                error: report.docker.error,
                            },
                            services: report
                                .services
                                .into_iter()
                                .map(|s| meerai_protocol::studio::StudioDetectedServiceDto {
                                    id: s.id,
                                    label: s.label,
                                    kind: s.kind.as_str().to_string(),
                                    command: s.command,
                                    cwd_rel: s.cwd_rel,
                                    requires: s.requires,
                                    destructive: s.destructive,
                                    blocked_reason: s.blocked_reason,
                                })
                                .collect(),
                            prerequisites: report
                                .prerequisites
                                .into_iter()
                                .map(|p| meerai_protocol::studio::StudioEnvironmentPrereqDto {
                                    label: p.label,
                                    satisfied: p.satisfied,
                                    detail: p.detail,
                                })
                                .collect(),
                            disclosure: report.disclosure,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/services") {
                return match mount.engine.list_service_runs(id) {
                    Ok(runs) => json_response(
                        StatusCode::OK,
                        &meerai_protocol::studio::StudioServiceRunsResponse {
                            runs: runs
                                .into_iter()
                                .map(|r| meerai_protocol::studio::StudioServiceRunStatusDto {
                                    id: r.id,
                                    label: r.label,
                                    run_id: r.run_id,
                                    command: r.command,
                                    cwd_rel: r.cwd_rel,
                                    running: r.running,
                                    exit_code: r.exit_code,
                                    started_at_ms: r.started_at_ms,
                                    logs: r.logs,
                                })
                                .collect(),
                            disclosure: meerai_studio::PLAYTEST_NON_SANDBOXED_DISCLOSURE
                                .to_string(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/live-preview") {
                return match mount.engine.get_live_preview_status(id) {
                    Ok(status) => json_response(StatusCode::OK, &map_live_preview_status(status)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/preview") {
                return match mount.engine.get_project(id) {
                    Ok(_) => Response::builder()
                        .status(StatusCode::OK)
                        .header(http::header::CONTENT_TYPE, "text/html; charset=utf-8")
                        .header(http::header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                        .header(http::header::CACHE_CONTROL, "no-store")
                        .header(http::header::CONTENT_SECURITY_POLICY, STUDIO_PREVIEW_CSP)
                        .body(Full::new(Bytes::from_static(STUDIO_PREVIEW_HTML.as_bytes())).boxed())
                        .unwrap_or_else(|_| internal_error("failed to build preview response")),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_single_id(path, "/api/studio/projects/") {
                return match mount.engine.get_project(id) {
                    Ok(project) => json_response(StatusCode::OK, &map_project(project)),
                    Err(err) => studio_err_response(err),
                };
            }
            not_found()
        }
    }
}

async fn dispatch_post(
    state: &Arc<AppState>,
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    match path {
        "/api/studio/projects/open" => {
            let body: OpenStudioProjectRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            match mount.engine.open_project(Path::new(&body.root_path)) {
                Ok(OpenStudioProjectOutcome::NeedsSetup {
                    root_path,
                    suggested_name,
                }) => json_response(
                    StatusCode::OK,
                    &OpenStudioProjectResponse {
                        status: OpenStudioProjectStatus::NeedsSetup,
                        root_path,
                        suggested_name,
                        has_manifest: false,
                        project: None,
                        migration: None,
                    },
                ),
                Ok(outcome) => {
                    let (status, project) = match outcome {
                        OpenStudioProjectOutcome::AlreadyRegistered(p) => {
                            (OpenStudioProjectStatus::AlreadyRegistered, p)
                        }
                        OpenStudioProjectOutcome::Opened(p) => (OpenStudioProjectStatus::Opened, p),
                        OpenStudioProjectOutcome::NeedsSetup { .. } => unreachable!(),
                    };
                    let _ = mount.engine.sync_history_docs(&project.id);
                    let _ = mount.engine.start_project_watcher(&project.id, None);
                    let _ = mount
                        .engine
                        .reconcile_interrupted_change_requests(&project.id);
                    let migration = {
                        let engine = mount.engine.clone();
                        let project_id = project.id.clone();
                        tokio::task::spawn_blocking(move || {
                            engine.check_project_migration(&project_id)
                        })
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .map(map_migration_report)
                    };
                    json_response(
                        StatusCode::OK,
                        &OpenStudioProjectResponse {
                            status,
                            root_path: project.root_path.clone(),
                            suggested_name: project.name.clone(),
                            has_manifest: true,
                            project: Some(map_project(project)),
                            migration,
                        },
                    )
                }
                Err(err) => studio_err_response(err),
            }
        }
        "/api/studio/browser/install" => {
            match mount.engine.install_managed_headless_shell().await {
                Ok(status) => json_response(StatusCode::OK, &status),
                Err(err) => studio_err_response(err),
            }
        }
        "/api/studio/projects" => {
            let body: CreateStudioProjectRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let studio_kind = match body.studio_kind.as_deref() {
                Some(raw) => match StudioKind::parse(raw) {
                    Ok(kind) => Some(kind),
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                },
                None => None,
            };
            let modules = match body.modules {
                Some(raw_list) => match parse_modules(&raw_list) {
                    Ok(parsed) => Some(parsed),
                    Err(msg) => {
                        return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &msg);
                    }
                },
                None => None,
            };
            let git_author = StudioGitAuthor {
                name: body.git_user_name,
                email: body.git_user_email,
            };
            let engine = mount.engine.clone();
            let input = CreateStudioProjectInput {
                name: body.name,
                root_path: PathBuf::from(body.root_path),
                template_id: body.template_id,
                studio_kind,
                modules,
                target_runtime: body.target_runtime,
                scaffold: body.scaffold,
            };
            match blocking_studio(move || {
                engine.create_project_with_git_author(input, Some(&git_author))
            })
            .await
            {
                Ok(project) => {
                    let _ = mount.engine.start_project_watcher(&project.id, None);
                    json_response(StatusCode::CREATED, &map_project(project))
                }
                Err(err) => studio_err_response(err),
            }
        }
        "/api/studio/providers/copy-from-agent" => {
            super::drain_body(req.into_body()).await;
            let entries = match state.opener.list_vault_provider_credentials().await {
                Ok(entries) => entries,
                Err(err) => return studio_err_response(StudioError::Internal(err.to_string())),
            };
            match mount.opener.import_provider_credentials(entries).await {
                Ok((copied, skipped)) => {
                    mount.registry.emit_providers_updated();
                    json_response(
                        StatusCode::OK,
                        &CopyStudioProvidersResponse { copied, skipped },
                    )
                }
                Err(err) => studio_err_response(StudioError::Internal(err.to_string())),
            }
        }
        "/api/studio/media-providers" => {
            let body: SaveStudioMediaProviderRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            match mount
                .engine
                .save_media_provider(SaveStudioMediaProviderInput {
                    id: body.id,
                    name: body.name,
                    modality: body.modality,
                    base_url: body.base_url,
                    default_model: body.default_model,
                    api_key: body.api_key,
                }) {
                Ok(p) => json_response(
                    StatusCode::OK,
                    &StudioMediaProviderDto {
                        id: p.id,
                        name: p.name,
                        modality: p.modality,
                        base_url: p.base_url,
                        default_model: p.default_model,
                        has_api_key: p.has_api_key,
                    },
                ),
                Err(err) => studio_err_response(err),
            }
        }
        _ => {
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/dev/arena/run")
            {
                let body: RunPromptArenaRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .run_prompt_arena(
                        project_id,
                        ArenaRunInput {
                            asset_id: body.asset_id,
                            raw_prompt_yaml: body.raw_prompt_yaml,
                            variables: body.variables,
                            models: body
                                .models
                                .into_iter()
                                .map(|m| ArenaModelTarget {
                                    provider: m.provider,
                                    model: m.model,
                                    estimated_cost_usd: m.estimated_cost_usd,
                                    mock_output: m.mock_output,
                                })
                                .collect(),
                            max_eval_cost_usd: body.max_eval_cost_usd,
                        },
                    )
                    .await
                {
                    Ok(res) => json_response(
                        StatusCode::OK,
                        &RunPromptArenaResponse {
                            prompt_id: res.prompt_id,
                            rendered_system: res.rendered_system,
                            rendered_user: res.rendered_user,
                            total_cost_usd: res.total_cost_usd,
                            budget_stopped: res.budget_stopped,
                            outputs: res
                                .outputs
                                .into_iter()
                                .map(|o| ArenaModelOutputDto {
                                    provider: o.provider,
                                    model: o.model,
                                    output_text: o.output_text,
                                    schema_valid: o.schema_valid,
                                    schema_errors: o.schema_errors,
                                    diff_from_baseline: o
                                        .diff_from_baseline
                                        .into_iter()
                                        .map(|d| ArenaDiffLineDto {
                                            kind: match d.kind {
                                                DiffLineKind::Same => "same",
                                                DiffLineKind::Added => "added",
                                                DiffLineKind::Removed => "removed",
                                            }
                                            .to_string(),
                                            text: d.text,
                                        })
                                        .collect(),
                                    ttft_ms: o.ttft_ms,
                                    latency_ms: o.latency_ms,
                                    input_tokens: o.input_tokens,
                                    output_tokens: o.output_tokens,
                                    cache_read_tokens: o.cache_read_tokens,
                                    cost_usd: o.cost_usd,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/dev/evals/run")
            {
                let body: RunEvalSuiteRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .run_eval_suite(
                        project_id,
                        EvalRunInput {
                            suite_asset_id: body.suite_asset_id,
                            raw_suite: body.raw_suite,
                            git_ref: body.git_ref,
                            models: body
                                .models
                                .into_iter()
                                .map(|m| ArenaModelTarget {
                                    provider: m.provider,
                                    model: m.model,
                                    estimated_cost_usd: m.estimated_cost_usd,
                                    mock_output: m.mock_output,
                                })
                                .collect(),
                            max_eval_cost_usd: body.max_eval_cost_usd,
                            mock_outputs: body.mock_outputs,
                        },
                    )
                    .await
                {
                    Ok(run) => json_response(StatusCode::CREATED, &map_eval_run(run)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/dev/a2a/validate")
            {
                let body: ValidateA2aCardRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.validate_a2a_card(
                    project_id,
                    body.asset_id.as_deref(),
                    body.raw_card.as_deref(),
                ) {
                    Ok(report) => json_response(
                        StatusCode::OK,
                        &ValidateA2aCardResponse {
                            valid: report.valid,
                            errors: report.errors,
                            warnings: report.warnings,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/dev/mcp-lab/probe")
            {
                let body: McpLabProbeRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.probe_mcp_lab(
                    project_id,
                    McpLabProbeInput {
                        asset_id: body.asset_id,
                        server: body.server,
                        token_budget: body.token_budget,
                        tools: body
                            .tools
                            .into_iter()
                            .map(|t| McpToolSpec {
                                name: t.name,
                                description: t.description,
                                schema_json: t.schema_json,
                            })
                            .collect(),
                        app_payload: body.app_payload,
                    },
                ) {
                    Ok(res) => json_response(
                        StatusCode::OK,
                        &McpLabProbeResponse {
                            server: res.budget_audit.server,
                            total_estimated_tokens: res.budget_audit.total_estimated_tokens,
                            token_budget: res.budget_audit.token_budget,
                            within_budget: res.budget_audit.within_budget,
                            flagged_tools: res.budget_audit.flagged_tools,
                            tools: res
                                .budget_audit
                                .tools
                                .into_iter()
                                .map(|t| McpLabToolBudgetDto {
                                    name: t.name,
                                    description_bytes: t.description_bytes,
                                    estimated_tokens: t.estimated_tokens,
                                    description_too_long: t.description_too_long,
                                })
                                .collect(),
                            sanitized_app_payload: res
                                .sanitized_app
                                .as_ref()
                                .map(|p| p.sanitized.clone()),
                            stripped_items: res
                                .sanitized_app
                                .as_ref()
                                .map(|p| p.stripped_items)
                                .unwrap_or(0),
                            truncated: res
                                .sanitized_app
                                .as_ref()
                                .map(|p| p.truncated)
                                .unwrap_or(false),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/dev/codegen/preview")
            {
                let body: AiSdkCodegenRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let target = match AiSdkTarget::parse(&body.target) {
                    Ok(t) => t,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                return match mount.engine.generate_ai_sdk_preview(
                    project_id,
                    target,
                    body.asset_id.as_deref(),
                    body.raw_prompt_yaml.as_deref(),
                ) {
                    Ok(preview) => json_response(
                        StatusCode::OK,
                        &AiSdkCodegenResponse {
                            target: preview.target.as_str().to_string(),
                            prompt_id: preview.prompt_id,
                            code: preview.code,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/design/tokens/export")
            {
                let body: ExportDesignTokensRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let target = match DesignCodegenTarget::parse(&body.target) {
                    Ok(t) => t,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                return match mount.engine.export_design_tokens(
                    project_id,
                    target,
                    body.asset_id.as_deref(),
                    body.raw_tokens.as_deref(),
                ) {
                    Ok(code) => json_response(
                        StatusCode::OK,
                        &ExportDesignTokensResponse {
                            target: target.as_str().to_string(),
                            code,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/design/audit")
            {
                let body: AuditDesignRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let wcag = match WcagTarget::parse(&body.wcag_target) {
                    Ok(t) => t,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                return match mount.engine.audit_design_doc(
                    project_id,
                    wcag,
                    body.design_asset_id.as_deref(),
                    body.raw_design.as_deref(),
                    body.tokens_asset_id.as_deref(),
                    body.raw_tokens.as_deref(),
                ) {
                    Ok(report) => json_response(
                        StatusCode::OK,
                        &AuditDesignResponse {
                            design_id: report.design_id,
                            wcag_target: match report.wcag_target {
                                WcagTarget::Aa => "aa",
                                WcagTarget::Aaa => "aaa",
                            }
                            .to_string(),
                            passed: report.passed,
                            issues: report
                                .issues
                                .into_iter()
                                .map(|i| DesignAuditIssueDto {
                                    artboard_id: i.artboard_id,
                                    node_id: i.node_id,
                                    rule: i.rule,
                                    severity: i.severity,
                                    message: i.message,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/design/export")
            {
                let body: ExportDesignCodeRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let target = match DesignCodegenTarget::parse(&body.target) {
                    Ok(t) => t,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                return match mount.engine.export_design_doc(
                    project_id,
                    target,
                    body.design_asset_id.as_deref(),
                    body.raw_design.as_deref(),
                    body.tokens_asset_id.as_deref(),
                    body.raw_tokens.as_deref(),
                ) {
                    Ok(code) => json_response(
                        StatusCode::OK,
                        &ExportDesignCodeResponse {
                            target: target.as_str().to_string(),
                            code,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/screen/layout")
            {
                let body: LayoutScreenRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.layout_and_export_screen(
                    project_id,
                    body.asset_id.as_deref(),
                    body.raw_screen.as_deref(),
                    body.viewport_width,
                    body.viewport_height,
                    &body.mock_vars,
                ) {
                    Ok(out) => json_response(
                        StatusCode::OK,
                        &LayoutScreenResponse {
                            screen_id: out.layout.screen_id,
                            viewport_width: out.layout.viewport_width,
                            viewport_height: out.layout.viewport_height,
                            safe_x: out.layout.safe_x,
                            safe_y: out.layout.safe_y,
                            safe_width: out.layout.safe_width,
                            safe_height: out.layout.safe_height,
                            widgets: out
                                .layout
                                .widgets
                                .into_iter()
                                .map(|w| ComputedRectDto {
                                    id: w.id,
                                    kind: w.kind,
                                    label: w.rendered_text,
                                    x: w.x,
                                    y: w.y,
                                    width: w.width,
                                    height: w.height,
                                    overflows: w.overflows,
                                })
                                .collect(),
                            warnings: out.layout.warnings,
                            threejs_canvas_ui_code: out.threejs_canvas_ui_code,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/audio/bounce")
            {
                let body: AudioBounceRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.bounce_daw_project_with_stems(
                    project_id,
                    body.asset_id.as_deref(),
                    body.raw_daw.as_deref(),
                    body.output_rel_path.as_deref(),
                    body.export_stems,
                ) {
                    Ok(out) => json_response(
                        StatusCode::OK,
                        &AudioBounceResponse {
                            wav_size_bytes: out.wav_size_bytes,
                            sha256: out.sha256,
                            written_rel_path: out.written_rel_path,
                            stem_paths: out.stem_paths,
                            sample_rate: out.analysis.sample_rate,
                            channels: out.analysis.channels,
                            duration_ms: out.analysis.duration_ms,
                            integrated_lufs: out.analysis.integrated_lufs,
                            true_peak_dbtp: out.analysis.true_peak_dbtp,
                            waveform_peaks: out.analysis.waveform_peaks,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/audio/transcript-cut")
            {
                let body: TranscriptCutRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.apply_daw_transcript_cut(
                    project_id,
                    body.asset_id.as_deref(),
                    body.raw_daw.as_deref(),
                    &body.track_id,
                    &body.clip_id,
                    body.cut_start_ms,
                    body.cut_end_ms,
                    body.crossfade_ms,
                ) {
                    Ok(updated_daw_json) => {
                        json_response(StatusCode::OK, &TranscriptCutResponse { updated_daw_json })
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/timeline/otio")
            {
                let body: TimelineOtioRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.export_timeline_otio(
                    project_id,
                    body.asset_id.as_deref(),
                    body.raw_timeline.as_deref(),
                ) {
                    Ok(otio_json) => {
                        json_response(StatusCode::OK, &TimelineOtioResponse { otio_json })
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/timeline/render")
            {
                let body: TimelineRenderPlanRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let res = if body.execute {
                    let engine = mount.engine.clone();
                    let pid = project_id.to_string();
                    let raw = body.raw_timeline;
                    let fmt = body.output_format;
                    let out_rel = body.output_rel_path;
                    match tokio::task::spawn_blocking(move || {
                        engine.execute_ffmpeg_timeline_render(&pid, &raw, &fmt, out_rel.as_deref())
                    })
                    .await
                    {
                        Ok(r) => r,
                        Err(e) => Err(StudioError::Internal(e.to_string())),
                    }
                } else {
                    mount.engine.check_ffmpeg_render_plan(
                        project_id,
                        &body.raw_timeline,
                        &body.output_format,
                    )
                };
                return match res {
                    Ok(plan) => json_response(
                        StatusCode::OK,
                        &TimelineRenderPlanResponse {
                            ffmpeg_available: plan.ffmpeg_available,
                            output_format: plan.output_format,
                            notice: plan.notice,
                            command_args: plan.command_args,
                            executed: plan.executed,
                            output_rel_path: plan.output_rel_path,
                            bytes_written: plan.bytes_written,
                            resolved_binary: plan.resolved_binary,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/subtitles/convert")
            {
                let body: ConvertSubtitlesRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .convert_subtitles(project_id, &body.raw_srt, &body.format)
                {
                    Ok(content) => json_response(
                        StatusCode::OK,
                        &ConvertSubtitlesResponse {
                            format: body.format,
                            content,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/aec/inspect")
            {
                let body: serde_json::Value = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let rel_path = match body.get("rel_path").and_then(serde_json::Value::as_str) {
                    Some(s) if !s.trim().is_empty() => s.trim(),
                    _ => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            "rel_path is required",
                        );
                    }
                };
                let include_svg = body
                    .get("include_svg")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                let project = match mount.engine.get_project(project_id) {
                    Ok(p) => p,
                    Err(err) => return studio_err_response(err),
                };
                let safe = match meerai_studio::resolve_safe_path(&project.root_path, rel_path) {
                    Ok(s) => s,
                    Err(err) => return studio_err_response(err),
                };
                let raw = match std::fs::read_to_string(&safe.path) {
                    Ok(s) => s,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &format!("failed to read UTF-8 AEC file: {err}"),
                        );
                    }
                };
                let lower = rel_path.to_ascii_lowercase();
                let result = if lower.ends_with(".ifc") {
                    meerai_studio::aec::inspect_ifc(&raw)
                        .map(|inspection| {
                            serde_json::json!({
                                "rel_path": rel_path,
                                "kind": "ifc_model",
                                "inspection": inspection,
                                "svg": serde_json::Value::Null,
                            })
                        })
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".dxf") {
                    meerai_studio::aec::inspect_dxf(&raw)
                        .map(|inspection| {
                            let svg = if include_svg {
                                meerai_studio::aec::render_dxf_svg(&raw).ok()
                            } else {
                                None
                            };
                            serde_json::json!({
                                "rel_path": rel_path,
                                "kind": "cad_drawing",
                                "inspection": inspection,
                                "svg": svg,
                            })
                        })
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".geojson") {
                    meerai_studio::aec::inspect_geojson(&raw)
                        .map(|inspection| {
                            let svg = if include_svg {
                                meerai_studio::aec::render_geojson_svg(&raw).ok()
                            } else {
                                None
                            };
                            serde_json::json!({
                                "rel_path": rel_path,
                                "kind": "geo_json",
                                "inspection": inspection,
                                "svg": svg,
                            })
                        })
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".boq.json") {
                    meerai_studio::aec::evaluate_boq(&raw)
                        .map(|inspection| {
                            serde_json::json!({
                                "rel_path": rel_path,
                                "kind": "bim_schedule",
                                "inspection": inspection,
                                "svg": serde_json::Value::Null,
                            })
                        })
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".calc.json") {
                    meerai_studio::aec::evaluate_calc_sheet(&raw)
                        .map(|inspection| {
                            serde_json::json!({
                                "rel_path": rel_path,
                                "kind": "calc_sheet",
                                "inspection": inspection,
                                "svg": serde_json::Value::Null,
                            })
                        })
                        .map_err(|e| e.to_string())
                } else {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "unsupported AEC file extension (expected .ifc, .dxf, .geojson, .boq.json, or .calc.json)",
                    );
                };
                return match result {
                    Ok(payload) => json_response(StatusCode::OK, &payload),
                    Err(err) => json_error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        ApiErrorCode::BadRequest,
                        &err,
                    ),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/eda/inspect")
            {
                let body: serde_json::Value = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let rel_path = match body.get("rel_path").and_then(serde_json::Value::as_str) {
                    Some(s) if !s.trim().is_empty() => s.trim(),
                    _ => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            "rel_path is required",
                        );
                    }
                };
                let include_svg = body
                    .get("include_svg")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                let project = match mount.engine.get_project(project_id) {
                    Ok(p) => p,
                    Err(err) => return studio_err_response(err),
                };
                let safe = match meerai_studio::resolve_safe_path(&project.root_path, rel_path) {
                    Ok(s) => s,
                    Err(err) => return studio_err_response(err),
                };
                let raw = match std::fs::read_to_string(&safe.path) {
                    Ok(s) => s,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &format!("failed to read UTF-8 EDA file: {err}"),
                        );
                    }
                };
                let lower = rel_path.to_ascii_lowercase();
                let result = if lower.ends_with(".kicad_sch") {
                    meerai_studio::eda::inspect_kicad_sch(&raw)
                        .map(|inspection| serde_json::json!({ "rel_path": rel_path, "kind": "schematic", "inspection": inspection, "svg": serde_json::Value::Null }))
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".kicad_pcb") {
                    meerai_studio::eda::inspect_kicad_pcb(&raw)
                        .map(|inspection| {
                            let svg = if include_svg { meerai_studio::eda::render_kicad_pcb_svg(&raw).ok() } else { None };
                            serde_json::json!({ "rel_path": rel_path, "kind": "pcb_layout", "inspection": inspection, "svg": svg })
                        })
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".gbr")
                    || lower.ends_with(".gtl")
                    || lower.ends_with(".gbl")
                    || lower.ends_with(".gto")
                    || lower.ends_with(".gbo")
                    || lower.ends_with(".gts")
                    || lower.ends_with(".gbs")
                    || lower.ends_with(".gm1")
                {
                    meerai_studio::eda::inspect_gerber(&raw)
                        .map(|inspection| {
                            let svg = if include_svg { meerai_studio::eda::render_gerber_svg(&raw).ok() } else { None };
                            serde_json::json!({ "rel_path": rel_path, "kind": "gerber", "inspection": inspection, "svg": svg })
                        })
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".cir")
                    || lower.ends_with(".sp")
                    || lower.ends_with(".spice")
                {
                    meerai_studio::eda::inspect_spice(&raw)
                        .map(|inspection| serde_json::json!({ "rel_path": rel_path, "kind": "spice_netlist", "inspection": inspection, "svg": serde_json::Value::Null }))
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".bom.json") {
                    meerai_studio::eda::evaluate_bom(&raw)
                        .map(|inspection| serde_json::json!({ "rel_path": rel_path, "kind": "bom_schedule", "inspection": inspection, "svg": serde_json::Value::Null }))
                        .map_err(|e| e.to_string())
                } else {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "unsupported EDA file extension",
                    );
                };
                return match result {
                    Ok(payload) => json_response(StatusCode::OK, &payload),
                    Err(err) => json_error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        ApiErrorCode::BadRequest,
                        &err,
                    ),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/hdl/inspect")
            {
                let body: serde_json::Value = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let rel_path = match body.get("rel_path").and_then(serde_json::Value::as_str) {
                    Some(s) if !s.trim().is_empty() => s.trim(),
                    _ => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            "rel_path is required",
                        );
                    }
                };
                let include_svg = body
                    .get("include_svg")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                let project = match mount.engine.get_project(project_id) {
                    Ok(p) => p,
                    Err(err) => return studio_err_response(err),
                };
                let safe = match meerai_studio::resolve_safe_path(&project.root_path, rel_path) {
                    Ok(s) => s,
                    Err(err) => return studio_err_response(err),
                };
                let raw = match std::fs::read_to_string(&safe.path) {
                    Ok(s) => s,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &format!("failed to read UTF-8 HDL file: {err}"),
                        );
                    }
                };
                let lower = rel_path.to_ascii_lowercase();
                let result = if lower.ends_with(".sv")
                    || lower.ends_with(".svh")
                    || lower.ends_with(".v")
                {
                    meerai_studio::hdl::inspect_rtl(&raw)
                        .map(|inspection| serde_json::json!({ "rel_path": rel_path, "kind": "rtl_source", "inspection": inspection, "svg": serde_json::Value::Null }))
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".sdc") {
                    meerai_studio::hdl::inspect_sdc(&raw)
                        .map(|inspection| serde_json::json!({ "rel_path": rel_path, "kind": "timing_constraint", "inspection": inspection, "svg": serde_json::Value::Null }))
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".vcd") {
                    meerai_studio::hdl::inspect_vcd(&raw)
                        .map(|inspection| {
                            let svg = if include_svg { meerai_studio::hdl::render_vcd_svg(&raw).ok() } else { None };
                            serde_json::json!({ "rel_path": rel_path, "kind": "waveform_vcd", "inspection": inspection, "svg": svg })
                        })
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".lef") || lower.ends_with(".def") {
                    meerai_studio::hdl::inspect_ic_layout(&raw)
                        .map(|inspection| serde_json::json!({ "rel_path": rel_path, "kind": "ic_layout", "inspection": inspection, "svg": serde_json::Value::Null }))
                        .map_err(|e| e.to_string())
                } else if lower.ends_with(".calc.json") {
                    meerai_studio::aec::evaluate_calc_sheet(&raw)
                        .map(|inspection| serde_json::json!({ "rel_path": rel_path, "kind": "calc_sheet", "inspection": inspection, "svg": serde_json::Value::Null }))
                        .map_err(|e| e.to_string())
                } else {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "unsupported HDL file extension",
                    );
                };
                return match result {
                    Ok(payload) => json_response(StatusCode::OK, &payload),
                    Err(err) => json_error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        ApiErrorCode::BadRequest,
                        &err,
                    ),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/motion/reframe")
            {
                let body: MotionReframeRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.reframe_motion_project(
                    project_id,
                    body.asset_id.as_deref(),
                    body.raw_motion.as_deref(),
                    &body.aspect,
                ) {
                    Ok(report) => json_response(
                        StatusCode::OK,
                        &MotionReframeResponse {
                            comp_id: report.comp_id,
                            target_width: report.target_width,
                            target_height: report.target_height,
                            elements: report
                                .elements
                                .into_iter()
                                .map(|e| ReframedElementDto {
                                    id: e.id,
                                    x: e.x,
                                    y: e.y,
                                    width: e.width,
                                    height: e.height,
                                    clipped: e.clipped,
                                })
                                .collect(),
                            clipped_ids: report.clipped_ids,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/motion/dotlottie-step")
            {
                let body: DotLottieStepRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.step_dotlottie_state(
                    project_id,
                    &body.raw_sm,
                    &body.current_state,
                    &body.event,
                ) {
                    Ok(next_state) => {
                        json_response(StatusCode::OK, &DotLottieStepResponse { next_state })
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, checkpoint_id)) =
                extract_project_pair(path, "/checkpoints/", "/restore")
            {
                let query = parse_query_params(req.uri().query());
                let repo = query
                    .get("repo")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let body: meerai_protocol::RestoreWorkspaceCheckpointRequest =
                    match parse_optional_json(req).await {
                        Ok(v) => v,
                        Err(resp) => return resp,
                    };
                let engine = mount.engine.clone();
                let pid = project_id.to_string();
                let cid = if !checkpoint_id.trim().is_empty() {
                    checkpoint_id.to_string()
                } else {
                    body.checkpoint_id
                };
                return match tokio::task::spawn_blocking(move || {
                    engine.restore_checkpoint_in_repo(
                        &pid,
                        repo.as_deref(),
                        &cid,
                        body.paths,
                        body.reason,
                        body.force,
                    )
                })
                .await
                {
                    Ok(Ok(report)) => {
                        json_response(StatusCode::OK, &checkpoints::map_checkpoint_restore(report))
                    }
                    Ok(Err(err)) => studio_err_response(err),
                    Err(err) => studio_err_response(StudioError::Internal(err.to_string())),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/checkpoints")
            {
                let query = parse_query_params(req.uri().query());
                let repo = query
                    .get("repo")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let body: meerai_protocol::CreateWorkspaceCheckpointRequest =
                    match parse_json(req).await {
                        Ok(v) => v,
                        Err(resp) => return resp,
                    };
                let engine = mount.engine.clone();
                let pid = project_id.to_string();
                return match tokio::task::spawn_blocking(move || {
                    engine.create_checkpoint_in_repo(
                        &pid,
                        repo.as_deref(),
                        body.label,
                        body.reason,
                        body.snapshot_id,
                        body.tags,
                    )
                })
                .await
                {
                    Ok(Ok(summary)) => json_response(
                        StatusCode::CREATED,
                        &checkpoints::map_checkpoint_summary(summary),
                    ),
                    Ok(Err(err)) => studio_err_response(err),
                    Err(err) => studio_err_response(StudioError::Internal(err.to_string())),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/snapshots/turntable")
            {
                let body: TurntableCaptureRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let spec = Scene3dSpec {
                    id: body.scene_id,
                    background: [14, 18, 26],
                    colorway: body.colorway,
                    nodes: vec![Scene3dNode {
                        id: "root_mesh".to_string(),
                        center: [0.0, 0.0, 0.0],
                        radius: 1.0,
                        color: [72, 132, 255],
                    }],
                };
                return match mount.engine.capture_turntable_snapshots(
                    project_id,
                    body.asset_id.as_deref(),
                    &spec,
                    body.width,
                    body.height,
                ) {
                    Ok(snaps) => json_response(
                        StatusCode::CREATED,
                        &TurntableCaptureResponse {
                            snapshots: snaps.into_iter().map(map_snapshot).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/snapshots") {
                let body: UploadSnapshotRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let Ok(png_bytes) = decode_hex_bytes(&body.png_hex) else {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "invalid pngHex payload",
                    );
                };
                return match mount.engine.upload_desktop_snapshot(
                    project_id,
                    body.asset_id.as_deref(),
                    StudioSnapshotSource::WorkingTree,
                    body.width_px,
                    body.height_px,
                    &png_bytes,
                ) {
                    Ok(snap) => json_response(StatusCode::CREATED, &map_snapshot(snap)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/physics/simulate-step")
            {
                let body: PhysicsSimulateRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.simulate_project_physics(
                    project_id,
                    &body.raw_physics,
                    body.ticks,
                    body.dt,
                ) {
                    Ok(res) => json_response(
                        StatusCode::OK,
                        &PhysicsSimulateResponse {
                            world_id: res.world_id,
                            ticks: res.ticks,
                            dt: res.dt,
                            bodies: res
                                .bodies
                                .into_iter()
                                .map(|b| PhysicsBodyStateDto {
                                    id: b.id,
                                    position: b.position,
                                    velocity: b.velocity,
                                    resting: b.resting,
                                    rotation: b.rotation,
                                    angular_velocity: b.angular_velocity,
                                })
                                .collect(),
                            contacts_resolved: res.contacts_resolved,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/spine/evaluate")
            {
                let body: SpineEvalRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.evaluate_project_spine(
                    project_id,
                    &body.raw_spine,
                    body.animation.as_deref(),
                    body.time_s,
                ) {
                    Ok(res) => json_response(
                        StatusCode::OK,
                        &SpineEvalResponse {
                            license_notice: res.license_notice,
                            bone_count: res.bones.len(),
                            path_constraints_evaluated: res.path_constraints_evaluated,
                            physics_constraints_evaluated: res.physics_constraints_evaluated,
                            clipping_attachments_preserved: res.clipping_attachments_preserved,
                            ik_constraints_evaluated: res.ik_constraints_evaluated,
                            bones: res
                                .bones
                                .into_iter()
                                .map(|b| SpineBonePoseDto {
                                    name: b.name,
                                    world_x: b.world_x,
                                    world_y: b.world_y,
                                    world_rotation: b.world_rotation,
                                })
                                .collect(),
                            animations: res.animations,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/codegen/preview")
            {
                let body: CodegenPreviewRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .preview_game_codegen(project_id, body.target_runtime.as_deref())
                {
                    Ok(files) => json_response(
                        StatusCode::OK,
                        &CodegenPreviewResponse {
                            files: files
                                .into_iter()
                                .map(|f| CodegenFileDto {
                                    rel_path: f.rel_path,
                                    content: f.content,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/codegen/apply")
            {
                let body: CodegenPreviewRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .apply_game_codegen(project_id, body.target_runtime.as_deref())
                {
                    Ok(files) => json_response(
                        StatusCode::OK,
                        &CodegenPreviewResponse {
                            files: files
                                .into_iter()
                                .map(|f| CodegenFileDto {
                                    rel_path: f.rel_path,
                                    content: f.content,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/browser/probe")
            {
                let body: meerai_studio::StudioBrowserProbeRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.probe_browser_url(project_id, body).await {
                    Ok(report) => json_response(StatusCode::OK, &report),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/services/start")
            {
                let body: meerai_protocol::studio::StartStudioServicesRequest =
                    match parse_json(req).await {
                        Ok(v) => v,
                        Err(resp) => return resp,
                    };
                let specs: Vec<meerai_studio::StudioServiceLaunchSpec> = body
                    .services
                    .into_iter()
                    .map(|s| meerai_studio::StudioServiceLaunchSpec {
                        id: s.id,
                        label: s.label,
                        command: s.command,
                        cwd_rel: s.cwd_rel,
                    })
                    .collect();
                return match mount.engine.start_service_stack(
                    project_id,
                    &specs,
                    body.operator_confirmed,
                ) {
                    Ok(runs) => json_response(
                        StatusCode::CREATED,
                        &meerai_protocol::studio::StudioServiceRunsResponse {
                            runs: runs
                                .into_iter()
                                .map(|r| meerai_protocol::studio::StudioServiceRunStatusDto {
                                    id: r.id,
                                    label: r.label,
                                    run_id: r.run_id,
                                    command: r.command,
                                    cwd_rel: r.cwd_rel,
                                    running: r.running,
                                    exit_code: r.exit_code,
                                    started_at_ms: r.started_at_ms,
                                    logs: r.logs,
                                })
                                .collect(),
                            disclosure: meerai_studio::PLAYTEST_NON_SANDBOXED_DISCLOSURE
                                .to_string(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/services/stop")
            {
                let body: StopPlaytestRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.stop_playtest_run(project_id, &body.run_id) {
                    Ok(run) => json_response(StatusCode::OK, &map_playtest(run)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/live-preview/start")
            {
                let body: meerai_protocol::studio::StartStudioLivePreviewRequest =
                    match parse_optional_json(req).await {
                        Ok(v) => v,
                        Err(resp) => return resp,
                    };
                return match mount
                    .engine
                    .start_live_preview(
                        project_id,
                        body.dir.as_deref(),
                        body.build,
                        body.operator_confirmed,
                    )
                    .await
                {
                    Ok(status) => json_response(StatusCode::OK, &map_live_preview_status(status)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/live-preview/stop")
            {
                super::drain_body(req.into_body()).await;
                return match mount.engine.stop_live_preview(project_id) {
                    Ok(status) => json_response(StatusCode::OK, &map_live_preview_status(status)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/playtest/start")
            {
                let body: StartPlaytestRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.start_playtest_run(
                    project_id,
                    &body.command_display,
                    body.operator_confirmed,
                ) {
                    Ok(run) => json_response(StatusCode::CREATED, &map_playtest(run)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/playtest/stop")
            {
                let body: StopPlaytestRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let engine = mount.engine.clone();
                let pid = project_id.to_string();
                let run_id = body.run_id;
                return match blocking_studio(move || engine.stop_playtest_run(&pid, &run_id)).await
                {
                    Ok(run) => json_response(StatusCode::OK, &map_playtest(run)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/reindex") {
                super::drain_body(req.into_body()).await;
                let engine = mount.engine.clone();
                let pid = project_id.to_string();
                return match blocking_studio(move || engine.reindex_project(&pid)).await {
                    Ok(summary) => json_response(
                        StatusCode::OK,
                        &StudioIndexSummaryDto {
                            project_id: summary.project_id,
                            indexed_count: summary.indexed_count,
                            removed_count: summary.removed_count,
                            warning_count: summary.warning_count,
                            error_count: summary.error_count,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/atlas/pack")
            {
                let body: PackAtlasRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let core_req = AtlasPackRequest {
                    atlas_name: body.atlas_name,
                    sprites: body
                        .sprites
                        .into_iter()
                        .map(|s| AtlasSpriteInput {
                            id: s.id,
                            width: s.width,
                            height: s.height,
                        })
                        .collect(),
                    max_size: body.max_size,
                    power_of_two: body.power_of_two,
                    padding: body.padding,
                    extrude: body.extrude,
                    max_atlas_pages: body.max_atlas_pages,
                };
                return match mount.engine.pack_project_atlas(project_id, &core_req) {
                    Ok(out) => json_response(
                        StatusCode::OK,
                        &PackAtlasResponse {
                            atlas_name: out.atlas_name,
                            pages: out
                                .pages
                                .into_iter()
                                .map(|p| AtlasPageDto {
                                    index: p.index,
                                    image_name: p.image_name,
                                    width: p.width,
                                    height: p.height,
                                    utilization_pct: p.utilization_pct,
                                    placements: p
                                        .placements
                                        .into_iter()
                                        .map(|pl| AtlasPlacementDto {
                                            id: pl.id,
                                            page_index: pl.page_index,
                                            x: pl.x,
                                            y: pl.y,
                                            width: pl.width,
                                            height: pl.height,
                                            extrude: pl.extrude,
                                        })
                                        .collect(),
                                })
                                .collect(),
                            texture_packer_json: out.texture_packer_json,
                            libgdx_atlas: out.libgdx_atlas,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/sprites/slice")
            {
                let body: SliceSpritesheetRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.slice_project_spritesheet(
                    project_id,
                    body.sheet_width,
                    body.sheet_height,
                    body.cell_width,
                    body.cell_height,
                    body.margin,
                    body.spacing,
                ) {
                    Ok(rects) => json_response(
                        StatusCode::OK,
                        &SliceSpritesheetResponse {
                            rects: rects
                                .into_iter()
                                .map(|r| SpriteSliceRectDto {
                                    id: r.id,
                                    x: r.x,
                                    y: r.y,
                                    width: r.width,
                                    height: r.height,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, role_id)) =
                extract_project_pair(path, "/workers/", "/dispatch")
            {
                let body: DispatchStudioWorkerRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let job_kind = match StudioJobKind::parse(&body.job_kind) {
                    Ok(kind) => kind,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                return match mount.engine.dispatch_worker(
                    project_id,
                    DispatchWorkerInput {
                        role_id: role_id.to_string(),
                        job_kind,
                        mcp_server: body.mcp_server,
                        mcp_tool: body.mcp_tool,
                        prompt_text: body.prompt_text,
                        seed: body.seed,
                        source_rel_path: body.source_rel_path,
                        output_rel_path: body.output_rel_path,
                        estimated_cost_usd: body.estimated_cost_usd,
                        approved_by_operator: body.approved_by_operator,
                    },
                ) {
                    Ok(job) => {
                        mount
                            .engine
                            .spawn_job_execution(project_id.to_string(), job.id.clone());
                        json_response(StatusCode::CREATED, &map_job(job, None))
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/chat/prompt")
            {
                let body: SendStudioChatPromptRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let root = mount
                    .engine
                    .get_project(project_id)
                    .ok()
                    .map(|p| std::path::PathBuf::from(p.root_path));
                let (attachments, _) =
                    prompts::map_prompt_attachments(body.attachments, root.as_deref());
                return match mount
                    .engine
                    .send_chat_prompt(
                        project_id,
                        body.role_id.as_deref(),
                        &body.prompt,
                        body.display.as_deref(),
                        body.provider.as_deref(),
                        body.model.as_deref(),
                        body.effort.as_deref(),
                        attachments,
                    )
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/chat/apply-skill")
            {
                let body: ApplyStudioChatSkillRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .apply_chat_skill(project_id, body.role_id.as_deref(), body.name.trim())
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/chat/model")
            {
                let query = parse_query_params(req.uri().query());
                let role_id = query
                    .get("roleId")
                    .map(String::as_str)
                    .filter(|s| !s.trim().is_empty());
                let body: SetModelRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .set_chat_model(project_id, role_id, &body.provider, &body.model)
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/chat/sampling")
            {
                let query = parse_query_params(req.uri().query());
                let role_id = query
                    .get("roleId")
                    .map(String::as_str)
                    .filter(|s| !s.trim().is_empty());
                let body: SetSamplingRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let temperature = body
                    .temperature
                    .filter(|value| value.is_finite())
                    .map(meerai_common::settings::Temperature::new);
                return match mount
                    .engine
                    .set_chat_sampling(
                        project_id,
                        role_id,
                        body.effort.map(mapper::unmap_effort),
                        temperature,
                        body.clear_temperature,
                    )
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/threads") {
                let body: CreateStudioThreadRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let kind = body
                    .kind
                    .as_deref()
                    .and_then(|raw| meerai_store::StudioThreadKind::parse(raw).ok())
                    .unwrap_or(meerai_store::StudioThreadKind::DirectWorker);
                return match mount.engine.create_thread(
                    project_id,
                    kind,
                    body.role_id.as_deref(),
                    body.change_request_id.as_deref(),
                    body.title.as_deref(),
                ) {
                    Ok(thread) => json_response(StatusCode::CREATED, &map_thread(thread)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) =
                extract_project_pair(path, "/threads/", "/prompt")
            {
                let body: SendStudioChatPromptRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let root = mount
                    .engine
                    .get_project(project_id)
                    .ok()
                    .map(|p| std::path::PathBuf::from(p.root_path));
                let (attachments, _) =
                    prompts::map_prompt_attachments(body.attachments, root.as_deref());
                return match mount
                    .engine
                    .send_thread_prompt(
                        project_id,
                        thread_id,
                        &body.prompt,
                        body.display.as_deref(),
                        body.provider.as_deref(),
                        body.model.as_deref(),
                        body.effort.as_deref(),
                        attachments,
                    )
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) =
                extract_project_pair(path, "/threads/", "/apply-skill")
            {
                let body: ApplyDefinitionRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .apply_thread_skill(project_id, thread_id, body.name.trim())
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) = extract_project_pair(path, "/threads/", "/model")
            {
                let body: SetModelRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .set_thread_model(project_id, thread_id, &body.provider, &body.model)
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) =
                extract_project_pair(path, "/threads/", "/sampling")
            {
                let body: SetSamplingRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let temperature = body
                    .temperature
                    .filter(|value| value.is_finite())
                    .map(meerai_common::settings::Temperature::new);
                return match mount
                    .engine
                    .set_thread_sampling(
                        project_id,
                        thread_id,
                        body.effort.map(mapper::unmap_effort),
                        temperature,
                        body.clear_temperature,
                    )
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) =
                extract_project_pair(path, "/threads/", "/cancel")
            {
                super::drain_body(req.into_body()).await;
                return match mount.engine.cancel_thread(project_id, thread_id) {
                    Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) =
                extract_project_pair(path, "/threads/", "/approve")
            {
                let body: ApproveStudioChatRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.approve_thread(
                    project_id,
                    thread_id,
                    &body.request_id,
                    &body.decision,
                    body.scope.as_deref(),
                    body.reason.as_deref(),
                ) {
                    Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) =
                extract_project_pair(path, "/threads/", "/answer")
            {
                let body: AnswerStudioQuestionRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let answers = body
                    .answers
                    .into_iter()
                    .map(|a| meerai_session::QuestionAnswer {
                        header: a.header,
                        selected: a.selected,
                    })
                    .collect();
                return match mount.engine.answer_thread_question(
                    project_id,
                    thread_id,
                    &body.request_id,
                    answers,
                    body.cancel,
                ) {
                    Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, binary_id)) =
                extract_project_pair(path, "/binaries/", "/install")
            {
                let body: meerai_protocol::studio::InstallStudioBinaryRequest =
                    match parse_optional_json(req).await {
                        Ok(v) => v,
                        Err(resp) => return resp,
                    };
                return match mount
                    .engine
                    .install_project_binary_with_options(project_id, binary_id, body.force_update)
                    .await
                {
                    Ok(status) => json_response(StatusCode::OK, &map_binary_status(status)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, req_id)) =
                extract_project_pair(path, "/permissions/", "/decide")
            {
                let body: DecideStudioPermissionRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .decide_permission_request(
                        project_id,
                        req_id,
                        body.approve,
                        body.target.as_deref(),
                        body.note.as_deref(),
                    )
                    .await
                {
                    Ok(decided) => json_response(StatusCode::OK, &map_permission_request(decided)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, thread_id)) =
                extract_project_pair(path, "/threads/", "/compact-replace")
            {
                let body: CompactReplaceStudioThreadRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .compact_and_replace_thread(project_id, thread_id, body.focus.as_deref())
                    .await
                {
                    Ok(result) => json_response(
                        StatusCode::CREATED,
                        &CompactReplaceStudioThreadResponse {
                            thread: map_thread(result.thread),
                            memory_summary: result.memory_summary,
                            memory_saved: result.memory_saved,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, session_id)) =
                extract_project_pair(path, "/sessions/", "/approve")
            {
                let body: ApproveStudioChatRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.approve_session(
                    project_id,
                    session_id,
                    &body.request_id,
                    &body.decision,
                    body.scope.as_deref(),
                    body.reason.as_deref(),
                ) {
                    Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, session_id)) =
                extract_project_pair(path, "/sessions/", "/answer")
            {
                let body: AnswerStudioQuestionRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let answers = body
                    .answers
                    .into_iter()
                    .map(|a| meerai_session::QuestionAnswer {
                        header: a.header,
                        selected: a.selected,
                    })
                    .collect();
                return match mount.engine.answer_session_question(
                    project_id,
                    session_id,
                    &body.request_id,
                    answers,
                    body.cancel,
                ) {
                    Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/migrate") {
                let body: MigrateStudioProjectRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let engine = mount.engine.clone();
                let pid = project_id.to_string();
                let apply = body.apply;
                let acknowledge_template_version = body.acknowledge_template_version;
                let merged_paths = body.merged_paths;
                let report = match tokio::task::spawn_blocking(move || {
                    engine.migrate_project_with_options(
                        &pid,
                        StudioMigrateOptions {
                            apply,
                            acknowledge_template_version,
                            merged_paths,
                        },
                    )
                })
                .await
                {
                    Ok(Ok(report)) => report,
                    Ok(Err(err)) => return studio_err_response(err),
                    Err(err) => return internal_error(&format!("migration task failed: {err}")),
                };
                let director_thread_id = if body.invoke_director && !report.up_to_date {
                    let title = match report.to_template_version {
                        Some(tv) => format!("Project migration (template v{tv})"),
                        None => "Studio project migration".to_string(),
                    };
                    let thread = match mount.engine.create_thread(
                        project_id,
                        meerai_store::StudioThreadKind::Director,
                        Some("director"),
                        None,
                        Some(&title),
                    ) {
                        Ok(t) => t,
                        Err(err) => return studio_err_response(err),
                    };
                    let migration_prompt = "Use studio_inspect_template to inspect updated starter template files and diffs against this project. Merge the remaining llm_merge_required migration items safely while preserving project gameplay, architecture, and CONSTITUTION.md rules. Verify the build/preview, then call studio_migrate_project(apply: true, acknowledge_template_version: true, merged_paths: [<all relative paths you edited>]) to finalize template_version and commit the migration changes.";
                    let display_label = "Migrate project to latest Studio template";
                    if let Err(err) = mount
                        .engine
                        .send_thread_prompt(
                            project_id,
                            &thread.id,
                            migration_prompt,
                            Some(display_label),
                            None,
                            None,
                            None,
                            Vec::new(),
                        )
                        .await
                    {
                        let _ = mount.engine.delete_thread(project_id, &thread.id).await;
                        return studio_err_response(err);
                    }
                    Some(thread.id)
                } else {
                    None
                };
                return json_response(
                    StatusCode::OK,
                    &MigrateStudioProjectResponse {
                        report: map_migration_report(report),
                        director_thread_id,
                    },
                );
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/constitution/propose")
            {
                let body: ProposeStudioConstitutionRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .propose_constitution_update_with_llm(project_id, &body.prompt)
                    .await
                {
                    Ok(prop) => json_response(
                        StatusCode::OK,
                        &ProposeStudioConstitutionResponse {
                            base_sha256: prop.base_sha256,
                            current_version: prop.current_version,
                            proposed_content: prop.proposed_content,
                            diff_lines: prop
                                .diff_lines
                                .into_iter()
                                .map(mapper::map_unified_line)
                                .collect(),
                            generated_by: prop.generated_by,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/roles") {
                let body: StudioCustomRoleRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.upsert_custom_role(
                    project_id,
                    meerai_studio::StudioCustomRoleSpec {
                        role_id: body.role_id,
                        label: body.label,
                        discipline_group: body.discipline_group,
                        summary: body.summary,
                        tool_profile: body.tool_profile,
                        approval_mode: body.approval_mode,
                        mcp_servers: body.mcp_servers,
                        repo_scope: body.repo_scope,
                        max_cost_usd: body.max_cost_usd,
                    },
                    Some(body.instructions.as_str()),
                ) {
                    Ok(role) => json_response(StatusCode::OK, &role),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/tools") {
                let body: StudioCustomToolDto = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.save_project_custom_tool(
                    project_id,
                    meerai_common::workspace_tools::CustomWorkspaceTool {
                        id: body.id,
                        description: body.description,
                        command: body.command,
                        args: body.args,
                        enabled: body.enabled,
                        effect: meerai_studio::parse_custom_tool_effect(&body.effect),
                        timeout_ms: body.timeout_ms,
                        parameters: None,
                    },
                ) {
                    Ok(tool) => json_response(
                        StatusCode::OK,
                        &StudioCustomToolDto {
                            id: tool.id,
                            description: tool.description,
                            command: tool.command,
                            args: tool.args,
                            enabled: tool.enabled,
                            effect: format!("{:?}", tool.effect).to_ascii_lowercase(),
                            timeout_ms: tool.timeout_ms,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/chat/cancel")
            {
                super::drain_body(req.into_body()).await;
                return match mount.engine.cancel_chat(project_id) {
                    Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/chat/approve")
            {
                let body: ApproveStudioChatRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.approve_chat(
                    project_id,
                    &body.request_id,
                    &body.decision,
                    body.scope.as_deref(),
                    body.reason.as_deref(),
                ) {
                    Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/chat/reset")
            {
                let body: ResetStudioChatRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .reset_chat(project_id, body.role_id.as_deref())
                    .await
                {
                    Ok(chat) => json_response(StatusCode::OK, &map_chat_state(chat)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, job_id)) = extract_project_pair(path, "/jobs/", "/cancel") {
                super::drain_body(req.into_body()).await;
                return match mount.engine.cancel_job(project_id, job_id) {
                    Ok(job) => json_response(StatusCode::OK, &map_job(job, None)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/links") {
                let body: CreateStudioProjectLinkRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.create_project_link(
                    project_id,
                    &body.linked_project_id,
                    &body.alias,
                    body.allowed_roots,
                    body.pinned_sha256,
                ) {
                    Ok(link) => json_response(StatusCode::CREATED, &map_project_link(link)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, review_id)) =
                extract_project_pair(path, "/reviews/", "/comments")
            {
                let body: AddStudioReviewCommentRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let author_kind = match StudioAuthorKind::parse(&body.author_kind) {
                    Ok(a) => a,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                return match mount.engine.add_review_comment(
                    project_id,
                    review_id,
                    author_kind,
                    &body.body,
                ) {
                    Ok(comment) => json_response(StatusCode::CREATED, &map_review_comment(comment)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/milestones")
                .or_else(|| extract_segment(path, "/api/studio/projects/", "/initiatives"))
            {
                let body: CreateStudioMilestoneRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.create_milestone_with_details(
                    project_id,
                    &body.title,
                    &body.description,
                    body.goals,
                    body.non_goals,
                    body.constraints,
                    body.sort_order,
                    body.target_date,
                ) {
                    Ok(ms) => json_response(StatusCode::CREATED, &map_milestone(ms)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/epics") {
                let body: CreateStudioEpicRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let priority = match body.priority.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => match StudioIssuePriority::parse(raw) {
                        Ok(p) => Some(p),
                        Err(err) => {
                            return json_error(
                                StatusCode::BAD_REQUEST,
                                ApiErrorCode::BadRequest,
                                &err.to_string(),
                            );
                        }
                    },
                    _ => None,
                };
                return match mount.engine.create_epic(
                    project_id,
                    body.milestone_id,
                    &body.title,
                    &body.brief,
                    priority,
                    body.acceptance_goals,
                    body.sort_order,
                ) {
                    Ok(epic) => json_response(StatusCode::CREATED, &map_epic(epic)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id, subtask_id)) =
                extract_project_cr_subtask_suffix(path, "/start")
            {
                let body: RetryStudioCrSubtaskRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.start_cr_subtask(
                    project_id,
                    cr_id,
                    subtask_id,
                    body.prompt.as_deref(),
                ) {
                    Ok((cr, subtask)) => json_response(
                        StatusCode::OK,
                        &RetryStudioCrSubtaskResponse {
                            change_request: map_change_request_for_mount(mount, cr),
                            subtask: map_cr_subtask(subtask),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id, subtask_id)) =
                extract_project_cr_subtask_suffix(path, "/stop")
            {
                super::drain_body(req.into_body()).await;
                return match mount
                    .engine
                    .stop_cr_subtask(project_id, cr_id, subtask_id, false)
                {
                    Ok((cr, subtask)) => json_response(
                        StatusCode::OK,
                        &RetryStudioCrSubtaskResponse {
                            change_request: map_change_request_for_mount(mount, cr),
                            subtask: map_cr_subtask(subtask),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id, subtask_id)) =
                extract_project_cr_subtask_suffix(path, "/pause")
            {
                super::drain_body(req.into_body()).await;
                return match mount
                    .engine
                    .stop_cr_subtask(project_id, cr_id, subtask_id, true)
                {
                    Ok((cr, subtask)) => json_response(
                        StatusCode::OK,
                        &RetryStudioCrSubtaskResponse {
                            change_request: map_change_request_for_mount(mount, cr),
                            subtask: map_cr_subtask(subtask),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id, subtask_id)) =
                extract_project_cr_subtask_suffix(path, "/resume")
            {
                let body: RetryStudioCrSubtaskRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.retry_cr_subtask(
                    project_id,
                    cr_id,
                    subtask_id,
                    body.prompt.as_deref(),
                    body.fresh_session,
                ) {
                    Ok((cr, subtask)) => json_response(
                        StatusCode::OK,
                        &RetryStudioCrSubtaskResponse {
                            change_request: map_change_request_for_mount(mount, cr),
                            subtask: map_cr_subtask(subtask),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id, subtask_id)) =
                extract_project_cr_subtask_suffix(path, "/reset")
            {
                super::drain_body(req.into_body()).await;
                return match mount.engine.reset_cr_subtask(project_id, cr_id, subtask_id) {
                    Ok((cr, subtask)) => json_response(
                        StatusCode::OK,
                        &RetryStudioCrSubtaskResponse {
                            change_request: map_change_request_for_mount(mount, cr),
                            subtask: map_cr_subtask(subtask),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id, subtask_id)) =
                extract_project_cr_subtask_suffix(path, "/retry")
            {
                let body: RetryStudioCrSubtaskRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.retry_cr_subtask(
                    project_id,
                    cr_id,
                    subtask_id,
                    body.prompt.as_deref(),
                    body.fresh_session,
                ) {
                    Ok((cr, subtask)) => json_response(
                        StatusCode::OK,
                        &RetryStudioCrSubtaskResponse {
                            change_request: map_change_request_for_mount(mount, cr),
                            subtask: map_cr_subtask(subtask),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/board/columns")
            {
                let body: CreateStudioBoardColumnRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.create_board_column(project_id, &body.label) {
                    Ok(c) => json_response(
                        StatusCode::CREATED,
                        &StudioBoardColumnDto {
                            id: c.id,
                            label: c.label,
                            sort_order: c.sort_order,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, subtask_id)) =
                extract_project_pair(path, "/change-requests/subtasks/", "/move")
            {
                let body: MoveStudioCrSubtaskRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.move_cr_subtask(
                    project_id,
                    subtask_id,
                    &body.target_change_request_id,
                    body.target_index,
                ) {
                    Ok((_source_cr_id, st)) => json_response(StatusCode::OK, &map_cr_subtask(st)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/subtasks")
            {
                let body: CreateStudioCrSubtaskRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let status = match body.status.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => match StudioSubtaskStatus::parse(raw) {
                        Ok(s) => Some(s),
                        Err(err) => {
                            return json_error(
                                StatusCode::BAD_REQUEST,
                                ApiErrorCode::BadRequest,
                                &err.to_string(),
                            );
                        }
                    },
                    _ => None,
                };
                return match mount.engine.add_cr_subtask(
                    project_id,
                    cr_id,
                    &body.title,
                    body.role_id.as_deref(),
                    body.prompt_text.as_deref(),
                    status,
                ) {
                    Ok((cr, st)) => json_response(
                        StatusCode::CREATED,
                        &RetryStudioCrSubtaskResponse {
                            change_request: map_change_request_for_mount(mount, cr),
                            subtask: map_cr_subtask(st),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, review_id)) =
                extract_project_pair(path, "/change-requests/from-review/", "")
            {
                let body: CreateStudioCrFromReviewRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.create_change_request_from_review(
                    project_id,
                    review_id,
                    body.milestone_id,
                ) {
                    Ok(cr) => json_response(StatusCode::CREATED, &map_change_request(cr)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/execute")
            {
                let body: ExecuteStudioCrRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let mode = match body.execution_mode.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => match StudioExecutionMode::parse(raw) {
                        Ok(m) => Some(m),
                        Err(err) => {
                            return json_error(
                                StatusCode::BAD_REQUEST,
                                ApiErrorCode::BadRequest,
                                &err.to_string(),
                            );
                        }
                    },
                    _ => None,
                };
                if let Some(raw_schedule) =
                    body.schedule.as_deref().filter(|s| !s.trim().is_empty())
                {
                    let schedule = match meerai_studio::StudioCrScheduleMode::parse(raw_schedule) {
                        Ok(s) => s,
                        Err(err) => return studio_err_response(err),
                    };
                    return match mount
                        .engine
                        .schedule_change_request(
                            project_id,
                            cr_id,
                            mode,
                            schedule,
                            body.advisor_role.as_deref(),
                        )
                        .await
                    {
                        Ok(outcome) => json_response(
                            StatusCode::OK,
                            &map_change_request_for_mount(mount, outcome.change_request),
                        ),
                        Err(err) => studio_err_response(err),
                    };
                }
                return match mount.engine.execute_change_request(project_id, cr_id, mode) {
                    Ok(cr) => {
                        json_response(StatusCode::OK, &map_change_request_for_mount(mount, cr))
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/change-requests/reorder")
            {
                let body: ReorderStudioChangeRequestsRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .reorder_change_requests(project_id, body.ordered_ids)
                {
                    Ok(items) => json_response(
                        StatusCode::OK,
                        &StudioChangeRequestsResponse {
                            change_requests: items
                                .into_iter()
                                .map(|cr| map_change_request_for_mount(mount, cr))
                                .collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/stop")
                    .or_else(|| extract_project_pair(path, "/change-requests/", "/pause"))
            {
                super::drain_body(req.into_body()).await;
                return match mount.engine.stop_change_request(project_id, cr_id) {
                    Ok(cr) => {
                        json_response(StatusCode::OK, &map_change_request_for_mount(mount, cr))
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/continue")
                    .or_else(|| extract_project_pair(path, "/change-requests/", "/resume"))
            {
                let body: ContinueStudioCrRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let schedule = match body.schedule.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => {
                        match meerai_studio::StudioCrScheduleMode::parse(raw) {
                            Ok(s) => s,
                            Err(err) => return studio_err_response(err),
                        }
                    }
                    _ => meerai_studio::StudioCrScheduleMode::Parallel,
                };
                return match mount
                    .engine
                    .continue_change_request(project_id, cr_id, body.prompt.as_deref(), schedule)
                    .await
                {
                    Ok(outcome) => json_response(
                        StatusCode::OK,
                        &map_change_request_for_mount(mount, outcome.change_request),
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/steer")
            {
                let body: SteerStudioCrRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .steer_change_request(project_id, cr_id, &body.prompt)
                {
                    Ok(steered) => {
                        json_response(StatusCode::OK, &SteerStudioCrResponse { steered })
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/revert")
                    .or_else(|| extract_project_pair(path, "/change-requests/", "/reset"))
            {
                let body: RevertStudioCrRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .revert_change_request(project_id, cr_id, body.force)
                {
                    Ok(cr) => {
                        json_response(StatusCode::OK, &map_change_request_for_mount(mount, cr))
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id, blocker_id)) = extract_cr_blocker_resolve(path) {
                let body: meerai_protocol::studio::ResolveStudioRequirementBlockerRequest =
                    match parse_optional_json(req).await {
                        Ok(v) => v,
                        Err(resp) => return resp,
                    };
                return match mount.engine.resolve_requirement_blocker(
                    project_id,
                    cr_id,
                    blocker_id,
                    body.resolution_note.as_deref(),
                    "operator",
                ) {
                    Ok(cr) => {
                        json_response(StatusCode::OK, &map_change_request_for_mount(mount, cr))
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/blockers")
            {
                let body: meerai_protocol::studio::CreateStudioRequirementBlockerRequest =
                    match parse_json(req).await {
                        Ok(v) => v,
                        Err(resp) => return resp,
                    };
                let kind = match meerai_studio::StudioRequirementBlockerKind::parse(&body.kind) {
                    Ok(k) => k,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                return match mount.engine.add_requirement_blocker(
                    project_id,
                    cr_id,
                    kind,
                    &body.title,
                    &body.detail,
                    body.suggested_action,
                    "operator",
                ) {
                    Ok((cr, _)) => json_response(
                        StatusCode::CREATED,
                        &map_change_request_for_mount(mount, cr),
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/review")
            {
                super::drain_body(req.into_body()).await;
                return match mount
                    .engine
                    .trigger_cr_review(project_id, cr_id, "operator")
                {
                    Ok((cr, subtask)) => json_response(
                        StatusCode::OK,
                        &RetryStudioCrSubtaskResponse {
                            change_request: map_change_request_for_mount(mount, cr),
                            subtask: map_cr_subtask(subtask),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/apply")
            {
                let body: ApplyStudioChangeRequestRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let engine = mount.engine.clone();
                let pid = project_id.to_string();
                let cid = cr_id.to_string();
                let commit = body.commit;
                return match blocking_studio(move || {
                    engine.apply_change_request_with_options(&pid, &cid, commit, "operator")
                })
                .await
                {
                    Ok(cr) => {
                        json_response(StatusCode::OK, &map_change_request_for_mount(mount, cr))
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, cr_id)) =
                extract_project_pair(path, "/change-requests/", "/request-changes")
            {
                let body: RequestStudioCrChangesRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .request_changes_on_cr(project_id, cr_id, &body.feedback)
                {
                    Ok(cr) => {
                        json_response(StatusCode::OK, &map_change_request_for_mount(mount, cr))
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/change-requests")
            {
                let body: CreateStudioChangeRequestRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let mode = match body.execution_mode.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => match StudioExecutionMode::parse(raw) {
                        Ok(m) => Some(m),
                        Err(err) => {
                            return json_error(
                                StatusCode::BAD_REQUEST,
                                ApiErrorCode::BadRequest,
                                &err.to_string(),
                            );
                        }
                    },
                    _ => None,
                };
                let status = match body.status.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => {
                        match StudioChangeRequestStatus::parse(raw) {
                            Ok(s) => Some(s),
                            Err(err) => {
                                return json_error(
                                    StatusCode::BAD_REQUEST,
                                    ApiErrorCode::BadRequest,
                                    &err.to_string(),
                                );
                            }
                        }
                    }
                    _ => None,
                };
                let priority = match body.priority.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => match StudioIssuePriority::parse(raw) {
                        Ok(p) => Some(p),
                        Err(err) => {
                            return json_error(
                                StatusCode::BAD_REQUEST,
                                ApiErrorCode::BadRequest,
                                &err.to_string(),
                            );
                        }
                    },
                    _ => None,
                };
                return match mount.engine.create_change_request_in_repo(
                    project_id,
                    body.milestone_id,
                    body.repo_alias,
                    &body.title,
                    &body.brief,
                    body.acceptance_criteria,
                    mode,
                    status,
                    priority,
                    body.assignee,
                    body.column_id,
                    None,
                ) {
                    Ok(cr) => {
                        let cr = if body.epic_id.is_some()
                            || !body.depends_on.is_empty()
                            || !body.owned_paths.is_empty()
                        {
                            mount
                                .engine
                                .update_change_request(
                                    project_id,
                                    &cr.id,
                                    StudioChangeRequestPatch {
                                        epic_id: body.epic_id.map(|e| {
                                            let t = e.trim().to_string();
                                            (!t.is_empty()).then_some(t)
                                        }),
                                        depends_on: (!body.depends_on.is_empty())
                                            .then_some(body.depends_on),
                                        owned_paths: (!body.owned_paths.is_empty())
                                            .then_some(body.owned_paths),
                                        ..Default::default()
                                    },
                                )
                                .unwrap_or(cr)
                        } else {
                            cr
                        };
                        json_response(
                            StatusCode::CREATED,
                            &map_change_request_for_mount(mount, cr),
                        )
                    }
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(
                path,
                "/api/studio/projects/",
                "/change-requests/orchestrate-todo",
            ) {
                #[derive(serde::Deserialize, Default)]
                #[serde(rename_all = "camelCase")]
                struct OrchestrateTodoRequest {
                    #[serde(default)]
                    advisor_role: Option<String>,
                }
                let body: OrchestrateTodoRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .orchestrate_todo_change_requests(project_id, body.advisor_role.as_deref())
                    .await
                {
                    Ok(outcome) => json_response(
                        StatusCode::OK,
                        &meerai_protocol::studio::BulkScheduleStudioCrsResponse {
                            started: outcome
                                .started
                                .into_iter()
                                .map(|cr| map_change_request_for_mount(mount, cr))
                                .collect(),
                            queued: outcome
                                .queued
                                .into_iter()
                                .map(|cr| map_change_request_for_mount(mount, cr))
                                .collect(),
                            skipped: outcome.skipped,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(
                path,
                "/api/studio/projects/",
                "/change-requests/schedule-bulk",
            ) {
                let body: meerai_protocol::studio::BulkScheduleStudioCrsRequest =
                    match parse_optional_json(req).await {
                        Ok(v) => v,
                        Err(resp) => return resp,
                    };
                let schedule = match body.schedule.as_deref() {
                    Some(raw) if !raw.trim().is_empty() => {
                        match meerai_studio::StudioCrScheduleMode::parse(raw) {
                            Ok(s) => s,
                            Err(err) => return studio_err_response(err),
                        }
                    }
                    _ => meerai_studio::StudioCrScheduleMode::Auto,
                };
                return match mount
                    .engine
                    .schedule_backlog_change_requests(project_id, schedule, body.cr_ids)
                    .await
                {
                    Ok(outcome) => json_response(
                        StatusCode::OK,
                        &meerai_protocol::studio::BulkScheduleStudioCrsResponse {
                            started: outcome
                                .started
                                .into_iter()
                                .map(|cr| map_change_request_for_mount(mount, cr))
                                .collect(),
                            queued: outcome
                                .queued
                                .into_iter()
                                .map(|cr| map_change_request_for_mount(mount, cr))
                                .collect(),
                            skipped: outcome.skipped,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/changes/stage")
            {
                let query = parse_query_params(req.uri().query());
                let repo = query.get("repo").map(String::as_str);
                let body: StudioGitStageRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.stage_project_git_file_in_repo(
                    project_id,
                    repo,
                    &body.path,
                    body.staged,
                ) {
                    Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/changes/commit")
            {
                let query = parse_query_params(req.uri().query());
                let query_repo = query.get("repo").map(String::as_str);
                let body: StudioGitCommitRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let repo = body.repo.as_deref().or(query_repo);
                return match mount.engine.commit_project_git_changes_in_repo(
                    project_id,
                    repo,
                    &body.message,
                    body.paths.as_deref(),
                ) {
                    Ok(Some(report)) => json_response(
                        StatusCode::OK,
                        &StudioGitCommitResponse {
                            committed: true,
                            commit_oid: Some(report.commit_oid),
                            short_oid: Some(report.short_oid),
                            message: Some(report.message),
                            files_committed: report.files_committed,
                        },
                    ),
                    Ok(None) => json_response(
                        StatusCode::OK,
                        &StudioGitCommitResponse {
                            committed: false,
                            commit_oid: None,
                            short_oid: None,
                            message: None,
                            files_committed: 0,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/reviews") {
                let body: CreateStudioReviewRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let severity = match StudioReviewSeverity::parse(&body.severity) {
                    Ok(s) => s,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                let anchor_kind = match StudioAnchorKind::parse(&body.anchor_kind) {
                    Ok(a) => a,
                    Err(err) => {
                        return json_error(
                            StatusCode::BAD_REQUEST,
                            ApiErrorCode::BadRequest,
                            &err.to_string(),
                        );
                    }
                };
                return match mount.engine.create_review(
                    project_id,
                    &body.asset_id,
                    body.snapshot_id,
                    &body.title,
                    severity,
                    anchor_kind,
                    &body.anchor_json,
                ) {
                    Ok(review) => json_response(StatusCode::CREATED, &map_review(review)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/snapshots/diff")
            {
                let body: SnapshotDiffRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let Ok(base) = decode_hex_bytes(&body.baseline_rgba_hex) else {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "invalid baselineRgbaHex",
                    );
                };
                let Ok(cand) = decode_hex_bytes(&body.candidate_rgba_hex) else {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        "invalid candidateRgbaHex",
                    );
                };
                return match mount.engine.diff_snapshots_rgba8(
                    project_id,
                    body.width,
                    body.height,
                    &base,
                    &cand,
                    body.threshold,
                ) {
                    Ok(report) => json_response(
                        StatusCode::OK,
                        &SnapshotDiffResponse {
                            width: report.width,
                            height: report.height,
                            total_pixels: report.total_pixels,
                            changed_pixels: report.changed_pixels,
                            changed_pixel_pct: report.changed_pixel_pct,
                            bounding_box: report.bounding_box.map(|b| PixelDiffBoxDto {
                                min_x: b.min_x,
                                min_y: b.min_y,
                                max_x: b.max_x,
                                max_y: b.max_y,
                            }),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/mcp/trust") {
                super::drain_body(req.into_body()).await;
                return match mount.engine.trust_project_mcp(project_id).await {
                    Ok(hash) => json_response(StatusCode::OK, &serde_json::json!({ "hash": hash })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/mcp/revoke")
            {
                super::drain_body(req.into_body()).await;
                return match mount.engine.revoke_project_mcp(project_id).await {
                    Ok(hash) => json_response(StatusCode::OK, &serde_json::json!({ "hash": hash })),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/credentials") {
                let body: StoreStudioMcpCredentialsRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                let res = if let Some(token) = body.bearer_token.as_deref() {
                    mount
                        .engine
                        .store_mcp_bearer(body.project_id.as_deref(), server, token)
                        .await
                } else {
                    mount
                        .engine
                        .store_mcp_env(body.project_id.as_deref(), server, body.env)
                        .await
                };
                return match res {
                    Ok(status) => json_response(
                        StatusCode::OK,
                        &StudioMcpAuthStatusDto {
                            server: status.server,
                            has_credential: status.has_token || !status.env_keys.is_empty(),
                            status: format!("{:?}", status.status).to_ascii_lowercase(),
                            detail: status.detail,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/oauth/start") {
                let body: StudioMcpProjectRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .start_mcp_oauth(body.project_id.as_deref(), server)
                    .await
                {
                    Ok(started) => json_response(
                        StatusCode::OK,
                        &StudioMcpOAuthStartDto {
                            server: started.server,
                            authorize_url: started.authorize_url,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/oauth/complete") {
                let body: StudioMcpOAuthCompleteRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .complete_mcp_oauth(body.project_id.as_deref(), server, &body.callback_input)
                    .await
                {
                    Ok(status) => json_response(
                        StatusCode::OK,
                        &StudioMcpAuthStatusDto {
                            server: status.server,
                            has_credential: status.has_token || !status.env_keys.is_empty(),
                            status: format!("{:?}", status.status).to_ascii_lowercase(),
                            detail: status.detail,
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/test") {
                let body: StudioMcpProjectRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .test_mcp_server(body.project_id.as_deref(), server)
                    .await
                {
                    Ok(statuses) => json_response(
                        StatusCode::OK,
                        &statuses
                            .into_iter()
                            .map(|status| StudioMcpAuthStatusDto {
                                server: status.server,
                                has_credential: status.has_token || !status.env_keys.is_empty(),
                                status: format!("{:?}", status.status).to_ascii_lowercase(),
                                detail: status.detail,
                            })
                            .collect::<Vec<_>>(),
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/reconnect") {
                let body: StudioMcpProjectRequest = match parse_optional_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount
                    .engine
                    .reconnect_mcp_server(body.project_id.as_deref(), server)
                    .await
                {
                    Ok(statuses) => json_response(
                        StatusCode::OK,
                        &statuses
                            .into_iter()
                            .map(|status| StudioMcpAuthStatusDto {
                                server: status.server,
                                has_credential: status.has_token || !status.env_keys.is_empty(),
                                status: format!("{:?}", status.status).to_ascii_lowercase(),
                                detail: status.detail,
                            })
                            .collect::<Vec<_>>(),
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            not_found()
        }
    }
}

async fn dispatch_put(
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    if path == "/api/studio/defaults/model" {
        let resp =
            providers::handle_set_default_model_with(&mount.opener, &mount.registry, req).await;
        if resp.status() == StatusCode::OK {
            mount.engine.sync_idle_chat_sessions_all().await;
        }
        return resp;
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/defaults") {
        let body: UpdateStudioProjectDefaultsRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount.engine.update_project_defaults(
            id,
            body.default_provider,
            body.default_model,
            body.default_effort,
        ) {
            Ok(doc) => {
                mount
                    .engine
                    .sync_idle_chat_sessions_for_project(id, None)
                    .await;
                json_response(StatusCode::OK, &map_manifest(doc))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/network") {
        let body: UpdateStudioNetworkPolicyRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let mode = match meerai_store::NetworkAccessMode::parse(&body.mode) {
            Ok(m) => m,
            Err(err) => {
                return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &err);
            }
        };
        return match mount
            .engine
            .update_project_network_policy(id, mode, body.allowlist)
        {
            Ok(policy) => json_response(
                StatusCode::OK,
                &StudioNetworkPolicyDto {
                    mode: policy.mode.as_str().to_string(),
                    allowlist: policy.allowlist,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/retention") {
        let body: UpdateStudioLogRetentionRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount
            .engine
            .update_project_log_retention(id, body.retention_days_info)
        {
            Ok(retention_days_info) => json_response(
                StatusCode::OK,
                &StudioLogRetentionDto {
                    retention_days_info,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/automation") {
        let body: UpdateStudioAutomationPolicyRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let mode = match meerai_store::StudioReviewAutomationMode::parse(&body.mode) {
            Ok(m) => m,
            Err(err) => {
                return json_error(
                    StatusCode::BAD_REQUEST,
                    ApiErrorCode::BadRequest,
                    &err.to_string(),
                );
            }
        };
        return match mount.engine.update_project_automation_policy(
            id,
            meerai_store::StudioAutomationPolicy {
                mode,
                auto_commit: body.auto_commit,
                max_review_rounds: body.max_review_rounds,
                reviewer_role: body.reviewer_role,
                verify_commands: body.verify_commands,
            },
        ) {
            Ok(policy) => json_response(
                StatusCode::OK,
                &StudioAutomationPolicyDto {
                    mode: policy.mode.as_str().to_string(),
                    auto_commit: policy.auto_commit,
                    max_review_rounds: policy.max_review_rounds,
                    reviewer_role: policy.reviewer_role,
                    verify_commands: policy.verify_commands,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/governance") {
        let body: StudioProjectGovernanceRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount.engine.update_project_governance(
            id,
            body.project_max_cost_usd,
            body.role_tier_models,
        ) {
            Ok(project) => {
                mount
                    .engine
                    .sync_idle_chat_sessions_for_project(id, None)
                    .await;
                json_response(StatusCode::OK, &map_project(project))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, role_id)) = extract_project_pair(path, "/workers/", "/instructions") {
        let body: UpdateStudioRoleInstructionsRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount
            .engine
            .write_role_instructions(project_id, role_id, &body.content)
        {
            Ok(doc) => json_response(
                StatusCode::OK,
                &StudioRoleInstructionsResponse {
                    project_id: doc.project_id,
                    role_id: doc.role_id,
                    rel_path: doc.rel_path,
                    content: doc.content,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, alias)) = extract_project_pair(path, "/repos/", "") {
        let body: meerai_protocol::studio::UpsertStudioProjectRepoRequest =
            match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
        let access_mode = match meerai_store::StudioRepoAccessMode::parse(&body.access_mode) {
            Ok(m) => m,
            Err(err) => {
                return json_error(
                    StatusCode::BAD_REQUEST,
                    ApiErrorCode::BadRequest,
                    &err.to_string(),
                );
            }
        };
        return match mount.engine.bind_project_repo(
            project_id,
            meerai_studio::BindStudioRepoInput {
                alias: alias.to_string(),
                root_path: std::path::PathBuf::from(&body.root_path),
                access_mode,
                issue_key_prefix: body.issue_key_prefix,
                role: body.role,
                depends_on: body.depends_on,
                verify_commands: body.verify_commands,
                save_to_manifest: body.save_to_manifest,
            },
        ) {
            Ok(repo) => json_response(StatusCode::OK, &map_project_repo(repo)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/files/write") {
        let body: StudioFileWriteRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount.engine.write_project_text_file_in_repo(
            id,
            body.repo.as_deref(),
            &body.rel_path,
            &body.content,
            body.base_sha256.as_deref(),
            body.create_if_missing,
        ) {
            Ok(file) => json_response(
                StatusCode::OK,
                &StudioFileReadResponse {
                    project_id: file.project_id,
                    rel_path: file.rel_path,
                    content: file.content,
                    sha256: file.sha256,
                    truncated: file.truncated,
                    size_bytes: file.size_bytes,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, asset_id)) = extract_project_pair(path, "/assets/", "/document") {
        let body: UpdateStudioDocumentRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount.engine.update_asset_document(
            project_id,
            asset_id,
            &body.content,
            body.base_sha256.as_deref(),
        ) {
            Ok(doc) => json_response(
                StatusCode::OK,
                &StudioDocumentResponse {
                    project_id: doc.project_id,
                    asset_id: doc.asset_id,
                    rel_path: doc.rel_path,
                    content: doc.content,
                    sha256: doc.sha256,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/constitution") {
        let body: UpdateStudioConstitutionRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount.engine.update_constitution(
            id,
            &body.content,
            body.base_sha256.as_deref(),
        ) {
            Ok(doc) => json_response(
                StatusCode::OK,
                &StudioConstitutionResponse {
                    project_id: doc.project_id,
                    rel_path: doc.rel_path,
                    content: doc.content,
                    sha256: doc.sha256,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, role_id)) = extract_project_pair(path, "/workers/", "") {
        let body: UpdateStudioWorkerRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let tool_profile = match StudioToolProfile::parse(&body.tool_profile) {
            Ok(p) => p,
            Err(err) => {
                return json_error(
                    StatusCode::BAD_REQUEST,
                    ApiErrorCode::BadRequest,
                    &err.to_string(),
                );
            }
        };
        let approval_mode = match StudioApprovalMode::parse(&body.approval_mode) {
            Ok(m) => m,
            Err(err) => {
                return json_error(
                    StatusCode::BAD_REQUEST,
                    ApiErrorCode::BadRequest,
                    &err.to_string(),
                );
            }
        };
        return match mount.engine.upsert_worker_config(
            project_id,
            role_id,
            UpdateStudioWorkerInput {
                provider: body.provider,
                model: body.model,
                effort: body.effort,
                acp_preset: body.acp_preset,
                mcp_servers: body.mcp_servers,
                tool_profile,
                approval_mode,
                max_cost_usd: body.max_cost_usd,
            },
        ) {
            Ok(worker) => {
                mount
                    .engine
                    .sync_idle_chat_sessions_for_project(project_id, Some(&worker.role_id))
                    .await;
                json_response(StatusCode::OK, &map_worker(worker))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, binary_id)) = extract_project_pair(path, "/binaries/", "") {
        return match mount.engine.remove_project_binary(project_id, binary_id) {
            Ok(status) => json_response(StatusCode::OK, &map_binary_status(status)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/config") {
        let body: UpdateStudioMcpConfigRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount
            .engine
            .upsert_mcp_server_config(
                server,
                UpdateStudioMcpConfigInput {
                    project_id: body.project_id,
                    enabled: body.enabled,
                    transport: body.transport,
                    command: body.command,
                    args: body.args,
                    url: body.url,
                    env: body.env,
                },
            )
            .await
        {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/manifest") {
        let body: UpdateStudioManifestRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount
            .engine
            .update_manifest(id, &body.content, body.base_sha256.as_deref())
        {
            Ok(doc) => json_response(StatusCode::OK, &map_manifest(doc)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_segment(path, "/api/studio/projects/", "/modules") {
        let body: UpdateStudioModulesRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let modules = match parse_modules(&body.modules) {
            Ok(parsed) => parsed,
            Err(msg) => {
                return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, &msg);
            }
        };
        return match mount
            .engine
            .update_modules(id, modules, body.base_sha256.as_deref())
        {
            Ok(project) => json_response(StatusCode::OK, &map_project(project)),
            Err(err) => studio_err_response(err),
        };
    }
    not_found()
}

async fn dispatch_delete(
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    if let Some((project_id, binary_id)) = extract_project_pair(path, "/binaries/", "") {
        return match mount.engine.remove_project_binary(project_id, binary_id) {
            Ok(status) => json_response(StatusCode::OK, &map_binary_status(status)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/config") {
        let query = parse_query_params(req.uri().query());
        let project_id = query
            .get("projectId")
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty());
        return match mount
            .engine
            .delete_mcp_server_config(project_id, server)
            .await
        {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/credentials") {
        let query = parse_query_params(req.uri().query());
        let project_id = query
            .get("projectId")
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty());
        return match mount.engine.clear_mcp_credentials(project_id, server).await {
            Ok(status) => json_response(
                StatusCode::OK,
                &StudioMcpAuthStatusDto {
                    server: status.server,
                    has_credential: status.has_token || !status.env_keys.is_empty(),
                    status: format!("{:?}", status.status).to_ascii_lowercase(),
                    detail: status.detail,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_single_id(path, "/api/studio/media-providers/") {
        return match mount.engine.delete_media_provider(id) {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, thread_id)) = extract_project_pair(path, "/threads/", "") {
        return match mount.engine.delete_thread(project_id, thread_id).await {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, role_id)) = extract_project_pair(path, "/roles/", "") {
        return match mount.engine.delete_custom_role(project_id, role_id) {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, tool_id)) = extract_project_pair(path, "/tools/", "") {
        return match mount.engine.delete_project_custom_tool(project_id, tool_id) {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, col_id)) = extract_project_pair(path, "/board/columns/", "") {
        return match mount.engine.delete_board_column(project_id, col_id) {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, cr_id, subtask_id)) = extract_project_cr_subtask_suffix(path, "") {
        return match mount
            .engine
            .remove_cr_subtask(project_id, cr_id, subtask_id)
        {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, milestone_id)) = extract_project_pair(path, "/milestones/", "")
        .or_else(|| extract_project_pair(path, "/initiatives/", ""))
    {
        return match mount.engine.delete_milestone(project_id, milestone_id) {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, epic_id)) = extract_project_pair(path, "/epics/", "") {
        return match mount.engine.delete_epic(project_id, epic_id) {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, cr_id)) = extract_project_pair(path, "/change-requests/", "") {
        return match mount.engine.delete_change_request(project_id, cr_id) {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, alias)) = extract_project_pair(path, "/repos/", "") {
        let query = parse_query_params(req.uri().query());
        let remove_from_manifest = matches!(
            query.get("removeFromManifest").map(String::as_str),
            Some("true" | "1")
        );
        return match mount
            .engine
            .unbind_project_repo(project_id, alias, remove_from_manifest)
        {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, alias)) = extract_project_pair(path, "/links/", "") {
        return match mount.engine.delete_project_link(project_id, alias) {
            Ok(deleted) => {
                json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
            }
            Err(err) => studio_err_response(err),
        };
    }
    if let Some(id) = extract_single_id(path, "/api/studio/projects/") {
        return match mount.engine.delete_project(id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => studio_err_response(err),
        };
    }
    not_found()
}

async fn dispatch_patch(
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    if let Some(project_id) = extract_single_id(path, "/api/studio/projects/") {
        let body: RenameStudioProjectRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount.engine.rename_project(project_id, &body.name) {
            Ok(project) => json_response(StatusCode::OK, &map_project(project)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, milestone_id)) = extract_project_pair(path, "/milestones/", "")
        .or_else(|| extract_project_pair(path, "/initiatives/", ""))
    {
        let body: UpdateStudioMilestoneRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let status = match body.status.as_deref() {
            Some(raw) => match StudioMilestoneStatus::parse(raw) {
                Ok(s) => Some(s),
                Err(err) => {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        &err.to_string(),
                    );
                }
            },
            None => None,
        };
        return match mount.engine.update_milestone(
            project_id,
            milestone_id,
            StudioMilestonePatch {
                title: body.title,
                description: body.description,
                goals: body.goals,
                non_goals: body.non_goals,
                constraints: body.constraints,
                status,
                sort_order: body.sort_order,
                target_date: body.target_date.map(Some),
            },
        ) {
            Ok(ms) => json_response(StatusCode::OK, &map_milestone(ms)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, epic_id)) = extract_project_pair(path, "/epics/", "") {
        let body: UpdateStudioEpicRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let status = match body.status.as_deref() {
            Some(raw) => match StudioEpicStatus::parse(raw) {
                Ok(s) => Some(s),
                Err(err) => {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        &err.to_string(),
                    );
                }
            },
            None => None,
        };
        let priority = match body.priority.as_deref() {
            Some(raw) if !raw.trim().is_empty() => match StudioIssuePriority::parse(raw) {
                Ok(p) => Some(p),
                Err(err) => {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        &err.to_string(),
                    );
                }
            },
            _ => None,
        };
        return match mount.engine.update_epic(
            project_id,
            epic_id,
            StudioEpicPatch {
                milestone_id: body.milestone_id.map(|m| {
                    let t = m.trim().to_string();
                    (!t.is_empty()).then_some(t)
                }),
                title: body.title,
                brief: body.brief,
                status,
                priority,
                acceptance_goals: body.acceptance_goals,
                sort_order: body.sort_order,
            },
        ) {
            Ok(epic) => json_response(StatusCode::OK, &map_epic(epic)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, col_id)) = extract_project_pair(path, "/board/columns/", "") {
        let body: UpdateStudioBoardColumnRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match mount
            .engine
            .rename_board_column(project_id, col_id, &body.label)
        {
            Ok(c) => json_response(
                StatusCode::OK,
                &StudioBoardColumnDto {
                    id: c.id,
                    label: c.label,
                    sort_order: c.sort_order,
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, cr_id, subtask_id)) = extract_project_cr_subtask_suffix(path, "") {
        let body: UpdateStudioCrSubtaskRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let status = match body.status.as_deref() {
            Some(raw) if !raw.trim().is_empty() => match StudioSubtaskStatus::parse(raw) {
                Ok(s) => Some(s),
                Err(err) => {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        &err.to_string(),
                    );
                }
            },
            _ => None,
        };
        return match mount.engine.patch_cr_subtask(
            project_id,
            cr_id,
            subtask_id,
            StudioCrSubtaskPatch {
                title: body.title.map(|t| t.trim().to_string()),
                role_id: body.role_id.map(|r| r.trim().to_string()),
                prompt_text: body.prompt_text,
                status,
                sort_order: body.sort_order,
                ..Default::default()
            },
        ) {
            Ok((cr, st)) => json_response(
                StatusCode::OK,
                &RetryStudioCrSubtaskResponse {
                    change_request: map_change_request_for_mount(mount, cr),
                    subtask: map_cr_subtask(st),
                },
            ),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, cr_id)) = extract_project_pair(path, "/change-requests/", "") {
        let body: UpdateStudioChangeRequestRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let status = match body.status.as_deref() {
            Some(raw) => match StudioChangeRequestStatus::parse(raw) {
                Ok(s) => Some(s),
                Err(err) => {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        &err.to_string(),
                    );
                }
            },
            None => None,
        };
        let priority = match body.priority.as_deref() {
            Some(raw) if !raw.trim().is_empty() => match StudioIssuePriority::parse(raw) {
                Ok(p) => Some(p),
                Err(err) => {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        &err.to_string(),
                    );
                }
            },
            _ => None,
        };
        let execution_mode = match body.execution_mode.as_deref() {
            Some(raw) => match StudioExecutionMode::parse(raw) {
                Ok(m) => Some(m),
                Err(err) => {
                    return json_error(
                        StatusCode::BAD_REQUEST,
                        ApiErrorCode::BadRequest,
                        &err.to_string(),
                    );
                }
            },
            None => None,
        };
        let assignee = body.assignee.map(|a| {
            let trimmed = a.trim().to_string();
            (!trimmed.is_empty()).then_some(trimmed)
        });
        let column_id = body.column_id.map(|c| {
            let trimmed = c.trim().to_string();
            (!trimmed.is_empty()).then_some(trimmed)
        });
        return match mount.engine.update_change_request(
            project_id,
            cr_id,
            StudioChangeRequestPatch {
                milestone_id: body.milestone_id.map(|m| {
                    let t = m.trim().to_string();
                    (!t.is_empty()).then_some(t)
                }),
                epic_id: body.epic_id.map(|e| {
                    let t = e.trim().to_string();
                    (!t.is_empty()).then_some(t)
                }),
                repo_alias: body.repo_alias.map(|r| {
                    let t = r.trim().to_string();
                    (!t.is_empty()).then_some(t)
                }),
                title: body.title,
                brief: body.brief,
                acceptance_criteria: body.acceptance_criteria,
                depends_on: body.depends_on,
                owned_paths: body.owned_paths,
                status,
                priority,
                assignee,
                column_id,
                execution_mode,
                sort_order: body.sort_order,
                ..Default::default()
            },
        ) {
            Ok(cr) => json_response(StatusCode::OK, &map_change_request_for_mount(mount, cr)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, thread_id)) = extract_project_pair(path, "/threads/", "") {
        let body: UpdateStudioThreadRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let Some(role_id) = body.role_id.as_deref() else {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                "roleId is required",
            );
        };
        return match mount
            .engine
            .update_thread_role(project_id, thread_id, role_id)
        {
            Ok(thread) => json_response(StatusCode::OK, &map_thread(thread)),
            Err(err) => studio_err_response(err),
        };
    }
    if let Some((project_id, review_id)) = extract_project_pair(path, "/reviews/", "") {
        let body: UpdateStudioReviewStatusRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let status = match StudioReviewStatus::parse(&body.status) {
            Ok(s) => s,
            Err(err) => {
                return json_error(
                    StatusCode::BAD_REQUEST,
                    ApiErrorCode::BadRequest,
                    &err.to_string(),
                );
            }
        };
        return match mount
            .engine
            .update_review_status(project_id, review_id, status)
        {
            Ok(review) => json_response(StatusCode::OK, &map_review(review)),
            Err(err) => studio_err_response(err),
        };
    }
    not_found()
}

fn handle_events(state: &Arc<AppState>, mount: &Arc<StudioMount>) -> Response<RespBody> {
    let mut studio_rx = mount.engine.subscribe();
    let mut registry_rx = match mount.registry.subscribe(None) {
        meerai_host::SubscribeResult::Replay { rx, .. }
        | meerai_host::SubscribeResult::ResyncRequired { rx, .. } => Some(rx),
    };
    let mut stop_rx: watch::Receiver<bool> = state.shutdown_rx.clone();
    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, Infallible>>(SSE_CHANNEL_CAPACITY);
    let mut seq = 0u64;

    tokio::spawn(async move {
        let mut keepalive = tokio::time::interval(SSE_KEEPALIVE_INTERVAL);
        keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                _ = tx.closed() => break,
                changed = stop_rx.changed() => {
                    if changed.is_err() || *stop_rx.borrow() {
                        break;
                    }
                }
                _ = keepalive.tick() => {
                    if tx.send(Ok(Frame::data(Bytes::from_static(b": keepalive\n\n")))).await.is_err() {
                        break;
                    }
                }
                reg_ev = async {
                    match registry_rx.as_mut() {
                        Some(rx) => match rx.recv().await {
                            Ok(ev) => Some(ev),
                            Err(broadcast::error::RecvError::Lagged(_)) => None,
                            Err(broadcast::error::RecvError::Closed) => {
                                registry_rx = None;
                                std::future::pending().await
                            }
                        },
                        None => std::future::pending().await,
                    }
                } => {
                    if let Some(ev) = reg_ev
                        && matches!(ev.kind, meerai_host::RegistryEventKind::ProvidersUpdated)
                        && let Ok(json) = serde_json::to_string(&StudioSseEvent::ProvidersUpdated)
                    {
                        seq += 1;
                        let frame = format!("id: {seq}\ndata: {json}\n\n");
                        if tx.send(Ok(Frame::data(Bytes::from(frame)))).await.is_err() {
                            break;
                        }
                    }
                }
                ev = studio_rx.recv() => {
                    match ev {
                        Ok(event) => {
                            let dto = match event {
                                StudioEvent::ProjectUpdated { project_id } => {
                                    StudioSseEvent::ProjectUpdated { project_id }
                                }
                                StudioEvent::ProjectRemoved { project_id } => {
                                    StudioSseEvent::ProjectRemoved { project_id }
                                }
                                StudioEvent::AssetIndexed {
                                    project_id,
                                    asset_id,
                                } => StudioSseEvent::AssetIndexed {
                                    project_id,
                                    asset_id,
                                },
                                StudioEvent::AssetRemoved {
                                    project_id,
                                    asset_id,
                                } => StudioSseEvent::AssetRemoved {
                                    project_id,
                                    asset_id,
                                },
                                StudioEvent::EvalRunUpdated {
                                    project_id,
                                    run_id,
                                    status,
                                } => StudioSseEvent::EvalRunUpdated {
                                    project_id,
                                    run_id,
                                    status,
                                },
                                StudioEvent::ProjectLinkUpdated { project_id, alias } => {
                                    StudioSseEvent::ProjectLinkUpdated { project_id, alias }
                                }
                                StudioEvent::ReviewCreated {
                                    project_id,
                                    review_id,
                                } => StudioSseEvent::ReviewCreated {
                                    project_id,
                                    review_id,
                                },
                                StudioEvent::ReviewUpdated {
                                    project_id,
                                    review_id,
                                    status,
                                } => StudioSseEvent::ReviewUpdated {
                                    project_id,
                                    review_id,
                                    status,
                                },
                                StudioEvent::CheckpointCreated {
                                    project_id,
                                    checkpoint_id,
                                } => StudioSseEvent::CheckpointCreated {
                                    project_id,
                                    checkpoint_id,
                                },
                                StudioEvent::ThreadUpdated {
                                    project_id,
                                    thread_id,
                                    status,
                                    title,
                                } => StudioSseEvent::ThreadUpdated {
                                    project_id,
                                    thread_id,
                                    status,
                                    title,
                                },
                                StudioEvent::ChatDelta {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    kind,
                                    text,
                                } => StudioSseEvent::ChatDelta {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    kind,
                                    text,
                                },
                                StudioEvent::ChatToolCall {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    tool_name,
                                    status,
                                } => StudioSseEvent::ChatToolCall {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    tool_name,
                                    status,
                                },
                                StudioEvent::ChatSubagentUpdated {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    item_id,
                                    agent,
                                    name,
                                    status,
                                    steps_used,
                                    max_steps,
                                    active_tool,
                                    est_cost_usd,
                                } => StudioSseEvent::ChatSubagentUpdated {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    item_id,
                                    agent,
                                    name,
                                    status,
                                    steps_used,
                                    max_steps,
                                    active_tool,
                                    est_cost_usd,
                                },
                                StudioEvent::ApprovalRequested {
                                    project_id,
                                    thread_id,
                                    job_id,
                                    session_id,
                                    request_id,
                                    tool_name,
                                    summary,
                                    effect,
                                } => StudioSseEvent::ApprovalRequested {
                                    project_id,
                                    thread_id,
                                    job_id,
                                    session_id,
                                    request_id,
                                    tool_name,
                                    summary,
                                    effect,
                                },
                                StudioEvent::QuestionRequested {
                                    project_id,
                                    thread_id,
                                    job_id,
                                    session_id,
                                    request_id,
                                } => StudioSseEvent::QuestionRequested {
                                    project_id,
                                    thread_id,
                                    job_id,
                                    session_id,
                                    request_id,
                                },
                                StudioEvent::ApprovalResolved {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    request_id,
                                } => StudioSseEvent::ApprovalResolved {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    request_id,
                                },
                                StudioEvent::QuestionResolved {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    request_id,
                                } => StudioSseEvent::QuestionResolved {
                                    project_id,
                                    thread_id,
                                    session_id,
                                    request_id,
                                },
                                StudioEvent::ConstitutionUpdated {
                                    project_id,
                                    version,
                                } => StudioSseEvent::ConstitutionUpdated {
                                    project_id,
                                    version,
                                },
                                StudioEvent::ChangeRequestUpdated {
                                    project_id,
                                    change_request_id,
                                    status,
                                } => StudioSseEvent::ChangeRequestUpdated {
                                    project_id,
                                    change_request_id,
                                    status,
                                },
                                StudioEvent::MilestoneUpdated {
                                    project_id,
                                    milestone_id,
                                    status,
                                } => StudioSseEvent::MilestoneUpdated {
                                    project_id,
                                    milestone_id,
                                    status,
                                },
                                StudioEvent::EpicUpdated {
                                    project_id,
                                    epic_id,
                                    status,
                                } => StudioSseEvent::EpicUpdated {
                                    project_id,
                                    epic_id,
                                    status,
                                },
                                StudioEvent::WorkspaceChanged { project_id, paths } => {
                                    StudioSseEvent::WorkspaceChanged { project_id, paths }
                                }
                                StudioEvent::PermissionRequested {
                                    project_id,
                                    request_id,
                                    role_id,
                                    kind,
                                    target,
                                    reason,
                                } => StudioSseEvent::PermissionRequested {
                                    project_id,
                                    request_id,
                                    role_id,
                                    kind,
                                    target,
                                    reason,
                                },
                                StudioEvent::PermissionUpdated {
                                    project_id,
                                    request_id,
                                    status,
                                } => StudioSseEvent::PermissionUpdated {
                                    project_id,
                                    request_id,
                                    status,
                                },
                                StudioEvent::WorkerConfigUpdated {
                                    project_id,
                                    role_id,
                                } => StudioSseEvent::WorkerConfigUpdated {
                                    project_id,
                                    role_id,
                                },
                                StudioEvent::McpConfigUpdated { server } => {
                                    StudioSseEvent::McpConfigUpdated { server }
                                }
                                StudioEvent::JobUpdated {
                                    project_id,
                                    job_id,
                                    status,
                                } => StudioSseEvent::JobUpdated {
                                    project_id,
                                    job_id,
                                    status,
                                },
                                StudioEvent::ProvidersUpdated => StudioSseEvent::ProvidersUpdated,
                            };
                            let Ok(json) = serde_json::to_string(&dto) else {
                                continue;
                            };
                            seq += 1;
                            let frame = format!("id: {seq}\ndata: {json}\n\n");
                            if tx.send(Ok(Frame::data(Bytes::from(frame)))).await.is_err() {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });

    Response::builder()
        .status(StatusCode::OK)
        .header(
            http::header::CONTENT_TYPE,
            "text/event-stream; charset=utf-8",
        )
        .header(http::header::CACHE_CONTROL, "no-store")
        .header("X-Accel-Buffering", "no")
        .body(BoxBody::new(StreamBody::new(ReceiverStream::new(rx))))
        .unwrap_or_else(|_| internal_error("failed to build studio SSE stream"))
}

fn map_milestone(ms: StudioMilestone) -> StudioMilestoneDto {
    StudioMilestoneDto {
        id: ms.id,
        project_id: ms.project_id,
        title: ms.title,
        description: ms.description,
        goals: ms.goals,
        non_goals: ms.non_goals,
        constraints: ms.constraints,
        status: ms.status.as_str().to_string(),
        sort_order: ms.sort_order,
        target_date: ms.target_date,
        created_at_ms: ms.created_at_ms,
        updated_at_ms: ms.updated_at_ms,
    }
}

fn map_epic(epic: StudioEpic) -> StudioEpicDto {
    StudioEpicDto {
        id: epic.id,
        project_id: epic.project_id,
        milestone_id: epic.milestone_id,
        title: epic.title,
        brief: epic.brief,
        status: epic.status.as_str().to_string(),
        priority: epic.priority.as_str().to_string(),
        acceptance_goals: epic.acceptance_goals,
        sort_order: epic.sort_order,
        created_at_ms: epic.created_at_ms,
        updated_at_ms: epic.updated_at_ms,
    }
}

fn map_change_request(cr: StudioChangeRequest) -> StudioChangeRequestDto {
    map_change_request_with_subtasks(cr, Vec::new())
}

fn map_change_request_for_mount(
    mount: &StudioMount,
    cr: StudioChangeRequest,
) -> StudioChangeRequestDto {
    let subtasks = mount
        .engine
        .list_cr_subtasks(&cr.project_id, &cr.id)
        .unwrap_or_default();
    let mut dto = map_change_request_with_subtasks(cr, subtasks.clone());
    dto.subtasks = subtasks
        .into_iter()
        .map(|st| map_cr_subtask_for_mount(mount, st))
        .collect();
    dto.review_queue_position = mount.engine.review_queue_position(&dto.project_id, &dto.id);
    dto
}

fn map_repo_graph(
    graph: meerai_studio::StudioRepoGraph,
) -> meerai_protocol::studio::StudioRepoGraphResponse {
    meerai_protocol::studio::StudioRepoGraphResponse {
        project_id: graph.project_id,
        nodes: graph
            .nodes
            .into_iter()
            .map(|n| meerai_protocol::studio::StudioRepoGraphNodeDto {
                alias: n.alias,
                is_primary: n.is_primary,
                issue_key_prefix: n.issue_key_prefix,
                role: n.role,
                bound: n.bound,
                access_mode: n.access_mode.as_str().to_string(),
                exists_on_disk: n.exists_on_disk,
                is_git_repo: n.is_git_repo,
                has_agents_md: n.has_agents_md,
                depends_on: n.depends_on,
                ticket_counts: meerai_protocol::studio::StudioRepoTicketCountsDto {
                    planned: n.ticket_counts.planned,
                    blocked: n.ticket_counts.blocked,
                    queued: n.ticket_counts.queued,
                    in_progress: n.ticket_counts.in_progress,
                    in_review: n.ticket_counts.in_review,
                    applied: n.ticket_counts.applied,
                    total: n.ticket_counts.total,
                },
            })
            .collect(),
        repo_edges: graph
            .repo_edges
            .into_iter()
            .map(|e| meerai_protocol::studio::StudioRepoGraphEdgeDto {
                from_alias: e.from_alias,
                to_alias: e.to_alias,
            })
            .collect(),
        ticket_links: graph
            .ticket_links
            .into_iter()
            .map(|l| meerai_protocol::studio::StudioCrossRepoTicketLinkDto {
                from_cr_id: l.from_cr_id,
                from_issue_key: l.from_issue_key,
                from_repo: l.from_repo,
                from_status: l.from_status,
                to_cr_id: l.to_cr_id,
                to_issue_key: l.to_issue_key,
                to_repo: l.to_repo,
                to_status: l.to_status,
                satisfied: l.satisfied,
            })
            .collect(),
        impact_warnings: graph
            .impact_warnings
            .into_iter()
            .map(|w| meerai_protocol::studio::StudioRepoImpactWarningDto {
                upstream_repo: w.upstream_repo,
                upstream_cr_id: w.upstream_cr_id,
                upstream_issue_key: w.upstream_issue_key,
                upstream_status: w.upstream_status,
                affected_repos: w.affected_repos,
                affected_ticket_keys: w.affected_ticket_keys,
                message: w.message,
            })
            .collect(),
    }
}

fn map_project_repo(
    repo: meerai_studio::StudioProjectRepoView,
) -> meerai_protocol::studio::StudioProjectRepoDto {
    meerai_protocol::studio::StudioProjectRepoDto {
        alias: repo.alias,
        issue_key_prefix: repo.issue_key_prefix,
        role: repo.role,
        depends_on: repo.depends_on,
        verify_commands: repo.verify_commands,
        default_access: repo.default_access.as_str().to_string(),
        bound: repo.bound,
        declared_in_manifest: repo.declared_in_manifest,
        root_path: repo.root_path,
        access_mode: repo.access_mode.as_str().to_string(),
        exists_on_disk: repo.exists_on_disk,
        is_git_repo: repo.is_git_repo,
        default_branch: repo.default_branch,
        has_agents_md: repo.has_agents_md,
    }
}

fn map_requirement_blocker(
    b: meerai_studio::StudioRequirementBlocker,
) -> meerai_protocol::studio::StudioRequirementBlockerDto {
    meerai_protocol::studio::StudioRequirementBlockerDto {
        id: b.id,
        kind: b.kind.as_str().to_string(),
        status: b.status.as_str().to_string(),
        title: b.title,
        detail: b.detail,
        suggested_action: b.suggested_action,
        resolution_note: b.resolution_note,
        created_by: b.created_by,
        created_at_ms: b.created_at_ms,
        resolved_at_ms: b.resolved_at_ms,
    }
}

fn extract_cr_blocker_resolve(path: &str) -> Option<(&str, &str, &str)> {
    let trimmed = path.strip_prefix("/api/studio/projects/")?;
    let (project_id, after_cr) = trimmed.split_once("/change-requests/")?;
    let (cr_id, after_blockers) = after_cr.split_once("/blockers/")?;
    let blocker_id = after_blockers.strip_suffix("/resolve")?;
    if project_id.is_empty()
        || cr_id.is_empty()
        || blocker_id.is_empty()
        || project_id.contains('/')
        || cr_id.contains('/')
        || blocker_id.contains('/')
    {
        return None;
    }
    Some((project_id, cr_id, blocker_id))
}

fn map_change_request_with_subtasks(
    cr: StudioChangeRequest,
    subtasks: Vec<StudioCrSubtask>,
) -> StudioChangeRequestDto {
    let acceptance_criteria_done =
        meerai_studio::evaluate_change_request_acceptance_criteria(&cr, &subtasks);
    StudioChangeRequestDto {
        id: cr.id,
        project_id: cr.project_id,
        issue_key: cr.issue_key,
        milestone_id: cr.milestone_id,
        epic_id: cr.epic_id,
        repo_alias: cr.repo_alias,
        source_review_id: cr.source_review_id,
        title: cr.title,
        brief: cr.brief,
        acceptance_criteria: cr.acceptance_criteria,
        acceptance_criteria_done,
        depends_on: cr.depends_on,
        owned_paths: cr.owned_paths,
        requirement_blockers: cr
            .requirement_blockers
            .into_iter()
            .map(map_requirement_blocker)
            .collect(),
        review_queue_position: None,
        status: cr.status.as_str().to_string(),
        attention_reason: cr.attention_reason.map(|r| r.as_str().to_string()),
        priority: cr.priority.as_str().to_string(),
        assignee: cr.assignee,
        column_id: cr.column_id,
        origin: cr.origin.as_str().to_string(),
        execution_mode: cr.execution_mode.as_str().to_string(),
        worktree_path: cr.worktree_path,
        base_checkpoint_id: cr.base_checkpoint_id,
        head_checkpoint_id: cr.head_checkpoint_id,
        thread_id: cr.thread_id,
        commit_sha: cr.commit_sha,
        commits: cr
            .commits
            .into_iter()
            .map(|c| StudioTicketCommitDto {
                sha: c.sha,
                short_sha: c.short_sha,
                summary: c.summary,
                committed_at_ms: c.committed_at_ms,
            })
            .collect(),
        review_round: cr.review_round,
        last_review_verdict: cr.last_review_verdict.map(|v| v.as_str().to_string()),
        last_review_summary: cr.last_review_summary,
        sort_order: cr.sort_order,
        subtasks: subtasks.into_iter().map(map_cr_subtask).collect(),
        total_cost_usd: cr.total_cost_usd,
        created_at_ms: cr.created_at_ms,
        updated_at_ms: cr.updated_at_ms,
    }
}

fn subtask_context_for_mount(
    mount: &StudioMount,
    st: &StudioCrSubtask,
) -> Option<meerai_protocol::ContextBreakdownDto> {
    let thread_id = st.thread_id.as_deref()?;
    let thread = mount.engine.store().studio().get_thread(thread_id).ok()??;
    let session_raw = thread.session_id.as_deref()?;
    let session_id = meerai_session::SessionId::from_raw(session_raw);
    mount
        .registry
        .context_for(&session_id)
        .map(mapper::map_context_breakdown)
}

fn map_cr_subtask_for_mount(mount: &StudioMount, st: StudioCrSubtask) -> StudioCrSubtaskDto {
    let context = subtask_context_for_mount(mount, &st);
    let mut dto = map_cr_subtask(st);
    dto.context = context;
    dto
}

fn map_cr_subtask(st: StudioCrSubtask) -> StudioCrSubtaskDto {
    StudioCrSubtaskDto {
        id: st.id,
        change_request_id: st.change_request_id,
        project_id: st.project_id,
        role_id: st.role_id,
        title: st.title,
        prompt_text: st.prompt_text,
        depends_on: st.depends_on,
        status: st.status.as_str().to_string(),
        kind: st.kind.as_str().to_string(),
        sort_order: st.sort_order,
        job_id: st.job_id,
        thread_id: st.thread_id,
        output_paths: st.output_paths,
        handoff_note: st.handoff_note,
        cost_usd: st.cost_usd,
        created_at_ms: st.created_at_ms,
        completed_at_ms: st.completed_at_ms,
        context: None,
    }
}

fn map_toolchain_status(
    t: meerai_studio::ToolchainStatus,
) -> meerai_protocol::studio::StudioToolchainStatusDto {
    meerai_protocol::studio::StudioToolchainStatusDto {
        id: t.id,
        label: t.label,
        executable: t.executable,
        category: t.category.as_str().to_string(),
        installed: t.installed,
        version: t.version,
        resolved_path: t.resolved_path,
        install_hint: t.install_hint,
    }
}

fn map_pack_to_dto(p: meerai_studio::StudioPackSpec) -> StudioTemplateDto {
    StudioTemplateDto {
        id: p.id,
        name: p.name,
        tagline: p.tagline,
        description: p.description,
        studio_kind: p.studio_kind.as_str().to_string(),
        modules: p
            .modules
            .into_iter()
            .map(|m| m.as_str().to_string())
            .collect(),
        target_runtime: p.target_runtime,
        category: match p.category {
            StudioTemplateCategory::Flagship => "flagship",
            StudioTemplateCategory::Extended => "extended",
            StudioTemplateCategory::Hybrid => "hybrid",
        }
        .to_string(),
        asset_roots: p.asset_roots,
        source: p.source.as_str().to_string(),
        icon_key: p.icon_key,
        starter_options: p
            .starter_options
            .into_iter()
            .map(|o| StudioStarterOptionDto {
                id: o.id,
                label: o.label,
                summary: o.summary,
                tags: o.tags,
                requirements: o
                    .requirements
                    .into_iter()
                    .map(|r| meerai_protocol::studio::StudioStarterRequirementDto {
                        toolchain_id: r.toolchain_id,
                        label: r.label,
                        tier: r.tier.as_str().to_string(),
                        install_source: r.install_source.as_str().to_string(),
                        purpose: r.purpose,
                        install_hint: r.install_hint,
                    })
                    .collect(),
            })
            .collect(),
        starter_prompts: p
            .starter_prompts
            .into_iter()
            .map(|sp| StudioStarterPromptDto {
                icon: sp.icon,
                title: sp.title,
                prompt: sp.prompt,
            })
            .collect(),
        workbench_panels: p
            .workbench_panels
            .into_iter()
            .map(|wp| StudioWorkbenchPanelDto {
                id: wp.id,
                label: wp.label,
                section: wp.section,
                module_id: wp.module_id,
                viewport_kind: wp.viewport_kind,
                inspect_endpoint: wp.inspect_endpoint,
                asset_kinds: wp.asset_kinds,
                disclaimer: wp.disclaimer,
            })
            .collect(),
    }
}

fn map_live_preview_status(
    status: meerai_studio::StudioLivePreviewStatus,
) -> meerai_protocol::studio::StudioLivePreviewStatusDto {
    meerai_protocol::studio::StudioLivePreviewStatusDto {
        running: status.running,
        url: status.url,
        dir: status.dir,
        available_dirs: status.available_dirs,
        build_command: status.build_command,
        started_at_ms: status.started_at_ms,
    }
}

fn map_project(project: StudioProject) -> StudioProjectDto {
    StudioProjectDto {
        id: project.id,
        root_path: project.root_path,
        name: project.name,
        studio_kind: project.studio_kind.as_str().to_string(),
        modules: project
            .modules
            .into_iter()
            .map(|m| m.as_str().to_string())
            .collect(),
        target_runtime: project.target_runtime,
        manifest_sha256: project.manifest_sha256,
        retention_days_info: project.log_retention_days_info,
        last_indexed_at_ms: project.last_indexed_at_ms,
        created_at_ms: project.created_at_ms,
        updated_at_ms: project.updated_at_ms,
    }
}

fn parse_modules(raw_list: &[String]) -> Result<Vec<StudioModule>, String> {
    raw_list
        .iter()
        .map(|item| StudioModule::parse(item).map_err(|err| err.to_string()))
        .collect()
}

fn migration_item_kind_str(kind: StudioMigrationItemKind) -> &'static str {
    match kind {
        StudioMigrationItemKind::ManifestVersion => "manifest_version",
        StudioMigrationItemKind::TemplateVersion => "template_version",
        StudioMigrationItemKind::IssueKeyPrefix => "issue_key_prefix",
        StudioMigrationItemKind::MissingDirs => "missing_dirs",
        StudioMigrationItemKind::AgentsDoc => "agents_doc",
        StudioMigrationItemKind::WorkersGuide => "workers_guide",
        StudioMigrationItemKind::ProjectStructureDoc => "project_structure_doc",
        StudioMigrationItemKind::PackageName => "package_name",
        StudioMigrationItemKind::TsConfig => "ts_config",
        StudioMigrationItemKind::ViteConfig => "vite_config",
        StudioMigrationItemKind::ThreeJsStarter => "three_js_starter",
        StudioMigrationItemKind::VfxSchemaUpgrade => "vfx_schema_upgrade",
    }
}

fn map_migration_report(report: StudioMigrationReport) -> StudioMigrationReportDto {
    StudioMigrationReportDto {
        project_id: report.project_id,
        from_version: report.from_version,
        to_version: report.to_version,
        target_runtime: report.target_runtime,
        from_template_version: report.from_template_version,
        to_template_version: report.to_template_version,
        up_to_date: report.up_to_date,
        dry_run: report.dry_run,
        checkpoint_id: report.checkpoint_id,
        commit_sha: report.commit_sha,
        items: report
            .items
            .into_iter()
            .map(|item| StudioMigrationItemDto {
                kind: migration_item_kind_str(item.kind).to_string(),
                action: match item.action {
                    StudioMigrationAction::AutoApply => StudioMigrationActionDto::AutoApply,
                    StudioMigrationAction::LlmMergeRequired => {
                        StudioMigrationActionDto::LlmMergeRequired
                    }
                },
                rel_path: item.rel_path,
                summary: item.summary,
                guidance: item.guidance,
                applied: item.applied,
            })
            .collect(),
        active_builtin_skills: report.active_builtin_skills,
    }
}

fn map_manifest(doc: meerai_studio::StudioManifestDocument) -> StudioManifestResponse {
    StudioManifestResponse {
        project_id: doc.project_id,
        rel_path: doc.rel_path,
        content: doc.content,
        sha256: doc.sha256,
        studio_kind: doc.manifest.studio_kind.as_str().to_string(),
        modules: doc
            .manifest
            .modules
            .into_iter()
            .map(|m| m.as_str().to_string())
            .collect(),
        target_runtime: doc.manifest.target_runtime,
        default_provider: doc.manifest.default_provider,
        default_model: doc.manifest.default_model,
        default_effort: doc.manifest.default_effort,
    }
}

fn map_chat_state(chat: meerai_studio::StudioChatState) -> StudioChatStateResponse {
    StudioChatStateResponse {
        project_id: chat.project_id,
        thread_id: chat.thread_id,
        session_id: chat.session_id,
        role_id: chat.role_id,
        role_label: chat.role_label,
        provider: chat.provider,
        model: chat.model,
        effort: chat.effort,
        temperature: chat.temperature,
        acp_preset: chat.acp_preset,
        approval_mode: chat.approval_mode,
        status: chat.status,
        active_tool: chat.active_tool,
        streaming_text: chat.streaming_text,
        streaming_reasoning: chat.streaming_reasoning,
        entries: chat
            .entries
            .into_iter()
            .map(|e| StudioChatEntryDto {
                id: e.id,
                kind: e.kind,
                role: e.role,
                text: e.text,
                reasoning: e.reasoning,
                tool_name: e.tool_name,
                args: e.args,
                output: e.output,
                edit_diff: e
                    .edit_diff
                    .into_iter()
                    .map(mapper::map_unified_line)
                    .collect(),
                status: e.status,
                agent: e.agent,
                name: e.name,
                steps_used: e.steps_used,
                max_steps: e.max_steps,
                active_tool: e.active_tool,
                est_cost_usd: e.est_cost_usd,
                child_session_id: e.child_session_id,
                at_ms: e.at_ms,
            })
            .collect(),
        pending_approvals: chat
            .pending_approvals
            .into_iter()
            .map(|a| StudioChatApprovalDto {
                request_id: a.request_id,
                tool_name: a.tool_name,
                summary: a.summary,
                effect: a.effect,
            })
            .collect(),
        pending_questions: chat
            .pending_questions
            .into_iter()
            .map(|q| StudioChatQuestionDto {
                request_id: q.request_id,
                questions: map_question_prompt_dtos(q.questions),
            })
            .collect(),
        error: chat.error,
    }
}

fn map_question_prompt_dtos(
    prompts: Vec<meerai_studio::StudioChatQuestionPrompt>,
) -> Vec<StudioChatQuestionPromptDto> {
    prompts
        .into_iter()
        .map(|p| StudioChatQuestionPromptDto {
            header: p.header,
            question: p.question,
            options: p
                .options
                .into_iter()
                .map(|o| StudioChatQuestionOptionDto {
                    label: o.label,
                    description: o.description,
                })
                .collect(),
            multi_select: p.multi_select,
        })
        .collect()
}

fn map_binary_status(s: meerai_studio::StudioBinaryStatus) -> StudioBinaryStatusDto {
    let source = match s.source {
        meerai_studio::StudioBinarySource::Project => "project",
        meerai_studio::StudioBinarySource::StudioCache => "studio_cache",
        meerai_studio::StudioBinarySource::System => "system",
        meerai_studio::StudioBinarySource::None => "none",
    }
    .to_string();
    StudioBinaryStatusDto {
        id: s.id,
        label: s.label,
        description: s.description,
        replaces: s.replaces,
        executable: s.executable,
        preferred_rel_path: s.preferred_rel_path,
        source,
        resolved_path: s.resolved_path,
        project_bin_path: s.project_bin_path,
        cache_bin_path: s.cache_bin_path,
        recommended_hosts: s.recommended_hosts,
        installable: s.installable,
    }
}

fn map_permission_request(r: meerai_store::StudioPermissionRequest) -> StudioPermissionRequestDto {
    StudioPermissionRequestDto {
        id: r.id,
        project_id: r.project_id,
        thread_id: r.thread_id,
        role_id: r.role_id,
        kind: r.kind.as_str().to_string(),
        target: r.target,
        reason: r.reason,
        status: r.status.as_str().to_string(),
        decision_note: r.decision_note,
        created_at_ms: r.created_at_ms,
        updated_at_ms: r.updated_at_ms,
    }
}

fn map_thread(t: meerai_store::StudioThread) -> StudioThreadDto {
    StudioThreadDto {
        id: t.id,
        project_id: t.project_id,
        kind: t.kind.as_str().to_string(),
        role_id: t.role_id,
        change_request_id: t.change_request_id,
        session_id: t.session_id,
        title: t.title,
        status: t.status.as_str().to_string(),
        worktree_path: t.worktree_path,
        created_at_ms: t.created_at_ms,
        updated_at_ms: t.updated_at_ms,
    }
}

fn map_worker(worker: StudioWorkerView) -> StudioWorkerDto {
    StudioWorkerDto {
        project_id: worker.project_id,
        role_id: worker.role_id,
        label: worker.label,
        discipline_group: worker.discipline_group,
        summary: worker.summary,
        provider: worker.provider,
        model: worker.model,
        effort: worker.effort,
        acp_preset: worker.acp_preset,
        mcp_servers: worker.mcp_servers,
        tool_profile: worker.tool_profile.as_str().to_string(),
        approval_mode: worker.approval_mode.as_str().to_string(),
        max_cost_usd: worker.max_cost_usd,
        spent_usd: worker.spent_usd,
        updated_at_ms: worker.updated_at_ms,
    }
}

fn map_job(
    job: StudioGenerationJob,
    activity: Option<meerai_studio::StudioJobActivity>,
) -> StudioJobDto {
    StudioJobDto {
        id: job.id,
        project_id: job.project_id,
        job_kind: job.job_kind.as_str().to_string(),
        worker_role: job.worker_role,
        mcp_server: job.mcp_server,
        mcp_tool: job.mcp_tool,
        status: job.status.as_str().to_string(),
        prompt_text: job.prompt_text,
        params_json: job.params_json,
        seed: job.seed,
        source_asset_id: job.source_asset_id,
        output_asset_id: job.output_asset_id,
        cost_usd: job.cost_usd,
        error_message: job.error_message,
        created_at_ms: job.created_at_ms,
        completed_at_ms: job.completed_at_ms,
        activity: activity.map(|a| StudioJobActivityDto {
            phase: a.phase,
            label: a.label,
            detail: a.detail,
            step: a.step,
            phase_started_at_ms: a.phase_started_at_ms,
            last_provider_event_at_ms: a.last_provider_event_at_ms,
            llm_retries: a.llm_retries,
        }),
    }
}

fn handle_get_asset_file(
    state: &Arc<AppState>,
    mount: &Arc<StudioMount>,
    project_id: &str,
    asset_id: &str,
) -> Response<RespBody> {
    if !state.has_operator_auth() {
        let mut resp = json_error(
            StatusCode::FORBIDDEN,
            ApiErrorCode::Forbidden,
            "studio asset file streaming requires operator authentication",
        );
        resp.headers_mut().insert(
            http::header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'"),
        );
        return resp;
    }
    let safe = match mount.engine.resolve_safe_asset_file(project_id, asset_id) {
        Ok(safe) => safe,
        Err(err) => {
            let mut resp = studio_err_response(err);
            resp.headers_mut().insert(
                http::header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("default-src 'none'"),
            );
            return resp;
        }
    };
    let bytes = match std::fs::read(&safe.path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let mut resp = internal_error("failed to read asset file");
            resp.headers_mut().insert(
                http::header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("default-src 'none'"),
            );
            return resp;
        }
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(http::header::CONTENT_TYPE, safe.content_type)
        .header(http::header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(http::header::CACHE_CONTROL, "private, no-store")
        .header(http::header::CONTENT_SECURITY_POLICY, "default-src 'none'")
        .body(Full::new(Bytes::from(bytes)).boxed())
        .unwrap_or_else(|_| internal_error("failed to build asset file response"))
}

fn map_snapshot(s: StudioSnapshotRecord) -> StudioSnapshotDto {
    StudioSnapshotDto {
        id: s.id,
        project_id: s.project_id,
        asset_id: s.asset_id,
        source_kind: s.source_kind.as_str().to_string(),
        source_ref: s.source_ref,
        image_rel_path: s.image_rel_path,
        width_px: s.width_px,
        height_px: s.height_px,
        content_sha256: s.content_sha256,
        created_at_ms: s.created_at_ms,
    }
}

fn map_playtest(r: StudioPlaytestRun) -> StudioPlaytestRunDto {
    StudioPlaytestRunDto {
        id: r.id,
        project_id: r.project_id,
        command_display: r.command_display,
        state: r.state.as_str().to_string(),
        exit_code: r.exit_code,
        started_at_ms: r.started_at_ms,
        ended_at_ms: r.ended_at_ms,
        non_sandboxed_disclosure: PLAYTEST_NON_SANDBOXED_DISCLOSURE.to_string(),
    }
}

fn decode_hex_bytes(hex: &str) -> Result<Vec<u8>, ()> {
    let trimmed = hex.trim();
    if !trimmed.len().is_multiple_of(2) {
        return Err(());
    }
    (0..trimmed.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&trimmed[i..i + 2], 16).map_err(|_| ()))
        .collect()
}

fn map_eval_run(run: StudioEvalRun) -> StudioEvalRunDto {
    StudioEvalRunDto {
        id: run.id,
        project_id: run.project_id,
        suite_asset_id: run.suite_asset_id,
        git_ref: run.git_ref,
        models: run.models,
        status: run.status.as_str().to_string(),
        summary_json: run.summary_json,
        total_cost_usd: run.total_cost_usd,
        started_at_ms: run.started_at_ms,
        completed_at_ms: run.completed_at_ms,
    }
}

fn map_asset(asset: StudioAssetRecord) -> StudioAssetDto {
    StudioAssetDto {
        id: asset.id,
        project_id: asset.project_id,
        rel_path: asset.rel_path,
        kind: asset.kind.as_str().to_string(),
        content_sha256: asset.content_sha256,
        size_bytes: asset.size_bytes,
        metadata_json: asset.metadata_json,
        diagnostics_json: asset.diagnostics_json,
        thumbnail_rel_path: asset.thumbnail_rel_path,
        parse_state: asset.parse_state.as_str().to_string(),
        updated_at_ms: asset.updated_at_ms,
    }
}

fn map_edge(edge: StudioAssetEdge) -> StudioAssetEdgeDto {
    StudioAssetEdgeDto {
        project_id: edge.project_id,
        from_asset_id: edge.from_asset_id,
        to_rel_path: edge.to_rel_path,
        to_asset_id: edge.to_asset_id,
        relation: edge.relation.as_str().to_string(),
    }
}

fn map_project_link(link: StudioProjectLink) -> StudioProjectLinkDto {
    StudioProjectLinkDto {
        project_id: link.project_id,
        linked_project_id: link.linked_project_id,
        alias: link.alias,
        allowed_roots: link.allowed_roots,
        pinned_sha256: link.pinned_sha256,
        read_only: link.read_only,
        created_at_ms: link.created_at_ms,
    }
}

fn map_review(r: StudioReview) -> StudioReviewDto {
    StudioReviewDto {
        id: r.id,
        project_id: r.project_id,
        asset_id: r.asset_id,
        snapshot_id: r.snapshot_id,
        title: r.title,
        status: r.status.as_str().to_string(),
        severity: r.severity.as_str().to_string(),
        anchor_kind: r.anchor_kind.as_str().to_string(),
        anchor_json: r.anchor_json,
        session_id: r.session_id,
        created_at_ms: r.created_at_ms,
        updated_at_ms: r.updated_at_ms,
    }
}

fn map_review_comment(c: StudioReviewComment) -> StudioReviewCommentDto {
    StudioReviewCommentDto {
        id: c.id,
        review_id: c.review_id,
        author_kind: c.author_kind.as_str().to_string(),
        body: c.body,
        created_at_ms: c.created_at_ms,
    }
}

fn studio_err_response(err: StudioError) -> Response<RespBody> {
    let (status, code) = match &err {
        StudioError::NotFound(_) => (StatusCode::NOT_FOUND, ApiErrorCode::NotFound),
        StudioError::InvalidInput(_) => (StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest),
        StudioError::Forbidden(_) => (StatusCode::FORBIDDEN, ApiErrorCode::Forbidden),
        StudioError::AlreadyExists(_)
        | StudioError::Conflict(_)
        | StudioError::ApprovalRequired(_) => (StatusCode::CONFLICT, ApiErrorCode::ConflictStale),
        StudioError::BudgetExceeded(_) => (StatusCode::PAYMENT_REQUIRED, ApiErrorCode::BadRequest),
        StudioError::Upstream(_) => (StatusCode::BAD_GATEWAY, ApiErrorCode::Internal),
        StudioError::Io(_) | StudioError::Internal(_) => {
            eprintln!("studio API error: {err}");
            (StatusCode::INTERNAL_SERVER_ERROR, ApiErrorCode::Internal)
        }
    };
    let message = match &err {
        StudioError::Io(_) | StudioError::Internal(_) => "studio internal error".to_string(),
        other => other.to_string(),
    };
    json_error(status, code, &message)
}

fn extract_project_cr_subtask_suffix<'a>(
    path: &'a str,
    suffix: &str,
) -> Option<(&'a str, &'a str, &'a str)> {
    let rest = path.strip_prefix("/api/studio/projects/")?;
    let trimmed = if suffix.is_empty() {
        rest
    } else {
        rest.strip_suffix(suffix)?
    };
    let (project_id, after_cr) = trimmed.split_once("/change-requests/")?;
    let (cr_id, subtask_id) = after_cr.split_once("/subtasks/")?;
    if project_id.is_empty()
        || cr_id.is_empty()
        || subtask_id.is_empty()
        || project_id.contains('/')
        || cr_id.contains('/')
        || subtask_id.contains('/')
    {
        None
    } else {
        Some((project_id, cr_id, subtask_id))
    }
}

fn extract_project_pair<'a>(path: &'a str, mid: &str, suffix: &str) -> Option<(&'a str, &'a str)> {
    let rest = path.strip_prefix("/api/studio/projects/")?;
    let trimmed = if suffix.is_empty() {
        rest
    } else {
        rest.strip_suffix(suffix)?
    };
    let (project_id, item_id) = trimmed.split_once(mid)?;
    if project_id.is_empty()
        || item_id.is_empty()
        || project_id.contains('/')
        || item_id.contains('/')
    {
        None
    } else {
        Some((project_id, item_id))
    }
}

fn extract_segment<'a>(path: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(prefix)?;
    let id = rest.strip_suffix(suffix)?;
    if id.is_empty() || id.contains('/') {
        None
    } else {
        Some(id)
    }
}

fn extract_single_id<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    let id = path.strip_prefix(prefix)?;
    if id.is_empty() || id.contains('/') {
        None
    } else {
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use meerai_common::secrets::{Credential, MemorySecretStore};
    use meerai_host::OpenedSession;
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;
    use meerai_studio::{StudioEngine, StudioEngineConfig};

    #[derive(Default)]
    struct TestDefaults {
        provider: Option<String>,
        model: Option<String>,
        effort: Option<meerai_common::settings::EffortLevel>,
        temperature: Option<f32>,
    }

    struct TestOpener {
        creds: Mutex<Vec<(String, Credential)>>,
        defaults: Mutex<TestDefaults>,
    }

    impl TestOpener {
        fn new(initial: Vec<(String, Credential)>) -> Self {
            Self {
                creds: Mutex::new(initial),
                defaults: Mutex::new(TestDefaults::default()),
            }
        }
    }

    #[async_trait]
    impl SessionOpener for TestOpener {
        async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(
            &self,
            _id: &SessionId,
            _turn: &TurnId,
        ) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
            Ok(false)
        }
        async fn list_vault_provider_credentials(
            &self,
        ) -> anyhow::Result<Vec<(String, Credential)>> {
            Ok(self.creds.lock().unwrap().clone())
        }
        async fn import_provider_credentials(
            &self,
            entries: Vec<(String, Credential)>,
        ) -> anyhow::Result<(usize, usize)> {
            let mut guard = self.creds.lock().unwrap();
            let mut copied = 0usize;
            let mut skipped = 0usize;
            for (k, v) in entries {
                if guard.iter().any(|(ek, _)| ek == &k) {
                    skipped += 1;
                } else {
                    guard.push((k, v));
                    copied += 1;
                }
            }
            Ok((copied, skipped))
        }
        async fn providers_snapshot(&self) -> anyhow::Result<meerai_host::HostProvidersSnapshot> {
            let guard = self.defaults.lock().unwrap();
            Ok(meerai_host::HostProvidersSnapshot {
                default_provider: guard.provider.clone(),
                default_model: guard.model.clone(),
                default_effort: guard.effort,
                default_temperature: guard.temperature,
                ..Default::default()
            })
        }
        async fn select_model(
            &self,
            provider_id: &str,
            model_id: &str,
        ) -> anyhow::Result<meerai_host::ResolvedModelSelection> {
            let mut guard = self.defaults.lock().unwrap();
            guard.provider = Some(provider_id.to_string());
            guard.model = Some(model_id.to_string());
            Ok(meerai_host::ResolvedModelSelection {
                provider: provider_id.to_string(),
                display_model: model_id.to_string(),
                command_model: format!("{provider_id}/{model_id}"),
                context_window_tokens: None,
                effort_levels: None,
            })
        }
        async fn set_default_sampling(
            &self,
            update: meerai_host::HostDefaultSamplingUpdate,
        ) -> anyhow::Result<()> {
            let mut guard = self.defaults.lock().unwrap();
            match update.effort {
                meerai_host::SamplingFieldPatch::Set(effort) => guard.effort = Some(effort),
                meerai_host::SamplingFieldPatch::Clear => guard.effort = None,
                meerai_host::SamplingFieldPatch::Unchanged => {}
            }
            match update.temperature {
                meerai_host::SamplingFieldPatch::Set(temp) => guard.temperature = Some(temp),
                meerai_host::SamplingFieldPatch::Clear => guard.temperature = None,
                meerai_host::SamplingFieldPatch::Unchanged => {}
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn studio_routes_serve_health_templates_projects_manifest_lock_and_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(":memory:").unwrap();
        let agent_opener: Arc<dyn SessionOpener> = Arc::new(TestOpener::new(vec![(
            "openai".to_string(),
            Credential::ApiKey("sk-agent".to_string()),
        )]));
        let studio_opener: Arc<dyn SessionOpener> = Arc::new(TestOpener::new(Vec::new()));
        let studio_registry = SessionRegistry::new();
        let engine = StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::clone(&studio_opener),
            Arc::clone(&studio_registry),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();

        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.studio = Some(StudioMountConfig {
            engine: engine.clone(),
            opener: studio_opener,
            registry: studio_registry,
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let client = reqwest::Client::new();

        let health: HealthResponse = client
            .get(format!("{base}/api/health"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(health.studio_enabled);
        assert!(!health.hub_enabled);

        let templates: StudioTemplatesResponse = client
            .get(format!("{base}/api/studio/templates"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(templates.templates.len() >= 10);

        let origin = format!("http://{}", server.addr);
        let create_resp = client
            .post(format!("{base}/api/studio/projects"))
            .header("Origin", &origin)
            .json(&CreateStudioProjectRequest {
                name: "Demo".to_string(),
                root_path: tmp.path().join("demo").to_string_lossy().to_string(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec!["game".to_string(), "audio".to_string()]),
                target_runtime: None,
                scaffold: true,
                git_user_name: Some("Studio Tester".to_string()),
                git_user_email: Some("tester@example.com".to_string()),
            })
            .send()
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::CREATED);
        let project: StudioProjectDto = create_resp.json().await.unwrap();
        assert_eq!(project.modules, vec!["game", "audio"]);
        let git_defaults_resp = client
            .get(format!("{base}/api/studio/git/defaults"))
            .send()
            .await
            .unwrap();
        assert_eq!(git_defaults_resp.status(), StatusCode::OK);
        let _: StudioGitDefaultsResponse = git_defaults_resp.json().await.unwrap();

        let stale = client
            .put(format!(
                "{base}/api/studio/projects/{}/manifest",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioManifestRequest {
                content: r#"{"project_name":"Demo","studio_kind":"game","modules":["game"]}"#
                    .to_string(),
                base_sha256: Some("stale".to_string()),
            })
            .send()
            .await
            .unwrap();
        assert_eq!(stale.status(), StatusCode::CONFLICT);

        let copied: CopyStudioProvidersResponse = client
            .post(format!("{base}/api/studio/providers/copy-from-agent"))
            .header("Origin", &origin)
            .json(&serde_json::json!({}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(copied.copied, 1);

        let catalog: StudioMcpCatalogResponse = client
            .get(format!("{base}/api/studio/mcp/catalog"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(catalog.presets.len(), 41);
        assert!(catalog.presets.iter().all(|p| !p.enabled));

        let workers: StudioWorkersResponse = client
            .get(format!("{base}/api/studio/projects/{}/workers", project.id))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(workers.workers.iter().any(|w| w.role_id == "artist-2d"));

        let plain_dir = tmp.path().join("plain-open-dir");
        std::fs::create_dir_all(plain_dir.join("notes")).unwrap();
        std::fs::write(plain_dir.join("notes/todo.md"), "ship it\n").unwrap();
        let needs_setup: OpenStudioProjectResponse = client
            .post(format!("{base}/api/studio/projects/open"))
            .header("Origin", &origin)
            .json(&OpenStudioProjectRequest {
                root_path: plain_dir.to_string_lossy().to_string(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(needs_setup.status, OpenStudioProjectStatus::NeedsSetup);
        assert_eq!(needs_setup.suggested_name, "plain-open-dir");
        assert!(!needs_setup.has_manifest);

        let files_res: StudioProjectFilesResponse = client
            .get(format!("{base}/api/studio/projects/{}/files", project.id))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(files_res.project_id, project.id);
        let const_file: StudioFileReadResponse = client
            .get(format!(
                "{base}/api/studio/projects/{}/files/read?path=CONSTITUTION.md",
                project.id
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!const_file.content.is_empty());
        assert!(const_file.sha256.is_some());

        let created_res = client
            .put(format!(
                "{base}/api/studio/projects/{}/files/write",
                project.id
            ))
            .header("Origin", &origin)
            .json(&StudioFileWriteRequest {
                rel_path: "assets/design/palette.tokens.json".to_string(),
                content: r##"{"color":{"bg":{"$type":"color","$value":"#111114"}}}"##.to_string(),
                base_sha256: None,
                create_if_missing: true,
                repo: None,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(created_res.status(), StatusCode::OK);
        let created_file: StudioFileReadResponse = created_res.json().await.unwrap();
        assert_eq!(created_file.rel_path, "assets/design/palette.tokens.json");
        assert!(created_file.sha256.is_some());

        let updated_res = client
            .put(format!(
                "{base}/api/studio/projects/{}/files/write",
                project.id
            ))
            .header("Origin", &origin)
            .json(&StudioFileWriteRequest {
                rel_path: "assets/design/palette.tokens.json".to_string(),
                content: r##"{"color":{"bg":{"$type":"color","$value":"#060608"}}}"##.to_string(),
                base_sha256: created_file.sha256.clone(),
                create_if_missing: false,
                repo: None,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(updated_res.status(), StatusCode::OK);

        let conflict_res = client
            .put(format!(
                "{base}/api/studio/projects/{}/files/write",
                project.id
            ))
            .header("Origin", &origin)
            .json(&StudioFileWriteRequest {
                rel_path: "assets/design/palette.tokens.json".to_string(),
                content: "{}".to_string(),
                base_sha256: created_file.sha256,
                create_if_missing: false,
                repo: None,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(conflict_res.status(), StatusCode::CONFLICT);

        let forbidden_res = client
            .put(format!(
                "{base}/api/studio/projects/{}/files/write",
                project.id
            ))
            .header("Origin", &origin)
            .json(&StudioFileWriteRequest {
                rel_path: ".env".to_string(),
                content: "SECRET=1".to_string(),
                base_sha256: None,
                create_if_missing: true,
                repo: None,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(forbidden_res.status(), StatusCode::FORBIDDEN);

        let update_worker = client
            .put(format!(
                "{base}/api/studio/projects/{}/workers/artist-2d",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioWorkerRequest {
                provider: Some("openai".to_string()),
                model: Some("gpt-5".to_string()),
                effort: None,
                acp_preset: None,
                mcp_servers: vec!["image-gen".to_string()],
                tool_profile: "creative".to_string(),
                approval_mode: "ask".to_string(),
                max_cost_usd: Some(0.10),
            })
            .send()
            .await
            .unwrap();
        assert_eq!(update_worker.status(), StatusCode::OK);

        let acp_update = client
            .put(format!(
                "{base}/api/studio/projects/{}/workers/artist-2d",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioWorkerRequest {
                provider: None,
                model: None,
                effort: None,
                acp_preset: Some("claude".to_string()),
                mcp_servers: vec!["image-gen".to_string()],
                tool_profile: "creative".to_string(),
                approval_mode: "auto".to_string(),
                max_cost_usd: Some(0.10),
            })
            .send()
            .await
            .unwrap();
        assert_eq!(acp_update.status(), StatusCode::OK);
        let acp_worker: StudioWorkerDto = acp_update.json().await.unwrap();
        assert_eq!(acp_worker.acp_preset.as_deref(), Some("claude"));

        let listed_workers: StudioWorkersResponse = client
            .get(format!("{base}/api/studio/projects/{}/workers", project.id))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(listed_workers.acp_presets, vec!["agy", "claude", "codex"]);
        assert_eq!(
            listed_workers
                .workers
                .iter()
                .find(|w| w.role_id == "artist-2d")
                .and_then(|w| w.acp_preset.as_deref()),
            Some("claude")
        );

        let reject_director = client
            .put(format!(
                "{base}/api/studio/projects/{}/workers/director",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioWorkerRequest {
                provider: None,
                model: None,
                effort: None,
                acp_preset: Some("agy".to_string()),
                mcp_servers: Vec::new(),
                tool_profile: "full".to_string(),
                approval_mode: "auto".to_string(),
                max_cost_usd: None,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(reject_director.status(), StatusCode::BAD_REQUEST);

        let reject_readonly = client
            .put(format!(
                "{base}/api/studio/projects/{}/workers/artist-2d",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioWorkerRequest {
                provider: None,
                model: None,
                effort: None,
                acp_preset: Some("agy".to_string()),
                mcp_servers: Vec::new(),
                tool_profile: "readonly".to_string(),
                approval_mode: "auto".to_string(),
                max_cost_usd: None,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(reject_readonly.status(), StatusCode::BAD_REQUEST);

        let reject_plan = client
            .put(format!(
                "{base}/api/studio/projects/{}/workers/artist-2d",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioWorkerRequest {
                provider: None,
                model: None,
                effort: None,
                acp_preset: Some("agy".to_string()),
                mcp_servers: Vec::new(),
                tool_profile: "creative".to_string(),
                approval_mode: "plan".to_string(),
                max_cost_usd: None,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(reject_plan.status(), StatusCode::BAD_REQUEST);

        let _ = client
            .put(format!(
                "{base}/api/studio/projects/{}/workers/artist-2d",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioWorkerRequest {
                provider: Some("openai".to_string()),
                model: Some("gpt-5".to_string()),
                effort: None,
                acp_preset: None,
                mcp_servers: vec!["image-gen".to_string()],
                tool_profile: "creative".to_string(),
                approval_mode: "ask".to_string(),
                max_cost_usd: Some(0.10),
            })
            .send()
            .await
            .unwrap();

        let proj_defaults_res: StudioManifestResponse = client
            .put(format!(
                "{base}/api/studio/projects/{}/defaults",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioProjectDefaultsRequest {
                default_provider: Some("openai".to_string()),
                default_model: Some("gpt-5".to_string()),
                default_effort: Some("high".to_string()),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            proj_defaults_res.default_provider.as_deref(),
            Some("openai")
        );
        assert_eq!(proj_defaults_res.default_model.as_deref(), Some("gpt-5"));
        assert_eq!(proj_defaults_res.default_effort.as_deref(), Some("high"));

        let bad_temp_res = client
            .put(format!("{base}/api/studio/defaults/model"))
            .header("Origin", &origin)
            .json(&serde_json::json!({
                "provider": "openai",
                "model": "gpt-5",
                "temperature": 2.5
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_temp_res.status(), StatusCode::BAD_REQUEST);

        let set_default_res: meerai_protocol::ProvidersResponse = client
            .put(format!("{base}/api/studio/defaults/model"))
            .header("Origin", &origin)
            .json(&serde_json::json!({
                "provider": "openai",
                "model": "gpt-5",
                "effort": "high",
                "temperature": 0.7
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(set_default_res.default_provider.as_deref(), Some("openai"));
        assert_eq!(set_default_res.default_model.as_deref(), Some("gpt-5"));
        assert_eq!(
            set_default_res.default_effort,
            Some(meerai_protocol::EffortDto::High)
        );
        assert_eq!(set_default_res.default_temperature, Some(0.7));

        let clear_default_res: meerai_protocol::ProvidersResponse = client
            .put(format!("{base}/api/studio/defaults/model"))
            .header("Origin", &origin)
            .json(&serde_json::json!({
                "provider": "openai",
                "model": "gpt-5",
                "clearEffort": true,
                "clearTemperature": true
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(clear_default_res.default_effort, None);
        assert_eq!(clear_default_res.default_temperature, None);

        let chat_res: StudioChatStateResponse = client
            .get(format!("{base}/api/studio/projects/{}/chat", project.id))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(chat_res.role_id, "director");
        assert_eq!(chat_res.provider, "openai");
        assert_eq!(chat_res.model, "gpt-5");
        assert_eq!(chat_res.status, "idle");

        let _ = client
            .put(format!(
                "{base}/api/studio/projects/{}/workers/tech-artist-3d",
                project.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioWorkerRequest {
                provider: None,
                model: None,
                effort: None,
                acp_preset: None,
                mcp_servers: vec!["blender".to_string()],
                tool_profile: "creative".to_string(),
                approval_mode: "ask".to_string(),
                max_cost_usd: None,
            })
            .send()
            .await
            .unwrap();

        let editor_blocked = client
            .post(format!(
                "{base}/api/studio/projects/{}/workers/tech-artist-3d/dispatch",
                project.id
            ))
            .header("Origin", &origin)
            .json(&DispatchStudioWorkerRequest {
                job_kind: "convert".to_string(),
                mcp_server: Some("blender".to_string()),
                mcp_tool: Some("exec".to_string()),
                prompt_text: "cleanup".to_string(),
                seed: None,
                source_rel_path: None,
                output_rel_path: None,
                estimated_cost_usd: Some(0.0),
                approved_by_operator: false,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(editor_blocked.status(), StatusCode::CONFLICT);

        let budget_blocked = client
            .post(format!(
                "{base}/api/studio/projects/{}/workers/artist-2d/dispatch",
                project.id
            ))
            .header("Origin", &origin)
            .json(&DispatchStudioWorkerRequest {
                job_kind: "generate".to_string(),
                mcp_server: Some("image-gen".to_string()),
                mcp_tool: Some("gen".to_string()),
                prompt_text: "expensive".to_string(),
                seed: None,
                source_rel_path: None,
                output_rel_path: None,
                estimated_cost_usd: Some(5.0),
                approved_by_operator: false,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(budget_blocked.status(), StatusCode::PAYMENT_REQUIRED);

        let del = client
            .delete(format!("{base}/api/studio/projects/{}", project.id))
            .header("Origin", &origin)
            .send()
            .await
            .unwrap();
        assert_eq!(del.status(), StatusCode::OK);
        assert!(tmp.path().join("demo/studio.jsonc").is_file());

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn asset_file_streaming_fails_closed_without_auth_and_blocks_escapes() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("game_sec");
        std::fs::create_dir_all(proj_dir.join("assets/sprites")).unwrap();
        let outside = tmp.path().join("outside.png");
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&16u32.to_be_bytes());
        png.extend_from_slice(&16u32.to_be_bytes());
        png.push(8);
        png.push(6);
        std::fs::write(&outside, &png).unwrap();
        std::fs::write(proj_dir.join("assets/sprites/hero.png"), &png).unwrap();
        std::fs::write(proj_dir.join(".env"), "TOKEN=secret").unwrap();

        let agent_opener: Arc<dyn SessionOpener> = Arc::new(TestOpener::new(Vec::new()));
        let studio_opener: Arc<dyn SessionOpener> = Arc::new(TestOpener::new(Vec::new()));
        let studio_registry = SessionRegistry::new();
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::clone(&studio_opener),
            Arc::clone(&studio_registry),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let project = engine
            .create_project(CreateStudioProjectInput {
                name: "Sec".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let _ = engine.reindex_project(&project.id).unwrap();
        let assets = engine.list_assets(&project.id, None).unwrap();
        let hero = assets
            .iter()
            .find(|a| a.rel_path == "assets/sprites/hero.png")
            .unwrap()
            .clone();

        let mut cfg_none =
            ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg_none.studio = Some(StudioMountConfig {
            engine: engine.clone(),
            opener: Arc::clone(&studio_opener),
            registry: Arc::clone(&studio_registry),
        });
        let server_none = start_server(cfg_none, Arc::clone(&agent_opener), SessionRegistry::new())
            .await
            .unwrap();
        let client = reqwest::Client::new();
        let unauth_file = client
            .get(format!(
                "http://{}/api/studio/projects/{}/assets/{}/file",
                server_none.addr, project.id, hero.id
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth_file.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            unauth_file
                .headers()
                .get("content-security-policy")
                .and_then(|v| v.to_str().ok()),
            Some("default-src 'none'; frame-ancestors 'none'")
        );
        server_none.shutdown().await.unwrap();

        let token = "test-studio-token-123456";
        let auth = ServeAuth::from_parts(
            Some("operator".to_string()),
            Some(crate::ServeSecret::validate(token).unwrap()),
        );
        let mut cfg_auth = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), auth);
        cfg_auth.studio = Some(StudioMountConfig {
            engine: engine.clone(),
            opener: Arc::clone(&studio_opener),
            registry: Arc::clone(&studio_registry),
        });
        let server_auth = start_server(cfg_auth, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let ok_file = client
            .get(format!(
                "http://{}/api/studio/projects/{}/assets/{}/file",
                server_auth.addr, project.id, hero.id
            ))
            .basic_auth("operator", Some(token))
            .send()
            .await
            .unwrap();
        assert_eq!(ok_file.status(), StatusCode::OK);
        assert_eq!(
            ok_file
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        assert_eq!(
            ok_file
                .headers()
                .get("x-content-type-options")
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            ok_file
                .headers()
                .get("cache-control")
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
        assert_eq!(
            ok_file
                .headers()
                .get("content-security-policy")
                .and_then(|v| v.to_str().ok()),
            Some("default-src 'none'; frame-ancestors 'none'")
        );

        #[cfg(unix)]
        {
            std::fs::remove_file(proj_dir.join("assets/sprites/hero.png")).unwrap();
            std::os::unix::fs::symlink(&outside, proj_dir.join("assets/sprites/hero.png")).unwrap();
            let sym_resp = client
                .get(format!(
                    "http://{}/api/studio/projects/{}/assets/{}/file",
                    server_auth.addr, project.id, hero.id
                ))
                .basic_auth("operator", Some(token))
                .send()
                .await
                .unwrap();
            assert_eq!(sym_resp.status(), StatusCode::FORBIDDEN);
            assert_eq!(
                sym_resp
                    .headers()
                    .get("content-security-policy")
                    .and_then(|v| v.to_str().ok()),
                Some("default-src 'none'; frame-ancestors 'none'")
            );
        }

        let atlas_resp = client
            .post(format!(
                "http://{}/api/studio/projects/{}/atlas/pack",
                server_auth.addr, project.id
            ))
            .header("Origin", format!("http://{}", server_auth.addr))
            .basic_auth("operator", Some(token))
            .json(&PackAtlasRequest {
                atlas_name: "chars".to_string(),
                sprites: vec![meerai_protocol::studio::PackAtlasSpriteDto {
                    id: "hero".to_string(),
                    width: 16,
                    height: 16,
                }],
                max_size: 128,
                power_of_two: true,
                padding: 2,
                extrude: 1,
                max_atlas_pages: 2,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(atlas_resp.status(), StatusCode::OK);
        let packed: PackAtlasResponse = atlas_resp.json().await.unwrap();
        assert_eq!(packed.pages.len(), 1);

        server_auth.shutdown().await.unwrap();
    }
}
