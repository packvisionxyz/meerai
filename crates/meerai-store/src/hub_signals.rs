use anyhow::{Result, bail};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::hub::{new_id, normalize_nonempty, normalize_workspace};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubSignalKind {
    WorkerTransition,
    PermissionRequest,
    Stall,
    HubRestarted,
    OrchestratorMessage,
    ProgressCheck,
}

impl HubSignalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WorkerTransition => "worker_transition",
            Self::PermissionRequest => "permission_request",
            Self::Stall => "stall",
            Self::HubRestarted => "hub_restarted",
            Self::OrchestratorMessage => "orchestrator_message",
            Self::ProgressCheck => "progress_check",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "worker_transition" => Ok(Self::WorkerTransition),
            "permission_request" => Ok(Self::PermissionRequest),
            "stall" => Ok(Self::Stall),
            "hub_restarted" => Ok(Self::HubRestarted),
            "orchestrator_message" => Ok(Self::OrchestratorMessage),
            "progress_check" => Ok(Self::ProgressCheck),
            other => bail!("invalid HubSignalKind: {other}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubSignal {
    pub id: String,
    pub workspace: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub kind: HubSignalKind,
    pub payload: String,
    pub chain_depth: u32,
    pub created_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubSignal {
    pub workspace: String,
    pub agent_id: Option<String>,
    pub run_id: Option<String>,
    pub kind: HubSignalKind,
    pub payload: String,
    pub chain_depth: u32,
}

const SIGNAL_COLUMNS: &str = "id, workspace, agent_id, run_id, kind, payload, chain_depth, \
    created_at_ms, delivered_at_ms";

impl Store {
    pub fn hub_signals(&self) -> HubSignalRepo<'_> {
        HubSignalRepo { store: self }
    }
}

pub struct HubSignalRepo<'a> {
    store: &'a Store,
}

impl HubSignalRepo<'_> {
    pub fn record(&self, draft: &NewHubSignal) -> Result<HubSignal> {
        let workspace = normalize_workspace(&draft.workspace)?;
        let payload = normalize_nonempty(&draft.payload, "signal payload")?;
        let id = new_id()?;
        let created_at_ms = now_millis();
        let ts = i64::try_from(created_at_ms)?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_signals (
                    id, workspace, agent_id, run_id, kind, payload, chain_depth, created_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    id,
                    workspace,
                    draft.agent_id,
                    draft.run_id,
                    draft.kind.as_str(),
                    payload,
                    i64::from(draft.chain_depth),
                    ts,
                ],
            )?;
            Ok(())
        })?;
        Ok(HubSignal {
            id,
            workspace,
            agent_id: draft.agent_id.clone(),
            run_id: draft.run_id.clone(),
            kind: draft.kind,
            payload,
            chain_depth: draft.chain_depth,
            created_at_ms,
            delivered_at_ms: None,
        })
    }

    pub fn list_pending(&self, workspace: &str) -> Result<Vec<HubSignal>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {SIGNAL_COLUMNS} FROM hub_signals
                 WHERE workspace = ?1 AND delivered_at_ms IS NULL
                 ORDER BY created_at_ms ASC, id ASC"
            ))?;
            let rows = stmt.query_map([workspace], signal_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn list_pending_for_workspaces(&self) -> Result<Vec<HubSignal>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {SIGNAL_COLUMNS} FROM hub_signals
                 WHERE delivered_at_ms IS NULL
                 ORDER BY workspace ASC, created_at_ms ASC, id ASC"
            ))?;
            let rows = stmt.query_map([], signal_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn mark_delivered(&self, ids: &[String]) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            let mut updated = 0usize;
            for id in ids {
                updated += tx.execute(
                    "UPDATE hub_signals SET delivered_at_ms = ?2
                     WHERE id = ?1 AND delivered_at_ms IS NULL",
                    params![id, ts],
                )?;
            }
            Ok(updated)
        })
    }

    pub fn prune_delivered_before(&self, cutoff_ms: u64) -> Result<usize> {
        let cutoff = i64::try_from(cutoff_ms).unwrap_or(i64::MAX);
        self.store.immediate(|tx| {
            Ok(tx.execute(
                "DELETE FROM hub_signals
                 WHERE delivered_at_ms IS NOT NULL AND delivered_at_ms < ?1",
                [cutoff],
            )?)
        })
    }

    pub fn delete_for_workspace(&self, workspace: &str) -> Result<usize> {
        let workspace = normalize_workspace(workspace)?;
        self.store.immediate(|tx| {
            Ok(tx.execute("DELETE FROM hub_signals WHERE workspace = ?1", [workspace])?)
        })
    }

    pub fn delete_for_agent(&self, agent_id: &str) -> Result<usize> {
        self.store.immediate(|tx| {
            Ok(tx.execute("DELETE FROM hub_signals WHERE agent_id = ?1", [agent_id])?)
        })
    }

    pub fn count_pending(&self, workspace: &str) -> Result<usize> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM hub_signals
                     WHERE workspace = ?1 AND delivered_at_ms IS NULL",
                    [workspace],
                    |row| row.get(0),
                )
                .optional()?
                .unwrap_or(0);
            Ok(usize::try_from(count).unwrap_or(0))
        })
    }
}

fn signal_row(row: &Row<'_>) -> rusqlite::Result<HubSignal> {
    let kind_raw: String = row.get(4)?;
    Ok(HubSignal {
        id: row.get(0)?,
        workspace: row.get(1)?,
        agent_id: row.get(2)?,
        run_id: row.get(3)?,
        kind: HubSignalKind::parse(&kind_raw).map_err(|err| crate::hub::sql_conv_error(4, err))?,
        payload: row.get(5)?,
        chain_depth: u32::try_from(row.get::<_, i64>(6)?).unwrap_or(0),
        created_at_ms: u64::try_from(row.get::<_, i64>(7)?).unwrap_or(0),
        delivered_at_ms: row
            .get::<_, Option<i64>>(8)?
            .and_then(|v| u64::try_from(v).ok()),
    })
}
