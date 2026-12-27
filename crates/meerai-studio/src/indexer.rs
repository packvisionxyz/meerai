use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use meerai_core::env::now_millis;
use meerai_store::{
    StudioAssetEdge, StudioAssetKind, StudioAssetRecord, StudioEdgeRelation, StudioParseState,
    StudioProjectPatch, UpsertStudioAsset,
};
use meerai_studio_core::aec::{
    evaluate_boq, evaluate_calc_sheet, inspect_dxf, inspect_geojson, inspect_ifc,
};
use meerai_studio_core::eda::{
    evaluate_bom, inspect_gerber, inspect_kicad_pcb, inspect_kicad_sch, inspect_spice,
};
use meerai_studio_core::hdl::{inspect_ic_layout, inspect_rtl, inspect_sdc, inspect_vcd};
use meerai_studio_core::audio::{
    inspect_wav_header, parse_daw_project, parse_sfx_bank, validate_sfx_bank,
};
use meerai_studio_core::design::{parse_design_doc, parse_design_tokens};
use meerai_studio_core::dev::{
    audit_mcp_tool_budgets, parse_a2a_card, parse_eval_suite, parse_mcp_spec, parse_otel_trace,
    parse_prompt_yaml, summarize_otel_trace, validate_a2a_card,
};
use meerai_studio_core::graph::{parse_graph, validate_graph};
use meerai_studio_core::kernel::{
    MAX_ASSET_BYTES, STUDIO_RENDERS_DIR, StudioBudgets, parse_manifest, sha256_hex,
};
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

const MAX_TEXT_PREVIEW_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioFileEntry {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioDirListing {
    pub project_id: String,
    pub root_path: String,
    pub rel_path: String,
    pub parent_rel_path: Option<String>,
    pub entries: Vec<StudioFileEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioTextFile {
    pub project_id: String,
    pub rel_path: String,
    pub content: String,
    pub sha256: Option<String>,
    pub truncated: bool,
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
        let manifest = self.read_manifest(project_id).ok().map(|doc| doc.manifest);
        let ignore_globs = manifest
            .as_ref()
            .map(|m| m.ignore_globs.clone())
            .unwrap_or_default();
        let budgets = manifest
            .as_ref()
            .map(|m| m.budgets.clone())
            .unwrap_or_default();
        let ignore_set = build_globset(&ignore_globs);

        let mut walker = WalkBuilder::new(&root);
        walker.follow_links(false).hidden(false).git_ignore(true);

        let mut present_paths = Vec::new();
        let mut seen_paths = std::collections::HashSet::new();
        let mut indexed_count = 0usize;
        let mut warning_count = 0usize;
        let mut error_count = 0usize;

        let mut process_entry = |entry: ignore::DirEntry| -> Result<(), StudioError> {
            let path = entry.path();
            if entry.file_type().is_some_and(|ft| ft.is_symlink()) {
                return Ok(());
            }
            if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                return Ok(());
            }
            let Ok(rel) = path.strip_prefix(&root) else {
                return Ok(());
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.starts_with(".git/")
                || rel_str == ".git"
                || is_sensitive_rel_path(&rel_str)
                || ignore_set.is_match(&rel_str)
                || !seen_paths.insert(rel_str.clone())
            {
                return Ok(());
            }
            let Some(summary_state) =
                self.index_single_file(project_id, path, &rel_str, &budgets)?
            else {
                seen_paths.remove(&rel_str);
                return Ok(());
            };
            if summary_state == StudioParseState::Warning {
                warning_count += 1;
            } else if summary_state == StudioParseState::Error {
                error_count += 1;
            }
            present_paths.push(rel_str);
            indexed_count += 1;
            Ok(())
        };

        for entry_res in walker.build() {
            let Ok(entry) = entry_res else {
                continue;
            };
            process_entry(entry)?;
        }

        let renders_root = root.join(STUDIO_RENDERS_DIR);
        if renders_root.is_dir() {
            let mut renders_walker = WalkBuilder::new(&renders_root);
            renders_walker
                .follow_links(false)
                .hidden(false)
                .git_ignore(false);
            for entry_res in renders_walker.build() {
                let Ok(entry) = entry_res else {
                    continue;
                };
                process_entry(entry)?;
            }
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

    fn index_single_file(
        &self,
        project_id: &str,
        path: &Path,
        rel_str: &str,
        budgets: &StudioBudgets,
    ) -> Result<Option<StudioParseState>, StudioError> {
        let Some(kind) = classify_asset_kind(rel_str) else {
            return Ok(None);
        };
        let Ok(meta) = fs::symlink_metadata(path) else {
            return Ok(None);
        };
        let file_size = meta.len();
        let (sha, metadata_json, diagnostics_json, mut parse_state, edges) =
            if file_size > MAX_ASSET_BYTES {
                (
                    sha256_hex(format!("{rel_str}:{file_size}").as_bytes()),
                    serde_json::json!({ "oversized": true, "sizeBytes": file_size }).to_string(),
                    "[]".to_string(),
                    StudioParseState::Warning,
                    Vec::new(),
                )
            } else {
                let Ok(bytes) = fs::read(path) else {
                    return Ok(None);
                };
                let sha = sha256_hex(&bytes);
                let (m, d, ps, e) = inspect_asset(kind, rel_str, &bytes);
                (sha, m, d, ps, e)
            };
        let is_render_output = rel_str.starts_with(&format!("{STUDIO_RENDERS_DIR}/"));
        let mut diags: Vec<serde_json::Value> =
            serde_json::from_str(&diagnostics_json).unwrap_or_default();
        if !is_render_output {
            if file_size > budgets.max_asset_bytes {
                diags.push(serde_json::json!({
                    "level": "warning",
                    "code": "budget_max_asset_bytes",
                    "message": format!(
                        "File size {} bytes exceeds manifest budget {} bytes",
                        file_size, budgets.max_asset_bytes
                    ),
                }));
                if parse_state == StudioParseState::Ok {
                    parse_state = StudioParseState::Warning;
                }
            }
            if let Ok(meta_val) = serde_json::from_str::<serde_json::Value>(&metadata_json) {
                let width = meta_val.get("width").and_then(serde_json::Value::as_u64);
                let height = meta_val.get("height").and_then(serde_json::Value::as_u64);
                if let (Some(w), Some(h)) = (width, height)
                    && (w > u64::from(budgets.max_texture_px)
                        || h > u64::from(budgets.max_texture_px))
                {
                    diags.push(serde_json::json!({
                        "level": "warning",
                        "code": "budget_max_texture_px",
                        "message": format!(
                            "Texture {}x{} exceeds manifest budget {}px",
                            w, h, budgets.max_texture_px
                        ),
                    }));
                    if parse_state == StudioParseState::Ok {
                        parse_state = StudioParseState::Warning;
                    }
                }
            }
        }
        let diagnostics_json = serde_json::Value::Array(diags).to_string();

        let asset_id = self
            .store()
            .studio()
            .get_asset_by_path(project_id, rel_str)?
            .map(|existing| existing.id)
            .unwrap_or_else(|| deterministic_asset_id(project_id, rel_str));
        let record = self.store().studio().upsert_asset(UpsertStudioAsset {
            id: asset_id,
            project_id: project_id.to_string(),
            rel_path: rel_str.to_string(),
            kind,
            content_sha256: sha,
            size_bytes: file_size as i64,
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
        self.emit(StudioEvent::AssetIndexed {
            project_id: project_id.to_string(),
            asset_id: record.id,
        });
        Ok(Some(parse_state))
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

    #[allow(clippy::too_many_arguments)]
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

    pub fn list_project_dir(
        &self,
        project_id: &str,
        rel_dir: &str,
        show_hidden: bool,
    ) -> Result<StudioDirListing, StudioError> {
        let project = self.get_project(project_id)?;
        let root = fs::canonicalize(&project.root_path)?;
        let normalized_rel = normalize_rel_subpath(rel_dir)?;
        let target = if normalized_rel.is_empty() {
            root.clone()
        } else {
            root.join(&normalized_rel)
        };
        let canonical_target = fs::canonicalize(&target)
            .map_err(|_| StudioError::NotFound(format!("directory '{normalized_rel}'")))?;
        if !canonical_target.starts_with(&root) {
            return Err(StudioError::Forbidden(
                "directory traversal outside project root is forbidden".to_string(),
            ));
        }
        if !canonical_target.is_dir() {
            return Err(StudioError::InvalidInput(format!(
                "path '{normalized_rel}' is not a directory"
            )));
        }

        let mut entries = Vec::new();
        for item in fs::read_dir(&canonical_target)? {
            let entry = match item {
                Ok(e) => e,
                Err(_) => continue,
            };
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" {
                continue;
            }
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let entry_path = entry.path();
            let entry_rel = if normalized_rel.is_empty() {
                name.clone()
            } else {
                format!("{normalized_rel}/{name}")
            };
            let sym_meta = match fs::symlink_metadata(&entry_path) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let meta = if sym_meta.file_type().is_symlink() {
                let Ok(resolved) = fs::canonicalize(&entry_path) else {
                    continue;
                };
                if !resolved.starts_with(&root) {
                    continue;
                }
                match fs::metadata(&resolved) {
                    Ok(m) => m,
                    Err(_) => continue,
                }
            } else {
                sym_meta
            };
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64);
            entries.push(StudioFileEntry {
                name,
                rel_path: entry_rel,
                is_dir: meta.is_dir(),
                size_bytes: if meta.is_file() { meta.len() } else { 0 },
                modified_ms,
            });
        }
        entries.sort_by(|a, b| {
            b.is_dir.cmp(&a.is_dir).then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        });

        let parent_rel_path = if normalized_rel.is_empty() {
            None
        } else {
            match normalized_rel.rfind('/') {
                Some(idx) => Some(normalized_rel[..idx].to_string()),
                None => Some(String::new()),
            }
        };

        Ok(StudioDirListing {
            project_id: project.id,
            root_path: root.to_string_lossy().to_string(),
            rel_path: normalized_rel,
            parent_rel_path,
            entries,
        })
    }

    pub fn read_project_text_file(
        &self,
        project_id: &str,
        rel_path: &str,
    ) -> Result<StudioTextFile, StudioError> {
        let project = self.get_project(project_id)?;
        let normalized = normalize_rel_subpath(rel_path)?;
        if normalized.is_empty() {
            return Err(StudioError::InvalidInput(
                "path must not be empty".to_string(),
            ));
        }
        let safe = resolve_safe_path(&project.root_path, &normalized)?;
        let mut file = fs::File::open(&safe.path)?;
        let mut buf =
            Vec::with_capacity(safe.size_bytes.min(MAX_TEXT_PREVIEW_BYTES as u64) as usize + 1);
        file.by_ref()
            .take((MAX_TEXT_PREVIEW_BYTES + 1) as u64)
            .read_to_end(&mut buf)?;
        let truncated = buf.len() > MAX_TEXT_PREVIEW_BYTES;
        if truncated {
            buf.truncate(MAX_TEXT_PREVIEW_BYTES);
        }
        if buf.contains(&0) {
            return Err(StudioError::InvalidInput(
                "binary file cannot be previewed as text".to_string(),
            ));
        }
        let sha256 = if truncated {
            None
        } else {
            Some(sha256_hex(&buf))
        };
        let content = String::from_utf8_lossy(&buf).to_string();
        Ok(StudioTextFile {
            project_id: project.id,
            rel_path: normalized,
            content,
            sha256,
            truncated,
            size_bytes: safe.size_bytes,
        })
    }

    pub fn write_project_text_file(
        &self,
        project_id: &str,
        rel_path: &str,
        content: &str,
        base_sha256: Option<&str>,
        create_if_missing: bool,
    ) -> Result<StudioTextFile, StudioError> {
        let project = self.get_project(project_id)?;
        let normalized = normalize_rel_subpath(rel_path)?;
        if normalized.is_empty() || is_sensitive_rel_path(&normalized) {
            return Err(StudioError::Forbidden(
                "access to sensitive or invalid path is forbidden".to_string(),
            ));
        }
        let bytes = content.as_bytes();
        if bytes.len() as u64 > MAX_ASSET_BYTES {
            return Err(StudioError::InvalidInput(format!(
                "file exceeds MAX_ASSET_BYTES ({MAX_ASSET_BYTES})"
            )));
        }
        let canonical_root = fs::canonicalize(&project.root_path)?;
        let candidate = canonical_root.join(&normalized);
        let written_path = match fs::symlink_metadata(&candidate) {
            Ok(_) => {
                let safe = resolve_safe_path(&project.root_path, &normalized)?;
                let current_bytes = fs::read(&safe.path)?;
                let current_sha = sha256_hex(&current_bytes);
                if let Some(expected) = base_sha256
                    && current_sha != expected
                {
                    return Err(StudioError::Conflict(
                        "file changed on disk (base_sha256 mismatch)".to_string(),
                    ));
                }
                write_file_atomic(&safe.path, bytes)?;
                safe.path
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if !create_if_missing {
                    return Err(StudioError::NotFound(format!("file '{normalized}'")));
                }
                let mut cursor = canonical_root.clone();
                for component in Path::new(&normalized).components() {
                    cursor.push(component);
                    if let Ok(meta) = fs::symlink_metadata(&cursor)
                        && meta.file_type().is_symlink()
                    {
                        return Err(StudioError::Forbidden(
                            "symlink path access is forbidden".to_string(),
                        ));
                    }
                }
                if let Some(parent) = candidate.parent() {
                    fs::create_dir_all(parent)?;
                    let canonical_parent = fs::canonicalize(parent)?;
                    if !canonical_parent.starts_with(&canonical_root) {
                        return Err(StudioError::Forbidden(
                            "path escapes project root".to_string(),
                        ));
                    }
                }
                write_file_atomic(&candidate, bytes)?;
                candidate
            }
            Err(err) => return Err(err.into()),
        };

        let budgets = self
            .read_manifest(project_id)
            .ok()
            .map(|doc| doc.manifest.budgets)
            .unwrap_or_default();
        let _ = self.index_single_file(project_id, &written_path, &normalized, &budgets);

        Ok(StudioTextFile {
            project_id: project.id,
            rel_path: normalized,
            content: content.to_string(),
            sha256: Some(sha256_hex(bytes)),
            truncated: false,
            size_bytes: bytes.len() as u64,
        })
    }
}

fn normalize_rel_subpath(raw: &str) -> Result<String, StudioError> {
    if raw.contains('\0') {
        return Err(StudioError::Forbidden("invalid path".to_string()));
    }
    let trimmed = raw.trim().replace('\\', "/");
    let stripped = trimmed.trim_matches('/');
    if stripped.is_empty() {
        return Ok(String::new());
    }
    let path = Path::new(stripped);
    if path.is_absolute()
        || path.components().any(|c| {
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
    Ok(stripped.to_string())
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
    } else if lower.ends_with(".geojson") {
        "application/geo+json"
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
        || lower.ends_with(".ifc")
        || lower.ends_with(".dxf")
    {
        "text/plain; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

fn classify_asset_kind(rel_path: &str) -> Option<StudioAssetKind> {
    let lower = rel_path.to_ascii_lowercase();
    if lower == "constitution.md" || lower == "studio.jsonc" {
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
    } else if lower.ends_with(".ifc") {
        Some(StudioAssetKind::IfcModel)
    } else if lower.ends_with(".dxf") {
        Some(StudioAssetKind::CadDrawing)
    } else if lower.ends_with(".geojson") {
        Some(StudioAssetKind::GeoJson)
    } else if lower.ends_with(".calc.json") {
        Some(StudioAssetKind::CalcSheet)
    } else if lower.ends_with(".boq.json") {
        Some(StudioAssetKind::BimSchedule)
    } else if lower.ends_with(".kicad_sch") {
        Some(StudioAssetKind::Schematic)
    } else if lower.ends_with(".kicad_pcb") {
        Some(StudioAssetKind::PcbLayout)
    } else if lower.ends_with(".gbr")
        || lower.ends_with(".gtl")
        || lower.ends_with(".gbl")
        || lower.ends_with(".gto")
        || lower.ends_with(".gbo")
        || lower.ends_with(".gts")
        || lower.ends_with(".gbs")
        || lower.ends_with(".gm1")
    {
        Some(StudioAssetKind::Gerber)
    } else if lower.ends_with(".cir") || lower.ends_with(".sp") || lower.ends_with(".spice") {
        Some(StudioAssetKind::SpiceNetlist)
    } else if lower.ends_with(".bom.json") {
        Some(StudioAssetKind::BomSchedule)
    } else if lower.ends_with(".sv") || lower.ends_with(".svh") || lower.ends_with(".v") {
        Some(StudioAssetKind::RtlSource)
    } else if lower.ends_with(".sdc") {
        Some(StudioAssetKind::TimingConstraint)
    } else if lower.ends_with(".vcd") {
        Some(StudioAssetKind::WaveformVcd)
    } else if lower.ends_with(".lef") || lower.ends_with(".def") {
        Some(StudioAssetKind::IcLayout)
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
        StudioAssetKind::Model3d if rel_path.ends_with(".glb") => {
            match meerai_studio_render::inspect_glb(bytes) {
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
        StudioAssetKind::Model3d if rel_path.ends_with(".obj") => {
            match std::str::from_utf8(bytes)
                .map_err(|_| "invalid UTF-8".to_string())
                .and_then(|s| meerai_studio_render::inspect_obj(s).map_err(|e| e.to_string()))
            {
                Ok(info) => (
                    serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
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
        StudioAssetKind::GaussianSplat => {
            let fmt = if rel_path.ends_with(".spz") {
                "spz"
            } else {
                "ply"
            };
            match meerai_studio_render::inspect_gaussian_splat(fmt, bytes) {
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
            if let Ok(s) = std::str::from_utf8(bytes) {
                let _ = parse_manifest(s);
            }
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
        StudioAssetKind::IfcModel => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_ifc(s).map_err(|e| e.to_string()))
        {
            Ok(info) => {
                let state = if info.warnings.is_empty() {
                    StudioParseState::Ok
                } else {
                    StudioParseState::Warning
                };
                let diags = serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string());
                (
                    serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                    diags,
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
        StudioAssetKind::CadDrawing => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_dxf(s).map_err(|e| e.to_string()))
        {
            Ok(info) => {
                let state = if info.warnings.is_empty() {
                    StudioParseState::Ok
                } else {
                    StudioParseState::Warning
                };
                let diags = serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string());
                (
                    serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                    diags,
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
        StudioAssetKind::GeoJson => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_geojson(s).map_err(|e| e.to_string()))
        {
            Ok(info) => {
                let state = if info.warnings.is_empty() {
                    StudioParseState::Ok
                } else {
                    StudioParseState::Warning
                };
                let diags = serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string());
                (
                    serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                    diags,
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
        StudioAssetKind::BimSchedule => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| evaluate_boq(s).map_err(|e| e.to_string()))
        {
            Ok(report) => {
                let state = if report.valid {
                    StudioParseState::Ok
                } else {
                    StudioParseState::Warning
                };
                let diags =
                    serde_json::to_string(&report.warnings).unwrap_or_else(|_| "[]".to_string());
                (
                    serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string()),
                    diags,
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
        StudioAssetKind::CalcSheet => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| evaluate_calc_sheet(s).map_err(|e| e.to_string()))
        {
            Ok(report) => {
                let state = if report.all_passed && report.warnings.is_empty() {
                    StudioParseState::Ok
                } else {
                    StudioParseState::Warning
                };
                let mut diags = report.warnings.clone();
                if !report.failed_check_ids.is_empty() {
                    diags.push(format!(
                        "Failed checks: {}",
                        report.failed_check_ids.join(", ")
                    ));
                }
                (
                    serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string()),
                    serde_json::to_string(&diags).unwrap_or_else(|_| "[]".to_string()),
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
        StudioAssetKind::Schematic => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_kicad_sch(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.warnings.is_empty() { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
        StudioAssetKind::PcbLayout => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_kicad_pcb(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.warnings.is_empty() { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
        StudioAssetKind::Gerber => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_gerber(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.warnings.is_empty() { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
        StudioAssetKind::SpiceNetlist => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_spice(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.warnings.is_empty() { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
        StudioAssetKind::BomSchedule => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| evaluate_bom(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.valid { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
        StudioAssetKind::RtlSource => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_rtl(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.warnings.is_empty() { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
        StudioAssetKind::TimingConstraint => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_sdc(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.warnings.is_empty() { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
        StudioAssetKind::WaveformVcd => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_vcd(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.warnings.is_empty() { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
        StudioAssetKind::IcLayout => match std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8".to_string())
            .and_then(|s| inspect_ic_layout(s).map_err(|e| e.to_string()))
        {
            Ok(info) => (
                serde_json::to_string(&info).unwrap_or_else(|_| "{}".to_string()),
                serde_json::to_string(&info.warnings).unwrap_or_else(|_| "[]".to_string()),
                if info.warnings.is_empty() { StudioParseState::Ok } else { StudioParseState::Warning },
                edges,
            ),
            Err(err) => ("{}".to_string(), serde_json::json!([err]).to_string(), StudioParseState::Error, edges),
        },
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

    #[test]
    fn indexes_gitignored_studio_renders_without_texture_budget_warnings() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("render-proj");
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
                name: "Renders".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let mut manifest_doc = engine.read_manifest(&project.id).unwrap();
        manifest_doc.manifest.budgets.max_texture_px = 64;
        fs::write(
            proj_dir.join("studio.jsonc"),
            meerai_studio_core::kernel::render_manifest_jsonc(&manifest_doc.manifest).unwrap(),
        )
        .unwrap();

        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&128u32.to_be_bytes());
        png.extend_from_slice(&128u32.to_be_bytes());
        png.push(8);
        png.push(6);
        let render_path = proj_dir.join(STUDIO_RENDERS_DIR).join("probe_hero.png");
        fs::write(&render_path, &png).unwrap();

        let _summary = engine.reindex_project(&project.id).unwrap();
        let assets = engine.list_assets(&project.id, None).unwrap();
        let render = assets
            .iter()
            .find(|a| a.rel_path == format!("{STUDIO_RENDERS_DIR}/probe_hero.png"))
            .expect("gitignored studio render should be indexed");
        assert_eq!(render.parse_state, StudioParseState::Ok);
        assert!(!render.diagnostics_json.contains("budget_max_texture_px"));
    }

    #[test]
    fn lists_project_dir_and_reads_safe_text_files() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("browse-proj");
        fs::create_dir_all(proj_dir.join("src")).unwrap();
        fs::create_dir_all(proj_dir.join(".meerai")).unwrap();
        fs::write(proj_dir.join("README.md"), "# Hello Studio\n").unwrap();
        fs::write(proj_dir.join("src/main.ts"), "console.log('ok');\n").unwrap();
        fs::write(proj_dir.join(".env"), "SECRET=123\n").unwrap();
        let outside = tmp.path().join("outside.txt");
        fs::write(&outside, "nope").unwrap();
        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(&outside, proj_dir.join("escape.txt"));
        }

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
                name: "Browse".to_string(),
                root_path: proj_dir,
                template_id: "dev".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let root_listing = engine.list_project_dir(&project.id, "", false).unwrap();
        assert!(root_listing.parent_rel_path.is_none());
        assert!(root_listing.entries[0].is_dir);
        assert!(root_listing.entries.iter().any(|e| e.name == "src"));
        assert!(root_listing.entries.iter().any(|e| e.name == "assets"));
        assert!(root_listing.entries.iter().any(|e| e.name == "studio"));
        assert!(
            root_listing
                .entries
                .iter()
                .any(|e| e.name == "studio.jsonc")
        );
        assert!(
            root_listing
                .entries
                .iter()
                .any(|e| e.name == "CONSTITUTION.md")
        );
        assert!(root_listing.entries.iter().any(|e| e.name == "README.md"));
        assert!(!root_listing.entries.iter().any(|e| e.name == ".meerai"));
        assert!(!root_listing.entries.iter().any(|e| e.name == "escape.txt"));

        let hidden_listing = engine.list_project_dir(&project.id, "", true).unwrap();
        assert!(hidden_listing.entries.iter().any(|e| e.name == ".meerai"));

        let src_listing = engine.list_project_dir(&project.id, "src", false).unwrap();
        assert_eq!(src_listing.parent_rel_path.as_deref(), Some(""));
        assert_eq!(src_listing.entries[0].rel_path, "src/main.ts");

        let readme = engine
            .read_project_text_file(&project.id, "README.md")
            .unwrap();
        assert!(readme.content.contains("Hello Studio"));
        assert!(!readme.truncated);
        assert!(readme.sha256.is_some());

        let updated_readme = engine
            .write_project_text_file(
                &project.id,
                "README.md",
                "# Updated\nHello World\n",
                readme.sha256.as_deref(),
                false,
            )
            .unwrap();
        assert_eq!(updated_readme.content, "# Updated\nHello World\n");
        assert!(updated_readme.sha256.is_some());

        assert!(matches!(
            engine.write_project_text_file(
                &project.id,
                "README.md",
                "# Stale\n",
                readme.sha256.as_deref(),
                false,
            ),
            Err(StudioError::Conflict(_))
        ));

        assert!(matches!(
            engine.write_project_text_file(
                &project.id,
                "assets/design/new.tokens.json",
                "{}",
                None,
                false,
            ),
            Err(StudioError::NotFound(_))
        ));

        let created_tokens = engine
            .write_project_text_file(
                &project.id,
                "assets/design/new.tokens.json",
                r##"{"color":{"primary":{"$type":"color","$value":"#2563EB"}}}"##,
                None,
                true,
            )
            .unwrap();
        assert_eq!(created_tokens.rel_path, "assets/design/new.tokens.json");
        assert!(
            engine
                .list_assets(&project.id, None)
                .unwrap()
                .iter()
                .any(|a| a.rel_path == "assets/design/new.tokens.json")
        );

        assert!(matches!(
            engine.write_project_text_file(&project.id, ".env", "KEY=1", None, true),
            Err(StudioError::Forbidden(_))
        ));
        assert!(matches!(
            engine.write_project_text_file(&project.id, "../escape.txt", "x", None, true),
            Err(StudioError::Forbidden(_))
        ));

        assert!(matches!(
            engine.read_project_text_file(&project.id, ".env"),
            Err(StudioError::Forbidden(_))
        ));
        assert!(matches!(
            engine.read_project_text_file(&project.id, "../outside.txt"),
            Err(StudioError::Forbidden(_))
        ));
    }

    #[test]
    fn indexes_aec_ifc_dxf_geojson_boq_and_calc_assets() {
        let dir = tempfile::tempdir().unwrap();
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
                name: "AEC Tower".to_string(),
                root_path: dir.path().to_path_buf(),
                template_id: "architecture".to_string(),
                studio_kind: Some(meerai_store::StudioKind::Architecture),
                modules: Some(vec![
                    meerai_store::StudioModule::Architecture,
                    meerai_store::StudioModule::Civil,
                ]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        fs::create_dir_all(dir.path().join("models")).unwrap();
        fs::create_dir_all(dir.path().join("drawings")).unwrap();
        fs::create_dir_all(dir.path().join("site")).unwrap();
        fs::create_dir_all(dir.path().join("calcs")).unwrap();
        fs::create_dir_all(dir.path().join("schedules")).unwrap();
        fs::write(
            dir.path().join("models/massing.ifc"),
            "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCPROJECT('1',$,'AEC Tower',$,$,$,$,$,#2);\n#2=IFCUNITASSIGNMENT((#3));\n#3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#4=IFCBUILDINGSTOREY('2',$,'L1',$,$,$,$,$,.ELEMENT.,0.0);\n#5=IFCWALL('3',$,'W1',$,$,$,$,$);\nENDSEC;\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("drawings/plan.dxf"),
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nA-WALL\n10\n0\n20\n0\n11\n1000\n21\n0\n0\nENDSEC\n0\nEOF\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("site/parcel.geojson"),
            r#"{"type":"FeatureCollection","features":[{"type":"Feature","properties":{"name":"Lot"},"geometry":{"type":"Polygon","coordinates":[[[-122.4,37.7],[-122.399,37.7],[-122.399,37.701],[-122.4,37.701],[-122.4,37.7]]]}}]}"#,
        )
        .unwrap();
        fs::write(
            dir.path().join("schedules/takeoff.boq.json"),
            r#"{"project":"AEC Tower","currency":"USD","contingencyPct":5,"items":[{"code":"03-1","division":"03 Concrete","description":"Slab","unit":"m3","quantity":10,"unitRate":100}]}"#,
        )
        .unwrap();
        fs::write(
            dir.path().join("calcs/beam.calc.json"),
            r#"{"id":"b1","title":"Beam","discipline":"structural","designCode":"AISC 360","units":"kN-m","checks":[{"id":"c1","label":"Moment","demand":120,"capacity":100,"unit":"kN-m"}]}"#,
        )
        .unwrap();

        let summary = engine.reindex_project(&project.id).unwrap();
        assert_eq!(summary.error_count, 0);
        assert!(summary.warning_count >= 1);

        let assets = engine.list_assets(&project.id, None).unwrap();
        let by_path = |p: &str| assets.iter().find(|a| a.rel_path == p).unwrap();
        assert_eq!(by_path("models/massing.ifc").kind, StudioAssetKind::IfcModel);
        assert_eq!(by_path("models/massing.ifc").parse_state, StudioParseState::Ok);
        assert_eq!(by_path("drawings/plan.dxf").kind, StudioAssetKind::CadDrawing);
        assert_eq!(by_path("site/parcel.geojson").kind, StudioAssetKind::GeoJson);
        assert_eq!(
            by_path("schedules/takeoff.boq.json").kind,
            StudioAssetKind::BimSchedule
        );
        assert_eq!(by_path("calcs/beam.calc.json").kind, StudioAssetKind::CalcSheet);
        assert_eq!(
            by_path("calcs/beam.calc.json").parse_state,
            StudioParseState::Warning
        );
    }
}
