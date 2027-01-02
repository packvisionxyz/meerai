use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};
use crate::qa::{draw_line_rgba8, fill_circle_rgba8, fill_rect_rgba8};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoseGesturePreset {
    NeutralStand,
    OpenArms,
    CheekFists,
    PointHair,
    PointBlouse,
    PointSkirt,
    HipSwayLeft,
    HipSwayRight,
    WaveRight,
    WalkStrideLeft,
    WalkStrideRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoseJointId {
    Nose,
    LeftEye,
    RightEye,
    Neck,
    RightShoulder,
    RightElbow,
    RightWrist,
    RightIndexTip,
    LeftShoulder,
    LeftElbow,
    LeftWrist,
    LeftIndexTip,
    MidHip,
    RightHip,
    RightKnee,
    RightAnkle,
    LeftHip,
    LeftKnee,
    LeftAnkle,
}

impl PoseJointId {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "nose" => Some(Self::Nose),
            "left_eye" => Some(Self::LeftEye),
            "right_eye" => Some(Self::RightEye),
            "neck" => Some(Self::Neck),
            "right_shoulder" => Some(Self::RightShoulder),
            "right_elbow" => Some(Self::RightElbow),
            "right_wrist" => Some(Self::RightWrist),
            "right_index_tip" => Some(Self::RightIndexTip),
            "left_shoulder" => Some(Self::LeftShoulder),
            "left_elbow" => Some(Self::LeftElbow),
            "left_wrist" => Some(Self::LeftWrist),
            "left_index_tip" => Some(Self::LeftIndexTip),
            "mid_hip" => Some(Self::MidHip),
            "right_hip" => Some(Self::RightHip),
            "right_knee" => Some(Self::RightKnee),
            "right_ankle" => Some(Self::RightAnkle),
            "left_hip" => Some(Self::LeftHip),
            "left_knee" => Some(Self::LeftKnee),
            "left_ankle" => Some(Self::LeftAnkle),
            _ => None,
        }
    }

    pub fn is_head(self) -> bool {
        matches!(self, Self::Nose | Self::LeftEye | Self::RightEye)
    }

    pub fn is_hand(self) -> bool {
        matches!(
            self,
            Self::RightWrist | Self::RightIndexTip | Self::LeftWrist | Self::LeftIndexTip
        )
    }

    pub fn is_torso(self) -> bool {
        matches!(
            self,
            Self::Neck | Self::RightShoulder | Self::LeftShoulder | Self::MidHip
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoseProportionSpec {
    #[serde(default = "default_center_x")]
    pub center_x: f64,
    #[serde(default = "default_ground_y")]
    pub ground_y: f64,
    #[serde(default = "default_height_norm")]
    pub height_norm: f64,
    #[serde(default = "default_head_ratio")]
    pub head_height_ratio: f64,
    #[serde(default = "default_shoulder_ratio")]
    pub shoulder_width_ratio: f64,
}

fn default_center_x() -> f64 {
    0.5
}

fn default_ground_y() -> f64 {
    0.88
}

fn default_height_norm() -> f64 {
    0.68
}

fn default_head_ratio() -> f64 {
    0.13
}

fn default_shoulder_ratio() -> f64 {
    0.24
}

impl Default for PoseProportionSpec {
    fn default() -> Self {
        Self {
            center_x: default_center_x(),
            ground_y: default_ground_y(),
            height_norm: default_height_norm(),
            head_height_ratio: default_head_ratio(),
            shoulder_width_ratio: default_shoulder_ratio(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoseBeatCue {
    pub time_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<PoseGesturePreset>,
    #[serde(default)]
    pub joint_overrides: BTreeMap<String, [f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskTargetRegion {
    UpperGarment,
    LowerGarment,
    FullOutfit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProtectiveMaskWindow {
    pub id: String,
    pub region: MaskTargetRegion,
    pub start_frame: u32,
    pub end_frame: u32,
    #[serde(default = "default_true")]
    pub protect_head: bool,
    #[serde(default = "default_true")]
    pub protect_hands: bool,
    #[serde(default = "default_hand_radius")]
    pub hand_radius_norm: f64,
}

fn default_true() -> bool {
    true
}

fn default_hand_radius() -> f64 {
    0.045
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoseGuideSpec {
    pub id: String,
    #[serde(default = "default_pose_w")]
    pub width: u32,
    #[serde(default = "default_pose_h")]
    pub height: u32,
    #[serde(default = "default_pose_fps")]
    pub fps: f64,
    pub duration_ms: u64,
    #[serde(default)]
    pub proportions: PoseProportionSpec,
    #[serde(default)]
    pub cues: Vec<PoseBeatCue>,
    #[serde(default)]
    pub mask_windows: Vec<ProtectiveMaskWindow>,
}

fn default_pose_w() -> u32 {
    896
}

fn default_pose_h() -> u32 {
    1632
}

fn default_pose_fps() -> f64 {
    24.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoseGuideAuditReport {
    pub id: String,
    pub pass: bool,
    pub frame_count: u32,
    pub head_to_shoulder_ratio: f64,
    pub proportion_ok: bool,
    pub out_of_frame_frames: u32,
    pub max_cue_wrist_error_px: f64,
    pub hand_protected_frames: u32,
    pub loop_seam_joint_delta_px: f64,
    pub warnings: Vec<String>,
}

pub fn parse_pose_guide(raw: &str) -> Result<PoseGuideSpec, KernelError> {
    let spec: PoseGuideSpec = parse_jsonc(raw)?;
    if spec.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "pose guide id must not be empty".to_string(),
        ));
    }
    if !(16..=3840).contains(&spec.width) || !(16..=3840).contains(&spec.height) {
        return Err(KernelError::Validation(
            "pose guide width/height must be between 16 and 3840".to_string(),
        ));
    }
    if !(1.0..=120.0).contains(&spec.fps) {
        return Err(KernelError::Validation(
            "pose guide fps must be between 1 and 120".to_string(),
        ));
    }
    let frames = pose_frame_count(&spec);
    if !(1..=1800).contains(&frames) {
        return Err(KernelError::Validation(format!(
            "pose guide frame count {frames} must be between 1 and 1800"
        )));
    }
    Ok(spec)
}

pub fn pose_frame_count(spec: &PoseGuideSpec) -> u32 {
    ((spec.duration_ms as f64 / 1000.0) * spec.fps)
        .round()
        .max(1.0) as u32
}

fn preset_joints(
    prop: &PoseProportionSpec,
    preset: PoseGesturePreset,
) -> BTreeMap<PoseJointId, [f64; 2]> {
    let cx = prop.center_x;
    let gy = prop.ground_y;
    let h = prop.height_norm;
    let half_s = h * prop.shoulder_width_ratio * 0.5;
    let head_h = h * prop.head_height_ratio;
    let hip_w = half_s * 0.68;

    let neck_y = gy - h * 0.80;
    let sh_y = gy - h * 0.78;
    let nose_y = neck_y - head_h * 0.52;
    let eye_y = nose_y - head_h * 0.16;
    let eye_dx = half_s * 0.24;
    let hip_y = gy - h * 0.48;
    let knee_y = gy - h * 0.24;

    let mut hip_shift = 0.0;
    let mut torso_lean = 0.0;
    let mut head_dx = 0.0;
    let (mut l_elbow, mut l_wrist, mut l_tip) = (
        [cx + half_s * 1.18, sh_y + h * 0.16],
        [cx + half_s * 1.24, sh_y + h * 0.30],
        [cx + half_s * 1.25, sh_y + h * 0.34],
    );
    let (mut r_elbow, mut r_wrist, mut r_tip) = (
        [cx - half_s * 1.18, sh_y + h * 0.16],
        [cx - half_s * 1.24, sh_y + h * 0.30],
        [cx - half_s * 1.25, sh_y + h * 0.34],
    );
    let (mut l_ankle_y, mut r_ankle_y) = (gy, gy);
    let (mut l_knee_x, mut r_knee_x) = (cx + hip_w, cx - hip_w);

    match preset {
        PoseGesturePreset::NeutralStand => {}
        PoseGesturePreset::OpenArms => {
            r_elbow = [cx - half_s * 1.8, sh_y + h * 0.02];
            r_wrist = [cx - half_s * 2.45, sh_y - h * 0.02];
            r_tip = [cx - half_s * 2.68, sh_y - h * 0.03];
            l_elbow = [cx + half_s * 1.8, sh_y + h * 0.02];
            l_wrist = [cx + half_s * 2.45, sh_y - h * 0.02];
            l_tip = [cx + half_s * 2.68, sh_y - h * 0.03];
        }
        PoseGesturePreset::CheekFists => {
            r_elbow = [cx - half_s * 1.45, sh_y + h * 0.12];
            r_wrist = [cx - half_s * 0.56, nose_y + head_h * 0.08];
            r_tip = [cx - half_s * 0.44, nose_y + head_h * 0.02];
            l_elbow = [cx + half_s * 1.45, sh_y + h * 0.12];
            l_wrist = [cx + half_s * 0.56, nose_y + head_h * 0.08];
            l_tip = [cx + half_s * 0.44, nose_y + head_h * 0.02];
        }
        PoseGesturePreset::PointHair => {
            r_elbow = [cx - half_s * 1.75, sh_y - h * 0.02];
            r_wrist = [cx - half_s * 0.92, eye_y - head_h * 0.18];
            r_tip = [cx - half_s * 0.58, eye_y - head_h * 0.42];
            l_elbow = [cx + half_s * 1.75, sh_y - h * 0.02];
            l_wrist = [cx + half_s * 0.92, eye_y - head_h * 0.18];
            l_tip = [cx + half_s * 0.58, eye_y - head_h * 0.42];
        }
        PoseGesturePreset::PointBlouse => {
            r_elbow = [cx - half_s * 1.38, sh_y + h * 0.14];
            r_wrist = [cx - half_s * 0.42, sh_y + h * 0.14];
            r_tip = [cx - half_s * 0.16, sh_y + h * 0.13];
            l_elbow = [cx + half_s * 1.38, sh_y + h * 0.14];
            l_wrist = [cx + half_s * 0.42, sh_y + h * 0.14];
            l_tip = [cx + half_s * 0.16, sh_y + h * 0.13];
        }
        PoseGesturePreset::PointSkirt => {
            r_elbow = [cx - half_s * 1.28, hip_y - h * 0.08];
            r_wrist = [cx - half_s * 0.52, hip_y + h * 0.05];
            r_tip = [cx - half_s * 0.28, hip_y + h * 0.14];
            l_elbow = [cx + half_s * 1.28, hip_y - h * 0.08];
            l_wrist = [cx + half_s * 0.52, hip_y + h * 0.05];
            l_tip = [cx + half_s * 0.28, hip_y + h * 0.14];
        }
        PoseGesturePreset::HipSwayLeft => {
            hip_shift = half_s * 0.28;
            torso_lean = -half_s * 0.10;
            head_dx = -half_s * 0.08;
            r_elbow = [cx - half_s * 1.55, sh_y + h * 0.10];
            r_wrist = [cx - half_s * 1.05, hip_y - h * 0.04];
            r_tip = [cx - half_s * 0.85, hip_y - h * 0.04];
            l_elbow = [cx + half_s * 1.48, sh_y + h * 0.06];
            l_wrist = [cx + half_s * 0.96, sh_y - h * 0.06];
            l_tip = [cx + half_s * 0.88, sh_y - h * 0.11];
        }
        PoseGesturePreset::HipSwayRight => {
            hip_shift = -half_s * 0.28;
            torso_lean = half_s * 0.10;
            head_dx = half_s * 0.08;
            l_elbow = [cx + half_s * 1.55, sh_y + h * 0.10];
            l_wrist = [cx + half_s * 1.05, hip_y - h * 0.04];
            l_tip = [cx + half_s * 0.85, hip_y - h * 0.04];
            r_elbow = [cx - half_s * 1.48, sh_y + h * 0.06];
            r_wrist = [cx - half_s * 0.96, sh_y - h * 0.06];
            r_tip = [cx - half_s * 0.88, sh_y - h * 0.11];
        }
        PoseGesturePreset::WaveRight => {
            r_elbow = [cx - half_s * 1.75, sh_y + h * 0.02];
            r_wrist = [cx - half_s * 1.98, neck_y - head_h * 0.15];
            r_tip = [cx - half_s * 2.02, eye_y - head_h * 0.45];
        }
        PoseGesturePreset::WalkStrideLeft => {
            l_knee_x = cx + hip_w * 0.85;
            l_ankle_y = gy - h * 0.04;
            r_knee_x = cx - hip_w * 1.15;
            r_elbow = [cx - half_s * 1.35, sh_y + h * 0.10];
            r_wrist = [cx - half_s * 1.10, hip_y - h * 0.06];
            r_tip = [cx - half_s * 1.00, hip_y - h * 0.02];
            l_elbow = [cx + half_s * 1.30, sh_y + h * 0.18];
            l_wrist = [cx + half_s * 1.45, hip_y + h * 0.02];
            l_tip = [cx + half_s * 1.48, hip_y + h * 0.06];
        }
        PoseGesturePreset::WalkStrideRight => {
            r_knee_x = cx - hip_w * 0.85;
            r_ankle_y = gy - h * 0.04;
            l_knee_x = cx + hip_w * 1.15;
            l_elbow = [cx + half_s * 1.35, sh_y + h * 0.10];
            l_wrist = [cx + half_s * 1.10, hip_y - h * 0.06];
            l_tip = [cx + half_s * 1.00, hip_y - h * 0.02];
            r_elbow = [cx - half_s * 1.30, sh_y + h * 0.18];
            r_wrist = [cx - half_s * 1.45, hip_y + h * 0.02];
            r_tip = [cx - half_s * 1.48, hip_y + h * 0.06];
        }
    }

    let mut m = BTreeMap::new();
    m.insert(PoseJointId::Nose, [cx + torso_lean + head_dx, nose_y]);
    m.insert(
        PoseJointId::LeftEye,
        [cx + torso_lean + head_dx + eye_dx, eye_y],
    );
    m.insert(
        PoseJointId::RightEye,
        [cx + torso_lean + head_dx - eye_dx, eye_y],
    );
    m.insert(PoseJointId::Neck, [cx + torso_lean, neck_y]);
    m.insert(PoseJointId::RightShoulder, [cx + torso_lean - half_s, sh_y]);
    m.insert(PoseJointId::RightElbow, r_elbow);
    m.insert(PoseJointId::RightWrist, r_wrist);
    m.insert(PoseJointId::RightIndexTip, r_tip);
    m.insert(PoseJointId::LeftShoulder, [cx + torso_lean + half_s, sh_y]);
    m.insert(PoseJointId::LeftElbow, l_elbow);
    m.insert(PoseJointId::LeftWrist, l_wrist);
    m.insert(PoseJointId::LeftIndexTip, l_tip);
    m.insert(PoseJointId::MidHip, [cx + hip_shift, hip_y]);
    m.insert(PoseJointId::RightHip, [cx + hip_shift - hip_w, hip_y]);
    m.insert(PoseJointId::RightKnee, [r_knee_x + hip_shift * 0.5, knee_y]);
    m.insert(PoseJointId::RightAnkle, [cx - hip_w, r_ankle_y]);
    m.insert(PoseJointId::LeftHip, [cx + hip_shift + hip_w, hip_y]);
    m.insert(PoseJointId::LeftKnee, [l_knee_x + hip_shift * 0.5, knee_y]);
    m.insert(PoseJointId::LeftAnkle, [cx + hip_w, l_ankle_y]);
    m
}

fn cue_joints(prop: &PoseProportionSpec, cue: &PoseBeatCue) -> BTreeMap<PoseJointId, [f64; 2]> {
    let mut m = preset_joints(prop, cue.preset.unwrap_or(PoseGesturePreset::NeutralStand));
    for (k, v) in &cue.joint_overrides {
        if let Some(id) = PoseJointId::parse(k) {
            m.insert(id, *v);
        }
    }
    m
}

fn smoothstep(u: f64) -> f64 {
    let x = u.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn phase_lagged_u(joint: PoseJointId, u: f64) -> f64 {
    let base = u.clamp(0.0, 1.0);
    let warped = if joint.is_head() {
        (base * 1.15).min(1.0)
    } else if joint.is_hand() {
        ((base - 0.12) / 0.88).clamp(0.0, 1.0)
    } else if joint.is_torso() {
        ((base - 0.04) / 0.96).clamp(0.0, 1.0)
    } else {
        base
    };
    smoothstep(warped)
}

pub fn evaluate_pose_guide_frame(
    spec: &PoseGuideSpec,
    frame_idx: u32,
) -> BTreeMap<PoseJointId, [f64; 2]> {
    let time_ms = ((frame_idx as f64 / spec.fps) * 1000.0).round() as u64;
    let mut sorted: Vec<&PoseBeatCue> = spec.cues.iter().collect();
    sorted.sort_by_key(|c| c.time_ms);

    let mut out = if sorted.is_empty() {
        preset_joints(&spec.proportions, PoseGesturePreset::NeutralStand)
    } else if time_ms <= sorted[0].time_ms {
        cue_joints(&spec.proportions, sorted[0])
    } else if time_ms >= sorted[sorted.len() - 1].time_ms {
        cue_joints(&spec.proportions, sorted[sorted.len() - 1])
    } else {
        let mut interp = cue_joints(&spec.proportions, sorted[0]);
        for pair in sorted.windows(2) {
            let a = pair[0];
            let b = pair[1];
            if time_ms >= a.time_ms && time_ms <= b.time_ms {
                let span = b.time_ms.saturating_sub(a.time_ms);
                let ja = cue_joints(&spec.proportions, a);
                let jb = cue_joints(&spec.proportions, b);
                if span == 0 || time_ms == b.time_ms {
                    interp = jb;
                } else if time_ms == a.time_ms {
                    interp = ja;
                } else {
                    let u = (time_ms - a.time_ms) as f64 / span as f64;
                    for (joint, pa) in ja {
                        let pb = jb.get(&joint).copied().unwrap_or(pa);
                        let e = phase_lagged_u(joint, u);
                        interp.insert(
                            joint,
                            [pa[0] + (pb[0] - pa[0]) * e, pa[1] + (pb[1] - pa[1]) * e],
                        );
                    }
                }
                break;
            }
        }
        interp
    };

    let is_exact_cue = sorted.iter().any(|c| c.time_ms == time_ms);
    if !is_exact_cue {
        let phase = (frame_idx as f64 / spec.fps) * 2.0 * std::f64::consts::PI * 0.35;
        let breath = phase.sin() * 0.0025;
        for j in [
            PoseJointId::Neck,
            PoseJointId::LeftShoulder,
            PoseJointId::RightShoulder,
            PoseJointId::Nose,
            PoseJointId::LeftEye,
            PoseJointId::RightEye,
        ] {
            if let Some(p) = out.get_mut(&j) {
                p[1] -= breath;
            }
        }
    }
    out
}

pub fn audit_pose_guide(spec: &PoseGuideSpec) -> PoseGuideAuditReport {
    let frame_count = pose_frame_count(spec);
    let head_to_shoulder_ratio =
        spec.proportions.head_height_ratio / spec.proportions.shoulder_width_ratio.max(0.01);
    let proportion_ok = (0.35..=0.72).contains(&head_to_shoulder_ratio);

    let mut out_of_frame_frames = 0u32;
    let mut hand_protected_frames = 0u32;
    let w_f = spec.width as f64;
    let h_f = spec.height as f64;

    for f in 0..frame_count {
        let joints = evaluate_pose_guide_frame(spec, f);
        let oob = joints
            .values()
            .any(|p| p[0] < 0.02 || p[0] > 0.98 || p[1] < 0.02 || p[1] > 0.98);
        if oob {
            out_of_frame_frames += 1;
        }
        let in_mask_window = spec
            .mask_windows
            .iter()
            .any(|mw| mw.protect_hands && f >= mw.start_frame && f <= mw.end_frame);
        if in_mask_window && hand_overlaps_garment(&joints, spec.proportions.shoulder_width_ratio) {
            hand_protected_frames += 1;
        }
    }

    let mut max_cue_wrist_error_px = 0.0f64;
    for cue in &spec.cues {
        let frame_idx = (((cue.time_ms as f64 / 1000.0) * spec.fps).round() as u32)
            .min(frame_count.saturating_sub(1));
        let target = cue_joints(&spec.proportions, cue);
        let actual = evaluate_pose_guide_frame(spec, frame_idx);
        for wj in [PoseJointId::LeftWrist, PoseJointId::RightWrist] {
            if let (Some(a), Some(t)) = (actual.get(&wj), target.get(&wj)) {
                let dx = (a[0] - t[0]) * w_f;
                let dy = (a[1] - t[1]) * h_f;
                let err = (dx * dx + dy * dy).sqrt();
                if err > max_cue_wrist_error_px {
                    max_cue_wrist_error_px = err;
                }
            }
        }
    }

    let first = evaluate_pose_guide_frame(spec, 0);
    let last = evaluate_pose_guide_frame(spec, frame_count.saturating_sub(1));
    let mut loop_seam_joint_delta_px = 0.0f64;
    for (j, p0) in &first {
        if let Some(p1) = last.get(j) {
            let dx = (p1[0] - p0[0]) * w_f;
            let dy = (p1[1] - p0[1]) * h_f;
            let d = (dx * dx + dy * dy).sqrt();
            if d > loop_seam_joint_delta_px {
                loop_seam_joint_delta_px = d;
            }
        }
    }

    let mut warnings = Vec::new();
    if head_to_shoulder_ratio > 0.72 {
        warnings.push(format!(
            "head_to_shoulder_ratio ({head_to_shoulder_ratio:.2}) exceeds 0.72 (bobblehead distortion risk at full-body distance)"
        ));
    } else if head_to_shoulder_ratio < 0.35 {
        warnings.push(format!(
            "head_to_shoulder_ratio ({head_to_shoulder_ratio:.2}) is below 0.35 (undersized head ratio)"
        ));
    }
    if out_of_frame_frames > 0 {
        warnings.push(format!(
            "{out_of_frame_frames} frame(s) place joints outside safe frame margins"
        ));
    }
    if max_cue_wrist_error_px > 24.0 {
        warnings.push(format!(
            "max cue wrist alignment error is {max_cue_wrist_error_px:.1} px (> 24 px)"
        ));
    }

    let round2 = |v: f64| (v * 100.0).round() / 100.0;
    PoseGuideAuditReport {
        id: spec.id.clone(),
        pass: proportion_ok && out_of_frame_frames == 0,
        frame_count,
        head_to_shoulder_ratio: round2(head_to_shoulder_ratio),
        proportion_ok,
        out_of_frame_frames,
        max_cue_wrist_error_px: round2(max_cue_wrist_error_px),
        hand_protected_frames,
        loop_seam_joint_delta_px: round2(loop_seam_joint_delta_px),
        warnings,
    }
}

fn garment_bbox(
    joints: &BTreeMap<PoseJointId, [f64; 2]>,
    region: MaskTargetRegion,
    shoulder_width_ratio: f64,
) -> (f64, f64, f64, f64) {
    let ls = joints
        .get(&PoseJointId::LeftShoulder)
        .copied()
        .unwrap_or([0.58, 0.35]);
    let rs = joints
        .get(&PoseJointId::RightShoulder)
        .copied()
        .unwrap_or([0.42, 0.35]);
    let lh = joints
        .get(&PoseJointId::LeftHip)
        .copied()
        .unwrap_or([0.56, 0.56]);
    let rh = joints
        .get(&PoseJointId::RightHip)
        .copied()
        .unwrap_or([0.44, 0.56]);
    let la = joints
        .get(&PoseJointId::LeftAnkle)
        .copied()
        .unwrap_or([0.56, 0.88]);
    let ra = joints
        .get(&PoseJointId::RightAnkle)
        .copied()
        .unwrap_or([0.44, 0.88]);

    let pad_x = (shoulder_width_ratio * 0.28).max(0.045);
    match region {
        MaskTargetRegion::UpperGarment => {
            let min_x = (rs[0].min(ls[0]).min(rh[0]).min(lh[0]) - pad_x).clamp(0.0, 1.0);
            let max_x = (rs[0].max(ls[0]).max(rh[0]).max(lh[0]) + pad_x).clamp(0.0, 1.0);
            let min_y = (rs[1].min(ls[1]) - 0.02).clamp(0.0, 1.0);
            let max_y = (rh[1].max(lh[1]) + 0.03).clamp(0.0, 1.0);
            (min_x, min_y, max_x, max_y)
        }
        MaskTargetRegion::LowerGarment => {
            let min_x = (rh[0].min(lh[0]).min(ra[0]).min(la[0]) - pad_x * 1.15).clamp(0.0, 1.0);
            let max_x = (rh[0].max(lh[0]).max(ra[0]).max(la[0]) + pad_x * 1.15).clamp(0.0, 1.0);
            let min_y = (rh[1].min(lh[1]) - 0.02).clamp(0.0, 1.0);
            let max_y = (ra[1].max(la[1]) + 0.02).clamp(0.0, 1.0);
            (min_x, min_y, max_x, max_y)
        }
        MaskTargetRegion::FullOutfit => {
            let min_x = (rs[0].min(ls[0]).min(ra[0]).min(la[0]) - pad_x * 1.2).clamp(0.0, 1.0);
            let max_x = (rs[0].max(ls[0]).max(ra[0]).max(la[0]) + pad_x * 1.2).clamp(0.0, 1.0);
            let min_y = (rs[1].min(ls[1]) - 0.02).clamp(0.0, 1.0);
            let max_y = (ra[1].max(la[1]) + 0.02).clamp(0.0, 1.0);
            (min_x, min_y, max_x, max_y)
        }
    }
}

fn hand_overlaps_garment(
    joints: &BTreeMap<PoseJointId, [f64; 2]>,
    shoulder_width_ratio: f64,
) -> bool {
    let (x0, y0, x1, y1) = garment_bbox(joints, MaskTargetRegion::FullOutfit, shoulder_width_ratio);
    for hj in [
        PoseJointId::LeftWrist,
        PoseJointId::LeftIndexTip,
        PoseJointId::RightWrist,
        PoseJointId::RightIndexTip,
    ] {
        if let Some(p) = joints.get(&hj)
            && p[0] >= x0
            && p[0] <= x1
            && p[1] >= y0
            && p[1] <= y1
        {
            return true;
        }
    }
    false
}

pub fn render_pose_guide_frame_rgba8(
    spec: &PoseGuideSpec,
    frame_idx: u32,
    out_w: u32,
    out_h: u32,
) -> (u32, u32, Vec<u8>) {
    let w = out_w.clamp(64, 1024);
    let h = out_h.clamp(64, 1024);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    fill_rect_rgba8(&mut buf, w, h, 0, 0, w, h, [0, 0, 0, 255]);

    let joints = evaluate_pose_guide_frame(spec, frame_idx);
    let to_px = |p: [f64; 2]| -> (i32, i32) {
        (
            (p[0] * (w as f64 - 1.0)).round() as i32,
            (p[1] * (h as f64 - 1.0)).round() as i32,
        )
    };
    let line_t = (w.min(h) / 64).clamp(2, 6);
    let dot_r = (w.min(h) / 56).clamp(2, 5);

    let bones: &[(PoseJointId, PoseJointId, [u8; 4])] = &[
        (PoseJointId::Neck, PoseJointId::MidHip, [0, 220, 120, 255]),
        (PoseJointId::Neck, PoseJointId::Nose, [255, 80, 180, 255]),
        (
            PoseJointId::Nose,
            PoseJointId::LeftEye,
            [255, 130, 220, 255],
        ),
        (
            PoseJointId::Nose,
            PoseJointId::RightEye,
            [255, 130, 220, 255],
        ),
        (
            PoseJointId::Neck,
            PoseJointId::RightShoulder,
            [255, 65, 65, 255],
        ),
        (
            PoseJointId::RightShoulder,
            PoseJointId::RightElbow,
            [255, 140, 0, 255],
        ),
        (
            PoseJointId::RightElbow,
            PoseJointId::RightWrist,
            [255, 220, 0, 255],
        ),
        (
            PoseJointId::RightWrist,
            PoseJointId::RightIndexTip,
            [255, 255, 120, 255],
        ),
        (
            PoseJointId::Neck,
            PoseJointId::LeftShoulder,
            [60, 180, 255, 255],
        ),
        (
            PoseJointId::LeftShoulder,
            PoseJointId::LeftElbow,
            [80, 240, 255, 255],
        ),
        (
            PoseJointId::LeftElbow,
            PoseJointId::LeftWrist,
            [110, 120, 255, 255],
        ),
        (
            PoseJointId::LeftWrist,
            PoseJointId::LeftIndexTip,
            [180, 160, 255, 255],
        ),
        (
            PoseJointId::MidHip,
            PoseJointId::RightHip,
            [40, 210, 110, 255],
        ),
        (
            PoseJointId::RightHip,
            PoseJointId::RightKnee,
            [0, 180, 160, 255],
        ),
        (
            PoseJointId::RightKnee,
            PoseJointId::RightAnkle,
            [0, 140, 255, 255],
        ),
        (
            PoseJointId::MidHip,
            PoseJointId::LeftHip,
            [90, 230, 80, 255],
        ),
        (
            PoseJointId::LeftHip,
            PoseJointId::LeftKnee,
            [160, 230, 40, 255],
        ),
        (
            PoseJointId::LeftKnee,
            PoseJointId::LeftAnkle,
            [230, 210, 40, 255],
        ),
    ];
    for &(a, b, color) in bones {
        if let (Some(&pa), Some(&pb)) = (joints.get(&a), joints.get(&b)) {
            let (x0, y0) = to_px(pa);
            let (x1, y1) = to_px(pb);
            draw_line_rgba8(&mut buf, w, h, x0, y0, x1, y1, line_t, color);
        }
    }
    for &p in joints.values() {
        let (x, y) = to_px(p);
        fill_circle_rgba8(&mut buf, w, h, x, y, dot_r, [255, 255, 255, 255]);
    }
    (w, h, buf)
}

pub fn render_protective_mask_frame_rgba8(
    spec: &PoseGuideSpec,
    window: &ProtectiveMaskWindow,
    frame_idx: u32,
    out_w: u32,
    out_h: u32,
) -> (u32, u32, Vec<u8>) {
    let w = out_w.clamp(64, 1024);
    let h = out_h.clamp(64, 1024);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    fill_rect_rgba8(&mut buf, w, h, 0, 0, w, h, [0, 0, 0, 255]);

    if frame_idx < window.start_frame || frame_idx > window.end_frame {
        return (w, h, buf);
    }

    let joints = evaluate_pose_guide_frame(spec, frame_idx);
    let (bx0, by0, bx1, by1) = garment_bbox(
        &joints,
        window.region,
        spec.proportions.shoulder_width_ratio,
    );
    let rx0 = (bx0 * w as f64).floor().max(0.0) as u32;
    let ry0 = (by0 * h as f64).floor().max(0.0) as u32;
    let rx1 = (bx1 * w as f64).ceil().min(w as f64) as u32;
    let ry1 = (by1 * h as f64).ceil().min(h as f64) as u32;
    if rx1 > rx0 && ry1 > ry0 {
        fill_rect_rgba8(
            &mut buf,
            w,
            h,
            rx0,
            ry0,
            rx1 - rx0,
            ry1 - ry0,
            [255, 255, 255, 255],
        );
    }

    let to_px = |p: [f64; 2]| -> (i32, i32) {
        (
            (p[0] * (w as f64 - 1.0)).round() as i32,
            (p[1] * (h as f64 - 1.0)).round() as i32,
        )
    };
    if window.protect_head
        && let Some(&nose) = joints.get(&PoseJointId::Nose)
    {
        let (hx, hy) = to_px(nose);
        let hr =
            (spec.proportions.height_norm * spec.proportions.head_height_ratio * h as f64 * 0.65)
                .round()
                .max(4.0) as u32;
        fill_circle_rgba8(&mut buf, w, h, hx, hy, hr, [0, 0, 0, 255]);
    }
    if window.protect_hands {
        let hand_r = (window.hand_radius_norm.clamp(0.015, 0.14) * w.min(h) as f64)
            .round()
            .max(4.0) as u32;
        let hand_t = (hand_r * 2).max(4);
        for (wrist_id, tip_id) in [
            (PoseJointId::LeftWrist, PoseJointId::LeftIndexTip),
            (PoseJointId::RightWrist, PoseJointId::RightIndexTip),
        ] {
            if let Some(&pw) = joints.get(&wrist_id) {
                let (wx, wy) = to_px(pw);
                fill_circle_rgba8(&mut buf, w, h, wx, wy, hand_r, [0, 0, 0, 255]);
                if let Some(&pt) = joints.get(&tip_id) {
                    let (tx, ty) = to_px(pt);
                    draw_line_rgba8(&mut buf, w, h, wx, wy, tx, ty, hand_t, [0, 0, 0, 255]);
                    fill_circle_rgba8(&mut buf, w, h, tx, ty, hand_r, [0, 0, 0, 255]);
                }
            }
        }
    }
    (w, h, buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pose_guide_catches_bobblehead_and_punches_hand_holes() {
        let bad: PoseGuideSpec = parse_pose_guide(
            r#"{
                "id": "bobble",
                "width": 512,
                "height": 896,
                "fps": 24,
                "duration_ms": 1000,
                "proportions": { "head_height_ratio": 0.25, "shoulder_width_ratio": 0.20 },
                "cues": [{ "time_ms": 0, "preset": "neutral_stand" }]
            }"#,
        )
        .unwrap();
        let bad_report = audit_pose_guide(&bad);
        assert!(!bad_report.proportion_ok);
        assert!(!bad_report.pass);

        let good: PoseGuideSpec = parse_pose_guide(
            r#"{
                "id": "dance_3outfits",
                "width": 896,
                "height": 1632,
                "fps": 24,
                "duration_ms": 2000,
                "cues": [
                    { "time_ms": 0, "preset": "point_hair", "label": "hair" },
                    { "time_ms": 1000, "preset": "point_blouse", "label": "pink" },
                    { "time_ms": 1958, "preset": "point_skirt", "label": "green" }
                ],
                "mask_windows": [
                    { "id": "pink", "region": "upper_garment", "start_frame": 18, "end_frame": 30, "protect_head": true, "protect_hands": true }
                ]
            }"#,
        )
        .unwrap();
        let report = audit_pose_guide(&good);
        assert!(report.pass, "warnings: {:?}", report.warnings);
        assert!(report.max_cue_wrist_error_px < 1.0);
        assert!(report.hand_protected_frames > 0);

        let joints = evaluate_pose_guide_frame(&good, 24);
        let (mw, mh, mask) =
            render_protective_mask_frame_rgba8(&good, &good.mask_windows[0], 24, 160, 288);
        let rw = joints[&PoseJointId::RightWrist];
        let px = (rw[0] * (mw as f64 - 1.0)).round() as u32;
        let py = (rw[1] * (mh as f64 - 1.0)).round() as u32;
        let i = ((py * mw + px) * 4) as usize;
        assert_eq!(mask[i], 0);
        assert!(mask.as_chunks::<4>().0.iter().any(|p| p[0] == 255));
    }
}
