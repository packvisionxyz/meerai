use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kernel::{KernelError, MAX_BONES, parse_jsonc};

pub const SPINE_LICENSE_NOTICE: &str = "Clean-room Apache-2.0 Spine 4.2 JSON solver. Contains zero Esoteric Software Spine Runtime code.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpineBone {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "default_one")]
    pub scale_x: f64,
    #[serde(default = "default_one")]
    pub scale_y: f64,
    #[serde(default)]
    pub length: f64,
}

fn default_one() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpineIkConstraint {
    pub name: String,
    pub bones: Vec<String>,
    pub target: String,
    #[serde(default = "default_one")]
    pub mix: f64,
    #[serde(default = "default_true")]
    pub bend_positive: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpineTransformConstraint {
    pub name: String,
    pub bones: Vec<String>,
    pub target: String,
    #[serde(default = "default_one")]
    pub rotate_mix: f64,
    #[serde(default = "default_one")]
    pub translate_mix: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpinePathConstraint {
    pub name: String,
    #[serde(default)]
    pub bones: Vec<String>,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub position: f64,
    #[serde(default)]
    pub spacing: f64,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpinePhysicsConstraint {
    pub name: String,
    pub bone: String,
    #[serde(default = "default_inertia")]
    pub inertia: f64,
    #[serde(default = "default_strength")]
    pub strength: f64,
    #[serde(default = "default_damping")]
    pub damping: f64,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn default_inertia() -> f64 {
    0.5
}
fn default_strength() -> f64 {
    100.0
}
fn default_damping() -> f64 {
    0.85
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpineClippingAttachment {
    pub name: String,
    #[serde(default)]
    pub end_slot: String,
    #[serde(default)]
    pub vertices: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpineSkeleton {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub bones: Vec<SpineBone>,
    #[serde(default)]
    pub ik: Vec<SpineIkConstraint>,
    #[serde(default)]
    pub transform: Vec<SpineTransformConstraint>,
    #[serde(default)]
    pub path: Vec<SpinePathConstraint>,
    #[serde(default)]
    pub physics: Vec<SpinePhysicsConstraint>,
    #[serde(default)]
    pub clipping: Vec<SpineClippingAttachment>,
    #[serde(default)]
    pub animations: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpineBonePose {
    pub name: String,
    pub world_x: f64,
    pub world_y: f64,
    pub world_rotation: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpinePoseResult {
    pub license_notice: String,
    pub animation: Option<String>,
    pub time_s: f64,
    pub bones: Vec<SpineBonePose>,
    #[serde(default)]
    pub animations: Vec<String>,
    #[serde(default)]
    pub ik_constraints_evaluated: usize,
    pub path_constraints_evaluated: usize,
    pub physics_constraints_evaluated: usize,
    pub clipping_attachments_preserved: usize,
}

pub fn animation_names(skel: &SpineSkeleton) -> Vec<String> {
    skel.animations.keys().cloned().collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SpineEditOp {
    RotateBone { bone: String, delta_deg: f64 },
    TranslateBone { bone: String, dx: f64, dy: f64 },
}

pub fn parse_spine_skeleton(raw: &str) -> Result<SpineSkeleton, KernelError> {
    let skel: SpineSkeleton = parse_jsonc(raw)?;
    if skel.bones.len() > MAX_BONES as usize {
        return Err(KernelError::Validation(format!(
            "bone count {} exceeds MAX_BONES ({MAX_BONES})",
            skel.bones.len()
        )));
    }
    Ok(skel)
}

pub fn apply_spine_edit_op(skel: &mut SpineSkeleton, op: &SpineEditOp) {
    match op {
        SpineEditOp::RotateBone { bone, delta_deg } => {
            if let Some(b) = skel.bones.iter_mut().find(|b| &b.name == bone) {
                b.rotation += delta_deg;
            }
        }
        SpineEditOp::TranslateBone { bone, dx, dy } => {
            if let Some(b) = skel.bones.iter_mut().find(|b| &b.name == bone) {
                b.x += dx;
                b.y += dy;
            }
        }
    }
}

pub fn solve_two_bone_ik(
    l1: f64,
    l2: f64,
    target_x: f64,
    target_y: f64,
    bend_positive: bool,
) -> (f64, f64) {
    let d_sq = target_x * target_x + target_y * target_y;
    let d = d_sq.sqrt().clamp((l1 - l2).abs() + 1e-6, (l1 + l2) - 1e-6);
    let cos_a2 = ((d * d - l1 * l1 - l2 * l2) / (2.0 * l1 * l2)).clamp(-1.0, 1.0);
    let mut a2 = cos_a2.acos();
    if !bend_positive {
        a2 = -a2;
    }
    let k1 = l1 + l2 * a2.cos();
    let k2 = l2 * a2.sin();
    let a1 = target_y.atan2(target_x) - k2.atan2(k1);
    (a1.to_degrees(), a2.to_degrees())
}

pub fn evaluate_spine_pose(
    skel: &SpineSkeleton,
    animation: Option<&str>,
    time_s: f64,
) -> SpinePoseResult {
    let anim_doc = animation.and_then(|name| skel.animations.get(name));
    let anim_bones = anim_doc
        .and_then(|a| a.get("bones"))
        .and_then(|v| v.as_object());

    let mut local_rot: BTreeMap<String, f64> = BTreeMap::new();
    let mut local_x: BTreeMap<String, f64> = BTreeMap::new();
    let mut local_y: BTreeMap<String, f64> = BTreeMap::new();
    let mut local_sx: BTreeMap<String, f64> = BTreeMap::new();
    let mut local_sy: BTreeMap<String, f64> = BTreeMap::new();

    for bone in &skel.bones {
        let mut r = bone.rotation;
        let mut x = bone.x;
        let mut y = bone.y;
        let mut sx = bone.scale_x;
        let mut sy = bone.scale_y;
        if let Some(timelines) = anim_bones
            .and_then(|m| m.get(&bone.name))
            .and_then(|v| v.as_object())
        {
            if let Some(rot_keys) = timelines.get("rotate").and_then(|v| v.as_array()) {
                r += sample_scalar_timeline(rot_keys, time_s, &["value", "angle"], 0.0);
            }
            if let Some(tr_keys) = timelines.get("translate").and_then(|v| v.as_array()) {
                x += sample_scalar_timeline(tr_keys, time_s, &["x"], 0.0);
                y += sample_scalar_timeline(tr_keys, time_s, &["y"], 0.0);
            }
            if let Some(sc_keys) = timelines.get("scale").and_then(|v| v.as_array()) {
                sx *= sample_scalar_timeline(sc_keys, time_s, &["x"], 1.0);
                sy *= sample_scalar_timeline(sc_keys, time_s, &["y"], 1.0);
            }
        }
        local_rot.insert(bone.name.clone(), r);
        local_x.insert(bone.name.clone(), x);
        local_y.insert(bone.name.clone(), y);
        local_sx.insert(bone.name.clone(), sx);
        local_sy.insert(bone.name.clone(), sy);
    }

    let mut bones = compute_fk_world(skel, &local_x, &local_y, &local_rot, &local_sx, &local_sy);

    let mut ik_constraints_evaluated = 0usize;
    for ik in &skel.ik {
        if ik.bones.len() != 2 {
            continue;
        }
        let Some(target_pose) = bones.iter().find(|b| b.name == ik.target).cloned() else {
            continue;
        };
        let Some(b1_def) = skel.bones.iter().find(|b| b.name == ik.bones[0]) else {
            continue;
        };
        let Some(b2_def) = skel.bones.iter().find(|b| b.name == ik.bones[1]) else {
            continue;
        };
        let Some(b1_pose) = bones.iter().find(|b| b.name == ik.bones[0]).cloned() else {
            continue;
        };
        let l1 = b1_def.length.max(1e-3);
        let l2 = b2_def.length.max(1e-3);
        let dx = target_pose.world_x - b1_pose.world_x;
        let dy = target_pose.world_y - b1_pose.world_y;
        let (target_a1, target_a2) = solve_two_bone_ik(l1, l2, dx, dy, ik.bend_positive);
        let parent_rot = b1_def
            .parent
            .as_deref()
            .and_then(|p| bones.iter().find(|b| b.name == p))
            .map_or(0.0, |p| p.world_rotation);
        let mix = ik.mix.clamp(0.0, 1.0);
        let cur_r1 = local_rot.get(&ik.bones[0]).copied().unwrap_or(0.0);
        let cur_r2 = local_rot.get(&ik.bones[1]).copied().unwrap_or(0.0);
        local_rot.insert(
            ik.bones[0].clone(),
            cur_r1 + ((target_a1 - parent_rot) - cur_r1) * mix,
        );
        local_rot.insert(ik.bones[1].clone(), cur_r2 + (target_a2 - cur_r2) * mix);
        ik_constraints_evaluated += 1;
        bones = compute_fk_world(skel, &local_x, &local_y, &local_rot, &local_sx, &local_sy);
    }

    for pc in &skel.path {
        for (idx, bname) in pc.bones.iter().enumerate() {
            if let Some(p) = bones.iter_mut().find(|b| &b.name == bname) {
                p.world_x += pc.position + (idx as f64) * pc.spacing;
            }
        }
    }

    for phys in &skel.physics {
        if let Some(p) = bones.iter_mut().find(|b| b.name == phys.bone) {
            let sway = (time_s * 3.0).sin() * phys.inertia * (1.0 - phys.damping.clamp(0.0, 0.99));
            p.world_rotation += sway * 15.0;
        }
    }

    SpinePoseResult {
        license_notice: SPINE_LICENSE_NOTICE.to_string(),
        animation: animation.map(ToOwned::to_owned),
        time_s,
        bones,
        animations: animation_names(skel),
        ik_constraints_evaluated,
        path_constraints_evaluated: skel.path.len(),
        physics_constraints_evaluated: skel.physics.len(),
        clipping_attachments_preserved: skel.clipping.len(),
    }
}

fn compute_fk_world(
    skel: &SpineSkeleton,
    local_x: &BTreeMap<String, f64>,
    local_y: &BTreeMap<String, f64>,
    local_rot: &BTreeMap<String, f64>,
    local_sx: &BTreeMap<String, f64>,
    local_sy: &BTreeMap<String, f64>,
) -> Vec<SpineBonePose> {
    let mut world: BTreeMap<String, (f64, f64, f64, f64, f64)> = BTreeMap::new();
    let mut bones = Vec::with_capacity(skel.bones.len());
    for bone in &skel.bones {
        let (px, py, pr, psx, psy) = bone
            .parent
            .as_deref()
            .and_then(|p| world.get(p).copied())
            .unwrap_or((0.0, 0.0, 0.0, 1.0, 1.0));
        let bx = local_x.get(&bone.name).copied().unwrap_or(bone.x) * psx;
        let by = local_y.get(&bone.name).copied().unwrap_or(bone.y) * psy;
        let br = local_rot.get(&bone.name).copied().unwrap_or(bone.rotation);
        let bsx = local_sx.get(&bone.name).copied().unwrap_or(bone.scale_x) * psx;
        let bsy = local_sy.get(&bone.name).copied().unwrap_or(bone.scale_y) * psy;
        let rad = pr.to_radians();
        let wx = px + bx * rad.cos() - by * rad.sin();
        let wy = py + bx * rad.sin() + by * rad.cos();
        let wr = pr + br;
        world.insert(bone.name.clone(), (wx, wy, wr, bsx, bsy));
        bones.push(SpineBonePose {
            name: bone.name.clone(),
            world_x: (wx * 10000.0).round() / 10000.0,
            world_y: (wy * 10000.0).round() / 10000.0,
            world_rotation: (wr * 10000.0).round() / 10000.0,
        });
    }
    bones
}

fn sample_scalar_timeline(keys: &[Value], time_s: f64, fields: &[&str], default_val: f64) -> f64 {
    if keys.is_empty() {
        return default_val;
    }
    let val_of = |k: &Value| -> f64 {
        for f in fields {
            if let Some(v) = k.get(*f).and_then(Value::as_f64) {
                return v;
            }
        }
        default_val
    };
    let time_of = |k: &Value| k.get("time").and_then(Value::as_f64).unwrap_or(0.0);

    let first_t = time_of(&keys[0]);
    if time_s <= first_t {
        return val_of(&keys[0]);
    }
    for pair in keys.windows(2) {
        let t0 = time_of(&pair[0]);
        let t1 = time_of(&pair[1]);
        if time_s < t1 {
            let span = t1 - t0;
            if span <= 1e-9 {
                return val_of(&pair[0]);
            }
            let u = ((time_s - t0) / span).clamp(0.0, 1.0);
            let v0 = val_of(&pair[0]);
            let v1 = val_of(&pair[1]);
            let eased = match pair[0].get("curve") {
                Some(Value::String(s)) if s == "stepped" => 0.0,
                Some(Value::Array(arr)) if arr.len() >= 4 => {
                    let cx1 = arr[0].as_f64().unwrap_or(0.25);
                    let cy1 = arr[1].as_f64().unwrap_or(0.25);
                    let cx2 = arr[2].as_f64().unwrap_or(0.75);
                    let cy2 = arr[3].as_f64().unwrap_or(0.75);
                    sample_cubic_bezier(u, cx1, cy1, cx2, cy2)
                }
                _ => u,
            };
            return v0 + (v1 - v0) * eased;
        }
    }
    val_of(&keys[keys.len() - 1])
}

fn sample_cubic_bezier(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let mut t = x.clamp(0.0, 1.0);
    for _ in 0..8 {
        let inv = 1.0 - t;
        let bx = 3.0 * inv * inv * t * x1 + 3.0 * inv * t * t * x2 + t * t * t;
        let dbx = 3.0 * inv * inv * x1 + 6.0 * inv * t * (x2 - x1) + 3.0 * t * t * (1.0 - x2);
        if dbx.abs() < 1e-6 {
            break;
        }
        t = (t - (bx - x) / dbx).clamp(0.0, 1.0);
    }
    let inv = 1.0 - t;
    3.0 * inv * inv * t * y1 + 3.0 * inv * t * t * y2 + t * t * t
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpineCurveProfile {
    MissingAnimation,
    Static,
    LinearOnly,
    CurvedOrMixed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpineMotionHealth {
    pub animation: Option<String>,
    pub pass: bool,
    pub curve_profile: SpineCurveProfile,
    pub sample_count: usize,
    pub duration_s: f64,
    pub max_angular_step_deg: f64,
    pub max_foot_slide_units: f64,
    pub loop_seam_deg: f64,
    pub warnings: Vec<String>,
}

pub fn infer_spine_animation_duration(skel: &SpineSkeleton, animation: Option<&str>) -> f64 {
    let Some(anim_doc) = animation.and_then(|name| skel.animations.get(name)) else {
        return 1.0;
    };
    let Some(anim_bones) = anim_doc.get("bones").and_then(Value::as_object) else {
        return 1.0;
    };
    let mut max_t = 0.0f64;
    for timelines in anim_bones.values().filter_map(Value::as_object) {
        for keys in timelines.values().filter_map(Value::as_array) {
            for key in keys {
                if let Some(t) = key.get("time").and_then(Value::as_f64)
                    && t.is_finite()
                {
                    max_t = max_t.max(t);
                }
            }
        }
    }
    if max_t > 1e-4 { max_t } else { 1.0 }
}

fn shortest_angle_delta_deg(a: f64, b: f64) -> f64 {
    ((a - b + 540.0).rem_euclid(360.0) - 180.0).abs()
}

pub fn audit_spine_animation(
    skel: &SpineSkeleton,
    animation: Option<&str>,
    duration_s: Option<f64>,
    sample_frames: usize,
) -> (Vec<SpinePoseResult>, SpineMotionHealth) {
    let count = sample_frames.clamp(2, 12);
    let dur = duration_s
        .filter(|d| d.is_finite() && *d > 1e-4)
        .unwrap_or_else(|| infer_spine_animation_duration(skel, animation));
    let mut poses = Vec::with_capacity(count);
    for i in 0..count {
        let t = dur * (i as f64 / (count - 1) as f64);
        poses.push(evaluate_spine_pose(skel, animation, t));
    }

    let mut warnings = Vec::new();
    let mut animated_keys = 0usize;
    let mut curved_keys = 0usize;
    let anim_doc = animation.and_then(|name| skel.animations.get(name));
    let curve_profile = match anim_doc {
        None if animation.is_some() => SpineCurveProfile::MissingAnimation,
        None => SpineCurveProfile::Static,
        Some(doc) => {
            if let Some(anim_bones) = doc.get("bones").and_then(Value::as_object) {
                for timelines in anim_bones.values().filter_map(Value::as_object) {
                    for keys in timelines.values().filter_map(Value::as_array) {
                        for key in keys {
                            animated_keys += 1;
                            if key.get("curve").is_some() {
                                curved_keys += 1;
                            }
                        }
                    }
                }
            }
            if animated_keys == 0 {
                SpineCurveProfile::Static
            } else if curved_keys == 0 && animated_keys >= 2 {
                SpineCurveProfile::LinearOnly
            } else {
                SpineCurveProfile::CurvedOrMixed
            }
        }
    };

    let mut max_angular_step_deg = 0.0f64;
    for pair in poses.windows(2) {
        for (a, b) in pair[0].bones.iter().zip(pair[1].bones.iter()) {
            let delta = shortest_angle_delta_deg(a.world_rotation, b.world_rotation);
            if delta > max_angular_step_deg {
                max_angular_step_deg = delta;
            }
        }
    }

    let mut loop_seam_deg = 0.0f64;
    if let (Some(first), Some(last)) = (poses.first(), poses.last()) {
        for (a, b) in first.bones.iter().zip(last.bones.iter()) {
            let delta = shortest_angle_delta_deg(a.world_rotation, b.world_rotation);
            if delta > loop_seam_deg {
                loop_seam_deg = delta;
            }
        }
    }

    let mut min_y = f64::INFINITY;
    for pose in &poses {
        for b in &pose.bones {
            let lower = b.name.to_ascii_lowercase();
            if lower.contains("foot") || lower.contains("toe") {
                min_y = min_y.min(b.world_y);
            }
        }
    }
    let mut max_foot_slide_units = 0.0f64;
    if min_y.is_finite() {
        for pair in poses.windows(2) {
            for (a, b) in pair[0].bones.iter().zip(pair[1].bones.iter()) {
                let lower = a.name.to_ascii_lowercase();
                if (lower.contains("foot") || lower.contains("toe"))
                    && a.world_y <= min_y + 4.0
                    && b.world_y <= min_y + 4.0
                {
                    let slide = (b.world_x - a.world_x).abs();
                    if slide > max_foot_slide_units {
                        max_foot_slide_units = slide;
                    }
                }
            }
        }
    }

    let mut pass = true;
    match curve_profile {
        SpineCurveProfile::MissingAnimation => {
            pass = false;
            warnings.push(format!(
                "animation '{}' not found in skeleton",
                animation.unwrap_or("")
            ));
        }
        SpineCurveProfile::LinearOnly => {
            warnings.push(
                "all animated keyframes use linear interpolation; add cubic-bezier curves or easing for natural weight"
                    .to_string(),
            );
        }
        SpineCurveProfile::Static | SpineCurveProfile::CurvedOrMixed => {}
    }
    if max_angular_step_deg > 45.0 {
        warnings.push(format!(
            "max single-step bone turn is {max_angular_step_deg:.1} deg (> 45 deg snap risk)"
        ));
    }
    if max_foot_slide_units > 8.0 {
        warnings.push(format!(
            "planted foot/toe drifted {max_foot_slide_units:.2} units across stance frames"
        ));
    }

    let round2 = |v: f64| (v * 100.0).round() / 100.0;
    (
        poses,
        SpineMotionHealth {
            animation: animation.map(ToOwned::to_owned),
            pass,
            curve_profile,
            sample_count: count,
            duration_s: round2(dur),
            max_angular_step_deg: round2(max_angular_step_deg),
            max_foot_slide_units: round2(max_foot_slide_units),
            loop_seam_deg: round2(loop_seam_deg),
            warnings,
        },
    )
}

pub fn render_spine_pose_rgba8(
    skel: &SpineSkeleton,
    pose: &SpinePoseResult,
    width: u32,
    height: u32,
) -> (u32, u32, Vec<u8>) {
    let w = width.clamp(96, 640);
    let h = height.clamp(96, 640);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    crate::qa::fill_rect_rgba8(&mut buf, w, h, 0, 0, w, h, [14, 18, 26, 255]);

    let by_name: BTreeMap<&str, &SpineBonePose> =
        pose.bones.iter().map(|b| (b.name.as_str(), b)).collect();

    let mut min_x = -1.0f64;
    let mut max_x = 1.0f64;
    let mut min_y = -0.2f64;
    let mut max_y = 1.0f64;
    let mut seeded = false;
    let mut expand = |x: f64, y: f64| {
        if !seeded {
            min_x = x;
            max_x = x;
            min_y = y;
            max_y = y;
            seeded = true;
        } else {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    };
    for def in &skel.bones {
        if let Some(bp) = by_name.get(def.name.as_str()) {
            expand(bp.world_x, bp.world_y);
            let rad = bp.world_rotation.to_radians();
            expand(
                bp.world_x + def.length * rad.cos(),
                bp.world_y + def.length * rad.sin(),
            );
        }
    }
    expand(0.0, 0.0);
    let span_x = (max_x - min_x).max(1.0);
    let span_y = (max_y - min_y).max(1.0);
    let pad = 20.0f64;
    let scale = ((w as f64 - pad * 2.0) / span_x).min((h as f64 - pad * 2.0) / span_y);
    let cx = (min_x + max_x) * 0.5;
    let cy = (min_y + max_y) * 0.5;
    let to_px = |wx: f64, wy: f64| -> (i32, i32) {
        let sx = (w as f64 * 0.5) + (wx - cx) * scale;
        let sy = (h as f64 * 0.5) - (wy - cy) * scale;
        (sx.round() as i32, sy.round() as i32)
    };

    let (_, gy) = to_px(0.0, 0.0);
    crate::qa::draw_line_rgba8(
        &mut buf,
        w,
        h,
        8,
        gy,
        w as i32 - 8,
        gy,
        1,
        [48, 60, 82, 255],
    );

    for def in &skel.bones {
        let Some(bp) = by_name.get(def.name.as_str()) else {
            continue;
        };
        let (x0, y0) = to_px(bp.world_x, bp.world_y);
        if let Some(parent_name) = def.parent.as_deref()
            && let Some(pp) = by_name.get(parent_name)
        {
            let (px, py) = to_px(pp.world_x, pp.world_y);
            crate::qa::draw_line_rgba8(&mut buf, w, h, px, py, x0, y0, 2, [92, 130, 185, 255]);
        }
        if def.length > 1e-3 {
            let rad = bp.world_rotation.to_radians();
            let (tx, ty) = to_px(
                bp.world_x + def.length * rad.cos(),
                bp.world_y + def.length * rad.sin(),
            );
            crate::qa::draw_line_rgba8(&mut buf, w, h, x0, y0, tx, ty, 3, [94, 234, 212, 255]);
        }
        crate::qa::fill_circle_rgba8(&mut buf, w, h, x0, y0, 4, [248, 200, 96, 255]);
        let label: String = def.name.chars().take(3).collect();
        if x0 >= 0 && y0 >= 8 && (x0 as u32) + 18 < w && (y0 as u32) < h {
            crate::qa::draw_ascii_text_rgba8(
                &mut buf,
                w,
                h,
                (x0 as u32).saturating_add(5),
                (y0 as u32).saturating_sub(6),
                &label,
                [215, 228, 248],
                1,
            );
        }
    }
    (w, h, buf)
}
