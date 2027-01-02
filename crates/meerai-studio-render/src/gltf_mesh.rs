use serde::{Deserialize, Serialize};
use thiserror::Error;

const MAX_MESH_TRIANGLES: usize = 250_000;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("invalid 3D asset: {0}")]
    InvalidAsset(String),
    #[error("limit exceeded: {0}")]
    LimitExceeded(String),
}

fn default_tri_colors() -> [[u8; 3]; 3] {
    [[186, 198, 218]; 3]
}

fn default_metallic() -> f32 {
    0.15
}

fn default_roughness() -> f32 {
    0.55
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshTriangle {
    pub v: [[f32; 3]; 3],
    pub n: [[f32; 3]; 3],
    #[serde(default = "default_tri_colors")]
    pub color: [[u8; 3]; 3],
    #[serde(default = "default_metallic")]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshGeometry {
    pub triangles: Vec<MeshTriangle>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    #[serde(default)]
    pub has_material_colors: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshGeometryHealth {
    pub triangle_count: usize,
    pub vertex_count: usize,
    pub pass: bool,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub dimensions: [f32; 3],
    pub floor_offset_y: f32,
    pub nan_or_inf_vertices: usize,
    pub degenerate_triangles: usize,
    pub inverted_normal_triangles: usize,
    pub open_boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub is_watertight: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MeshFormat {
    Glb,
    Obj,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GaussianSplatFormat {
    Ply,
    Spz,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GltfComponentType {
    Byte = 5120,
    UnsignedByte = 5121,
    Short = 5122,
    UnsignedShort = 5123,
    UnsignedInt = 5125,
    Float = 5126,
}

impl GltfComponentType {
    pub fn from_u64(raw: u64) -> Option<Self> {
        match raw {
            5120 => Some(Self::Byte),
            5121 => Some(Self::UnsignedByte),
            5122 => Some(Self::Short),
            5123 => Some(Self::UnsignedShort),
            5125 => Some(Self::UnsignedInt),
            5126 => Some(Self::Float),
            _ => None,
        }
    }
}

struct GlbChunks<'a> {
    json: &'a [u8],
    bin: Option<&'a [u8]>,
}

fn parse_glb_chunks(bytes: &[u8]) -> Result<GlbChunks<'_>, RenderError> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err(RenderError::InvalidAsset("invalid GLB magic".to_string()));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 2 {
        return Err(RenderError::InvalidAsset(format!(
            "unsupported GLB version {version}"
        )));
    }
    let mut offset = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: Option<&[u8]> = None;
    while offset + 8 <= bytes.len() {
        let chunk_len = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let chunk_type = &bytes[offset + 4..offset + 8];
        let start = offset + 8;
        let end = start.saturating_add(chunk_len);
        if end > bytes.len() {
            return Err(RenderError::InvalidAsset("truncated GLB chunk".to_string()));
        }
        if chunk_type == b"JSON" {
            json_slice = Some(&bytes[start..end]);
        } else if chunk_type == b"BIN\0" {
            bin_slice = Some(&bytes[start..end]);
        }
        offset = end;
    }
    let json = json_slice.ok_or_else(|| {
        RenderError::InvalidAsset("missing or truncated GLB JSON chunk".to_string())
    })?;
    Ok(GlbChunks {
        json,
        bin: bin_slice,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mesh3dSummary {
    pub format: MeshFormat,
    pub node_count: usize,
    pub mesh_count: usize,
    pub material_count: usize,
    pub animation_count: usize,
    pub has_gaussian_splatting: bool,
    #[serde(default)]
    pub skin_count: usize,
    #[serde(default)]
    pub joint_count: usize,
    #[serde(default)]
    pub morph_target_count: usize,
    #[serde(default)]
    pub animation_clips: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlbClipDiagnostic {
    pub name: String,
    pub duration_s: f32,
    pub channel_count: usize,
    pub interpolations: Vec<String>,
    pub max_rotation_step_deg: f32,
    pub loop_seam_deg: f32,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshRigHealth {
    pub pass: bool,
    pub skin_count: usize,
    pub joint_count: usize,
    pub morph_target_count: usize,
    pub has_node_cycle: bool,
    pub invalid_joint_refs: usize,
    pub unnormalized_weight_vertices: usize,
    pub out_of_range_joint_indices: usize,
    pub clips: Vec<GlbClipDiagnostic>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GaussianSplatSummary {
    pub format: GaussianSplatFormat,
    pub splat_count: usize,
    pub byte_len: usize,
}

pub fn inspect_glb(bytes: &[u8]) -> Result<Mesh3dSummary, RenderError> {
    let chunks = parse_glb_chunks(bytes)?;
    let doc: serde_json::Value = serde_json::from_slice(chunks.json)
        .map_err(|err| RenderError::InvalidAsset(err.to_string()))?;
    let has_gs = doc
        .get("extensionsUsed")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter()
                .any(|x| x.as_str() == Some("KHR_gaussian_splatting"))
        });
    let skins = doc.get("skins").and_then(|v| v.as_array());
    let skin_count = skins.map_or(0, Vec::len);
    let mut unique_joints = std::collections::HashSet::<u64>::new();
    if let Some(arr) = skins {
        for skin in arr {
            if let Some(joints) = skin.get("joints").and_then(|v| v.as_array()) {
                for j in joints {
                    if let Some(idx) = j.as_u64() {
                        unique_joints.insert(idx);
                    }
                }
            }
        }
    }
    let mut morph_target_count = 0usize;
    if let Some(meshes) = doc.get("meshes").and_then(|v| v.as_array()) {
        for mesh in meshes {
            if let Some(prims) = mesh.get("primitives").and_then(|v| v.as_array()) {
                for prim in prims {
                    if let Some(targets) = prim.get("targets").and_then(|v| v.as_array()) {
                        morph_target_count = morph_target_count.max(targets.len());
                    }
                }
            }
        }
    }
    let animation_clips: Vec<String> = doc
        .get("animations")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(i, a)| {
                    a.get("name")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| format!("clip_{i}"))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Mesh3dSummary {
        format: MeshFormat::Glb,
        node_count: doc
            .get("nodes")
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len),
        mesh_count: doc
            .get("meshes")
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len),
        material_count: doc
            .get("materials")
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len),
        animation_count: animation_clips.len(),
        has_gaussian_splatting: has_gs,
        skin_count,
        joint_count: unique_joints.len(),
        morph_target_count,
        animation_clips,
    })
}

pub fn analyze_glb_rig_health(bytes: &[u8]) -> Result<MeshRigHealth, RenderError> {
    let chunks = parse_glb_chunks(bytes)?;
    let bin = chunks.bin.unwrap_or(&[]);
    let doc: serde_json::Value = serde_json::from_slice(chunks.json)
        .map_err(|err| RenderError::InvalidAsset(err.to_string()))?;
    let empty_vec = Vec::new();
    let nodes = doc
        .get("nodes")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);
    let skins = doc
        .get("skins")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);
    let meshes = doc
        .get("meshes")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);
    let accessors = doc
        .get("accessors")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);
    let buffer_views = doc
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);
    let animations = doc
        .get("animations")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);

    let mut children_map: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (idx, node) in nodes.iter().enumerate() {
        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
            for ch in children {
                if let Some(ci) = ch.as_u64().map(|v| v as usize)
                    && ci < nodes.len()
                {
                    children_map[idx].push(ci);
                }
            }
        }
    }
    let mut state = vec![0u8; nodes.len()];
    let mut has_node_cycle = false;
    fn dfs_cycle(u: usize, adj: &[Vec<usize>], state: &mut [u8]) -> bool {
        state[u] = 1;
        for &v in &adj[u] {
            if state[v] == 1 {
                return true;
            }
            if state[v] == 0 && dfs_cycle(v, adj, state) {
                return true;
            }
        }
        state[u] = 2;
        false
    }
    for i in 0..nodes.len() {
        if state[i] == 0 && dfs_cycle(i, &children_map, &mut state) {
            has_node_cycle = true;
            break;
        }
    }

    let mut unique_joints = std::collections::HashSet::<u64>::new();
    let mut invalid_joint_refs = 0usize;
    let mut max_skin_joints = 0usize;
    for skin in skins {
        if let Some(joints) = skin.get("joints").and_then(|v| v.as_array()) {
            max_skin_joints = max_skin_joints.max(joints.len());
            for j in joints {
                match j.as_u64() {
                    Some(idx) if (idx as usize) < nodes.len() => {
                        unique_joints.insert(idx);
                    }
                    _ => invalid_joint_refs += 1,
                }
            }
        }
    }

    let mut morph_target_count = 0usize;
    let mut unnormalized_weight_vertices = 0usize;
    let mut out_of_range_joint_indices = 0usize;
    for mesh in meshes {
        let Some(prims) = mesh.get("primitives").and_then(|v| v.as_array()) else {
            continue;
        };
        for prim in prims {
            if let Some(targets) = prim.get("targets").and_then(|v| v.as_array()) {
                morph_target_count = morph_target_count.max(targets.len());
            }
            let Some(attrs) = prim.get("attributes") else {
                continue;
            };
            if let Some(ji) = attrs.get("JOINTS_0").and_then(|v| v.as_u64())
                && max_skin_joints > 0
                && let Some(rows) = read_vec4_u16(bin, accessors, buffer_views, ji as usize)
            {
                for row in rows {
                    if row.iter().any(|&idx| (idx as usize) >= max_skin_joints) {
                        out_of_range_joint_indices += 1;
                    }
                }
            }
            if let Some(wi) = attrs.get("WEIGHTS_0").and_then(|v| v.as_u64())
                && let Some(rows) = read_vec4_f32(bin, accessors, buffer_views, wi as usize)
            {
                for row in rows {
                    let sum = row[0] + row[1] + row[2] + row[3];
                    if sum > 1e-5 && (sum - 1.0).abs() > 0.02 {
                        unnormalized_weight_vertices += 1;
                    }
                }
            }
        }
    }

    let mut warnings = Vec::new();
    let mut clips = Vec::with_capacity(animations.len());
    for (ci, anim) in animations.iter().enumerate() {
        let name = anim
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("clip_{ci}"));
        let samplers = anim
            .get("samplers")
            .and_then(|v| v.as_array())
            .unwrap_or(&empty_vec);
        let channels = anim
            .get("channels")
            .and_then(|v| v.as_array())
            .unwrap_or(&empty_vec);
        let mut interps = std::collections::BTreeSet::new();
        let mut duration_s = 0.0f32;
        let mut max_rot_step = 0.0f32;
        let mut loop_seam = 0.0f32;
        let lower_name = name.to_ascii_lowercase();
        let is_cyclic = ["idle", "walk", "run", "loop", "dance"]
            .iter()
            .any(|k| lower_name.contains(k));

        for ch in channels {
            let Some(si) = ch
                .get("sampler")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
            else {
                continue;
            };
            let Some(sampler) = samplers.get(si) else {
                continue;
            };
            let interp = sampler
                .get("interpolation")
                .and_then(|v| v.as_str())
                .unwrap_or("LINEAR");
            interps.insert(interp.to_string());
            if let Some(in_idx) = sampler.get("input").and_then(|v| v.as_u64())
                && let Some(times) = read_scalar_f32(bin, accessors, buffer_views, in_idx as usize)
                && let Some(&last_t) = times.last()
                && last_t.is_finite()
            {
                duration_s = duration_s.max(last_t);
            }
            let path = ch
                .pointer("/target/path")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if path == "rotation"
                && let Some(out_idx) = sampler.get("output").and_then(|v| v.as_u64())
                && let Some(quats) = read_vec4_f32(bin, accessors, buffer_views, out_idx as usize)
            {
                for pair in quats.windows(2) {
                    let ang = quat_angle_deg(pair[0], pair[1]);
                    if ang > max_rot_step {
                        max_rot_step = ang;
                    }
                }
                if is_cyclic && let (Some(&first), Some(&last)) = (quats.first(), quats.last()) {
                    let seam = quat_angle_deg(first, last);
                    if seam > loop_seam {
                        loop_seam = seam;
                    }
                }
            }
        }
        let mut clip_warnings = Vec::new();
        if max_rot_step > 55.0 {
            clip_warnings.push(format!(
                "clip '{name}' has {max_rot_step:.1} deg single-step rotation jump"
            ));
        }
        if is_cyclic && loop_seam > 12.0 {
            clip_warnings.push(format!(
                "cyclic clip '{name}' has {loop_seam:.1} deg loop-seam mismatch"
            ));
        }
        warnings.extend(clip_warnings.iter().cloned());
        clips.push(GlbClipDiagnostic {
            name,
            duration_s: (duration_s * 1000.0).round() / 1000.0,
            channel_count: channels.len(),
            interpolations: interps.into_iter().collect(),
            max_rotation_step_deg: (max_rot_step * 100.0).round() / 100.0,
            loop_seam_deg: (loop_seam * 100.0).round() / 100.0,
            warnings: clip_warnings,
        });
    }

    if has_node_cycle {
        warnings.push("node hierarchy contains a cycle".to_string());
    }
    if invalid_joint_refs > 0 {
        warnings.push(format!(
            "{invalid_joint_refs} invalid skin joint index ref(s)"
        ));
    }
    if out_of_range_joint_indices > 0 {
        warnings.push(format!(
            "{out_of_range_joint_indices} JOINTS_0 index value(s) exceed skin joint count"
        ));
    }
    if unnormalized_weight_vertices > 0 {
        warnings.push(format!(
            "{unnormalized_weight_vertices} vertex weight row(s) do not sum to 1.0"
        ));
    }
    let pass = !has_node_cycle
        && invalid_joint_refs == 0
        && out_of_range_joint_indices == 0
        && unnormalized_weight_vertices == 0;

    Ok(MeshRigHealth {
        pass,
        skin_count: skins.len(),
        joint_count: unique_joints.len(),
        morph_target_count,
        has_node_cycle,
        invalid_joint_refs,
        unnormalized_weight_vertices,
        out_of_range_joint_indices,
        clips,
        warnings,
    })
}

fn quat_angle_deg(a: [f32; 4], b: [f32; 4]) -> f32 {
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3])
        .abs()
        .clamp(0.0, 1.0);
    (2.0 * dot.acos()).to_degrees()
}

fn read_scalar_f32(
    bin: &[u8],
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    idx: usize,
) -> Option<Vec<f32>> {
    let acc = accessors.get(idx)?;
    if acc.get("type").and_then(|v| v.as_str()) != Some("SCALAR")
        || acc.get("componentType").and_then(|v| v.as_u64()) != Some(5126)
    {
        return None;
    }
    let bv_idx = acc.get("bufferView").and_then(|v| v.as_u64())? as usize;
    let bv = buffer_views.get(bv_idx)?;
    let base = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(4)
        .max(4);
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base.saturating_add(i.saturating_mul(stride));
        if off + 4 > bin.len() {
            return None;
        }
        out.push(f32::from_le_bytes([
            bin[off],
            bin[off + 1],
            bin[off + 2],
            bin[off + 3],
        ]));
    }
    Some(out)
}

fn read_vec4_f32(
    bin: &[u8],
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    idx: usize,
) -> Option<Vec<[f32; 4]>> {
    let acc = accessors.get(idx)?;
    if acc.get("type").and_then(|v| v.as_str()) != Some("VEC4")
        || acc.get("componentType").and_then(|v| v.as_u64()) != Some(5126)
    {
        return None;
    }
    let bv_idx = acc.get("bufferView").and_then(|v| v.as_u64())? as usize;
    let bv = buffer_views.get(bv_idx)?;
    let base = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(16)
        .max(16);
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base.saturating_add(i.saturating_mul(stride));
        if off + 16 > bin.len() {
            return None;
        }
        out.push([
            f32::from_le_bytes([bin[off], bin[off + 1], bin[off + 2], bin[off + 3]]),
            f32::from_le_bytes([bin[off + 4], bin[off + 5], bin[off + 6], bin[off + 7]]),
            f32::from_le_bytes([bin[off + 8], bin[off + 9], bin[off + 10], bin[off + 11]]),
            f32::from_le_bytes([bin[off + 12], bin[off + 13], bin[off + 14], bin[off + 15]]),
        ]);
    }
    Some(out)
}

fn read_vec4_u16(
    bin: &[u8],
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    idx: usize,
) -> Option<Vec<[u16; 4]>> {
    let acc = accessors.get(idx)?;
    if acc.get("type").and_then(|v| v.as_str()) != Some("VEC4") {
        return None;
    }
    let comp = acc.get("componentType").and_then(|v| v.as_u64())?;
    let elem = match comp {
        5121 => 1usize,
        5123 => 2usize,
        _ => return None,
    };
    let bv_idx = acc.get("bufferView").and_then(|v| v.as_u64())? as usize;
    let bv = buffer_views.get(bv_idx)?;
    let base = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let min_stride = elem * 4;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(min_stride)
        .max(min_stride);
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base.saturating_add(i.saturating_mul(stride));
        if off + min_stride > bin.len() {
            return None;
        }
        let mut row = [0u16; 4];
        for (c, slot) in row.iter_mut().enumerate() {
            let co = off + c * elem;
            *slot = if elem == 1 {
                u16::from(bin[co])
            } else {
                u16::from_le_bytes([bin[co], bin[co + 1]])
            };
        }
        out.push(row);
    }
    Some(out)
}

pub fn inspect_obj(raw: &str) -> Result<Mesh3dSummary, RenderError> {
    let mut vertices = 0usize;
    let mut faces = 0usize;
    let mut objects = 0usize;
    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with("v ") {
            vertices += 1;
        } else if t.starts_with("f ") {
            faces += 1;
        } else if t.starts_with("o ") || t.starts_with("g ") {
            objects += 1;
        }
    }
    if vertices == 0 {
        return Err(RenderError::InvalidAsset(
            "OBJ contains no vertices".to_string(),
        ));
    }
    Ok(Mesh3dSummary {
        format: MeshFormat::Obj,
        node_count: objects.max(1),
        mesh_count: faces.max(1),
        material_count: 0,
        animation_count: 0,
        has_gaussian_splatting: false,
        skin_count: 0,
        joint_count: 0,
        morph_target_count: 0,
        animation_clips: Vec::new(),
    })
}

pub fn inspect_gaussian_splat(
    ext: &str,
    bytes: &[u8],
) -> Result<GaussianSplatSummary, RenderError> {
    let lower = ext.trim().to_ascii_lowercase();
    if bytes.is_empty() {
        return Err(RenderError::InvalidAsset("empty splat file".to_string()));
    }
    let (format, splat_count) = match lower.as_str() {
        "ply" => {
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
            let count = head
                .lines()
                .find_map(|l| l.strip_prefix("element vertex "))
                .and_then(|n| n.trim().parse::<usize>().ok())
                .unwrap_or(0);
            (GaussianSplatFormat::Ply, count)
        }
        "spz" => {
            if bytes.len() < 16 {
                return Err(RenderError::InvalidAsset(
                    "truncated SPZ header".to_string(),
                ));
            }
            (
                GaussianSplatFormat::Spz,
                u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize,
            )
        }
        _ => {
            return Err(RenderError::InvalidAsset(format!(
                "unsupported splat format: {ext}"
            )));
        }
    };
    Ok(GaussianSplatSummary {
        format,
        splat_count,
        byte_len: bytes.len(),
    })
}

pub fn extract_glb_geometry(bytes: &[u8]) -> Result<MeshGeometry, RenderError> {
    let (triangles, _, has_material_colors) = extract_glb_raw_triangles(bytes)?;
    Ok(normalize_mesh_geometry(triangles, has_material_colors))
}

pub fn analyze_glb_geometry_health(bytes: &[u8]) -> Result<MeshGeometryHealth, RenderError> {
    let (triangles, has_normals, _) = extract_glb_raw_triangles(bytes)?;
    Ok(compute_mesh_health(&triangles, has_normals))
}

fn linear_to_srgb_u8(val: f32) -> u8 {
    let srgb = val.clamp(0.0, 1.0).powf(1.0 / 2.2);
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

fn mul_rgb(a: [f32; 3], b: [f32; 3]) -> [u8; 3] {
    [
        linear_to_srgb_u8(a[0] * b[0]),
        linear_to_srgb_u8(a[1] * b[1]),
        linear_to_srgb_u8(a[2] * b[2]),
    ]
}

fn read_vertex_colors_linear(
    bin: &[u8],
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    idx: usize,
) -> Option<Vec<[f32; 3]>> {
    let acc = accessors.get(idx)?;
    let kind = acc.get("type").and_then(|v| v.as_str())?;
    let comps = match kind {
        "VEC3" => 3usize,
        "VEC4" => 4usize,
        _ => return None,
    };
    let comp_type =
        GltfComponentType::from_u64(acc.get("componentType").and_then(|v| v.as_u64())?)?;
    let elem_bytes = match comp_type {
        GltfComponentType::UnsignedByte => 1usize,
        GltfComponentType::UnsignedShort => 2usize,
        GltfComponentType::Float => 4usize,
        _ => return None,
    };
    let bv_idx = acc.get("bufferView").and_then(|v| v.as_u64())? as usize;
    let bv = buffer_views.get(bv_idx)?;
    let base = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let min_stride = comps * elem_bytes;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(min_stride)
        .max(min_stride);
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base.saturating_add(i.saturating_mul(stride));
        if off.saturating_add(3 * elem_bytes) > bin.len() {
            return None;
        }
        let mut rgb = [1.0f32; 3];
        for (c, slot) in rgb.iter_mut().enumerate() {
            let coff = off + c * elem_bytes;
            *slot = match comp_type {
                GltfComponentType::UnsignedByte => bin[coff] as f32 / 255.0,
                GltfComponentType::UnsignedShort => {
                    u16::from_le_bytes([bin[coff], bin[coff + 1]]) as f32 / 65535.0
                }
                GltfComponentType::Float => {
                    f32::from_le_bytes([bin[coff], bin[coff + 1], bin[coff + 2], bin[coff + 3]])
                }
                _ => 1.0,
            }
            .clamp(0.0, 1.0);
        }
        out.push(rgb);
    }
    Some(out)
}

fn extract_glb_raw_triangles(bytes: &[u8]) -> Result<(Vec<MeshTriangle>, bool, bool), RenderError> {
    let chunks = parse_glb_chunks(bytes)?;
    let bin = chunks
        .bin
        .ok_or_else(|| RenderError::InvalidAsset("missing GLB BIN chunk".to_string()))?;
    let doc: serde_json::Value = serde_json::from_slice(chunks.json)
        .map_err(|err| RenderError::InvalidAsset(err.to_string()))?;
    let meshes = doc
        .get("meshes")
        .and_then(|v| v.as_array())
        .ok_or_else(|| RenderError::InvalidAsset("GLB contains no meshes".to_string()))?;
    let accessors = doc
        .get("accessors")
        .and_then(|v| v.as_array())
        .ok_or_else(|| RenderError::InvalidAsset("GLB contains no accessors".to_string()))?;
    let buffer_views = doc
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .ok_or_else(|| RenderError::InvalidAsset("GLB contains no bufferViews".to_string()))?;

    let materials = doc.get("materials").and_then(|v| v.as_array());
    let mut triangles = Vec::new();
    let mut saw_explicit_normals = false;
    let mut has_material_colors = false;
    for mesh in meshes {
        let Some(prims) = mesh.get("primitives").and_then(|v| v.as_array()) else {
            continue;
        };
        for prim in prims {
            let Some(attrs) = prim.get("attributes") else {
                continue;
            };
            let Some(pos_idx) = attrs.get("POSITION").and_then(|v| v.as_u64()) else {
                continue;
            };
            let positions = read_vec3_f32(bin, accessors, buffer_views, pos_idx as usize)?;
            let normals = attrs
                .get("NORMAL")
                .and_then(|v| v.as_u64())
                .and_then(|ni| read_vec3_f32(bin, accessors, buffer_views, ni as usize).ok());
            if normals.is_some() {
                saw_explicit_normals = true;
            }
            let vertex_colors = attrs
                .get("COLOR_0")
                .and_then(|v| v.as_u64())
                .and_then(|ci| {
                    read_vertex_colors_linear(bin, accessors, buffer_views, ci as usize)
                });
            let mut mat_rgb = [1.0f32, 1.0, 1.0];
            let mut metallic = default_metallic();
            let mut roughness = default_roughness();
            if let Some(mat_idx) = prim.get("material").and_then(|v| v.as_u64())
                && let Some(mat) = materials.and_then(|m| m.get(mat_idx as usize))
                && let Some(pbr) = mat.get("pbrMetallicRoughness")
            {
                if let Some(factor) = pbr.get("baseColorFactor").and_then(|v| v.as_array())
                    && factor.len() >= 3
                {
                    mat_rgb = [
                        factor[0].as_f64().unwrap_or(1.0) as f32,
                        factor[1].as_f64().unwrap_or(1.0) as f32,
                        factor[2].as_f64().unwrap_or(1.0) as f32,
                    ];
                    has_material_colors = true;
                }
                if let Some(m) = pbr.get("metallicFactor").and_then(|v| v.as_f64()) {
                    metallic = (m as f32).clamp(0.0, 1.0);
                }
                if let Some(r) = pbr.get("roughnessFactor").and_then(|v| v.as_f64()) {
                    roughness = (r as f32).clamp(0.05, 1.0);
                }
            }
            if vertex_colors.is_some() {
                has_material_colors = true;
            }
            let indices = if let Some(ii) = prim.get("indices").and_then(|v| v.as_u64()) {
                read_indices_u32(bin, accessors, buffer_views, ii as usize)?
            } else {
                (0..positions.len() as u32).collect()
            };
            if indices.len() / 3 + triangles.len() > MAX_MESH_TRIANGLES {
                return Err(RenderError::LimitExceeded(format!(
                    "mesh exceeds {MAX_MESH_TRIANGLES} triangle cap"
                )));
            }
            for tri in indices.as_chunks::<3>().0 {
                let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
                    continue;
                }
                let v0 = positions[i0];
                let v1 = positions[i1];
                let v2 = positions[i2];
                let face_n = compute_face_normal(v0, v1, v2);
                let n = if let Some(ns) = &normals
                    && i0 < ns.len()
                    && i1 < ns.len()
                    && i2 < ns.len()
                {
                    [ns[i0], ns[i1], ns[i2]]
                } else {
                    [face_n, face_n, face_n]
                };
                let color = if let Some(cs) = &vertex_colors
                    && i0 < cs.len()
                    && i1 < cs.len()
                    && i2 < cs.len()
                {
                    [
                        mul_rgb(mat_rgb, cs[i0]),
                        mul_rgb(mat_rgb, cs[i1]),
                        mul_rgb(mat_rgb, cs[i2]),
                    ]
                } else if has_material_colors {
                    let c = mul_rgb(mat_rgb, [1.0, 1.0, 1.0]);
                    [c, c, c]
                } else {
                    default_tri_colors()
                };
                triangles.push(MeshTriangle {
                    v: [v0, v1, v2],
                    n,
                    color,
                    metallic,
                    roughness,
                });
            }
        }
    }
    if triangles.is_empty() {
        return Err(RenderError::InvalidAsset(
            "GLB contains no renderable triangles".to_string(),
        ));
    }
    Ok((triangles, saw_explicit_normals, has_material_colors))
}

pub fn extract_obj_geometry(raw: &str) -> Result<MeshGeometry, RenderError> {
    let (triangles, _, has_material_colors) = extract_obj_raw_triangles(raw)?;
    Ok(normalize_mesh_geometry(triangles, has_material_colors))
}

pub fn analyze_obj_geometry_health(raw: &str) -> Result<MeshGeometryHealth, RenderError> {
    let (triangles, has_normals, _) = extract_obj_raw_triangles(raw)?;
    Ok(compute_mesh_health(&triangles, has_normals))
}

fn extract_obj_raw_triangles(raw: &str) -> Result<(Vec<MeshTriangle>, bool, bool), RenderError> {
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut vcols: Vec<Option<[u8; 3]>> = Vec::new();
    let mut norms: Vec<[f32; 3]> = Vec::new();
    let mut triangles: Vec<MeshTriangle> = Vec::new();
    let mut saw_explicit_normals = false;
    let mut has_material_colors = false;

    for line in raw.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("v ") {
            let p: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<f32>().ok())
                .collect();
            if p.len() >= 3 {
                verts.push([p[0], p[1], p[2]]);
                if p.len() >= 6 {
                    let scale = if p[3] > 1.0 || p[4] > 1.0 || p[5] > 1.0 {
                        1.0
                    } else {
                        255.0
                    };
                    vcols.push(Some([
                        (p[3] * scale).round().clamp(0.0, 255.0) as u8,
                        (p[4] * scale).round().clamp(0.0, 255.0) as u8,
                        (p[5] * scale).round().clamp(0.0, 255.0) as u8,
                    ]));
                    has_material_colors = true;
                } else {
                    vcols.push(None);
                }
            }
        } else if let Some(rest) = t.strip_prefix("vn ") {
            let p: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<f32>().ok())
                .collect();
            if p.len() >= 3 {
                norms.push([p[0], p[1], p[2]]);
            }
        } else if let Some(rest) = t.strip_prefix("f ") {
            let refs: Vec<(usize, Option<usize>)> = rest
                .split_whitespace()
                .filter_map(|tok| {
                    let mut parts = tok.split('/');
                    let vi = parts.next()?.parse::<isize>().ok()?;
                    let _ = parts.next();
                    let ni = parts
                        .next()
                        .and_then(|s| s.parse::<isize>().ok())
                        .and_then(|i| resolve_obj_index(i, norms.len()));
                    Some((resolve_obj_index(vi, verts.len())?, ni))
                })
                .collect();
            if refs.len() < 3 {
                continue;
            }
            for i in 1..(refs.len() - 1) {
                if triangles.len() >= MAX_MESH_TRIANGLES {
                    return Err(RenderError::LimitExceeded(format!(
                        "OBJ exceeds {MAX_MESH_TRIANGLES} triangle cap"
                    )));
                }
                let (v0, n0) = (verts[refs[0].0], refs[0].1.map(|k| norms[k]));
                let (v1, n1) = (verts[refs[i].0], refs[i].1.map(|k| norms[k]));
                let (v2, n2) = (verts[refs[i + 1].0], refs[i + 1].1.map(|k| norms[k]));
                if n0.is_some() && n1.is_some() && n2.is_some() {
                    saw_explicit_normals = true;
                }
                let fallback = [186, 198, 218];
                let c0 = vcols[refs[0].0].unwrap_or(fallback);
                let c1 = vcols[refs[i].0].unwrap_or(fallback);
                let c2 = vcols[refs[i + 1].0].unwrap_or(fallback);
                let fnrm = compute_face_normal(v0, v1, v2);
                triangles.push(MeshTriangle {
                    v: [v0, v1, v2],
                    n: [n0.unwrap_or(fnrm), n1.unwrap_or(fnrm), n2.unwrap_or(fnrm)],
                    color: [c0, c1, c2],
                    metallic: default_metallic(),
                    roughness: default_roughness(),
                });
            }
        }
    }
    if triangles.is_empty() {
        return Err(RenderError::InvalidAsset(
            "OBJ contains no valid faces".to_string(),
        ));
    }
    Ok((triangles, saw_explicit_normals, has_material_colors))
}

fn quantize_pos(p: [f32; 3]) -> [i64; 3] {
    [
        (p[0] * 10_000.0).round() as i64,
        (p[1] * 10_000.0).round() as i64,
        (p[2] * 10_000.0).round() as i64,
    ]
}

fn round4_f32(v: f32) -> f32 {
    if v.is_finite() {
        (v * 10_000.0).round() / 10_000.0
    } else {
        0.0
    }
}

fn compute_mesh_health(
    triangles: &[MeshTriangle],
    has_explicit_normals: bool,
) -> MeshGeometryHealth {
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    let mut nan_or_inf = 0usize;
    let mut degenerate = 0usize;
    let mut inverted = 0usize;
    let mut verts = std::collections::HashSet::<[i64; 3]>::new();
    let mut edges = std::collections::HashMap::<([i64; 3], [i64; 3]), usize>::new();

    for tri in triangles {
        let mut finite_tri = true;
        for v in &tri.v {
            if !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite() {
                nan_or_inf += 1;
                finite_tri = false;
                continue;
            }
            for k in 0..3 {
                min_p[k] = min_p[k].min(v[k]);
                max_p[k] = max_p[k].max(v[k]);
            }
            verts.insert(quantize_pos(*v));
        }
        if !finite_tri {
            continue;
        }
        let ab = [
            tri.v[1][0] - tri.v[0][0],
            tri.v[1][1] - tri.v[0][1],
            tri.v[1][2] - tri.v[0][2],
        ];
        let ac = [
            tri.v[2][0] - tri.v[0][0],
            tri.v[2][1] - tri.v[0][1],
            tri.v[2][2] - tri.v[0][2],
        ];
        let cx = ab[1] * ac[2] - ab[2] * ac[1];
        let cy = ab[2] * ac[0] - ab[0] * ac[2];
        let cz = ab[0] * ac[1] - ab[1] * ac[0];
        let double_area = (cx * cx + cy * cy + cz * cz).sqrt();
        if double_area < 2e-10 {
            degenerate += 1;
        } else if has_explicit_normals {
            let fnrm = [cx / double_area, cy / double_area, cz / double_area];
            let avg_n = [
                (tri.n[0][0] + tri.n[1][0] + tri.n[2][0]) / 3.0,
                (tri.n[0][1] + tri.n[1][1] + tri.n[2][1]) / 3.0,
                (tri.n[0][2] + tri.n[1][2] + tri.n[2][2]) / 3.0,
            ];
            let nlen = (avg_n[0] * avg_n[0] + avg_n[1] * avg_n[1] + avg_n[2] * avg_n[2]).sqrt();
            if nlen > 1e-5 {
                let dot = (avg_n[0] * fnrm[0] + avg_n[1] * fnrm[1] + avg_n[2] * fnrm[2]) / nlen;
                if dot < -0.05 {
                    inverted += 1;
                }
            }
        }
        let q = [
            quantize_pos(tri.v[0]),
            quantize_pos(tri.v[1]),
            quantize_pos(tri.v[2]),
        ];
        for (a, b) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
            if a == b {
                continue;
            }
            let key = if a <= b { (a, b) } else { (b, a) };
            *edges.entry(key).or_insert(0) += 1;
        }
    }

    if !min_p[0].is_finite() {
        min_p = [0.0; 3];
        max_p = [0.0; 3];
    }
    let bounds_min = [
        round4_f32(min_p[0]),
        round4_f32(min_p[1]),
        round4_f32(min_p[2]),
    ];
    let bounds_max = [
        round4_f32(max_p[0]),
        round4_f32(max_p[1]),
        round4_f32(max_p[2]),
    ];
    let dimensions = [
        round4_f32(bounds_max[0] - bounds_min[0]),
        round4_f32(bounds_max[1] - bounds_min[1]),
        round4_f32(bounds_max[2] - bounds_min[2]),
    ];
    let open_boundary_edges = edges.values().filter(|&&c| c == 1).count();
    let non_manifold_edges = edges.values().filter(|&&c| c > 2).count();
    let is_watertight =
        open_boundary_edges == 0 && non_manifold_edges == 0 && !triangles.is_empty();

    let mut warnings = Vec::new();
    let mut hard_fail = false;
    if triangles.is_empty() {
        hard_fail = true;
        warnings.push("mesh has zero triangles".to_string());
    }
    if nan_or_inf > 0 {
        hard_fail = true;
        warnings.push(format!("{nan_or_inf} NaN/Inf vertex coordinate(s)"));
    }
    if inverted > triangles.len() / 10 && inverted > 0 {
        hard_fail = true;
        warnings.push(format!(
            "{inverted} triangle(s) have inverted vertex normals"
        ));
    } else if inverted > 0 {
        warnings.push(format!(
            "{inverted} triangle(s) have inverted vertex normals"
        ));
    }
    if degenerate > 0 {
        warnings.push(format!("{degenerate} degenerate zero-area triangle(s)"));
    }
    if open_boundary_edges > 0 {
        warnings.push(format!(
            "{open_boundary_edges} open boundary edge(s) (non-watertight)"
        ));
    }
    if non_manifold_edges > 0 {
        warnings.push(format!("{non_manifold_edges} non-manifold edge(s)"));
    }
    if bounds_min[1].abs() > 0.05 {
        warnings.push(format!(
            "mesh bottom sits at y={:.3} (offset from y=0 floor plane)",
            bounds_min[1]
        ));
    }

    MeshGeometryHealth {
        triangle_count: triangles.len(),
        vertex_count: verts.len(),
        pass: !hard_fail,
        bounds_min,
        bounds_max,
        dimensions,
        floor_offset_y: bounds_min[1],
        nan_or_inf_vertices: nan_or_inf,
        degenerate_triangles: degenerate,
        inverted_normal_triangles: inverted,
        open_boundary_edges,
        non_manifold_edges,
        is_watertight,
        warnings,
    }
}

fn resolve_obj_index(idx: isize, len: usize) -> Option<usize> {
    if idx > 0 {
        let u = (idx - 1) as usize;
        (u < len).then_some(u)
    } else if idx < 0 {
        let resolved = len as isize + idx;
        (resolved >= 0 && (resolved as usize) < len).then_some(resolved as usize)
    } else {
        None
    }
}

fn read_vec3_f32(
    bin: &[u8],
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    idx: usize,
) -> Result<Vec<[f32; 3]>, RenderError> {
    let acc = accessors
        .get(idx)
        .ok_or_else(|| RenderError::InvalidAsset("accessor index out of bounds".to_string()))?;
    if acc.get("type").and_then(|v| v.as_str()) != Some("VEC3") {
        return Err(RenderError::InvalidAsset(
            "expected VEC3 accessor".to_string(),
        ));
    }
    if acc.get("componentType").and_then(|v| v.as_u64()) != Some(5126) {
        return Err(RenderError::InvalidAsset(
            "expected FLOAT32 VEC3 accessor".to_string(),
        ));
    }
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| RenderError::InvalidAsset("accessor missing bufferView".to_string()))?
        as usize;
    let bv = buffer_views
        .get(bv_idx)
        .ok_or_else(|| RenderError::InvalidAsset("bufferView index out of bounds".to_string()))?;
    let base = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(12)
        .max(12);
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base.saturating_add(i.saturating_mul(stride));
        if off + 12 > bin.len() {
            return Err(RenderError::InvalidAsset(
                "GLB VEC3 accessor exceeds BIN buffer".to_string(),
            ));
        }
        let x = f32::from_le_bytes([bin[off], bin[off + 1], bin[off + 2], bin[off + 3]]);
        let y = f32::from_le_bytes([bin[off + 4], bin[off + 5], bin[off + 6], bin[off + 7]]);
        let z = f32::from_le_bytes([bin[off + 8], bin[off + 9], bin[off + 10], bin[off + 11]]);
        out.push([x, y, z]);
    }
    Ok(out)
}

fn read_indices_u32(
    bin: &[u8],
    accessors: &[serde_json::Value],
    buffer_views: &[serde_json::Value],
    idx: usize,
) -> Result<Vec<u32>, RenderError> {
    let acc = accessors
        .get(idx)
        .ok_or_else(|| RenderError::InvalidAsset("index accessor out of bounds".to_string()))?;
    let comp = acc
        .get("componentType")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| RenderError::InvalidAsset("index accessor missing bufferView".to_string()))?
        as usize;
    let bv = buffer_views
        .get(bv_idx)
        .ok_or_else(|| RenderError::InvalidAsset("bufferView index out of bounds".to_string()))?;
    let base = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        match comp {
            5121 => {
                let off = base + i;
                if off >= bin.len() {
                    return Err(RenderError::InvalidAsset("u8 index overflow".to_string()));
                }
                out.push(bin[off] as u32);
            }
            5123 => {
                let off = base + i * 2;
                if off + 2 > bin.len() {
                    return Err(RenderError::InvalidAsset("u16 index overflow".to_string()));
                }
                out.push(u16::from_le_bytes([bin[off], bin[off + 1]]) as u32);
            }
            5125 => {
                let off = base + i * 4;
                if off + 4 > bin.len() {
                    return Err(RenderError::InvalidAsset("u32 index overflow".to_string()));
                }
                out.push(u32::from_le_bytes([
                    bin[off],
                    bin[off + 1],
                    bin[off + 2],
                    bin[off + 3],
                ]));
            }
            other => {
                return Err(RenderError::InvalidAsset(format!(
                    "unsupported index componentType {other}"
                )));
            }
        }
    }
    Ok(out)
}

fn compute_face_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let nx = ab[1] * ac[2] - ab[2] * ac[1];
    let ny = ab[2] * ac[0] - ab[0] * ac[2];
    let nz = ab[0] * ac[1] - ab[1] * ac[0];
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    if len > 1e-6 {
        [nx / len, ny / len, nz / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn normalize_mesh_geometry(
    mut triangles: Vec<MeshTriangle>,
    has_material_colors: bool,
) -> MeshGeometry {
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for tri in &triangles {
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
    let scale = 2.0 / span;
    let mut out_min = [f32::INFINITY; 3];
    let mut out_max = [f32::NEG_INFINITY; 3];
    for tri in &mut triangles {
        for v in &mut tri.v {
            for k in 0..3 {
                v[k] = (v[k] - center[k]) * scale;
                out_min[k] = out_min[k].min(v[k]);
                out_max[k] = out_max[k].max(v[k]);
            }
        }
    }
    MeshGeometry {
        triangles,
        bounds_min: out_min,
        bounds_max: out_max,
        has_material_colors,
    }
}
