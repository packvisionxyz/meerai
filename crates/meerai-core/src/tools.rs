use std::fmt::Debug;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::async_trait;
use crate::approval::ToolPermissionSpec;

#[derive(Clone, Debug)]
pub struct CommandOutput {
    pub output: String,
}

impl std::fmt::Display for CommandOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.output)
    }
}

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("executor error: {0:#}")]
    ExecutorError(#[from] anyhow::Error),

    #[error("command failed with NonZeroExit: {0}")]
    NonZeroExit(CommandOutput),
}

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("invalid function name: {0:#}")]
    InvalidFunctionName(String),

    #[error("arguments for tool failed to parse: {0:#}")]
    WrongArguments(#[from] serde_json::Error),

    #[error("tool execution failed: {0:#}")]
    ExecutionFailed(#[from] CommandError),

    #[error(transparent)]
    Unknown(#[from] anyhow::Error),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub enum ToolOutput {
    Text(String),

    Fail(String),

    Stop(String),
}

impl std::fmt::Display for ToolOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToolOutput::Text(text) => write!(f, "Success: {}", text),
            ToolOutput::Fail(text) => write!(f, "Failure: {}", text),
            ToolOutput::Stop(text) => write!(f, "Stop: {}", text),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectClass {
    Read,
    Write,
    Execute,
    External,
}

impl EffectClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Execute => "execute",
            Self::External => "external",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationStatus {
    Success,
    Error,
    Refused,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct ToolObservation {
    pub status: ObservationStatus,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub hint: Option<String>,
}

pub const SANDBOX_DENIED_HINT: &str =
    "the OS sandbox denied write access; a sandbox escape can rerun this command";

impl ToolObservation {
    pub fn sandbox_denied(&self) -> bool {
        self.hint.as_deref() == Some(SANDBOX_DENIED_HINT)
    }

    pub fn success(stdout: impl Into<String>) -> Self {
        Self {
            status: ObservationStatus::Success,
            exit_code: None,
            stdout: stdout.into(),
            stderr: String::new(),
            hint: None,
        }
    }

    pub fn error(stderr: impl Into<String>) -> Self {
        Self {
            status: ObservationStatus::Error,
            exit_code: None,
            stdout: String::new(),
            stderr: stderr.into(),
            hint: None,
        }
    }

    pub fn refused(reason: impl Into<String>) -> Self {
        Self {
            status: ObservationStatus::Refused,
            exit_code: None,
            stdout: String::new(),
            stderr: reason.into(),
            hint: None,
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        match self.status {
            ObservationStatus::Success => out.push_str(&self.stdout),
            ObservationStatus::Stopped => {
                out.push_str("Stop: ");
                out.push_str(&self.stdout);
            }
            ObservationStatus::Error => {
                out.push_str("Failure: ");
                out.push_str(&self.stderr);
            }
            ObservationStatus::Refused => {
                out.push_str("Refused: ");
                out.push_str(&self.stderr);
            }
        }
        if let Some(code) = self.exit_code
            && code != 0
        {
            out.push_str(&format!(" (exit code {code})"));
        }
        if let Some(hint) = &self.hint {
            out.push_str("\nHint: ");
            out.push_str(hint);
        }
        out
    }
}

impl From<ToolOutput> for ToolObservation {
    fn from(output: ToolOutput) -> Self {
        match output {
            ToolOutput::Text(text) => ToolObservation::success(text),
            ToolOutput::Fail(text) => ToolObservation::error(text),
            ToolOutput::Stop(reason) => Self {
                status: ObservationStatus::Stopped,
                exit_code: None,
                stdout: reason,
                stderr: String::new(),
                hint: None,
            },
        }
    }
}

impl From<ToolObservation> for ToolOutput {
    fn from(observation: ToolObservation) -> Self {
        match observation.status {
            ObservationStatus::Success => ToolOutput::Text(observation.stdout),
            ObservationStatus::Stopped => ToolOutput::Stop(observation.stdout),
            ObservationStatus::Error => ToolOutput::Fail(observation.render()),
            ObservationStatus::Refused => ToolOutput::Fail(observation.render()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct FileDiff {
    pub path: String,
    pub kind: FileChangeKind,
    pub unified_diff: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ToolImage {
    pub mime_type: String,
    pub data_base64: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolRun {
    pub output: ToolOutput,
    pub observation: ToolObservation,
    pub file_changes: Vec<FileDiff>,
    pub images: Vec<ToolImage>,
}

impl ToolRun {
    pub fn from_output(output: ToolOutput) -> Self {
        Self {
            observation: ToolObservation::from(output.clone()),
            output,
            file_changes: Vec::new(),
            images: Vec::new(),
        }
    }

    pub fn with_image(mut self, image: ToolImage) -> Self {
        self.images.push(image);
        self
    }

    pub fn with_images(mut self, images: impl IntoIterator<Item = ToolImage>) -> Self {
        self.images.extend(images);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct ToolDefinition {
    pub r#type: String,
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

const NON_STANDARD_NUMERIC_FORMATS: &[&str] = &[
    "uint", "uint8", "uint16", "uint32", "uint64", "int", "int8", "int16", "int32", "int64",
    "usize", "isize", "double", "float",
];

pub fn normalize_tool_schema(mut schema: serde_json::Value) -> serde_json::Value {
    strip_provider_hostile_fields(&mut schema);
    let obj = match schema {
        serde_json::Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    let mut normalized = obj;
    normalized
        .entry("type".to_string())
        .or_insert_with(|| serde_json::Value::String("object".to_string()));
    if normalized.get("type").and_then(|v| v.as_str()) == Some("object") {
        normalized
            .entry("properties".to_string())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    }
    serde_json::Value::Object(normalized)
}

fn strip_provider_hostile_fields(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            map.remove("$schema");
            if let Some(format) = map.get("format").and_then(|v| v.as_str())
                && NON_STANDARD_NUMERIC_FORMATS.contains(&format)
            {
                map.remove("format");
            }
            for child in map.values_mut() {
                strip_provider_hostile_fields(child);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                strip_provider_hostile_fields(item);
            }
        }
        _ => {}
    }
}

impl ToolDefinition {
    pub fn to_genai(&self) -> genai::chat::Tool {
        genai::chat::Tool::new(self.name.clone())
            .with_description(self.description.clone())
            .with_schema(normalize_tool_schema(self.parameters.clone()))
    }
}

impl From<&ToolDefinition> for genai::chat::Tool {
    fn from(def: &ToolDefinition) -> Self {
        def.to_genai()
    }
}

#[async_trait]
pub trait Toolset: Send + Sync {
    fn name(&self) -> String;

    fn definition(&self) -> Vec<ToolDefinition>;

    fn contain(&self, fn_name: &str) -> bool;

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        let _ = fn_name;
        EffectClass::Read
    }

    fn effect_of_call(&self, fn_name: &str, _args: &str) -> EffectClass {
        self.effect_of(fn_name)
    }

    fn permission_spec(&self, _fn_name: &str) -> Option<ToolPermissionSpec> {
        None
    }

    fn permission_resource(&self, _fn_name: &str, _args: &str) -> Option<String> {
        None
    }

    fn permission_resources(&self, fn_name: &str, args: &str) -> Vec<String> {
        self.permission_resource(fn_name, args)
            .into_iter()
            .collect()
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        true
    }

    fn grant_path_root(&self, _root: &std::path::Path) {}

    fn grant_read_path_root(&self, _root: &std::path::Path) {}

    fn grant_write_path_root(&self, root: &std::path::Path) {
        self.grant_path_root(root);
    }

    fn replace_extra_path_roots(
        &self,
        _read_roots: &[std::path::PathBuf],
        _write_roots: &[std::path::PathBuf],
    ) {
    }

    fn replace_policy_path_roots(
        &self,
        _read_roots: &[std::path::PathBuf],
        _write_roots: &[std::path::PathBuf],
    ) {
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError>;

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        let output = self.invoke(fn_name, args).await?;
        Ok(ToolRun::from_output(output))
    }

    async fn invoke_structured_unsandboxed(
        &self,
        fn_name: &str,
        args: &str,
    ) -> Result<ToolRun, ToolError> {
        self.invoke_structured(fn_name, args).await
    }
}

#[derive(Clone, Debug, Default)]
struct PathRootsState {
    policy_read: Option<Vec<std::path::PathBuf>>,
    policy_write: Option<Vec<std::path::PathBuf>>,
    extra_read: Vec<std::path::PathBuf>,
    extra_write: Vec<std::path::PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct SharedPathRoots(std::sync::Arc<std::sync::RwLock<PathRootsState>>);

impl SharedPathRoots {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_extra_read(&self, root: &std::path::Path) {
        if let Ok(mut state) = self.0.write()
            && !state.extra_read.iter().any(|existing| existing == root)
        {
            state.extra_read.push(root.to_path_buf());
        }
    }

    pub fn add_extra_write(&self, root: &std::path::Path) {
        if let Ok(mut state) = self.0.write()
            && !state.extra_write.iter().any(|existing| existing == root)
        {
            state.extra_write.push(root.to_path_buf());
        }
    }

    pub fn extra_read_roots(&self) -> Vec<std::path::PathBuf> {
        let Ok(state) = self.0.read() else {
            return Vec::new();
        };
        let mut combined = state.extra_read.clone();
        push_unique(&mut combined, &state.extra_write);
        combined
    }

    pub fn extra_write_roots(&self) -> Vec<std::path::PathBuf> {
        self.0
            .read()
            .map(|state| state.extra_write.clone())
            .unwrap_or_default()
    }

    pub fn replace_extra(&self, read: &[std::path::PathBuf], write: &[std::path::PathBuf]) {
        if let Ok(mut state) = self.0.write() {
            state.extra_read = read.to_vec();
            state.extra_write = write.to_vec();
        }
    }

    pub fn replace_policy(&self, read: &[std::path::PathBuf], write: &[std::path::PathBuf]) {
        if let Ok(mut state) = self.0.write() {
            state.policy_read = Some(read.to_vec());
            state.policy_write = Some(write.to_vec());
        }
    }

    pub fn effective_read(&self, base: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
        let Ok(state) = self.0.read() else {
            return base.to_vec();
        };
        let mut combined = state.policy_read.clone().unwrap_or_else(|| base.to_vec());
        push_unique(&mut combined, &state.extra_read);
        push_unique(&mut combined, &state.extra_write);
        combined
    }

    pub fn effective_write(&self, base: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
        let Ok(state) = self.0.read() else {
            return base.to_vec();
        };
        let mut combined = state.policy_write.clone().unwrap_or_else(|| base.to_vec());
        push_unique(&mut combined, &state.extra_write);
        combined
    }

    pub fn effective_read_or_write(&self, base: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
        let Ok(state) = self.0.read() else {
            return base.to_vec();
        };
        let mut combined = if state.policy_read.is_some() || state.policy_write.is_some() {
            let mut roots = Vec::new();
            if let Some(read) = &state.policy_read {
                push_unique(&mut roots, read);
            }
            if let Some(write) = &state.policy_write {
                push_unique(&mut roots, write);
            }
            roots
        } else {
            base.to_vec()
        };
        push_unique(&mut combined, &state.extra_read);
        push_unique(&mut combined, &state.extra_write);
        combined
    }
}

fn push_unique(target: &mut Vec<std::path::PathBuf>, source: &[std::path::PathBuf]) {
    for root in source {
        if !target.contains(root) {
            target.push(root.clone());
        }
    }
}

impl Debug for dyn Toolset {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Toolset {}", self.name())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: String,
}

impl From<&genai::chat::ToolCall> for ToolCall {
    fn from(call: &genai::chat::ToolCall) -> Self {
        Self {
            id: call.call_id.clone(),
            name: call.fn_name.clone(),
            args: call.fn_arguments.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_tool_schema_sanitizes_root_and_nested_fields() {
        let raw = serde_json::json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "properties": {
                "count": { "type": "integer", "format": "uint64" },
                "nested": {
                    "type": "object",
                    "$schema": "ignored",
                    "properties": {
                        "ratio": { "type": "number", "format": "double" }
                    }
                }
            }
        });
        let normalized = normalize_tool_schema(raw);
        assert!(normalized.get("$schema").is_none());
        assert_eq!(normalized["type"], "object");
        assert!(normalized["properties"]["count"].get("format").is_none());
        assert!(normalized["properties"]["nested"].get("$schema").is_none());
        assert!(
            normalized["properties"]["nested"]["properties"]["ratio"]
                .get("format")
                .is_none()
        );

        let empty = normalize_tool_schema(serde_json::json!({}));
        assert_eq!(empty["type"], "object");
        assert_eq!(empty["properties"], serde_json::json!({}));
    }
}
