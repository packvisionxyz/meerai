use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use meerai_core::env::now_millis;
use meerai_store::{
    NewStudioPlaytestRun, NewStudioSnapshot, StudioPlaytestRun, StudioPlaytestState,
    StudioSnapshotRecord, StudioSnapshotSource,
};
use meerai_studio_core::game::{
    GeneratedModuleFile, NarrativeAuditReport, SpinePoseResult, audit_narrative_locales,
    evaluate_spine_pose, generate_tier2_adapter_manifest, parse_map3d, parse_narrative_graph,
    parse_spine_skeleton,
};
use meerai_studio_core::kernel::sha256_hex;
use meerai_studio_physics::{
    ColliderShape, PhysicsStepResult, auto_fit_collider, parse_physics_world,
    simulate_physics_ticks,
};
use meerai_studio_render::{
    MeshGeometry, MeshTriangle, RenderPassMode, Scene3dNode, Scene3dSpec,
    analyze_glb_geometry_health, analyze_obj_geometry_health, extract_glb_geometry,
    extract_obj_geometry, inspect_glb, render_6_angle_turntable_pngs,
    render_mesh_6_angle_turntable_pngs_with_mode, render_mesh_contact_sheet_png,
    render_scene3d_contact_sheet_png,
};
use serde::{Deserialize, Serialize};

use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

const MAX_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;
pub const PLAYTEST_NON_SANDBOXED_DISCLOSURE: &str = "External preview/playtest runs as a supervised host process or local PTY inheriting user OS policy. It is NOT a sandbox.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene3dPlacementAuditItem {
    pub id: String,
    pub asset_rel_path: String,
    pub exists: bool,
    pub bounds_min: Option<[f32; 3]>,
    pub bounds_max: Option<[f32; 3]>,
    pub floor_delta_y: Option<f32>,
    pub triangle_count: usize,
    pub animation_clip_ok: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene3dPlacementAuditReport {
    pub scene_id: String,
    pub pass: bool,
    pub placement_count: usize,
    pub total_triangles: usize,
    pub missing_assets: Vec<String>,
    pub missing_animation_clips: Vec<String>,
    pub floating_placements: Vec<String>,
    pub clipping_pairs: Vec<[String; 2]>,
    pub z_fighting_pairs: Vec<[String; 2]>,
    pub items: Vec<Scene3dPlacementAuditItem>,
    pub warnings: Vec<String>,
}

fn transform_point_euler_xyz(
    p: [f32; 3],
    rot_deg: [f32; 3],
    scale: [f32; 3],
    pos: [f32; 3],
) -> [f32; 3] {
    let mut x = p[0] * scale[0];
    let mut y = p[1] * scale[1];
    let mut z = p[2] * scale[2];
    let (sx, cx) = rot_deg[0].to_radians().sin_cos();
    let y1 = y * cx - z * sx;
    let z1 = y * sx + z * cx;
    y = y1;
    z = z1;
    let (sy, cy) = rot_deg[1].to_radians().sin_cos();
    let x2 = x * cy + z * sy;
    let z2 = -x * sy + z * cy;
    x = x2;
    z = z2;
    let (sz, cz) = rot_deg[2].to_radians().sin_cos();
    let x3 = x * cz - y * sz;
    let y3 = x * sz + y * cz;
    [x3 + pos[0], y3 + pos[1], z + pos[2]]
}

fn aabb_overlap_ratio(a_min: [f32; 3], a_max: [f32; 3], b_min: [f32; 3], b_max: [f32; 3]) -> f32 {
    let ix = (a_max[0].min(b_max[0]) - a_min[0].max(b_min[0])).max(0.0);
    let iy = (a_max[1].min(b_max[1]) - a_min[1].max(b_min[1])).max(0.0);
    let iz = (a_max[2].min(b_max[2]) - a_min[2].max(b_min[2])).max(0.0);
    let inter = ix * iy * iz;
    if inter <= 1e-6 {
        return 0.0;
    }
    let va = (a_max[0] - a_min[0]).max(0.0)
        * (a_max[1] - a_min[1]).max(0.0)
        * (a_max[2] - a_min[2]).max(0.0);
    let vb = (b_max[0] - b_min[0]).max(0.0)
        * (b_max[1] - b_min[1]).max(0.0)
        * (b_max[2] - b_min[2]).max(0.0);
    let denom = va.min(vb).max(1e-6);
    inter / denom
}

impl StudioEngine {
    pub fn audit_project_3d_scene(
        &self,
        project_id: &str,
        workspace_root: Option<&Path>,
        raw_map3d: &str,
        render_contact_sheet: bool,
    ) -> Result<(Scene3dPlacementAuditReport, Option<Vec<u8>>), StudioError> {
        let project = self.get_project(project_id)?;
        let doc = parse_map3d(raw_map3d)?;
        let root = workspace_root
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(&project.root_path));
        let root_str = root.to_string_lossy();

        let mut missing_assets = Vec::new();
        let mut missing_animation_clips = Vec::new();
        let mut floating_placements = Vec::new();
        let mut clipping_pairs = Vec::new();
        let mut z_fighting_pairs = Vec::new();
        let mut warnings = Vec::new();
        let mut items = Vec::with_capacity(doc.placements.len());
        let mut total_triangles = 0usize;
        let mut merged_tris: Vec<MeshTriangle> = Vec::new();
        let mut fallback_nodes: Vec<Scene3dNode> = Vec::new();

        for splat in &doc.splats {
            match crate::indexer::resolve_safe_path(&root_str, splat) {
                Ok(safe) if safe.path.is_file() => {}
                _ => {
                    if !missing_assets.iter().any(|p| p == splat) {
                        missing_assets.push(splat.clone());
                    }
                }
            }
        }

        for pl in &doc.placements {
            let safe_opt = crate::indexer::resolve_safe_path(&root_str, &pl.asset_rel_path)
                .ok()
                .filter(|s| s.path.is_file());
            let Some(safe) = safe_opt else {
                if !missing_assets.iter().any(|p| p == &pl.asset_rel_path) {
                    missing_assets.push(pl.asset_rel_path.clone());
                }
                items.push(Scene3dPlacementAuditItem {
                    id: pl.id.clone(),
                    asset_rel_path: pl.asset_rel_path.clone(),
                    exists: false,
                    bounds_min: None,
                    bounds_max: None,
                    floor_delta_y: None,
                    triangle_count: 0,
                    animation_clip_ok: None,
                });
                continue;
            };

            let pos = [
                pl.position[0] as f32,
                pl.position[1] as f32,
                pl.position[2] as f32,
            ];
            let rot = [
                pl.rotation_deg[0] as f32,
                pl.rotation_deg[1] as f32,
                pl.rotation_deg[2] as f32,
            ];
            let scale = [pl.scale[0] as f32, pl.scale[1] as f32, pl.scale[2] as f32];
            let lower = pl.asset_rel_path.to_ascii_lowercase();

            let mut anim_ok = None;
            let mut tri_count = 0usize;
            let mut local_bounds: Option<([f32; 3], [f32; 3])> = None;
            let mut mesh_opt = None;

            if lower.ends_with(".glb")
                && let Ok(bytes) = fs::read(&safe.path)
            {
                if let Ok(summary) = inspect_glb(&bytes)
                    && let Some(req_clip) = pl
                        .animation_clip
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                {
                    let ok = summary.animation_clips.iter().any(|c| c == req_clip);
                    anim_ok = Some(ok);
                    if !ok {
                        missing_animation_clips.push(format!("{}:{req_clip}", pl.id));
                        warnings.push(format!(
                            "placement '{}' requests missing clip '{req_clip}'",
                            pl.id
                        ));
                    }
                }
                if let Ok(health) = analyze_glb_geometry_health(&bytes) {
                    tri_count = health.triangle_count;
                    local_bounds = Some((health.bounds_min, health.bounds_max));
                }
                if render_contact_sheet && let Ok(g) = extract_glb_geometry(&bytes) {
                    mesh_opt = Some(g);
                }
            } else if lower.ends_with(".obj")
                && let Ok(raw) = fs::read_to_string(&safe.path)
            {
                if let Ok(health) = analyze_obj_geometry_health(&raw) {
                    tri_count = health.triangle_count;
                    local_bounds = Some((health.bounds_min, health.bounds_max));
                }
                if render_contact_sheet && let Ok(g) = extract_obj_geometry(&raw) {
                    mesh_opt = Some(g);
                }
            }

            total_triangles = total_triangles.saturating_add(tri_count);

            let (w_min, w_max) = if let Some((lmin, lmax)) = local_bounds {
                let mut out_min = [f32::INFINITY; 3];
                let mut out_max = [f32::NEG_INFINITY; 3];
                for ix in [lmin[0], lmax[0]] {
                    for iy in [lmin[1], lmax[1]] {
                        for iz in [lmin[2], lmax[2]] {
                            let wp = transform_point_euler_xyz([ix, iy, iz], rot, scale, pos);
                            for k in 0..3 {
                                out_min[k] = out_min[k].min(wp[k]);
                                out_max[k] = out_max[k].max(wp[k]);
                            }
                        }
                    }
                }
                (Some(out_min), Some(out_max))
            } else {
                (None, None)
            };

            let floor_delta_y = if let Some(bmin) = w_min {
                let delta = bmin[1] - doc.ground_y as f32;
                if pl.grounded && delta > 0.05 {
                    floating_placements.push(pl.id.clone());
                    warnings.push(format!(
                        "placement '{}' floats {delta:.3}m above ground_y={:.3}",
                        pl.id, doc.ground_y
                    ));
                } else if pl.grounded && delta < -0.08 {
                    warnings.push(format!(
                        "placement '{}' sinks {:.3}m below ground_y={:.3}",
                        pl.id, -delta, doc.ground_y
                    ));
                }
                Some((delta * 1000.0).round() / 1000.0)
            } else {
                None
            };

            if render_contact_sheet {
                if let Some(geom) = mesh_opt {
                    let lspan = (geom.bounds_max[0] - geom.bounds_min[0])
                        .max(geom.bounds_max[1] - geom.bounds_min[1])
                        .max(geom.bounds_max[2] - geom.bounds_min[2])
                        .max(1e-5);
                    let target_scale = local_bounds
                        .map(|(lmin, lmax)| {
                            ((lmax[0] - lmin[0])
                                .max(lmax[1] - lmin[1])
                                .max(lmax[2] - lmin[2]))
                                / lspan
                        })
                        .unwrap_or(1.0);
                    let eff_scale = [
                        scale[0] * target_scale,
                        scale[1] * target_scale,
                        scale[2] * target_scale,
                    ];
                    let remain = 200_000usize.saturating_sub(merged_tris.len());
                    for tri in geom.triangles.into_iter().take(remain) {
                        merged_tris.push(MeshTriangle {
                            v: [
                                transform_point_euler_xyz(tri.v[0], rot, eff_scale, pos),
                                transform_point_euler_xyz(tri.v[1], rot, eff_scale, pos),
                                transform_point_euler_xyz(tri.v[2], rot, eff_scale, pos),
                            ],
                            n: tri.n,
                            color: tri.color,
                            metallic: tri.metallic,
                            roughness: tri.roughness,
                        });
                    }
                } else {
                    fallback_nodes.push(Scene3dNode {
                        id: pl.id.clone(),
                        center: pos,
                        radius: 0.4,
                        color: [140, 180, 240],
                    });
                }
            }

            items.push(Scene3dPlacementAuditItem {
                id: pl.id.clone(),
                asset_rel_path: pl.asset_rel_path.clone(),
                exists: true,
                bounds_min: w_min,
                bounds_max: w_max,
                floor_delta_y,
                triangle_count: tri_count,
                animation_clip_ok: anim_ok,
            });
        }

        for i in 0..items.len() {
            let (Some(a_min), Some(a_max)) = (items[i].bounds_min, items[i].bounds_max) else {
                continue;
            };
            for j in (i + 1)..items.len() {
                let (Some(b_min), Some(b_max)) = (items[j].bounds_min, items[j].bounds_max) else {
                    continue;
                };
                if aabb_overlap_ratio(a_min, a_max, b_min, b_max) > 0.25 {
                    clipping_pairs.push([items[i].id.clone(), items[j].id.clone()]);
                    warnings.push(format!(
                        "placements '{}' and '{}' interpenetrate (> 25% min AABB volume)",
                        items[i].id, items[j].id
                    ));
                }
                let hx = a_max[0].min(b_max[0]) > a_min[0].max(b_min[0]);
                let hz = a_max[2].min(b_max[2]) > a_min[2].max(b_min[2]);
                let flat_a = (a_max[1] - a_min[1]) < 0.08;
                let flat_b = (b_max[1] - b_min[1]) < 0.08;
                if hx && hz && (flat_a || flat_b) && (a_min[1] - b_min[1]).abs() < 0.004 {
                    z_fighting_pairs.push([items[i].id.clone(), items[j].id.clone()]);
                    warnings.push(format!(
                        "coplanar z-fighting risk between '{}' and '{}'",
                        items[i].id, items[j].id
                    ));
                }
            }
        }

        let hard_float = items
            .iter()
            .any(|it| it.floor_delta_y.is_some_and(|d| d > 0.25));
        let pass = missing_assets.is_empty() && missing_animation_clips.is_empty() && !hard_float;

        let contact_sheet_png = if render_contact_sheet {
            if !merged_tris.is_empty() {
                let mut min_p = [f32::INFINITY; 3];
                let mut max_p = [f32::NEG_INFINITY; 3];
                for tri in &merged_tris {
                    for v in &tri.v {
                        for k in 0..3 {
                            min_p[k] = min_p[k].min(v[k]);
                            max_p[k] = max_p[k].max(v[k]);
                        }
                    }
                }
                let center = [
                    (min_p[0] + max_p[0]) * 0.5,
                    (min_p[1] + max_p[1]) * 0.5,
                    (min_p[2] + max_p[2]) * 0.5,
                ];
                let span = (max_p[0] - min_p[0])
                    .max(max_p[1] - min_p[1])
                    .max(max_p[2] - min_p[2])
                    .max(1e-5);
                let norm_scale = 2.0 / span;
                let mut out_min = [f32::INFINITY; 3];
                let mut out_max = [f32::NEG_INFINITY; 3];
                for tri in &mut merged_tris {
                    for v in &mut tri.v {
                        for k in 0..3 {
                            v[k] = (v[k] - center[k]) * norm_scale;
                            out_min[k] = out_min[k].min(v[k]);
                            out_max[k] = out_max[k].max(v[k]);
                        }
                    }
                }
                let scene_geom = MeshGeometry {
                    triangles: merged_tris,
                    bounds_min: out_min,
                    bounds_max: out_max,
                    has_material_colors: true,
                };
                render_mesh_contact_sheet_png(
                    &scene_geom,
                    RenderPassMode::Beauty,
                    [14, 18, 26],
                    "cobalt",
                    192,
                    192,
                    Some(&format!("SCENE {}", doc.id.to_ascii_uppercase())),
                )
                .ok()
            } else if !fallback_nodes.is_empty() {
                let spec = Scene3dSpec {
                    id: doc.id.clone(),
                    background: [14, 18, 26],
                    colorway: "cobalt".to_string(),
                    nodes: fallback_nodes,
                };
                render_scene3d_contact_sheet_png(&spec, 192, 192).ok()
            } else {
                None
            }
        } else {
            None
        };

        Ok((
            Scene3dPlacementAuditReport {
                scene_id: doc.id,
                pass,
                placement_count: doc.placements.len(),
                total_triangles,
                missing_assets,
                missing_animation_clips,
                floating_placements,
                clipping_pairs,
                z_fighting_pairs,
                items,
                warnings,
            },
            contact_sheet_png,
        ))
    }

    pub fn validate_shader_asset(
        &self,
        project_id: &str,
        asset_id: &str,
        stage_override: Option<&str>,
    ) -> Result<serde_json::Value, StudioError> {
        let doc = self.read_asset_document(project_id, asset_id)?;
        let lower = doc.rel_path.to_ascii_lowercase();
        let explicit_stage = stage_override.and_then(meerai_studio_render::ShaderStageKind::parse);
        let inferred_stage = if lower.ends_with(".vert") {
            Some(meerai_studio_render::ShaderStageKind::Vertex)
        } else if lower.ends_with(".comp") {
            Some(meerai_studio_render::ShaderStageKind::Compute)
        } else if lower.ends_with(".frag") {
            Some(meerai_studio_render::ShaderStageKind::Fragment)
        } else {
            None
        };
        let stage = explicit_stage.or(inferred_stage);
        let mut value = if lower.ends_with(".wgsl") {
            serde_json::to_value(meerai_studio_render::validate_shader(
                meerai_studio_render::ShaderLanguage::Wgsl,
                stage,
                &doc.content,
            ))
            .map_err(|e| StudioError::Internal(e.to_string()))?
        } else if lower.ends_with(".glsl")
            || lower.ends_with(".vert")
            || lower.ends_with(".frag")
            || lower.ends_with(".comp")
        {
            serde_json::to_value(meerai_studio_render::validate_shader(
                meerai_studio_render::ShaderLanguage::Glsl,
                stage,
                &doc.content,
            ))
            .map_err(|e| StudioError::Internal(e.to_string()))?
        } else if lower.ends_with(".vfx.json") {
            serde_json::to_value(meerai_studio_core::game::validate_vfx_and_shader(
                &doc.content,
                "vfx",
            ))
            .map_err(|e| StudioError::Internal(e.to_string()))?
        } else if lower.ends_with(".tsl.ts") {
            serde_json::json!({
                "valid": true,
                "kind": "tsl",
                "diagnostics": [],
                "note": "TSL shaders are type-checked by TypeScript (npm run build)."
            })
        } else {
            return Err(StudioError::InvalidInput(format!(
                "unsupported shader or VFX asset '{}'",
                doc.rel_path
            )));
        };
        if let Some(obj) = value.as_object_mut() {
            obj.insert("relPath".to_string(), serde_json::json!(doc.rel_path));
        }
        Ok(value)
    }

    pub fn capture_turntable_snapshots(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        scene_spec: &Scene3dSpec,
        width: u32,
        height: u32,
    ) -> Result<Vec<StudioSnapshotRecord>, StudioError> {
        let (records, _) = self.capture_turntable_with_options(
            project_id,
            asset_id,
            None,
            Some(scene_spec),
            RenderPassMode::Beauty,
            false,
            width,
            height,
        )?;
        Ok(records)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn capture_turntable_with_options(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        rel_path: Option<&str>,
        scene_spec: Option<&Scene3dSpec>,
        render_mode: RenderPassMode,
        render_contact_sheet: bool,
        width: u32,
        height: u32,
    ) -> Result<(Vec<StudioSnapshotRecord>, Option<Vec<u8>>), StudioError> {
        let project = self.get_project(project_id)?;
        let w = width.clamp(16, 1024);
        let h = height.clamp(16, 1024);
        let bg = scene_spec.map_or([16, 20, 28], |s| s.background);
        let colorway = scene_spec.map_or("cobalt", |s| s.colorway.as_str());
        let mesh_geom = if let Some(rel) = rel_path.map(str::trim).filter(|s| !s.is_empty()) {
            let safe = crate::indexer::resolve_safe_path(&project.root_path, rel)?;
            let lower = rel.to_ascii_lowercase();
            if lower.ends_with(".glb") {
                let bytes = fs::read(&safe.path)?;
                extract_glb_geometry(&bytes).ok()
            } else if lower.ends_with(".obj") {
                let raw = fs::read_to_string(&safe.path)?;
                extract_obj_geometry(&raw).ok()
            } else {
                None
            }
        } else {
            asset_id.and_then(|aid| {
                let asset = self.get_asset(project_id, aid).ok()?;
                let safe = self.resolve_safe_asset_file(project_id, aid).ok()?;
                let lower = asset.rel_path.to_ascii_lowercase();
                if lower.ends_with(".glb") {
                    let bytes = fs::read(&safe.path).ok()?;
                    extract_glb_geometry(&bytes).ok()
                } else if lower.ends_with(".obj") {
                    let raw = fs::read_to_string(&safe.path).ok()?;
                    extract_obj_geometry(&raw).ok()
                } else {
                    None
                }
            })
        };
        let frames = match mesh_geom.as_ref() {
            Some(geom) => {
                render_mesh_6_angle_turntable_pngs_with_mode(geom, render_mode, bg, colorway, w, h)
                    .map_err(|e| StudioError::InvalidInput(e.to_string()))?
            }
            None => {
                let spec = scene_spec.ok_or_else(|| {
                    StudioError::InvalidInput(
                        "provide scene_spec or a valid .glb/.obj rel_path/asset_id".to_string(),
                    )
                })?;
                render_6_angle_turntable_pngs(spec, w, h)
                    .map_err(|e| StudioError::InvalidInput(e.to_string()))?
            }
        };
        let contact_sheet_png = if render_contact_sheet {
            let cell_w = w.clamp(128, 320);
            let cell_h = h.clamp(128, 320);
            match mesh_geom.as_ref() {
                Some(geom) => render_mesh_contact_sheet_png(
                    geom,
                    render_mode,
                    bg,
                    colorway,
                    cell_w,
                    cell_h,
                    None,
                )
                .ok(),
                None => scene_spec
                    .and_then(|spec| render_scene3d_contact_sheet_png(spec, cell_w, cell_h).ok()),
            }
        } else {
            None
        };
        let snap_dir =
            Path::new(&project.root_path).join(meerai_studio_core::kernel::STUDIO_RENDERS_DIR);
        fs::create_dir_all(&snap_dir)?;
        let mut records = Vec::with_capacity(frames.len());
        for (yaw_deg, png) in frames {
            let sha = sha256_hex(&png);
            let rel = format!(
                "{}/{}_yaw{}.png",
                meerai_studio_core::kernel::STUDIO_RENDERS_DIR,
                &sha[..12],
                yaw_deg.round() as i32
            );
            let full = Path::new(&project.root_path).join(&rel);
            write_file_atomic(&full, &png)?;
            let id = format!("ssnap_y{}_{}", yaw_deg.round() as i32, &sha[..12]);
            let rec = self.store().studio().create_snapshot(NewStudioSnapshot {
                id,
                project_id: project_id.to_string(),
                asset_id: asset_id.map(ToOwned::to_owned),
                source_kind: StudioSnapshotSource::Capture,
                source_ref: Some(format!("turntable:{}:{yaw_deg:.0}", render_mode.as_str())),
                image_rel_path: rel,
                width_px: w as i64,
                height_px: h as i64,
                camera_json: Some(
                    serde_json::json!({ "yawDeg": yaw_deg, "pitchDeg": 18.0, "mode": render_mode.as_str() }).to_string(),
                ),
                anim_state_json: None,
                content_sha256: sha,
            })?;
            records.push(rec);
        }
        let _ = self.reindex_project(project_id);
        Ok((records, contact_sheet_png))
    }

    pub fn upload_desktop_snapshot(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        source_kind: StudioSnapshotSource,
        width_px: u32,
        height_px: u32,
        png_bytes: &[u8],
    ) -> Result<StudioSnapshotRecord, StudioError> {
        let project = self.get_project(project_id)?;
        if png_bytes.is_empty() || png_bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(StudioError::InvalidInput(format!(
                "snapshot size must be between 1 and {MAX_SNAPSHOT_BYTES} bytes"
            )));
        }
        let sha = sha256_hex(png_bytes);
        let rel = format!(
            "{}/{}.png",
            meerai_studio_core::kernel::STUDIO_RENDERS_DIR,
            &sha[..16]
        );
        let full = Path::new(&project.root_path).join(&rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        write_file_atomic(&full, png_bytes)?;
        let id = format!("ssnap_{}", &sha[..16]);
        let rec = self.store().studio().create_snapshot(NewStudioSnapshot {
            id,
            project_id: project_id.to_string(),
            asset_id: asset_id.map(ToOwned::to_owned),
            source_kind,
            source_ref: Some("desktop_upload".to_string()),
            image_rel_path: rel,
            width_px: width_px as i64,
            height_px: height_px as i64,
            camera_json: None,
            anim_state_json: None,
            content_sha256: sha,
        })?;
        let _ = self.reindex_project(project_id);
        Ok(rec)
    }

    pub fn simulate_project_physics(
        &self,
        project_id: &str,
        raw_physics: &str,
        ticks: u32,
        dt: f32,
    ) -> Result<PhysicsStepResult, StudioError> {
        let _ = self.get_project(project_id)?;
        let spec = parse_physics_world(raw_physics)
            .map_err(|e| StudioError::InvalidInput(e.to_string()))?;
        Ok(simulate_physics_ticks(&spec, ticks.clamp(1, 600), dt))
    }

    pub fn auto_fit_project_collider(
        &self,
        project_id: &str,
        min: [f32; 3],
        max: [f32; 3],
        shape_hint: &str,
    ) -> Result<ColliderShape, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(auto_fit_collider(min, max, shape_hint))
    }

    pub fn evaluate_project_spine(
        &self,
        project_id: &str,
        raw_spine: &str,
        anim_name: Option<&str>,
        time_s: f64,
    ) -> Result<SpinePoseResult, StudioError> {
        let _ = self.get_project(project_id)?;
        let skel = parse_spine_skeleton(raw_spine)?;
        Ok(evaluate_spine_pose(&skel, anim_name, time_s))
    }

    pub fn audit_project_narrative(
        &self,
        project_id: &str,
        raw_dialogue: &str,
        locales: &BTreeMap<String, BTreeMap<String, String>>,
    ) -> Result<NarrativeAuditReport, StudioError> {
        let _ = self.get_project(project_id)?;
        let graph = parse_narrative_graph(raw_dialogue)?;
        Ok(audit_narrative_locales(&graph, locales))
    }

    pub fn preview_game_codegen(
        &self,
        project_id: &str,
        target_runtime: Option<&str>,
    ) -> Result<Vec<GeneratedModuleFile>, StudioError> {
        let project = self.get_project(project_id)?;
        let runtime = target_runtime
            .or(project.target_runtime.as_deref())
            .unwrap_or("ts_webgpu");
        let assets = self
            .store()
            .studio()
            .list_assets(project_id, None)
            .unwrap_or_default()
            .into_iter()
            .map(|a| meerai_studio_core::game::StudioAssetManifestEntry {
                rel_path: a.rel_path,
                kind: a.kind.as_str().to_string(),
                sha256: a.content_sha256,
            })
            .collect::<Vec<_>>();
        let files = if runtime == "ts_webgpu" {
            meerai_studio_core::game::generate_threejs_modules_from_assets(&project.name, &assets)
        } else {
            vec![generate_tier2_adapter_manifest(&project.name, runtime)]
        };
        Ok(files)
    }

    pub fn apply_game_codegen(
        &self,
        project_id: &str,
        target_runtime: Option<&str>,
    ) -> Result<Vec<GeneratedModuleFile>, StudioError> {
        let project = self.get_project(project_id)?;
        let files = self.preview_game_codegen(project_id, target_runtime)?;
        let root = Path::new(&project.root_path);
        let mut paths = Vec::with_capacity(files.len());
        for file in &files {
            let full = root.join(&file.rel_path);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent)?;
            }
            write_file_atomic(&full, file.content.as_bytes())?;
            paths.push(file.rel_path.clone());
        }
        if !paths.is_empty() {
            self.emit(crate::engine::StudioEvent::WorkspaceChanged {
                project_id: project_id.to_string(),
                paths,
            });
            let _ = self.reindex_project(project_id);
        }
        Ok(files)
    }

    pub fn start_playtest_run(
        &self,
        project_id: &str,
        command_display: &str,
        operator_confirmed: bool,
    ) -> Result<StudioPlaytestRun, StudioError> {
        let project = self.get_project(project_id)?;
        self.spawn_playtest_in_dir(
            project_id,
            command_display,
            Path::new(&project.root_path),
            operator_confirmed,
        )
    }

    pub(crate) fn spawn_playtest_in_dir(
        &self,
        project_id: &str,
        command_display: &str,
        cwd: &Path,
        operator_confirmed: bool,
    ) -> Result<StudioPlaytestRun, StudioError> {
        if !operator_confirmed {
            return Err(StudioError::ApprovalRequired(
                PLAYTEST_NON_SANDBOXED_DISCLOSURE.to_string(),
            ));
        }
        let command = command_display.trim();
        if command.is_empty() {
            return Err(StudioError::InvalidInput(
                "playtest command_display must not be empty".to_string(),
            ));
        }
        let now = now_millis() as i64;
        let id = format!(
            "splay_{}",
            &sha256_hex(format!("{project_id}:{now}:{command}").as_bytes())[..16]
        );
        let run = self
            .store()
            .studio()
            .create_playtest_run(NewStudioPlaytestRun {
                id: id.clone(),
                project_id: project_id.to_string(),
                command_display: command.to_string(),
                state: StudioPlaytestState::Running,
            })?;

        let mut cmd = if cfg!(windows) {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", command]);
            c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", command]);
            c
        };
        cmd.current_dir(cwd)
            .envs(self.project_shell_env(project_id))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|err| StudioError::Internal(format!("failed to spawn playtest: {err}")))?;
        let logs = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));

        let spawn_reader = |stream: Box<dyn std::io::Read + Send>,
                            buf: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
                            prefix: &'static str| {
            std::thread::spawn(move || {
                use std::io::BufRead;
                let reader = std::io::BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut guard) = buf.lock() {
                        if guard.len() >= 500 {
                            let drop_n = guard.len() - 499;
                            guard.drain(0..drop_n);
                        }
                        if prefix.is_empty() {
                            guard.push(line);
                        } else {
                            guard.push(format!("{prefix}{line}"));
                        }
                    }
                }
            });
        };
        if let Some(stdout) = child.stdout.take() {
            spawn_reader(Box::new(stdout), std::sync::Arc::clone(&logs), "");
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_reader(Box::new(stderr), std::sync::Arc::clone(&logs), "[stderr] ");
        }

        if let Ok(mut procs) = self.playtest_procs().lock() {
            procs.insert(
                id,
                crate::engine::ActivePlaytestProcess {
                    project_id: project_id.to_string(),
                    child: std::sync::Arc::new(std::sync::Mutex::new(Some(child))),
                    logs,
                },
            );
        }
        Ok(run)
    }

    pub fn get_playtest_logs(
        &self,
        project_id: &str,
        run_id: &str,
    ) -> Result<Vec<String>, StudioError> {
        let _ = self.get_project(project_id)?;
        let procs = self
            .playtest_procs()
            .lock()
            .map_err(|_| StudioError::Internal("playtest process table poisoned".to_string()))?;
        let Some(proc) = procs.get(run_id) else {
            return Ok(Vec::new());
        };
        if proc.project_id != project_id {
            return Err(StudioError::Forbidden(
                "playtest run does not belong to project".to_string(),
            ));
        }
        let lines = proc.logs.lock().map(|g| g.clone()).unwrap_or_default();
        Ok(lines)
    }

    pub fn stop_playtest_run(
        &self,
        project_id: &str,
        run_id: &str,
    ) -> Result<StudioPlaytestRun, StudioError> {
        let _ = self.get_project(project_id)?;
        let mut exit_code = Some(0);
        let child_opt = self
            .playtest_procs()
            .lock()
            .ok()
            .and_then(|mut procs| {
                if procs
                    .get(run_id)
                    .is_some_and(|p| p.project_id == project_id)
                {
                    procs.remove(run_id)
                } else {
                    None
                }
            })
            .and_then(|proc| proc.child.lock().ok().and_then(|mut g| g.take()));
        if let Some(mut child) = child_opt {
            match child.try_wait() {
                Ok(Some(status)) => exit_code = status.code(),
                _ => {
                    let _ = child.kill();
                    exit_code = child.wait().ok().and_then(|s| s.code()).or(Some(-1));
                }
            }
        }
        self.store()
            .studio()
            .finish_playtest_run(
                run_id,
                StudioPlaytestState::Exited,
                exit_code.map(i64::from),
            )?
            .ok_or_else(|| StudioError::NotFound(format!("studio playtest run '{run_id}'")))
    }
}
