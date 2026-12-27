use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};

use meerai_core::env::now_millis;

use crate::hub::{HubCostWindow, HubRepo, sql_conv_error};
use crate::hub_permissions::HubNetworkPolicy;

string_enum!(HubWorkspaceState {
    Active => "active",
    Stopped => "stopped",
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubDirPermission {
    Read,
    Edit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubWorkspaceDir {
    pub path: String,
    pub permission: HubDirPermission,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubWorkspace {
    pub id: String,
    pub name: String,
    pub path: String,
    pub state: HubWorkspaceState,
    pub orchestrator_provider: Option<String>,
    pub orchestrator_model: Option<String>,
    pub default_effort: Option<String>,
    pub default_temperature: Option<f32>,
    #[serde(default)]
    pub max_cost_usd: Option<f64>,
    #[serde(default)]
    pub cost_window: HubCostWindow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_policy: Option<HubNetworkPolicy>,
    #[serde(default)]
    pub dispatch_held: bool,
    #[serde(default = "default_auto_commit")]
    pub auto_commit: bool,
    pub dirs: Vec<HubWorkspaceDir>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

fn default_auto_commit() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewHubWorkspace {
    pub name: String,
    pub path: String,
    pub orchestrator_provider: Option<String>,
    pub orchestrator_model: Option<String>,
    pub default_effort: Option<String>,
    pub default_temperature: Option<f32>,
    pub max_cost_usd: Option<f64>,
    pub cost_window: HubCostWindow,
    pub network_policy: Option<HubNetworkPolicy>,
    pub dirs: Vec<HubWorkspaceDir>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HubWorkspacePatch {
    pub name: Option<String>,
    pub state: Option<HubWorkspaceState>,
    pub orchestrator_provider: Option<Option<String>>,
    pub orchestrator_model: Option<Option<String>>,
    pub default_effort: Option<Option<String>>,
    pub default_temperature: Option<Option<f32>>,
    pub max_cost_usd: Option<Option<f64>>,
    pub cost_window: Option<HubCostWindow>,
    pub network_policy: Option<Option<HubNetworkPolicy>>,
    pub dispatch_held: Option<bool>,
    pub auto_commit: Option<bool>,
    pub dirs: Option<Vec<HubWorkspaceDir>>,
}

impl HubRepo {
    pub fn create_workspace(&self, draft: &NewHubWorkspace) -> Result<HubWorkspace> {
        let name = normalize_nonempty(&draft.name, "workspace name")?;
        let path = normalize_path(&draft.path, "workspace path")?;
        let id = new_id()?;
        let now = now_millis();
        let ts = i64::try_from(now)?;
        let dirs = normalize_dirs(&draft.dirs)?;
        let network_policy_json = draft
            .network_policy
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;

        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_workspaces (
                    id, name, path, state,
                    orchestrator_provider, orchestrator_model,
                    default_effort, default_temperature,
                    max_cost_usd, cost_window, network_policy_json,
                    created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    id,
                    name,
                    path,
                    HubWorkspaceState::Active.as_str(),
                    draft.orchestrator_provider,
                    draft.orchestrator_model,
                    draft.default_effort,
                    draft.default_temperature,
                    draft.max_cost_usd,
                    draft.cost_window.as_str(),
                    network_policy_json,
                    ts,
                    ts,
                ],
            )
            .context("insert hub_workspaces row")?;
            for dir in &dirs {
                tx.execute(
                    "INSERT INTO hub_workspace_dirs (workspace_id, path, can_read, can_edit)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        id,
                        dir.path,
                        i64::from(matches!(
                            dir.permission,
                            HubDirPermission::Read | HubDirPermission::Edit
                        )),
                        i64::from(matches!(dir.permission, HubDirPermission::Edit)),
                    ],
                )
                .context("insert hub_workspace_dirs row")?;
            }
            Ok(())
        })?;

        self.get_workspace(&id)?
            .ok_or_else(|| anyhow::anyhow!("created workspace {id} vanished"))
    }

    pub fn get_workspace(&self, id: &str) -> Result<Option<HubWorkspace>> {
        self.store.read(|conn| {
            let mut workspace = conn
                .query_row(
                    &format!("SELECT {WORKSPACE_COLUMNS} FROM hub_workspaces WHERE id = ?1"),
                    [id],
                    workspace_row,
                )
                .optional_workspace()?;
            if let Some(workspace) = workspace.as_mut() {
                workspace.dirs = read_dirs(conn, &workspace.id)?;
            }
            Ok(workspace)
        })
    }

    pub fn get_workspace_by_path(&self, path: &str) -> Result<Option<HubWorkspace>> {
        let path = normalize_path(path, "workspace path")?;
        self.store.read(|conn| {
            let mut workspace = conn
                .query_row(
                    &format!("SELECT {WORKSPACE_COLUMNS} FROM hub_workspaces WHERE path = ?1"),
                    [path],
                    workspace_row,
                )
                .optional_workspace()?;
            if let Some(workspace) = workspace.as_mut() {
                workspace.dirs = read_dirs(conn, &workspace.id)?;
            }
            Ok(workspace)
        })
    }

    pub fn list_hub_workspaces(&self) -> Result<Vec<HubWorkspace>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {WORKSPACE_COLUMNS} FROM hub_workspaces ORDER BY created_at_ms ASC"
            ))?;
            let mut rows = stmt.query([])?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                let mut workspace = workspace_row(row)?;
                workspace.dirs = read_dirs(conn, &workspace.id)?;
                out.push(workspace);
            }
            Ok(out)
        })
    }

    pub fn update_workspace(
        &self,
        id: &str,
        patch: &HubWorkspacePatch,
    ) -> Result<Option<HubWorkspace>> {
        let Some(mut current) = self.get_workspace(id)? else {
            return Ok(None);
        };
        if let Some(name) = &patch.name {
            current.name = normalize_nonempty(name, "workspace name")?;
        }
        if let Some(state) = patch.state {
            current.state = state;
        }
        if let Some(provider) = &patch.orchestrator_provider {
            current.orchestrator_provider = provider.clone();
        }
        if let Some(model) = &patch.orchestrator_model {
            current.orchestrator_model = model.clone();
        }
        if let Some(effort) = &patch.default_effort {
            current.default_effort = effort.clone();
        }
        if let Some(temperature) = patch.default_temperature {
            current.default_temperature = temperature;
        }
        if let Some(max_cost_usd) = patch.max_cost_usd {
            current.max_cost_usd = max_cost_usd;
        }
        if let Some(cost_window) = patch.cost_window {
            current.cost_window = cost_window;
        }
        if let Some(network_policy) = &patch.network_policy {
            current.network_policy = network_policy.clone();
        }
        if let Some(dispatch_held) = patch.dispatch_held {
            current.dispatch_held = dispatch_held;
        }
        if let Some(auto_commit) = patch.auto_commit {
            current.auto_commit = auto_commit;
        }
        if let Some(dirs) = &patch.dirs {
            current.dirs = normalize_dirs(dirs)?;
        }
        current.updated_at_ms = now_millis();
        let ts = i64::try_from(current.updated_at_ms)?;
        let dirs = current.dirs.clone();
        let workspace_id = current.id.clone();
        let network_policy_json = current
            .network_policy
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;

        self.store.immediate(|tx| {
            let count = tx.execute(
                "UPDATE hub_workspaces SET
                    name = ?2, state = ?3, orchestrator_provider = ?4,
                    orchestrator_model = ?5, default_effort = ?6,
                    default_temperature = ?7, max_cost_usd = ?8,
                    cost_window = ?9, network_policy_json = ?10, dispatch_held = ?11,
                    auto_commit = ?12, updated_at_ms = ?13
                 WHERE id = ?1",
                params![
                    workspace_id,
                    current.name,
                    current.state.as_str(),
                    current.orchestrator_provider,
                    current.orchestrator_model,
                    current.default_effort,
                    current.default_temperature,
                    current.max_cost_usd,
                    current.cost_window.as_str(),
                    network_policy_json,
                    i64::from(current.dispatch_held),
                    i64::from(current.auto_commit),
                    ts,
                ],
            )?;
            anyhow::ensure!(count == 1, "workspace not found: {workspace_id}");
            if patch.dirs.is_some() {
                tx.execute(
                    "DELETE FROM hub_workspace_dirs WHERE workspace_id = ?1",
                    [&workspace_id],
                )?;
                for dir in &dirs {
                    tx.execute(
                        "INSERT INTO hub_workspace_dirs (workspace_id, path, can_read, can_edit)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![
                            workspace_id,
                            dir.path,
                            i64::from(matches!(
                                dir.permission,
                                HubDirPermission::Read | HubDirPermission::Edit
                            )),
                            i64::from(matches!(dir.permission, HubDirPermission::Edit)),
                        ],
                    )?;
                }
            }
            Ok(())
        })?;

        self.get_workspace(&workspace_id)
    }

    pub fn delete_workspace(&self, id: &str) -> Result<bool> {
        let deleted = self.store.immediate(|tx| {
            tx.execute(
                "DELETE FROM hub_workspace_dirs WHERE workspace_id = ?1",
                [id],
            )?;
            Ok(tx.execute("DELETE FROM hub_workspaces WHERE id = ?1", [id])? == 1)
        })?;
        Ok(deleted)
    }
}

const WORKSPACE_COLUMNS: &str = "id, name, path, state, orchestrator_provider, \
    orchestrator_model, default_effort, default_temperature, max_cost_usd, cost_window, \
    network_policy_json, dispatch_held, auto_commit, created_at_ms, updated_at_ms";

fn workspace_row(row: &Row<'_>) -> rusqlite::Result<HubWorkspace> {
    let state_raw: String = row.get(3)?;
    let window_raw: String = row.get(9)?;
    let network_raw: Option<String> = row.get(10)?;
    let network_policy = network_raw
        .map(|json| serde_json::from_str::<HubNetworkPolicy>(&json))
        .transpose()
        .map_err(|err| sql_conv_error(10, err.into()))?;
    Ok(HubWorkspace {
        id: row.get(0)?,
        name: row.get(1)?,
        path: row.get(2)?,
        state: HubWorkspaceState::parse(&state_raw)
            .map_err(|err| rusqlite::Error::InvalidParameterName(err.to_string()))?,
        orchestrator_provider: row.get(4)?,
        orchestrator_model: row.get(5)?,
        default_effort: row.get(6)?,
        default_temperature: row.get(7)?,
        max_cost_usd: row.get(8)?,
        cost_window: HubCostWindow::parse(&window_raw)
            .map_err(|err| rusqlite::Error::InvalidParameterName(err.to_string()))?,
        network_policy,
        dispatch_held: row.get::<_, i64>(11)? != 0,
        auto_commit: row.get::<_, i64>(12)? != 0,
        dirs: Vec::new(),
        created_at_ms: u64::try_from(row.get::<_, i64>(13)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(14)?).unwrap_or(0),
    })
}

fn read_dirs(conn: &rusqlite::Connection, workspace_id: &str) -> Result<Vec<HubWorkspaceDir>> {
    let mut stmt = conn.prepare(
        "SELECT path, can_edit FROM hub_workspace_dirs WHERE workspace_id = ?1 ORDER BY path ASC",
    )?;
    let rows = stmt.query_map([workspace_id], |row| {
        let can_edit: i64 = row.get(1)?;
        Ok(HubWorkspaceDir {
            path: row.get(0)?,
            permission: if can_edit != 0 {
                HubDirPermission::Edit
            } else {
                HubDirPermission::Read
            },
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn normalize_dirs(dirs: &[HubWorkspaceDir]) -> Result<Vec<HubWorkspaceDir>> {
    let mut out = Vec::new();
    for dir in dirs {
        let path = normalize_path(&dir.path, "workspace dir")?;
        if out
            .iter()
            .any(|existing: &HubWorkspaceDir| existing.path == path)
        {
            bail!("duplicate workspace dir: {path}");
        }
        out.push(HubWorkspaceDir {
            path,
            permission: dir.permission,
        });
    }
    Ok(out)
}

fn normalize_nonempty(value: &str, what: &str) -> Result<String> {
    let trimmed = value.trim();
    anyhow::ensure!(!trimmed.is_empty(), "{what} must not be empty");
    Ok(trimmed.to_string())
}

fn normalize_path(value: &str, what: &str) -> Result<String> {
    let trimmed = value.trim();
    anyhow::ensure!(!trimmed.is_empty(), "{what} must not be empty");
    let path = PathBuf::from(trimmed);
    anyhow::ensure!(
        path.is_absolute(),
        "{what} must be an absolute path: {trimmed}"
    );
    Ok(trimmed.trim_end_matches('/').to_string())
}

fn new_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("could not generate workspace id"))?;
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("ws_");
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}

trait OptionalWorkspace<T> {
    fn optional_workspace(self) -> Result<Option<T>>;
}

impl<T> OptionalWorkspace<T> for rusqlite::Result<T> {
    fn optional_workspace(self) -> Result<Option<T>> {
        match self {
            Ok(value) => Ok(Some(value)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(err) => Err(err.into()),
        }
    }
}
