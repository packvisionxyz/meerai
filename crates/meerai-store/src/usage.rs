use anyhow::Result;
use meerai_core::env::now_millis;
use rusqlite::params;

use crate::Store;

#[derive(Clone, Debug, PartialEq)]
pub struct UsageEntry {
    pub session_id: String,
    pub parent_session_id: Option<String>,
    pub turn_id: Option<String>,
    pub agent_id: Option<String>,
    pub task_type: Option<String>,
    pub provider: String,
    pub model: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    pub est_cost_usd: Option<f64>,
    pub ts_ms: u64,
}

#[derive(Clone, Debug)]
pub struct UsageRepo {
    store: Store,
}

impl Store {
    pub fn usage(&self) -> UsageRepo {
        UsageRepo {
            store: self.clone(),
        }
    }
}

impl UsageRepo {
    pub fn record(&self, entry: &UsageEntry) -> Result<()> {
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO usage_ledger
                    (session_id, parent_session_id, turn_id, agent_id, task_type, provider, model,
                     prompt_tokens, completion_tokens, cached_tokens, est_cost_usd, ts_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    entry.session_id,
                    entry.parent_session_id,
                    entry.turn_id,
                    entry.agent_id,
                    entry.task_type,
                    entry.provider,
                    entry.model,
                    i64::try_from(entry.prompt_tokens)?,
                    i64::try_from(entry.completion_tokens)?,
                    i64::try_from(entry.cached_tokens)?,
                    entry.est_cost_usd,
                    i64::try_from(entry.ts_ms)?,
                ],
            )?;
            Ok(())
        })
    }

    pub fn list(&self, session_id: &str) -> Result<Vec<UsageEntry>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT session_id, parent_session_id, turn_id, agent_id, task_type, provider,
                        model, prompt_tokens, completion_tokens, cached_tokens, est_cost_usd, ts_ms
                 FROM usage_ledger WHERE session_id = ?1 ORDER BY id",
            )?;
            let rows = stmt.query_map([session_id], |row| {
                Ok(UsageEntry {
                    session_id: row.get(0)?,
                    parent_session_id: row.get(1)?,
                    turn_id: row.get(2)?,
                    agent_id: row.get(3)?,
                    task_type: row.get(4)?,
                    provider: row.get(5)?,
                    model: row.get(6)?,
                    prompt_tokens: row.get::<_, i64>(7)?.max(0) as u64,
                    completion_tokens: row.get::<_, i64>(8)?.max(0) as u64,
                    cached_tokens: row.get::<_, i64>(9)?.max(0) as u64,
                    est_cost_usd: row.get(10)?,
                    ts_ms: row.get::<_, i64>(11)?.max(0) as u64,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    pub fn total_cost(&self, session_id: &str) -> Result<Option<f64>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT SUM(est_cost_usd) FROM usage_ledger WHERE session_id = ?1",
                [session_id],
                |row| row.get(0),
            )
            .map_err(Into::into)
        })
    }

    pub fn total_cost_by_agent(&self, agent_id: &str) -> Result<f64> {
        self.cost_by_agent_since(agent_id, None)
    }

    pub fn cost_by_agent_since(&self, agent_id: &str, since_ms: Option<u64>) -> Result<f64> {
        let since = since_ms.map(i64::try_from).transpose()?.unwrap_or(0);
        self.store.read(|conn| {
            conn.query_row(
                "SELECT COALESCE(SUM(est_cost_usd), 0.0)
                 FROM usage_ledger
                 WHERE agent_id = ?1 AND ts_ms >= ?2",
                params![agent_id, since],
                |row| row.get(0),
            )
            .map_err(Into::into)
        })
    }

    pub fn cost_by_workspace_since(&self, workspace: &str, since_ms: Option<u64>) -> Result<f64> {
        let workspace = crate::hub::normalize_workspace(workspace)?;
        let since = since_ms.map(i64::try_from).transpose()?.unwrap_or(0);
        self.store.read(|conn| {
            conn.query_row(
                "SELECT COALESCE(SUM(u.est_cost_usd), 0.0)
                 FROM usage_ledger u
                 JOIN hub_agents a ON a.id = u.agent_id
                 WHERE a.workspace = ?1 AND u.ts_ms >= ?2",
                params![workspace, since],
                |row| row.get(0),
            )
            .map_err(Into::into)
        })
    }

    pub fn now_ms() -> u64 {
        now_millis()
    }
}
