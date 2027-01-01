use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::kernel::jsonc::parse_jsonc;
use crate::kernel::limits::{
    MAX_ASSET_BYTES, MAX_ATLAS_PAGES, MAX_BONES, MAX_MANIFEST_BYTES, MAX_TEXTURE_PX, MAX_TRIANGLES,
    MAX_VIDEO_DURATION_SECS,
};

pub const STUDIO_MANIFEST_REL_PATH: &str = "studio.jsonc";
pub const STUDIO_CONSTITUTION_REL_PATH: &str = "CONSTITUTION.md";
pub const STUDIO_AGENTS_MD_REL_PATH: &str = "AGENTS.md";
pub const STUDIO_PROMPTS_DIR: &str = "studio/prompts";
pub const STUDIO_ROLES_DIR: &str = "studio/roles";
pub const STUDIO_RENDERS_DIR: &str = "studio/renders";
pub const STUDIO_HISTORY_DIR: &str = "studio/history";
pub const STUDIO_PLAN_REL_PATH: &str = "studio/plan.json";
pub const STUDIO_REVIEWS_REL_PATH: &str = "studio/reviews.json";
pub const STUDIO_BOARD_RUNTIME_REL_PATH: &str = ".meerai/board-runtime.json";
pub const CURRENT_STUDIO_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Error)]
pub enum KernelError {
    #[error("manifest exceeds maximum size of {max_bytes} bytes")]
    ManifestTooLarge { max_bytes: usize },
    #[error("JSON nesting exceeds maximum depth of {max_depth}")]
    DepthLimitExceeded { max_depth: usize },
    #[error("invalid JSONC: {0}")]
    Parse(String),
    #[error("invalid studio manifest: {0}")]
    Validation(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioKindId {
    Game,
    Video,
    Audio,
    Design,
    Dev,
    Motion,
    #[serde(rename = "spatial_3d")]
    Spatial3d,
    ComicStory,
    CourseDocs,
    Architecture,
    Civil,
    Eda,
    Hdl,
    Custom,
}

impl StudioKindId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Design => "design",
            Self::Dev => "dev",
            Self::Motion => "motion",
            Self::Spatial3d => "spatial_3d",
            Self::ComicStory => "comic_story",
            Self::CourseDocs => "course_docs",
            Self::Architecture => "architecture",
            Self::Civil => "civil",
            Self::Eda => "eda",
            Self::Hdl => "hdl",
            Self::Custom => "custom",
        }
    }

    pub fn default_module(self) -> Option<StudioModuleId> {
        match self {
            Self::Game => Some(StudioModuleId::Game),
            Self::Video => Some(StudioModuleId::Video),
            Self::Audio => Some(StudioModuleId::Audio),
            Self::Design => Some(StudioModuleId::Design),
            Self::Dev => Some(StudioModuleId::Dev),
            Self::Motion => Some(StudioModuleId::Motion),
            Self::Spatial3d => Some(StudioModuleId::Spatial3d),
            Self::ComicStory => Some(StudioModuleId::ComicStory),
            Self::CourseDocs => Some(StudioModuleId::CourseDocs),
            Self::Architecture => Some(StudioModuleId::Architecture),
            Self::Civil => Some(StudioModuleId::Civil),
            Self::Eda => Some(StudioModuleId::Eda),
            Self::Hdl => Some(StudioModuleId::Hdl),
            Self::Custom => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioModuleId {
    Game,
    Video,
    Audio,
    Design,
    Dev,
    Motion,
    #[serde(rename = "spatial_3d")]
    Spatial3d,
    ComicStory,
    CourseDocs,
    Architecture,
    Civil,
    Eda,
    Hdl,
}

impl StudioModuleId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Design => "design",
            Self::Dev => "dev",
            Self::Motion => "motion",
            Self::Spatial3d => "spatial_3d",
            Self::ComicStory => "comic_story",
            Self::CourseDocs => "course_docs",
            Self::Architecture => "architecture",
            Self::Civil => "civil",
            Self::Eda => "eda",
            Self::Hdl => "hdl",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioBudgets {
    #[serde(default = "default_max_texture_px")]
    pub max_texture_px: u32,
    #[serde(default = "default_max_triangles")]
    pub max_triangles: u32,
    #[serde(default = "default_max_atlas_pages")]
    pub max_atlas_pages: u32,
    #[serde(default = "default_max_bones")]
    pub max_bones: u32,
    #[serde(default = "default_max_asset_bytes")]
    pub max_asset_bytes: u64,
    #[serde(default = "default_max_video_duration_secs")]
    pub max_video_duration_secs: u32,
}

impl Default for StudioBudgets {
    fn default() -> Self {
        Self {
            max_texture_px: MAX_TEXTURE_PX,
            max_triangles: MAX_TRIANGLES,
            max_atlas_pages: MAX_ATLAS_PAGES,
            max_bones: MAX_BONES,
            max_asset_bytes: MAX_ASSET_BYTES,
            max_video_duration_secs: MAX_VIDEO_DURATION_SECS,
        }
    }
}

fn default_max_texture_px() -> u32 {
    MAX_TEXTURE_PX
}
fn default_max_triangles() -> u32 {
    MAX_TRIANGLES
}
fn default_max_atlas_pages() -> u32 {
    MAX_ATLAS_PAGES
}
fn default_max_bones() -> u32 {
    MAX_BONES
}
fn default_max_asset_bytes() -> u64 {
    MAX_ASSET_BYTES
}
fn default_max_video_duration_secs() -> u32 {
    MAX_VIDEO_DURATION_SECS
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioCodegenConfig {
    pub output_dir: String,
    #[serde(default = "default_true")]
    pub runtime_helpers: bool,
    #[serde(default = "default_namespace")]
    pub namespace: String,
}

fn default_true() -> bool {
    true
}

fn default_namespace() -> String {
    "StudioAssets".to_string()
}

impl Default for StudioCodegenConfig {
    fn default() -> Self {
        Self {
            output_dir: "src/generated/studio".to_string(),
            runtime_helpers: true,
            namespace: default_namespace(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioPreviewConfig {
    pub command: String,
    #[serde(default = "default_cwd")]
    pub cwd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hot_reload_signal: Option<String>,
}

fn default_cwd() -> String {
    ".".to_string()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioRepoDefaultAccess {
    None,
    #[default]
    ReadOnly,
    ReadWrite,
}

impl StudioRepoDefaultAccess {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::ReadOnly => "read_only",
            Self::ReadWrite => "read_write",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, KernelError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" => Ok(Self::None),
            "read_only" | "readonly" | "read" => Ok(Self::ReadOnly),
            "read_write" | "readwrite" | "write" => Ok(Self::ReadWrite),
            other => Err(KernelError::Validation(format!(
                "invalid repository default_access '{other}'"
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioManifestRepoSpec {
    pub alias: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_key_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default)]
    pub default_access: StudioRepoDefaultAccess,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verify_commands: Vec<String>,
}

pub fn validate_repo_alias(raw: &str) -> Result<String, KernelError> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return Err(KernelError::Validation(
            "repository alias must be 1..=32 characters".to_string(),
        ));
    }
    if trimmed == "primary" {
        return Err(KernelError::Validation(
            "repository alias 'primary' is reserved for the main project root".to_string(),
        ));
    }
    let mut chars = trimmed.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_lowercase()) {
        return Err(KernelError::Validation(format!(
            "repository alias '{raw}' must start with an ASCII letter"
        )));
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') {
        return Err(KernelError::Validation(format!(
            "repository alias '{raw}' may contain only lowercase letters, digits, '-', and '_'"
        )));
    }
    Ok(trimmed)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioManifest {
    pub project_name: String,
    #[serde(default)]
    pub issue_key_prefix: String,
    #[serde(default = "default_legacy_schema_version")]
    pub studio_schema_version: u32,
    pub studio_kind: StudioKindId,
    #[serde(default)]
    pub modules: Vec<StudioModuleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_runtime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    #[serde(default = "default_constitution_path")]
    pub constitution: String,
    #[serde(default)]
    pub asset_roots: Vec<String>,
    #[serde(default)]
    pub ignore_globs: Vec<String>,
    #[serde(default)]
    pub budgets: StudioBudgets,
    #[serde(default)]
    pub codegen: StudioCodegenConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<StudioPreviewConfig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<StudioManifestRepoSpec>,
}

fn default_legacy_schema_version() -> u32 {
    1
}

fn default_constitution_path() -> String {
    STUDIO_CONSTITUTION_REL_PATH.to_string()
}

pub fn validate_project_name(raw: &str) -> Result<String, KernelError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(KernelError::Validation(
            "project_name is required".to_string(),
        ));
    }
    if trimmed.chars().count() > 120 {
        return Err(KernelError::Validation(
            "project_name must be 120 characters or fewer".to_string(),
        ));
    }
    let letter_count = trimmed.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if letter_count < 3 {
        return Err(KernelError::Validation(
            "project_name must contain at least 3 ASCII letters to extract a ticket prefix"
                .to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn extract_issue_key_prefix(project_name: &str) -> Result<String, KernelError> {
    let validated = validate_project_name(project_name)?;
    Ok(validated
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .take(3)
        .map(|c| c.to_ascii_uppercase())
        .collect())
}

pub fn default_issue_key_prefix(project_name: &str) -> String {
    project_name
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .take(3)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

pub fn parse_manifest(raw: &str) -> Result<StudioManifest, KernelError> {
    if raw.len() > MAX_MANIFEST_BYTES {
        return Err(KernelError::ManifestTooLarge {
            max_bytes: MAX_MANIFEST_BYTES,
        });
    }
    let mut manifest: StudioManifest = parse_jsonc(raw)?;
    manifest.project_name = validate_project_name(&manifest.project_name)?;
    let raw_prefix = manifest.issue_key_prefix.trim();
    if raw_prefix.is_empty() {
        manifest.issue_key_prefix = extract_issue_key_prefix(&manifest.project_name)?;
    } else {
        let upper = raw_prefix.to_ascii_uppercase();
        if !(2..=10).contains(&upper.len()) || !upper.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(KernelError::Validation(
                "issue_key_prefix must be 2-10 ASCII letters".to_string(),
            ));
        }
        manifest.issue_key_prefix = upper;
    }
    let mut deduped = Vec::with_capacity(manifest.modules.len());
    for module in manifest.modules {
        if !deduped.contains(&module) {
            deduped.push(module);
        }
    }
    if deduped.is_empty()
        && let Some(default_module) = manifest.studio_kind.default_module()
    {
        deduped.push(default_module);
    }
    manifest.modules = deduped;
    Ok(manifest)
}

pub fn render_manifest_jsonc(manifest: &StudioManifest) -> Result<String, KernelError> {
    let body = serde_json::to_string_pretty(manifest)
        .map_err(|err| KernelError::Parse(err.to_string()))?;
    Ok(format!("{body}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_manifest_with_comments_and_deduplicates_modules() {
        let raw = r#"{
            // Studio project manifest
            "project_name": "  Starlight  ",
            "studio_kind": "game",
            "modules": ["game", "video", "game", "audio",],
            "target_runtime": "ts_webgpu",
            "default_provider": "openai",
            "default_model": "gpt-5",
            "default_effort": "high",
        }"#;
        let parsed = parse_manifest(raw).unwrap();
        assert_eq!(parsed.project_name, "Starlight");
        assert_eq!(parsed.issue_key_prefix, "STA");
        assert_eq!(parsed.studio_schema_version, 1);
        assert_eq!(parsed.studio_kind, StudioKindId::Game);
        assert_eq!(parsed.default_provider.as_deref(), Some("openai"));
        assert_eq!(parsed.default_model.as_deref(), Some("gpt-5"));
        assert_eq!(parsed.default_effort.as_deref(), Some("high"));
        assert_eq!(
            parsed.modules,
            vec![
                StudioModuleId::Game,
                StudioModuleId::Video,
                StudioModuleId::Audio
            ]
        );
        let rendered = render_manifest_jsonc(&parsed).unwrap();
        assert_eq!(parse_manifest(&rendered).unwrap(), parsed);
    }
}
