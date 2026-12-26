use std::collections::{BTreeSet, HashSet};

use anyhow::{Context, Result, bail, ensure};
use meerai_core::env::now_millis;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::hub_permissions::HubAgentCapabilities;

const HUB_WORKSPACES_KEY: &str = "hub_workspaces";

macro_rules! string_enum {
    ($(#[$enum_meta:meta])* $name:ident { $($(#[$var_meta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$enum_meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($(#[$var_meta])* $variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(raw: &str) -> Result<Self> {
                match raw.trim().to_ascii_lowercase().as_str() {
                    $($text => Ok(Self::$variant),)+
                    other => bail!("invalid {}: {other}", stringify!($name)),
                }
            }
        }
    };
}

string_enum!(HubAgentRole {
    Orchestrator => "orchestrator",
    Worker => "worker",
});

string_enum!(HubAgentState {
    Active => "active",
    Paused => "paused",
    Terminated => "terminated",
});

string_enum!(#[derive(Default)] HubAgentLifecycle {
    Orchestrator => "orchestrator",
    #[default]
    Ephemeral => "ephemeral",
    Scheduled => "scheduled",
});

string_enum!(HubToolProfile {
    Full => "full",
    Content => "content",
    Support => "support",
    Readonly => "readonly",
});

string_enum!(HubWorkspaceIsolation {
    SharedLock => "shared_lock",
    GitWorktree => "git_worktree",
});

string_enum!(HubNotifyMode {
    Always => "always",
    OnException => "on_exception",
    Never => "never",
});

string_enum!(HubTriggerKind {
    Schedule => "schedule",
    Webhook => "webhook",
});

string_enum!(HubWebhookAuthMode {
    Bearer => "bearer",
    HmacSha256 => "hmac_sha256",
});

string_enum!(HubTaskStatus {
    Open => "open",
    InProgress => "in_progress",
    Blocked => "blocked",
    Done => "done",
    Cancelled => "cancelled",
});

string_enum!(HubRunOrigin {
    Manual => "manual",
    Schedule => "schedule",
    Webhook => "webhook",
    Chain => "chain",
});

string_enum!(HubRunState {
    Queued => "queued",
    Running => "running",
    Parked => "parked",
    Done => "done",
    Failed => "failed",
    Cancelled => "cancelled",
    Interrupted => "interrupted",
});

string_enum!(HubParkedReason {
    Approval => "approval",
    Question => "question",
    Env => "env",
    Permission => "permission",
    Worker => "worker",
});

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubCostWindow {
    #[default]
    Lifetime,
    Daily,
    Monthly,
}

impl HubCostWindow {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lifetime => "lifetime",
            Self::Daily => "daily",
            Self::Monthly => "monthly",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "lifetime" => Ok(Self::Lifetime),
            "daily" => Ok(Self::Daily),
            "monthly" => Ok(Self::Monthly),
            other => bail!("invalid HubCostWindow: {other}"),
        }
    }

    pub fn window_start_ms(self, now_ms: u64) -> Option<u64> {
        match self {
            Self::Lifetime => return None,
            Self::Daily => return Some(now_ms - (now_ms % 86_400_000)),
            Self::Monthly => {}
        }
        let ts_i64 = i64::try_from(now_ms).ok()?;
        let dt = jiff::Timestamp::from_millisecond(ts_i64)
            .ok()?
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .datetime();
        let start = jiff::civil::DateTime::new(dt.year(), dt.month(), 1, 0, 0, 0, 0)
            .ok()?
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .ok()?
            .timestamp()
            .as_millisecond();
        u64::try_from(start).ok()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubAgent {
    pub id: String,
    pub name: String,
    pub workspace: String,
    pub role: HubAgentRole,
    #[serde(default)]
    pub worker_type: Option<String>,
    #[serde(default)]
    pub lifecycle: HubAgentLifecycle,
    pub state: HubAgentState,
    #[serde(default)]
    pub idle_ttl_secs: Option<u64>,
    #[serde(default)]
    pub terminated_at_ms: Option<u64>,
    pub managed_by: Option<String>,
    pub agent_definition: Option<String>,
    pub instructions: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub approval_mode: String,
    pub tool_profile: HubToolProfile,
    pub allowed_tools: Option<Vec<String>>,
    pub permissions_yaml: Option<String>,
    #[serde(default)]
    pub capabilities: Option<HubAgentCapabilities>,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    pub run_deadline_secs: u64,
    pub max_cost_usd: Option<f64>,
    #[serde(default)]
    pub cost_window: HubCostWindow,
    pub max_concurrency: Option<u32>,
    pub effort: Option<String>,
    pub temperature: Option<f32>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewHubAgent {
    pub name: String,
    pub workspace: String,
    pub role: HubAgentRole,
    pub worker_type: Option<String>,
    pub lifecycle: HubAgentLifecycle,
    pub state: HubAgentState,
    pub idle_ttl_secs: Option<u64>,
    pub managed_by: Option<String>,
    pub agent_definition: Option<String>,
    pub instructions: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub approval_mode: String,
    pub tool_profile: HubToolProfile,
    pub allowed_tools: Option<Vec<String>>,
    pub permissions_yaml: Option<String>,
    pub capabilities: Option<HubAgentCapabilities>,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    pub run_deadline_secs: u64,
    pub max_cost_usd: Option<f64>,
    pub cost_window: HubCostWindow,
    pub max_concurrency: Option<u32>,
    pub effort: Option<String>,
    pub temperature: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HubAgentPatch {
    pub name: Option<String>,
    pub worker_type: Option<Option<String>>,
    pub lifecycle: Option<HubAgentLifecycle>,
    pub idle_ttl_secs: Option<Option<u64>>,
    pub terminated_at_ms: Option<Option<u64>>,
    pub agent_definition: Option<Option<String>>,
    pub instructions: Option<Option<String>>,
    pub provider: Option<Option<String>>,
    pub model: Option<Option<String>>,
    pub approval_mode: Option<String>,
    pub tool_profile: Option<HubToolProfile>,
    pub allowed_tools: Option<Option<Vec<String>>>,
    pub permissions_yaml: Option<Option<String>>,
    pub capabilities: Option<Option<HubAgentCapabilities>>,
    pub workspace_isolation: Option<HubWorkspaceIsolation>,
    pub notify_manager: Option<HubNotifyMode>,
    pub run_deadline_secs: Option<u64>,
    pub max_cost_usd: Option<Option<f64>>,
    pub cost_window: Option<HubCostWindow>,
    pub max_concurrency: Option<Option<u32>>,
    pub state: Option<HubAgentState>,
    pub effort: Option<Option<String>>,
    pub temperature: Option<Option<f32>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubTrigger {
    pub id: String,
    pub agent_id: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub target_worker_type: Option<String>,
    pub kind: HubTriggerKind,
    pub spec: String,
    pub auth_mode: HubWebhookAuthMode,
    pub prompt: String,
    pub enabled: bool,
    pub next_fire_ms: Option<u64>,
    #[serde(default)]
    pub timezone: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubTrigger {
    pub agent_id: String,
    pub workspace: Option<String>,
    pub target_worker_type: Option<String>,
    pub kind: HubTriggerKind,
    pub spec: String,
    pub auth_mode: HubWebhookAuthMode,
    pub prompt: String,
    pub enabled: bool,
    pub next_fire_ms: Option<u64>,
    pub timezone: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HubTriggerPatch {
    pub agent_id: Option<String>,
    pub target_worker_type: Option<Option<String>>,
    pub spec: Option<String>,
    pub timezone: Option<Option<String>>,
    pub prompt: Option<String>,
    pub next_fire_ms: Option<Option<u64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubTask {
    pub id: String,
    pub workspace: String,
    pub orchestrator_id: String,
    pub title: String,
    pub goal: String,
    pub status: HubTaskStatus,
    pub assigned_agent_id: Option<String>,
    pub active_run_id: Option<String>,
    pub summary: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHubTask {
    pub workspace: String,
    pub orchestrator_id: String,
    pub title: String,
    pub goal: String,
    pub status: HubTaskStatus,
    pub assigned_agent_id: Option<String>,
    pub active_run_id: Option<String>,
    pub summary: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HubTaskPatch {
    pub title: Option<String>,
    pub goal: Option<String>,
    pub status: Option<HubTaskStatus>,
    pub assigned_agent_id: Option<Option<String>>,
    pub active_run_id: Option<Option<String>>,
    pub summary: Option<Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubRun {
    pub id: String,
    pub agent_id: String,
    pub trigger_id: Option<String>,
    pub task_id: Option<String>,
    pub parent_run_id: Option<String>,
    #[serde(default)]
    pub chain_depth: u32,
    pub session_id: String,
    pub prompt: String,
    pub origin: HubRunOrigin,
    pub state: HubRunState,
    pub parked_reason: Option<HubParkedReason>,
    pub started_at_ms: u64,
    pub ended_at_ms: Option<u64>,
    pub last_event_at_ms: Option<u64>,
    pub est_cost_usd: Option<f64>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubRunQuery {
    pub workspace: Option<String>,
    pub agent_id: Option<String>,
    pub state: Option<HubRunState>,
    pub origin: Option<HubRunOrigin>,
    pub since_ms: Option<u64>,
    pub until_ms: Option<u64>,
    pub include_dismissed: bool,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

impl Default for HubRunQuery {
    fn default() -> Self {
        Self {
            workspace: None,
            agent_id: None,
            state: None,
            origin: None,
            since_ms: None,
            until_ms: None,
            include_dismissed: true,
            limit: None,
            offset: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubRunCount {
    pub key: String,
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HubRunAgentSummary {
    pub agent_id: String,
    pub runs: usize,
    pub failed: usize,
    pub cost_usd: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HubRunSummary {
    pub total: usize,
    pub sampled: usize,
    pub cost_usd: f64,
    pub by_state: Vec<HubRunCount>,
    pub by_origin: Vec<HubRunCount>,
    pub by_agent: Vec<HubRunAgentSummary>,
}

#[derive(Clone, Copy, Debug, Default)]
struct HubRunSummaryBucket {
    runs: usize,
    failed: usize,
    cost_usd: f64,
}

const MAX_RUN_LIMIT: usize = 500;

fn build_run_query(
    query: &HubRunQuery,
    with_limit: bool,
) -> Result<(String, Vec<rusqlite::types::Value>)> {
    let workspace = query
        .workspace
        .as_deref()
        .map(normalize_workspace)
        .transpose()?;
    let mut sql = if workspace.is_some() {
        format!(
            "SELECT {RUN_PREFIXED_COLUMNS} FROM hub_runs r \
             JOIN hub_agents a ON a.id = r.agent_id WHERE 1 = 1"
        )
    } else {
        format!("SELECT {RUN_COLUMNS} FROM hub_runs WHERE 1 = 1")
    };
    let prefix = if workspace.is_some() { "r." } else { "" };
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(workspace) = workspace {
        sql.push_str(" AND a.workspace = ?");
        args.push(workspace.into());
    }
    if let Some(agent_id) = query.agent_id.as_deref() {
        sql.push_str(&format!(" AND {prefix}agent_id = ?"));
        args.push(agent_id.to_string().into());
    }
    if let Some(state) = query.state {
        sql.push_str(&format!(" AND {prefix}state = ?"));
        args.push(state.as_str().to_string().into());
    }
    if let Some(origin) = query.origin {
        sql.push_str(&format!(" AND {prefix}origin = ?"));
        args.push(origin.as_str().to_string().into());
    }
    if let Some(since_ms) = query.since_ms {
        sql.push_str(&format!(" AND {prefix}started_at_ms >= ?"));
        args.push(i64::try_from(since_ms)?.into());
    }
    if let Some(until_ms) = query.until_ms {
        sql.push_str(&format!(" AND {prefix}started_at_ms <= ?"));
        args.push(i64::try_from(until_ms)?.into());
    }
    if !query.include_dismissed {
        sql.push_str(&format!(" AND {prefix}dismissed_at_ms IS NULL"));
    }
    if !with_limit {
        return Ok((sql, args));
    }
    sql.push_str(&format!(" ORDER BY {prefix}started_at_ms DESC, {prefix}id"));
    let limit = i64::try_from(query.limit.unwrap_or(MAX_RUN_LIMIT).clamp(1, MAX_RUN_LIMIT))?;
    sql.push_str(" LIMIT ?");
    args.push(limit.into());
    if let Some(offset) = query.offset {
        sql.push_str(" OFFSET ?");
        args.push(i64::try_from(offset)?.into());
    }
    Ok((sql, args))
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewHubRun {
    pub agent_id: String,
    pub trigger_id: Option<String>,
    pub task_id: Option<String>,
    pub parent_run_id: Option<String>,
    pub chain_depth: u32,
    pub session_id: String,
    pub prompt: String,
    pub origin: HubRunOrigin,
    pub state: HubRunState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubWorkspaceLink {
    pub from_workspace: String,
    pub to_workspace: String,
    pub enabled: bool,
    pub created_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubThreadSummary {
    pub session_id: String,
    pub agent_id: String,
    pub external_thread_key: Option<String>,
    pub title: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub approval_mode: Option<String>,
    pub effort: Option<String>,
    pub temperature: Option<f32>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug)]
pub struct HubRepo {
    pub(crate) store: Store,
}

impl Store {
    pub fn hub(&self) -> HubRepo {
        HubRepo {
            store: self.clone(),
        }
    }
}

impl HubRepo {
    pub fn register_workspace(&self, workspace: &str) -> Result<String> {
        let workspace = normalize_workspace(workspace)?;
        self.store.immediate(|tx| {
            let mut list: Vec<String> = tx
                .query_row(
                    "SELECT json_value FROM user_config WHERE key = ?1",
                    [HUB_WORKSPACES_KEY],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
                .and_then(|json| serde_json::from_str(&json).ok())
                .unwrap_or_default();
            if !list.iter().any(|item| item == &workspace) {
                list.push(workspace.clone());
                let json = serde_json::to_string(&list)?;
                let now = i64::try_from(now_millis())?;
                tx.execute(
                    "INSERT INTO user_config (key, json_value, updated_at_ms)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(key) DO UPDATE SET
                         json_value = excluded.json_value,
                         updated_at_ms = excluded.updated_at_ms",
                    params![HUB_WORKSPACES_KEY, json, now],
                )?;
            }
            Ok(workspace)
        })
    }

    pub fn remove_workspace(&self, workspace: &str) -> Result<bool> {
        let workspace = normalize_workspace(workspace)?;
        self.store.immediate(|tx| {
            let agents: i64 = tx.query_row(
                "SELECT COUNT(*) FROM hub_agents WHERE workspace = ?1",
                [&workspace],
                |row| row.get(0),
            )?;
            if agents > 0 {
                anyhow::bail!(
                    "{workspace} still has {agents} agent(s); delete them before removing the workspace"
                );
            }
            let mut list: Vec<String> = tx
                .query_row(
                    "SELECT json_value FROM user_config WHERE key = ?1",
                    [HUB_WORKSPACES_KEY],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
                .and_then(|json| serde_json::from_str(&json).ok())
                .unwrap_or_default();
            let before = list.len();
            list.retain(|item| item != &workspace);
            let removed = list.len() != before;
            if removed {
                let json = serde_json::to_string(&list)?;
                let now = i64::try_from(now_millis())?;
                tx.execute(
                    "INSERT INTO user_config (key, json_value, updated_at_ms)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(key) DO UPDATE SET
                         json_value = excluded.json_value,
                         updated_at_ms = excluded.updated_at_ms",
                    params![HUB_WORKSPACES_KEY, json, now],
                )?;
            }
            tx.execute(
                "DELETE FROM hub_workspace_links
                 WHERE from_workspace = ?1 OR to_workspace = ?1",
                [&workspace],
            )?;
            tx.execute(
                "DELETE FROM hub_escalated_questions WHERE workspace = ?1",
                [&workspace],
            )?;
            tx.execute(
                "DELETE FROM hub_connector_state WHERE workspace = ?1",
                [&workspace],
            )?;
            tx.execute(
                "DELETE FROM hub_connector_items WHERE workspace = ?1",
                [&workspace],
            )?;
            tx.execute(
                "DELETE FROM hub_triggers WHERE workspace = ?1 AND agent_id IS NULL",
                [&workspace],
            )?;
            tx.execute(
                "DELETE FROM hub_permission_requests WHERE workspace = ?1",
                [&workspace],
            )?;
            tx.execute(
                "DELETE FROM hub_env_requests WHERE workspace = ?1",
                [&workspace],
            )?;
            tx.execute(
                "DELETE FROM hub_env_entries WHERE workspace = ?1",
                [&workspace],
            )?;
            Ok(removed)
        })
    }

    pub fn list_workspaces(&self) -> Result<Vec<String>> {
        let registered: Vec<String> = self
            .store
            .config()
            .get::<Vec<String>>(HUB_WORKSPACES_KEY)?
            .unwrap_or_default();
        self.store.read(|conn| {
            let mut set = BTreeSet::new();
            for item in registered {
                if !item.trim().is_empty() {
                    set.insert(item);
                }
            }
            let mut stmt = conn.prepare("SELECT DISTINCT workspace FROM hub_agents")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            for row in rows {
                set.insert(row?);
            }
            Ok(set.into_iter().collect())
        })
    }

    pub fn create_agent(&self, draft: &NewHubAgent) -> Result<HubAgent> {
        let name = normalize_nonempty(&draft.name, "agent name")?;
        let workspace = normalize_workspace(&draft.workspace)?;
        let approval_mode = normalize_nonempty(&draft.approval_mode, "approval mode")?;
        let id = new_id()?;
        let now = now_millis();
        let allowed_tools_json = draft
            .allowed_tools
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let capabilities_json = draft
            .capabilities
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let max_concurrency = draft.max_concurrency.map(i64::from);
        let run_deadline_secs = i64::try_from(draft.run_deadline_secs)?;
        let idle_ttl_secs = draft.idle_ttl_secs.map(i64::try_from).transpose()?;
        let ts = i64::try_from(now)?;

        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_agents (
                    id, name, workspace, worker_type, lifecycle, idle_ttl_secs, terminated_at_ms,
                    agent_definition, instructions, provider, model, approval_mode, tool_profile,
                    allowed_tools_json, permissions_yaml, capabilities_json, workspace_isolation,
                    run_deadline_secs, max_cost_usd, cost_window, max_concurrency, role,
                    managed_by, notify_manager, state, effort, temperature, created_at_ms,
                    updated_at_ms
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, NULL,
                    ?7, ?8, ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15, ?16,
                    ?17, ?18, ?19, ?20, ?21,
                    ?22, ?23, ?24, ?25, ?26, ?27, ?28
                 )",
                params![
                    id,
                    name,
                    workspace,
                    draft.worker_type,
                    draft.lifecycle.as_str(),
                    idle_ttl_secs,
                    draft.agent_definition,
                    draft.instructions,
                    draft.provider,
                    draft.model,
                    approval_mode,
                    draft.tool_profile.as_str(),
                    allowed_tools_json,
                    draft.permissions_yaml,
                    capabilities_json,
                    draft.workspace_isolation.as_str(),
                    run_deadline_secs,
                    draft.max_cost_usd,
                    draft.cost_window.as_str(),
                    max_concurrency,
                    draft.role.as_str(),
                    draft.managed_by,
                    draft.notify_manager.as_str(),
                    draft.state.as_str(),
                    draft.effort,
                    draft.temperature,
                    ts,
                    ts,
                ],
            )
            .context("insert hub_agents row")?;
            Ok(())
        })?;

        self.register_workspace(&workspace)?;
        self.get_agent(&id)?
            .ok_or_else(|| anyhow::anyhow!("created agent {id} vanished"))
    }

    pub fn get_agent(&self, id: &str) -> Result<Option<HubAgent>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!("SELECT {AGENT_COLUMNS} FROM hub_agents WHERE id = ?1"),
                [id],
                agent_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn get_agent_by_name(&self, name: &str) -> Result<Option<HubAgent>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {AGENT_COLUMNS} FROM hub_agents WHERE name = ?1 AND state != 'terminated'"
                ),
                [name],
                agent_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn get_agent_by_name_in_workspace(
        &self,
        workspace: &str,
        name: &str,
    ) -> Result<Option<HubAgent>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {AGENT_COLUMNS} FROM hub_agents
                     WHERE workspace = ?1 AND name = ?2 AND state != 'terminated'"
                ),
                params![workspace, name],
                agent_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn active_orchestrator_for_workspace(&self, workspace: &str) -> Result<Option<HubAgent>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {AGENT_COLUMNS} FROM hub_agents
                     WHERE workspace = ?1 AND role = 'orchestrator' AND state = 'active'
                     LIMIT 1"
                ),
                [workspace],
                agent_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_agents(&self, workspace: Option<&str>) -> Result<Vec<HubAgent>> {
        self.list_agents_filtered(workspace, false)
    }

    pub fn list_agents_including_terminated(
        &self,
        workspace: Option<&str>,
    ) -> Result<Vec<HubAgent>> {
        self.list_agents_filtered(workspace, true)
    }

    fn list_agents_filtered(
        &self,
        workspace: Option<&str>,
        include_terminated: bool,
    ) -> Result<Vec<HubAgent>> {
        let workspace = workspace.map(normalize_workspace).transpose()?;
        let state_clause = if include_terminated {
            ""
        } else {
            "state != 'terminated'"
        };
        self.store.read(|conn| {
            let sql = match (&workspace, state_clause.is_empty()) {
                (Some(_), true) => format!(
                    "SELECT {AGENT_COLUMNS} FROM hub_agents WHERE workspace = ?1
                     ORDER BY CASE role WHEN 'orchestrator' THEN 0 ELSE 1 END, created_at_ms, name"
                ),
                (Some(_), false) => format!(
                    "SELECT {AGENT_COLUMNS} FROM hub_agents
                     WHERE workspace = ?1 AND {state_clause}
                     ORDER BY CASE role WHEN 'orchestrator' THEN 0 ELSE 1 END, created_at_ms, name"
                ),
                (None, true) => format!(
                    "SELECT {AGENT_COLUMNS} FROM hub_agents
                     ORDER BY workspace, CASE role WHEN 'orchestrator' THEN 0 ELSE 1 END, created_at_ms, name"
                ),
                (None, false) => format!(
                    "SELECT {AGENT_COLUMNS} FROM hub_agents
                     WHERE {state_clause}
                     ORDER BY workspace, CASE role WHEN 'orchestrator' THEN 0 ELSE 1 END, created_at_ms, name"
                ),
            };
            let mut stmt = conn.prepare(&sql)?;
            let mut out = Vec::new();
            if let Some(ws) = &workspace {
                let rows = stmt.query_map([ws], agent_row)?;
                for row in rows {
                    out.push(row?);
                }
            } else {
                let rows = stmt.query_map([], agent_row)?;
                for row in rows {
                    out.push(row?);
                }
            }
            Ok(out)
        })
    }

    pub fn update_agent(&self, id: &str, patch: &HubAgentPatch) -> Result<Option<HubAgent>> {
        let Some(mut current) = self.get_agent(id)? else {
            return Ok(None);
        };
        if let Some(name) = &patch.name {
            current.name = normalize_nonempty(name, "agent name")?;
        }
        if let Some(worker_type) = &patch.worker_type {
            current.worker_type = worker_type.clone();
        }
        if let Some(lifecycle) = patch.lifecycle {
            current.lifecycle = lifecycle;
        }
        if let Some(idle_ttl_secs) = patch.idle_ttl_secs {
            current.idle_ttl_secs = idle_ttl_secs;
        }
        if let Some(terminated_at_ms) = patch.terminated_at_ms {
            current.terminated_at_ms = terminated_at_ms;
        }
        if let Some(def) = &patch.agent_definition {
            current.agent_definition = def.clone();
        }
        if let Some(inst) = &patch.instructions {
            current.instructions = inst.clone();
        }
        if let Some(provider) = &patch.provider {
            current.provider = provider.clone();
        }
        if let Some(model) = &patch.model {
            current.model = model.clone();
        }
        if let Some(mode) = &patch.approval_mode {
            current.approval_mode = normalize_nonempty(mode, "approval mode")?;
        }
        if let Some(profile) = patch.tool_profile {
            current.tool_profile = profile;
        }
        if let Some(tools) = &patch.allowed_tools {
            current.allowed_tools = tools.clone();
        }
        if let Some(perms) = &patch.permissions_yaml {
            current.permissions_yaml = perms.clone();
        }
        if let Some(caps) = &patch.capabilities {
            current.capabilities = caps.clone();
        }
        if let Some(isolation) = patch.workspace_isolation {
            current.workspace_isolation = isolation;
        }
        if let Some(notify) = patch.notify_manager {
            current.notify_manager = notify;
        }
        if let Some(deadline) = patch.run_deadline_secs {
            current.run_deadline_secs = deadline;
        }
        if let Some(cost) = patch.max_cost_usd {
            current.max_cost_usd = cost;
        }
        if let Some(window) = patch.cost_window {
            current.cost_window = window;
        }
        if let Some(conc) = patch.max_concurrency {
            current.max_concurrency = conc;
        }
        if let Some(state) = patch.state {
            current.state = state;
        }
        if let Some(effort) = &patch.effort {
            current.effort = effort.clone();
        }
        if let Some(temperature) = patch.temperature {
            current.temperature = temperature;
        }
        current.updated_at_ms = now_millis();

        let allowed_tools_json = current
            .allowed_tools
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let capabilities_json = current
            .capabilities
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let max_concurrency = current.max_concurrency.map(i64::from);
        let run_deadline_secs = i64::try_from(current.run_deadline_secs)?;
        let idle_ttl_secs = current.idle_ttl_secs.map(i64::try_from).transpose()?;
        let terminated_at_ms = current.terminated_at_ms.map(i64::try_from).transpose()?;
        let updated = i64::try_from(current.updated_at_ms)?;

        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_agents SET
                    name = ?2, worker_type = ?3, lifecycle = ?4, idle_ttl_secs = ?5,
                    terminated_at_ms = ?6, agent_definition = ?7, instructions = ?8, provider = ?9,
                    model = ?10, approval_mode = ?11, tool_profile = ?12, allowed_tools_json = ?13,
                    permissions_yaml = ?14, capabilities_json = ?15, workspace_isolation = ?16,
                    run_deadline_secs = ?17, max_cost_usd = ?18, cost_window = ?19,
                    max_concurrency = ?20, notify_manager = ?21, state = ?22, effort = ?23,
                    temperature = ?24, updated_at_ms = ?25
                 WHERE id = ?1",
                params![
                    id,
                    current.name,
                    current.worker_type,
                    current.lifecycle.as_str(),
                    idle_ttl_secs,
                    terminated_at_ms,
                    current.agent_definition,
                    current.instructions,
                    current.provider,
                    current.model,
                    current.approval_mode,
                    current.tool_profile.as_str(),
                    allowed_tools_json,
                    current.permissions_yaml,
                    capabilities_json,
                    current.workspace_isolation.as_str(),
                    run_deadline_secs,
                    current.max_cost_usd,
                    current.cost_window.as_str(),
                    max_concurrency,
                    current.notify_manager.as_str(),
                    current.state.as_str(),
                    current.effort,
                    current.temperature,
                    updated,
                ],
            )?;
            Ok(())
        })?;

        Ok(Some(current))
    }

    pub fn terminate_agent(&self, id: &str, terminated_at_ms: u64) -> Result<Option<HubAgent>> {
        self.update_agent(
            id,
            &HubAgentPatch {
                state: Some(HubAgentState::Terminated),
                terminated_at_ms: Some(Some(terminated_at_ms)),
                ..HubAgentPatch::default()
            },
        )
    }

    pub fn prune_terminated_agents_without_runs(&self, cutoff_ms: u64) -> Result<usize> {
        let cutoff = i64::try_from(cutoff_ms).unwrap_or(i64::MAX);
        self.store.immediate(|tx| {
            Ok(tx.execute(
                "DELETE FROM hub_agents
                 WHERE state = 'terminated'
                   AND COALESCE(terminated_at_ms, updated_at_ms) < ?1
                   AND id NOT IN (SELECT agent_id FROM hub_runs)
                   AND id NOT IN (
                       SELECT worker_id FROM hub_permission_requests
                       WHERE status IN ('pending_orchestrator', 'escalated')
                   )
                   AND id NOT IN (
                       SELECT worker_id FROM hub_env_requests
                       WHERE status IN ('pending_orchestrator', 'pending_user', 'escalated')
                   )",
                [cutoff],
            )?)
        })
    }

    pub fn set_agent_state(&self, id: &str, state: HubAgentState) -> Result<Option<HubAgent>> {
        self.update_agent(
            id,
            &HubAgentPatch {
                state: Some(state),
                ..HubAgentPatch::default()
            },
        )
    }

    pub fn delete_agent(&self, id: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            let exists: Option<String> = tx
                .query_row("SELECT id FROM hub_agents WHERE id = ?1", [id], |row| {
                    row.get(0)
                })
                .optional()?;
            if exists.is_none() {
                return Ok(false);
            }
            tx.execute(
                "DELETE FROM hub_escalated_questions WHERE session_id IN (SELECT id FROM sessions WHERE agent_id = ?1)",
                [id],
            )?;
            tx.execute(
                "DELETE FROM hub_connector_items WHERE session_id IN (SELECT id FROM sessions WHERE agent_id = ?1)",
                [id],
            )?;
            tx.execute(
                "DELETE FROM hub_connector_items WHERE permission_request_id IN (SELECT id FROM hub_permission_requests WHERE worker_id = ?1)",
                [id],
            )?;
            tx.execute("DELETE FROM hub_runs WHERE agent_id = ?1", [id])?;
            tx.execute("DELETE FROM hub_triggers WHERE agent_id = ?1", [id])?;
            tx.execute("DELETE FROM hub_tasks WHERE orchestrator_id = ?1", [id])?;
            tx.execute("DELETE FROM sessions WHERE agent_id = ?1", [id])?;
            let deleted = tx.execute("DELETE FROM hub_agents WHERE id = ?1", [id])?;
            Ok(deleted != 0)
        })
    }

    pub fn clear_runs_for_agent(&self, agent_id: &str) -> Result<usize> {
        self.store
            .immediate(|tx| Ok(tx.execute("DELETE FROM hub_runs WHERE agent_id = ?1", [agent_id])?))
    }

    pub fn clear_tasks_for_agent(&self, agent_id: &str) -> Result<usize> {
        self.store.immediate(|tx| {
            Ok(tx.execute(
                "DELETE FROM hub_tasks WHERE orchestrator_id = ?1",
                [agent_id],
            )?)
        })
    }

    pub fn clear_sessions_for_agent(&self, agent_id: &str) -> Result<usize> {
        self.store.immediate(|tx| {
            tx.execute(
                "DELETE FROM hub_escalated_questions WHERE session_id IN (SELECT id FROM sessions WHERE agent_id = ?1)",
                [agent_id],
            )?;
            tx.execute(
                "DELETE FROM hub_connector_items WHERE session_id IN (SELECT id FROM sessions WHERE agent_id = ?1)",
                [agent_id],
            )?;
            Ok(tx.execute("DELETE FROM sessions WHERE agent_id = ?1", [agent_id])?)
        })
    }

    pub fn is_session_owned_by_agent(&self, session_id: &str) -> Result<bool> {
        Ok(self.session_owner(session_id)?.is_some())
    }

    pub fn session_owner(&self, session_id: &str) -> Result<Option<String>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT agent_id FROM sessions WHERE id = ?1",
                [session_id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .map(|opt| opt.flatten())
            .map_err(Into::into)
        })
    }

    pub fn attach_session_to_agent(
        &self,
        session_id: &str,
        agent_id: &str,
        external_thread_key: Option<&str>,
    ) -> Result<()> {
        self.store.immediate(|tx| {
            let updated = tx.execute(
                "UPDATE sessions SET agent_id = ?2, external_thread_key = ?3 WHERE id = ?1",
                params![session_id, agent_id, external_thread_key],
            )?;
            ensure!(updated != 0, "session {session_id} not found");
            Ok(())
        })
    }

    pub fn thread_title(&self, session_id: &str) -> Result<Option<String>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare("SELECT title FROM sessions WHERE id = ?1")?;
            let mut rows = stmt.query([session_id])?;
            match rows.next()? {
                Some(row) => Ok(row.get::<_, Option<String>>(0)?),
                None => Ok(None),
            }
        })
    }

    pub fn set_thread_title_if_empty(&self, session_id: &str, title: &str) -> Result<bool> {
        let title = normalize_nonempty(title, "thread title")?;
        self.store.immediate(|tx| {
            let updated = tx.execute(
                "UPDATE sessions SET title = ?2
                 WHERE id = ?1 AND (title IS NULL OR TRIM(title) = '')",
                params![session_id, title],
            )?;
            Ok(updated != 0)
        })
    }

    pub fn default_thread_for_agent(&self, agent_id: &str) -> Result<Option<String>> {
        self.default_thread_for_agent_in(agent_id, None)
    }

    pub fn default_thread_for_agent_in(
        &self,
        agent_id: &str,
        cwd: Option<&str>,
    ) -> Result<Option<String>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id FROM sessions
                 WHERE agent_id = ?1 AND external_thread_key IS NULL AND (?2 IS NULL OR cwd = ?2)
                 ORDER BY updated_at_ms DESC, id
                 LIMIT 1",
                params![agent_id, cwd],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn latest_thread_for_agent(&self, agent_id: &str) -> Result<Option<String>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id FROM sessions
                 WHERE agent_id = ?1
                 ORDER BY updated_at_ms DESC, id
                 LIMIT 1",
                [agent_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn find_thread_by_key(&self, agent_id: &str, thread_key: &str) -> Result<Option<String>> {
        self.store.read(|conn| {
            conn.query_row(
                "SELECT id FROM sessions
                 WHERE agent_id = ?1 AND external_thread_key = ?2
                 LIMIT 1",
                params![agent_id, thread_key],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn session_external_thread_key(&self, session_id: &str) -> Result<Option<String>> {
        let sid = normalize_nonempty(session_id, "session id")?;
        self.store.read(|conn| {
            conn.query_row(
                "SELECT external_thread_key FROM sessions WHERE id = ?1",
                [sid],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()
            .map(|opt| opt.flatten())
            .map_err(Into::into)
        })
    }

    pub fn list_agent_threads(&self, agent_id: &str) -> Result<Vec<HubThreadSummary>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, agent_id, external_thread_key, title, provider, model, approval_mode,
                        created_at_ms, updated_at_ms, effort, temperature
                 FROM sessions
                 WHERE agent_id = ?1
                 ORDER BY updated_at_ms DESC, id",
            )?;
            let rows = stmt.query_map([agent_id], |row| {
                Ok(HubThreadSummary {
                    session_id: row.get(0)?,
                    agent_id: row.get(1)?,
                    external_thread_key: row.get(2)?,
                    title: row.get(3)?,
                    provider: row.get(4)?,
                    model: row.get(5)?,
                    approval_mode: row.get(6)?,
                    effort: row.get(9)?,
                    temperature: row.get(10)?,
                    created_at_ms: u64::try_from(row.get::<_, i64>(7)?).unwrap_or(0),
                    updated_at_ms: u64::try_from(row.get::<_, i64>(8)?).unwrap_or(0),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn delete_thread(&self, session_id: &str) -> Result<bool> {
        let sid = normalize_nonempty(session_id, "session id")?;
        self.store.immediate(|tx| {
            tx.execute(
                "DELETE FROM hub_escalated_questions WHERE session_id = ?1",
                [&sid],
            )?;
            tx.execute(
                "DELETE FROM hub_connector_items WHERE session_id = ?1",
                [&sid],
            )?;
            tx.execute(
                "DELETE FROM hub_permission_requests WHERE session_id = ?1",
                [&sid],
            )?;
            tx.execute("DELETE FROM hub_env_requests WHERE session_id = ?1", [&sid])?;
            tx.execute("DELETE FROM hub_runs WHERE session_id = ?1", [&sid])?;
            Ok(tx.execute("DELETE FROM sessions WHERE id = ?1", [&sid])? > 0)
        })
    }

    pub fn dismiss_failed_run(&self, run_id: &str) -> Result<Option<HubRun>> {
        let rid = normalize_nonempty(run_id, "run id")?;
        let Some(run) = self.get_run(&rid)? else {
            return Ok(None);
        };
        if !matches!(
            run.state,
            HubRunState::Failed | HubRunState::Cancelled | HubRunState::Interrupted
        ) {
            bail!(
                "only failed, cancelled, or interrupted runs can be dismissed (got {})",
                run.state.as_str()
            );
        }
        let now = now_millis() as i64;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_runs
                 SET dismissed_at_ms = COALESCE(dismissed_at_ms, ?2)
                 WHERE id = ?1",
                params![&rid, now],
            )?;
            Ok(())
        })?;
        self.get_run(&rid)
    }

    pub fn delete_finished_run(&self, run_id: &str) -> Result<bool> {
        let rid = normalize_nonempty(run_id, "run id")?;
        let Some(run) = self.get_run(&rid)? else {
            return Ok(false);
        };
        if !matches!(
            run.state,
            HubRunState::Done
                | HubRunState::Failed
                | HubRunState::Cancelled
                | HubRunState::Interrupted
        ) {
            bail!("cannot clear an active run");
        }
        self.store
            .immediate(|tx| Ok(tx.execute("DELETE FROM hub_runs WHERE id = ?1", [&rid])? > 0))
    }

    pub fn delete_finished_runs_for_workspace(&self, workspace: &str) -> Result<usize> {
        let workspace = normalize_workspace(workspace)?;
        self.store.immediate(|tx| {
            Ok(tx.execute(
                "DELETE FROM hub_runs
                 WHERE agent_id IN (SELECT id FROM hub_agents WHERE workspace = ?1)
                   AND state IN ('done', 'failed', 'cancelled', 'interrupted')",
                [workspace],
            )?)
        })
    }

    pub fn list_active_run_session_ids(&self, workspace: &str) -> Result<HashSet<String>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT session_id FROM hub_runs
                 WHERE agent_id IN (SELECT id FROM hub_agents WHERE workspace = ?1)
                   AND state IN ('queued', 'running', 'parked')",
            )?;
            let rows = stmt.query_map([workspace], |row| row.get::<_, String>(0))?;
            let mut out = HashSet::new();
            for row in rows {
                out.insert(row?);
            }
            Ok(out)
        })
    }

    pub fn update_thread_model(&self, session_id: &str, provider: &str, model: &str) -> Result<()> {
        let sid = normalize_nonempty(session_id, "session id")?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE sessions SET provider = ?1, model = ?2, updated_at_ms = ?3 WHERE id = ?4",
                rusqlite::params![provider, model, i64::try_from(now_millis())?, sid],
            )?;
            Ok(())
        })
    }

    pub fn create_run(&self, draft: &NewHubRun) -> Result<HubRun> {
        let id = new_id()?;
        let now = now_millis();
        let ts = i64::try_from(now)?;
        let depth = i64::from(draft.chain_depth);
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_runs (
                    id, agent_id, trigger_id, task_id, parent_run_id, session_id,
                    prompt, origin, state, started_at_ms, last_event_at_ms, chain_depth
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    id,
                    draft.agent_id,
                    draft.trigger_id,
                    draft.task_id,
                    draft.parent_run_id,
                    draft.session_id,
                    draft.prompt,
                    draft.origin.as_str(),
                    draft.state.as_str(),
                    ts,
                    ts,
                    depth,
                ],
            )?;
            Ok(())
        })?;
        self.get_run(&id)?
            .ok_or_else(|| anyhow::anyhow!("created run {id} vanished"))
    }

    pub fn update_run_prompt(&self, id: &str, prompt: &str) -> Result<bool> {
        let updated = self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_runs SET prompt = ?2 WHERE id = ?1",
                params![id, prompt],
            )
            .map_err(Into::into)
        })?;
        Ok(updated > 0)
    }

    pub fn update_run_state(
        &self,
        id: &str,
        state: HubRunState,
        parked_reason: Option<HubParkedReason>,
        est_cost_usd: Option<f64>,
        error: Option<&str>,
    ) -> Result<Option<HubRun>> {
        let now = i64::try_from(now_millis())?;
        let ended_at = matches!(
            state,
            HubRunState::Done
                | HubRunState::Failed
                | HubRunState::Cancelled
                | HubRunState::Interrupted
        )
        .then_some(now);
        let updated = self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_runs SET
                    state = ?2,
                    parked_reason = ?3,
                    ended_at_ms = COALESCE(?4, ended_at_ms),
                    last_event_at_ms = ?5,
                    est_cost_usd = COALESCE(?6, est_cost_usd),
                    error = COALESCE(?7, error)
                 WHERE id = ?1",
                params![
                    id,
                    state.as_str(),
                    parked_reason.map(HubParkedReason::as_str),
                    ended_at,
                    now,
                    est_cost_usd,
                    error,
                ],
            )
            .map_err(Into::into)
        })?;
        if updated == 0 {
            return Ok(None);
        }
        self.get_run(id)
    }

    pub fn get_run(&self, id: &str) -> Result<Option<HubRun>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!("SELECT {RUN_COLUMNS} FROM hub_runs WHERE id = ?1"),
                [id],
                run_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_runs(
        &self,
        workspace: Option<&str>,
        agent_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HubRun>> {
        let workspace = workspace.map(normalize_workspace).transpose()?;
        let limit = i64::try_from(limit.clamp(1, 500))?;
        self.store.read(|conn| {
            let mut out = Vec::new();
            match (workspace.as_deref(), agent_id) {
                (Some(ws), Some(aid)) => {
                    let mut stmt = conn.prepare(&format!(
                        "SELECT {RUN_PREFIXED_COLUMNS} FROM hub_runs r
                         JOIN hub_agents a ON a.id = r.agent_id
                         WHERE a.workspace = ?1 AND r.agent_id = ?2
                         ORDER BY r.started_at_ms DESC, r.id LIMIT ?3"
                    ))?;
                    let rows = stmt.query_map(params![ws, aid, limit], run_row)?;
                    for row in rows {
                        out.push(row?);
                    }
                }
                (Some(ws), None) => {
                    let mut stmt = conn.prepare(&format!(
                        "SELECT {RUN_PREFIXED_COLUMNS} FROM hub_runs r
                         JOIN hub_agents a ON a.id = r.agent_id
                         WHERE a.workspace = ?1
                         ORDER BY r.started_at_ms DESC, r.id LIMIT ?2"
                    ))?;
                    let rows = stmt.query_map(params![ws, limit], run_row)?;
                    for row in rows {
                        out.push(row?);
                    }
                }
                (None, Some(aid)) => {
                    let mut stmt = conn.prepare(&format!(
                        "SELECT {RUN_COLUMNS} FROM hub_runs
                         WHERE agent_id = ?1
                         ORDER BY started_at_ms DESC, id LIMIT ?2"
                    ))?;
                    let rows = stmt.query_map(params![aid, limit], run_row)?;
                    for row in rows {
                        out.push(row?);
                    }
                }
                (None, None) => {
                    let mut stmt = conn.prepare(&format!(
                        "SELECT {RUN_COLUMNS} FROM hub_runs
                         ORDER BY started_at_ms DESC, id LIMIT ?1"
                    ))?;
                    let rows = stmt.query_map(params![limit], run_row)?;
                    for row in rows {
                        out.push(row?);
                    }
                }
            }
            Ok(out)
        })
    }

    pub fn list_runs_for_session(&self, session_id: &str, limit: usize) -> Result<Vec<HubRun>> {
        let limit = i64::try_from(limit.clamp(1, 500))?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {RUN_COLUMNS} FROM hub_runs
                 WHERE session_id = ?1
                 ORDER BY started_at_ms DESC, id LIMIT ?2"
            ))?;
            let rows = stmt.query_map(params![session_id, limit], run_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn search_runs(&self, query: &HubRunQuery) -> Result<Vec<HubRun>> {
        let (sql, args) = build_run_query(query, true)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), run_row)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn count_runs(&self, query: &HubRunQuery) -> Result<usize> {
        let (sql, args) = build_run_query(query, false)?;
        let sql = format!("SELECT COUNT(*) FROM ({sql})");
        self.store.read(|conn| {
            let count: i64 =
                conn.query_row(&sql, rusqlite::params_from_iter(args.iter()), |row| {
                    row.get(0)
                })?;
            Ok(usize::try_from(count).unwrap_or(0))
        })
    }

    pub fn summarize_runs(&self, query: &HubRunQuery) -> Result<HubRunSummary> {
        let (sql, args) = build_run_query(query, false)?;
        let mut by_state = std::collections::BTreeMap::<String, usize>::new();
        let mut by_origin = std::collections::BTreeMap::<String, usize>::new();
        let mut by_agent = std::collections::BTreeMap::<String, HubRunSummaryBucket>::new();
        let mut total = 0;
        let mut cost_total = 0.0;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT state, origin, agent_id, COUNT(*), COALESCE(SUM(est_cost_usd), 0.0)
                 FROM ({sql}) GROUP BY state, origin, agent_id"
            ))?;
            let mut rows = stmt.query(rusqlite::params_from_iter(args.iter()))?;
            while let Some(row) = rows.next()? {
                let state: String = row.get(0)?;
                let count = usize::try_from(row.get::<_, i64>(3)?)?;
                let cost: f64 = row.get(4)?;
                let bucket = by_agent.entry(row.get(2)?).or_default();
                if matches!(state.as_str(), "failed" | "interrupted" | "cancelled") {
                    bucket.failed += count;
                }
                bucket.runs += count;
                bucket.cost_usd += cost;
                *by_state.entry(state).or_default() += count;
                *by_origin.entry(row.get(1)?).or_default() += count;
                total += count;
                cost_total += cost;
            }
            Ok(())
        })?;
        Ok(HubRunSummary {
            total,
            sampled: total,
            cost_usd: cost_total,
            by_state: by_state
                .into_iter()
                .map(|(state, count)| HubRunCount {
                    key: state.to_string(),
                    count,
                })
                .collect(),
            by_origin: by_origin
                .into_iter()
                .map(|(origin, count)| HubRunCount {
                    key: origin.to_string(),
                    count,
                })
                .collect(),
            by_agent: by_agent
                .into_iter()
                .map(|(agent_id, bucket)| HubRunAgentSummary {
                    agent_id,
                    runs: bucket.runs,
                    failed: bucket.failed,
                    cost_usd: bucket.cost_usd,
                })
                .collect(),
        })
    }

    pub fn prune_finished_runs_before(&self, cutoff_ms: u64) -> Result<usize> {
        let cutoff = i64::try_from(cutoff_ms).unwrap_or(i64::MAX);
        self.store.immediate(|tx| {
            Ok(tx.execute(
                "DELETE FROM hub_runs
                 WHERE state IN ('done', 'failed', 'cancelled', 'interrupted')
                   AND COALESCE(ended_at_ms, started_at_ms) < ?1
                   AND id NOT IN (SELECT run_id FROM hub_ingress WHERE run_id IS NOT NULL)",
                [cutoff],
            )?)
        })
    }

    pub fn list_runs_by_states(&self, states: &[HubRunState]) -> Result<Vec<HubRun>> {
        if states.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = (1..=states.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT {RUN_COLUMNS} FROM hub_runs
             WHERE state IN ({placeholders})
             ORDER BY started_at_ms DESC, id"
        );
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let values: Vec<&str> = states.iter().map(|state| state.as_str()).collect();
            let rows = stmt.query_map(rusqlite::params_from_iter(values), run_row)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn reconcile_interrupted_runs(&self, error: &str) -> Result<Vec<HubRun>> {
        let now = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            let mut select = tx.prepare(
                "SELECT id FROM hub_runs
                 WHERE state IN ('running', 'parked')
                 ORDER BY started_at_ms, id",
            )?;
            let ids = select
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(select);
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            tx.execute(
                "UPDATE hub_runs SET
                    state = 'interrupted',
                    parked_reason = NULL,
                    ended_at_ms = ?1,
                    last_event_at_ms = ?1,
                    error = ?2
                 WHERE state IN ('running', 'parked')",
                params![now, error],
            )?;
            let mut out = Vec::with_capacity(ids.len());
            for id in ids {
                let run = tx.query_row(
                    &format!("SELECT {RUN_COLUMNS} FROM hub_runs WHERE id = ?1"),
                    [&id],
                    run_row,
                )?;
                out.push(run);
            }
            Ok(out)
        })
    }

    pub fn list_queued_runs(&self) -> Result<Vec<HubRun>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {RUN_COLUMNS} FROM hub_runs WHERE state = 'queued'
                 ORDER BY started_at_ms, id"
            ))?;
            let rows = stmt.query_map([], run_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn touch_run_event(&self, id: &str, est_cost_usd: Option<f64>) -> Result<()> {
        let now = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_runs SET
                    last_event_at_ms = ?2,
                    est_cost_usd = COALESCE(?3, est_cost_usd)
                 WHERE id = ?1",
                params![id, now, est_cost_usd],
            )?;
            Ok(())
        })
    }

    pub fn latest_run_for_session(&self, session_id: &str) -> Result<Option<HubRun>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!(
                    "SELECT {RUN_COLUMNS} FROM hub_runs
                     WHERE session_id = ?1
                     ORDER BY started_at_ms DESC, id DESC LIMIT 1"
                ),
                [session_id],
                run_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_all_agent_sessions(&self) -> Result<Vec<(String, String, String)>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT s.id, a.id, a.workspace
                 FROM sessions s
                 JOIN hub_agents a ON a.id = s.agent_id
                 ORDER BY s.updated_at_ms DESC, s.id",
            )?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn create_trigger(&self, draft: &NewHubTrigger) -> Result<HubTrigger> {
        let id = new_id()?;
        let spec = if draft.kind == HubTriggerKind::Webhook {
            id.as_str()
        } else {
            draft.spec.as_str()
        };
        let now = now_millis();
        let ts = i64::try_from(now)?;
        let next_fire = draft.next_fire_ms.map(i64::try_from).transpose()?;
        let agent_id_sql: Option<&str> = {
            let trimmed = draft.agent_id.trim();
            (!trimmed.is_empty()).then_some(trimmed)
        };
        let workspace_sql = draft
            .workspace
            .as_deref()
            .map(normalize_workspace)
            .transpose()?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_triggers (
                    id, agent_id, workspace, target_worker_type, kind, spec, auth_mode, prompt,
                    enabled, next_fire_ms, timezone, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    id,
                    agent_id_sql,
                    workspace_sql,
                    draft.target_worker_type,
                    draft.kind.as_str(),
                    spec,
                    draft.auth_mode.as_str(),
                    draft.prompt,
                    i64::from(draft.enabled),
                    next_fire,
                    draft.timezone,
                    ts,
                    ts,
                ],
            )?;
            Ok(())
        })?;
        self.store.read(|conn| {
            conn.query_row(
                &format!("SELECT {TRIGGER_COLUMNS} FROM hub_triggers WHERE id = ?1"),
                [&id],
                trigger_row,
            )
            .map_err(Into::into)
        })
    }

    pub fn list_triggers(&self, agent_id: Option<&str>) -> Result<Vec<HubTrigger>> {
        self.store.read(|conn| {
            let mut out = Vec::new();
            if let Some(aid) = agent_id {
                let mut stmt = conn.prepare(&format!(
                    "SELECT {TRIGGER_COLUMNS} FROM hub_triggers WHERE agent_id = ?1 ORDER BY created_at_ms"
                ))?;
                let rows = stmt.query_map([aid], trigger_row)?;
                for row in rows {
                    out.push(row?);
                }
            } else {
                let mut stmt = conn.prepare(&format!(
                    "SELECT {TRIGGER_COLUMNS} FROM hub_triggers ORDER BY created_at_ms"
                ))?;
                let rows = stmt.query_map([], trigger_row)?;
                for row in rows {
                    out.push(row?);
                }
            }
            Ok(out)
        })
    }

    pub fn get_trigger(&self, id: &str) -> Result<Option<HubTrigger>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!("SELECT {TRIGGER_COLUMNS} FROM hub_triggers WHERE id = ?1"),
                [id],
                trigger_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn list_triggers_for_workspace(&self, workspace: &str) -> Result<Vec<HubTrigger>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {TRIGGER_PREFIXED_COLUMNS} FROM hub_triggers t
                 LEFT JOIN hub_agents a ON a.id = t.agent_id
                 WHERE t.workspace = ?1 OR a.workspace = ?1
                 ORDER BY t.created_at_ms, t.id"
            ))?;
            let rows = stmt.query_map([workspace], trigger_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn set_trigger_enabled(
        &self,
        id: &str,
        enabled: bool,
        next_fire_ms: Option<u64>,
    ) -> Result<Option<HubTrigger>> {
        let now = i64::try_from(now_millis())?;
        let next_fire = next_fire_ms.map(i64::try_from).transpose()?;
        let updated = self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_triggers SET
                    enabled = ?2,
                    next_fire_ms = COALESCE(?3, next_fire_ms),
                    updated_at_ms = ?4
                 WHERE id = ?1",
                params![id, i64::from(enabled), next_fire, now],
            )
            .map_err(Into::into)
        })?;
        if updated == 0 {
            return Ok(None);
        }
        self.get_trigger(id)
    }

    pub fn update_trigger(&self, id: &str, patch: &HubTriggerPatch) -> Result<Option<HubTrigger>> {
        let Some(existing) = self.get_trigger(id)? else {
            return Ok(None);
        };
        let agent_id_owned = patch
            .agent_id
            .as_deref()
            .unwrap_or(&existing.agent_id)
            .to_string();
        let agent_id_sql = (!agent_id_owned.trim().is_empty()).then_some(agent_id_owned.as_str());
        let target_worker_type = match &patch.target_worker_type {
            Some(opt) => opt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
            None => existing.target_worker_type.clone(),
        };
        let spec = patch.spec.as_deref().unwrap_or(&existing.spec).to_string();
        let timezone = match &patch.timezone {
            Some(opt) => opt.clone(),
            None => existing.timezone.clone(),
        };
        let prompt = patch
            .prompt
            .as_deref()
            .unwrap_or(&existing.prompt)
            .to_string();
        let next_fire_ms = match patch.next_fire_ms {
            Some(opt) => opt,
            None => existing.next_fire_ms,
        };
        let next_fire_sql = next_fire_ms.map(i64::try_from).transpose()?;
        let now = i64::try_from(now_millis())?;
        let updated = self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_triggers SET
                    agent_id = ?2,
                    target_worker_type = ?3,
                    spec = ?4,
                    timezone = ?5,
                    prompt = ?6,
                    next_fire_ms = ?7,
                    updated_at_ms = ?8
                 WHERE id = ?1",
                params![
                    id,
                    agent_id_sql,
                    target_worker_type,
                    spec,
                    timezone,
                    prompt,
                    next_fire_sql,
                    now
                ],
            )
            .map_err(Into::into)
        })?;
        if updated == 0 {
            return Ok(None);
        }
        self.get_trigger(id)
    }

    pub fn delete_trigger(&self, id: &str) -> Result<bool> {
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_runs SET trigger_id = NULL WHERE trigger_id = ?1",
                [id],
            )?;
            let deleted = tx.execute("DELETE FROM hub_triggers WHERE id = ?1", [id])?;
            Ok(deleted != 0)
        })
    }

    pub fn create_task(&self, draft: &NewHubTask) -> Result<HubTask> {
        let workspace = normalize_workspace(&draft.workspace)?;
        let title = normalize_nonempty(&draft.title, "task title")?;
        let id = new_id()?;
        let now = now_millis();
        let ts = i64::try_from(now)?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_tasks (
                    id, workspace, orchestrator_id, title, goal, status,
                    assigned_agent_id, active_run_id, summary, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    id,
                    workspace,
                    draft.orchestrator_id,
                    title,
                    draft.goal,
                    draft.status.as_str(),
                    draft.assigned_agent_id,
                    draft.active_run_id,
                    draft.summary,
                    ts,
                    ts,
                ],
            )?;
            Ok(())
        })?;
        self.store.read(|conn| {
            conn.query_row(
                &format!("SELECT {TASK_COLUMNS} FROM hub_tasks WHERE id = ?1"),
                [&id],
                task_row,
            )
            .map_err(Into::into)
        })
    }

    pub fn list_tasks(&self, workspace: &str) -> Result<Vec<HubTask>> {
        let workspace = normalize_workspace(workspace)?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {TASK_COLUMNS} FROM hub_tasks
                 WHERE workspace = ?1 ORDER BY updated_at_ms DESC, id"
            ))?;
            let rows = stmt.query_map([workspace], task_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn list_tasks_by_active_run(&self, run_id: &str) -> Result<Vec<HubTask>> {
        let run_id = normalize_nonempty(run_id, "run id")?;
        self.store.read(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {TASK_COLUMNS} FROM hub_tasks WHERE active_run_id = ?1 ORDER BY id"
            ))?;
            let rows = stmt.query_map([run_id], task_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn get_task(&self, id: &str) -> Result<Option<HubTask>> {
        self.store.read(|conn| {
            conn.query_row(
                &format!("SELECT {TASK_COLUMNS} FROM hub_tasks WHERE id = ?1"),
                [id],
                task_row,
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn update_task(&self, id: &str, patch: &HubTaskPatch) -> Result<Option<HubTask>> {
        let Some(mut current) = self.get_task(id)? else {
            return Ok(None);
        };
        if let Some(title) = &patch.title {
            current.title = normalize_nonempty(title, "task title")?;
        }
        if let Some(goal) = &patch.goal {
            current.goal = goal.clone();
        }
        if let Some(status) = patch.status {
            current.status = status;
        }
        if let Some(agent_id) = &patch.assigned_agent_id {
            current.assigned_agent_id = agent_id.clone();
        }
        if let Some(run_id) = &patch.active_run_id {
            current.active_run_id = run_id.clone();
        }
        if let Some(summary) = &patch.summary {
            current.summary = summary.clone();
        }
        let now = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_tasks SET
                    title = ?2, goal = ?3, status = ?4, assigned_agent_id = ?5,
                    active_run_id = ?6, summary = ?7, updated_at_ms = ?8
                 WHERE id = ?1",
                params![
                    id,
                    current.title,
                    current.goal,
                    current.status.as_str(),
                    current.assigned_agent_id,
                    current.active_run_id,
                    current.summary,
                    now,
                ],
            )?;
            Ok(())
        })?;
        self.get_task(id)
    }

    pub fn delete_task(&self, id: &str) -> Result<bool> {
        let id = normalize_nonempty(id, "task id")?;
        self.store
            .immediate(|tx| Ok(tx.execute("DELETE FROM hub_tasks WHERE id = ?1", [id])? > 0))
    }

    pub fn set_workspace_link(
        &self,
        from_workspace: &str,
        to_workspace: &str,
        enabled: bool,
    ) -> Result<HubWorkspaceLink> {
        let from_workspace = normalize_workspace(from_workspace)?;
        let to_workspace = normalize_workspace(to_workspace)?;
        ensure!(
            from_workspace != to_workspace,
            "workspace link cannot target the same workspace"
        );
        let now = now_millis();
        let ts = i64::try_from(now)?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_workspace_links (from_workspace, to_workspace, enabled, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(from_workspace, to_workspace) DO UPDATE SET enabled = excluded.enabled",
                params![from_workspace, to_workspace, i64::from(enabled), ts],
            )?;
            Ok(())
        })?;
        self.store.read(|conn| {
            conn.query_row(
                "SELECT from_workspace, to_workspace, enabled, created_at_ms
                 FROM hub_workspace_links WHERE from_workspace = ?1 AND to_workspace = ?2",
                params![from_workspace, to_workspace],
                link_row,
            )
            .map_err(Into::into)
        })
    }

    pub fn list_workspace_links(&self) -> Result<Vec<HubWorkspaceLink>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT from_workspace, to_workspace, enabled, created_at_ms
                 FROM hub_workspace_links ORDER BY from_workspace, to_workspace",
            )?;
            let rows = stmt.query_map([], link_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(Into::into)
        })
    }

    pub fn is_workspace_link_enabled(
        &self,
        from_workspace: &str,
        to_workspace: &str,
    ) -> Result<bool> {
        let from_workspace = normalize_workspace(from_workspace)?;
        let to_workspace = normalize_workspace(to_workspace)?;
        self.store.read(|conn| {
            let enabled: Option<i64> = conn
                .query_row(
                    "SELECT enabled FROM hub_workspace_links
                     WHERE from_workspace = ?1 AND to_workspace = ?2",
                    params![from_workspace, to_workspace],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(enabled.is_some_and(|v| v != 0))
        })
    }

    pub fn delete_workspace_link(&self, from_workspace: &str, to_workspace: &str) -> Result<bool> {
        let from_workspace = normalize_workspace(from_workspace)?;
        let to_workspace = normalize_workspace(to_workspace)?;
        self.store.immediate(|tx| {
            let removed = tx.execute(
                "DELETE FROM hub_workspace_links
                 WHERE from_workspace = ?1 AND to_workspace = ?2",
                params![from_workspace, to_workspace],
            )?;
            Ok(removed > 0)
        })
    }

    pub fn mark_question_escalated(
        &self,
        session_id: &str,
        request_id: &str,
        workspace: &str,
    ) -> Result<()> {
        let workspace = normalize_workspace(workspace)?;
        let ts = i64::try_from(now_millis())?;
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO hub_escalated_questions (session_id, request_id, workspace, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(session_id, request_id) DO NOTHING",
                params![session_id, request_id, workspace, ts],
            )?;
            Ok(())
        })
    }

    pub fn is_question_escalated(&self, session_id: &str, request_id: &str) -> Result<bool> {
        self.store.read(|conn| {
            let found: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM hub_escalated_questions WHERE session_id = ?1 AND request_id = ?2",
                    params![session_id, request_id],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(found.is_some())
        })
    }

    pub fn clear_question_escalation(&self, session_id: &str, request_id: &str) -> Result<()> {
        self.store.immediate(|tx| {
            tx.execute(
                "DELETE FROM hub_escalated_questions WHERE session_id = ?1 AND request_id = ?2",
                params![session_id, request_id],
            )?;
            Ok(())
        })
    }

    pub fn check_ingress(
        &self,
        kind: &str,
        source_id: &str,
        event_key: &str,
        payload_hash: &str,
    ) -> Result<Option<IngressAcceptance>> {
        let existing: Option<(String, String, Option<String>, String)> =
            self.store.read(|conn| {
                conn.query_row(
                    "SELECT payload_hash, state, run_id, id FROM hub_ingress
                 WHERE kind = ?1 AND source_id = ?2 AND event_key = ?3",
                    params![kind, source_id, event_key],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()
                .map_err(Into::into)
            })?;
        let Some((stored_hash, state, run_id, ingress_id)) = existing else {
            return Ok(None);
        };
        if stored_hash != payload_hash {
            return Ok(Some(IngressAcceptance {
                outcome: IngressOutcome::KeyReused { ingress_id },
                run: None,
            }));
        }
        let run = match &run_id {
            Some(id) => self.get_run(id)?,
            None => None,
        };
        Ok(Some(IngressAcceptance {
            outcome: IngressOutcome::Duplicate {
                ingress_id,
                state,
                run_id,
            },
            run,
        }))
    }

    pub fn accept_ingress(&self, draft: &NewHubIngress) -> Result<IngressAcceptance> {
        let now = now_millis();
        let ts = i64::try_from(now)?;
        let run_id = new_id()?;
        let ingress_id = new_id()?;
        let outcome = self.store.immediate(|tx| {
            let existing: Option<(String, String, Option<String>, String)> = tx
                .query_row(
                    "SELECT payload_hash, state, run_id, id FROM hub_ingress
                     WHERE kind = ?1 AND source_id = ?2 AND event_key = ?3",
                    params![draft.kind, draft.source_id, draft.event_key],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?;
            if let Some((payload_hash, state, existing_run_id, existing_id)) = existing {
                if payload_hash != draft.payload_hash {
                    return Ok(IngressOutcome::KeyReused {
                        ingress_id: existing_id,
                    });
                }
                return Ok(IngressOutcome::Duplicate {
                    ingress_id: existing_id,
                    state,
                    run_id: existing_run_id,
                });
            }
            tx.execute(
                "INSERT INTO hub_runs (
                    id, agent_id, trigger_id, task_id, parent_run_id, session_id,
                    prompt, origin, state, started_at_ms, last_event_at_ms, chain_depth
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    run_id,
                    draft.run.agent_id,
                    draft.run.trigger_id,
                    draft.run.task_id,
                    draft.run.parent_run_id,
                    draft.run.session_id,
                    draft.run.prompt,
                    draft.run.origin.as_str(),
                    draft.run.state.as_str(),
                    ts,
                    ts,
                    i64::from(draft.run.chain_depth),
                ],
            )?;
            tx.execute(
                "INSERT INTO hub_ingress (
                    id, kind, source_id, event_key, payload_hash, run_id, state,
                    created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    ingress_id,
                    draft.kind,
                    draft.source_id,
                    draft.event_key,
                    draft.payload_hash,
                    run_id,
                    INGRESS_STATE_ACCEPTED,
                    ts,
                    ts,
                ],
            )?;
            Ok(IngressOutcome::Accepted { ingress_id, run_id })
        })?;
        let run = match &outcome {
            IngressOutcome::Accepted { run_id, .. } => self.get_run(run_id)?,
            IngressOutcome::Duplicate { run_id, .. } => match run_id {
                Some(id) => self.get_run(id)?,
                None => None,
            },
            IngressOutcome::KeyReused { .. } => None,
        };
        Ok(IngressAcceptance { outcome, run })
    }

    pub fn mark_ingress_dispatched(&self, ingress_id: &str) -> Result<bool> {
        let ts = i64::try_from(now_millis())?;
        let updated = self.store.immediate(|tx| {
            tx.execute(
                "UPDATE hub_ingress SET state = ?2, updated_at_ms = ?3 WHERE id = ?1",
                params![ingress_id, INGRESS_STATE_DISPATCHED, ts],
            )
            .map_err(Into::into)
        })?;
        Ok(updated > 0)
    }

    pub fn prune_ingress_before(&self, cutoff_ms: u64) -> Result<usize> {
        let cutoff = i64::try_from(cutoff_ms)?;
        self.store.immediate(|tx| {
            Ok(tx.execute("DELETE FROM hub_ingress WHERE created_at_ms < ?1", [cutoff])?)
        })
    }
}

pub const INGRESS_STATE_ACCEPTED: &str = "accepted";
pub const INGRESS_STATE_DISPATCHED: &str = "dispatched";

#[derive(Clone, Debug, PartialEq)]
pub struct NewHubIngress {
    pub kind: String,
    pub source_id: String,
    pub event_key: String,
    pub payload_hash: String,
    pub run: NewHubRun,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IngressOutcome {
    Accepted {
        ingress_id: String,
        run_id: String,
    },
    Duplicate {
        ingress_id: String,
        state: String,
        run_id: Option<String>,
    },
    KeyReused {
        ingress_id: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct IngressAcceptance {
    pub outcome: IngressOutcome,
    pub run: Option<HubRun>,
}

const AGENT_COLUMNS: &str = "id, name, workspace, role, worker_type, lifecycle, state, \
    idle_ttl_secs, terminated_at_ms, managed_by, agent_definition, instructions, provider, model, \
    approval_mode, tool_profile, allowed_tools_json, permissions_yaml, capabilities_json, \
    workspace_isolation, notify_manager, run_deadline_secs, max_cost_usd, cost_window, \
    max_concurrency, effort, temperature, created_at_ms, updated_at_ms";

const TRIGGER_COLUMNS: &str = "id, agent_id, workspace, target_worker_type, kind, spec, \
    auth_mode, prompt, enabled, next_fire_ms, timezone, created_at_ms, updated_at_ms";

const TRIGGER_PREFIXED_COLUMNS: &str = "t.id, t.agent_id, t.workspace, t.target_worker_type, \
    t.kind, t.spec, t.auth_mode, t.prompt, t.enabled, t.next_fire_ms, t.timezone, \
    t.created_at_ms, t.updated_at_ms";

const TASK_COLUMNS: &str = "id, workspace, orchestrator_id, title, goal, status, \
    assigned_agent_id, active_run_id, summary, created_at_ms, updated_at_ms";

const RUN_COLUMNS: &str = "id, agent_id, trigger_id, task_id, parent_run_id, session_id, \
    prompt, origin, state, parked_reason, started_at_ms, ended_at_ms, last_event_at_ms, \
    est_cost_usd, error, chain_depth, dismissed_at_ms";

const RUN_PREFIXED_COLUMNS: &str = "r.id, r.agent_id, r.trigger_id, r.task_id, r.parent_run_id, \
    r.session_id, r.prompt, r.origin, r.state, r.parked_reason, r.started_at_ms, r.ended_at_ms, \
    r.last_event_at_ms, r.est_cost_usd, r.error, r.chain_depth, r.dismissed_at_ms";

pub(crate) fn sql_conv_error(col: usize, err: anyhow::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        col,
        rusqlite::types::Type::Text,
        Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            err.to_string(),
        )),
    )
}

fn agent_row(row: &Row<'_>) -> rusqlite::Result<HubAgent> {
    let role_raw: String = row.get(3)?;
    let lifecycle_raw: String = row.get(5)?;
    let state_raw: String = row.get(6)?;
    let profile_raw: String = row.get(15)?;
    let allowed_raw: Option<String> = row.get(16)?;
    let caps_raw: Option<String> = row.get(18)?;
    let iso_raw: String = row.get(19)?;
    let notify_raw: String = row.get(20)?;
    let window_raw: String = row.get(23)?;
    let allowed_tools = allowed_raw
        .map(|json| serde_json::from_str::<Vec<String>>(&json))
        .transpose()
        .map_err(|err| sql_conv_error(16, err.into()))?;
    let capabilities = caps_raw
        .map(|json| serde_json::from_str::<HubAgentCapabilities>(&json))
        .transpose()
        .map_err(|err| sql_conv_error(18, err.into()))?;

    Ok(HubAgent {
        id: row.get(0)?,
        name: row.get(1)?,
        workspace: row.get(2)?,
        role: HubAgentRole::parse(&role_raw).map_err(|err| sql_conv_error(3, err))?,
        worker_type: row.get(4)?,
        lifecycle: HubAgentLifecycle::parse(&lifecycle_raw)
            .map_err(|err| sql_conv_error(5, err))?,
        state: HubAgentState::parse(&state_raw).map_err(|err| sql_conv_error(6, err))?,
        idle_ttl_secs: row
            .get::<_, Option<i64>>(7)?
            .and_then(|v| u64::try_from(v).ok()),
        terminated_at_ms: row
            .get::<_, Option<i64>>(8)?
            .and_then(|v| u64::try_from(v).ok()),
        managed_by: row.get(9)?,
        agent_definition: row.get(10)?,
        instructions: row.get(11)?,
        provider: row.get(12)?,
        model: row.get(13)?,
        approval_mode: row.get(14)?,
        tool_profile: HubToolProfile::parse(&profile_raw).map_err(|err| sql_conv_error(15, err))?,
        allowed_tools,
        permissions_yaml: row.get(17)?,
        capabilities,
        workspace_isolation: HubWorkspaceIsolation::parse(&iso_raw)
            .map_err(|err| sql_conv_error(19, err))?,
        notify_manager: HubNotifyMode::parse(&notify_raw).map_err(|err| sql_conv_error(20, err))?,
        run_deadline_secs: u64::try_from(row.get::<_, i64>(21)?).unwrap_or(0),
        max_cost_usd: row.get(22)?,
        cost_window: HubCostWindow::parse(&window_raw).map_err(|err| sql_conv_error(23, err))?,
        max_concurrency: row
            .get::<_, Option<i64>>(24)?
            .and_then(|v| u32::try_from(v).ok()),
        effort: row.get(25)?,
        temperature: row.get(26)?,
        created_at_ms: u64::try_from(row.get::<_, i64>(27)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(28)?).unwrap_or(0),
    })
}

fn trigger_row(row: &Row<'_>) -> rusqlite::Result<HubTrigger> {
    let kind_raw: String = row.get(4)?;
    let auth_raw: String = row.get(6)?;
    Ok(HubTrigger {
        id: row.get(0)?,
        agent_id: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
        workspace: row.get(2)?,
        target_worker_type: row.get(3)?,
        kind: HubTriggerKind::parse(&kind_raw).map_err(|err| sql_conv_error(4, err))?,
        spec: row.get(5)?,
        auth_mode: HubWebhookAuthMode::parse(&auth_raw).map_err(|err| sql_conv_error(6, err))?,
        prompt: row.get(7)?,
        enabled: row.get::<_, i64>(8)? != 0,
        next_fire_ms: row
            .get::<_, Option<i64>>(9)?
            .and_then(|v| u64::try_from(v).ok()),
        timezone: row.get(10)?,
        created_at_ms: u64::try_from(row.get::<_, i64>(11)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(12)?).unwrap_or(0),
    })
}

fn task_row(row: &Row<'_>) -> rusqlite::Result<HubTask> {
    let status_raw: String = row.get(5)?;
    Ok(HubTask {
        id: row.get(0)?,
        workspace: row.get(1)?,
        orchestrator_id: row.get(2)?,
        title: row.get(3)?,
        goal: row.get(4)?,
        status: HubTaskStatus::parse(&status_raw).map_err(|err| sql_conv_error(5, err))?,
        assigned_agent_id: row.get(6)?,
        active_run_id: row.get(7)?,
        summary: row.get(8)?,
        created_at_ms: u64::try_from(row.get::<_, i64>(9)?).unwrap_or(0),
        updated_at_ms: u64::try_from(row.get::<_, i64>(10)?).unwrap_or(0),
    })
}

fn run_row(row: &Row<'_>) -> rusqlite::Result<HubRun> {
    let origin_raw: String = row.get(7)?;
    let state_raw: String = row.get(8)?;
    let parked_raw: Option<String> = row.get(9)?;
    let parked_reason = parked_raw
        .as_deref()
        .map(HubParkedReason::parse)
        .transpose()
        .map_err(|err| sql_conv_error(9, err))?;

    Ok(HubRun {
        id: row.get(0)?,
        agent_id: row.get(1)?,
        trigger_id: row.get(2)?,
        task_id: row.get(3)?,
        parent_run_id: row.get(4)?,
        session_id: row.get(5)?,
        prompt: row.get(6)?,
        origin: HubRunOrigin::parse(&origin_raw).map_err(|err| sql_conv_error(7, err))?,
        state: HubRunState::parse(&state_raw).map_err(|err| sql_conv_error(8, err))?,
        parked_reason,
        started_at_ms: u64::try_from(row.get::<_, i64>(10)?).unwrap_or(0),
        ended_at_ms: row
            .get::<_, Option<i64>>(11)?
            .and_then(|v| u64::try_from(v).ok()),
        last_event_at_ms: row
            .get::<_, Option<i64>>(12)?
            .and_then(|v| u64::try_from(v).ok()),
        est_cost_usd: row.get(13)?,
        error: row.get(14)?,
        chain_depth: u32::try_from(row.get::<_, i64>(15)?).unwrap_or(0),
        dismissed_at_ms: row
            .get::<_, Option<i64>>(16)?
            .and_then(|v| u64::try_from(v).ok()),
    })
}

fn link_row(row: &Row<'_>) -> rusqlite::Result<HubWorkspaceLink> {
    Ok(HubWorkspaceLink {
        from_workspace: row.get(0)?,
        to_workspace: row.get(1)?,
        enabled: row.get::<_, i64>(2)? != 0,
        created_at_ms: u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0),
    })
}

pub(crate) fn normalize_nonempty(value: &str, label: &str) -> Result<String> {
    let trimmed = value.trim();
    ensure!(!trimmed.is_empty(), "{label} is empty");
    Ok(trimmed.to_string())
}

pub(crate) fn normalize_workspace(workspace: &str) -> Result<String> {
    let trimmed = workspace.trim();
    ensure!(!trimmed.is_empty(), "workspace path is empty");
    let trimmed = trimmed.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        Ok("/".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

pub fn new_hub_thread_key() -> Result<String> {
    new_id()
}

pub(crate) fn new_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| anyhow::anyhow!("could not generate hub id"))?;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}
