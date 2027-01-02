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
    fn procedural_glb_round_trips_through_inspector_and_turntable() {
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
    }
}
