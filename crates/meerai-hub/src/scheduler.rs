use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meerai_core::env::now_millis;
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_session::SessionId;
use meerai_store::{
    HubAgentLifecycle, HubAgentRole, HubAgentState, HubRun, HubRunOrigin, HubRunState, HubTrigger,
    HubTriggerKind, HubWebhookAuthMode, IngressOutcome, NewHubIngress, NewHubRun, Store,
};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::discovery::TrustState;
use crate::dto::{HubRuntimeConfig, HubSseEvent};
use crate::error::HubError;
use crate::schedule::ScheduleSpec;
use crate::supervisor::HubSupervisor;
use crate::threads::open_or_create_thread;
use crate::workspace_config::{
    CronRuntimeState, cron_runtime_key, load_cron_runtime_map, load_workspace_config,
    save_cron_runtime_map, workspace_crons_trust_state,
};

const INGRESS_KIND_SCHEDULE: &str = "schedule";
const INGRESS_PRUNE_INTERVAL_MS: u64 = 60 * 60 * 1000;
const INGRESS_RETENTION_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const RETENTION_PRUNE_INTERVAL_MS: u64 = 6 * 60 * 60 * 1000;
const MS_PER_DAY: u64 = 24 * 60 * 60 * 1000;

const SCHEDULER_TICK_SECS: u64 = 1;
const SCHEDULE_RUN_MAX_TURN_SECS: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub run_days: u32,
    pub audit_days: u32,
}

pub struct HubScheduler {
    store: Store,
    registry: Arc<SessionRegistry>,
    opener: Arc<dyn SessionOpener>,
    supervisor: Arc<HubSupervisor>,
    sse_tx: broadcast::Sender<HubSseEvent>,
    data_dir: Option<PathBuf>,
    runtime: HubRuntimeConfig,
    task: Mutex<Option<JoinHandle<()>>>,
    last_ingress_prune_ms: Mutex<u64>,
    last_retention_prune_ms: Mutex<u64>,
    retention: RetentionPolicy,
}

impl HubScheduler {
    pub fn new(
        store: Store,
        registry: Arc<SessionRegistry>,
        opener: Arc<dyn SessionOpener>,
        supervisor: Arc<HubSupervisor>,
        sse_tx: broadcast::Sender<HubSseEvent>,
        data_dir: Option<PathBuf>,
        retention: RetentionPolicy,
    ) -> Arc<Self> {
        Self::with_runtime(
            store,
            registry,
            opener,
            supervisor,
            sse_tx,
            data_dir,
            retention,
            HubRuntimeConfig::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_runtime(
        store: Store,
        registry: Arc<SessionRegistry>,
        opener: Arc<dyn SessionOpener>,
        supervisor: Arc<HubSupervisor>,
        sse_tx: broadcast::Sender<HubSseEvent>,
        data_dir: Option<PathBuf>,
        retention: RetentionPolicy,
        runtime: HubRuntimeConfig,
    ) -> Arc<Self> {
        Arc::new(Self {
            store,
            registry,
            opener,
            supervisor,
            sse_tx,
            data_dir,
            runtime,
            task: Mutex::new(None),
            last_ingress_prune_ms: Mutex::new(0),
            last_retention_prune_ms: Mutex::new(0),
            retention,
        })
    }

    pub fn start_background(self: &Arc<Self>, enabled: bool) {
        if !enabled {
            return;
        }
        let Ok(mut slot) = self.task.lock() else {
            return;
        };
        if slot.is_some() {
            return;
        }
        let sched = Arc::clone(self);
        let handle = tokio::spawn(async move {
            let _ = sched.tick_at(now_millis()).await;
            let mut interval = tokio::time::interval(Duration::from_secs(SCHEDULER_TICK_SECS));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            loop {
                interval.tick().await;
                let _ = sched.tick_at(now_millis()).await;
            }
        });
        *slot = Some(handle);
    }

    pub fn shutdown(&self) {
        if let Ok(mut slot) = self.task.lock()
            && let Some(handle) = slot.take()
        {
            handle.abort();
        }
    }

    pub async fn tick_at(&self, now_ms: u64) -> Result<Vec<HubRun>, HubError> {
        let hub = self.store.hub();
        let workspaces = hub.list_workspaces()?;
        let mut runtime_map = load_cron_runtime_map(&self.store)?;
        let mut runtime_dirty = false;
        let mut dispatched = Vec::new();
        let mut first_error: Option<HubError> = None;

        for workspace in workspaces {
            let ws_path = Path::new(&workspace);
            let Ok(Some(cfg)) = load_workspace_config(ws_path) else {
                continue;
            };
            if cfg.crons.is_empty() {
                continue;
            }
            if workspace_crons_trust_state(ws_path, Some(&self.store)) != TrustState::Trusted {
                continue;
            }
            let agents = hub.list_agents(Some(&workspace))?;

            for cron in cfg.crons {
                let Ok(spec) = ScheduleSpec::parse(&cron.spec) else {
                    continue;
                };
                let rt_key = cron_runtime_key(&workspace, &cron.id);
                let Some(expected_due_ms) = runtime_map
                    .get(&rt_key)
                    .and_then(|state| state.next_fire_ms)
                else {
                    let initial_next = spec.next_after_in_tz(now_ms, cron.timezone.as_deref());
                    runtime_map.insert(
                        rt_key,
                        CronRuntimeState {
                            next_fire_ms: initial_next,
                        },
                    );
                    runtime_dirty = true;
                    continue;
                };
                if expected_due_ms > now_ms {
                    continue;
                }
                let Some(new_next_ms) = spec.next_after_in_tz(now_ms, cron.timezone.as_deref())
                else {
                    continue;
                };

                let target_worker_type = cron
                    .worker_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                let legacy_agent = if !cron.agent.trim().is_empty() {
                    agents
                        .iter()
                        .find(|a| a.id == cron.agent || a.name == cron.agent)
                        .cloned()
                } else {
                    None
                };
                let advance_cron =
                    |runtime_map: &mut std::collections::BTreeMap<String, CronRuntimeState>,
                     runtime_dirty: &mut bool,
                     agent_id: String| {
                        runtime_map.insert(
                            rt_key.clone(),
                            CronRuntimeState {
                                next_fire_ms: Some(new_next_ms),
                            },
                        );
                        *runtime_dirty = true;
                        let _ = self.sse_tx.send(HubSseEvent::TriggerUpdated {
                            trigger: HubTrigger {
                                id: cron.id.clone(),
                                agent_id,
                                workspace: Some(workspace.clone()),
                                target_worker_type: target_worker_type.clone(),
                                kind: HubTriggerKind::Schedule,
                                spec: cron.spec.clone(),
                                timezone: cron.timezone.clone(),
                                auth_mode: HubWebhookAuthMode::Bearer,
                                prompt: cron.prompt.clone(),
                                enabled: cron.enabled,
                                next_fire_ms: Some(new_next_ms),
                                created_at_ms: 0,
                                updated_at_ms: now_ms,
                            },
                        });
                    };
                if !cron.enabled {
                    advance_cron(
                        &mut runtime_map,
                        &mut runtime_dirty,
                        legacy_agent.map(|a| a.id).unwrap_or_default(),
                    );
                    continue;
                }
                let effective_target = target_worker_type.clone().or_else(|| {
                    (legacy_agent.is_none() && !cron.agent.trim().is_empty())
                        .then(|| cron.agent.trim().to_string())
                });
                let agent = if let Some(target) = effective_target.as_deref() {
                    if target.eq_ignore_ascii_case("orchestrator") {
                        let Some(orch) = hub.active_orchestrator_for_workspace(&workspace)? else {
                            advance_cron(&mut runtime_map, &mut runtime_dirty, String::new());
                            continue;
                        };
                        orch
                    } else {
                        let legacy_terminated = if target_worker_type.is_none()
                            && legacy_agent.is_none()
                            && crate::templates::resolve_worker_type_spec(ws_path, target).is_none()
                        {
                            hub.list_agents_including_terminated(Some(&workspace))?
                                .into_iter()
                                .filter(|a| {
                                    a.role == HubAgentRole::Worker
                                        && a.state == HubAgentState::Terminated
                                        && (a.id == target || a.name == target)
                                })
                                .max_by_key(|a| (a.terminated_at_ms.unwrap_or(0), a.updated_at_ms))
                        } else {
                            None
                        };
                        let spawned = if let Some(terminated) = legacy_terminated {
                            crate::runner::spawn_replacement_worker_from_terminated(
                                &self.store,
                                &self.sse_tx,
                                &self.runtime,
                                &terminated,
                                HubAgentLifecycle::Scheduled,
                                Some(0),
                            )
                        } else {
                            crate::runner::spawn_worker_for_type(
                                &self.store,
                                &self.sse_tx,
                                &self.runtime,
                                crate::runner::SpawnWorkerRequest {
                                    workspace: workspace.clone(),
                                    worker_type: target.to_string(),
                                    lifecycle: HubAgentLifecycle::Scheduled,
                                    idle_ttl_secs: Some(0),
                                    instructions_extra: None,
                                    provider: None,
                                    model: None,
                                    max_cost_usd: None,
                                    workspace_isolation: None,
                                },
                            )
                        };
                        match spawned {
                            Ok(spawned) => spawned,
                            Err(err) => {
                                advance_cron(&mut runtime_map, &mut runtime_dirty, String::new());
                                if first_error.is_none() {
                                    first_error = Some(err);
                                }
                                continue;
                            }
                        }
                    }
                } else {
                    let Some(existing) = legacy_agent else {
                        advance_cron(&mut runtime_map, &mut runtime_dirty, String::new());
                        continue;
                    };
                    if existing.state != HubAgentState::Active {
                        advance_cron(&mut runtime_map, &mut runtime_dirty, existing.id);
                        continue;
                    }
                    existing
                };

                if let Err(err) =
                    crate::supervisor::check_agent_and_workspace_budget(&self.store, &agent, now_ms)
                {
                    if agent.lifecycle == HubAgentLifecycle::Scheduled {
                        let _ = self
                            .supervisor
                            .terminate_worker(&agent.id, "budget_exceeded")
                            .await;
                    }
                    advance_cron(&mut runtime_map, &mut runtime_dirty, agent.id.clone());
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                    continue;
                }
                let session_id = match self.open_thread(&agent).await {
                    Ok(session_id) => session_id,
                    Err(err) => {
                        if agent.lifecycle == HubAgentLifecycle::Scheduled {
                            let _ = self
                                .supervisor
                                .terminate_worker(&agent.id, "session_open_failed")
                                .await;
                        }
                        advance_cron(&mut runtime_map, &mut runtime_dirty, agent.id.clone());
                        if first_error.is_none() {
                            first_error = Some(err);
                        }
                        continue;
                    }
                };
                let cron_id = cron.id.clone();
                let payload_hash = crate::webhook::compute_hmac_sha256_hex(
                    b"meerai-hub-ingress",
                    cron.prompt.as_bytes(),
                );
                let acceptance = hub.accept_ingress(&NewHubIngress {
                    kind: INGRESS_KIND_SCHEDULE.to_string(),
                    source_id: cron_id.clone(),
                    event_key: expected_due_ms.to_string(),
                    payload_hash,
                    run: NewHubRun {
                        agent_id: agent.id.clone(),
                        trigger_id: Some(cron_id.clone()),
                        task_id: None,
                        parent_run_id: None,
                        chain_depth: 0,
                        session_id: session_id.to_string(),
                        prompt: cron.prompt.clone(),
                        origin: HubRunOrigin::Schedule,
                        state: HubRunState::Queued,
                    },
                })?;
                runtime_map.insert(
                    rt_key,
                    CronRuntimeState {
                        next_fire_ms: Some(new_next_ms),
                    },
                );
                runtime_dirty = true;
                let _ = self.sse_tx.send(HubSseEvent::TriggerUpdated {
                    trigger: HubTrigger {
                        id: cron_id,
                        agent_id: agent.id.clone(),
                        workspace: Some(workspace.clone()),
                        target_worker_type,
                        kind: HubTriggerKind::Schedule,
                        spec: cron.spec,
                        timezone: cron.timezone,
                        auth_mode: HubWebhookAuthMode::Bearer,
                        prompt: cron.prompt,
                        enabled: cron.enabled,
                        next_fire_ms: Some(new_next_ms),
                        created_at_ms: 0,
                        updated_at_ms: now_ms,
                    },
                });
                match acceptance.outcome {
                    IngressOutcome::Accepted { ingress_id, .. } => {
                        let run = acceptance.run.ok_or_else(|| {
                            HubError::Internal(anyhow::anyhow!(
                                "accepted schedule run {ingress_id} vanished"
                            ))
                        })?;
                        let adopted = self.supervisor.adopt_persisted_run(run)?;
                        let _ = hub.mark_ingress_dispatched(&ingress_id);
                        dispatched.push(adopted);
                    }
                    IngressOutcome::Duplicate { .. } => {
                        if agent.lifecycle == HubAgentLifecycle::Scheduled {
                            let _ = self
                                .supervisor
                                .terminate_worker(&agent.id, "duplicate_schedule")
                                .await;
                        }
                    }
                    IngressOutcome::KeyReused { .. } => {
                        if agent.lifecycle == HubAgentLifecycle::Scheduled {
                            let _ = self
                                .supervisor
                                .terminate_worker(&agent.id, "schedule_key_reused")
                                .await;
                        }
                        if first_error.is_none() {
                            first_error = Some(HubError::Conflict(format!(
                                "schedule {} occurrence {} was already accepted with a different prompt",
                                cron.id, expected_due_ms
                            )));
                        }
                    }
                }
            }
        }

        if runtime_dirty {
            save_cron_runtime_map(&self.store, &runtime_map)?;
        }
        if let Ok(mut last_prune) = self.last_ingress_prune_ms.lock()
            && now_ms.saturating_sub(*last_prune) >= INGRESS_PRUNE_INTERVAL_MS
        {
            *last_prune = now_ms;
            let _ = hub.prune_ingress_before(now_ms.saturating_sub(INGRESS_RETENTION_MS));
        }
        self.prune_retention(now_ms);

        match first_error {
            Some(err) => Err(err),
            None => Ok(dispatched),
        }
    }

    pub fn prune_retention(&self, now_ms: u64) {
        let Ok(mut last_prune) = self.last_retention_prune_ms.lock() else {
            return;
        };
        if now_ms.saturating_sub(*last_prune) < RETENTION_PRUNE_INTERVAL_MS {
            return;
        }
        *last_prune = now_ms;
        if self.retention.run_days > 0 {
            let cutoff = now_ms.saturating_sub(u64::from(self.retention.run_days) * MS_PER_DAY);
            if let Err(err) = self.store.hub().prune_finished_runs_before(cutoff) {
                eprintln!("meerai-hub: failed to prune finished runs: {err}");
            } else if let Err(err) = self
                .store
                .hub()
                .prune_terminated_agents_without_runs(cutoff)
            {
                eprintln!("meerai-hub: failed to prune terminated agents: {err}");
            }
        }
        if self.retention.audit_days > 0 {
            let cutoff = now_ms.saturating_sub(u64::from(self.retention.audit_days) * MS_PER_DAY);
            if let Err(err) = self.store.hub_audit().prune_before(cutoff) {
                eprintln!("meerai-hub: failed to prune audit entries: {err}");
            }
        }
        let signal_cutoff = now_ms.saturating_sub(INGRESS_RETENTION_MS);
        if let Err(err) = self
            .store
            .hub_signals()
            .prune_delivered_before(signal_cutoff)
        {
            eprintln!("meerai-hub: failed to prune delivered signals: {err}");
        }
    }

    async fn open_thread(&self, agent: &meerai_store::HubAgent) -> Result<SessionId, HubError> {
        open_or_create_thread(
            &self.store,
            &self.registry,
            &self.opener,
            self.data_dir.as_deref(),
            agent,
            None,
            SCHEDULE_RUN_MAX_TURN_SECS,
        )
        .await
    }
}
