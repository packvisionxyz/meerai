pub mod ai_dev;
pub mod audio;
pub mod design;
pub mod engine;
pub mod error;
pub mod game;
pub mod indexer;
pub mod links;
pub mod mcp;
pub mod reviews;
pub mod scaffold;
pub mod toolset;
pub mod video;
pub mod workers;

pub use ai_dev::{
    AiSdkPreview, ArenaModelOutput, ArenaModelTarget, ArenaRunInput, ArenaRunResult, EvalRunInput,
    McpLabProbeInput, McpLabProbeResult, OtelTraceInspection,
};
pub use audio::StudioAudioBounceOutput;
pub use design::ScreenLayoutOutput;
pub use meerai_studio_core::ai_dev::{
    A2aValidationReport, AiSdkTarget, DiffLine, DiffLineKind, McpAppSanitizedPayload,
    McpBudgetAudit, McpToolBudgetEntry, McpToolSpec, OtelGenAiSpan, TraceFlamegraphSummary,
};
pub use meerai_studio_core::audio::{WavBuffer, encode_wav_pcm16};
pub use meerai_studio_core::design::{
    DesignAuditIssue, DesignAuditReport, DesignCodegenTarget, WcagTarget,
};
pub use meerai_studio_core::extended::{
    ComicBookDocument, CourseDocument, ExtendedValidationReport, PixelDiffBox, PixelDiffReport,
    compute_rgba8_pixel_diff, parse_comic_book, parse_course_doc, validate_comic_book,
    validate_course_doc,
};
pub use toolset::{StudioToolset, studio_lazy_toolset};

pub use engine::{
    CreateStudioProjectInput, StudioEngine, StudioEngineConfig, StudioEvent, StudioManifestDocument,
};
pub use error::StudioError;
pub use game::PLAYTEST_NON_SANDBOXED_DISCLOSURE;
pub use indexer::{
    SafeAssetFile, StudioDocumentData, StudioGraphData, StudioIndexSummary, is_sensitive_rel_path,
    resolve_safe_path,
};
pub use mcp::{StudioMcpCatalogEntry, UpdateStudioMcpConfigInput};
pub use meerai_studio_core::game::{SPINE_LICENSE_NOTICE, SpinePoseResult};
pub use meerai_studio_core::kernel::{
    STUDIO_CONSTITUTION_REL_PATH, STUDIO_MANIFEST_REL_PATH, StudioKindId, StudioManifest,
    StudioMcpAuthMode, StudioMcpCategory, StudioMcpKind, StudioMcpPreset, StudioMcpTransportKind,
    StudioModuleId, StudioTemplate, StudioTemplateCategory, StudioWorkerRoleSpec,
    built_in_mcp_presets, built_in_templates, built_in_worker_roles, find_mcp_preset,
    find_template, find_worker_role, is_editor_mcp, roles_for_modules,
};
pub use meerai_studio_core::sprite::{
    AtlasPackOutput, AtlasPackRequest, AtlasPage, AtlasPlacement, AtlasSpriteInput, SpriteSliceRect,
};
pub use meerai_studio_render::{Scene3dNode, Scene3dSpec};
pub use workers::{
    DispatchWorkerInput, StudioConstitutionDocument, StudioWorkerView, UpdateStudioWorkerInput,
};
