use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use meerai_store::{
    HubAgentCapabilities, HubAgentPatch, HubAgentRole, HubAgentState, HubCostWindow, HubNotifyMode,
    HubToolProfile, HubTriggerKind, HubWebhookAuthMode, HubWorkspaceIsolation, NewHubAgent,
    NewHubTrigger, Store,
};
use serde::Deserialize;

use crate::discovery::{canonicalize_workspace, file_sha256};
use crate::dto::BlueprintImportResponse;
use crate::error::HubError;
use crate::permissions::{clamp_worker_capabilities, clamp_worker_capabilities_for_workspace};
use crate::profile::{ORCHESTRATOR_DELEGATE_ONLY_TOOLS, is_non_writing_tool_pattern};
use crate::schedule::{ScheduleSpec, parse_timezone};

const HUB_BLUEPRINTS_KEY: &str = "hub_trusted_blueprints";
const DEFAULT_BLUEPRINT_DEADLINE_SECS: u64 = 1_800;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HubBlueprint {
    #[serde(default)]
    orchestrator: Option<BlueprintOrchestrator>,
    #[serde(default)]
    workers: Vec<BlueprintWorker>,
    #[serde(default)]
    schedules: Vec<BlueprintSchedule>,
    #[serde(default)]
    webhooks: Vec<BlueprintWebhook>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintOrchestrator {
    name: String,
    #[serde(default)]
    agent_definition: Option<String>,
    #[serde(default)]
    instructions: Option<String>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    approval_mode: Option<String>,
    #[serde(default)]
    delegate_only: bool,
    #[serde(default)]
    allowed_tools: Option<Vec<String>>,
    #[serde(default)]
    max_cost_usd: Option<f64>,
    #[serde(default)]
    cost_window: HubCostWindow,
    #[serde(default = "default_deadline")]
    run_deadline_secs: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintWorker {
    name: String,
    #[serde(default)]
    agent_definition: Option<String>,
    #[serde(default)]
    instructions: Option<String>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    approval_mode: Option<String>,
    #[serde(default = "default_profile")]
    tool_profile: HubToolProfile,
    #[serde(default)]
    allowed_tools: Option<Vec<String>>,
    #[serde(default)]
    permissions_yaml: Option<String>,
    #[serde(default)]
    capabilities: Option<HubAgentCapabilities>,
    #[serde(default = "default_isolation")]
    workspace_isolation: HubWorkspaceIsolation,
    #[serde(default = "default_notify")]
    notify_manager: HubNotifyMode,
    #[serde(default = "default_deadline")]
    run_deadline_secs: u64,
    #[serde(default)]
    max_cost_usd: Option<f64>,
    #[serde(default)]
    cost_window: HubCostWindow,
    #[serde(default)]
    max_concurrency: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintSchedule {
    agent: String,
    spec: String,
    prompt: String,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    timezone: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintWebhook {
    agent: String,
    #[serde(default = "default_bearer")]
    auth_mode: HubWebhookAuthMode,
    #[serde(default)]
    prompt: String,
    #[serde(default = "default_true")]
    enabled: bool,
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
                state: HubAgentState::Active,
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
    let ws_dirs = hub
        .get_workspace_by_path(&canonical)?
        .map(|ws| ws.dirs)
        .unwrap_or_default();
    let existing_agents = hub.list_agents(Some(&canonical))?;
    let mut workers_created = 0usize;
    let mut workers_updated = 0usize;
    for worker in blueprint.workers {
        let mode = clamp_imported_mode(worker.approval_mode.as_deref(), worker.tool_profile);
        let clamped_caps = worker.capabilities.map(|caps| match active_orch.as_ref() {
            Some(orch) => {
                clamp_worker_capabilities(&caps, orch, &ws_dirs, worker.tool_profile, &mode)
            }
            None => clamp_worker_capabilities_for_workspace(
                &caps,
                &canonical,
                &ws_dirs,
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
                state: HubAgentState::Active,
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
        let Some(agent) = workspace_agents.iter().find(|a| a.name == sched.agent) else {
            return Err(HubError::NotFound(format!(
                "blueprint schedule references unknown agent '{}'",
                sched.agent
            )));
        };
        let exists = existing_crons.iter().any(|t| {
            t.agent_id == agent.id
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
                    agent: agent.name.clone(),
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
        let Some(agent) = workspace_agents.iter().find(|a| a.name == wh.agent) else {
            return Err(HubError::NotFound(format!(
                "blueprint webhook references unknown agent '{}'",
                wh.agent
            )));
        };
        let exists = existing_webhooks.iter().any(|t| {
            t.agent_id == agent.id
                && t.kind == HubTriggerKind::Webhook
                && t.auth_mode == wh.auth_mode
                && t.prompt == wh.prompt.trim()
        });
        if !exists {
            hub.create_trigger(&NewHubTrigger {
                agent_id: agent.id.clone(),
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
