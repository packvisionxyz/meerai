use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use meerai_common::jsonc::parse_jsonc;
use meerai_store::{HubCostWindow, Store};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::discovery::{TrustState, canonical_trust_key};

pub const WORKSPACE_CONFIG_FILE: &str = ".meerai/config.jsonc";
pub const WORKSPACE_CONFIG_SCHEMA_URL: &str =
    "https://meerai.packvision.xyz/schemas/workspace-config.schema.json";
const HUB_TRUSTED_CRONS_KEY: &str = "hub_trusted_crons";
const HUB_TRUSTED_WORKSPACE_CONFIG_KEY: &str = "hub_trusted_workspace_config";
const HUB_CRON_RUNTIME_KEY: &str = "hub_cron_runtime_state";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceCostWindow {
    #[default]
    Lifetime,
    Daily,
    Monthly,
}

impl From<HubCostWindow> for WorkspaceCostWindow {
    fn from(value: HubCostWindow) -> Self {
        match value {
            HubCostWindow::Lifetime => Self::Lifetime,
            HubCostWindow::Daily => Self::Daily,
            HubCostWindow::Monthly => Self::Monthly,
        }
    }
}

impl From<WorkspaceCostWindow> for HubCostWindow {
    fn from(value: WorkspaceCostWindow) -> Self {
        match value {
            WorkspaceCostWindow::Lifetime => Self::Lifetime,
            WorkspaceCostWindow::Daily => Self::Daily,
            WorkspaceCostWindow::Monthly => Self::Monthly,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceBudgetConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<f64>,
    #[serde(default)]
    pub cost_window: WorkspaceCostWindow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceCronConfig {
    pub id: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_type: Option<String>,
    pub spec: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    pub prompt: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerTypeOverrideConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub tool_profile: Option<meerai_store::HubToolProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub workspace_isolation: Option<meerai_store::HubWorkspaceIsolation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub notify_manager: Option<meerai_store::HubNotifyMode>,
}

impl WorkerTypeOverrideConfig {
    pub fn is_empty(&self) -> bool {
        self.provider.is_none()
            && self.model.is_none()
            && self.effort.is_none()
            && self.temperature.is_none()
            && self.tool_profile.is_none()
            && self.approval_mode.is_none()
            && self.workspace_isolation.is_none()
            && self.notify_manager.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceConfigFile {
    #[serde(rename = "$schema", default = "default_schema_url")]
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<WorkspaceBudgetConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub worker_types: BTreeMap<String, WorkerTypeOverrideConfig>,
    #[serde(default)]
    pub crons: Vec<WorkspaceCronConfig>,
}

impl Default for WorkspaceConfigFile {
    fn default() -> Self {
        Self {
            schema: default_schema_url(),
            default_provider: None,
            default_model: None,
            default_effort: None,
            default_temperature: None,
            budget: None,
            worker_types: BTreeMap::new(),
            crons: Vec::new(),
        }
    }
}

fn default_schema_url() -> String {
    WORKSPACE_CONFIG_SCHEMA_URL.to_string()
}

fn default_true() -> bool {
    true
}

pub fn workspace_config_path(workspace: &Path) -> PathBuf {
    workspace.join(WORKSPACE_CONFIG_FILE)
}

pub fn workspace_config_schema_json() -> Result<String> {
    let generator =
        &mut schemars::SchemaGenerator::new(schemars::generate::SchemaSettings::draft07());
    let schema = generator.root_schema_for::<WorkspaceConfigFile>();
    Ok(serde_json::to_string_pretty(&schema)? + "\n")
}

pub fn render_starter_workspace_config(
    default_provider: Option<&str>,
    default_model: Option<&str>,
) -> Result<String> {
    let cfg = WorkspaceConfigFile {
        schema: default_schema_url(),
        default_provider: default_provider.map(str::to_owned),
        default_model: default_model.map(str::to_owned),
        default_effort: None,
        default_temperature: None,
        budget: Some(WorkspaceBudgetConfig::default()),
        worker_types: BTreeMap::new(),
        crons: Vec::new(),
    };
    render_workspace_config_jsonc(&cfg, true)
}

pub fn render_workspace_config_jsonc(
    cfg: &WorkspaceConfigFile,
    include_cron_example: bool,
) -> Result<String> {
    let mut normalized = cfg.clone();
    if normalized.schema.trim().is_empty() {
        normalized.schema = default_schema_url();
    }
    let provider_json = serde_json::to_string(&normalized.default_provider)?;
    let model_json = serde_json::to_string(&normalized.default_model)?;
    let effort_json = serde_json::to_string(&normalized.default_effort)?;
    let temp_json = serde_json::to_string(&normalized.default_temperature)?;
    let budget_json = match &normalized.budget {
        Some(budget) => serde_json::to_string_pretty(budget)?,
        None => serde_json::to_string_pretty(&WorkspaceBudgetConfig::default())?,
    };
    let budget_indented = indent_tail(&budget_json, "  ");
    let crons_json = serde_json::to_string_pretty(&normalized.crons)?;
    let crons_indented = indent_tail(&crons_json, "  ");
    let example_block = if include_cron_example && normalized.crons.is_empty() {
        "  // Example cron entry:\n  // {\n  //   \"id\": \"daily-digest\",\n  //   \"worker_type\": \"explorer\",\n  //   \"spec\": \"0 9 * * *\",\n  //   \"timezone\": \"Asia/Ho_Chi_Minh\",\n  //   \"prompt\": \"Summarize today's open tasks.\",\n  //   \"enabled\": true\n  // }\n"
    } else {
        ""
    };

    let worker_types_block = if normalized.worker_types.is_empty() {
        String::new()
    } else {
        let wt_json = serde_json::to_string_pretty(&normalized.worker_types)?;
        let wt_indented = indent_tail(&wt_json, "  ");
        format!("  \"worker_types\": {wt_indented},\n")
    };

    Ok(format!(
        "{{\n  \"$schema\": {schema},\n  // Workspace defaults (override Hub default when set)\n  \"default_provider\": {provider_json},\n  \"default_model\": {model_json},\n  \"default_effort\": {effort_json},\n  \"default_temperature\": {temp_json},\n  // Workspace rolling spend ceiling across all runs\n  \"budget\": {budget_indented},\n{worker_types_block}  // Scheduled cron triggers for workspace agents (managed in Hub -> Triggers or edited here)\n{example_block}  \"crons\": {crons_indented}\n}}\n",
        schema = serde_json::to_string(&normalized.schema)?,
    ))
}

fn indent_tail(raw: &str, prefix: &str) -> String {
    let mut lines = raw.lines();
    let Some(first) = lines.next() else {
        return raw.to_string();
    };
    let mut out = String::from(first);
    for line in lines {
        out.push('\n');
        out.push_str(prefix);
        out.push_str(line);
    }
    out
}

pub fn load_workspace_config(workspace: &Path) -> Result<Option<WorkspaceConfigFile>> {
    let path = workspace_config_path(workspace);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err).with_context(|| format!("read {}", path.display())),
    };
    let parsed: WorkspaceConfigFile =
        parse_jsonc(&raw).with_context(|| format!("parse {}", path.display()))?;
    Ok(Some(parsed))
}

pub fn save_workspace_config(workspace: &Path, cfg: &WorkspaceConfigFile) -> Result<()> {
    let path = workspace_config_path(workspace);
    let dir = path
        .parent()
        .context("workspace config path missing parent directory")?;
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    let rendered = render_workspace_config_jsonc(cfg, cfg.crons.is_empty())?;
    atomic_write(&path, rendered.as_bytes())
}

pub fn crons_sha256(crons: &[WorkspaceCronConfig]) -> Option<String> {
    if crons.is_empty() {
        return None;
    }
    let bytes = serde_json::to_vec(crons).ok()?;
    let digest = Sha256::digest(&bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    Some(out)
}

pub fn workspace_crons_trust_state(workspace: &Path, store: Option<&Store>) -> TrustState {
    let Ok(Some(cfg)) = load_workspace_config(workspace) else {
        return match workspace_config_path(workspace).is_file() {
            true => TrustState::NeedsTrust,
            false => TrustState::Absent,
        };
    };
    let Some(current_hash) = crons_sha256(&cfg.crons) else {
        return TrustState::Absent;
    };
    let ws_key = canonical_trust_key(workspace);
    let trusted = store
        .and_then(|s| {
            s.config()
                .get::<BTreeMap<String, String>>(HUB_TRUSTED_CRONS_KEY)
                .ok()
                .flatten()
        })
        .and_then(|map| map.get(&ws_key).cloned());
    if trusted.as_deref() == Some(current_hash.as_str()) {
        TrustState::Trusted
    } else {
        TrustState::NeedsTrust
    }
}

pub fn workspace_crons_is_trusted(workspace: &Path, store: &Store) -> bool {
    matches!(
        workspace_crons_trust_state(workspace, Some(store)),
        TrustState::Trusted
    )
}

pub fn trust_workspace_crons_in_store(workspace: &Path, store: &Store) -> Result<bool> {
    let ws_key = canonical_trust_key(workspace);
    let mut map: BTreeMap<String, String> = store
        .config()
        .get(HUB_TRUSTED_CRONS_KEY)?
        .unwrap_or_default();
    let cfg = load_workspace_config(workspace)?;
    let hash = cfg.as_ref().and_then(|c| crons_sha256(&c.crons));
    let changed = match hash {
        Some(digest) => {
            let diff = map.get(&ws_key).map(String::as_str) != Some(digest.as_str());
            if diff {
                map.insert(ws_key, digest);
            }
            diff
        }
        None => map.remove(&ws_key).is_some(),
    };
    if changed {
        store.config().set(HUB_TRUSTED_CRONS_KEY, &map)?;
    }
    Ok(changed)
}

pub fn untrust_workspace_crons_in_store(workspace: &Path, store: &Store) -> Result<bool> {
    let ws_key = canonical_trust_key(workspace);
    let mut map: BTreeMap<String, String> = store
        .config()
        .get(HUB_TRUSTED_CRONS_KEY)?
        .unwrap_or_default();
    let changed = map.remove(&ws_key).is_some();
    if changed {
        store.config().set(HUB_TRUSTED_CRONS_KEY, &map)?;
    }
    Ok(changed)
}

#[derive(Serialize)]
struct CanonicalWorkspaceConfigSettings<'a> {
    default_provider: &'a Option<String>,
    default_model: &'a Option<String>,
    default_effort: &'a Option<String>,
    default_temperature: Option<f32>,
    budget: &'a Option<WorkspaceBudgetConfig>,
}

pub fn workspace_config_settings_sha256(cfg: &WorkspaceConfigFile) -> Option<String> {
    if cfg.default_provider.is_none()
        && cfg.default_model.is_none()
        && cfg.default_effort.is_none()
        && cfg.default_temperature.is_none()
        && cfg.budget.is_none()
    {
        return None;
    }
    let payload = CanonicalWorkspaceConfigSettings {
        default_provider: &cfg.default_provider,
        default_model: &cfg.default_model,
        default_effort: &cfg.default_effort,
        default_temperature: cfg.default_temperature,
        budget: &cfg.budget,
    };
    let canonical = serde_json::to_vec(&payload).ok()?;
    let digest = Sha256::digest(&canonical);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    Some(out)
}

pub fn workspace_config_settings_is_trusted(workspace: &Path, store: &Store) -> bool {
    let Ok(Some(cfg)) = load_workspace_config(workspace) else {
        return false;
    };
    let Some(current_hash) = workspace_config_settings_sha256(&cfg) else {
        return false;
    };
    let ws_key = canonical_trust_key(workspace);
    let trusted = store
        .config()
        .get::<BTreeMap<String, String>>(HUB_TRUSTED_WORKSPACE_CONFIG_KEY)
        .ok()
        .flatten()
        .and_then(|map| map.get(&ws_key).cloned());
    trusted.as_deref() == Some(current_hash.as_str())
}

pub fn trust_workspace_config_settings_in_store(workspace: &Path, store: &Store) -> Result<bool> {
    let ws_key = canonical_trust_key(workspace);
    let mut map: BTreeMap<String, String> = store
        .config()
        .get(HUB_TRUSTED_WORKSPACE_CONFIG_KEY)?
        .unwrap_or_default();
    let cfg = load_workspace_config(workspace)?;
    let hash = cfg.as_ref().and_then(workspace_config_settings_sha256);
    let changed = match hash {
        Some(digest) => {
            let diff = map.get(&ws_key).map(String::as_str) != Some(digest.as_str());
            if diff {
                map.insert(ws_key, digest);
            }
            diff
        }
        None => map.remove(&ws_key).is_some(),
    };
    if changed {
        store.config().set(HUB_TRUSTED_WORKSPACE_CONFIG_KEY, &map)?;
    }
    Ok(changed)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CronRuntimeState {
    pub next_fire_ms: Option<u64>,
}

pub fn load_cron_runtime_map(store: &Store) -> Result<BTreeMap<String, CronRuntimeState>> {
    Ok(store
        .config()
        .get::<BTreeMap<String, CronRuntimeState>>(HUB_CRON_RUNTIME_KEY)?
        .unwrap_or_default())
}

pub fn save_cron_runtime_map(
    store: &Store,
    map: &BTreeMap<String, CronRuntimeState>,
) -> Result<()> {
    store.config().set(HUB_CRON_RUNTIME_KEY, map)
}

pub fn cron_runtime_key(workspace: &str, cron_id: &str) -> String {
    format!("{workspace}\0{cron_id}")
}

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("atomic write target missing parent")?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("tmp");
    let mut rand = [0u8; 6];
    let _ = getrandom::fill(&mut rand);
    let suffix: String = rand.iter().map(|b| format!("{b:02x}")).collect();
    let tmp = parent.join(format!(".{name}.{suffix}.tmp"));
    fs::write(&tmp, bytes).with_context(|| format!("write {}", tmp.display()))?;
    fs::rename(&tmp, path)
        .with_context(|| format!("rename {} -> {}", tmp.display(), path.display()))?;
    Ok(())
}
