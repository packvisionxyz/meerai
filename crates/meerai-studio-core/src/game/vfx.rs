use serde::{Deserialize, Serialize};

use crate::kernel::parse_jsonc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VfxGpuTier {
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VfxPhase {
    Anticipation,
    Impact,
    Dissipation,
    Loop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxPartSpec {
    pub id: String,
    pub phase: VfxPhase,
    #[serde(alias = "tStart")]
    pub t_start: f64,
    #[serde(alias = "tEnd")]
    pub t_end: f64,
    #[serde(default)]
    pub curve: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VfxFlipbookSpec {
    pub cols: u32,
    pub rows: u32,
    pub fps: u32,
    pub frame_px: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxDocument {
    pub id: String,
    #[serde(default)]
    pub gpu_tier: Option<VfxGpuTier>,
    #[serde(default)]
    pub emitter_count: usize,
    #[serde(default)]
    pub max_particles: Option<u32>,
    #[serde(default)]
    pub shader_ref: Option<String>,
    #[serde(default)]
    pub audio_cue_ms: Option<u64>,
    #[serde(default)]
    pub parts: Vec<VfxPartSpec>,
    #[serde(default)]
    pub flipbook: Option<VfxFlipbookSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VfxValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
}

pub fn validate_vfx_and_shader(raw: &str, kind: &str) -> VfxValidationReport {
    let mut errors = Vec::new();
    match kind {
        "vfx" => match parse_jsonc::<VfxDocument>(raw) {
            Ok(doc) => {
                if doc.id.trim().is_empty() {
                    errors.push("vfx id must not be empty".to_string());
                }
                for part in &doc.parts {
                    if part.id.trim().is_empty() {
                        errors.push("vfx part id must not be empty".to_string());
                    }
                    if !part.t_start.is_finite() || part.t_start < 0.0 {
                        errors.push(format!(
                            "vfx part '{}' t_start must be finite and >= 0",
                            part.id
                        ));
                    }
                    if !part.t_end.is_finite() || part.t_end <= part.t_start {
                        errors.push(format!(
                            "vfx part '{}' t_end must be greater than t_start",
                            part.id
                        ));
                    }
                }
                if let Some(fb) = &doc.flipbook
                    && (fb.cols == 0 || fb.rows == 0 || fb.fps == 0 || fb.frame_px == 0)
                {
                    errors
                        .push("vfx flipbook cols, rows, fps, and frame_px must be > 0".to_string());
                }
            }
            Err(err) => errors.push(err.to_string()),
        },
        "wgsl" | "glsl" | "tsl" => {
            if raw.trim().is_empty() {
                errors.push("shader source must not be empty".to_string());
            }
        }
        other => errors.push(format!("unsupported shader/vfx kind: {other}")),
    }
    VfxValidationReport {
        valid: errors.is_empty(),
        errors,
    }
}
