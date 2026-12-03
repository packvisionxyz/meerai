use anyhow::{Result, bail};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::hub::{HubRepo, new_id, normalize_nonempty, normalize_workspace, sql_conv_error};

string_enum!(HubTelegramItemKind {
    Approval => "approval",
    PermissionRequest => "permission_request",
    Question => "question",
    OrchestratorRun => "orchestrator_run",
});

string_enum!(HubTelegramItemStatus {
    Pending => "pending",
    Resolved => "resolved",
    Expired => "expired",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubTelegramItem {
    pub short_id: String,
    pub workspace: String,
    pub kind: HubTelegramItemKind,
    pub session_id: Option<String>,
    pub request_id: Option<String>,
    pub permission_request_id: Option<String>,
    pub chat_id: i64,
    pub message_id: Option<i64>,
    pub status: HubTelegramItemStatus,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubTelegramItem {
    pub short_id: Option<String>,
    pub workspace: String,
    pub kind: HubTelegramItemKind,
    pub session_id: Option<String>,
    pub request_id: Option<String>,
    pub permission_request_id: Option<String>,
    pub chat_id: i64,
    pub message_id: Option<i64>,
}

const TELEGRAM_ITEM_COLUMNS: &str = "short_id, workspace, kind, session_id, request_id, \
    permission_request_id, chat_id, message_id, status, created_at_ms, updated_at_ms";

fn telegram_item_row(row: &Row<'_>) -> rusqlite::Result<HubTelegramItem> {
    let kind_raw: String = row.get(2)?;
    let status_raw: String = row.get(8)?;
    Ok(HubTelegramItem {
        short_id: row.get(0)?,
        workspace: row.get(1)?,
        kind: HubTelegramItemKind::parse(&kind_raw).map_err(|err| sql_conv_error(2, err))?,
        session_id: row.get(3)?,
        request_id: row.get(4)?,
        permission_request_id: row.get(5)?,
        chat_id: row.get(6)?,
        message_id: row.get(7)?,
        status: HubTelegramItemStatus::parse(&status_raw).map_err(|err| sql_conv_error(8, err))?,
        created_at_ms: u64::try_from(row.get::<_, i64>(9)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(10)?).unwrap_or(0),
    })
}

fn short_telegram_id() -> Result<String> {
    let id = new_id()?;
    Ok(id.chars().take(12).collect())
}

impl HubRepo {
    pub fn telegram_last_update_id(&self, workspace: &str) -> Result<i64> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let val: Option<i64> = conn
                .query_row(
                    "SELECT last_update_id FROM hub_telegram_state WHERE workspace = ?1",
                    [workspace],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(val.unwrap_or(0))
        })
    }

    pub fn set_telegram_last_update_id(&self, workspace: &str, update_id: i64) -> Result<()> {
        let workspace = normalize_workspace(workspace)?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_telegram_state (workspace, last_update_id, updated_at_ms)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(workspace) DO UPDATE SET
                    last_update_id = MAX(hub_telegram_state.last_update_id, excluded.last_update_id),
                    updated_at_ms = excluded.updated_at_ms",
                params![workspace, update_id, ts],
            )?;
            Ok(())
        })
    }

    pub fn create_telegram_item(&self, draft: &NewHubTelegramItem) -> Result<HubTelegramItem> {
        let workspace = normalize_workspace(&draft.workspace)?;
        let ts_u64 = now_millis();
        let ts = i64::try_from(ts_u64)?;
        let explicit_id = draft
            .short_id
            .as_deref()
            .map(|id| normalize_nonempty(id, "telegram short_id"))
            .transpose()?;
        let attempts = if explicit_id.is_some() { 1 } else { 5 };
        for attempt in 0..attempts {
            let short_id = match &explicit_id {
                Some(id) => id.clone(),
                None => short_telegram_id()?,
            };
            let res = self.store.immediate(|tx| {
                tx.execute(
                    "INSERT INTO hub_telegram_items (
                        short_id, workspace, kind, session_id, request_id,
                        permission_request_id, chat_id, message_id, status,
                        created_at_ms, updated_at_ms
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9, ?9)",
                    params![
                        short_id,
                        workspace,
                        draft.kind.as_str(),
                        draft.session_id,
                        draft.request_id,
                        draft.permission_request_id,
                        draft.chat_id,
                        draft.message_id,
                        ts,
                    ],
                )?;
                Ok(())
            });
            match res {
                Ok(()) => {
                    return Ok(HubTelegramItem {
                        short_id,
                        workspace,
                        kind: draft.kind,
                        session_id: draft.session_id.clone(),
                        request_id: draft.request_id.clone(),
                        permission_request_id: draft.permission_request_id.clone(),
                        chat_id: draft.chat_id,
                        message_id: draft.message_id,
                        status: HubTelegramItemStatus::Pending,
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
        bail!("failed to allocate unique telegram short_id")
    }

    pub fn update_telegram_item_message_id(&self, short_id: &str, message_id: i64) -> Result<()> {
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_telegram_items SET message_id = ?2, updated_at_ms = ?3 WHERE short_id = ?1",
                params![short_id, message_id, ts],
            )?;
            Ok(())
        })
    }

    pub fn get_telegram_item(&self, short_id: &str) -> Result<Option<HubTelegramItem>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {TELEGRAM_ITEM_COLUMNS} FROM hub_telegram_items WHERE short_id = ?1"
                ),
                [short_id],
                telegram_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_telegram_item_by_message(
        &self,
        workspace: &str,
        chat_id: i64,
        message_id: i64,
    ) -> Result<Option<HubTelegramItem>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {TELEGRAM_ITEM_COLUMNS} FROM hub_telegram_items
                     WHERE workspace = ?1 AND chat_id = ?2 AND message_id = ?3
                     ORDER BY created_at_ms DESC LIMIT 1"
                ),
                params![workspace, chat_id, message_id],
                telegram_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_pending_telegram_item_by_request(
        &self,
        workspace: &str,
        kind: HubTelegramItemKind,
        session_id: &str,
        request_id: &str,
    ) -> Result<Option<HubTelegramItem>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {TELEGRAM_ITEM_COLUMNS} FROM hub_telegram_items
                     WHERE workspace = ?1 AND kind = ?2 AND session_id = ?3 AND request_id = ?4
                       AND status = 'pending'
                     ORDER BY created_at_ms DESC LIMIT 1"
                ),
                params![workspace, kind.as_str(), session_id, request_id],
                telegram_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_pending_telegram_item_by_permission(
        &self,
        permission_request_id: &str,
    ) -> Result<Option<HubTelegramItem>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {TELEGRAM_ITEM_COLUMNS} FROM hub_telegram_items
                     WHERE kind = 'permission_request' AND permission_request_id = ?1
                       AND status = 'pending'
                     ORDER BY created_at_ms DESC LIMIT 1"
                ),
                [permission_request_id],
                telegram_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_pending_telegram_item_by_run(
        &self,
        run_id: &str,
    ) -> Result<Option<HubTelegramItem>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {TELEGRAM_ITEM_COLUMNS} FROM hub_telegram_items
                     WHERE kind = 'orchestrator_run' AND request_id = ?1 AND status = 'pending'
                     ORDER BY created_at_ms DESC LIMIT 1"
                ),
                [run_id],
                telegram_item_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn resolve_telegram_item(
        &self,
        short_id: &str,
        status: HubTelegramItemStatus,
    ) -> Result<bool> {
        if status == HubTelegramItemStatus::Pending {
            bail!("cannot resolve telegram item to pending");
        }
        let ts = i64::try_from(now_millis())?;
        let updated = self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_telegram_items SET status = ?2, updated_at_ms = ?3
                 WHERE short_id = ?1 AND status = 'pending'",
                params![short_id, status.as_str(), ts],
            )
            .map_err(Into::into)
        })?;
        Ok(updated > 0)
    }

    pub fn delete_telegram_item(&self, short_id: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let deleted = tx.execute(
                "DELETE FROM hub_telegram_items WHERE short_id = ?1",
                [short_id],
            )?;
            Ok(deleted > 0)
        })
    }

    pub fn has_telegram_item_for_run(&self, run_id: &str) -> Result<bool> {
        self.store.read(|conn| {
            let found: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM hub_telegram_items
                     WHERE kind = 'orchestrator_run' AND request_id = ?1
                     LIMIT 1",
                    [run_id],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(found.is_some())
        })
    }

    pub fn resolve_pending_telegram_items_by_request(
        &self,
        kind: HubTelegramItemKind,
        session_id: &str,
        request_id: &str,
        status: HubTelegramItemStatus,
    ) -> Result<usize> {
        if status == HubTelegramItemStatus::Pending {
            bail!("cannot resolve telegram item to pending");
        }
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_telegram_items SET status = ?4, updated_at_ms = ?5
                 WHERE kind = ?1 AND session_id = ?2 AND request_id = ?3 AND status = 'pending'",
                params![kind.as_str(), session_id, request_id, status.as_str(), ts],
            )
            .map_err(Into::into)
        })
    }

    pub fn resolve_pending_telegram_items_by_permission(
        &self,
        permission_request_id: &str,
        status: HubTelegramItemStatus,
    ) -> Result<usize> {
        if status == HubTelegramItemStatus::Pending {
            bail!("cannot resolve telegram item to pending");
        }
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_telegram_items SET status = ?2, updated_at_ms = ?3
                 WHERE kind = 'permission_request' AND permission_request_id = ?1 AND status = 'pending'",
                params![permission_request_id, status.as_str(), ts],
            )
            .map_err(Into::into)
        })
    }

    pub fn prune_resolved_telegram_items_before(&self, cutoff_ms: u64) -> Result<usize> {
        let cutoff = i64::try_from(cutoff_ms)?;
        self.store.immediate(|tx| {
            tx.execute(
                "DELETE FROM hub_telegram_items WHERE status != 'pending' AND updated_at_ms < ?1",
                [cutoff],
            )
            .map_err(Into::into)
        })
    }
}
