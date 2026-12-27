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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshTriangle {
    pub v: [[f32; 3]; 3],
    pub n: [[f32; 3]; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshGeometry {
    pub triangles: Vec<MeshTriangle>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mesh3dSummary {
    pub format: String,
    pub node_count: usize,
    pub mesh_count: usize,
    pub material_count: usize,
    pub animation_count: usize,
    pub has_gaussian_splatting: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GaussianSplatSummary {
    pub format: String,
    pub splat_count: usize,
    pub byte_len: usize,
}

pub fn inspect_glb(bytes: &[u8]) -> Result<Mesh3dSummary, RenderError> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err(RenderError::InvalidAsset("invalid GLB magic".to_string()));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 2 {
        return Err(RenderError::InvalidAsset(format!(
            "unsupported GLB version {version}"
        )));
    }
    let chunk_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let chunk_type = &bytes[16..20];
    if chunk_type != b"JSON" || 20 + chunk_len > bytes.len() {
        return Err(RenderError::InvalidAsset(
            "missing or truncated GLB JSON chunk".to_string(),
        ));
    }
    let doc: serde_json::Value = serde_json::from_slice(&bytes[20..20 + chunk_len])
        .map_err(|err| RenderError::InvalidAsset(err.to_string()))?;
    let has_gs = doc
        .get("extensionsUsed")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter()
                .any(|x| x.as_str() == Some("KHR_gaussian_splatting"))
        });
    Ok(Mesh3dSummary {
        format: "glb".to_string(),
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
        animation_count: doc
            .get("animations")
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len),
        has_gaussian_splatting: has_gs,
    })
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
        format: "obj".to_string(),
        node_count: objects.max(1),
        mesh_count: faces.max(1),
        material_count: 0,
        animation_count: 0,
        has_gaussian_splatting: false,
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
    let splat_count = if lower == "ply" {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
        head.lines()
            .find_map(|l| l.strip_prefix("element vertex "))
            .and_then(|n| n.trim().parse::<usize>().ok())
            .unwrap_or(0)
    } else if lower == "spz" {
        if bytes.len() < 16 {
            return Err(RenderError::InvalidAsset(
                "truncated SPZ header".to_string(),
            ));
        }
        u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize
    } else {
        return Err(RenderError::InvalidAsset(format!(
            "unsupported splat format: {ext}"
        )));
    };
    Ok(GaussianSplatSummary {
        format: lower,
        splat_count,
        byte_len: bytes.len(),
    })
}

pub fn extract_glb_geometry(bytes: &[u8]) -> Result<MeshGeometry, RenderError> {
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
    let Some(json_bytes) = json_slice else {
        return Err(RenderError::InvalidAsset(
            "missing GLB JSON chunk".to_string(),
        ));
    };
    let Some(bin) = bin_slice else {
        return Err(RenderError::InvalidAsset(
            "missing GLB BIN chunk".to_string(),
        ));
    };
    let doc: serde_json::Value = serde_json::from_slice(json_bytes)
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

    let mut triangles = Vec::new();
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
                triangles.push(MeshTriangle { v: [v0, v1, v2], n });
            }
        }
    }
    if triangles.is_empty() {
        return Err(RenderError::InvalidAsset(
            "GLB contains no renderable triangles".to_string(),
        ));
    }
    Ok(normalize_mesh_geometry(triangles))
}

pub fn extract_obj_geometry(raw: &str) -> Result<MeshGeometry, RenderError> {
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut norms: Vec<[f32; 3]> = Vec::new();
    let mut triangles: Vec<MeshTriangle> = Vec::new();

    for line in raw.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("v ") {
            let p: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<f32>().ok())
                .collect();
            if p.len() >= 3 {
                verts.push([p[0], p[1], p[2]]);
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
                let fnrm = compute_face_normal(v0, v1, v2);
                triangles.push(MeshTriangle {
                    v: [v0, v1, v2],
                    n: [n0.unwrap_or(fnrm), n1.unwrap_or(fnrm), n2.unwrap_or(fnrm)],
                });
            }
        }
    }
    if triangles.is_empty() {
        return Err(RenderError::InvalidAsset(
            "OBJ contains no valid faces".to_string(),
        ));
    }
    Ok(normalize_mesh_geometry(triangles))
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

fn normalize_mesh_geometry(mut triangles: Vec<MeshTriangle>) -> MeshGeometry {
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
    }
}
