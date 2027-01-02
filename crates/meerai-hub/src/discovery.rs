use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use meerai_common::definitions::load_definitions;
use meerai_common::hooks::project_is_trusted;
use meerai_common::settings::AppSettings;
use meerai_mcp::{MCP_CONFIG_FILE, WORKSPACE_MCP_CONFIG_FILE, load_workspace_only_config};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(crate) const HUB_BLUEPRINTS_KEY: &str = "hub_trusted_blueprints";
const HUB_TRUSTED_TOOLS_KEY: &str = "hub_trusted_tools";

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex_digest(&digest)
}

pub(crate) fn hex_digest(digest: &[u8]) -> String {
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) struct HashTrustStore {
    key: &'static str,
}

impl HashTrustStore {
    pub(crate) const fn new(key: &'static str) -> Self {
        Self { key }
    }

    pub(crate) fn is_trusted_multi(
        &self,
        store: Option<&meerai_store::Store>,
        primary_key: &str,
        fallback_key: Option<&str>,
        current_hash: &str,
    ) -> bool {
        let trusted = store
            .and_then(|s| {
                s.config()
                    .get::<std::collections::BTreeMap<String, String>>(self.key)
                    .ok()
                    .flatten()
            })
            .and_then(|map| {
                map.get(primary_key)
                    .or_else(|| fallback_key.and_then(|fb| map.get(fb)))
                    .cloned()
            });
        trusted.as_deref() == Some(current_hash)
    }

    pub(crate) fn is_trusted(
        &self,
        store: Option<&meerai_store::Store>,
        entry_key: &str,
        current_hash: &str,
    ) -> bool {
        self.is_trusted_multi(store, entry_key, None, current_hash)
    }

    pub(crate) fn set(
        &self,
        store: &meerai_store::Store,
        entry_key: String,
        hash: String,
    ) -> Result<bool> {
        let mut map: std::collections::BTreeMap<String, String> =
            store.config().get(self.key)?.unwrap_or_default();
        let changed = map.get(&entry_key).map(String::as_str) != Some(hash.as_str());
        if changed {
            map.insert(entry_key, hash);
            store.config().set(self.key, &map)?;
        }
        Ok(changed)
    }

    pub(crate) fn sync(
        &self,
        store: &meerai_store::Store,
        entry_key: String,
        hash: Option<String>,
    ) -> Result<bool> {
        match hash {
            Some(digest) => self.set(store, entry_key, digest),
            None => self.remove(store, &entry_key),
        }
    }

    pub(crate) fn remove(&self, store: &meerai_store::Store, entry_key: &str) -> Result<bool> {
        let mut map: std::collections::BTreeMap<String, String> =
            store.config().get(self.key)?.unwrap_or_default();
        let changed = map.remove(entry_key).is_some();
        if changed {
            store.config().set(self.key, &map)?;
        }
        Ok(changed)
    }

    pub(crate) fn remove_with_fallback(
        &self,
        store: &meerai_store::Store,
        primary_key: &str,
        fallback_key: &str,
    ) -> Result<bool> {
        let mut map: std::collections::BTreeMap<String, String> =
            store.config().get(self.key)?.unwrap_or_default();
        let mut changed = map.remove(primary_key).is_some();
        if fallback_key != primary_key {
            changed |= map.remove(fallback_key).is_some();
        }
        if changed {
            store.config().set(self.key, &map)?;
        }
        Ok(changed)
    }

    pub(crate) fn remove_prefix(&self, store: &meerai_store::Store, prefix: &str) -> Result<bool> {
        let mut map: std::collections::BTreeMap<String, String> =
            store.config().get(self.key)?.unwrap_or_default();
        let before = map.len();
        map.retain(|key, _| !key.starts_with(prefix));
        let changed = map.len() != before;
        if changed {
            store.config().set(self.key, &map)?;
        }
        Ok(changed)
    }
}

const BLUEPRINTS_TRUST: HashTrustStore = HashTrustStore::new(HUB_BLUEPRINTS_KEY);
const TOOLS_TRUST: HashTrustStore = HashTrustStore::new(HUB_TRUSTED_TOOLS_KEY);

const WORKSPACE_INSTRUCTIONS: &str = meerai_core::prompt::WORKSPACE_INSTRUCTIONS_SCAFFOLD;

pub fn scaffold_workspace_config(workspace: &Path) -> Result<bool> {
    scaffold_workspace_config_with_defaults(workspace, None, None)
}

pub fn scaffold_workspace_config_with_defaults(
    workspace: &Path,
    default_provider: Option<&str>,
    default_model: Option<&str>,
) -> Result<bool> {
    let dir = workspace.join(".meerai");
    fs::create_dir_all(&dir)
        .with_context(|| format!("create workspace config directory {}", dir.display()))?;
    let mut created_any = false;

    let instructions_path = dir.join("instructions.md");
    if !instructions_path.exists() {
        match fs::write(&instructions_path, WORKSPACE_INSTRUCTIONS) {
            Ok(()) => created_any = true,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(err).with_context(|| format!("write {}", instructions_path.display()));
            }
        }
    }

    let config_path = crate::workspace_config::workspace_config_path(workspace);
    if !config_path.exists() {
        let rendered = crate::workspace_config::render_starter_workspace_config(
            default_provider,
            default_model,
        )?;
        match fs::write(&config_path, rendered) {
            Ok(()) => created_any = true,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(err).with_context(|| format!("write {}", config_path.display()));
            }
        }
    }

    let prompts_dir = workspace.join(crate::templates::WORKER_PROMPTS_DIR);
    fs::create_dir_all(&prompts_dir)
        .with_context(|| format!("create prompts directory {}", prompts_dir.display()))?;
    let orchestrator_prompt = workspace.join(crate::templates::ORCHESTRATOR_PROMPT_FILE);
    if !orchestrator_prompt.exists() {
        match fs::write(
            &orchestrator_prompt,
            crate::templates::DEFAULT_ORCHESTRATOR_INSTRUCTIONS,
        ) {
            Ok(()) => created_any = true,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("write {}", orchestrator_prompt.display()));
            }
        }
    }

    let notifications_path =
        crate::workspace_notifications::workspace_notifications_path(workspace);
    if !notifications_path.exists() {
        let rendered = crate::workspace_notifications::render_starter_workspace_notifications()?;
        match fs::write(&notifications_path, rendered) {
            Ok(()) => created_any = true,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(err).with_context(|| format!("write {}", notifications_path.display()));
            }
        }
    }

    Ok(created_any)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustState {
    #[default]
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
    #[serde(default)]
    pub has_config_jsonc: bool,
    pub agent_definitions: Vec<String>,
    pub skills: Vec<String>,
    pub mcp_trust: TrustState,
    pub hooks_trust: TrustState,
    pub hub_yml_trust: TrustState,
    #[serde(default = "default_absent")]
    pub tools_trust: TrustState,
    #[serde(default = "default_absent")]
    pub crons_trust: TrustState,
    #[serde(default = "default_absent")]
    pub connectors_trust: TrustState,
    pub warnings: Vec<String>,
}

fn default_absent() -> TrustState {
    TrustState::Absent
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
    let has_config_jsonc = crate::workspace_config::workspace_config_path(workspace).is_file();

    let defs = load_definitions(workspace);
    let agent_definitions = defs.agents.iter().map(|a| a.id.clone()).collect();
    let skills = defs.skills.iter().map(|s| s.id.clone()).collect();
    let mut warnings = defs.warnings;
    if let Err(err) = crate::workspace_config::load_workspace_config(workspace) {
        warnings.push(format!("invalid .meerai/config.jsonc: {err:#}"));
    }

    let (_, mcp_hash, mcp_warnings, _) = load_workspace_only_config(workspace);
    warnings.extend(mcp_warnings);
    let mcp_present = workspace.join(WORKSPACE_MCP_CONFIG_FILE).is_file()
        || workspace.join(MCP_CONFIG_FILE).is_file();
    let mcp_trust = if !mcp_present {
        TrustState::Absent
    } else if validate_workspace_mcp_files(workspace).is_err() {
        TrustState::NeedsTrust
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
            let key = canonical_trust_key(workspace);
            if BLUEPRINTS_TRUST.is_trusted_multi(store, &key, Some(&workspace_str), &current_hash) {
                TrustState::Trusted
            } else {
                TrustState::NeedsTrust
            }
        }
    };

    let tools_trust = workspace_tools_trust_state(workspace, store);
    let crons_trust = crate::workspace_config::workspace_crons_trust_state(workspace, store);
    let connectors_trust = crate::connector::workspace_connectors_trust_state(workspace, store);

    WorkspaceDiscovery {
        workspace: if workspace_str.is_empty() {
            "/".to_string()
        } else {
            workspace_str
        },
        has_agents_md,
        has_instructions_md,
        has_settings_yml,
        has_config_jsonc,
        agent_definitions,
        skills,
        mcp_trust,
        hooks_trust,
        hub_yml_trust,
        tools_trust,
        crons_trust,
        connectors_trust,
        warnings,
    }
}

pub fn workspace_tools_sha256(workspace: &Path) -> Option<String> {
    let dir = meerai_common::workspace_tools::workspace_tools_dir(workspace);
    if !dir.is_dir() {
        return None;
    }
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| matches!(ext, "yml" | "yaml"))
        })
        .collect();
    if files.is_empty() {
        return None;
    }
    files.sort();
    let mut hasher = Sha256::new();
    for path in files {
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            hasher.update(name.as_bytes());
            hasher.update([0u8]);
        }
        let bytes = fs::read(&path).ok()?;
        hasher.update(bytes.len().to_le_bytes());
        hasher.update(&bytes);
    }
    let digest = hasher.finalize();
    Some(hex_digest(&digest))
}

pub(crate) fn canonical_trust_key(workspace: &Path) -> String {
    let resolved = fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    let text = resolved.to_string_lossy();
    let trimmed = text.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn workspace_tools_trust_state(
    workspace: &Path,
    store: Option<&meerai_store::Store>,
) -> TrustState {
    let Some(current_hash) = workspace_tools_sha256(workspace) else {
        return TrustState::Absent;
    };
    let ws_key = canonical_trust_key(workspace);
    if TOOLS_TRUST.is_trusted(store, &ws_key, &current_hash) {
        TrustState::Trusted
    } else {
        TrustState::NeedsTrust
    }
}

pub fn workspace_tools_is_trusted(workspace: &Path, store: &meerai_store::Store) -> bool {
    matches!(
        workspace_tools_trust_state(workspace, Some(store)),
        TrustState::Trusted
    )
}

pub fn trust_workspace_tools_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let ws_key = canonical_trust_key(workspace);
    TOOLS_TRUST.sync(store, ws_key, workspace_tools_sha256(workspace))
}

fn validate_workspace_mcp_files(workspace: &Path) -> Result<()> {
    for rel in [WORKSPACE_MCP_CONFIG_FILE, MCP_CONFIG_FILE] {
        let path = workspace.join(rel);
        if path.is_file() {
            meerai_mcp::read_config_file(&path)
                .map_err(|err| anyhow::anyhow!("invalid {rel}: {err}"))?;
        }
    }
    Ok(())
}

pub fn trust_workspace_mcp_in_store(workspace: &Path, store: &meerai_store::Store) -> Result<bool> {
    validate_workspace_mcp_files(workspace)?;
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

pub fn trust_workspace_hub_yml_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let hub_yml_path = workspace.join(".meerai").join("hub.yml");
    let Some(hash) = file_sha256(&hub_yml_path) else {
        return Ok(false);
    };
    let key = canonical_trust_key(workspace);
    BLUEPRINTS_TRUST.set(store, key, hash)
}

pub fn untrust_workspace_mcp_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let mut settings = meerai_common::settings::load_user_settings(store).unwrap_or_default();
    let Some(mcp) = settings.mcp.as_mut() else {
        return Ok(false);
    };
    let changed = mcp.revoke_project(workspace);
    if changed {
        meerai_common::settings::save_user_settings(store, &settings)?;
    }
    Ok(changed)
}

pub fn untrust_workspace_hooks_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let mut settings = meerai_common::settings::load_user_settings(store).unwrap_or_default();
    let Some(hooks) = settings.hooks.as_mut() else {
        return Ok(false);
    };
    let changed =
        meerai_common::hooks::remove_trusted_project(&mut hooks.trusted_projects, workspace);
    if changed {
        meerai_common::settings::save_user_settings(store, &settings)?;
    }
    Ok(changed)
}

pub fn untrust_workspace_tools_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let ws_key = canonical_trust_key(workspace);
    TOOLS_TRUST.remove(store, &ws_key)
}

pub fn untrust_workspace_hub_yml_in_store(
    workspace: &Path,
    store: &meerai_store::Store,
) -> Result<bool> {
    let ws_key = canonical_trust_key(workspace);
    let raw_key = workspace
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_string();
    BLUEPRINTS_TRUST.remove_with_fallback(store, &ws_key, &raw_key)
}

pub fn trust_workspace_mcp(workspace: &Path, config_dir: Option<&Path>) -> Result<bool> {
    let mcp_path = workspace.join(MCP_CONFIG_FILE);
    if mcp_path.is_file() {
        meerai_mcp::read_config_file(&mcp_path)
            .map_err(|err| anyhow::anyhow!("invalid {MCP_CONFIG_FILE}: {err}"))?;
    }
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
    Some(sha256_hex(&bytes))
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
