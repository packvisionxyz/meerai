pub mod jsonc;
pub mod limits;
pub mod manifest;
pub mod templates;

pub use jsonc::{check_json_depth, parse_jsonc, sha256_hex, strip_jsonc};
pub use limits::*;
pub use manifest::{
    KernelError, STUDIO_CONSTITUTION_REL_PATH, STUDIO_MANIFEST_REL_PATH, StudioBudgets,
    StudioCodegenConfig, StudioKindId, StudioManifest, StudioModuleId, StudioPreviewConfig,
    parse_manifest, render_manifest_jsonc,
};
pub use templates::{
    StudioTemplate, StudioTemplateCategory, built_in_templates, default_manifest_for_template,
    find_template,
};
