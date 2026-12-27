#![allow(dead_code, unused_imports)]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use meerai_agents::{AgentCommand, AgentEvent, CallId, TurnId};
use meerai_common::secrets::{MemorySecretStore, SecretStore};
use meerai_core::{ToolObservation, ToolOutput};
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    CreateAgentRequest, HubEngine, HubEngineConfig, HubRuntimeConfig, RegisterWorkspaceRequest,
    WorkspaceOverviewDto,
};
use meerai_policy::ApprovalMode;
use meerai_providers::secrets::{KeychainBackend, VaultSecretStore};
use meerai_session::{LoggedEvent, Seq, SessionEvent, SessionId, SessionSummary};
use meerai_store::{
    HubAgent, HubAgentRole, HubNotifyMode, HubRun, HubRunState, HubToolProfile,
    HubWorkspaceIsolation, Store,
};
use tokio::sync::mpsc;

pub struct FakeWorkerHandle {
    pub session_id: SessionId,
    pub cmd_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AgentCommand>>>,
    pub event_tx: Option<mpsc::UnboundedSender<AgentEvent>>,
}

pub struct FakeOpener {
    store: Store,
    next_id: Mutex<u64>,
    next_seq: Mutex<u64>,
    events: Arc<Mutex<HashMap<String, Vec<LoggedEvent>>>>,
    workers: Mutex<HashMap<String, Vec<FakeWorkerHandle>>>,
    worker_order: Mutex<Vec<String>>,
    pub open_hub_max_turn_secs: Mutex<Vec<u64>>,
    pub created_cwds: Mutex<Vec<(String, PathBuf)>>,
    pub session_cwds: Mutex<HashMap<String, String>>,
    pub heal_count: Mutex<HashMap<String, usize>>,
    pub append_gate: Arc<tokio::sync::Mutex<Option<Arc<tokio::sync::Semaphore>>>>,
    pub append_waits: Arc<std::sync::atomic::AtomicUsize>,
    heal_on_open: bool,
}

impl FakeOpener {
    pub fn new(store: Store) -> Self {
        Self::with_events(store, Arc::new(Mutex::new(HashMap::new())))
    }

    pub fn with_healing(store: Store) -> Self {
        let mut opener = Self::new(store);
        opener.heal_on_open = true;
        opener
    }

    pub fn with_open_gate(store: Store, gate: Arc<tokio::sync::Semaphore>) -> Self {
        let mut opener = Self::new(store);
        opener.append_gate = Arc::new(tokio::sync::Mutex::new(Some(gate)));
        opener
    }

    pub fn with_events(
        store: Store,
        events: Arc<Mutex<HashMap<String, Vec<LoggedEvent>>>>,
    ) -> Self {
        Self {
            store,
            next_id: Mutex::new(1),
            next_seq: Mutex::new(1),
            events,
            workers: Mutex::new(HashMap::new()),
            worker_order: Mutex::new(Vec::new()),
            open_hub_max_turn_secs: Mutex::new(Vec::new()),
            created_cwds: Mutex::new(Vec::new()),
            session_cwds: Mutex::new(HashMap::new()),
            heal_count: Mutex::new(HashMap::new()),
            append_gate: Arc::new(tokio::sync::Mutex::new(None)),
            append_waits: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            heal_on_open: false,
        }
    }

    pub fn seed_events(&self, session_id: &str, logged: Vec<LoggedEvent>) {
        self.events
            .lock()
            .unwrap()
            .insert(session_id.to_string(), logged);
    }

    pub fn push_event(&self, session_id: &str, ts_ms: u64, event: SessionEvent) {
        let mut seq_guard = self.next_seq.lock().unwrap();
        let seq = Seq(*seq_guard);
        *seq_guard += 1;
        drop(seq_guard);
        self.events
            .lock()
            .unwrap()
            .entry(session_id.to_string())
            .or_default()
            .push(LoggedEvent { ts_ms, seq, event });
    }

    pub fn events_for(&self, session_id: &str) -> Vec<LoggedEvent> {
        self.events
            .lock()
            .unwrap()
            .get(session_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn pop_worker(&self, session_id: &str) -> Option<FakeWorkerHandle> {
        self.workers
            .lock()
            .unwrap()
            .get_mut(session_id)
            .and_then(|list| {
                if list.is_empty() {
                    None
                } else {
                    Some(list.remove(0))
                }
            })
    }

    pub fn take_last_worker(&self) -> Option<FakeWorkerHandle> {
        let session_id = self.worker_order.lock().unwrap().pop()?;
        self.workers
            .lock()
            .unwrap()
            .get_mut(&session_id)
            .and_then(|list| list.pop())
    }

    pub fn heal_dangling(&self, session_id: &str) {
        let mut map = self.events.lock().unwrap();
        let Some(list) = map.get_mut(session_id) else {
            return;
        };
        let mut resolved = HashSet::new();
        for item in list.iter() {
            if let SessionEvent::ToolResult { call_id, .. } = &item.event {
                resolved.insert(call_id.to_string());
            }
        }
        let missing: Vec<CallId> = list
            .iter()
            .filter_map(|item| match &item.event {
                SessionEvent::ToolCall { call_id, .. } if !resolved.contains(call_id.as_str()) => {
                    Some(call_id.clone())
                }
                _ => None,
            })
            .collect();
        if !missing.is_empty() {
            let mut count = self.heal_count.lock().unwrap();
            *count.entry(session_id.to_string()).or_insert(0) += 1;
            let mut seq_guard = self.next_seq.lock().unwrap();
            for call_id in missing {
                let seq = Seq(*seq_guard);
                *seq_guard += 1;
                list.push(LoggedEvent {
                    ts_ms: 999,
                    seq,
                    event: SessionEvent::ToolResult {
                        call_id,
                        output: ToolObservation::error("interrupted"),
                    },
                });
            }
        }
    }

    fn spawn_opened_for(&self, session_id: SessionId) -> OpenedSession {
        let events = self.events_for(session_id.as_str());
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        self.worker_order
            .lock()
            .unwrap()
            .push(session_id.to_string());
        self.workers
            .lock()
            .unwrap()
            .entry(session_id.to_string())
            .or_default()
            .push(FakeWorkerHandle {
                session_id: session_id.clone(),
                cmd_rx: Arc::new(tokio::sync::Mutex::new(cmd_rx)),
                event_tx: Some(event_tx),
            });
        OpenedSession {
            session_id,
            title: None,
            backend: Backend::Native,
            provider: "openai".to_string(),
            model: "gpt-4o".to_string(),
            approval_mode: ApprovalMode::Ask,
            transient: false,
            effort: None,
            temperature: None,
            cwd: PathBuf::from("."),
            events,
            cmd_tx,
            event_rx,
        }
    }
}

#[async_trait]
impl SessionOpener for FakeOpener {
    async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
        Ok(Vec::new())
    }

    async fn open_session(&self, id: &SessionId) -> anyhow::Result<OpenedSession> {
        if self.heal_on_open {
            self.heal_dangling(id.as_str());
        }
        Ok(self.spawn_opened_for(id.clone()))
    }

    async fn create_session(&self) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("create_session_at expected")
    }

    async fn create_session_at(&self, cwd: &Path) -> anyhow::Result<OpenedSession> {
        let mut guard = self.next_id.lock().unwrap();
        let seq = *guard;
        *guard += 1;
        drop(guard);
        let session_id = SessionId::from_raw(format!("hub-ses-{seq}"));
        let cwd_str = cwd.to_string_lossy().to_string();
        self.session_cwds
            .lock()
            .unwrap()
            .insert(session_id.to_string(), cwd_str.clone());
        self.store.immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, 1, 1)",
                rusqlite::params![session_id.as_str(), cwd_str, cwd_str],
            )?;
            Ok(())
        })?;
        Ok(self.spawn_opened_for(session_id))
    }

    async fn open_hub_session(
        &self,
        id: &SessionId,
        _agent_id: &str,
        max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        self.open_hub_max_turn_secs
            .lock()
            .unwrap()
            .push(max_turn_secs);
        self.open_session(id).await
    }

    async fn create_hub_session(
        &self,
        cwd: &Path,
        agent_id: &str,
        max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        self.open_hub_max_turn_secs
            .lock()
            .unwrap()
            .push(max_turn_secs);
        self.created_cwds
            .lock()
            .unwrap()
            .push((agent_id.to_string(), cwd.to_path_buf()));
        self.create_session_at(cwd).await
    }

    async fn read_session_events(&self, id: &SessionId) -> anyhow::Result<Vec<LoggedEvent>> {
        Ok(self.events_for(id.as_str()))
    }

    async fn append_session_event(
        &self,
        id: &SessionId,
        event: SessionEvent,
    ) -> anyhow::Result<()> {
        if self.heal_on_open {
            self.heal_dangling(id.as_str());
        }
        if let Some(gate) = self.append_gate.lock().await.clone() {
            self.append_waits
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            gate.acquire()
                .await
                .map_err(|_| anyhow::anyhow!("append gate closed"))?
                .forget();
        }
        self.push_event(id.as_str(), 1_000, event);
        Ok(())
    }

    async fn fork_session(&self, id: &SessionId, _turn: &TurnId) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("fork_session not needed for {id}")
    }

    async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
        Ok(false)
    }
}

#[derive(Clone, Debug, Default)]
pub struct MemoryKeychain {
    items: Arc<Mutex<HashMap<(String, String), String>>>,
}

impl KeychainBackend for MemoryKeychain {
    fn is_available(&self) -> bool {
        true
    }

    fn get_secret(&self, service: &str, account: &str) -> anyhow::Result<Option<String>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .get(&(service.to_string(), account.to_string()))
            .cloned())
    }

    fn set_secret(&self, service: &str, account: &str, secret: &str) -> anyhow::Result<()> {
        self.items.lock().unwrap().insert(
            (service.to_string(), account.to_string()),
            secret.to_string(),
        );
        Ok(())
    }

    fn delete_secret(&self, service: &str, account: &str) -> anyhow::Result<()> {
        self.items
            .lock()
            .unwrap()
            .remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}

pub fn memory_vault(store: Store) -> Arc<VaultSecretStore> {
    Arc::new(VaultSecretStore::with_keychain(
        store,
        Box::new(MemoryKeychain::default()),
    ))
}

pub fn default_runtime() -> HubRuntimeConfig {
    HubRuntimeConfig {
        scheduler_enabled: false,
        max_concurrent_runs: 4,
        ..Default::default()
    }
}

pub fn engine_cfg(dir: &Path, runtime: HubRuntimeConfig) -> HubEngineConfig {
    HubEngineConfig {
        data_dir: Some(dir.to_path_buf()),
        config_dir: None,
        runtime,
    }
}

pub fn start_engine(
    dir: &Path,
    runtime: HubRuntimeConfig,
    store: Store,
    opener: Arc<FakeOpener>,
) -> HubEngine {
    start_engine_with_secrets(
        dir,
        runtime,
        store,
        opener,
        Arc::new(MemorySecretStore::new()),
    )
}

pub fn start_engine_with_secrets(
    dir: &Path,
    runtime: HubRuntimeConfig,
    store: Store,
    opener: Arc<FakeOpener>,
    secrets: Arc<dyn SecretStore>,
) -> HubEngine {
    HubEngine::new(
        engine_cfg(dir, runtime),
        store,
        opener,
        SessionRegistry::new(),
        secrets,
    )
    .unwrap()
}

pub fn register_ws(engine: &HubEngine, ws: &Path, orch_name: &str) -> WorkspaceOverviewDto {
    engine
        .runner()
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: Some(orch_name.into()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap()
}

pub fn worker_req(ws: &Path, name: &str) -> CreateAgentRequest {
    CreateAgentRequest {
        name: name.into(),
        workspace: ws.to_string_lossy().to_string(),
        role: HubAgentRole::Worker,
        agent_definition: None,
        instructions: None,
        provider: None,
        model: None,
        approval_mode: "ask".into(),
        tool_profile: HubToolProfile::Full,
        allowed_tools: None,
        permissions_yaml: None,
        capabilities: None,
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Never,
        run_deadline_secs: 300,
        max_cost_usd: None,
        cost_window: None,
        max_concurrency: None,
        effort: None,
        temperature: None,
    }
}

pub fn create_worker_with(engine: &HubEngine, req: CreateAgentRequest) -> HubAgent {
    engine.runner().create_agent(req).unwrap()
}

pub async fn trigger_manual_run(engine: &HubEngine, agent_id: &str, prompt: &str) -> HubRun {
    engine
        .runner()
        .run_manual(agent_id, prompt.into())
        .await
        .unwrap()
}

pub async fn wait_for_worker(opener: &FakeOpener, session_id: &str) -> FakeWorkerHandle {
    for _ in 0..320 {
        if let Some(w) = opener.pop_worker(session_id) {
            return w;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("worker for {session_id} was not opened");
}

pub async fn wait_for_run_state(engine: &HubEngine, run_id: &str, expected: HubRunState) -> HubRun {
    for _ in 0..320 {
        let runs = engine
            .runner()
            .store()
            .hub()
            .list_runs(None, None, 200)
            .unwrap();
        if let Some(run) = runs.into_iter().find(|r| r.id == run_id)
            && run.state == expected
        {
            return run;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("run {run_id} did not reach {expected:?}");
}

pub async fn next_cmd(handle: &FakeWorkerHandle) -> AgentCommand {
    let mut rx = handle.cmd_rx.lock().await;
    tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("timed out waiting for AgentCommand")
        .expect("cmd channel closed")
}

pub fn tool_json<T: serde::de::DeserializeOwned>(out: ToolOutput) -> T {
    match out {
        ToolOutput::Text(text) => serde_json::from_str(&text).unwrap(),
        other => panic!("expected ToolOutput::Text, got {other:?}"),
    }
}

pub fn init_git_repo(dir: &Path) {
    let run = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    };
    run(&["init"]);
    std::fs::write(dir.join("README.md"), "seed repo\n").unwrap();
    run(&["add", "README.md"]);
    run(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.com",
        "commit",
        "-m",
        "init",
    ]);
}
