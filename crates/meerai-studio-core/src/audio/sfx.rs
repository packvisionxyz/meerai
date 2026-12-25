use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SfxCue {
    pub id: String,
    pub asset_rel_path: String,
    #[serde(default)]
    pub pitch_jitter: f32,
    #[serde(default)]
    pub gain_jitter_db: f32,
    #[serde(default)]
    pub spatial_3d: bool,
    #[serde(default = "default_max_distance")]
    pub max_distance: f32,
    #[serde(default)]
    pub stems: Vec<String>,
}

fn default_max_distance() -> f32 {
    25.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SfxBank {
    pub id: String,
    #[serde(default)]
    pub cues: Vec<SfxCue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SfxValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
}

pub fn parse_sfx_bank(raw: &str) -> Result<SfxBank, KernelError> {
    let bank: SfxBank = parse_jsonc(raw)?;
    if bank.id.trim().is_empty() {
        return Err(KernelError::Validation(
            "sfx bank id must not be empty".to_string(),
        ));
    }
    Ok(bank)
}

pub fn validate_sfx_bank(bank: &SfxBank) -> SfxValidationReport {
    let mut errors = Vec::new();
    for cue in &bank.cues {
        if cue.id.trim().is_empty() {
            errors.push("sfx cue id must not be empty".to_string());
        }
        if cue.asset_rel_path.trim().is_empty() {
            errors.push(format!("cue '{}' missing asset_rel_path", cue.id));
        }
        if cue.max_distance <= 0.0 {
            errors.push(format!("cue '{}' max_distance must be positive", cue.id));
        }
    }
    SfxValidationReport {
        valid: errors.is_empty(),
        errors,
    }
}
