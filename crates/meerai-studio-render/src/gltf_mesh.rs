use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("invalid 3D asset: {0}")]
    InvalidAsset(String),
    #[error("limit exceeded: {0}")]
    LimitExceeded(String),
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
