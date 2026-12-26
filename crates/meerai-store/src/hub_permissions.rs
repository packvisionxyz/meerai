use anyhow::{Context, Result, bail, ensure};
use meerai_core::env::now_millis;
use meerai_core::network::{NetworkAccessMode, NetworkPolicy};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::HubRepo;
use crate::hub::{new_id, normalize_nonempty, normalize_workspace, sql_conv_error};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubPermissionLevel {
    Deny,
    Ask,
    Allow,
}

impl HubPermissionLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deny => "deny",
            Self::Ask => "ask",
            Self::Allow => "allow",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "deny" => Ok(Self::Deny),
            "ask" => Ok(Self::Ask),
            "allow" => Ok(Self::Allow),
            other => bail!("invalid HubPermissionLevel: {other}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubDirAccess {
    None,
    Read,
    ReadWrite,
}

impl HubDirAccess {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Read => "read",
            Self::ReadWrite => "read_write",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "none" | "deny" => Ok(Self::None),
            "read" => Ok(Self::Read),
            "read_write" | "write" | "edit" => Ok(Self::ReadWrite),
            other => bail!("invalid HubDirAccess: {other}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubMcpGrant {
    pub server: String,
    pub permission: HubPermissionLevel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubDirGrant {
    pub path: String,
    pub permission: HubDirAccess,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubSubagentGrant {
    pub agent_type: String,
    pub permission: HubPermissionLevel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubToolGrant {
    pub tool: String,
    pub permission: HubPermissionLevel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubEnvGrant {
    pub name: String,
    pub permission: HubPermissionLevel,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubNetworkPolicy {
    #[serde(default)]
    pub mode: NetworkAccessMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowlist: Vec<String>,
}

impl HubNetworkPolicy {
    pub fn deny() -> Self {
        Self {
            mode: NetworkAccessMode::Deny,
            allowlist: Vec::new(),
        }
    }

    pub fn allow_all() -> Self {
        Self {
            mode: NetworkAccessMode::AllowAll,
            allowlist: Vec::new(),
        }
    }

    pub fn allowlist(allowlist: Vec<String>) -> Self {
        Self {
            mode: NetworkAccessMode::Allowlist,
            allowlist,
        }
    }

    pub fn default_trusted() -> Self {
        Self::allowlist(meerai_core::network::default_trusted_network_allowlist())
    }

    pub fn to_network_policy(&self) -> NetworkPolicy {
        NetworkPolicy::from_mode_and_allowlist(self.mode, &self.allowlist)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubAgentCapabilities {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<HubMcpGrant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub working_dirs: Vec<HubDirGrant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subagents: Vec<HubSubagentGrant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<HubToolGrant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_vars: Vec<HubEnvGrant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<HubNetworkPolicy>,
}

impl HubAgentCapabilities {
    pub fn is_empty(&self) -> bool {
        self.mcp_servers.is_empty()
            && self.working_dirs.is_empty()
            && self.subagents.is_empty()
            && self.tools.is_empty()
            && self.env_vars.is_empty()
            && self.network.is_none()
    }
}

string_enum!(HubPermissionRequestKind {
    Mcp => "mcp",
    WorkingDir => "working_dir",
    Subagent => "subagent",
    Tool => "tool",
    Network => "network",
    Binary => "binary",
});

string_enum!(HubPermissionRequestStatus {
    PendingOrchestrator => "pending_orchestrator",
    Escalated => "escalated",
    Approved => "approved",
    Denied => "denied",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubPermissionRequest {
    pub id: String,
    pub workspace: String,
    pub worker_id: String,
    pub worker_name: String,
    pub session_id: Option<String>,
    pub kind: HubPermissionRequestKind,
    pub target: String,
    pub requested_level: String,
    pub reason: String,
    pub status: HubPermissionRequestStatus,
    pub decision_note: Option<String>,
    pub decided_by: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubPermissionRequest {
    pub workspace: String,
    pub worker_id: String,
    pub worker_name: String,
    pub session_id: Option<String>,
    pub kind: HubPermissionRequestKind,
    pub target: String,
    pub requested_level: String,
    pub reason: String,
    pub status: HubPermissionRequestStatus,
}

const PERM_REQ_COLUMNS: &str = "id, workspace, worker_id, worker_name, session_id, kind, target, \
    requested_level, reason, status, decision_note, decided_by, created_at_ms, updated_at_ms";

impl HubRepo {
    pub fn create_permission_request(
        &self,
        draft: &NewHubPermissionRequest,
    ) -> Result<HubPermissionRequest> {
        let workspace = normalize_workspace(&draft.workspace)?;
        let worker_id = normalize_nonempty(&draft.worker_id, "worker id")?;
        let worker_name = normalize_nonempty(&draft.worker_name, "worker name")?;
        let target = normalize_nonempty(&draft.target, "permission target")?;
        let requested_level = normalize_nonempty(&draft.requested_level, "requested level")?;
        let reason = normalize_nonempty(&draft.reason, "permission reason")?;
        let id = new_id()?;
        let now = now_millis();
        let ts = i64::try_from(now)?;

        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_permission_requests (
                    id, workspace, worker_id, worker_name, session_id, kind, target,
                    requested_level, reason, status, decision_note, decided_by,
                    created_at_ms, updated_at_ms
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, NULL, NULL,
                    ?11, ?12
                 )",
                params![
                    id,
                    workspace,
                    worker_id,
                    worker_name,
                    draft.session_id,
                    draft.kind.as_str(),
                    target,
                    requested_level,
                    reason,
                    draft.status.as_str(),
                    ts,
                    ts,
                ],
            )
            .context("insert hub_permission_requests row")?;
            Ok(())
        })?;

        self.get_permission_request(&id)?
            .ok_or_else(|| anyhow::anyhow!("created permission request {id} vanished"))
    }

    pub fn get_permission_request(&self, id: &str) -> Result<Option<HubPermissionRequest>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!("SELECT {PERM_REQ_COLUMNS} FROM hub_permission_requests WHERE id = ?1"),
                [id],
                perm_req_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_permission_requests(
        &self,
        workspace: Option<&str>,
        status: Option<HubPermissionRequestStatus>,
    ) -> Result<Vec<HubPermissionRequest>> {
        let workspace = workspace.map(normalize_workspace).transpose()?;
        self.store.read(|conn| {
            let (sql, params_vec): (String, Vec<String>) = match (&workspace, status) {
                (Some(ws), Some(st)) => (
                    format!(
                        "SELECT {PERM_REQ_COLUMNS} FROM hub_permission_requests
                         WHERE workspace = ?1 AND status = ?2
                         ORDER BY created_at_ms DESC"
                    ),
                    vec![ws.clone(), st.as_str().to_string()],
                ),
                (Some(ws), None) => (
                    format!(
                        "SELECT {PERM_REQ_COLUMNS} FROM hub_permission_requests
                         WHERE workspace = ?1
                         ORDER BY created_at_ms DESC"
                    ),
                    vec![ws.clone()],
                ),
                (None, Some(st)) => (
                    format!(
                        "SELECT {PERM_REQ_COLUMNS} FROM hub_permission_requests
                         WHERE status = ?1
                         ORDER BY created_at_ms DESC"
                    ),
                    vec![st.as_str().to_string()],
                ),
                (None, None) => (
                    format!(
                        "SELECT {PERM_REQ_COLUMNS} FROM hub_permission_requests
                         ORDER BY created_at_ms DESC"
                    ),
                    Vec::new(),
                ),
            };
            let mut stmt = conn.prepare(&sql)?;
            let mut out = Vec::new();
            let rows = match params_vec.len() {
                0 => stmt.query_map([], perm_req_row)?,
                1 => stmt.query_map([&params_vec[0]], perm_req_row)?,
                _ => stmt.query_map([&params_vec[0], &params_vec[1]], perm_req_row)?,
            };
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn update_permission_request(
        &self,
        id: &str,
        status: HubPermissionRequestStatus,
        decision_note: Option<&str>,
        decided_by: Option<&str>,
    ) -> Result<Option<HubPermissionRequest>> {
        ensure!(!id.trim().is_empty(), "permission request id is empty");
        let now = i64::try_from(now_millis())?;
        let changed = self.store.immediate(|tx| {
            let n = tx
                .execute(
                    "UPDATE hub_permission_requests
                     SET status = ?2, decision_note = ?3, decided_by = ?4, updated_at_ms = ?5
                     WHERE id = ?1",
                    params![id, status.as_str(), decision_note, decided_by, now],
                )
                .context("update hub_permission_requests row")?;
            Ok(n)
        })?;
        if changed == 0 {
            return Ok(None);
        }
        self.get_permission_request(id)
    }
}

fn perm_req_row(row: &Row<'_>) -> rusqlite::Result<HubPermissionRequest> {
    let kind_raw: String = row.get(5)?;
    let status_raw: String = row.get(9)?;
    Ok(HubPermissionRequest {
        id: row.get(0)?,
        workspace: row.get(1)?,
        worker_id: row.get(2)?,
        worker_name: row.get(3)?,
        session_id: row.get(4)?,
        kind: HubPermissionRequestKind::parse(&kind_raw).map_err(|err| sql_conv_error(5, err))?,
        target: row.get(6)?,
        requested_level: row.get(7)?,
        reason: row.get(8)?,
        status: HubPermissionRequestStatus::parse(&status_raw)
            .map_err(|err| sql_conv_error(9, err))?,
        decision_note: row.get(10)?,
        decided_by: row.get(11)?,
        created_at_ms: u64::try_from(row.get::<_, i64>(12)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(13)?).unwrap_or(0),
    })
}
