pub mod jsonc;
pub mod limits;
pub mod manifest;
pub mod mcp_catalog;
pub mod packs;
pub mod security;
pub mod templates;
pub mod workers;

pub use jsonc::{check_json_depth, parse_jsonc, sha256_hex, strip_jsonc};
pub use limits::*;
pub use manifest::{
    CURRENT_STUDIO_SCHEMA_VERSION, KernelError, STUDIO_AGENTS_MD_REL_PATH,
    STUDIO_BOARD_RUNTIME_REL_PATH, STUDIO_CONSTITUTION_REL_PATH, STUDIO_HISTORY_DIR,
    STUDIO_MANIFEST_REL_PATH, STUDIO_PLAN_REL_PATH, STUDIO_PROMPTS_DIR, STUDIO_RENDERS_DIR,
    STUDIO_REVIEWS_REL_PATH, STUDIO_ROLES_DIR, StudioBudgets, StudioCodegenConfig, StudioKindId,
    StudioManifest, StudioManifestRepoSpec, StudioModuleId, StudioPreviewConfig,
    StudioRepoDefaultAccess, default_issue_key_prefix, extract_issue_key_prefix, parse_manifest,
    render_manifest_jsonc, validate_project_name, validate_repo_alias,
};
pub use mcp_catalog::{
    StudioMcpAuthMode, StudioMcpCategory, StudioMcpKind, StudioMcpPreset, StudioMcpTransportKind,
    built_in_mcp_presets, find_mcp_preset, is_editor_mcp,
};
pub use packs::{
    AEC_PACK_DISCLAIMER, EDA_PACK_DISCLAIMER, HDL_PACK_DISCLAIMER, RejectedStudioPack,
    StudioInstallSource, StudioPackRoleSpec, StudioPackSkillSpec, StudioPackSource, StudioPackSpec,
    StudioRequirementTier, StudioStarterOption, StudioStarterPromptSpec, StudioStarterRequirement,
    StudioWorkbenchPanelSpec, built_in_packs, find_built_in_pack, starter_requirements,
};
pub use security::{
    MAX_SKILL_SECURITY_BYTES, SecuritySeverity, SkillSecurityFinding, screen_skill_security,
};
pub use templates::{
    StudioTemplate, StudioTemplateCategory, built_in_templates, default_manifest_for_template,
    find_template,
};
pub use workers::{
    StudioWorkerRoleSpec, built_in_worker_roles, find_worker_role, roles_for_modules,
};
