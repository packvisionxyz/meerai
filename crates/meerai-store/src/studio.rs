use anyhow::{Context, Result, bail};
use meerai_core::env::now_millis;
use meerai_core::network::{NetworkAccessMode, NetworkPolicy};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;

macro_rules! studio_enum {
    ($name:ident { $($(#[$meta:meta])* $variant:ident => $text:literal $(| $alias:literal)*),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($(#[$meta])* $variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(raw: &str) -> Result<Self> {
                match raw.trim().to_ascii_lowercase().as_str() {
                    $($text $(| $alias)* => Ok(Self::$variant),)+
                    other => bail!("invalid {}: {other}", stringify!($name)),
                }
            }
        }
    };
}

studio_enum!(StudioKind {
    Game => "game",
    Video => "video",
    Audio => "audio",
    Design => "design",
    Dev => "dev",
    Motion => "motion",
    Spatial3d => "spatial_3d",
    ComicStory => "comic_story",
    CourseDocs => "course_docs",
    Architecture => "architecture",
    Civil => "civil",
    Eda => "eda",
    Hdl => "hdl",
    Custom => "custom",
});

studio_enum!(StudioModule {
    Game => "game",
    Video => "video",
    Audio => "audio",
    Design => "design",
    Dev => "dev",
    Motion => "motion",
    Spatial3d => "spatial_3d",
    ComicStory => "comic_story",
    CourseDocs => "course_docs",
    Architecture => "architecture",
    Civil => "civil",
    Eda => "eda",
    Hdl => "hdl",
});

studio_enum!(StudioAssetKind {
    Concept => "concept",
    Story => "story",
    Dialogue => "dialogue",
    Quest => "quest",
    Locale => "locale",
    Model3d => "model_3d",
    GaussianSplat => "gaussian_splat",
    Model2d => "model_2d",
    Spine => "spine",
    Dotlottie => "dotlottie",
    Rive => "rive",
    AnimSm => "anim_sm",
    AnimEvents => "anim_events",
    Sprite => "sprite",
    Spritesheet => "spritesheet",
    Tilemap => "tilemap",
    Map3d => "map_3d",
    Map2d => "map_2d",
    Vfx => "vfx",
    Shader => "shader",
    Sfx => "sfx",
    Audio => "audio",
    AudioStem => "audio_stem",
    DawProject => "daw_project",
    Midi => "midi",
    Timeline => "timeline",
    VideoClip => "video_clip",
    Subtitle => "subtitle",
    MotionComp => "motion_comp",
    DesignDoc => "design_doc",
    DesignTokens => "design_tokens",
    Screen => "screen",
    Physics => "physics",
    PromptSpec => "prompt_spec",
    AgentFlow => "agent_flow",
    A2aCard => "a2a_card",
    OtelTrace => "otel_trace",
    EvalSuite => "eval_suite",
    McpSpec => "mcp_spec",
    ComicBook => "comic_book",
    CourseDoc => "course_doc",
    IfcModel => "ifc_model",
    CadDrawing => "cad_drawing",
    GeoJson => "geo_json",
    CalcSheet => "calc_sheet",
    BimSchedule => "bim_schedule",
    Schematic => "schematic",
    PcbLayout => "pcb_layout",
    Gerber => "gerber",
    SpiceNetlist => "spice_netlist",
    BomSchedule => "bom_schedule",
    RtlSource => "rtl_source",
    TimingConstraint => "timing_constraint",
    WaveformVcd => "waveform_vcd",
    IcLayout => "ic_layout",
    Atlas => "atlas",
    Texture => "texture",
    Constitution => "constitution",
});

studio_enum!(StudioParseState {
    Ok => "ok",
    Warning => "warning",
    Error => "error",
});

studio_enum!(StudioJobKind {
    Generate => "generate",
    Render => "render",
    Master => "master",
    Eval => "eval",
    Transcribe => "transcribe",
    Convert => "convert",
});

studio_enum!(StudioJobStatus {
    Queued => "queued",
    Running => "running",
    Completed => "completed",
    Failed => "failed",
    Cancelled => "cancelled",
    Interrupted => "interrupted",
});

studio_enum!(StudioEdgeRelation {
    ConceptOf => "concept_of",
    Texture => "texture",
    AtlasPage => "atlas_page",
    AudioEvent => "audio_event",
    VfxRef => "vfx_ref",
    MapRef => "map_ref",
    ScreenRef => "screen_ref",
    PhysicsRef => "physics_ref",
    AnimRef => "anim_ref",
    NarrativeRef => "narrative_ref",
    TimelineClip => "timeline_clip",
    TokenRef => "token_ref",
    PromptRef => "prompt_ref",
    EvalRef => "eval_ref",
    LinkedProjectRef => "linked_project_ref",
    CodeRef => "code_ref",
});

studio_enum!(StudioEvalStatus {
    Queued => "queued",
    Running => "running",
    Completed => "completed",
    Failed => "failed",
    Cancelled => "cancelled",
    Interrupted => "interrupted",
});

studio_enum!(StudioSnapshotSource {
    WorkingTree => "working_tree",
    GitHead => "git_head",
    GitCommit => "git_commit",
    Capture => "capture",
});

studio_enum!(StudioPlaytestState {
    Running => "running",
    Exited => "exited",
    Failed => "failed",
    Cancelled => "cancelled",
});

studio_enum!(StudioApprovalMode {
    Plan => "plan",
    Ask => "ask",
    Auto => "auto",
});

studio_enum!(StudioToolProfile {
    Readonly => "readonly",
    Creative => "creative",
    Full => "full",
});

studio_enum!(StudioThreadKind {
    Director => "director",
    DirectWorker => "direct_worker",
    ChangeRequest => "change_request",
});

studio_enum!(StudioThreadStatus {
    Idle => "idle",
    Running => "running",
    WaitingApproval => "waiting_approval",
    WaitingQuestion => "waiting_question",
    Archived => "archived",
});

studio_enum!(StudioPermissionKind {
    Network => "network",
    Binary => "binary",
    Mcp => "mcp",
    Hooks => "hooks",
});

studio_enum!(StudioPermissionStatus {
    Pending => "pending",
    Approved => "approved",
    Denied => "denied",
});

studio_enum!(StudioReviewAutomationMode {
    Autonomous => "autonomous",
    ReviewOnly => "review_only",
    Manual => "manual",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioAutomationPolicy {
    #[serde(default = "default_review_automation_mode")]
    pub mode: StudioReviewAutomationMode,
    #[serde(default = "default_true_flag")]
    pub auto_commit: bool,
    #[serde(default = "default_max_review_rounds")]
    pub max_review_rounds: u32,
    #[serde(default = "default_reviewer_role")]
    pub reviewer_role: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verify_commands: Vec<String>,
}

fn default_review_automation_mode() -> StudioReviewAutomationMode {
    StudioReviewAutomationMode::Autonomous
}

fn default_true_flag() -> bool {
    true
}

fn default_max_review_rounds() -> u32 {
    3
}

fn default_reviewer_role() -> String {
    "critic-qa".to_string()
}

impl Default for StudioAutomationPolicy {
    fn default() -> Self {
        Self {
            mode: default_review_automation_mode(),
            auto_commit: true,
            max_review_rounds: default_max_review_rounds(),
            reviewer_role: default_reviewer_role(),
            verify_commands: Vec::new(),
        }
    }
}

impl StudioAutomationPolicy {
    pub fn normalized(mut self) -> Self {
        self.max_review_rounds = self.max_review_rounds.clamp(1, 10);
        let trimmed = self.reviewer_role.trim();
        self.reviewer_role = if trimmed.is_empty() {
            default_reviewer_role()
        } else {
            trimmed.to_string()
        };
        let mut deduped = Vec::new();
        for cmd in self.verify_commands {
            let trimmed = cmd.trim();
            if trimmed.is_empty() {
                continue;
            }
            let capped: String = trimmed.chars().take(512).collect();
            if !deduped.iter().any(|existing| existing == &capped) {
                deduped.push(capped);
            }
            if deduped.len() >= 8 {
                break;
            }
        }
        self.verify_commands = deduped;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioNetworkPolicy {
    #[serde(default)]
    pub mode: NetworkAccessMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowlist: Vec<String>,
}

impl StudioNetworkPolicy {
    pub fn deny() -> Self {
        Self {
            mode: NetworkAccessMode::Deny,
            allowlist: Vec::new(),
        }
    }

    pub fn allow_all() -> Self {
        Self {
            mode: NetworkAccessMode::AllowAll,
            allowlist: Vec::new(),
        }
    }

    pub fn allowlist(patterns: Vec<String>) -> Self {
        Self {
            mode: NetworkAccessMode::Allowlist,
            allowlist: patterns,
        }
    }

    pub fn default_trusted() -> Self {
        Self::allowlist(meerai_core::network::default_trusted_network_allowlist())
    }

    pub fn to_network_policy(&self) -> NetworkPolicy {
        NetworkPolicy::from_mode_and_allowlist(self.mode, &self.allowlist)
    }

    pub fn add_host_pattern(&mut self, pattern: String) {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.mode == NetworkAccessMode::Deny {
            self.mode = NetworkAccessMode::Allowlist;
        }
        if !self.allowlist.iter().any(|existing| existing == trimmed) {
            self.allowlist.push(trimmed.to_string());
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioPermissionRequest {
    pub id: String,
    pub project_id: String,
    pub thread_id: Option<String>,
    pub role_id: String,
    pub kind: StudioPermissionKind,
    pub target: String,
    pub reason: String,
    pub status: StudioPermissionStatus,
    pub decision_note: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioPermissionRequest {
    pub id: String,
    pub project_id: String,
    pub thread_id: Option<String>,
    pub role_id: String,
    pub kind: StudioPermissionKind,
    pub target: String,
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioCrLogLevel {
    Info,
    Tool,
    Output,
    Warning,
    Decision,
    Error,
}

impl StudioCrLogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Tool => "tool",
            Self::Output => "output",
            Self::Warning => "warning",
            Self::Decision => "decision",
            Self::Error => "error",
        }
    }

    pub fn parse_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tool" => Self::Tool,
            "output" => Self::Output,
            "warn" | "warning" => Self::Warning,
            "decision" => Self::Decision,
            "error" => Self::Error,
            _ => Self::Info,
        }
    }

    pub fn is_prunable_routine(self) -> bool {
        matches!(self, Self::Info | Self::Tool | Self::Output)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioCrLogRecord {
    pub id: i64,
    pub project_id: String,
    pub cr_id: String,
    pub job_id: Option<String>,
    pub subtask_id: Option<String>,
    pub level: StudioCrLogLevel,
    pub source: String,
    pub message: String,
    pub timestamp_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioCrLogRecord {
    pub project_id: String,
    pub cr_id: String,
    pub job_id: Option<String>,
    pub subtask_id: Option<String>,
    pub level: StudioCrLogLevel,
    pub source: String,
    pub message: String,
    pub timestamp_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StudioCrLogCursor {
    pub timestamp_ms: i64,
    pub id: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioCrLogPage {
    pub entries: Vec<StudioCrLogRecord>,
    pub has_more: bool,
    pub total_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioHistoryDoc {
    pub id: i64,
    pub project_id: String,
    pub issue_key: String,
    pub title: String,
    pub status: String,
    pub body: String,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpsertStudioHistoryDoc {
    pub project_id: String,
    pub issue_key: String,
    pub title: String,
    pub status: String,
    pub body: String,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudioHistoryDocSearchRow {
    pub issue_key: String,
    pub title: String,
    pub status: String,
    pub snippet: String,
    pub updated_at_ms: i64,
    pub rank: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudioCrLogSearchRow {
    pub cr_id: String,
    pub level: StudioCrLogLevel,
    pub source: String,
    pub snippet: String,
    pub timestamp_ms: i64,
    pub rank: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioProject {
    pub id: String,
    pub root_path: String,
    pub name: String,
    pub studio_kind: StudioKind,
    pub modules: Vec<StudioModule>,
    pub target_runtime: Option<String>,
    pub manifest_sha256: Option<String>,
    #[serde(default)]
    pub project_max_cost_usd: Option<f64>,
    #[serde(default = "default_empty_json_obj")]
    pub role_tier_models_json: String,
    #[serde(default = "default_constitution_version")]
    pub constitution_version: i64,
    #[serde(default)]
    pub network_policy: Option<StudioNetworkPolicy>,
    #[serde(default)]
    pub automation_policy: Option<StudioAutomationPolicy>,
    #[serde(default)]
    pub log_retention_days_info: Option<u32>,
    pub last_indexed_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

fn default_empty_json_obj() -> String {
    "{}".to_string()
}

fn default_constitution_version() -> i64 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioProject {
    pub id: String,
    pub root_path: String,
    pub name: String,
    pub studio_kind: StudioKind,
    pub modules: Vec<StudioModule>,
    pub target_runtime: Option<String>,
    pub manifest_sha256: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioProjectPatch {
    pub name: Option<String>,
    pub studio_kind: Option<StudioKind>,
    pub modules: Option<Vec<StudioModule>>,
    pub target_runtime: Option<Option<String>>,
    pub manifest_sha256: Option<Option<String>>,
    pub network_policy: Option<Option<StudioNetworkPolicy>>,
    pub automation_policy: Option<Option<StudioAutomationPolicy>>,
    pub log_retention_days_info: Option<Option<u32>>,
    pub last_indexed_at_ms: Option<Option<i64>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioWorkerConfig {
    pub project_id: String,
    pub role_id: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp_preset: Option<String>,
    pub mcp_servers: Vec<String>,
    pub tool_profile: StudioToolProfile,
    pub approval_mode: StudioApprovalMode,
    pub max_cost_usd: Option<f64>,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpsertStudioWorkerConfig {
    pub project_id: String,
    pub role_id: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub acp_preset: Option<String>,
    pub mcp_servers: Vec<String>,
    pub tool_profile: StudioToolProfile,
    pub approval_mode: StudioApprovalMode,
    pub max_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioAssetRecord {
    pub id: String,
    pub project_id: String,
    pub rel_path: String,
    pub kind: StudioAssetKind,
    pub content_sha256: String,
    pub size_bytes: i64,
    pub metadata_json: String,
    pub diagnostics_json: String,
    pub thumbnail_rel_path: Option<String>,
    pub parse_state: StudioParseState,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpsertStudioAsset {
    pub id: String,
    pub project_id: String,
    pub rel_path: String,
    pub kind: StudioAssetKind,
    pub content_sha256: String,
    pub size_bytes: i64,
    pub metadata_json: String,
    pub diagnostics_json: String,
    pub thumbnail_rel_path: Option<String>,
    pub parse_state: StudioParseState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioGenerationJob {
    pub id: String,
    pub project_id: String,
    pub job_kind: StudioJobKind,
    pub worker_role: String,
    pub mcp_server: Option<String>,
    pub mcp_tool: Option<String>,
    pub status: StudioJobStatus,
    pub prompt_text: String,
    pub params_json: String,
    pub seed: Option<String>,
    pub source_asset_id: Option<String>,
    pub output_asset_id: Option<String>,
    pub cost_usd: Option<f64>,
    pub error_message: Option<String>,
    pub created_at_ms: i64,
    pub completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewStudioGenerationJob {
    pub id: String,
    pub project_id: String,
    pub job_kind: StudioJobKind,
    pub worker_role: String,
    pub mcp_server: Option<String>,
    pub mcp_tool: Option<String>,
    pub status: StudioJobStatus,
    pub prompt_text: String,
    pub params_json: String,
    pub seed: Option<String>,
    pub source_asset_id: Option<String>,
    pub output_asset_id: Option<String>,
    pub cost_usd: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudioGenerationJobPatch {
    pub status: Option<StudioJobStatus>,
    pub params_json: Option<String>,
    pub output_asset_id: Option<Option<String>>,
    pub cost_usd: Option<Option<f64>>,
    pub error_message: Option<Option<String>>,
    pub completed_at_ms: Option<Option<i64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioAssetEdge {
    pub project_id: String,
    pub from_asset_id: String,
    pub to_rel_path: String,
    pub to_asset_id: Option<String>,
    pub relation: StudioEdgeRelation,
}

pub struct StudioRepo<'a> {
    store: &'a Store,
}

impl Store {
    pub fn studio(&self) -> StudioRepo<'_> {
        StudioRepo { store: self }
    }
}

impl StudioRepo<'_> {
    pub fn create_project(&self, input: NewStudioProject) -> Result<StudioProject> {
        let now = now_millis() as i64;
        let modules_json =
            serde_json::to_string(&input.modules).context("serialize studio project modules")?;
        let project = StudioProject {
            id: input.id,
            root_path: input.root_path,
            name: input.name,
            studio_kind: input.studio_kind,
            modules: input.modules,
            target_runtime: input.target_runtime,
            manifest_sha256: input.manifest_sha256,
            project_max_cost_usd: None,
            role_tier_models_json: "{}".to_string(),
            constitution_version: 1,
            network_policy: None,
            automation_policy: None,
            log_retention_days_info: None,
            last_indexed_at_ms: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_projects (
                    id, root_path, name, studio_kind, modules_json, target_runtime,
                    manifest_sha256, project_max_cost_usd, role_tier_models_json,
                    constitution_version, network_policy_json, automation_policy_json,
                    log_retention_days_info, last_indexed_at_ms, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, '{}', 1, NULL, NULL, NULL, NULL, ?8, ?9)",
                params![
                    project.id,
                    project.root_path,
                    project.name,
                    project.studio_kind.as_str(),
                    modules_json,
                    project.target_runtime,
                    project.manifest_sha256,
                    project.created_at_ms,
                    project.updated_at_ms,
                ],
            )
            .context("insert studio_projects row")?;
            Ok(project)
        })
    }

    pub fn get_project(&self, id: &str) -> Result<Option<StudioProject>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, root_path, name, studio_kind, modules_json, target_runtime,
                        manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms,
                        project_max_cost_usd, role_tier_models_json, constitution_version,
                        network_policy_json, automation_policy_json, log_retention_days_info
                 FROM studio_projects WHERE id = ?1",
                params![id],
                row_to_project,
            )
            .optional()
            .context("select studio_projects by id")
        })
    }

    pub fn get_project_by_root(&self, root_path: &str) -> Result<Option<StudioProject>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, root_path, name, studio_kind, modules_json, target_runtime,
                        manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms,
                        project_max_cost_usd, role_tier_models_json, constitution_version,
                        network_policy_json, automation_policy_json, log_retention_days_info
                 FROM studio_projects WHERE root_path = ?1",
                params![root_path],
                row_to_project,
            )
            .optional()
            .context("select studio_projects by root_path")
        })
    }

    pub fn list_projects(&self) -> Result<Vec<StudioProject>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, root_path, name, studio_kind, modules_json, target_runtime,
                        manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms,
                        project_max_cost_usd, role_tier_models_json, constitution_version,
                        network_policy_json, automation_policy_json, log_retention_days_info
                 FROM studio_projects
                 ORDER BY updated_at_ms DESC, name ASC, id ASC",
            )?;
            let rows = stmt.query_map([], row_to_project)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .context("list studio_projects")
        })
    }

    pub fn update_project(
        &self,
        id: &str,
        patch: StudioProjectPatch,
    ) -> Result<Option<StudioProject>> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            let existing = tx
                .query_row(
                    "SELECT id, root_path, name, studio_kind, modules_json, target_runtime,
                            manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms,
                            project_max_cost_usd, role_tier_models_json, constitution_version,
                            network_policy_json, automation_policy_json, log_retention_days_info
                     FROM studio_projects WHERE id = ?1",
                    params![id],
                    row_to_project,
                )
                .optional()
                .context("load studio_projects row for update")?;
            let Some(mut project) = existing else {
                return Ok(None);
            };
            if let Some(name) = patch.name {
                project.name = name;
            }
            if let Some(studio_kind) = patch.studio_kind {
                project.studio_kind = studio_kind;
            }
            if let Some(modules) = patch.modules {
                project.modules = modules;
            }
            if let Some(target_runtime) = patch.target_runtime {
                project.target_runtime = target_runtime;
            }
            if let Some(manifest_sha256) = patch.manifest_sha256 {
                project.manifest_sha256 = manifest_sha256;
            }
            if let Some(network_policy) = patch.network_policy {
                project.network_policy = network_policy;
            }
            if let Some(automation_policy) = patch.automation_policy {
                project.automation_policy = automation_policy;
            }
            if let Some(retention) = patch.log_retention_days_info {
                project.log_retention_days_info = retention.map(|d| d.clamp(1, 3650));
            }
            if let Some(last_indexed_at_ms) = patch.last_indexed_at_ms {
                project.last_indexed_at_ms = last_indexed_at_ms;
            }
            project.updated_at_ms = now;
            let modules_json = serde_json::to_string(&project.modules)
                .context("serialize studio project modules")?;
            let network_policy_json = project
                .network_policy
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .context("serialize studio network policy")?;
            let automation_policy_json = project
                .automation_policy
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .context("serialize studio automation policy")?;
            let retention_sql = project.log_retention_days_info.map(i64::from);
            tx.execute(
                "UPDATE studio_projects
                 SET name = ?1, studio_kind = ?2, modules_json = ?3, target_runtime = ?4,
                     manifest_sha256 = ?5, network_policy_json = ?6, automation_policy_json = ?7,
                     log_retention_days_info = ?8, last_indexed_at_ms = ?9, updated_at_ms = ?10
                 WHERE id = ?11",
                params![
                    project.name,
                    project.studio_kind.as_str(),
                    modules_json,
                    project.target_runtime,
                    project.manifest_sha256,
                    network_policy_json,
                    automation_policy_json,
                    retention_sql,
                    project.last_indexed_at_ms,
                    project.updated_at_ms,
                    project.id,
                ],
            )
            .context("update studio_projects row")?;
            Ok(Some(project))
        })
    }

    pub fn delete_project(&self, id: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let deleted = tx
                .execute("DELETE FROM studio_projects WHERE id = ?1", params![id])
                .context("delete studio_projects row")?;
            Ok(deleted > 0)
        })
    }

    pub fn recover_interrupted_jobs(&self) -> Result<usize> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            let count = tx
                .execute(
                    "UPDATE studio_generation_jobs
                     SET status = ?1, completed_at_ms = ?2
                     WHERE status = ?3",
                    params![
                        StudioJobStatus::Interrupted.as_str(),
                        now,
                        StudioJobStatus::Running.as_str(),
                    ],
                )
                .context("recover interrupted studio_generation_jobs")?;
            Ok(count)
        })
    }

    pub fn upsert_worker_config(
        &self,
        input: UpsertStudioWorkerConfig,
    ) -> Result<StudioWorkerConfig> {
        let now = now_millis() as i64;
        let mcp_servers_json = serde_json::to_string(&input.mcp_servers)
            .context("serialize studio worker mcp_servers")?;
        let config = StudioWorkerConfig {
            project_id: input.project_id,
            role_id: input.role_id,
            provider: input.provider,
            model: input.model,
            effort: input.effort,
            acp_preset: input.acp_preset,
            mcp_servers: input.mcp_servers,
            tool_profile: input.tool_profile,
            approval_mode: input.approval_mode,
            max_cost_usd: input.max_cost_usd,
            updated_at_ms: now,
        };
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_worker_configs (
                    project_id, role_id, provider, model, effort, acp_preset, mcp_servers_json,
                    tool_profile, approval_mode, max_cost_usd, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(project_id, role_id) DO UPDATE SET
                    provider = excluded.provider,
                    model = excluded.model,
                    effort = excluded.effort,
                    acp_preset = excluded.acp_preset,
                    mcp_servers_json = excluded.mcp_servers_json,
                    tool_profile = excluded.tool_profile,
                    approval_mode = excluded.approval_mode,
                    max_cost_usd = excluded.max_cost_usd,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    config.project_id,
                    config.role_id,
                    config.provider,
                    config.model,
                    config.effort,
                    config.acp_preset,
                    mcp_servers_json,
                    config.tool_profile.as_str(),
                    config.approval_mode.as_str(),
                    config.max_cost_usd,
                    config.updated_at_ms,
                ],
            )
            .context("upsert studio_worker_configs row")?;
            Ok(config)
        })
    }

    pub fn get_worker_config(
        &self,
        project_id: &str,
        role_id: &str,
    ) -> Result<Option<StudioWorkerConfig>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT project_id, role_id, provider, model, effort, acp_preset, mcp_servers_json,
                        tool_profile, approval_mode, max_cost_usd, updated_at_ms
                 FROM studio_worker_configs
                 WHERE project_id = ?1 AND role_id = ?2",
                params![project_id, role_id],
                row_to_worker_config,
            )
            .optional()
            .context("select studio_worker_configs row")
        })
    }

    pub fn list_worker_configs(&self, project_id: &str) -> Result<Vec<StudioWorkerConfig>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT project_id, role_id, provider, model, effort, acp_preset, mcp_servers_json,
                        tool_profile, approval_mode, max_cost_usd, updated_at_ms
                 FROM studio_worker_configs
                 WHERE project_id = ?1
                 ORDER BY role_id ASC",
            )?;
            let rows = stmt.query_map(params![project_id], row_to_worker_config)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .context("list studio_worker_configs")
        })
    }

    pub fn delete_worker_config(&self, project_id: &str, role_id: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let deleted = tx
                .execute(
                    "DELETE FROM studio_worker_configs WHERE project_id = ?1 AND role_id = ?2",
                    params![project_id, role_id],
                )
                .context("delete studio_worker_configs row")?;
            Ok(deleted > 0)
        })
    }

    pub fn upsert_asset(&self, input: UpsertStudioAsset) -> Result<StudioAssetRecord> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_assets (
                    id, project_id, rel_path, kind, content_sha256, size_bytes,
                    metadata_json, diagnostics_json, thumbnail_rel_path, parse_state, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(project_id, rel_path) DO UPDATE SET
                    kind = excluded.kind,
                    content_sha256 = excluded.content_sha256,
                    size_bytes = excluded.size_bytes,
                    metadata_json = excluded.metadata_json,
                    diagnostics_json = excluded.diagnostics_json,
                    thumbnail_rel_path = excluded.thumbnail_rel_path,
                    parse_state = excluded.parse_state,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    input.id,
                    input.project_id,
                    input.rel_path,
                    input.kind.as_str(),
                    input.content_sha256,
                    input.size_bytes,
                    input.metadata_json,
                    input.diagnostics_json,
                    input.thumbnail_rel_path,
                    input.parse_state.as_str(),
                    now,
                ],
            )
            .context("upsert studio_assets row")?;
            tx.query_row(
                "SELECT id, project_id, rel_path, kind, content_sha256, size_bytes,
                        metadata_json, diagnostics_json, thumbnail_rel_path, parse_state, updated_at_ms
                 FROM studio_assets
                 WHERE project_id = ?1 AND rel_path = ?2",
                params![input.project_id, input.rel_path],
                row_to_asset,
            )
            .context("reload studio_assets row")
        })
    }

    pub fn get_asset(&self, id: &str) -> Result<Option<StudioAssetRecord>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, rel_path, kind, content_sha256, size_bytes,
                        metadata_json, diagnostics_json, thumbnail_rel_path, parse_state, updated_at_ms
                 FROM studio_assets WHERE id = ?1",
                params![id],
                row_to_asset,
            )
            .optional()
            .context("select studio_assets by id")
        })
    }

    pub fn get_asset_by_path(
        &self,
        project_id: &str,
        rel_path: &str,
    ) -> Result<Option<StudioAssetRecord>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, rel_path, kind, content_sha256, size_bytes,
                        metadata_json, diagnostics_json, thumbnail_rel_path, parse_state, updated_at_ms
                 FROM studio_assets WHERE project_id = ?1 AND rel_path = ?2",
                params![project_id, rel_path],
                row_to_asset,
            )
            .optional()
            .context("select studio_assets by path")
        })
    }

    pub fn create_job(&self, input: NewStudioGenerationJob) -> Result<StudioGenerationJob> {
        let now = now_millis() as i64;
        let completed_at_ms = matches!(
            input.status,
            StudioJobStatus::Completed
                | StudioJobStatus::Failed
                | StudioJobStatus::Cancelled
                | StudioJobStatus::Interrupted
        )
        .then_some(now);
        let job = StudioGenerationJob {
            id: input.id,
            project_id: input.project_id,
            job_kind: input.job_kind,
            worker_role: input.worker_role,
            mcp_server: input.mcp_server,
            mcp_tool: input.mcp_tool,
            status: input.status,
            prompt_text: input.prompt_text,
            params_json: input.params_json,
            seed: input.seed,
            source_asset_id: input.source_asset_id,
            output_asset_id: input.output_asset_id,
            cost_usd: input.cost_usd,
            error_message: None,
            created_at_ms: now,
            completed_at_ms,
        };
        self.store.immediate(|tx| {
            let cr_id = extract_job_cr_id(&job.params_json);
            tx.execute(
                "INSERT INTO studio_generation_jobs (
                    id, project_id, job_kind, worker_role, mcp_server, mcp_tool, status,
                    prompt_text, params_json, seed, source_asset_id, output_asset_id,
                    cost_usd, error_message, created_at_ms, completed_at_ms, cr_id
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    job.id,
                    job.project_id,
                    job.job_kind.as_str(),
                    job.worker_role,
                    job.mcp_server,
                    job.mcp_tool,
                    job.status.as_str(),
                    job.prompt_text,
                    job.params_json,
                    job.seed,
                    job.source_asset_id,
                    job.output_asset_id,
                    job.cost_usd,
                    job.error_message,
                    job.created_at_ms,
                    job.completed_at_ms,
                    cr_id,
                ],
            )
            .context("insert studio_generation_jobs row")?;
            Ok(job)
        })
    }

    pub fn get_job(&self, id: &str) -> Result<Option<StudioGenerationJob>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, job_kind, worker_role, mcp_server, mcp_tool, status,
                        prompt_text, params_json, seed, source_asset_id, output_asset_id,
                        cost_usd, error_message, created_at_ms, completed_at_ms
                 FROM studio_generation_jobs WHERE id = ?1",
                params![id],
                row_to_job,
            )
            .optional()
            .context("select studio_generation_jobs by id")
        })
    }

    pub fn list_jobs(&self, project_id: &str, limit: usize) -> Result<Vec<StudioGenerationJob>> {
        let cap = limit.clamp(1, 500) as i64;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, job_kind, worker_role, mcp_server, mcp_tool, status,
                        prompt_text, params_json, seed, source_asset_id, output_asset_id,
                        cost_usd, error_message, created_at_ms, completed_at_ms
                 FROM studio_generation_jobs
                 WHERE project_id = ?1
                 ORDER BY created_at_ms DESC, id DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![project_id, cap], row_to_job)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .context("list studio_generation_jobs")
        })
    }

    pub fn update_job(
        &self,
        id: &str,
        patch: StudioGenerationJobPatch,
    ) -> Result<Option<StudioGenerationJob>> {
        self.store.immediate(|tx| {
            let existing = tx
                .query_row(
                    "SELECT id, project_id, job_kind, worker_role, mcp_server, mcp_tool, status,
                            prompt_text, params_json, seed, source_asset_id, output_asset_id,
                            cost_usd, error_message, created_at_ms, completed_at_ms
                     FROM studio_generation_jobs WHERE id = ?1",
                    params![id],
                    row_to_job,
                )
                .optional()
                .context("load studio_generation_jobs row for update")?;
            let Some(mut job) = existing else {
                return Ok(None);
            };
            if let Some(status) = patch.status {
                job.status = status;
            }
            if let Some(params_json) = patch.params_json {
                job.params_json = params_json;
            }
            if let Some(output_asset_id) = patch.output_asset_id {
                job.output_asset_id = output_asset_id;
            }
            if let Some(cost_usd) = patch.cost_usd {
                job.cost_usd = cost_usd;
            }
            if let Some(error_message) = patch.error_message {
                job.error_message = error_message;
            }
            if let Some(completed_at_ms) = patch.completed_at_ms {
                job.completed_at_ms = completed_at_ms;
            }
            let cr_id = extract_job_cr_id(&job.params_json);
            tx.execute(
                "UPDATE studio_generation_jobs
                 SET status = ?1, params_json = ?2, output_asset_id = ?3, cost_usd = ?4,
                     error_message = ?5, completed_at_ms = ?6, cr_id = ?7
                 WHERE id = ?8",
                params![
                    job.status.as_str(),
                    job.params_json,
                    job.output_asset_id,
                    job.cost_usd,
                    job.error_message,
                    job.completed_at_ms,
                    cr_id,
                    job.id,
                ],
            )
            .context("update studio_generation_jobs row")?;
            Ok(Some(job))
        })
    }

    pub fn list_jobs_for_cr(
        &self,
        project_id: &str,
        cr_id: &str,
        extra_job_ids: &[String],
    ) -> Result<Vec<StudioGenerationJob>> {
        self.store.read(|conn| {
            if extra_job_ids.is_empty() {
                let mut stmt = conn.prepare(
                    "SELECT id, project_id, job_kind, worker_role, mcp_server, mcp_tool, status,
                            prompt_text, params_json, seed, source_asset_id, output_asset_id,
                            cost_usd, error_message, created_at_ms, completed_at_ms
                     FROM studio_generation_jobs
                     WHERE project_id = ?1 AND cr_id = ?2
                     ORDER BY created_at_ms ASC, id ASC",
                )?;
                let rows = stmt.query_map(params![project_id, cr_id], row_to_job)?;
                return rows
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .context("list studio_generation_jobs for cr");
            }
            let placeholders = (0..extra_job_ids.len())
                .map(|idx| format!("?{}", idx + 3))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "SELECT id, project_id, job_kind, worker_role, mcp_server, mcp_tool, status,
                        prompt_text, params_json, seed, source_asset_id, output_asset_id,
                        cost_usd, error_message, created_at_ms, completed_at_ms
                 FROM studio_generation_jobs
                 WHERE project_id = ?1 AND (cr_id = ?2 OR id IN ({placeholders}))
                 ORDER BY created_at_ms ASC, id ASC"
            );
            let mut stmt = conn.prepare(&sql)?;
            let mut values: Vec<rusqlite::types::Value> =
                Vec::with_capacity(extra_job_ids.len() + 2);
            values.push(project_id.to_string().into());
            values.push(cr_id.to_string().into());
            for jid in extra_job_ids {
                values.push(jid.clone().into());
            }
            let rows = stmt.query_map(rusqlite::params_from_iter(values), row_to_job)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .context("list studio_generation_jobs for cr")
        })
    }

    pub fn insert_cr_log(&self, entry: &NewStudioCrLogRecord) -> Result<StudioCrLogRecord> {
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_cr_log_entries (
                    project_id, cr_id, timestamp_ms, level, source, message, job_id, subtask_id
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    entry.project_id,
                    entry.cr_id,
                    entry.timestamp_ms,
                    entry.level.as_str(),
                    entry.source,
                    entry.message,
                    entry.job_id,
                    entry.subtask_id,
                ],
            )
            .context("insert studio_cr_log_entries row")?;
            let id = tx.last_insert_rowid();
            Ok(StudioCrLogRecord {
                id,
                project_id: entry.project_id.clone(),
                cr_id: entry.cr_id.clone(),
                job_id: entry.job_id.clone(),
                subtask_id: entry.subtask_id.clone(),
                level: entry.level,
                source: entry.source.clone(),
                message: entry.message.clone(),
                timestamp_ms: entry.timestamp_ms,
            })
        })
    }

    pub fn list_cr_logs(
        &self,
        project_id: &str,
        cr_id: &str,
        limit: usize,
        before: Option<StudioCrLogCursor>,
    ) -> Result<StudioCrLogPage> {
        let cap = limit.clamp(1, 2000);
        let fetch_limit = (cap + 1) as i64;
        self.store.read(|conn| {
            let total_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM studio_cr_log_entries
                     WHERE project_id = ?1 AND cr_id = ?2",
                    params![project_id, cr_id],
                    |row| row.get(0),
                )
                .context("count studio_cr_log_entries")?;
            let mut entries = if let Some(cursor) = before {
                let mut stmt = conn.prepare(
                    "SELECT id, project_id, cr_id, job_id, subtask_id, level, source, message,
                            timestamp_ms
                     FROM studio_cr_log_entries
                     WHERE project_id = ?1 AND cr_id = ?2
                       AND (timestamp_ms < ?3 OR (timestamp_ms = ?3 AND id < ?4))
                     ORDER BY timestamp_ms DESC, id DESC
                     LIMIT ?5",
                )?;
                let rows = stmt.query_map(
                    params![
                        project_id,
                        cr_id,
                        cursor.timestamp_ms,
                        cursor.id,
                        fetch_limit
                    ],
                    row_to_cr_log,
                )?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .context("list studio_cr_log_entries before cursor")?
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, project_id, cr_id, job_id, subtask_id, level, source, message,
                            timestamp_ms
                     FROM studio_cr_log_entries
                     WHERE project_id = ?1 AND cr_id = ?2
                     ORDER BY timestamp_ms DESC, id DESC
                     LIMIT ?3",
                )?;
                let rows =
                    stmt.query_map(params![project_id, cr_id, fetch_limit], row_to_cr_log)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .context("list studio_cr_log_entries")?
            };
            let has_more = entries.len() > cap;
            if has_more {
                entries.truncate(cap);
            }
            entries.reverse();
            Ok(StudioCrLogPage {
                entries,
                has_more,
                total_count: usize::try_from(total_count).unwrap_or(0),
            })
        })
    }

    pub fn list_cr_logs_by_levels(
        &self,
        project_id: &str,
        cr_id: &str,
        levels: &[StudioCrLogLevel],
        limit: usize,
    ) -> Result<Vec<StudioCrLogRecord>> {
        if levels.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let placeholders = (0..levels.len())
            .map(|idx| format!("?{}", idx + 3))
            .collect::<Vec<_>>()
            .join(", ");
        let cap_param = levels.len() + 3;
        let sql = format!(
            "SELECT id, project_id, cr_id, job_id, subtask_id, level, source, message, timestamp_ms
             FROM studio_cr_log_entries
             WHERE project_id = ?1 AND cr_id = ?2 AND level IN ({placeholders})
             ORDER BY timestamp_ms DESC, id DESC
             LIMIT ?{cap_param}"
        );
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let mut values: Vec<rusqlite::types::Value> = Vec::with_capacity(levels.len() + 3);
            values.push(project_id.to_string().into());
            values.push(cr_id.to_string().into());
            for lvl in levels {
                values.push(lvl.as_str().to_string().into());
            }
            values.push((limit as i64).into());
            let mut rows = stmt
                .query_map(rusqlite::params_from_iter(values), row_to_cr_log)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .context("list studio_cr_log_entries by levels")?;
            rows.reverse();
            Ok(rows)
        })
    }

    pub fn delete_cr_logs(&self, project_id: &str, cr_id: &str) -> Result<usize> {
        self.store.immediate(|tx| {
            let deleted = tx
                .execute(
                    "DELETE FROM studio_cr_log_entries WHERE project_id = ?1 AND cr_id = ?2",
                    params![project_id, cr_id],
                )
                .context("delete studio_cr_log_entries for cr")?;
            Ok(deleted)
        })
    }

    pub fn delete_subtask_logs(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
    ) -> Result<usize> {
        self.store.immediate(|tx| {
            let deleted = tx
                .execute(
                    "DELETE FROM studio_cr_log_entries WHERE project_id = ?1 AND cr_id = ?2 AND subtask_id = ?3",
                    params![project_id, cr_id, subtask_id],
                )
                .context("delete studio_cr_log_entries for subtask")?;
            Ok(deleted)
        })
    }

    pub fn delete_jobs_by_ids(&self, project_id: &str, job_ids: &[String]) -> Result<usize> {
        if job_ids.is_empty() {
            return Ok(0);
        }
        let placeholders = (0..job_ids.len())
            .map(|idx| format!("?{}", idx + 2))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "DELETE FROM studio_generation_jobs WHERE project_id = ?1 AND id IN ({placeholders})"
        );
        self.store.immediate(|tx| {
            let mut values: Vec<rusqlite::types::Value> = Vec::with_capacity(job_ids.len() + 1);
            values.push(project_id.to_string().into());
            for jid in job_ids {
                values.push(jid.clone().into());
            }
            let deleted = tx
                .execute(&sql, rusqlite::params_from_iter(values))
                .context("delete studio_generation_jobs by ids")?;
            Ok(deleted)
        })
    }

    pub fn prune_routine_cr_logs_batch(
        &self,
        project_id: &str,
        eligible_cr_ids: &[String],
        cutoff_ms: i64,
        batch_size: usize,
    ) -> Result<usize> {
        if eligible_cr_ids.is_empty() || batch_size == 0 {
            return Ok(0);
        }
        let placeholders = (0..eligible_cr_ids.len())
            .map(|idx| format!("?{}", idx + 3))
            .collect::<Vec<_>>()
            .join(", ");
        let limit_param = eligible_cr_ids.len() + 3;
        let sql = format!(
            "DELETE FROM studio_cr_log_entries
             WHERE id IN (
                 SELECT id FROM studio_cr_log_entries
                 WHERE project_id = ?1
                   AND timestamp_ms < ?2
                   AND level IN ('info', 'tool', 'output')
                   AND cr_id IN ({placeholders})
                 LIMIT ?{limit_param}
             )"
        );
        self.store.immediate(|tx| {
            let mut values: Vec<rusqlite::types::Value> =
                Vec::with_capacity(eligible_cr_ids.len() + 3);
            values.push(project_id.to_string().into());
            values.push(cutoff_ms.into());
            for cr_id in eligible_cr_ids {
                values.push(cr_id.clone().into());
            }
            values.push((batch_size as i64).into());
            let deleted = tx
                .execute(&sql, rusqlite::params_from_iter(values))
                .context("prune routine studio_cr_log_entries batch")?;
            Ok(deleted)
        })
    }

    pub fn search_cr_logs(
        &self,
        project_id: &str,
        query: &str,
        cr_id: Option<&str>,
        allowed_levels: Option<&[StudioCrLogLevel]>,
        limit: usize,
    ) -> Result<Vec<StudioCrLogSearchRow>> {
        let Some(match_query) = crate::memory::fts_match_query(query) else {
            return Ok(Vec::new());
        };
        if allowed_levels.is_some_and(<[_]>::is_empty) {
            return Ok(Vec::new());
        }
        let cap = limit.clamp(1, 50) as i64;
        self.store.read(|conn| {
            let mut conditions = vec![
                "studio_cr_log_fts MATCH ?1".to_string(),
                "l.project_id = ?2".to_string(),
            ];
            let mut values: Vec<rusqlite::types::Value> =
                vec![match_query.into(), project_id.to_string().into()];
            if let Some(cid) = cr_id {
                let idx = values.len() + 1;
                conditions.push(format!("l.cr_id = ?{idx}"));
                values.push(cid.to_string().into());
            }
            if let Some(levels) = allowed_levels {
                let ph = levels
                    .iter()
                    .enumerate()
                    .map(|(i, _)| format!("?{}", values.len() + i + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                conditions.push(format!("l.level IN ({ph})"));
                for lvl in levels {
                    values.push(lvl.as_str().to_string().into());
                }
            }
            let limit_idx = values.len() + 1;
            values.push(cap.into());
            let sql = format!(
                "SELECT l.cr_id, l.level, l.source,
                        snippet(studio_cr_log_fts, 0, '', '', '...', 32),
                        l.timestamp_ms, bm25(studio_cr_log_fts) AS rank
                 FROM studio_cr_log_fts
                 JOIN studio_cr_log_entries l ON l.id = studio_cr_log_fts.rowid
                 WHERE {}
                 ORDER BY rank ASC, l.timestamp_ms DESC
                 LIMIT ?{limit_idx}",
                conditions.join(" AND ")
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(values), |row| {
                let lvl_raw: String = row.get(1)?;
                Ok(StudioCrLogSearchRow {
                    cr_id: row.get(0)?,
                    level: StudioCrLogLevel::parse_lossy(&lvl_raw),
                    source: row.get(2)?,
                    snippet: row.get(3)?,
                    timestamp_ms: row.get(4)?,
                    rank: row.get(5)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .context("search studio_cr_log_fts")
        })
    }

    pub fn upsert_history_doc(&self, doc: &UpsertStudioHistoryDoc) -> Result<()> {
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_history_docs (
                    project_id, issue_key, title, status, body, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(project_id, issue_key) DO UPDATE SET
                    title = excluded.title,
                    status = excluded.status,
                    body = excluded.body,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    doc.project_id,
                    doc.issue_key,
                    doc.title,
                    doc.status,
                    doc.body,
                    doc.updated_at_ms,
                ],
            )
            .context("upsert studio_history_docs row")?;
            Ok(())
        })
    }

    pub fn delete_missing_history_docs(
        &self,
        project_id: &str,
        present_issue_keys: &[String],
    ) -> Result<usize> {
        self.store.immediate(|tx| {
            if present_issue_keys.is_empty() {
                let deleted = tx
                    .execute(
                        "DELETE FROM studio_history_docs WHERE project_id = ?1",
                        params![project_id],
                    )
                    .context("clear studio_history_docs")?;
                return Ok(deleted);
            }
            let placeholders = (0..present_issue_keys.len())
                .map(|idx| format!("?{}", idx + 2))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "DELETE FROM studio_history_docs
                 WHERE project_id = ?1 AND issue_key NOT IN ({placeholders})"
            );
            let mut values: Vec<rusqlite::types::Value> =
                Vec::with_capacity(present_issue_keys.len() + 1);
            values.push(project_id.to_string().into());
            for key in present_issue_keys {
                values.push(key.clone().into());
            }
            let deleted = tx
                .execute(&sql, rusqlite::params_from_iter(values))
                .context("delete missing studio_history_docs")?;
            Ok(deleted)
        })
    }

    pub fn search_history_docs(
        &self,
        project_id: &str,
        query: &str,
        status: Option<&str>,
        limit: usize,
    ) -> Result<Vec<StudioHistoryDocSearchRow>> {
        let Some(match_query) = crate::memory::fts_match_query(query) else {
            return Ok(Vec::new());
        };
        let cap = limit.clamp(1, 50) as i64;
        self.store.read(|conn| {
            let mut conditions = vec![
                "studio_history_docs_fts MATCH ?1".to_string(),
                "d.project_id = ?2".to_string(),
            ];
            let mut values: Vec<rusqlite::types::Value> =
                vec![match_query.into(), project_id.to_string().into()];
            if let Some(st) = status.map(str::trim).filter(|s| !s.is_empty()) {
                let idx = values.len() + 1;
                conditions.push(format!("d.status = ?{idx}"));
                values.push(st.to_string().into());
            }
            let limit_idx = values.len() + 1;
            values.push(cap.into());
            let sql = format!(
                "SELECT d.issue_key, d.title, d.status,
                        snippet(studio_history_docs_fts, 2, '', '', '...', 32),
                        d.updated_at_ms, bm25(studio_history_docs_fts) AS rank
                 FROM studio_history_docs_fts
                 JOIN studio_history_docs d ON d.id = studio_history_docs_fts.rowid
                 WHERE {}
                 ORDER BY rank ASC, d.updated_at_ms DESC
                 LIMIT ?{limit_idx}",
                conditions.join(" AND ")
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(values), |row| {
                Ok(StudioHistoryDocSearchRow {
                    issue_key: row.get(0)?,
                    title: row.get(1)?,
                    status: row.get(2)?,
                    snippet: row.get(3)?,
                    updated_at_ms: row.get(4)?,
                    rank: row.get(5)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .context("search studio_history_docs_fts")
        })
    }

    pub fn sum_role_cost_usd(&self, project_id: &str, role_id: &str) -> Result<f64> {
        self.store.read(|conn| {
            let total: f64 = conn
                .query_row(
                    "SELECT COALESCE(SUM(cost_usd), 0.0)
                     FROM studio_generation_jobs
                     WHERE project_id = ?1 AND worker_role = ?2 AND status != ?3",
                    params![project_id, role_id, StudioJobStatus::Cancelled.as_str()],
                    |row| row.get(0),
                )
                .context("sum studio job costs")?;
            Ok(total)
        })
    }

    pub fn upsert_edge(&self, edge: StudioAssetEdge) -> Result<()> {
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_asset_edges (
                    project_id, from_asset_id, to_rel_path, to_asset_id, relation
                 ) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(from_asset_id, to_rel_path, relation) DO UPDATE SET
                    to_asset_id = excluded.to_asset_id",
                params![
                    edge.project_id,
                    edge.from_asset_id,
                    edge.to_rel_path,
                    edge.to_asset_id,
                    edge.relation.as_str(),
                ],
            )
            .context("upsert studio_asset_edges row")?;
            Ok(())
        })
    }

    pub fn list_edges_for_project(&self, project_id: &str) -> Result<Vec<StudioAssetEdge>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT project_id, from_asset_id, to_rel_path, to_asset_id, relation
                 FROM studio_asset_edges
                 WHERE project_id = ?1
                 ORDER BY from_asset_id ASC, relation ASC, to_rel_path ASC",
            )?;
            let rows = stmt.query_map(params![project_id], row_to_edge)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .context("list studio_asset_edges")
        })
    }

    pub fn list_edges_from_asset(&self, from_asset_id: &str) -> Result<Vec<StudioAssetEdge>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT project_id, from_asset_id, to_rel_path, to_asset_id, relation
                 FROM studio_asset_edges
                 WHERE from_asset_id = ?1
                 ORDER BY relation ASC, to_rel_path ASC",
            )?;
            let rows = stmt.query_map(params![from_asset_id], row_to_edge)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .context("list studio_asset_edges by asset")
        })
    }

    pub fn list_assets(
        &self,
        project_id: &str,
        kind_filter: Option<StudioAssetKind>,
    ) -> Result<Vec<StudioAssetRecord>> {
        self.store.read(|conn| match kind_filter {
            Some(kind) => {
                let mut stmt = conn.prepare(
                    "SELECT id, project_id, rel_path, kind, content_sha256, size_bytes,
                            metadata_json, diagnostics_json, thumbnail_rel_path, parse_state, updated_at_ms
                     FROM studio_assets
                     WHERE project_id = ?1 AND kind = ?2
                     ORDER BY rel_path ASC",
                )?;
                let rows = stmt.query_map(params![project_id, kind.as_str()], row_to_asset)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .context("list studio_assets by kind")
            }
            None => {
                let mut stmt = conn.prepare(
                    "SELECT id, project_id, rel_path, kind, content_sha256, size_bytes,
                            metadata_json, diagnostics_json, thumbnail_rel_path, parse_state, updated_at_ms
                     FROM studio_assets
                     WHERE project_id = ?1
                     ORDER BY rel_path ASC",
                )?;
                let rows = stmt.query_map(params![project_id], row_to_asset)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .context("list studio_assets")
            }
        })
    }

    pub fn delete_missing_assets(
        &self,
        project_id: &str,
        present_rel_paths: &[String],
    ) -> Result<Vec<String>> {
        self.store.immediate(|tx| {
            let existing: Vec<(String, String)> = {
                let mut stmt =
                    tx.prepare("SELECT id, rel_path FROM studio_assets WHERE project_id = ?1")?;
                let rows =
                    stmt.query_map(params![project_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let present: std::collections::HashSet<&str> =
                present_rel_paths.iter().map(String::as_str).collect();
            let mut removed = Vec::new();
            for (id, rel_path) in existing {
                if !present.contains(rel_path.as_str()) {
                    tx.execute("DELETE FROM studio_assets WHERE id = ?1", params![id])
                        .context("delete missing studio_assets row")?;
                    removed.push(id);
                }
            }
            Ok(removed)
        })
    }

    pub fn delete_edges_for_asset(&self, from_asset_id: &str) -> Result<usize> {
        self.store.immediate(|tx| {
            let count = tx
                .execute(
                    "DELETE FROM studio_asset_edges WHERE from_asset_id = ?1",
                    params![from_asset_id],
                )
                .context("delete studio_asset_edges for asset")?;
            Ok(count)
        })
    }

    pub fn create_eval_run(&self, input: CreateStudioEvalRun) -> Result<StudioEvalRun> {
        let now = now_millis() as i64;
        let models_json = serde_json::to_string(&input.models)?;
        let id = input.id.clone();
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_eval_runs (
                    id, project_id, suite_asset_id, git_ref, models_json,
                    status, summary_json, total_cost_usd, started_at_ms, completed_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    input.id,
                    input.project_id,
                    input.suite_asset_id,
                    input.git_ref,
                    models_json,
                    input.status.as_str(),
                    input.summary_json,
                    input.total_cost_usd,
                    now,
                    input.completed_at_ms,
                ],
            )
            .context("insert studio_eval_runs row")?;
            Ok(())
        })?;
        self.get_eval_run(&id)?
            .context("studio eval run missing after insert")
    }

    pub fn get_eval_run(&self, id: &str) -> Result<Option<StudioEvalRun>> {
        self.store.read(|conn| {
            let row = conn
                .query_row(
                    "SELECT id, project_id, suite_asset_id, git_ref, models_json,
                            status, summary_json, total_cost_usd, started_at_ms, completed_at_ms
                     FROM studio_eval_runs WHERE id = ?1",
                    params![id],
                    row_to_eval_run,
                )
                .optional()?;
            Ok(row)
        })
    }

    pub fn list_eval_runs(&self, project_id: &str, limit: usize) -> Result<Vec<StudioEvalRun>> {
        let cap = limit.clamp(1, 500) as i64;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, suite_asset_id, git_ref, models_json,
                        status, summary_json, total_cost_usd, started_at_ms, completed_at_ms
                 FROM studio_eval_runs
                 WHERE project_id = ?1
                 ORDER BY started_at_ms DESC, rowid DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![project_id, cap], row_to_eval_run)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn update_eval_run(
        &self,
        id: &str,
        patch: UpdateStudioEvalRun,
    ) -> Result<Option<StudioEvalRun>> {
        let Some(current) = self.get_eval_run(id)? else {
            return Ok(None);
        };
        let status = patch.status.unwrap_or(current.status);
        let summary_json = patch.summary_json.unwrap_or(current.summary_json);
        let total_cost_usd = patch.total_cost_usd.unwrap_or(current.total_cost_usd);
        let completed_at_ms = patch.completed_at_ms.unwrap_or(current.completed_at_ms);
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE studio_eval_runs
                 SET status = ?2, summary_json = ?3, total_cost_usd = ?4, completed_at_ms = ?5
                 WHERE id = ?1",
                params![
                    id,
                    status.as_str(),
                    summary_json,
                    total_cost_usd,
                    completed_at_ms
                ],
            )
            .context("update studio_eval_runs row")?;
            Ok(())
        })?;
        self.get_eval_run(id)
    }

    pub fn create_snapshot(&self, input: NewStudioSnapshot) -> Result<StudioSnapshotRecord> {
        let now = now_millis() as i64;
        let id = input.id.clone();
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_snapshots (
                    id, project_id, asset_id, source_kind, source_ref, image_rel_path,
                    width_px, height_px, camera_json, anim_state_json, content_sha256, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(id) DO UPDATE SET
                    image_rel_path = excluded.image_rel_path,
                    created_at_ms = excluded.created_at_ms",
                params![
                    input.id,
                    input.project_id,
                    input.asset_id,
                    input.source_kind.as_str(),
                    input.source_ref,
                    input.image_rel_path,
                    input.width_px,
                    input.height_px,
                    input.camera_json,
                    input.anim_state_json,
                    input.content_sha256,
                    now,
                ],
            )
            .context("insert studio_snapshots row")?;
            Ok(())
        })?;
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, asset_id, source_kind, source_ref, image_rel_path,
                            width_px, height_px, camera_json, anim_state_json, content_sha256,
                            created_at_ms, checkpoint_id
                     FROM studio_snapshots WHERE id = ?1",
                params![id],
                row_to_snapshot,
            )
            .map_err(Into::into)
        })
    }

    pub fn get_snapshot(&self, id: &str) -> Result<Option<StudioSnapshotRecord>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, asset_id, source_kind, source_ref, image_rel_path,
                        width_px, height_px, camera_json, anim_state_json, content_sha256,
                        created_at_ms, checkpoint_id
                 FROM studio_snapshots WHERE id = ?1",
                params![id],
                row_to_snapshot,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn set_snapshot_checkpoint(&self, id: &str, checkpoint_id: Option<&str>) -> Result<bool> {
        self.store.immediate(|tx| {
            let changed = tx.execute(
                "UPDATE studio_snapshots SET checkpoint_id = ?1 WHERE id = ?2",
                params![checkpoint_id, id],
            )?;
            Ok(changed > 0)
        })
    }

    pub fn list_snapshots(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<StudioSnapshotRecord>> {
        let cap = limit.clamp(1, 200) as i64;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, asset_id, source_kind, source_ref, image_rel_path,
                        width_px, height_px, camera_json, anim_state_json, content_sha256,
                        created_at_ms, checkpoint_id
                 FROM studio_snapshots
                 WHERE project_id = ?1
                 ORDER BY created_at_ms DESC, rowid DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![project_id, cap], row_to_snapshot)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn create_playtest_run(&self, input: NewStudioPlaytestRun) -> Result<StudioPlaytestRun> {
        let now = now_millis() as i64;
        let id = input.id.clone();
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_playtest_runs (
                    id, project_id, command_display, state, started_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    input.id,
                    input.project_id,
                    input.command_display,
                    input.state.as_str(),
                    now,
                ],
            )
            .context("insert studio_playtest_runs row")?;
            Ok(())
        })?;
        self.get_playtest_run(&id)?
            .context("playtest run missing after insert")
    }

    pub fn get_playtest_run(&self, id: &str) -> Result<Option<StudioPlaytestRun>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, command_display, state, exit_code, started_at_ms, ended_at_ms
                 FROM studio_playtest_runs WHERE id = ?1",
                params![id],
                row_to_playtest,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn finish_playtest_run(
        &self,
        id: &str,
        state: StudioPlaytestState,
        exit_code: Option<i64>,
    ) -> Result<Option<StudioPlaytestRun>> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE studio_playtest_runs
                 SET state = ?2, exit_code = ?3, ended_at_ms = ?4
                 WHERE id = ?1",
                params![id, state.as_str(), exit_code, now],
            )
            .context("update studio_playtest_runs row")?;
            Ok(())
        })?;
        self.get_playtest_run(id)
    }

    pub fn list_playtest_runs(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<StudioPlaytestRun>> {
        let cap = limit.clamp(1, 100) as i64;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, command_display, state, exit_code, started_at_ms, ended_at_ms
                 FROM studio_playtest_runs
                 WHERE project_id = ?1
                 ORDER BY started_at_ms DESC, rowid DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![project_id, cap], row_to_playtest)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
        })
    }

    pub fn upsert_project_link(&self, input: NewStudioProjectLink) -> Result<StudioProjectLink> {
        let now = now_millis() as i64;
        let roots_json = serde_json::to_string(&input.allowed_roots)?;
        let project_id = input.project_id.clone();
        let alias = input.alias.clone();
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_project_links (
                    project_id, linked_project_id, alias, allowed_roots_json,
                    pinned_sha256, read_only, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)
                 ON CONFLICT(project_id, alias) DO UPDATE SET
                    linked_project_id = excluded.linked_project_id,
                    allowed_roots_json = excluded.allowed_roots_json,
                    pinned_sha256 = excluded.pinned_sha256,
                    read_only = 1",
                params![
                    input.project_id,
                    input.linked_project_id,
                    input.alias,
                    roots_json,
                    input.pinned_sha256,
                    now,
                ],
            )
            .context("upsert studio_project_links row")?;
            Ok(())
        })?;
        self.store.read(|conn| {
            conn.query_row(
                "SELECT project_id, linked_project_id, alias, allowed_roots_json,
                            pinned_sha256, read_only, created_at_ms
                     FROM studio_project_links
                     WHERE project_id = ?1 AND alias = ?2",
                params![project_id, alias],
                row_to_project_link,
            )
            .map_err(Into::into)
        })
    }

    pub fn list_project_links(&self, project_id: &str) -> Result<Vec<StudioProjectLink>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT project_id, linked_project_id, alias, allowed_roots_json,
                        pinned_sha256, read_only, created_at_ms
                 FROM studio_project_links
                 WHERE project_id = ?1
                 ORDER BY alias ASC",
            )?;
            let rows = stmt.query_map(params![project_id], row_to_project_link)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn delete_project_link(&self, project_id: &str, alias: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let n = tx
                .execute(
                    "DELETE FROM studio_project_links WHERE project_id = ?1 AND alias = ?2",
                    params![project_id, alias],
                )
                .context("delete studio_project_links row")?;
            Ok(n > 0)
        })
    }

    pub fn upsert_project_repo(
        &self,
        input: UpsertStudioProjectRepoMount,
    ) -> Result<StudioProjectRepoMount> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_project_repos (
                    project_id, alias, root_path, access_mode, is_git_repo,
                    default_branch, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                 ON CONFLICT(project_id, alias) DO UPDATE SET
                    root_path = excluded.root_path,
                    access_mode = excluded.access_mode,
                    is_git_repo = excluded.is_git_repo,
                    default_branch = excluded.default_branch,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    input.project_id,
                    input.alias,
                    input.root_path,
                    input.access_mode.as_str(),
                    i64::from(input.is_git_repo),
                    input.default_branch,
                    now,
                ],
            )
            .context("upsert studio_project_repos row")?;
            tx.query_row(
                "SELECT project_id, alias, root_path, access_mode, is_git_repo,
                        default_branch, created_at_ms, updated_at_ms
                 FROM studio_project_repos
                 WHERE project_id = ?1 AND alias = ?2",
                params![input.project_id, input.alias],
                row_to_project_repo,
            )
            .map_err(Into::into)
        })
    }

    pub fn list_project_repos(&self, project_id: &str) -> Result<Vec<StudioProjectRepoMount>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT project_id, alias, root_path, access_mode, is_git_repo,
                        default_branch, created_at_ms, updated_at_ms
                 FROM studio_project_repos
                 WHERE project_id = ?1
                 ORDER BY alias ASC",
            )?;
            let rows = stmt.query_map(params![project_id], row_to_project_repo)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn get_project_repo(
        &self,
        project_id: &str,
        alias: &str,
    ) -> Result<Option<StudioProjectRepoMount>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT project_id, alias, root_path, access_mode, is_git_repo,
                        default_branch, created_at_ms, updated_at_ms
                 FROM studio_project_repos
                 WHERE project_id = ?1 AND alias = ?2",
                params![project_id, alias],
                row_to_project_repo,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn delete_project_repo(&self, project_id: &str, alias: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let n = tx
                .execute(
                    "DELETE FROM studio_project_repos WHERE project_id = ?1 AND alias = ?2",
                    params![project_id, alias],
                )
                .context("delete studio_project_repos row")?;
            Ok(n > 0)
        })
    }

    pub fn increment_constitution_version(&self, project_id: &str) -> Result<i64> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE studio_projects
                 SET constitution_version = constitution_version + 1, updated_at_ms = ?1
                 WHERE id = ?2",
                params![now, project_id],
            )?;
            let version: i64 = tx.query_row(
                "SELECT constitution_version FROM studio_projects WHERE id = ?1",
                params![project_id],
                |row| row.get(0),
            )?;
            Ok(version)
        })
    }

    pub fn update_project_governance(
        &self,
        project_id: &str,
        project_max_cost_usd: Option<Option<f64>>,
        role_tier_models_json: Option<String>,
    ) -> Result<Option<StudioProject>> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            let existing = tx
                .query_row(
                    "SELECT id, root_path, name, studio_kind, modules_json, target_runtime,
                            manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms,
                            project_max_cost_usd, role_tier_models_json, constitution_version,
                            network_policy_json, automation_policy_json, log_retention_days_info
                     FROM studio_projects WHERE id = ?1",
                    params![project_id],
                    row_to_project,
                )
                .optional()?;
            let Some(mut project) = existing else {
                return Ok(None);
            };
            if let Some(cap) = project_max_cost_usd {
                project.project_max_cost_usd = cap;
            }
            if let Some(tiers) = role_tier_models_json {
                project.role_tier_models_json = tiers;
            }
            project.updated_at_ms = now;
            tx.execute(
                "UPDATE studio_projects
                 SET project_max_cost_usd = ?1, role_tier_models_json = ?2, updated_at_ms = ?3
                 WHERE id = ?4",
                params![
                    project.project_max_cost_usd,
                    project.role_tier_models_json,
                    project.updated_at_ms,
                    project_id,
                ],
            )?;
            Ok(Some(project))
        })
    }

    pub fn set_project_network_policy(
        &self,
        project_id: &str,
        policy: &StudioNetworkPolicy,
    ) -> Result<Option<StudioProject>> {
        self.update_project(
            project_id,
            StudioProjectPatch {
                network_policy: Some(Some(policy.clone())),
                ..Default::default()
            },
        )
    }

    pub fn set_project_automation_policy(
        &self,
        project_id: &str,
        policy: &StudioAutomationPolicy,
    ) -> Result<Option<StudioProject>> {
        self.update_project(
            project_id,
            StudioProjectPatch {
                automation_policy: Some(Some(policy.clone().normalized())),
                ..Default::default()
            },
        )
    }

    pub fn set_project_log_retention(
        &self,
        project_id: &str,
        days: Option<u32>,
    ) -> Result<Option<StudioProject>> {
        self.update_project(
            project_id,
            StudioProjectPatch {
                log_retention_days_info: Some(days.map(|d| d.clamp(1, 3650))),
                ..Default::default()
            },
        )
    }

    pub fn create_permission_request(
        &self,
        input: NewStudioPermissionRequest,
    ) -> Result<StudioPermissionRequest> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            let existing = tx
                .query_row(
                    "SELECT id, project_id, thread_id, role_id, kind, target, reason,
                            status, decision_note, created_at_ms, updated_at_ms
                     FROM studio_permission_requests
                     WHERE project_id = ?1 AND kind = ?2 AND target = ?3 AND status = 'pending'
                     LIMIT 1",
                    params![input.project_id, input.kind.as_str(), input.target],
                    row_to_permission_request,
                )
                .optional()?;
            if let Some(mut req) = existing {
                if !input.reason.trim().is_empty() {
                    req.reason = input.reason;
                }
                req.role_id = input.role_id;
                if input.thread_id.is_some() {
                    req.thread_id = input.thread_id;
                }
                req.updated_at_ms = now;
                tx.execute(
                    "UPDATE studio_permission_requests
                     SET role_id = ?1, thread_id = ?2, reason = ?3, updated_at_ms = ?4
                     WHERE id = ?5",
                    params![
                        req.role_id,
                        req.thread_id,
                        req.reason,
                        req.updated_at_ms,
                        req.id
                    ],
                )?;
                return Ok(req);
            }
            let req = StudioPermissionRequest {
                id: input.id,
                project_id: input.project_id,
                thread_id: input.thread_id,
                role_id: input.role_id,
                kind: input.kind,
                target: input.target,
                reason: input.reason,
                status: StudioPermissionStatus::Pending,
                decision_note: None,
                created_at_ms: now,
                updated_at_ms: now,
            };
            tx.execute(
                "INSERT INTO studio_permission_requests (
                    id, project_id, thread_id, role_id, kind, target, reason,
                    status, decision_note, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', NULL, ?8, ?9)",
                params![
                    req.id,
                    req.project_id,
                    req.thread_id,
                    req.role_id,
                    req.kind.as_str(),
                    req.target,
                    req.reason,
                    req.created_at_ms,
                    req.updated_at_ms,
                ],
            )?;
            Ok(req)
        })
    }

    pub fn list_permission_requests(
        &self,
        project_id: &str,
        status: Option<StudioPermissionStatus>,
    ) -> Result<Vec<StudioPermissionRequest>> {
        self.store.read(|conn| {
            if let Some(status) = status {
                let mut stmt = conn.prepare(
                    "SELECT id, project_id, thread_id, role_id, kind, target, reason,
                            status, decision_note, created_at_ms, updated_at_ms
                     FROM studio_permission_requests
                     WHERE project_id = ?1 AND status = ?2
                     ORDER BY created_at_ms DESC, id ASC",
                )?;
                let rows = stmt.query_map(
                    params![project_id, status.as_str()],
                    row_to_permission_request,
                )?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(Into::into)
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, project_id, thread_id, role_id, kind, target, reason,
                            status, decision_note, created_at_ms, updated_at_ms
                     FROM studio_permission_requests
                     WHERE project_id = ?1
                     ORDER BY created_at_ms DESC, id ASC",
                )?;
                let rows = stmt.query_map(params![project_id], row_to_permission_request)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(Into::into)
            }
        })
    }

    pub fn get_permission_request(&self, id: &str) -> Result<Option<StudioPermissionRequest>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, thread_id, role_id, kind, target, reason,
                        status, decision_note, created_at_ms, updated_at_ms
                 FROM studio_permission_requests WHERE id = ?1",
                params![id],
                row_to_permission_request,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn decide_permission_request(
        &self,
        id: &str,
        status: StudioPermissionStatus,
        decision_note: Option<&str>,
    ) -> Result<Option<StudioPermissionRequest>> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            let existing = tx
                .query_row(
                    "SELECT id, project_id, thread_id, role_id, kind, target, reason,
                            status, decision_note, created_at_ms, updated_at_ms
                     FROM studio_permission_requests WHERE id = ?1",
                    params![id],
                    row_to_permission_request,
                )
                .optional()?;
            let Some(mut req) = existing else {
                return Ok(None);
            };
            req.status = status;
            req.decision_note = decision_note
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            req.updated_at_ms = now;
            tx.execute(
                "UPDATE studio_permission_requests
                 SET status = ?1, decision_note = ?2, updated_at_ms = ?3
                 WHERE id = ?4",
                params![
                    req.status.as_str(),
                    req.decision_note,
                    req.updated_at_ms,
                    req.id
                ],
            )?;
            Ok(Some(req))
        })
    }

    pub fn create_thread(&self, input: NewStudioThread) -> Result<StudioThread> {
        let now = now_millis() as i64;
        let thread = StudioThread {
            id: input.id,
            project_id: input.project_id,
            kind: input.kind,
            role_id: input.role_id,
            change_request_id: input.change_request_id,
            session_id: input.session_id,
            title: input.title,
            status: input.status,
            worktree_path: input.worktree_path,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_threads (
                    id, project_id, kind, role_id, change_request_id, session_id,
                    title, status, worktree_path, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    thread.id,
                    thread.project_id,
                    thread.kind.as_str(),
                    thread.role_id,
                    thread.change_request_id,
                    thread.session_id,
                    thread.title,
                    thread.status.as_str(),
                    thread.worktree_path,
                    thread.created_at_ms,
                    thread.updated_at_ms,
                ],
            )?;
            Ok(thread)
        })
    }

    pub fn get_thread(&self, id: &str) -> Result<Option<StudioThread>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, kind, role_id, change_request_id, session_id,
                        title, status, worktree_path, created_at_ms, updated_at_ms
                 FROM studio_threads WHERE id = ?1",
                params![id],
                row_to_thread,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_thread_by_session(&self, session_id: &str) -> Result<Option<StudioThread>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id, project_id, kind, role_id, change_request_id, session_id,
                        title, status, worktree_path, created_at_ms, updated_at_ms
                 FROM studio_threads WHERE session_id = ?1 LIMIT 1",
                params![session_id],
                row_to_thread,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_threads(&self, project_id: &str) -> Result<Vec<StudioThread>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, kind, role_id, change_request_id, session_id,
                        title, status, worktree_path, created_at_ms, updated_at_ms
                 FROM studio_threads
                 WHERE project_id = ?1
                 ORDER BY updated_at_ms DESC, id ASC",
            )?;
            let rows = stmt.query_map(params![project_id], row_to_thread)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn update_thread(
        &self,
        id: &str,
        patch: StudioThreadPatch,
    ) -> Result<Option<StudioThread>> {
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            let existing = tx
                .query_row(
                    "SELECT id, project_id, kind, role_id, change_request_id, session_id,
                            title, status, worktree_path, created_at_ms, updated_at_ms
                     FROM studio_threads WHERE id = ?1",
                    params![id],
                    row_to_thread,
                )
                .optional()?;
            let Some(mut thread) = existing else {
                return Ok(None);
            };
            if let Some(kind) = patch.kind {
                thread.kind = kind;
            }
            if let Some(role_id) = patch.role_id {
                thread.role_id = role_id;
            }
            if let Some(session_id) = patch.session_id {
                thread.session_id = session_id;
            }
            if let Some(title) = patch.title {
                thread.title = title;
            }
            if let Some(status) = patch.status {
                thread.status = status;
            }
            if let Some(worktree_path) = patch.worktree_path {
                thread.worktree_path = worktree_path;
            }
            thread.updated_at_ms = now;
            tx.execute(
                "UPDATE studio_threads
                 SET kind = ?1, role_id = ?2, session_id = ?3, title = ?4, status = ?5, worktree_path = ?6, updated_at_ms = ?7
                 WHERE id = ?8",
                params![
                    thread.kind.as_str(),
                    thread.role_id,
                    thread.session_id,
                    thread.title,
                    thread.status.as_str(),
                    thread.worktree_path,
                    thread.updated_at_ms,
                    id,
                ],
            )?;
            Ok(Some(thread))
        })
    }

    pub fn delete_thread(&self, id: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let changed = tx.execute("DELETE FROM studio_threads WHERE id = ?1", params![id])?;
            Ok(changed > 0)
        })
    }
}

fn sql_conv_error(col: usize, err: anyhow::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        col,
        rusqlite::types::Type::Text,
        Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            err.to_string(),
        )),
    )
}

fn row_to_project(row: &Row<'_>) -> rusqlite::Result<StudioProject> {
    let kind_raw: String = row.get(3)?;
    let modules_raw: String = row.get(4)?;
    let studio_kind = StudioKind::parse(&kind_raw).map_err(|err| sql_conv_error(3, err))?;
    let modules: Vec<StudioModule> = serde_json::from_str(&modules_raw)
        .map_err(|err| sql_conv_error(4, anyhow::anyhow!("invalid modules_json: {err}")))?;
    let network_raw: Option<String> = row.get(13)?;
    let network_policy = match network_raw {
        Some(raw) if !raw.trim().is_empty() => Some(serde_json::from_str(&raw).map_err(|err| {
            sql_conv_error(13, anyhow::anyhow!("invalid network_policy_json: {err}"))
        })?),
        _ => None,
    };
    let automation_raw: Option<String> = row.get(14)?;
    let automation_policy = match automation_raw {
        Some(raw) if !raw.trim().is_empty() => Some(serde_json::from_str(&raw).map_err(|err| {
            sql_conv_error(14, anyhow::anyhow!("invalid automation_policy_json: {err}"))
        })?),
        _ => None,
    };
    let retention_raw: Option<i64> = row.get(15)?;
    let log_retention_days_info = retention_raw.and_then(|v| u32::try_from(v).ok());
    Ok(StudioProject {
        id: row.get(0)?,
        root_path: row.get(1)?,
        name: row.get(2)?,
        studio_kind,
        modules,
        target_runtime: row.get(5)?,
        manifest_sha256: row.get(6)?,
        last_indexed_at_ms: row.get(7)?,
        created_at_ms: row.get(8)?,
        updated_at_ms: row.get(9)?,
        project_max_cost_usd: row.get(10)?,
        role_tier_models_json: row.get(11)?,
        constitution_version: row.get(12)?,
        network_policy,
        automation_policy,
        log_retention_days_info,
    })
}

fn extract_job_cr_id(params_json: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(params_json)
        .ok()?
        .get("changeRequestId")?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn row_to_cr_log(row: &Row<'_>) -> rusqlite::Result<StudioCrLogRecord> {
    let level_raw: String = row.get(5)?;
    Ok(StudioCrLogRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        cr_id: row.get(2)?,
        job_id: row.get(3)?,
        subtask_id: row.get(4)?,
        level: StudioCrLogLevel::parse_lossy(&level_raw),
        source: row.get(6)?,
        message: row.get(7)?,
        timestamp_ms: row.get(8)?,
    })
}

fn row_to_permission_request(row: &Row<'_>) -> rusqlite::Result<StudioPermissionRequest> {
    let kind_raw: String = row.get(4)?;
    let status_raw: String = row.get(7)?;
    let kind = StudioPermissionKind::parse(&kind_raw).map_err(|err| sql_conv_error(4, err))?;
    let status =
        StudioPermissionStatus::parse(&status_raw).map_err(|err| sql_conv_error(7, err))?;
    Ok(StudioPermissionRequest {
        id: row.get(0)?,
        project_id: row.get(1)?,
        thread_id: row.get(2)?,
        role_id: row.get(3)?,
        kind,
        target: row.get(5)?,
        reason: row.get(6)?,
        status,
        decision_note: row.get(8)?,
        created_at_ms: row.get(9)?,
        updated_at_ms: row.get(10)?,
    })
}

fn row_to_worker_config(row: &Row<'_>) -> rusqlite::Result<StudioWorkerConfig> {
    let mcp_raw: String = row.get(6)?;
    let profile_raw: String = row.get(7)?;
    let approval_raw: String = row.get(8)?;
    let mcp_servers: Vec<String> = serde_json::from_str(&mcp_raw)
        .map_err(|err| sql_conv_error(6, anyhow::anyhow!("invalid mcp_servers_json: {err}")))?;
    let tool_profile =
        StudioToolProfile::parse(&profile_raw).map_err(|err| sql_conv_error(7, err))?;
    let approval_mode =
        StudioApprovalMode::parse(&approval_raw).map_err(|err| sql_conv_error(8, err))?;
    Ok(StudioWorkerConfig {
        project_id: row.get(0)?,
        role_id: row.get(1)?,
        provider: row.get(2)?,
        model: row.get(3)?,
        effort: row.get(4)?,
        acp_preset: row.get(5)?,
        mcp_servers,
        tool_profile,
        approval_mode,
        max_cost_usd: row.get(9)?,
        updated_at_ms: row.get(10)?,
    })
}

fn row_to_asset(row: &Row<'_>) -> rusqlite::Result<StudioAssetRecord> {
    let kind_raw: String = row.get(3)?;
    let state_raw: String = row.get(9)?;
    let kind = StudioAssetKind::parse(&kind_raw).map_err(|err| sql_conv_error(3, err))?;
    let parse_state = StudioParseState::parse(&state_raw).map_err(|err| sql_conv_error(9, err))?;
    Ok(StudioAssetRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        rel_path: row.get(2)?,
        kind,
        content_sha256: row.get(4)?,
        size_bytes: row.get(5)?,
        metadata_json: row.get(6)?,
        diagnostics_json: row.get(7)?,
        thumbnail_rel_path: row.get(8)?,
        parse_state,
        updated_at_ms: row.get(10)?,
    })
}

fn row_to_job(row: &Row<'_>) -> rusqlite::Result<StudioGenerationJob> {
    let kind_raw: String = row.get(2)?;
    let status_raw: String = row.get(6)?;
    let job_kind = StudioJobKind::parse(&kind_raw).map_err(|err| sql_conv_error(2, err))?;
    let status = StudioJobStatus::parse(&status_raw).map_err(|err| sql_conv_error(6, err))?;
    Ok(StudioGenerationJob {
        id: row.get(0)?,
        project_id: row.get(1)?,
        job_kind,
        worker_role: row.get(3)?,
        mcp_server: row.get(4)?,
        mcp_tool: row.get(5)?,
        status,
        prompt_text: row.get(7)?,
        params_json: row.get(8)?,
        seed: row.get(9)?,
        source_asset_id: row.get(10)?,
        output_asset_id: row.get(11)?,
        cost_usd: row.get(12)?,
        error_message: row.get(13)?,
        created_at_ms: row.get(14)?,
        completed_at_ms: row.get(15)?,
    })
}

fn row_to_edge(row: &Row<'_>) -> rusqlite::Result<StudioAssetEdge> {
    let relation_raw: String = row.get(4)?;
    let relation =
        StudioEdgeRelation::parse(&relation_raw).map_err(|err| sql_conv_error(4, err))?;
    Ok(StudioAssetEdge {
        project_id: row.get(0)?,
        from_asset_id: row.get(1)?,
        to_rel_path: row.get(2)?,
        to_asset_id: row.get(3)?,
        relation,
    })
}

fn row_to_eval_run(row: &Row<'_>) -> rusqlite::Result<StudioEvalRun> {
    let models_json: String = row.get(4)?;
    let models: Vec<String> = serde_json::from_str(&models_json).unwrap_or_default();
    let status_raw: String = row.get(5)?;
    let status = StudioEvalStatus::parse(&status_raw).map_err(|err| sql_conv_error(5, err))?;
    Ok(StudioEvalRun {
        id: row.get(0)?,
        project_id: row.get(1)?,
        suite_asset_id: row.get(2)?,
        git_ref: row.get(3)?,
        models,
        status,
        summary_json: row.get(6)?,
        total_cost_usd: row.get(7)?,
        started_at_ms: row.get(8)?,
        completed_at_ms: row.get(9)?,
    })
}

fn row_to_snapshot(row: &Row<'_>) -> rusqlite::Result<StudioSnapshotRecord> {
    let source_raw: String = row.get(3)?;
    let source_kind =
        StudioSnapshotSource::parse(&source_raw).map_err(|err| sql_conv_error(3, err))?;
    Ok(StudioSnapshotRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        asset_id: row.get(2)?,
        source_kind,
        source_ref: row.get(4)?,
        image_rel_path: row.get(5)?,
        width_px: row.get(6)?,
        height_px: row.get(7)?,
        camera_json: row.get(8)?,
        anim_state_json: row.get(9)?,
        content_sha256: row.get(10)?,
        created_at_ms: row.get(11)?,
        checkpoint_id: row.get(12)?,
    })
}

fn row_to_thread(row: &Row<'_>) -> rusqlite::Result<StudioThread> {
    let kind_raw: String = row.get(2)?;
    let status_raw: String = row.get(7)?;
    let kind = StudioThreadKind::parse(&kind_raw).map_err(|err| sql_conv_error(2, err))?;
    let status = StudioThreadStatus::parse(&status_raw).map_err(|err| sql_conv_error(7, err))?;
    Ok(StudioThread {
        id: row.get(0)?,
        project_id: row.get(1)?,
        kind,
        role_id: row.get(3)?,
        change_request_id: row.get(4)?,
        session_id: row.get(5)?,
        title: row.get(6)?,
        status,
        worktree_path: row.get(8)?,
        created_at_ms: row.get(9)?,
        updated_at_ms: row.get(10)?,
    })
}

fn row_to_playtest(row: &Row<'_>) -> rusqlite::Result<StudioPlaytestRun> {
    let state_raw: String = row.get(3)?;
    let state = StudioPlaytestState::parse(&state_raw).map_err(|err| sql_conv_error(3, err))?;
    Ok(StudioPlaytestRun {
        id: row.get(0)?,
        project_id: row.get(1)?,
        command_display: row.get(2)?,
        state,
        exit_code: row.get(4)?,
        started_at_ms: row.get(5)?,
        ended_at_ms: row.get(6)?,
    })
}

fn row_to_project_link(row: &Row<'_>) -> rusqlite::Result<StudioProjectLink> {
    let roots_raw: String = row.get(3)?;
    let allowed_roots: Vec<String> = serde_json::from_str(&roots_raw).unwrap_or_default();
    let ro: i64 = row.get(5)?;
    Ok(StudioProjectLink {
        project_id: row.get(0)?,
        linked_project_id: row.get(1)?,
        alias: row.get(2)?,
        allowed_roots,
        pinned_sha256: row.get(4)?,
        read_only: ro != 0,
        created_at_ms: row.get(6)?,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioEvalRun {
    pub id: String,
    pub project_id: String,
    pub suite_asset_id: Option<String>,
    pub git_ref: Option<String>,
    pub models: Vec<String>,
    pub status: StudioEvalStatus,
    pub summary_json: String,
    pub total_cost_usd: Option<f64>,
    pub started_at_ms: i64,
    pub completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CreateStudioEvalRun {
    pub id: String,
    pub project_id: String,
    pub suite_asset_id: Option<String>,
    pub git_ref: Option<String>,
    pub models: Vec<String>,
    pub status: StudioEvalStatus,
    pub summary_json: String,
    pub total_cost_usd: Option<f64>,
    pub completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateStudioEvalRun {
    pub status: Option<StudioEvalStatus>,
    pub summary_json: Option<String>,
    pub total_cost_usd: Option<Option<f64>>,
    pub completed_at_ms: Option<Option<i64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioSnapshotRecord {
    pub id: String,
    pub project_id: String,
    pub asset_id: Option<String>,
    pub source_kind: StudioSnapshotSource,
    pub source_ref: Option<String>,
    pub image_rel_path: String,
    pub width_px: i64,
    pub height_px: i64,
    pub camera_json: Option<String>,
    pub anim_state_json: Option<String>,
    pub content_sha256: String,
    pub created_at_ms: i64,
    #[serde(default)]
    pub checkpoint_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioThread {
    pub id: String,
    pub project_id: String,
    pub kind: StudioThreadKind,
    pub role_id: Option<String>,
    pub change_request_id: Option<String>,
    pub session_id: Option<String>,
    pub title: String,
    pub status: StudioThreadStatus,
    pub worktree_path: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioThread {
    pub id: String,
    pub project_id: String,
    pub kind: StudioThreadKind,
    pub role_id: Option<String>,
    pub change_request_id: Option<String>,
    pub session_id: Option<String>,
    pub title: String,
    pub status: StudioThreadStatus,
    pub worktree_path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioThreadPatch {
    pub kind: Option<StudioThreadKind>,
    pub role_id: Option<Option<String>>,
    pub session_id: Option<Option<String>>,
    pub title: Option<String>,
    pub status: Option<StudioThreadStatus>,
    pub worktree_path: Option<Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioSnapshot {
    pub id: String,
    pub project_id: String,
    pub asset_id: Option<String>,
    pub source_kind: StudioSnapshotSource,
    pub source_ref: Option<String>,
    pub image_rel_path: String,
    pub width_px: i64,
    pub height_px: i64,
    pub camera_json: Option<String>,
    pub anim_state_json: Option<String>,
    pub content_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioPlaytestRun {
    pub id: String,
    pub project_id: String,
    pub command_display: String,
    pub state: StudioPlaytestState,
    pub exit_code: Option<i64>,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioPlaytestRun {
    pub id: String,
    pub project_id: String,
    pub command_display: String,
    pub state: StudioPlaytestState,
}

studio_enum!(StudioRepoAccessMode {
    None => "none",
    ReadOnly => "read_only",
    ReadWrite => "read_write",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioProjectRepoMount {
    pub project_id: String,
    pub alias: String,
    pub root_path: String,
    pub access_mode: StudioRepoAccessMode,
    pub is_git_repo: bool,
    pub default_branch: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpsertStudioProjectRepoMount {
    pub project_id: String,
    pub alias: String,
    pub root_path: String,
    pub access_mode: StudioRepoAccessMode,
    pub is_git_repo: bool,
    pub default_branch: Option<String>,
}

fn row_to_project_repo(row: &Row<'_>) -> rusqlite::Result<StudioProjectRepoMount> {
    let raw_mode: String = row.get(3)?;
    let access_mode = StudioRepoAccessMode::parse(&raw_mode).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, err.into())
    })?;
    Ok(StudioProjectRepoMount {
        project_id: row.get(0)?,
        alias: row.get(1)?,
        root_path: row.get(2)?,
        access_mode,
        is_git_repo: row.get::<_, i64>(4)? != 0,
        default_branch: row.get(5)?,
        created_at_ms: row.get(6)?,
        updated_at_ms: row.get(7)?,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioProjectLink {
    pub project_id: String,
    pub linked_project_id: String,
    pub alias: String,
    pub allowed_roots: Vec<String>,
    pub pinned_sha256: Option<String>,
    pub read_only: bool,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioProjectLink {
    pub project_id: String,
    pub linked_project_id: String,
    pub alias: String,
    pub allowed_roots: Vec<String>,
    pub pinned_sha256: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_v21_project_crud_and_job_recovery() {
        let store = Store::open(":memory:").unwrap();
        let version: i64 = store
            .read(|conn| {
                conn.pragma_query_value(None, "user_version", |row| row.get(0))
                    .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(version, 26);

        let expected_tables = [
            "studio_projects",
            "studio_project_links",
            "studio_project_repos",
            "studio_worker_configs",
            "studio_assets",
            "studio_generation_jobs",
            "studio_cr_log_entries",
            "studio_cr_log_fts",
            "studio_history_docs",
            "studio_history_docs_fts",
            "studio_asset_edges",
            "studio_eval_runs",
            "studio_snapshots",
            "studio_playtest_runs",
            "studio_threads",
            "studio_permission_requests",
        ];
        for table in expected_tables {
            let exists: i64 = store
                .read(|conn| {
                    conn.query_row(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                        params![table],
                        |row| row.get(0),
                    )
                    .map_err(Into::into)
                })
                .unwrap();
            assert_eq!(exists, 1, "missing table {table}");
        }

        let created = store
            .studio()
            .create_project(NewStudioProject {
                id: "proj-1".to_string(),
                root_path: "/tmp/studio/starlight".to_string(),
                name: "Starlight".to_string(),
                studio_kind: StudioKind::Game,
                modules: vec![StudioModule::Game, StudioModule::Video, StudioModule::Audio],
                target_runtime: Some("ts_threejs".to_string()),
                manifest_sha256: Some("abc123".to_string()),
            })
            .unwrap();
        assert_eq!(created.modules.len(), 3);

        assert!(
            store
                .studio()
                .create_project(NewStudioProject {
                    id: "proj-dup".to_string(),
                    root_path: "/tmp/studio/starlight".to_string(),
                    name: "Dup".to_string(),
                    studio_kind: StudioKind::Game,
                    modules: vec![StudioModule::Game],
                    target_runtime: None,
                    manifest_sha256: None,
                })
                .is_err()
        );

        let fetched = store.studio().get_project("proj-1").unwrap().unwrap();
        assert_eq!(fetched.studio_kind, StudioKind::Game);
        assert_eq!(
            fetched.modules,
            vec![StudioModule::Game, StudioModule::Video, StudioModule::Audio]
        );
        assert_eq!(
            store
                .studio()
                .get_project_by_root("/tmp/studio/starlight")
                .unwrap()
                .unwrap()
                .id,
            "proj-1"
        );

        let updated = store
            .studio()
            .update_project(
                "proj-1",
                StudioProjectPatch {
                    name: Some("Starlight Launch".to_string()),
                    modules: Some(vec![StudioModule::Game, StudioModule::Design]),
                    ..Default::default()
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(updated.name, "Starlight Launch");
        assert_eq!(
            updated.modules,
            vec![StudioModule::Game, StudioModule::Design]
        );
        assert_eq!(store.studio().list_projects().unwrap().len(), 1);

        store
            .immediate(|tx| {
                tx.execute(
                    "INSERT INTO studio_generation_jobs (
                        id, project_id, job_kind, worker_role, status, prompt_text,
                        params_json, created_at_ms
                     ) VALUES ('job-1', 'proj-1', 'generate', 'artist-2d', 'running', 'hero', '{}', 1000)",
                    [],
                )?;
                tx.execute(
                    "INSERT INTO studio_generation_jobs (
                        id, project_id, job_kind, worker_role, status, prompt_text,
                        params_json, created_at_ms
                     ) VALUES ('job-2', 'proj-1', 'generate', 'artist-2d', 'completed', 'done', '{}', 1000)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let recovered = store.studio().recover_interrupted_jobs().unwrap();
        assert_eq!(recovered, 1);

        let job1_status: String = store
            .read(|conn| {
                conn.query_row(
                    "SELECT status FROM studio_generation_jobs WHERE id = 'job-1'",
                    [],
                    |row| row.get(0),
                )
                .map_err(Into::into)
            })
            .unwrap();
        let job2_status: String = store
            .read(|conn| {
                conn.query_row(
                    "SELECT status FROM studio_generation_jobs WHERE id = 'job-2'",
                    [],
                    |row| row.get(0),
                )
                .map_err(Into::into)
            })
            .unwrap();
        assert_eq!(job1_status, "interrupted");
        assert_eq!(job2_status, "completed");

        assert!(store.studio().delete_project("proj-1").unwrap());
        assert!(store.studio().get_project("proj-1").unwrap().is_none());
        assert!(!store.studio().delete_project("proj-1").unwrap());
    }

    #[test]
    fn worker_configs_jobs_assets_and_edges_round_trip() {
        let store = Store::open(":memory:").unwrap();
        let repo = store.studio();
        repo.create_project(NewStudioProject {
            id: "proj-w".to_string(),
            root_path: "/tmp/studio/w".to_string(),
            name: "Worker Test".to_string(),
            studio_kind: StudioKind::Game,
            modules: vec![StudioModule::Game],
            target_runtime: Some("ts_threejs".to_string()),
            manifest_sha256: None,
        })
        .unwrap();

        let cfg = repo
            .upsert_worker_config(UpsertStudioWorkerConfig {
                project_id: "proj-w".to_string(),
                role_id: "artist-2d".to_string(),
                provider: Some("openai".to_string()),
                model: Some("gpt-5".to_string()),
                effort: Some("high".to_string()),
                acp_preset: Some("claude".to_string()),
                mcp_servers: vec!["image-gen".to_string(), "comfyui".to_string()],
                tool_profile: StudioToolProfile::Creative,
                approval_mode: StudioApprovalMode::Ask,
                max_cost_usd: Some(3.0),
            })
            .unwrap();
        assert_eq!(cfg.acp_preset.as_deref(), Some("claude"));
        assert_eq!(cfg.mcp_servers.len(), 2);
        assert_eq!(repo.list_worker_configs("proj-w").unwrap().len(), 1);
        let reloaded_cfg = repo
            .get_worker_config("proj-w", "artist-2d")
            .unwrap()
            .unwrap();
        assert_eq!(reloaded_cfg.approval_mode, StudioApprovalMode::Ask);
        assert_eq!(reloaded_cfg.acp_preset.as_deref(), Some("claude"));

        let src = repo
            .upsert_asset(UpsertStudioAsset {
                id: "asset-src".to_string(),
                project_id: "proj-w".to_string(),
                rel_path: "assets/concepts/hero.png".to_string(),
                kind: StudioAssetKind::Concept,
                content_sha256: "sha-src".to_string(),
                size_bytes: 128,
                metadata_json: "{}".to_string(),
                diagnostics_json: "[]".to_string(),
                thumbnail_rel_path: None,
                parse_state: StudioParseState::Ok,
            })
            .unwrap();
        let out = repo
            .upsert_asset(UpsertStudioAsset {
                id: "asset-out".to_string(),
                project_id: "proj-w".to_string(),
                rel_path: "assets/models/hero.glb".to_string(),
                kind: StudioAssetKind::Model3d,
                content_sha256: "sha-out".to_string(),
                size_bytes: 512,
                metadata_json: "{}".to_string(),
                diagnostics_json: "[]".to_string(),
                thumbnail_rel_path: None,
                parse_state: StudioParseState::Ok,
            })
            .unwrap();

        let job = repo
            .create_job(NewStudioGenerationJob {
                id: "job-a".to_string(),
                project_id: "proj-w".to_string(),
                job_kind: StudioJobKind::Generate,
                worker_role: "artist-2d".to_string(),
                mcp_server: Some("image-gen".to_string()),
                mcp_tool: Some("generate".to_string()),
                status: StudioJobStatus::Completed,
                prompt_text: "hero turnaround".to_string(),
                params_json: "{}".to_string(),
                seed: Some("42".to_string()),
                source_asset_id: Some(src.id.clone()),
                output_asset_id: Some(out.id.clone()),
                cost_usd: Some(0.25),
            })
            .unwrap();
        assert_eq!(job.seed.as_deref(), Some("42"));
        assert!((repo.sum_role_cost_usd("proj-w", "artist-2d").unwrap() - 0.25).abs() < 1e-6);

        let cancelled = repo
            .update_job(
                "job-a",
                StudioGenerationJobPatch {
                    status: Some(StudioJobStatus::Cancelled),
                    ..Default::default()
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(cancelled.status, StudioJobStatus::Cancelled);
        assert_eq!(repo.sum_role_cost_usd("proj-w", "artist-2d").unwrap(), 0.0);

        repo.upsert_edge(StudioAssetEdge {
            project_id: "proj-w".to_string(),
            from_asset_id: src.id.clone(),
            to_rel_path: out.rel_path.clone(),
            to_asset_id: Some(out.id.clone()),
            relation: StudioEdgeRelation::ConceptOf,
        })
        .unwrap();
        assert_eq!(repo.list_edges_for_project("proj-w").unwrap().len(), 1);
        assert_eq!(repo.list_edges_from_asset(&src.id).unwrap().len(), 1);

        let eval = repo
            .create_eval_run(CreateStudioEvalRun {
                id: "eval-1".to_string(),
                project_id: "proj-w".to_string(),
                suite_asset_id: None,
                git_ref: Some("HEAD".to_string()),
                models: vec!["openai/gpt-5".to_string()],
                status: StudioEvalStatus::Running,
                summary_json: "{}".to_string(),
                total_cost_usd: Some(0.02),
                completed_at_ms: None,
            })
            .unwrap();
        assert_eq!(eval.status, StudioEvalStatus::Running);
        let done = repo
            .update_eval_run(
                "eval-1",
                UpdateStudioEvalRun {
                    status: Some(StudioEvalStatus::Completed),
                    summary_json: Some(r#"{"pass_rate":1.0}"#.to_string()),
                    total_cost_usd: Some(Some(0.03)),
                    completed_at_ms: Some(Some(2000)),
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(done.status, StudioEvalStatus::Completed);
        assert_eq!(repo.list_eval_runs("proj-w", 10).unwrap().len(), 1);
    }

    #[test]
    fn cr_logs_and_jobs_persist_past_global_200_job_window() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("studio.db");
        {
            let store = Store::open(&db_path).unwrap();
            let repo = store.studio();
            repo.create_project(NewStudioProject {
                id: "proj-logs".to_string(),
                root_path: "/tmp/proj-logs".to_string(),
                name: "Logs".to_string(),
                studio_kind: StudioKind::Dev,
                modules: vec![StudioModule::Dev],
                target_runtime: None,
                manifest_sha256: None,
            })
            .unwrap();
            repo.create_job(NewStudioGenerationJob {
                id: "job-target".to_string(),
                project_id: "proj-logs".to_string(),
                job_kind: StudioJobKind::Generate,
                worker_role: "dev".to_string(),
                mcp_server: None,
                mcp_tool: None,
                status: StudioJobStatus::Completed,
                prompt_text: "target".to_string(),
                params_json: r#"{"changeRequestId":"cr-target"}"#.to_string(),
                seed: None,
                source_asset_id: None,
                output_asset_id: None,
                cost_usd: None,
            })
            .unwrap();
            for i in 0..5 {
                repo.insert_cr_log(&NewStudioCrLogRecord {
                    project_id: "proj-logs".to_string(),
                    cr_id: "cr-target".to_string(),
                    job_id: Some("job-target".to_string()),
                    subtask_id: None,
                    level: if i == 2 {
                        StudioCrLogLevel::Decision
                    } else {
                        StudioCrLogLevel::Info
                    },
                    source: "dev".to_string(),
                    message: format!("entry-{i}"),
                    timestamp_ms: 1000 + i,
                })
                .unwrap();
            }
            for i in 0..220 {
                repo.create_job(NewStudioGenerationJob {
                    id: format!("job-other-{i:03}"),
                    project_id: "proj-logs".to_string(),
                    job_kind: StudioJobKind::Generate,
                    worker_role: "dev".to_string(),
                    mcp_server: None,
                    mcp_tool: None,
                    status: StudioJobStatus::Completed,
                    prompt_text: "other".to_string(),
                    params_json: format!(r#"{{"changeRequestId":"cr-other-{i}"}}"#),
                    seed: None,
                    source_asset_id: None,
                    output_asset_id: None,
                    cost_usd: None,
                })
                .unwrap();
            }
        }

        let reopened = Store::open(&db_path).unwrap();
        let repo = reopened.studio();
        let jobs = repo
            .list_jobs_for_cr("proj-logs", "cr-target", &[])
            .unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].id, "job-target");

        let page1 = repo
            .list_cr_logs("proj-logs", "cr-target", 2, None)
            .unwrap();
        assert_eq!(page1.total_count, 5);
        assert!(page1.has_more);
        assert_eq!(
            page1
                .entries
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>(),
            vec!["entry-3", "entry-4"]
        );

        let cursor = StudioCrLogCursor {
            timestamp_ms: page1.entries[0].timestamp_ms,
            id: page1.entries[0].id,
        };
        let page2 = repo
            .list_cr_logs("proj-logs", "cr-target", 10, Some(cursor))
            .unwrap();
        assert!(!page2.has_more);
        assert_eq!(
            page2
                .entries
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>(),
            vec!["entry-0", "entry-1", "entry-2"]
        );
    }
}
