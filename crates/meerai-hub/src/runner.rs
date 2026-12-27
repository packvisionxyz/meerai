use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use meerai_agents::{TurnEndReason, TurnId, screen::screen_untrusted_text};
use meerai_common::definitions::load_workspace_only_definitions;
use meerai_common::secrets::{Credential, MemorySecretStore, SecretStore};
use meerai_common::settings::{AppSettings, EffortLevel, Temperature, load_user_settings};
use meerai_core::env::now_millis;
use meerai_host::{
    LiveEntry, PromptSourceKind, RegistryEventKind, SessionOpener, SessionRegistry, SessionStatus,
    replay_entry_to_live,
};
use meerai_policy::{
    ActionSelector, ApprovalMode, DirAccessLevel, DirPermissionRule, Effect, PermissionAction,
    PermissionRule, ToolPermissionRule, rules_from_yaml,
};
use meerai_session::{
    ApprovalDecision, ContentBlock, GrantScope, RequestId, SessionEvent, SessionId,
    replay::{ReplayEntry, replay_from_events, unresolved_inputs_from_events},
};
use meerai_store::{
    HubAgent, HubAgentCapabilities, HubAgentLifecycle, HubAgentPatch, HubAgentRole, HubAgentState,
    HubCostWindow, HubDirAccess, HubNotifyMode, HubPermissionLevel, HubPermissionRequest,
    HubPermissionRequestKind, HubPermissionRequestStatus, HubRun, HubRunOrigin, HubRunQuery,
    HubRunState, HubRunSummary, HubTask, HubTaskPatch, HubTaskStatus, HubToolProfile, HubTrigger,
    HubTriggerKind, HubTriggerPatch, HubWebhookAuthMode, HubWorkspaceDir, HubWorkspaceIsolation,
    HubWorkspaceLink, HubWorkspacePatch, IngressOutcome, MemoryScope, NewHubAgent, NewHubIngress,
    NewHubPermissionRequest, NewHubRun, NewHubTask, NewHubTrigger, NewHubWorkspace, Store,
};
use tokio::sync::broadcast;

use crate::audit::{
    ACTION_AGENT_CREATE, ACTION_AGENT_DELETE, ACTION_AGENT_STATE, ACTION_AGENT_UPDATE,
    ACTION_APPROVAL_DECIDE, ACTION_PERMISSION_DECIDE, ACTION_QUESTION_ANSWER, ACTION_RUN_AMEND,
    ACTION_RUN_CONTINUE, ACTION_RUN_DELETE, ACTION_RUN_DISMISS, ACTION_RUN_START, ACTION_RUN_STOP,
    ACTION_TRIGGER_CREATE, ACTION_TRIGGER_DELETE, ACTION_TRIGGER_TOKEN, ACTION_TRIGGER_UPDATE,
    ACTION_WEBHOOK_INGEST, ACTION_WORKER_SPAWN, ACTION_WORKSPACE_HOLD, ACTION_WORKSPACE_LINK,
    ACTION_WORKSPACE_REGISTER, ACTION_WORKSPACE_REMOVE, ACTION_WORKSPACE_TRUST,
    ACTION_WORKSPACE_UNTRUST, AuditEvent, TARGET_AGENT, TARGET_RUN, TARGET_SESSION, TARGET_TRIGGER,
    TARGET_WORKSPACE,
};
use crate::blueprint::{
    ExportBlueprintOutcome, WorkspaceBlueprintResponse, export_workspace_blueprint,
    import_workspace_blueprint, preview_workspace_blueprint,
};
use crate::discovery::{
    canonicalize_workspace, default_orchestrator_name, inspect_workspace,
    resolve_stored_workspace_path, trust_workspace_hooks_in_store,
    trust_workspace_hub_yml_in_store, trust_workspace_mcp_in_store, trust_workspace_tools_in_store,
    untrust_workspace_hooks_in_store, untrust_workspace_hub_yml_in_store,
    untrust_workspace_mcp_in_store, untrust_workspace_tools_in_store,
};
use crate::dto::{
    AmendRunRequest, AnswerQuestionRequest, BlueprintImportResponse, ConnectorActionRequest,
    ConnectorActionResponse, ContinueRunRequest, CreateAgentRequest, CreateTriggerRequest,
    DecideApprovalRequest, DecidePermissionRequest, DeleteWorkspaceConnectorRequest,
    DeleteWorkspaceLinkRequest, HubActivityKind, HubAgentActivityDto, HubMessageDirection,
    HubNotificationDto, HubRuntimeConfig, HubSseEvent, HubWorkspaceSkillDto, InboxActionResponse,
    InboxItemDto, InboxItemKind, InstallWorkspaceConnectorPackRequest, PermissionDecisionAction,
    RegisterWorkspaceRequest, SaveWorkspaceConnectorRequest, SendWorkspaceConnectorMessageRequest,
    SendWorkspaceConnectorMessageResponse, SessionEventsResponse, TestWorkspaceConnectorRequest,
    TestWorkspaceConnectorResponse, TriggerCreatedResponse, TrustTargetKind,
    TrustWorkspaceConnectorRequest, UpdateAgentRequest, UpdateTriggerRequest,
    UpdateWorkspaceBudgetRequest, UpdateWorkspaceHoldRequest, UpdateWorkspaceNetworkRequest,
    UpsertTaskRequest, WebhookPayload, WebhookTokenResponse, WorkerTemplateDto,
    WorkspaceCatalogDto, WorkspaceConnectorConfigDto, WorkspaceConnectorDto,
    WorkspaceConnectorPackDto, WorkspaceConnectorSecretDto, WorkspaceLinkRequest,
    WorkspaceOverviewDto,
};
use crate::error::HubError;
use crate::permissions::{
    apply_grant_to_capabilities, check_request_within_orchestrator_ceiling_with_network,
    clamp_worker_capabilities_for_workspace_with_network,
    clamp_worker_capabilities_with_workspace_network, promote_ask_grants_for_auto,
    validate_hub_network_policy, widen_network_policy_with_target,
};
use crate::schedule::{ScheduleSpec, parse_timezone};
use crate::scheduler::{HubScheduler, RetentionPolicy};
use crate::supervisor::{
    HubSupervisor, ParkedInput, ParkedInputDispatch, check_agent_and_workspace_budget,
    collapse_snippet,
};
use crate::templates::default_worker_templates;
use crate::threads::open_or_create_thread;
use crate::webhook::{
    WebhookAuthFailure, compose_webhook_prompt, compute_hmac_sha256_hex, generate_webhook_token,
    verify_webhook_auth, webhook_vault_key,
};
use crate::workspace_config::{
    CronRuntimeState, WorkspaceBudgetConfig, WorkspaceConfigFile, WorkspaceCostWindow,
    WorkspaceCronConfig, cron_runtime_key, load_cron_runtime_map, load_workspace_config,
    save_cron_runtime_map, save_workspace_config, trust_workspace_config_settings_in_store,
    trust_workspace_crons_in_store, untrust_workspace_crons_in_store, workspace_config_path,
    workspace_config_settings_is_trusted,
};
use crate::worktree::remove_agent_worktree;

pub(crate) const DEFAULT_DEADLINE_SECS: u64 = 1_800;
const SSE_CAPACITY: usize = 512;
const DEFAULT_RUN_MAX_TURN_SECS: u64 = 0;
const MAX_AUTH_FAILURE_LOG: usize = 128;
const MAX_THREAD_KEY_CHARS: usize = 256;
const MAX_IDEMPOTENCY_KEY_CHARS: usize = 128;
const INGRESS_KIND_WEBHOOK: &str = "webhook";

type ThreadLockMap = HashMap<(String, Option<String>), Arc<tokio::sync::Mutex<()>>>;
type WebhookDedupLockMap = HashMap<(String, String), Arc<tokio::sync::Mutex<()>>>;

fn approval_decision_label(decision: &ApprovalDecision) -> &'static str {
    match decision {
        ApprovalDecision::Accept => "accept",
        ApprovalDecision::AcceptForSession => "accept_for_session",
        ApprovalDecision::Decline => "decline",
        ApprovalDecision::DeclineWithReason(_) => "decline_with_reason",
        ApprovalDecision::Cancel => "cancel",
    }
}

pub struct HubRunner {
    pub(crate) store: Store,
    registry: Arc<SessionRegistry>,
    pub(crate) opener: Arc<dyn SessionOpener>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    config_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    runtime: HubRuntimeConfig,
    pub(crate) sse_tx: broadcast::Sender<HubSseEvent>,
    supervisor: Arc<HubSupervisor>,
    scheduler: Arc<HubScheduler>,
    connectors: OnceLock<Arc<crate::connector_runtime::HubConnectorRuntime>>,
    thread_locks: Mutex<ThreadLockMap>,
    webhook_dedup_locks: Mutex<WebhookDedupLockMap>,
    webhook_auth_failures: Mutex<VecDeque<String>>,
    pub(crate) pending_mcp_oauth: Arc<
        tokio::sync::Mutex<HashMap<(String, String), crate::workspace_catalog::PendingOAuthState>>,
    >,
    pub(crate) env_waiters:
        Mutex<HashMap<String, tokio::sync::oneshot::Sender<crate::env::EnvWaitDecision>>>,
    pub(crate) permission_waiters: crate::waiters::RequestWaiters,
}

struct PermissionWaitGuard<'a> {
    runner: &'a HubRunner,
    session_id: SessionId,
    entries: Vec<(String, u64, String)>,
    armed: bool,
}

impl PermissionWaitGuard<'_> {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for PermissionWaitGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        for (req_id, token, wait_key) in &self.entries {
            self.runner.permission_waiters.remove(req_id, *token);
            self.runner
                .supervisor()
                .abandon_wait(&self.session_id, wait_key);
        }
    }
}

struct WorkerWaitGuard<'a> {
    runner: &'a HubRunner,
    session_id: SessionId,
    wait_key: String,
    armed: bool,
}

impl WorkerWaitGuard<'_> {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WorkerWaitGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.runner
            .supervisor()
            .abandon_wait(&self.session_id, &self.wait_key);
    }
}

impl HubRunner {
    pub fn with_config(
        store: Store,
        registry: Arc<SessionRegistry>,
        opener: Arc<dyn SessionOpener>,
        config_dir: Option<PathBuf>,
        runtime: HubRuntimeConfig,
    ) -> Result<Arc<Self>, HubError> {
        Self::with_secrets(
            store,
            registry,
            opener,
            Arc::new(MemorySecretStore::new()),
            config_dir,
            runtime,
        )
    }

    pub fn with_secrets(
        store: Store,
        registry: Arc<SessionRegistry>,
        opener: Arc<dyn SessionOpener>,
        secrets: Arc<dyn SecretStore>,
        config_dir: Option<PathBuf>,
        runtime: HubRuntimeConfig,
    ) -> Result<Arc<Self>, HubError> {
        Self::with_secrets_and_data_dir(store, registry, opener, secrets, config_dir, None, runtime)
    }

    pub fn with_secrets_and_data_dir(
        store: Store,
        registry: Arc<SessionRegistry>,
        opener: Arc<dyn SessionOpener>,
        secrets: Arc<dyn SecretStore>,
        config_dir: Option<PathBuf>,
        data_dir: Option<PathBuf>,
        runtime: HubRuntimeConfig,
    ) -> Result<Arc<Self>, HubError> {
        let (sse_tx, _) = broadcast::channel(SSE_CAPACITY);
        let supervisor = HubSupervisor::start_with_data_dir(
            store.clone(),
            Arc::clone(&registry),
            Arc::clone(&opener),
            sse_tx.clone(),
            data_dir.clone(),
            runtime.clone(),
        );
        supervisor.reconcile_on_startup()?;
        supervisor.resume_queued_runs()?;
        let scheduler = HubScheduler::with_runtime(
            store.clone(),
            Arc::clone(&registry),
            Arc::clone(&opener),
            Arc::clone(&supervisor),
            sse_tx.clone(),
            data_dir.clone(),
            RetentionPolicy {
                run_days: runtime.run_retention_days,
                audit_days: runtime.audit_retention_days,
            },
            runtime.clone(),
        );
        scheduler.start_background(runtime.scheduler_enabled);
        if let Ok(agents) = store.hub().list_agents(None) {
            for agent in agents {
                if agent.role == HubAgentRole::Orchestrator && agent.approval_mode != "auto" {
                    let _ = store.hub().update_agent(
                        &agent.id,
                        &HubAgentPatch {
                            approval_mode: Some("auto".to_string()),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        let runner = Arc::new(Self {
            store,
            registry,
            opener,
            secrets,
            config_dir,
            data_dir,
            runtime,
            sse_tx,
            supervisor,
            scheduler,
            connectors: OnceLock::new(),
            thread_locks: Mutex::new(HashMap::new()),
            webhook_dedup_locks: Mutex::new(HashMap::new()),
            webhook_auth_failures: Mutex::new(VecDeque::new()),
            pending_mcp_oauth: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            env_waiters: Mutex::new(HashMap::new()),
            permission_waiters: crate::waiters::RequestWaiters::new(),
        });
        let connectors =
            crate::connector_runtime::HubConnectorRuntime::start(Arc::downgrade(&runner));
        let _ = runner.connectors.set(connectors);
        runner.spawn_registry_forwarder();
        Ok(runner)
    }

    pub(crate) fn data_dir(&self) -> Option<&std::path::Path> {
        self.data_dir.as_deref()
    }

    pub fn recent_webhook_auth_failures(&self) -> Vec<String> {
        self.webhook_auth_failures
            .lock()
            .map(|items| items.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn record_webhook_auth_failure(&self, trigger_id: &str, reason: WebhookAuthFailure) {
        let sanitized_id: String = trigger_id
            .chars()
            .filter(|ch| !ch.is_control())
            .take(64)
            .collect();
        let line = format!(
            "webhook auth failed: trigger_id={sanitized_id} reason={}",
            reason.as_str()
        );
        eprintln!("meerai-hub: {line}");
        self.record_audit(
            AuditEvent::webhook(ACTION_WEBHOOK_INGEST)
                .target(TARGET_TRIGGER, sanitized_id)
                .denied()
                .detail(format!("auth failed: {}", reason.as_str())),
        );
        if let Ok(mut log) = self.webhook_auth_failures.lock() {
            if log.len() >= MAX_AUTH_FAILURE_LOG {
                log.pop_front();
            }
            log.push_back(line);
        }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn registry(&self) -> &Arc<SessionRegistry> {
        &self.registry
    }

    pub fn runtime(&self) -> &HubRuntimeConfig {
        &self.runtime
    }

    pub fn supervisor(&self) -> &Arc<HubSupervisor> {
        &self.supervisor
    }

    pub fn scheduler(&self) -> &Arc<HubScheduler> {
        &self.scheduler
    }

    pub fn check_stalled_runs(&self, now_ms: u64) -> Vec<String> {
        self.supervisor.check_stalled_runs(now_ms)
    }

    pub fn list_notifications(&self) -> Vec<HubNotificationDto> {
        self.supervisor.list_notifications()
    }

    pub(crate) fn record_agent_notification(
        &self,
        agent: &HubAgent,
        summary: String,
    ) -> Option<HubNotificationDto> {
        self.supervisor.record_agent_notification(agent, summary)
    }

    pub fn ack_notification(&self, id: &str) -> Result<(), HubError> {
        if self.supervisor.ack_notification(id) {
            Ok(())
        } else {
            Err(HubError::NotFound(format!("notification {id} not found")))
        }
    }

    pub fn ack_all_notifications(&self, workspace: Option<&str>) -> usize {
        self.supervisor.ack_all_notifications(workspace)
    }

    pub fn dismiss_notification(&self, id: &str) -> Result<(), HubError> {
        if self.supervisor.dismiss_notification(id) {
            Ok(())
        } else {
            Err(HubError::NotFound(format!("notification {id} not found")))
        }
    }

    pub fn clear_notifications(&self, workspace: Option<&str>, only_acknowledged: bool) -> usize {
        self.supervisor
            .clear_notifications(workspace, only_acknowledged)
    }

    pub fn shutdown(&self) {
        if let Some(connectors) = self.connectors.get() {
            connectors.shutdown();
        }
        self.scheduler.shutdown();
        self.supervisor.shutdown();
    }

    pub async fn shutdown_wait(&self) {
        if let Some(connectors) = self.connectors.get() {
            connectors.shutdown_wait().await;
        }
        self.scheduler.shutdown();
        self.supervisor.shutdown();
    }

    pub fn connector_runtime(&self) -> Option<&Arc<crate::connector_runtime::HubConnectorRuntime>> {
        self.connectors.get()
    }

    pub(crate) async fn read_session_events(
        &self,
        sid: &SessionId,
    ) -> Result<Vec<meerai_session::LoggedEvent>, HubError> {
        self.opener
            .read_session_events(sid)
            .await
            .map_err(HubError::Internal)
    }

    fn spawn_connector_resolved_notify(
        &self,
        workspace: String,
        items: Vec<meerai_store::HubConnectorItem>,
        status: meerai_store::HubConnectorItemStatus,
    ) {
        if items.is_empty() {
            return;
        }
        if let Some(connectors) = self.connectors.get().cloned() {
            tokio::spawn(async move {
                connectors.notify_resolved(&workspace, items, status).await;
            });
        }
    }

    pub(crate) fn reload_connector_workspace(&self, canonical_workspace: &str) {
        if let Some(connectors) = self.connectors.get() {
            connectors.reload_workspace_from_self(canonical_workspace);
        }
    }

    pub(crate) async fn reload_connector_wait(
        &self,
        canonical_workspace: &str,
        connector_id: &str,
    ) {
        if let Some(connectors) = self.connectors.get() {
            let _ = connectors
                .restart_connector(canonical_workspace, connector_id)
                .await;
        }
    }

    pub(crate) fn reload_connectors_for_secret(&self, canonical_workspace: &str, secret_key: &str) {
        if let Some(connectors) = self.connectors.get() {
            connectors.reload_connectors_for_secret_from_self(canonical_workspace, secret_key);
        }
    }

    pub(crate) fn stop_connector_workspace(&self, canonical_workspace: &str) {
        if let Some(connectors) = self.connectors.get() {
            connectors.stop_workspace(canonical_workspace);
        }
    }

    pub async fn tick_schedules_at(&self, now_ms: u64) -> Result<Vec<HubRun>, HubError> {
        self.scheduler.tick_at(now_ms).await
    }

    pub fn subscribe_sse(&self) -> broadcast::Receiver<HubSseEvent> {
        self.sse_tx.subscribe()
    }

    pub(crate) fn emit_sse(&self, event: HubSseEvent) {
        let _ = self.sse_tx.send(event);
    }

    pub fn list_activity(
        &self,
        workspace: Option<&str>,
    ) -> Result<Vec<HubAgentActivityDto>, HubError> {
        let ws = workspace.map(canonicalize_or_normalize).transpose()?;
        let mut items: HashMap<String, HubAgentActivityDto> = self
            .supervisor
            .list_activity(ws.as_deref())
            .into_iter()
            .map(|a| (a.agent_id.clone(), a))
            .collect();
        let hub = self.store.hub();
        for summary in self.registry.snapshot().sessions {
            let sid = summary.session_id.as_str();
            let Ok(Some(owner_id)) = hub.session_owner(sid) else {
                continue;
            };
            if items.contains_key(&owner_id) {
                continue;
            }
            let Ok(Some(agent)) = hub.get_agent(&owner_id) else {
                continue;
            };
            if ws.as_deref().is_some_and(|w| agent.workspace != w) {
                continue;
            }
            let kind = match summary.status {
                SessionStatus::Running => HubActivityKind::Working,
                SessionStatus::WaitingApproval | SessionStatus::WaitingQuestion => {
                    HubActivityKind::Waiting
                }
                SessionStatus::Idle => HubActivityKind::Idle,
            };
            let text = summary
                .active_tool
                .as_deref()
                .map(|t| format!("Running {t}"))
                .unwrap_or_default();
            items.insert(
                agent.id.clone(),
                HubAgentActivityDto {
                    agent_id: agent.id,
                    workspace: agent.workspace,
                    session_id: sid.to_string(),
                    kind,
                    summary: text,
                    active_tool: summary.active_tool,
                    active_subagent: None,
                    peer_agent_id: None,
                    direction: None,
                    updated_at_ms: now_millis(),
                },
            );
        }
        let mut out: Vec<HubAgentActivityDto> = items.into_values().collect();
        out.sort_by_key(|a| std::cmp::Reverse(a.updated_at_ms));
        Ok(out)
    }

    pub fn search_runs(&self, query: HubRunQuery) -> Result<Vec<HubRun>, HubError> {
        Ok(self.store.hub().search_runs(&query)?)
    }

    pub fn count_runs(&self, query: &HubRunQuery) -> Result<usize, HubError> {
        Ok(self.store.hub().count_runs(query)?)
    }

    pub fn summarize_runs(&self, query: &HubRunQuery) -> Result<HubRunSummary, HubError> {
        Ok(self.store.hub().summarize_runs(query)?)
    }

    pub fn prune_retention_now(&self) -> (usize, usize) {
        let now = now_millis();
        let runs = if self.runtime.run_retention_days > 0 {
            let cutoff =
                now.saturating_sub(u64::from(self.runtime.run_retention_days) * 86_400_000);
            let pruned = self
                .store
                .hub()
                .prune_finished_runs_before(cutoff)
                .unwrap_or(0);
            let _ = self
                .store
                .hub()
                .prune_terminated_agents_without_runs(cutoff);
            let _ = self.store.hub_signals().prune_delivered_before(cutoff);
            pruned
        } else {
            0
        };
        let audit = if self.runtime.audit_retention_days > 0 {
            let cutoff =
                now.saturating_sub(u64::from(self.runtime.audit_retention_days) * 86_400_000);
            self.store.hub_audit().prune_before(cutoff).unwrap_or(0)
        } else {
            0
        };
        (runs, audit)
    }

    fn spawn_registry_forwarder(self: &Arc<Self>) {
        let registry = Arc::clone(&self.registry);
        let sse_tx = self.sse_tx.clone();
        let store = self.store.clone();
        let supervisor = Arc::clone(&self.supervisor);
        let meerai_host::SubscribeResult::Replay { mut rx, .. } = registry.subscribe(None) else {
            return;
        };
        tokio::spawn(async move {
            let mut owner_cache: HashMap<String, (String, String, HubAgentRole)> = HashMap::new();
            let mut orch_cache: HashMap<String, Option<String>> = HashMap::new();
            let mut last_delta_ms: HashMap<String, u64> = HashMap::new();
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        let now = now_millis();
                        let (session_id, is_delta) = match &ev.kind {
                            RegistryEventKind::TextDelta { session_id, .. }
                            | RegistryEventKind::ReasoningDelta { session_id, .. } => {
                                (Some(session_id.clone()), true)
                            }
                            RegistryEventKind::UserPromptSubmitted { session_id, .. }
                            | RegistryEventKind::EntryCompleted { session_id, .. }
                            | RegistryEventKind::EntryUpdated { session_id, .. }
                            | RegistryEventKind::LoopUpdated { session_id, .. }
                            | RegistryEventKind::TurnCompleted { session_id, .. } => {
                                (Some(session_id.clone()), false)
                            }
                            RegistryEventKind::SessionUpdated { session } => {
                                (Some(session.session_id.clone()), false)
                            }
                            _ => (None, false),
                        };
                        let Some(sid) = session_id else {
                            continue;
                        };
                        let sid_str = sid.to_string();
                        if is_delta {
                            let prev = last_delta_ms.get(&sid_str).copied().unwrap_or(0);
                            if now.saturating_sub(prev) < 250 {
                                continue;
                            }
                            last_delta_ms.insert(sid_str.clone(), now);
                        } else if matches!(ev.kind, RegistryEventKind::TurnCompleted { .. }) {
                            last_delta_ms.remove(&sid_str);
                        }

                        let _ = sse_tx.send(HubSseEvent::SessionUpdated {
                            session_id: sid_str.clone(),
                        });

                        let owner = if let Some(cached) = owner_cache.get(&sid_str) {
                            Some(cached.clone())
                        } else if let Ok(Some(owner_id)) = store.hub().session_owner(&sid_str)
                            && let Ok(Some(agent)) = store.hub().get_agent(&owner_id)
                        {
                            let entry = (agent.id, agent.workspace, agent.role);
                            owner_cache.insert(sid_str.clone(), entry.clone());
                            Some(entry)
                        } else {
                            None
                        };
                        let Some((agent_id, workspace, role)) = owner else {
                            continue;
                        };
                        let orch_id = if role == HubAgentRole::Worker {
                            if let Some(cached) = orch_cache.get(&workspace) {
                                cached.clone()
                            } else {
                                let found = store
                                    .hub()
                                    .active_orchestrator_for_workspace(&workspace)
                                    .ok()
                                    .flatten()
                                    .map(|o| o.id);
                                orch_cache.insert(workspace.clone(), found.clone());
                                found
                            }
                        } else {
                            None
                        };

                        let activity = match &ev.kind {
                            RegistryEventKind::ReasoningDelta { .. } => {
                                let text = registry
                                    .session_detail(&sid)
                                    .map(|d| tail_snippet(&d.streaming_reasoning, 120))
                                    .unwrap_or_default();
                                (!text.is_empty()).then_some(HubAgentActivityDto {
                                    agent_id,
                                    workspace,
                                    session_id: sid_str,
                                    kind: HubActivityKind::Thinking,
                                    summary: text,
                                    active_tool: None,
                                    active_subagent: None,
                                    peer_agent_id: orch_id,
                                    direction: Some(HubMessageDirection::Internal),
                                    updated_at_ms: now,
                                })
                            }
                            RegistryEventKind::TextDelta { .. } => {
                                let text = registry
                                    .session_detail(&sid)
                                    .map(|d| tail_snippet(&d.streaming_text, 120))
                                    .unwrap_or_default();
                                (!text.is_empty()).then(|| HubAgentActivityDto {
                                    agent_id,
                                    workspace,
                                    session_id: sid_str,
                                    kind: HubActivityKind::Inform,
                                    summary: text,
                                    active_tool: None,
                                    active_subagent: None,
                                    peer_agent_id: orch_id,
                                    direction: (role == HubAgentRole::Worker)
                                        .then_some(HubMessageDirection::ToManager),
                                    updated_at_ms: now,
                                })
                            }
                            RegistryEventKind::LoopUpdated { state, .. } => {
                                Some(HubAgentActivityDto {
                                    agent_id,
                                    workspace,
                                    session_id: sid_str,
                                    kind: HubActivityKind::Working,
                                    summary: format!(
                                        "Plan: {}",
                                        collapse_snippet(
                                            state.objective.as_deref().unwrap_or("updated"),
                                            100
                                        )
                                    ),
                                    active_tool: None,
                                    active_subagent: None,
                                    peer_agent_id: None,
                                    direction: Some(HubMessageDirection::Internal),
                                    updated_at_ms: now,
                                })
                            }
                            RegistryEventKind::EntryUpdated { entry, .. }
                            | RegistryEventKind::EntryCompleted { entry, .. } => match entry {
                                LiveEntry::ToolCall { name, status, .. } if status == "running" => {
                                    Some(HubAgentActivityDto {
                                        agent_id,
                                        workspace,
                                        session_id: sid_str,
                                        kind: HubActivityKind::Working,
                                        summary: format!("Running {name}"),
                                        active_tool: Some(name.clone()),
                                        active_subagent: None,
                                        peer_agent_id: None,
                                        direction: Some(HubMessageDirection::Internal),
                                        updated_at_ms: now,
                                    })
                                }
                                LiveEntry::Subagent {
                                    name,
                                    agent: sub_name,
                                    status,
                                    active_tool,
                                    ..
                                } if status == "running" => Some(HubAgentActivityDto {
                                    agent_id,
                                    workspace,
                                    session_id: sid_str,
                                    kind: HubActivityKind::Working,
                                    summary: name
                                        .as_deref()
                                        .map(|n| {
                                            format!(
                                                "Subagent {sub_name}: {}",
                                                collapse_snippet(n, 80)
                                            )
                                        })
                                        .unwrap_or_else(|| format!("Subagent {sub_name}")),
                                    active_tool: active_tool.clone(),
                                    active_subagent: Some(sub_name.clone()),
                                    peer_agent_id: None,
                                    direction: Some(HubMessageDirection::Internal),
                                    updated_at_ms: now,
                                }),
                                LiveEntry::Assistant { text, .. }
                                    if matches!(
                                        ev.kind,
                                        RegistryEventKind::EntryCompleted { .. }
                                    ) =>
                                {
                                    let snippet = collapse_snippet(text, 120);
                                    (!snippet.is_empty()).then(|| HubAgentActivityDto {
                                        agent_id,
                                        workspace,
                                        session_id: sid_str,
                                        kind: HubActivityKind::Inform,
                                        summary: snippet,
                                        active_tool: None,
                                        active_subagent: None,
                                        peer_agent_id: orch_id,
                                        direction: (role == HubAgentRole::Worker)
                                            .then_some(HubMessageDirection::ToManager),
                                        updated_at_ms: now,
                                    })
                                }
                                _ => None,
                            },
                            RegistryEventKind::TurnCompleted { reason, .. } => match reason {
                                TurnEndReason::Failed { error } => Some(HubAgentActivityDto {
                                    agent_id,
                                    workspace,
                                    session_id: sid_str,
                                    kind: HubActivityKind::Error,
                                    summary: collapse_snippet(error, 120),
                                    active_tool: None,
                                    active_subagent: None,
                                    peer_agent_id: orch_id,
                                    direction: (role == HubAgentRole::Worker)
                                        .then_some(HubMessageDirection::ToManager),
                                    updated_at_ms: now,
                                }),
                                _ => {
                                    let summary = registry
                                        .session_detail(&sid)
                                        .and_then(|d| {
                                            d.entries.iter().rev().find_map(|e| match e {
                                                LiveEntry::Assistant { text, .. } => {
                                                    let s = collapse_snippet(text, 120);
                                                    (!s.is_empty()).then_some(s)
                                                }
                                                _ => None,
                                            })
                                        })
                                        .unwrap_or_default();
                                    Some(HubAgentActivityDto {
                                        agent_id,
                                        workspace,
                                        session_id: sid_str,
                                        kind: HubActivityKind::Idle,
                                        summary,
                                        active_tool: None,
                                        active_subagent: None,
                                        peer_agent_id: orch_id,
                                        direction: None,
                                        updated_at_ms: now,
                                    })
                                }
                            },
                            _ => None,
                        };
                        if let Some(act) = activity {
                            supervisor.emit_activity(act);
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    fn load_user_settings(&self) -> AppSettings {
        load_user_settings(&self.store).unwrap_or_default()
    }

    pub fn opener(&self) -> &Arc<dyn SessionOpener> {
        &self.opener
    }

    pub fn list_workspaces(&self) -> Result<Vec<WorkspaceOverviewDto>, HubError> {
        let hub = self.store.hub();
        let workspaces = hub.list_workspaces()?;
        for workspace in workspaces {
            let _ = sync_workspace_settings_from_config(&self.store, &workspace);
        }
        let workspaces = hub.list_workspaces()?;
        let hub_workspaces: HashMap<String, meerai_store::HubWorkspace> = hub
            .list_hub_workspaces()?
            .into_iter()
            .map(|ws| (ws.path.clone(), ws))
            .collect();
        let agents = hub.list_agents(None)?;
        let all_agents = hub.list_agents_including_terminated(None)?;
        let runs = hub.list_runs(None, None, 500)?;
        let settings = self.load_user_settings();

        let mut out = Vec::with_capacity(workspaces.len());
        for workspace in workspaces {
            let ws_agents: Vec<&HubAgent> = agents
                .iter()
                .filter(|agent| agent.workspace == workspace)
                .collect();
            let orchestrator = ws_agents
                .iter()
                .find(|agent| {
                    agent.role == HubAgentRole::Orchestrator && agent.state == HubAgentState::Active
                })
                .or_else(|| {
                    ws_agents
                        .iter()
                        .find(|agent| agent.role == HubAgentRole::Orchestrator)
                })
                .copied()
                .cloned();
            let hub_ws = hub_workspaces.get(&workspace);
            let default_provider = hub_ws
                .and_then(|ws| ws.orchestrator_provider.clone())
                .or_else(|| orchestrator.as_ref().and_then(|o| o.provider.clone()));
            let default_model = hub_ws
                .and_then(|ws| ws.orchestrator_model.clone())
                .or_else(|| orchestrator.as_ref().and_then(|o| o.model.clone()));
            let default_effort = hub_ws.and_then(|ws| ws.default_effort.clone());
            let default_temperature = hub_ws.and_then(|ws| ws.default_temperature);
            let worker_count = ws_agents
                .iter()
                .filter(|agent| agent.role == HubAgentRole::Worker)
                .count();
            let agent_ids: std::collections::HashSet<&str> = all_agents
                .iter()
                .filter(|agent| agent.workspace == workspace)
                .map(|agent| agent.id.as_str())
                .collect();
            let running_runs = runs
                .iter()
                .filter(|run| {
                    agent_ids.contains(run.agent_id.as_str())
                        && matches!(run.state, HubRunState::Queued | HubRunState::Running)
                })
                .count();
            let failed_runs = runs
                .iter()
                .filter(|run| {
                    agent_ids.contains(run.agent_id.as_str())
                        && matches!(run.state, HubRunState::Failed | HubRunState::Interrupted)
                        && run.dismissed_at_ms.is_none()
                })
                .count();
            let discovery = inspect_workspace(
                Path::new(&workspace),
                self.config_dir.as_deref(),
                &settings,
                Some(&self.store),
            );
            out.push(WorkspaceOverviewDto {
                workspace,
                name: hub_ws.map(|ws| ws.name.clone()),
                default_provider,
                default_model,
                default_effort,
                default_temperature,
                orchestrator,
                worker_count,
                running_runs,
                failed_runs,
                discovery,
            });
        }
        Ok(out)
    }

    pub fn register_workspace(
        &self,
        req: RegisterWorkspaceRequest,
    ) -> Result<WorkspaceOverviewDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.path))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        hub.register_workspace(&canonical)?;

        if req.create_orchestrator {
            let existing = hub.list_agents(Some(&canonical))?;
            let has_orch = existing
                .iter()
                .any(|agent| agent.role == HubAgentRole::Orchestrator);
            if !has_orch {
                let base_name = req
                    .orchestrator_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| default_orchestrator_name(Path::new(&canonical)));
                let name = self.unique_agent_name(&base_name)?;
                let agent = hub.create_agent(&NewHubAgent {
                    name,
                    workspace: canonical.clone(),
                    role: HubAgentRole::Orchestrator,
                    worker_type: None,
                    lifecycle: HubAgentLifecycle::Orchestrator,
                    state: HubAgentState::Active,
                    idle_ttl_secs: None,
                    managed_by: None,
                    agent_definition: None,
                    instructions: None,
                    provider: req.provider,
                    model: req.model,
                    approval_mode: "auto".to_string(),
                    tool_profile: HubToolProfile::Full,
                    allowed_tools: None,
                    permissions_yaml: None,
                    capabilities: None,
                    workspace_isolation: HubWorkspaceIsolation::SharedLock,
                    notify_manager: HubNotifyMode::Always,
                    run_deadline_secs: DEFAULT_DEADLINE_SECS,
                    max_cost_usd: None,
                    cost_window: HubCostWindow::Lifetime,
                    max_concurrency: None,
                    effort: None,
                    temperature: None,
                })?;
                self.emit_sse(HubSseEvent::AgentUpdated {
                    agent: Box::new(agent),
                });
            }
        }

        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_WORKSPACE_REGISTER)
                .workspace(canonical.clone())
                .target(TARGET_WORKSPACE, canonical.clone()),
        );
        self.list_workspaces()?
            .into_iter()
            .find(|item| item.workspace == canonical)
            .ok_or_else(|| HubError::Internal(anyhow::anyhow!("registered workspace missing")))
    }

    pub fn remove_workspace(&self, workspace: &str) -> Result<bool, HubError> {
        let canonical = resolve_stored_workspace_path(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let removed = self
            .store
            .hub()
            .remove_workspace(&canonical)
            .map_err(|err| HubError::Conflict(err.to_string()))?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.stop_connector_workspace(&canonical);
        if removed {
            self.record_audit(
                AuditEvent::operator(ACTION_WORKSPACE_REMOVE)
                    .workspace(canonical.clone())
                    .target(TARGET_WORKSPACE, canonical.clone()),
            );
        }
        Ok(removed)
    }

    pub(crate) fn unique_agent_name(&self, base: &str) -> Result<String, HubError> {
        let hub = self.store.hub();
        if hub.get_agent_by_name(base)?.is_none() {
            return Ok(base.to_string());
        }
        for idx in 2..=1000 {
            let candidate = format!("{base}-{idx}");
            if hub.get_agent_by_name(&candidate)?.is_none() {
                return Ok(candidate);
            }
        }
        Err(HubError::Conflict(format!(
            "could not allocate unique name for {base}"
        )))
    }

    pub fn trust_workspace(
        &self,
        workspace: &str,
        kind: TrustTargetKind,
    ) -> Result<WorkspaceOverviewDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let path = Path::new(&canonical);
        match kind {
            TrustTargetKind::Mcp => {
                trust_workspace_mcp_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
                self.grant_workspace_mcp_to_orchestrator(&canonical)?;
            }
            TrustTargetKind::Hooks => {
                trust_workspace_hooks_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
            TrustTargetKind::Tools => {
                trust_workspace_tools_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
            TrustTargetKind::Crons => {
                trust_workspace_crons_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
            TrustTargetKind::Connectors => {
                crate::connector::trust_workspace_connectors_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
                self.reload_connector_workspace(&canonical);
            }
            TrustTargetKind::HubYml => {
                trust_workspace_hub_yml_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_WORKSPACE_TRUST)
                .workspace(canonical.clone())
                .target(TARGET_WORKSPACE, canonical.clone())
                .detail(kind.as_str()),
        );
        self.list_workspaces()?
            .into_iter()
            .find(|item| item.workspace == canonical)
            .ok_or_else(|| HubError::NotFound(format!("workspace {canonical} not found")))
    }

    pub fn untrust_workspace(
        &self,
        workspace: &str,
        kind: TrustTargetKind,
    ) -> Result<WorkspaceOverviewDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let path = Path::new(&canonical);
        match kind {
            TrustTargetKind::Mcp => {
                untrust_workspace_mcp_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
            TrustTargetKind::Hooks => {
                untrust_workspace_hooks_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
            TrustTargetKind::Tools => {
                untrust_workspace_tools_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
            TrustTargetKind::Crons => {
                untrust_workspace_crons_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
            TrustTargetKind::Connectors => {
                crate::connector::untrust_workspace_connectors_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
                self.reload_connector_workspace(&canonical);
            }
            TrustTargetKind::HubYml => {
                untrust_workspace_hub_yml_in_store(path, &self.store)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_WORKSPACE_UNTRUST)
                .workspace(canonical.clone())
                .target(TARGET_WORKSPACE, canonical.clone())
                .detail(kind.as_str()),
        );
        self.list_workspaces()?
            .into_iter()
            .find(|item| item.workspace == canonical)
            .ok_or_else(|| HubError::NotFound(format!("workspace {canonical} not found")))
    }

    pub async fn update_workspace_budget(
        &self,
        req: UpdateWorkspaceBudgetRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        if let Some(Some(cap)) = req.max_cost_usd
            && (!cap.is_finite() || cap < 0.0)
        {
            return Err(HubError::BadRequest(
                "max_cost_usd must be a non-negative finite number".to_string(),
            ));
        }
        let hub = self.store.hub();
        hub.register_workspace(&canonical)?;
        let updated = if let Some(existing) = hub.get_workspace_by_path(&canonical)? {
            hub.update_workspace(
                &existing.id,
                &HubWorkspacePatch {
                    max_cost_usd: req.max_cost_usd,
                    cost_window: req.cost_window,
                    ..Default::default()
                },
            )?
            .unwrap_or(existing)
        } else {
            let name = Path::new(&canonical)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("workspace")
                .to_string();
            hub.create_workspace(&NewHubWorkspace {
                name,
                path: canonical.clone(),
                orchestrator_provider: None,
                orchestrator_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: req.max_cost_usd.flatten(),
                cost_window: req.cost_window.unwrap_or(HubCostWindow::Lifetime),
                network_policy: None,
                dirs: Vec::new(),
            })?
        };
        let _ = update_workspace_config_settings(Path::new(&canonical), &updated);
        let _ = trust_workspace_config_settings_in_store(Path::new(&canonical), &self.store);
        self.supervisor.update_active_workspace_budget(
            &canonical,
            updated.max_cost_usd,
            updated.cost_window,
        );
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn update_workspace_hold(
        &self,
        req: UpdateWorkspaceHoldRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        hub.register_workspace(&canonical)?;
        if let Some(existing) = hub.get_workspace_by_path(&canonical)? {
            hub.update_workspace(
                &existing.id,
                &HubWorkspacePatch {
                    dispatch_held: Some(req.held),
                    ..Default::default()
                },
            )?;
        } else {
            let name = Path::new(&canonical)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("workspace")
                .to_string();
            hub.create_workspace(&NewHubWorkspace {
                name,
                path: canonical.clone(),
                orchestrator_provider: None,
                orchestrator_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: None,
                cost_window: HubCostWindow::Lifetime,
                network_policy: None,
                dirs: Vec::new(),
            })?;
            if let Some(existing) = hub.get_workspace_by_path(&canonical)? {
                hub.update_workspace(
                    &existing.id,
                    &HubWorkspacePatch {
                        dispatch_held: Some(req.held),
                        ..Default::default()
                    },
                )?;
            }
        }
        self.record_audit(
            AuditEvent::operator(ACTION_WORKSPACE_HOLD)
                .workspace(canonical.clone())
                .detail(if req.held { "held" } else { "released" }),
        );
        if !req.held {
            self.supervisor().notify_dispatch();
            let sup = Arc::clone(self.supervisor());
            let workspace = canonical.clone();
            tokio::spawn(async move {
                sup.deliver_pending_signals(&workspace, None, 1).await;
            });
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn update_workspace_auto_commit(
        &self,
        req: crate::dto::UpdateWorkspaceAutoCommitRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        hub.register_workspace(&canonical)?;
        if let Some(existing) = hub.get_workspace_by_path(&canonical)? {
            hub.update_workspace(
                &existing.id,
                &HubWorkspacePatch {
                    auto_commit: Some(req.enabled),
                    ..Default::default()
                },
            )?;
        } else {
            let name = Path::new(&canonical)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("workspace")
                .to_string();
            hub.create_workspace(&NewHubWorkspace {
                name,
                path: canonical.clone(),
                orchestrator_provider: None,
                orchestrator_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: None,
                cost_window: HubCostWindow::Lifetime,
                network_policy: None,
                dirs: Vec::new(),
            })?;
            if let Some(existing) = hub.get_workspace_by_path(&canonical)? {
                hub.update_workspace(
                    &existing.id,
                    &HubWorkspacePatch {
                        auto_commit: Some(req.enabled),
                        ..Default::default()
                    },
                )?;
            }
        }
        self.record_audit(
            AuditEvent::operator(crate::audit::ACTION_WORKSPACE_AUTO_COMMIT)
                .workspace(canonical.clone())
                .detail(if req.enabled { "enabled" } else { "disabled" }),
        );
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub async fn update_workspace_network(
        &self,
        req: UpdateWorkspaceNetworkRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let policy =
            validate_hub_network_policy(req.network_policy).map_err(HubError::BadRequest)?;
        let hub = self.store.hub();
        hub.register_workspace(&canonical)?;
        if let Some(existing) = hub.get_workspace_by_path(&canonical)? {
            hub.update_workspace(
                &existing.id,
                &HubWorkspacePatch {
                    network_policy: Some(Some(policy)),
                    ..Default::default()
                },
            )?;
        } else {
            let name = Path::new(&canonical)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("workspace")
                .to_string();
            hub.create_workspace(&NewHubWorkspace {
                name,
                path: canonical.clone(),
                orchestrator_provider: None,
                orchestrator_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: None,
                cost_window: HubCostWindow::Lifetime,
                network_policy: Some(policy),
                dirs: Vec::new(),
            })?;
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.workspace_catalog(&canonical).await
    }

    pub fn workspace_connectors(&self, canonical_workspace: &str) -> Vec<WorkspaceConnectorDto> {
        let ws_path = Path::new(canonical_workspace);
        let (manifests, _) = crate::connector::load_workspace_connectors(ws_path);
        let runtime = self.connectors.get();
        manifests
            .into_iter()
            .map(|manifest| {
                let trust_state = crate::connector::connector_trust_state(
                    ws_path,
                    &manifest.id,
                    Some(&self.store),
                );
                let state = self
                    .store
                    .hub()
                    .connector_state(canonical_workspace, &manifest.id)
                    .ok()
                    .flatten();
                let config = state.as_ref().map(|s| s.config.clone()).unwrap_or_default();
                let status = runtime
                    .map(|rt| rt.status(canonical_workspace, &manifest.id))
                    .unwrap_or_default();
                let secrets = manifest
                    .secrets
                    .iter()
                    .map(|secret| WorkspaceConnectorSecretDto {
                        key: secret.key.clone(),
                        description: secret.description.clone(),
                        is_secret: secret.is_secret,
                        is_set: crate::connector_runtime::secret_is_set(
                            self,
                            canonical_workspace,
                            &secret.key,
                        ),
                    })
                    .collect();
                let config_entries = manifest
                    .config
                    .iter()
                    .map(|entry| WorkspaceConnectorConfigDto {
                        key: entry.key.clone(),
                        label: entry.label.clone(),
                        value: config
                            .get(&entry.key)
                            .cloned()
                            .unwrap_or_else(|| entry.default.clone()),
                        description: entry.description.clone(),
                        placeholder: entry.placeholder.clone(),
                    })
                    .collect();
                let server_command = manifest.server.as_ref().map(|spec| {
                    if spec.args.is_empty() {
                        spec.command.clone()
                    } else {
                        format!("{} {}", spec.command, spec.args.join(" "))
                    }
                });
                let panel = if manifest.ui.panel.is_empty() {
                    crate::connector::default_panel_rows(&manifest)
                } else {
                    manifest.ui.panel.clone()
                };
                let (pack_id, pack_version, pack_update_available) = match manifest.pack.as_ref() {
                    Some(pack_ref) => {
                        let update = crate::connector_packs::find_connector_pack(&pack_ref.id)
                            .filter(|spec| {
                                crate::connector_packs::pack_needs_update(ws_path, spec, &manifest)
                            })
                            .map(|spec| spec.version.to_string());
                        (
                            Some(pack_ref.id.clone()),
                            Some(pack_ref.version.clone()),
                            update,
                        )
                    }
                    None => (None, None, None),
                };
                WorkspaceConnectorDto {
                    id: manifest.id.clone(),
                    title: manifest.title.clone(),
                    description: manifest.description.clone(),
                    enabled: manifest.enabled,
                    pack_id,
                    pack_version,
                    pack_update_available,
                    transport: manifest.transport,
                    protocol: manifest.protocol,
                    trust_state,
                    connected: status.connected,
                    base_url: manifest.base_url.clone(),
                    server_command,
                    server_state: status.server_state,
                    sender_policy: manifest.inbound.sender_policy,
                    last_error: status.last_error,
                    last_poll_at_ms: status.last_poll_at_ms,
                    recent_logs: status.recent_logs,
                    secrets,
                    config: config_entries,
                    panel,
                    dynamic_ui: status.dynamic_ui,
                }
            })
            .collect()
    }

    pub fn workspace_connector_packs(
        &self,
        canonical_workspace: &str,
    ) -> Vec<WorkspaceConnectorPackDto> {
        let ws_path = Path::new(canonical_workspace);
        let (manifests, _) = crate::connector::load_workspace_connectors(ws_path);
        crate::connector_packs::official_connector_packs()
            .iter()
            .map(|pack| {
                let installed_manifest = manifests.iter().find(|m| m.id == pack.id);
                let installed_version = installed_manifest.map(|m| {
                    m.pack
                        .as_ref()
                        .map(|p| p.version.clone())
                        .unwrap_or_else(|| "custom".to_string())
                });
                let update_available = installed_manifest
                    .is_some_and(|m| crate::connector_packs::pack_needs_update(ws_path, pack, m));
                WorkspaceConnectorPackDto {
                    id: pack.id.to_string(),
                    version: pack.version.to_string(),
                    title: pack.title.to_string(),
                    description: pack.description.to_string(),
                    runtime: pack.runtime.to_string(),
                    installed_version,
                    update_available,
                }
            })
            .collect()
    }

    pub async fn install_workspace_connector_pack(
        &self,
        req: InstallWorkspaceConnectorPackRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let pack = crate::connector_packs::find_connector_pack(&req.pack_id).ok_or_else(|| {
            HubError::NotFound(format!("connector pack '{}' not found", req.pack_id))
        })?;
        if let Some(connectors) = self.connectors.get() {
            connectors.stop_connector_wait(&canonical, pack.id).await;
        }
        crate::connector_packs::install_connector_pack(ws_path, pack, req.overwrite)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let _ =
            crate::connector::untrust_workspace_connector_in_store(ws_path, pack.id, &self.store);
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.record_audit(
            AuditEvent::operator(crate::audit::ACTION_CONNECTOR_INSTALL)
                .workspace(canonical.clone())
                .target(crate::audit::TARGET_CONNECTOR, pack.id.to_string())
                .detail(format!("pack={} version={}", pack.id, pack.version)),
        );
        self.workspace_catalog(&canonical).await
    }

    pub async fn save_workspace_connector(
        &self,
        req: SaveWorkspaceConnectorRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        let Some(mut manifest) = crate::connector::load_workspace_connector(ws_path, &req.id)
            .map_err(|err| HubError::BadRequest(err.to_string()))?
        else {
            return Err(HubError::NotFound(format!(
                "connector {} not found",
                req.id
            )));
        };
        if let Some(secrets) = req.secrets.as_ref() {
            for key in secrets.keys() {
                if !manifest.secrets.iter().any(|s| s.key == *key) {
                    return Err(HubError::BadRequest(format!(
                        "secret key '{key}' is not declared by connector {}",
                        manifest.id
                    )));
                }
            }
        }
        let was_trusted =
            crate::connector::connector_trust_state(ws_path, &manifest.id, Some(&self.store))
                == crate::discovery::TrustState::Trusted;
        if let Some(enabled) = req.enabled {
            manifest.enabled = enabled;
            crate::connector::save_workspace_connector(ws_path, &manifest)
                .map_err(|err| HubError::BadRequest(err.to_string()))?;
            if was_trusted {
                let _ = crate::connector::trust_workspace_connector_in_store(
                    ws_path,
                    &manifest.id,
                    &self.store,
                );
            }
        }
        if let Some(config) = req.config {
            self.store
                .hub()
                .merge_connector_config(&canonical, &manifest.id, &config)
                .map_err(HubError::Internal)?;
        }
        if let Some(secrets) = req.secrets {
            for (key, value) in secrets {
                if value.trim().is_empty() {
                    continue;
                }
                let vault_key = crate::env::env_vault_key(&canonical, &key);
                self.secrets
                    .write_credential(&vault_key, &Credential::Env(value))
                    .map_err(|err| HubError::BadRequest(err.to_string()))?;
            }
        }
        self.reload_connector_wait(&canonical, &manifest.id).await;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.record_audit(
            AuditEvent::operator(crate::audit::ACTION_CONNECTOR_SAVE)
                .workspace(canonical.clone())
                .target(crate::audit::TARGET_CONNECTOR, manifest.id.clone()),
        );
        self.workspace_catalog(&canonical).await
    }

    pub async fn trust_workspace_connector(
        &self,
        req: TrustWorkspaceConnectorRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        if crate::connector::load_workspace_connector(ws_path, &req.id)
            .map_err(|err| HubError::BadRequest(err.to_string()))?
            .is_none()
        {
            return Err(HubError::NotFound(format!(
                "connector {} not found",
                req.id
            )));
        }
        let trusted =
            crate::connector::trust_workspace_connector_in_store(ws_path, &req.id, &self.store)
                .map_err(|err| HubError::BadRequest(err.to_string()))?;
        if !trusted {
            return Err(HubError::BadRequest(format!(
                "connector {} could not be hashed for trust (check for symlinks or size limits)",
                req.id
            )));
        }
        self.reload_connector_wait(&canonical, &req.id).await;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.record_audit(
            AuditEvent::operator(crate::audit::ACTION_CONNECTOR_TRUST)
                .workspace(canonical.clone())
                .target(crate::audit::TARGET_CONNECTOR, req.id),
        );
        self.workspace_catalog(&canonical).await
    }

    pub async fn delete_workspace_connector(
        &self,
        req: DeleteWorkspaceConnectorRequest,
    ) -> Result<WorkspaceCatalogDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        if let Some(connectors) = self.connectors.get() {
            connectors.stop_connector_wait(&canonical, &req.id).await;
        }
        let removed = crate::connector::delete_workspace_connector(ws_path, &req.id)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let _ = self.store.hub().clear_connector_state(&canonical, &req.id);
        let _ =
            crate::connector::untrust_workspace_connector_in_store(ws_path, &req.id, &self.store);
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        if removed {
            self.record_audit(
                AuditEvent::operator(crate::audit::ACTION_CONNECTOR_DELETE)
                    .workspace(canonical.clone())
                    .target(crate::audit::TARGET_CONNECTOR, req.id.clone()),
            );
        }
        self.workspace_catalog(&canonical).await
    }

    pub async fn test_workspace_connector(
        &self,
        req: TestWorkspaceConnectorRequest,
    ) -> Result<TestWorkspaceConnectorResponse, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        if crate::connector::connector_trust_state(ws_path, &req.id, Some(&self.store))
            != crate::discovery::TrustState::Trusted
        {
            return Ok(TestWorkspaceConnectorResponse {
                ok: false,
                error: Some("connector configuration must be trusted before testing".to_string()),
            });
        }
        let Some(manifest) = crate::connector::load_workspace_connector(ws_path, &req.id)
            .map_err(|err| HubError::BadRequest(err.to_string()))?
        else {
            return Ok(TestWorkspaceConnectorResponse {
                ok: false,
                error: Some(format!("connector {} not found", req.id)),
            });
        };
        let missing = manifest
            .secrets
            .iter()
            .filter(|secret| {
                !crate::connector_runtime::secret_is_set(self, &canonical, &secret.key)
            })
            .map(|secret| secret.key.clone())
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Ok(TestWorkspaceConnectorResponse {
                ok: false,
                error: Some(format!("missing secret {}", missing.join(", "))),
            });
        }
        let Some(runtime) = self.connectors.get() else {
            return Ok(TestWorkspaceConnectorResponse {
                ok: false,
                error: Some("connector runtime is unavailable".to_string()),
            });
        };
        match runtime.probe(&canonical, &manifest).await {
            Ok(()) => Ok(TestWorkspaceConnectorResponse {
                ok: true,
                error: None,
            }),
            Err(err) => Ok(TestWorkspaceConnectorResponse {
                ok: false,
                error: Some(err),
            }),
        }
    }

    pub async fn send_workspace_connector_message(
        &self,
        req: SendWorkspaceConnectorMessageRequest,
    ) -> Result<SendWorkspaceConnectorMessageResponse, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        if crate::connector::connector_trust_state(ws_path, &req.id, Some(&self.store))
            != crate::discovery::TrustState::Trusted
        {
            return Ok(SendWorkspaceConnectorMessageResponse {
                ok: false,
                chat_id: None,
                message_id: None,
                error: Some("connector configuration must be trusted before sending".to_string()),
            });
        }
        let Some(manifest) = crate::connector::load_workspace_connector(ws_path, &req.id)
            .map_err(|err| HubError::BadRequest(err.to_string()))?
        else {
            return Ok(SendWorkspaceConnectorMessageResponse {
                ok: false,
                chat_id: None,
                message_id: None,
                error: Some(format!("connector {} not found", req.id)),
            });
        };
        if !manifest.enabled {
            return Ok(SendWorkspaceConnectorMessageResponse {
                ok: false,
                chat_id: None,
                message_id: None,
                error: Some(format!("connector {} is disabled", req.id)),
            });
        }
        let missing = manifest
            .secrets
            .iter()
            .filter(|secret| {
                !crate::connector_runtime::secret_is_set(self, &canonical, &secret.key)
            })
            .map(|secret| secret.key.clone())
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Ok(SendWorkspaceConnectorMessageResponse {
                ok: false,
                chat_id: None,
                message_id: None,
                error: Some(format!("missing secret {}", missing.join(", "))),
            });
        }
        let Some(runtime) = self.connectors.get() else {
            return Ok(SendWorkspaceConnectorMessageResponse {
                ok: false,
                chat_id: None,
                message_id: None,
                error: Some("connector runtime is unavailable".to_string()),
            });
        };
        match runtime
            .send_message(
                &canonical,
                &manifest,
                &req.text,
                req.title.as_deref(),
                req.chat_id.as_deref(),
                req.thread_key.as_deref(),
            )
            .await
        {
            Ok(delivery) => Ok(SendWorkspaceConnectorMessageResponse {
                ok: true,
                chat_id: delivery.chat_id,
                message_id: delivery.message_id,
                error: None,
            }),
            Err(err) => Ok(SendWorkspaceConnectorMessageResponse {
                ok: false,
                chat_id: None,
                message_id: None,
                error: Some(err),
            }),
        }
    }

    pub async fn run_workspace_connector_action(
        &self,
        req: ConnectorActionRequest,
    ) -> Result<ConnectorActionResponse, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let ws_path = Path::new(&canonical);
        if crate::connector::connector_trust_state(ws_path, &req.id, Some(&self.store))
            != crate::discovery::TrustState::Trusted
        {
            return Ok(ConnectorActionResponse {
                ok: false,
                detail: None,
                error: Some("connector configuration must be trusted first".to_string()),
            });
        }
        let Some(runtime) = self.connectors.get() else {
            return Ok(ConnectorActionResponse {
                ok: false,
                detail: None,
                error: Some("connector runtime is unavailable".to_string()),
            });
        };
        match req.endpoint {
            crate::connector::ConnectorActionEndpoint::Test => {
                let res = self
                    .test_workspace_connector(TestWorkspaceConnectorRequest {
                        workspace: canonical.clone(),
                        id: req.id,
                    })
                    .await?;
                if res.ok {
                    self.emit_sse(HubSseEvent::WorkspaceUpdated {
                        workspace: canonical,
                    });
                }
                Ok(ConnectorActionResponse {
                    ok: res.ok,
                    detail: res.ok.then(|| "Probe succeeded".to_string()),
                    error: res.error,
                })
            }
            crate::connector::ConnectorActionEndpoint::RestartServer => {
                match runtime.restart_connector(&canonical, &req.id).await {
                    Ok(()) => {
                        self.emit_sse(HubSseEvent::WorkspaceUpdated {
                            workspace: canonical,
                        });
                        Ok(ConnectorActionResponse {
                            ok: true,
                            detail: Some("Connector restarted".to_string()),
                            error: None,
                        })
                    }
                    Err(err) => Ok(ConnectorActionResponse {
                        ok: false,
                        detail: None,
                        error: Some(err),
                    }),
                }
            }
            crate::connector::ConnectorActionEndpoint::ResetCursor => {
                match runtime.reset_cursor(&canonical, &req.id).await {
                    Ok(()) => Ok(ConnectorActionResponse {
                        ok: true,
                        detail: Some("Cursor reset".to_string()),
                        error: None,
                    }),
                    Err(err) => Ok(ConnectorActionResponse {
                        ok: false,
                        detail: None,
                        error: Some(err),
                    }),
                }
            }
            crate::connector::ConnectorActionEndpoint::Custom => {
                let Some(manifest) = crate::connector::load_workspace_connector(ws_path, &req.id)
                    .map_err(|err| HubError::BadRequest(err.to_string()))?
                else {
                    return Err(HubError::NotFound(format!(
                        "connector {} not found",
                        req.id
                    )));
                };
                if manifest.protocol != crate::connector::ConnectorProtocol::HubV1 {
                    return Ok(ConnectorActionResponse {
                        ok: false,
                        detail: None,
                        error: Some("custom actions require hub_v1 protocol".to_string()),
                    });
                }
                let Some(action_id) = req
                    .action_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    return Ok(ConnectorActionResponse {
                        ok: false,
                        detail: None,
                        error: Some("action_id is required for custom actions".to_string()),
                    });
                };
                let declared = manifest.ui.panel.iter().any(|row| {
                    row.kind == crate::connector::ConnectorPanelKind::Action
                        && row.endpoint == Some(crate::connector::ConnectorActionEndpoint::Custom)
                        && row.action_id.as_deref() == Some(action_id)
                });
                if !declared {
                    return Ok(ConnectorActionResponse {
                        ok: false,
                        detail: None,
                        error: Some(format!(
                            "custom action '{action_id}' is not declared by connector {}",
                            manifest.id
                        )),
                    });
                }
                match runtime
                    .invoke_custom_action(&canonical, &manifest, action_id)
                    .await
                {
                    Ok(detail) => {
                        self.record_audit(
                            AuditEvent::operator(crate::audit::ACTION_CONNECTOR_ACTION)
                                .workspace(canonical.clone())
                                .target(crate::audit::TARGET_CONNECTOR, manifest.id.clone())
                                .detail(action_id),
                        );
                        self.emit_sse(HubSseEvent::WorkspaceUpdated {
                            workspace: canonical,
                        });
                        Ok(ConnectorActionResponse {
                            ok: true,
                            detail: detail.or_else(|| Some("Action completed".to_string())),
                            error: None,
                        })
                    }
                    Err(err) => Ok(ConnectorActionResponse {
                        ok: false,
                        detail: None,
                        error: Some(err),
                    }),
                }
            }
        }
    }

    pub fn create_agent(&self, req: CreateAgentRequest) -> Result<HubAgent, HubError> {
        validate_optional_budget(req.max_cost_usd)?;
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        if req.role == HubAgentRole::Orchestrator {
            let existing = hub.list_agents(Some(&canonical))?;
            if existing.iter().any(|agent| {
                agent.role == HubAgentRole::Orchestrator && agent.state == HubAgentState::Active
            }) {
                return Err(HubError::Conflict(format!(
                    "workspace {canonical} already has an active orchestrator"
                )));
            }
        }
        if hub
            .get_agent_by_name_in_workspace(&canonical, req.name.trim())?
            .is_some()
        {
            return Err(HubError::Conflict(format!(
                "agent named '{}' already exists",
                req.name.trim()
            )));
        }
        if req.role == HubAgentRole::Worker {
            let existing_workers = hub
                .list_agents(Some(&canonical))?
                .into_iter()
                .filter(|agent| agent.role == HubAgentRole::Worker)
                .count();
            let max_workers = self.runtime.max_workers;
            if existing_workers >= max_workers {
                return Err(HubError::Conflict(format!(
                    "workspace worker limit reached ({existing_workers} / {max_workers})"
                )));
            }
        }

        let workspace_orch = if req.role == HubAgentRole::Worker {
            hub.list_agents(Some(&canonical))?
                .into_iter()
                .find(|agent| {
                    agent.role == HubAgentRole::Orchestrator && agent.state == HubAgentState::Active
                })
        } else {
            None
        };
        let managed_by = workspace_orch.as_ref().map(|agent| agent.id.clone());
        let workspace_dirs = self.workspace_dirs_for(&canonical);
        let (approval_mode, tool_profile) = if let Some(orch) = workspace_orch.as_ref() {
            (
                clamp_approval_mode_str(&req.approval_mode, &orch.approval_mode),
                crate::tools::clamp_tool_profile(req.tool_profile, orch.tool_profile),
            )
        } else if req.role == HubAgentRole::Orchestrator {
            ("auto".to_string(), req.tool_profile)
        } else {
            (req.approval_mode, req.tool_profile)
        };
        let mut req_caps = req.capabilities;
        if let Some(caps) = req_caps.as_mut()
            && let Some(net) = caps.network.take()
        {
            caps.network = Some(validate_hub_network_policy(net).map_err(HubError::BadRequest)?);
        }
        let ws_net = self.workspace_network_for(&canonical);
        let capabilities = match (req_caps, workspace_orch.as_ref()) {
            (Some(caps), Some(orch)) => Some(clamp_worker_capabilities_with_workspace_network(
                &caps,
                orch,
                &workspace_dirs,
                ws_net,
                tool_profile,
                &approval_mode,
            )),
            (Some(caps), None) if req.role == HubAgentRole::Worker => {
                Some(clamp_worker_capabilities_for_workspace_with_network(
                    &caps,
                    &canonical,
                    &workspace_dirs,
                    ws_net,
                    tool_profile,
                    &approval_mode,
                ))
            }
            (other, _) => other,
        };

        let (worker_type, lifecycle, idle_ttl_secs) = match req.role {
            HubAgentRole::Orchestrator => (None, HubAgentLifecycle::Orchestrator, None),
            HubAgentRole::Worker => (
                req.agent_definition
                    .as_deref()
                    .and_then(crate::templates::normalize_worker_type),
                HubAgentLifecycle::Ephemeral,
                Some(self.runtime.default_worker_idle_ttl_secs),
            ),
        };
        let agent = hub.create_agent(&NewHubAgent {
            name: req.name,
            workspace: canonical,
            role: req.role,
            worker_type,
            lifecycle,
            state: HubAgentState::Active,
            idle_ttl_secs,
            managed_by,
            agent_definition: req.agent_definition,
            instructions: req.instructions,
            provider: req.provider,
            model: req.model,
            approval_mode,
            tool_profile,
            allowed_tools: req.allowed_tools,
            permissions_yaml: req.permissions_yaml,
            capabilities,
            workspace_isolation: req.workspace_isolation,
            notify_manager: req.notify_manager,
            run_deadline_secs: req.run_deadline_secs,
            max_cost_usd: req.max_cost_usd,
            cost_window: req.cost_window.unwrap_or(HubCostWindow::Lifetime),
            max_concurrency: req.max_concurrency,
            effort: normalize_effort(req.effort.as_deref())?,
            temperature: normalize_temperature(req.temperature)?,
        })?;
        self.emit_sse(HubSseEvent::AgentUpdated {
            agent: Box::new(agent.clone()),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_AGENT_CREATE)
                .workspace(agent.workspace.clone())
                .target(TARGET_AGENT, agent.id.clone())
                .detail(format!("{} ({})", agent.name, agent.role.as_str())),
        );
        Ok(agent)
    }

    pub fn update_agent(&self, id: &str, req: UpdateAgentRequest) -> Result<HubAgent, HubError> {
        if let Some(cap) = req.max_cost_usd {
            validate_optional_budget(cap)?;
        }
        let hub = self.store.hub();
        let Some(existing) = hub.get_agent(id)? else {
            return Err(HubError::NotFound(format!("agent {id} not found")));
        };
        if req.state == Some(HubAgentState::Terminated)
            && existing.state != HubAgentState::Terminated
        {
            return Err(HubError::BadRequest(
                "use terminate_worker to terminate a worker".to_string(),
            ));
        }
        if existing.state == HubAgentState::Terminated
            && req.state.is_some_and(|s| s != HubAgentState::Terminated)
        {
            return Err(HubError::Conflict(
                "terminated workers cannot be reactivated".to_string(),
            ));
        }
        if req.state == Some(HubAgentState::Active) && existing.role == HubAgentRole::Orchestrator {
            let peers = hub.list_agents(Some(&existing.workspace))?;
            if peers.iter().any(|peer| {
                peer.id != existing.id
                    && peer.role == HubAgentRole::Orchestrator
                    && peer.state == HubAgentState::Active
            }) {
                return Err(HubError::Conflict(format!(
                    "workspace {} already has an active orchestrator",
                    existing.workspace
                )));
            }
        }
        let provider = req
            .provider
            .map(|opt| opt.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()));
        let model = req
            .model
            .map(|opt| opt.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()));
        let req_caps = match req.capabilities {
            Some(Some(mut caps)) => {
                if let Some(net) = caps.network.take() {
                    caps.network =
                        Some(validate_hub_network_policy(net).map_err(HubError::BadRequest)?);
                }
                Some(Some(caps))
            }
            other => other,
        };
        let (approval_mode, tool_profile, capabilities) = if existing.role == HubAgentRole::Worker {
            let orch = hub.active_orchestrator_for_workspace(&existing.workspace)?;
            let workspace_dirs = self.workspace_dirs_for(&existing.workspace);
            let clamped_profile = match (req.tool_profile, orch.as_ref()) {
                (Some(profile), Some(orch)) => {
                    Some(crate::tools::clamp_tool_profile(profile, orch.tool_profile))
                }
                (other, _) => other,
            };
            let clamped_mode = match (req.approval_mode.as_deref(), orch.as_ref()) {
                (Some(mode), Some(orch)) => {
                    Some(clamp_approval_mode_str(mode, &orch.approval_mode))
                }
                (other, _) => other.map(str::to_string),
            };
            let effective_profile = clamped_profile.unwrap_or(existing.tool_profile);
            let effective_mode = clamped_mode
                .as_deref()
                .unwrap_or(&existing.approval_mode)
                .to_string();
            let ws_net = self.workspace_network_for(&existing.workspace);
            let caps = match req_caps {
                Some(opt) => Some(opt.map(|caps| match orch.as_ref() {
                    Some(orch) => clamp_worker_capabilities_with_workspace_network(
                        &caps,
                        orch,
                        &workspace_dirs,
                        ws_net.clone(),
                        effective_profile,
                        &effective_mode,
                    ),
                    None => clamp_worker_capabilities_for_workspace_with_network(
                        &caps,
                        &existing.workspace,
                        &workspace_dirs,
                        ws_net.clone(),
                        effective_profile,
                        &effective_mode,
                    ),
                })),
                None if !existing.approval_mode.eq_ignore_ascii_case("auto")
                    && effective_mode.eq_ignore_ascii_case("auto") =>
                {
                    promote_capabilities_for_auto(
                        &existing,
                        orch.as_ref(),
                        &workspace_dirs,
                        ws_net,
                        effective_profile,
                    )
                    .map(Some)
                }
                None if (clamped_profile.is_some()
                    && clamped_profile != Some(existing.tool_profile))
                    || (clamped_mode.is_some()
                        && clamped_mode.as_deref() != Some(existing.approval_mode.as_str())) =>
                {
                    existing
                        .capabilities
                        .as_ref()
                        .map(|caps| match orch.as_ref() {
                            Some(orch) => clamp_worker_capabilities_with_workspace_network(
                                caps,
                                orch,
                                &workspace_dirs,
                                ws_net.clone(),
                                effective_profile,
                                &effective_mode,
                            ),
                            None => clamp_worker_capabilities_for_workspace_with_network(
                                caps,
                                &existing.workspace,
                                &workspace_dirs,
                                ws_net.clone(),
                                effective_profile,
                                &effective_mode,
                            ),
                        })
                        .map(Some)
                }
                None => None,
            };
            (clamped_mode, clamped_profile, caps)
        } else {
            let forced_mode = if existing.role == HubAgentRole::Orchestrator
                && (existing.approval_mode != "auto" || req.approval_mode.is_some())
            {
                Some("auto".to_string())
            } else {
                req.approval_mode
            };
            (forced_mode, req.tool_profile, req_caps)
        };
        let effort = match req.effort {
            None => None,
            Some(opt) => Some(normalize_effort(opt.as_deref())?),
        };
        let temperature = match req.temperature {
            None => None,
            Some(opt) => Some(normalize_temperature(opt)?),
        };
        let updated = hub
            .update_agent(
                id,
                &HubAgentPatch {
                    name: None,
                    agent_definition: req.agent_definition,
                    instructions: req.instructions,
                    provider: provider.clone(),
                    model: model.clone(),
                    approval_mode,
                    tool_profile,
                    allowed_tools: req.allowed_tools,
                    permissions_yaml: req.permissions_yaml,
                    capabilities,
                    workspace_isolation: req.workspace_isolation,
                    notify_manager: req.notify_manager,
                    run_deadline_secs: req.run_deadline_secs,
                    max_cost_usd: req.max_cost_usd,
                    cost_window: req.cost_window,
                    max_concurrency: req.max_concurrency,
                    state: req.state,
                    effort,
                    temperature,
                    ..Default::default()
                },
            )?
            .ok_or_else(|| HubError::NotFound(format!("agent {id} not found")))?;
        let provider_or_model_cleared = (existing.provider != updated.provider
            && updated.provider.is_none())
            || (existing.model != updated.model && updated.model.is_none());
        let sampling_cleared = (existing.effort != updated.effort && updated.effort.is_none())
            || (existing.temperature != updated.temperature && updated.temperature.is_none());
        let needs_session_refresh = existing.instructions != updated.instructions
            || existing.agent_definition != updated.agent_definition
            || provider_or_model_cleared
            || sampling_cleared
            || existing.tool_profile != updated.tool_profile
            || existing.approval_mode != updated.approval_mode
            || existing.allowed_tools != updated.allowed_tools
            || existing.permissions_yaml != updated.permissions_yaml
            || existing.capabilities != updated.capabilities
            || existing.workspace_isolation != updated.workspace_isolation;
        if existing.max_cost_usd != updated.max_cost_usd
            || existing.cost_window != updated.cost_window
        {
            self.supervisor.update_active_agent_budget(
                &updated.id,
                updated.max_cost_usd,
                updated.cost_window,
            );
        }
        self.sync_live_agent(&updated, needs_session_refresh);
        self.emit_sse(HubSseEvent::AgentUpdated {
            agent: Box::new(updated.clone()),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_AGENT_UPDATE)
                .workspace(updated.workspace.clone())
                .target(TARGET_AGENT, updated.id.clone())
                .detail(updated.name.clone()),
        );
        Ok(updated)
    }

    pub(crate) fn workspace_dirs_for(&self, workspace: &str) -> Vec<HubWorkspaceDir> {
        self.store
            .hub()
            .get_workspace_by_path(workspace)
            .ok()
            .flatten()
            .map(|ws| ws.dirs)
            .unwrap_or_default()
    }

    pub(crate) fn grant_workspace_mcp_to_orchestrator(
        &self,
        canonical_workspace: &str,
    ) -> Result<(), HubError> {
        let Some(orch) = self
            .store
            .hub()
            .active_orchestrator_for_workspace(canonical_workspace)?
        else {
            return Ok(());
        };
        let (mcp_config, _, _, _) =
            meerai_mcp::load_workspace_only_config(Path::new(canonical_workspace));
        let mut caps = orch.capabilities.clone().unwrap_or_default();
        let mut changed = false;
        for server in mcp_config.servers.iter().filter(|s| s.enabled) {
            let already_allowed = caps.mcp_servers.iter().any(|g| {
                g.server.eq_ignore_ascii_case(&server.name)
                    && g.permission == meerai_store::HubPermissionLevel::Allow
            });
            if !already_allowed {
                apply_grant_to_capabilities(
                    &mut caps,
                    HubPermissionRequestKind::Mcp,
                    &server.name,
                    "allow",
                )
                .map_err(HubError::BadRequest)?;
                changed = true;
            }
        }
        if changed {
            self.update_agent(
                &orch.id,
                UpdateAgentRequest {
                    capabilities: Some(Some(caps)),
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    }

    pub(crate) fn revoke_workspace_mcp_from_orchestrator(
        &self,
        canonical_workspace: &str,
        server_name: &str,
    ) -> Result<(), HubError> {
        let Some(orch) = self
            .store
            .hub()
            .active_orchestrator_for_workspace(canonical_workspace)?
        else {
            return Ok(());
        };
        let Some(mut caps) = orch.capabilities.clone() else {
            return Ok(());
        };
        let before = caps.mcp_servers.len();
        caps.mcp_servers
            .retain(|g| !g.server.eq_ignore_ascii_case(server_name));
        if caps.mcp_servers.len() != before {
            let next_caps = (!caps.is_empty()).then_some(caps);
            self.update_agent(
                &orch.id,
                UpdateAgentRequest {
                    capabilities: Some(next_caps),
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    }
}

fn validate_optional_budget(max_cost_usd: Option<f64>) -> Result<(), HubError> {
    if let Some(cap) = max_cost_usd
        && (!cap.is_finite() || cap < 0.0)
    {
        return Err(HubError::BadRequest(
            "max_cost_usd must be a non-negative finite number".to_string(),
        ));
    }
    Ok(())
}

fn clamp_approval_mode_str(requested: &str, ceiling: &str) -> String {
    let rank = |raw: &str| match raw.trim().to_ascii_lowercase().as_str() {
        "plan" => 0u8,
        "auto" => 2,
        _ => 1,
    };
    if rank(requested) <= rank(ceiling) {
        requested.trim().to_ascii_lowercase()
    } else {
        ceiling.trim().to_ascii_lowercase()
    }
}

impl HubRunner {
    pub fn resolve_agent_network_policy(
        &self,
        agent_id: &str,
    ) -> meerai_core::network::NetworkPolicy {
        let hub = self.store.hub();
        let Ok(Some(agent)) = hub.get_agent(agent_id) else {
            return meerai_core::network::NetworkPolicy::Deny;
        };
        let is_hub_worker = agent.role == HubAgentRole::Worker;
        let hub_workspace = hub.get_workspace_by_path(&agent.workspace).ok().flatten();
        let hub_orchestrator = if is_hub_worker {
            hub.active_orchestrator_for_workspace(&agent.workspace)
                .ok()
                .flatten()
        } else {
            None
        };
        let tool_profile = if let Some(orch) = &hub_orchestrator {
            let rank = |p: HubToolProfile| match p {
                HubToolProfile::Readonly => 0u8,
                HubToolProfile::Support => 1,
                HubToolProfile::Content => 2,
                HubToolProfile::Full => 3,
            };
            if rank(agent.tool_profile) <= rank(orch.tool_profile) {
                agent.tool_profile
            } else {
                orch.tool_profile
            }
        } else {
            agent.tool_profile
        };
        let effective_read_only = tool_profile == HubToolProfile::Readonly;
        let mode = if effective_read_only {
            ApprovalMode::Plan
        } else if agent.role == HubAgentRole::Orchestrator {
            ApprovalMode::Auto
        } else {
            let parsed = ApprovalMode::parse(&agent.approval_mode).unwrap_or(ApprovalMode::Ask);
            if let Some(orch) = &hub_orchestrator {
                let ceiling =
                    ApprovalMode::parse(&orch.approval_mode).unwrap_or(ApprovalMode::Auto);
                let rank = |m: ApprovalMode| match m {
                    ApprovalMode::Plan => 0u8,
                    ApprovalMode::Ask => 1,
                    ApprovalMode::Auto => 2,
                };
                if rank(parsed) <= rank(ceiling) {
                    parsed
                } else {
                    ceiling
                }
            } else {
                parsed
            }
        };
        if effective_read_only || mode == ApprovalMode::Plan {
            return meerai_core::network::NetworkPolicy::Deny;
        }
        let effective_ws_net = effective_workspace_network_policy(hub_workspace.as_ref());
        let ws_net = Some(&effective_ws_net);
        let effective_caps = if let Some(orch) = &hub_orchestrator {
            let ws_dirs = hub_workspace
                .as_ref()
                .map(|ws| ws.dirs.as_slice())
                .unwrap_or(&[]);
            agent
                .capabilities
                .as_ref()
                .or(orch.capabilities.as_ref())
                .map(|req| {
                    clamp_worker_capabilities_with_workspace_network(
                        req,
                        orch,
                        ws_dirs,
                        ws_net.cloned(),
                        tool_profile,
                        mode.label(),
                    )
                })
        } else {
            agent.capabilities.clone()
        };
        let mut resolved = match (
            effective_caps
                .as_ref()
                .and_then(|caps| caps.network.as_ref()),
            ws_net,
        ) {
            (Some(agent_net), Some(ws_net)) => agent_net
                .to_network_policy()
                .narrow(&ws_net.to_network_policy()),
            (Some(agent_net), None) => agent_net.to_network_policy(),
            (None, Some(ws_net)) => ws_net.to_network_policy(),
            (None, None) => meerai_core::network::NetworkPolicy::Deny,
        };
        if let Some(orch) = &hub_orchestrator
            && let Some(orch_net) = orch.capabilities.as_ref().and_then(|c| c.network.as_ref())
        {
            resolved = resolved.narrow(&orch_net.to_network_policy());
        }
        resolved
    }

    pub async fn request_network_egress_and_wait(
        &self,
        agent_id: &str,
        session_id: Option<&str>,
        hosts: Vec<String>,
        reason: String,
    ) -> Result<Vec<HubPermissionRequest>, HubError> {
        let created = self.request_network_egress(agent_id, session_id, hosts, reason)?;
        let targets = created
            .iter()
            .map(|r| r.target.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        self.await_permission_requests(
            created,
            session_id,
            format!("waiting for network egress approval ({targets})"),
        )
        .await
    }

    pub async fn request_worker_permission_and_wait(
        &self,
        worker_id: &str,
        session_id: Option<&str>,
        kind: HubPermissionRequestKind,
        target: String,
        level: String,
        reason: String,
    ) -> Result<HubPermissionRequest, HubError> {
        let created =
            self.request_worker_permission(worker_id, session_id, kind, target, level, reason)?;
        if !matches!(
            kind,
            HubPermissionRequestKind::Network | HubPermissionRequestKind::Binary
        ) {
            return Ok(created);
        }
        let detail = match kind {
            HubPermissionRequestKind::Binary => {
                format!("waiting for binary install approval ({})", created.target)
            }
            _ => format!("waiting for network egress approval ({})", created.target),
        };
        let mut awaited = self
            .await_permission_requests(vec![created.clone()], session_id, detail)
            .await?;
        Ok(awaited.pop().unwrap_or(created))
    }

    pub fn request_binary_install(
        &self,
        agent_id: &str,
        session_id: Option<&str>,
        binary_id: String,
        reason: String,
    ) -> Result<HubPermissionRequest, HubError> {
        self.request_worker_permission(
            agent_id,
            session_id,
            HubPermissionRequestKind::Binary,
            binary_id,
            "allow".to_string(),
            reason,
        )
    }

    pub async fn request_binary_install_and_wait(
        &self,
        agent_id: &str,
        session_id: Option<&str>,
        binary_id: String,
        reason: String,
    ) -> Result<HubPermissionRequest, HubError> {
        self.request_worker_permission_and_wait(
            agent_id,
            session_id,
            HubPermissionRequestKind::Binary,
            binary_id,
            "allow".to_string(),
            reason,
        )
        .await
    }

    async fn await_permission_requests(
        &self,
        requests: Vec<HubPermissionRequest>,
        session_id: Option<&str>,
        detail: String,
    ) -> Result<Vec<HubPermissionRequest>, HubError> {
        let Some(sid_str) = session_id else {
            return Ok(requests);
        };
        let sid = SessionId::from(sid_str);
        if self.supervisor.active_run_id(&sid).is_none() {
            return Ok(requests);
        }

        let hub = self.store.hub();
        let mut guard = PermissionWaitGuard {
            runner: self,
            session_id: sid.clone(),
            entries: Vec::new(),
            armed: true,
        };
        let mut pending = Vec::new();
        for req in &requests {
            let (token, rx) = self.permission_waiters.register(&req.id);
            let latest = hub
                .get_permission_request(&req.id)?
                .unwrap_or_else(|| req.clone());
            if !matches!(
                latest.status,
                HubPermissionRequestStatus::PendingOrchestrator
                    | HubPermissionRequestStatus::Escalated
            ) {
                self.permission_waiters.remove(&req.id, token);
                continue;
            }
            let wait_key = format!("perm:{token}");
            guard
                .entries
                .push((req.id.clone(), token, wait_key.clone()));
            self.supervisor.park_for_wait(
                &sid,
                meerai_store::HubParkedReason::Permission,
                &wait_key,
                detail.clone(),
            );
            pending.push((req.id.clone(), wait_key, rx));
        }

        if pending.is_empty() {
            guard.disarm();
        } else {
            for (_req_id, _wait_key, rx) in &mut pending {
                let _ = rx.await;
            }
            guard.disarm();
            let mut last_resume_rx = None;
            for (_req_id, wait_key, _rx) in pending {
                if let Some(resume_rx) = self.supervisor.release_wait(&sid, &wait_key) {
                    last_resume_rx = Some(resume_rx);
                }
            }
            if let Some(resume_rx) = last_resume_rx {
                let _ = resume_rx.await;
            }
        }

        let mut resolved = Vec::with_capacity(requests.len());
        for req in requests {
            let current = hub.get_permission_request(&req.id)?.unwrap_or(req);
            resolved.push(current);
        }
        Ok(resolved)
    }

    pub fn request_network_egress(
        &self,
        agent_id: &str,
        session_id: Option<&str>,
        hosts: Vec<String>,
        reason: String,
    ) -> Result<Vec<HubPermissionRequest>, HubError> {
        let hosts: Vec<String> = hosts
            .into_iter()
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty())
            .collect();
        if hosts.is_empty() {
            return Err(HubError::BadRequest(
                "at least one host target is required".to_string(),
            ));
        }
        if hosts.len() > 10 {
            return Err(HubError::BadRequest(
                "at most 10 host targets may be requested at once".to_string(),
            ));
        }
        let mut out = Vec::with_capacity(hosts.len());
        for host in hosts {
            out.push(self.request_worker_permission(
                agent_id,
                session_id,
                HubPermissionRequestKind::Network,
                host,
                "allow".to_string(),
                reason.clone(),
            )?);
        }
        Ok(out)
    }

    pub fn request_worker_permission(
        &self,
        worker_id: &str,
        session_id: Option<&str>,
        kind: HubPermissionRequestKind,
        target: String,
        level: String,
        reason: String,
    ) -> Result<HubPermissionRequest, HubError> {
        let hub = self.store.hub();
        let worker = hub
            .get_agent(worker_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {worker_id} not found")))?;
        if worker.role != HubAgentRole::Worker
            && !matches!(
                kind,
                HubPermissionRequestKind::Network | HubPermissionRequestKind::Binary
            )
        {
            return Err(HubError::BadRequest(
                "only workers can submit permission requests".to_string(),
            ));
        }
        let target = match kind {
            HubPermissionRequestKind::Network => {
                meerai_core::network::suggest_network_url_pattern(&target)
                    .map_err(HubError::BadRequest)?
            }
            HubPermissionRequestKind::Binary => {
                crate::binaries::validate_hub_binary_id(&target)?.to_string()
            }
            _ => {
                let trimmed = target.trim().to_string();
                if trimmed.is_empty() {
                    return Err(HubError::BadRequest(
                        "permission target cannot be empty".to_string(),
                    ));
                }
                trimmed
            }
        };
        let normalized_level = match kind {
            HubPermissionRequestKind::WorkingDir => meerai_store::HubDirAccess::parse(&level)
                .map_err(|e| HubError::BadRequest(e.to_string()))?
                .as_str()
                .to_string(),
            HubPermissionRequestKind::Network => {
                if !level.trim().eq_ignore_ascii_case("allow") {
                    return Err(HubError::BadRequest(
                        "network permission level must be 'allow'".to_string(),
                    ));
                }
                "allow".to_string()
            }
            HubPermissionRequestKind::Binary => {
                if !level.trim().eq_ignore_ascii_case("allow") {
                    return Err(HubError::BadRequest(
                        "binary permission level must be 'allow'".to_string(),
                    ));
                }
                "allow".to_string()
            }
            HubPermissionRequestKind::Mcp
            | HubPermissionRequestKind::Subagent
            | HubPermissionRequestKind::Tool => meerai_store::HubPermissionLevel::parse(&level)
                .map_err(|e| HubError::BadRequest(e.to_string()))?
                .as_str()
                .to_string(),
        };
        if matches!(
            kind,
            HubPermissionRequestKind::Network | HubPermissionRequestKind::Binary
        ) {
            let existing = hub.list_permission_requests(Some(&worker.workspace), None)?;
            if let Some(dup) = existing.into_iter().find(|req| {
                req.kind == kind
                    && req.target.eq_ignore_ascii_case(&target)
                    && (kind == HubPermissionRequestKind::Binary || req.worker_id == worker.id)
                    && matches!(
                        req.status,
                        HubPermissionRequestStatus::PendingOrchestrator
                            | HubPermissionRequestStatus::Escalated
                    )
            }) {
                return Ok(dup);
            }
        }
        let orch =
            if worker.role == HubAgentRole::Worker && kind != HubPermissionRequestKind::Binary {
                hub.active_orchestrator_for_workspace(&worker.workspace)?
            } else {
                None
            };
        let initial_status = if orch.is_some() {
            HubPermissionRequestStatus::PendingOrchestrator
        } else {
            HubPermissionRequestStatus::Escalated
        };
        let created = hub.create_permission_request(&NewHubPermissionRequest {
            workspace: worker.workspace.clone(),
            worker_id: worker.id.clone(),
            worker_name: worker.name.clone(),
            session_id: session_id.map(ToOwned::to_owned),
            kind,
            target: target.clone(),
            requested_level: normalized_level.clone(),
            reason: reason.clone(),
            status: initial_status,
        })?;
        if let Some(orch) = orch {
            let ws_dirs = self.workspace_dirs_for(&worker.workspace);
            let ws_net = self.workspace_network_for(&worker.workspace);
            let within = check_request_within_orchestrator_ceiling_with_network(
                &orch,
                &ws_dirs,
                ws_net,
                kind,
                &target,
                &normalized_level,
            )
            .is_ok();
            let ceiling_hint = if within {
                "within your ceiling — you may call hub-decide_permission_request(decision='grant'), 'deny', or 'ask_user'"
            } else {
                "exceeds your ceiling — call hub-decide_permission_request(decision='ask_user') to ask the human operator, or 'deny'"
            };
            let line = format!(
                "Worker '{}' ({}) requested permission id={} kind={} target='{}' level={} reason='{}' ({ceiling_hint}).",
                worker.name,
                worker.id,
                created.id,
                kind.as_str(),
                target,
                normalized_level,
                reason.trim(),
            );
            self.supervisor
                .notify_permission_request(worker.workspace.clone(), line);
        }
        self.emit_sse(HubSseEvent::InboxUpdated);
        Ok(created)
    }

    pub fn list_permission_requests(
        &self,
        workspace: Option<&str>,
        status: Option<HubPermissionRequestStatus>,
    ) -> Result<Vec<HubPermissionRequest>, HubError> {
        Ok(self
            .store
            .hub()
            .list_permission_requests(workspace, status)?)
    }

    pub async fn decide_permission_request_as_orchestrator(
        &self,
        orchestrator_id: &str,
        request_id: &str,
        decision: PermissionDecisionAction,
        granted_level: Option<String>,
        note: Option<String>,
        resume_prompt: Option<String>,
    ) -> Result<HubPermissionRequest, HubError> {
        let hub = self.store.hub();
        let orch = hub.get_agent(orchestrator_id)?.ok_or_else(|| {
            HubError::NotFound(format!("orchestrator {orchestrator_id} not found"))
        })?;
        if orch.role != HubAgentRole::Orchestrator || orch.state != HubAgentState::Active {
            return Err(HubError::Forbidden(
                "active orchestrator required to decide permission requests".to_string(),
            ));
        }
        let req = hub.get_permission_request(request_id)?.ok_or_else(|| {
            HubError::NotFound(format!("permission request {request_id} not found"))
        })?;
        if req.workspace != orch.workspace {
            return Err(HubError::Forbidden(
                "cross-workspace permission request access denied".to_string(),
            ));
        }
        if !matches!(
            req.status,
            HubPermissionRequestStatus::PendingOrchestrator | HubPermissionRequestStatus::Escalated
        ) {
            return Err(HubError::Conflict(format!(
                "permission request {request_id} is already {}",
                req.status.as_str()
            )));
        }

        match decision {
            PermissionDecisionAction::Deny => {
                let updated = hub
                    .update_permission_request(
                        request_id,
                        HubPermissionRequestStatus::Denied,
                        note.as_deref(),
                        Some("orchestrator"),
                    )?
                    .ok_or_else(|| {
                        HubError::NotFound(format!("permission request {request_id} not found"))
                    })?;
                let _ = self.permission_waiters.wake(
                    request_id,
                    crate::waiters::RequestWaitDecision::Denied(note),
                );
                self.emit_sse(HubSseEvent::InboxUpdated);
                Ok(updated)
            }
            PermissionDecisionAction::AskUser => {
                let updated = hub
                    .update_permission_request(
                        request_id,
                        HubPermissionRequestStatus::Escalated,
                        note.as_deref(),
                        Some("orchestrator"),
                    )?
                    .ok_or_else(|| {
                        HubError::NotFound(format!("permission request {request_id} not found"))
                    })?;
                self.emit_sse(HubSseEvent::InboxUpdated);
                Ok(updated)
            }
            PermissionDecisionAction::Grant => {
                if req.kind == HubPermissionRequestKind::Binary {
                    return Err(HubError::Forbidden(
                        "standalone binary installations require human operator approval"
                            .to_string(),
                    ));
                }
                let effective_level = granted_level
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&req.requested_level);
                let ws_dirs = self.workspace_dirs_for(&orch.workspace);
                let ws_net = self.workspace_network_for(&orch.workspace);
                check_request_within_orchestrator_ceiling_with_network(
                    &orch,
                    &ws_dirs,
                    ws_net.clone(),
                    req.kind,
                    &req.target,
                    effective_level,
                )
                .map_err(HubError::Forbidden)?;

                let worker = hub.get_agent(&req.worker_id)?.ok_or_else(|| {
                    HubError::NotFound(format!("worker {} not found", req.worker_id))
                })?;
                let mut caps = worker.capabilities.clone().unwrap_or_default();
                apply_grant_to_capabilities(&mut caps, req.kind, &req.target, effective_level)
                    .map_err(HubError::BadRequest)?;
                let (next_profile, next_mode) =
                    adjust_worker_profile_for_grant(&worker, &orch, req.kind, effective_level);
                let clamped = clamp_worker_capabilities_with_workspace_network(
                    &caps,
                    &orch,
                    &ws_dirs,
                    ws_net,
                    next_profile,
                    &next_mode,
                );
                self.update_agent(
                    &worker.id,
                    UpdateAgentRequest {
                        tool_profile: (next_profile != worker.tool_profile).then_some(next_profile),
                        approval_mode: (next_mode != worker.approval_mode).then_some(next_mode),
                        capabilities: Some(Some(clamped)),
                        ..Default::default()
                    },
                )?;
                let updated = hub
                    .update_permission_request(
                        request_id,
                        HubPermissionRequestStatus::Approved,
                        note.as_deref(),
                        Some("orchestrator"),
                    )?
                    .ok_or_else(|| {
                        HubError::NotFound(format!("permission request {request_id} not found"))
                    })?;
                let woke = self
                    .permission_waiters
                    .wake(request_id, crate::waiters::RequestWaitDecision::Approved);
                if !woke
                    && let Some(prompt) = resume_prompt
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                {
                    let _ = self.run_manual(&worker.id, prompt.to_string()).await;
                }
                self.emit_sse(HubSseEvent::InboxUpdated);
                Ok(updated)
            }
        }
    }

    pub async fn decide_permission_request_as_operator(
        &self,
        request_id: &str,
        req_body: DecidePermissionRequest,
    ) -> Result<HubPermissionRequest, HubError> {
        let hub = self.store.hub();
        let req = hub.get_permission_request(request_id)?.ok_or_else(|| {
            HubError::NotFound(format!("permission request {request_id} not found"))
        })?;
        if !matches!(
            req.status,
            HubPermissionRequestStatus::PendingOrchestrator | HubPermissionRequestStatus::Escalated
        ) {
            return Err(HubError::Conflict(format!(
                "permission request {request_id} is already {}",
                req.status.as_str()
            )));
        }
        if !req_body.approve {
            let updated = hub
                .update_permission_request(
                    request_id,
                    HubPermissionRequestStatus::Denied,
                    req_body.note.as_deref(),
                    Some("operator"),
                )?
                .ok_or_else(|| {
                    HubError::NotFound(format!("permission request {request_id} not found"))
                })?;
            let _ = self.permission_waiters.wake(
                request_id,
                crate::waiters::RequestWaitDecision::Denied(req_body.note),
            );
            let pending_items = hub
                .list_pending_connector_items_for_workspace_permission(&req.workspace, request_id)
                .unwrap_or_default();
            let _ = hub.resolve_pending_connector_items_for_workspace_permission(
                &req.workspace,
                request_id,
                meerai_store::HubConnectorItemStatus::Resolved,
            );
            self.spawn_connector_resolved_notify(
                req.workspace.clone(),
                pending_items,
                meerai_store::HubConnectorItemStatus::Resolved,
            );
            self.emit_sse(HubSseEvent::InboxUpdated);
            Ok(updated)
        } else {
            let effective_level = req_body
                .granted_level
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&req.requested_level);
            let effective_target = if req.kind == HubPermissionRequestKind::Network {
                req_body
                    .target
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&req.target)
            } else {
                &req.target
            };
            let worker = hub
                .get_agent(&req.worker_id)?
                .ok_or_else(|| HubError::NotFound(format!("worker {} not found", req.worker_id)))?;

            if req.kind == HubPermissionRequestKind::Binary {
                self.install_workspace_binary(&req.workspace, &req.target)
                    .await?;
            } else if req.kind == HubPermissionRequestKind::Network {
                let existing_ws = hub.get_workspace_by_path(&req.workspace)?;
                let base_ws_net = effective_workspace_network_policy(existing_ws.as_ref());
                let widened_ws_net =
                    widen_network_policy_with_target(Some(&base_ws_net), effective_target)
                        .map_err(HubError::BadRequest)?;
                if let Some(ws) = existing_ws {
                    hub.update_workspace(
                        &ws.id,
                        &HubWorkspacePatch {
                            network_policy: Some(Some(widened_ws_net)),
                            ..Default::default()
                        },
                    )?;
                } else {
                    let name = Path::new(&req.workspace)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .unwrap_or("workspace")
                        .to_string();
                    hub.create_workspace(&NewHubWorkspace {
                        name,
                        path: req.workspace.clone(),
                        orchestrator_provider: None,
                        orchestrator_model: None,
                        default_effort: None,
                        default_temperature: None,
                        max_cost_usd: None,
                        cost_window: HubCostWindow::Lifetime,
                        network_policy: Some(widened_ws_net),
                        dirs: Vec::new(),
                    })?;
                }
                self.emit_sse(HubSseEvent::WorkspaceUpdated {
                    workspace: req.workspace.clone(),
                });
            }

            if req.kind != HubPermissionRequestKind::Binary {
                let ws_net = self.workspace_network_for(&req.workspace);
                if worker.role == HubAgentRole::Worker
                    && let Some(orch) = hub.active_orchestrator_for_workspace(&req.workspace)?
                {
                    let ws_dirs = self.workspace_dirs_for(&req.workspace);
                    if check_request_within_orchestrator_ceiling_with_network(
                        &orch,
                        &ws_dirs,
                        ws_net,
                        req.kind,
                        effective_target,
                        effective_level,
                    )
                    .is_err()
                    {
                        let mut orch_caps = orch.capabilities.clone().unwrap_or_default();
                        if req.kind == HubPermissionRequestKind::WorkingDir
                            && orch_caps.working_dirs.is_empty()
                        {
                            orch_caps.working_dirs =
                                crate::permissions::OrchestratorCeiling::from_agent(
                                    &orch, &ws_dirs,
                                )
                                .dirs;
                        }
                        apply_grant_to_capabilities(
                            &mut orch_caps,
                            req.kind,
                            effective_target,
                            effective_level,
                        )
                        .map_err(HubError::BadRequest)?;
                        let (orch_profile, orch_mode) = widen_agent_profile_for_operator_grant(
                            &orch,
                            req.kind,
                            effective_level,
                        );
                        self.update_agent(
                            &orch.id,
                            UpdateAgentRequest {
                                tool_profile: (orch_profile != orch.tool_profile)
                                    .then_some(orch_profile),
                                approval_mode: (orch_mode != orch.approval_mode)
                                    .then_some(orch_mode),
                                capabilities: Some(Some(orch_caps)),
                                ..Default::default()
                            },
                        )?;
                    }
                }

                let skip_network_pin = req.kind == HubPermissionRequestKind::Network
                    && worker
                        .capabilities
                        .as_ref()
                        .and_then(|c| c.network.as_ref())
                        .is_none()
                    && worker.tool_profile != HubToolProfile::Readonly
                    && !worker.approval_mode.eq_ignore_ascii_case("plan");
                if !skip_network_pin {
                    let mut worker_caps = worker.capabilities.clone().unwrap_or_default();
                    apply_grant_to_capabilities(
                        &mut worker_caps,
                        req.kind,
                        effective_target,
                        effective_level,
                    )
                    .map_err(HubError::BadRequest)?;
                    let (worker_profile, worker_mode) =
                        widen_agent_profile_for_operator_grant(&worker, req.kind, effective_level);
                    self.update_agent(
                        &worker.id,
                        UpdateAgentRequest {
                            tool_profile: (worker_profile != worker.tool_profile)
                                .then_some(worker_profile),
                            approval_mode: (worker_mode != worker.approval_mode)
                                .then_some(worker_mode),
                            capabilities: Some(Some(worker_caps)),
                            ..Default::default()
                        },
                    )?;
                }
            }

            let updated = hub
                .update_permission_request(
                    request_id,
                    HubPermissionRequestStatus::Approved,
                    req_body.note.as_deref(),
                    Some("operator"),
                )?
                .ok_or_else(|| {
                    HubError::NotFound(format!("permission request {request_id} not found"))
                })?;
            let pending_items = hub
                .list_pending_connector_items_for_workspace_permission(&req.workspace, request_id)
                .unwrap_or_default();
            let _ = hub.resolve_pending_connector_items_for_workspace_permission(
                &req.workspace,
                request_id,
                meerai_store::HubConnectorItemStatus::Resolved,
            );
            self.spawn_connector_resolved_notify(
                req.workspace.clone(),
                pending_items,
                meerai_store::HubConnectorItemStatus::Resolved,
            );

            let woke = self
                .permission_waiters
                .wake(request_id, crate::waiters::RequestWaitDecision::Approved);

            if req_body.resume_worker && !woke {
                let notice = match req.kind {
                    HubPermissionRequestKind::Network => {
                        format!("Network egress whitelisted for '{}'.", req.target)
                    }
                    HubPermissionRequestKind::Binary => {
                        format!(
                            "Standalone binary '{}' installed under .meerai/bin/.",
                            req.target
                        )
                    }
                    _ => format!(
                        "Permission approved: {} '{}' ({}).",
                        req.kind.as_str(),
                        req.target,
                        effective_level
                    ),
                };
                self.deliver_operator_decision_resume(&worker, req.session_id.as_deref(), notice)
                    .await;
            }
            self.emit_sse(HubSseEvent::InboxUpdated);
            self.record_audit(
                AuditEvent::operator(ACTION_PERMISSION_DECIDE)
                    .workspace(worker.workspace.clone())
                    .target(TARGET_AGENT, worker.id.clone())
                    .detail(format!(
                        "{request_id}: {} {} -> {}",
                        req.kind.as_str(),
                        req.target,
                        effective_level
                    )),
            );
            Ok(updated)
        }
    }

    async fn deliver_operator_decision_resume(
        &self,
        agent: &HubAgent,
        session_id: Option<&str>,
        notice_line: String,
    ) {
        if agent.state != HubAgentState::Active {
            return;
        }
        let target_sid = match session_id {
            Some(sid_str)
                if self
                    .store
                    .hub()
                    .session_owner(sid_str)
                    .ok()
                    .flatten()
                    .as_deref()
                    == Some(agent.id.as_str()) =>
            {
                let sid = SessionId::from(sid_str);
                if !self.registry.has_session(&sid) {
                    let Ok(opened) = self
                        .opener
                        .open_hub_session(&sid, &agent.id, DEFAULT_RUN_MAX_TURN_SECS)
                        .await
                    else {
                        return;
                    };
                    self.registry.register_opened(opened);
                } else {
                    self.sync_live_agent(agent, false);
                }
                sid
            }
            _ => match self.ensure_session_for_agent(agent, None).await {
                Ok(sid) => sid,
                Err(_) => return,
            },
        };
        let _ =
            self.supervisor
                .enqueue_or_coalesce_operator_notice(agent, target_sid, &notice_line);
    }

    pub fn worker_templates(&self) -> Vec<WorkerTemplateDto> {
        default_worker_templates()
            .iter()
            .copied()
            .map(|template| template.to_dto())
            .collect()
    }

    pub(crate) fn sync_live_agent(&self, agent: &HubAgent, close_idle: bool) {
        let Ok(threads) = self.store.hub().list_agent_threads(&agent.id) else {
            return;
        };
        let (effective_provider, effective_model) =
            resolve_agent_effective_provider_model(&self.store, agent);
        let (effective_effort, effective_temperature) =
            resolve_agent_effective_sampling(&self.store, agent);
        let parsed_effort = effective_effort.as_deref().and_then(EffortLevel::parse);
        let parsed_temp = effective_temperature.map(Temperature::new);
        let parsed_mode = ApprovalMode::parse(&agent.approval_mode);
        for thread in threads {
            let sid = SessionId::from(thread.session_id.as_str());
            if !self.registry.has_session(&sid) {
                continue;
            }
            if close_idle {
                if self.registry.close_if_idle(&sid) {
                    continue;
                }
                self.supervisor.mark_session_policy_dirty(&sid);
                if agent.capabilities.is_some() {
                    let update = build_live_policy_update(&self.store, agent);
                    let _ = self.registry.update_policy(
                        &sid,
                        update.extra_workspace_roots,
                        update.dir_rules,
                        update.tool_rules,
                        update.capability_allows,
                        update.agent_rules,
                    );
                }
            }
            sync_thread_model(
                self.opener.as_ref(),
                &self.registry,
                &sid,
                effective_provider.as_deref().unwrap_or_default(),
                effective_model.as_deref(),
            );
            if parsed_effort.is_some() || parsed_temp.is_some() {
                let _ = self.registry.set_sampling(&sid, parsed_effort, parsed_temp);
            }
            if let Some(mode) = parsed_mode {
                let _ = self.registry.set_approval_mode(&sid, mode);
            }
        }
    }

    pub fn set_agent_state(&self, id: &str, state: HubAgentState) -> Result<HubAgent, HubError> {
        let hub = self.store.hub();
        let Some(existing) = hub.get_agent(id)? else {
            return Err(HubError::NotFound(format!("agent {id} not found")));
        };
        if existing.state == HubAgentState::Terminated && state != HubAgentState::Terminated {
            return Err(HubError::Conflict(
                "terminated workers cannot be reactivated".to_string(),
            ));
        }
        if state == HubAgentState::Terminated && existing.state != HubAgentState::Terminated {
            return Err(HubError::BadRequest(
                "use terminate_worker to terminate a worker".to_string(),
            ));
        }
        if state == HubAgentState::Active && existing.role == HubAgentRole::Orchestrator {
            let peers = hub.list_agents(Some(&existing.workspace))?;
            if peers.iter().any(|peer| {
                peer.id != existing.id
                    && peer.role == HubAgentRole::Orchestrator
                    && peer.state == HubAgentState::Active
            }) {
                return Err(HubError::Conflict(format!(
                    "workspace {} already has an active orchestrator",
                    existing.workspace
                )));
            }
        }
        let updated = hub
            .set_agent_state(id, state)?
            .ok_or_else(|| HubError::NotFound(format!("agent {id} not found")))?;
        self.emit_sse(HubSseEvent::AgentUpdated {
            agent: Box::new(updated.clone()),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_AGENT_STATE)
                .workspace(updated.workspace.clone())
                .target(TARGET_AGENT, updated.id.clone())
                .detail(format!("{} -> {}", updated.name, state.as_str())),
        );
        if state == HubAgentState::Active {
            self.supervisor().notify_dispatch();
            if updated.role == HubAgentRole::Orchestrator {
                let sup = Arc::clone(self.supervisor());
                let workspace = updated.workspace.clone();
                tokio::spawn(async move {
                    sup.deliver_pending_signals(&workspace, None, 1).await;
                });
            }
        }
        Ok(updated)
    }

    pub async fn delete_thread(&self, session_id: &str) -> Result<(), HubError> {
        let hub = self.store.hub();
        let owner = hub
            .session_owner(session_id)?
            .ok_or_else(|| HubError::NotFound(format!("hub thread {session_id} not found")))?;
        let workspace = hub.get_agent(&owner)?.map(|agent| agent.workspace);
        let sid = SessionId::from(session_id);
        self.supervisor.remove_session_queue(&sid);
        let _ = self.registry.close_and_wait_session(&sid).await;
        hub.delete_thread(session_id)?;
        let _ = self.opener.delete_session(&sid).await;
        if let Some(workspace) = workspace {
            self.emit_sse(HubSseEvent::WorkspaceUpdated { workspace });
        }
        Ok(())
    }

    pub fn dismiss_run(&self, run_id: &str) -> Result<HubRun, HubError> {
        let hub = self.store.hub();
        let Some(run) = hub.get_run(run_id)? else {
            return Err(HubError::NotFound(format!("run {run_id} not found")));
        };
        if !matches!(
            run.state,
            HubRunState::Failed | HubRunState::Cancelled | HubRunState::Interrupted
        ) {
            return Err(HubError::BadRequest(format!(
                "only failed, cancelled, or interrupted runs can be dismissed (got {})",
                run.state.as_str()
            )));
        }
        let updated = hub
            .dismiss_failed_run(run_id)?
            .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
        let workspace = hub
            .get_agent(&updated.agent_id)?
            .map(|agent| agent.workspace);
        self.emit_sse(HubSseEvent::RunUpdated {
            run: updated.clone(),
        });
        if let Some(workspace) = workspace {
            self.emit_sse(HubSseEvent::WorkspaceUpdated { workspace });
        }
        self.record_audit(
            AuditEvent::operator(ACTION_RUN_DISMISS)
                .target(TARGET_RUN, updated.id.clone())
                .detail(updated.state.as_str()),
        );
        Ok(updated)
    }

    pub fn delete_run(&self, run_id: &str) -> Result<(), HubError> {
        let hub = self.store.hub();
        let Some(run) = hub.get_run(run_id)? else {
            return Err(HubError::NotFound(format!("run {run_id} not found")));
        };
        if !matches!(
            run.state,
            HubRunState::Done
                | HubRunState::Failed
                | HubRunState::Cancelled
                | HubRunState::Interrupted
        ) {
            return Err(HubError::BadRequest(
                "cannot clear an active run; stop it first".to_string(),
            ));
        }
        let workspace = hub.get_agent(&run.agent_id)?.map(|agent| agent.workspace);
        hub.delete_finished_run(run_id)?;
        if let Some(workspace) = workspace {
            self.emit_sse(HubSseEvent::WorkspaceUpdated { workspace });
        }
        self.record_audit(
            AuditEvent::operator(ACTION_RUN_DELETE)
                .target(TARGET_RUN, run.id.clone())
                .detail(run.state.as_str()),
        );
        Ok(())
    }

    pub async fn delete_agent(&self, id: &str) -> Result<(), HubError> {
        let hub = self.store.hub();
        let Some(agent) = hub.get_agent(id)? else {
            return Err(HubError::NotFound(format!("agent {id} not found")));
        };
        let threads = hub.list_agent_threads(id)?;
        let triggers = hub.list_triggers(Some(id))?;
        for thread in &threads {
            let sid = SessionId::from(thread.session_id.as_str());
            self.supervisor.remove_session_queue(&sid);
            let _ = self.registry.close_and_wait_session(&sid).await;
        }
        hub.delete_agent(id)?;
        let _ = self.store.hub_signals().delete_for_agent(id);
        let _ = delete_agent_crons_in_config(&self.store, &agent.workspace, &agent.id, &agent.name);
        for thread in &threads {
            let sid = SessionId::from(thread.session_id.as_str());
            let _ = self.opener.delete_session(&sid).await;
        }
        for trigger in triggers {
            if trigger.kind == HubTriggerKind::Webhook {
                let _ = self
                    .secrets
                    .delete_credential(&webhook_vault_key(&trigger.id));
            }
        }
        self.emit_sse(HubSseEvent::AgentDeleted {
            agent_id: id.to_string(),
        });
        if agent.workspace_isolation == HubWorkspaceIsolation::GitWorktree {
            let base = crate::threads::thread_base_dir(self.data_dir.as_deref(), &agent.workspace);
            remove_agent_worktree(&base, Path::new(&agent.workspace), id);
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: agent.workspace.clone(),
        });
        self.emit_sse(HubSseEvent::InboxUpdated);
        self.record_audit(
            AuditEvent::operator(ACTION_AGENT_DELETE)
                .workspace(agent.workspace.clone())
                .target(TARGET_AGENT, agent.id.clone())
                .detail(agent.name.clone()),
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_ephemeral_worker(
        &self,
        workspace: &str,
        worker_type: &str,
        idle_ttl_secs: Option<u64>,
        instructions_extra: Option<String>,
        provider: Option<String>,
        model: Option<String>,
        max_cost_usd: Option<f64>,
        workspace_isolation: Option<HubWorkspaceIsolation>,
    ) -> Result<HubAgent, HubError> {
        spawn_worker_for_type(
            &self.store,
            &self.sse_tx,
            &self.runtime,
            SpawnWorkerRequest {
                workspace: workspace.to_string(),
                worker_type: worker_type.to_string(),
                lifecycle: meerai_store::HubAgentLifecycle::Ephemeral,
                idle_ttl_secs,
                instructions_extra,
                provider,
                model,
                max_cost_usd,
                workspace_isolation,
            },
        )
    }

    pub async fn terminate_worker(
        &self,
        agent_id: &str,
        reason: &str,
    ) -> Result<HubAgent, HubError> {
        self.supervisor.terminate_worker(agent_id, reason).await
    }

    pub fn list_worker_types(
        &self,
        workspace: &str,
    ) -> Result<Vec<crate::dto::WorkerTypeSummaryDto>, HubError> {
        let canonical = resolve_stored_workspace_path(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let specs = crate::templates::list_worker_type_specs(Path::new(&canonical));
        let active_agents = self.store.hub().list_agents(Some(&canonical))?;
        let mut active_counts: HashMap<String, usize> = HashMap::new();
        for agent in active_agents {
            if agent.role == HubAgentRole::Worker
                && let Some(wt) = agent.worker_type
            {
                *active_counts.entry(wt).or_insert(0) += 1;
            }
        }
        let memory_counts = self
            .store
            .memories()
            .count_by_scope(&canonical)
            .unwrap_or_default();
        Ok(specs
            .into_iter()
            .map(|spec| {
                let scope_key = MemoryScope::WorkerType(spec.id.clone()).as_db_key();
                let active_workers = active_counts.get(&spec.id).copied().unwrap_or(0);
                let memory_count = memory_counts.get(&scope_key).copied().unwrap_or(0);
                crate::dto::WorkerTypeSummaryDto {
                    id: spec.id,
                    title: spec.title,
                    summary: spec.summary,
                    tool_profile: spec.tool_profile,
                    approval_mode: spec.approval_mode,
                    workspace_isolation: spec.workspace_isolation,
                    notify_manager: spec.notify_manager,
                    provider: spec.provider,
                    model: spec.model,
                    effort: spec.effort,
                    temperature: spec.temperature,
                    builtin: spec.builtin,
                    active_workers,
                    memory_count,
                    instructions: spec.instructions,
                }
            })
            .collect())
    }

    pub async fn create_thread(
        &self,
        agent_id: &str,
        title: Option<&str>,
    ) -> Result<meerai_store::HubThreadSummary, HubError> {
        let hub = self.store.hub();
        let agent = hub
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {agent_id} not found")))?;
        match agent.state {
            HubAgentState::Terminated => {
                return Err(HubError::Conflict(format!(
                    "agent '{}' is terminated",
                    agent.name
                )));
            }
            HubAgentState::Paused => {
                return Err(HubError::Conflict(format!(
                    "agent '{}' is paused; resume it first",
                    agent.name
                )));
            }
            HubAgentState::Active => {}
        }
        let key = meerai_store::new_hub_thread_key()?;
        let sid = self.ensure_session_for_agent(&agent, Some(&key)).await?;
        let trimmed_title = title.map(str::trim).filter(|s| !s.is_empty());
        if let Some(t) = trimmed_title {
            let _ = hub.set_thread_title_if_empty(sid.as_str(), t);
        }
        let thread = hub
            .list_agent_threads(&agent.id)?
            .into_iter()
            .find(|t| t.session_id == sid.as_str())
            .ok_or_else(|| HubError::Internal(anyhow::anyhow!("created thread {sid} not found")))?;
        self.emit_sse(HubSseEvent::SessionUpdated {
            session_id: sid.to_string(),
        });
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: agent.workspace,
        });
        Ok(thread)
    }

    pub fn ensure_workspace_orchestrator(&self, workspace: &str) -> Result<HubAgent, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        let registered = hub.get_workspace_by_path(&canonical)?.is_some()
            || hub.list_workspaces()?.iter().any(|w| w == &canonical);
        if !registered {
            return Err(HubError::NotFound(format!(
                "workspace '{canonical}' is not registered"
            )));
        }
        if let Some(active) = hub.active_orchestrator_for_workspace(&canonical)? {
            return Ok(active);
        }
        if let Some(paused) = hub
            .list_agents(Some(&canonical))?
            .into_iter()
            .find(|a| a.role == HubAgentRole::Orchestrator && a.state == HubAgentState::Paused)
        {
            return self.set_agent_state(&paused.id, HubAgentState::Active);
        }
        let ws_record = hub.get_workspace_by_path(&canonical)?;
        let provider = ws_record
            .as_ref()
            .and_then(|w| w.orchestrator_provider.clone());
        let model = ws_record
            .as_ref()
            .and_then(|w| w.orchestrator_model.clone());
        let effort = ws_record.as_ref().and_then(|w| w.default_effort.clone());
        let temperature = ws_record.as_ref().and_then(|w| w.default_temperature);
        let base_name = default_orchestrator_name(Path::new(&canonical));
        let name = self.unique_agent_name(&base_name)?;
        let agent = hub.create_agent(&NewHubAgent {
            name,
            workspace: canonical.clone(),
            role: HubAgentRole::Orchestrator,
            worker_type: None,
            lifecycle: HubAgentLifecycle::Orchestrator,
            state: HubAgentState::Active,
            idle_ttl_secs: None,
            managed_by: None,
            agent_definition: None,
            instructions: None,
            provider,
            model,
            approval_mode: "auto".to_string(),
            tool_profile: HubToolProfile::Full,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Always,
            run_deadline_secs: DEFAULT_DEADLINE_SECS,
            max_cost_usd: None,
            cost_window: HubCostWindow::Lifetime,
            max_concurrency: None,
            effort,
            temperature,
        })?;
        self.emit_sse(HubSseEvent::AgentUpdated {
            agent: Box::new(agent.clone()),
        });
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical,
        });
        Ok(agent)
    }

    fn require_registered_workspace(&self, workspace: &str) -> Result<String, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        let registered = hub.get_workspace_by_path(&canonical)?.is_some()
            || hub.list_workspaces()?.iter().any(|w| w == &canonical);
        if !registered {
            return Err(HubError::NotFound(format!(
                "workspace '{canonical}' is not registered"
            )));
        }
        Ok(canonical)
    }

    fn active_workspace_workers(&self, canonical: &str) -> Result<Vec<String>, HubError> {
        let runs = self.store.hub().list_runs_by_states(&[
            HubRunState::Running,
            HubRunState::Queued,
            HubRunState::Parked,
        ])?;
        let workspace_agents: std::collections::HashSet<String> = self
            .store
            .hub()
            .list_agents(Some(canonical))?
            .into_iter()
            .map(|a| a.id)
            .collect();
        Ok(runs
            .into_iter()
            .filter(|r| workspace_agents.contains(&r.agent_id))
            .map(|r| format!("{} ({}: {})", r.agent_id, r.id, r.state.as_str()))
            .collect())
    }

    fn active_agent_runs(&self, agent_id: &str) -> Result<Vec<String>, HubError> {
        let runs = self.store.hub().list_runs_by_states(&[
            HubRunState::Running,
            HubRunState::Queued,
            HubRunState::Parked,
        ])?;
        Ok(runs
            .into_iter()
            .filter(|r| r.agent_id == agent_id)
            .map(|r| format!("{} ({})", r.id, r.state.as_str()))
            .collect())
    }

    pub fn list_workspace_checkpoints(
        &self,
        workspace: &str,
        limit: usize,
    ) -> Result<Vec<crate::checkpoints::CheckpointSummary>, HubError> {
        let canonical = self.require_registered_workspace(workspace)?;
        crate::checkpoints::list_checkpoints(Path::new(&canonical), self.data_dir(), limit)
    }

    pub fn create_workspace_checkpoint(
        &self,
        workspace: &str,
        label: String,
        reason: Option<String>,
        snapshot_id: Option<String>,
        tags: Vec<String>,
    ) -> Result<crate::checkpoints::CheckpointSummary, HubError> {
        let canonical = self.require_registered_workspace(workspace)?;
        crate::checkpoints::create_checkpoint(
            Path::new(&canonical),
            self.data_dir(),
            crate::checkpoints::CheckpointCreateRequest {
                label,
                created_by: "operator".to_string(),
                reason,
                snapshot_id,
                tags,
            },
        )
    }

    pub fn diff_workspace_checkpoint(
        &self,
        workspace: &str,
        from_ref: &str,
        to_ref: Option<&str>,
        include_patch: bool,
    ) -> Result<crate::checkpoints::CheckpointDiff, HubError> {
        let canonical = self.require_registered_workspace(workspace)?;
        crate::checkpoints::diff_checkpoint(
            Path::new(&canonical),
            self.data_dir(),
            from_ref,
            to_ref,
            include_patch,
        )
    }

    pub fn restore_workspace_checkpoint(
        &self,
        workspace: &str,
        checkpoint_id: &str,
        paths: Option<Vec<String>>,
        reason: Option<String>,
        force: bool,
    ) -> Result<crate::checkpoints::CheckpointRestoreReport, HubError> {
        let canonical = self.require_registered_workspace(workspace)?;
        if !force {
            let active = self.active_workspace_workers(&canonical)?;
            if !active.is_empty() {
                return Err(HubError::Conflict(format!(
                    "cannot restore checkpoint while runs are active: {}. Stop them first or force restore.",
                    active.join(", ")
                )));
            }
        }
        crate::checkpoints::restore_checkpoint(
            Path::new(&canonical),
            self.data_dir(),
            checkpoint_id,
            paths.as_deref(),
            "operator",
            reason.as_deref(),
        )
    }

    pub fn list_workspace_worktrees(
        &self,
        workspace: &str,
    ) -> Result<Vec<(HubAgent, crate::worktree::WorktreeStatus)>, HubError> {
        let canonical = self.require_registered_workspace(workspace)?;
        let Some(data_dir) = self.data_dir() else {
            return Ok(Vec::new());
        };
        let agents = self.store.hub().list_agents(Some(&canonical))?;
        let mut out = Vec::new();
        for agent in agents {
            if agent.workspace_isolation != HubWorkspaceIsolation::GitWorktree {
                continue;
            }
            let status = crate::worktree::inspect_worktree(data_dir, &agent.id);
            out.push((agent, status));
        }
        Ok(out)
    }

    pub fn diff_agent_worktree(
        &self,
        agent_id: &str,
        include_patch: bool,
    ) -> Result<crate::worktree::WorktreeDiff, HubError> {
        let agent = self
            .store
            .hub()
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent '{agent_id}' not found")))?;
        if agent.workspace_isolation != HubWorkspaceIsolation::GitWorktree {
            return Err(HubError::BadRequest(format!(
                "agent '{agent_id}' does not use git_worktree isolation"
            )));
        }
        let data_dir = self
            .data_dir()
            .ok_or_else(|| HubError::Conflict("hub data_dir is not configured".to_string()))?;
        crate::worktree::diff_worktree(data_dir, &agent.id, include_patch)
    }

    pub fn apply_agent_worktree(
        &self,
        agent_id: &str,
        remove_after: bool,
    ) -> Result<crate::worktree::WorktreeApplyReport, HubError> {
        let agent = self
            .store
            .hub()
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent '{agent_id}' not found")))?;
        if agent.workspace_isolation != HubWorkspaceIsolation::GitWorktree {
            return Err(HubError::BadRequest(format!(
                "agent '{agent_id}' does not use git_worktree isolation"
            )));
        }
        let active = self.active_agent_runs(&agent.id)?;
        if !active.is_empty() {
            return Err(HubError::Conflict(format!(
                "cannot apply worktree while agent '{agent_id}' has active runs: {}",
                active.join(", ")
            )));
        }
        let data_dir = self
            .data_dir()
            .ok_or_else(|| HubError::Conflict("hub data_dir is not configured".to_string()))?;
        let report = crate::worktree::apply_worktree_to_workspace(
            data_dir,
            Path::new(&agent.workspace),
            &agent.id,
            "operator",
            remove_after,
        )?;
        if !report.changed_paths.is_empty()
            && let Some(commit) = crate::commit::auto_commit_hub_paths(
                &self.store,
                &agent.workspace,
                &agent.name,
                "apply worktree changes",
                &report.changed_paths,
            )
        {
            self.record_audit(
                AuditEvent::operator(crate::audit::ACTION_WORKSPACE_GIT_COMMIT)
                    .workspace(agent.workspace.clone())
                    .target(crate::audit::TARGET_AGENT, agent.id.clone())
                    .detail(format!(
                        "committed {} file(s) ({})",
                        commit.files_committed, commit.short_oid
                    )),
            );
            self.emit_sse(HubSseEvent::WorkspaceUpdated {
                workspace: agent.workspace.clone(),
            });
        }
        Ok(report)
    }

    pub fn discard_agent_worktree(&self, agent_id: &str) -> Result<(), HubError> {
        let agent = self
            .store
            .hub()
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent '{agent_id}' not found")))?;
        let active = self.active_agent_runs(&agent.id)?;
        if !active.is_empty() {
            return Err(HubError::Conflict(format!(
                "cannot discard worktree while agent '{agent_id}' has active runs: {}",
                active.join(", ")
            )));
        }
        let data_dir = self
            .data_dir()
            .ok_or_else(|| HubError::Conflict("hub data_dir is not configured".to_string()))?;
        crate::worktree::remove_agent_worktree(data_dir, Path::new(&agent.workspace), &agent.id);
        Ok(())
    }

    pub fn list_workspace_git_changes(
        &self,
        workspace: &str,
    ) -> Result<meerai_host::WorkspaceGitChangesReport, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        Ok(meerai_host::list_workspace_git_changes(Path::new(
            &canonical,
        )))
    }

    pub fn diff_workspace_git_file(
        &self,
        workspace: &str,
        rel_path: &str,
        status: Option<&str>,
    ) -> Result<meerai_host::FileDiffView, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        meerai_host::diff_workspace_git_file(Path::new(&canonical), rel_path, status)
            .map_err(Into::into)
    }

    pub fn stage_workspace_git_file(
        &self,
        workspace: &str,
        rel_path: &str,
        staged: bool,
    ) -> Result<(), HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let _ = meerai_host::stage_workspace_git_file(Path::new(&canonical), rel_path, staged)?;
        Ok(())
    }

    pub fn commit_workspace_git_changes(
        &self,
        workspace: &str,
        message: &str,
        paths: Option<&[String]>,
    ) -> Result<Option<meerai_host::WorkspaceGitCommitReport>, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let report =
            meerai_host::commit_workspace_changes(Path::new(&canonical), message, paths, None)?;
        if let Some(ref committed) = report {
            self.record_audit(
                AuditEvent::operator(crate::audit::ACTION_WORKSPACE_GIT_COMMIT)
                    .workspace(canonical.clone())
                    .target(crate::audit::TARGET_WORKSPACE, canonical.clone())
                    .detail(format!(
                        "committed {} file(s) ({})",
                        committed.files_committed, committed.short_oid
                    )),
            );
            self.emit_sse(HubSseEvent::WorkspaceUpdated {
                workspace: canonical,
            });
        }
        Ok(report)
    }

    fn hub_instructions_rel_path(agent_id: Option<&str>) -> Result<String, HubError> {
        match agent_id.map(str::trim).filter(|s| !s.is_empty()) {
            None => Ok(".meerai/hub/instructions.md".to_string()),
            Some(id) => {
                if !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    return Err(HubError::BadRequest(
                        "agent_id must contain only alphanumeric, '-', or '_'".to_string(),
                    ));
                }
                Ok(format!(".meerai/hub/agents/{id}.md"))
            }
        }
    }

    pub fn propose_workspace_instructions_update(
        &self,
        workspace: &str,
        agent_id: Option<&str>,
        prompt: &str,
        generated_content: Option<String>,
    ) -> Result<meerai_host::WorkspaceDocProposal, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let rel_path = Self::hub_instructions_rel_path(agent_id)?;
        let full = Path::new(&canonical).join(&rel_path);
        let current = if full.is_file() {
            std::fs::read_to_string(&full).map_err(|err| HubError::Internal(err.into()))?
        } else {
            String::new()
        };
        meerai_host::propose_document_update(
            &rel_path,
            &current,
            prompt,
            "Instructions Update",
            generated_content,
        )
        .map_err(Into::into)
    }

    pub fn apply_workspace_instructions_update(
        &self,
        workspace: &str,
        agent_id: Option<&str>,
        content: &str,
        base_sha256: Option<&str>,
    ) -> Result<meerai_host::WorkspaceDocApplyReport, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let rel_path = Self::hub_instructions_rel_path(agent_id)?;
        let label = match agent_id.filter(|s| !s.trim().is_empty()) {
            Some(id) => format!("Pre-instructions ({id})"),
            None => "Pre-instructions (workspace)".to_string(),
        };
        meerai_host::apply_document_update_with_checkpoint(
            Path::new(&canonical),
            self.data_dir(),
            &rel_path,
            content,
            base_sha256,
            label,
            "operator",
            vec!["instructions".to_string()],
        )
        .map_err(Into::into)
    }

    pub fn save_worker_type_prompt(
        &self,
        req: crate::dto::SaveWorkerTypePromptRequest,
    ) -> Result<Vec<crate::dto::WorkerTypeSummaryDto>, HubError> {
        let canonical = canonicalize_workspace(Path::new(&req.workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        let registered = hub.get_workspace_by_path(&canonical)?.is_some()
            || hub.list_workspaces()?.iter().any(|w| w == &canonical);
        if !registered {
            return Err(HubError::NotFound(format!(
                "workspace '{canonical}' is not registered"
            )));
        }
        let ws_path = Path::new(&canonical);
        let raw_type = req.worker_type.trim().to_ascii_lowercase();
        let (target_rel, is_custom) = if raw_type == "orchestrator" {
            (
                PathBuf::from(crate::templates::ORCHESTRATOR_PROMPT_FILE),
                false,
            )
        } else {
            let id = crate::templates::normalize_worker_type(&raw_type).ok_or_else(|| {
                HubError::BadRequest(format!("invalid worker_type '{}'", req.worker_type))
            })?;
            if crate::templates::find_worker_template(&id).is_some() {
                (
                    PathBuf::from(crate::templates::WORKER_PROMPTS_DIR).join(format!("{id}.md")),
                    false,
                )
            } else {
                (
                    PathBuf::from(crate::templates::CUSTOM_AGENTS_DIR).join(format!("{id}.md")),
                    true,
                )
            }
        };
        let target = ws_path.join(&target_rel);
        for ancestor in target.ancestors() {
            if ancestor == ws_path {
                break;
            }
            if let Ok(meta) = std::fs::symlink_metadata(ancestor)
                && meta.file_type().is_symlink()
            {
                return Err(HubError::BadRequest(
                    "prompt path must not traverse symlinks".to_string(),
                ));
            }
        }
        if let Some(parent) = target.parent()
            && parent.exists()
        {
            let canon_parent = parent
                .canonicalize()
                .map_err(|err| HubError::BadRequest(err.to_string()))?;
            if !canon_parent.starts_with(ws_path) {
                return Err(HubError::BadRequest(
                    "prompt path escapes workspace".to_string(),
                ));
            }
        }
        if req.update_instructions != Some(false) {
            let trimmed = req
                .instructions
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match trimmed {
                Some(content) => {
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|err| HubError::Internal(err.into()))?;
                        let canon_parent = parent
                            .canonicalize()
                            .map_err(|err| HubError::BadRequest(err.to_string()))?;
                        if !canon_parent.starts_with(ws_path) {
                            return Err(HubError::BadRequest(
                                "prompt path escapes workspace".to_string(),
                            ));
                        }
                    }
                    std::fs::write(&target, format!("{content}\n"))
                        .map_err(|err| HubError::Internal(err.into()))?;
                }
                None => {
                    if is_custom {
                        return Err(HubError::BadRequest(
                            "custom worker instructions must not be empty".to_string(),
                        ));
                    }
                    if target.exists() {
                        std::fs::remove_file(&target)
                            .map_err(|err| HubError::Internal(err.into()))?;
                    }
                }
            }
        }
        if raw_type != "orchestrator" && (req.reset_config || req.update_config) {
            let role_id = crate::templates::normalize_worker_type(&raw_type).ok_or_else(|| {
                HubError::BadRequest(format!("invalid worker_type '{}'", req.worker_type))
            })?;
            let mut cfg = crate::workspace_config::load_workspace_config(ws_path)
                .map_err(|err| HubError::BadRequest(err.to_string()))?
                .unwrap_or_default();
            if req.reset_config {
                cfg.worker_types.remove(&role_id);
            } else {
                let effort = normalize_effort(req.effort.as_deref())?;
                let temperature = normalize_temperature(req.temperature)?;
                let approval_mode = match req
                    .approval_mode
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(raw) => {
                        let lower = raw.to_ascii_lowercase();
                        if !matches!(lower.as_str(), "ask" | "auto" | "plan") {
                            return Err(HubError::BadRequest(format!(
                                "invalid approval_mode '{raw}': expected ask, auto, or plan"
                            )));
                        }
                        Some(lower)
                    }
                    None => None,
                };
                let provider = req
                    .provider
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                let model = req
                    .model
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                let ov = crate::workspace_config::WorkerTypeOverrideConfig {
                    provider,
                    model,
                    effort,
                    temperature,
                    tool_profile: req.tool_profile,
                    approval_mode,
                    workspace_isolation: req.workspace_isolation,
                    notify_manager: req.notify_manager,
                };
                if ov.is_empty() {
                    cfg.worker_types.remove(&role_id);
                } else {
                    cfg.worker_types.insert(role_id, ov);
                }
            }
            crate::workspace_config::save_workspace_config(ws_path, &cfg)
                .map_err(HubError::Internal)?;
        }
        if raw_type == "orchestrator"
            && let Ok(Some(orch)) = self
                .store
                .hub()
                .active_orchestrator_for_workspace(&canonical)
        {
            self.sync_live_agent(&orch, true);
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.list_worker_types(&canonical)
    }

    pub fn create_trigger(
        &self,
        req: CreateTriggerRequest,
    ) -> Result<TriggerCreatedResponse, HubError> {
        let hub = self.store.hub();
        let target_worker_type = req
            .target_worker_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let (workspace, agent_opt) = if !req.agent_id.trim().is_empty() {
            let Some(agent) = hub.get_agent(&req.agent_id)? else {
                return Err(HubError::NotFound(format!(
                    "agent {} not found",
                    req.agent_id
                )));
            };
            (agent.workspace.clone(), Some(agent))
        } else {
            let Some(ws_raw) = req
                .workspace
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return Err(HubError::BadRequest(
                    "trigger requires agent_id or workspace + target_worker_type".to_string(),
                ));
            };
            let canonical = resolve_stored_workspace_path(Path::new(ws_raw))
                .map_err(|err| HubError::BadRequest(err.to_string()))?;
            if target_worker_type.is_none() {
                return Err(HubError::BadRequest(
                    "trigger without agent_id requires target_worker_type".to_string(),
                ));
            }
            (canonical, None)
        };
        if let Some(wt) = target_worker_type.as_deref()
            && !wt.eq_ignore_ascii_case("orchestrator")
            && crate::templates::resolve_worker_type_spec(Path::new(&workspace), wt).is_none()
        {
            return Err(HubError::BadRequest(format!("unknown worker_type '{wt}'")));
        }
        let spec_str = req.spec.trim().to_string();
        let prompt = req.prompt.trim().to_string();
        if req.kind == HubTriggerKind::Schedule && prompt.is_empty() {
            return Err(HubError::BadRequest(
                "schedule trigger prompt cannot be empty".to_string(),
            ));
        }
        let timezone = req
            .timezone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        if let Some(tz) = timezone.as_deref() {
            parse_timezone(tz).map_err(HubError::BadRequest)?;
        }
        if req.kind == HubTriggerKind::Schedule {
            let parsed = ScheduleSpec::parse(&spec_str).map_err(HubError::BadRequest)?;
            let next_fire_ms = parsed
                .next_after_in_tz(now_millis(), timezone.as_deref())
                .ok_or_else(|| {
                    HubError::BadRequest("schedule trigger has no upcoming fire time".to_string())
                })?;
            let cron_id = meerai_store::new_hub_thread_key()?;
            let trigger = upsert_cron_trigger_in_config(
                &self.store,
                &workspace,
                WorkspaceCronConfig {
                    id: cron_id,
                    agent: agent_opt.map(|a| a.name).unwrap_or_default(),
                    worker_type: target_worker_type,
                    spec: spec_str,
                    timezone,
                    prompt,
                    enabled: req.enabled,
                },
                Some(next_fire_ms),
            )?;
            self.emit_sse(HubSseEvent::TriggerUpdated {
                trigger: trigger.clone(),
            });
            self.record_audit(
                AuditEvent::operator(ACTION_TRIGGER_CREATE)
                    .workspace(workspace)
                    .target(TARGET_TRIGGER, trigger.id.clone())
                    .detail(format!("{} {}", trigger.kind.as_str(), trigger.spec)),
            );
            return Ok(TriggerCreatedResponse {
                trigger,
                webhook_token: None,
                webhook_url: None,
            });
        }

        let auth_mode = req.auth_mode.unwrap_or(HubWebhookAuthMode::Bearer);
        let trigger = hub.create_trigger(&NewHubTrigger {
            agent_id: req.agent_id,
            workspace: Some(workspace),
            target_worker_type,
            kind: HubTriggerKind::Webhook,
            spec: spec_str,
            auth_mode,
            prompt,
            enabled: req.enabled,
            next_fire_ms: None,
            timezone,
        })?;

        let token = match generate_webhook_token() {
            Ok(token) => token,
            Err(err) => {
                let _ = hub.delete_trigger(&trigger.id);
                return Err(err);
            }
        };
        if let Err(err) = self.secrets.write_credential(
            &webhook_vault_key(&trigger.id),
            &Credential::Webhook(token.clone()),
        ) {
            let _ = hub.delete_trigger(&trigger.id);
            return Err(HubError::Internal(err));
        }
        let url = format!("/api/hub/hooks/{}", trigger.id);

        self.emit_sse(HubSseEvent::TriggerUpdated {
            trigger: trigger.clone(),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_TRIGGER_CREATE)
                .target(TARGET_TRIGGER, trigger.id.clone())
                .detail(format!("{} {}", trigger.kind.as_str(), trigger.spec)),
        );
        Ok(TriggerCreatedResponse {
            trigger,
            webhook_token: Some(token),
            webhook_url: Some(url),
        })
    }

    pub fn rotate_webhook_token(&self, id: &str) -> Result<WebhookTokenResponse, HubError> {
        let trigger = self
            .store
            .hub()
            .get_trigger(id)?
            .ok_or_else(|| HubError::NotFound(format!("trigger {id} not found")))?;
        if trigger.kind != HubTriggerKind::Webhook {
            return Err(HubError::BadRequest(format!(
                "trigger {id} is not a webhook trigger"
            )));
        }
        let token = generate_webhook_token()?;
        self.secrets
            .write_credential(&webhook_vault_key(id), &Credential::Webhook(token.clone()))
            .map_err(HubError::Internal)?;
        self.emit_sse(HubSseEvent::TriggerUpdated {
            trigger: trigger.clone(),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_TRIGGER_TOKEN)
                .target(TARGET_TRIGGER, trigger.id.clone())
                .detail("rotated"),
        );
        Ok(WebhookTokenResponse {
            trigger_id: trigger.id.clone(),
            auth_mode: trigger.auth_mode,
            webhook_token: token,
            webhook_url: format!("/api/hub/hooks/{}", trigger.id),
        })
    }

    pub fn revoke_webhook_token(&self, id: &str) -> Result<(), HubError> {
        let trigger = self
            .store
            .hub()
            .get_trigger(id)?
            .ok_or_else(|| HubError::NotFound(format!("trigger {id} not found")))?;
        if trigger.kind != HubTriggerKind::Webhook {
            return Err(HubError::BadRequest(format!(
                "trigger {id} is not a webhook trigger"
            )));
        }
        self.secrets
            .delete_credential(&webhook_vault_key(id))
            .map_err(HubError::Internal)?;
        self.record_audit(
            AuditEvent::operator(ACTION_TRIGGER_TOKEN)
                .target(TARGET_TRIGGER, trigger.id.clone())
                .detail("revoked"),
        );
        self.emit_sse(HubSseEvent::TriggerUpdated { trigger });
        Ok(())
    }

    pub fn get_trigger_any(&self, id: &str) -> Result<Option<HubTrigger>, HubError> {
        if let Some(found) = self.store.hub().get_trigger(id)? {
            return Ok(Some(found));
        }
        Ok(find_cron_trigger(&self.store, id)?.map(|(_, trig)| trig))
    }

    pub fn list_triggers(
        &self,
        workspace: Option<&str>,
        agent_id: Option<&str>,
    ) -> Result<Vec<HubTrigger>, HubError> {
        let hub = self.store.hub();
        let mut triggers = match (workspace, agent_id) {
            (_, Some(aid)) => hub.list_triggers(Some(aid))?,
            (Some(ws), None) => hub.list_triggers_for_workspace(ws)?,
            (None, None) => hub.list_triggers(None)?,
        };
        let crons = match (workspace, agent_id) {
            (_, Some(aid)) => {
                if let Some(agent) = hub.get_agent(aid)? {
                    list_workspace_cron_triggers(&self.store, &agent.workspace)?
                        .into_iter()
                        .filter(|t| t.agent_id == aid)
                        .collect()
                } else {
                    Vec::new()
                }
            }
            (Some(ws), None) => list_workspace_cron_triggers(&self.store, ws)?,
            (None, None) => {
                let mut all = Vec::new();
                for ws in hub.list_workspaces()? {
                    all.extend(list_workspace_cron_triggers(&self.store, &ws)?);
                }
                all
            }
        };
        triggers.extend(crons);
        Ok(triggers)
    }

    pub fn set_trigger_enabled(&self, id: &str, enabled: bool) -> Result<HubTrigger, HubError> {
        let hub = self.store.hub();
        if let Some(existing) = hub.get_trigger(id)? {
            let now = now_millis();
            let next_fire_ms = if enabled && existing.kind == HubTriggerKind::Schedule {
                let needs_advance = existing.next_fire_ms.is_none_or(|ts| ts <= now);
                if needs_advance {
                    let parsed =
                        ScheduleSpec::parse(&existing.spec).map_err(HubError::BadRequest)?;
                    Some(
                        parsed
                            .next_after_in_tz(now, existing.timezone.as_deref())
                            .ok_or_else(|| {
                                HubError::BadRequest(
                                    "schedule trigger has no upcoming fire time".to_string(),
                                )
                            })?,
                    )
                } else {
                    None
                }
            } else {
                None
            };
            let updated = hub
                .set_trigger_enabled(id, enabled, next_fire_ms)?
                .ok_or_else(|| HubError::NotFound(format!("trigger {id} not found")))?;
            self.emit_sse(HubSseEvent::TriggerUpdated {
                trigger: updated.clone(),
            });
            return Ok(updated);
        }

        let Some((ws, existing)) = find_cron_trigger(&self.store, id)? else {
            return Err(HubError::NotFound(format!("trigger {id} not found")));
        };
        let now = now_millis();
        let next_fire_ms = if enabled && existing.next_fire_ms.is_none_or(|ts| ts <= now) {
            let parsed = ScheduleSpec::parse(&existing.spec).map_err(HubError::BadRequest)?;
            Some(
                parsed
                    .next_after_in_tz(now, existing.timezone.as_deref())
                    .ok_or_else(|| {
                        HubError::BadRequest(
                            "schedule trigger has no upcoming fire time".to_string(),
                        )
                    })?,
            )
        } else {
            None
        };
        let updated = set_cron_enabled_in_config(&self.store, &ws, id, enabled, next_fire_ms)?
            .ok_or_else(|| HubError::NotFound(format!("trigger {id} not found")))?;
        self.emit_sse(HubSseEvent::TriggerUpdated {
            trigger: updated.clone(),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_TRIGGER_UPDATE)
                .target(TARGET_TRIGGER, updated.id.clone())
                .detail(format!("{} {}", updated.kind.as_str(), updated.spec)),
        );
        Ok(updated)
    }

    pub fn delete_trigger(&self, id: &str) -> Result<(), HubError> {
        if self.store.hub().delete_trigger(id)? {
            let _ = self.secrets.delete_credential(&webhook_vault_key(id));
            self.emit_sse(HubSseEvent::TriggerDeleted {
                trigger_id: id.to_string(),
            });
            self.record_audit(
                AuditEvent::operator(ACTION_TRIGGER_DELETE).target(TARGET_TRIGGER, id.to_string()),
            );
            return Ok(());
        }
        if delete_cron_trigger_across_workspaces(&self.store, id)? {
            self.emit_sse(HubSseEvent::TriggerDeleted {
                trigger_id: id.to_string(),
            });
            self.record_audit(
                AuditEvent::operator(ACTION_TRIGGER_DELETE).target(TARGET_TRIGGER, id.to_string()),
            );
            return Ok(());
        }
        Err(HubError::NotFound(format!("trigger {id} not found")))
    }

    pub fn update_trigger(
        &self,
        id: &str,
        req: UpdateTriggerRequest,
    ) -> Result<HubTrigger, HubError> {
        let hub = self.store.hub();
        if let Some(existing) = hub.get_trigger(id)? {
            let existing_ws = if !existing.agent_id.trim().is_empty() {
                hub.get_agent(&existing.agent_id)?.map(|a| a.workspace)
            } else {
                None
            }
            .or_else(|| existing.workspace.clone())
            .ok_or_else(|| {
                HubError::NotFound(format!("trigger {id} has no owning workspace or agent"))
            })?;
            let (next_agent_id, next_target_wt) = match &req.target_worker_type {
                Some(Some(wt)) => {
                    let trimmed = wt.trim();
                    if trimmed.is_empty() {
                        (existing.agent_id.clone(), None)
                    } else {
                        (String::new(), Some(trimmed.to_string()))
                    }
                }
                Some(None) => {
                    let aid = req
                        .agent_id
                        .clone()
                        .unwrap_or_else(|| existing.agent_id.clone());
                    (aid, None)
                }
                None => {
                    let aid = if let Some(ref next_aid) = req.agent_id {
                        let candidate = hub.get_agent(next_aid)?.ok_or_else(|| {
                            HubError::NotFound(format!("agent {next_aid} not found"))
                        })?;
                        if candidate.workspace != existing_ws {
                            return Err(HubError::Forbidden(
                                "cannot re-target trigger to an agent in another workspace"
                                    .to_string(),
                            ));
                        }
                        candidate.id
                    } else {
                        existing.agent_id.clone()
                    };
                    (aid, existing.target_worker_type.clone())
                }
            };
            if !next_agent_id.trim().is_empty() {
                let candidate = hub.get_agent(&next_agent_id)?.ok_or_else(|| {
                    HubError::NotFound(format!("agent {next_agent_id} not found"))
                })?;
                if candidate.workspace != existing_ws {
                    return Err(HubError::Forbidden(
                        "cannot re-target trigger to an agent in another workspace".to_string(),
                    ));
                }
            }

            let next_prompt = req
                .prompt
                .as_deref()
                .map(str::trim)
                .unwrap_or(existing.prompt.as_str())
                .to_string();
            let next_tz = match &req.timezone {
                Some(opt) => opt
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned),
                None => existing.timezone.clone(),
            };
            if let Some(tz) = next_tz.as_deref() {
                parse_timezone(tz).map_err(HubError::BadRequest)?;
            }

            let (next_spec, next_fire_patch) = if existing.kind == HubTriggerKind::Schedule {
                if next_prompt.is_empty() {
                    return Err(HubError::BadRequest(
                        "schedule trigger prompt cannot be empty".to_string(),
                    ));
                }
                let spec_str = req
                    .spec
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(existing.spec.as_str())
                    .to_string();
                let parsed = ScheduleSpec::parse(&spec_str).map_err(HubError::BadRequest)?;
                let computed = parsed
                    .next_after_in_tz(now_millis(), next_tz.as_deref())
                    .ok_or_else(|| {
                        HubError::BadRequest(
                            "schedule trigger has no upcoming fire time".to_string(),
                        )
                    })?;
                (Some(spec_str), Some(Some(computed)))
            } else {
                (None, None)
            };

            let updated = hub
                .update_trigger(
                    id,
                    &HubTriggerPatch {
                        agent_id: Some(next_agent_id),
                        target_worker_type: Some(next_target_wt),
                        spec: next_spec,
                        timezone: Some(next_tz),
                        prompt: Some(next_prompt),
                        next_fire_ms: next_fire_patch,
                    },
                )?
                .ok_or_else(|| HubError::NotFound(format!("trigger {id} not found")))?;
            self.emit_sse(HubSseEvent::TriggerUpdated {
                trigger: updated.clone(),
            });
            return Ok(updated);
        }

        let Some((ws, existing)) = find_cron_trigger(&self.store, id)? else {
            return Err(HubError::NotFound(format!("trigger {id} not found")));
        };
        let next_worker_type = match &req.target_worker_type {
            Some(Some(wt)) => {
                let trimmed = wt.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            }
            Some(None) => None,
            None => existing.target_worker_type.clone(),
        };
        let target_agent_name = if let Some(ref next_aid) = req.agent_id {
            let candidate = hub
                .get_agent(next_aid)?
                .ok_or_else(|| HubError::NotFound(format!("agent {next_aid} not found")))?;
            if candidate.workspace != ws {
                return Err(HubError::Forbidden(
                    "cannot re-target trigger to an agent in another workspace".to_string(),
                ));
            }
            candidate.name
        } else if !existing.agent_id.trim().is_empty() {
            hub.get_agent(&existing.agent_id)?
                .map(|a| a.name)
                .unwrap_or_else(|| existing.agent_id.clone())
        } else {
            next_worker_type.clone().unwrap_or_default()
        };
        let next_prompt = req
            .prompt
            .as_deref()
            .map(str::trim)
            .unwrap_or(existing.prompt.as_str())
            .to_string();
        if next_prompt.is_empty() {
            return Err(HubError::BadRequest(
                "schedule trigger prompt cannot be empty".to_string(),
            ));
        }
        let next_tz = match &req.timezone {
            Some(opt) => opt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
            None => existing.timezone.clone(),
        };
        if let Some(tz) = next_tz.as_deref() {
            parse_timezone(tz).map_err(HubError::BadRequest)?;
        }
        let spec_str = req
            .spec
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(existing.spec.as_str())
            .to_string();
        let parsed = ScheduleSpec::parse(&spec_str).map_err(HubError::BadRequest)?;
        let next_fire_ms = parsed
            .next_after_in_tz(now_millis(), next_tz.as_deref())
            .ok_or_else(|| {
                HubError::BadRequest("schedule trigger has no upcoming fire time".to_string())
            })?;
        let updated = upsert_cron_trigger_in_config(
            &self.store,
            &ws,
            WorkspaceCronConfig {
                id: existing.id,
                agent: target_agent_name,
                worker_type: next_worker_type,
                spec: spec_str,
                timezone: next_tz,
                prompt: next_prompt,
                enabled: existing.enabled,
            },
            Some(next_fire_ms),
        )?;
        self.emit_sse(HubSseEvent::TriggerUpdated {
            trigger: updated.clone(),
        });
        Ok(updated)
    }

    pub(crate) fn resolve_registered_workspace_path(
        &self,
        workspace: &str,
    ) -> Result<String, HubError> {
        let resolved = resolve_stored_workspace_path(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        if self.store.hub().get_workspace_by_path(&resolved)?.is_none() {
            return Err(HubError::NotFound(format!(
                "workspace '{resolved}' is not registered"
            )));
        }
        Ok(resolved)
    }

    pub fn preview_workspace_blueprint(
        &self,
        workspace: &str,
    ) -> Result<WorkspaceBlueprintResponse, HubError> {
        let resolved = self.resolve_registered_workspace_path(workspace)?;
        preview_workspace_blueprint(&self.store, Path::new(&resolved))
    }

    pub fn export_workspace_blueprint(
        &self,
        workspace: &str,
        base_sha256: Option<&str>,
    ) -> Result<ExportBlueprintOutcome, HubError> {
        let resolved = self.resolve_registered_workspace_path(workspace)?;
        export_workspace_blueprint(&self.store, Path::new(&resolved), base_sha256)
    }

    pub async fn ingest_webhook(
        &self,
        trigger_id: &str,
        authorization: Option<&str>,
        signature: Option<&str>,
        raw_body: &[u8],
    ) -> Result<(HubRun, String), HubError> {
        let hub = self.store.hub();
        let Some(trigger) = hub.get_trigger(trigger_id)? else {
            self.record_webhook_auth_failure(trigger_id, WebhookAuthFailure::UnknownTrigger);
            return Err(HubError::Unauthorized("unauthorized webhook".to_string()));
        };
        if trigger.kind != HubTriggerKind::Webhook {
            self.record_webhook_auth_failure(trigger_id, WebhookAuthFailure::UnknownTrigger);
            return Err(HubError::Unauthorized("unauthorized webhook".to_string()));
        }

        let stored = self
            .secrets
            .read_credential(&webhook_vault_key(trigger_id))
            .map_err(HubError::Internal)?;
        let Some(Credential::Webhook(expected_secret)) = stored else {
            self.record_webhook_auth_failure(trigger_id, WebhookAuthFailure::RevokedToken);
            return Err(HubError::Unauthorized("unauthorized webhook".to_string()));
        };
        if let Err(reason) = verify_webhook_auth(
            trigger.auth_mode,
            &expected_secret,
            authorization,
            signature,
            raw_body,
        ) {
            self.record_webhook_auth_failure(trigger_id, reason);
            return Err(HubError::Unauthorized("unauthorized webhook".to_string()));
        }
        if !trigger.enabled {
            return Err(HubError::Conflict(format!(
                "webhook trigger {} is disabled",
                trigger.id
            )));
        }

        let payload: WebhookPayload = serde_json::from_slice(raw_body)
            .map_err(|err| HubError::BadRequest(format!("invalid JSON body: {err}")))?;
        let payload_hash = compute_hmac_sha256_hex(b"meerai-hub-ingress", raw_body);
        let prompt = payload.prompt.trim();
        if prompt.is_empty() {
            return Err(HubError::BadRequest("prompt is empty".to_string()));
        }
        let thread_key = match payload.thread_key {
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    if trimmed.chars().count() > MAX_THREAD_KEY_CHARS
                        || trimmed.chars().any(char::is_control)
                    {
                        return Err(HubError::BadRequest("invalid thread_key".to_string()));
                    }
                    if trimmed.eq_ignore_ascii_case(crate::threads::INTERNAL_OPS_THREAD_KEY) {
                        return Err(HubError::BadRequest(
                            "thread_key is reserved for internal operations".to_string(),
                        ));
                    }
                    Some(trimmed.to_string())
                }
            }
            None => None,
        };

        let idempotency_key = match payload.idempotency_key {
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    if trimmed.chars().count() > MAX_IDEMPOTENCY_KEY_CHARS
                        || trimmed.chars().any(char::is_control)
                    {
                        return Err(HubError::BadRequest("invalid idempotency_key".to_string()));
                    }
                    Some(trimmed.to_string())
                }
            }
            None => None,
        };
        let dedup_guard = if let Some(key) = idempotency_key.as_deref() {
            let lock = {
                let mut map = self.webhook_dedup_locks.lock().map_err(|_| {
                    HubError::Internal(anyhow::anyhow!("webhook dedup lock map poisoned"))
                })?;
                map.entry((trigger.id.clone(), key.to_string()))
                    .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                    .clone()
            };
            Some((trigger.id.clone(), key.to_string(), lock))
        } else {
            None
        };
        let _dedup_held = match &dedup_guard {
            Some((_, _, lock)) => Some(lock.lock().await),
            None => None,
        };

        let result = async {
            if let Some(key) = idempotency_key.as_deref()
                && let Some(existing) =
                    hub.check_ingress(INGRESS_KIND_WEBHOOK, &trigger.id, key, &payload_hash)?
            {
                match existing.outcome {
                    IngressOutcome::KeyReused { .. } => {
                        return Err(HubError::Conflict(
                            "idempotency_key was already used with a different payload".to_string(),
                        ));
                    }
                    IngressOutcome::Duplicate { .. } => {
                        let run = existing.run.ok_or_else(|| {
                            HubError::NotFound(format!(
                                "accepted webhook run for key {key} is missing"
                            ))
                        })?;
                        let existing_sid = run.session_id.clone();
                        return Ok((run, existing_sid));
                    }
                    IngressOutcome::Accepted { .. } => {}
                }
            }
            let existing_agent = if !trigger.agent_id.trim().is_empty() {
                hub.get_agent(&trigger.agent_id)?
            } else {
                None
            };
            let mut spawned_worker_id: Option<String> = None;
            let agent = match existing_agent {
                Some(agent) if agent.state != HubAgentState::Terminated => {
                    if agent.state != HubAgentState::Active {
                        return Err(HubError::Conflict(format!(
                            "agent '{}' is {}",
                            agent.name,
                            agent.state.as_str()
                        )));
                    }
                    agent
                }
                existing => {
                    let target_wt = trigger
                        .target_worker_type
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if let Some(target_wt) = target_wt {
                        let Some(ws) = trigger
                            .workspace
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        else {
                            return Err(HubError::BadRequest(
                                "webhook trigger missing workspace".to_string(),
                            ));
                        };
                        if target_wt.eq_ignore_ascii_case("orchestrator") {
                            hub.active_orchestrator_for_workspace(ws)?.ok_or_else(|| {
                                HubError::NotFound(format!(
                                    "no active orchestrator for workspace {ws}"
                                ))
                            })?
                        } else {
                            let reusable = thread_key.as_deref().and_then(|tk| {
                                hub.list_agents(Some(ws)).ok().and_then(|agents| {
                                    agents.into_iter().find(|a| {
                                        a.state == HubAgentState::Active
                                            && a.role == HubAgentRole::Worker
                                            && a.worker_type.as_deref() == Some(target_wt)
                                            && hub
                                                .find_thread_by_key(&a.id, tk)
                                                .ok()
                                                .flatten()
                                                .is_some()
                                    })
                                })
                            });
                            if let Some(found) = reusable {
                                found
                            } else {
                                let spawned = self.spawn_ephemeral_worker(
                                    ws, target_wt, None, None, None, None, None, None,
                                )?;
                                spawned_worker_id = Some(spawned.id.clone());
                                spawned
                            }
                        }
                    } else if let Some(terminated) = existing {
                        if terminated.role != HubAgentRole::Worker {
                            return Err(HubError::Conflict(format!(
                                "agent '{}' is terminated",
                                terminated.name
                            )));
                        }
                        let ttl = terminated
                            .idle_ttl_secs
                            .filter(|&v| v > 0)
                            .or(Some(self.runtime.default_worker_idle_ttl_secs));
                        let spawned = spawn_replacement_worker_from_terminated(
                            &self.store,
                            &self.sse_tx,
                            &self.runtime,
                            &terminated,
                            HubAgentLifecycle::Ephemeral,
                            ttl,
                        )?;
                        spawned_worker_id = Some(spawned.id.clone());
                        spawned
                    } else {
                        return Err(HubError::NotFound(format!(
                            "agent {} not found",
                            trigger.agent_id
                        )));
                    }
                }
            };
            if let Err(err) = check_agent_and_workspace_budget(&self.store, &agent, now_millis()) {
                if let Some(wid) = spawned_worker_id.as_deref() {
                    let _ = self
                        .supervisor
                        .terminate_worker(wid, "budget_exceeded")
                        .await;
                }
                return Err(err);
            }

            let session_id = match self
                .ensure_session_for_agent(&agent, thread_key.as_deref())
                .await
            {
                Ok(sid) => sid,
                Err(err) => {
                    if let Some(wid) = spawned_worker_id.as_deref() {
                        let _ = self
                            .supervisor
                            .terminate_worker(wid, "session_open_failed")
                            .await;
                    }
                    return Err(err);
                }
            };
            let final_prompt =
                compose_webhook_prompt(&trigger.prompt, prompt, &trigger.id, thread_key.as_deref());
            let run = match idempotency_key.as_deref() {
                Some(key) => {
                    let acceptance = match hub.accept_ingress(&NewHubIngress {
                        kind: INGRESS_KIND_WEBHOOK.to_string(),
                        source_id: trigger.id.clone(),
                        event_key: key.to_string(),
                        payload_hash: payload_hash.to_string(),
                        run: NewHubRun {
                            agent_id: agent.id.clone(),
                            trigger_id: Some(trigger.id.clone()),
                            task_id: None,
                            parent_run_id: None,
                            chain_depth: 0,
                            session_id: session_id.to_string(),
                            prompt: final_prompt,
                            origin: HubRunOrigin::Webhook,
                            state: HubRunState::Queued,
                        },
                    }) {
                        Ok(a) => a,
                        Err(err) => {
                            if let Some(wid) = spawned_worker_id.as_deref() {
                                let _ = self
                                    .supervisor
                                    .terminate_worker(wid, "ingress_failed")
                                    .await;
                            }
                            return Err(err.into());
                        }
                    };
                    match acceptance.outcome {
                        IngressOutcome::KeyReused { .. } => {
                            if let Some(wid) = spawned_worker_id.as_deref() {
                                let _ = self
                                    .supervisor
                                    .terminate_worker(wid, "webhook_key_reused")
                                    .await;
                            }
                            return Err(HubError::Conflict(
                                "idempotency_key was already used with a different payload"
                                    .to_string(),
                            ));
                        }
                        IngressOutcome::Duplicate { .. } => {
                            if let Some(wid) = spawned_worker_id.as_deref() {
                                let _ = self
                                    .supervisor
                                    .terminate_worker(wid, "webhook_duplicate")
                                    .await;
                            }
                            let run = acceptance.run.ok_or_else(|| {
                                HubError::NotFound(format!(
                                    "accepted webhook run for key {key} is missing"
                                ))
                            })?;
                            let existing_sid = run.session_id.clone();
                            return Ok((run, existing_sid));
                        }
                        IngressOutcome::Accepted { ingress_id, .. } => {
                            let run = acceptance.run.ok_or_else(|| {
                                HubError::Internal(anyhow::anyhow!(
                                    "accepted webhook run {ingress_id} vanished"
                                ))
                            })?;
                            self.supervisor.adopt_persisted_run(run.clone())?;
                            let _ = hub.mark_ingress_dispatched(&ingress_id);
                            run
                        }
                    }
                }
                None => self.supervisor.enqueue_run_with_trigger(
                    &agent,
                    session_id.clone(),
                    final_prompt,
                    HubRunOrigin::Webhook,
                    Some(trigger.id.clone()),
                )?,
            };
            Ok((run, session_id.to_string()))
        }
        .await;

        drop(_dedup_held);
        if let Some((tid, key, lock)) = dedup_guard
            && let Ok(mut map) = self.webhook_dedup_locks.lock()
            && Arc::strong_count(&lock) <= 2
        {
            map.remove(&(tid, key));
        }
        match &result {
            Ok((run, _)) => self.record_audit(
                AuditEvent::webhook(ACTION_WEBHOOK_INGEST)
                    .target(TARGET_TRIGGER, trigger_id.to_string())
                    .target(TARGET_RUN, run.id.clone())
                    .detail(format!("run {} accepted", run.id)),
            ),
            Err(err) => self.record_audit(
                AuditEvent::webhook(ACTION_WEBHOOK_INGEST)
                    .target(TARGET_TRIGGER, trigger_id.to_string())
                    .denied()
                    .detail(err.to_string()),
            ),
        }
        result
    }

    pub(crate) async fn ensure_session_for_agent(
        &self,
        agent: &HubAgent,
        thread_key: Option<&str>,
    ) -> Result<SessionId, HubError> {
        let lock = {
            let mut map = self
                .thread_locks
                .lock()
                .map_err(|_| HubError::Internal(anyhow::anyhow!("thread lock map poisoned")))?;
            map.entry((agent.id.clone(), thread_key.map(str::to_string)))
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        let _guard = lock.lock().await;
        open_or_create_thread(
            &self.store,
            &self.registry,
            &self.opener,
            self.data_dir.as_deref(),
            agent,
            thread_key,
            DEFAULT_RUN_MAX_TURN_SECS,
        )
        .await
    }

    pub async fn run_new_thread(&self, agent_id: &str, prompt: String) -> Result<HubRun, HubError> {
        self.run_new_thread_with_attachments(agent_id, prompt, Vec::new())
            .await
    }

    pub async fn run_new_thread_with_attachments(
        &self,
        agent_id: &str,
        prompt: String,
        attachments: Vec<meerai_host::PromptAttachment>,
    ) -> Result<HubRun, HubError> {
        let key = meerai_store::new_hub_thread_key()?;
        self.run_in_thread(agent_id, Some(&key), prompt, attachments)
            .await
    }

    async fn run_in_thread(
        &self,
        agent_id: &str,
        thread_key: Option<&str>,
        prompt: String,
        attachments: Vec<meerai_host::PromptAttachment>,
    ) -> Result<HubRun, HubError> {
        let normalized = meerai_host::normalize_prompt_attachments(&attachments)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        if prompt.trim().is_empty() && normalized.is_empty() {
            return Err(HubError::BadRequest("prompt is empty".to_string()));
        }
        let images = meerai_host::attachment_images(&normalized);
        let prompt = meerai_host::format_prompt_with_attachments(&prompt, &normalized);
        let hub = self.store.hub();
        let agent = hub
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {agent_id} not found")))?;
        if agent.state != HubAgentState::Active {
            return Err(HubError::Conflict(format!(
                "agent '{}' is {}",
                agent.name,
                agent.state.as_str()
            )));
        }
        check_agent_and_workspace_budget(&self.store, &agent, now_millis())?;
        let session_id = self.ensure_session_for_agent(&agent, thread_key).await?;
        let hub_store = self.store.hub();
        if hub_store.thread_title(session_id.as_str())?.is_none() {
            let title = title_from_prompt(&prompt);
            let _ = hub_store.set_thread_title_if_empty(session_id.as_str(), &title);
        }
        let run = self.supervisor.enqueue_run_with_images(
            &agent,
            session_id,
            prompt,
            images,
            HubRunOrigin::Manual,
        )?;
        self.record_audit(
            AuditEvent::operator(ACTION_RUN_START)
                .workspace(agent.workspace.clone())
                .target(TARGET_RUN, run.id.clone())
                .detail(format!("{} via {}", agent.name, run.origin.as_str())),
        );
        Ok(run)
    }

    pub async fn run_manual(&self, agent_id: &str, prompt: String) -> Result<HubRun, HubError> {
        self.run_manual_with_attachments(agent_id, prompt, Vec::new())
            .await
    }

    pub async fn run_delegated(
        &self,
        agent_id: &str,
        prompt: String,
        task_id: Option<String>,
        parent_run_id: Option<String>,
        orchestrator_id: Option<String>,
    ) -> Result<HubRun, HubError> {
        self.run_delegated_with_depth(agent_id, prompt, task_id, parent_run_id, orchestrator_id, 0)
            .await
    }

    pub async fn run_delegated_with_depth(
        &self,
        agent_id: &str,
        prompt: String,
        task_id: Option<String>,
        parent_run_id: Option<String>,
        orchestrator_id: Option<String>,
        caller_chain_depth: u32,
    ) -> Result<HubRun, HubError> {
        if prompt.trim().is_empty() {
            return Err(HubError::BadRequest("prompt is empty".to_string()));
        }
        let next_depth = caller_chain_depth.saturating_add(1);
        if next_depth > self.runtime.max_chain_depth {
            return Err(HubError::Conflict(format!(
                "max_chain_depth ({}) exceeded",
                self.runtime.max_chain_depth
            )));
        }
        let hub = self.store.hub();
        let agent = hub
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {agent_id} not found")))?;
        if agent.state != HubAgentState::Active {
            return Err(HubError::Conflict(format!(
                "agent '{}' is {}",
                agent.name,
                agent.state.as_str()
            )));
        }
        check_agent_and_workspace_budget(&self.store, &agent, now_millis())?;
        if let Some(tid) = task_id.as_deref() {
            let task = hub
                .get_task(tid)?
                .ok_or_else(|| HubError::NotFound(format!("task {tid} not found")))?;
            if task.workspace != agent.workspace {
                return Err(HubError::Forbidden(format!(
                    "task {tid} does not belong to workspace {}",
                    agent.workspace
                )));
            }
        }
        let session_id = self.ensure_session_for_agent(&agent, None).await?;
        if hub.thread_title(session_id.as_str())?.is_none() {
            let title = title_from_prompt(&prompt);
            let _ = hub.set_thread_title_if_empty(session_id.as_str(), &title);
        }
        let run = self.supervisor.enqueue_run_with_details(
            &agent,
            session_id.clone(),
            prompt.clone(),
            Vec::new(),
            HubRunOrigin::Manual,
            None,
            task_id.clone(),
            parent_run_id,
            next_depth,
        )?;
        if let Some(tid) = task_id.as_deref() {
            self.upsert_task(UpsertTaskRequest {
                id: Some(tid.to_string()),
                workspace: agent.workspace.clone(),
                title: String::new(),
                goal: String::new(),
                status: Some(HubTaskStatus::InProgress),
                assigned_agent_id: Some(Some(agent.id.clone())),
                active_run_id: Some(Some(run.id.clone())),
                summary: None,
            })?;
        }
        self.supervisor.emit_activity(HubAgentActivityDto {
            agent_id: agent.id.clone(),
            workspace: agent.workspace.clone(),
            session_id: session_id.to_string(),
            kind: HubActivityKind::Working,
            summary: collapse_snippet(&prompt, 120),
            active_tool: None,
            active_subagent: None,
            peer_agent_id: orchestrator_id,
            direction: Some(HubMessageDirection::ToWorker),
            updated_at_ms: now_millis(),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_RUN_START)
                .workspace(agent.workspace.clone())
                .target(TARGET_RUN, run.id.clone())
                .detail(format!("delegated to {}", agent.name)),
        );
        Ok(run)
    }

    pub async fn run_manual_with_attachments(
        &self,
        agent_id: &str,
        prompt: String,
        attachments: Vec<meerai_host::PromptAttachment>,
    ) -> Result<HubRun, HubError> {
        self.run_in_thread(agent_id, None, prompt, attachments)
            .await
    }

    pub async fn submit_session_prompt(
        &self,
        session_id: &str,
        prompt: String,
    ) -> Result<HubRun, HubError> {
        self.submit_session_prompt_with_attachments(session_id, prompt, None, Vec::new())
            .await
    }

    pub async fn submit_session_prompt_with_attachments(
        &self,
        session_id: &str,
        prompt: String,
        display: Option<String>,
        attachments: Vec<meerai_host::PromptAttachment>,
    ) -> Result<HubRun, HubError> {
        let normalized = meerai_host::normalize_prompt_attachments(&attachments)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        if prompt.trim().is_empty() && normalized.is_empty() {
            return Err(HubError::BadRequest("prompt is empty".to_string()));
        }
        let display = display
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let images = meerai_host::attachment_images(&normalized);
        let prompt = meerai_host::format_prompt_with_attachments(&prompt, &normalized);
        let hub = self.store.hub();
        let sid = SessionId::from(session_id);
        let owner = hub
            .session_owner(session_id)?
            .ok_or_else(|| HubError::NotFound(format!("hub thread {session_id} not found")))?;
        let agent = hub
            .get_agent(&owner)?
            .ok_or_else(|| HubError::NotFound(format!("agent {owner} not found")))?;
        if agent.state != HubAgentState::Active {
            return Err(HubError::Conflict(format!(
                "agent '{}' is {}",
                agent.name,
                agent.state.as_str()
            )));
        }
        check_agent_and_workspace_budget(&self.store, &agent, now_millis())?;
        if !self.registry.has_session(&sid) {
            let opened = self
                .opener
                .open_hub_session(&sid, &agent.id, DEFAULT_RUN_MAX_TURN_SECS)
                .await?;
            self.registry.register_opened(opened);
        } else {
            self.sync_live_agent(&agent, false);
        }
        if hub.thread_title(session_id)?.is_none() {
            let title = title_from_prompt(display.as_deref().unwrap_or(&prompt));
            let _ = hub.set_thread_title_if_empty(session_id, &title);
        }
        let run = self.supervisor.enqueue_run_with_images_and_display(
            &agent,
            sid,
            prompt,
            display,
            images,
            HubRunOrigin::Manual,
        )?;
        self.record_audit(
            AuditEvent::operator(ACTION_RUN_START)
                .workspace(agent.workspace.clone())
                .target(TARGET_RUN, run.id.clone())
                .detail(format!("{} via {}", agent.name, run.origin.as_str())),
        );
        Ok(run)
    }

    pub fn list_workspace_skills(
        &self,
        workspace: &str,
    ) -> Result<Vec<HubWorkspaceSkillDto>, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let root = Path::new(&canonical);
        let defs = load_workspace_only_definitions(root);
        Ok(defs
            .skills
            .into_iter()
            .map(|skill| {
                let rel_path = skill
                    .path
                    .strip_prefix(root)
                    .unwrap_or(&skill.path)
                    .to_string_lossy()
                    .replace('\\', "/");
                HubWorkspaceSkillDto {
                    id: skill.id,
                    source: skill.source.label(),
                    description: skill.description.unwrap_or_default(),
                    rel_path,
                    model_invocable: skill.model_invocable,
                }
            })
            .collect())
    }

    pub async fn apply_session_skill(
        &self,
        session_id: &str,
        skill_name: &str,
    ) -> Result<HubWorkspaceSkillDto, HubError> {
        let trimmed = skill_name.trim();
        if trimmed.is_empty() {
            return Err(HubError::BadRequest(
                "skill name must not be empty".to_string(),
            ));
        }
        let hub = self.store.hub();
        let owner = hub
            .session_owner(session_id)?
            .ok_or_else(|| HubError::NotFound(format!("hub thread {session_id} not found")))?;
        let agent = hub
            .get_agent(&owner)?
            .ok_or_else(|| HubError::NotFound(format!("agent {owner} not found")))?;
        if agent.state != HubAgentState::Active {
            return Err(HubError::Conflict(format!(
                "agent '{}' is {}",
                agent.name,
                agent.state.as_str()
            )));
        }
        let root = Path::new(&agent.workspace);
        let defs = load_workspace_only_definitions(root);
        let skill = defs
            .skills
            .into_iter()
            .find(|s| s.id == trimmed)
            .ok_or_else(|| HubError::NotFound(format!("unknown skill '{trimmed}'")))?;
        let sid = SessionId::from(session_id);
        if !self.registry.has_session(&sid) {
            let opened = self
                .opener
                .open_hub_session(&sid, &agent.id, DEFAULT_RUN_MAX_TURN_SECS)
                .await?;
            self.registry.register_opened(opened);
        } else {
            self.sync_live_agent(&agent, false);
        }
        let rel_path = skill
            .path
            .strip_prefix(root)
            .unwrap_or(&skill.path)
            .to_string_lossy()
            .replace('\\', "/");
        let dto = HubWorkspaceSkillDto {
            id: skill.id.clone(),
            source: skill.source.label(),
            description: skill.description.clone().unwrap_or_default(),
            rel_path,
            model_invocable: skill.model_invocable,
        };
        self.registry
            .apply_skill(
                &sid,
                meerai_host::ResolvedSkillApplication {
                    name: skill.id,
                    instructions: skill.body,
                },
            )
            .map_err(|err| match err {
                meerai_host::HostError::Busy => HubError::Conflict(err.to_string()),
                meerai_host::HostError::UnsupportedBackend(msg) => HubError::BadRequest(msg),
                other => HubError::Internal(other.into()),
            })?;
        Ok(dto)
    }

    pub async fn list_inbox(
        &self,
        workspace_filter: Option<&str>,
    ) -> Result<Vec<InboxItemDto>, HubError> {
        let hub = self.store.hub();
        let agents: HashMap<String, HubAgent> = hub
            .list_agents(workspace_filter)?
            .into_iter()
            .map(|agent| (agent.id.clone(), agent))
            .collect();
        let sessions = hub.list_all_agent_sessions()?;
        let now = now_millis();
        let stale_ms = self.runtime.approval_stale_secs.saturating_mul(1_000);
        let mut active_orch_by_ws: HashMap<String, bool> = HashMap::new();
        let mut items = Vec::new();

        for (session_id_str, agent_id, workspace) in sessions {
            let Some(agent) = agents.get(&agent_id) else {
                continue;
            };
            let worker_has_manager = agent.role == HubAgentRole::Worker
                && *active_orch_by_ws
                    .entry(workspace.clone())
                    .or_insert_with(|| {
                        hub.active_orchestrator_for_workspace(&workspace)
                            .ok()
                            .flatten()
                            .is_some()
                    });
            let sid = SessionId::from(session_id_str.as_str());
            let live_detail = self.registry.session_detail(&sid);
            let latest_run = hub.latest_run_for_session(&session_id_str)?;
            let run_id = self
                .supervisor
                .active_run_id(&sid)
                .or_else(|| latest_run.as_ref().map(|run| run.id.clone()));
            let interrupted = live_detail.is_none()
                || latest_run
                    .as_ref()
                    .is_some_and(|run| run.state == HubRunState::Interrupted);
            let live_authoritative = live_detail.is_some() && !interrupted;
            let live_pending_approvals: std::collections::HashSet<RequestId> =
                match (&live_detail, live_authoritative) {
                    (Some(detail), true) => detail
                        .pending_approvals
                        .iter()
                        .filter(|req| !self.supervisor.has_queued_approval(&sid, &req.request_id))
                        .map(|req| req.request_id.clone())
                        .collect(),
                    _ => std::collections::HashSet::new(),
                };
            let live_pending_questions: std::collections::HashSet<RequestId> =
                match (&live_detail, live_authoritative) {
                    (Some(detail), true) => detail
                        .pending_questions
                        .iter()
                        .filter(|req| !self.supervisor.has_queued_question(&sid, &req.request_id))
                        .map(|req| req.request_id.clone())
                        .collect(),
                    _ => std::collections::HashSet::new(),
                };

            let logged = self.opener.read_session_events(&sid).await.ok();
            let logged_unresolved = logged
                .as_deref()
                .map(unresolved_inputs_from_events)
                .unwrap_or_default();

            let mut seen_approvals = std::collections::HashSet::new();
            for item in logged_unresolved.approvals {
                if live_authoritative && !live_pending_approvals.contains(&item.request_id) {
                    continue;
                }
                let req_id = item.request_id.to_string();
                seen_approvals.insert(req_id.clone());
                let stale =
                    item.created_at_ms > 0 && now.saturating_sub(item.created_at_ms) >= stale_ms;
                items.push(InboxItemDto {
                    kind: InboxItemKind::Approval,
                    workspace: workspace.clone(),
                    agent_id: agent.id.clone(),
                    agent_name: agent.name.clone(),
                    session_id: session_id_str.clone(),
                    run_id: run_id.clone(),
                    request_id: req_id,
                    created_at_ms: item.created_at_ms,
                    stale,
                    interrupted,
                    approval_kind: Some(item.kind),
                    preview: Some(item.preview),
                    questions: None,
                });
            }
            if let Some(detail) = &live_detail {
                let fallback_ts = detail.summary.turn_started_at_ms.unwrap_or(now);
                for req in &detail.pending_approvals {
                    if self.supervisor.has_queued_approval(&sid, &req.request_id) {
                        continue;
                    }
                    let req_id = req.request_id.to_string();
                    if seen_approvals.insert(req_id.clone()) {
                        let stale = now.saturating_sub(fallback_ts) >= stale_ms;
                        items.push(InboxItemDto {
                            kind: InboxItemKind::Approval,
                            workspace: workspace.clone(),
                            agent_id: agent.id.clone(),
                            agent_name: agent.name.clone(),
                            session_id: session_id_str.clone(),
                            run_id: run_id.clone(),
                            request_id: req_id,
                            created_at_ms: fallback_ts,
                            stale,
                            interrupted: false,
                            approval_kind: Some(req.kind),
                            preview: Some(req.preview.clone()),
                            questions: None,
                        });
                    }
                }
            }

            let mut seen_questions = std::collections::HashSet::new();
            for item in logged_unresolved.questions {
                if live_authoritative && !live_pending_questions.contains(&item.request_id) {
                    continue;
                }
                let req_id = item.request_id.to_string();
                seen_questions.insert(req_id.clone());
                let stale =
                    item.created_at_ms > 0 && now.saturating_sub(item.created_at_ms) >= stale_ms;
                let escalated = self
                    .supervisor
                    .is_question_escalated(&session_id_str, &req_id);
                if worker_has_manager && !interrupted && !stale && !escalated {
                    continue;
                }
                items.push(InboxItemDto {
                    kind: InboxItemKind::Question,
                    workspace: workspace.clone(),
                    agent_id: agent.id.clone(),
                    agent_name: agent.name.clone(),
                    session_id: session_id_str.clone(),
                    run_id: run_id.clone(),
                    request_id: req_id,
                    created_at_ms: item.created_at_ms,
                    stale,
                    interrupted,
                    approval_kind: None,
                    preview: None,
                    questions: Some(item.questions),
                });
            }
            if let Some(detail) = &live_detail {
                let fallback_ts = detail.summary.turn_started_at_ms.unwrap_or(now);
                for req in &detail.pending_questions {
                    if self.supervisor.has_queued_question(&sid, &req.request_id) {
                        continue;
                    }
                    let req_id = req.request_id.to_string();
                    if seen_questions.insert(req_id.clone()) {
                        let stale = now.saturating_sub(fallback_ts) >= stale_ms;
                        let escalated = self
                            .supervisor
                            .is_question_escalated(&session_id_str, &req_id);
                        if worker_has_manager && !stale && !escalated {
                            continue;
                        }
                        items.push(InboxItemDto {
                            kind: InboxItemKind::Question,
                            workspace: workspace.clone(),
                            agent_id: agent.id.clone(),
                            agent_name: agent.name.clone(),
                            session_id: session_id_str.clone(),
                            run_id: run_id.clone(),
                            request_id: req_id,
                            created_at_ms: fallback_ts,
                            stale,
                            interrupted: false,
                            approval_kind: None,
                            preview: None,
                            questions: Some(req.questions.clone()),
                        });
                    }
                }
            }
        }

        items.sort_by(|left, right| {
            (!left.stale)
                .cmp(&!right.stale)
                .then_with(|| left.created_at_ms.cmp(&right.created_at_ms))
        });
        Ok(items)
    }

    fn workspace_for_session(&self, session_id: &str) -> Option<String> {
        let hub = self.store.hub();
        let agent_id = hub.session_owner(session_id).ok().flatten()?;
        let agent = hub.get_agent(&agent_id).ok().flatten()?;
        Some(agent.workspace)
    }

    pub async fn decide_inbox_approval(
        &self,
        session_id: &str,
        request_id: &str,
        req: DecideApprovalRequest,
    ) -> Result<InboxActionResponse, HubError> {
        let hub = self.store.hub();
        if hub.session_owner(session_id)?.is_none() {
            return Err(HubError::NotFound(format!(
                "hub thread {session_id} not found"
            )));
        }
        let sid = SessionId::from(session_id);
        let req_id = RequestId::from_raw(request_id);
        let scope = match req.decision {
            ApprovalDecision::AcceptForSession => Some(GrantScope::Session),
            ApprovalDecision::Accept => req.scope,
            _ => None,
        };

        let live_pending = self.registry.session_detail(&sid).and_then(|detail| {
            detail
                .pending_approvals
                .into_iter()
                .find(|item| item.request_id == req_id)
        });

        if live_pending.is_some() && self.supervisor.active_run_id(&sid).is_some() {
            match self.supervisor.queue_parked_input(
                &sid,
                ParkedInput::Approval(req_id.clone(), req.decision.clone(), scope),
            ) {
                Ok(dispatch) => {
                    if let Some(ws) = self.workspace_for_session(session_id) {
                        let pending_items = hub
                            .list_pending_connector_items_for_workspace_request(
                                &ws,
                                meerai_store::HubConnectorItemKind::Approval,
                                session_id,
                                request_id,
                            )
                            .unwrap_or_default();
                        let _ = hub.resolve_pending_connector_items_for_workspace_request(
                            &ws,
                            meerai_store::HubConnectorItemKind::Approval,
                            session_id,
                            request_id,
                            meerai_store::HubConnectorItemStatus::Resolved,
                        );
                        self.spawn_connector_resolved_notify(
                            ws,
                            pending_items,
                            meerai_store::HubConnectorItemStatus::Resolved,
                        );
                    }
                    self.record_audit(
                        AuditEvent::operator(ACTION_APPROVAL_DECIDE)
                            .target(TARGET_SESSION, session_id.to_string())
                            .detail(format!(
                                "{request_id}: {} ({})",
                                approval_decision_label(&req.decision),
                                live_pending
                                    .as_ref()
                                    .map(|item| item.preview.title.as_str())
                                    .unwrap_or("pending approval")
                            )),
                    );
                    return Ok(InboxActionResponse {
                        resolved: matches!(dispatch, ParkedInputDispatch::Delivered),
                        rerun: None,
                    });
                }
                Err(HubError::Conflict(msg)) if msg == "the run is no longer active" => {}
                Err(err) => return Err(err),
            }
        }

        let logged = self
            .opener
            .read_session_events(&sid)
            .await
            .map_err(|err| HubError::NotFound(format!("session {session_id}: {err}")))?;
        let logged_pending = unresolved_inputs_from_events(&logged)
            .approvals
            .into_iter()
            .find(|item| item.request_id == req_id);
        let preview_title = logged_pending
            .as_ref()
            .map(|item| item.preview.title.clone())
            .or_else(|| live_pending.as_ref().map(|item| item.preview.title.clone()))
            .ok_or_else(|| HubError::NotFound(format!("approval {request_id} is not pending")))?;
        if self.supervisor.active_run_id(&sid).is_some() && live_pending.is_none() {
            self.emit_sse(HubSseEvent::InboxUpdated);
            return Ok(InboxActionResponse {
                resolved: true,
                rerun: None,
            });
        }

        if logged_pending.is_some() {
            self.opener
                .append_session_event(
                    &sid,
                    SessionEvent::ApprovalDecided {
                        request_id: req_id.clone(),
                        decision: req.decision.clone(),
                        scope,
                    },
                )
                .await?;
        }
        let _ = self.registry.resolve_stale_approval(&sid, &req_id);

        let rerun = if req.rerun
            && matches!(
                req.decision,
                ApprovalDecision::Accept | ApprovalDecision::AcceptForSession
            ) {
            let prompt = req
                .prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| {
                    format!(
                        "Approval granted for: {preview_title}. Please continue the interrupted task."
                    )
                });
            Some(self.submit_session_prompt(session_id, prompt).await?)
        } else {
            None
        };

        if let Some(ws) = self.workspace_for_session(session_id) {
            let pending_items = hub
                .list_pending_connector_items_for_workspace_request(
                    &ws,
                    meerai_store::HubConnectorItemKind::Approval,
                    session_id,
                    request_id,
                )
                .unwrap_or_default();
            let _ = hub.resolve_pending_connector_items_for_workspace_request(
                &ws,
                meerai_store::HubConnectorItemKind::Approval,
                session_id,
                request_id,
                meerai_store::HubConnectorItemStatus::Resolved,
            );
            self.spawn_connector_resolved_notify(
                ws,
                pending_items,
                meerai_store::HubConnectorItemStatus::Resolved,
            );
        }
        self.emit_sse(HubSseEvent::InboxUpdated);
        self.record_audit(
            AuditEvent::operator(ACTION_APPROVAL_DECIDE)
                .target(TARGET_SESSION, session_id.to_string())
                .detail(format!(
                    "{request_id}: {} ({preview_title})",
                    approval_decision_label(&req.decision)
                )),
        );
        Ok(InboxActionResponse {
            resolved: true,
            rerun,
        })
    }

    pub async fn answer_inbox_question(
        &self,
        session_id: &str,
        request_id: &str,
        req: AnswerQuestionRequest,
    ) -> Result<InboxActionResponse, HubError> {
        let hub = self.store.hub();
        if hub.session_owner(session_id)?.is_none() {
            return Err(HubError::NotFound(format!(
                "hub thread {session_id} not found"
            )));
        }
        let sid = SessionId::from(session_id);
        let req_id = RequestId::from_raw(request_id);

        let is_live_pending = self.registry.session_detail(&sid).is_some_and(|detail| {
            detail
                .pending_questions
                .iter()
                .any(|item| item.request_id == req_id)
        });

        if is_live_pending && self.supervisor.active_run_id(&sid).is_some() {
            match self.supervisor.queue_parked_input(
                &sid,
                ParkedInput::Question(req_id.clone(), req.answers.clone()),
            ) {
                Ok(dispatch) => {
                    if let Some(ws) = self.workspace_for_session(session_id) {
                        let pending_items = hub
                            .list_pending_connector_items_for_workspace_request(
                                &ws,
                                meerai_store::HubConnectorItemKind::Question,
                                session_id,
                                request_id,
                            )
                            .unwrap_or_default();
                        let _ = hub.resolve_pending_connector_items_for_workspace_request(
                            &ws,
                            meerai_store::HubConnectorItemKind::Question,
                            session_id,
                            request_id,
                            meerai_store::HubConnectorItemStatus::Resolved,
                        );
                        self.spawn_connector_resolved_notify(
                            ws,
                            pending_items,
                            meerai_store::HubConnectorItemStatus::Resolved,
                        );
                    }
                    self.record_audit(
                        AuditEvent::operator(ACTION_QUESTION_ANSWER)
                            .target(TARGET_SESSION, session_id.to_string())
                            .detail(request_id.to_string()),
                    );
                    return Ok(InboxActionResponse {
                        resolved: matches!(dispatch, ParkedInputDispatch::Delivered),
                        rerun: None,
                    });
                }
                Err(HubError::Conflict(msg)) if msg == "the run is no longer active" => {}
                Err(err) => return Err(err),
            }
        }

        let logged = self
            .opener
            .read_session_events(&sid)
            .await
            .map_err(|err| HubError::NotFound(format!("session {session_id}: {err}")))?;
        let logged_pending = unresolved_inputs_from_events(&logged)
            .questions
            .iter()
            .any(|item| item.request_id == req_id);
        if !logged_pending && !is_live_pending {
            return Err(HubError::NotFound(format!(
                "question {request_id} is not pending"
            )));
        }
        if self.supervisor.active_run_id(&sid).is_some() && !is_live_pending {
            self.emit_sse(HubSseEvent::InboxUpdated);
            return Ok(InboxActionResponse {
                resolved: true,
                rerun: None,
            });
        }

        if logged_pending {
            self.opener
                .append_session_event(
                    &sid,
                    SessionEvent::QuestionAnswered {
                        request_id: req_id.clone(),
                        answers: req.answers.clone(),
                    },
                )
                .await?;
        }
        let _ = self
            .registry
            .resolve_stale_question(&sid, &req_id, req.answers.clone());

        let rerun = if req.rerun && req.answers.is_some() {
            let prompt = req
                .prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| {
                    "Question answered by operator. Please continue the interrupted task."
                        .to_string()
                });
            Some(self.submit_session_prompt(session_id, prompt).await?)
        } else {
            None
        };

        if let Some(ws) = self.workspace_for_session(session_id) {
            let pending_items = hub
                .list_pending_connector_items_for_workspace_request(
                    &ws,
                    meerai_store::HubConnectorItemKind::Question,
                    session_id,
                    request_id,
                )
                .unwrap_or_default();
            let _ = hub.resolve_pending_connector_items_for_workspace_request(
                &ws,
                meerai_store::HubConnectorItemKind::Question,
                session_id,
                request_id,
                meerai_store::HubConnectorItemStatus::Resolved,
            );
            self.spawn_connector_resolved_notify(
                ws,
                pending_items,
                meerai_store::HubConnectorItemStatus::Resolved,
            );
        }
        self.emit_sse(HubSseEvent::InboxUpdated);
        self.record_audit(
            AuditEvent::operator(ACTION_QUESTION_ANSWER)
                .target(TARGET_SESSION, session_id.to_string())
                .detail(request_id.to_string()),
        );
        Ok(InboxActionResponse {
            resolved: true,
            rerun,
        })
    }

    pub async fn session_events(
        &self,
        session_id: &str,
        before: Option<usize>,
        limit: Option<usize>,
    ) -> Result<SessionEventsResponse, HubError> {
        let sid = SessionId::from(session_id);
        let page_limit = limit
            .unwrap_or(self.runtime.live_window_entries)
            .clamp(1, 500);
        let session_runs: Vec<HubRun> = self
            .store
            .hub()
            .list_runs_for_session(session_id, 200)
            .unwrap_or_default();
        let live_detail = self.registry.session_detail(&sid);
        if before.is_none()
            && let Some(mut detail) = live_detail.clone()
        {
            tag_replayed_hub_entries(&mut detail.entries, &session_runs);
            let total_entries = detail.dropped_entries + detail.entries.len();
            let has_more = detail.dropped_entries > 0;
            let next_before = has_more.then_some(detail.dropped_entries);
            return Ok(SessionEventsResponse {
                session_id: session_id.to_string(),
                live: true,
                status: detail.summary.status,
                provider: Some(detail.summary.provider.clone()),
                model: Some(detail.summary.model.clone()),
                approval_mode: Some(detail.summary.approval_mode.label().to_string()),
                effort: detail.summary.effort.map(|e| e.wire().to_string()),
                temperature: detail.summary.temperature.map(Temperature::value),
                entries: detail.entries,
                streaming_text: detail.streaming_text,
                streaming_reasoning: detail.streaming_reasoning,
                total_entries,
                has_more,
                next_before,
                active_tool: detail.summary.active_tool,
                loop_state: detail.loop_state,
                usage: detail.usage,
                metrics: detail.metrics,
                context: detail.context,
            });
        }
        let stored_thread = self
            .store
            .hub()
            .session_owner(session_id)
            .ok()
            .flatten()
            .and_then(|owner| self.store.hub().list_agent_threads(&owner).ok())
            .and_then(|threads| threads.into_iter().find(|t| t.session_id == session_id));
        let logged = self
            .opener
            .read_session_events(&sid)
            .await
            .map_err(|err| HubError::NotFound(format!("session {session_id}: {err}")))?;
        let replayed = replay_from_events(&logged);
        let mut all_entries: Vec<LiveEntry> = replayed
            .into_iter()
            .enumerate()
            .map(|(idx, entry)| {
                replay_entry_to_live(entry, || format!("replay-{idx}"), None, false)
            })
            .collect();
        tag_replayed_hub_entries(&mut all_entries, &session_runs);
        let loop_state = live_detail
            .as_ref()
            .and_then(|d| d.loop_state.clone())
            .or_else(|| meerai_session::last_loop(&logged));
        let total_entries = all_entries.len();
        let end = before.unwrap_or(total_entries).min(total_entries);
        let start = end.saturating_sub(page_limit);
        let entries = all_entries
            .into_iter()
            .skip(start)
            .take(end.saturating_sub(start))
            .collect();
        let has_more = start > 0;
        let next_before = has_more.then_some(start);
        Ok(SessionEventsResponse {
            session_id: session_id.to_string(),
            live: live_detail.is_some(),
            status: live_detail
                .as_ref()
                .map(|d| d.summary.status)
                .unwrap_or(SessionStatus::Idle),
            provider: live_detail
                .as_ref()
                .map(|d| d.summary.provider.clone())
                .or_else(|| stored_thread.as_ref().and_then(|t| t.provider.clone())),
            model: live_detail
                .as_ref()
                .map(|d| d.summary.model.clone())
                .or_else(|| stored_thread.as_ref().and_then(|t| t.model.clone())),
            approval_mode: live_detail
                .as_ref()
                .map(|d| d.summary.approval_mode.label().to_string())
                .or_else(|| stored_thread.as_ref().and_then(|t| t.approval_mode.clone())),
            effort: live_detail
                .as_ref()
                .and_then(|d| d.summary.effort.map(|e| e.wire().to_string()))
                .or_else(|| {
                    stored_thread.as_ref().and_then(|t| {
                        t.effort
                            .as_deref()
                            .and_then(EffortLevel::parse)
                            .map(|e| e.wire().to_string())
                            .or_else(|| t.effort.clone())
                    })
                }),
            temperature: live_detail
                .as_ref()
                .and_then(|d| d.summary.temperature.map(Temperature::value))
                .or_else(|| stored_thread.as_ref().and_then(|t| t.temperature)),
            entries,
            streaming_text: live_detail
                .as_ref()
                .map(|d| d.streaming_text.clone())
                .unwrap_or_default(),
            streaming_reasoning: live_detail
                .as_ref()
                .map(|d| d.streaming_reasoning.clone())
                .unwrap_or_default(),
            total_entries,
            has_more,
            next_before,
            active_tool: live_detail
                .as_ref()
                .and_then(|d| d.summary.active_tool.clone()),
            loop_state,
            usage: live_detail
                .as_ref()
                .map(|d| d.usage.clone())
                .unwrap_or_default(),
            metrics: live_detail
                .as_ref()
                .map(|d| d.metrics.clone())
                .unwrap_or_default(),
            context: live_detail.as_ref().and_then(|d| d.context.clone()),
        })
    }

    pub fn list_tasks(&self, workspace: &str) -> Result<Vec<HubTask>, HubError> {
        let ws = canonicalize_or_normalize(workspace)?;
        self.store.hub().list_tasks(&ws).map_err(Into::into)
    }

    pub fn upsert_task(&self, req: UpsertTaskRequest) -> Result<HubTask, HubError> {
        let hub = self.store.hub();
        let ws = canonicalize_or_normalize(&req.workspace)?;
        let task = if let Some(id) = req.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let existing = hub
                .get_task(id)?
                .ok_or_else(|| HubError::NotFound(format!("task {id} not found")))?;
            if existing.workspace != ws {
                return Err(HubError::Forbidden(
                    "cross-workspace task mutation denied".to_string(),
                ));
            }
            let title = (!req.title.trim().is_empty()).then(|| req.title.trim().to_string());
            let goal = (!req.goal.trim().is_empty()).then(|| req.goal.trim().to_string());
            hub.update_task(
                id,
                &HubTaskPatch {
                    title,
                    goal,
                    status: req.status,
                    assigned_agent_id: req.assigned_agent_id,
                    active_run_id: req.active_run_id,
                    summary: req.summary,
                },
            )?
            .ok_or_else(|| HubError::NotFound(format!("task {id} not found")))?
        } else {
            let orch = hub
                .active_orchestrator_for_workspace(&ws)?
                .ok_or_else(|| HubError::NotFound(format!("no active orchestrator for {ws}")))?;
            hub.create_task(&NewHubTask {
                workspace: ws,
                orchestrator_id: orch.id,
                title: req.title,
                goal: req.goal,
                status: req.status.unwrap_or(HubTaskStatus::Open),
                assigned_agent_id: req.assigned_agent_id.flatten(),
                active_run_id: req.active_run_id.flatten(),
                summary: req.summary.flatten(),
            })?
        };
        self.emit_sse(HubSseEvent::TaskUpdated { task: task.clone() });
        Ok(task)
    }

    pub fn delete_task(&self, id: &str) -> Result<(), HubError> {
        let hub = self.store.hub();
        let Some(existing) = hub.get_task(id)? else {
            return Err(HubError::NotFound(format!("task {id} not found")));
        };
        hub.delete_task(id)?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: existing.workspace,
        });
        Ok(())
    }

    pub fn list_workspace_links(&self) -> Result<Vec<HubWorkspaceLink>, HubError> {
        self.store.hub().list_workspace_links().map_err(Into::into)
    }

    pub fn set_workspace_link(
        &self,
        req: WorkspaceLinkRequest,
    ) -> Result<HubWorkspaceLink, HubError> {
        let from_ws = canonicalize_or_normalize(&req.from_workspace)?;
        let to_ws = canonicalize_or_normalize(&req.to_workspace)?;
        let link = self
            .store
            .hub()
            .set_workspace_link(&from_ws, &to_ws, req.enabled)?;
        self.emit_sse(HubSseEvent::WorkspaceLinksUpdated);
        self.record_audit(
            AuditEvent::operator(ACTION_WORKSPACE_LINK)
                .workspace(from_ws.clone())
                .target(TARGET_WORKSPACE, to_ws.clone())
                .detail(if req.enabled { "enabled" } else { "disabled" }),
        );
        Ok(link)
    }

    pub fn delete_workspace_link(&self, req: DeleteWorkspaceLinkRequest) -> Result<bool, HubError> {
        let from_ws = canonicalize_or_normalize(&req.from_workspace)?;
        let to_ws = canonicalize_or_normalize(&req.to_workspace)?;
        let deleted = self.store.hub().delete_workspace_link(&from_ws, &to_ws)?;
        self.emit_sse(HubSseEvent::WorkspaceLinksUpdated);
        if deleted {
            self.record_audit(
                AuditEvent::operator(ACTION_WORKSPACE_LINK)
                    .workspace(from_ws.clone())
                    .target(TARGET_WORKSPACE, to_ws.clone())
                    .detail("deleted"),
            );
        }
        Ok(deleted)
    }

    pub fn import_blueprint(&self, workspace: &str) -> Result<BlueprintImportResponse, HubError> {
        let ws = canonicalize_or_normalize(workspace)?;
        let resp = import_workspace_blueprint(&self.store, Path::new(&ws))?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: resp.workspace.clone(),
        });
        Ok(resp)
    }

    pub async fn compact_session(
        &self,
        session_id: &str,
        focus: Option<String>,
    ) -> Result<(), HubError> {
        let hub = self.store.hub();
        let owner = hub
            .session_owner(session_id)?
            .ok_or_else(|| HubError::NotFound(format!("hub thread {session_id} not found")))?;
        let sid = SessionId::from(session_id);
        if !self.registry.has_session(&sid) {
            let opened = self
                .opener
                .open_hub_session(&sid, &owner, DEFAULT_RUN_MAX_TURN_SECS)
                .await?;
            self.registry.register_opened(opened);
        }
        self.registry
            .compact_with_focus(&sid, focus)
            .map_err(|err| HubError::Conflict(err.to_string()))
    }

    pub async fn rewind_session(
        &self,
        session_id: &str,
        turn_id: &str,
        scope: meerai_agents::RewindScope,
    ) -> Result<Option<String>, HubError> {
        let hub = self.store.hub();
        let owner = hub
            .session_owner(session_id)?
            .ok_or_else(|| HubError::NotFound(format!("hub thread {session_id} not found")))?;
        let sid = SessionId::from(session_id);
        if !self.registry.has_session(&sid) {
            let opened = self
                .opener
                .open_hub_session(&sid, &owner, DEFAULT_RUN_MAX_TURN_SECS)
                .await?;
            self.registry.register_opened(opened);
        }
        self.registry
            .rewind(&sid, TurnId::from(turn_id), scope)
            .map_err(|err| HubError::Conflict(err.to_string()))
    }

    pub fn owns_session(&self, session_id: &str) -> bool {
        self.store
            .hub()
            .session_owner(session_id)
            .ok()
            .flatten()
            .is_some()
    }

    pub(crate) fn workspace_network_for(
        &self,
        workspace: &str,
    ) -> Option<meerai_store::HubNetworkPolicy> {
        let ws = self
            .store
            .hub()
            .get_workspace_by_path(workspace)
            .ok()
            .flatten();
        Some(effective_workspace_network_policy(ws.as_ref()))
    }

    fn open_live_thread(&self, session_id: &str) -> Result<(SessionId, String), HubError> {
        let hub = self.store.hub();
        let owner = hub
            .session_owner(session_id)?
            .ok_or_else(|| HubError::NotFound(format!("hub thread {session_id} not found")))?;
        Ok((SessionId::from(session_id), owner))
    }

    async fn ensure_live_thread(&self, sid: &SessionId, owner: &str) -> Result<(), HubError> {
        if self.registry.has_session(sid) {
            return Ok(());
        }
        let opened = self
            .opener
            .open_hub_session(sid, owner, DEFAULT_RUN_MAX_TURN_SECS)
            .await?;
        self.registry.register_opened(opened);
        Ok(())
    }

    pub fn cancel_thread(&self, session_id: &str) -> Result<(), HubError> {
        let (sid, _) = self.open_live_thread(session_id)?;
        self.registry
            .cancel_turn(&sid)
            .map_err(|err| HubError::Conflict(err.to_string()))
    }

    pub async fn set_session_sampling(
        &self,
        session_id: &str,
        effort: Option<EffortLevel>,
        temperature: Option<Temperature>,
    ) -> Result<(), HubError> {
        self.set_session_sampling_with_clear(session_id, effort, temperature, false)
            .await
    }

    pub async fn set_session_sampling_with_clear(
        &self,
        session_id: &str,
        effort: Option<EffortLevel>,
        temperature: Option<Temperature>,
        clear_temperature: bool,
    ) -> Result<(), HubError> {
        if effort.is_none() && temperature.is_none() && !clear_temperature {
            return Err(HubError::BadRequest(
                "effort or temperature is required".to_string(),
            ));
        }
        let (sid, owner) = self.open_live_thread(session_id)?;
        self.ensure_live_thread(&sid, &owner).await?;
        self.registry
            .set_sampling_with_clear(&sid, effort, temperature, clear_temperature)
            .map_err(|err| HubError::Conflict(err.to_string()))?;
        let effort_patch = effort.map(|e| Some(e.keyword().to_string()));
        let temp_patch = if clear_temperature {
            Some(None)
        } else {
            temperature.map(|t| Some(t.value()))
        };
        if (effort_patch.is_some() || temp_patch.is_some())
            && let Ok(Some(updated)) = self.store.hub().update_agent(
                &owner,
                &meerai_store::HubAgentPatch {
                    effort: effort_patch,
                    temperature: temp_patch,
                    ..Default::default()
                },
            )
        {
            self.emit_sse(HubSseEvent::AgentUpdated {
                agent: Box::new(updated),
            });
        }
        Ok(())
    }

    pub async fn set_session_model(
        &self,
        session_id: &str,
        provider: &str,
        model: &str,
        sampling: meerai_host::registry::ModelSampling,
    ) -> Result<(), HubError> {
        let provider = provider.trim();
        let model = model.trim();
        if model.is_empty() {
            return Err(HubError::BadRequest("model id is empty".to_string()));
        }
        let (sid, owner) = self.open_live_thread(session_id)?;
        self.ensure_live_thread(&sid, &owner).await?;
        let resolved = self
            .opener
            .select_model(provider, model)
            .await
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        self.registry
            .set_model(
                &sid,
                resolved.provider.clone(),
                resolved.display_model.clone(),
                resolved.command_model,
                resolved.context_window_tokens,
                meerai_host::registry::ModelSampling {
                    effort: sampling.effort,
                    effort_levels: sampling.effort_levels.or(resolved.effort_levels),
                    temperature: sampling.temperature,
                },
            )
            .map_err(|err| HubError::Conflict(err.to_string()))?;
        if let Err(err) = self
            .opener
            .confirm_model_selection(&resolved.provider, &resolved.display_model)
            .await
        {
            eprintln!("meerai-hub: failed to mark llama-cpp model load-on-startup: {err:#}");
        }
        let _ = self.store.hub().update_thread_model(
            session_id,
            &resolved.provider,
            &resolved.display_model,
        );
        if let Ok(Some(mut agent)) = self.store.hub().get_agent(&owner) {
            agent.provider = Some(resolved.provider);
            agent.model = Some(resolved.display_model);
            if let Ok(Some(updated)) = self.store.hub().update_agent(
                &owner,
                &meerai_store::HubAgentPatch {
                    provider: Some(agent.provider.clone()),
                    model: Some(agent.model.clone()),
                    effort: sampling.effort.map(|e| Some(e.keyword().to_string())),
                    temperature: sampling.temperature.map(|t| Some(t.value())),
                    ..Default::default()
                },
            ) {
                self.emit_sse(HubSseEvent::AgentUpdated {
                    agent: Box::new(updated),
                });
            }
        }
        Ok(())
    }

    pub async fn set_session_mode(&self, session_id: &str, mode: &str) -> Result<(), HubError> {
        let (sid, owner) = self.open_live_thread(session_id)?;
        self.ensure_live_thread(&sid, &owner).await?;
        let requested = ApprovalMode::parse(mode)
            .ok_or_else(|| HubError::BadRequest(format!("invalid approval mode: {mode}")))?;
        let agent = self
            .store
            .hub()
            .get_agent(&owner)?
            .ok_or_else(|| HubError::NotFound(format!("agent {owner} not found")))?;
        if agent.role == HubAgentRole::Orchestrator && requested != ApprovalMode::Auto {
            return Err(HubError::BadRequest(
                "orchestrator approval mode is fixed to auto".to_string(),
            ));
        }
        if let Some(ceiling) = ApprovalMode::parse(&agent.approval_mode)
            && !mode_within(requested, ceiling)
        {
            return Err(HubError::Forbidden(format!(
                "mode '{}' exceeds the agent ceiling '{}'",
                requested.label(),
                ceiling.label()
            )));
        }
        self.registry
            .set_approval_mode(&sid, requested)
            .map_err(|err| HubError::Conflict(err.to_string()))?;
        let updated = self.store.hub().update_agent(
            &owner,
            &HubAgentPatch {
                approval_mode: Some(requested.label().to_string()),
                ..Default::default()
            },
        )?;
        if let Some(updated) = updated {
            self.emit_sse(HubSseEvent::AgentUpdated {
                agent: Box::new(updated),
            });
        }
        Ok(())
    }

    pub fn stop_run(&self, run_id: &str) -> Result<HubRun, HubError> {
        let _ = self
            .store
            .hub()
            .get_run(run_id)?
            .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
        let run = self.supervisor.cancel_run(run_id)?;
        self.record_audit(
            AuditEvent::operator(ACTION_RUN_STOP)
                .target(TARGET_RUN, run.id.clone())
                .detail(run.state.as_str()),
        );
        Ok(run)
    }

    pub fn edit_queued_run(&self, run_id: &str, prompt: &str) -> Result<HubRun, HubError> {
        self.supervisor.edit_queued_prompt(run_id, prompt)
    }

    pub fn steer_queued_run(&self, run_id: &str) -> Result<HubRun, HubError> {
        self.supervisor.steer_queued_run(run_id)
    }

    pub async fn amend_run(
        &self,
        run_id: &str,
        mut req: AmendRunRequest,
        ceiling: Option<&HubAgent>,
    ) -> Result<HubRun, HubError> {
        let hub = self.store.hub();
        let run = hub
            .get_run(run_id)?
            .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
        let agent = hub
            .get_agent(&run.agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {} not found", run.agent_id)))?;
        if agent.state != HubAgentState::Active {
            return Err(HubError::Conflict(format!(
                "agent '{}' is {}",
                agent.name,
                agent.state.as_str()
            )));
        }
        check_agent_and_workspace_budget(&self.store, &agent, now_millis())?;
        if let Some(cost) = req.max_cost_usd
            && (!cost.is_finite() || cost < 0.0)
        {
            return Err(HubError::BadRequest(
                "max_cost_usd must be finite and non-negative".to_string(),
            ));
        }
        if let Some(orch) = ceiling {
            if agent.workspace != orch.workspace || agent.role != HubAgentRole::Worker {
                return Err(HubError::Forbidden(
                    "only subordinate runs in the same workspace can be amended".to_string(),
                ));
            }
            if let Some(cap) = orch.max_cost_usd {
                let spent = self.store.usage().cost_by_agent_since(
                    &orch.id,
                    orch.cost_window.window_start_ms(now_millis()),
                )?;
                let remaining = (cap - spent).max(0.0);
                if let Some(requested_budget) = req.max_cost_usd {
                    req.max_cost_usd = Some(requested_budget.max(0.0).min(remaining));
                }
            }
        }
        if !matches!(run.state, HubRunState::Running | HubRunState::Parked) {
            return Err(HubError::Conflict(format!(
                "run {run_id} is not active ({}); use queued-prompt to edit queued work",
                run.state.as_str()
            )));
        }

        let mode = req
            .approval_mode
            .as_deref()
            .map(|raw| {
                let requested = ApprovalMode::parse(raw)
                    .ok_or_else(|| HubError::BadRequest(format!("invalid approval mode: {raw}")))?;
                Ok::<_, HubError>(ceiling.map_or(requested, |orch| {
                    ApprovalMode::parse(&clamp_approval_mode(
                        requested.label(),
                        &orch.approval_mode,
                    ))
                    .unwrap_or(requested)
                }))
            })
            .transpose()?;
        if let Some(mode) = mode
            && agent.role == HubAgentRole::Orchestrator
            && mode != ApprovalMode::Auto
        {
            return Err(HubError::BadRequest(
                "orchestrator approval mode is fixed to auto".to_string(),
            ));
        }
        let steer = req
            .steer
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        self.supervisor.amend_active_run(
            &run,
            steer,
            mode,
            req.max_session_tokens,
            req.max_cost_usd,
        )?;
        let updated = hub
            .get_run(run_id)?
            .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
        self.record_audit(
            AuditEvent::operator(ACTION_RUN_AMEND)
                .workspace(agent.workspace.clone())
                .target(TARGET_RUN, updated.id.clone())
                .detail(format!("{} {}", agent.name, updated.state.as_str())),
        );
        Ok(updated)
    }

    pub async fn continue_run(
        &self,
        run_id: &str,
        req: ContinueRunRequest,
    ) -> Result<HubRun, HubError> {
        self.continue_run_with_depth(run_id, req, 0).await
    }

    pub async fn continue_run_with_depth(
        &self,
        run_id: &str,
        req: ContinueRunRequest,
        caller_chain_depth: u32,
    ) -> Result<HubRun, HubError> {
        let prompt = req.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err(HubError::BadRequest(
                "continuation prompt is empty".to_string(),
            ));
        }
        let next_depth = caller_chain_depth.saturating_add(1);
        if next_depth > self.runtime.max_chain_depth {
            return Err(HubError::Conflict(format!(
                "max_chain_depth ({}) exceeded",
                self.runtime.max_chain_depth
            )));
        }
        let hub = self.store.hub();
        let run = hub
            .get_run(run_id)?
            .ok_or_else(|| HubError::NotFound(format!("run {run_id} not found")))?;
        if !matches!(
            run.state,
            HubRunState::Interrupted | HubRunState::Cancelled | HubRunState::Failed
        ) {
            return Err(HubError::Conflict(format!(
                "only interrupted, cancelled, or failed runs can be continued (got {})",
                run.state.as_str()
            )));
        }
        let agent = hub
            .get_agent(&run.agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {} not found", run.agent_id)))?;
        if agent.state == HubAgentState::Paused {
            return Err(HubError::Conflict(format!(
                "agent '{}' is paused",
                agent.name
            )));
        }

        let sid = SessionId::from(run.session_id.as_str());
        let events = self
            .opener
            .read_session_events(&sid)
            .await
            .unwrap_or_default();
        if last_turn_has_mutating_or_external_calls(&events) {
            let has_note = req
                .inspection_note
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
            if !req.inspected || !has_note {
                return Err(HubError::BadRequest(
                    "run executed write or external tool calls; verify state and set inspected=true with inspection_note before continuing"
                        .to_string(),
                ));
            }
        }

        match agent.state {
            HubAgentState::Active => {
                check_agent_and_workspace_budget(&self.store, &agent, now_millis())?;
                if !self.registry.has_session(&sid) {
                    let opened = self
                        .opener
                        .open_hub_session(&sid, &agent.id, DEFAULT_RUN_MAX_TURN_SECS)
                        .await?;
                    self.registry.register_opened(opened);
                }
                let full_prompt = match req
                    .inspection_note
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(note) => format!("[Inspection note: {note}]\n{prompt}"),
                    None => prompt,
                };
                let next_run = self.supervisor.enqueue_run_with_details(
                    &agent,
                    sid,
                    full_prompt,
                    Vec::new(),
                    HubRunOrigin::Manual,
                    None,
                    run.task_id.clone(),
                    Some(run.id.clone()),
                    next_depth,
                )?;
                if let Some(tid) = next_run.task_id.as_deref() {
                    self.upsert_task(UpsertTaskRequest {
                        id: Some(tid.to_string()),
                        workspace: agent.workspace.clone(),
                        title: String::new(),
                        goal: String::new(),
                        status: Some(HubTaskStatus::InProgress),
                        assigned_agent_id: None,
                        active_run_id: Some(Some(next_run.id.clone())),
                        summary: None,
                    })?;
                }
                self.record_audit(
                    AuditEvent::operator(ACTION_RUN_CONTINUE)
                        .workspace(agent.workspace.clone())
                        .target(TARGET_RUN, next_run.id.clone())
                        .detail(format!("continued from {}", run.id)),
                );
                Ok(next_run)
            }
            HubAgentState::Terminated => {
                let ttl = agent
                    .idle_ttl_secs
                    .filter(|&v| v > 0)
                    .or(Some(self.runtime.default_worker_idle_ttl_secs));
                let replacement = spawn_replacement_worker_from_terminated(
                    &self.store,
                    &self.sse_tx,
                    &self.runtime,
                    &agent,
                    HubAgentLifecycle::Ephemeral,
                    ttl,
                )?;
                if let Err(err) =
                    check_agent_and_workspace_budget(&self.store, &replacement, now_millis())
                {
                    let _ = self
                        .supervisor
                        .terminate_worker(&replacement.id, "budget_exceeded")
                        .await;
                    return Err(err);
                }
                let new_sid = match open_or_create_thread(
                    &self.store,
                    &self.registry,
                    &self.opener,
                    self.data_dir.as_deref(),
                    &replacement,
                    None,
                    DEFAULT_RUN_MAX_TURN_SECS,
                )
                .await
                {
                    Ok(sid) => sid,
                    Err(err) => {
                        let _ = self
                            .supervisor
                            .terminate_worker(&replacement.id, "session_open_failed")
                            .await;
                        return Err(err);
                    }
                };
                let full_prompt = build_respawned_continuation_prompt(
                    &run,
                    &events,
                    &prompt,
                    req.inspection_note.as_deref(),
                );
                let next_run = match self.supervisor.enqueue_run_with_details(
                    &replacement,
                    new_sid,
                    full_prompt,
                    Vec::new(),
                    HubRunOrigin::Manual,
                    None,
                    run.task_id.clone(),
                    Some(run.id.clone()),
                    next_depth,
                ) {
                    Ok(next) => next,
                    Err(err) => {
                        let _ = self
                            .supervisor
                            .terminate_worker(&replacement.id, "continue_enqueue_failed")
                            .await;
                        return Err(err);
                    }
                };
                if let Some(tid) = next_run.task_id.as_deref() {
                    self.upsert_task(UpsertTaskRequest {
                        id: Some(tid.to_string()),
                        workspace: replacement.workspace.clone(),
                        title: String::new(),
                        goal: String::new(),
                        status: Some(HubTaskStatus::InProgress),
                        assigned_agent_id: Some(Some(replacement.id.clone())),
                        active_run_id: Some(Some(next_run.id.clone())),
                        summary: None,
                    })?;
                }
                self.record_audit(
                    AuditEvent::operator(ACTION_RUN_CONTINUE)
                        .workspace(replacement.workspace.clone())
                        .target(TARGET_RUN, next_run.id.clone())
                        .detail(format!("continued from {} via {}", run.id, replacement.id)),
                );
                Ok(next_run)
            }
            HubAgentState::Paused => Err(HubError::Conflict(format!(
                "agent '{}' is paused",
                agent.name
            ))),
        }
    }

    pub async fn follow_worker(
        &self,
        agent_id: &str,
        run_id: Option<&str>,
    ) -> Result<serde_json::Value, HubError> {
        let hub = self.store.hub();
        let agent = hub
            .get_agent(agent_id)?
            .ok_or_else(|| HubError::NotFound(format!("agent {agent_id} not found")))?;
        let requested_run = match run_id {
            Some(id) => Some(
                hub.get_run(id)?
                    .filter(|run| run.agent_id == agent.id)
                    .ok_or_else(|| {
                        HubError::NotFound(format!("run {id} does not belong to agent {agent_id}"))
                    })?,
            ),
            None => None,
        };
        let runs = hub.list_runs(None, Some(&agent.id), 200)?;
        let latest_run = requested_run.as_ref().or(runs.first());
        let session_id = latest_run
            .map(|r| r.session_id.clone())
            .or_else(|| hub.default_thread_for_agent(&agent.id).ok().flatten())
            .ok_or_else(|| HubError::NotFound(format!("no thread for agent {agent_id}")))?;

        let (session_moved_on, next_started_ms) = match requested_run.as_ref() {
            Some(target) => {
                let target_pos = runs.iter().position(|r| r.id == target.id);
                let mut moved = false;
                let mut earliest_next: Option<u64> = None;
                for (idx, candidate) in runs.iter().enumerate() {
                    if candidate.id == target.id || candidate.session_id != target.session_id {
                        continue;
                    }
                    let is_newer = candidate.started_at_ms > target.started_at_ms
                        || target_pos.is_some_and(|pos| idx < pos);
                    if is_newer {
                        moved = true;
                        earliest_next = Some(match earliest_next {
                            Some(prev) => prev.min(candidate.started_at_ms),
                            None => candidate.started_at_ms,
                        });
                    }
                }
                (moved, earliest_next)
            }
            None => (false, None),
        };

        let sid = SessionId::from(session_id.as_str());
        let mut full_text = String::new();
        let logged = self
            .opener
            .read_session_events(&sid)
            .await
            .unwrap_or_default();
        if !logged.is_empty() {
            let scoped_events: Vec<_> =
                if session_moved_on && let Some(target) = requested_run.as_ref() {
                    let upper = target.ended_at_ms.or(next_started_ms).unwrap_or(u64::MAX);
                    logged
                        .into_iter()
                        .filter(|ev| ev.ts_ms >= target.started_at_ms && ev.ts_ms <= upper)
                        .collect()
                } else {
                    let last_turn_start = logged
                        .iter()
                        .rposition(|ev| matches!(ev.event, SessionEvent::TurnStarted { .. }));
                    match last_turn_start {
                        Some(idx) => logged.into_iter().skip(idx).collect(),
                        None => logged,
                    }
                };
            let replayed = replay_from_events(&scoped_events);
            if let Some(last) = replayed.iter().rev().find_map(|entry| match entry {
                ReplayEntry::Assistant { text, .. } if !text.trim().is_empty() => {
                    Some(text.as_str())
                }
                _ => None,
            }) {
                full_text = last.to_string();
            }
        }
        if !session_moved_on
            && full_text.is_empty()
            && let Some(detail) = self.registry.session_detail(&sid)
        {
            full_text = detail
                .entries
                .iter()
                .rev()
                .find_map(|entry| match entry {
                    LiveEntry::Assistant { text, .. } if !text.trim().is_empty() => {
                        Some(text.clone())
                    }
                    _ => None,
                })
                .unwrap_or(detail.streaming_text);
        }

        let max_chars = self.runtime.report_max_chars;
        let total_chars = full_text.chars().count();
        let truncated = total_chars > max_chars;
        let tail = if truncated {
            let skip = total_chars.saturating_sub(max_chars);
            full_text.chars().skip(skip).collect()
        } else {
            full_text
        };

        Ok(serde_json::json!({
            "agent_id": agent.id,
            "session_id": session_id,
            "run_id": latest_run.map(|r| r.id.clone()),
            "run_state": latest_run.map(|r| r.state.as_str()),
            "session_moved_on": session_moved_on,
            "total_chars": total_chars,
            "truncated": truncated,
            "tail": tail,
        }))
    }

    pub async fn wait_for_worker_run(
        &self,
        orchestrator_session_id: Option<&str>,
        agent_id: &str,
        run_id: &str,
        timeout_secs: u64,
    ) -> Result<serde_json::Value, HubError> {
        let is_terminal = |state: HubRunState| {
            matches!(
                state,
                HubRunState::Done
                    | HubRunState::Failed
                    | HubRunState::Cancelled
                    | HubRunState::Interrupted
            )
        };
        let hub = self.store.hub();
        let initial = hub
            .get_run(run_id)?
            .filter(|run| run.agent_id == agent_id)
            .ok_or_else(|| {
                HubError::NotFound(format!("run {run_id} does not belong to agent {agent_id}"))
            })?;

        let is_orch_actionable_park = |run: &HubRun| {
            run.state == HubRunState::Parked
                && matches!(
                    run.parked_reason,
                    Some(
                        meerai_store::HubParkedReason::Question
                            | meerai_store::HubParkedReason::Permission
                            | meerai_store::HubParkedReason::Env
                    )
                )
        };
        let clamped_timeout = timeout_secs.clamp(5, 1_800);
        let mut timed_out = false;
        let mut parked_early: Option<String> = None;

        if is_orch_actionable_park(&initial) {
            parked_early = initial.parked_reason.map(|r| r.as_str().to_string());
        } else if !is_terminal(initial.state) {
            let mut rx = self.subscribe_sse();
            let park_sid = orchestrator_session_id
                .map(SessionId::from)
                .filter(|sid| self.supervisor.active_run_id(sid).is_some());
            let mut guard = park_sid.map(|sid| {
                let token = meerai_store::new_hub_thread_key().unwrap_or_default();
                let wait_key = format!("worker:{run_id}:{token}");
                self.supervisor.park_for_wait(
                    &sid,
                    meerai_store::HubParkedReason::Worker,
                    &wait_key,
                    format!("waiting for worker run {run_id}"),
                );
                WorkerWaitGuard {
                    runner: self,
                    session_id: sid,
                    wait_key,
                    armed: true,
                }
            });

            if let Ok(Some(cur)) = hub.get_run(run_id) {
                if is_orch_actionable_park(&cur) {
                    parked_early = cur.parked_reason.map(|r| r.as_str().to_string());
                } else if !is_terminal(cur.state) {
                    let deadline = tokio::time::Instant::now()
                        + std::time::Duration::from_secs(clamped_timeout);
                    loop {
                        let remaining =
                            deadline.saturating_duration_since(tokio::time::Instant::now());
                        if remaining.is_zero() {
                            timed_out = true;
                            break;
                        }
                        match tokio::time::timeout(remaining, rx.recv()).await {
                            Ok(Ok(HubSseEvent::RunUpdated { run })) if run.id == run_id => {
                                if is_terminal(run.state) {
                                    break;
                                }
                                if is_orch_actionable_park(&run) {
                                    parked_early =
                                        run.parked_reason.map(|r| r.as_str().to_string());
                                    break;
                                }
                            }
                            Ok(Ok(_)) => continue,
                            Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => {
                                if let Ok(Some(cur)) = hub.get_run(run_id) {
                                    if is_terminal(cur.state) {
                                        break;
                                    }
                                    if is_orch_actionable_park(&cur) {
                                        parked_early =
                                            cur.parked_reason.map(|r| r.as_str().to_string());
                                        break;
                                    }
                                }
                            }
                            Ok(Err(tokio::sync::broadcast::error::RecvError::Closed)) => {
                                if !hub
                                    .get_run(run_id)?
                                    .is_some_and(|run| is_terminal(run.state))
                                {
                                    timed_out = true;
                                }
                                break;
                            }
                            Err(_) => {
                                if !hub
                                    .get_run(run_id)?
                                    .is_some_and(|run| is_terminal(run.state))
                                {
                                    timed_out = true;
                                }
                                break;
                            }
                        }
                    }
                }
            }

            if let Some(mut wait_guard) = guard.take() {
                wait_guard.disarm();
                if let Some(resume_rx) = self
                    .supervisor
                    .release_wait(&wait_guard.session_id, &wait_guard.wait_key)
                {
                    let _ = resume_rx.await;
                }
            }
        }

        let mut report = self.follow_worker(agent_id, Some(run_id)).await?;
        if let Some(obj) = report.as_object_mut() {
            obj.insert("timed_out".to_string(), serde_json::json!(timed_out));
            if let Some(reason) = parked_early {
                obj.insert("parked".to_string(), serde_json::json!(true));
                obj.insert("parked_reason".to_string(), serde_json::json!(reason));
            }
        }
        Ok(report)
    }

    pub fn observe_workspace(&self, workspace: &str) -> Result<serde_json::Value, HubError> {
        let hub = self.store.hub();
        let ws = canonicalize_or_normalize(workspace)?;
        let agents = hub.list_agents(Some(&ws))?;
        let tasks = hub.list_tasks(&ws)?;
        let runs = hub.list_runs(Some(&ws), None, 20)?;
        let triggers = self.list_triggers(Some(&ws), None)?;

        let summary = serde_json::json!({
            "total_agents": agents.len(),
            "active_agents": agents.iter().filter(|a| a.state == HubAgentState::Active).count(),
            "running_runs": runs.iter().filter(|r| r.state == HubRunState::Running).count(),
            "queued_runs": runs.iter().filter(|r| r.state == HubRunState::Queued).count(),
            "parked_runs": runs.iter().filter(|r| r.state == HubRunState::Parked).count(),
            "failed_runs": runs
                .iter()
                .filter(|r| r.state == HubRunState::Failed && r.dismissed_at_ms.is_none())
                .count(),
            "open_tasks": tasks
                .iter()
                .filter(|t| matches!(
                    t.status,
                    HubTaskStatus::Open | HubTaskStatus::InProgress | HubTaskStatus::Blocked
                ))
                .count(),
        });

        let compact_agents: Vec<_> = agents
            .into_iter()
            .map(|a| {
                serde_json::json!({
                    "id": a.id,
                    "name": a.name,
                    "role": a.role,
                    "worker_type": a.worker_type,
                    "lifecycle": a.lifecycle,
                    "idle_ttl_secs": a.idle_ttl_secs,
                    "state": a.state,
                    "tool_profile": a.tool_profile,
                    "approval_mode": a.approval_mode,
                    "workspace_isolation": a.workspace_isolation,
                    "notify_manager": a.notify_manager,
                    "model": a.model,
                    "max_cost_usd": a.max_cost_usd,
                })
            })
            .collect();

        let compact_tasks: Vec<_> = tasks
            .into_iter()
            .map(|t| {
                serde_json::json!({
                    "id": t.id,
                    "title": t.title,
                    "status": t.status,
                    "assigned_agent_id": t.assigned_agent_id,
                    "active_run_id": t.active_run_id,
                    "goal": collapse_snippet(&t.goal, 240),
                    "summary": t.summary.as_deref().map(|s| collapse_snippet(s, 240)),
                })
            })
            .collect();

        let compact_runs: Vec<_> = runs
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "id": r.id,
                    "agent_id": r.agent_id,
                    "session_id": r.session_id,
                    "origin": r.origin,
                    "state": r.state,
                    "parked_reason": r.parked_reason,
                    "task_id": r.task_id,
                    "parent_run_id": r.parent_run_id,
                    "started_at_ms": r.started_at_ms,
                    "ended_at_ms": r.ended_at_ms,
                    "est_cost_usd": r.est_cost_usd,
                    "error": r.error.as_deref().map(|s| collapse_snippet(s, 240)),
                    "prompt": collapse_snippet(&r.prompt, 160),
                })
            })
            .collect();

        let compact_triggers: Vec<_> = triggers
            .into_iter()
            .map(|t| {
                serde_json::json!({
                    "id": t.id,
                    "agent_id": t.agent_id,
                    "target_worker_type": t.target_worker_type,
                    "kind": t.kind,
                    "enabled": t.enabled,
                    "spec": t.spec,
                    "timezone": t.timezone,
                    "next_fire_ms": t.next_fire_ms,
                    "prompt": collapse_snippet(&t.prompt, 160),
                })
            })
            .collect();

        Ok(serde_json::json!({
            "workspace": ws,
            "summary": summary,
            "agents": compact_agents,
            "tasks": compact_tasks,
            "runs": compact_runs,
            "triggers": compact_triggers,
        }))
    }

    pub async fn message_orchestrator(
        &self,
        from_workspace: &str,
        target_workspace: &str,
        subject: &str,
        message: &str,
        caller_chain_depth: u32,
    ) -> Result<HubRun, HubError> {
        let from_ws = canonicalize_or_normalize(from_workspace)?;
        let to_ws = canonicalize_or_normalize(target_workspace)?;
        if from_ws == to_ws {
            return Err(HubError::BadRequest(
                "target_workspace must differ from caller workspace".to_string(),
            ));
        }
        let hub = self.store.hub();
        if !hub.is_workspace_link_enabled(&from_ws, &to_ws)? {
            return Err(HubError::Forbidden(format!(
                "no enabled workspace link from {from_ws} to {to_ws}"
            )));
        }
        if caller_chain_depth.saturating_add(1) > self.runtime.max_chain_depth {
            return Err(HubError::Conflict(format!(
                "max_chain_depth ({}) exceeded",
                self.runtime.max_chain_depth
            )));
        }
        let clipped: String = message
            .chars()
            .take(self.runtime.report_max_chars)
            .collect();
        let source = format!("workspace:{from_ws}");
        let screened = screen_untrusted_text(&source, &clipped);
        let subj = subject.trim();
        let formatted = if subj.is_empty() {
            format!("[Message from orchestrator at {from_ws}]\n{screened}")
        } else {
            format!("[Message from orchestrator at {from_ws} | subject: {subj}]\n{screened}")
        };
        let delivered = self
            .supervisor
            .record_signal_and_deliver(
                &to_ws,
                None,
                caller_chain_depth.saturating_add(1),
                meerai_store::HubSignalKind::OrchestratorMessage,
                &formatted,
            )
            .await;
        match delivered {
            Some(run) => Ok(run),
            None => {
                let pending = self.store.hub_signals().count_pending(&to_ws).unwrap_or(0);
                if pending > 0 {
                    Err(HubError::Conflict(format!(
                        "message queued for workspace {to_ws}; its orchestrator is busy or held"
                    )))
                } else {
                    Err(HubError::NotFound(format!(
                        "no active orchestrator in workspace {to_ws}"
                    )))
                }
            }
        }
    }
}

pub(crate) fn clamp_approval_mode(requested: &str, ceiling: &str) -> String {
    let rank = |raw: &str| match raw.trim().to_ascii_lowercase().as_str() {
        "plan" => 0u8,
        "ask" => 1,
        "auto" => 2,
        _ => 1,
    };
    match rank(requested).min(rank(ceiling)) {
        0 => "plan".to_string(),
        2 => "auto".to_string(),
        _ => "ask".to_string(),
    }
}

pub(crate) fn resolve_agent_effective_provider_model(
    store: &Store,
    agent: &HubAgent,
) -> (Option<String>, Option<String>) {
    let ws = store
        .hub()
        .get_workspace_by_path(&agent.workspace)
        .ok()
        .flatten();
    let agent_provider = agent
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ws_provider = ws
        .as_ref()
        .and_then(|w| w.orchestrator_provider.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let provider = agent_provider.or(ws_provider).map(ToOwned::to_owned);

    let agent_model = agent
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ws_model = ws
        .as_ref()
        .and_then(|w| w.orchestrator_model.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| agent_provider.is_none() || agent_provider == ws_provider);
    let model = agent_model.or(ws_model).map(ToOwned::to_owned);
    (provider, model)
}

pub(crate) fn normalize_effort(raw: Option<&str>) -> Result<Option<String>, HubError> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let parsed = if trimmed.eq_ignore_ascii_case("extra high") {
        Some(EffortLevel::ExtraHigh)
    } else {
        EffortLevel::parse(trimmed)
    };
    parsed
        .map(|level| Some(level.keyword().to_string()))
        .ok_or_else(|| {
            HubError::BadRequest(format!(
                "invalid effort '{trimmed}': expected low, medium, high, xhigh, or max"
            ))
        })
}

pub(crate) fn normalize_temperature(raw: Option<f32>) -> Result<Option<f32>, HubError> {
    let Some(value) = raw else {
        return Ok(None);
    };
    if !value.is_finite() || !(0.0..=2.0).contains(&value) {
        return Err(HubError::BadRequest(format!(
            "invalid temperature {value}: expected a finite value between 0.0 and 2.0"
        )));
    }
    Ok(Some(value))
}

pub(crate) fn resolve_agent_effective_sampling(
    store: &Store,
    agent: &HubAgent,
) -> (Option<String>, Option<f32>) {
    let ws = store
        .hub()
        .get_workspace_by_path(&agent.workspace)
        .ok()
        .flatten();
    let effort = agent
        .effort
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            ws.as_ref()
                .and_then(|w| w.default_effort.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        });
    let temperature = agent
        .temperature
        .or_else(|| ws.as_ref().and_then(|w| w.default_temperature));
    (effort, temperature)
}

pub(crate) fn sync_thread_model(
    opener: &dyn meerai_host::SessionOpener,
    registry: &meerai_host::SessionRegistry,
    sid: &SessionId,
    provider: &str,
    model: Option<&str>,
) {
    let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) else {
        return;
    };
    let Ok(selection) = opener.resolve_model_selection(provider, model) else {
        return;
    };
    let _ = registry.set_model(
        sid,
        selection.provider,
        selection.display_model,
        selection.command_model,
        selection.context_window_tokens,
        meerai_host::registry::ModelSampling {
            effort: None,
            effort_levels: selection.effort_levels,
            temperature: None,
        },
    );
}

fn mode_within(requested: ApprovalMode, ceiling: ApprovalMode) -> bool {
    let rank = |mode: ApprovalMode| match mode {
        ApprovalMode::Plan => 0u8,
        ApprovalMode::Ask => 1,
        ApprovalMode::Auto => 2,
    };
    rank(requested) <= rank(ceiling)
}

fn tail_snippet(text: &str, max_chars: usize) -> String {
    let collapsed = collapse_snippet(text, usize::MAX);
    let total = collapsed.chars().count();
    if total <= max_chars {
        return collapsed;
    }
    let skip = total.saturating_sub(max_chars.saturating_sub(1));
    let tail: String = collapsed.chars().skip(skip).collect();
    format!("…{tail}")
}

pub(crate) fn title_from_prompt(prompt: &str) -> String {
    let flat = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut title = String::new();
    for (words, word) in flat.split(' ').enumerate() {
        if words == 8 || title.chars().count() + word.chars().count() > 60 {
            break;
        }
        if !title.is_empty() {
            title.push(' ');
        }
        title.push_str(word);
    }
    let trimmed = title.trim();
    if trimmed.is_empty() {
        "New thread".to_owned()
    } else if flat.chars().count() > trimmed.chars().count() {
        format!("{trimmed}…")
    } else {
        trimmed.to_owned()
    }
}

fn canonicalize_or_normalize(workspace: &str) -> Result<String, HubError> {
    let path = Path::new(workspace);
    if path.exists() {
        canonicalize_workspace(path).map_err(|err| HubError::BadRequest(err.to_string()))
    } else {
        let trimmed = workspace.trim().trim_end_matches(['/', '\\']);
        if trimmed.is_empty() {
            Err(HubError::BadRequest("workspace path is empty".to_string()))
        } else {
            Ok(trimmed.to_string())
        }
    }
}

fn last_turn_has_mutating_or_external_calls(events: &[meerai_session::LoggedEvent]) -> bool {
    let start_idx = events
        .iter()
        .rposition(|item| matches!(item.event, SessionEvent::TurnStarted { .. }))
        .unwrap_or(0);
    events[start_idx..].iter().any(|item| match &item.event {
        SessionEvent::ToolCall { name, .. } => !is_read_only_tool_name(name),
        _ => false,
    })
}

fn is_read_only_tool_name(name: &str) -> bool {
    matches!(
        name,
        "code-read_file"
            | "code-list_dir"
            | "code-grep"
            | "code-glob"
            | "read_file"
            | "list_dir"
            | "grep"
            | "glob"
            | "retrieval-repo_map"
            | "lsp-go_to_definition"
            | "lsp-find_references"
            | "lsp-get_diagnostics"
            | "memory-search"
            | "history-search"
            | "history-get"
            | "skill-load"
            | "hub-observe"
            | "hub-follow"
            | "hub-task_list"
    )
}

fn tag_replayed_hub_entries(entries: &mut [LiveEntry], runs: &[HubRun]) {
    for entry in entries.iter_mut() {
        let LiveEntry::User { text, source, .. } = entry else {
            continue;
        };
        if source.is_some() {
            continue;
        }
        let trimmed = text.trim();
        let matched = runs
            .iter()
            .find(|run| run.prompt.trim() == trimmed)
            .map(|run| match run.origin {
                HubRunOrigin::Manual => PromptSourceKind::User,
                HubRunOrigin::Chain => PromptSourceKind::Chain,
                HubRunOrigin::Schedule => PromptSourceKind::Schedule,
                HubRunOrigin::Webhook => PromptSourceKind::Webhook,
            });
        if let Some(kind) = matched {
            if kind != PromptSourceKind::User {
                *source = Some(kind);
            }
            continue;
        }
        if (trimmed.starts_with("Worker '") && trimmed.contains("transitioned ("))
            || trimmed.starts_with("stalled: ")
            || trimmed.starts_with("hub_restarted: ")
        {
            *source = Some(PromptSourceKind::Chain);
        }
    }
}

fn needs_non_readonly_profile(kind: HubPermissionRequestKind, level: &str) -> bool {
    match kind {
        HubPermissionRequestKind::Mcp => !level.eq_ignore_ascii_case("deny"),
        HubPermissionRequestKind::WorkingDir => {
            matches!(
                meerai_store::HubDirAccess::parse(level),
                Ok(meerai_store::HubDirAccess::ReadWrite)
            )
        }
        HubPermissionRequestKind::Subagent | HubPermissionRequestKind::Tool => {
            !level.eq_ignore_ascii_case("deny")
        }
        HubPermissionRequestKind::Network => true,
        HubPermissionRequestKind::Binary => false,
    }
}

fn adjust_worker_profile_for_grant(
    worker: &HubAgent,
    orch: &HubAgent,
    kind: HubPermissionRequestKind,
    level: &str,
) -> (HubToolProfile, String) {
    let mut profile = worker.tool_profile;
    let mut mode = worker.approval_mode.clone();
    if needs_non_readonly_profile(kind, level) {
        if profile == HubToolProfile::Readonly {
            profile = crate::tools::clamp_tool_profile(HubToolProfile::Full, orch.tool_profile);
        }
        if mode.eq_ignore_ascii_case("plan") {
            mode = clamp_approval_mode("ask", &orch.approval_mode);
        }
    }
    (profile, mode)
}

fn widen_agent_profile_for_operator_grant(
    agent: &HubAgent,
    kind: HubPermissionRequestKind,
    level: &str,
) -> (HubToolProfile, String) {
    let mut profile = agent.tool_profile;
    let mut mode = if agent.role == HubAgentRole::Orchestrator {
        "auto".to_string()
    } else {
        agent.approval_mode.clone()
    };
    if needs_non_readonly_profile(kind, level) {
        if profile == HubToolProfile::Readonly {
            profile = HubToolProfile::Full;
        }
        if mode.eq_ignore_ascii_case("plan") && agent.role != HubAgentRole::Orchestrator {
            mode = "ask".to_string();
        }
    }
    (profile, mode)
}

pub(crate) fn list_workspace_cron_triggers(
    store: &Store,
    workspace: &str,
) -> Result<Vec<HubTrigger>, HubError> {
    let ws_path = Path::new(workspace);
    let Ok(Some(cfg)) = load_workspace_config(ws_path) else {
        return Ok(Vec::new());
    };
    if cfg.crons.is_empty() {
        return Ok(Vec::new());
    }
    let agents = store.hub().list_agents(Some(workspace))?;
    let runtime_map = load_cron_runtime_map(store)?;
    let mut out = Vec::with_capacity(cfg.crons.len());
    for cron in cfg.crons {
        let agent_id = agents
            .iter()
            .find(|a| a.id == cron.agent || a.name == cron.agent)
            .map(|a| a.id.clone())
            .unwrap_or_else(|| cron.agent.clone());
        let next_fire_ms = runtime_map
            .get(&cron_runtime_key(workspace, &cron.id))
            .and_then(|state| state.next_fire_ms);
        out.push(HubTrigger {
            id: cron.id,
            agent_id,
            workspace: Some(workspace.to_string()),
            target_worker_type: cron.worker_type,
            kind: HubTriggerKind::Schedule,
            spec: cron.spec,
            timezone: cron.timezone,
            auth_mode: HubWebhookAuthMode::Bearer,
            prompt: cron.prompt,
            enabled: cron.enabled,
            next_fire_ms,
            created_at_ms: 0,
            updated_at_ms: 0,
        });
    }
    Ok(out)
}

fn find_cron_trigger(store: &Store, id: &str) -> Result<Option<(String, HubTrigger)>, HubError> {
    for ws in store.hub().list_workspaces()? {
        for trigger in list_workspace_cron_triggers(store, &ws)? {
            if trigger.id == id {
                return Ok(Some((ws, trigger)));
            }
        }
    }
    Ok(None)
}

pub(crate) fn upsert_cron_trigger_in_config(
    store: &Store,
    workspace: &str,
    cron: WorkspaceCronConfig,
    next_fire_ms: Option<u64>,
) -> Result<HubTrigger, HubError> {
    let ws_path = Path::new(workspace);
    let was_trusted = matches!(
        crate::workspace_config::workspace_crons_trust_state(ws_path, Some(store)),
        crate::discovery::TrustState::Trusted | crate::discovery::TrustState::Absent
    );
    let mut cfg = load_workspace_config(ws_path)
        .map_err(|err| HubError::BadRequest(format!("invalid .meerai/config.jsonc: {err:#}")))?
        .unwrap_or_default();
    if let Some(existing) = cfg.crons.iter_mut().find(|c| c.id == cron.id) {
        *existing = cron.clone();
    } else {
        cfg.crons.push(cron.clone());
    }
    save_workspace_config(ws_path, &cfg).map_err(HubError::Internal)?;
    if was_trusted {
        trust_workspace_crons_in_store(ws_path, store).map_err(HubError::Internal)?;
    }

    let mut runtime_map = load_cron_runtime_map(store)?;
    runtime_map.insert(
        cron_runtime_key(workspace, &cron.id),
        CronRuntimeState { next_fire_ms },
    );
    save_cron_runtime_map(store, &runtime_map)?;

    let agents = store.hub().list_agents(Some(workspace))?;
    let agent_id = agents
        .iter()
        .find(|a| a.id == cron.agent || a.name == cron.agent)
        .map(|a| a.id.clone())
        .unwrap_or(cron.agent);
    Ok(HubTrigger {
        id: cron.id,
        agent_id,
        workspace: Some(workspace.to_string()),
        target_worker_type: cron.worker_type,
        kind: HubTriggerKind::Schedule,
        spec: cron.spec,
        timezone: cron.timezone,
        auth_mode: HubWebhookAuthMode::Bearer,
        prompt: cron.prompt,
        enabled: cron.enabled,
        next_fire_ms,
        created_at_ms: 0,
        updated_at_ms: now_millis(),
    })
}

fn set_cron_enabled_in_config(
    store: &Store,
    workspace: &str,
    cron_id: &str,
    enabled: bool,
    next_fire_ms: Option<u64>,
) -> Result<Option<HubTrigger>, HubError> {
    let ws_path = Path::new(workspace);
    let was_trusted = matches!(
        crate::workspace_config::workspace_crons_trust_state(ws_path, Some(store)),
        crate::discovery::TrustState::Trusted | crate::discovery::TrustState::Absent
    );
    let Some(mut cfg) = load_workspace_config(ws_path)
        .map_err(|err| HubError::BadRequest(format!("invalid .meerai/config.jsonc: {err:#}")))?
    else {
        return Ok(None);
    };
    let Some(cron) = cfg.crons.iter_mut().find(|c| c.id == cron_id) else {
        return Ok(None);
    };
    cron.enabled = enabled;
    let updated_cron = cron.clone();
    save_workspace_config(ws_path, &cfg).map_err(HubError::Internal)?;
    if was_trusted {
        trust_workspace_crons_in_store(ws_path, store).map_err(HubError::Internal)?;
    }

    let mut runtime_map = load_cron_runtime_map(store)?;
    let key = cron_runtime_key(workspace, cron_id);
    let effective_next =
        next_fire_ms.or_else(|| runtime_map.get(&key).and_then(|s| s.next_fire_ms));
    runtime_map.insert(
        key,
        CronRuntimeState {
            next_fire_ms: effective_next,
        },
    );
    save_cron_runtime_map(store, &runtime_map)?;

    let agents = store.hub().list_agents(Some(workspace))?;
    let agent_id = agents
        .iter()
        .find(|a| a.id == updated_cron.agent || a.name == updated_cron.agent)
        .map(|a| a.id.clone())
        .unwrap_or(updated_cron.agent);
    Ok(Some(HubTrigger {
        id: updated_cron.id,
        agent_id,
        workspace: Some(workspace.to_string()),
        target_worker_type: updated_cron.worker_type,
        kind: HubTriggerKind::Schedule,
        spec: updated_cron.spec,
        timezone: updated_cron.timezone,
        auth_mode: HubWebhookAuthMode::Bearer,
        prompt: updated_cron.prompt,
        enabled: updated_cron.enabled,
        next_fire_ms: effective_next,
        created_at_ms: 0,
        updated_at_ms: now_millis(),
    }))
}

pub(crate) struct SpawnWorkerRequest {
    pub workspace: String,
    pub worker_type: String,
    pub lifecycle: HubAgentLifecycle,
    pub idle_ttl_secs: Option<u64>,
    pub instructions_extra: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub max_cost_usd: Option<f64>,
    pub workspace_isolation: Option<HubWorkspaceIsolation>,
}

pub(crate) fn effective_workspace_network_policy(
    ws: Option<&meerai_store::HubWorkspace>,
) -> meerai_store::HubNetworkPolicy {
    ws.and_then(|w| w.network_policy.clone())
        .unwrap_or_else(meerai_store::HubNetworkPolicy::default_trusted)
}

pub(crate) fn spawn_worker_for_type(
    store: &Store,
    sse_tx: &broadcast::Sender<HubSseEvent>,
    runtime: &HubRuntimeConfig,
    req: SpawnWorkerRequest,
) -> Result<HubAgent, HubError> {
    let canonical = canonicalize_workspace(Path::new(&req.workspace))
        .map_err(|err| HubError::BadRequest(err.to_string()))?;
    let spec = crate::templates::resolve_worker_type_spec(Path::new(&canonical), &req.worker_type)
        .ok_or_else(|| {
            HubError::BadRequest(format!("unknown worker_type '{}'", req.worker_type))
        })?;
    let hub = store.hub();
    let existing_workers = hub
        .list_agents(Some(&canonical))?
        .into_iter()
        .filter(|a| a.role == HubAgentRole::Worker)
        .count();
    if existing_workers >= runtime.max_workers {
        return Err(HubError::Conflict(format!(
            "workspace worker limit reached ({existing_workers} / {})",
            runtime.max_workers
        )));
    }
    let workspace_orch = hub.active_orchestrator_for_workspace(&canonical)?;
    let ws_record = hub.get_workspace_by_path(&canonical)?;
    let workspace_dirs = ws_record
        .as_ref()
        .map(|ws| ws.dirs.clone())
        .unwrap_or_default();
    let ws_net = Some(effective_workspace_network_policy(ws_record.as_ref()));
    let (tool_profile, approval_mode) = if let Some(orch) = workspace_orch.as_ref() {
        let profile = crate::tools::clamp_tool_profile(spec.tool_profile, orch.tool_profile);
        let requested_mode = if profile == HubToolProfile::Readonly {
            "ask"
        } else {
            spec.approval_mode.as_str()
        };
        let mode = clamp_approval_mode_str(requested_mode, &orch.approval_mode);
        (profile, mode)
    } else {
        let mode = if spec.tool_profile == HubToolProfile::Readonly {
            "ask".to_string()
        } else {
            spec.approval_mode.clone()
        };
        (spec.tool_profile, mode)
    };
    let cap_template_id = if spec.builtin {
        spec.id.as_str()
    } else {
        "implementer"
    };
    let requested_caps = crate::permissions::default_capabilities_for_template_with_mode(
        cap_template_id,
        &canonical,
        &approval_mode,
    );
    let capabilities = Some(match workspace_orch.as_ref() {
        Some(orch) => clamp_worker_capabilities_with_workspace_network(
            &requested_caps,
            orch,
            &workspace_dirs,
            ws_net,
            tool_profile,
            &approval_mode,
        ),
        None => clamp_worker_capabilities_for_workspace_with_network(
            &requested_caps,
            &canonical,
            &workspace_dirs,
            ws_net,
            tool_profile,
            &approval_mode,
        ),
    });
    let instructions = match req
        .instructions_extra
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(extra) => format!("{}\n\n{extra}", spec.instructions),
        None => spec.instructions.clone(),
    };
    let raw_key = meerai_store::new_hub_thread_key()?;
    let short_id: String = raw_key
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(8)
        .collect();
    let name = format!("{}-{short_id}", spec.id);
    let idle_ttl_secs = match req.lifecycle {
        HubAgentLifecycle::Scheduled => Some(0),
        HubAgentLifecycle::Ephemeral => req
            .idle_ttl_secs
            .or(Some(runtime.default_worker_idle_ttl_secs)),
        HubAgentLifecycle::Orchestrator => None,
    };
    let requested_budget = req.max_cost_usd.filter(|v| v.is_finite() && *v >= 0.0);
    let max_cost_usd = match (
        requested_budget,
        workspace_orch.as_ref().and_then(|o| o.max_cost_usd),
    ) {
        (Some(requested), Some(ceil)) => Some(requested.min(ceil)),
        (Some(requested), None) => Some(requested),
        (None, Some(ceil)) => Some(ceil),
        (None, None) => None,
    };
    let clean_provider = req
        .provider
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| spec.provider.clone());
    let clean_model = req
        .model
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| spec.model.clone());
    let agent = hub.create_agent(&NewHubAgent {
        name,
        workspace: canonical.clone(),
        role: HubAgentRole::Worker,
        worker_type: Some(spec.id.clone()),
        lifecycle: req.lifecycle,
        state: HubAgentState::Active,
        idle_ttl_secs,
        managed_by: workspace_orch.as_ref().map(|o| o.id.clone()),
        agent_definition: Some(spec.id.clone()),
        instructions: Some(instructions),
        provider: clean_provider,
        model: clean_model,
        approval_mode,
        tool_profile,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities,
        workspace_isolation: req.workspace_isolation.unwrap_or(spec.workspace_isolation),
        notify_manager: spec.notify_manager,
        run_deadline_secs: DEFAULT_DEADLINE_SECS,
        max_cost_usd,
        cost_window: workspace_orch
            .as_ref()
            .map(|o| o.cost_window)
            .unwrap_or(HubCostWindow::Lifetime),
        max_concurrency: None,
        effort: spec.effort.clone(),
        temperature: spec.temperature,
    })?;
    let _ = sse_tx.send(HubSseEvent::AgentUpdated {
        agent: Box::new(agent.clone()),
    });
    let _ = store.hub_audit().append(meerai_store::NewHubAuditEntry {
        workspace: Some(canonical),
        actor_kind: meerai_store::HubAuditActorKind::System,
        actor_id: workspace_orch.map(|o| o.id),
        action: ACTION_WORKER_SPAWN.to_string(),
        target_kind: Some(TARGET_AGENT.to_string()),
        target_id: Some(agent.id.clone()),
        outcome: meerai_store::HubAuditOutcome::Allowed,
        detail: Some(format!("{} ({})", spec.id, agent.lifecycle.as_str())),
        source_ip: None,
    });
    Ok(agent)
}

fn strip_hex_suffix(name: &str) -> &str {
    if let Some((base, suffix)) = name.rsplit_once('-')
        && !base.is_empty()
        && suffix.len() == 8
        && suffix.chars().all(|c| c.is_ascii_hexdigit())
    {
        base
    } else {
        name
    }
}

fn build_respawned_continuation_prompt(
    run: &HubRun,
    events: &[meerai_session::LoggedEvent],
    prompt: &str,
    inspection_note: Option<&str>,
) -> String {
    const MAX_PRIOR_PROGRESS_CHARS: usize = 2_000;
    let mut sections = Vec::new();
    if let Some(note) = inspection_note.map(str::trim).filter(|s| !s.is_empty()) {
        sections.push(format!("[Inspection note: {note}]"));
    }
    let orig = run.prompt.trim();
    if !orig.is_empty() {
        sections.push(format!("Original task:\n{orig}"));
    }
    if let Some(err) = run
        .error
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        sections.push(format!(
            "Previous run ended ({}): {err}",
            run.state.as_str()
        ));
    }
    let last_assistant = events.iter().rev().find_map(|entry| {
        if let SessionEvent::AssistantMessage { content, .. } = &entry.event {
            let parts: Vec<&str> = content
                .iter()
                .filter_map(|block| match block {
                    ContentBlock::Text(text) if !text.trim().is_empty() => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        } else {
            None
        }
    });
    if let Some(text) = last_assistant {
        let total_chars = text.chars().count();
        let excerpt = if total_chars > MAX_PRIOR_PROGRESS_CHARS {
            let start_byte = text
                .char_indices()
                .nth(total_chars - MAX_PRIOR_PROGRESS_CHARS)
                .map_or(0, |(idx, _)| idx);
            format!("...{}", &text[start_byte..])
        } else {
            text
        };
        sections.push(format!("Prior progress:\n{excerpt}"));
    }
    sections.push(format!("Continuation instructions:\n{prompt}"));
    sections.join("\n\n")
}

pub(crate) fn spawn_replacement_worker_from_terminated(
    store: &Store,
    sse_tx: &broadcast::Sender<HubSseEvent>,
    runtime: &HubRuntimeConfig,
    terminated: &HubAgent,
    lifecycle: HubAgentLifecycle,
    idle_ttl_secs: Option<u64>,
) -> Result<HubAgent, HubError> {
    if terminated.role != HubAgentRole::Worker {
        return Err(HubError::Conflict(format!(
            "agent '{}' is terminated",
            terminated.name
        )));
    }
    let canonical = canonicalize_workspace(Path::new(&terminated.workspace))
        .map_err(|err| HubError::BadRequest(err.to_string()))?;
    let hub = store.hub();
    let existing_workers = hub
        .list_agents(Some(&canonical))?
        .into_iter()
        .filter(|a| a.role == HubAgentRole::Worker)
        .count();
    if existing_workers >= runtime.max_workers {
        return Err(HubError::Conflict(format!(
            "workspace worker limit reached ({existing_workers} / {})",
            runtime.max_workers
        )));
    }
    let workspace_orch = hub.active_orchestrator_for_workspace(&canonical)?;
    let ws_record = hub.get_workspace_by_path(&canonical)?;
    let workspace_dirs = ws_record
        .as_ref()
        .map(|ws| ws.dirs.clone())
        .unwrap_or_default();
    let ws_net = Some(effective_workspace_network_policy(ws_record.as_ref()));
    let (tool_profile, approval_mode) = if let Some(orch) = workspace_orch.as_ref() {
        let profile = crate::tools::clamp_tool_profile(terminated.tool_profile, orch.tool_profile);
        let requested_mode = if profile == HubToolProfile::Readonly {
            "ask"
        } else {
            terminated.approval_mode.as_str()
        };
        let mode = clamp_approval_mode_str(requested_mode, &orch.approval_mode);
        (profile, mode)
    } else {
        let mode = if terminated.tool_profile == HubToolProfile::Readonly {
            "ask".to_string()
        } else {
            terminated.approval_mode.clone()
        };
        (terminated.tool_profile, mode)
    };
    let resolved_spec = terminated
        .worker_type
        .as_deref()
        .and_then(|wt| crate::templates::resolve_worker_type_spec(Path::new(&canonical), wt));
    let requested_caps = match terminated.capabilities.clone() {
        Some(mut caps) => {
            if let Some(net) = caps.network.take() {
                caps.network =
                    Some(validate_hub_network_policy(net).map_err(HubError::BadRequest)?);
            }
            Some(caps)
        }
        None => resolved_spec.as_ref().map(|spec| {
            let cap_template_id = if spec.builtin {
                spec.id.as_str()
            } else {
                "implementer"
            };
            crate::permissions::default_capabilities_for_template_with_mode(
                cap_template_id,
                &canonical,
                &approval_mode,
            )
        }),
    };
    let capabilities = requested_caps.map(|caps| match workspace_orch.as_ref() {
        Some(orch) => clamp_worker_capabilities_with_workspace_network(
            &caps,
            orch,
            &workspace_dirs,
            ws_net,
            tool_profile,
            &approval_mode,
        ),
        None => clamp_worker_capabilities_for_workspace_with_network(
            &caps,
            &canonical,
            &workspace_dirs,
            ws_net,
            tool_profile,
            &approval_mode,
        ),
    });
    let raw_key = meerai_store::new_hub_thread_key()?;
    let short_id: String = raw_key
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(8)
        .collect();
    let name = if let Some(spec) = resolved_spec.as_ref() {
        format!("{}-{short_id}", spec.id)
    } else if hub
        .get_agent_by_name_in_workspace(&canonical, &terminated.name)?
        .is_none()
    {
        terminated.name.clone()
    } else {
        format!("{}-{short_id}", strip_hex_suffix(&terminated.name))
    };
    let requested_budget = terminated
        .max_cost_usd
        .filter(|v| v.is_finite() && *v >= 0.0);
    let max_cost_usd = match (
        requested_budget,
        workspace_orch.as_ref().and_then(|o| o.max_cost_usd),
    ) {
        (Some(requested), Some(ceil)) => Some(requested.min(ceil)),
        (Some(requested), None) => Some(requested),
        (None, Some(ceil)) => Some(ceil),
        (None, None) => None,
    };
    let agent = hub.create_agent(&NewHubAgent {
        name,
        workspace: canonical.clone(),
        role: HubAgentRole::Worker,
        worker_type: terminated.worker_type.clone(),
        lifecycle,
        state: HubAgentState::Active,
        idle_ttl_secs,
        managed_by: workspace_orch.as_ref().map(|o| o.id.clone()),
        agent_definition: terminated.agent_definition.clone(),
        instructions: terminated.instructions.clone(),
        provider: terminated.provider.clone(),
        model: terminated.model.clone(),
        approval_mode,
        tool_profile,
        allowed_tools: terminated.allowed_tools.clone(),
        permissions_yaml: terminated.permissions_yaml.clone(),
        capabilities,
        workspace_isolation: terminated.workspace_isolation,
        notify_manager: terminated.notify_manager,
        run_deadline_secs: terminated.run_deadline_secs,
        max_cost_usd,
        cost_window: terminated.cost_window,
        max_concurrency: terminated.max_concurrency,
        effort: terminated.effort.clone(),
        temperature: terminated.temperature,
    })?;
    let _ = sse_tx.send(HubSseEvent::AgentUpdated {
        agent: Box::new(agent.clone()),
    });
    let _ = store.hub_audit().append(meerai_store::NewHubAuditEntry {
        workspace: Some(canonical),
        actor_kind: meerai_store::HubAuditActorKind::System,
        actor_id: workspace_orch.map(|o| o.id),
        action: ACTION_WORKER_SPAWN.to_string(),
        target_kind: Some(TARGET_AGENT.to_string()),
        target_id: Some(agent.id.clone()),
        outcome: meerai_store::HubAuditOutcome::Allowed,
        detail: Some(format!(
            "{} ({}; respawned from {})",
            agent.name,
            agent.lifecycle.as_str(),
            terminated.id
        )),
        source_ip: None,
    });
    Ok(agent)
}

fn delete_cron_trigger_across_workspaces(store: &Store, cron_id: &str) -> Result<bool, HubError> {
    for ws in store.hub().list_workspaces()? {
        let ws_path = Path::new(&ws);
        let Ok(Some(mut cfg)) = load_workspace_config(ws_path) else {
            continue;
        };
        let before = cfg.crons.len();
        cfg.crons.retain(|c| c.id != cron_id);
        if cfg.crons.len() != before {
            let was_trusted = matches!(
                crate::workspace_config::workspace_crons_trust_state(ws_path, Some(store)),
                crate::discovery::TrustState::Trusted | crate::discovery::TrustState::Absent
            );
            save_workspace_config(ws_path, &cfg).map_err(HubError::Internal)?;
            if was_trusted {
                trust_workspace_crons_in_store(ws_path, store).map_err(HubError::Internal)?;
            }
            let mut runtime_map = load_cron_runtime_map(store)?;
            if runtime_map
                .remove(&cron_runtime_key(&ws, cron_id))
                .is_some()
            {
                save_cron_runtime_map(store, &runtime_map)?;
            }
            return Ok(true);
        }
    }
    Ok(false)
}

fn delete_agent_crons_in_config(
    store: &Store,
    workspace: &str,
    agent_id: &str,
    agent_name: &str,
) -> Result<(), HubError> {
    let ws_path = Path::new(workspace);
    let Ok(Some(mut cfg)) = load_workspace_config(ws_path) else {
        return Ok(());
    };
    let mut removed_ids = Vec::new();
    cfg.crons.retain(|c| {
        if c.agent == agent_id || c.agent == agent_name {
            removed_ids.push(c.id.clone());
            false
        } else {
            true
        }
    });
    if removed_ids.is_empty() {
        return Ok(());
    }
    let was_trusted = matches!(
        crate::workspace_config::workspace_crons_trust_state(ws_path, Some(store)),
        crate::discovery::TrustState::Trusted | crate::discovery::TrustState::Absent
    );
    save_workspace_config(ws_path, &cfg).map_err(HubError::Internal)?;
    if was_trusted {
        trust_workspace_crons_in_store(ws_path, store).map_err(HubError::Internal)?;
    }
    let mut runtime_map = load_cron_runtime_map(store)?;
    let mut rt_changed = false;
    for cid in removed_ids {
        if runtime_map
            .remove(&cron_runtime_key(workspace, &cid))
            .is_some()
        {
            rt_changed = true;
        }
    }
    if rt_changed {
        save_cron_runtime_map(store, &runtime_map)?;
    }
    Ok(())
}

pub(crate) fn sync_workspace_settings_from_config(
    store: &Store,
    workspace: &str,
) -> Result<(), HubError> {
    let ws_path = Path::new(workspace);
    if !workspace_config_path(ws_path).is_file() {
        return Ok(());
    }
    if !workspace_config_settings_is_trusted(ws_path, store) {
        return Ok(());
    }
    let Ok(Some(cfg)) = load_workspace_config(ws_path) else {
        return Ok(());
    };
    let hub = store.hub();
    let Some(existing) = hub.get_workspace_by_path(workspace)? else {
        return Ok(());
    };
    let cfg_budget = cfg.budget.as_ref().and_then(|b| b.max_cost_usd);
    let budget_max = match (existing.max_cost_usd, cfg_budget) {
        (Some(old), Some(new)) => Some(old.min(new)),
        (Some(old), None) => Some(old),
        (None, other) => other,
    };
    let budget_window = cfg
        .budget
        .as_ref()
        .map(|b| HubCostWindow::from(b.cost_window))
        .unwrap_or(HubCostWindow::Lifetime);
    let needs_update = existing.orchestrator_provider != cfg.default_provider
        || existing.orchestrator_model != cfg.default_model
        || existing.default_effort != cfg.default_effort
        || existing.default_temperature != cfg.default_temperature
        || existing.max_cost_usd != budget_max
        || existing.cost_window != budget_window;
    if needs_update {
        hub.update_workspace(
            &existing.id,
            &HubWorkspacePatch {
                orchestrator_provider: Some(cfg.default_provider),
                orchestrator_model: Some(cfg.default_model),
                default_effort: Some(cfg.default_effort),
                default_temperature: Some(cfg.default_temperature),
                max_cost_usd: Some(budget_max),
                cost_window: Some(budget_window),
                ..Default::default()
            },
        )?;
    }
    Ok(())
}

pub(crate) fn update_workspace_config_settings(
    ws_path: &Path,
    ws: &meerai_store::HubWorkspace,
) -> Result<(), HubError> {
    let mut cfg: WorkspaceConfigFile = load_workspace_config(ws_path)
        .ok()
        .flatten()
        .unwrap_or_default();
    cfg.default_provider = ws.orchestrator_provider.clone();
    cfg.default_model = ws.orchestrator_model.clone();
    cfg.default_effort = ws.default_effort.clone();
    cfg.default_temperature = ws.default_temperature;
    cfg.budget = if ws.max_cost_usd.is_some() || ws.cost_window != HubCostWindow::Lifetime {
        Some(WorkspaceBudgetConfig {
            max_cost_usd: ws.max_cost_usd,
            cost_window: WorkspaceCostWindow::from(ws.cost_window),
        })
    } else {
        None
    };
    save_workspace_config(ws_path, &cfg).map_err(HubError::Internal)
}

struct LivePolicyUpdate {
    extra_workspace_roots: Vec<PathBuf>,
    dir_rules: Vec<DirPermissionRule>,
    tool_rules: Vec<ToolPermissionRule>,
    capability_allows: Vec<PermissionRule>,
    agent_rules: Vec<PermissionRule>,
}

fn promote_capabilities_for_auto(
    agent: &HubAgent,
    orch: Option<&HubAgent>,
    workspace_dirs: &[HubWorkspaceDir],
    workspace_network: Option<meerai_store::HubNetworkPolicy>,
    effective_profile: HubToolProfile,
) -> Option<HubAgentCapabilities> {
    agent.capabilities.as_ref().map(|prev| {
        let mut promoted = prev.clone();
        promote_ask_grants_for_auto(&mut promoted);
        match orch {
            Some(orch) => clamp_worker_capabilities_with_workspace_network(
                &promoted,
                orch,
                workspace_dirs,
                workspace_network,
                effective_profile,
                "auto",
            ),
            None => clamp_worker_capabilities_for_workspace_with_network(
                &promoted,
                &agent.workspace,
                workspace_dirs,
                workspace_network,
                effective_profile,
                "auto",
            ),
        }
    })
}

fn tighten_only_yaml_rules(yaml: &str) -> Vec<PermissionRule> {
    let Ok(val) = serde_yaml::from_str::<serde_yaml::Value>(yaml) else {
        return Vec::new();
    };
    let Ok(rules) = rules_from_yaml(&val) else {
        return Vec::new();
    };
    rules
        .into_iter()
        .filter(|rule| rule.effect != Effect::Allow)
        .collect()
}

fn build_live_policy_update(store: &Store, agent: &HubAgent) -> LivePolicyUpdate {
    let is_hub_worker = agent.role == HubAgentRole::Worker;
    let hub = store.hub();
    let hub_workspace = hub.get_workspace_by_path(&agent.workspace).ok().flatten();
    let hub_orchestrator = if is_hub_worker {
        hub.active_orchestrator_for_workspace(&agent.workspace)
            .ok()
            .flatten()
    } else {
        None
    };
    let tool_profile = if let Some(orch) = &hub_orchestrator {
        let rank = |p: HubToolProfile| match p {
            HubToolProfile::Readonly => 0u8,
            HubToolProfile::Support => 1,
            HubToolProfile::Content => 2,
            HubToolProfile::Full => 3,
        };
        if rank(agent.tool_profile) <= rank(orch.tool_profile) {
            agent.tool_profile
        } else {
            orch.tool_profile
        }
    } else {
        agent.tool_profile
    };
    let mode = if agent.role == HubAgentRole::Orchestrator {
        ApprovalMode::Auto
    } else {
        let parsed = ApprovalMode::parse(&agent.approval_mode).unwrap_or(ApprovalMode::Ask);
        if let Some(orch) = &hub_orchestrator {
            let ceiling = ApprovalMode::parse(&orch.approval_mode).unwrap_or(ApprovalMode::Auto);
            let rank = |m: ApprovalMode| match m {
                ApprovalMode::Plan => 0u8,
                ApprovalMode::Ask => 1,
                ApprovalMode::Auto => 2,
            };
            if rank(parsed) <= rank(ceiling) {
                parsed
            } else {
                ceiling
            }
        } else {
            parsed
        }
    };
    let effective_caps = if let Some(orch) = &hub_orchestrator {
        let ws_dirs = hub_workspace
            .as_ref()
            .map(|ws| ws.dirs.as_slice())
            .unwrap_or(&[]);
        let ws_net = Some(effective_workspace_network_policy(hub_workspace.as_ref()));
        let effective_mode = mode.label();
        agent
            .capabilities
            .as_ref()
            .or(orch.capabilities.as_ref())
            .map(|req| {
                clamp_worker_capabilities_with_workspace_network(
                    req,
                    orch,
                    ws_dirs,
                    ws_net,
                    tool_profile,
                    effective_mode,
                )
            })
    } else {
        agent.capabilities.clone()
    };

    let structurally_read_only =
        tool_profile == HubToolProfile::Readonly || mode == ApprovalMode::Plan;
    let workspace_root = PathBuf::from(&agent.workspace);
    let mut extra_workspace_roots = Vec::new();
    let mut dir_rules = Vec::new();
    let cap_dirs = effective_caps
        .as_ref()
        .filter(|caps| !caps.working_dirs.is_empty())
        .map(|caps| caps.working_dirs.as_slice());
    if let Some(grants) = cap_dirs {
        extra_workspace_roots = grants
            .iter()
            .filter(|grant| grant.permission != HubDirAccess::None)
            .map(|grant| PathBuf::from(&grant.path))
            .filter(|root| root != &workspace_root)
            .collect();
        dir_rules = grants
            .iter()
            .map(|grant| DirPermissionRule {
                path: PathBuf::from(&grant.path),
                level: match grant.permission {
                    HubDirAccess::None => DirAccessLevel::None,
                    HubDirAccess::Read => DirAccessLevel::Read,
                    HubDirAccess::ReadWrite => {
                        if structurally_read_only {
                            DirAccessLevel::Read
                        } else {
                            DirAccessLevel::ReadWrite
                        }
                    }
                },
            })
            .collect();
    } else if let Some(workspace) = &hub_workspace {
        extra_workspace_roots = workspace
            .dirs
            .iter()
            .map(|dir| PathBuf::from(&dir.path))
            .filter(|root| root != &workspace_root)
            .collect();
    }

    let mut agent_rules = Vec::new();
    let mut capability_allows = Vec::new();
    if let Some(def_id) = agent.agent_definition.as_deref() {
        let catalog = load_workspace_only_definitions(&workspace_root);
        if let Some(def) = catalog.agents.iter().find(|entry| entry.id == def_id) {
            agent_rules.extend(
                def.permissions
                    .iter()
                    .filter(|rule| rule.effect != Effect::Allow)
                    .cloned(),
            );
        }
    }
    if let Some(perms) = agent.permissions_yaml.as_deref() {
        agent_rules.extend(tighten_only_yaml_rules(perms));
    }
    let mut tool_rules = Vec::new();
    if let Some(caps) = &effective_caps {
        for grant in &caps.mcp_servers {
            let resource = if grant.server == "*" {
                "*/*".to_string()
            } else {
                format!("{}/*", grant.server)
            };
            match grant.permission {
                HubPermissionLevel::Deny => agent_rules.push(PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Mcp),
                    resource,
                    effect: Effect::Deny,
                }),
                HubPermissionLevel::Ask => agent_rules.push(PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Mcp),
                    resource,
                    effect: Effect::Ask,
                }),
                HubPermissionLevel::Allow => capability_allows.push(PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Mcp),
                    resource,
                    effect: Effect::Allow,
                }),
            }
        }
        let has_allow = caps
            .mcp_servers
            .iter()
            .any(|g| g.permission == HubPermissionLevel::Allow);
        let has_ask = caps
            .mcp_servers
            .iter()
            .any(|g| g.permission == HubPermissionLevel::Ask);
        let has_wildcard_allow = caps
            .mcp_servers
            .iter()
            .any(|g| g.server == "*" && g.permission == HubPermissionLevel::Allow);
        if has_allow && !has_ask && !has_wildcard_allow {
            capability_allows.push(PermissionRule {
                action: ActionSelector::Action(PermissionAction::Mcp),
                resource: "_all/mcp-search".to_string(),
                effect: Effect::Allow,
            });
        }
        for grant in &caps.subagents {
            match grant.permission {
                HubPermissionLevel::Deny => agent_rules.push(PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Subagent),
                    resource: grant.agent_type.clone(),
                    effect: Effect::Deny,
                }),
                HubPermissionLevel::Ask => agent_rules.push(PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Subagent),
                    resource: grant.agent_type.clone(),
                    effect: Effect::Ask,
                }),
                HubPermissionLevel::Allow => capability_allows.push(PermissionRule {
                    action: ActionSelector::Action(PermissionAction::Subagent),
                    resource: grant.agent_type.clone(),
                    effect: Effect::Allow,
                }),
            }
        }
        tool_rules = caps
            .tools
            .iter()
            .map(|grant| ToolPermissionRule {
                pattern: grant.tool.clone(),
                effect: match grant.permission {
                    HubPermissionLevel::Deny => Effect::Deny,
                    HubPermissionLevel::Ask => Effect::Ask,
                    HubPermissionLevel::Allow => Effect::Allow,
                },
            })
            .collect();
    }

    LivePolicyUpdate {
        extra_workspace_roots,
        dir_rules,
        tool_rules,
        capability_allows,
        agent_rules,
    }
}

#[cfg(test)]
mod worker_role_override_tests {
    use super::*;

    #[test]
    fn worker_type_override_round_trips_and_applies_to_spawned_worker() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().canonicalize().unwrap();
        let ws_str = ws.to_string_lossy().to_string();
        let store = Store::open(ws.join("test.db")).unwrap();
        store.hub().register_workspace(&ws_str).unwrap();
        let (tx, _rx) = broadcast::channel(8);
        let runtime = HubRuntimeConfig::default();
        let mut cfg = crate::workspace_config::WorkspaceConfigFile::default();
        cfg.worker_types.insert(
            "explorer".to_string(),
            crate::workspace_config::WorkerTypeOverrideConfig {
                provider: Some("openai".to_string()),
                model: Some("gpt-5-mini".to_string()),
                effort: Some("high".to_string()),
                temperature: Some(0.3),
                tool_profile: Some(HubToolProfile::Readonly),
                approval_mode: Some("plan".to_string()),
                workspace_isolation: Some(HubWorkspaceIsolation::GitWorktree),
                notify_manager: Some(HubNotifyMode::OnException),
            },
        );
        crate::workspace_config::save_workspace_config(&ws, &cfg).unwrap();

        let specs = crate::templates::list_worker_type_specs(&ws);
        let explorer = specs.iter().find(|s| s.id == "explorer").unwrap();
        assert_eq!(explorer.provider.as_deref(), Some("openai"));
        assert_eq!(explorer.model.as_deref(), Some("gpt-5-mini"));
        assert_eq!(explorer.effort.as_deref(), Some("high"));
        assert_eq!(explorer.temperature, Some(0.3));
        assert_eq!(
            explorer.workspace_isolation,
            HubWorkspaceIsolation::GitWorktree
        );
        assert_eq!(explorer.notify_manager, HubNotifyMode::OnException);

        let spawned = spawn_worker_for_type(
            &store,
            &tx,
            &runtime,
            SpawnWorkerRequest {
                workspace: ws_str,
                worker_type: "explorer".to_string(),
                instructions_extra: None,
                provider: None,
                model: None,
                lifecycle: HubAgentLifecycle::Ephemeral,
                idle_ttl_secs: None,
                workspace_isolation: None,
                max_cost_usd: None,
            },
        )
        .unwrap();
        assert_eq!(spawned.provider.as_deref(), Some("openai"));
        assert_eq!(spawned.model.as_deref(), Some("gpt-5-mini"));
        assert_eq!(spawned.effort.as_deref(), Some("high"));
        assert_eq!(spawned.temperature, Some(0.3));
        assert_eq!(
            spawned.workspace_isolation,
            HubWorkspaceIsolation::GitWorktree
        );
        assert_eq!(spawned.notify_manager, HubNotifyMode::OnException);
    }
}
