use anyhow::{Result, bail};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::hub::{HubRepo, new_id, normalize_nonempty, normalize_workspace, sql_conv_error};

string_enum!(HubConnectorItemKind {
    Approval => "approval",
    PermissionRequest => "permission_request",
    Question => "question",
    OrchestratorRun => "orchestrator_run",
});

string_enum!(HubConnectorItemStatus {
    Pending => "pending",
    Resolved => "resolved",
    Expired => "expired",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubConnectorState {
    pub workspace: String,
    pub connector_id: String,
    pub cursor: String,
    pub config: std::collections::BTreeMap<String, String>,
    pub connected: bool,
    pub last_error: Option<String>,
    pub last_poll_at_ms: Option<u64>,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubConnectorItem {
    pub short_id: String,
    pub workspace: String,
    pub connector_id: String,
    pub kind: HubConnectorItemKind,
    pub session_id: Option<String>,
    pub request_id: Option<String>,
    pub permission_request_id: Option<String>,
    pub external_chat: String,
    pub external_message_id: Option<String>,
    pub status: HubConnectorItemStatus,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubConnectorItem {
    pub short_id: Option<String>,
    pub workspace: String,
    pub connector_id: String,
    pub kind: HubConnectorItemKind,
    pub session_id: Option<String>,
    pub request_id: Option<String>,
    pub permission_request_id: Option<String>,
    pub external_chat: String,
    pub external_message_id: Option<String>,
}

const CONNECTOR_ITEM_COLUMNS: &str = "short_id, workspace, connector_id, kind, session_id, \
    request_id, permission_request_id, external_chat, external_message_id, status, \
    created_at_ms, updated_at_ms";

fn connector_item_row(row: &Row<'_>) -> rusqlite::Result<HubConnectorItem> {
    let kind_raw: String = row.get(3)?;
    let status_raw: String = row.get(9)?;
    Ok(HubConnectorItem {
        short_id: row.get(0)?,
        workspace: row.get(1)?,
        connector_id: row.get(2)?,
        kind: HubConnectorItemKind::parse(&kind_raw).map_err(|err| sql_conv_error(3, err))?,
        session_id: row.get(4)?,
        request_id: row.get(5)?,
        permission_request_id: row.get(6)?,
        external_chat: row.get(7)?,
        external_message_id: row.get(8)?,
        status: HubConnectorItemStatus::parse(&status_raw).map_err(|err| sql_conv_error(9, err))?,
        created_at_ms: u64::try_from(row.get::<_, i64>(10)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(11)?).unwrap_or(0),
    })
}

fn short_connector_id() -> Result<String> {
    let id = new_id()?;
    Ok(id.chars().take(12).collect())
}

impl HubRepo {
    pub fn connector_state(
        &self,
        workspace: &str,
        connector_id: &str,
    ) -> Result<Option<HubConnectorState>> {
        let workspace = normalize_workspace(workspace)?;
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        self.store.read(|conn| {
            conn.query_row(
                "SELECT workspace, connector_id, cursor, config_json, connected, last_error,
                        last_poll_at_ms, updated_at_ms
                 FROM hub_connector_state WHERE workspace = ?1 AND connector_id = ?2",
                params![workspace, connector_id],
                |row| {
                    let config_json: String = row.get(3)?;
                    Ok(HubConnectorState {
                        workspace: row.get(0)?,
                        connector_id: row.get(1)?,
                        cursor: row.get(2)?,
                        config: serde_json::from_str(&config_json).unwrap_or_default(),
                        connected: row.get::<_, i64>(4)? != 0,
                        last_error: row.get(5)?,
                        last_poll_at_ms: row
                            .get::<_, Option<i64>>(6)?
                            .and_then(|v| u64::try_from(v).ok()),
                        updated_at_ms: u64::try_from(row.get::<_, i64>(7)?).unwrap_or(0),
                    })
                },
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn merge_connector_config(
        &self,
        workspace: &str,
        connector_id: &str,
        patch: &std::collections::BTreeMap<String, String>,
    ) -> Result<std::collections::BTreeMap<String, String>> {
        let workspace = normalize_workspace(workspace)?;
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            let existing: Option<String> = tx
                .query_row(
                    "SELECT config_json FROM hub_connector_state
                     WHERE workspace = ?1 AND connector_id = ?2",
                    params![workspace, connector_id],
                    |row| row.get(0),
                )
                .optional()?;
            let mut merged: std::collections::BTreeMap<String, String> = existing
                .as_deref()
                .and_then(|raw| serde_json::from_str(raw).ok())
                .unwrap_or_default();
            for (k, v) in patch {
                merged.insert(k.clone(), v.clone());
            }
            let json = serde_json::to_string(&merged)?;
            tx.execute(
                "INSERT INTO hub_connector_state (workspace, connector_id, config_json, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(workspace, connector_id) DO UPDATE SET
                    config_json = excluded.config_json,
                    updated_at_ms = excluded.updated_at_ms",
                params![workspace, connector_id, json, ts],
            )?;
            Ok(merged)
        })
    }

    pub fn set_connector_config(
        &self,
        workspace: &str,
        connector_id: &str,
        config: &std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        let workspace = normalize_workspace(workspace)?;
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        let json = serde_json::to_string(config)?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_connector_state (workspace, connector_id, config_json, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(workspace, connector_id) DO UPDATE SET
                    config_json = excluded.config_json,
                    updated_at_ms = excluded.updated_at_ms",
                params![workspace, connector_id, json, ts],
            )?;
            Ok(())
        })
    }

    pub fn set_connector_cursor(
        &self,
        workspace: &str,
        connector_id: &str,
        cursor: &str,
    ) -> Result<()> {
        let workspace = normalize_workspace(workspace)?;
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_connector_state (workspace, connector_id, cursor, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(workspace, connector_id) DO UPDATE SET
                    cursor = excluded.cursor,
                    updated_at_ms = excluded.updated_at_ms",
                params![workspace, connector_id, cursor, ts],
            )?;
            Ok(())
        })
    }

    pub fn reset_connector_cursor(&self, workspace: &str, connector_id: &str) -> Result<()> {
        self.set_connector_cursor(workspace, connector_id, "")
    }

    pub fn set_connector_status(
        &self,
        workspace: &str,
        connector_id: &str,
        connected: bool,
        last_error: Option<&str>,
    ) -> Result<()> {
        let workspace = normalize_workspace(workspace)?;
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_connector_state (
                    workspace, connector_id, connected, last_error, last_poll_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                 ON CONFLICT(workspace, connector_id) DO UPDATE SET
                    connected = excluded.connected,
                    last_error = excluded.last_error,
                    last_poll_at_ms = excluded.last_poll_at_ms,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    workspace,
                    connector_id,
                    i64::from(connected),
                    last_error,
                    ts
                ],
            )?;
            Ok(())
        })
    }

    pub fn clear_connector_state(&self, workspace: &str, connector_id: &str) -> Result<bool> {
        let workspace = normalize_workspace(workspace)?;
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        self.store.immediate(|tx| {
            let deleted = tx.execute(
                "DELETE FROM hub_connector_state WHERE workspace = ?1 AND connector_id = ?2",
                params![workspace, connector_id],
            )?;
            Ok(deleted > 0)
        })
    }

    pub fn create_connector_item(&self, draft: &NewHubConnectorItem) -> Result<HubConnectorItem> {
        let workspace = normalize_workspace(&draft.workspace)?;
        let connector_id = normalize_nonempty(&draft.connector_id, "connector id")?;
        let ts_u64 = now_millis();
        let ts = i64::try_from(ts_u64)?;
        let explicit_id = draft
            .short_id
            .as_deref()
            .map(|id| normalize_nonempty(id, "connector short_id"))
            .transpose()?;
        let attempts = if explicit_id.is_some() { 1 } else { 5 };
        for attempt in 0..attempts {
            let short_id = match &explicit_id {
                Some(id) => id.clone(),
                None => short_connector_id()?,
            };
            let res = self.store.immediate(|tx| {
                tx.execute(
                    "INSERT INTO hub_connector_items (
                        short_id, workspace, connector_id, kind, session_id, request_id,
                        permission_request_id, external_chat, external_message_id, status,
                        created_at_ms, updated_at_ms
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?10)",
                    params![
                        short_id,
                        workspace,
                        connector_id,
                        draft.kind.as_str(),
                        draft.session_id,
                        draft.request_id,
                        draft.permission_request_id,
                        draft.external_chat,
                        draft.external_message_id,
                        ts,
                    ],
                )?;
                Ok(())
            });
            match res {
                Ok(()) => {
                    return Ok(HubConnectorItem {
                        short_id,
                        workspace,
                        connector_id,
                        kind: draft.kind,
                        session_id: draft.session_id.clone(),
                        request_id: draft.request_id.clone(),
                        permission_request_id: draft.permission_request_id.clone(),
                        external_chat: draft.external_chat.clone(),
                        external_message_id: draft.external_message_id.clone(),
                        status: HubConnectorItemStatus::Pending,
                        created_at_ms: ts_u64,
                        updated_at_ms: ts_u64,
                    });
                }
                Err(err)
                    if explicit_id.is_none()
                        && attempt + 1 < attempts
                        && matches!(
                            err.downcast_ref::<rusqlite::Error>(),
                            Some(rusqlite::Error::SqliteFailure(sql_err, _))
                                if sql_err.code == rusqlite::ErrorCode::ConstraintViolation
                        ) =>
                {
                    continue;
                }
                Err(err) => return Err(err),
            }
        }
        bail!("failed to allocate unique connector short_id")
    }

    pub fn update_connector_item_message_id(
        &self,
        short_id: &str,
        external_message_id: &str,
    ) -> Result<()> {
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_connector_items SET external_message_id = ?2, updated_at_ms = ?3
                 WHERE short_id = ?1",
                params![short_id, external_message_id, ts],
            )?;
            Ok(())
        })
    }

    pub fn update_connector_item_delivery(
        &self,
        short_id: &str,
        external_chat: Option<&str>,
        external_message_id: Option<&str>,
    ) -> Result<()> {
        let chat = external_chat
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let msg = external_message_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if chat.is_none() && msg.is_none() {
            return Ok(());
        }
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_connector_items
                 SET external_chat = COALESCE(?2, external_chat),
                     external_message_id = COALESCE(?3, external_message_id),
                     updated_at_ms = ?4
                 WHERE short_id = ?1",
                params![short_id, chat, msg, ts],
            )?;
            Ok(())
        })
    }

    pub fn list_pending_connector_items_by_run(
        &self,
        run_id: &str,
    ) -> Result<Vec<HubConnectorItem>> {
        let run_id = normalize_nonempty(run_id, "run id")?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {CONNECTOR_ITEM_COLUMNS} FROM hub_connector_items
                 WHERE kind = 'orchestrator_run' AND request_id = ?1 AND status = 'pending'
                 ORDER BY created_at_ms ASC"
            ))?;
            let rows = stmt.query_map([run_id], connector_item_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn list_pending_connector_items_for_workspace_request(
        &self,
        workspace: &str,
        kind: HubConnectorItemKind,
        session_id: &str,
        request_id: &str,
    ) -> Result<Vec<HubConnectorItem>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {CONNECTOR_ITEM_COLUMNS} FROM hub_connector_items
                 WHERE workspace = ?1 AND kind = ?2 AND session_id = ?3 AND request_id = ?4
                   AND status = 'pending'
                 ORDER BY created_at_ms ASC"
            ))?;
            let rows = stmt.query_map(
                params![workspace, kind.as_str(), session_id, request_id],
                connector_item_row,
            )?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn list_pending_connector_items_for_workspace_permission(
        &self,
        workspace: &str,
        permission_request_id: &str,
    ) -> Result<Vec<HubConnectorItem>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {CONNECTOR_ITEM_COLUMNS} FROM hub_connector_items
                 WHERE workspace = ?1 AND kind = 'permission_request'
                   AND permission_request_id = ?2 AND status = 'pending'
                 ORDER BY created_at_ms ASC"
            ))?;
            let rows = stmt.query_map(
                params![workspace, permission_request_id],
                connector_item_row,
            )?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn get_connector_item(&self, short_id: &str) -> Result<Option<HubConnectorItem>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {CONNECTOR_ITEM_COLUMNS} FROM hub_connector_items WHERE short_id = ?1"
                ),
                [short_id],
                connector_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_connector_item_by_message(
        &self,
        workspace: &str,
        connector_id: &str,
        external_chat: &str,
        external_message_id: &str,
    ) -> Result<Option<HubConnectorItem>> {
        let workspace = normalize_workspace(workspace)?;
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {CONNECTOR_ITEM_COLUMNS} FROM hub_connector_items
                     WHERE workspace = ?1 AND connector_id = ?2 AND external_chat = ?3
                       AND external_message_id = ?4
                     ORDER BY created_at_ms DESC LIMIT 1"
                ),
                params![workspace, connector_id, external_chat, external_message_id],
                connector_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_pending_connector_item_by_request(
        &self,
        workspace: &str,
        connector_id: &str,
        kind: HubConnectorItemKind,
        session_id: &str,
        request_id: &str,
    ) -> Result<Option<HubConnectorItem>> {
        let workspace = normalize_workspace(workspace)?;
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {CONNECTOR_ITEM_COLUMNS} FROM hub_connector_items
                     WHERE workspace = ?1 AND connector_id = ?2 AND kind = ?3
                       AND session_id = ?4 AND request_id = ?5 AND status = 'pending'
                     ORDER BY created_at_ms DESC LIMIT 1"
                ),
                params![
                    workspace,
                    connector_id,
                    kind.as_str(),
                    session_id,
                    request_id
                ],
                connector_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_pending_connector_item_by_permission(
        &self,
        connector_id: &str,
        permission_request_id: &str,
    ) -> Result<Option<HubConnectorItem>> {
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {CONNECTOR_ITEM_COLUMNS} FROM hub_connector_items
                     WHERE connector_id = ?1 AND kind = 'permission_request'
                       AND permission_request_id = ?2 AND status = 'pending'
                     ORDER BY created_at_ms DESC LIMIT 1"
                ),
                params![connector_id, permission_request_id],
                connector_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_pending_connector_item_by_run(
        &self,
        connector_id: &str,
        run_id: &str,
    ) -> Result<Option<HubConnectorItem>> {
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {CONNECTOR_ITEM_COLUMNS} FROM hub_connector_items
                     WHERE connector_id = ?1 AND kind = 'orchestrator_run'
                       AND request_id = ?2 AND status = 'pending'
                     ORDER BY created_at_ms DESC LIMIT 1"
                ),
                params![connector_id, run_id],
                connector_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn resolve_connector_item(
        &self,
        short_id: &str,
        status: HubConnectorItemStatus,
    ) -> Result<bool> {
        if status == HubConnectorItemStatus::Pending {
            bail!("cannot resolve connector item to pending");
        }
        let ts = i64::try_from(now_millis())?;
        let updated = self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_connector_items SET status = ?2, updated_at_ms = ?3
                 WHERE short_id = ?1 AND status = 'pending'",
                params![short_id, status.as_str(), ts],
            )
            .map_err(Into::into)
        })?;
        Ok(updated > 0)
    }

    pub fn delete_connector_item(&self, short_id: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let deleted = tx.execute(
                "DELETE FROM hub_connector_items WHERE short_id = ?1",
                [short_id],
            )?;
            Ok(deleted > 0)
        })
    }

    pub fn has_connector_item_for_run(&self, connector_id: &str, run_id: &str) -> Result<bool> {
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        self.store.read(|conn| {
            let found: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM hub_connector_items
                     WHERE connector_id = ?1 AND kind = 'orchestrator_run' AND request_id = ?2
                     LIMIT 1",
                    params![connector_id, run_id],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(found.is_some())
        })
    }

    pub fn resolve_pending_connector_items_by_request(
        &self,
        connector_id: &str,
        kind: HubConnectorItemKind,
        session_id: &str,
        request_id: &str,
        status: HubConnectorItemStatus,
    ) -> Result<usize> {
        if status == HubConnectorItemStatus::Pending {
            bail!("cannot resolve connector item to pending");
        }
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_connector_items SET status = ?5, updated_at_ms = ?6
                 WHERE connector_id = ?1 AND kind = ?2 AND session_id = ?3 AND request_id = ?4
                   AND status = 'pending'",
                params![
                    connector_id,
                    kind.as_str(),
                    session_id,
                    request_id,
                    status.as_str(),
                    ts
                ],
            )
            .map_err(Into::into)
        })
    }

    pub fn resolve_pending_connector_items_by_permission(
        &self,
        connector_id: &str,
        permission_request_id: &str,
        status: HubConnectorItemStatus,
    ) -> Result<usize> {
        if status == HubConnectorItemStatus::Pending {
            bail!("cannot resolve connector item to pending");
        }
        let connector_id = normalize_nonempty(connector_id, "connector id")?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_connector_items SET status = ?3, updated_at_ms = ?4
                 WHERE connector_id = ?1 AND kind = 'permission_request'
                   AND permission_request_id = ?2 AND status = 'pending'",
                params![connector_id, permission_request_id, status.as_str(), ts],
            )
            .map_err(Into::into)
        })
    }

    pub fn resolve_pending_connector_items_for_workspace_request(
        &self,
        workspace: &str,
        kind: HubConnectorItemKind,
        session_id: &str,
        request_id: &str,
        status: HubConnectorItemStatus,
    ) -> Result<usize> {
        if status == HubConnectorItemStatus::Pending {
            bail!("cannot resolve connector item to pending");
        }
        let workspace = normalize_workspace(workspace)?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_connector_items SET status = ?5, updated_at_ms = ?6
                 WHERE workspace = ?1 AND kind = ?2 AND session_id = ?3 AND request_id = ?4
                   AND status = 'pending'",
                params![
                    workspace,
                    kind.as_str(),
                    session_id,
                    request_id,
                    status.as_str(),
                    ts
                ],
            )
            .map_err(Into::into)
        })
    }

    pub fn resolve_pending_connector_items_for_workspace_permission(
        &self,
        workspace: &str,
        permission_request_id: &str,
        status: HubConnectorItemStatus,
    ) -> Result<usize> {
        if status == HubConnectorItemStatus::Pending {
            bail!("cannot resolve connector item to pending");
        }
        let workspace = normalize_workspace(workspace)?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_connector_items SET status = ?3, updated_at_ms = ?4
                 WHERE workspace = ?1 AND kind = 'permission_request'
                   AND permission_request_id = ?2 AND status = 'pending'",
                params![workspace, permission_request_id, status.as_str(), ts],
            )
            .map_err(Into::into)
        })
    }

    pub fn prune_resolved_connector_items_before(&self, cutoff_ms: u64) -> Result<usize> {
        let cutoff = i64::try_from(cutoff_ms)?;
        self.store.immediate(|tx| {
            tx.execute(
                "DELETE FROM hub_connector_items WHERE status != 'pending' AND updated_at_ms < ?1",
                [cutoff],
            )
            .map_err(Into::into)
        })
    }
}
