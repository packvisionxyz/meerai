pub mod jsonc;
pub mod limits;
pub mod manifest;
pub mod mcp_catalog;
pub mod templates;
pub mod workers;

pub use jsonc::{check_json_depth, parse_jsonc, sha256_hex, strip_jsonc};
pub use limits::*;
pub use manifest::{
    KernelError, STUDIO_CONSTITUTION_REL_PATH, STUDIO_MANIFEST_REL_PATH, StudioBudgets,
    StudioCodegenConfig, StudioKindId, StudioManifest, StudioModuleId, StudioPreviewConfig,
    parse_manifest, render_manifest_jsonc,
};
pub use mcp_catalog::{
    StudioMcpAuthMode, StudioMcpCategory, StudioMcpKind, StudioMcpPreset, StudioMcpTransportKind,
    built_in_mcp_presets, find_mcp_preset, is_editor_mcp,
};
pub use templates::{
    StudioTemplate, StudioTemplateCategory, built_in_templates, default_manifest_for_template,
    find_template,
};
pub use workers::{
    StudioWorkerRoleSpec, built_in_worker_roles, find_worker_role, roles_for_modules,
};
