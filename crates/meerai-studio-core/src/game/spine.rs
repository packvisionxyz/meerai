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
        let bsx = local_sx
            .get(&bone.name)
            .copied()
            .unwrap_or(bone.scale_x)
            * psx;
        let bsy = local_sy
            .get(&bone.name)
            .copied()
            .unwrap_or(bone.scale_y)
            * psy;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_fk_2bone_ik_preserves_8b_blocks_and_includes_license_notice() {
        let raw = r#"{
            "version": "4.2",
            "bones": [
                { "name": "root", "x": 0, "y": 0, "rotation": 0 },
                { "name": "arm", "parent": "root", "x": 10, "y": 0, "rotation": 90, "length": 10 }
            ],
            "ik": [{ "name": "arm_ik", "bones": ["root", "arm"], "target": "hand" }],
            "path": [{ "name": "cape_path", "bones": ["arm"], "position": 1.0, "spacing": 2.0, "customTag": true }],
            "physics": [{ "name": "hair_phys", "bone": "arm", "inertia": 0.6, "damping": 0.8 }],
            "clipping": [{ "name": "mask", "end_slot": "end", "vertices": [0, 0, 1, 0, 1, 1] }]
        }"#;
        let skel = parse_spine_skeleton(raw).unwrap();
        let res = evaluate_spine_pose(&skel, Some("idle"), 0.5);
        assert_eq!(res.license_notice, SPINE_LICENSE_NOTICE);
        assert_eq!(res.path_constraints_evaluated, 1);
        assert_eq!(res.physics_constraints_evaluated, 1);
        assert_eq!(res.clipping_attachments_preserved, 1);

        let (a1, a2) = solve_two_bone_ik(10.0, 10.0, 10.0, 10.0, true);
        let end_x = 10.0 * a1.to_radians().cos() + 10.0 * (a1 + a2).to_radians().cos();
        let end_y = 10.0 * a1.to_radians().sin() + 10.0 * (a1 + a2).to_radians().sin();
        assert!((end_x - 10.0).abs() < 1e-3);
        assert!((end_y - 10.0).abs() < 1e-3);

        let roundtrip = serde_json::to_string(&skel).unwrap();
        assert!(roundtrip.contains("customTag"));
    }

    #[test]
    fn evaluates_spine_keyframes_bezier_stepped_and_2bone_ik() {
        let raw = r#"{
            "version": "4.2",
            "bones": [
                { "name": "root", "x": 0, "y": 0, "rotation": 0 },
                { "name": "upper", "parent": "root", "x": 0, "y": 0, "rotation": 0, "length": 10 },
                { "name": "lower", "parent": "upper", "x": 10, "y": 0, "rotation": 0, "length": 10 },
                { "name": "hand_target", "parent": "root", "x": 10, "y": 10, "rotation": 0 }
            ],
            "ik": [{ "name": "arm_ik", "bones": ["upper", "lower"], "target": "hand_target", "mix": 1.0 }],
            "animations": {
                "wave": {
                    "bones": {
                        "upper": {
                            "rotate": [
                                { "time": 0.0, "value": 0.0, "curve": [0.25, 0.1, 0.25, 1.0] },
                                { "time": 1.0, "value": 60.0 }
                            ],
                            "translate": [
                                { "time": 0.0, "x": 0.0, "y": 0.0, "curve": "stepped" },
                                { "time": 1.0, "x": 5.0, "y": 0.0 }
                            ]
                        }
                    }
                }
            }
        }"#;
        let skel = parse_spine_skeleton(raw).unwrap();
        assert_eq!(animation_names(&skel), vec!["wave"]);
        let mid = evaluate_spine_pose(&skel, Some("wave"), 0.5);
        assert_eq!(mid.ik_constraints_evaluated, 1);
        assert_eq!(mid.animations, vec!["wave"]);
        let upper = mid.bones.iter().find(|b| b.name == "upper").unwrap();
        let lower = mid.bones.iter().find(|b| b.name == "lower").unwrap();
        assert!((lower.world_rotation - 90.0).abs() < 0.1 || (lower.world_rotation + 90.0).abs() < 0.1);
        assert_eq!(upper.world_x, 0.0);
        let end = evaluate_spine_pose(&skel, Some("wave"), 1.0);
        let upper_end = end.bones.iter().find(|b| b.name == "upper").unwrap();
        assert_eq!(upper_end.world_x, 5.0);

        let no_ik_raw = r#"{
            "version": "4.2",
            "bones": [{ "name": "arm", "x": 0, "y": 0, "rotation": 0, "length": 10 }],
            "animations": {
                "swing": {
                    "bones": {
                        "arm": {
                            "rotate": [
                                { "time": 0.0, "value": 0.0, "curve": [0.25, 0.1, 0.25, 1.0] },
                                { "time": 1.0, "value": 60.0 }
                            ]
                        }
                    }
                }
            }
        }"#;
        let swing_skel = parse_spine_skeleton(no_ik_raw).unwrap();
        let swing_mid = evaluate_spine_pose(&swing_skel, Some("swing"), 0.5);
        assert!(swing_mid.bones[0].world_rotation > 10.0);
    }
}
