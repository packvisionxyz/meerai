use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Map3dPlacement {
    pub id: String,
    pub asset_rel_path: String,
    pub position: [f64; 3],
    #[serde(default)]
    pub rotation_deg: [f64; 3],
    #[serde(default = "default_unit_scale")]
    pub scale: [f64; 3],
    #[serde(default = "default_true")]
    pub grounded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation_clip: Option<String>,
}

fn default_unit_scale() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Map3dDocument {
    pub id: String,
    #[serde(default)]
    pub ground_y: f64,
    #[serde(default)]
    pub placements: Vec<Map3dPlacement>,
    #[serde(default)]
    pub splats: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Map2dDocument {
    pub id: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub tile_size: u32,
}

pub fn parse_map3d(raw: &str) -> Result<Map3dDocument, KernelError> {
    let doc: Map3dDocument = parse_jsonc(raw)?;
    if doc.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "map3d id must not be empty".to_string(),
        ));
    }
    Ok(doc)
}

pub fn parse_map2d(raw: &str) -> Result<Map2dDocument, KernelError> {
    let doc: Map2dDocument = parse_jsonc(raw)?;
    if doc.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "map2d id must not be empty".to_string(),
        ));
    }
    Ok(doc)
}
