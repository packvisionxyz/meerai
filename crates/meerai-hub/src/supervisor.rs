use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

use meerai_agents::TurnEndReason;
use meerai_core::env::now_millis;
use meerai_host::{
    LiveEntry, PromptSourceKind, SessionLifecycleEvent, SessionOpener, SessionRegistry,
};
use meerai_session::{
    ApprovalDecision, ContentBlock, GrantScope, InputSource, QuestionAnswer, RequestId,
    SessionEvent, SessionId,
};
use meerai_store::{
    HubAgent, HubAgentLifecycle, HubAgentRole, HubAgentState, HubCostWindow, HubDirAccess,
    HubDirPermission, HubEnvRequestStatus, HubNotifyMode, HubParkedReason, HubPermissionLevel,
    HubPermissionRequestStatus, HubRun, HubRunOrigin, HubRunState, HubSignalKind, HubTaskPatch,
    HubWorkspaceIsolation, NewHubRun, NewHubSignal, Store,
};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, broadcast, mpsc};
use tokio::task::JoinHandle;

use crate::context::{
    build_orchestrator_runtime_context, count_uncompacted_turns, format_question_request,
    idle_compact_focus,
};
use crate::dto::{
    HubActivityKind, HubAgentActivityDto, HubMessageDirection, HubNotificationDto,
    HubRuntimeConfig, HubSseEvent,
};
use crate::error::HubError;
use crate::permissions::{canonicalize_path_allowing_missing, match_tool_permission};
use crate::profile::{ToolProfileSpec, allowed_tools_can_write_workspace};
use crate::runner::sync_thread_model;
use crate::threads::open_or_create_internal_thread;
use crate::workspace_notifications::{
    WorkspaceNotificationEntry, WorkspaceNotificationState, load_workspace_notifications,
    save_workspace_notifications,
};

const DEFAULT_MAX_TURN_SECS: u64 = 0;
const STALL_TICK_SECS: u64 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueuedPromptKind {
    User,
    OperatorNotice,
}

#[derive(Clone, Debug)]
struct QueuedRun {
    run_id: String,
    agent_id: String,
    session_id: SessionId,
    prompt: String,
    display: Option<String>,
    images: Vec<meerai_agents::PromptImage>,
    origin: HubRunOrigin,
    chain_depth: u32,
    prompt_kind: QueuedPromptKind,
}

pub(crate) enum ParkedInput {
    Approval(RequestId, ApprovalDecision, Option<GrantScope>),
    Question(RequestId, Option<Vec<QuestionAnswer>>),
    WaitResume(tokio::sync::oneshot::Sender<()>),
}

pub(crate) enum ParkedInputDispatch {
    Delivered,
    Queued,
}

impl ParkedInput {
    fn matches_request(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Approval(a, _, _), Self::Approval(b, _, _)) => a == b,
            (Self::Question(a, _), Self::Question(b, _)) => a == b,
            _ => false,
        }
    }
}

struct CostBudget {
    max_cost_usd: Option<f64>,
    window: HubCostWindow,
    window_start_ms: Option<u64>,
    baseline_cost_usd: f64,
    live_cost_usd: f64,
}

impl CostBudget {
    fn new(
        max_cost_usd: Option<f64>,
        window: HubCostWindow,
        window_start_ms: Option<u64>,
        baseline_cost_usd: f64,
    ) -> Self {
        Self {
            max_cost_usd,
            window,
            window_start_ms,
            baseline_cost_usd,
            live_cost_usd: 0.0,
        }
    }

    fn reset(
        &mut self,
        max_cost_usd: Option<f64>,
        window: HubCostWindow,
        window_start_ms: Option<u64>,
        baseline_cost_usd: f64,
    ) {
        self.max_cost_usd = max_cost_usd;
        self.window = window;
        self.window_start_ms = window_start_ms;
        self.baseline_cost_usd = baseline_cost_usd;
        self.live_cost_usd = 0.0;
    }

    fn roll_over(&mut self, new_start: Option<u64>, step_cost: f64) {
        self.window_start_ms = new_start;
        self.baseline_cost_usd = 0.0;
        self.live_cost_usd = step_cost;
    }

    fn snapshot(&self) -> Option<(f64, HubCostWindow, Option<u64>, f64, f64)> {
        self.max_cost_usd.map(|cap| {
            (
                cap,
                self.window,
                self.window_start_ms,
                self.baseline_cost_usd,
                self.live_cost_usd,
            )
        })
    }
}

struct RunDeadline {
    limit: Duration,
    active_elapsed: Duration,
    active_since: Option<Instant>,
    task: Option<JoinHandle<()>>,
    exceeded: bool,
}

impl RunDeadline {
    fn new(limit: Duration, task: Option<JoinHandle<()>>) -> Self {
        Self {
            limit,
            active_elapsed: Duration::ZERO,
            active_since: Some(Instant::now()),
            task,
            exceeded: false,
        }
    }

    fn abort_task(&mut self) {
        if let Some(handle) = self.task.take() {
            handle.abort();
        }
    }

    fn pause(&mut self) {
        self.abort_task();
        if let Some(since) = self.active_since.take() {
            self.active_elapsed += since.elapsed();
        }
    }

    fn remaining(&self) -> Duration {
        self.limit.saturating_sub(self.active_elapsed)
    }
}

#[derive(Default)]
struct ParkState {
    parked: bool,
    notified_reason: Option<HubParkedReason>,
    pending_inputs: VecDeque<ParkedInput>,
    wait_requests: HashSet<String>,
}

struct ActiveRunState {
    run_id: String,
    agent_id: String,
    agent_name: String,
    workspace: String,
    origin: HubRunOrigin,
    chain_depth: u32,
    agent_budget: CostBudget,
    workspace_budget: CostBudget,
    live_cost_usd: f64,
    deadline: RunDeadline,
    park: ParkState,
    active_permit: Option<OwnedSemaphorePermit>,
    write_guard: Option<WriteLockGuard>,
    pre_run_checkpoint_id: Option<String>,
    budget_exceeded: Option<String>,
    latest_prompt_tokens: Option<u64>,
    last_event_at_ms: u64,
}

#[derive(Default)]
struct WriteLockTable {
    next_id: u64,
    leases: HashMap<u64, Vec<PathBuf>>,
}

struct WriteLockGuard {
    id: u64,
    table: Arc<Mutex<WriteLockTable>>,
}

impl Drop for WriteLockGuard {
    fn drop(&mut self) {
        if let Ok(mut table) = self.table.lock() {
            table.leases.remove(&self.id);
        }
    }
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    a == b || a.starts_with(b) || b.starts_with(a)
}

fn try_acquire_write_lock(
    table: &Arc<Mutex<WriteLockTable>>,
    paths: &[PathBuf],
) -> Option<WriteLockGuard> {
    let mut table_guard = table.lock().ok()?;
    let conflicts = table_guard.leases.values().any(|held| {
        held.iter()
            .any(|existing| paths.iter().any(|req| paths_overlap(existing, req)))
    });
    if conflicts {
        return None;
    }
    let id = table_guard.next_id;
    table_guard.next_id = id.wrapping_add(1);
    table_guard.leases.insert(id, paths.to_vec());
    Some(WriteLockGuard {
        id,
        table: Arc::clone(table),
    })
}

const SPAWN_GRACE_MS: u64 = 30_000;

#[derive(Default)]
struct SupervisorState {
    queue: VecDeque<QueuedRun>,
    starting: HashMap<String, String>,
    active: HashMap<SessionId, ActiveRunState>,
    policy_dirty_sessions: HashSet<SessionId>,
    last_terminal_at_ms: HashMap<String, u64>,
}

impl SupervisorState {
    fn active_for_agent(&self, agent_id: &str) -> usize {
        self.active
            .values()
            .filter(|run| run.agent_id == agent_id && !run.park.parked)
            .count()
    }
}

pub struct HubSupervisor {
    store: Store,
    registry: Arc<SessionRegistry>,
    opener: Arc<dyn SessionOpener>,
    sse_tx: broadcast::Sender<HubSseEvent>,
    data_dir: Option<PathBuf>,
    runtime: HubRuntimeConfig,
    active_semaphore: Arc<Semaphore>,
    dispatch_notify: Arc<Notify>,
    state: Mutex<SupervisorState>,
    write_locks: Arc<Mutex<WriteLockTable>>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    wakeup_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    stalled_notified: Mutex<HashSet<String>>,
    progress_notified: Mutex<HashSet<String>>,
    latest_activity: Mutex<HashMap<String, HubAgentActivityDto>>,
    notif_lock: Mutex<()>,
}

impl HubSupervisor {
    pub fn start(
        store: Store,
        registry: Arc<SessionRegistry>,
        opener: Arc<dyn SessionOpener>,
        sse_tx: broadcast::Sender<HubSseEvent>,
        runtime: HubRuntimeConfig,
    ) -> Arc<Self> {
        Self::start_with_data_dir(store, registry, opener, sse_tx, None, runtime)
    }

    pub fn start_with_data_dir(
        store: Store,
        registry: Arc<SessionRegistry>,
        opener: Arc<dyn SessionOpener>,
        sse_tx: broadcast::Sender<HubSseEvent>,
        data_dir: Option<PathBuf>,
        runtime: HubRuntimeConfig,
    ) -> Arc<Self> {
        registry.set_live_window(Some(runtime.live_window_entries.max(1)));
        let lifecycle_rx = registry.subscribe_lifecycle();
        let supervisor = Arc::new(Self {
            store,
            registry,
            opener,
            sse_tx,
            data_dir,
            active_semaphore: Arc::new(Semaphore::new(runtime.max_concurrent_runs.max(1))),
            dispatch_notify: Arc::new(Notify::new()),
            runtime: runtime.clone(),
            state: Mutex::new(SupervisorState::default()),
            write_locks: Arc::new(Mutex::new(WriteLockTable::default())),
            tasks: Mutex::new(Vec::new()),
            wakeup_locks: Mutex::new(HashMap::new()),
            stalled_notified: Mutex::new(HashSet::new()),
            progress_notified: Mutex::new(HashSet::new()),
            latest_activity: Mutex::new(HashMap::new()),
            notif_lock: Mutex::new(()),
        });
        let lifecycle_handle = supervisor.spawn_lifecycle_loop(lifecycle_rx);
        let dispatcher_handle = supervisor.spawn_dispatcher_loop();
        let watchdog_handle = supervisor.spawn_stall_watchdog_loop();
        if let Ok(mut tasks) = supervisor.tasks.lock() {
            tasks.push(lifecycle_handle);
            tasks.push(dispatcher_handle);
            if let Some(handle) = watchdog_handle {
                tasks.push(handle);
            }
        }
        supervisor
    }

    pub fn shutdown(&self) {
        if let Ok(mut tasks) = self.tasks.lock() {
            for handle in tasks.drain(..) {
                handle.abort();
            }
        }
        if let Ok(mut state) = self.state.lock() {
            for (_, mut active) in state.active.drain() {
                active.deadline.abort_task();
            }
            state.queue.clear();
        }
    }

    pub fn reconcile_on_startup(&self) -> Result<Vec<HubRun>, HubError> {
        let reconciled = self
            .store
            .hub()
            .reconcile_interrupted_runs("interrupted by hub restart")?;
        let mut restarted_by_ws: HashMap<String, Vec<String>> = HashMap::new();
        for run in &reconciled {
            self.emit_sse(HubSseEvent::RunUpdated { run: run.clone() });
            if let Ok(Some(agent)) = self.store.hub().get_agent(&run.agent_id)
                && agent.role == HubAgentRole::Worker
            {
                restarted_by_ws
                    .entry(agent.workspace)
                    .or_default()
                    .push(run.id.clone());
            }
        }
        if !reconciled.is_empty() {
            self.emit_sse(HubSseEvent::InboxUpdated);
        }
        for (workspace, run_ids) in restarted_by_ws {
            let summary = format!(
                "hub_restarted: {} worker run(s) interrupted by hub restart ({})",
                run_ids.len(),
                run_ids.join(", ")
            );
            let _ = self.store.hub_signals().record(&NewHubSignal {
                workspace,
                agent_id: None,
                run_id: None,
                kind: HubSignalKind::HubRestarted,
                payload: summary,
                chain_depth: 1,
            });
        }
        let now = now_millis();
        if let Ok(agents) = self.store.hub().list_agents(None)
            && let Ok(mut state) = self.state.lock()
        {
            for agent in agents {
                if agent.role == HubAgentRole::Worker {
                    state.last_terminal_at_ms.entry(agent.id).or_insert(now);
                }
            }
        }
        Ok(reconciled)
    }

    pub fn clear_agent_runtime_state(&self, agent_id: &str) {
        if let Ok(mut state) = self.state.lock() {
            state.queue.retain(|q| q.agent_id != agent_id);
            state.starting.retain(|_, aid| aid != agent_id);
            let active_sids: Vec<SessionId> = state
                .active
                .iter()
                .filter(|(_, run)| run.agent_id == agent_id)
                .map(|(sid, _)| sid.clone())
                .collect();
            for sid in active_sids {
                if let Some(mut active) = state.active.remove(&sid) {
                    active.deadline.abort_task();
                }
            }
            state.last_terminal_at_ms.remove(agent_id);
        }
        if let Ok(mut activity) = self.latest_activity.lock() {
            activity.remove(agent_id);
        }
    }

    pub fn has_inflight_or_queued_runs(&self, agent_id: &str) -> bool {
        if let Ok(state) = self.state.lock() {
            if state.active.values().any(|run| run.agent_id == agent_id) {
                return true;
            }
            if state.queue.iter().any(|run| run.agent_id == agent_id) {
                return true;
            }
            if state.starting.values().any(|aid| aid == agent_id) {
                return true;
            }
        }
        let Ok(Some(agent)) = self.store.hub().get_agent(agent_id) else {
            return false;
        };
        self.store
            .hub()
            .list_runs(Some(&agent.workspace), Some(agent_id), 100)
            .map(|runs| {
                runs.iter().any(|run| {
                    matches!(
                        run.state,
                        HubRunState::Queued | HubRunState::Running | HubRunState::Parked
                    )
                })
            })
            .unwrap_or(true)
    }

    fn has_pending_requests(&self, workspace: &str, agent_id: &str) -> bool {
        let perm_pending = self
            .store
            .hub()
            .list_permission_requests(Some(workspace), None)
            .map(|reqs| {
                reqs.iter().any(|req| {
                    req.worker_id == agent_id
                        && matches!(
                            req.status,
                            HubPermissionRequestStatus::PendingOrchestrator
                                | HubPermissionRequestStatus::Escalated
                        )
                })
            })
            .unwrap_or(false);
        if perm_pending {
            return true;
        }
        self.store
            .hub()
            .list_env_requests(Some(workspace), None)
            .map(|reqs| {
                reqs.iter().any(|req| {
                    req.worker_id == agent_id
                        && matches!(
                            req.status,
                            HubEnvRequestStatus::PendingOrchestrator
                                | HubEnvRequestStatus::PendingUser
                                | HubEnvRequestStatus::Escalated
                        )
                })
            })
            .unwrap_or(false)
    }

    pub async fn terminate_worker(
        self: &Arc<Self>,
        agent_id: &str,
        reason: &str,
    ) -> Result<HubAgent, HubError> {
        let hub = self.store.hub();
        let agent = hub
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {agent_id} not found")))?;
        if agent.role == HubAgentRole::Orchestrator {
            return Err(HubError::BadRequest(
                "orchestrator agents cannot be terminated".to_string(),
            ));
        }
        if agent.state == HubAgentState::Terminated {
            return Ok(agent);
        }

        let runs_to_cancel: Vec<String> = {
            let mut active_sids = Vec::new();
            let mut active_run_ids = Vec::new();
            if let Ok(mut state) = self.state.lock() {
                state.queue.retain(|q| q.agent_id != agent.id);
                state.starting.retain(|run_id, aid| {
                    if aid == &agent.id {
                        active_run_ids.push(run_id.clone());
                        false
                    } else {
                        true
                    }
                });
                let sids: Vec<SessionId> = state
                    .active
                    .iter()
                    .filter(|(_, run)| run.agent_id == agent.id)
                    .map(|(sid, _)| sid.clone())
                    .collect();
                for sid in sids {
                    if let Some(mut active) = state.active.remove(&sid) {
                        active.deadline.abort_task();
                        active_run_ids.push(active.run_id);
                        drop(active.write_guard.take());
                        drop(active.active_permit.take());
                        active_sids.push(sid);
                    }
                }
                state.last_terminal_at_ms.remove(&agent.id);
            }
            for sid in &active_sids {
                self.registry.clear_pending_inputs(sid);
                let _ = self.registry.cancel_turn(sid);
            }
            let mut ids = hub
                .list_runs(Some(&agent.workspace), Some(&agent.id), 100)?
                .into_iter()
                .filter(|run| {
                    matches!(
                        run.state,
                        HubRunState::Queued | HubRunState::Running | HubRunState::Parked
                    )
                })
                .map(|run| run.id)
                .collect::<Vec<_>>();
            for rid in active_run_ids {
                if !ids.contains(&rid) {
                    ids.push(rid);
                }
            }
            ids
        };
        for run_id in runs_to_cancel {
            self.clear_task_active_run(&run_id);
            if let Ok(Some(updated)) =
                hub.update_run_state(&run_id, HubRunState::Cancelled, None, None, Some(reason))
            {
                self.emit_sse(HubSseEvent::RunUpdated { run: updated });
            }
        }

        if let Err(err) = crate::brain::distill_worker_memory_on_termination(
            &self.store,
            self.opener.as_ref(),
            &agent,
        )
        .await
        {
            eprintln!(
                "meerai-hub: failed to distill worker memory for {}: {err}",
                agent.id
            );
        }

        let threads = hub.list_agent_threads(&agent.id).unwrap_or_default();
        for thread in threads {
            let sid = SessionId::from(thread.session_id.as_str());
            let _ = self.registry.close_and_wait_session(&sid).await;
        }

        let mut worktree_detail = String::new();
        let mut recorded_dirty_signal = false;
        if agent.workspace_isolation == HubWorkspaceIsolation::GitWorktree {
            let base_dir =
                crate::threads::thread_base_dir(self.data_dir.as_deref(), &agent.workspace);
            if crate::worktree::is_worktree_dirty(&base_dir, &agent.id) {
                let wt_path = crate::worktree::worktree_path(&base_dir, &agent.id);
                worktree_detail = format!("; kept dirty worktree at {}", wt_path.display());
                let _ = self.store.hub_signals().record(&NewHubSignal {
                    workspace: agent.workspace.clone(),
                    agent_id: Some(agent.id.clone()),
                    run_id: None,
                    kind: HubSignalKind::WorkerTransition,
                    payload: format!(
                        "worker '{}' ({}) terminated ({reason}) with uncommitted changes; worktree preserved at {}",
                        agent.name,
                        agent.id,
                        wt_path.display()
                    ),
                    chain_depth: 1,
                });
                recorded_dirty_signal = true;
            } else {
                crate::worktree::remove_agent_worktree(
                    &base_dir,
                    Path::new(&agent.workspace),
                    &agent.id,
                );
            }
        }

        let terminated = hub
            .terminate_agent(&agent.id, now_millis())?
            .ok_or_else(|| HubError::NotFound(format!("agent {} not found", agent.id)))?;
        if let Ok(mut state) = self.state.lock() {
            state.last_terminal_at_ms.remove(&agent.id);
        }
        if let Ok(mut activity) = self.latest_activity.lock() {
            activity.remove(&agent.id);
        }
        self.emit_sse(HubSseEvent::AgentUpdated {
            agent: Box::new(terminated.clone()),
        });
        if recorded_dirty_signal {
            let sup = Arc::clone(self);
            let ws = terminated.workspace.clone();
            tokio::spawn(async move {
                sup.deliver_pending_signals(&ws, None, 1).await;
            });
        }
        let _ = self
            .store
            .hub_audit()
            .append(meerai_store::NewHubAuditEntry {
                workspace: Some(terminated.workspace.clone()),
                actor_kind: meerai_store::HubAuditActorKind::System,
                actor_id: None,
                action: crate::audit::ACTION_WORKER_TERMINATE.to_string(),
                target_kind: Some(crate::audit::TARGET_AGENT.to_string()),
                target_id: Some(terminated.id.clone()),
                outcome: meerai_store::HubAuditOutcome::Allowed,
                detail: Some(format!("{reason}{worktree_detail}")),
                source_ip: None,
            });
        Ok(terminated)
    }

    pub async fn reap_idle_workers(self: &Arc<Self>, now_ms: u64) -> Result<Vec<String>, HubError> {
        let agents = self.store.hub().list_agents(None)?;
        let mut candidates = Vec::new();
        for agent in agents {
            if agent.role != HubAgentRole::Worker || agent.state == HubAgentState::Terminated {
                continue;
            }
            if self.has_inflight_or_queued_runs(&agent.id) {
                continue;
            }
            if self.has_pending_requests(&agent.workspace, &agent.id) {
                continue;
            }
            let last_mem_terminal = self
                .state
                .lock()
                .ok()
                .and_then(|s| s.last_terminal_at_ms.get(&agent.id).copied());
            let db_last_run = self
                .store
                .hub()
                .list_runs(Some(&agent.workspace), Some(&agent.id), 1)
                .ok()
                .and_then(|runs| runs.into_iter().next());
            if last_mem_terminal.is_none()
                && db_last_run.is_none()
                && now_ms.saturating_sub(agent.created_at_ms) < SPAWN_GRACE_MS
            {
                continue;
            }
            let idle_since = last_mem_terminal
                .or_else(|| db_last_run.and_then(|r| r.ended_at_ms))
                .unwrap_or(agent.updated_at_ms);
            let ttl_secs = match agent.lifecycle {
                HubAgentLifecycle::Scheduled => 0,
                HubAgentLifecycle::Ephemeral => agent
                    .idle_ttl_secs
                    .unwrap_or(self.runtime.default_worker_idle_ttl_secs),
                HubAgentLifecycle::Orchestrator => continue,
            };
            let should_reap = ttl_secs == 0
                || now_ms.saturating_sub(idle_since) >= ttl_secs.saturating_mul(1_000);
            if should_reap {
                candidates.push((agent.id, agent.lifecycle));
            }
        }
        let mut reaped = Vec::new();
        for (agent_id, lifecycle) in candidates {
            let reason = if lifecycle == HubAgentLifecycle::Scheduled {
                "scheduled_complete"
            } else {
                "idle_ttl_expired"
            };
            if self.terminate_worker(&agent_id, reason).await.is_ok() {
                reaped.push(agent_id);
            }
        }
        Ok(reaped)
    }

    fn handle_worker_after_terminal_run(self: &Arc<Self>, agent_id: &str) {
        let Ok(Some(agent)) = self.store.hub().get_agent(agent_id) else {
            return;
        };
        if agent.role != HubAgentRole::Worker || agent.state == HubAgentState::Terminated {
            return;
        }
        if self.has_inflight_or_queued_runs(agent_id)
            || self.has_pending_requests(&agent.workspace, agent_id)
        {
            return;
        }
        if agent.lifecycle == HubAgentLifecycle::Scheduled || agent.idle_ttl_secs == Some(0) {
            let sup = Arc::clone(self);
            let id = agent.id;
            let reason = if agent.lifecycle == HubAgentLifecycle::Scheduled {
                "scheduled_complete"
            } else {
                "idle_ttl_expired"
            };
            tokio::spawn(async move {
                let _ = sup.terminate_worker(&id, reason).await;
            });
        } else if let Ok(mut state) = self.state.lock() {
            state.last_terminal_at_ms.insert(agent.id, now_millis());
        }
    }

    fn is_broken_run_state(state: HubRunState) -> bool {
        matches!(
            state,
            HubRunState::Interrupted | HubRunState::Failed | HubRunState::Cancelled
        )
    }

    fn should_hold_queued_run_for_recovery(&self, run: &HubRun) -> bool {
        let hub = self.store.hub();
        let Ok(Some(agent)) = hub.get_agent(&run.agent_id) else {
            return false;
        };
        if agent.role != HubAgentRole::Orchestrator {
            return false;
        }
        let Ok(runs) = hub.list_runs(Some(&agent.workspace), Some(&agent.id), 20) else {
            return false;
        };
        runs.into_iter()
            .filter(|candidate| {
                candidate.session_id == run.session_id
                    && candidate.id != run.id
                    && candidate.state != HubRunState::Queued
            })
            .max_by_key(|candidate| candidate.started_at_ms)
            .is_some_and(|latest| Self::is_broken_run_state(latest.state))
    }

    pub(crate) fn mark_session_policy_dirty(&self, session_id: &SessionId) {
        if let Ok(mut state) = self.state.lock() {
            state.policy_dirty_sessions.insert(session_id.clone());
        }
    }

    fn workspace_dispatch_held(&self, workspace: &str) -> bool {
        self.store
            .hub()
            .get_workspace_by_path(workspace)
            .ok()
            .flatten()
            .is_some_and(|ws| ws.dispatch_held)
    }

    fn take_session_policy_dirty(&self, session_id: &SessionId) -> bool {
        self.state
            .lock()
            .ok()
            .is_some_and(|mut state| state.policy_dirty_sessions.remove(session_id))
    }

    pub fn enqueue_run(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        origin: HubRunOrigin,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_with_images(agent, session_id, prompt, Vec::new(), origin)
    }

    pub fn enqueue_run_with_images(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        images: Vec<meerai_agents::PromptImage>,
        origin: HubRunOrigin,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_with_images_and_display(agent, session_id, prompt, None, images, origin)
    }

    pub fn enqueue_run_with_images_and_display(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        display: Option<String>,
        images: Vec<meerai_agents::PromptImage>,
        origin: HubRunOrigin,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_with_details_and_display(
            agent, session_id, prompt, display, images, origin, None, None, None, 0,
        )
    }

    pub fn enqueue_run_with_trigger(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        origin: HubRunOrigin,
        trigger_id: Option<String>,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_full(agent, session_id, prompt, origin, trigger_id, None)
    }

    pub fn enqueue_run_full(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        origin: HubRunOrigin,
        trigger_id: Option<String>,
        parent_run_id: Option<String>,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_full_with_images(
            agent,
            session_id,
            prompt,
            Vec::new(),
            origin,
            trigger_id,
            parent_run_id,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_run_full_with_images(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        images: Vec<meerai_agents::PromptImage>,
        origin: HubRunOrigin,
        trigger_id: Option<String>,
        parent_run_id: Option<String>,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_with_depth_and_images(
            agent,
            session_id,
            prompt,
            images,
            origin,
            trigger_id,
            parent_run_id,
            0,
        )
    }

    pub fn adopt_persisted_run(&self, run: HubRun) -> Result<HubRun, HubError> {
        let hub = self.store.hub();
        let Some(agent) = hub.get_agent(&run.agent_id)? else {
            if let Ok(Some(failed)) = hub.update_run_state(
                &run.id,
                HubRunState::Failed,
                None,
                None,
                Some("scheduled agent no longer exists"),
            ) {
                self.emit_sse(HubSseEvent::RunUpdated {
                    run: failed.clone(),
                });
                return Ok(failed);
            }
            return Ok(run);
        };
        if agent.state == HubAgentState::Terminated {
            let err_msg = format!("agent '{}' is terminated", agent.name);
            if let Ok(Some(failed)) =
                hub.update_run_state(&run.id, HubRunState::Failed, None, None, Some(&err_msg))
            {
                self.clear_task_active_run(&run.id);
                self.emit_sse(HubSseEvent::RunUpdated {
                    run: failed.clone(),
                });
                return Ok(failed);
            }
            return Ok(run);
        }
        self.emit_sse(HubSseEvent::RunUpdated { run: run.clone() });
        self.push_queued(&run, agent.id, run.chain_depth, Vec::new())?;
        self.dispatch_notify.notify_one();
        Ok(run)
    }

    pub fn resume_queued_runs(&self) -> Result<(), HubError> {
        for run in self.store.hub().list_queued_runs()? {
            if self.should_hold_queued_run_for_recovery(&run) {
                if let Ok(Some(held)) = self.store.hub().update_run_state(
                    &run.id,
                    HubRunState::Interrupted,
                    None,
                    None,
                    Some("skipped automatic resume: previous orchestrator run on this session did not complete cleanly"),
                ) {
                    self.emit_sse(HubSseEvent::RunUpdated { run: held });
                }
                continue;
            }
            self.adopt_persisted_run(run)?;
        }
        self.dispatch_notify.notify_one();
        Ok(())
    }

    fn push_queued(
        &self,
        run: &HubRun,
        agent_id: String,
        chain_depth: u32,
        images: Vec<meerai_agents::PromptImage>,
    ) -> Result<(), HubError> {
        self.push_queued_with_details(
            run,
            agent_id,
            chain_depth,
            images,
            None,
            QueuedPromptKind::User,
        )
    }

    fn push_queued_with_kind(
        &self,
        run: &HubRun,
        agent_id: String,
        chain_depth: u32,
        images: Vec<meerai_agents::PromptImage>,
        prompt_kind: QueuedPromptKind,
    ) -> Result<(), HubError> {
        self.push_queued_with_details(run, agent_id, chain_depth, images, None, prompt_kind)
    }

    fn push_queued_with_details(
        &self,
        run: &HubRun,
        agent_id: String,
        chain_depth: u32,
        images: Vec<meerai_agents::PromptImage>,
        display: Option<String>,
        prompt_kind: QueuedPromptKind,
    ) -> Result<(), HubError> {
        {
            let state = self
                .state
                .lock()
                .map_err(|_| HubError::Internal(anyhow::anyhow!("supervisor state poisoned")))?;
            if state.queue.iter().any(|queued| queued.run_id == run.id)
                || state.starting.contains_key(&run.id)
            {
                return Ok(());
            }
        }
        if !self
            .store
            .hub()
            .get_run(&run.id)?
            .is_some_and(|row| row.state == HubRunState::Queued)
        {
            return Ok(());
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| HubError::Internal(anyhow::anyhow!("supervisor state poisoned")))?;
        if state.queue.iter().any(|queued| queued.run_id == run.id)
            || state.starting.contains_key(&run.id)
        {
            return Ok(());
        }
        state.queue.push_back(QueuedRun {
            run_id: run.id.clone(),
            agent_id,
            session_id: SessionId::from(run.session_id.as_str()),
            prompt: run.prompt.clone(),
            display,
            images,
            origin: run.origin,
            chain_depth,
            prompt_kind,
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_run_with_depth(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        origin: HubRunOrigin,
        trigger_id: Option<String>,
        parent_run_id: Option<String>,
        chain_depth: u32,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_with_depth_and_images(
            agent,
            session_id,
            prompt,
            Vec::new(),
            origin,
            trigger_id,
            parent_run_id,
            chain_depth,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_run_with_depth_and_images(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        images: Vec<meerai_agents::PromptImage>,
        origin: HubRunOrigin,
        trigger_id: Option<String>,
        parent_run_id: Option<String>,
        chain_depth: u32,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_with_details(
            agent,
            session_id,
            prompt,
            images,
            origin,
            trigger_id,
            None,
            parent_run_id,
            chain_depth,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_run_with_details(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        images: Vec<meerai_agents::PromptImage>,
        origin: HubRunOrigin,
        trigger_id: Option<String>,
        task_id: Option<String>,
        parent_run_id: Option<String>,
        chain_depth: u32,
    ) -> Result<HubRun, HubError> {
        self.enqueue_run_with_details_and_display(
            agent,
            session_id,
            prompt,
            None,
            images,
            origin,
            trigger_id,
            task_id,
            parent_run_id,
            chain_depth,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_run_with_details_and_display(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        prompt: String,
        display: Option<String>,
        images: Vec<meerai_agents::PromptImage>,
        origin: HubRunOrigin,
        trigger_id: Option<String>,
        task_id: Option<String>,
        parent_run_id: Option<String>,
        chain_depth: u32,
    ) -> Result<HubRun, HubError> {
        if agent.state != HubAgentState::Active {
            return Err(HubError::Conflict(format!(
                "agent '{}' is {}",
                agent.name,
                agent.state.as_str()
            )));
        }
        check_agent_and_workspace_budget(&self.store, agent, now_millis())?;

        let hub = self.store.hub();
        let queued = hub.create_run(&NewHubRun {
            agent_id: agent.id.clone(),
            trigger_id,
            task_id,
            parent_run_id,
            chain_depth,
            session_id: session_id.to_string(),
            prompt: prompt.clone(),
            origin,
            state: HubRunState::Queued,
        })?;
        self.emit_sse(HubSseEvent::RunUpdated {
            run: queued.clone(),
        });
        self.push_queued_with_details(
            &queued,
            agent.id.clone(),
            chain_depth,
            images,
            display,
            QueuedPromptKind::User,
        )?;
        self.dispatch_notify.notify_one();
        Ok(queued)
    }

    pub(crate) fn enqueue_or_coalesce_operator_notice(
        &self,
        agent: &HubAgent,
        session_id: SessionId,
        notice_line: &str,
    ) -> Result<HubRun, HubError> {
        if agent.state != HubAgentState::Active {
            return Err(HubError::Conflict(format!(
                "agent '{}' is {}",
                agent.name,
                agent.state.as_str()
            )));
        }
        check_agent_and_workspace_budget(&self.store, agent, now_millis())?;

        let bullet = format!("- {}", notice_line.trim());
        let existing_update = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| HubError::Internal(anyhow::anyhow!("supervisor state poisoned")))?;
            state
                .queue
                .iter_mut()
                .find(|queued| {
                    queued.session_id == session_id
                        && queued.prompt_kind == QueuedPromptKind::OperatorNotice
                })
                .map(|queued| {
                    if !queued.prompt.lines().any(|line| line.trim() == bullet) {
                        queued.prompt.push('\n');
                        queued.prompt.push_str(&bullet);
                    }
                    (queued.run_id.clone(), queued.prompt.clone())
                })
        };

        let hub = self.store.hub();
        if let Some((run_id, updated_prompt)) = existing_update {
            hub.update_run_prompt(&run_id, &updated_prompt)?;
            let updated = hub
                .get_run(&run_id)?
                .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
            self.emit_sse(HubSseEvent::RunUpdated {
                run: updated.clone(),
            });
            return Ok(updated);
        }

        let prompt = format!("Operator updates (continue your task):\n{bullet}");
        let queued = hub.create_run(&NewHubRun {
            agent_id: agent.id.clone(),
            trigger_id: None,
            task_id: None,
            parent_run_id: None,
            chain_depth: 0,
            session_id: session_id.to_string(),
            prompt,
            origin: HubRunOrigin::Manual,
            state: HubRunState::Queued,
        })?;
        self.emit_sse(HubSseEvent::RunUpdated {
            run: queued.clone(),
        });
        self.push_queued_with_kind(
            &queued,
            agent.id.clone(),
            0,
            Vec::new(),
            QueuedPromptKind::OperatorNotice,
        )?;
        self.dispatch_notify.notify_one();
        Ok(queued)
    }

    pub async fn enqueue_coalesced_wakeup(
        self: &Arc<Self>,
        workspace: &str,
        parent_run_id: Option<String>,
        chain_depth: u32,
        line: &str,
    ) -> Option<HubRun> {
        self.record_signal_and_deliver(
            workspace,
            parent_run_id,
            chain_depth,
            HubSignalKind::WorkerTransition,
            line,
        )
        .await
    }

    pub async fn record_signal_and_deliver(
        self: &Arc<Self>,
        workspace: &str,
        parent_run_id: Option<String>,
        chain_depth: u32,
        kind: HubSignalKind,
        line: &str,
    ) -> Option<HubRun> {
        if chain_depth > self.runtime.max_chain_depth {
            return None;
        }
        let _ = self.store.hub_signals().record(&NewHubSignal {
            workspace: workspace.to_string(),
            agent_id: None,
            run_id: parent_run_id.clone(),
            kind,
            payload: line.to_string(),
            chain_depth,
        });
        self.deliver_pending_signals(workspace, parent_run_id, chain_depth)
            .await
    }

    pub async fn deliver_pending_signals(
        self: &Arc<Self>,
        workspace: &str,
        parent_run_id: Option<String>,
        chain_depth: u32,
    ) -> Option<HubRun> {
        let lock = {
            let Ok(mut map) = self.wakeup_locks.lock() else {
                return None;
            };
            map.entry(workspace.to_string())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        let _guard = lock.lock().await;

        let hub = self.store.hub();
        let orchestrator = hub
            .active_orchestrator_for_workspace(workspace)
            .ok()
            .flatten()?;
        if hub
            .get_workspace_by_path(workspace)
            .ok()
            .flatten()
            .is_some_and(|ws| ws.dispatch_held)
        {
            return None;
        }
        let all_pending: Vec<_> = self
            .store
            .hub_signals()
            .list_pending(workspace)
            .ok()?
            .into_iter()
            .filter(|signal| signal.kind != HubSignalKind::HubRestarted)
            .collect();
        if all_pending.is_empty() {
            return None;
        }
        let mut pending = Vec::new();
        let mut dropped_ids = Vec::new();
        for signal in all_pending {
            let depth = signal.chain_depth.max(chain_depth);
            if depth > self.runtime.max_chain_depth {
                dropped_ids.push(signal.id);
            } else {
                pending.push(signal);
            }
        }
        if !dropped_ids.is_empty() {
            let _ = self.store.hub_signals().mark_delivered(&dropped_ids);
        }
        if pending.is_empty() {
            return None;
        }
        let combined = pending
            .iter()
            .map(|signal| signal.payload.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let effective_depth = pending
            .iter()
            .map(|signal| signal.chain_depth)
            .max()
            .unwrap_or(chain_depth)
            .max(chain_depth);

        // Coalesce into an already-queued chain run on this orchestrator if present.
        let coalesced_id = {
            let Ok(mut state) = self.state.lock() else {
                return None;
            };
            if let Some(existing) = state
                .queue
                .iter_mut()
                .find(|q| q.agent_id == orchestrator.id && q.origin == HubRunOrigin::Chain)
            {
                existing.prompt.push('\n');
                existing.prompt.push_str(&combined);
                existing.chain_depth = existing.chain_depth.max(effective_depth);
                Some((existing.run_id.clone(), existing.prompt.clone()))
            } else {
                None
            }
        };
        if let Some((run_id, merged)) = coalesced_id {
            let _ = hub.update_run_prompt(&run_id, &merged);
            let ids: Vec<String> = pending.iter().map(|signal| signal.id.clone()).collect();
            let _ = self.store.hub_signals().mark_delivered(&ids);
            if let Ok(Some(run)) = hub.get_run(&run_id) {
                self.emit_sse(HubSseEvent::RunUpdated { run: run.clone() });
                return Some(run);
            }
            return None;
        }

        // A running chain turn already owns the orchestrator's ops thread. Leave
        // the signals pending; finalize_completed_run delivers them at the boundary.
        let chain_turn_active = self.state.lock().ok().is_some_and(|state| {
            state
                .active
                .values()
                .any(|run| run.agent_id == orchestrator.id && run.origin == HubRunOrigin::Chain)
        });
        if chain_turn_active {
            return None;
        }

        let session_id = open_or_create_internal_thread(
            &self.store,
            &self.registry,
            &self.opener,
            self.data_dir.as_deref(),
            &orchestrator,
            DEFAULT_MAX_TURN_SECS,
        )
        .await
        .ok()?;

        let run = self
            .enqueue_run_with_depth(
                &orchestrator,
                session_id,
                combined,
                HubRunOrigin::Chain,
                None,
                parent_run_id,
                effective_depth,
            )
            .ok()?;
        let ids: Vec<String> = pending.iter().map(|signal| signal.id.clone()).collect();
        let _ = self.store.hub_signals().mark_delivered(&ids);
        Some(run)
    }

    pub fn notify_dispatch(&self) {
        self.dispatch_notify.notify_one();
    }

    pub fn remove_session_queue(&self, session_id: &SessionId) {
        if let Ok(mut state) = self.state.lock() {
            state.queue.retain(|q| &q.session_id != session_id);
            if let Some(mut active) = state.active.remove(session_id) {
                active.deadline.abort_task();
            }
        }
        self.dispatch_notify.notify_one();
    }

    pub fn active_run_id(&self, session_id: &SessionId) -> Option<String> {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.active.get(session_id).map(|run| run.run_id.clone()))
    }

    pub fn active_chain_depth(&self, agent_id: &str) -> u32 {
        self.state
            .lock()
            .ok()
            .and_then(|state| {
                state
                    .active
                    .values()
                    .filter(|run| run.agent_id == agent_id)
                    .map(|run| run.chain_depth)
                    .max()
            })
            .unwrap_or(0)
    }

    fn emit_sse(&self, event: HubSseEvent) {
        let _ = self.sse_tx.send(event);
    }

    pub(crate) fn emit_activity(&self, activity: HubAgentActivityDto) {
        if let Ok(mut map) = self.latest_activity.lock() {
            map.insert(activity.agent_id.clone(), activity.clone());
        }
        self.emit_sse(HubSseEvent::AgentActivity { activity });
    }

    pub fn list_activity(&self, workspace: Option<&str>) -> Vec<HubAgentActivityDto> {
        let mut items: Vec<HubAgentActivityDto> = self
            .latest_activity
            .lock()
            .map(|map| {
                map.values()
                    .filter(|item| workspace.is_none_or(|ws| item.workspace == ws))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        items.sort_by_key(|a| std::cmp::Reverse(a.updated_at_ms));
        items
    }

    fn spawn_dispatcher_loop(self: &Arc<Self>) -> JoinHandle<()> {
        let sup = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                sup.dispatch_notify.notified().await;
                sup.drain_dispatchable().await;
            }
        })
    }

    async fn drain_dispatchable(self: &Arc<Self>) {
        loop {
            let Ok(permit) = self.active_semaphore.clone().try_acquire_owned() else {
                break;
            };
            let Some(permit) = self.try_resume_parked_run(permit) else {
                continue;
            };
            let candidates = {
                let Ok(state) = self.state.lock() else {
                    break;
                };
                state
                    .queue
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| !state.active.contains_key(&item.session_id))
                    .map(|(idx, item)| (idx, item.clone()))
                    .collect::<Vec<_>>()
            };
            if candidates.is_empty() {
                drop(permit);
                break;
            }

            let mut picked: Option<(QueuedRun, HubAgent, Option<WriteLockGuard>)> = None;
            let mut drop_failed: Vec<(String, String)> = Vec::new();

            for (_, item) in candidates {
                let agent = match self.store.hub().get_agent(&item.agent_id) {
                    Ok(Some(agent)) => agent,
                    Ok(None) => {
                        drop_failed.push((item.run_id, "agent no longer exists".to_string()));
                        continue;
                    }
                    Err(err) => {
                        drop_failed.push((item.run_id, err.to_string()));
                        continue;
                    }
                };
                if agent.state == HubAgentState::Terminated {
                    drop_failed
                        .push((item.run_id, format!("agent '{}' is terminated", agent.name)));
                    continue;
                }
                if agent.state != HubAgentState::Active {
                    continue;
                }
                if self.workspace_dispatch_held(&agent.workspace) {
                    continue;
                }
                let now = now_millis();
                let (inflight_agent, inflight_ws) = {
                    let Ok(state) = self.state.lock() else {
                        break;
                    };
                    inflight_budget_totals(&state, &agent, now)
                };
                if let Err(HubError::BudgetExceeded(msg)) =
                    check_agent_and_workspace_budget_with_inflight(
                        &self.store,
                        &agent,
                        now,
                        inflight_agent,
                        inflight_ws,
                    )
                {
                    drop_failed.push((item.run_id, msg));
                    continue;
                }
                let conc_blocked = {
                    let Ok(state) = self.state.lock() else {
                        break;
                    };
                    agent
                        .max_concurrency
                        .is_some_and(|max| state.active_for_agent(&agent.id) >= max as usize)
                };
                if conc_blocked {
                    continue;
                }

                let lock_paths = resolve_write_lock_paths(&self.store, &agent);
                let write_guard = if lock_paths.is_empty() {
                    None
                } else {
                    match try_acquire_write_lock(&self.write_locks, &lock_paths) {
                        Some(guard) => Some(guard),
                        None => continue,
                    }
                };

                picked = Some((item, agent, write_guard));
                break;
            }

            for (run_id, reason) in drop_failed {
                let agent_id_opt = {
                    let Ok(mut state) = self.state.lock() else {
                        break;
                    };
                    let Some(pos) = state.queue.iter().position(|item| item.run_id == run_id)
                    else {
                        continue;
                    };
                    state.queue.remove(pos).map(|q| q.agent_id)
                };
                self.clear_task_active_run(&run_id);
                if let Ok(Some(failed)) = self.store.hub().update_run_state(
                    &run_id,
                    HubRunState::Failed,
                    None,
                    None,
                    Some(&reason),
                ) {
                    self.emit_sse(HubSseEvent::RunUpdated { run: failed });
                }
                if let Some(aid) = agent_id_opt {
                    self.handle_worker_after_terminal_run(&aid);
                }
            }

            let Some((queued, agent, write_guard)) = picked else {
                drop(permit);
                break;
            };

            let removed = {
                let Ok(mut state) = self.state.lock() else {
                    break;
                };
                let pos = state.queue.iter().position(|q| q.run_id == queued.run_id);
                let removed = pos.and_then(|idx| state.queue.remove(idx));
                if let Some(run) = &removed {
                    state
                        .starting
                        .insert(run.run_id.clone(), run.agent_id.clone());
                }
                removed
            };
            let Some(queued) = removed else {
                drop(write_guard);
                drop(permit);
                continue;
            };

            self.start_picked_run(queued, agent, permit, write_guard)
                .await;
        }
    }

    fn sync_live_model(&self, agent: &HubAgent) {
        if let Ok(threads) = self.store.hub().list_agent_threads(&agent.id) {
            for thread in threads {
                let sid = SessionId::from(thread.session_id.as_str());
                if self.registry.has_session(&sid) {
                    let (effective_provider, effective_model) =
                        crate::runner::resolve_agent_effective_provider_model(&self.store, agent);
                    sync_thread_model(
                        self.opener.as_ref(),
                        &self.registry,
                        &sid,
                        effective_provider.as_deref().unwrap_or_default(),
                        effective_model.as_deref(),
                    );
                }
            }
        }
    }

    async fn start_picked_run(
        self: &Arc<Self>,
        queued: QueuedRun,
        agent: HubAgent,
        permit: OwnedSemaphorePermit,
        write_guard: Option<WriteLockGuard>,
    ) {
        if self.take_session_policy_dirty(&queued.session_id) {
            let _ = self.registry.close_if_idle(&queued.session_id);
        }
        if !self.registry.has_session(&queued.session_id) {
            match self
                .opener
                .open_hub_session(&queued.session_id, &agent.id, DEFAULT_MAX_TURN_SECS)
                .await
            {
                Ok(opened) => {
                    self.registry.register_opened(opened);
                }
                Err(err) => {
                    drop(write_guard);
                    drop(permit);
                    let removed_starting = {
                        let Ok(mut state) = self.state.lock() else {
                            return;
                        };
                        state.starting.remove(&queued.run_id).is_some()
                    };
                    if !removed_starting {
                        return;
                    }
                    self.clear_task_active_run(&queued.run_id);
                    if let Ok(Some(failed)) = self.store.hub().update_run_state(
                        &queued.run_id,
                        HubRunState::Failed,
                        None,
                        None,
                        Some(&err.to_string()),
                    ) {
                        self.emit_sse(HubSseEvent::RunUpdated { run: failed });
                    }
                    self.handle_worker_after_terminal_run(&queued.agent_id);
                    self.dispatch_notify.notify_one();
                    return;
                }
            }
        } else {
            self.sync_live_model(&agent);
        }

        if agent.role == HubAgentRole::Orchestrator
            && let Ok(mut brief) = build_orchestrator_runtime_context(
                &self.store,
                &agent.workspace,
                self.runtime.stall_warn_secs,
                now_millis(),
            )
        {
            let data_dir = self.data_dir.clone();
            let ws = agent.workspace.clone();
            if crate::checkpoints::checkpoint_repo_dir(data_dir.as_deref(), Path::new(&ws))
                .join("HEAD")
                .exists()
                && let Ok(section) = tokio::task::spawn_blocking(move || {
                    let mut section = String::new();
                    crate::context::append_checkpoints_section(
                        &mut section,
                        &ws,
                        data_dir.as_deref(),
                    );
                    section
                })
                .await
                && !section.is_empty()
            {
                if let Some(idx) = brief.rfind("</hub_runtime_context>") {
                    brief.insert_str(idx, &section);
                } else {
                    brief.push_str(&section);
                }
            }
            let writable = agent.tool_profile != meerai_store::HubToolProfile::Readonly
                && !agent.approval_mode.eq_ignore_ascii_case("plan");
            let runtime_body = meerai_host::binaries::format_workspace_environment_section(
                Path::new(&agent.workspace),
                self.data_dir.as_deref(),
                crate::binaries::HUB_BINARY_IDS,
                writable,
                "hub_cache",
                "call `hub-request_binary(binary_id: \"{id}\", reason: \"...\")`",
            );
            let runtime_section = format!("[Runtime]\n{runtime_body}\n");
            if let Some(idx) = brief.rfind("</hub_runtime_context>") {
                brief.insert_str(idx, &runtime_section);
            } else {
                brief.push_str(&runtime_section);
            }
            let appended = self
                .opener
                .append_session_event(
                    &queued.session_id,
                    SessionEvent::UserMessage {
                        source: InputSource::RuntimeContext,
                        content: vec![ContentBlock::Text(brief)],
                    },
                )
                .await
                .is_ok();
            if appended {
                let delivered: Vec<String> = self
                    .store
                    .hub_signals()
                    .list_pending(&agent.workspace)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|signal| signal.kind == HubSignalKind::HubRestarted)
                    .map(|signal| signal.id)
                    .collect();
                let _ = self.store.hub_signals().mark_delivered(&delivered);
            }
        }

        let now = now_millis();
        let window_start_ms = agent.cost_window.window_start_ms(now);
        let baseline_cost_usd = self
            .store
            .usage()
            .cost_by_agent_since(&agent.id, window_start_ms)
            .unwrap_or(0.0);
        let ws_record = self
            .store
            .hub()
            .get_workspace_by_path(&agent.workspace)
            .ok()
            .flatten();
        let workspace_max_cost_usd = ws_record.as_ref().and_then(|w| w.max_cost_usd);
        let workspace_cost_window = ws_record.map_or(HubCostWindow::Lifetime, |w| w.cost_window);
        let workspace_window_start_ms = workspace_cost_window.window_start_ms(now);
        let baseline_workspace_cost_usd = self
            .store
            .usage()
            .cost_by_workspace_since(&agent.workspace, workspace_window_start_ms)
            .unwrap_or(0.0);
        let pre_run_checkpoint_id = if agent.tool_profile != meerai_store::HubToolProfile::Readonly
            && !agent.approval_mode.eq_ignore_ascii_case("plan")
            && agent.workspace_isolation != HubWorkspaceIsolation::GitWorktree
            && crate::commit::workspace_auto_commit_enabled(&self.store, &agent.workspace)
            && meerai_host::is_git_repo(Path::new(&agent.workspace))
        {
            let ws_path = PathBuf::from(&agent.workspace);
            let data_dir = self.data_dir.clone();
            let label = format!("Pre-run: {}", agent.name);
            let created_by = format!("agent:{}", agent.id);
            let run_tag = queued.run_id.clone();
            match tokio::task::spawn_blocking(move || {
                crate::checkpoints::create_checkpoint(
                    &ws_path,
                    data_dir.as_deref(),
                    crate::checkpoints::CheckpointCreateRequest {
                        label,
                        created_by,
                        reason: Some("Pre-run snapshot for auto-commit".to_string()),
                        snapshot_id: None,
                        tags: vec!["hub".to_string(), "pre_run".to_string(), run_tag],
                    },
                )
            })
            .await
            {
                Ok(Ok(cp)) => Some(cp.id),
                Ok(Err(err)) => {
                    eprintln!("meerai-hub: pre-run checkpoint failed for {}: {err}", agent.id);
                    None
                }
                Err(err) => {
                    eprintln!("meerai-hub: pre-run checkpoint join failed for {}: {err}", agent.id);
                    None
                }
            }
        } else {
            None
        };

        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.starting.remove(&queued.run_id).is_none() {
            drop(state);
            drop(write_guard);
            drop(permit);
            self.registry.close_if_idle(&queued.session_id);
            self.dispatch_notify.notify_one();
            return;
        }
        let run_deadline = Duration::from_secs(agent.run_deadline_secs);
        let deadline_task = if !run_deadline.is_zero() {
            Some(self.spawn_deadline_timer(
                queued.session_id.clone(),
                queued.run_id.clone(),
                run_deadline,
            ))
        } else {
            None
        };

        state.active.insert(
            queued.session_id.clone(),
            ActiveRunState {
                run_id: queued.run_id.clone(),
                agent_id: agent.id.clone(),
                agent_name: agent.name.clone(),
                workspace: agent.workspace.clone(),
                origin: queued.origin,
                chain_depth: queued.chain_depth,
                agent_budget: CostBudget::new(
                    agent.max_cost_usd,
                    agent.cost_window,
                    window_start_ms,
                    baseline_cost_usd,
                ),
                workspace_budget: CostBudget::new(
                    workspace_max_cost_usd,
                    workspace_cost_window,
                    workspace_window_start_ms,
                    baseline_workspace_cost_usd,
                ),
                live_cost_usd: 0.0,
                deadline: RunDeadline::new(run_deadline, deadline_task),
                park: ParkState::default(),
                active_permit: Some(permit),
                write_guard,
                pre_run_checkpoint_id,
                budget_exceeded: None,
                latest_prompt_tokens: None,
                last_event_at_ms: now,
            },
        );

        if let Ok(Some(running)) = self.store.hub().update_run_state(
            &queued.run_id,
            HubRunState::Running,
            None,
            None,
            None,
        ) {
            self.emit_sse(HubSseEvent::RunUpdated { run: running });
        }

        let prompt_source = match queued.origin {
            HubRunOrigin::Manual => PromptSourceKind::User,
            HubRunOrigin::Chain => PromptSourceKind::Chain,
            HubRunOrigin::Schedule => PromptSourceKind::Schedule,
            HubRunOrigin::Webhook => PromptSourceKind::Webhook,
        };
        let submit = if queued.images.is_empty() {
            self.registry.submit_prompt_with_source(
                &queued.session_id,
                queued.prompt,
                queued.display,
                Some(prompt_source),
            )
        } else {
            self.registry.submit_command_with_images(
                &queued.session_id,
                queued.prompt,
                queued.images,
                Some(prompt_source),
            )
        };
        if let Err(err) = submit {
            if let Some(mut active) = state.active.remove(&queued.session_id) {
                active.deadline.abort_task();
            }
            drop(state);
            self.clear_task_active_run(&queued.run_id);
            if let Ok(Some(failed)) = self.store.hub().update_run_state(
                &queued.run_id,
                HubRunState::Failed,
                None,
                None,
                Some(&err.to_string()),
            ) {
                self.emit_sse(HubSseEvent::RunUpdated { run: failed });
            }
            self.handle_worker_after_terminal_run(&queued.agent_id);
            self.dispatch_notify.notify_one();
        }
    }

    fn spawn_deadline_timer(
        self: &Arc<Self>,
        session_id: SessionId,
        run_id: String,
        remaining: Duration,
    ) -> JoinHandle<()> {
        let sup = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(remaining).await;
            let should_cancel = {
                let Ok(mut state) = sup.state.lock() else {
                    return;
                };
                if let Some(active) = state.active.get_mut(&session_id)
                    && active.run_id == run_id
                    && !active.park.parked
                {
                    active.deadline.exceeded = true;
                    true
                } else {
                    false
                }
            };
            if should_cancel {
                let _ = sup.registry.cancel_turn(&session_id);
            }
        })
    }

    fn spawn_lifecycle_loop(
        self: &Arc<Self>,
        mut lifecycle_rx: mpsc::UnboundedReceiver<SessionLifecycleEvent>,
    ) -> JoinHandle<()> {
        let sup = Arc::clone(self);
        tokio::spawn(async move {
            while let Some(event) = lifecycle_rx.recv().await {
                sup.handle_lifecycle_event(event);
            }
        })
    }

    fn handle_lifecycle_event(self: &Arc<Self>, event: SessionLifecycleEvent) {
        match event {
            SessionLifecycleEvent::TurnStarted { session_id, .. }
            | SessionLifecycleEvent::Activity { session_id } => {
                let run_id = self.touch_active_run(&session_id);
                if let Some(run_id) = run_id {
                    let _ = self.store.hub().touch_run_event(&run_id, None);
                }
            }
            SessionLifecycleEvent::ApprovalRequested { session_id, .. } => {
                self.park_active_run(&session_id, HubParkedReason::Approval, None);
            }
            SessionLifecycleEvent::QuestionAsked {
                session_id,
                request,
            } => {
                let summary = format_question_request(&request);
                self.park_active_run(&session_id, HubParkedReason::Question, Some(summary));
            }
            SessionLifecycleEvent::ApprovalResolved { .. } => {
                self.emit_sse(HubSseEvent::InboxUpdated);
            }
            SessionLifecycleEvent::QuestionResolved {
                session_id,
                request_id,
            } => {
                self.clear_question_escalation(session_id.as_str(), request_id.as_str());
                self.emit_sse(HubSseEvent::InboxUpdated);
            }
            SessionLifecycleEvent::UsageUpdated {
                session_id,
                usage,
                est_cost_usd,
                ..
            } => {
                let prompt_tokens = usage.prompt_tokens.and_then(|v| u64::try_from(v).ok());
                self.handle_usage_updated(&session_id, est_cost_usd, prompt_tokens);
            }
            SessionLifecycleEvent::TurnCompleted {
                session_id, reason, ..
            } => {
                self.finalize_completed_run(&session_id, reason);
            }
            SessionLifecycleEvent::WorkerExited { session_id, .. } => {
                self.finalize_crashed_run(&session_id);
            }
            SessionLifecycleEvent::Error { .. } => {}
        }
    }

    fn touch_active_run(&self, session_id: &SessionId) -> Option<String> {
        let mut state = self.state.lock().ok()?;
        let active = state.active.get_mut(session_id)?;
        active.last_event_at_ms = now_millis();
        Some(active.run_id.clone())
    }

    fn has_pending_live_input(
        &self,
        session_id: &SessionId,
        wait_requests: &HashSet<String>,
    ) -> bool {
        !wait_requests.is_empty()
            || self
                .registry
                .session_detail(session_id)
                .is_some_and(|detail| {
                    !detail.pending_approvals.is_empty() || !detail.pending_questions.is_empty()
                })
    }

    fn park_active_run(
        self: &Arc<Self>,
        session_id: &SessionId,
        reason: HubParkedReason,
        question_summary: Option<String>,
    ) {
        match reason {
            HubParkedReason::Approval => {
                if self
                    .registry
                    .session_detail(session_id)
                    .is_some_and(|detail| detail.pending_approvals.is_empty())
                {
                    return;
                }
            }
            HubParkedReason::Question => {
                if self
                    .registry
                    .session_detail(session_id)
                    .is_some_and(|detail| detail.pending_questions.is_empty())
                {
                    return;
                }
            }
            HubParkedReason::Env | HubParkedReason::Permission | HubParkedReason::Worker => {}
        }
        let notify = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            let Some(active) = state.active.get_mut(session_id) else {
                return;
            };
            if matches!(
                reason,
                HubParkedReason::Env | HubParkedReason::Permission | HubParkedReason::Worker
            ) && active.park.wait_requests.is_empty()
            {
                return;
            }
            active.deadline.pause();
            active.active_permit.take();
            active.write_guard.take();
            active.park.parked = true;
            if let Ok(Some(updated)) = self.store.hub().update_run_state(
                &active.run_id,
                HubRunState::Parked,
                Some(reason),
                None,
                None,
            ) {
                self.emit_sse(HubSseEvent::RunUpdated { run: updated });
            }
            if reason == HubParkedReason::Question {
                active.park.notified_reason = Some(reason);
                Some((
                    Some((
                        active.run_id.clone(),
                        active.agent_id.clone(),
                        active.chain_depth,
                    )),
                    active.agent_id.clone(),
                    active.workspace.clone(),
                ))
            } else if active.park.notified_reason != Some(reason) {
                active.park.notified_reason = Some(reason);
                Some((None, active.agent_id.clone(), active.workspace.clone()))
            } else {
                None
            }
        };
        if let Some((manager_target, agent_id, workspace)) = notify {
            let detail = question_summary
                .unwrap_or_else(|| format!("waiting for operator input ({})", reason.as_str()));
            if let Some((run_id, worker_agent_id, chain_depth)) = manager_target {
                self.maybe_notify_manager(
                    worker_agent_id,
                    run_id,
                    chain_depth.saturating_add(1),
                    WorkerTransition::Parked,
                    detail,
                );
            } else {
                self.emit_activity(HubAgentActivityDto {
                    agent_id,
                    workspace,
                    session_id: session_id.to_string(),
                    kind: HubActivityKind::Waiting,
                    summary: collapse_snippet(&detail, 140),
                    active_tool: None,
                    active_subagent: None,
                    peer_agent_id: None,
                    direction: None,
                    updated_at_ms: now_millis(),
                });
            }
        }
        if reason != HubParkedReason::Worker {
            self.emit_sse(HubSseEvent::InboxUpdated);
        }
        self.dispatch_notify.notify_one();
    }

    pub(crate) fn park_for_wait(
        self: &Arc<Self>,
        session_id: &SessionId,
        reason: HubParkedReason,
        wait_key: &str,
        detail: String,
    ) {
        if let Ok(mut state) = self.state.lock()
            && let Some(active) = state.active.get_mut(session_id)
        {
            active.park.wait_requests.insert(wait_key.to_owned());
        }
        self.park_active_run(session_id, reason, Some(detail));
    }

    pub(crate) fn release_wait(
        &self,
        session_id: &SessionId,
        wait_key: &str,
    ) -> Option<tokio::sync::oneshot::Receiver<()>> {
        let mut state = self.state.lock().ok()?;
        let active = state.active.get_mut(session_id)?;
        active.park.wait_requests.remove(wait_key);
        if !active.park.wait_requests.is_empty() || !active.park.parked {
            return None;
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        active
            .park
            .pending_inputs
            .push_back(ParkedInput::WaitResume(tx));
        self.dispatch_notify.notify_one();
        Some(rx)
    }

    pub(crate) fn abandon_wait(&self, session_id: &SessionId, wait_key: &str) {
        if let Ok(mut state) = self.state.lock()
            && let Some(active) = state.active.get_mut(session_id)
        {
            active.park.wait_requests.remove(wait_key);
            if active.park.wait_requests.is_empty() && active.park.parked {
                let (tx, _rx) = tokio::sync::oneshot::channel();
                active
                    .park
                    .pending_inputs
                    .push_back(ParkedInput::WaitResume(tx));
                self.dispatch_notify.notify_one();
            }
        }
    }

    pub(crate) fn has_queued_approval(
        &self,
        session_id: &SessionId,
        request_id: &RequestId,
    ) -> bool {
        self.state.lock().ok().is_some_and(|state| {
            state.active.get(session_id).is_some_and(|active| {
                active
                    .park
                    .pending_inputs
                    .iter()
                    .any(|item| matches!(item, ParkedInput::Approval(id, _, _) if id == request_id))
            })
        })
    }

    pub(crate) fn has_queued_question(
        &self,
        session_id: &SessionId,
        request_id: &RequestId,
    ) -> bool {
        self.state.lock().ok().is_some_and(|state| {
            state.active.get(session_id).is_some_and(|active| {
                active
                    .park
                    .pending_inputs
                    .iter()
                    .any(|item| matches!(item, ParkedInput::Question(id, _) if id == request_id))
            })
        })
    }

    pub(crate) fn queue_parked_input(
        &self,
        session_id: &SessionId,
        input: ParkedInput,
    ) -> Result<ParkedInputDispatch, HubError> {
        let mut state = self.state.lock().map_err(|_| {
            HubError::Internal(anyhow::anyhow!("hub supervisor state lock poisoned"))
        })?;
        let active = state
            .active
            .get_mut(session_id)
            .ok_or_else(|| HubError::Conflict("the run is no longer active".into()))?;
        if !active.park.parked {
            drop(state);
            let res = match input {
                ParkedInput::Approval(id, decision, scope) => self
                    .registry
                    .decide_approval(session_id, id, decision, scope),
                ParkedInput::Question(id, answers) => {
                    self.registry.answer_question(session_id, id, answers)
                }
                ParkedInput::WaitResume(tx) => {
                    let _ = tx.send(());
                    Ok(())
                }
            };
            return match res {
                Ok(()) => {
                    self.emit_sse(HubSseEvent::InboxUpdated);
                    Ok(ParkedInputDispatch::Delivered)
                }
                Err(
                    meerai_host::HostError::WorkerClosed
                    | meerai_host::HostError::SessionNotFound(_)
                    | meerai_host::HostError::StaleRequest(_),
                ) => Err(HubError::Conflict("the run is no longer active".into())),
                Err(err) => Err(HubError::Conflict(err.to_string())),
            };
        }
        if let Some(existing) = active
            .park
            .pending_inputs
            .iter_mut()
            .find(|existing| existing.matches_request(&input))
        {
            *existing = input;
        } else {
            active.park.pending_inputs.push_back(input);
        }
        let ready_to_resume = if active.park.wait_requests.is_empty() {
            let uncovered = self.registry.session_detail(session_id).is_some_and(|detail| {
                detail.pending_approvals.iter().any(|req| {
                    !active.park.pending_inputs.iter().any(
                        |item| matches!(item, ParkedInput::Approval(id, _, _) if id == &req.request_id),
                    )
                }) || detail.pending_questions.iter().any(|req| {
                    !active.park.pending_inputs.iter().any(
                        |item| matches!(item, ParkedInput::Question(id, _) if id == &req.request_id),
                    )
                })
            });
            !uncovered
        } else {
            false
        };
        let activity_target =
            ready_to_resume.then(|| (active.agent_id.clone(), active.workspace.clone()));
        drop(state);
        if let Some((agent_id, workspace)) = activity_target {
            self.emit_activity(HubAgentActivityDto {
                agent_id,
                workspace,
                session_id: session_id.to_string(),
                kind: HubActivityKind::Working,
                summary: "Resuming (waiting for workspace lock)…".to_string(),
                active_tool: None,
                active_subagent: None,
                peer_agent_id: None,
                direction: None,
                updated_at_ms: now_millis(),
            });
        }
        self.emit_sse(HubSseEvent::InboxUpdated);
        self.dispatch_notify.notify_one();
        Ok(ParkedInputDispatch::Queued)
    }

    fn try_resume_parked_run(
        self: &Arc<Self>,
        permit: OwnedSemaphorePermit,
    ) -> Option<OwnedSemaphorePermit> {
        let mut failed_runs: Vec<(SessionId, ActiveRunState, String)> = Vec::new();
        let mut remaining_permit = Some(permit);
        {
            let Ok(mut state) = self.state.lock() else {
                return remaining_permit;
            };
            let ready: Vec<_> = state
                .active
                .iter()
                .filter(|(_, run)| run.park.parked && !run.park.pending_inputs.is_empty())
                .map(|(sid, run)| (sid.clone(), run.agent_id.clone()))
                .collect();
            for (sid, agent_id) in ready {
                let Ok(Some(agent)) = self.store.hub().get_agent(&agent_id) else {
                    continue;
                };
                if agent.state != HubAgentState::Active
                    || agent
                        .max_concurrency
                        .is_some_and(|max| state.active_for_agent(&agent_id) >= max as usize)
                {
                    continue;
                }
                let now = now_millis();
                let (inflight_agent, inflight_ws) = inflight_budget_totals(&state, &agent, now);
                if let Err(HubError::BudgetExceeded(msg)) =
                    check_agent_and_workspace_budget_with_inflight(
                        &self.store,
                        &agent,
                        now,
                        inflight_agent,
                        inflight_ws,
                    )
                {
                    if let Some(active) = state.active.get_mut(&sid) {
                        active.park.pending_inputs.clear();
                        active.budget_exceeded = Some(msg.clone());
                    }
                    if self.registry.cancel_turn(&sid).is_err()
                        && let Some(mut failed) = state.active.remove(&sid)
                    {
                        failed.deadline.abort_task();
                        failed.write_guard.take();
                        failed.active_permit.take();
                        failed_runs.push((sid, failed, msg));
                    }
                    continue;
                }
                let lock_paths = resolve_write_lock_paths(&self.store, &agent);
                let write_guard = if lock_paths.is_empty() {
                    None
                } else {
                    let Some(guard) = try_acquire_write_lock(&self.write_locks, &lock_paths) else {
                        continue;
                    };
                    Some(guard)
                };
                let Some(active) = state.active.get_mut(&sid) else {
                    drop(write_guard);
                    continue;
                };
                let remaining = active.deadline.remaining();
                if !active.deadline.limit.is_zero() && remaining.is_zero() {
                    active.park.pending_inputs.clear();
                    active.deadline.exceeded = true;
                    drop(write_guard);
                    let _ = self.registry.cancel_turn(&sid);
                    continue;
                }
                let queued_inputs: Vec<_> = active.park.pending_inputs.drain(..).collect();
                if queued_inputs.is_empty() {
                    drop(write_guard);
                    continue;
                }
                let mut worker_failed = false;
                for input in queued_inputs {
                    let sent = match input {
                        ParkedInput::Approval(id, decision, scope) => {
                            self.registry.decide_approval(&sid, id, decision, scope)
                        }
                        ParkedInput::Question(id, answers) => {
                            self.registry.answer_question(&sid, id, answers)
                        }
                        ParkedInput::WaitResume(tx) => {
                            let _ = tx.send(());
                            Ok(())
                        }
                    };
                    if !matches!(sent, Ok(()) | Err(meerai_host::HostError::StaleRequest(_))) {
                        worker_failed = true;
                        break;
                    }
                }
                if worker_failed {
                    drop(write_guard);
                    if let Some(mut failed) = state.active.remove(&sid) {
                        failed.deadline.abort_task();
                        failed.write_guard.take();
                        failed.active_permit.take();
                        failed_runs.push((
                            sid,
                            failed,
                            "worker exited before resuming parked input".to_string(),
                        ));
                    }
                    continue;
                }
                let still_waiting = state.active.get(&sid).is_some_and(|active| {
                    self.has_pending_live_input(&sid, &active.park.wait_requests)
                });
                if still_waiting {
                    drop(write_guard);
                    self.emit_sse(HubSseEvent::InboxUpdated);
                    continue;
                }
                let Some(active) = state.active.get_mut(&sid) else {
                    drop(write_guard);
                    continue;
                };
                active.active_permit = remaining_permit.take();
                active.write_guard = write_guard;
                active.park.parked = false;
                active.park.notified_reason = None;
                active.last_event_at_ms = now;
                active.deadline.active_since = Some(Instant::now());
                if !active.deadline.limit.is_zero() {
                    active.deadline.task =
                        Some(self.spawn_deadline_timer(sid, active.run_id.clone(), remaining));
                }
                if let Ok(Some(run)) = self.store.hub().update_run_state(
                    &active.run_id,
                    HubRunState::Running,
                    None,
                    None,
                    None,
                ) {
                    self.emit_sse(HubSseEvent::RunUpdated { run });
                }
                self.emit_sse(HubSseEvent::InboxUpdated);
                break;
            }
        }
        for (sid, active, reason) in failed_runs {
            self.finalize_removed_run_failure(&sid, active, reason);
        }
        remaining_permit
    }

    fn finalize_removed_run_failure(
        self: &Arc<Self>,
        session_id: &SessionId,
        mut active: ActiveRunState,
        error: String,
    ) {
        active.deadline.abort_task();
        if let Ok(mut set) = self.stalled_notified.lock() {
            set.remove(&active.run_id);
        }
        if let Ok(mut set) = self.progress_notified.lock() {
            set.remove(&active.run_id);
        }
        self.registry.clear_pending_inputs(session_id);
        drop(active.write_guard.take());
        drop(active.active_permit.take());

        if let Ok(Some(updated)) = self.store.hub().update_run_state(
            &active.run_id,
            HubRunState::Failed,
            None,
            Some(active.live_cost_usd),
            Some(&error),
        ) {
            self.emit_sse(HubSseEvent::RunUpdated {
                run: updated.clone(),
            });
            self.record_notification(&updated);
        }
        self.clear_task_active_run(&active.run_id);
        self.maybe_notify_manager(
            active.agent_id.clone(),
            active.run_id,
            active.chain_depth.saturating_add(1),
            WorkerTransition::Failed,
            error,
        );
        self.handle_worker_after_terminal_run(&active.agent_id);
        self.emit_sse(HubSseEvent::InboxUpdated);
        self.dispatch_notify.notify_one();
    }

    fn handle_usage_updated(
        &self,
        session_id: &SessionId,
        est_cost_usd: Option<f64>,
        prompt_tokens: Option<u64>,
    ) {
        let now = now_millis();
        let step_cost = est_cost_usd.unwrap_or(0.0);
        let (run_id, live_cost, agent_check, ws_check) = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            let Some(active) = state.active.get_mut(session_id) else {
                return;
            };
            active.last_event_at_ms = now;
            if let Some(tokens) = prompt_tokens {
                active.latest_prompt_tokens = Some(tokens);
            }
            if let Some(step) = est_cost_usd {
                active.live_cost_usd += step;
                active.agent_budget.live_cost_usd += step;
                active.workspace_budget.live_cost_usd += step;
            }
            let agent_check = if active.budget_exceeded.is_none() {
                active
                    .agent_budget
                    .snapshot()
                    .map(|(cap, window, start, baseline, live)| {
                        (active.agent_id.clone(), cap, window, start, baseline, live)
                    })
            } else {
                None
            };
            let ws_check = if active.budget_exceeded.is_none() {
                active
                    .workspace_budget
                    .snapshot()
                    .map(|(cap, window, start, baseline, live)| {
                        (active.workspace.clone(), cap, window, start, baseline, live)
                    })
            } else {
                None
            };
            (
                active.run_id.clone(),
                active.live_cost_usd,
                agent_check,
                ws_check,
            )
        };

        let mut breach_reason: Option<String> = None;
        let mut agent_rollover: Option<Option<u64>> = None;
        if let Some((agent_id, cap, window, prev_start, baseline, window_live)) = agent_check {
            let cur_start = window.window_start_ms(now);
            let rolled = cur_start != prev_start;
            let persisted = self
                .store
                .usage()
                .cost_by_agent_since(&agent_id, cur_start)
                .unwrap_or(0.0);
            let effective_total = if rolled {
                agent_rollover = Some(cur_start);
                persisted.max(step_cost)
            } else {
                persisted.max(baseline + window_live)
            };
            if effective_total >= cap {
                breach_reason = Some(format!(
                    "agent {} spend cap exceeded (${effective_total:.4} / ${cap:.4})",
                    window.as_str()
                ));
            }
        }

        let mut ws_rollover: Option<Option<u64>> = None;
        if breach_reason.is_none()
            && let Some((workspace, cap, window, prev_start, baseline, window_live)) = ws_check
        {
            let cur_start = window.window_start_ms(now);
            let rolled = cur_start != prev_start;
            let ws_persisted = self
                .store
                .usage()
                .cost_by_workspace_since(&workspace, cur_start)
                .unwrap_or(0.0);
            let ws_effective = if rolled {
                ws_rollover = Some(cur_start);
                ws_persisted.max(step_cost)
            } else {
                ws_persisted.max(baseline + window_live)
            };
            if ws_effective >= cap {
                breach_reason = Some(format!(
                    "workspace {} spend cap exceeded (${ws_effective:.4} / ${cap:.4})",
                    window.as_str()
                ));
            }
        }

        let mut cancel_now = false;
        if (breach_reason.is_some() || agent_rollover.is_some() || ws_rollover.is_some())
            && let Ok(mut state) = self.state.lock()
            && let Some(active) = state.active.get_mut(session_id)
        {
            if let Some(new_start) = agent_rollover {
                active.agent_budget.roll_over(new_start, step_cost);
            }
            if let Some(new_start) = ws_rollover {
                active.workspace_budget.roll_over(new_start, step_cost);
            }
            if let Some(reason) = breach_reason
                && active.budget_exceeded.is_none()
            {
                active.budget_exceeded = Some(reason);
                cancel_now = true;
            }
        }

        let _ = self.store.hub().touch_run_event(&run_id, Some(live_cost));
        if cancel_now {
            let _ = self.registry.cancel_turn(session_id);
        }
    }

    fn finalize_completed_run(self: &Arc<Self>, session_id: &SessionId, reason: TurnEndReason) {
        let removed = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            state.active.remove(session_id)
        };
        let Some(mut active) = removed else {
            return;
        };
        active.deadline.abort_task();
        if let Ok(mut set) = self.stalled_notified.lock() {
            set.remove(&active.run_id);
        }
        if let Ok(mut set) = self.progress_notified.lock() {
            set.remove(&active.run_id);
        }
        self.registry.clear_pending_inputs(session_id);
        let deferred_write_guard = active.write_guard.take();
        drop(active.active_permit.take());

        let (final_state, error) = if let Some(msg) = active.budget_exceeded {
            (HubRunState::Failed, Some(msg))
        } else if active.deadline.exceeded {
            (
                HubRunState::Failed,
                Some(format!(
                    "run exceeded {}s active deadline",
                    active.deadline.limit.as_secs()
                )),
            )
        } else {
            match reason {
                TurnEndReason::Completed | TurnEndReason::MaxTokens => (HubRunState::Done, None),
                TurnEndReason::Aborted { cause } => {
                    (HubRunState::Cancelled, Some(format!("aborted: {cause:?}")))
                }
                TurnEndReason::Failed { error } => (HubRunState::Failed, Some(error)),
                TurnEndReason::Interrupted => (
                    HubRunState::Interrupted,
                    Some("turn interrupted".to_string()),
                ),
            }
        };

        let commit_task = if final_state == HubRunState::Done {
            active
                .pre_run_checkpoint_id
                .take()
                .map(|cp_id| (cp_id, deferred_write_guard))
        } else {
            drop(deferred_write_guard);
            None
        };

        if let Ok(Some(updated)) = self.store.hub().update_run_state(
            &active.run_id,
            final_state,
            None,
            Some(active.live_cost_usd),
            error.as_deref(),
        ) {
            self.emit_sse(HubSseEvent::RunUpdated {
                run: updated.clone(),
            });
            if matches!(final_state, HubRunState::Done | HubRunState::Failed) {
                self.record_notification(&updated);
            }
        }
        let transition = match final_state {
            HubRunState::Done => Some(WorkerTransition::Done),
            HubRunState::Cancelled => None,
            _ => Some(WorkerTransition::Failed),
        };
        if let Some(transition) = transition {
            let detail = error.unwrap_or_else(|| format!("finished ({})", final_state.as_str()));
            self.maybe_notify_manager(
                active.agent_id.clone(),
                active.run_id.clone(),
                active.chain_depth.saturating_add(1),
                transition,
                detail,
            );
        }
        self.clear_task_active_run(&active.run_id);
        self.clear_task_active_run(&active.run_id);
        if final_state == HubRunState::Done {
            let should_compact = self
                .store
                .hub()
                .get_agent(&active.agent_id)
                .ok()
                .flatten()
                .is_none_or(|a| {
                    a.lifecycle != HubAgentLifecycle::Scheduled && a.idle_ttl_secs != Some(0)
                });
            if should_compact {
                self.maybe_auto_compact(
                    active.agent_id.clone(),
                    session_id.clone(),
                    active.latest_prompt_tokens,
                );
            }
        }
        if active.origin == HubRunOrigin::Chain {
            let sup = Arc::clone(self);
            let workspace = active.workspace.clone();
            let depth = active.chain_depth;
            tokio::spawn(async move {
                sup.deliver_pending_signals(&workspace, None, depth).await;
            });
        }
        self.handle_worker_after_terminal_run(&active.agent_id);
        self.emit_sse(HubSseEvent::InboxUpdated);
        if let Some((cp_id, write_guard)) = commit_task {
            let sup = Arc::clone(self);
            let workspace = active.workspace.clone();
            let agent_id = active.agent_id.clone();
            let agent_name = active.agent_name.clone();
            let origin = active.origin;
            let run_id = active.run_id.clone();
            let short_run_id: String = run_id.chars().take(12).collect();
            tokio::spawn(async move {
                let _guard = write_guard;
                let store = sup.store.clone();
                let data_dir = sup.data_dir.clone();
                let ws_for_diff = workspace.clone();
                let commit_result = tokio::task::spawn_blocking(move || {
                    let diff = crate::checkpoints::diff_checkpoint(
                        Path::new(&ws_for_diff),
                        data_dir.as_deref(),
                        &cp_id,
                        None,
                        false,
                    )
                    .ok()?;
                    let changed_paths: Vec<String> =
                        diff.files.into_iter().map(|entry| entry.path).collect();
                    if changed_paths.is_empty() {
                        return None;
                    }
                    let desc = format!("{} run ({short_run_id})", origin.as_str());
                    crate::commit::auto_commit_hub_paths(
                        &store,
                        &ws_for_diff,
                        &agent_name,
                        &desc,
                        &changed_paths,
                    )
                })
                .await
                .ok()
                .flatten();
                if let Some(commit) = commit_result {
                    let _ = sup
                        .store
                        .hub_audit()
                        .append(meerai_store::NewHubAuditEntry {
                            workspace: Some(workspace.clone()),
                            actor_kind: meerai_store::HubAuditActorKind::System,
                            actor_id: Some(agent_id),
                            action: crate::audit::ACTION_WORKSPACE_GIT_COMMIT.to_string(),
                            target_kind: Some(crate::audit::TARGET_RUN.to_string()),
                            target_id: Some(run_id),
                            outcome: meerai_store::HubAuditOutcome::Allowed,
                            detail: Some(format!(
                                "committed {} file(s) ({})",
                                commit.files_committed, commit.short_oid
                            )),
                            source_ip: None,
                        });
                    sup.emit_sse(HubSseEvent::WorkspaceUpdated { workspace });
                }
                drop(_guard);
                sup.dispatch_notify.notify_one();
            });
        } else {
            self.dispatch_notify.notify_one();
        }
    }

    fn clear_task_active_run(&self, run_id: &str) {
        let hub = self.store.hub();
        let Ok(tasks) = hub.list_tasks_by_active_run(run_id) else {
            return;
        };
        for task in tasks {
            let _ = hub.update_task(
                &task.id,
                &HubTaskPatch {
                    active_run_id: Some(None),
                    ..Default::default()
                },
            );
        }
    }

    fn finalize_crashed_run(self: &Arc<Self>, session_id: &SessionId) {
        let removed = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            state.active.remove(session_id)
        };
        if let Some(mut active) = removed {
            active.deadline.abort_task();
            if let Ok(mut set) = self.stalled_notified.lock() {
                set.remove(&active.run_id);
            }
            if let Ok(mut set) = self.progress_notified.lock() {
                set.remove(&active.run_id);
            }
            self.registry.clear_pending_inputs(session_id);
            drop(active.write_guard.take());
            drop(active.active_permit.take());

            if let Ok(Some(updated)) = self.store.hub().update_run_state(
                &active.run_id,
                HubRunState::Failed,
                None,
                Some(active.live_cost_usd),
                Some("worker exited unexpectedly"),
            ) {
                self.emit_sse(HubSseEvent::RunUpdated {
                    run: updated.clone(),
                });
                self.record_notification(&updated);
            }
            self.clear_task_active_run(&active.run_id);
            self.maybe_notify_manager(
                active.agent_id.clone(),
                active.run_id,
                active.chain_depth.saturating_add(1),
                WorkerTransition::Crashed,
                "worker exited unexpectedly".to_string(),
            );
            self.handle_worker_after_terminal_run(&active.agent_id);
            self.emit_sse(HubSseEvent::InboxUpdated);
        }

        let reg = Arc::clone(&self.registry);
        let sid = session_id.clone();
        tokio::spawn(async move {
            let _ = reg.close_and_wait_session(&sid).await;
        });
        self.dispatch_notify.notify_one();
    }

    fn maybe_notify_manager(
        self: &Arc<Self>,
        worker_agent_id: String,
        worker_run_id: String,
        next_chain_depth: u32,
        transition: WorkerTransition,
        detail: String,
    ) {
        let hub = self.store.hub();
        let Ok(Some(worker)) = hub.get_agent(&worker_agent_id) else {
            return;
        };
        if worker.role != HubAgentRole::Worker {
            return;
        }
        let run = hub.get_run(&worker_run_id).ok().flatten();
        let is_delegated = run
            .as_ref()
            .is_some_and(|r| r.task_id.is_some() || r.parent_run_id.is_some());
        let allowed = should_notify_manager(worker.notify_manager, transition)
            || (is_delegated && worker.notify_manager != HubNotifyMode::Never);
        if !allowed {
            return;
        }
        let orchestrator_id = hub
            .active_orchestrator_for_workspace(&worker.workspace)
            .ok()
            .flatten()
            .map(|o| o.id);
        let result_snippet = if transition == WorkerTransition::Done {
            run.as_ref().and_then(|r| {
                let sid = SessionId::from(r.session_id.as_str());
                self.registry.session_detail(&sid).and_then(|detail| {
                    detail.entries.iter().rev().find_map(|entry| match entry {
                        LiveEntry::Assistant { text, .. } => {
                            let collapsed = collapse_snippet(text, 240);
                            (!collapsed.is_empty()).then_some(collapsed)
                        }
                        _ => None,
                    })
                })
            })
        } else {
            None
        };
        let activity_kind = match transition {
            WorkerTransition::Done => HubActivityKind::Inform,
            WorkerTransition::Parked => HubActivityKind::Waiting,
            WorkerTransition::Failed | WorkerTransition::Crashed => HubActivityKind::Error,
        };
        let activity_summary = result_snippet
            .clone()
            .unwrap_or_else(|| collapse_snippet(&detail, 140));
        if let Some(ref r) = run {
            self.emit_activity(HubAgentActivityDto {
                agent_id: worker.id.clone(),
                workspace: worker.workspace.clone(),
                session_id: r.session_id.clone(),
                kind: activity_kind,
                summary: activity_summary,
                active_tool: None,
                active_subagent: None,
                peer_agent_id: orchestrator_id,
                direction: Some(HubMessageDirection::ToManager),
                updated_at_ms: now_millis(),
            });
        }
        let retry_hint = if transition == WorkerTransition::Failed {
            let consecutive = hub
                .list_runs(None, Some(&worker_agent_id), 10)
                .map(|runs| {
                    runs.into_iter()
                        .take_while(|r| r.state == HubRunState::Failed)
                        .count()
                })
                .unwrap_or(0);
            if consecutive >= 2 {
                format!(
                    " [consecutive_failures={consecutive}; do not blindly retry — fix the root cause, change approach, or escalate via question-ask]"
                )
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let task_part = run
            .as_ref()
            .and_then(|r| r.task_id.as_deref())
            .map(|tid| format!(" task={tid}"))
            .unwrap_or_default();
        let output_part = result_snippet
            .map(|s| format!(" | summary: {s}"))
            .unwrap_or_default();
        let line = format!(
            "Worker '{}' ({worker_agent_id}) run {worker_run_id}{task_part} transitioned ({}): {detail}{output_part}{retry_hint}",
            worker.name,
            transition.label()
        );
        let workspace = worker.workspace;
        let sup = Arc::clone(self);
        tokio::spawn(async move {
            sup.record_signal_and_deliver(
                &workspace,
                Some(worker_run_id),
                next_chain_depth,
                HubSignalKind::WorkerTransition,
                &line,
            )
            .await;
        });
    }

    pub(crate) fn notify_permission_request(self: &Arc<Self>, workspace: String, line: String) {
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let sup = Arc::clone(self);
        tokio::spawn(async move {
            sup.record_signal_and_deliver(
                &workspace,
                None,
                1,
                HubSignalKind::PermissionRequest,
                &line,
            )
            .await;
        });
    }

    fn spawn_stall_watchdog_loop(self: &Arc<Self>) -> Option<JoinHandle<()>> {
        let sup = Arc::clone(self);
        Some(tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(STALL_TICK_SECS));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            loop {
                interval.tick().await;
                let now = now_millis();
                if sup.runtime.stall_warn_secs > 0 || sup.runtime.progress_check_secs > 0 {
                    sup.check_stalled_runs(now);
                    sup.check_progress_runs(now);
                }
                let _ = sup.reap_idle_workers(now).await;
            }
        }))
    }

    pub fn check_progress_runs(self: &Arc<Self>, now_ms: u64) -> Vec<String> {
        let progress_ms = self.runtime.progress_check_secs.saturating_mul(1_000);
        if progress_ms == 0 {
            return Vec::new();
        }
        let overdue: Vec<(String, String, u32, u64)> = {
            let Ok(state) = self.state.lock() else {
                return Vec::new();
            };
            state
                .active
                .values()
                .filter(|run| {
                    !run.park.parked
                        && run.origin != HubRunOrigin::Chain
                        && now_ms.saturating_sub(run.last_event_at_ms) >= progress_ms
                })
                .map(|run| {
                    (
                        run.run_id.clone(),
                        run.agent_id.clone(),
                        run.chain_depth,
                        run.last_event_at_ms,
                    )
                })
                .collect()
        };
        let mut newly_warned = Vec::new();
        for (run_id, agent_id, depth, last_event_at_ms) in overdue {
            let inserted = self
                .progress_notified
                .lock()
                .map(|mut set| set.insert(run_id.clone()))
                .unwrap_or(false);
            if !inserted {
                continue;
            }
            newly_warned.push(run_id.clone());
            if let Ok(Some(agent)) = self.store.hub().get_agent(&agent_id) {
                if agent.role == HubAgentRole::Orchestrator {
                    continue;
                }
                let silent_secs = now_ms.saturating_sub(last_event_at_ms) / 1_000;
                let line = format!(
                    "progress_check: agent '{}' ({agent_id}) run {run_id} has not settled after {silent_secs}s; inspect with hub-follow, steer with hub-amend, or stop it",
                    agent.name
                );
                let sup = Arc::clone(self);
                tokio::spawn(async move {
                    sup.record_signal_and_deliver(
                        &agent.workspace,
                        Some(run_id),
                        depth.saturating_add(1),
                        HubSignalKind::ProgressCheck,
                        &line,
                    )
                    .await;
                });
            }
        }
        newly_warned
    }

    pub fn check_stalled_runs(self: &Arc<Self>, now_ms: u64) -> Vec<String> {
        let stall_ms = self.runtime.stall_warn_secs.saturating_mul(1_000);
        if stall_ms == 0 {
            return Vec::new();
        }
        let stalled: Vec<(String, String, u32)> = {
            let Ok(state) = self.state.lock() else {
                return Vec::new();
            };
            state
                .active
                .values()
                .filter(|run| {
                    !run.park.parked && now_ms.saturating_sub(run.last_event_at_ms) >= stall_ms
                })
                .map(|run| (run.run_id.clone(), run.agent_id.clone(), run.chain_depth))
                .collect()
        };
        let mut newly_warned = Vec::new();
        for (run_id, agent_id, depth) in stalled {
            let inserted = self
                .stalled_notified
                .lock()
                .map(|mut set| set.insert(run_id.clone()))
                .unwrap_or(false);
            if !inserted {
                continue;
            }
            newly_warned.push(run_id.clone());
            if let Ok(Some(agent)) = self.store.hub().get_agent(&agent_id) {
                if agent.role == HubAgentRole::Orchestrator {
                    continue;
                }
                let line = format!(
                    "stalled: agent '{}' ({agent_id}) run {run_id} has been silent for >= {}s",
                    agent.name, self.runtime.stall_warn_secs
                );
                let sup = Arc::clone(self);
                tokio::spawn(async move {
                    sup.record_signal_and_deliver(
                        &agent.workspace,
                        Some(run_id),
                        depth.saturating_add(1),
                        HubSignalKind::Stall,
                        &line,
                    )
                    .await;
                });
            }
        }
        newly_warned
    }

    pub fn escalate_question(&self, session_id: &str, request_id: &str) {
        let workspace = self
            .store
            .hub()
            .session_owner(session_id)
            .ok()
            .flatten()
            .and_then(|aid| self.store.hub().get_agent(&aid).ok().flatten())
            .map(|agent| agent.workspace)
            .unwrap_or_default();
        if !workspace.is_empty() {
            let _ = self
                .store
                .hub()
                .mark_question_escalated(session_id, request_id, &workspace);
        }
        self.emit_sse(HubSseEvent::InboxUpdated);
    }

    pub fn is_question_escalated(&self, session_id: &str, request_id: &str) -> bool {
        self.store
            .hub()
            .is_question_escalated(session_id, request_id)
            .unwrap_or(false)
    }

    pub fn clear_question_escalation(&self, session_id: &str, request_id: &str) {
        let _ = self
            .store
            .hub()
            .clear_question_escalation(session_id, request_id);
    }

    pub(crate) fn amend_active_run(
        &self,
        run: &HubRun,
        steer: Option<&str>,
        mode: Option<meerai_policy::ApprovalMode>,
        max_session_tokens: Option<u64>,
        max_cost_usd: Option<f64>,
    ) -> Result<(), HubError> {
        let sid = self.confirm_active_run(run)?;
        if let Some(mode) = mode {
            self.registry
                .set_approval_mode(&sid, mode)
                .map_err(|err| HubError::Conflict(err.to_string()))?;
        }
        if max_session_tokens.is_some() || max_cost_usd.is_some() {
            self.registry
                .set_budget(&sid, max_session_tokens, max_cost_usd)
                .map_err(|err| HubError::Conflict(err.to_string()))?;
        }
        if let Some(steer) = steer {
            self.registry
                .steer_prompt(&sid, steer.to_string(), None)
                .map_err(|err| HubError::Conflict(err.to_string()))?;
        }
        if mode.is_some() || max_session_tokens.is_some() || max_cost_usd.is_some() {
            self.mark_session_policy_dirty(&sid);
        }
        if let Some(cap) = max_cost_usd
            && let Ok(mut state) = self.state.lock()
            && let Some(active) = state.active.get_mut(&sid)
            && active.run_id == run.id
        {
            active.agent_budget.max_cost_usd = Some(cap);
        }
        Ok(())
    }

    fn confirm_active_run(&self, run: &HubRun) -> Result<SessionId, HubError> {
        let state = self
            .state
            .lock()
            .map_err(|_| HubError::Internal(anyhow::anyhow!("supervisor state poisoned")))?;
        let sid = SessionId::from(run.session_id.as_str());
        state
            .active
            .get(&sid)
            .filter(|active| active.run_id == run.id)
            .map(|_| sid)
            .ok_or_else(|| HubError::Conflict(format!("run {} is not the active run", run.id)))
    }

    pub fn update_active_agent_budget(
        &self,
        agent_id: &str,
        max_cost_usd: Option<f64>,
        cost_window: HubCostWindow,
    ) {
        let now = now_millis();
        let window_start = cost_window.window_start_ms(now);
        let baseline = self
            .store
            .usage()
            .cost_by_agent_since(agent_id, window_start)
            .unwrap_or(0.0);
        if let Ok(mut state) = self.state.lock() {
            for active in state.active.values_mut() {
                if active.agent_id == agent_id {
                    active
                        .agent_budget
                        .reset(max_cost_usd, cost_window, window_start, baseline);
                }
            }
        }
    }

    pub fn update_active_workspace_budget(
        &self,
        workspace: &str,
        max_cost_usd: Option<f64>,
        cost_window: HubCostWindow,
    ) {
        let now = now_millis();
        let window_start = cost_window.window_start_ms(now);
        let baseline = self
            .store
            .usage()
            .cost_by_workspace_since(workspace, window_start)
            .unwrap_or(0.0);
        if let Ok(mut state) = self.state.lock() {
            for active in state.active.values_mut() {
                if active.workspace == workspace {
                    active.workspace_budget.reset(
                        max_cost_usd,
                        cost_window,
                        window_start,
                        baseline,
                    );
                }
            }
        }
    }

    pub fn edit_queued_prompt(&self, run_id: &str, prompt: &str) -> Result<HubRun, HubError> {
        let prompt = prompt.trim();
        if prompt.is_empty() {
            return Err(HubError::BadRequest("prompt is empty".to_string()));
        }
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| HubError::Internal(anyhow::anyhow!("supervisor state poisoned")))?;
            let item = state
                .queue
                .iter_mut()
                .find(|queued| queued.run_id == run_id)
                .ok_or_else(|| HubError::Conflict(format!("run {run_id} is not queued")))?;
            item.prompt = prompt.to_string();
        }
        let hub = self.store.hub();
        hub.update_run_prompt(run_id, prompt)?;
        let updated = hub
            .get_run(run_id)?
            .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
        self.emit_sse(HubSseEvent::RunUpdated {
            run: updated.clone(),
        });
        Ok(updated)
    }

    pub fn steer_queued_run(&self, run_id: &str) -> Result<HubRun, HubError> {
        let (session_id, prompt) = {
            let state = self
                .state
                .lock()
                .map_err(|_| HubError::Internal(anyhow::anyhow!("supervisor state poisoned")))?;
            let item = state
                .queue
                .iter()
                .find(|queued| queued.run_id == run_id)
                .ok_or_else(|| HubError::Conflict(format!("run {run_id} is not queued")))?;
            (item.session_id.clone(), item.prompt.clone())
        };
        if self.active_run_id(&session_id).is_none() {
            return Err(HubError::Conflict(
                "no active run on this thread to steer".to_string(),
            ));
        }
        self.registry
            .steer_prompt(&session_id, prompt, None)
            .map_err(|err| HubError::Conflict(err.to_string()))?;
        if let Ok(mut state) = self.state.lock() {
            state.queue.retain(|queued| queued.run_id != run_id);
        }
        let updated = self
            .store
            .hub()
            .update_run_state(
                run_id,
                HubRunState::Cancelled,
                None,
                None,
                Some("steered into the active run"),
            )?
            .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
        self.emit_sse(HubSseEvent::RunUpdated {
            run: updated.clone(),
        });
        self.dispatch_notify.notify_one();
        Ok(updated)
    }

    pub fn cancel_run(self: &Arc<Self>, run_id: &str) -> Result<HubRun, HubError> {
        let (live_sid, removed_local) = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| HubError::Internal(anyhow::anyhow!("supervisor state poisoned")))?;
            if let Some((sid, _)) = state
                .active
                .iter()
                .find(|(_, active)| active.run_id == run_id)
            {
                (Some(sid.clone()), false)
            } else {
                let removed_starting = state.starting.remove(run_id).is_some();
                let before = state.queue.len();
                state.queue.retain(|queued| queued.run_id != run_id);
                (None, removed_starting || state.queue.len() < before)
            }
        };
        if let Some(sid) = live_sid {
            self.registry
                .cancel_turn(&sid)
                .map_err(|err| HubError::Conflict(err.to_string()))?;
            return self
                .store
                .hub()
                .get_run(run_id)?
                .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")));
        }

        let existing = self
            .store
            .hub()
            .get_run(run_id)?
            .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
        if removed_local
            || matches!(
                existing.state,
                HubRunState::Queued | HubRunState::Running | HubRunState::Parked
            )
        {
            self.clear_task_active_run(run_id);
            let updated = self
                .store
                .hub()
                .update_run_state(
                    run_id,
                    HubRunState::Cancelled,
                    None,
                    None,
                    Some("cancelled by operator or orchestrator"),
                )?
                .unwrap_or(existing);
            self.emit_sse(HubSseEvent::RunUpdated {
                run: updated.clone(),
            });
            self.handle_worker_after_terminal_run(&updated.agent_id);
            self.dispatch_notify.notify_one();
            return Ok(updated);
        }
        Ok(existing)
    }

    pub fn list_notifications(&self) -> Vec<HubNotificationDto> {
        let _guard = self.notif_lock.lock();
        let Ok(workspaces) = self.store.hub().list_workspaces() else {
            return Vec::new();
        };
        let mut all = Vec::new();
        for ws in workspaces {
            if let Ok(file) = load_workspace_notifications(Path::new(&ws)) {
                for entry in file.notifications {
                    all.push(entry.into_dto(&ws));
                }
            }
        }
        all.sort_by(|a, b| {
            b.created_at_ms
                .cmp(&a.created_at_ms)
                .then_with(|| b.id.cmp(&a.id))
        });
        all
    }

    pub fn ack_notification(&self, id: &str) -> bool {
        let _guard = self.notif_lock.lock();
        let Ok(workspaces) = self.store.hub().list_workspaces() else {
            return false;
        };
        for ws in workspaces {
            let ws_path = Path::new(&ws);
            let Ok(mut file) = load_workspace_notifications(ws_path) else {
                continue;
            };
            if let Some(entry) = file.notifications.iter_mut().find(|n| n.id == id) {
                entry.acknowledged = true;
                if save_workspace_notifications(ws_path, &file).is_ok() {
                    self.emit_sse(HubSseEvent::NotificationAcked { id: id.to_string() });
                    return true;
                }
            }
        }
        false
    }

    pub fn ack_all_notifications(&self, workspace: Option<&str>) -> usize {
        let _guard = self.notif_lock.lock();
        let Ok(workspaces) = self.store.hub().list_workspaces() else {
            return 0;
        };
        let target_ws = workspace.map(canonicalize_path_allowing_missing);
        let mut acked = 0usize;
        for ws in workspaces {
            if let Some(target) = &target_ws
                && canonicalize_path_allowing_missing(&ws) != *target
            {
                continue;
            }
            let ws_path = Path::new(&ws);
            let Ok(mut file) = load_workspace_notifications(ws_path) else {
                continue;
            };
            let mut ws_changed = 0usize;
            for entry in &mut file.notifications {
                if !entry.acknowledged {
                    entry.acknowledged = true;
                    ws_changed += 1;
                }
            }
            if ws_changed > 0 && save_workspace_notifications(ws_path, &file).is_ok() {
                acked += ws_changed;
            }
        }
        if acked > 0 {
            self.emit_sse(HubSseEvent::NotificationsAcked {
                workspace: workspace.map(str::to_string),
            });
        }
        acked
    }

    pub fn dismiss_notification(&self, id: &str) -> bool {
        let _guard = self.notif_lock.lock();
        let Ok(workspaces) = self.store.hub().list_workspaces() else {
            return false;
        };
        for ws in workspaces {
            let ws_path = Path::new(&ws);
            let Ok(mut file) = load_workspace_notifications(ws_path) else {
                continue;
            };
            let before = file.notifications.len();
            file.notifications.retain(|n| n.id != id);
            if file.notifications.len() != before
                && save_workspace_notifications(ws_path, &file).is_ok()
            {
                self.emit_sse(HubSseEvent::NotificationDismissed { id: id.to_string() });
                return true;
            }
        }
        false
    }

    pub fn clear_notifications(&self, workspace: Option<&str>, only_acknowledged: bool) -> usize {
        let _guard = self.notif_lock.lock();
        let Ok(workspaces) = self.store.hub().list_workspaces() else {
            return 0;
        };
        let target_ws = workspace.map(canonicalize_path_allowing_missing);
        let mut removed = 0usize;
        for ws in workspaces {
            if let Some(target) = &target_ws
                && canonicalize_path_allowing_missing(&ws) != *target
            {
                continue;
            }
            let ws_path = Path::new(&ws);
            let Ok(mut file) = load_workspace_notifications(ws_path) else {
                continue;
            };
            let before = file.notifications.len();
            if only_acknowledged {
                file.notifications.retain(|n| !n.acknowledged);
            } else {
                file.notifications.clear();
            }
            let diff = before.saturating_sub(file.notifications.len());
            if diff > 0 && save_workspace_notifications(ws_path, &file).is_ok() {
                removed += diff;
            }
        }
        if removed > 0 {
            self.emit_sse(HubSseEvent::NotificationsCleared {
                workspace: workspace.map(str::to_string),
                only_acknowledged,
            });
        }
        removed
    }

    fn record_notification(&self, run: &HubRun) {
        if !self.runtime.notifications_enabled {
            return;
        }
        let Ok(Some(agent)) = self.store.hub().get_agent(&run.agent_id) else {
            return;
        };
        let summary = match &run.error {
            Some(err) => format!("{} ({}): {err}", agent.name, run.state.as_str()),
            None => format!("{} finished ({})", agent.name, run.state.as_str()),
        };
        self.write_agent_notification(&agent, &run.id, run.state, run.est_cost_usd, summary);
    }

    pub(crate) fn record_agent_notification(
        &self,
        agent: &HubAgent,
        summary: String,
    ) -> Option<HubNotificationDto> {
        if !self.runtime.notifications_enabled {
            return None;
        }
        Some(self.write_agent_notification(agent, "suggestion", HubRunState::Parked, None, summary))
    }

    fn write_agent_notification(
        &self,
        agent: &HubAgent,
        run_id: &str,
        state: HubRunState,
        est_cost_usd: Option<f64>,
        summary: String,
    ) -> HubNotificationDto {
        let id = meerai_store::new_hub_thread_key()
            .map(|raw| format!("notif-{}", &raw[..12.min(raw.len())]))
            .unwrap_or_else(|_| format!("notif-{}", now_millis()));
        let created_at_ms = now_millis();
        let notification = HubNotificationDto {
            id: id.clone(),
            workspace: agent.workspace.clone(),
            agent_id: agent.id.clone(),
            agent_name: agent.name.clone(),
            run_id: run_id.to_string(),
            state,
            est_cost_usd,
            summary: summary.clone(),
            created_at_ms,
            acknowledged: false,
        };
        {
            let _guard = self.notif_lock.lock();
            let ws_path = Path::new(&agent.workspace);
            let mut file = load_workspace_notifications(ws_path).unwrap_or_default();
            file.notifications.insert(
                0,
                WorkspaceNotificationEntry {
                    id,
                    agent_id: agent.id.clone(),
                    agent_name: agent.name.clone(),
                    run_id: run_id.to_string(),
                    state: WorkspaceNotificationState::from(state),
                    est_cost_usd,
                    summary,
                    created_at_ms,
                    acknowledged: false,
                },
            );
            file.notifications.sort_by(|a, b| {
                b.created_at_ms
                    .cmp(&a.created_at_ms)
                    .then_with(|| b.id.cmp(&a.id))
            });
            let _ = save_workspace_notifications(ws_path, &file);
        }
        self.emit_sse(HubSseEvent::NotificationAdded {
            notification: notification.clone(),
        });
        notification
    }

    fn maybe_auto_compact(
        self: &Arc<Self>,
        agent_id: String,
        session_id: SessionId,
        latest_prompt_tokens: Option<u64>,
    ) {
        let has_queued = self
            .state
            .lock()
            .map(|state| state.queue.iter().any(|q| q.session_id == session_id))
            .unwrap_or(true);
        if has_queued {
            return;
        }
        let Ok(Some(agent)) = self.store.hub().get_agent(&agent_id) else {
            return;
        };
        if agent.state != HubAgentState::Active {
            return;
        }
        if check_agent_and_workspace_budget(&self.store, &agent, now_millis()).is_err() {
            return;
        }
        let sup = Arc::clone(self);
        tokio::spawn(async move {
            let Ok(events) = sup.opener.read_session_events(&session_id).await else {
                return;
            };
            let turn_trigger = sup.runtime.compact_after_turns > 0
                && count_uncompacted_turns(&events) >= sup.runtime.compact_after_turns;
            let watermark_trigger = sup.runtime.idle_compact_watermark_pct > 0
                && sup.runtime.context_window_tokens > 0
                && latest_prompt_tokens.is_some_and(|tokens| {
                    tokens.saturating_mul(100)
                        >= sup
                            .runtime
                            .context_window_tokens
                            .saturating_mul(u64::from(sup.runtime.idle_compact_watermark_pct))
                });
            if turn_trigger || watermark_trigger {
                let focus = Some(idle_compact_focus(agent.role));
                let _ = sup.registry.compact_with_focus(&session_id, focus);
            }
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkerTransition {
    Done,
    Failed,
    Parked,
    Crashed,
}

impl WorkerTransition {
    fn label(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Parked => "parked",
            Self::Crashed => "crashed",
        }
    }
}

pub(crate) fn collapse_snippet(text: &str, max_chars: usize) -> String {
    let mut collapsed = String::with_capacity(max_chars.min(text.len()));
    let mut prev_ws = false;
    let mut count = 0usize;
    for ch in text.trim().chars() {
        if ch.is_whitespace() {
            if !prev_ws && !collapsed.is_empty() {
                if count + 1 >= max_chars {
                    collapsed.push('…');
                    return collapsed;
                }
                collapsed.push(' ');
                count += 1;
            }
            prev_ws = true;
        } else {
            if count + 1 >= max_chars {
                collapsed.push('…');
                return collapsed;
            }
            collapsed.push(ch);
            count += 1;
            prev_ws = false;
        }
    }
    collapsed
}

fn should_notify_manager(mode: HubNotifyMode, transition: WorkerTransition) -> bool {
    match mode {
        HubNotifyMode::Never => false,
        HubNotifyMode::Always => true,
        HubNotifyMode::OnException => !matches!(transition, WorkerTransition::Done),
    }
}

fn needs_workspace_write_lock(agent: &HubAgent) -> bool {
    agent.workspace_isolation == HubWorkspaceIsolation::SharedLock
        && ToolProfileSpec::for_profile(agent.tool_profile).allow_workspace_write
        && !agent.approval_mode.eq_ignore_ascii_case("plan")
        && allowed_tools_can_write_workspace(agent.allowed_tools.as_deref())
}

fn push_unique_lock_path(paths: &mut Vec<PathBuf>, raw: &str) {
    let path = canonicalize_path_allowing_missing(raw);
    if !path.as_os_str().is_empty() && !paths.iter().any(|existing| existing == &path) {
        paths.push(path);
    }
}

fn resolve_write_lock_paths(store: &Store, agent: &HubAgent) -> Vec<PathBuf> {
    if !needs_workspace_write_lock(agent) {
        return Vec::new();
    }
    let effective_caps = if agent.capabilities.is_some() {
        agent.capabilities.clone()
    } else if agent.role == HubAgentRole::Worker {
        store
            .hub()
            .active_orchestrator_for_workspace(&agent.workspace)
            .ok()
            .flatten()
            .and_then(|orch| orch.capabilities)
    } else {
        None
    };

    if let Some(caps) = effective_caps.as_ref()
        && !caps.working_dirs.is_empty()
    {
        let mut paths = Vec::new();
        for grant in &caps.working_dirs {
            if grant.permission == HubDirAccess::ReadWrite {
                push_unique_lock_path(&mut paths, &grant.path);
            }
        }
        if !paths.is_empty() {
            return paths;
        }
        if !ToolProfileSpec::for_profile(agent.tool_profile).allow_shell {
            return Vec::new();
        }
        if !caps.tools.is_empty()
            && match_tool_permission(&caps.tools, "code-shell").unwrap_or(HubPermissionLevel::Deny)
                == HubPermissionLevel::Deny
        {
            return Vec::new();
        }
        push_unique_lock_path(&mut paths, &agent.workspace);
        return paths;
    }

    let mut paths = Vec::new();
    push_unique_lock_path(&mut paths, &agent.workspace);
    if let Ok(Some(ws)) = store.hub().get_workspace_by_path(&agent.workspace) {
        for dir in &ws.dirs {
            if dir.permission == HubDirPermission::Edit {
                push_unique_lock_path(&mut paths, &dir.path);
            }
        }
    }
    paths
}

pub(crate) fn check_agent_and_workspace_budget(
    store: &Store,
    agent: &HubAgent,
    now_ms: u64,
) -> Result<(), HubError> {
    check_agent_and_workspace_budget_with_inflight(store, agent, now_ms, 0.0, 0.0)
}

fn inflight_budget_totals(state: &SupervisorState, agent: &HubAgent, now_ms: u64) -> (f64, f64) {
    let agent_window_start = agent.cost_window.window_start_ms(now_ms);
    let mut agent_baseline = 0.0f64;
    let mut agent_live = 0.0f64;
    let mut ws_baseline = 0.0f64;
    let mut ws_live = 0.0f64;
    for active in state.active.values() {
        if active.agent_id == agent.id && active.agent_budget.window_start_ms == agent_window_start
        {
            agent_baseline = agent_baseline.max(active.agent_budget.baseline_cost_usd);
            agent_live += active.agent_budget.live_cost_usd;
        }
        if active.workspace == agent.workspace
            && active.workspace_budget.window_start_ms
                == active.workspace_budget.window.window_start_ms(now_ms)
        {
            ws_baseline = ws_baseline.max(active.workspace_budget.baseline_cost_usd);
            ws_live += active.workspace_budget.live_cost_usd;
        }
    }
    (agent_baseline + agent_live, ws_baseline + ws_live)
}

fn check_agent_and_workspace_budget_with_inflight(
    store: &Store,
    agent: &HubAgent,
    now_ms: u64,
    inflight_agent: f64,
    inflight_workspace: f64,
) -> Result<(), HubError> {
    if let Some(cap) = agent.max_cost_usd {
        let persisted = store
            .usage()
            .cost_by_agent_since(&agent.id, agent.cost_window.window_start_ms(now_ms))?;
        let spent = persisted.max(inflight_agent);
        if spent >= cap {
            return Err(HubError::BudgetExceeded(format!(
                "agent '{}' {} spend cap reached (${spent:.4} / ${cap:.4})",
                agent.name,
                agent.cost_window.as_str()
            )));
        }
    }
    if let Some(ws) = store.hub().get_workspace_by_path(&agent.workspace)?
        && let Some(cap) = ws.max_cost_usd
    {
        let persisted = store
            .usage()
            .cost_by_workspace_since(&agent.workspace, ws.cost_window.window_start_ms(now_ms))?;
        let spent = persisted.max(inflight_workspace);
        if spent >= cap {
            return Err(HubError::BudgetExceeded(format!(
                "workspace '{}' {} spend cap reached (${spent:.4} / ${cap:.4})",
                ws.name,
                ws.cost_window.as_str()
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        WriteLockTable, canonicalize_path_allowing_missing, paths_overlap, try_acquire_write_lock,
    };
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    #[test]
    fn paths_overlap_checks_components_and_ancestors() {
        assert!(paths_overlap(
            Path::new("/ws/marketing"),
            Path::new("/ws/marketing")
        ));
        assert!(paths_overlap(
            Path::new("/ws/marketing"),
            Path::new("/ws/marketing/campaigns")
        ));
        assert!(paths_overlap(
            Path::new("/ws/marketing/campaigns"),
            Path::new("/ws/marketing")
        ));
        assert!(!paths_overlap(
            Path::new("/ws/marketing"),
            Path::new("/ws/marketing-ops")
        ));
        assert!(!paths_overlap(
            Path::new("/ws/marketing"),
            Path::new("/ws/engineering")
        ));
        let escaped = canonicalize_path_allowing_missing("/tmp/hub-test/../outside");
        let root = canonicalize_path_allowing_missing("/tmp/hub-test");
        assert!(!paths_overlap(&root, &escaped));
    }

    #[test]
    fn write_lock_table_releases_on_drop_and_rejects_partial_conflicts() {
        let table = Arc::new(Mutex::new(WriteLockTable::default()));
        let g1 = try_acquire_write_lock(&table, &[Path::new("/ws/marketing").to_path_buf()])
            .expect("marketing lock");
        let g2 = try_acquire_write_lock(&table, &[Path::new("/ws/engineering").to_path_buf()])
            .expect("disjoint engineering lock");

        // Multi-path acquire conflicting on the second path leaves no partial lease.
        assert!(
            try_acquire_write_lock(
                &table,
                &[
                    Path::new("/ws/ops").to_path_buf(),
                    Path::new("/ws/marketing/campaigns").to_path_buf(),
                ],
            )
            .is_none()
        );
        let g_ops = try_acquire_write_lock(&table, &[Path::new("/ws/ops").to_path_buf()])
            .expect("ops was not partially locked");
        drop(g_ops);

        drop(g1);
        let g1_again = try_acquire_write_lock(
            &table,
            &[Path::new("/ws/marketing/campaigns").to_path_buf()],
        )
        .expect("marketing released on drop");
        drop(g1_again);
        drop(g2);
        assert!(table.lock().unwrap().leases.is_empty());
    }
}
