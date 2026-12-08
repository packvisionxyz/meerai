use anyhow::{Result, bail};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::hub::new_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubAuditActorKind {
    Operator,
    Orchestrator,
    Worker,
    Scheduler,
    Webhook,
    System,
}

impl HubAuditActorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Operator => "operator",
            Self::Orchestrator => "orchestrator",
            Self::Worker => "worker",
            Self::Scheduler => "scheduler",
            Self::Webhook => "webhook",
            Self::System => "system",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "operator" => Ok(Self::Operator),
            "orchestrator" => Ok(Self::Orchestrator),
            "worker" => Ok(Self::Worker),
            "scheduler" => Ok(Self::Scheduler),
            "webhook" => Ok(Self::Webhook),
            "system" => Ok(Self::System),
            other => bail!("invalid HubAuditActorKind: {other}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubAuditOutcome {
    Allowed,
    Denied,
    Failed,
}

impl HubAuditOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Denied => "denied",
            Self::Failed => "failed",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allowed" => Ok(Self::Allowed),
            "denied" => Ok(Self::Denied),
            "failed" => Ok(Self::Failed),
            other => bail!("invalid HubAuditOutcome: {other}"),
        }
    }
}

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

fn audit_row(row: &Row<'_>) -> rusqlite::Result<HubAuditEntry> {
    let actor_raw: String = row.get(3)?;
    let outcome_raw: String = row.get(8)?;
    Ok(HubAuditEntry {
        id: row.get(0)?,
        at_ms: u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
        workspace: row.get(2)?,
        actor_kind: HubAuditActorKind::parse(&actor_raw)
            .map_err(|err| crate::hub::sql_conv_error(3, err))?,
        actor_id: row.get(4)?,
        action: row.get(5)?,
        target_kind: row.get(6)?,
        target_id: row.get(7)?,
        outcome: HubAuditOutcome::parse(&outcome_raw)
            .map_err(|err| crate::hub::sql_conv_error(8, err))?,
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
