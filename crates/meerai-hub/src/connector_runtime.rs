use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use futures::future::join_all;
use meerai_agents::{redact_text, screen_untrusted_text};
use meerai_common::secrets::Credential;
use meerai_core::env::now_millis;
use meerai_session::{
    ApprovalDecision, ContentBlock, GrantScope, QuestionAnswer, SessionEvent, SessionId,
};
use meerai_store::{
    HubAgentState, HubConnectorItem, HubConnectorItemKind, HubConnectorItemStatus,
    HubEnvRequestKind, HubEnvRequestStatus, HubRun, HubRunOrigin, HubRunState, HubWorkspaceState,
    NewHubConnectorItem, NewHubEnvRequest,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::audit::{
    ACTION_CONNECTOR_ACTION, ACTION_CONNECTOR_INBOUND, AuditEvent, TARGET_CONNECTOR,
};
use crate::connector::{
    ConnectorActionDecision, ConnectorCursorAdvance, ConnectorCursorSource, ConnectorManifest,
    ConnectorNotifyKind, ConnectorProtocol, ConnectorReplyMode, ConnectorSelectOption,
    ConnectorSenderPolicy, ConnectorTransport, connector_trust_state, load_workspace_connector,
    load_workspace_connectors,
};
use crate::connector_server::{
    ConnectorServerState, MAX_MANAGED_SERVERS_PER_WORKSPACE, ManagedServerHandle,
    spawn_managed_server,
};
use crate::discovery::TrustState;
use crate::dto::{
    ConnectorDynamicStatDto, ConnectorDynamicStatusDto, ConnectorDynamicUiDto, HubSseEvent,
    InboxItemDto, InboxItemKind,
};
use crate::env::env_vault_key;
use crate::runner::HubRunner;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_MESSAGE_CHARS: usize = 3900;
const MAX_PROMPT_CHARS: usize = 8000;
const MAX_THREAD_KEY_CHARS: usize = 128;
const UI_REFRESH_INTERVAL_MS: u64 = 15_000;
const DYNAMIC_UI_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_DYNAMIC_FIELDS: usize = 32;
const MAX_DYNAMIC_STATUSES: usize = 16;
const MAX_DYNAMIC_OPTION_GROUPS: usize = 16;
const MAX_DYNAMIC_OPTIONS_PER_GROUP: usize = 100;
const MAX_DYNAMIC_STAT_GROUPS: usize = 8;
const MAX_DYNAMIC_STATS_PER_GROUP: usize = 8;
const MAX_QUESTION_ANSWERS: usize = 32;
const MAX_SELECTED_PER_QUESTION: usize = 32;
const MAX_ANSWER_VALUE_CHARS: usize = 512;

#[derive(Clone, Debug, Default)]
pub struct ConnectorRuntimeStatus {
    pub connected: bool,
    pub server_state: Option<ConnectorServerState>,
    pub last_error: Option<String>,
    pub last_poll_at_ms: Option<u64>,
    pub recent_logs: Vec<String>,
    pub dynamic_ui: Option<ConnectorDynamicUiDto>,
}

struct TaskSlot {
    active: Arc<AtomicBool>,
    handle: JoinHandle<()>,
    server: Option<Arc<ManagedServerHandle>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InboundEventKind {
    Message,
    Action,
}

#[derive(Clone, Debug)]
struct NormalizedInboundEvent {
    event_key: String,
    kind: InboundEventKind,
    chat_id: String,
    thread_key: Option<String>,
    sender_id: Option<String>,
    sender_name: Option<String>,
    text: Option<String>,
    action_data: Option<String>,
    answer_text: Option<String>,
    answers: Option<Vec<QuestionAnswer>>,
}

#[derive(Deserialize)]
struct HubV1PollResponse {
    #[serde(default)]
    next_cursor: Option<String>,
    #[serde(default)]
    events: Vec<HubV1InboundEvent>,
}

#[derive(Deserialize)]
struct HubV1InboundEvent {
    event_key: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    chat_id: Option<String>,
    #[serde(default)]
    thread_key: Option<String>,
    #[serde(default)]
    sender_id: Option<String>,
    #[serde(default)]
    sender_name: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    action_data: Option<String>,
    #[serde(default)]
    answer_text: Option<String>,
    #[serde(default)]
    answers: Option<Vec<QuestionAnswer>>,
}

#[derive(Serialize)]
struct HubV1OutboundMessage<'a> {
    protocol: &'static str,
    event: &'a str,
    workspace: &'a str,
    workspace_name: String,
    connector_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    item_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thread_key: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_id: Option<&'a str>,
    title: &'a str,
    text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<&'a str>,
    actions: Vec<HubV1ActionPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    question: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    questions: Option<Vec<Value>>,
}

#[derive(Serialize)]
struct HubV1ActionPayload {
    id: String,
    label: String,
    decision: ConnectorActionDecision,
    callback: String,
}

#[derive(Serialize)]
struct HubV1ResolvedPayload<'a> {
    protocol: &'static str,
    item_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    external_message_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_id: Option<&'a str>,
    status: &'a str,
}

#[derive(Default)]
pub(crate) struct OutboundDelivery {
    pub(crate) chat_id: Option<String>,
    pub(crate) message_id: Option<String>,
}

struct OutboundContext<'a> {
    kind: ConnectorNotifyKind,
    title: &'a str,
    text: &'a str,
    detail: Option<&'a str>,
    chat_id: Option<&'a str>,
    thread_key: Option<&'a str>,
    actions: Option<(&'a str, &'a str)>,
    question: Option<Value>,
    questions: Option<Vec<Value>>,
}

pub struct HubConnectorRuntime {
    runner: Weak<HubRunner>,
    client: reqwest::Client,
    tasks: Mutex<HashMap<(String, String), TaskSlot>>,
    statuses: Mutex<HashMap<(String, String), ConnectorRuntimeStatus>>,
    dispatch_errors: Mutex<HashMap<(String, String), String>>,
    workspace_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    sync_inbox_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    workspace_epochs: Mutex<HashMap<String, u64>>,
    next_epoch: AtomicU64,
    sse_task: Mutex<Option<JoinHandle<()>>>,
}

impl HubConnectorRuntime {
    pub fn start(runner: Weak<HubRunner>) -> Arc<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let runtime = Arc::new(Self {
            runner: runner.clone(),
            client,
            tasks: Mutex::new(HashMap::new()),
            statuses: Mutex::new(HashMap::new()),
            dispatch_errors: Mutex::new(HashMap::new()),
            workspace_locks: Mutex::new(HashMap::new()),
            sync_inbox_locks: Mutex::new(HashMap::new()),
            workspace_epochs: Mutex::new(HashMap::new()),
            next_epoch: AtomicU64::new(1),
            sse_task: Mutex::new(None),
        });
        if let Some(strong) = runner.upgrade() {
            let rx = strong.subscribe_sse();
            let handle = runtime.spawn_sse_loop(rx);
            if let Ok(mut slot) = runtime.sse_task.lock() {
                *slot = Some(handle);
            }
            if let Ok(workspaces) = strong.store().hub().list_workspaces() {
                for ws in workspaces {
                    runtime.reload_workspace(&strong, &ws);
                }
            }
        }
        runtime
    }

    fn workspace_lock(&self, workspace: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut guard = self
            .workspace_locks
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        Arc::clone(
            guard
                .entry(workspace.to_string())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
        )
    }

    fn bump_workspace_epoch(&self, workspace: &str) -> u64 {
        let epoch = self.next_epoch.fetch_add(1, Ordering::AcqRel);
        let mut guard = self
            .workspace_epochs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.insert(workspace.to_string(), epoch);
        epoch
    }

    fn current_workspace_epoch(&self, workspace: &str) -> u64 {
        let guard = self
            .workspace_epochs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        guard.get(workspace).copied().unwrap_or(0)
    }

    pub fn status(&self, workspace: &str, connector_id: &str) -> ConnectorRuntimeStatus {
        let key = (workspace.to_string(), connector_id.to_string());
        let mut status = self
            .statuses
            .lock()
            .ok()
            .and_then(|map| map.get(&key).cloned())
            .unwrap_or_default();
        let server = self
            .tasks
            .lock()
            .ok()
            .and_then(|tasks| tasks.get(&key).and_then(|slot| slot.server.clone()));
        if let Some(server) = server {
            let snap = server.snapshot();
            status.server_state = Some(snap.state);
            status.recent_logs = snap.recent_logs;
            if status.last_error.is_none() {
                status.last_error = snap.last_error;
            }
        }
        if status.last_error.is_none()
            && let Ok(errors) = self.dispatch_errors.lock()
            && let Some(err) = errors.get(&key)
        {
            status.last_error = Some(err.clone());
        }
        status
    }

    fn set_status(&self, workspace: &str, connector_id: &str, status: ConnectorRuntimeStatus) {
        if let Ok(mut map) = self.statuses.lock() {
            map.insert((workspace.to_string(), connector_id.to_string()), status);
        }
    }

    fn set_dispatch_error(&self, workspace: &str, connector_id: &str, reason: &str) {
        if let Ok(mut map) = self.dispatch_errors.lock() {
            map.insert(
                (workspace.to_string(), connector_id.to_string()),
                reason.to_string(),
            );
        }
    }

    fn clear_dispatch_error(&self, workspace: &str, connector_id: &str) {
        if let Ok(mut map) = self.dispatch_errors.lock() {
            map.remove(&(workspace.to_string(), connector_id.to_string()));
        }
    }

    fn record_dispatch_failure(
        &self,
        runner: &Arc<HubRunner>,
        workspace: &str,
        connector_id: &str,
        reason: &str,
    ) {
        self.set_dispatch_error(workspace, connector_id, reason);
        runner.record_audit(
            AuditEvent::webhook(ACTION_CONNECTOR_INBOUND)
                .workspace(workspace.to_string())
                .target(TARGET_CONNECTOR, connector_id.to_string())
                .denied()
                .detail(reason.to_string()),
        );
    }

    async fn stop_workspace_locked(&self, workspace: &str) {
        let mut servers = Vec::new();
        if let Ok(mut tasks) = self.tasks.lock() {
            let keys: Vec<(String, String)> = tasks
                .keys()
                .filter(|(ws, _)| ws == workspace)
                .cloned()
                .collect();
            for key in keys {
                if let Some(slot) = tasks.remove(&key) {
                    slot.active.store(false, Ordering::Release);
                    slot.handle.abort();
                    if let Some(server) = slot.server {
                        servers.push(server);
                    }
                }
            }
        }
        if let Ok(mut statuses) = self.statuses.lock() {
            statuses.retain(|(ws, _), _| ws != workspace);
        }
        if let Ok(mut errors) = self.dispatch_errors.lock() {
            errors.retain(|(ws, _), _| ws != workspace);
        }
        join_all(
            servers
                .into_iter()
                .map(|s| async move { s.stop_and_wait().await }),
        )
        .await;
    }

    async fn stop_connector_locked(&self, workspace: &str, connector_id: &str) {
        let key = (workspace.to_string(), connector_id.to_string());
        let removed = self
            .tasks
            .lock()
            .ok()
            .and_then(|mut tasks| tasks.remove(&key));
        if let Ok(mut statuses) = self.statuses.lock() {
            statuses.remove(&key);
        }
        if let Ok(mut errors) = self.dispatch_errors.lock() {
            errors.remove(&key);
        }
        if let Some(slot) = removed {
            slot.active.store(false, Ordering::Release);
            slot.handle.abort();
            if let Some(server) = slot.server {
                server.stop_and_wait().await;
            }
        }
    }

    pub async fn stop_workspace_wait(&self, workspace: &str) {
        let ws_lock = self.workspace_lock(workspace);
        let _guard = ws_lock.lock().await;
        self.stop_workspace_locked(workspace).await;
    }

    pub fn stop_workspace(self: &Arc<Self>, workspace: &str) {
        let epoch = self.bump_workspace_epoch(workspace);
        if let Ok(tasks) = self.tasks.lock() {
            for ((ws, _), slot) in tasks.iter() {
                if ws == workspace {
                    slot.active.store(false, Ordering::Release);
                    if let Some(server) = slot.server.as_ref() {
                        server.stop();
                    }
                }
            }
        }
        if let Ok(mut statuses) = self.statuses.lock() {
            statuses.retain(|(ws, _), _| ws != workspace);
        }
        if let Ok(mut errors) = self.dispatch_errors.lock() {
            errors.retain(|(ws, _), _| ws != workspace);
        }
        let rt = Arc::clone(self);
        let ws = workspace.to_string();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let ws_lock = rt.workspace_lock(&ws);
                let _guard = ws_lock.lock().await;
                if rt.current_workspace_epoch(&ws) != epoch {
                    return;
                }
                rt.stop_workspace_locked(&ws).await;
            });
        }
    }

    pub fn stop_connector(&self, workspace: &str, connector_id: &str) {
        let key = (workspace.to_string(), connector_id.to_string());
        if let Ok(mut tasks) = self.tasks.lock()
            && let Some(slot) = tasks.remove(&key)
        {
            slot.active.store(false, Ordering::Release);
            slot.handle.abort();
            if let Some(server) = slot.server {
                server.stop();
            }
        }
        if let Ok(mut statuses) = self.statuses.lock() {
            statuses.remove(&key);
        }
        if let Ok(mut errors) = self.dispatch_errors.lock() {
            errors.remove(&key);
        }
    }

    pub async fn stop_connector_wait(&self, workspace: &str, connector_id: &str) {
        let ws_lock = self.workspace_lock(workspace);
        let _guard = ws_lock.lock().await;
        self.stop_connector_locked(workspace, connector_id).await;
    }

    pub async fn shutdown_wait(&self) {
        if let Ok(mut slot) = self.sse_task.lock()
            && let Some(handle) = slot.take()
        {
            handle.abort();
        }
        let mut servers = Vec::new();
        if let Ok(mut tasks) = self.tasks.lock() {
            for (_, slot) in tasks.drain() {
                slot.active.store(false, Ordering::Release);
                slot.handle.abort();
                if let Some(server) = slot.server {
                    servers.push(server);
                }
            }
        }
        if let Ok(mut statuses) = self.statuses.lock() {
            statuses.clear();
        }
        if let Ok(mut errors) = self.dispatch_errors.lock() {
            errors.clear();
        }
        join_all(
            servers
                .into_iter()
                .map(|s| async move { s.stop_and_wait().await }),
        )
        .await;
    }

    pub fn shutdown(&self) {
        if let Ok(mut slot) = self.sse_task.lock()
            && let Some(handle) = slot.take()
        {
            handle.abort();
        }
        if let Ok(mut tasks) = self.tasks.lock() {
            for (_, slot) in tasks.drain() {
                slot.active.store(false, Ordering::Release);
                slot.handle.abort();
                if let Some(server) = slot.server {
                    server.stop();
                }
            }
        }
        if let Ok(mut statuses) = self.statuses.lock() {
            statuses.clear();
        }
        if let Ok(mut errors) = self.dispatch_errors.lock() {
            errors.clear();
        }
    }

    pub fn reload_workspace_from_self(self: &Arc<Self>, workspace: &str) {
        if let Some(runner) = self.runner.upgrade() {
            self.reload_workspace(&runner, workspace);
        }
    }

    pub fn reload_workspace(self: &Arc<Self>, runner: &Arc<HubRunner>, workspace: &str) {
        let epoch = self.bump_workspace_epoch(workspace);
        let rt = Arc::clone(self);
        let runner = Arc::clone(runner);
        let ws = workspace.to_string();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let ws_lock = rt.workspace_lock(&ws);
                let _guard = ws_lock.lock().await;
                if rt.current_workspace_epoch(&ws) != epoch {
                    return;
                }
                rt.stop_workspace_locked(&ws).await;
                if rt.current_workspace_epoch(&ws) != epoch {
                    return;
                }
                rt.start_enabled_connectors_locked(&runner, &ws);
            });
        }
    }

    pub async fn reload_workspace_wait(self: &Arc<Self>, runner: &Arc<HubRunner>, workspace: &str) {
        let epoch = self.bump_workspace_epoch(workspace);
        let ws_lock = self.workspace_lock(workspace);
        let _guard = ws_lock.lock().await;
        if self.current_workspace_epoch(workspace) != epoch {
            return;
        }
        self.stop_workspace_locked(workspace).await;
        if self.current_workspace_epoch(workspace) != epoch {
            return;
        }
        self.start_enabled_connectors_locked(runner, workspace);
    }

    pub async fn reload_connector_wait(
        self: &Arc<Self>,
        runner: &Arc<HubRunner>,
        workspace: &str,
        connector_id: &str,
    ) {
        let ws_lock = self.workspace_lock(workspace);
        let _guard = ws_lock.lock().await;
        self.stop_connector_locked(workspace, connector_id).await;
        let ws_path = Path::new(workspace);
        if !ws_path.is_dir() || is_workspace_stopped(runner, workspace) {
            return;
        }
        if let Ok(Some(manifest)) = load_workspace_connector(ws_path, connector_id) {
            self.spawn_connector_locked(runner, workspace, manifest);
        }
    }

    pub fn reload_connectors_for_secret_from_self(
        self: &Arc<Self>,
        workspace: &str,
        secret_key: &str,
    ) {
        if let Some(runner) = self.runner.upgrade() {
            self.reload_connectors_for_secret(&runner, workspace, secret_key);
        }
    }

    pub fn reload_connectors_for_secret(
        self: &Arc<Self>,
        runner: &Arc<HubRunner>,
        workspace: &str,
        secret_key: &str,
    ) {
        let rt = Arc::clone(self);
        let runner = Arc::clone(runner);
        let ws = workspace.to_string();
        let key = secret_key.to_string();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                rt.reload_connectors_for_secret_wait(&runner, &ws, &key)
                    .await;
            });
        }
    }

    pub async fn reload_connectors_for_secret_wait(
        self: &Arc<Self>,
        runner: &Arc<HubRunner>,
        workspace: &str,
        secret_key: &str,
    ) {
        let ws_lock = self.workspace_lock(workspace);
        let _guard = ws_lock.lock().await;
        let ws_path = Path::new(workspace);
        if !ws_path.is_dir() || is_workspace_stopped(runner, workspace) {
            return;
        }
        let (connectors, _) = load_workspace_connectors(ws_path);
        for manifest in connectors {
            if !manifest.secrets.iter().any(|s| s.key == secret_key) {
                continue;
            }
            self.stop_connector_locked(workspace, &manifest.id).await;
            self.spawn_connector_locked(runner, workspace, manifest);
        }
    }

    fn start_enabled_connectors_locked(self: &Arc<Self>, runner: &Arc<HubRunner>, workspace: &str) {
        let ws_path = Path::new(workspace);
        if !ws_path.is_dir() || is_workspace_stopped(runner, workspace) {
            return;
        }
        let (connectors, _) = load_workspace_connectors(ws_path);
        for manifest in connectors {
            self.spawn_connector_locked(runner, workspace, manifest);
        }
    }

    fn spawn_connector_locked(
        self: &Arc<Self>,
        runner: &Arc<HubRunner>,
        workspace: &str,
        manifest: ConnectorManifest,
    ) {
        let ws_path = Path::new(workspace);
        if connector_trust_state(ws_path, &manifest.id, Some(runner.store())) != TrustState::Trusted
        {
            return;
        }
        if !manifest.enabled {
            return;
        }
        let missing = missing_secrets(runner, workspace, &manifest);
        if !missing.is_empty() {
            request_missing_secrets(runner, workspace, &manifest, &missing);
            self.set_status(
                workspace,
                &manifest.id,
                ConnectorRuntimeStatus {
                    connected: false,
                    server_state: manifest
                        .server
                        .as_ref()
                        .map(|_| ConnectorServerState::Stopped),
                    last_error: Some(format!("missing secret {}", missing[0])),
                    last_poll_at_ms: None,
                    recent_logs: Vec::new(),
                    dynamic_ui: None,
                },
            );
            return;
        }

        let active = Arc::new(AtomicBool::new(true));
        let server_handle = if let Some(spec) = manifest.server.as_ref() {
            let managed_count = self
                .tasks
                .lock()
                .map(|tasks| {
                    tasks
                        .iter()
                        .filter(|((ws, cid), slot)| {
                            ws == workspace && cid != &manifest.id && slot.server.is_some()
                        })
                        .count()
                })
                .unwrap_or(0);
            if managed_count >= MAX_MANAGED_SERVERS_PER_WORKSPACE {
                self.set_status(
                    workspace,
                    &manifest.id,
                    ConnectorRuntimeStatus {
                        connected: false,
                        server_state: Some(ConnectorServerState::Stopped),
                        last_error: Some(format!(
                            "workspace exceeds {MAX_MANAGED_SERVERS_PER_WORKSPACE} managed connector servers"
                        )),
                        last_poll_at_ms: None,
                        recent_logs: Vec::new(),
                        dynamic_ui: None,
                    },
                );
                return;
            }
            let config = runner
                .store()
                .hub()
                .connector_state(workspace, &manifest.id)
                .ok()
                .flatten()
                .map(|s| s.config)
                .unwrap_or_default();
            let secrets = collect_secrets(runner, workspace, &manifest);
            let rt_weak = Arc::downgrade(self);
            let runner_weak_cb = Arc::downgrade(runner);
            let ws_cb = workspace.to_string();
            let cid_cb = manifest.id.clone();
            let active_cb = Arc::clone(&active);
            let manifest_for_ui = manifest.clone();
            let on_status = Arc::new(move |state: ConnectorServerState, err: Option<String>| {
                if !active_cb.load(Ordering::Acquire) {
                    return;
                }
                let connected = state == ConnectorServerState::Running;
                if let Some(rt) = rt_weak.upgrade() {
                    let mut cur = rt.status(&ws_cb, &cid_cb);
                    cur.server_state = Some(state);
                    cur.connected = connected;
                    if err.is_some() {
                        cur.last_error = err.clone();
                    } else if connected {
                        cur.last_error = None;
                    }
                    rt.set_status(&ws_cb, &cid_cb, cur);
                    if connected
                        && manifest_for_ui.protocol == ConnectorProtocol::HubV1
                        && let Ok(handle) = tokio::runtime::Handle::try_current()
                    {
                        let rt_ui = Arc::clone(&rt);
                        let runner_ui_weak = runner_weak_cb.clone();
                        let ws_ui = ws_cb.clone();
                        let m_ui = manifest_for_ui.clone();
                        let active_ui = Arc::clone(&active_cb);
                        handle.spawn(async move {
                            if !active_ui.load(Ordering::Acquire) {
                                return;
                            }
                            if let Ok(Some(_)) = rt_ui.refresh_dynamic_ui(&ws_ui, &m_ui).await
                                && active_ui.load(Ordering::Acquire)
                                && let Some(r) = runner_ui_weak.upgrade()
                            {
                                r.emit_sse(HubSseEvent::WorkspaceUpdated { workspace: ws_ui });
                            }
                        });
                    }
                }
                if let Some(r) = runner_weak_cb.upgrade() {
                    let _ = r.store().hub().set_connector_status(
                        &ws_cb,
                        &cid_cb,
                        connected,
                        err.as_deref(),
                    );
                }
            });
            let _ = spec;
            Some(spawn_managed_server(
                workspace.to_string(),
                manifest.clone(),
                config,
                secrets,
                Some(connector_venv_dir(runner, workspace, &manifest.id)),
                runner.data_dir().map(Path::to_path_buf),
                self.client.clone(),
                on_status,
            ))
        } else {
            None
        };

        let runtime = Arc::clone(self);
        let runner_weak = Arc::downgrade(runner);
        let ws = workspace.to_string();
        let connector_id = manifest.id.clone();
        let srv_for_task = server_handle.clone();
        let active_task = Arc::clone(&active);
        let handle = tokio::spawn(async move {
            runtime
                .run_connector_task(runner_weak, ws, manifest, srv_for_task, active_task)
                .await;
        });
        if let Ok(mut tasks) = self.tasks.lock() {
            tasks.insert(
                (workspace.to_string(), connector_id),
                TaskSlot {
                    active,
                    handle,
                    server: server_handle,
                },
            );
        }
    }

    pub async fn restart_connector(
        self: &Arc<Self>,
        workspace: &str,
        connector_id: &str,
    ) -> Result<(), String> {
        let Some(runner) = self.runner.upgrade() else {
            return Err("connector runtime is unavailable".to_string());
        };
        self.reload_connector_wait(&runner, workspace, connector_id)
            .await;
        Ok(())
    }

    pub async fn reset_cursor(
        self: &Arc<Self>,
        workspace: &str,
        connector_id: &str,
    ) -> Result<(), String> {
        let Some(runner) = self.runner.upgrade() else {
            return Err("connector runtime is unavailable".to_string());
        };
        runner
            .store()
            .hub()
            .reset_connector_cursor(workspace, connector_id)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn run_connector_task(
        self: Arc<Self>,
        runner_weak: Weak<HubRunner>,
        workspace: String,
        manifest: ConnectorManifest,
        server: Option<Arc<ManagedServerHandle>>,
        active: Arc<AtomicBool>,
    ) {
        if let Some(srv) = server.as_ref() {
            let timeout = manifest
                .server
                .as_ref()
                .map(|s| Duration::from_secs(s.startup_timeout_secs + 5))
                .unwrap_or(Duration::from_secs(20));
            match srv.wait_ready(timeout).await {
                Ok(_) => {
                    if !active.load(Ordering::Acquire) {
                        return;
                    }
                    let mut st = self.status(&workspace, &manifest.id);
                    st.connected = true;
                    st.server_state = Some(ConnectorServerState::Running);
                    st.last_error = None;
                    self.set_status(&workspace, &manifest.id, st);
                    if let Some(runner) = runner_weak.upgrade() {
                        let _ = runner.store().hub().set_connector_status(
                            &workspace,
                            &manifest.id,
                            true,
                            None,
                        );
                        if manifest.protocol == ConnectorProtocol::HubV1
                            && let Ok(Some(_)) =
                                self.refresh_dynamic_ui(&workspace, &manifest).await
                            && active.load(Ordering::Acquire)
                        {
                            runner.emit_sse(HubSseEvent::WorkspaceUpdated {
                                workspace: workspace.clone(),
                            });
                        }
                    }
                }
                Err(err) => {
                    if !active.load(Ordering::Acquire) {
                        return;
                    }
                    let mut st = self.status(&workspace, &manifest.id);
                    st.connected = false;
                    st.last_error = Some(err.clone());
                    self.set_status(&workspace, &manifest.id, st);
                    if let Some(runner) = runner_weak.upgrade() {
                        let _ = runner.store().hub().set_connector_status(
                            &workspace,
                            &manifest.id,
                            false,
                            Some(&err),
                        );
                    }
                    if manifest.transport == ConnectorTransport::Push {
                        return;
                    }
                }
            }
        } else if manifest.transport == ConnectorTransport::Push {
            if !active.load(Ordering::Acquire) {
                return;
            }
            self.set_status(
                &workspace,
                &manifest.id,
                ConnectorRuntimeStatus {
                    connected: true,
                    server_state: None,
                    last_error: None,
                    last_poll_at_ms: None,
                    recent_logs: Vec::new(),
                    dynamic_ui: None,
                },
            );
            if let Some(runner) = runner_weak.upgrade() {
                let _ =
                    runner
                        .store()
                        .hub()
                        .set_connector_status(&workspace, &manifest.id, true, None);
                if manifest.protocol == ConnectorProtocol::HubV1
                    && let Ok(Some(_)) = self.refresh_dynamic_ui(&workspace, &manifest).await
                    && active.load(Ordering::Acquire)
                {
                    runner.emit_sse(HubSseEvent::WorkspaceUpdated {
                        workspace: workspace.clone(),
                    });
                }
            }
            return;
        }

        if manifest.transport == ConnectorTransport::Poll {
            self.run_poll_loop(runner_weak, workspace, manifest, server, active)
                .await;
        }
    }

    async fn run_poll_loop(
        self: Arc<Self>,
        runner_weak: Weak<HubRunner>,
        workspace: String,
        manifest: ConnectorManifest,
        server: Option<Arc<ManagedServerHandle>>,
        active: Arc<AtomicBool>,
    ) {
        let Some(poll) = manifest.poll.clone() else {
            return;
        };
        let interval = Duration::from_secs(poll.interval_secs.max(1));
        let mut ui_supported = manifest.protocol == ConnectorProtocol::HubV1;
        let mut last_ui_fetch_ms = 0u64;
        loop {
            if !active.load(Ordering::Acquire) {
                break;
            }
            let Some(runner) = runner_weak.upgrade() else {
                break;
            };
            if let Some(srv) = server.as_ref()
                && srv.endpoint().is_none()
            {
                let snap = srv.snapshot();
                if matches!(
                    snap.state,
                    ConnectorServerState::Stopped | ConnectorServerState::CrashLoop
                ) {
                    break;
                }
                let _ = srv.wait_ready(Duration::from_secs(5)).await;
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            let stored_cursor = runner
                .store()
                .hub()
                .connector_state(&workspace, &manifest.id)
                .ok()
                .flatten()
                .map(|state| state.cursor)
                .unwrap_or_default();
            let initial_cursor = poll
                .cursor
                .as_ref()
                .map(|c| c.initial.clone())
                .unwrap_or_default();
            let effective_cursor = if stored_cursor.is_empty() {
                initial_cursor
            } else {
                stored_cursor
            };

            match self
                .poll_once(&runner, &workspace, &manifest, &poll, &effective_cursor)
                .await
            {
                Ok(()) => {
                    if !active.load(Ordering::Acquire) {
                        break;
                    }
                    let prev_ui = {
                        let mut st = self.status(&workspace, &manifest.id);
                        let prev = st.dynamic_ui.clone();
                        st.connected = true;
                        st.last_error = None;
                        st.last_poll_at_ms = Some(now_millis());
                        self.set_status(&workspace, &manifest.id, st);
                        prev
                    };
                    let _ = runner.store().hub().set_connector_status(
                        &workspace,
                        &manifest.id,
                        true,
                        None,
                    );
                    let now = now_millis();
                    if ui_supported
                        && (last_ui_fetch_ms == 0
                            || now.saturating_sub(last_ui_fetch_ms) >= UI_REFRESH_INTERVAL_MS)
                    {
                        last_ui_fetch_ms = now;
                        match self.refresh_dynamic_ui(&workspace, &manifest).await {
                            Ok(Some(next_ui)) => {
                                if !dynamic_ui_content_eq(prev_ui.as_ref(), &next_ui) {
                                    runner.emit_sse(HubSseEvent::WorkspaceUpdated {
                                        workspace: workspace.clone(),
                                    });
                                }
                            }
                            Ok(None) => {
                                ui_supported = false;
                            }
                            Err(_) => {}
                        }
                    }
                }
                Err(err) => {
                    if !active.load(Ordering::Acquire) {
                        break;
                    }
                    let mut st = self.status(&workspace, &manifest.id);
                    st.connected = false;
                    st.last_error = Some(err.clone());
                    st.last_poll_at_ms = Some(now_millis());
                    self.set_status(&workspace, &manifest.id, st);
                    let _ = runner.store().hub().set_connector_status(
                        &workspace,
                        &manifest.id,
                        false,
                        Some(&err),
                    );
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                }
            }
            tokio::time::sleep(interval).await;
        }
    }

    async fn resolve_target(
        &self,
        workspace: &str,
        manifest: &ConnectorManifest,
    ) -> Result<(String, Option<String>), String> {
        if manifest.server.is_some() {
            let key = (workspace.to_string(), manifest.id.clone());
            let server = self
                .tasks
                .lock()
                .ok()
                .and_then(|tasks| tasks.get(&key).and_then(|slot| slot.server.clone()))
                .ok_or_else(|| "connector server is not running".to_string())?;
            if let Some(ep) = server.endpoint()
                && server.snapshot().state == ConnectorServerState::Running
            {
                return Ok((ep.base_url, Some(ep.bearer_token)));
            }
            let timeout = manifest
                .server
                .as_ref()
                .map(|s| Duration::from_secs(s.startup_timeout_secs.min(10)))
                .unwrap_or(Duration::from_secs(5));
            let ep = server.wait_ready(timeout).await?;
            return Ok((ep.base_url, Some(ep.bearer_token)));
        }
        manifest
            .base_url
            .clone()
            .map(|url| (url, None))
            .ok_or_else(|| "connector has neither base_url nor server".to_string())
    }

    async fn poll_once(
        &self,
        runner: &Arc<HubRunner>,
        workspace: &str,
        manifest: &ConnectorManifest,
        poll: &crate::connector::ConnectorPollSpec,
        cursor: &str,
    ) -> Result<(), String> {
        let state = runner
            .store()
            .hub()
            .connector_state(workspace, &manifest.id)
            .map_err(|e| e.to_string())?;
        let config = state.map(|s| s.config).unwrap_or_default();
        let (base_url, managed_token) = self.resolve_target(workspace, manifest).await?;

        match manifest.protocol {
            ConnectorProtocol::HubV1 => {
                let path = poll.path.as_deref().unwrap_or("/events");
                let mut url = format!("{base_url}{path}");
                let query_pairs = vec![
                    ("cursor".to_string(), cursor.to_string()),
                    ("wait_secs".to_string(), poll.long_poll_secs.to_string()),
                    ("limit".to_string(), poll.limit.to_string()),
                ];
                url = append_query_params(&url, &query_pairs);
                let headers = build_headers(
                    runner,
                    workspace,
                    manifest,
                    &config,
                    cursor,
                    &poll.headers,
                    managed_token.as_deref(),
                );
                let value = self
                    .send_json_or_text(
                        &poll.method,
                        &url,
                        &headers,
                        None,
                        Duration::from_secs(poll.timeout_secs),
                    )
                    .await?
                    .ok_or_else(|| "empty response from hub_v1 /events".to_string())?;
                let parsed: HubV1PollResponse = serde_json::from_value(value)
                    .map_err(|_| "invalid hub_v1 /events response".to_string())?;
                for ev in parsed.events {
                    let kind = match ev.kind.as_deref() {
                        Some("action") => InboundEventKind::Action,
                        Some("message") => InboundEventKind::Message,
                        _ if ev
                            .action_data
                            .as_deref()
                            .is_some_and(|s| !s.trim().is_empty()) =>
                        {
                            InboundEventKind::Action
                        }
                        _ => InboundEventKind::Message,
                    };
                    let event = NormalizedInboundEvent {
                        event_key: ev.event_key,
                        kind,
                        chat_id: ev.chat_id.unwrap_or_default(),
                        thread_key: ev.thread_key.filter(|s| !s.trim().is_empty()),
                        sender_id: ev.sender_id.filter(|s| !s.trim().is_empty()),
                        sender_name: ev.sender_name.filter(|s| !s.trim().is_empty()),
                        text: ev.text,
                        action_data: ev.action_data,
                        answer_text: ev.answer_text.filter(|s| !s.trim().is_empty()),
                        answers: ev.answers.filter(|v| !v.is_empty()),
                    };
                    self.process_inbound_event(runner, workspace, manifest, &config, event)
                        .await;
                }
                if let Some(next_cursor) = parsed.next_cursor
                    && !next_cursor.is_empty()
                    && next_cursor != cursor
                {
                    let _ = runner.store().hub().set_connector_cursor(
                        workspace,
                        &manifest.id,
                        &next_cursor,
                    );
                }
                Ok(())
            }
            ConnectorProtocol::Http => {
                let raw_path = poll.path.as_deref().unwrap_or("/");
                let sub_path = substitute_url_part(
                    raw_path, runner, workspace, manifest, &config, cursor, None, None,
                );
                let query_pairs: Vec<(String, String)> = poll
                    .query
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            substitute_plain(
                                v, runner, workspace, manifest, &config, cursor, None, None,
                            ),
                        )
                    })
                    .collect();
                let url = append_query_params(&format!("{base_url}{sub_path}"), &query_pairs);
                let headers = build_headers(
                    runner,
                    workspace,
                    manifest,
                    &config,
                    cursor,
                    &poll.headers,
                    managed_token.as_deref(),
                );
                let body = poll.body.as_deref().map(|raw| {
                    substitute_json_body(
                        raw, runner, workspace, manifest, &config, cursor, None, None, None, None,
                        None, None,
                    )
                });
                let response = self
                    .send_json_or_text(
                        &poll.method,
                        &url,
                        &headers,
                        body.as_deref(),
                        Duration::from_secs(poll.timeout_secs),
                    )
                    .await?
                    .ok_or_else(|| "empty poll response".to_string())?;
                let items = extract_items(&response, poll.items_path.as_deref());
                for item in &items {
                    if let Some(event) = extract_http_inbound_event(manifest, item) {
                        self.process_inbound_event(runner, workspace, manifest, &config, event)
                            .await;
                    }
                }
                if let Some(next_cursor) = next_http_cursor(poll, &response, &items)
                    && !next_cursor.is_empty()
                    && next_cursor != cursor
                {
                    let _ = runner.store().hub().set_connector_cursor(
                        workspace,
                        &manifest.id,
                        &next_cursor,
                    );
                }
                Ok(())
            }
        }
    }

    async fn process_inbound_event(
        &self,
        runner: &Arc<HubRunner>,
        workspace: &str,
        manifest: &ConnectorManifest,
        config: &BTreeMap<String, String>,
        event: NormalizedInboundEvent,
    ) {
        if event.event_key.trim().is_empty() {
            return;
        }
        if let Err(reason) = authorize_inbound(manifest, config, &event) {
            self.record_dispatch_failure(runner, workspace, &manifest.id, &reason);
            return;
        }

        match event.kind {
            InboundEventKind::Action => {
                let data = event.action_data.as_deref().unwrap_or("");
                self.handle_action(
                    runner,
                    workspace,
                    manifest,
                    data,
                    &event.chat_id,
                    event.sender_id.as_deref(),
                    event.answer_text.as_deref(),
                    event.answers.as_deref(),
                )
                .await;
            }
            InboundEventKind::Message => {
                let text = event.text.as_deref().unwrap_or("").trim();
                let answer = event
                    .answer_text
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(text);
                if answer.is_empty() {
                    return;
                }
                if let Some(short_id) = event
                    .thread_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    && self
                        .try_handle_card_text_reply(
                            runner,
                            workspace,
                            manifest,
                            short_id,
                            &event.chat_id,
                            event.sender_id.as_deref(),
                            answer,
                        )
                        .await
                {
                    return;
                }
                if text.is_empty() {
                    return;
                }
                self.dispatch_inbound(runner, workspace, manifest, &event, text)
                    .await;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn try_handle_card_text_reply(
        &self,
        runner: &Arc<HubRunner>,
        workspace: &str,
        manifest: &ConnectorManifest,
        short_id: &str,
        chat: &str,
        sender_id: Option<&str>,
        answer_text: &str,
    ) -> bool {
        let hub = runner.store().hub();
        let Ok(Some(item)) = hub.get_connector_item(short_id) else {
            return false;
        };
        if item.workspace != workspace
            || item.connector_id != manifest.id
            || item.status != HubConnectorItemStatus::Pending
        {
            return false;
        }
        if !matches!(
            item.kind,
            HubConnectorItemKind::Question | HubConnectorItemKind::Approval
        ) {
            return false;
        }
        if !item.external_chat.is_empty() && (chat.is_empty() || item.external_chat != chat) {
            runner.record_audit(
                AuditEvent::webhook(ACTION_CONNECTOR_ACTION)
                    .workspace(workspace.to_string())
                    .target(TARGET_CONNECTOR, manifest.id.clone())
                    .denied()
                    .detail(format!("chat mismatch for item {short_id}")),
            );
            return true;
        }
        let (Some(session_id), Some(request_id)) =
            (item.session_id.as_deref(), item.request_id.as_deref())
        else {
            return false;
        };
        let resolved = match item.kind {
            HubConnectorItemKind::Question => {
                resolve_question_item(runner, workspace, session_id, request_id, answer_text).await
            }
            HubConnectorItemKind::Approval => runner
                .decide_inbox_approval(
                    session_id,
                    request_id,
                    crate::dto::DecideApprovalRequest {
                        decision: ApprovalDecision::DeclineWithReason(answer_text.to_string()),
                        scope: None,
                        rerun: true,
                        prompt: None,
                    },
                )
                .await
                .is_ok(),
            HubConnectorItemKind::PermissionRequest | HubConnectorItemKind::OrchestratorRun => {
                return false;
            }
        };
        if resolved {
            let _ = hub.resolve_connector_item(short_id, HubConnectorItemStatus::Resolved);
            self.clear_dispatch_error(workspace, &manifest.id);
            runner.record_audit(
                AuditEvent::webhook(ACTION_CONNECTOR_ACTION)
                    .workspace(workspace.to_string())
                    .target(TARGET_CONNECTOR, manifest.id.clone())
                    .detail(format!(
                        "{short_id}:text_reply sender={}",
                        sender_id.unwrap_or("unknown")
                    )),
            );
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_action(
        &self,
        runner: &Arc<HubRunner>,
        workspace: &str,
        manifest: &ConnectorManifest,
        data: &str,
        chat: &str,
        sender_id: Option<&str>,
        answer_text: Option<&str>,
        answers: Option<&[QuestionAnswer]>,
    ) {
        let parts: Vec<&str> = data.split(':').collect();
        if parts.len() != 3 {
            return;
        }
        let (prefix, short_id, action_id) = (parts[0], parts[1], parts[2]);
        let hub = runner.store().hub();
        let Ok(Some(item)) = hub.get_connector_item(short_id) else {
            return;
        };
        if item.workspace != workspace
            || item.connector_id != manifest.id
            || item.status != HubConnectorItemStatus::Pending
        {
            return;
        }
        if !item.external_chat.is_empty() && (chat.is_empty() || item.external_chat != chat) {
            runner.record_audit(
                AuditEvent::webhook(ACTION_CONNECTOR_ACTION)
                    .workspace(workspace.to_string())
                    .target(TARGET_CONNECTOR, manifest.id.clone())
                    .denied()
                    .detail(format!("chat mismatch for item {short_id}")),
            );
            return;
        }
        let expected_prefix = match item.kind {
            HubConnectorItemKind::Approval | HubConnectorItemKind::Question => "ap",
            HubConnectorItemKind::PermissionRequest => "pm",
            HubConnectorItemKind::OrchestratorRun => return,
        };
        if prefix != expected_prefix {
            return;
        }
        if item.kind == HubConnectorItemKind::Question && action_id == "answers" {
            let (Some(session_id), Some(request_id), Some(raw_answers)) = (
                item.session_id.as_deref(),
                item.request_id.as_deref(),
                answers,
            ) else {
                return;
            };
            let resolved =
                resolve_question_answers(runner, workspace, session_id, request_id, raw_answers)
                    .await;
            if resolved {
                let _ = hub.resolve_connector_item(short_id, HubConnectorItemStatus::Resolved);
                runner.record_audit(
                    AuditEvent::webhook(ACTION_CONNECTOR_ACTION)
                        .workspace(workspace.to_string())
                        .target(TARGET_CONNECTOR, manifest.id.clone())
                        .detail(format!(
                            "{short_id}:answers sender={}",
                            sender_id.unwrap_or("unknown")
                        )),
                );
            }
            return;
        }
        let Some(action) = manifest
            .outbound
            .actions
            .iter()
            .find(|candidate| candidate.id == action_id)
        else {
            return;
        };

        let resolved = match item.kind {
            HubConnectorItemKind::Approval => {
                let (Some(session_id), Some(request_id)) =
                    (item.session_id.as_deref(), item.request_id.as_deref())
                else {
                    return;
                };
                let Some((decision, scope)) = resolve_approval_action(action.decision, answer_text)
                else {
                    return;
                };
                runner
                    .decide_inbox_approval(
                        session_id,
                        request_id,
                        crate::dto::DecideApprovalRequest {
                            decision,
                            scope,
                            rerun: true,
                            prompt: None,
                        },
                    )
                    .await
                    .is_ok()
            }
            HubConnectorItemKind::PermissionRequest => {
                let Some(permission_id) = item.permission_request_id.as_deref() else {
                    return;
                };
                let approve = match action.decision {
                    ConnectorActionDecision::Grant => true,
                    ConnectorActionDecision::Deny => false,
                    _ => return,
                };
                runner
                    .decide_permission_request_as_operator(
                        permission_id,
                        crate::dto::DecidePermissionRequest {
                            approve,
                            granted_level: None,
                            note: Some(format_permission_decision_note(
                                &manifest.title,
                                answer_text,
                            )),
                            resume_worker: true,
                        },
                    )
                    .await
                    .is_ok()
            }
            HubConnectorItemKind::Question => {
                let (Some(session_id), Some(request_id)) =
                    (item.session_id.as_deref(), item.request_id.as_deref())
                else {
                    return;
                };
                let selected_answer = match answer_text.map(str::trim).filter(|s| !s.is_empty()) {
                    Some(text) => text.to_string(),
                    None => match action.decision {
                        ConnectorActionDecision::Accept => "yes".to_string(),
                        ConnectorActionDecision::Decline => "no".to_string(),
                        _ => return,
                    },
                };
                resolve_question_item(runner, workspace, session_id, request_id, &selected_answer)
                    .await
            }
            HubConnectorItemKind::OrchestratorRun => false,
        };
        if resolved {
            let _ = hub.resolve_connector_item(short_id, HubConnectorItemStatus::Resolved);
            runner.record_audit(
                AuditEvent::webhook(ACTION_CONNECTOR_ACTION)
                    .workspace(workspace.to_string())
                    .target(TARGET_CONNECTOR, manifest.id.clone())
                    .detail(format!(
                        "{short_id}:{} sender={}",
                        action.id,
                        sender_id.unwrap_or("unknown")
                    )),
            );
        }
    }

    async fn dispatch_inbound(
        &self,
        runner: &Arc<HubRunner>,
        workspace: &str,
        manifest: &ConnectorManifest,
        event: &NormalizedInboundEvent,
        raw_prompt: &str,
    ) {
        let hub = runner.store().hub();
        let target_agent = if let Some(target_ref) = manifest.inbound.target_agent.as_deref() {
            let found = match hub.get_agent_by_name_in_workspace(workspace, target_ref) {
                Ok(Some(agent)) => Some(agent),
                Ok(None) => match hub.get_agent(target_ref) {
                    Ok(opt) => opt,
                    Err(err) => {
                        self.record_dispatch_failure(
                            runner,
                            workspace,
                            &manifest.id,
                            &format!("target_agent lookup failed: {err}"),
                        );
                        return;
                    }
                },
                Err(err) => {
                    self.record_dispatch_failure(
                        runner,
                        workspace,
                        &manifest.id,
                        &format!("target_agent lookup failed: {err}"),
                    );
                    return;
                }
            };
            let Some(agent) = found else {
                self.record_dispatch_failure(
                    runner,
                    workspace,
                    &manifest.id,
                    &format!("target_agent '{target_ref}' not found"),
                );
                return;
            };
            if agent.workspace != workspace {
                self.record_dispatch_failure(
                    runner,
                    workspace,
                    &manifest.id,
                    &format!("target_agent '{target_ref}' belongs to another workspace"),
                );
                return;
            }
            if agent.state != HubAgentState::Active {
                self.record_dispatch_failure(
                    runner,
                    workspace,
                    &manifest.id,
                    &format!("target_agent '{}' is not active", agent.name),
                );
                return;
            }
            agent
        } else {
            let orch = match hub.active_orchestrator_for_workspace(workspace) {
                Ok(Some(orch)) => orch,
                Ok(None) => {
                    self.record_dispatch_failure(
                        runner,
                        workspace,
                        &manifest.id,
                        "no active orchestrator in workspace",
                    );
                    return;
                }
                Err(err) => {
                    self.record_dispatch_failure(
                        runner,
                        workspace,
                        &manifest.id,
                        &format!("orchestrator lookup failed: {err}"),
                    );
                    return;
                }
            };
            if orch.state != HubAgentState::Active {
                self.record_dispatch_failure(
                    runner,
                    workspace,
                    &manifest.id,
                    &format!("orchestrator '{}' is not active", orch.name),
                );
                return;
            }
            orch
        };

        if let Some(raw_key) = event.thread_key.as_deref()
            && !is_valid_thread_key(raw_key.trim())
        {
            self.record_dispatch_failure(
                runner,
                workspace,
                &manifest.id,
                "invalid or reserved thread_key",
            );
            return;
        }

        if let Err(err) = crate::supervisor::check_agent_and_workspace_budget(
            runner.store(),
            &target_agent,
            now_millis(),
        ) {
            self.record_dispatch_failure(
                runner,
                workspace,
                &manifest.id,
                &format!("budget check failed: {err}"),
            );
            return;
        }

        let namespaced_thread = match event
            .thread_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => format!("connector:{}:{raw}", manifest.id),
            None => format!("connector:{}:default", manifest.id),
        };

        let session_id = match runner
            .ensure_session_for_agent(&target_agent, Some(&namespaced_thread))
            .await
        {
            Ok(id) => id,
            Err(err) => {
                self.record_dispatch_failure(
                    runner,
                    workspace,
                    &manifest.id,
                    &format!("failed to open agent session: {err}"),
                );
                return;
            }
        };

        let truncated = truncate_chars(raw_prompt, MAX_PROMPT_CHARS);
        let source = format!("connector:{}:{}", manifest.id, namespaced_thread);
        let screened = screen_untrusted_text(&source, &truncated);
        let sender_display = match (event.sender_id.as_deref(), event.sender_name.as_deref()) {
            (Some(id), Some(name)) => format!("{name} ({id})"),
            (Some(id), None) => id.to_string(),
            (None, Some(name)) => name.to_string(),
            (None, None) => "unknown".to_string(),
        }
        .replace(['"', '\r', '\n'], " ");
        let safe_chat = event.chat_id.replace(['"', '\r', '\n'], " ");
        let wrapped_prompt = format!(
            "<untrusted_connector_message connector=\"{}\" sender=\"{}\" chat=\"{}\">\n{screened}\n</untrusted_connector_message>",
            manifest.id, sender_display, safe_chat
        );

        let payload_hash = crate::webhook::compute_hmac_sha256_hex(
            b"meerai-hub-connector",
            wrapped_prompt.as_bytes(),
        );
        let source_id = format!("{workspace}:{}", manifest.id);
        let acceptance = match hub.accept_ingress(&meerai_store::NewHubIngress {
            kind: "connector".to_string(),
            source_id,
            event_key: event.event_key.clone(),
            payload_hash,
            run: meerai_store::NewHubRun {
                agent_id: target_agent.id.clone(),
                trigger_id: None,
                task_id: None,
                parent_run_id: None,
                chain_depth: 0,
                session_id: session_id.to_string(),
                prompt: wrapped_prompt,
                origin: HubRunOrigin::Webhook,
                state: HubRunState::Queued,
            },
        }) {
            Ok(acceptance) => acceptance,
            Err(err) => {
                self.record_dispatch_failure(
                    runner,
                    workspace,
                    &manifest.id,
                    &format!("inbound ingress failed: {err}"),
                );
                return;
            }
        };
        self.clear_dispatch_error(workspace, &manifest.id);
        if let meerai_store::IngressOutcome::Accepted { ingress_id, .. } = acceptance.outcome
            && let Some(run) = acceptance.run
        {
            if manifest.inbound.reply_mode == ConnectorReplyMode::Final {
                let _ = hub.create_connector_item(&NewHubConnectorItem {
                    short_id: None,
                    workspace: workspace.to_string(),
                    connector_id: manifest.id.clone(),
                    kind: HubConnectorItemKind::OrchestratorRun,
                    session_id: Some(session_id.to_string()),
                    request_id: Some(run.id.clone()),
                    permission_request_id: None,
                    external_chat: event.chat_id.clone(),
                    external_message_id: None,
                });
            }
            let _ = runner.supervisor().adopt_persisted_run(run);
            let _ = hub.mark_ingress_dispatched(&ingress_id);
        }
    }

    pub(crate) async fn send_message(
        &self,
        workspace: &str,
        manifest: &ConnectorManifest,
        text: &str,
        title: Option<&str>,
        chat_id: Option<&str>,
        thread_key: Option<&str>,
    ) -> Result<OutboundDelivery, String> {
        let Some(runner) = self.runner.upgrade() else {
            return Err("connector runtime is unavailable".to_string());
        };
        let trimmed_text = text.trim();
        if trimmed_text.is_empty() {
            return Err("message text must not be empty".to_string());
        }
        let body = truncate_chars(trimmed_text, MAX_MESSAGE_CHARS);
        let clean_title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| truncate_chars(s, 200))
            .unwrap_or_default();
        let clean_thread = match thread_key.map(str::trim).filter(|s| !s.is_empty()) {
            Some(key) if !is_valid_thread_key(key) => {
                return Err("invalid or reserved thread_key".to_string());
            }
            other => other,
        };
        let state = runner
            .store()
            .hub()
            .connector_state(workspace, &manifest.id)
            .map_err(|e| e.to_string())?;
        let config = state.map(|s| s.config).unwrap_or_default();
        let default_chat = manifest.outbound.chat_id.as_deref().map(|raw| {
            substitute_plain(raw, &runner, workspace, manifest, &config, "", None, None)
        });
        let target_chat =
            authorize_outbound_chat_id(manifest, &config, default_chat.as_deref(), chat_id)?;
        let ctx = OutboundContext {
            kind: ConnectorNotifyKind::Message,
            title: &clean_title,
            text: &body,
            detail: None,
            chat_id: target_chat.as_deref(),
            thread_key: clean_thread,
            actions: None,
            question: None,
            questions: None,
        };
        self.send_outbound(&runner, workspace, manifest, &ctx).await
    }

    pub async fn probe(&self, workspace: &str, manifest: &ConnectorManifest) -> Result<(), String> {
        let Some(runner) = self.runner.upgrade() else {
            return Err("connector runtime is unavailable".to_string());
        };
        let state = runner
            .store()
            .hub()
            .connector_state(workspace, &manifest.id)
            .map_err(|e| e.to_string())?;
        let config = state.map(|s| s.config).unwrap_or_default();
        let (base_url, managed_token) = self.resolve_target(workspace, manifest).await?;

        match manifest.protocol {
            ConnectorProtocol::HubV1 => {
                let health_path = manifest
                    .server
                    .as_ref()
                    .map(|s| s.health_path.as_str())
                    .unwrap_or("/health");
                let url = format!("{base_url}{health_path}");
                let headers = build_headers(
                    &runner,
                    workspace,
                    manifest,
                    &config,
                    "",
                    &BTreeMap::new(),
                    managed_token.as_deref(),
                );
                let val = self
                    .send_json_or_text("GET", &url, &headers, None, DEFAULT_REQUEST_TIMEOUT)
                    .await?;
                if let Some(json) = val {
                    if json.get("ok").and_then(|v| v.as_bool()) == Some(false) {
                        return Err("connector reported ok=false".to_string());
                    }
                    if json.get("ready").and_then(|v| v.as_bool()) == Some(false) {
                        return Err("connector reported ready=false".to_string());
                    }
                }
                let _ = self.refresh_dynamic_ui(workspace, manifest).await;
                Ok(())
            }
            ConnectorProtocol::Http => {
                let (raw_path, method, req_headers, raw_body) = match manifest.transport {
                    ConnectorTransport::Poll => {
                        let poll = manifest
                            .poll
                            .as_ref()
                            .ok_or_else(|| "connector has no poll section".to_string())?;
                        (
                            poll.path.as_deref().unwrap_or("/"),
                            poll.method.as_str(),
                            &poll.headers,
                            poll.body.as_deref(),
                        )
                    }
                    ConnectorTransport::Push => (
                        manifest.outbound.path.as_deref().unwrap_or("/"),
                        manifest.outbound.method.as_str(),
                        &manifest.outbound.headers,
                        manifest.outbound.body.as_deref(),
                    ),
                };
                let path = substitute_url_part(
                    raw_path, &runner, workspace, manifest, &config, "", None, None,
                );
                let url = format!("{base_url}{path}");
                let headers = build_headers(
                    &runner,
                    workspace,
                    manifest,
                    &config,
                    "",
                    req_headers,
                    managed_token.as_deref(),
                );
                let body = raw_body.map(|raw| {
                    substitute_json_body(
                        raw,
                        &runner,
                        workspace,
                        manifest,
                        &config,
                        "",
                        Some("Connector probe"),
                        Some("Connector probe"),
                        None,
                        None,
                        None,
                        None,
                    )
                });
                self.send_json_or_text(
                    method,
                    &url,
                    &headers,
                    body.as_deref(),
                    DEFAULT_REQUEST_TIMEOUT,
                )
                .await
                .map(|_| ())
            }
        }
    }

    pub async fn refresh_dynamic_ui(
        &self,
        workspace: &str,
        manifest: &ConnectorManifest,
    ) -> Result<Option<ConnectorDynamicUiDto>, String> {
        if manifest.protocol != ConnectorProtocol::HubV1 {
            return Ok(None);
        }
        let Some(runner) = self.runner.upgrade() else {
            return Err("connector runtime is unavailable".to_string());
        };
        let state = runner
            .store()
            .hub()
            .connector_state(workspace, &manifest.id)
            .map_err(|e| e.to_string())?;
        let config = state.map(|s| s.config).unwrap_or_default();
        let (base_url, managed_token) = self.resolve_target(workspace, manifest).await?;
        let url = format!("{base_url}/ui");
        let headers = build_headers(
            &runner,
            workspace,
            manifest,
            &config,
            "",
            &BTreeMap::new(),
            managed_token.as_deref(),
        );
        let mut builder = self.client.get(&url).timeout(DYNAMIC_UI_TIMEOUT);
        for (name, value) in &headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let response = builder
            .send()
            .await
            .map_err(|err| sanitize_reqwest_err(&err))?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND
            || status == reqwest::StatusCode::METHOD_NOT_ALLOWED
            || status == reqwest::StatusCode::NO_CONTENT
        {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(format!("HTTP {}", status.as_u16()));
        }
        let raw: ConnectorDynamicUiDto = response
            .json()
            .await
            .map_err(|err| format!("invalid /ui JSON: {err}"))?;
        let sanitized = sanitize_dynamic_ui(raw);
        let mut st = self.status(workspace, &manifest.id);
        st.dynamic_ui = Some(sanitized.clone());
        self.set_status(workspace, &manifest.id, st);
        Ok(Some(sanitized))
    }

    pub async fn invoke_custom_action(
        &self,
        workspace: &str,
        manifest: &ConnectorManifest,
        action_id: &str,
    ) -> Result<Option<String>, String> {
        if manifest.protocol != ConnectorProtocol::HubV1 {
            return Err("custom actions require hub_v1 protocol".to_string());
        }
        let Some(runner) = self.runner.upgrade() else {
            return Err("connector runtime is unavailable".to_string());
        };
        let stored_config = runner
            .store()
            .hub()
            .connector_state(workspace, &manifest.id)
            .map_err(|e| e.to_string())?
            .map(|s| s.config)
            .unwrap_or_default();
        let mut config = BTreeMap::new();
        for entry in &manifest.config {
            let value = stored_config
                .get(&entry.key)
                .cloned()
                .unwrap_or_else(|| entry.default.clone());
            config.insert(entry.key.clone(), value);
        }
        let (base_url, managed_token) = self.resolve_target(workspace, manifest).await?;
        let url = format!("{base_url}/actions");
        let headers = build_headers(
            &runner,
            workspace,
            manifest,
            &config,
            "",
            &BTreeMap::new(),
            managed_token.as_deref(),
        );
        let payload = serde_json::json!({
            "protocol": "hub_v1",
            "workspace": workspace,
            "connector_id": manifest.id,
            "action_id": action_id,
            "config": config,
        });
        let body = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let val = self
            .send_json_or_text("POST", &url, &headers, Some(&body), DEFAULT_REQUEST_TIMEOUT)
            .await?;
        if let Some(json) = val {
            if json.get("ok").and_then(|v| v.as_bool()) == Some(false) {
                let err_msg = json
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("connector action failed");
                return Err(truncate_chars(&redact_text(err_msg), 512));
            }
            if let Some(ui_val) = json.get("ui")
                && let Ok(raw_ui) = serde_json::from_value::<ConnectorDynamicUiDto>(ui_val.clone())
            {
                let sanitized = sanitize_dynamic_ui(raw_ui);
                let mut st = self.status(workspace, &manifest.id);
                st.dynamic_ui = Some(sanitized);
                self.set_status(workspace, &manifest.id, st);
            } else {
                let _ = self.refresh_dynamic_ui(workspace, manifest).await;
            }
            let detail = json
                .get("detail")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| truncate_chars(&redact_text(s), 512));
            return Ok(detail);
        }
        let _ = self.refresh_dynamic_ui(workspace, manifest).await;
        Ok(None)
    }

    async fn send_json_or_text(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: Option<&str>,
        timeout: Duration,
    ) -> Result<Option<Value>, String> {
        let mut builder = match method {
            "GET" => self.client.get(url),
            "POST" => self.client.post(url),
            "PUT" => self.client.put(url),
            "PATCH" => self.client.patch(url),
            "DELETE" => self.client.delete(url),
            other => return Err(format!("unsupported method {other}")),
        };
        builder = builder.timeout(timeout);
        for (name, value) in headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        if let Some(raw) = body {
            let has_ct = headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("content-type"));
            if !has_ct {
                builder = builder.header("content-type", "application/json");
            }
            builder = builder.body(raw.to_string());
        }
        let response = builder
            .send()
            .await
            .map_err(|err| sanitize_reqwest_err(&err))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!("HTTP {}", status.as_u16()));
        }
        if status == reqwest::StatusCode::NO_CONTENT || text.trim().is_empty() {
            return Ok(None);
        }
        match serde_json::from_str::<Value>(&text) {
            Ok(val) => Ok(Some(val)),
            Err(_) => Ok(None),
        }
    }

    fn spawn_sse_loop(
        self: &Arc<Self>,
        mut rx: broadcast::Receiver<HubSseEvent>,
    ) -> JoinHandle<()> {
        let runtime = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(event) => {
                        if let Some(runner) = runtime.runner.upgrade() {
                            let runtime_clone = Arc::clone(&runtime);
                            tokio::spawn(async move {
                                runtime_clone.handle_sse_event(&runner, event).await;
                            });
                        } else {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        })
    }

    async fn handle_sse_event(&self, runner: &Arc<HubRunner>, event: HubSseEvent) {
        match event {
            HubSseEvent::InboxUpdated => {
                if let Ok(workspaces) = runner.store().hub().list_workspaces() {
                    for ws in workspaces {
                        self.sync_inbox(runner, &ws).await;
                    }
                }
            }
            HubSseEvent::NotificationAdded { notification } => {
                self.send_notification(runner, &notification).await;
            }
            HubSseEvent::RunUpdated { run } => {
                self.handle_run_updated(runner, &run).await;
            }
            _ => {}
        }
    }

    async fn handle_run_updated(&self, runner: &Arc<HubRunner>, run: &HubRun) {
        let hub = runner.store().hub();
        match run.state {
            HubRunState::Done => {
                let Ok(items) = hub.list_pending_connector_items_by_run(&run.id) else {
                    return;
                };
                if items.is_empty() {
                    return;
                }
                let sid = SessionId::from(run.session_id.as_str());
                let reply_text = match runner.read_session_events(&sid).await {
                    Ok(events) => extract_final_assistant_text(&events),
                    Err(_) => None,
                };
                let external_key = hub
                    .session_external_thread_key(&run.session_id)
                    .ok()
                    .flatten();

                for item in items {
                    let ws_path = Path::new(&item.workspace);
                    if connector_trust_state(ws_path, &item.connector_id, Some(runner.store()))
                        != TrustState::Trusted
                    {
                        let _ = hub.resolve_connector_item(
                            &item.short_id,
                            HubConnectorItemStatus::Expired,
                        );
                        continue;
                    }
                    let Ok(Some(manifest)) = load_workspace_connector(ws_path, &item.connector_id)
                    else {
                        let _ = hub.resolve_connector_item(
                            &item.short_id,
                            HubConnectorItemStatus::Expired,
                        );
                        continue;
                    };
                    if !manifest.enabled
                        || (manifest.inbound.reply_mode != ConnectorReplyMode::Final
                            && !manifest
                                .outbound
                                .notify
                                .contains(&ConnectorNotifyKind::Reply))
                    {
                        let _ = hub.resolve_connector_item(
                            &item.short_id,
                            HubConnectorItemStatus::Resolved,
                        );
                        self.notify_resolved(
                            &item.workspace.clone(),
                            vec![item],
                            HubConnectorItemStatus::Resolved,
                        )
                        .await;
                        continue;
                    }
                    let Some(text) = reply_text.as_deref().filter(|t| !t.trim().is_empty()) else {
                        let _ = hub.resolve_connector_item(
                            &item.short_id,
                            HubConnectorItemStatus::Resolved,
                        );
                        self.notify_resolved(
                            &item.workspace.clone(),
                            vec![item],
                            HubConnectorItemStatus::Resolved,
                        )
                        .await;
                        continue;
                    };
                    let thread_key = external_key
                        .as_deref()
                        .and_then(|k| k.strip_prefix(&format!("connector:{}:", manifest.id)))
                        .filter(|k| *k != "default");
                    let chat_id =
                        (!item.external_chat.is_empty()).then_some(item.external_chat.as_str());
                    let clipped = truncate_chars(text, MAX_MESSAGE_CHARS);
                    let ctx = OutboundContext {
                        kind: ConnectorNotifyKind::Reply,
                        title: "Reply",
                        text: &clipped,
                        detail: None,
                        chat_id,
                        thread_key,
                        actions: None,
                        question: None,
                        questions: None,
                    };
                    let _ = self
                        .send_outbound(runner, &item.workspace, &manifest, &ctx)
                        .await;
                    let _ = hub
                        .resolve_connector_item(&item.short_id, HubConnectorItemStatus::Resolved);
                }
            }
            HubRunState::Failed | HubRunState::Cancelled | HubRunState::Interrupted => {
                if let Ok(items) = hub.list_pending_connector_items_by_run(&run.id) {
                    let mut by_ws: HashMap<String, Vec<HubConnectorItem>> = HashMap::new();
                    for item in items {
                        let _ = hub.resolve_connector_item(
                            &item.short_id,
                            HubConnectorItemStatus::Expired,
                        );
                        by_ws.entry(item.workspace.clone()).or_default().push(item);
                    }
                    for (ws, expired) in by_ws {
                        self.notify_resolved(&ws, expired, HubConnectorItemStatus::Expired)
                            .await;
                    }
                }
            }
            _ => {}
        }
    }

    pub async fn notify_resolved(
        &self,
        workspace: &str,
        items: Vec<HubConnectorItem>,
        status: HubConnectorItemStatus,
    ) {
        let Some(runner) = self.runner.upgrade() else {
            return;
        };
        let ws_path = Path::new(workspace);
        for item in items {
            if connector_trust_state(ws_path, &item.connector_id, Some(runner.store()))
                != TrustState::Trusted
            {
                continue;
            }
            let Ok(Some(manifest)) = load_workspace_connector(ws_path, &item.connector_id) else {
                continue;
            };
            if !manifest.enabled || manifest.protocol != ConnectorProtocol::HubV1 {
                continue;
            }
            let Ok((base_url, managed_token)) = self.resolve_target(workspace, &manifest).await
            else {
                continue;
            };
            let resolved_path = manifest
                .outbound
                .resolved_path
                .as_deref()
                .unwrap_or("/resolved");
            let url = format!("{base_url}{resolved_path}");
            let config = runner
                .store()
                .hub()
                .connector_state(workspace, &manifest.id)
                .ok()
                .flatten()
                .map(|s| s.config)
                .unwrap_or_default();
            let headers = build_headers(
                &runner,
                workspace,
                &manifest,
                &config,
                "",
                &manifest.outbound.headers,
                managed_token.as_deref(),
            );
            let payload = HubV1ResolvedPayload {
                protocol: "hub_v1",
                item_id: &item.short_id,
                external_message_id: item.external_message_id.as_deref(),
                chat_id: (!item.external_chat.is_empty()).then_some(item.external_chat.as_str()),
                status: status.as_str(),
            };
            if let Ok(body) = serde_json::to_string(&payload) {
                let _ = self
                    .send_json_or_text("POST", &url, &headers, Some(&body), DEFAULT_REQUEST_TIMEOUT)
                    .await;
            }
        }
    }

    async fn sync_inbox(&self, runner: &Arc<HubRunner>, workspace: &str) {
        let lock = {
            let Ok(mut map) = self.sync_inbox_locks.lock() else {
                return;
            };
            Arc::clone(
                map.entry(workspace.to_string())
                    .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
            )
        };
        let _guard = lock.lock().await;
        let ws_path = Path::new(workspace);
        let (connectors, _) = load_workspace_connectors(ws_path);
        let Ok(inbox) = runner.list_inbox(Some(workspace)).await else {
            return;
        };
        for manifest in connectors {
            if connector_trust_state(ws_path, &manifest.id, Some(runner.store()))
                != TrustState::Trusted
            {
                continue;
            }
            if !manifest.enabled {
                continue;
            }
            let wants_approval = manifest
                .outbound
                .notify
                .contains(&ConnectorNotifyKind::Approval);
            let wants_question = manifest
                .outbound
                .notify
                .contains(&ConnectorNotifyKind::Question);
            let wants_permission = manifest
                .outbound
                .notify
                .contains(&ConnectorNotifyKind::Permission);
            for item in &inbox {
                let kind = match item.kind {
                    InboxItemKind::Approval if wants_approval => HubConnectorItemKind::Approval,
                    InboxItemKind::Question if wants_question => HubConnectorItemKind::Question,
                    _ => continue,
                };
                let exists = runner
                    .store()
                    .hub()
                    .find_pending_connector_item_by_request(
                        workspace,
                        &manifest.id,
                        kind,
                        &item.session_id,
                        &item.request_id,
                    )
                    .ok()
                    .flatten()
                    .is_some();
                if exists {
                    continue;
                }
                let Ok(record) = runner
                    .store()
                    .hub()
                    .create_connector_item(&NewHubConnectorItem {
                        short_id: None,
                        workspace: workspace.to_string(),
                        connector_id: manifest.id.clone(),
                        kind,
                        session_id: Some(item.session_id.clone()),
                        request_id: Some(item.request_id.clone()),
                        permission_request_id: None,
                        external_chat: String::new(),
                        external_message_id: None,
                    })
                else {
                    continue;
                };
                let (title, text, detail, question, questions) =
                    format_inbox_parts(&record.short_id, item);
                let notify_kind = match item.kind {
                    InboxItemKind::Approval => ConnectorNotifyKind::Approval,
                    InboxItemKind::Question => ConnectorNotifyKind::Question,
                };
                let ctx = OutboundContext {
                    kind: notify_kind,
                    title: &title,
                    text: &text,
                    detail: detail.as_deref(),
                    chat_id: None,
                    thread_key: None,
                    actions: Some((&record.short_id, record.kind.as_str())),
                    question,
                    questions,
                };
                match self.send_outbound(runner, workspace, &manifest, &ctx).await {
                    Ok(delivery) => {
                        let _ = runner.store().hub().update_connector_item_delivery(
                            &record.short_id,
                            delivery.chat_id.as_deref(),
                            delivery.message_id.as_deref(),
                        );
                    }
                    Err(_) => {
                        let _ = runner.store().hub().delete_connector_item(&record.short_id);
                    }
                }
            }
            if wants_permission {
                self.sync_permission_requests(runner, workspace, &manifest)
                    .await;
            }
        }
    }

    async fn sync_permission_requests(
        &self,
        runner: &Arc<HubRunner>,
        workspace: &str,
        manifest: &ConnectorManifest,
    ) {
        let hub = runner.store().hub();
        let Ok(requests) = hub.list_permission_requests(
            Some(workspace),
            Some(meerai_store::HubPermissionRequestStatus::Escalated),
        ) else {
            return;
        };
        for request in requests {
            let exists = hub
                .find_pending_connector_item_by_permission(&manifest.id, &request.id)
                .ok()
                .flatten()
                .is_some();
            if exists {
                continue;
            }
            let Ok(record) = hub.create_connector_item(&NewHubConnectorItem {
                short_id: None,
                workspace: workspace.to_string(),
                connector_id: manifest.id.clone(),
                kind: HubConnectorItemKind::PermissionRequest,
                session_id: None,
                request_id: None,
                permission_request_id: Some(request.id.clone()),
                external_chat: String::new(),
                external_message_id: None,
            }) else {
                continue;
            };
            let title = format!("[Permission {}]", record.short_id);
            let detail = format!("{} {}", request.kind.as_str(), request.target);
            let text = truncate_chars(
                &format!(
                    "{title}\nWorkspace: {ws}\nAgent: {agent}\nRequest: {detail}",
                    ws = short_ws(workspace),
                    agent = request.worker_name,
                ),
                MAX_MESSAGE_CHARS,
            );
            let ctx = OutboundContext {
                kind: ConnectorNotifyKind::Permission,
                title: &title,
                text: &text,
                detail: Some(&detail),
                chat_id: None,
                thread_key: None,
                actions: Some((&record.short_id, "permission_request")),
                question: None,
                questions: None,
            };
            match self.send_outbound(runner, workspace, manifest, &ctx).await {
                Ok(delivery) => {
                    let _ = hub.update_connector_item_delivery(
                        &record.short_id,
                        delivery.chat_id.as_deref(),
                        delivery.message_id.as_deref(),
                    );
                }
                Err(_) => {
                    let _ = hub.delete_connector_item(&record.short_id);
                }
            }
        }
    }

    async fn send_notification(
        &self,
        runner: &Arc<HubRunner>,
        notification: &crate::dto::HubNotificationDto,
    ) {
        let workspace = notification.workspace.as_str();
        let ws_path = Path::new(workspace);
        let is_failure = matches!(
            notification.state,
            HubRunState::Failed | HubRunState::Interrupted | HubRunState::Cancelled
        );
        let kind = if is_failure {
            ConnectorNotifyKind::FailedRun
        } else {
            ConnectorNotifyKind::Completion
        };
        let (connectors, _) = load_workspace_connectors(ws_path);
        for manifest in connectors {
            if connector_trust_state(ws_path, &manifest.id, Some(runner.store()))
                != TrustState::Trusted
            {
                continue;
            }
            if !manifest.enabled || !manifest.outbound.notify.contains(&kind) {
                continue;
            }
            let title = if is_failure {
                format!("[Hub Alert] {}", short_ws(workspace))
            } else {
                format!("[Hub Completed] {}", short_ws(workspace))
            };
            let text = truncate_chars(
                &format!("{title}\n{}", notification.summary),
                MAX_MESSAGE_CHARS,
            );
            let ctx = OutboundContext {
                kind,
                title: &title,
                text: &text,
                detail: Some(&notification.summary),
                chat_id: None,
                thread_key: None,
                actions: None,
                question: None,
                questions: None,
            };
            let _ = self.send_outbound(runner, workspace, &manifest, &ctx).await;
        }
    }

    async fn send_outbound(
        &self,
        runner: &Arc<HubRunner>,
        workspace: &str,
        manifest: &ConnectorManifest,
        ctx: &OutboundContext<'_>,
    ) -> Result<OutboundDelivery, String> {
        let state = runner
            .store()
            .hub()
            .connector_state(workspace, &manifest.id)
            .map_err(|e| e.to_string())?;
        let config = state.map(|s| s.config).unwrap_or_default();
        let (base_url, managed_token) = self.resolve_target(workspace, manifest).await?;
        let default_chat =
            manifest.outbound.chat_id.as_deref().map(|raw| {
                substitute_plain(raw, runner, workspace, manifest, &config, "", None, None)
            });
        let effective_chat = ctx
            .chat_id
            .filter(|s| !s.trim().is_empty())
            .or_else(|| default_chat.as_deref().filter(|s| !s.trim().is_empty()));

        match manifest.protocol {
            ConnectorProtocol::HubV1 => {
                let path = manifest.outbound.path.as_deref().unwrap_or("/messages");
                let url = format!("{base_url}{path}");
                let headers = build_headers(
                    runner,
                    workspace,
                    manifest,
                    &config,
                    "",
                    &manifest.outbound.headers,
                    managed_token.as_deref(),
                );
                let actions = if ctx.kind == ConnectorNotifyKind::Question
                    && ctx
                        .questions
                        .as_deref()
                        .is_some_and(has_structured_questionnaire)
                {
                    Vec::new()
                } else {
                    build_hub_v1_actions(manifest, ctx.actions)
                };
                let event_name = notify_kind_str(ctx.kind);
                let item_id = ctx.actions.map(|(short_id, _)| short_id);
                let payload = HubV1OutboundMessage {
                    protocol: "hub_v1",
                    event: event_name,
                    workspace,
                    workspace_name: short_ws(workspace),
                    connector_id: &manifest.id,
                    item_id,
                    thread_key: ctx.thread_key,
                    chat_id: effective_chat,
                    title: ctx.title,
                    text: ctx.text,
                    detail: ctx.detail,
                    actions,
                    question: ctx.question.clone(),
                    questions: ctx.questions.clone(),
                };
                let body = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
                let resp = self
                    .send_json_or_text("POST", &url, &headers, Some(&body), DEFAULT_REQUEST_TIMEOUT)
                    .await?;
                let resp_chat = resp
                    .as_ref()
                    .and_then(|v| v.get("chat_id"))
                    .map(value_to_string)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| effective_chat.map(str::to_string));
                let resp_msg = resp
                    .as_ref()
                    .and_then(|v| v.get("message_id"))
                    .map(value_to_string)
                    .filter(|s| !s.trim().is_empty());
                Ok(OutboundDelivery {
                    chat_id: resp_chat,
                    message_id: resp_msg,
                })
            }
            ConnectorProtocol::Http => {
                let raw_path = manifest.outbound.path.as_deref().unwrap_or("/");
                let sub_path = substitute_url_part(
                    raw_path,
                    runner,
                    workspace,
                    manifest,
                    &config,
                    "",
                    effective_chat,
                    ctx.thread_key,
                );
                let query_pairs: Vec<(String, String)> = manifest
                    .outbound
                    .query
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            substitute_plain(
                                v,
                                runner,
                                workspace,
                                manifest,
                                &config,
                                "",
                                effective_chat,
                                ctx.thread_key,
                            ),
                        )
                    })
                    .collect();
                let url = append_query_params(&format!("{base_url}{sub_path}"), &query_pairs);
                let headers = build_headers(
                    runner,
                    workspace,
                    manifest,
                    &config,
                    "",
                    &manifest.outbound.headers,
                    managed_token.as_deref(),
                );
                let raw_body = manifest.outbound.body.as_deref().unwrap_or("{}");
                let rendered_actions = render_http_actions(manifest, ctx.actions);
                let body = substitute_json_body(
                    raw_body,
                    runner,
                    workspace,
                    manifest,
                    &config,
                    "",
                    Some(ctx.title),
                    Some(ctx.text),
                    ctx.detail,
                    effective_chat,
                    ctx.thread_key,
                    Some(&rendered_actions),
                );
                let resp = self
                    .send_json_or_text(
                        &manifest.outbound.method,
                        &url,
                        &headers,
                        Some(&body),
                        DEFAULT_REQUEST_TIMEOUT,
                    )
                    .await?;
                let resp_chat = manifest
                    .outbound
                    .chat_id_path
                    .as_deref()
                    .and_then(|p| resp.as_ref().and_then(|v| json_path(v, p)))
                    .map(value_to_string)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| effective_chat.map(str::to_string));
                let resp_msg = manifest
                    .outbound
                    .message_id_path
                    .as_deref()
                    .and_then(|p| resp.as_ref().and_then(|v| json_path(v, p)))
                    .map(value_to_string)
                    .filter(|s| !s.trim().is_empty());
                Ok(OutboundDelivery {
                    chat_id: resp_chat,
                    message_id: resp_msg,
                })
            }
        }
    }
}

fn connector_venv_dir(runner: &HubRunner, workspace: &str, connector_id: &str) -> PathBuf {
    let base = runner
        .data_dir()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    let mut hasher = Sha256::new();
    hasher.update(workspace.as_bytes());
    hasher.update([0u8]);
    hasher.update(connector_id.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(24);
    for byte in &digest[..12] {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    base.join("connector-venvs").join(hex)
}

async fn resolve_question_item(
    runner: &Arc<HubRunner>,
    workspace: &str,
    session_id: &str,
    request_id: &str,
    selected_answer: &str,
) -> bool {
    let header = runner
        .list_inbox(Some(workspace))
        .await
        .ok()
        .and_then(|items| {
            items
                .into_iter()
                .find(|entry| entry.session_id == session_id && entry.request_id == request_id)
                .and_then(|entry| entry.questions)
                .and_then(|questions| questions.into_iter().next())
                .map(|question| question.header)
        })
        .unwrap_or_default();
    runner
        .answer_inbox_question(
            session_id,
            request_id,
            crate::dto::AnswerQuestionRequest {
                answers: Some(vec![QuestionAnswer {
                    header,
                    selected: vec![selected_answer.to_string()],
                }]),
                rerun: true,
                prompt: None,
            },
        )
        .await
        .is_ok()
}

fn normalize_question_answers(
    raw: &[QuestionAnswer],
    expected_headers: Option<&[String]>,
) -> Option<Vec<QuestionAnswer>> {
    if raw.is_empty() || raw.len() > MAX_QUESTION_ANSWERS {
        return None;
    }
    let mut normalized = Vec::with_capacity(raw.len());
    for entry in raw {
        let header = entry.header.trim();
        if header.is_empty() {
            return None;
        }
        if let Some(headers) = expected_headers
            && !headers.is_empty()
            && !headers.iter().any(|h| h == header)
        {
            return None;
        }
        let selected: Vec<String> = entry
            .selected
            .iter()
            .map(|s| truncate_chars(s.trim(), MAX_ANSWER_VALUE_CHARS))
            .filter(|s| !s.is_empty())
            .take(MAX_SELECTED_PER_QUESTION)
            .collect();
        if selected.is_empty() {
            return None;
        }
        normalized.push(QuestionAnswer {
            header: header.to_string(),
            selected,
        });
    }
    Some(normalized)
}

async fn resolve_question_answers(
    runner: &Arc<HubRunner>,
    workspace: &str,
    session_id: &str,
    request_id: &str,
    raw_answers: &[QuestionAnswer],
) -> bool {
    let expected_headers = runner
        .list_inbox(Some(workspace))
        .await
        .ok()
        .and_then(|items| {
            items
                .into_iter()
                .find(|entry| entry.session_id == session_id && entry.request_id == request_id)
                .and_then(|entry| entry.questions)
                .map(|questions| {
                    questions
                        .into_iter()
                        .map(|question| question.header.trim().to_string())
                        .collect::<Vec<_>>()
                })
        });
    let Some(answers) = normalize_question_answers(raw_answers, expected_headers.as_deref()) else {
        return false;
    };
    runner
        .answer_inbox_question(
            session_id,
            request_id,
            crate::dto::AnswerQuestionRequest {
                answers: Some(answers),
                rerun: true,
                prompt: None,
            },
        )
        .await
        .is_ok()
}

fn has_structured_questionnaire(questions: &[Value]) -> bool {
    questions.len() > 1
        || questions.iter().any(|q| {
            q.get("options")
                .and_then(Value::as_array)
                .is_some_and(|opts| !opts.is_empty())
        })
}

fn is_workspace_stopped(runner: &HubRunner, workspace: &str) -> bool {
    runner
        .store()
        .hub()
        .get_workspace_by_path(workspace)
        .ok()
        .flatten()
        .is_some_and(|ws| ws.state == HubWorkspaceState::Stopped)
}

pub fn secret_is_set(runner: &HubRunner, workspace: &str, key: &str) -> bool {
    let vault_key = env_vault_key(workspace, key);
    matches!(
        runner.secrets.read_credential(&vault_key),
        Ok(Some(Credential::Env(value))) if !value.trim().is_empty()
    )
}

fn collect_secrets(
    runner: &Arc<HubRunner>,
    workspace: &str,
    manifest: &ConnectorManifest,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for secret in &manifest.secrets {
        if let Some(value) = read_secret(runner, workspace, &secret.key) {
            out.insert(secret.key.clone(), value);
        }
    }
    out
}

fn missing_secrets(
    runner: &Arc<HubRunner>,
    workspace: &str,
    manifest: &ConnectorManifest,
) -> Vec<String> {
    manifest
        .secrets
        .iter()
        .filter(|secret| read_secret(runner, workspace, &secret.key).is_none())
        .map(|secret| secret.key.clone())
        .collect()
}

fn read_secret(runner: &Arc<HubRunner>, workspace: &str, key: &str) -> Option<String> {
    let vault_key = env_vault_key(workspace, key);
    match runner.secrets.read_credential(&vault_key) {
        Ok(Some(Credential::Env(value))) if !value.trim().is_empty() => Some(value),
        _ => None,
    }
}

fn request_missing_secrets(
    runner: &Arc<HubRunner>,
    workspace: &str,
    manifest: &ConnectorManifest,
    missing: &[String],
) {
    let hub = runner.store().hub();
    let Ok(Some(orch)) = hub.active_orchestrator_for_workspace(workspace) else {
        return;
    };
    let Ok(existing) =
        hub.list_env_requests(Some(workspace), Some(HubEnvRequestStatus::PendingUser))
    else {
        return;
    };
    let mut created_any = false;
    for key in missing {
        if existing.iter().any(|req| req.key == *key) {
            continue;
        }
        let description = manifest
            .secrets
            .iter()
            .find(|s| s.key == *key)
            .map(|s| s.description.clone())
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| format!("Provide value for connector {} secret {key}", manifest.id));
        if hub
            .create_env_request(&NewHubEnvRequest {
                workspace: workspace.to_string(),
                worker_id: orch.id.clone(),
                worker_name: orch.name.clone(),
                session_id: None,
                key: key.clone(),
                description: description.clone(),
                is_secret: true,
                kind: HubEnvRequestKind::ProvideValue,
                reason: description,
                status: HubEnvRequestStatus::PendingUser,
                target_agent_id: None,
            })
            .is_ok()
        {
            created_any = true;
        }
    }
    if created_any {
        runner.emit_sse(HubSseEvent::InboxUpdated);
    }
}

fn extract_http_inbound_event(
    manifest: &ConnectorManifest,
    item: &Value,
) -> Option<NormalizedInboundEvent> {
    let event_key = manifest
        .inbound
        .event_key
        .as_deref()
        .and_then(|path| json_path(item, path))
        .map(value_to_string)
        .unwrap_or_default();
    if event_key.trim().is_empty() {
        return None;
    }
    let action_data = manifest
        .inbound
        .action_data
        .as_deref()
        .and_then(|path| json_path(item, path))
        .map(value_to_string)
        .filter(|s| !s.trim().is_empty());
    if action_data.is_some() {
        let chat_id = manifest
            .inbound
            .action_chat
            .as_deref()
            .or(manifest.inbound.chat_id.as_deref())
            .and_then(|path| json_path(item, path))
            .map(value_to_string)
            .unwrap_or_default();
        let sender_id = manifest
            .inbound
            .action_sender
            .as_deref()
            .or(manifest.inbound.sender_id.as_deref())
            .and_then(|path| json_path(item, path))
            .map(value_to_string)
            .filter(|s| !s.trim().is_empty());
        return Some(NormalizedInboundEvent {
            event_key,
            kind: InboundEventKind::Action,
            chat_id,
            thread_key: None,
            sender_id,
            sender_name: None,
            text: None,
            action_data,
            answer_text: None,
            answers: None,
        });
    }
    let prompt = manifest
        .inbound
        .prompt
        .as_deref()
        .and_then(|path| json_path(item, path))
        .map(value_to_string)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;
    let chat_id = manifest
        .inbound
        .chat_id
        .as_deref()
        .or(manifest.inbound.thread_key.as_deref())
        .and_then(|path| json_path(item, path))
        .map(value_to_string)
        .unwrap_or_default();
    let thread_key = manifest
        .inbound
        .thread_key
        .as_deref()
        .and_then(|path| json_path(item, path))
        .map(value_to_string)
        .filter(|s| !s.trim().is_empty());
    let sender_id = manifest
        .inbound
        .sender_id
        .as_deref()
        .and_then(|path| json_path(item, path))
        .map(value_to_string)
        .filter(|s| !s.trim().is_empty());
    Some(NormalizedInboundEvent {
        event_key,
        kind: InboundEventKind::Message,
        chat_id,
        thread_key,
        sender_id,
        sender_name: None,
        text: Some(prompt),
        action_data: None,
        answer_text: None,
        answers: None,
    })
}

fn next_http_cursor(
    poll: &crate::connector::ConnectorPollSpec,
    response: &Value,
    items: &[Value],
) -> Option<String> {
    if let Some(spec) = poll.cursor.as_ref() {
        let raw = match spec.source {
            ConnectorCursorSource::ResponsePath => {
                json_path(response, &spec.path).map(value_to_string)
            }
            ConnectorCursorSource::ItemField => items
                .iter()
                .filter_map(|item| json_path(item, &spec.path).map(value_to_string))
                .rfind(|s| !s.is_empty()),
        }?;
        if raw.is_empty() {
            return None;
        }
        return Some(match spec.advance {
            ConnectorCursorAdvance::Replace => raw,
            ConnectorCursorAdvance::Increment => raw
                .parse::<i64>()
                .map(|n| (n + 1).to_string())
                .unwrap_or(raw),
        });
    }
    let field = poll.cursor_field.as_deref()?;
    items
        .iter()
        .filter_map(|item| json_path(item, field).map(value_to_string))
        .rfind(|s| !s.is_empty())
}

fn split_allowlist(raw: &str) -> Vec<String> {
    raw.split(|c: char| c == ',' || c.is_whitespace())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn resolve_allowlist(
    static_entries: &[String],
    config_key: Option<&str>,
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut entries: Vec<String> = static_entries
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if let Some(key) = config_key {
        let raw = config.get(key).cloned().unwrap_or_else(|| {
            manifest
                .config
                .iter()
                .find(|c| c.key == key)
                .map(|c| c.default.clone())
                .unwrap_or_default()
        });
        entries.extend(split_allowlist(&raw));
    }
    entries
}

fn authorize_inbound(
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
    event: &NormalizedInboundEvent,
) -> Result<(), String> {
    let allowed_senders = resolve_allowlist(
        &manifest.inbound.allowed_senders,
        manifest.inbound.allowed_senders_config.as_deref(),
        manifest,
        config,
    );
    let allowed_chats = resolve_allowlist(
        &manifest.inbound.allowed_chats,
        manifest.inbound.allowed_chats_config.as_deref(),
        manifest,
        config,
    );
    if manifest.inbound.sender_policy == ConnectorSenderPolicy::Allowlist
        && allowed_senders.is_empty()
        && allowed_chats.is_empty()
    {
        return Err("allowlist policy requires allowed_senders or allowed_chats".to_string());
    }
    if !allowed_senders.is_empty() {
        let Some(sender) = event.sender_id.as_deref() else {
            return Err("missing sender_id for sender allowlist".to_string());
        };
        if !allowed_senders.iter().any(|allowed| allowed == sender) {
            return Err(format!("sender '{sender}' is not allowlisted"));
        }
    }
    if !allowed_chats.is_empty()
        && (event.chat_id.trim().is_empty()
            || !allowed_chats
                .iter()
                .any(|allowed| allowed == &event.chat_id))
    {
        return Err(format!("chat '{}' is not allowlisted", event.chat_id));
    }
    Ok(())
}

fn build_headers(
    runner: &Arc<HubRunner>,
    workspace: &str,
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
    cursor: &str,
    extra: &BTreeMap<String, String>,
    managed_token: Option<&str>,
) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    if let Some(token) = managed_token {
        headers.push(("Authorization".to_string(), format!("Bearer {token}")));
    } else if let Some(auth) = manifest.auth.as_ref() {
        let val = substitute_header_value(&auth.value, runner, workspace, manifest, config, cursor);
        if !val.is_empty() {
            headers.push((auth.header.clone(), val));
        }
    }
    for (name, raw) in extra {
        let val = substitute_header_value(raw, runner, workspace, manifest, config, cursor);
        headers.push((name.clone(), val));
    }
    headers
}

fn resolve_config_value(
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
    key: &str,
) -> String {
    config.get(key).cloned().unwrap_or_else(|| {
        manifest
            .config
            .iter()
            .find(|c| c.key == key)
            .map(|c| c.default.clone())
            .unwrap_or_default()
    })
}

fn substitute_header_value(
    template: &str,
    runner: &Arc<HubRunner>,
    workspace: &str,
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
    cursor: &str,
) -> String {
    let mut out = template.to_string();
    for secret in &manifest.secrets {
        let placeholder = format!("{{secret:{}}}", secret.key);
        if out.contains(&placeholder) {
            let value = read_secret(runner, workspace, &secret.key).unwrap_or_default();
            out = out.replace(&placeholder, &value);
        }
    }
    for entry in &manifest.config {
        let placeholder = format!("{{config:{}}}", entry.key);
        if out.contains(&placeholder) {
            let value = resolve_config_value(manifest, config, &entry.key);
            out = out.replace(&placeholder, &value);
        }
    }
    out = out.replace("{cursor}", cursor);
    out.replace(['\r', '\n', '\0'], "")
}

#[allow(clippy::too_many_arguments)]
fn substitute_plain(
    template: &str,
    runner: &Arc<HubRunner>,
    workspace: &str,
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
    cursor: &str,
    chat_id: Option<&str>,
    thread_key: Option<&str>,
) -> String {
    let mut out = template.to_string();
    for secret in &manifest.secrets {
        let placeholder = format!("{{secret:{}}}", secret.key);
        if out.contains(&placeholder) {
            let value = read_secret(runner, workspace, &secret.key).unwrap_or_default();
            out = out.replace(&placeholder, &value);
        }
    }
    for entry in &manifest.config {
        let placeholder = format!("{{config:{}}}", entry.key);
        if out.contains(&placeholder) {
            let value = resolve_config_value(manifest, config, &entry.key);
            out = out.replace(&placeholder, &value);
        }
    }
    out = out.replace("{cursor}", cursor);
    out = out.replace("{chat_id}", chat_id.unwrap_or(""));
    out = out.replace("{thread_key}", thread_key.unwrap_or(""));
    out
}

#[allow(clippy::too_many_arguments)]
fn substitute_url_part(
    template: &str,
    runner: &Arc<HubRunner>,
    workspace: &str,
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
    cursor: &str,
    chat_id: Option<&str>,
    thread_key: Option<&str>,
) -> String {
    let mut out = template.to_string();
    for secret in &manifest.secrets {
        let placeholder = format!("{{secret:{}}}", secret.key);
        if out.contains(&placeholder) {
            let value = read_secret(runner, workspace, &secret.key).unwrap_or_default();
            out = out.replace(&placeholder, &url_encode(&value));
        }
    }
    for entry in &manifest.config {
        let placeholder = format!("{{config:{}}}", entry.key);
        if out.contains(&placeholder) {
            let value = resolve_config_value(manifest, config, &entry.key);
            out = out.replace(&placeholder, &url_encode(&value));
        }
    }
    out = out.replace("{cursor}", &url_encode(cursor));
    out = out.replace("{chat_id}", &url_encode(chat_id.unwrap_or("")));
    out = out.replace("{thread_key}", &url_encode(thread_key.unwrap_or("")));
    out
}

#[allow(clippy::too_many_arguments)]
fn substitute_json_body(
    template: &str,
    runner: &Arc<HubRunner>,
    workspace: &str,
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
    cursor: &str,
    title: Option<&str>,
    text: Option<&str>,
    detail: Option<&str>,
    chat_id: Option<&str>,
    thread_key: Option<&str>,
    actions_json: Option<&str>,
) -> String {
    let mut out = template.to_string();
    for secret in &manifest.secrets {
        let placeholder = format!("{{secret:{}}}", secret.key);
        if out.contains(&placeholder) {
            let value = read_secret(runner, workspace, &secret.key).unwrap_or_default();
            out = out.replace(&placeholder, &escape_json_string(&value));
        }
    }
    for entry in &manifest.config {
        let placeholder = format!("{{config:{}}}", entry.key);
        if out.contains(&placeholder) {
            let value = resolve_config_value(manifest, config, &entry.key);
            out = out.replace(&placeholder, &escape_json_string(&value));
        }
    }
    out = out.replace("{cursor}", &escape_json_string(cursor));
    out = out.replace("{workspace}", &escape_json_string(&short_ws(workspace)));
    if let Some(title) = title {
        out = out.replace("{title}", &escape_json_string(title));
    }
    if let Some(text) = text {
        out = out.replace("{text}", &escape_json_string(text));
    }
    out = out.replace("{detail}", &escape_json_string(detail.unwrap_or("")));
    out = out.replace("{chat_id}", &escape_json_string(chat_id.unwrap_or("")));
    out = out.replace(
        "{thread_key}",
        &escape_json_string(thread_key.unwrap_or("")),
    );
    if out.contains("{actions}") {
        out = out.replace("{actions}", actions_json.unwrap_or("[]"));
    }
    out
}

fn build_hub_v1_actions(
    manifest: &ConnectorManifest,
    actions: Option<(&str, &str)>,
) -> Vec<HubV1ActionPayload> {
    let Some((short_id, kind)) = actions else {
        return Vec::new();
    };
    let prefix = match kind {
        "permission_request" => "pm",
        _ => "ap",
    };
    manifest
        .outbound
        .actions
        .iter()
        .filter(|action| decision_matches_kind(action.decision, kind))
        .map(|action| HubV1ActionPayload {
            id: action.id.clone(),
            label: action.label.clone(),
            decision: action.decision,
            callback: format!("{prefix}:{short_id}:{}", action.id),
        })
        .collect()
}

fn render_http_actions(manifest: &ConnectorManifest, actions: Option<(&str, &str)>) -> String {
    let payloads = build_hub_v1_actions(manifest, actions);
    if payloads.is_empty() {
        return "[]".to_string();
    }
    if let Some(tpl) = manifest.outbound.actions_template.as_deref() {
        let rendered: Vec<String> = payloads
            .iter()
            .map(|item| {
                let decision = serde_json::to_value(item.decision)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default();
                tpl.replace("{id}", &escape_json_string(&item.id))
                    .replace("{label}", &escape_json_string(&item.label))
                    .replace("{decision}", &escape_json_string(&decision))
                    .replace("{callback}", &escape_json_string(&item.callback))
            })
            .collect();
        return format!("[{}]", rendered.join(","));
    }
    serde_json::to_string(&payloads).unwrap_or_else(|_| "[]".to_string())
}

fn resolve_approval_action(
    decision: ConnectorActionDecision,
    answer_text: Option<&str>,
) -> Option<(ApprovalDecision, Option<GrantScope>)> {
    match decision {
        ConnectorActionDecision::Accept => Some((ApprovalDecision::Accept, None)),
        ConnectorActionDecision::AcceptSession => Some((
            ApprovalDecision::AcceptForSession,
            Some(GrantScope::Session),
        )),
        ConnectorActionDecision::Decline => {
            match answer_text.map(str::trim).filter(|s| !s.is_empty()) {
                Some(reason) => Some((
                    ApprovalDecision::DeclineWithReason(reason.to_string()),
                    None,
                )),
                None => Some((ApprovalDecision::Decline, None)),
            }
        }
        ConnectorActionDecision::Grant | ConnectorActionDecision::Deny => None,
    }
}

fn format_permission_decision_note(connector_title: &str, answer_text: Option<&str>) -> String {
    match answer_text.map(str::trim).filter(|s| !s.is_empty()) {
        Some(note) => format!("Decided via {connector_title}: {note}"),
        None => format!("Decided via {connector_title}"),
    }
}

fn decision_matches_kind(decision: ConnectorActionDecision, kind: &str) -> bool {
    match kind {
        "permission_request" => matches!(
            decision,
            ConnectorActionDecision::Grant | ConnectorActionDecision::Deny
        ),
        "question" => matches!(
            decision,
            ConnectorActionDecision::Accept | ConnectorActionDecision::Decline
        ),
        _ => matches!(
            decision,
            ConnectorActionDecision::Accept
                | ConnectorActionDecision::AcceptSession
                | ConnectorActionDecision::Decline
        ),
    }
}

fn is_valid_thread_key(trimmed: &str) -> bool {
    trimmed.chars().count() <= MAX_THREAD_KEY_CHARS
        && !trimmed.chars().any(char::is_control)
        && !trimmed.eq_ignore_ascii_case(crate::threads::INTERNAL_OPS_THREAD_KEY)
}

fn authorize_outbound_chat_id(
    manifest: &ConnectorManifest,
    config: &BTreeMap<String, String>,
    default_chat: Option<&str>,
    requested_chat: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(raw) = requested_chat else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(char::is_control) {
        return Err("chat_id must not contain control characters".to_string());
    }
    let mut allowed = resolve_allowlist(
        &manifest.inbound.allowed_chats,
        manifest.inbound.allowed_chats_config.as_deref(),
        manifest,
        config,
    );
    if let Some(chat) = default_chat.map(str::trim).filter(|s| !s.is_empty()) {
        allowed.push(chat.to_string());
    }
    if let Some(cfg_chat) = config
        .get("chat_id")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        allowed.push(cfg_chat.to_string());
    } else if let Some(spec) = manifest.config.iter().find(|c| c.key == "chat_id") {
        let def = spec.default.trim();
        if !def.is_empty() {
            allowed.push(def.to_string());
        }
    }
    if allowed.is_empty() {
        if manifest.inbound.sender_policy == ConnectorSenderPolicy::Open {
            return Ok(Some(trimmed.to_string()));
        }
        return Err(format!(
            "chat_id override is not allowed until chat_id or allowed_chats is configured for connector '{}'",
            manifest.id
        ));
    }
    if allowed.iter().any(|entry| entry == trimmed) {
        return Ok(Some(trimmed.to_string()));
    }
    Err(format!(
        "chat_id '{trimmed}' is not allowed for connector '{}'",
        manifest.id
    ))
}

fn notify_kind_str(kind: ConnectorNotifyKind) -> &'static str {
    match kind {
        ConnectorNotifyKind::Approval => "approval",
        ConnectorNotifyKind::Question => "question",
        ConnectorNotifyKind::Permission => "permission",
        ConnectorNotifyKind::FailedRun => "failed_run",
        ConnectorNotifyKind::Completion => "completion",
        ConnectorNotifyKind::Reply => "reply",
        ConnectorNotifyKind::Message => "message",
    }
}

fn append_query_params(base: &str, params: &[(String, String)]) -> String {
    if params.is_empty() {
        return base.to_string();
    }
    let sep = if base.contains('?') { '&' } else { '?' };
    let encoded: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
        .collect();
    format!("{base}{sep}{}", encoded.join("&"))
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if matches!(
            byte,
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~'
        ) {
            out.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn escape_json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn extract_items(response: &Value, items_path: Option<&str>) -> Vec<Value> {
    let target = match items_path {
        Some(path) => json_path(response, path),
        None => Some(response),
    };
    match target {
        Some(Value::Array(items)) => items.clone(),
        Some(value) => vec![value.clone()],
        None => Vec::new(),
    }
}

fn json_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = value;
    for segment in path.split('.') {
        if segment.is_empty() {
            continue;
        }
        current = current.get(segment)?;
    }
    Some(current)
}

fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn sanitize_reqwest_err(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "connector request timed out".to_string()
    } else if err.is_connect() {
        "connector connection failed".to_string()
    } else if let Some(status) = err.status() {
        format!("connector HTTP error {}", status.as_u16())
    } else {
        "connector HTTP request failed".to_string()
    }
}

fn extract_final_assistant_text(events: &[meerai_session::LoggedEvent]) -> Option<String> {
    let start = events
        .iter()
        .rposition(|entry| matches!(entry.event, SessionEvent::TurnStarted { .. }))
        .unwrap_or(0);
    events[start..].iter().rev().find_map(|entry| {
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
    })
}

fn format_inbox_parts(
    short_id: &str,
    item: &InboxItemDto,
) -> (
    String,
    String,
    Option<String>,
    Option<Value>,
    Option<Vec<Value>>,
) {
    let ws = short_ws(&item.workspace);
    match item.kind {
        InboxItemKind::Approval => {
            let preview = item.preview.as_ref();
            let req_title = preview.map(|p| p.title.as_str()).unwrap_or("Approval");
            let detail = preview
                .map(|p| p.detail.as_str())
                .filter(|d| !d.trim().is_empty())
                .map(|d| truncate_chars(d, 900));
            let title = format!("[Approval {short_id}] {req_title}");
            let detail_line = detail
                .as_deref()
                .map(|d| format!("\nDetail: {d}"))
                .unwrap_or_default();
            let text = truncate_chars(
                &format!(
                    "[Approval {short_id}]\nWorkspace: {ws}\nAgent: {}\nRequest: {req_title}{detail_line}",
                    item.agent_name
                ),
                MAX_MESSAGE_CHARS,
            );
            (title, text, detail, None, None)
        }
        InboxItemKind::Question => {
            let questions = item.questions.as_deref().unwrap_or(&[]);
            let title = format!("[Question {short_id}]");
            let mut body = format!(
                "[Question {short_id}]\nWorkspace: {ws}\nAgent: {}\n",
                item.agent_name
            );
            for (idx, q) in questions.iter().enumerate() {
                body.push_str(&format!("\n{}. {}: {}\n", idx + 1, q.header, q.question));
                for (oidx, opt) in q.options.iter().enumerate() {
                    body.push_str(&format!("  - {}) {}\n", oidx + 1, opt.label));
                }
            }
            let all_qs: Vec<Value> = questions
                .iter()
                .map(|q| {
                    serde_json::json!({
                        "header": q.header,
                        "prompt": q.question,
                        "options": q.options.iter().map(|o| o.label.clone()).collect::<Vec<_>>(),
                        "multi_select": q.multiple,
                    })
                })
                .collect();
            let first_q = all_qs.first().cloned();
            let questions_opt = (!all_qs.is_empty()).then_some(all_qs);
            (
                title,
                truncate_chars(&body, MAX_MESSAGE_CHARS),
                None,
                first_q,
                questions_opt,
            )
        }
    }
}

fn short_ws(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
        .to_string()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in text.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

fn sanitize_dynamic_text(raw: &str, max_chars: usize) -> String {
    truncate_chars(&redact_text(raw.trim()), max_chars)
}

fn sanitize_dynamic_ui(raw: ConnectorDynamicUiDto) -> ConnectorDynamicUiDto {
    let mut fields = BTreeMap::new();
    for (k, v) in raw.fields.into_iter().take(MAX_DYNAMIC_FIELDS) {
        let key = sanitize_dynamic_text(&k, 64);
        if key.is_empty() {
            continue;
        }
        fields.insert(key, sanitize_dynamic_text(&v, 2048));
    }

    let mut statuses = BTreeMap::new();
    for (k, v) in raw.statuses.into_iter().take(MAX_DYNAMIC_STATUSES) {
        let key = sanitize_dynamic_text(&k, 64);
        let label = sanitize_dynamic_text(&v.label, 128);
        if key.is_empty() || label.is_empty() {
            continue;
        }
        statuses.insert(
            key,
            ConnectorDynamicStatusDto {
                label,
                tone: v.tone,
            },
        );
    }

    let mut options = BTreeMap::new();
    for (k, list) in raw.options.into_iter().take(MAX_DYNAMIC_OPTION_GROUPS) {
        let key = sanitize_dynamic_text(&k, 64);
        if key.is_empty() {
            continue;
        }
        let mut clean_opts = Vec::new();
        for opt in list.into_iter().take(MAX_DYNAMIC_OPTIONS_PER_GROUP) {
            let value = sanitize_dynamic_text(&opt.value, 256);
            if value.is_empty() {
                continue;
            }
            let label = sanitize_dynamic_text(&opt.label, 256);
            clean_opts.push(ConnectorSelectOption {
                label: if label.is_empty() {
                    value.clone()
                } else {
                    label
                },
                value,
            });
        }
        options.insert(key, clean_opts);
    }

    let mut stats = BTreeMap::new();
    for (k, list) in raw.stats.into_iter().take(MAX_DYNAMIC_STAT_GROUPS) {
        let key = sanitize_dynamic_text(&k, 64);
        if key.is_empty() {
            continue;
        }
        let mut clean_stats = Vec::new();
        for stat in list.into_iter().take(MAX_DYNAMIC_STATS_PER_GROUP) {
            let label = sanitize_dynamic_text(&stat.label, 128);
            let value = sanitize_dynamic_text(&stat.value, 128);
            if label.is_empty() {
                continue;
            }
            clean_stats.push(ConnectorDynamicStatDto {
                label,
                value,
                tone: stat.tone,
            });
        }
        stats.insert(key, clean_stats);
    }

    ConnectorDynamicUiDto {
        fields,
        statuses,
        options,
        stats,
        updated_at_ms: Some(now_millis()),
    }
}

fn dynamic_ui_content_eq(
    prev: Option<&ConnectorDynamicUiDto>,
    next: &ConnectorDynamicUiDto,
) -> bool {
    let Some(prev) = prev else {
        return false;
    };
    prev.fields == next.fields
        && prev.statuses == next.statuses
        && prev.options == next.options
        && prev.stats == next.stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connector::{
        ConnectorActionSpec, ConnectorConfigSpec, ConnectorInboundSpec, ConnectorOutboundSpec,
        ConnectorPollSpec, ConnectorSecretSpec, ConnectorUiSpec,
    };

    fn sample_http_manifest() -> ConnectorManifest {
        ConnectorManifest {
            id: "test-http".to_string(),
            title: "Test HTTP".to_string(),
            description: String::new(),
            enabled: true,
            pack: None,
            transport: ConnectorTransport::Poll,
            protocol: ConnectorProtocol::Http,
            base_url: Some("https://api.example.com".to_string()),
            server: None,
            auth: None,
            secrets: vec![ConnectorSecretSpec {
                key: "API_TOKEN".to_string(),
                description: String::new(),
                is_secret: true,
            }],
            config: vec![ConnectorConfigSpec {
                key: "allowed_senders".to_string(),
                label: String::new(),
                default: String::new(),
                description: String::new(),
                placeholder: String::new(),
            }],
            poll: Some(ConnectorPollSpec {
                path: Some("/events".to_string()),
                method: "GET".to_string(),
                headers: BTreeMap::new(),
                query: BTreeMap::new(),
                body: None,
                interval_secs: 5,
                long_poll_secs: 0,
                timeout_secs: 10,
                limit: 10,
                items_path: Some("items".to_string()),
                cursor_field: Some("id".to_string()),
                cursor: None,
            }),
            inbound: ConnectorInboundSpec {
                sender_policy: ConnectorSenderPolicy::Allowlist,
                allowed_senders: Vec::new(),
                allowed_senders_config: Some("allowed_senders".to_string()),
                ..Default::default()
            },
            outbound: ConnectorOutboundSpec {
                notify: vec![ConnectorNotifyKind::Approval],
                path: Some("/send".to_string()),
                body: Some(r#"{"text":"{text}","actions":{actions}}"#.to_string()),
                actions: vec![ConnectorActionSpec {
                    id: "ok".to_string(),
                    label: "Approve".to_string(),
                    decision: ConnectorActionDecision::Accept,
                }],
                ..Default::default()
            },
            ui: ConnectorUiSpec::default(),
        }
    }

    #[test]
    fn json_path_reads_nested_fields() {
        let value = serde_json::json!({"message": {"text": "hello", "chat": {"id": 42}}});
        assert_eq!(
            json_path(&value, "message.text").map(value_to_string),
            Some("hello".to_string())
        );
        assert_eq!(
            json_path(&value, "message.chat.id").map(value_to_string),
            Some("42".to_string())
        );
        assert!(json_path(&value, "message.missing").is_none());
    }

    #[test]
    fn escape_json_string_escapes_quotes_and_newlines() {
        assert_eq!(escape_json_string("a\"b\nc"), "a\\\"b\\nc");
    }

    #[test]
    fn render_http_actions_always_returns_valid_json() {
        let manifest = sample_http_manifest();
        assert_eq!(render_http_actions(&manifest, None), "[]");
        let rendered = render_http_actions(&manifest, Some(("s1", "approval")));
        let parsed: Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(parsed.as_array().unwrap().len(), 1);
        assert_eq!(parsed[0]["callback"], "ap:s1:ok");
    }

    #[test]
    fn allowlist_policy_fails_closed_when_empty_and_enforces_senders() {
        let manifest = sample_http_manifest();
        let ev = NormalizedInboundEvent {
            event_key: "e1".to_string(),
            kind: InboundEventKind::Message,
            chat_id: "c1".to_string(),
            thread_key: None,
            sender_id: Some("u1".to_string()),
            sender_name: None,
            text: Some("hi".to_string()),
            action_data: None,
            answer_text: None,
            answers: None,
        };
        assert!(authorize_inbound(&manifest, &BTreeMap::new(), &ev).is_err());

        let mut cfg = BTreeMap::new();
        cfg.insert("allowed_senders".to_string(), "u1, u2".to_string());
        assert!(authorize_inbound(&manifest, &cfg, &ev).is_ok());

        let bad_ev = NormalizedInboundEvent {
            sender_id: Some("u3".to_string()),
            ..ev
        };
        assert!(authorize_inbound(&manifest, &cfg, &bad_ev).is_err());
    }

    #[test]
    fn next_http_cursor_supports_increment_and_response_path() {
        let mut poll = sample_http_manifest().poll.unwrap();
        poll.cursor = Some(crate::connector::ConnectorCursorSpec {
            source: ConnectorCursorSource::ItemField,
            path: "id".to_string(),
            advance: ConnectorCursorAdvance::Increment,
            initial: "0".to_string(),
        });
        let resp = serde_json::json!({"next": "opaque-2", "items": [{"id": 9}, {"id": 10}]});
        let items = extract_items(&resp, Some("items"));
        assert_eq!(
            next_http_cursor(&poll, &resp, &items).as_deref(),
            Some("11")
        );

        poll.cursor = Some(crate::connector::ConnectorCursorSpec {
            source: ConnectorCursorSource::ResponsePath,
            path: "next".to_string(),
            advance: ConnectorCursorAdvance::Replace,
            initial: String::new(),
        });
        assert_eq!(
            next_http_cursor(&poll, &resp, &items).as_deref(),
            Some("opaque-2")
        );
    }

    #[test]
    fn resolve_approval_action_maps_decisions_and_decline_reason() {
        assert_eq!(
            resolve_approval_action(ConnectorActionDecision::Accept, None),
            Some((ApprovalDecision::Accept, None))
        );
        assert_eq!(
            resolve_approval_action(ConnectorActionDecision::AcceptSession, Some("ignored")),
            Some((
                ApprovalDecision::AcceptForSession,
                Some(GrantScope::Session)
            ))
        );
        assert_eq!(
            resolve_approval_action(ConnectorActionDecision::Decline, None),
            Some((ApprovalDecision::Decline, None))
        );
        assert_eq!(
            resolve_approval_action(ConnectorActionDecision::Decline, Some("   ")),
            Some((ApprovalDecision::Decline, None))
        );
        assert_eq!(
            resolve_approval_action(ConnectorActionDecision::Decline, Some(" use git diff ")),
            Some((
                ApprovalDecision::DeclineWithReason("use git diff".to_string()),
                None
            ))
        );
        assert_eq!(
            resolve_approval_action(ConnectorActionDecision::Grant, None),
            None
        );
        assert_eq!(
            resolve_approval_action(ConnectorActionDecision::Deny, None),
            None
        );
    }

    #[test]
    fn format_permission_decision_note_includes_reason_when_present() {
        assert_eq!(
            format_permission_decision_note("Telegram", None),
            "Decided via Telegram"
        );
        assert_eq!(
            format_permission_decision_note("Telegram", Some("  ")),
            "Decided via Telegram"
        );
        assert_eq!(
            format_permission_decision_note("Telegram", Some(" only read access ")),
            "Decided via Telegram: only read access"
        );
    }

    #[test]
    fn normalize_question_answers_and_structured_detection() {
        let multi = vec![serde_json::json!({
            "header": "Target",
            "prompt": "Where?",
            "options": [],
            "multi_select": false
        })];
        assert!(!has_structured_questionnaire(&multi));

        let with_opts = vec![serde_json::json!({
            "header": "Env",
            "prompt": "Which?",
            "options": ["staging", "prod"],
            "multi_select": false
        })];
        assert!(has_structured_questionnaire(&with_opts));

        let headers = vec!["Env".to_string(), "Channels".to_string()];
        let valid = normalize_question_answers(
            &[
                QuestionAnswer {
                    header: " Env ".to_string(),
                    selected: vec![" staging ".to_string(), " ".to_string()],
                },
                QuestionAnswer {
                    header: "Channels".to_string(),
                    selected: vec!["Telegram".to_string(), "Email".to_string()],
                },
            ],
            Some(&headers),
        )
        .expect("valid answers");
        assert_eq!(valid.len(), 2);
        assert_eq!(valid[0].header, "Env");
        assert_eq!(valid[0].selected, vec!["staging".to_string()]);
        assert_eq!(
            valid[1].selected,
            vec!["Telegram".to_string(), "Email".to_string()]
        );

        assert!(
            normalize_question_answers(
                &[QuestionAnswer {
                    header: "Unknown".to_string(),
                    selected: vec!["x".to_string()],
                }],
                Some(&headers),
            )
            .is_none()
        );
        assert!(
            normalize_question_answers(
                &[QuestionAnswer {
                    header: "Env".to_string(),
                    selected: vec!["   ".to_string()],
                }],
                Some(&headers),
            )
            .is_none()
        );
    }
}
