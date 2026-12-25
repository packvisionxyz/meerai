use serde::{Deserialize, Serialize};

use crate::kernel::parse_jsonc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxDocument {
    pub id: String,
    #[serde(default)]
    pub emitter_count: usize,
    #[serde(default)]
    pub shader_ref: Option<String>,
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
