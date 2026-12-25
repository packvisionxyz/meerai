use serde::{Deserialize, Serialize};

use crate::kernel::KernelError;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CubeLut {
    pub title: String,
    pub size: usize,
    pub table: Vec<[f32; 3]>,
}

pub fn parse_cube_lut(raw: &str) -> Result<CubeLut, KernelError> {
    let mut title = "Untitled".to_string();
    let mut size = 0usize;
    let mut table = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("TITLE") {
            title = rest.trim().trim_matches('"').to_string();
        } else if let Some(rest) = t.strip_prefix("LUT_3D_SIZE") {
            size = rest
                .trim()
                .parse::<usize>()
                .map_err(|_| KernelError::Parse("invalid LUT_3D_SIZE".to_string()))?;
            if !(2..=65).contains(&size) {
                return Err(KernelError::Validation(
                    "LUT_3D_SIZE must be between 2 and 65".to_string(),
                ));
            }
        } else {
            let nums: Vec<f32> = t
                .split_whitespace()
                .filter_map(|p| p.parse::<f32>().ok())
                .collect();
            if nums.len() == 3 {
                table.push([nums[0], nums[1], nums[2]]);
            }
        }
    }
    let expected = size * size * size;
    if size == 0 || table.len() != expected {
        return Err(KernelError::Validation(format!(
            "LUT table length {} does not match {size}^3 = {expected}",
            table.len()
        )));
    }
    Ok(CubeLut { title, size, table })
}

pub fn apply_cube_lut_rgb(lut: &CubeLut, rgb: [f32; 3]) -> [f32; 3] {
    let max_idx = (lut.size - 1) as f32;
    let r = (rgb[0].clamp(0.0, 1.0) * max_idx).round() as usize;
    let g = (rgb[1].clamp(0.0, 1.0) * max_idx).round() as usize;
    let b = (rgb[2].clamp(0.0, 1.0) * max_idx).round() as usize;
    let idx = (b * lut.size * lut.size) + (g * lut.size) + r;
    lut.table.get(idx).copied().unwrap_or(rgb)
}
