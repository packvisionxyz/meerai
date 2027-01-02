pub mod audio;
pub mod binaries;
pub mod board_store;
pub mod browser;
pub mod change_requests;
pub mod chat;
pub mod checkpoints;
pub mod commit;
mod completion;
pub mod design;
pub mod dev;
pub mod engine;
pub mod environment;
pub mod error;
pub mod game;
pub mod git_changes;
pub mod history;
mod ids;
pub mod indexer;
pub mod links;
pub mod mcp;
pub mod migrate;
pub mod packs;
pub mod permissions;
pub mod repos;
pub mod reviews;
pub mod scaffold;
pub mod skills;
pub mod sprite_png;
pub mod toolset;
mod verify_detect;
pub mod video;
pub mod visual_qa;
pub mod watcher;
pub mod workers;

pub use audio::StudioAudioBounceOutput;
pub use binaries::{
    STUDIO_PROJECT_BIN_REL_DIR, STUDIO_PROJECT_TMP_REL_DIR, StudioBinarySource, StudioBinarySpec,
    StudioBinaryStatus, curated_binary_specs, find_binary_spec, studio_cache_bin_dir,
    studio_project_bin_dir, studio_project_shell_path_env, studio_project_tmp_dir,
};
pub use board_store::{
    NewStudioCrSubtask, StudioAnchorKind, StudioAuthorKind, StudioBoardColumn, StudioChangeRequest,
    StudioChangeRequestPatch, StudioChangeRequestStatus, StudioCrReviewOutcome, StudioCrSubtask,
    StudioCrSubtaskPatch, StudioEpic, StudioEpicPatch, StudioEpicStatus, StudioExecutionMode,
    StudioInitiative, StudioInitiativePatch, StudioInitiativeStatus, StudioIssuePriority,
    StudioRequirementBlocker, StudioRequirementBlockerKind, StudioRequirementBlockerStatus,
    StudioReview, StudioReviewComment, StudioReviewSeverity, StudioReviewStatus,
    StudioReviewVerdict, StudioSubtaskKind, StudioSubtaskStatus, StudioTicketCommit,
    StudioTicketHistoryEntry, StudioTicketOrigin,
};
pub use browser::{
    StudioBrowserAction, StudioBrowserActionResult, StudioBrowserCapture, StudioBrowserDomMetrics,
    StudioBrowserFilmstripReport, StudioBrowserProbeOutput, StudioBrowserProbeReport,
    StudioBrowserProbeRequest, StudioBrowserSource, StudioBrowserStatus, StudioPointerButton,
    StudioShaderProbeOutput, StudioShaderProbeReport, StudioShaderProbeRequest,
    current_cft_platform, detect_browser_status, validate_loopback_probe_url,
};
pub use change_requests::{
    MAX_PARALLEL_CRS, StudioBulkScheduleOutcome, StudioCrDiff, StudioCrReconcileReport,
    StudioCrScheduleDecision, StudioCrScheduleMode, StudioCrScheduleOutcome,
};
pub use chat::{
    StudioChatApproval, StudioChatEntry, StudioChatQuestion, StudioChatQuestionOption,
    StudioChatQuestionPrompt, StudioChatState, StudioCompactReplaceResult, StudioNeedsReview,
    StudioNeedsReviewApproval, StudioNeedsReviewChangeRequest, StudioNeedsReviewQuestion,
};
pub use checkpoints::{
    CheckpointCreateRequest, CheckpointDiff, CheckpointDiffEntry, CheckpointDiffKind,
    CheckpointRestoreReport, CheckpointSummary,
};
pub use commit::{
    StudioCommitRule, StudioCommitType, format_semantic_commit, format_ticket_commit,
    validate_commit_message,
};
pub use completion::evaluate_change_request_acceptance_criteria;
pub use design::ScreenLayoutOutput;
pub use dev::{
    AiSdkPreview, ArenaModelOutput, ArenaModelTarget, ArenaRunInput, ArenaRunResult, EvalRunInput,
    McpLabProbeInput, McpLabProbeResult, OtelTraceInspection,
};
pub use meerai_studio_core::audio::{WavBuffer, encode_wav_pcm16};
pub use meerai_studio_core::design::{
    DesignAuditIssue, DesignAuditReport, DesignCodegenTarget, WcagTarget,
};
pub use meerai_studio_core::dev::{
    A2aValidationReport, AiSdkTarget, DiffLine, DiffLineKind, IdleGapBucket, IdleGapCause,
    McpAppSanitizedPayload, McpBudgetAudit, McpToolBudgetEntry, McpToolSpec, OtelCacheDiagnostics,
    OtelGenAiSpan, TraceFlamegraphSummary, analyze_otel_cache_and_errors,
};
pub use meerai_studio_core::extended::{
    ComicBookDocument, CourseDocument, ExtendedValidationReport, PixelDiffBox, PixelDiffReport,
    compute_rgba8_pixel_diff, parse_comic_book, parse_course_doc, validate_comic_book,
    validate_course_doc,
};
pub use toolset::{StudioToolset, studio_lazy_toolset};

pub use engine::{
    CreateStudioProjectInput, OpenStudioProjectOutcome, SaveStudioMediaProviderInput,
    StudioCrLogEntry, StudioCrLogPageView, StudioEngine, StudioEngineConfig, StudioEvent,
    StudioJobActivity, StudioLivePreviewStatus, StudioManifestDocument, StudioMediaModality,
    StudioMediaProvider, WeakStudioEngine,
};
pub use environment::{
    DetectedService, DockerDaemonStatus, EnvironmentPrereq, ServiceKind, StudioEnvironmentReport,
    StudioServiceLaunchSpec, StudioServiceRunStatus, ToolchainCategory, ToolchainStatus,
    classify_service_command,
};
pub use error::StudioError;
pub use game::PLAYTEST_NON_SANDBOXED_DISCLOSURE;
pub use git_changes::{
    DiffCell, DiffRow, DiffRowKind, FileChangeEntry, FileDiffView, StudioGitChangesReport,
    WorkspaceGitCommitReport,
};
pub use history::{
    MAX_HISTORY_READ_BYTES_API, MAX_HISTORY_READ_BYTES_WORKER, MAX_HISTORY_SUMMARY_BYTES,
    StudioHistoryDocument, StudioHistoryHitSource, StudioHistorySearchHit,
    history_summary_rel_path, is_history_rel_path, sanitize_history_issue_key,
};
pub use indexer::{
    SafeAssetFile, StudioDirListing, StudioDocumentData, StudioFileEntry, StudioGraphData,
    StudioIndexSummary, StudioTextFile, is_sensitive_rel_path, resolve_safe_path,
};
pub use mcp::{StudioMcpCatalogEntry, UpdateStudioMcpConfigInput};
pub use meerai_studio_core::aec;
pub use meerai_studio_core::eda;
pub use meerai_studio_core::game::{SPINE_LICENSE_NOTICE, SpinePoseResult};
pub use meerai_studio_core::hdl;
pub use meerai_studio_core::kernel::{
    AEC_PACK_DISCLAIMER, CURRENT_STUDIO_SCHEMA_VERSION, EDA_PACK_DISCLAIMER, HDL_PACK_DISCLAIMER,
    RejectedStudioPack, STUDIO_AGENTS_MD_REL_PATH, STUDIO_BOARD_RUNTIME_REL_PATH,
    STUDIO_CONSTITUTION_REL_PATH, STUDIO_HISTORY_DIR, STUDIO_MANIFEST_REL_PATH,
    STUDIO_PLAN_REL_PATH, STUDIO_PROMPTS_DIR, STUDIO_RENDERS_DIR, STUDIO_REVIEWS_REL_PATH,
    STUDIO_ROLES_DIR, StudioInstallSource, StudioKindId, StudioManifest, StudioManifestRepoSpec,
    StudioMcpAuthMode, StudioMcpCategory, StudioMcpKind, StudioMcpPreset, StudioMcpTransportKind,
    StudioModuleId, StudioPackRoleSpec, StudioPackSkillSpec, StudioPackSource, StudioPackSpec,
    StudioRepoDefaultAccess, StudioRequirementTier, StudioStarterOption, StudioStarterPromptSpec,
    StudioStarterRequirement, StudioTemplate, StudioTemplateCategory, StudioWorkbenchPanelSpec,
    StudioWorkerRoleSpec, built_in_mcp_presets, built_in_packs, built_in_templates,
    built_in_worker_roles, default_issue_key_prefix, extract_issue_key_prefix, find_built_in_pack,
    find_mcp_preset, find_template, find_worker_role, is_editor_mcp, roles_for_modules,
    screen_skill_security, starter_requirements, validate_project_name, validate_repo_alias,
};
pub use meerai_studio_core::qa::{
    CanvasHudRect, FlickerAnalysisReport, FlickerHotspot, FrameTimeHitch, FrameTimeReport,
    ImageCropRect, PixelHealthReport, SpatialAuditFinding, SpatialEntityBox, SpatialSceneReport,
    VisualCompareReport, VisualPopEvent, analyze_luma_frame_burst, analyze_rgba8_pixel_health,
    audit_spatial_scene, compare_rgba8_visual, compute_loop_seam_delta, crop_rgba8,
    draw_coordinate_grid_overlay_rgba8, grade_frame_times, render_contact_sheet_rgba8,
    render_onion_skin_rgba8, render_visual_diff_sheet_rgba8, rgba8_to_luma,
};
pub use meerai_studio_core::sprite::{
    AtlasPackOutput, AtlasPackRequest, AtlasPage, AtlasPlacement, AtlasSpriteInput,
    SpriteSliceRect, chroma_key_rgba8, trim_rgba8_padding,
};
pub use meerai_studio_render::{Scene3dNode, Scene3dSpec};
pub use migrate::{
    StudioMigrateOptions, StudioMigrationAction, StudioMigrationItem, StudioMigrationItemKind,
    StudioMigrationReport, StudioTemplateFileDetail, StudioTemplateFileStatus,
    StudioTemplateFileSummary, StudioTemplateInspection,
};
pub use repos::{
    BindStudioRepoInput, StudioCrossRepoTicketLink, StudioProjectRepoView, StudioRepoGraph,
    StudioRepoGraphEdge, StudioRepoGraphNode, StudioRepoImpactWarning, StudioRepoTicketCounts,
};
pub use scaffold::{
    StudioGitAuthor, detect_default_git_author, template_changelog_between, template_version_for,
};
pub use workers::{
    DispatchWorkerInput, StudioConstitutionDocument, StudioConstitutionProposal,
    StudioCustomRoleSpec, StudioProjectSkill, StudioRoleInstructions, StudioWorkerView,
    UpdateStudioWorkerInput, parse_custom_tool_effect, wrap_untrusted_data_source,
};
