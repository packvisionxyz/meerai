use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::PI;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::gltf_mesh::{GltfComponentType, RenderError};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PbrMaterialSpec {
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
}

impl Default for PbrMaterialSpec {
    fn default() -> Self {
        Self {
            base_color: [0.43, 0.66, 1.0, 1.0],
            metallic: 0.25,
            roughness: 0.4,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProceduralMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub material: PbrMaterialSpec,
}

impl ProceduralMesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_material(mut self, material: PbrMaterialSpec) -> Self {
        self.material = material;
        self
    }

    pub fn translate(&mut self, offset: [f32; 3]) -> &mut Self {
        for p in &mut self.positions {
            p[0] += offset[0];
            p[1] += offset[1];
            p[2] += offset[2];
        }
        self
    }

    pub fn merge(&mut self, other: &ProceduralMesh) -> &mut Self {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.indices.extend(other.indices.iter().map(|i| base + i));
        self
    }

    pub fn add_box(&mut self, center: [f32; 3], half: [f32; 3]) -> &mut Self {
        let faces: [([[f32; 3]; 4], [f32; 3]); 6] = [
            (
                [
                    [-1.0, -1.0, 1.0],
                    [1.0, -1.0, 1.0],
                    [1.0, 1.0, 1.0],
                    [-1.0, 1.0, 1.0],
                ],
                [0.0, 0.0, 1.0],
            ),
            (
                [
                    [1.0, -1.0, -1.0],
                    [-1.0, -1.0, -1.0],
                    [-1.0, 1.0, -1.0],
                    [1.0, 1.0, -1.0],
                ],
                [0.0, 0.0, -1.0],
            ),
            (
                [
                    [1.0, -1.0, 1.0],
                    [1.0, -1.0, -1.0],
                    [1.0, 1.0, -1.0],
                    [1.0, 1.0, 1.0],
                ],
                [1.0, 0.0, 0.0],
            ),
            (
                [
                    [-1.0, -1.0, -1.0],
                    [-1.0, -1.0, 1.0],
                    [-1.0, 1.0, 1.0],
                    [-1.0, 1.0, -1.0],
                ],
                [-1.0, 0.0, 0.0],
            ),
            (
                [
                    [-1.0, 1.0, 1.0],
                    [1.0, 1.0, 1.0],
                    [1.0, 1.0, -1.0],
                    [-1.0, 1.0, -1.0],
                ],
                [0.0, 1.0, 0.0],
            ),
            (
                [
                    [-1.0, -1.0, -1.0],
                    [1.0, -1.0, -1.0],
                    [1.0, -1.0, 1.0],
                    [-1.0, -1.0, 1.0],
                ],
                [0.0, -1.0, 0.0],
            ),
        ];
        for (corners, n) in faces {
            let base = self.positions.len() as u32;
            for c in corners {
                self.positions.push([
                    center[0] + c[0] * half[0],
                    center[1] + c[1] * half[1],
                    center[2] + c[2] * half[2],
                ]);
                self.normals.push(n);
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        self
    }

    pub fn add_uv_sphere(
        &mut self,
        center: [f32; 3],
        radius: f32,
        stacks: u32,
        slices: u32,
    ) -> &mut Self {
        let stacks = stacks.max(2);
        let slices = slices.max(3);
        let base = self.positions.len() as u32;
        for i in 0..=stacks {
            let v = i as f32 / stacks as f32;
            let phi = v * PI;
            let (sin_p, cos_p) = phi.sin_cos();
            for j in 0..=slices {
                let u = j as f32 / slices as f32;
                let theta = u * 2.0 * PI;
                let (sin_t, cos_t) = theta.sin_cos();
                let n = [sin_p * cos_t, cos_p, sin_p * sin_t];
                self.normals.push(n);
                self.positions.push([
                    center[0] + n[0] * radius,
                    center[1] + n[1] * radius,
                    center[2] + n[2] * radius,
                ]);
            }
        }
        let row = slices + 1;
        for i in 0..stacks {
            for j in 0..slices {
                let a = base + i * row + j;
                let b = a + row;
                let c = b + 1;
                let d = a + 1;
                if i > 0 {
                    self.indices.extend_from_slice(&[a, b, d]);
                }
                if i < stacks - 1 {
                    self.indices.extend_from_slice(&[d, b, c]);
                }
            }
        }
        self
    }

    pub fn add_cylinder(
        &mut self,
        center: [f32; 3],
        radius_bottom: f32,
        radius_top: f32,
        height: f32,
        segments: u32,
    ) -> &mut Self {
        let segs = segments.max(3);
        let half_h = height * 0.5;
        let slope_y = (radius_bottom - radius_top) / height.max(1e-6);
        let side_base = self.positions.len() as u32;
        for i in 0..=segs {
            let theta = (i as f32 / segs as f32) * 2.0 * PI;
            let (sin_t, cos_t) = theta.sin_cos();
            let n = normalize([cos_t, slope_y, sin_t]);
            self.positions.push([
                center[0] + cos_t * radius_bottom,
                center[1] - half_h,
                center[2] + sin_t * radius_bottom,
            ]);
            self.normals.push(n);
            self.positions.push([
                center[0] + cos_t * radius_top,
                center[1] + half_h,
                center[2] + sin_t * radius_top,
            ]);
            self.normals.push(n);
        }
        for i in 0..segs {
            let a = side_base + i * 2;
            let b = a + 1;
            let c = a + 2;
            let d = a + 3;
            self.indices.extend_from_slice(&[a, b, c, c, b, d]);
        }
        if radius_bottom > 0.0 {
            let bot_center = self.positions.len() as u32;
            self.positions
                .push([center[0], center[1] - half_h, center[2]]);
            self.normals.push([0.0, -1.0, 0.0]);
            for i in 0..=segs {
                let theta = (i as f32 / segs as f32) * 2.0 * PI;
                let (sin_t, cos_t) = theta.sin_cos();
                self.positions.push([
                    center[0] + cos_t * radius_bottom,
                    center[1] - half_h,
                    center[2] + sin_t * radius_bottom,
                ]);
                self.normals.push([0.0, -1.0, 0.0]);
            }
            for i in 0..segs {
                self.indices.extend_from_slice(&[
                    bot_center,
                    bot_center + 1 + i,
                    bot_center + 2 + i,
                ]);
            }
        }
        if radius_top > 0.0 {
            let top_center = self.positions.len() as u32;
            self.positions
                .push([center[0], center[1] + half_h, center[2]]);
            self.normals.push([0.0, 1.0, 0.0]);
            for i in 0..=segs {
                let theta = (i as f32 / segs as f32) * 2.0 * PI;
                let (sin_t, cos_t) = theta.sin_cos();
                self.positions.push([
                    center[0] + cos_t * radius_top,
                    center[1] + half_h,
                    center[2] + sin_t * radius_top,
                ]);
                self.normals.push([0.0, 1.0, 0.0]);
            }
            for i in 0..segs {
                self.indices.extend_from_slice(&[
                    top_center,
                    top_center + 2 + i,
                    top_center + 1 + i,
                ]);
            }
        }
        self
    }

    pub fn add_torus(
        &mut self,
        center: [f32; 3],
        major_radius: f32,
        minor_radius: f32,
        major_segments: u32,
        minor_segments: u32,
    ) -> &mut Self {
        let maj = major_segments.max(3);
        let min = minor_segments.max(3);
        let base = self.positions.len() as u32;
        for i in 0..=maj {
            let u = (i as f32 / maj as f32) * 2.0 * PI;
            let (sin_u, cos_u) = u.sin_cos();
            for j in 0..=min {
                let v = (j as f32 / min as f32) * 2.0 * PI;
                let (sin_v, cos_v) = v.sin_cos();
                let r = major_radius + minor_radius * cos_v;
                self.positions.push([
                    center[0] + r * cos_u,
                    center[1] + minor_radius * sin_v,
                    center[2] + r * sin_u,
                ]);
                self.normals.push([cos_v * cos_u, sin_v, cos_v * sin_u]);
            }
        }
        let row = min + 1;
        for i in 0..maj {
            for j in 0..min {
                let a = base + i * row + j;
                let b = a + row;
                let c = b + 1;
                let d = a + 1;
                self.indices.extend_from_slice(&[a, b, d, d, b, c]);
            }
        }
        self
    }

    pub fn add_capsule(
        &mut self,
        center: [f32; 3],
        radius: f32,
        length: f32,
        segments: u32,
    ) -> &mut Self {
        let r = radius.max(0.01);
        let half_cyl = (length * 0.5).max(0.0);
        let segs = segments.max(6);
        let hemi = (segs / 2).max(3);
        let mut profile = Vec::with_capacity((hemi * 2 + 2) as usize);
        for i in 0..=hemi {
            let a = (i as f32 / hemi as f32) * (PI * 0.5);
            let y = center[1] - half_cyl - a.cos() * r;
            let rad = (a.sin() * r).max(0.0005);
            profile.push([rad, y]);
        }
        for i in 0..=hemi {
            let a = (i as f32 / hemi as f32) * (PI * 0.5);
            let y = center[1] + half_cyl + a.sin() * r;
            let rad = (a.cos() * r).max(0.0005);
            profile.push([rad, y]);
        }
        let base_len = self.positions.len();
        self.add_lathe(&profile, segs);
        for p in &mut self.positions[base_len..] {
            p[0] += center[0];
            p[2] += center[2];
        }
        self
    }

    pub fn add_lathe(&mut self, profile_ry: &[[f32; 2]], segments: u32) -> &mut Self {
        if profile_ry.len() < 2 {
            return self;
        }
        let segs = segments.max(3);
        let base = self.positions.len() as u32;
        let count = profile_ry.len();
        for (pi, &[r, y]) in profile_ry.iter().enumerate() {
            let prev = profile_ry[pi.saturating_sub(1)];
            let next = profile_ry[(pi + 1).min(count - 1)];
            let dr = next[0] - prev[0];
            let dy = next[1] - prev[1];
            let len = (dr * dr + dy * dy).sqrt().max(1e-6);
            let nr = dy / len;
            let ny = -dr / len;
            for j in 0..=segs {
                let theta = (j as f32 / segs as f32) * 2.0 * PI;
                let (sin_t, cos_t) = theta.sin_cos();
                self.positions.push([r * cos_t, y, r * sin_t]);
                self.normals.push(normalize([nr * cos_t, ny, nr * sin_t]));
            }
        }
        let row = segs + 1;
        for i in 0..(count as u32 - 1) {
            for j in 0..segs {
                let a = base + i * row + j;
                let b = a + row;
                let c = b + 1;
                let d = a + 1;
                self.indices.extend_from_slice(&[a, b, d, d, b, c]);
            }
        }
        self
    }

    pub fn to_glb_bytes(&self, name: &str) -> Result<Vec<u8>, RenderError> {
        if self.positions.is_empty() || self.indices.is_empty() {
            return Err(RenderError::InvalidAsset(
                "procedural mesh has no geometry".to_string(),
            ));
        }
        if self.positions.len() != self.normals.len() {
            return Err(RenderError::InvalidAsset(
                "procedural mesh normals length does not match positions".to_string(),
            ));
        }
        if !self.indices.len().is_multiple_of(3) {
            return Err(RenderError::InvalidAsset(
                "procedural mesh index count must be a multiple of 3".to_string(),
            ));
        }
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for k in 0..3 {
                if !p[k].is_finite() {
                    return Err(RenderError::InvalidAsset(
                        "procedural mesh contains non-finite position".to_string(),
                    ));
                }
                min_p[k] = min_p[k].min(p[k]);
                max_p[k] = max_p[k].max(p[k]);
            }
        }

        let mut bin = Vec::with_capacity(
            self.positions.len() * 12 + self.normals.len() * 12 + self.indices.len() * 4,
        );
        let pos_offset = bin.len();
        for p in &self.positions {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_offset;

        let norm_offset = bin.len();
        for n in &self.normals {
            for c in n {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let norm_len = bin.len() - norm_offset;

        let idx_offset = bin.len();
        for i in &self.indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_offset;

        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }

        let doc = json!({
            "asset": { "version": "2.0", "generator": "meerai-studio-render" },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "name": name, "mesh": 0 }],
            "materials": [{
                "name": format!("{name}_mat"),
                "pbrMetallicRoughness": {
                    "baseColorFactor": self.material.base_color,
                    "metallicFactor": self.material.metallic.clamp(0.0, 1.0),
                    "roughnessFactor": self.material.roughness.clamp(0.0, 1.0)
                }
            }],
            "meshes": [{
                "name": name,
                "primitives": [{
                    "attributes": { "POSITION": 0, "NORMAL": 1 },
                    "indices": 2,
                    "material": 0
                }]
            }],
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": pos_offset, "byteLength": pos_len, "target": 34962 },
                { "buffer": 0, "byteOffset": norm_offset, "byteLength": norm_len, "target": 34962 },
                { "buffer": 0, "byteOffset": idx_offset, "byteLength": idx_len, "target": 34963 }
            ],
            "accessors": [
                {
                    "bufferView": 0,
                    "componentType": GltfComponentType::Float as u32,
                    "count": self.positions.len(),
                    "type": "VEC3",
                    "min": min_p,
                    "max": max_p
                },
                {
                    "bufferView": 1,
                    "componentType": GltfComponentType::Float as u32,
                    "count": self.normals.len(),
                    "type": "VEC3"
                },
                {
                    "bufferView": 2,
                    "componentType": GltfComponentType::UnsignedInt as u32,
                    "count": self.indices.len(),
                    "type": "SCALAR"
                }
            ]
        });

        let mut json_bytes =
            serde_json::to_vec(&doc).map_err(|err| RenderError::InvalidAsset(err.to_string()))?;
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let total_u32 = u32::try_from(total_len)
            .map_err(|_| RenderError::LimitExceeded("GLB exceeds 4 GiB".to_string()))?;

        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&total_u32.to_le_bytes());
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&json_bytes);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum RigPrimitiveShape {
    Box {
        center: [f32; 3],
        half: [f32; 3],
    },
    Sphere {
        center: [f32; 3],
        radius: f32,
        #[serde(default = "default_stacks")]
        stacks: u32,
        #[serde(default = "default_slices")]
        slices: u32,
    },
    Cylinder {
        center: [f32; 3],
        radius_bottom: f32,
        radius_top: f32,
        height: f32,
        #[serde(default = "default_slices")]
        segments: u32,
    },
    Capsule {
        center: [f32; 3],
        radius: f32,
        length: f32,
        #[serde(default = "default_slices")]
        segments: u32,
    },
    Torus {
        center: [f32; 3],
        major_radius: f32,
        minor_radius: f32,
        #[serde(default = "default_slices")]
        major_segments: u32,
        #[serde(default = "default_stacks")]
        minor_segments: u32,
    },
    Lathe {
        #[serde(default)]
        offset: [f32; 3],
        profile_ry: Vec<[f32; 2]>,
        #[serde(default = "default_slices")]
        segments: u32,
    },
}

fn default_stacks() -> u32 {
    8
}

fn default_slices() -> u32 {
    12
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigBoneSpec {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub pivot: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigPartSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bone: Option<String>,
    #[serde(default)]
    pub blend_parent_weight: f32,
    #[serde(default = "default_part_color")]
    pub color_rgba: [f32; 4],
    #[serde(flatten)]
    pub geometry: RigPrimitiveShape,
}

fn default_part_color() -> [f32; 4] {
    [0.72, 0.78, 0.88, 1.0]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RigMotionCurve {
    #[default]
    EaseInOut,
    Spring,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProceduralMotionPreset {
    IdleBreathe,
    WalkCycle,
    GestureCue,
    SecondarySway,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigBoneKeyframe {
    pub time_s: f32,
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation_offset: Option<[f32; 3]>,
    #[serde(default)]
    pub curve: RigMotionCurve,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigAnimationClipSpec {
    pub name: String,
    pub duration_s: f32,
    #[serde(default = "default_sample_fps")]
    pub sample_fps: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<ProceduralMotionPreset>,
    #[serde(default)]
    pub tracks: BTreeMap<String, Vec<RigBoneKeyframe>>,
}

fn default_sample_fps() -> u32 {
    24
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiggedGlbSpec {
    pub name: String,
    #[serde(default = "default_rig_metallic")]
    pub metallic: f32,
    #[serde(default = "default_rig_roughness")]
    pub roughness: f32,
    #[serde(default)]
    pub bones: Vec<RigBoneSpec>,
    pub parts: Vec<RigPartSpec>,
    #[serde(default)]
    pub animations: Vec<RigAnimationClipSpec>,
}

fn default_rig_metallic() -> f32 {
    0.15
}

fn default_rig_roughness() -> f32 {
    0.55
}

fn euler_xyz_deg_to_quat(rot_deg: [f32; 3]) -> [f32; 4] {
    let rx = rot_deg[0].to_radians() * 0.5;
    let ry = rot_deg[1].to_radians() * 0.5;
    let rz = rot_deg[2].to_radians() * 0.5;
    let (sx, cx) = rx.sin_cos();
    let (sy, cy) = ry.sin_cos();
    let (sz, cz) = rz.sin_cos();
    let q = [
        sx * cy * cz + cx * sy * sz,
        cx * sy * cz - sx * cy * sz,
        cx * cy * sz + sx * sy * cz,
        cx * cy * cz - sx * sy * sz,
    ];
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3])
        .sqrt()
        .max(1e-6);
    [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
}

fn preset_bone_rotation_deg(
    preset: ProceduralMotionPreset,
    bone_name: &str,
    u: f32,
) -> ([f32; 3], [f32; 3]) {
    let lower = bone_name.to_ascii_lowercase();
    let tau = 2.0 * PI;
    let w = tau * u;
    match preset {
        ProceduralMotionPreset::IdleBreathe => {
            if lower.contains("chest") || lower.contains("spine") || lower.contains("torso") {
                ([w.sin() * 2.2, 0.0, 0.0], [0.0, w.sin() * 0.012, 0.0])
            } else if lower.contains("head") || lower.contains("neck") {
                (
                    [(w - 0.5).sin() * 2.8, (w * 0.5).sin() * 3.5, 0.0],
                    [0.0; 3],
                )
            } else if lower.contains("arm") && lower.contains("left") {
                ([0.0, 0.0, (w - 0.35).sin() * 2.0], [0.0; 3])
            } else if lower.contains("arm") && lower.contains("right") {
                ([0.0, 0.0, -(w - 0.35).sin() * 2.0], [0.0; 3])
            } else {
                ([0.0; 3], [0.0; 3])
            }
        }
        ProceduralMotionPreset::WalkCycle => {
            if lower.contains("hip") || lower.contains("pelvis") || lower == "root" {
                (
                    [0.0, w.sin() * 4.0, w.cos() * 2.5],
                    [0.0, (2.0 * w).sin().abs() * 0.025, 0.0],
                )
            } else if lower.contains("spine") || lower.contains("chest") {
                ([2.5, -(w - 0.25).sin() * 4.5, 0.0], [0.0; 3])
            } else if lower.contains("head") {
                ([0.0, -(w - 0.45).sin() * 2.0, 0.0], [0.0; 3])
            } else if lower.contains("left") && lower.contains("leg") && !lower.contains("lower") {
                ([w.sin() * 24.0, 0.0, 0.0], [0.0; 3])
            } else if lower.contains("right") && lower.contains("leg") && !lower.contains("lower") {
                ([-w.sin() * 24.0, 0.0, 0.0], [0.0; 3])
            } else if lower.contains("left")
                && (lower.contains("shin") || lower.contains("lower_leg"))
            {
                ([(w - 0.5).sin().max(0.0) * 28.0, 0.0, 0.0], [0.0; 3])
            } else if lower.contains("right")
                && (lower.contains("shin") || lower.contains("lower_leg"))
            {
                ([-(w - 0.5).sin().max(0.0) * 28.0, 0.0, 0.0], [0.0; 3])
            } else if lower.contains("left") && lower.contains("arm") && !lower.contains("lower") {
                ([-w.sin() * 20.0, 0.0, 0.0], [0.0; 3])
            } else if lower.contains("right") && lower.contains("arm") && !lower.contains("lower") {
                ([w.sin() * 20.0, 0.0, 0.0], [0.0; 3])
            } else {
                ([0.0; 3], [0.0; 3])
            }
        }
        ProceduralMotionPreset::GestureCue => {
            if lower.contains("head") {
                ([0.0, (w.min(PI * 0.5)).sin() * 10.0, 0.0], [0.0; 3])
            } else if lower.contains("spine") || lower.contains("chest") {
                ([0.0, ((w - 0.2).max(0.0)).sin() * 6.0, 0.0], [0.0; 3])
            } else if lower.contains("right") && lower.contains("arm") {
                ([-(w - 0.35).sin().max(0.0) * 32.0, 0.0, -8.0], [0.0; 3])
            } else if lower.contains("left") && lower.contains("arm") {
                ([-(w - 0.45).sin().max(0.0) * 18.0, 0.0, 8.0], [0.0; 3])
            } else {
                ([0.0; 3], [0.0; 3])
            }
        }
        ProceduralMotionPreset::SecondarySway => {
            let phase = (w - 0.6).sin();
            ([phase * 6.0, 0.0, (w - 0.85).cos() * 4.5], [0.0; 3])
        }
    }
}

fn eval_curve(curve: RigMotionCurve, u: f32) -> f32 {
    let x = u.clamp(0.0, 1.0);
    match curve {
        RigMotionCurve::Linear => x,
        RigMotionCurve::EaseInOut => x * x * (3.0 - 2.0 * x),
        RigMotionCurve::Spring => {
            let decay = (-6.0 * x).exp();
            (1.0 - decay * (x * 10.0).cos()).clamp(-0.15, 1.15)
        }
    }
}

fn sample_keyframe_track(keys: &[RigBoneKeyframe], t: f32) -> ([f32; 3], [f32; 3]) {
    if keys.is_empty() {
        return ([0.0; 3], [0.0; 3]);
    }
    if t <= keys[0].time_s {
        return (
            keys[0].rotation_deg,
            keys[0].translation_offset.unwrap_or([0.0; 3]),
        );
    }
    for pair in keys.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if t <= b.time_s {
            let span = (b.time_s - a.time_s).max(1e-5);
            let e = eval_curve(a.curve, (t - a.time_s) / span);
            let ta = a.translation_offset.unwrap_or([0.0; 3]);
            let tb = b.translation_offset.unwrap_or([0.0; 3]);
            return (
                [
                    a.rotation_deg[0] + (b.rotation_deg[0] - a.rotation_deg[0]) * e,
                    a.rotation_deg[1] + (b.rotation_deg[1] - a.rotation_deg[1]) * e,
                    a.rotation_deg[2] + (b.rotation_deg[2] - a.rotation_deg[2]) * e,
                ],
                [
                    ta[0] + (tb[0] - ta[0]) * e,
                    ta[1] + (tb[1] - ta[1]) * e,
                    ta[2] + (tb[2] - ta[2]) * e,
                ],
            );
        }
    }
    let last = &keys[keys.len() - 1];
    (
        last.rotation_deg,
        last.translation_offset.unwrap_or([0.0; 3]),
    )
}

pub fn build_rigged_glb_bytes(spec: &RiggedGlbSpec) -> Result<Vec<u8>, RenderError> {
    if spec.name.trim().is_empty() {
        return Err(RenderError::InvalidAsset(
            "rigged GLB name must not be empty".to_string(),
        ));
    }
    if spec.parts.is_empty() {
        return Err(RenderError::InvalidAsset(
            "rigged GLB requires at least one part".to_string(),
        ));
    }

    let mut bone_index_by_name = HashMap::<String, usize>::new();
    for (idx, b) in spec.bones.iter().enumerate() {
        let name = b.name.trim();
        if name.is_empty() {
            return Err(RenderError::InvalidAsset(
                "bone name must not be empty".to_string(),
            ));
        }
        if bone_index_by_name.insert(name.to_string(), idx).is_some() {
            return Err(RenderError::InvalidAsset(format!(
                "duplicate bone name '{name}'"
            )));
        }
    }
    let mut parent_indices: Vec<Option<usize>> = Vec::with_capacity(spec.bones.len());
    let mut children_by_bone: Vec<Vec<usize>> = vec![Vec::new(); spec.bones.len()];
    for (idx, b) in spec.bones.iter().enumerate() {
        let p_opt = match b.parent.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(pn) => {
                let &pi = bone_index_by_name.get(pn).ok_or_else(|| {
                    RenderError::InvalidAsset(format!(
                        "bone '{}' references unknown parent '{pn}'",
                        b.name
                    ))
                })?;
                if pi == idx {
                    return Err(RenderError::InvalidAsset(format!(
                        "bone '{}' cannot be its own parent",
                        b.name
                    )));
                }
                children_by_bone[pi].push(idx);
                Some(pi)
            }
            None => None,
        };
        parent_indices.push(p_opt);
    }
    let mut visited = HashSet::new();
    let mut stack: Vec<usize> = parent_indices
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.is_none().then_some(i))
        .collect();
    while let Some(u) = stack.pop() {
        if visited.insert(u) {
            stack.extend(children_by_bone[u].iter().copied());
        }
    }
    if visited.len() != spec.bones.len() {
        return Err(RenderError::InvalidAsset(
            "bone hierarchy contains a cycle".to_string(),
        ));
    }

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 3]> = Vec::new();
    let mut joints_attr: Vec<[u16; 4]> = Vec::new();
    let mut weights_attr: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for part in &spec.parts {
        let mut pm = ProceduralMesh::new();
        match &part.geometry {
            RigPrimitiveShape::Box { center, half } => {
                pm.add_box(*center, *half);
            }
            RigPrimitiveShape::Sphere {
                center,
                radius,
                stacks,
                slices,
            } => {
                pm.add_uv_sphere(*center, *radius, *stacks, *slices);
            }
            RigPrimitiveShape::Cylinder {
                center,
                radius_bottom,
                radius_top,
                height,
                segments,
            } => {
                pm.add_cylinder(*center, *radius_bottom, *radius_top, *height, *segments);
            }
            RigPrimitiveShape::Capsule {
                center,
                radius,
                length,
                segments,
            } => {
                pm.add_capsule(*center, *radius, *length, *segments);
            }
            RigPrimitiveShape::Torus {
                center,
                major_radius,
                minor_radius,
                major_segments,
                minor_segments,
            } => {
                pm.add_torus(
                    *center,
                    *major_radius,
                    *minor_radius,
                    *major_segments,
                    *minor_segments,
                );
            }
            RigPrimitiveShape::Lathe {
                offset,
                profile_ry,
                segments,
            } => {
                pm.add_lathe(profile_ry, *segments);
                pm.translate(*offset);
            }
        }
        let rgb = [
            part.color_rgba[0].clamp(0.0, 1.0),
            part.color_rgba[1].clamp(0.0, 1.0),
            part.color_rgba[2].clamp(0.0, 1.0),
        ];
        let base = positions.len() as u32;
        let bound_joint = if spec.bones.is_empty() {
            0usize
        } else if let Some(bname) = part
            .bone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            *bone_index_by_name.get(bname).ok_or_else(|| {
                RenderError::InvalidAsset(format!(
                    "part '{}' references unknown bone '{bname}'",
                    part.id
                ))
            })?
        } else {
            0usize
        };
        let parent_joint = if !spec.bones.is_empty() {
            parent_indices[bound_joint]
        } else {
            None
        };
        let blend_w = part.blend_parent_weight.clamp(0.0, 0.45);
        for (pi, &p) in pm.positions.iter().enumerate() {
            positions.push(p);
            normals.push(pm.normals[pi]);
            colors.push(rgb);
            if !spec.bones.is_empty() {
                if let Some(pidx) = parent_joint
                    && blend_w > 1e-4
                {
                    let pivot = spec.bones[bound_joint].pivot;
                    let dist = ((p[0] - pivot[0]).powi(2)
                        + (p[1] - pivot[1]).powi(2)
                        + (p[2] - pivot[2]).powi(2))
                    .sqrt();
                    let factor = (1.0 - (dist / 0.25).clamp(0.0, 1.0)) * blend_w;
                    let w0 = 1.0 - factor;
                    let w1 = factor;
                    joints_attr.push([bound_joint as u16, pidx as u16, 0, 0]);
                    weights_attr.push([w0, w1, 0.0, 0.0]);
                } else {
                    joints_attr.push([bound_joint as u16, 0, 0, 0]);
                    weights_attr.push([1.0, 0.0, 0.0, 0.0]);
                }
            }
        }
        indices.extend(pm.indices.into_iter().map(|i| base + i));
    }

    if positions.is_empty() || indices.is_empty() {
        return Err(RenderError::InvalidAsset(
            "rigged GLB produced no triangles".to_string(),
        ));
    }

    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for p in &positions {
        for k in 0..3 {
            if !p[k].is_finite() {
                return Err(RenderError::InvalidAsset(
                    "rigged GLB contains non-finite vertex position".to_string(),
                ));
            }
            min_p[k] = min_p[k].min(p[k]);
            max_p[k] = max_p[k].max(p[k]);
        }
    }

    let mut bin = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();

    let push_bv = |bin: &mut Vec<u8>,
                   buffer_views: &mut Vec<serde_json::Value>,
                   bytes: &[u8],
                   target: Option<u32>|
     -> usize {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let off = bin.len();
        bin.extend_from_slice(bytes);
        let len = bytes.len();
        let mut bv = json!({ "buffer": 0, "byteOffset": off, "byteLength": len });
        if let Some(t) = target {
            bv["target"] = json!(t);
        }
        let idx = buffer_views.len();
        buffer_views.push(bv);
        idx
    };

    let mut pos_bytes = Vec::with_capacity(positions.len() * 12);
    for p in &positions {
        for c in p {
            pos_bytes.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_bv = push_bv(&mut bin, &mut buffer_views, &pos_bytes, Some(34962));
    let pos_acc = accessors.len();
    accessors.push(json!({
        "bufferView": pos_bv,
        "componentType": GltfComponentType::Float as u32,
        "count": positions.len(),
        "type": "VEC3",
        "min": min_p,
        "max": max_p
    }));

    let mut norm_bytes = Vec::with_capacity(normals.len() * 12);
    for n in &normals {
        for c in n {
            norm_bytes.extend_from_slice(&c.to_le_bytes());
        }
    }
    let norm_bv = push_bv(&mut bin, &mut buffer_views, &norm_bytes, Some(34962));
    let norm_acc = accessors.len();
    accessors.push(json!({
        "bufferView": norm_bv,
        "componentType": GltfComponentType::Float as u32,
        "count": normals.len(),
        "type": "VEC3"
    }));

    let mut col_bytes = Vec::with_capacity(colors.len() * 12);
    for c in &colors {
        for ch in c {
            col_bytes.extend_from_slice(&ch.to_le_bytes());
        }
    }
    let col_bv = push_bv(&mut bin, &mut buffer_views, &col_bytes, Some(34962));
    let col_acc = accessors.len();
    accessors.push(json!({
        "bufferView": col_bv,
        "componentType": GltfComponentType::Float as u32,
        "count": colors.len(),
        "type": "VEC3"
    }));

    let mut prim_attrs = json!({
        "POSITION": pos_acc,
        "NORMAL": norm_acc,
        "COLOR_0": col_acc,
    });

    if !spec.bones.is_empty() {
        let mut j_bytes = Vec::with_capacity(joints_attr.len() * 8);
        for row in &joints_attr {
            for j in row {
                j_bytes.extend_from_slice(&j.to_le_bytes());
            }
        }
        let j_bv = push_bv(&mut bin, &mut buffer_views, &j_bytes, Some(34962));
        let j_acc = accessors.len();
        accessors.push(json!({
            "bufferView": j_bv,
            "componentType": GltfComponentType::UnsignedShort as u32,
            "count": joints_attr.len(),
            "type": "VEC4"
        }));

        let mut w_bytes = Vec::with_capacity(weights_attr.len() * 16);
        for row in &weights_attr {
            for w in row {
                w_bytes.extend_from_slice(&w.to_le_bytes());
            }
        }
        let w_bv = push_bv(&mut bin, &mut buffer_views, &w_bytes, Some(34962));
        let w_acc = accessors.len();
        accessors.push(json!({
            "bufferView": w_bv,
            "componentType": GltfComponentType::Float as u32,
            "count": weights_attr.len(),
            "type": "VEC4"
        }));

        prim_attrs["JOINTS_0"] = json!(j_acc);
        prim_attrs["WEIGHTS_0"] = json!(w_acc);
    }

    let mut idx_bytes = Vec::with_capacity(indices.len() * 4);
    for i in &indices {
        idx_bytes.extend_from_slice(&i.to_le_bytes());
    }
    let idx_bv = push_bv(&mut bin, &mut buffer_views, &idx_bytes, Some(34963));
    let idx_acc = accessors.len();
    accessors.push(json!({
        "bufferView": idx_bv,
        "componentType": GltfComponentType::UnsignedInt as u32,
        "count": indices.len(),
        "type": "SCALAR"
    }));

    let mut nodes_json = Vec::new();
    let mut scene_roots = Vec::new();
    let mesh_node_idx = 0usize;
    let mut mesh_node = json!({ "name": spec.name, "mesh": 0 });
    if !spec.bones.is_empty() {
        mesh_node["skin"] = json!(0);
    }
    nodes_json.push(mesh_node);
    scene_roots.push(mesh_node_idx);

    let mut skins_json = Vec::new();
    let mut animations_json = Vec::new();

    if !spec.bones.is_empty() {
        let bone_node_offset = 1usize;
        let mut joint_nodes = Vec::with_capacity(spec.bones.len());
        let mut ibm_bytes = Vec::with_capacity(spec.bones.len() * 64);
        for (bi, b) in spec.bones.iter().enumerate() {
            let p_pivot = parent_indices[bi]
                .map(|pi| spec.bones[pi].pivot)
                .unwrap_or([0.0; 3]);
            let local_t = [
                b.pivot[0] - p_pivot[0],
                b.pivot[1] - p_pivot[1],
                b.pivot[2] - p_pivot[2],
            ];
            let mut node = json!({
                "name": b.name,
                "translation": local_t,
            });
            if !children_by_bone[bi].is_empty() {
                let ch: Vec<usize> = children_by_bone[bi]
                    .iter()
                    .map(|c| c + bone_node_offset)
                    .collect();
                node["children"] = json!(ch);
            }
            nodes_json.push(node);
            joint_nodes.push(bi + bone_node_offset);
            if parent_indices[bi].is_none() {
                scene_roots.push(bi + bone_node_offset);
            }
            let ibm = [
                1.0f32,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                -b.pivot[0],
                -b.pivot[1],
                -b.pivot[2],
                1.0,
            ];
            for v in ibm {
                ibm_bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let ibm_bv = push_bv(&mut bin, &mut buffer_views, &ibm_bytes, None);
        let ibm_acc = accessors.len();
        accessors.push(json!({
            "bufferView": ibm_bv,
            "componentType": GltfComponentType::Float as u32,
            "count": spec.bones.len(),
            "type": "MAT4"
        }));
        skins_json.push(json!({
            "name": format!("{}_skin", spec.name),
            "joints": joint_nodes,
            "inverseBindMatrices": ibm_acc,
            "skeleton": joint_nodes[0],
        }));

        for clip in &spec.animations {
            let dur = clip.duration_s.max(0.1);
            let fps = clip.sample_fps.clamp(8, 60) as f32;
            let sample_count = ((dur * fps).round() as usize).max(2) + 1;
            let mut times = Vec::with_capacity(sample_count);
            for si in 0..sample_count {
                times.push(dur * (si as f32 / (sample_count - 1) as f32));
            }
            let mut time_bytes = Vec::with_capacity(times.len() * 4);
            for t in &times {
                time_bytes.extend_from_slice(&t.to_le_bytes());
            }
            let t_bv = push_bv(&mut bin, &mut buffer_views, &time_bytes, None);
            let t_acc = accessors.len();
            accessors.push(json!({
                "bufferView": t_bv,
                "componentType": GltfComponentType::Float as u32,
                "count": times.len(),
                "type": "SCALAR",
                "min": [times[0]],
                "max": [times[times.len() - 1]]
            }));

            let mut samplers = Vec::new();
            let mut channels = Vec::new();
            for (bi, bone) in spec.bones.iter().enumerate() {
                let explicit = clip.tracks.get(&bone.name);
                if clip.preset.is_none() && explicit.is_none() {
                    continue;
                }
                let p_pivot = parent_indices[bi]
                    .map(|pi| spec.bones[pi].pivot)
                    .unwrap_or([0.0; 3]);
                let base_t = [
                    bone.pivot[0] - p_pivot[0],
                    bone.pivot[1] - p_pivot[1],
                    bone.pivot[2] - p_pivot[2],
                ];
                let mut rot_bytes = Vec::with_capacity(times.len() * 16);
                let mut tr_bytes = Vec::with_capacity(times.len() * 12);
                let mut has_tr = false;
                let mut sorted_keys = explicit.cloned().unwrap_or_default();
                sorted_keys.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));

                for &t in &times {
                    let u = (t / dur).clamp(0.0, 1.0);
                    let (mut rot_deg, mut tr_off) = match clip.preset {
                        Some(preset) => preset_bone_rotation_deg(preset, &bone.name, u),
                        None => ([0.0; 3], [0.0; 3]),
                    };
                    if !sorted_keys.is_empty() {
                        let (kr, kt) = sample_keyframe_track(&sorted_keys, t);
                        rot_deg[0] += kr[0];
                        rot_deg[1] += kr[1];
                        rot_deg[2] += kr[2];
                        tr_off[0] += kt[0];
                        tr_off[1] += kt[1];
                        tr_off[2] += kt[2];
                    }
                    if tr_off[0].abs() > 1e-5 || tr_off[1].abs() > 1e-5 || tr_off[2].abs() > 1e-5 {
                        has_tr = true;
                    }
                    let q = euler_xyz_deg_to_quat(rot_deg);
                    for c in q {
                        rot_bytes.extend_from_slice(&c.to_le_bytes());
                    }
                    let ft = [
                        base_t[0] + tr_off[0],
                        base_t[1] + tr_off[1],
                        base_t[2] + tr_off[2],
                    ];
                    for c in ft {
                        tr_bytes.extend_from_slice(&c.to_le_bytes());
                    }
                }
                let r_bv = push_bv(&mut bin, &mut buffer_views, &rot_bytes, None);
                let r_acc = accessors.len();
                accessors.push(json!({
                    "bufferView": r_bv,
                    "componentType": GltfComponentType::Float as u32,
                    "count": times.len(),
                    "type": "VEC4"
                }));
                let s_idx = samplers.len();
                samplers.push(json!({
                    "input": t_acc,
                    "interpolation": "LINEAR",
                    "output": r_acc
                }));
                channels.push(json!({
                    "sampler": s_idx,
                    "target": { "node": bi + bone_node_offset, "path": "rotation" }
                }));

                if has_tr {
                    let tr_bv = push_bv(&mut bin, &mut buffer_views, &tr_bytes, None);
                    let tr_acc = accessors.len();
                    accessors.push(json!({
                        "bufferView": tr_bv,
                        "componentType": GltfComponentType::Float as u32,
                        "count": times.len(),
                        "type": "VEC3"
                    }));
                    let ts_idx = samplers.len();
                    samplers.push(json!({
                        "input": t_acc,
                        "interpolation": "LINEAR",
                        "output": tr_acc
                    }));
                    channels.push(json!({
                        "sampler": ts_idx,
                        "target": { "node": bi + bone_node_offset, "path": "translation" }
                    }));
                }
            }
            if !channels.is_empty() {
                animations_json.push(json!({
                    "name": clip.name,
                    "samplers": samplers,
                    "channels": channels
                }));
            }
        }
    }

    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let mut doc = json!({
        "asset": { "version": "2.0", "generator": "meerai-studio-render" },
        "scene": 0,
        "scenes": [{ "nodes": scene_roots }],
        "nodes": nodes_json,
        "materials": [{
            "name": format!("{}_mat", spec.name),
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                "metallicFactor": spec.metallic.clamp(0.0, 1.0),
                "roughnessFactor": spec.roughness.clamp(0.05, 1.0)
            }
        }],
        "meshes": [{
            "name": spec.name,
            "primitives": [{
                "attributes": prim_attrs,
                "indices": idx_acc,
                "material": 0
            }]
        }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": buffer_views,
        "accessors": accessors
    });
    if !skins_json.is_empty() {
        doc["skins"] = json!(skins_json);
    }
    if !animations_json.is_empty() {
        doc["animations"] = json!(animations_json);
    }

    let mut json_bytes =
        serde_json::to_vec(&doc).map_err(|err| RenderError::InvalidAsset(err.to_string()))?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let total_u32 = u32::try_from(total_len)
        .map_err(|_| RenderError::LimitExceeded("GLB exceeds 4 GiB".to_string()))?;
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total_u32.to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Ok(out)
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len <= 1e-6 {
        [0.0, 1.0, 0.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gltf_mesh::{extract_glb_geometry, inspect_glb};
    use crate::raster::render_mesh_6_angle_turntable_pngs;

    #[test]
    fn procedural_and_rigged_glb_export_valid_geometry_skins_and_turntables() {
        let mut mesh = ProceduralMesh::new();
        mesh.add_box([0.0, 0.25, 0.0], [0.6, 0.25, 0.6]);
        mesh.add_cylinder([0.0, 0.75, 0.0], 0.25, 0.15, 0.5, 12);
        mesh.add_uv_sphere([0.0, 1.15, 0.0], 0.2, 8, 12);
        let expected_tris = mesh.indices.len() / 3;
        let glb = mesh.to_glb_bytes("beacon").unwrap();
        let summary = inspect_glb(&glb).unwrap();
        assert_eq!(summary.format, crate::gltf_mesh::MeshFormat::Glb);
        assert_eq!(summary.mesh_count, 1);
        assert_eq!(summary.node_count, 1);
        assert_eq!(summary.material_count, 1);
        let geom = extract_glb_geometry(&glb).unwrap();
        assert_eq!(geom.triangles.len(), expected_tris);
        assert!(geom.bounds_min.iter().all(|v| v.is_finite()));
        assert!(geom.bounds_max.iter().all(|v| v.is_finite()));
        assert!(geom.bounds_min[1] < geom.bounds_max[1]);
        let frames =
            render_mesh_6_angle_turntable_pngs(&geom, [14, 16, 20], "slate", 64, 64).unwrap();
        assert_eq!(frames.len(), 6);
        assert!(frames.iter().all(|(_, png)| png.starts_with(b"\x89PNG")));

        let spec = RiggedGlbSpec {
            name: "hero".to_string(),
            metallic: 0.1,
            roughness: 0.6,
            bones: vec![
                RigBoneSpec {
                    name: "hips".to_string(),
                    parent: None,
                    pivot: [0.0, 0.9, 0.0],
                },
                RigBoneSpec {
                    name: "spine".to_string(),
                    parent: Some("hips".to_string()),
                    pivot: [0.0, 1.1, 0.0],
                },
                RigBoneSpec {
                    name: "left_upper_leg".to_string(),
                    parent: Some("hips".to_string()),
                    pivot: [0.12, 0.9, 0.0],
                },
            ],
            parts: vec![
                RigPartSpec {
                    id: "pelvis".to_string(),
                    bone: Some("hips".to_string()),
                    blend_parent_weight: 0.0,
                    color_rgba: [0.25, 0.35, 0.55, 1.0],
                    geometry: RigPrimitiveShape::Box {
                        center: [0.0, 0.9, 0.0],
                        half: [0.18, 0.12, 0.12],
                    },
                },
                RigPartSpec {
                    id: "torso".to_string(),
                    bone: Some("spine".to_string()),
                    blend_parent_weight: 0.3,
                    color_rgba: [0.4, 0.65, 0.85, 1.0],
                    geometry: RigPrimitiveShape::Capsule {
                        center: [0.0, 1.25, 0.0],
                        radius: 0.16,
                        length: 0.25,
                        segments: 10,
                    },
                },
                RigPartSpec {
                    id: "l_leg".to_string(),
                    bone: Some("left_upper_leg".to_string()),
                    blend_parent_weight: 0.25,
                    color_rgba: [0.2, 0.25, 0.3, 1.0],
                    geometry: RigPrimitiveShape::Cylinder {
                        center: [0.12, 0.45, 0.0],
                        radius_bottom: 0.06,
                        radius_top: 0.08,
                        height: 0.9,
                        segments: 10,
                    },
                },
            ],
            animations: vec![RigAnimationClipSpec {
                name: "walk".to_string(),
                duration_s: 1.0,
                sample_fps: 16,
                preset: Some(ProceduralMotionPreset::WalkCycle),
                tracks: BTreeMap::new(),
            }],
        };
        let rig_glb = build_rigged_glb_bytes(&spec).unwrap();
        let rig_summary = inspect_glb(&rig_glb).unwrap();
        assert_eq!(rig_summary.skin_count, 1);
        assert_eq!(rig_summary.joint_count, 3);
        assert_eq!(rig_summary.animation_count, 1);
        assert_eq!(rig_summary.animation_clips, vec!["walk"]);
        let geo_health = crate::gltf_mesh::analyze_glb_geometry_health(&rig_glb).unwrap();
        assert!(geo_health.pass, "geo warnings: {:?}", geo_health.warnings);
        let rig_health = crate::gltf_mesh::analyze_glb_rig_health(&rig_glb).unwrap();
        assert!(rig_health.pass, "rig warnings: {:?}", rig_health.warnings);
        assert_eq!(rig_health.unnormalized_weight_vertices, 0);
        assert_eq!(rig_health.out_of_range_joint_indices, 0);
        assert_eq!(rig_health.clips.len(), 1);
        let rig_geom = extract_glb_geometry(&rig_glb).unwrap();
        let rig_frames =
            render_mesh_6_angle_turntable_pngs(&rig_geom, [14, 16, 20], "slate", 64, 64).unwrap();
        assert_eq!(rig_frames.len(), 6);
    }
}
