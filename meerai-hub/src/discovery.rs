use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use meerai_common::definitions::load_definitions;
use meerai_common::hooks::project_is_trusted;
use meerai_common::settings::AppSettings;
use meerai_mcp::{MCP_CONFIG_FILE, WORKSPACE_MCP_CONFIG_FILE, load_workspace_only_config};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const HUB_BLUEPRINTS_KEY: &str = "hub_trusted_blueprints";

const WORKSPACE_INSTRUCTIONS: &str = "# Workspace instructions\n\n\
Standing rules for every agent in this workspace. Edit this file to change them.\n";

pub fn scaffold_workspace_config(workspace: &Path) -> Result<bool> {
    let dir = workspace.join(".meerai");
    let path = dir.join("instructions.md");
    if path.exists() {
        return Ok(false);
    }
    fs::create_dir_all(&dir)
        .with_context(|| format!("create workspace config directory {}", dir.display()))?;
    match fs::write(&path, WORKSPACE_INSTRUCTIONS) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(err) => Err(err).with_context(|| format!("write {}", path.display())),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustState {
    Absent,
    Trusted,
    NeedsTrust,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDiscovery {
    pub workspace: String,
    pub has_agents_md: bool,
    pub has_instructions_md: bool,
    pub has_settings_yml: bool,
    pub agent_definitions: Vec<String>,
    pub skills: Vec<String>,
    pub mcp_trust: TrustState,
    pub hooks_trust: TrustState,
    pub hub_yml_trust: TrustState,
    pub warnings: Vec<String>,
}

pub fn canonicalize_workspace(path: &Path) -> Result<String> {
    let canonical = fs::canonicalize(path)
        .with_context(|| format!("workspace path does not exist: {}", path.display()))?;
    if !canonical.is_dir() {
        anyhow::bail!("workspace path is not a directory: {}", canonical.display());
    }
    let text = canonical.to_string_lossy();
    let trimmed = text.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        Ok("/".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

pub(crate) fn resolve_stored_workspace_path(path: &Path) -> Result<String> {
    if let Ok(canonical) = canonicalize_workspace(path) {
        return Ok(canonical);
    }
    let raw = path.to_string_lossy();
    let trimmed_ws = raw.trim();
    if trimmed_ws.is_empty() {
        anyhow::bail!("workspace path must not be empty");
    }
    let trimmed = trimmed_ws.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        Ok("/".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

pub fn inspect_workspace(
    workspace: &Path,
    _config_dir: Option<&Path>,
    settings: &AppSettings,
    store: Option<&meerai_store::Store>,
) -> WorkspaceDiscovery {
    let workspace_str = workspace
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_string();
    let has_agents_md = workspace.join("AGENTS.md").is_file();
    let meerai_dir = workspace.join(".meerai");
    let has_instructions_md = meerai_dir.join("instructions.md").is_file();
    let has_settings_yml = meerai_dir.join("settings.yml").is_file();

    let defs = load_definitions(workspace);
    let agent_definitions = defs.agents.iter().map(|a| a.id.clone()).collect();
    let skills = defs.skills.iter().map(|s| s.id.clone()).collect();
    let warnings = defs.warnings;

    let (_, mcp_hash, _, _) = load_workspace_only_config(workspace);
    let mcp_present = workspace.join(WORKSPACE_MCP_CONFIG_FILE).is_file()
        || workspace.join(MCP_CONFIG_FILE).is_file();
    let mcp_trust = if !mcp_present {
        TrustState::Absent
    } else {
        let trusted_hash = settings
            .mcp
            .as_ref()
            .and_then(|mcp| mcp.trusted_hash(workspace));
        match (mcp_hash.as_deref(), trusted_hash) {
            (Some(current), Some(stored)) if current == stored => TrustState::Trusted,
            _ => TrustState::NeedsTrust,
        }
    };

    let hooks_present = meerai_dir.join("hooks.json").is_file();
    let hooks_trust = if !hooks_present {
        TrustState::Absent
    } else if settings
        .hooks
        .as_ref()
        .is_some_and(|hooks| project_is_trusted(&hooks.trusted_projects, workspace))
    {
        TrustState::Trusted
    } else {
        TrustState::NeedsTrust
    };

    let hub_yml_path = meerai_dir.join("hub.yml");
    let hub_yml_trust = match file_sha256(&hub_yml_path) {
        None => TrustState::Absent,
        Some(current_hash) => {
            let trusted = store
                .and_then(|s| {
                    s.config()
                        .get::<std::collections::BTreeMap<String, String>>(HUB_BLUEPRINTS_KEY)
                        .ok()
                        .flatten()
                })
                .and_then(|map| map.get(&workspace_str).cloned());
            if trusted.as_deref() == Some(current_hash.as_str()) {
                TrustState::Trusted
            } else {
                TrustState::NeedsTrust
            }
        }
    };

    WorkspaceDiscovery {
        workspace: if workspace_str.is_empty() {
            "/".to_string()
        } else {
            workspace_str
        },
        has_agents_md,
        has_instructions_md,
        has_settings_yml,
        agent_definitions,
        skills,
        mcp_trust,
        hooks_trust,
        hub_yml_trust,
        warnings,
    }
}

pub fn trust_workspace_mcp_in_store(workspace: &Path, store: &meerai_store::Store) -> Result<bool> {
    let (_, Some(hash), _, _) = load_workspace_only_config(workspace) else {
        return Ok(false);
    };
    let mut settings = meerai_common::settings::load_user_settings(store).unwrap_or_default();
    let mcp = settings.mcp.get_or_insert_with(Default::default);
    let changed = mcp.trust_project(workspace, &hash);
    meerai_common::settings::save_user_settings(store, &settings)?;
    Ok(changed)
}

pub fn trust_workspace_hooks_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    if !workspace.join(".meerai").join("hooks.json").is_file() {
        return Ok(false);
    }
    let mut settings = meerai_common::settings::load_user_settings(store).unwrap_or_default();
    let hooks = settings.hooks.get_or_insert_with(Default::default);
    let changed = meerai_common::hooks::add_trusted_project(&mut hooks.trusted_projects, workspace);
    meerai_common::settings::save_user_settings(store, &settings)?;
    Ok(changed)
}

pub fn trust_workspace_mcp(workspace: &Path, config_dir: Option<&Path>) -> Result<bool> {
    let (_, Some(hash), _) = meerai_mcp::load_project_config(workspace) else {
        return Ok(false);
    };
    let Some(dir) = config_dir else {
        anyhow::bail!("no config directory available to store MCP trust");
    };
    let mut settings = meerai_common::settings::load_settings_from(dir).unwrap_or_default();
    let mcp = settings.mcp.get_or_insert_with(Default::default);
    let changed = mcp.trust_project(workspace, &hash);
    meerai_common::settings::save_settings_to(dir, &settings)?;
    Ok(changed)
}

pub fn trust_workspace_hooks(workspace: &Path, config_dir: Option<&Path>) -> Result<bool> {
    if !workspace.join(".meerai").join("hooks.json").is_file() {
        return Ok(false);
    }
    let Some(dir) = config_dir else {
        anyhow::bail!("no config directory available to store hook trust");
    };
    let mut settings = meerai_common::settings::load_settings_from(dir).unwrap_or_default();
    let hooks = settings.hooks.get_or_insert_with(Default::default);
    let changed = meerai_common::hooks::add_trusted_project(&mut hooks.trusted_projects, workspace);
    meerai_common::settings::save_settings_to(dir, &settings)?;
    Ok(changed)
}

pub fn file_sha256(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let digest = Sha256::digest(&bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    Some(out)
}

pub fn default_orchestrator_name(workspace: &Path) -> String {
    let base = workspace
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("workspace");
    format!("{base}-secretary")
}

pub fn is_valid_subpath(parent: &str, child: &Path) -> Result<bool> {
    let parent_canon = PathBuf::from(canonicalize_workspace(Path::new(parent))?);
    let child_canon = PathBuf::from(canonicalize_workspace(child)?);
    Ok(child_canon.starts_with(&parent_canon))
}
