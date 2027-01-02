use anyhow::Result;
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::hub::new_id;

string_enum!(HubAuditActorKind {
    Operator => "operator",
    Orchestrator => "orchestrator",
    Worker => "worker",
    Scheduler => "scheduler",
    Webhook => "webhook",
    System => "system",
});

string_enum!(HubAuditOutcome {
    Allowed => "allowed",
    Denied => "denied",
    Failed => "failed",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubAuditEntry {
    pub id: String,
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub actor_kind: HubAuditActorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<String>,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    pub outcome: HubAuditOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ip: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubAuditEntry {
    pub workspace: Option<String>,
    pub actor_kind: HubAuditActorKind,
    pub actor_id: Option<String>,
    pub action: String,
    pub target_kind: Option<String>,
    pub target_id: Option<String>,
    pub outcome: HubAuditOutcome,
    pub detail: Option<String>,
    pub source_ip: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HubAuditQuery {
    pub workspace: Option<String>,
    pub action: Option<String>,
    pub actor_kind: Option<HubAuditActorKind>,
    pub outcome: Option<HubAuditOutcome>,
    pub since_ms: Option<u64>,
    pub until_ms: Option<u64>,
    pub limit: Option<usize>,
}

const MAX_AUDIT_LIMIT: usize = 1000;
const DEFAULT_AUDIT_LIMIT: usize = 200;
const MAX_DETAIL_CHARS: usize = 2000;

pub struct HubAuditRepo<'a> {
    store: &'a Store,
}

impl Store {
    pub fn hub_audit(&self) -> HubAuditRepo<'_> {
        HubAuditRepo { store: self }
    }
}

impl HubAuditRepo<'_> {
    pub fn append(&self, entry: NewHubAuditEntry) -> Result<HubAuditEntry> {
        let id = new_id()?;
        let at_ms = now_millis();
        let detail = entry
            .detail
            .map(|text| truncate_chars(&text, MAX_DETAIL_CHARS));
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_audit
                   (id, at_ms, workspace, actor_kind, actor_id, action, target_kind, target_id,
                    outcome, detail, source_ip)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    id,
                    i64::try_from(at_ms)?,
                    entry.workspace,
                    entry.actor_kind.as_str(),
                    entry.actor_id,
                    entry.action,
                    entry.target_kind,
                    entry.target_id,
                    entry.outcome.as_str(),
                    detail,
                    entry.source_ip,
                ],
            )?;
            Ok(())
        })?;
        Ok(HubAuditEntry {
            id,
            at_ms,
            workspace: entry.workspace,
            actor_kind: entry.actor_kind,
            actor_id: entry.actor_id,
            action: entry.action,
            target_kind: entry.target_kind,
            target_id: entry.target_id,
            outcome: entry.outcome,
            detail,
            source_ip: entry.source_ip,
        })
    }

    pub fn list(&self, query: &HubAuditQuery) -> Result<Vec<HubAuditEntry>> {
        let limit = i64::try_from(
            query
                .limit
                .unwrap_or(DEFAULT_AUDIT_LIMIT)
                .clamp(1, MAX_AUDIT_LIMIT),
        )?;
        let mut sql = String::from(
            "SELECT id, at_ms, workspace, actor_kind, actor_id, action, target_kind, target_id, \
             outcome, detail, source_ip FROM hub_audit WHERE 1 = 1",
        );
        let mut args = build_audit_where(query, &mut sql)?;
        sql.push_str(" ORDER BY at_ms DESC, id DESC LIMIT ?");
        args.push(limit.into());

        self.store.read(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), audit_row)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn count(&self, query: &HubAuditQuery) -> Result<usize> {
        let mut sql = String::from("SELECT COUNT(*) FROM hub_audit WHERE 1 = 1");
        let args = build_audit_where(query, &mut sql)?;
        self.store.read(|conn| {
            let count: i64 =
                conn.query_row(&sql, rusqlite::params_from_iter(args.iter()), |row| {
                    row.get(0)
                })?;
            Ok(usize::try_from(count).unwrap_or(0))
        })
    }

    pub fn prune_before(&self, cutoff_ms: u64) -> Result<usize> {
        let cutoff = i64::try_from(cutoff_ms).unwrap_or(i64::MAX);
        self.store
            .immediate(|tx| Ok(tx.execute("DELETE FROM hub_audit WHERE at_ms < ?1", [cutoff])?))
    }

    pub fn latest_at_ms(&self) -> Result<Option<u64>> {
        self.store.read(|conn| {
            let value: Option<i64> = conn
                .query_row("SELECT MAX(at_ms) FROM hub_audit", [], |row| row.get(0))
                .optional()?
                .flatten();
            Ok(value.and_then(|v| u64::try_from(v).ok()))
        })
    }
}

fn build_audit_where(
    query: &HubAuditQuery,
    sql: &mut String,
) -> Result<Vec<rusqlite::types::Value>> {
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(workspace) = query.workspace.as_deref() {
        sql.push_str(" AND workspace = ?");
        args.push(workspace.to_string().into());
    }
    if let Some(action) = query.action.as_deref() {
        sql.push_str(" AND action = ?");
        args.push(action.to_string().into());
    }
    if let Some(actor_kind) = query.actor_kind {
        sql.push_str(" AND actor_kind = ?");
        args.push(actor_kind.as_str().to_string().into());
    }
    if let Some(outcome) = query.outcome {
        sql.push_str(" AND outcome = ?");
        args.push(outcome.as_str().to_string().into());
    }
    if let Some(since_ms) = query.since_ms {
        sql.push_str(" AND at_ms >= ?");
        args.push(i64::try_from(since_ms)?.into());
    }
    if let Some(until_ms) = query.until_ms {
        sql.push_str(" AND at_ms <= ?");
        args.push(i64::try_from(until_ms)?.into());
    }
    Ok(args)
}

fn audit_row(row: &Row<'_>) -> rusqlite::Result<HubAuditEntry> {
    Ok(HubAuditEntry {
        id: row.get(0)?,
        at_ms: u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
        workspace: row.get(2)?,
        actor_kind: row.get(3)?,
        actor_id: row.get(4)?,
        action: row.get(5)?,
        target_kind: row.get(6)?,
        target_id: row.get(7)?,
        outcome: row.get(8)?,
        detail: row.get(9)?,
        source_ip: row.get(10)?,
    })
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}
