use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use meerai_store::{
    HubAgentCapabilities, HubAgentPatch, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode,
    HubToolProfile, HubTriggerKind, HubWebhookAuthMode, HubWorkspaceIsolation, NewHubAgent,
    NewHubTrigger, Store,
};
use serde::{Deserialize, Serialize};

use crate::discovery::{canonicalize_workspace, file_sha256};
use crate::dto::BlueprintImportResponse;
use crate::error::HubError;
use crate::permissions::{
    clamp_worker_capabilities_for_workspace_with_network,
    clamp_worker_capabilities_with_workspace_network,
};
use crate::profile::{ORCHESTRATOR_DELEGATE_ONLY_TOOLS, is_non_writing_tool_pattern};
use crate::schedule::{ScheduleSpec, parse_timezone};
use crate::workspace_config::atomic_write;

const HUB_BLUEPRINTS_KEY: &str = "hub_trusted_blueprints";
const DEFAULT_BLUEPRINT_DEADLINE_SECS: u64 = 1_800;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HubBlueprint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orchestrator: Option<BlueprintOrchestrator>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    workers: Vec<BlueprintWorker>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    schedules: Vec<BlueprintSchedule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    webhooks: Vec<BlueprintWebhook>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintOrchestrator {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent_definition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    instructions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    approval_mode: Option<String>,
    #[serde(default)]
    delegate_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    allowed_tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_cost_usd: Option<f64>,
    #[serde(default)]
    cost_window: HubCostWindow,
    #[serde(default = "default_deadline")]
    run_deadline_secs: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintWorker {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent_definition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    instructions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    approval_mode: Option<String>,
    #[serde(default = "default_profile")]
    tool_profile: HubToolProfile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    allowed_tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    permissions_yaml: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    capabilities: Option<HubAgentCapabilities>,
    #[serde(default = "default_isolation")]
    workspace_isolation: HubWorkspaceIsolation,
    #[serde(default = "default_notify")]
    notify_manager: HubNotifyMode,
    #[serde(default = "default_deadline")]
    run_deadline_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_cost_usd: Option<f64>,
    #[serde(default)]
    cost_window: HubCostWindow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_concurrency: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintSchedule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worker_type: Option<String>,
    spec: String,
    prompt: String,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timezone: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintWebhook {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worker_type: Option<String>,
    #[serde(default = "default_bearer")]
    auth_mode: HubWebhookAuthMode,
    #[serde(default)]
    prompt: String,
    #[serde(default = "default_true")]
    enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceBlueprintResponse {
    pub yaml: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub existing_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportBlueprintOutcome {
    Saved {
        sha256: String,
        yaml: String,
    },
    Conflict {
        existing_sha256: Option<String>,
        yaml: String,
    },
}

pub fn import_workspace_blueprint(
    store: &Store,
    workspace: &Path,
) -> Result<BlueprintImportResponse, HubError> {
    let canonical =
        canonicalize_workspace(workspace).map_err(|err| HubError::BadRequest(err.to_string()))?;
    let blueprint_path = Path::new(&canonical).join(".meerai").join("hub.yml");
    let raw = fs::read_to_string(&blueprint_path).map_err(|_| {
        HubError::NotFound(format!(
            "blueprint not found at {}",
            blueprint_path.display()
        ))
    })?;
    let sha256 = file_sha256(&blueprint_path)
        .ok_or_else(|| HubError::NotFound("blueprint disappeared before hashing".to_string()))?;
    let blueprint: HubBlueprint = serde_yaml::from_str(&raw)
        .map_err(|err| HubError::BadRequest(format!("invalid .meerai/hub.yml: {err}")))?;

    if let Some(orch) = &blueprint.orchestrator
        && let Some(cap) = orch.max_cost_usd
        && (!cap.is_finite() || cap < 0.0)
    {
        return Err(HubError::BadRequest(
            "orchestrator max_cost_usd must be a non-negative finite number".to_string(),
        ));
    }
    for worker in &blueprint.workers {
        if let Some(cap) = worker.max_cost_usd
            && (!cap.is_finite() || cap < 0.0)
        {
            return Err(HubError::BadRequest(format!(
                "worker '{}' max_cost_usd must be a non-negative finite number",
                worker.name
            )));
        }
    }

    for sched in &blueprint.schedules {
        ScheduleSpec::parse(&sched.spec).map_err(HubError::BadRequest)?;
        if let Some(tz) = sched
            .timezone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parse_timezone(tz).map_err(HubError::BadRequest)?;
        }
        if sched.prompt.trim().is_empty() {
            return Err(HubError::BadRequest(
                "blueprint schedule prompt cannot be empty".to_string(),
            ));
        }
    }

    let hub = store.hub();
    hub.register_workspace(&canonical)?;

    let mut orchestrator_id = hub
        .active_orchestrator_for_workspace(&canonical)?
        .map(|a| a.id);
    if let Some(orch_spec) = blueprint.orchestrator {
        let _ = orch_spec.approval_mode;
        let mode = "auto".to_string();
        let resolved_allowed_tools = if orch_spec.delegate_only {
            let base: Vec<String> = ORCHESTRATOR_DELEGATE_ONLY_TOOLS
                .iter()
                .map(|s| (*s).to_string())
                .collect();
            let list = match orch_spec.allowed_tools {
                Some(custom) => {
                    let narrowed: Vec<String> = custom
                        .into_iter()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty() && is_non_writing_tool_pattern(s))
                        .collect();
                    if narrowed.is_empty() { base } else { narrowed }
                }
                None => base,
            };
            Some(list)
        } else {
            orch_spec.allowed_tools
        };
        if let Some(existing_id) = orchestrator_id.clone() {
            hub.update_agent(
                &existing_id,
                &HubAgentPatch {
                    agent_definition: Some(orch_spec.agent_definition),
                    instructions: Some(orch_spec.instructions),
                    provider: Some(orch_spec.provider),
                    model: Some(orch_spec.model),
                    approval_mode: Some(mode),
                    allowed_tools: Some(resolved_allowed_tools),
                    run_deadline_secs: Some(orch_spec.run_deadline_secs),
                    max_cost_usd: Some(orch_spec.max_cost_usd),
                    cost_window: Some(orch_spec.cost_window),
                    ..Default::default()
                },
            )?;
        } else {
            let created = hub.create_agent(&NewHubAgent {
                name: orch_spec.name,
                workspace: canonical.clone(),
                role: HubAgentRole::Orchestrator,
                worker_type: None,
                lifecycle: meerai_store::HubAgentLifecycle::Orchestrator,
                state: HubAgentState::Active,
                idle_ttl_secs: None,
                managed_by: None,
                agent_definition: orch_spec.agent_definition,
                instructions: orch_spec.instructions,
                provider: orch_spec.provider,
                model: orch_spec.model,
                approval_mode: mode,
                tool_profile: HubToolProfile::Full,
                allowed_tools: resolved_allowed_tools,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::Never,
                run_deadline_secs: orch_spec.run_deadline_secs,
                max_cost_usd: orch_spec.max_cost_usd,
                cost_window: orch_spec.cost_window,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })?;
            orchestrator_id = Some(created.id);
        }
    }

    let active_orch = hub.active_orchestrator_for_workspace(&canonical)?;
    let ws_record = hub.get_workspace_by_path(&canonical)?;
    let ws_dirs = ws_record
        .as_ref()
        .map(|ws| ws.dirs.clone())
        .unwrap_or_default();
    let ws_net = ws_record.and_then(|ws| ws.network_policy);
    let existing_agents = hub.list_agents(Some(&canonical))?;
    let mut workers_created = 0usize;
    let mut workers_updated = 0usize;
    for worker in blueprint.workers {
        let mode = clamp_imported_mode(worker.approval_mode.as_deref(), worker.tool_profile);
        let clamped_caps = worker.capabilities.map(|caps| match active_orch.as_ref() {
            Some(orch) => clamp_worker_capabilities_with_workspace_network(
                &caps,
                orch,
                &ws_dirs,
                ws_net.clone(),
                worker.tool_profile,
                &mode,
            ),
            None => clamp_worker_capabilities_for_workspace_with_network(
                &caps,
                &canonical,
                &ws_dirs,
                ws_net.clone(),
                worker.tool_profile,
                &mode,
            ),
        });
        if let Some(existing) = existing_agents
            .iter()
            .find(|a| a.name == worker.name && a.workspace == canonical)
        {
            if existing.role != HubAgentRole::Worker {
                return Err(HubError::Conflict(format!(
                    "worker name '{}' conflicts with existing orchestrator",
                    worker.name
                )));
            }
            hub.update_agent(
                &existing.id,
                &HubAgentPatch {
                    agent_definition: Some(worker.agent_definition),
                    instructions: Some(worker.instructions),
                    provider: Some(worker.provider),
                    model: Some(worker.model),
                    approval_mode: Some(mode),
                    tool_profile: Some(worker.tool_profile),
                    allowed_tools: Some(worker.allowed_tools),
                    permissions_yaml: Some(worker.permissions_yaml),
                    capabilities: Some(clamped_caps),
                    workspace_isolation: Some(worker.workspace_isolation),
                    notify_manager: Some(worker.notify_manager),
                    run_deadline_secs: Some(worker.run_deadline_secs),
                    max_cost_usd: Some(worker.max_cost_usd),
                    cost_window: Some(worker.cost_window),
                    max_concurrency: Some(worker.max_concurrency),
                    ..Default::default()
                },
            )?;
            workers_updated += 1;
        } else {
            hub.create_agent(&NewHubAgent {
                name: worker.name,
                workspace: canonical.clone(),
                role: HubAgentRole::Worker,
                worker_type: worker.agent_definition.clone(),
                lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
                state: HubAgentState::Active,
                idle_ttl_secs: Some(300),
                managed_by: orchestrator_id.clone(),
                agent_definition: worker.agent_definition,
                instructions: worker.instructions,
                provider: worker.provider,
                model: worker.model,
                approval_mode: mode,
                tool_profile: worker.tool_profile,
                allowed_tools: worker.allowed_tools,
                permissions_yaml: worker.permissions_yaml,
                capabilities: clamped_caps,
                workspace_isolation: worker.workspace_isolation,
                notify_manager: worker.notify_manager,
                run_deadline_secs: worker.run_deadline_secs,
                max_cost_usd: worker.max_cost_usd,
                cost_window: worker.cost_window,
                max_concurrency: worker.max_concurrency,
                effort: None,
                temperature: None,
            })?;
            workers_created += 1;
        }
    }

    let workspace_agents = hub.list_agents(Some(&canonical))?;
    let existing_webhooks = hub.list_triggers_for_workspace(&canonical)?;
    let existing_crons = crate::runner::list_workspace_cron_triggers(store, &canonical)?;
    let mut schedules_created = 0usize;
    let now = meerai_core::env::now_millis();
    for sched in blueprint.schedules {
        let target_wt = sched
            .worker_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let agent = if let Some(agent_name) = sched
            .agent
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            workspace_agents.iter().find(|a| a.name == agent_name)
        } else {
            None
        };
        if target_wt.is_none() && agent.is_none() {
            return Err(HubError::NotFound(format!(
                "blueprint schedule references unknown agent '{}'",
                sched.agent.as_deref().unwrap_or("")
            )));
        }
        let exists = existing_crons.iter().any(|t| {
            let target_matches = match (&target_wt, agent) {
                (Some(wt), _) => t.target_worker_type.as_deref() == Some(wt.as_str()),
                (None, Some(a)) => t.agent_id == a.id,
                _ => false,
            };
            target_matches
                && t.kind == HubTriggerKind::Schedule
                && t.spec == sched.spec.trim()
                && t.prompt == sched.prompt.trim()
        });
        if !exists {
            let tz = sched
                .timezone
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let parsed = ScheduleSpec::parse(&sched.spec).map_err(HubError::BadRequest)?;
            let next_fire_ms = parsed.next_after_in_tz(now, tz.as_deref());
            let cron_id = meerai_store::new_hub_thread_key()?;
            crate::runner::upsert_cron_trigger_in_config(
                store,
                &canonical,
                crate::workspace_config::WorkspaceCronConfig {
                    id: cron_id,
                    agent: agent.map(|a| a.name.clone()).unwrap_or_default(),
                    worker_type: target_wt,
                    spec: sched.spec.trim().to_string(),
                    timezone: tz,
                    prompt: sched.prompt.trim().to_string(),
                    enabled: sched.enabled,
                },
                next_fire_ms,
            )?;
            schedules_created += 1;
        }
    }

    let mut webhooks_created = 0usize;
    for wh in blueprint.webhooks {
        let target_wt = wh
            .worker_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let agent = if let Some(agent_name) =
            wh.agent.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            workspace_agents.iter().find(|a| a.name == agent_name)
        } else {
            None
        };
        if target_wt.is_none() && agent.is_none() {
            return Err(HubError::NotFound(format!(
                "blueprint webhook references unknown agent '{}'",
                wh.agent.as_deref().unwrap_or("")
            )));
        }
        let exists = existing_webhooks.iter().any(|t| {
            let target_matches = match (&target_wt, agent) {
                (Some(wt), _) => t.target_worker_type.as_deref() == Some(wt.as_str()),
                (None, Some(a)) => t.agent_id == a.id,
                _ => false,
            };
            target_matches
                && t.kind == HubTriggerKind::Webhook
                && t.auth_mode == wh.auth_mode
                && t.prompt == wh.prompt.trim()
        });
        if !exists {
            hub.create_trigger(&NewHubTrigger {
                agent_id: agent.map(|a| a.id.clone()).unwrap_or_default(),
                workspace: Some(canonical.clone()),
                target_worker_type: target_wt,
                kind: HubTriggerKind::Webhook,
                spec: String::new(),
                auth_mode: wh.auth_mode,
                prompt: wh.prompt.trim().to_string(),
                enabled: wh.enabled,
                next_fire_ms: None,
                timezone: None,
            })?;
            webhooks_created += 1;
        }
    }

    let mut trusted: BTreeMap<String, String> =
        store.config().get(HUB_BLUEPRINTS_KEY)?.unwrap_or_default();
    trusted.insert(canonical.clone(), sha256.clone());
    store.config().set(HUB_BLUEPRINTS_KEY, &trusted)?;

    Ok(BlueprintImportResponse {
        workspace: canonical,
        sha256,
        orchestrator_id,
        workers_created,
        workers_updated,
        schedules_created,
        webhooks_created,
    })
}

fn clamp_imported_mode(requested: Option<&str>, profile: HubToolProfile) -> String {
    if profile == HubToolProfile::Readonly {
        return "plan".to_string();
    }
    match requested.map(|m| m.trim().to_ascii_lowercase()).as_deref() {
        Some("plan") => "plan".to_string(),
        _ => "ask".to_string(),
    }
}

fn default_deadline() -> u64 {
    DEFAULT_BLUEPRINT_DEADLINE_SECS
}

fn default_profile() -> HubToolProfile {
    HubToolProfile::Full
}

fn default_isolation() -> HubWorkspaceIsolation {
    HubWorkspaceIsolation::SharedLock
}

fn default_notify() -> HubNotifyMode {
    HubNotifyMode::Always
}

fn default_bearer() -> HubWebhookAuthMode {
    HubWebhookAuthMode::Bearer
}

fn default_true() -> bool {
    true
}

fn build_workspace_blueprint_yaml(store: &Store, canonical: &str) -> Result<String, HubError> {
    let hub = store.hub();
    let agents = hub.list_agents(Some(canonical))?;
    let mut name_by_id = BTreeMap::new();
    for agent in &agents {
        name_by_id.insert(agent.id.clone(), agent.name.clone());
    }

    let orchestrator = agents
        .iter()
        .find(|a| a.role == HubAgentRole::Orchestrator)
        .map(|orch| {
            let delegate_only = orch.allowed_tools.as_ref().is_some_and(|list| {
                !list.is_empty() && list.iter().all(|item| is_non_writing_tool_pattern(item))
            });
            BlueprintOrchestrator {
                name: orch.name.clone(),
                agent_definition: orch.agent_definition.clone(),
                instructions: orch.instructions.clone(),
                provider: orch.provider.clone(),
                model: orch.model.clone(),
                approval_mode: Some("ask".to_string()),
                delegate_only,
                allowed_tools: orch.allowed_tools.clone(),
                max_cost_usd: orch.max_cost_usd,
                cost_window: orch.cost_window,
                run_deadline_secs: orch.run_deadline_secs,
            }
        });

    let mut triggers = hub.list_triggers_for_workspace(canonical)?;
    triggers.extend(crate::runner::list_workspace_cron_triggers(
        store, canonical,
    )?);
    let triggered_agent_ids: std::collections::BTreeSet<&str> = triggers
        .iter()
        .map(|t| t.agent_id.as_str())
        .filter(|id| !id.is_empty())
        .collect();

    let workers = agents
        .iter()
        .filter(|a| {
            a.role == HubAgentRole::Worker
                && ((a.lifecycle != meerai_store::HubAgentLifecycle::Ephemeral
                    && a.lifecycle != meerai_store::HubAgentLifecycle::Scheduled)
                    || triggered_agent_ids.contains(a.id.as_str()))
        })
        .map(|w| BlueprintWorker {
            name: w.name.clone(),
            agent_definition: w.agent_definition.clone(),
            instructions: w.instructions.clone(),
            provider: w.provider.clone(),
            model: w.model.clone(),
            approval_mode: Some(clamp_imported_mode(
                Some(w.approval_mode.as_str()),
                w.tool_profile,
            )),
            tool_profile: w.tool_profile,
            allowed_tools: w.allowed_tools.clone(),
            permissions_yaml: w.permissions_yaml.clone(),
            capabilities: w.capabilities.clone(),
            workspace_isolation: w.workspace_isolation,
            notify_manager: w.notify_manager,
            run_deadline_secs: w.run_deadline_secs,
            max_cost_usd: w.max_cost_usd,
            cost_window: w.cost_window,
            max_concurrency: w.max_concurrency,
        })
        .collect();

    let mut schedules = Vec::new();
    let mut webhooks = Vec::new();
    for trigger in triggers {
        let agent_name = name_by_id.get(&trigger.agent_id).cloned();
        let worker_type = trigger.target_worker_type.clone();
        if agent_name.is_none() && worker_type.is_none() {
            continue;
        }
        match trigger.kind {
            HubTriggerKind::Schedule => schedules.push(BlueprintSchedule {
                agent: agent_name,
                worker_type,
                spec: trigger.spec,
                prompt: trigger.prompt,
                enabled: trigger.enabled,
                timezone: trigger.timezone,
            }),
            HubTriggerKind::Webhook => webhooks.push(BlueprintWebhook {
                agent: agent_name,
                worker_type,
                auth_mode: trigger.auth_mode,
                prompt: trigger.prompt,
                enabled: trigger.enabled,
            }),
        }
    }

    let blueprint = HubBlueprint {
        orchestrator,
        workers,
        schedules,
        webhooks,
    };
    serde_yaml::to_string(&blueprint).map_err(|err| HubError::Internal(err.into()))
}

pub fn preview_workspace_blueprint(
    store: &Store,
    workspace: &Path,
) -> Result<WorkspaceBlueprintResponse, HubError> {
    let canonical =
        canonicalize_workspace(workspace).map_err(|err| HubError::BadRequest(err.to_string()))?;
    let blueprint_path = Path::new(&canonical).join(".meerai").join("hub.yml");
    let existing_sha256 = file_sha256(&blueprint_path);
    let yaml = build_workspace_blueprint_yaml(store, &canonical)?;
    Ok(WorkspaceBlueprintResponse {
        yaml,
        existing_sha256,
    })
}

pub fn export_workspace_blueprint(
    store: &Store,
    workspace: &Path,
    base_sha256: Option<&str>,
) -> Result<ExportBlueprintOutcome, HubError> {
    let canonical =
        canonicalize_workspace(workspace).map_err(|err| HubError::BadRequest(err.to_string()))?;
    let blueprint_path = Path::new(&canonical).join(".meerai").join("hub.yml");
    let current_sha = file_sha256(&blueprint_path);
    let expected_sha = base_sha256.map(str::trim).filter(|s| !s.is_empty());
    let yaml = build_workspace_blueprint_yaml(store, &canonical)?;
    if current_sha.as_deref() != expected_sha {
        return Ok(ExportBlueprintOutcome::Conflict {
            existing_sha256: current_sha,
            yaml,
        });
    }
    if let Some(parent) = blueprint_path.parent() {
        fs::create_dir_all(parent).map_err(|err| HubError::Internal(err.into()))?;
    }
    atomic_write(&blueprint_path, yaml.as_bytes()).map_err(HubError::Internal)?;
    let new_sha = file_sha256(&blueprint_path)
        .ok_or_else(|| HubError::Internal(anyhow::anyhow!("failed to hash exported hub.yml")))?;
    Ok(ExportBlueprintOutcome::Saved {
        sha256: new_sha,
        yaml,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_then_import_round_trips_roster_and_schedules_without_auto_worker_or_self_trust() {
        let dir = tempfile::tempdir().unwrap();
        let ws = canonicalize_workspace(dir.path()).unwrap();
        let db_dir = tempfile::tempdir().unwrap();
        let store = Store::open(db_dir.path().join("store.db")).unwrap();
        let hub = store.hub();
        hub.register_workspace(&ws).unwrap();

        let orch = hub
            .create_agent(&NewHubAgent {
                name: "lead".into(),
                workspace: ws.clone(),
                role: HubAgentRole::Orchestrator,
                worker_type: None,
                lifecycle: meerai_store::HubAgentLifecycle::Orchestrator,
                state: HubAgentState::Active,
                idle_ttl_secs: None,
                managed_by: None,
                agent_definition: None,
                instructions: Some("Route tasks".into()),
                provider: Some("anthropic".into()),
                model: Some("claude-sonnet-4".into()),
                approval_mode: "auto".into(),
                tool_profile: HubToolProfile::Full,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::Never,
                run_deadline_secs: 600,
                max_cost_usd: None,
                cost_window: HubCostWindow::Daily,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .unwrap();
        let worker = hub
            .create_agent(&NewHubAgent {
                name: "builder".into(),
                workspace: ws.clone(),
                role: HubAgentRole::Worker,
                worker_type: None,
                lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
                state: HubAgentState::Active,
                idle_ttl_secs: Some(300),
                managed_by: Some(orch.id.clone()),
                agent_definition: None,
                instructions: Some("Build code".into()),
                provider: None,
                model: None,
                approval_mode: "auto".into(),
                tool_profile: HubToolProfile::Content,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::OnException,
                run_deadline_secs: 600,
                max_cost_usd: None,
                cost_window: HubCostWindow::Daily,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .unwrap();
        hub.create_trigger(&NewHubTrigger {
            agent_id: worker.id.clone(),
            workspace: Some(ws.clone()),
            target_worker_type: None,
            kind: HubTriggerKind::Schedule,
            spec: "0 * * * *".into(),
            auth_mode: HubWebhookAuthMode::Bearer,
            prompt: "Run hourly check".into(),
            enabled: true,
            next_fire_ms: Some(1_000),
            timezone: Some("UTC".into()),
        })
        .unwrap();

        let preview = preview_workspace_blueprint(&store, Path::new(&ws)).unwrap();
        assert_eq!(preview.existing_sha256, None);
        assert!(!preview.yaml.contains("approval_mode: auto"));

        let saved = export_workspace_blueprint(&store, Path::new(&ws), None).unwrap();
        assert!(matches!(saved, ExportBlueprintOutcome::Saved { .. }));

        let fresh_dir = tempfile::tempdir().unwrap();
        let fresh_store = Store::open(fresh_dir.path().join("store.db")).unwrap();
        let imported = import_workspace_blueprint(&fresh_store, Path::new(&ws)).unwrap();
        assert_eq!(imported.workers_created, 1);
        assert_eq!(imported.schedules_created, 1);
        let fresh_agents = fresh_store.hub().list_agents(Some(&ws)).unwrap();
        assert_eq!(fresh_agents.len(), 2);
        let imported_worker = fresh_agents.iter().find(|a| a.name == "builder").unwrap();
        assert_eq!(imported_worker.approval_mode, "ask");
    }
}
