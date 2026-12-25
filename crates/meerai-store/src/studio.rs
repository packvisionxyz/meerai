use anyhow::{Context, Result, bail};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;

macro_rules! studio_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(raw: &str) -> Result<Self> {
                match raw.trim().to_ascii_lowercase().as_str() {
                    $($text => Ok(Self::$variant),)+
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
    AiDev => "ai_dev",
    Motion => "motion",
    Spatial3d => "spatial_3d",
    ComicStory => "comic_story",
    CourseDocs => "course_docs",
    Custom => "custom",
});

studio_enum!(StudioModule {
    Game => "game",
    Video => "video",
    Audio => "audio",
    Design => "design",
    AiDev => "ai_dev",
    Motion => "motion",
    Spatial3d => "spatial_3d",
    ComicStory => "comic_story",
    CourseDocs => "course_docs",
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

studio_enum!(StudioReviewStatus {
    Open => "open",
    ChangesRequested => "changes_requested",
    Approved => "approved",
    Resolved => "resolved",
});

studio_enum!(StudioReviewSeverity {
    Note => "note",
    Minor => "minor",
    Major => "major",
    Blocker => "blocker",
});

studio_enum!(StudioAnchorKind {
    Image2d => "image_2d",
    SpriteFrame => "sprite_frame",
    SpinePose => "spine_pose",
    ScreenNode => "screen_node",
    Camera3d => "camera_3d",
    MapCoord => "map_coord",
    PhysicsBody => "physics_body",
    VideoFrame => "video_frame",
    AudioRegion => "audio_region",
    DesignNode => "design_node",
    EvalCase => "eval_case",
});

studio_enum!(StudioAuthorKind {
    Operator => "operator",
    Agent => "agent",
});

studio_enum!(StudioPlaytestState {
    Running => "running",
    Exited => "exited",
    Failed => "failed",
    Cancelled => "cancelled",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioProject {
    pub id: String,
    pub root_path: String,
    pub name: String,
    pub studio_kind: StudioKind,
    pub modules: Vec<StudioModule>,
    pub target_runtime: Option<String>,
    pub manifest_sha256: Option<String>,
    pub last_indexed_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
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
    pub last_indexed_at_ms: Option<Option<i64>>,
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
            last_indexed_at_ms: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO studio_projects (
                    id, root_path, name, studio_kind, modules_json, target_runtime,
                    manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, ?9)",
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
                        manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms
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
                        manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms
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
                        manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms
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
                            manifest_sha256, last_indexed_at_ms, created_at_ms, updated_at_ms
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
            if let Some(last_indexed_at_ms) = patch.last_indexed_at_ms {
                project.last_indexed_at_ms = last_indexed_at_ms;
            }
            project.updated_at_ms = now;
            let modules_json = serde_json::to_string(&project.modules)
                .context("serialize studio project modules")?;
            tx.execute(
                "UPDATE studio_projects
                 SET name = ?1, studio_kind = ?2, modules_json = ?3, target_runtime = ?4,
                     manifest_sha256 = ?5, last_indexed_at_ms = ?6, updated_at_ms = ?7
                 WHERE id = ?8",
                params![
                    project.name,
                    project.studio_kind.as_str(),
                    modules_json,
                    project.target_runtime,
                    project.manifest_sha256,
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
    })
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
        assert_eq!(version, 21);

        let expected_tables = [
            "studio_projects",
            "studio_project_links",
            "studio_worker_configs",
            "studio_assets",
            "studio_generation_jobs",
            "studio_asset_edges",
            "studio_eval_runs",
            "studio_snapshots",
            "studio_reviews",
            "studio_review_comments",
            "studio_playtest_runs",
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
                target_runtime: Some("threejs_webgpu".to_string()),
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
}
