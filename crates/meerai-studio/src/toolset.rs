use std::collections::HashSet;

use meerai_core::{
    EffectClass, LazyToolset, ToolDefinition, ToolError, ToolOutput, Toolset, async_trait,
};
use meerai_store::{StudioAnchorKind, StudioModule, StudioReviewSeverity};
use meerai_studio_core::extended::{
    parse_comic_book, parse_course_doc, validate_comic_book, validate_course_doc,
};
use serde_json::{Value, json};

use crate::engine::StudioEngine;

pub struct StudioToolset {
    engine: StudioEngine,
    project_id: String,
    modules: HashSet<StudioModule>,
}

impl StudioToolset {
    pub fn new(engine: StudioEngine, project_id: impl Into<String>) -> Self {
        let project_id = project_id.into();
        let modules = engine
            .get_project(&project_id)
            .map(|p| p.modules.into_iter().collect())
            .unwrap_or_default();
        Self {
            engine,
            project_id,
            modules,
        }
    }

    pub fn with_modules(
        engine: StudioEngine,
        project_id: impl Into<String>,
        modules: impl IntoIterator<Item = StudioModule>,
    ) -> Self {
        Self {
            engine,
            project_id: project_id.into(),
            modules: modules.into_iter().collect(),
        }
    }

    fn has_module(&self, module: StudioModule) -> bool {
        self.modules.contains(&module)
    }

    fn all_definitions(&self) -> Vec<ToolDefinition> {
        let mut defs = vec![
            tool_def(
                "studio_reindex",
                "Reindex project assets and rebuild dependency edges.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_list_assets",
                "List indexed assets in the active studio project.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_list_links",
                "List read-only links to other studio projects.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_link_project",
                "Link another studio project in read-only mode.",
                json!({
                    "type": "object",
                    "properties": {
                        "linked_project_id": {"type": "string"},
                        "alias": {"type": "string"},
                        "allowed_roots": {"type": "array", "items": {"type": "string"}},
                        "pinned_sha256": {"type": "string"}
                    },
                    "required": ["linked_project_id", "alias", "allowed_roots"]
                }),
            ),
            tool_def(
                "studio_list_reviews",
                "List review pins in the active studio project.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ),
            tool_def(
                "studio_create_review",
                "Create an anchored review pin for an asset.",
                json!({
                    "type": "object",
                    "properties": {
                        "asset_id": {"type": "string"},
                        "title": {"type": "string"},
                        "severity": {"type": "string"},
                        "anchor_kind": {"type": "string"},
                        "anchor_json": {"type": "string"}
                    },
                    "required": ["asset_id", "title", "anchor_kind"]
                }),
            ),
        ];

        if self.has_module(StudioModule::Game) {
            defs.push(tool_def(
                "studio_spine_eval",
                "Evaluate a Spine 4.2 skeleton pose at a timestamp.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_spine": {"type": "string"},
                        "animation": {"type": "string"},
                        "time_s": {"type": "number"}
                    },
                    "required": ["raw_spine"]
                }),
            ));
            defs.push(tool_def(
                "studio_physics_step",
                "Step a deterministic physics world forward.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_physics": {"type": "string"},
                        "ticks": {"type": "integer"},
                        "dt": {"type": "number"}
                    },
                    "required": ["raw_physics"]
                }),
            ));
        }

        if self.has_module(StudioModule::Video) {
            defs.push(tool_def(
                "studio_timeline_otio",
                "Export a studio timeline document to OTIO JSON.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_timeline": {"type": "string"}
                    },
                    "required": ["raw_timeline"]
                }),
            ));
        }

        if self.has_module(StudioModule::Audio) {
            defs.push(tool_def(
                "studio_audio_bounce",
                "Bounce a DAW project spec to WAV with LUFS metrics.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_daw": {"type": "string"}
                    },
                    "required": ["raw_daw"]
                }),
            ));
        }

        if self.has_module(StudioModule::Design) {
            defs.push(tool_def(
                "studio_design_audit",
                "Run WCAG contrast and layout checks on a design doc.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_design": {"type": "string"},
                        "raw_tokens": {"type": "string"}
                    },
                    "required": ["raw_design"]
                }),
            ));
        }

        if self.has_module(StudioModule::AiDev) {
            defs.push(tool_def(
                "studio_a2a_validate",
                "Validate an A2A agent card JSON document.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_card": {"type": "string"}
                    },
                    "required": ["raw_card"]
                }),
            ));
        }

        if self.has_module(StudioModule::Motion) {
            defs.push(tool_def(
                "studio_motion_reframe",
                "Reframe a motion composition to an aspect ratio.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_motion": {"type": "string"},
                        "aspect": {"type": "string"}
                    },
                    "required": ["raw_motion", "aspect"]
                }),
            ));
        }

        if self.has_module(StudioModule::Spatial3d) {
            defs.push(tool_def(
                "studio_list_snapshots",
                "List captured 3D turntable and viewport snapshots.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
            ));
        }

        if self.has_module(StudioModule::ComicStory) {
            defs.push(tool_def(
                "studio_comic_validate",
                "Validate comic book panels and character references.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_comic": {"type": "string"}
                    },
                    "required": ["raw_comic"]
                }),
            ));
        }

        if self.has_module(StudioModule::CourseDocs) {
            defs.push(tool_def(
                "studio_course_validate",
                "Validate course lessons and quiz answer indexes.",
                json!({
                    "type": "object",
                    "properties": {
                        "raw_course": {"type": "string"}
                    },
                    "required": ["raw_course"]
                }),
            ));
        }

        defs
    }
}

pub fn studio_lazy_toolset(engine: StudioEngine, project_id: impl Into<String>) -> LazyToolset {
    LazyToolset::new(Box::new(StudioToolset::new(engine, project_id)))
}

fn tool_def(name: &str, description: &str, parameters: Value) -> ToolDefinition {
    ToolDefinition {
        r#type: "function".to_string(),
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

#[async_trait]
impl Toolset for StudioToolset {
    fn name(&self) -> String {
        "studio".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        self.all_definitions()
    }

    fn contain(&self, fn_name: &str) -> bool {
        self.all_definitions().iter().any(|d| d.name == fn_name)
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        match fn_name {
            "studio_reindex" | "studio_link_project" | "studio_create_review" => EffectClass::Write,
            _ => EffectClass::Read,
        }
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if !self.contain(fn_name) {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        let parsed: Value = if args.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(args)?
        };
        let result: Result<Value, String> = match fn_name {
            "studio_reindex" => self
                .engine
                .reindex_project(&self.project_id)
                .map(|s| {
                    json!({
                        "project_id": s.project_id,
                        "indexed_count": s.indexed_count,
                        "removed_count": s.removed_count,
                        "warning_count": s.warning_count,
                        "error_count": s.error_count,
                    })
                })
                .map_err(|e| e.to_string()),
            "studio_list_assets" => self
                .engine
                .list_assets(&self.project_id, None)
                .map(|items| json!({ "count": items.len(), "assets": items }))
                .map_err(|e| e.to_string()),
            "studio_list_links" => self
                .engine
                .list_project_links(&self.project_id)
                .map(|links| json!({ "links": links }))
                .map_err(|e| e.to_string()),
            "studio_link_project" => {
                let linked_id = parsed
                    .get("linked_project_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let alias = parsed
                    .get("alias")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let roots = parsed
                    .get("allowed_roots")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let pinned = parsed
                    .get("pinned_sha256")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                self.engine
                    .create_project_link(&self.project_id, linked_id, alias, roots, pinned)
                    .map(|link| json!({ "link": link }))
                    .map_err(|e| e.to_string())
            }
            "studio_list_reviews" => self
                .engine
                .list_reviews(&self.project_id, None)
                .map(|reviews| json!({ "reviews": reviews }))
                .map_err(|e| e.to_string()),
            "studio_create_review" => {
                let asset_id = parsed
                    .get("asset_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let title = parsed
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let severity = parsed
                    .get("severity")
                    .and_then(Value::as_str)
                    .and_then(|s| StudioReviewSeverity::parse(s).ok())
                    .unwrap_or(StudioReviewSeverity::Note);
                let anchor_kind = parsed
                    .get("anchor_kind")
                    .and_then(Value::as_str)
                    .unwrap_or("image_2d");
                let anchor_kind =
                    StudioAnchorKind::parse(anchor_kind).map_err(|e| ToolError::Unknown(e))?;
                let anchor_json = parsed
                    .get("anchor_json")
                    .and_then(Value::as_str)
                    .unwrap_or("{}");
                self.engine
                    .create_review(
                        &self.project_id,
                        asset_id,
                        None,
                        title,
                        severity,
                        anchor_kind,
                        anchor_json,
                    )
                    .map(|review| json!({ "review": review }))
                    .map_err(|e| e.to_string())
            }
            "studio_spine_eval" => {
                let raw = parsed
                    .get("raw_spine")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let anim = parsed.get("animation").and_then(Value::as_str);
                let time_s = parsed.get("time_s").and_then(Value::as_f64).unwrap_or(0.0);
                self.engine
                    .evaluate_project_spine(&self.project_id, raw, anim, time_s)
                    .map(|pose| serde_json::to_value(pose).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
            }
            "studio_physics_step" => {
                let raw = parsed
                    .get("raw_physics")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let ticks = parsed.get("ticks").and_then(Value::as_u64).unwrap_or(60) as u32;
                let dt = parsed
                    .get("dt")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0 / 60.0) as f32;
                self.engine
                    .simulate_project_physics(&self.project_id, raw, ticks, dt)
                    .map(|res| serde_json::to_value(res).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
            }
            "studio_timeline_otio" => {
                let raw = parsed
                    .get("raw_timeline")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                self.engine
                    .export_timeline_otio(&self.project_id, None, Some(raw))
                    .map(|otio_json| json!({ "otio_json": otio_json }))
                    .map_err(|e| e.to_string())
            }
            "studio_audio_bounce" => {
                let raw = parsed
                    .get("raw_daw")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                self.engine
                    .bounce_daw_project(&self.project_id, None, Some(raw), None)
                    .map(|out| {
                        json!({
                            "wav_size_bytes": out.wav_size_bytes,
                            "sha256": out.sha256,
                            "integrated_lufs": out.analysis.integrated_lufs,
                            "true_peak_dbtp": out.analysis.true_peak_dbtp,
                        })
                    })
                    .map_err(|e| e.to_string())
            }
            "studio_design_audit" => {
                let raw_design = parsed
                    .get("raw_design")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let raw_tokens = parsed.get("raw_tokens").and_then(Value::as_str);
                self.engine
                    .audit_design_doc(
                        &self.project_id,
                        meerai_studio_core::design::WcagTarget::Aa,
                        None,
                        Some(raw_design),
                        None,
                        raw_tokens,
                    )
                    .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
            }
            "studio_a2a_validate" => {
                let raw = parsed
                    .get("raw_card")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                self.engine
                    .validate_a2a_card(&self.project_id, None, Some(raw))
                    .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
            }
            "studio_motion_reframe" => {
                let raw = parsed
                    .get("raw_motion")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let aspect = parsed
                    .get("aspect")
                    .and_then(Value::as_str)
                    .unwrap_or("9:16");
                self.engine
                    .reframe_motion_project(&self.project_id, None, Some(raw), aspect)
                    .map(|report| serde_json::to_value(report).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
            }
            "studio_comic_validate" => {
                let raw = parsed
                    .get("raw_comic")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                parse_comic_book(raw)
                    .map(|doc| serde_json::to_value(validate_comic_book(&doc)).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
            }
            "studio_course_validate" => {
                let raw = parsed
                    .get("raw_course")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                parse_course_doc(raw)
                    .map(|doc| serde_json::to_value(validate_course_doc(&doc)).unwrap_or(json!({})))
                    .map_err(|e| e.to_string())
            }
            "studio_list_snapshots" => self
                .engine
                .store()
                .studio()
                .list_snapshots(&self.project_id, 50)
                .map(|snaps| json!({ "snapshots": snaps }))
                .map_err(|e| e.to_string()),
            other => Err(format!("unknown studio tool '{other}'")),
        };
        match result {
            Ok(val) => Ok(ToolOutput::Text(val.to_string())),
            Err(msg) => Ok(ToolOutput::Fail(msg)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Arc;

    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::{Store, StudioAuthorKind, StudioKind, StudioReviewStatus};
    use meerai_studio_core::kernel::sha256_hex;

    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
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
    }

    fn test_engine() -> StudioEngine {
        let store = Store::open(":memory:").unwrap();
        StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap()
    }

    #[test]
    fn links_enforce_read_only_root_and_sha_and_reviews_round_trip() {
        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        let design_dir = dir_b.path().join("assets/design");
        fs::create_dir_all(&design_dir).unwrap();
        let token_path = design_dir.join("tokens.json");
        let token_bytes = br#"{"color":"ok"}"#;
        fs::write(&token_path, token_bytes).unwrap();
        let outside_path = dir_b.path().join("secret.txt");
        fs::write(&outside_path, b"nope").unwrap();

        let engine = test_engine();
        let proj_a = engine
            .create_project(CreateStudioProjectInput {
                name: "Game A".to_string(),
                root_path: dir_a.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let proj_b = engine
            .create_project(CreateStudioProjectInput {
                name: "Design B".to_string(),
                root_path: dir_b.path().to_path_buf(),
                template_id: "design".to_string(),
                studio_kind: Some(StudioKind::Design),
                modules: Some(vec![StudioModule::Design]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        assert!(
            engine
                .create_project_link(
                    &proj_a.id,
                    &proj_a.id,
                    "self",
                    vec!["assets".to_string()],
                    None,
                )
                .is_err()
        );

        let good_sha = sha256_hex(token_bytes);
        let link = engine
            .create_project_link(
                &proj_a.id,
                &proj_b.id,
                "brand",
                vec!["assets/design".to_string()],
                Some(good_sha),
            )
            .unwrap();
        assert!(link.read_only);
        assert_eq!(
            engine
                .read_linked_asset_readonly(&proj_a.id, "brand", "assets/design/tokens.json")
                .unwrap(),
            token_bytes
        );
        assert!(
            engine
                .read_linked_asset_readonly(&proj_a.id, "brand", "secret.txt")
                .is_err()
        );
        assert!(
            engine
                .read_linked_asset_readonly(&proj_a.id, "brand", "assets/design/../secret.txt")
                .is_err()
        );

        fs::write(&token_path, br#"{"color":"tampered"}"#).unwrap();
        assert!(
            engine
                .read_linked_asset_readonly(&proj_a.id, "brand", "assets/design/tokens.json")
                .is_err()
        );

        engine
            .store()
            .studio()
            .upsert_asset(meerai_store::UpsertStudioAsset {
                id: "asset-1".to_string(),
                project_id: proj_a.id.clone(),
                rel_path: "assets/hero.png".to_string(),
                kind: meerai_store::StudioAssetKind::Concept,
                content_sha256: "sha-1".to_string(),
                size_bytes: 16,
                metadata_json: "{}".to_string(),
                diagnostics_json: "[]".to_string(),
                thumbnail_rel_path: None,
                parse_state: meerai_store::StudioParseState::Ok,
            })
            .unwrap();

        let rev = engine
            .create_review(
                &proj_a.id,
                "asset-1",
                None,
                "Check rim light",
                StudioReviewSeverity::Major,
                StudioAnchorKind::Camera3d,
                r#"{"yaw":30}"#,
            )
            .unwrap();
        let rev = engine
            .update_review_status(&proj_a.id, &rev.id, StudioReviewStatus::ChangesRequested)
            .unwrap();
        assert_eq!(rev.status, StudioReviewStatus::ChangesRequested);
        engine
            .add_review_comment(&proj_a.id, &rev.id, StudioAuthorKind::Operator, "Fix seam.")
            .unwrap();
        assert_eq!(
            engine
                .list_review_comments(&proj_a.id, &rev.id)
                .unwrap()
                .len(),
            1
        );

        let diff = engine
            .diff_snapshots_rgba8(&proj_a.id, 2, 2, &[0; 16], &[255; 16], 5)
            .unwrap();
        assert_eq!(diff.changed_pixels, 4);
    }

    #[test]
    fn toolset_filters_by_active_modules_and_wraps_lazy() {
        let dir = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Comic".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "comic_story".to_string(),
                studio_kind: Some(StudioKind::ComicStory),
                modules: Some(vec![StudioModule::ComicStory]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let ts = StudioToolset::new(engine.clone(), &proj.id);
        assert!(ts.contain("studio_reindex"));
        assert!(ts.contain("studio_comic_validate"));
        assert!(!ts.contain("studio_spine_eval"));
        assert!(!ts.contain("studio_audio_bounce"));
        for def in ts.definition() {
            assert!(
                def.description.len() <= 160,
                "description too long for {}",
                def.name
            );
        }

        let lazy = studio_lazy_toolset(engine, &proj.id);
        assert_eq!(lazy.name(), "studio");
    }
}
