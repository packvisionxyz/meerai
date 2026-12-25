use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Map3dPlacement {
    pub id: String,
    pub asset_rel_path: String,
    pub position: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Map3dDocument {
    pub id: String,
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
