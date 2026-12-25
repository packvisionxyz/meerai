pub mod engine;
pub mod error;
pub mod scaffold;

pub use engine::{
    CreateStudioProjectInput, StudioEngine, StudioEngineConfig, StudioEvent, StudioManifestDocument,
};
pub use error::StudioError;
pub use meerai_studio_core::kernel::{
    STUDIO_CONSTITUTION_REL_PATH, STUDIO_MANIFEST_REL_PATH, StudioKindId, StudioManifest,
    StudioModuleId, StudioTemplate, StudioTemplateCategory, built_in_templates, find_template,
};
