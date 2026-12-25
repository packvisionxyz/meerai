use std::fs;
use std::path::{Component, Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use meerai_core::env::now_millis;
use meerai_store::{
    StudioAssetEdge, StudioAssetKind, StudioAssetRecord, StudioEdgeRelation, StudioParseState,
    StudioProjectPatch, UpsertStudioAsset,
};
use meerai_studio_core::ai_dev::{
    audit_mcp_tool_budgets, parse_a2a_card, parse_eval_suite, parse_mcp_spec, parse_otel_trace,
    parse_prompt_yaml, summarize_otel_trace, validate_a2a_card,
};
use meerai_studio_core::audio::{
    inspect_wav_header, parse_daw_project, parse_sfx_bank, validate_sfx_bank,
};
use meerai_studio_core::design::{parse_design_doc, parse_design_tokens};
use meerai_studio_core::graph::{parse_graph, validate_graph};
use meerai_studio_core::kernel::{MAX_ASSET_BYTES, parse_manifest, sha256_hex};
use meerai_studio_core::screen::parse_screen_doc;
use meerai_studio_core::sprite::{
    AtlasPackOutput, AtlasPackRequest, SpriteSliceRect, inspect_png_header, pack_atlas,
    parse_aseprite_json, slice_uniform_grid,
};
use meerai_studio_core::timeline::parse_timeline;

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioIndexSummary {
    pub project_id: String,
    pub indexed_count: usize,
    pub removed_count: usize,
    pub warning_count: usize,
    pub error_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudioGraphData {
    pub project_id: String,
    pub assets: Vec<StudioAssetRecord>,
    pub edges: Vec<StudioAssetEdge>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeAssetFile {
    pub path: PathBuf,
    pub content_type: &'static str,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioDocumentData {
    pub project_id: String,
    pub asset_id: String,
    pub rel_path: String,
    pub content: String,
    pub sha256: String,
}

impl StudioEngine {
    pub fn reindex_project(&self, project_id: &str) -> Result<StudioIndexSummary, StudioError> {
        let project = self.get_project(project_id)?;
        let root = fs::canonicalize(&project.root_path)?;
        let ignore_globs = self
            .read_manifest(project_id)
            .ok()
            .map(|doc| doc.manifest.ignore_globs)
            .unwrap_or_default();
        let ignore_set = build_globset(&ignore_globs);

        let mut walker = WalkBuilder::new(&root);
        walker.follow_links(false).hidden(false).git_ignore(true);

        let mut present_paths = Vec::new();
        let mut indexed_count = 0usize;
        let mut warning_count = 0usize;
        let mut error_count = 0usize;

        for entry_res in walker.build() {
            let Ok(entry) = entry_res else {
                continue;
            };
            let path = entry.path();
            if entry.file_type().is_some_and(|ft| ft.is_symlink()) {
                continue;
            }
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(rel) = path.strip_prefix(&root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.starts_with(".git/")
                || rel_str == ".git"
                || is_sensitive_rel_path(&rel_str)
                || ignore_set.is_match(&rel_str)
            {
                continue;
            }
            let Some(kind) = classify_asset_kind(&rel_str) else {
                continue;
            };
            let Ok(meta) = fs::symlink_metadata(path) else {
                continue;
            };
            if meta.len() > MAX_ASSET_BYTES {
                continue;
            }
            let Ok(bytes) = fs::read(path) else {
                continue;
            };
            let sha = sha256_hex(&bytes);
            let (metadata_json, diagnostics_json, parse_state, edges) =
                inspect_asset(kind, &rel_str, &bytes);
            if parse_state == StudioParseState::Warning {
                warning_count += 1;
            } else if parse_state == StudioParseState::Error {
                error_count += 1;
            }

            let asset_id = self
                .store()
                .studio()
                .get_asset_by_path(project_id, &rel_str)?
                .map(|existing| existing.id)
                .unwrap_or_else(|| deterministic_asset_id(project_id, &rel_str));
            let record = self.store().studio().upsert_asset(UpsertStudioAsset {
                id: asset_id,
                project_id: project_id.to_string(),
                rel_path: rel_str.clone(),
                kind,
                content_sha256: sha,
                size_bytes: bytes.len() as i64,
                metadata_json,
                diagnostics_json,
                thumbnail_rel_path: None,
                parse_state,
            })?;
            let _ = self.store().studio().delete_edges_for_asset(&record.id)?;
            for (to_rel_path, relation) in edges {
                let to_asset_id = self
                    .store()
                    .studio()
                    .get_asset_by_path(project_id, &to_rel_path)?
                    .map(|target| target.id);
                self.store().studio().upsert_edge(StudioAssetEdge {
                    project_id: project_id.to_string(),
                    from_asset_id: record.id.clone(),
                    to_rel_path,
                    to_asset_id,
                    relation,
                })?;
            }
            present_paths.push(rel_str);
            indexed_count += 1;
            self.emit(StudioEvent::AssetIndexed {
                project_id: project_id.to_string(),
                asset_id: record.id,
            });
        }

        let removed_ids = self
            .store()
            .studio()
            .delete_missing_assets(project_id, &present_paths)?;
        let removed_count = removed_ids.len();
        for asset_id in removed_ids {
            self.emit(StudioEvent::AssetRemoved {
                project_id: project_id.to_string(),
                asset_id,
            });
        }

        self.store().studio().update_project(
            project_id,
            StudioProjectPatch {
                last_indexed_at_ms: Some(Some(now_millis() as i64)),
                ..Default::default()
            },
        )?;

        Ok(StudioIndexSummary {
            project_id: project_id.to_string(),
            indexed_count,
            removed_count,
            warning_count,
            error_count,
        })
    }

    pub fn list_assets(
        &self,
        project_id: &str,
        kind_filter: Option<StudioAssetKind>,
    ) -> Result<Vec<StudioAssetRecord>, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(self.store().studio().list_assets(project_id, kind_filter)?)
    }

    pub fn get_asset(
        &self,
        project_id: &str,
        asset_id: &str,
    ) -> Result<StudioAssetRecord, StudioError> {
        let asset = self
            .store()
            .studio()
            .get_asset(asset_id)?
            .filter(|a| a.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio asset '{asset_id}'")))?;
        Ok(asset)
    }

    pub fn get_graph(&self, project_id: &str) -> Result<StudioGraphData, StudioError> {
        let _ = self.get_project(project_id)?;
        let assets = self.store().studio().list_assets(project_id, None)?;
        let edges = self.store().studio().list_edges_for_project(project_id)?;
        Ok(StudioGraphData {
            project_id: project_id.to_string(),
            assets,
            edges,
        })
    }

    pub fn resolve_safe_asset_file(
        &self,
        project_id: &str,
        asset_id: &str,
    ) -> Result<SafeAssetFile, StudioError> {
        let project = self.get_project(project_id)?;
        let asset = self.get_asset(project_id, asset_id)?;
        resolve_safe_path(&project.root_path, &asset.rel_path)
    }

    pub fn read_asset_document(
        &self,
        project_id: &str,
        asset_id: &str,
    ) -> Result<StudioDocumentData, StudioError> {
        let asset = self.get_asset(project_id, asset_id)?;
        let safe = self.resolve_safe_asset_file(project_id, asset_id)?;
        let content = fs::read_to_string(&safe.path)
            .map_err(|_| StudioError::InvalidInput("asset is not valid UTF-8 text".to_string()))?;
        let sha256 = sha256_hex(content.as_bytes());
        Ok(StudioDocumentData {
            project_id: project_id.to_string(),
            asset_id: asset.id,
            rel_path: asset.rel_path,
            content,
            sha256,
        })
    }

    pub fn update_asset_document(
        &self,
        project_id: &str,
        asset_id: &str,
        content: &str,
        base_sha256: Option<&str>,
    ) -> Result<StudioDocumentData, StudioError> {
        let asset = self.get_asset(project_id, asset_id)?;
        let safe = self.resolve_safe_asset_file(project_id, asset_id)?;
        let current_bytes = fs::read(&safe.path)?;
        let current_sha = sha256_hex(&current_bytes);
        if let Some(expected) = base_sha256
            && current_sha != expected
        {
            return Err(StudioError::Conflict(
                "asset document changed on disk (base_sha256 mismatch)".to_string(),
            ));
        }
        write_file_atomic(&safe.path, content.as_bytes())?;
        let next_sha = sha256_hex(content.as_bytes());
        let (metadata_json, diagnostics_json, parse_state, _) =
            inspect_asset(asset.kind, &asset.rel_path, content.as_bytes());
        self.store().studio().upsert_asset(UpsertStudioAsset {
            id: asset.id.clone(),
            project_id: project_id.to_string(),
            rel_path: asset.rel_path.clone(),
            kind: asset.kind,
            content_sha256: next_sha.clone(),
            size_bytes: content.len() as i64,
            metadata_json,
            diagnostics_json,
            thumbnail_rel_path: asset.thumbnail_rel_path,
            parse_state,
        })?;
        self.emit(StudioEvent::AssetIndexed {
            project_id: project_id.to_string(),
            asset_id: asset.id.clone(),
        });
        Ok(StudioDocumentData {
            project_id: project_id.to_string(),
            asset_id: asset.id,
            rel_path: asset.rel_path,
            content: content.to_string(),
            sha256: next_sha,
        })
    }

    pub fn pack_project_atlas(
        &self,
        project_id: &str,
        req: &AtlasPackRequest,
    ) -> Result<AtlasPackOutput, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(pack_atlas(req)?)
    }

    pub fn slice_project_spritesheet(
        &self,
        project_id: &str,
        sheet_w: u32,
        sheet_h: u32,
        cell_w: u32,
        cell_h: u32,
        margin: u32,
        spacing: u32,
    ) -> Result<Vec<SpriteSliceRect>, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(slice_uniform_grid(
            sheet_w, sheet_h, cell_w, cell_h, margin, spacing,
        )?)
    }
}

pub fn resolve_safe_path(root_path: &str, rel_path: &str) -> Result<SafeAssetFile, StudioError> {
    if rel_path.contains('\0') || is_sensitive_rel_path(rel_path) {
        return Err(StudioError::Forbidden(
            "access to sensitive or invalid path is forbidden".to_string(),
        ));
    }
    let rel = Path::new(rel_path);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(StudioError::Forbidden(
            "path traversal is forbidden".to_string(),
        ));
    }
    let canonical_root = fs::canonicalize(root_path)?;
    let joined = canonical_root.join(rel);
    let meta = fs::symlink_metadata(&joined)
        .map_err(|_| StudioError::NotFound(format!("asset file '{rel_path}'")))?;
    if meta.file_type().is_symlink() {
        return Err(StudioError::Forbidden(
            "symlink asset access is forbidden".to_string(),
        ));
    }
    let canonical_target = fs::canonicalize(&joined)?;
    if !canonical_target.starts_with(&canonical_root) {
        return Err(StudioError::Forbidden(
            "asset path escapes project root".to_string(),
        ));
    }
    if !meta.is_file() {
        return Err(StudioError::Forbidden(
            "asset path is not a regular file".to_string(),
        ));
    }
    if meta.len() > MAX_ASSET_BYTES {
        return Err(StudioError::InvalidInput(format!(
            "asset exceeds MAX_ASSET_BYTES ({MAX_ASSET_BYTES})"
        )));
    }
    Ok(SafeAssetFile {
        path: canonical_target,
        content_type: allowlisted_content_type(rel_path),
        size_bytes: meta.len(),
    })
}

pub fn is_sensitive_rel_path(rel_path: &str) -> bool {
    let lower = rel_path.replace('\\', "/").to_ascii_lowercase();
    for segment in lower.split('/') {
        if segment == ".env"
            || segment.starts_with(".env.")
            || segment == ".git"
            || segment == "id_rsa"
            || segment == "id_ed25519"
            || segment.ends_with(".pem")
            || segment.ends_with(".key")
            || segment.ends_with(".p12")
            || segment.ends_with(".pfx")
            || segment.starts_with("credentials")
            || segment.starts_with("secrets")
        {
            return true;
        }
    }
    false
}

fn allowlisted_content_type(rel_path: &str) -> &'static str {
    let lower = rel_path.to_ascii_lowercase();
    if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".json") || lower.ends_with(".jsonc") || lower.ends_with(".otio") {
        "application/json"
    } else if lower.ends_with(".wav") {
        "audio/wav"
    } else if lower.ends_with(".ogg") {
        "audio/ogg"
    } else if lower.ends_with(".mp3") {
        "audio/mpeg"
    } else if lower.ends_with(".mp4") {
        "video/mp4"
    } else if lower.ends_with(".webm") {
        "video/webm"
    } else if lower.ends_with(".glb") {
        "model/gltf-binary"
    } else if lower.ends_with(".md")
        || lower.ends_with(".txt")
        || lower.ends_with(".yaml")
        || lower.ends_with(".yml")
        || lower.ends_with(".srt")
        || lower.ends_with(".vtt")
        || lower.ends_with(".ass")
        || lower.ends_with(".atlas")
        || lower.ends_with(".wgsl")
        || lower.ends_with(".glsl")
    {
        "text/plain; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

fn classify_asset_kind(rel_path: &str) -> Option<StudioAssetKind> {
    let lower = rel_path.to_ascii_lowercase();
    if lower.ends_with("constitution.md") {
        Some(StudioAssetKind::Constitution)
    } else if lower.ends_with(".timeline.json") || lower.ends_with(".otio") {
        Some(StudioAssetKind::Timeline)
    } else if lower.ends_with(".srt") || lower.ends_with(".vtt") || lower.ends_with(".ass") {
        Some(StudioAssetKind::Subtitle)
    } else if lower.ends_with(".motion.json") {
        Some(StudioAssetKind::MotionComp)
    } else if lower.ends_with(".lottie") {
        Some(StudioAssetKind::Dotlottie)
    } else if lower.ends_with(".riv") {
        Some(StudioAssetKind::Rive)
    } else if lower.ends_with(".daw.json") {
        Some(StudioAssetKind::DawProject)
    } else if lower.ends_with(".sfx.json") {
        Some(StudioAssetKind::Sfx)
    } else if lower.ends_with(".mid") || lower.ends_with(".midi") {
        Some(StudioAssetKind::Midi)
    } else if lower.ends_with(".wav") || lower.ends_with(".ogg") || lower.ends_with(".mp3") {
        Some(StudioAssetKind::Audio)
    } else if lower.ends_with(".mp4") || lower.ends_with(".webm") || lower.ends_with(".mov") {
        Some(StudioAssetKind::VideoClip)
    } else if lower.ends_with(".design.json") {
        Some(StudioAssetKind::DesignDoc)
    } else if lower.ends_with(".tokens.json") {
        Some(StudioAssetKind::DesignTokens)
    } else if lower.ends_with(".prompt.yaml") || lower.ends_with(".prompt.yml") {
        Some(StudioAssetKind::PromptSpec)
    } else if lower.ends_with(".eval.json") {
        Some(StudioAssetKind::EvalSuite)
    } else if lower.ends_with(".agent-flow.json") {
        Some(StudioAssetKind::AgentFlow)
    } else if lower.ends_with(".agent-card.json") {
        Some(StudioAssetKind::A2aCard)
    } else if lower.ends_with(".otel.json") {
        Some(StudioAssetKind::OtelTrace)
    } else if lower.ends_with(".mcp-spec.json") {
        Some(StudioAssetKind::McpSpec)
    } else if lower.ends_with(".glb") || lower.ends_with(".gltf") || lower.ends_with(".obj") {
        Some(StudioAssetKind::Model3d)
    } else if lower.ends_with(".spz") || lower.ends_with(".ply") {
        Some(StudioAssetKind::GaussianSplat)
    } else if lower.ends_with(".spine.json") {
        Some(StudioAssetKind::Spine)
    } else if lower.ends_with(".anim-sm.json") {
        Some(StudioAssetKind::AnimSm)
    } else if lower.ends_with(".anim-events.json") {
        Some(StudioAssetKind::AnimEvents)
    } else if lower.ends_with(".sprite.json") || lower.ends_with(".aseprite.json") {
        Some(StudioAssetKind::Sprite)
    } else if lower.ends_with(".atlas") {
        Some(StudioAssetKind::Atlas)
    } else if lower.ends_with(".vfx.json") {
        Some(StudioAssetKind::Vfx)
    } else if lower.ends_with(".wgsl") || lower.ends_with(".glsl") || lower.ends_with(".tsl.ts") {
        Some(StudioAssetKind::Shader)
    } else if lower.ends_with(".map3d.json") {
        Some(StudioAssetKind::Map3d)
    } else if lower.ends_with(".map2d.json") || lower.ends_with(".tmj") || lower.ends_with(".ldtk")
    {
        Some(StudioAssetKind::Map2d)
    } else if lower.ends_with(".screen.json") {
        Some(StudioAssetKind::Screen)
    } else if lower.ends_with(".story.json") {
        Some(StudioAssetKind::Story)
    } else if lower.ends_with(".dialogue.json") {
        Some(StudioAssetKind::Dialogue)
    } else if lower.ends_with(".quest.json") {
        Some(StudioAssetKind::Quest)
    } else if lower.ends_with(".physics.json") {
        Some(StudioAssetKind::Physics)
    } else if lower.ends_with(".comic.json") || lower.ends_with(".book.json") {
        Some(StudioAssetKind::ComicBook)
    } else if lower.ends_with(".course.json") || lower.ends_with(".deck.json") {
        Some(StudioAssetKind::CourseDoc)
    } else if lower.ends_with(".png") || lower.ends_with(".webp") || lower.ends_with(".svg") {
        if lower.contains("concept") {
            Some(StudioAssetKind::Concept)
        } else {
            Some(StudioAssetKind::Texture)
        }
    } else {
        None
    }
}

fn inspect_asset(
    kind: StudioAssetKind,
    rel_path: &str,
    bytes: &[u8],
) -> (
    String,
    String,
    StudioParseState,
    Vec<(String, StudioEdgeRelation)>,
) {
    let mut edges = Vec::new();
    match kind {
        StudioAssetKind::Texture | StudioAssetKind::Concept if rel_path.ends_with(".png") => {
            match inspect_png_header(bytes) {
                Ok(info) => (
                    serde_json::json!({
                        "width": info.width,
                        "height": info.height,
                        "bitDepth": info.bit_depth,
                        "colorType": info.color_type,
                    })
                    .to_string(),
                    "[]".to_string(),
                    StudioParseState::Ok,
                    edges,
                ),
                Err(err) => (
                    "{}".to_string(),
                    serde_json::json!([err.to_string()]).to_string(),
                    StudioParseState::Error,
                    edges,
                ),
            }
        }
        StudioAssetKind::Timeline if rel_path.ends_with(".timeline.json") => {
            match std::str::from_utf8(bytes)
                .map_err(|_| "invalid UTF-8".to_string())
                .and_then(|s| parse_timeline(s).map_err(|e| e.to_string()))
            {
                Ok(doc) => {
                    for track in &doc.tracks {
                        for clip in &track.clips {
                            edges.push((
                                clip.asset_rel_path.clone(),
                                StudioEdgeRelation::TimelineClip,
                            ));
                        }
                    }
                    (
                        serde_json::json!({
                            "id": doc.id,
                            "fps": doc.fps,
                            "durationMs": doc.duration_ms,
                            "trackCount": doc.tracks.len(),
                        })
                        .to_string(),
                        "[]".to_string(),
                        StudioParseState::Ok,
                        edges,
                    )
                }
                Err(err) => (
                    "{}".to_string(),
                    serde_json::json!([err]).to_string(),
                    StudioParseState::Error,
                    edges,
                ),
            }
        }
        StudioAssetKind::AgentFlow | StudioAssetKind::AnimSm | StudioAssetKind::Dialogue => {
            match std::str::from_utf8(bytes)
                .map_err(|_| "invalid UTF-8".to_string())
                .and_then(|s| parse_graph(s).map_err(|e| e.to_string()))
            {
                Ok(graph) => {
                    let report = validate_graph(&graph);
                    for node in &graph.nodes {
                        if let Some(asset_ref) = node.asset_ref.as_deref() {
                            edges.push((asset_ref.to_string(), StudioEdgeRelation::AnimRef));
                        }
                    }
                    let state = if report.valid {
                        StudioParseState::Ok
                    } else {
                        StudioParseState::Warning
                    };
                    (
                        serde_json::json!({
                            "id": graph.id,
                            "nodeCount": graph.nodes.len(),
                            "edgeCount": graph.edges.len(),
                            "hasCycle": report.has_cycle,
                        })
                        .to_string(),
                        serde_json::to_string(&report).unwrap_or_else(|_| "[]".to_string()),
                        state,
                        edges,
                    )
                }
                Err(err) => (
                    "{}".to_string(),
                    serde_json::json!([err]).to_string(),
                    StudioParseState::Error,
                    edges,
                ),
            }
        }
        StudioAssetKind::Sprite if rel_path.ends_with(".aseprite.json") => {
            match std::str::from_utf8(bytes)
                .map_err(|_| "invalid UTF-8".to_string())
                .and_then(|s| parse_aseprite_json(s).map_err(|e| e.to_string()))
            {
                Ok(summary) => (
                    serde_json::json!({
                        "frameCount": summary.frames.len(),
                        "tagCount": summary.tags.len(),
                    })
                    .to_string(),
                    "[]".to_string(),
                    StudioParseState::Ok,
                    edges,
                ),
                Err(err) => (
                    "{}".to_string(),
                    serde_json::json!([err]).to_string(),
                    StudioParseState::Error,
                    edges,
                ),
            }
        }
        StudioAssetKind::Constitution if rel_path.ends_with(".jsonc") => {
            let _ = std::str::from_utf8(bytes).and_then(|s| {
                let _ = parse_manifest(s);
                Ok(())
            });
            (
                "{}".to_string(),
                "[]".to_string(),
                StudioParseState::Ok,
                edges,
            )
        }
        StudioAssetKind::PromptSpec => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_prompt_yaml(s).map_err(|e| e.to_string()))
        {
            Ok(spec) => (
                serde_json::json!({
                    "id": spec.id,
                    "name": spec.name,
                    "variableCount": spec.variables.len(),
                    "hasSchema": spec.output_schema.is_some(),
                })
                .to_string(),
                "[]".to_string(),
                StudioParseState::Ok,
                edges,
            ),
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::EvalSuite => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_eval_suite(s).map_err(|e| e.to_string()))
        {
            Ok(suite) => (
                serde_json::json!({
                    "id": suite.id,
                    "testCount": suite.tests.len(),
                    "maxEvalCostUsd": suite.max_eval_cost_usd,
                })
                .to_string(),
                "[]".to_string(),
                StudioParseState::Ok,
                edges,
            ),
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::OtelTrace => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_otel_trace(s).map_err(|e| e.to_string()))
        {
            Ok(trace) => {
                let summary = summarize_otel_trace(&trace);
                (
                    serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string()),
                    "[]".to_string(),
                    StudioParseState::Ok,
                    edges,
                )
            }
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::A2aCard => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_a2a_card(s).map_err(|e| e.to_string()))
        {
            Ok(card) => {
                let report = validate_a2a_card(&card);
                let state = if report.valid {
                    StudioParseState::Ok
                } else {
                    StudioParseState::Warning
                };
                (
                    serde_json::json!({
                        "name": card.name,
                        "version": card.version,
                        "skillCount": card.skills.len(),
                    })
                    .to_string(),
                    serde_json::to_string(&report).unwrap_or_else(|_| "[]".to_string()),
                    state,
                    edges,
                )
            }
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::McpSpec => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_mcp_spec(s).map_err(|e| e.to_string()))
        {
            Ok(spec) => {
                let audit = audit_mcp_tool_budgets(&spec);
                let state = if audit.within_budget {
                    StudioParseState::Ok
                } else {
                    StudioParseState::Warning
                };
                (
                    serde_json::to_string(&audit).unwrap_or_else(|_| "{}".to_string()),
                    serde_json::to_string(&audit.flagged_tools)
                        .unwrap_or_else(|_| "[]".to_string()),
                    state,
                    edges,
                )
            }
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::DesignDoc => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_design_doc(s).map_err(|e| e.to_string()))
        {
            Ok(doc) => (
                serde_json::json!({
                    "id": doc.id,
                    "artboardCount": doc.artboards.len(),
                })
                .to_string(),
                "[]".to_string(),
                StudioParseState::Ok,
                edges,
            ),
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::DesignTokens => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_design_tokens(s).map_err(|e| e.to_string()))
        {
            Ok(file) => (
                serde_json::json!({
                    "specVersion": file.spec_version,
                    "tokenCount": file.tokens.len(),
                })
                .to_string(),
                "[]".to_string(),
                StudioParseState::Ok,
                edges,
            ),
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::Screen => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_screen_doc(s).map_err(|e| e.to_string()))
        {
            Ok(doc) => (
                serde_json::json!({
                    "id": doc.id,
                    "widgetCount": doc.widgets.len(),
                    "transitionCount": doc.transitions.len(),
                })
                .to_string(),
                "[]".to_string(),
                StudioParseState::Ok,
                edges,
            ),
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::DawProject => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_daw_project(s).map_err(|e| e.to_string()))
        {
            Ok(daw) => (
                serde_json::json!({
                    "id": daw.id,
                    "sampleRate": daw.sample_rate,
                    "durationMs": daw.duration_ms,
                    "trackCount": daw.tracks.len(),
                })
                .to_string(),
                "[]".to_string(),
                StudioParseState::Ok,
                edges,
            ),
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::Sfx => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| parse_sfx_bank(s).map_err(|e| e.to_string()))
        {
            Ok(bank) => {
                let report = validate_sfx_bank(&bank);
                let state = if report.valid {
                    StudioParseState::Ok
                } else {
                    StudioParseState::Warning
                };
                (
                    serde_json::json!({
                        "id": bank.id,
                        "cueCount": bank.cues.len(),
                    })
                    .to_string(),
                    serde_json::to_string(&report).unwrap_or_else(|_| "[]".to_string()),
                    state,
                    edges,
                )
            }
            Err(err) => (
                "{}".to_string(),
                serde_json::json!([err]).to_string(),
                StudioParseState::Error,
                edges,
            ),
        },
        StudioAssetKind::Audio if rel_path.to_ascii_lowercase().ends_with(".wav") => {
            match inspect_wav_header(bytes) {
                Ok(info) => (
                    serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                    "[]".to_string(),
                    StudioParseState::Ok,
                    edges,
                ),
                Err(err) => (
                    "{}".to_string(),
                    serde_json::json!([err.to_string()]).to_string(),
                    StudioParseState::Error,
                    edges,
                ),
            }
        }
        _ => (
            "{}".to_string(),
            "[]".to_string(),
            StudioParseState::Ok,
            edges,
        ),
    }
}

fn build_globset(patterns: &[String]) -> GlobSet {
    let mut builder = GlobSetBuilder::new();
    for pat in patterns {
        if let Ok(glob) = Glob::new(pat) {
            builder.add(glob);
        }
    }
    builder.build().unwrap_or_else(|_| GlobSet::empty())
}

fn deterministic_asset_id(project_id: &str, rel_path: &str) -> String {
    let digest = sha256_hex(format!("{project_id}:{rel_path}").as_bytes());
    format!("sast_{}", &digest[..20])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};
    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;
    use std::sync::Arc;

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    #[test]
    fn indexes_assets_builds_edges_and_blocks_symlinks_and_env() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("secret.txt");
        fs::write(&outside, "top-secret").unwrap();
        let proj_dir = tmp.path().join("proj");
        fs::create_dir_all(proj_dir.join("assets/video")).unwrap();
        fs::create_dir_all(proj_dir.join("assets/concepts")).unwrap();
        fs::write(proj_dir.join(".env"), "SECRET=1").unwrap();
        fs::write(
            proj_dir.join("assets/video/main.timeline.json"),
            r#"{"id":"t1","fps":30,"duration_ms":3000,"tracks":[{"id":"v1","kind":"video","name":"V","clips":[{"id":"c1","asset_rel_path":"assets/concepts/hero.png","start_ms":0,"duration_ms":1000}]}]}"#,
        )
        .unwrap();
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&16u32.to_be_bytes());
        png.extend_from_slice(&16u32.to_be_bytes());
        png.push(8);
        png.push(6);
        fs::write(proj_dir.join("assets/concepts/hero.png"), &png).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, proj_dir.join("assets/concepts/escape.png")).unwrap();

        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();

        let project = engine
            .create_project(CreateStudioProjectInput {
                name: "Idx".to_string(),
                root_path: proj_dir.clone(),
                template_id: "video".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let summary = engine.reindex_project(&project.id).unwrap();
        assert!(summary.indexed_count >= 3);
        let graph = engine.get_graph(&project.id).unwrap();
        assert_eq!(graph.edges.len(), 1);
        assert_eq!(graph.edges[0].relation, StudioEdgeRelation::TimelineClip);

        assert!(matches!(
            resolve_safe_path(&project.root_path, ".env"),
            Err(StudioError::Forbidden(_))
        ));
        assert!(matches!(
            resolve_safe_path(&project.root_path, "../secret.txt"),
            Err(StudioError::Forbidden(_))
        ));
        #[cfg(unix)]
        assert!(matches!(
            resolve_safe_path(&project.root_path, "assets/concepts/escape.png"),
            Err(StudioError::Forbidden(_))
        ));
    }
}
