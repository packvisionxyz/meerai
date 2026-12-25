use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorwayVariant {
    pub id: String,
    pub label: String,
    pub base_color_hex: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spatial3dConfig {
    pub id: String,
    #[serde(default)]
    pub colorways: Vec<ColorwayVariant>,
    #[serde(default)]
    pub camera_keyframes: Vec<[f32; 3]>,
}

pub fn evaluate_camera_path(config: &Spatial3dConfig, t: f32) -> [f32; 3] {
    let kf = &config.camera_keyframes;
    if kf.is_empty() {
        return [0.0, 1.5, 4.0];
    }
    if kf.len() == 1 {
        return kf[0];
    }
    let u = t.clamp(0.0, 1.0) * (kf.len() - 1) as f32;
    let i = (u.floor() as usize).min(kf.len() - 2);
    let frac = u - i as f32;
    [
        kf[i][0] + (kf[i + 1][0] - kf[i][0]) * frac,
        kf[i][1] + (kf[i + 1][1] - kf[i][1]) * frac,
        kf[i][2] + (kf[i + 1][2] - kf[i][2]) * frac,
    ]
}
