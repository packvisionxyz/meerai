use meerai_protocol::studio::{
    AddStudioReviewCommentRequest, AiSdkCodegenRequest, AiSdkCodegenResponse, ArenaDiffLineDto,
    ArenaModelOutputDto, AtlasPageDto, AtlasPlacementDto, AudioBounceRequest, AudioBounceResponse,
    AudioWaveformResponse, AuditDesignRequest, AuditDesignResponse, CodegenFileDto,
    CodegenPreviewRequest, CodegenPreviewResponse, ComputedRectDto, ConvertSubtitlesRequest,
    ConvertSubtitlesResponse, CopyStudioProvidersResponse, CreateStudioProjectLinkRequest,
    CreateStudioProjectRequest, CreateStudioReviewRequest, DesignAuditIssueDto,
    DispatchStudioWorkerRequest, DotLottieStepRequest, DotLottieStepResponse,
    ExportDesignCodeRequest, ExportDesignCodeResponse, ExportDesignTokensRequest,
    ExportDesignTokensResponse, InspectOtelTraceResponse, LayoutScreenRequest,
    LayoutScreenResponse, McpLabProbeRequest, McpLabProbeResponse, McpLabToolBudgetDto,
    MotionReframeRequest, MotionReframeResponse, OtelSpanDto, PackAtlasRequest, PackAtlasResponse,
    PhysicsBodyStateDto, PhysicsSimulateRequest, PhysicsSimulateResponse, PixelDiffBoxDto,
    ReframedElementDto, RunEvalSuiteRequest, RunPromptArenaRequest, RunPromptArenaResponse,
    SliceSpritesheetRequest, SliceSpritesheetResponse, SnapshotDiffRequest, SnapshotDiffResponse,
    SpineEvalRequest, SpineEvalResponse, SpriteSliceRectDto, StartPlaytestRequest,
    StopPlaytestRequest, StoreStudioMcpCredentialsRequest, StudioAssetDto, StudioAssetEdgeDto,
    StudioAssetsResponse, StudioConstitutionResponse, StudioDocumentResponse, StudioEvalRunDto,
    StudioEvalRunsResponse, StudioGraphResponse, StudioIndexSummaryDto, StudioJobDto,
    StudioJobsResponse, StudioManifestResponse, StudioMcpAuthStatusDto, StudioMcpCatalogResponse,
    StudioMcpOAuthCompleteRequest, StudioMcpOAuthStartDto, StudioMcpPresetDto,
    StudioMcpProjectRequest, StudioPlaytestRunDto, StudioProjectDto, StudioProjectLinkDto,
    StudioProjectLinksResponse, StudioProjectsResponse, StudioReviewCommentDto,
    StudioReviewCommentsResponse, StudioReviewDto, StudioReviewsResponse, StudioSnapshotDto,
    StudioSseEvent, StudioTemplateDto, StudioTemplatesResponse, StudioWorkerDto,
    StudioWorkersResponse, TimelineOtioRequest, TimelineOtioResponse, TimelineRenderPlanRequest,
    TimelineRenderPlanResponse, TranscriptCutRequest, TranscriptCutResponse,
    TurntableCaptureRequest, TurntableCaptureResponse, UpdateStudioConstitutionRequest,
    UpdateStudioDocumentRequest, UpdateStudioManifestRequest, UpdateStudioMcpConfigRequest,
    UpdateStudioModulesRequest, UpdateStudioReviewStatusRequest, UpdateStudioWorkerRequest,
    UploadSnapshotRequest, ValidateA2aCardRequest, ValidateA2aCardResponse,
};
use meerai_store::{
    StudioAnchorKind, StudioApprovalMode, StudioAssetEdge, StudioAssetKind, StudioAssetRecord,
    StudioAuthorKind, StudioEvalRun, StudioGenerationJob, StudioJobKind, StudioKind, StudioModule,
    StudioPlaytestRun, StudioProject, StudioProjectLink, StudioReview, StudioReviewComment,
    StudioReviewSeverity, StudioReviewStatus, StudioSnapshotRecord, StudioSnapshotSource,
    StudioToolProfile,
};
use meerai_studio::{
    AiSdkTarget, ArenaModelTarget, ArenaRunInput, AtlasPackRequest, AtlasSpriteInput,
    CreateStudioProjectInput, DesignCodegenTarget, DiffLineKind, DispatchWorkerInput, EvalRunInput,
    McpLabProbeInput, McpToolSpec, PLAYTEST_NON_SANDBOXED_DISCLOSURE, Scene3dNode, Scene3dSpec,
    StudioError, StudioEvent, StudioTemplateCategory, StudioWorkerView, UpdateStudioMcpConfigInput,
    UpdateStudioWorkerInput, WcagTarget,
};
use tokio::sync::{broadcast, mpsc, watch};

use super::*;

pub(super) async fn dispatch_studio_api(
    state: &Arc<AppState>,
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    method: &Method,
    path: &str,
) -> Response<RespBody> {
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
            let templates = mount
                .engine
                .list_templates()
                .into_iter()
                .map(|t| StudioTemplateDto {
                    id: t.id,
                    name: t.name,
                    tagline: t.tagline,
                    description: t.description,
                    studio_kind: t.studio_kind.as_str().to_string(),
                    modules: t
                        .modules
                        .into_iter()
                        .map(|m| m.as_str().to_string())
                        .collect(),
                    target_runtime: t.target_runtime,
                    category: match t.category {
                        StudioTemplateCategory::Flagship => "flagship",
                        StudioTemplateCategory::Extended => "extended",
                        StudioTemplateCategory::Hybrid => "hybrid",
                    }
                    .to_string(),
                    asset_roots: t.asset_roots,
                })
                .collect();
            json_response(StatusCode::OK, &StudioTemplatesResponse { templates })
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
        "/api/studio/providers" => providers::handle_get_providers_with(&mount.opener).await,
        "/api/studio/mcp/catalog" => {
            let project_id = query.get("projectId").map(String::as_str);
            match mount.engine.list_mcp_catalog(project_id).await {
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
        _ => {
            if let Some((project_id, run_id)) = extract_project_pair(path, "/ai-dev/evals/", "") {
                return match mount.engine.get_eval_run(project_id, run_id) {
                    Ok(run) => json_response(StatusCode::OK, &map_eval_run(run)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/ai-dev/evals") {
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
            if let Some((project_id, asset_id)) = extract_project_pair(path, "/ai-dev/traces/", "")
            {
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
                            jobs: jobs.into_iter().map(map_job).collect(),
                        },
                    ),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(id) = extract_segment(path, "/api/studio/projects/", "/manifest") {
                return match mount.engine.read_manifest(id) {
                    Ok(doc) => json_response(
                        StatusCode::OK,
                        &StudioManifestResponse {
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
            match mount.engine.create_project(CreateStudioProjectInput {
                name: body.name,
                root_path: PathBuf::from(body.root_path),
                template_id: body.template_id,
                studio_kind,
                modules,
                target_runtime: body.target_runtime,
                scaffold: body.scaffold,
            }) {
                Ok(project) => json_response(StatusCode::CREATED, &map_project(project)),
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
        "/api/studio/providers/custom" => {
            providers::handle_save_custom_provider_with(&mount.opener, &mount.registry, req).await
        }
        "/api/studio/providers/reset-vault" => {
            super::drain_body(req.into_body()).await;
            providers::handle_reset_vault_with(&mount.opener, &mount.registry).await
        }
        _ => {
            if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/probe") {
                return providers::handle_probe_provider_models_with(
                    &mount.opener,
                    &mount.registry,
                    provider_id,
                )
                .await;
            }
            if let Some(provider_id) =
                extract_segment(path, "/api/studio/providers/", "/oauth/chatgpt/start")
            {
                super::drain_body(req.into_body()).await;
                return providers::handle_chatgpt_start_with(
                    state,
                    &mount.opener,
                    &mount.registry,
                    provider_id,
                )
                .await;
            }
            if let Some((provider_id, attempt_id)) = extract_oauth_attempt(path, "/paste") {
                return providers::handle_chatgpt_paste(state, provider_id, attempt_id, req).await;
            }
            if let Some((provider_id, attempt_id)) = extract_oauth_attempt(path, "/cancel") {
                super::drain_body(req.into_body()).await;
                return providers::handle_chatgpt_cancel(state, provider_id, attempt_id);
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/ai-dev/arena/run")
            {
                let body: RunPromptArenaRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.run_prompt_arena(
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
                ) {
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
                extract_segment(path, "/api/studio/projects/", "/ai-dev/evals/run")
            {
                let body: RunEvalSuiteRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.run_eval_suite(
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
                ) {
                    Ok(run) => json_response(StatusCode::CREATED, &map_eval_run(run)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) =
                extract_segment(path, "/api/studio/projects/", "/ai-dev/a2a/validate")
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
                extract_segment(path, "/api/studio/projects/", "/ai-dev/mcp-lab/probe")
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
                extract_segment(path, "/api/studio/projects/", "/ai-dev/codegen/preview")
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
                return match mount.engine.bounce_daw_project(
                    project_id,
                    body.asset_id.as_deref(),
                    body.raw_daw.as_deref(),
                    body.output_rel_path.as_deref(),
                ) {
                    Ok(out) => json_response(
                        StatusCode::OK,
                        &AudioBounceResponse {
                            wav_size_bytes: out.wav_size_bytes,
                            sha256: out.sha256,
                            written_rel_path: out.written_rel_path,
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
                return match mount.engine.check_ffmpeg_render_plan(
                    project_id,
                    &body.raw_timeline,
                    &body.output_format,
                ) {
                    Ok(plan) => json_response(
                        StatusCode::OK,
                        &TimelineRenderPlanResponse {
                            ffmpeg_available: plan.ffmpeg_available,
                            output_format: plan.output_format,
                            notice: plan.notice,
                            command_args: plan.command_args,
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
                                })
                                .collect(),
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
                return match mount.engine.stop_playtest_run(project_id, &body.run_id) {
                    Ok(run) => json_response(StatusCode::OK, &map_playtest(run)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some(project_id) = extract_segment(path, "/api/studio/projects/", "/reindex") {
                super::drain_body(req.into_body()).await;
                return match mount.engine.reindex_project(project_id) {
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
                    Ok(job) => json_response(StatusCode::CREATED, &map_job(job)),
                    Err(err) => studio_err_response(err),
                };
            }
            if let Some((project_id, job_id)) = extract_project_pair(path, "/jobs/", "/cancel") {
                super::drain_body(req.into_body()).await;
                return match mount.engine.cancel_job(project_id, job_id) {
                    Ok(job) => json_response(StatusCode::OK, &map_job(job)),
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
                        .store_mcp_bearer(&body.project_id, server, token)
                        .await
                } else {
                    mount
                        .engine
                        .store_mcp_env(&body.project_id, server, body.env)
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
                let body: StudioMcpProjectRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.start_mcp_oauth(&body.project_id, server).await {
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
                    .complete_mcp_oauth(&body.project_id, server, &body.callback_input)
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
                let body: StudioMcpProjectRequest = match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
                return match mount.engine.test_mcp_server(&body.project_id, server).await {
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
                mcp_servers: body.mcp_servers,
                tool_profile,
                approval_mode,
                max_cost_usd: body.max_cost_usd,
            },
        ) {
            Ok(worker) => json_response(StatusCode::OK, &map_worker(worker)),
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
            Ok(doc) => json_response(
                StatusCode::OK,
                &StudioManifestResponse {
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
                },
            ),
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
    if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/key") {
        return providers::handle_set_api_key_with(
            &mount.opener,
            &mount.registry,
            provider_id,
            req,
        )
        .await;
    }
    if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/base-url") {
        return providers::handle_set_base_url_with(
            &mount.opener,
            &mount.registry,
            provider_id,
            req,
        )
        .await;
    }
    if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/context-window") {
        return providers::handle_set_model_context_window_with(
            &mount.opener,
            &mount.registry,
            provider_id,
            req,
        )
        .await;
    }
    not_found()
}

async fn dispatch_delete(
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    if let Some(server) = extract_segment(path, "/api/studio/mcp/", "/credentials") {
        let query = parse_query_params(req.uri().query());
        let Some(project_id) = query.get("projectId").map(String::as_str) else {
            return json_error(
                StatusCode::BAD_REQUEST,
                ApiErrorCode::BadRequest,
                "missing projectId query parameter",
            );
        };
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
    if let Some(provider_id) = extract_segment(path, "/api/studio/providers/", "/key") {
        return providers::handle_remove_credential_with(
            &mount.opener,
            &mount.registry,
            provider_id,
        )
        .await;
    }
    if let Some(provider_id) = extract_single_id(path, "/api/studio/providers/")
        && !matches!(provider_id, "custom" | "copy-from-agent" | "reset-vault")
    {
        return providers::handle_delete_custom_provider_with(
            &mount.opener,
            &mount.registry,
            provider_id,
        )
        .await;
    }
    not_found()
}

async fn dispatch_patch(
    mount: &Arc<StudioMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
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
    let mut stop_rx: watch::Receiver<bool> = state.shutdown_rx.clone();
    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, Infallible>>(SSE_CHANNEL_CAPACITY);
    let mut seq = 0u64;

    tokio::spawn(async move {
        let mut keepalive = tokio::time::interval(SSE_KEEPALIVE_INTERVAL);
        keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = stop_rx.changed() => break,
                _ = keepalive.tick() => {
                    if tx.send(Ok(Frame::data(Bytes::from_static(b": keepalive\n\n")))).await.is_err() {
                        break;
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

fn map_worker(worker: StudioWorkerView) -> StudioWorkerDto {
    StudioWorkerDto {
        project_id: worker.project_id,
        role_id: worker.role_id,
        label: worker.label,
        discipline_group: worker.discipline_group,
        provider: worker.provider,
        model: worker.model,
        effort: worker.effort,
        mcp_servers: worker.mcp_servers,
        tool_profile: worker.tool_profile.as_str().to_string(),
        approval_mode: worker.approval_mode.as_str().to_string(),
        max_cost_usd: worker.max_cost_usd,
        spent_usd: worker.spent_usd,
        updated_at_ms: worker.updated_at_ms,
    }
}

fn map_job(job: StudioGenerationJob) -> StudioJobDto {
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
    if trimmed.len() % 2 != 0 {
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
        StudioError::Io(_) | StudioError::Internal(_) => {
            (StatusCode::INTERNAL_SERVER_ERROR, ApiErrorCode::Internal)
        }
    };
    let message = match &err {
        StudioError::Io(_) | StudioError::Internal(_) => "studio internal error".to_string(),
        other => other.to_string(),
    };
    json_error(status, code, &message)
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

fn extract_oauth_attempt<'a>(path: &'a str, suffix: &str) -> Option<(&'a str, &'a str)> {
    let rest = path.strip_prefix("/api/studio/providers/")?;
    let trimmed = rest.strip_suffix(suffix)?;
    let (provider_id, attempt_id) = trimmed.split_once("/oauth/chatgpt/")?;
    if provider_id.is_empty()
        || attempt_id.is_empty()
        || provider_id.contains('/')
        || attempt_id.contains('/')
    {
        None
    } else {
        Some((provider_id, attempt_id))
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

    struct TestOpener {
        creds: Mutex<Vec<(String, Credential)>>,
    }

    impl TestOpener {
        fn new(initial: Vec<(String, Credential)>) -> Self {
            Self {
                creds: Mutex::new(initial),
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
            engine,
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
            })
            .send()
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::CREATED);
        let project: StudioProjectDto = create_resp.json().await.unwrap();
        assert_eq!(project.modules, vec!["game", "audio"]);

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
        assert_eq!(catalog.presets.len(), 29);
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
                mcp_servers: vec!["image-gen".to_string()],
                tool_profile: "creative".to_string(),
                approval_mode: "ask".to_string(),
                max_cost_usd: Some(0.10),
            })
            .send()
            .await
            .unwrap();
        assert_eq!(update_worker.status(), StatusCode::OK);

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
        assert!(tmp.path().join("demo/.meerai/studio.jsonc").is_file());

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

    #[tokio::test]
    async fn ai_dev_routes_serve_arena_evals_traces_a2a_mcp_lab_and_codegen() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("ai_http");
        std::fs::create_dir_all(proj_dir.join("assets/ai")).unwrap();
        std::fs::write(
            proj_dir.join("assets/ai/trace.otel.json"),
            r#"{"trace_id":"t1","spans":[{"trace_id":"t1","span_id":"s1","name":"chat","start_time_ms":10,"end_time_ms":160,"attributes":{"gen_ai.request.model":"gpt-5","gen_ai.usage.input_tokens":"50","gen_ai.usage.output_tokens":"20"}}]}"#,
        )
        .unwrap();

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
                name: "AI HTTP".to_string(),
                root_path: proj_dir,
                template_id: "ai_dev".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let _ = engine.reindex_project(&project.id).unwrap();
        let trace_asset = engine
            .list_assets(&project.id, None)
            .unwrap()
            .into_iter()
            .find(|a| a.rel_path.ends_with("trace.otel.json"))
            .unwrap();

        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.studio = Some(StudioMountConfig {
            engine,
            opener: studio_opener,
            registry: studio_registry,
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();

        let arena: RunPromptArenaResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/ai-dev/arena/run",
                project.id
            ))
            .header("Origin", &origin)
            .json(&RunPromptArenaRequest {
                asset_id: None,
                raw_prompt_yaml: Some(
                    "id: p1\nuser: 'Hi {{name}}'\nvariables: [{ name: name, required: true }]\n"
                        .to_string(),
                ),
                variables: [("name".to_string(), "Ada".to_string())]
                    .into_iter()
                    .collect(),
                models: vec![
                    meerai_protocol::studio::ArenaModelTargetDto {
                        provider: "openai".to_string(),
                        model: "gpt-5".to_string(),
                        estimated_cost_usd: 0.05,
                        mock_output: Some("hello".to_string()),
                    },
                    meerai_protocol::studio::ArenaModelTargetDto {
                        provider: "anthropic".to_string(),
                        model: "claude".to_string(),
                        estimated_cost_usd: 0.05,
                        mock_output: Some("hi".to_string()),
                    },
                    meerai_protocol::studio::ArenaModelTargetDto {
                        provider: "google".to_string(),
                        model: "gemini".to_string(),
                        estimated_cost_usd: 0.05,
                        mock_output: Some("hey".to_string()),
                    },
                ],
                max_eval_cost_usd: Some(0.11),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(arena.budget_stopped);
        assert_eq!(arena.outputs.len(), 2);

        let eval_run: StudioEvalRunDto = client
            .post(format!("{base}/api/studio/projects/{}/ai-dev/evals/run", project.id))
            .header("Origin", &origin)
            .json(&RunEvalSuiteRequest {
                suite_asset_id: None,
                raw_suite: Some(r#"{"id":"suite","tests":[{"id":"t1","prompt":"ok","assertions":[{"type":"contains","value":"ok"}]}]}"#.to_string()),
                git_ref: Some("HEAD".to_string()),
                models: vec![meerai_protocol::studio::ArenaModelTargetDto {
                    provider: "openai".to_string(),
                    model: "gpt-5".to_string(),
                    estimated_cost_usd: 0.01,
                    mock_output: Some("ok".to_string()),
                }],
                max_eval_cost_usd: Some(1.0),
                mock_outputs: std::collections::BTreeMap::new(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(eval_run.status, "completed");

        let trace: InspectOtelTraceResponse = client
            .get(format!(
                "{base}/api/studio/projects/{}/ai-dev/traces/{}",
                project.id, trace_asset.id
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(trace.total_duration_ms, 150);

        let a2a: ValidateA2aCardResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/ai-dev/a2a/validate",
                project.id
            ))
            .header("Origin", &origin)
            .json(&ValidateA2aCardRequest {
                asset_id: None,
                raw_card: Some(
                    r#"{"name":"A","url":"https://example.com","version":"1","skills":[]}"#
                        .to_string(),
                ),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(a2a.valid);

        let mcp: McpLabProbeResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/ai-dev/mcp-lab/probe",
                project.id
            ))
            .header("Origin", &origin)
            .json(&McpLabProbeRequest {
                asset_id: None,
                server: Some("s".to_string()),
                token_budget: Some(100),
                tools: vec![meerai_protocol::studio::McpLabToolInputDto {
                    name: "t".to_string(),
                    description: "short".to_string(),
                    schema_json: "{}".to_string(),
                }],
                app_payload: Some("<script>alert(1)</script><b>hi</b>".to_string()),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(mcp.within_budget);
        assert_eq!(mcp.sanitized_app_payload.as_deref(), Some("<b>hi</b>"));

        let sdk: AiSdkCodegenResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/ai-dev/codegen/preview",
                project.id
            ))
            .header("Origin", &origin)
            .json(&AiSdkCodegenRequest {
                target: "python".to_string(),
                asset_id: None,
                raw_prompt_yaml: Some(
                    "id: greet\nuser: 'Hi {{n}}'\nvariables: [{ name: n, required: true }]\n"
                        .to_string(),
                ),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(sdk.code.contains("GENERATED BY MEERAI STUDIO"));

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn design_and_screen_routes_export_audit_and_resize_zero_html() {
        let tmp = tempfile::tempdir().unwrap();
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
                name: "Design HTTP".to_string(),
                root_path: tmp.path().join("design_http"),
                template_id: "design".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.studio = Some(StudioMountConfig {
            engine,
            opener: studio_opener,
            registry: studio_registry,
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();

        let tokens_raw =
            r##"{"color":{"$type":"color","bg":{"$value":"#101418"},"fg":{"$value":"#FFFFFF"}}}"##;
        let tok: ExportDesignTokensResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/design/tokens/export",
                project.id
            ))
            .header("Origin", &origin)
            .json(&ExportDesignTokensRequest {
                target: "tailwind_react".to_string(),
                asset_id: None,
                raw_tokens: Some(tokens_raw.to_string()),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(tok.code.contains("@theme"));

        let audit: AuditDesignResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/design/audit",
                project.id
            ))
            .header("Origin", &origin)
            .json(&AuditDesignRequest {
                wcag_target: "aa".to_string(),
                design_asset_id: None,
                raw_design: Some(r#"{"id":"d1","artboards":[{"id":"b1","name":"B","width":390,"height":800,"background":"{color.bg}","root":{"id":"btn","kind":"button","width":32,"height":32,"interactive":true,"foreground":"{color.fg}"}}]}"#.to_string()),
                tokens_asset_id: None,
                raw_tokens: Some(tokens_raw.to_string()),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!audit.passed);
        assert!(audit.issues.iter().any(|i| i.rule == "touch_target"));

        let screen: LayoutScreenResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/screen/layout",
                project.id
            ))
            .header("Origin", &origin)
            .json(&LayoutScreenRequest {
                asset_id: None,
                raw_screen: Some(r#"{"id":"hud","widgets":[{"id":"hp","kind":"label","text":"HP {hp}","x":10,"y":10,"width":200,"height":40}]}"#.to_string()),
                viewport_width: 1280.0,
                viewport_height: 800.0,
                mock_vars: [("hp".to_string(), "75".to_string())].into_iter().collect(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(screen.widgets[0].label, "HP 75");
        assert!(!screen.threejs_canvas_ui_code.contains("<div"));

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn audio_routes_analyze_wav_bounce_daw_and_apply_transcript_cut() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("audio_http");
        std::fs::create_dir_all(proj_dir.join("assets/audio")).unwrap();
        let wav = meerai_studio::encode_wav_pcm16(&meerai_studio::WavBuffer {
            sample_rate: 16000,
            channels: 1,
            samples: vec![0.25f32; 1600],
        });
        std::fs::write(proj_dir.join("assets/audio/vo.wav"), &wav).unwrap();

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
                name: "Audio HTTP".to_string(),
                root_path: proj_dir,
                template_id: "audio".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let _ = engine.reindex_project(&project.id).unwrap();
        let vo = engine
            .list_assets(&project.id, None)
            .unwrap()
            .into_iter()
            .find(|a| a.rel_path.ends_with("vo.wav"))
            .unwrap();

        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.studio = Some(StudioMountConfig {
            engine,
            opener: studio_opener,
            registry: studio_registry,
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();

        let wave: AudioWaveformResponse = client
            .get(format!(
                "{base}/api/studio/projects/{}/audio/{}/waveform",
                project.id, vo.id
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(wave.sample_rate, 16000);
        assert!(!wave.waveform_peaks.is_empty());

        let daw_raw = r#"{"id":"d1","sample_rate":16000,"duration_ms":100,"tracks":[{"id":"t1","name":"T1","dsp_nodes":[{"type":"sine_synth","freq_hz":440.0,"amplitude":0.4}],"clips":[{"id":"c1","asset_rel_path":"assets/audio/vo.wav","start_ms":0,"duration_ms":100}]}]}"#;
        let bounce: AudioBounceResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/audio/bounce",
                project.id
            ))
            .header("Origin", &origin)
            .json(&AudioBounceRequest {
                asset_id: None,
                raw_daw: Some(daw_raw.to_string()),
                output_rel_path: None,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(bounce.wav_size_bytes > 44);

        let cut: TranscriptCutResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/audio/transcript-cut",
                project.id
            ))
            .header("Origin", &origin)
            .json(&TranscriptCutRequest {
                asset_id: None,
                raw_daw: Some(daw_raw.to_string()),
                track_id: "t1".to_string(),
                clip_id: "c1".to_string(),
                cut_start_ms: 10,
                cut_end_ms: 30,
                crossfade_ms: 5,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(cut.updated_daw_json.contains("ripple_cuts"));

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn video_and_motion_routes_serve_otio_ffmpeg_plan_captions_reframe_and_dotlottie() {
        let tmp = tempfile::tempdir().unwrap();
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
                name: "Video HTTP".to_string(),
                root_path: tmp.path().join("video_http"),
                template_id: "video".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Video, StudioModule::Motion]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.studio = Some(StudioMountConfig {
            engine,
            opener: studio_opener,
            registry: studio_registry,
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();

        let tl = r#"{"id":"t1","fps":30,"duration_ms":2000,"tracks":[]}"#;
        let otio: TimelineOtioResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/timeline/otio",
                project.id
            ))
            .header("Origin", &origin)
            .json(&TimelineOtioRequest {
                asset_id: None,
                raw_timeline: Some(tl.to_string()),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(otio.otio_json.contains("Timeline.1"));

        let plan: TimelineRenderPlanResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/timeline/render",
                project.id
            ))
            .header("Origin", &origin)
            .json(&TimelineRenderPlanRequest {
                raw_timeline: tl.to_string(),
                output_format: "mp4".to_string(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!plan.notice.is_empty());

        let vtt: ConvertSubtitlesResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/subtitles/convert",
                project.id
            ))
            .header("Origin", &origin)
            .json(&ConvertSubtitlesRequest {
                raw_srt: "1\n00:00:01,000 --> 00:00:02,000\nHi\n".to_string(),
                format: "vtt".to_string(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(vtt.content.starts_with("WEBVTT"));

        let reframe: MotionReframeResponse = client
            .post(format!("{base}/api/studio/projects/{}/motion/reframe", project.id))
            .header("Origin", &origin)
            .json(&MotionReframeRequest {
                asset_id: None,
                raw_motion: Some(r#"{"id":"m1","width":1920,"height":1080,"layers":[{"id":"l1","label":"Title","x":1400,"y":100,"width":600,"height":100}]}"#.to_string()),
                aspect: "9:16".to_string(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(reframe.clipped_ids, vec!["l1"]);

        let step: DotLottieStepResponse = client
            .post(format!("{base}/api/studio/projects/{}/motion/dotlottie-step", project.id))
            .header("Origin", &origin)
            .json(&DotLottieStepRequest {
                raw_sm: r#"{"id":"sm","initial_state":"idle","transitions":[{"from":"idle","to":"play","event":"tap"}]}"#.to_string(),
                current_state: "idle".to_string(),
                event: "tap".to_string(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(step.next_state, "play");

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn phase8_game_routes_serve_turntable_physics_spine_codegen_and_playtest() {
        let tmp = tempfile::tempdir().unwrap();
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
                name: "Game P8".to_string(),
                root_path: tmp.path().join("game_p8_http"),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: Some("threejs_webgpu".to_string()),
                scaffold: true,
            })
            .unwrap();

        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.studio = Some(StudioMountConfig {
            engine,
            opener: studio_opener,
            registry: studio_registry,
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();

        let tt: TurntableCaptureResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/snapshots/turntable",
                project.id
            ))
            .header("Origin", &origin)
            .json(&TurntableCaptureRequest {
                asset_id: None,
                scene_id: "hero".to_string(),
                colorway: "cobalt".to_string(),
                width: 32,
                height: 32,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(tt.snapshots.len(), 6);

        let phys: PhysicsSimulateResponse = client
            .post(format!("{base}/api/studio/projects/{}/physics/simulate-step", project.id))
            .header("Origin", &origin)
            .json(&PhysicsSimulateRequest {
                raw_physics: r#"{"id":"w","ground_y":0.0,"bodies":[{"id":"b","position":[0,4,0],"collider":{"type":"box","half_extents":[0.5,0.5,0.5]}}]}"#.to_string(),
                ticks: 120,
                dt: 1.0 / 60.0,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(phys.bodies[0].resting);

        let spine: SpineEvalResponse = client
            .post(format!("{base}/api/studio/projects/{}/spine/evaluate", project.id))
            .header("Origin", &origin)
            .json(&SpineEvalRequest {
                raw_spine: r#"{"version":"4.2","bones":[{"name":"root"}],"path":[{"name":"p","bones":["root"]}],"physics":[{"name":"ph","bone":"root"}],"clipping":[{"name":"c"}]}"#.to_string(),
                animation: Some("idle".to_string()),
                time_s: 0.2,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(spine.license_notice.contains("Clean-room"));
        assert_eq!(spine.path_constraints_evaluated, 1);

        let cg: CodegenPreviewResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/codegen/apply",
                project.id
            ))
            .header("Origin", &origin)
            .json(&CodegenPreviewRequest {
                target_runtime: Some("threejs_webgpu".to_string()),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(cg.files.len(), 9);

        let unconfirmed = client
            .post(format!(
                "{base}/api/studio/projects/{}/playtest/start",
                project.id
            ))
            .header("Origin", &origin)
            .json(&StartPlaytestRequest {
                command_display: "pnpm dev".to_string(),
                operator_confirmed: false,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(unconfirmed.status(), StatusCode::CONFLICT);

        let started: StudioPlaytestRunDto = client
            .post(format!(
                "{base}/api/studio/projects/{}/playtest/start",
                project.id
            ))
            .header("Origin", &origin)
            .json(&StartPlaytestRequest {
                command_display: "pnpm dev".to_string(),
                operator_confirmed: true,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(started.non_sandboxed_disclosure.contains("NOT a sandbox"));

        let stopped: StudioPlaytestRunDto = client
            .post(format!(
                "{base}/api/studio/projects/{}/playtest/stop",
                project.id
            ))
            .header("Origin", &origin)
            .json(&StopPlaytestRequest { run_id: started.id })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(stopped.state, "exited");

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn studio_phase9_links_reviews_and_snapshot_diff_http_round_trip() {
        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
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
        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.studio = Some(StudioMountConfig {
            engine,
            opener: studio_opener,
            registry: studio_registry,
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();

        let proj_a: StudioProjectDto = client
            .post(format!("{base}/api/studio/projects"))
            .header("Origin", &origin)
            .json(&CreateStudioProjectRequest {
                name: "Game A".to_string(),
                root_path: dir_a.path().to_string_lossy().to_string(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let proj_b: StudioProjectDto = client
            .post(format!("{base}/api/studio/projects"))
            .header("Origin", &origin)
            .json(&CreateStudioProjectRequest {
                name: "Design B".to_string(),
                root_path: dir_b.path().to_string_lossy().to_string(),
                template_id: "design".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();

        let link: StudioProjectLinkDto = client
            .post(format!("{base}/api/studio/projects/{}/links", proj_a.id))
            .header("Origin", &origin)
            .json(&CreateStudioProjectLinkRequest {
                linked_project_id: proj_b.id.clone(),
                alias: "design_lib".to_string(),
                allowed_roots: vec!["assets".to_string()],
                pinned_sha256: None,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(link.read_only);

        let rev: StudioReviewDto = {
            let assets_dir = dir_a.path().join("assets/concepts");
            std::fs::create_dir_all(&assets_dir).unwrap();
            std::fs::write(assets_dir.join("hero.png"), b"\x89PNG\r\n\x1a\n").unwrap();
            let reindex = client
                .post(format!("{base}/api/studio/projects/{}/reindex", proj_a.id))
                .header("Origin", &origin)
                .json(&serde_json::json!({}))
                .send()
                .await
                .unwrap();
            assert_eq!(reindex.status(), StatusCode::OK);
            let listed: StudioAssetsResponse = client
                .get(format!("{base}/api/studio/projects/{}/assets", proj_a.id))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let asset_id = listed.assets[0].id.clone();

            client
                .post(format!("{base}/api/studio/projects/{}/reviews", proj_a.id))
                .header("Origin", &origin)
                .json(&CreateStudioReviewRequest {
                    asset_id,
                    snapshot_id: None,
                    title: "Adjust contrast".to_string(),
                    severity: "minor".to_string(),
                    anchor_kind: "design_node".to_string(),
                    anchor_json: r#"{"node":"cta"}"#.to_string(),
                })
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap()
        };
        assert_eq!(rev.status, "open");

        let updated: StudioReviewDto = client
            .patch(format!(
                "{base}/api/studio/projects/{}/reviews/{}",
                proj_a.id, rev.id
            ))
            .header("Origin", &origin)
            .json(&UpdateStudioReviewStatusRequest {
                status: "approved".to_string(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(updated.status, "approved");

        let comment: StudioReviewCommentDto = client
            .post(format!(
                "{base}/api/studio/projects/{}/reviews/{}/comments",
                proj_a.id, rev.id
            ))
            .header("Origin", &origin)
            .json(&AddStudioReviewCommentRequest {
                author_kind: "operator".to_string(),
                body: "Ship it.".to_string(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(comment.body, "Ship it.");

        let diff: SnapshotDiffResponse = client
            .post(format!(
                "{base}/api/studio/projects/{}/snapshots/diff",
                proj_a.id
            ))
            .header("Origin", &origin)
            .json(&SnapshotDiffRequest {
                width: 2,
                height: 2,
                baseline_rgba_hex: "00".repeat(16),
                candidate_rgba_hex: "ff".repeat(16),
                threshold: 10,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(diff.changed_pixels, 4);

        let del = client
            .delete(format!(
                "{base}/api/studio/projects/{}/links/design_lib",
                proj_a.id
            ))
            .header("Origin", &origin)
            .send()
            .await
            .unwrap();
        assert_eq!(del.status(), StatusCode::OK);

        server.shutdown().await.unwrap();
    }
}
