use anyhow::{Context, Result, bail, ensure};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::hub::{HubRepo, new_id, normalize_nonempty, normalize_workspace, sql_conv_error};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubEnvEntry {
    pub workspace: String,
    pub key: String,
    pub description: String,
    pub is_secret: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubEnvEntry {
    pub workspace: String,
    pub key: String,
    pub description: String,
    pub is_secret: bool,
}

string_enum!(HubEnvRequestKind {
    RequestAccess => "request_access",
    ProvideValue => "provide_value",
    ProvideAndGrant => "provide_and_grant",
});

string_enum!(HubEnvRequestStatus {
    PendingOrchestrator => "pending_orchestrator",
    PendingUser => "pending_user",
    Escalated => "escalated",
    Approved => "approved",
    Denied => "denied",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubEnvRequest {
    pub id: String,
    pub workspace: String,
    pub worker_id: String,
    pub worker_name: String,
    pub session_id: Option<String>,
    pub key: String,
    pub description: String,
    pub is_secret: bool,
    pub kind: HubEnvRequestKind,
    pub reason: String,
    pub status: HubEnvRequestStatus,
    pub target_agent_id: Option<String>,
    pub decision_note: Option<String>,
    pub decided_by: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubEnvRequest {
    pub workspace: String,
    pub worker_id: String,
    pub worker_name: String,
    pub session_id: Option<String>,
    pub key: String,
    pub description: String,
    pub is_secret: bool,
    pub kind: HubEnvRequestKind,
    pub reason: String,
    pub status: HubEnvRequestStatus,
    pub target_agent_id: Option<String>,
}

const ENV_ENTRY_COLUMNS: &str =
    "workspace, key, description, is_secret, created_at_ms, updated_at_ms";
const ENV_REQ_COLUMNS: &str = "id, workspace, worker_id, worker_name, session_id, key, \
    description, is_secret, kind, reason, status, target_agent_id, decision_note, decided_by, \
    created_at_ms, updated_at_ms";

impl HubRepo {
    pub fn upsert_env_entry(&self, draft: &NewHubEnvEntry) -> Result<HubEnvEntry> {
        let workspace = normalize_workspace(&draft.workspace)?;
        let key = normalize_nonempty(&draft.key, "env key")?;
        let now = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_env_entries (
                    workspace, key, description, is_secret, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(workspace, key) DO UPDATE SET
                    description = CASE WHEN excluded.description = '' THEN hub_env_entries.description ELSE excluded.description END,
                    is_secret = excluded.is_secret,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    workspace,
                    key,
                    draft.description.trim(),
                    i64::from(draft.is_secret),
                    now,
                    now,
                ],
            )
            .context("upsert hub_env_entries row")?;
            Ok(())
        })?;
        self.get_env_entry(&workspace, &key)?
            .ok_or_else(|| anyhow::anyhow!("upserted env entry '{key}' vanished"))
    }

    pub fn get_env_entry(&self, workspace: &str, key: &str) -> Result<Option<HubEnvEntry>> {
        let workspace = normalize_workspace(workspace)?;
        let key = normalize_nonempty(key, "env key")?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {ENV_ENTRY_COLUMNS} FROM hub_env_entries
                     WHERE workspace = ?1 AND key = ?2"
                ),
                params![workspace, key],
                env_entry_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_env_entries(&self, workspace: &str) -> Result<Vec<HubEnvEntry>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {ENV_ENTRY_COLUMNS} FROM hub_env_entries
                 WHERE workspace = ?1 ORDER BY key ASC"
            ))?;
            let rows = stmt.query_map([&workspace], env_entry_row)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn delete_env_entry(&self, workspace: &str, key: &str) -> Result<bool> {
        let workspace = normalize_workspace(workspace)?;
        let key = normalize_nonempty(key, "env key")?;
        self.store.immediate(|tx| {
            let removed = tx.execute(
                "DELETE FROM hub_env_entries WHERE workspace = ?1 AND key = ?2",
                params![workspace, key],
            )?;
            Ok(removed > 0)
        })
    }

    pub fn create_env_request(&self, draft: &NewHubEnvRequest) -> Result<HubEnvRequest> {
        let workspace = normalize_workspace(&draft.workspace)?;
        let worker_id = normalize_nonempty(&draft.worker_id, "worker id")?;
        let worker_name = normalize_nonempty(&draft.worker_name, "worker name")?;
        let key = normalize_nonempty(&draft.key, "env key")?;
        let id = new_id()?;
        let now = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_env_requests (
                    id, workspace, worker_id, worker_name, session_id, key, description,
                    is_secret, kind, reason, status, target_agent_id, decision_note,
                    decided_by, created_at_ms, updated_at_ms
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12, NULL,
                    NULL, ?13, ?14
                 )",
                params![
                    id,
                    workspace,
                    worker_id,
                    worker_name,
                    draft.session_id,
                    key,
                    draft.description.trim(),
                    i64::from(draft.is_secret),
                    draft.kind.as_str(),
                    draft.reason.trim(),
                    draft.status.as_str(),
                    draft.target_agent_id,
                    now,
                    now,
                ],
            )
            .context("insert hub_env_requests row")?;
            Ok(())
        })?;
        self.get_env_request(&id)?
            .ok_or_else(|| anyhow::anyhow!("created env request {id} vanished"))
    }

    pub fn get_env_request(&self, id: &str) -> Result<Option<HubEnvRequest>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!("SELECT {ENV_REQ_COLUMNS} FROM hub_env_requests WHERE id = ?1"),
                [id],
                env_req_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_env_requests(
        &self,
        workspace: Option<&str>,
        status: Option<HubEnvRequestStatus>,
    ) -> Result<Vec<HubEnvRequest>> {
        let workspace = workspace.map(normalize_workspace).transpose()?;
        self.store.read(|conn| {
            let (sql, params_vec): (String, Vec<String>) = match (&workspace, status) {
                (Some(ws), Some(st)) => (
                    format!(
                        "SELECT {ENV_REQ_COLUMNS} FROM hub_env_requests
                         WHERE workspace = ?1 AND status = ?2
                         ORDER BY created_at_ms DESC"
                    ),
                    vec![ws.clone(), st.as_str().to_string()],
                ),
                (Some(ws), None) => (
                    format!(
                        "SELECT {ENV_REQ_COLUMNS} FROM hub_env_requests
                         WHERE workspace = ?1
                         ORDER BY created_at_ms DESC"
                    ),
                    vec![ws.clone()],
                ),
                (None, Some(st)) => (
                    format!(
                        "SELECT {ENV_REQ_COLUMNS} FROM hub_env_requests
                         WHERE status = ?1
                         ORDER BY created_at_ms DESC"
                    ),
                    vec![st.as_str().to_string()],
                ),
                (None, None) => (
                    format!(
                        "SELECT {ENV_REQ_COLUMNS} FROM hub_env_requests
                         ORDER BY created_at_ms DESC"
                    ),
                    Vec::new(),
                ),
            };
            let mut stmt = conn.prepare(&sql)?;
            let mut out = Vec::new();
            let rows = match params_vec.len() {
                0 => stmt.query_map([], env_req_row)?,
                1 => stmt.query_map([&params_vec[0]], env_req_row)?,
                _ => stmt.query_map([&params_vec[0], &params_vec[1]], env_req_row)?,
            };
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn update_env_request(
        &self,
        id: &str,
        status: HubEnvRequestStatus,
        is_secret: Option<bool>,
        decision_note: Option<&str>,
        decided_by: Option<&str>,
    ) -> Result<Option<HubEnvRequest>> {
        ensure!(!id.trim().is_empty(), "env request id is empty");
        let now = i64::try_from(now_millis())?;
        let changed = self.store.immediate(|tx| {
            let n = match is_secret {
                Some(secret) => tx.execute(
                    "UPDATE hub_env_requests
                     SET status = ?2, is_secret = ?3, decision_note = ?4, decided_by = ?5, updated_at_ms = ?6
                     WHERE id = ?1",
                    params![
                        id,
                        status.as_str(),
                        i64::from(secret),
                        decision_note,
                        decided_by,
                        now
                    ],
                )?,
                None => tx.execute(
                    "UPDATE hub_env_requests
                     SET status = ?2, decision_note = ?3, decided_by = ?4, updated_at_ms = ?5
                     WHERE id = ?1",
                    params![id, status.as_str(), decision_note, decided_by, now],
                )?,
            };
            Ok(n)
        })?;
        if changed == 0 {
            return Ok(None);
        }
        self.get_env_request(id)
    }
}

fn env_entry_row(row: &Row<'_>) -> rusqlite::Result<HubEnvEntry> {
    Ok(HubEnvEntry {
        workspace: row.get(0)?,
        key: row.get(1)?,
        description: row.get(2)?,
        is_secret: row.get::<_, i64>(3)? != 0,
        created_at_ms: u64::try_from(row.get::<_, i64>(4)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(5)?).unwrap_or(0),
    })
}

fn env_req_row(row: &Row<'_>) -> rusqlite::Result<HubEnvRequest> {
    let kind_raw: String = row.get(8)?;
    let status_raw: String = row.get(10)?;
    Ok(HubEnvRequest {
        id: row.get(0)?,
        workspace: row.get(1)?,
        worker_id: row.get(2)?,
        worker_name: row.get(3)?,
        session_id: row.get(4)?,
        key: row.get(5)?,
        description: row.get(6)?,
        is_secret: row.get::<_, i64>(7)? != 0,
        kind: HubEnvRequestKind::parse(&kind_raw).map_err(|err| sql_conv_error(8, err))?,
        reason: row.get(9)?,
        status: HubEnvRequestStatus::parse(&status_raw).map_err(|err| sql_conv_error(10, err))?,
        target_agent_id: row.get(11)?,
        decision_note: row.get(12)?,
        decided_by: row.get(13)?,
        created_at_ms: u64::try_from(row.get::<_, i64>(14)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(15)?).unwrap_or(0),
    })
}
