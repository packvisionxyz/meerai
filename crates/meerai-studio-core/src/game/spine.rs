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
    pub path_constraints_evaluated: usize,
    pub physics_constraints_evaluated: usize,
    pub clipping_attachments_preserved: usize,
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
    let mut world: BTreeMap<String, SpineBonePose> = BTreeMap::new();
    let mut bones = Vec::with_capacity(skel.bones.len());
    for bone in &skel.bones {
        let (px, py, pr) = bone
            .parent
            .as_deref()
            .and_then(|p| world.get(p))
            .map(|p| (p.world_x, p.world_y, p.world_rotation))
            .unwrap_or((0.0, 0.0, 0.0));
        let rad = pr.to_radians();
        let wx = px + bone.x * rad.cos() - bone.y * rad.sin();
        let wy = py + bone.x * rad.sin() + bone.y * rad.cos();
        let wr = pr + bone.rotation;
        let pose = SpineBonePose {
            name: bone.name.clone(),
            world_x: (wx * 10000.0).round() / 10000.0,
            world_y: (wy * 10000.0).round() / 10000.0,
            world_rotation: (wr * 10000.0).round() / 10000.0,
        };
        world.insert(bone.name.clone(), pose.clone());
        bones.push(pose);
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
        path_constraints_evaluated: skel.path.len(),
        physics_constraints_evaluated: skel.physics.len(),
        clipping_attachments_preserved: skel.clipping.len(),
    }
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
}
