use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

const WORKSPACE_TOOLS_DIR: &str = ".meerai/tools";
const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const MIN_TIMEOUT_MS: u64 = 1_000;
const MAX_TIMEOUT_MS: u64 = 600_000;
const MAX_TOOL_ID_CHARS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomToolEffect {
    Read,
    Write,
    #[default]
    Execute,
    External,
}

impl CustomToolEffect {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Execute => "execute",
            Self::External => "external",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomWorkspaceTool {
    pub id: String,
    pub description: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub effect: CustomToolEffect,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<serde_json::Value>,
}

impl CustomWorkspaceTool {
    pub fn runtime_name(&self) -> String {
        format!("custom-{}", self.id)
    }
}

fn default_true() -> bool {
    true
}

fn default_timeout_ms() -> u64 {
    DEFAULT_TIMEOUT_MS
}

pub fn workspace_tools_dir(workspace: &Path) -> PathBuf {
    workspace.join(WORKSPACE_TOOLS_DIR)
}

pub fn validate_custom_tool_id(id: &str) -> Result<String> {
    let trimmed = id.trim();
    ensure!(!trimmed.is_empty(), "tool id must not be empty");
    ensure!(
        trimmed.chars().count() <= MAX_TOOL_ID_CHARS,
        "tool id '{trimmed}' exceeds {MAX_TOOL_ID_CHARS} characters"
    );
    ensure!(
        trimmed
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-'),
        "tool id '{trimmed}' must use only lowercase letters, digits, '_' or '-'"
    );
    Ok(trimmed.to_string())
}

pub fn normalize_custom_tool(mut tool: CustomWorkspaceTool) -> Result<CustomWorkspaceTool> {
    tool.id = validate_custom_tool_id(&tool.id)?;
    tool.description = tool.description.trim().to_string();
    ensure!(
        !tool.description.is_empty(),
        "tool description must not be empty"
    );
    tool.command = tool.command.trim().to_string();
    ensure!(!tool.command.is_empty(), "tool command must not be empty");
    tool.timeout_ms = tool.timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
    Ok(tool)
}

pub fn load_workspace_custom_tools(workspace: &Path) -> (Vec<CustomWorkspaceTool>, Vec<String>) {
    let dir = workspace_tools_dir(workspace);
    if !dir.is_dir() {
        return (Vec::new(), Vec::new());
    }
    let mut warnings = Vec::new();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            return (Vec::new(), vec![format!("read {}: {error}", dir.display())]);
        }
    };

    let mut paths = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| matches!(ext, "yml" | "yaml"))
        {
            paths.push(path);
        }
    }
    paths.sort();

    let mut tools = Vec::new();
    for path in paths {
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(error) => {
                warnings.push(format!("read {}: {error}", path.display()));
                continue;
            }
        };
        let mut parsed: CustomWorkspaceTool = match serde_yaml::from_str(&raw) {
            Ok(parsed) => parsed,
            Err(error) => {
                warnings.push(format!("parse {}: {error}", path.display()));
                continue;
            }
        };
        if parsed.id.trim().is_empty()
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            parsed.id = stem.to_string();
        }
        match normalize_custom_tool(parsed) {
            Ok(tool) => {
                if !tools
                    .iter()
                    .any(|existing: &CustomWorkspaceTool| existing.id == tool.id)
                {
                    tools.push(tool);
                } else {
                    warnings.push(format!(
                        "ignoring duplicate workspace tool '{}' at {}",
                        tool.id,
                        path.display()
                    ));
                }
            }
            Err(error) => warnings.push(format!("ignoring {}: {error}", path.display())),
        }
    }
    tools.sort_by(|left, right| left.id.cmp(&right.id));
    (tools, warnings)
}

pub fn save_workspace_custom_tool(workspace: &Path, tool: &CustomWorkspaceTool) -> Result<()> {
    let normalized = normalize_custom_tool(tool.clone())?;
    let dir = workspace_tools_dir(workspace);
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let path = dir.join(format!("{}.yml", normalized.id));
    let yaml = serde_yaml::to_string(&normalized).context("encode workspace tool")?;
    fs::write(&path, yaml).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub fn set_workspace_custom_tool_enabled(
    workspace: &Path,
    id: &str,
    enabled: bool,
) -> Result<bool> {
    let clean_id = validate_custom_tool_id(id)?;
    let (tools, _) = load_workspace_custom_tools(workspace);
    let Some(mut target) = tools.into_iter().find(|t| t.id == clean_id) else {
        return Ok(false);
    };
    target.enabled = enabled;
    save_workspace_custom_tool(workspace, &target)?;
    Ok(true)
}

pub fn delete_workspace_custom_tool(workspace: &Path, id: &str) -> Result<bool> {
    let clean_id = validate_custom_tool_id(id)?;
    let dir = workspace_tools_dir(workspace);
    let mut removed = false;
    for ext in ["yml", "yaml"] {
        let path = dir.join(format!("{clean_id}.{ext}"));
        if path.is_file() {
            fs::remove_file(&path).with_context(|| format!("remove {}", path.display()))?;
            removed = true;
        }
    }
    if !removed && dir.is_dir() {
        let (tools, _) = load_workspace_custom_tools(workspace);
        if tools.iter().any(|t| t.id == clean_id) {
            bail!("workspace tool '{clean_id}' lives in a file not matching its id");
        }
    }
    Ok(removed)
}
