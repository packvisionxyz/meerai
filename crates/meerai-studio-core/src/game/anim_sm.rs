use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimEventMarker {
    pub frame: u32,
    pub kind: String,
    pub ref_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimSmTransition {
    pub from: String,
    pub to: String,
    pub param: String,
    pub expected: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimSmDocument {
    pub id: String,
    pub initial_state: String,
    #[serde(default)]
    pub states: Vec<String>,
    #[serde(default)]
    pub transitions: Vec<AnimSmTransition>,
    #[serde(default)]
    pub events: Vec<AnimEventMarker>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimSmEvalResult {
    pub current_state: String,
    pub fired_events: Vec<AnimEventMarker>,
}

pub fn parse_anim_sm(raw: &str) -> Result<AnimSmDocument, KernelError> {
    let doc: AnimSmDocument = parse_jsonc(raw)?;
    if doc.id.trim().is_empty() || doc.initial_state.trim().is_empty() {
        return Err(KernelError::Validation(
            "anim_sm requires id and initial_state".to_string(),
        ));
    }
    Ok(doc)
}

pub fn evaluate_anim_sm(
    doc: &AnimSmDocument,
    current_state: &str,
    params: &BTreeMap<String, String>,
    frame: u32,
) -> AnimSmEvalResult {
    let next = doc
        .transitions
        .iter()
        .find(|t| {
            t.from == current_state
                && params.get(&t.param).map(String::as_str) == Some(t.expected.as_str())
        })
        .map(|t| t.to.clone())
        .unwrap_or_else(|| current_state.to_string());
    let fired_events = doc
        .events
        .iter()
        .filter(|e| e.frame == frame)
        .cloned()
        .collect();
    AnimSmEvalResult {
        current_state: next,
        fired_events,
    }
}
