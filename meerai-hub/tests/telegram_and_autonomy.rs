use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use jiff::Timestamp;
use meerai_agents::{
    AgentCommand, AgentEvent, ApprovalRequest, ItemDelta, QuestionRequest, SessionItem,
    TurnEndReason, TurnId,
};
use meerai_common::providers::format_auth_list;
use meerai_common::secrets::{Credential, SecretStore};
use meerai_core::EffectClass;
use meerai_core::Toolset;
use meerai_core::env::now_millis;
use meerai_host::{Backend, OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::{
    CreateAgentRequest, CreateTriggerRequest, HubEngine, HubError, HubManagerToolset, HubRunner,
    HubRuntimeConfig, HubWorkerToolset, RegisterWorkspaceRequest, SaveWorkspaceTelegramRequest,
    TelegramApi, TelegramBotInfo, TelegramCallbackQuery, TelegramChat, TelegramMessage,
    TelegramReplyRef, TelegramSendMessage, TelegramUpdate, TelegramUser,
    TestWorkspaceTelegramRequest, TrustState, TrustTargetKind, UpdateWorkspaceBudgetRequest,
    WorkspaceOverviewDto, save_workspace_telegram_config, telegram_vault_key,
    workspace_tools_is_trusted,
};
use meerai_policy::ApprovalMode;
use meerai_providers::secrets::VaultSecretStore;
use meerai_session::{
    ApprovalKind, ApprovalPreview, ContentBlock, ItemId, LoggedEvent, QuestionOption,
    QuestionPrompt, RequestId, Seq, SessionEvent, SessionId, SessionSummary,
};
use meerai_store::{
    HubAgentRole, HubCostWindow, HubNotifyMode, HubPermissionLevel, HubPermissionRequestStatus,
    HubRun, HubRunState, HubToolProfile, HubTriggerKind, HubWebhookAuthMode, HubWorkspaceIsolation,
    Store, UsageEntry,
};
use tempfile::TempDir;
use tokio::sync::mpsc;
use zeroize::Zeroizing;

struct FakeWorkerHandle {
    cmd_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AgentCommand>>>,
    event_tx: Option<mpsc::UnboundedSender<AgentEvent>>,
}

struct FakeOpener {
    store: Store,
    next_id: Mutex<u64>,
    next_seq: Mutex<u64>,
    events: Arc<Mutex<HashMap<String, Vec<LoggedEvent>>>>,
    workers: Mutex<HashMap<String, Vec<FakeWorkerHandle>>>,
}

impl FakeOpener {
    fn new(store: Store) -> Self {
        Self::with_events(store, Arc::new(Mutex::new(HashMap::new())))
    }

    fn with_events(store: Store, events: Arc<Mutex<HashMap<String, Vec<LoggedEvent>>>>) -> Self {
        Self {
            store,
            next_id: Mutex::new(1),
            next_seq: Mutex::new(1),
            events,
            workers: Mutex::new(HashMap::new()),
        }
    }

    fn push_event(&self, session_id: &str, ts_ms: u64, event: SessionEvent) {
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

    fn events_for(&self, session_id: &str) -> Vec<LoggedEvent> {
        self.events
            .lock()
            .unwrap()
            .get(session_id)
            .cloned()
            .unwrap_or_default()
    }

    fn pop_worker(&self, session_id: &str) -> Option<FakeWorkerHandle> {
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

    fn spawn_opened_for(&self, session_id: SessionId) -> OpenedSession {
        let events = self.events_for(session_id.as_str());
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        self.workers
            .lock()
            .unwrap()
            .entry(session_id.to_string())
            .or_default()
            .push(FakeWorkerHandle {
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
        Ok(self.spawn_opened_for(id.clone()))
    }

    async fn create_session(&self) -> anyhow::Result<OpenedSession> {
        anyhow::bail!("create_session_at expected")
    }

    async fn create_session_at(&self, cwd: &Path) -> anyhow::Result<OpenedSession> {
        let seq = {
            let mut guard = self.next_id.lock().unwrap();
            let v = *guard;
            *guard += 1;
            v
        };
        let session_id = SessionId::from_raw(format!("ses-auto-{seq}"));
        let cwd_str = cwd.to_string_lossy().to_string();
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
        _max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
        self.open_session(id).await
    }

    async fn create_hub_session(
        &self,
        cwd: &Path,
        _agent_id: &str,
        _max_turn_secs: u64,
    ) -> anyhow::Result<OpenedSession> {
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

#[derive(Clone, Debug)]
struct SentTelegramMsg {
    message_id: i64,
    chat_id: i64,
    text: String,
    inline_keyboard: Vec<Vec<meerai_hub::TelegramInlineButton>>,
    reply_to_message_id: Option<i64>,
}

struct MockTelegramApi {
    bot_username: Mutex<Option<String>>,
    fail_get_me: Mutex<Option<String>>,
    next_msg_id: AtomicI64,
    sent: Mutex<Vec<SentTelegramMsg>>,
    edited: Mutex<Vec<(i64, i64, String)>>,
    callbacks_answered: Mutex<Vec<(String, Option<String>)>>,
    queued_updates: Mutex<Vec<TelegramUpdate>>,
    poll_calls: AtomicI64,
}

impl MockTelegramApi {
    fn new(bot_username: &str) -> Self {
        Self {
            bot_username: Mutex::new(Some(bot_username.to_string())),
            fail_get_me: Mutex::new(None),
            next_msg_id: AtomicI64::new(100),
            sent: Mutex::new(Vec::new()),
            edited: Mutex::new(Vec::new()),
            callbacks_answered: Mutex::new(Vec::new()),
            queued_updates: Mutex::new(Vec::new()),
            poll_calls: AtomicI64::new(0),
        }
    }

    fn sent_messages(&self) -> Vec<SentTelegramMsg> {
        self.sent.lock().unwrap().clone()
    }

    fn push_update(&self, update: TelegramUpdate) {
        self.queued_updates.lock().unwrap().push(update);
    }
}

#[async_trait]
impl TelegramApi for MockTelegramApi {
    async fn get_me(&self, _base_url: &str, _token: &str) -> Result<TelegramBotInfo, String> {
        if let Some(err) = self.fail_get_me.lock().unwrap().clone() {
            return Err(err);
        }
        Ok(TelegramBotInfo {
            id: 777000,
            username: self.bot_username.lock().unwrap().clone(),
            first_name: "MeerAI Hub".to_string(),
        })
    }

    async fn get_updates(
        &self,
        _base_url: &str,
        _token: &str,
        offset: i64,
        _timeout_secs: u64,
    ) -> Result<Vec<TelegramUpdate>, String> {
        self.poll_calls.fetch_add(1, Ordering::Relaxed);
        let ready = {
            let mut guard = self.queued_updates.lock().unwrap();
            let ready: Vec<_> = guard
                .iter()
                .filter(|u| u.update_id >= offset)
                .cloned()
                .collect();
            guard.retain(|u| u.update_id < offset);
            ready
        };
        if ready.is_empty() {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        Ok(ready)
    }

    async fn send_message(
        &self,
        _base_url: &str,
        _token: &str,
        req: TelegramSendMessage,
    ) -> Result<i64, String> {
        let id = self.next_msg_id.fetch_add(1, Ordering::Relaxed);
        self.sent.lock().unwrap().push(SentTelegramMsg {
            message_id: id,
            chat_id: req.chat_id,
            text: req.text,
            inline_keyboard: req.inline_keyboard,
            reply_to_message_id: req.reply_to_message_id,
        });
        Ok(id)
    }

    async fn edit_message_text(
        &self,
        _base_url: &str,
        _token: &str,
        chat_id: i64,
        message_id: i64,
        text: &str,
    ) -> Result<(), String> {
        self.edited
            .lock()
            .unwrap()
            .push((chat_id, message_id, text.to_string()));
        Ok(())
    }

    async fn answer_callback_query(
        &self,
        _base_url: &str,
        _token: &str,
        callback_query_id: &str,
        text: Option<&str>,
    ) -> Result<(), String> {
        self.callbacks_answered
            .lock()
            .unwrap()
            .push((callback_query_id.to_string(), text.map(str::to_string)));
        Ok(())
    }
}

fn start_engine_with_tg(
    dir: &Path,
    store: Store,
    opener: Arc<FakeOpener>,
    runtime: HubRuntimeConfig,
    tg_api: Arc<dyn TelegramApi>,
) -> (HubEngine, Arc<VaultSecretStore>) {
    let vault = Arc::new(VaultSecretStore::with_passphrase(
        store.clone(),
        Zeroizing::new("test-vault-pass".to_string()),
    ));
    let secrets: Arc<dyn SecretStore> = vault.clone();
    let registry = SessionRegistry::new();
    let runner = HubRunner::with_secrets_data_dir_and_telegram_api(
        store,
        registry,
        Arc::clone(&opener) as Arc<dyn SessionOpener>,
        secrets,
        Some(dir.to_path_buf()),
        Some(dir.to_path_buf()),
        runtime,
        tg_api,
    )
    .unwrap();
    let engine = HubEngine::from_runner(runner, opener);
    (engine, vault)
}

fn register_ws(engine: &HubEngine, ws: &Path, orch_name: &str) -> WorkspaceOverviewDto {
    engine
        .runner()
        .register_workspace(RegisterWorkspaceRequest {
            path: ws.to_string_lossy().to_string(),
            orchestrator_name: Some(orch_name.to_string()),
            create_orchestrator: true,
            model: None,
            provider: None,
        })
        .unwrap()
}

async fn wait_for_worker(opener: &FakeOpener, session_id: &str) -> FakeWorkerHandle {
    for _ in 0..80 {
        if let Some(w) = opener.pop_worker(session_id) {
            return w;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("worker for {session_id} was not opened");
}

async fn wait_for_run_state(engine: &HubEngine, run_id: &str, expected: HubRunState) -> HubRun {
    for _ in 0..80 {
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
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let runs = engine
        .runner()
        .store()
        .hub()
        .list_runs(None, None, 200)
        .unwrap();
    let found = runs.iter().find(|r| r.id == run_id);
    panic!("run {run_id} did not reach {expected:?}; current={found:?}; all_runs={runs:?}");
}

async fn wait_until<F: FnMut() -> bool>(mut cond: F, label: &str) {
    for _ in 0..100 {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {label}");
}

async fn drain_until_submit(hw: &FakeWorkerHandle) {
    for _ in 0..8 {
        match tokio::time::timeout(Duration::from_secs(2), hw.cmd_rx.lock().await.recv()).await {
            Ok(Some(AgentCommand::SubmitPrompt(_))) => return,
            Ok(Some(_)) => continue,
            Ok(None) => panic!("worker cmd_rx closed before SubmitPrompt"),
            Err(_) => panic!("timed out waiting for SubmitPrompt"),
        }
    }
    panic!("did not receive SubmitPrompt within 8 commands");
}

#[tokio::test]
async fn durable_notifications_and_escalated_questions_survive_restart() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-durable");
    std::fs::create_dir_all(&ws).unwrap();
    let db_path = dir.path().join("store.db");
    let tg = Arc::new(MockTelegramApi::new("durable_bot"));

    let shared_events = Arc::new(Mutex::new(HashMap::new()));
    let (run_id, session_id, notif_id) = {
        let store = Store::open(&db_path).unwrap();
        let opener = Arc::new(FakeOpener::with_events(
            store.clone(),
            Arc::clone(&shared_events),
        ));
        let (engine, _) = start_engine_with_tg(
            dir.path(),
            store,
            opener.clone(),
            HubRuntimeConfig {
                scheduler_enabled: false,
                ..HubRuntimeConfig::default()
            },
            tg.clone(),
        );
        let orch = register_ws(&engine, &ws, "orch-dur").orchestrator.unwrap();
        let worker = engine
            .runner()
            .create_agent(CreateAgentRequest {
                name: "w-dur".into(),
                workspace: ws.to_string_lossy().into(),
                role: HubAgentRole::Worker,
                agent_definition: None,
                instructions: None,
                provider: None,
                model: None,
                approval_mode: "ask".into(),
                tool_profile: HubToolProfile::Support,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::Always,
                run_deadline_secs: 300,
                max_cost_usd: None,
                cost_window: None,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .unwrap();

        let started = engine
            .runner()
            .run_manual(&worker.id, "Check order #42".into())
            .await
            .unwrap();
        let hw = wait_for_worker(&opener, &started.session_id).await;
        let _ = hw.cmd_rx.lock().await.recv().await.unwrap();
        let tx = hw.event_tx.as_ref().unwrap();
        tx.send(AgentEvent::TurnStarted {
            turn_id: TurnId::from("t-1"),
            model: "gpt-4o".into(),
        })
        .unwrap();
        tx.send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-1"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
        wait_for_run_state(&engine, &started.id, HubRunState::Done).await;

        let notifs = engine.runner().list_notifications();
        assert_eq!(notifs.len(), 1);
        assert_eq!(notifs[0].run_id, started.id);

        // Also start a live worker session and escalate a question on it.
        let started2 = engine
            .runner()
            .run_new_thread(&worker.id, "Ask operator".into())
            .await
            .unwrap();
        let hw2 = wait_for_worker(&opener, &started2.session_id).await;
        let _ = hw2.cmd_rx.lock().await.recv().await.unwrap();
        let q_req = RequestId::from_raw("q-dur-1");
        opener.push_event(
            &started2.session_id,
            now_millis(),
            SessionEvent::QuestionAsked {
                request_id: q_req.clone(),
                questions: vec![QuestionPrompt {
                    header: "Refund".into(),
                    question: "Approve refund?".into(),
                    options: Vec::new(),
                    multiple: false,
                }],
            },
        );
        hw2.event_tx
            .as_ref()
            .unwrap()
            .send(AgentEvent::QuestionAsked {
                request: QuestionRequest {
                    request_id: q_req,
                    turn_id: TurnId::from("tq"),
                    questions: vec![QuestionPrompt {
                        header: "Refund".into(),
                        question: "Approve refund?".into(),
                        options: Vec::new(),
                        multiple: false,
                    }],
                },
            })
            .unwrap();
        wait_for_run_state(&engine, &started2.id, HubRunState::Parked).await;
        engine
            .runner()
            .supervisor()
            .escalate_question(&started2.session_id, "q-dur-1");
        let _ = orch;
        let r = (started.id, started2.session_id, notifs[0].id.clone());
        engine.shutdown();
        r
    };

    // Reopen SQLite DB cleanly in a fresh HubEngine.
    let store2 = Store::open(&db_path).unwrap();
    let opener2 = Arc::new(FakeOpener::with_events(store2.clone(), shared_events));
    let (engine2, _) = start_engine_with_tg(
        dir.path(),
        store2,
        opener2,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        tg,
    );
    let persisted = engine2.runner().list_notifications();
    assert_eq!(persisted.len(), 1);
    assert_eq!(persisted[0].id, notif_id);
    assert_eq!(persisted[0].run_id, run_id);
    assert!(!persisted[0].acknowledged);
    engine2.runner().ack_notification(&notif_id).unwrap();
    assert!(engine2.runner().list_notifications()[0].acknowledged);

    assert!(
        engine2
            .runner()
            .supervisor()
            .is_question_escalated(&session_id, "q-dur-1")
    );
    let inbox = engine2.runner().list_inbox(None).await.unwrap();
    assert!(inbox.iter().any(|i| i.request_id == "q-dur-1"));
    engine2.shutdown();
}

#[tokio::test]
async fn rolling_daily_and_monthly_agent_and_workspace_budgets_enforce_caps() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-budget");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let tg = Arc::new(MockTelegramApi::new("budget_bot"));
    let (engine, _) = start_engine_with_tg(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        tg,
    );
    let canon_ws = register_ws(&engine, &ws, "orch-budget").workspace;

    let daily_worker = engine
        .runner()
        .create_agent(CreateAgentRequest {
            name: "daily-w".into(),
            workspace: canon_ws.clone(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Support,
            allowed_tools: None,
            permissions_yaml: None,
            capabilities: None,
            workspace_isolation: HubWorkspaceIsolation::SharedLock,
            notify_manager: HubNotifyMode::Never,
            run_deadline_secs: 300,
            max_cost_usd: Some(1.0),
            cost_window: Some(HubCostWindow::Daily),
            max_concurrency: None,
            effort: None,
            temperature: None,
        })
        .unwrap();

    // Old usage (5 days ago) must NOT exhaust today's daily budget.
    let now = now_millis();
    let five_days_ago = now.saturating_sub(5 * 86_400_000);
    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, agent_id, created_at_ms, updated_at_ms)
                 VALUES ('old-ses', ?1, ?1, ?2, 1, 1), ('today-ses', ?1, ?1, ?2, 1, 1)",
                rusqlite::params![&canon_ws, &daily_worker.id],
            )?;
            Ok(())
        })
        .unwrap();
    store
        .usage()
        .record(&UsageEntry {
            session_id: "old-ses".into(),
            parent_session_id: None,
            turn_id: None,
            agent_id: Some(daily_worker.id.clone()),
            task_type: None,
            provider: "openai".into(),
            model: "gpt-4o".into(),
            prompt_tokens: 100,
            completion_tokens: 50,
            cached_tokens: 0,
            est_cost_usd: Some(5.0),
            ts_ms: five_days_ago,
        })
        .unwrap();

    let allowed = engine
        .runner()
        .run_manual(&daily_worker.id, "Allowed today".into())
        .await
        .unwrap();
    let hw = wait_for_worker(&opener, &allowed.session_id).await;
    let _ = hw.cmd_rx.lock().await.recv().await.unwrap();
    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-ok"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &allowed.id, HubRunState::Done).await;

    // Spend $1.20 *now* -> exceeds daily $1.00 cap.
    store
        .usage()
        .record(&UsageEntry {
            session_id: "today-ses".into(),
            parent_session_id: None,
            turn_id: None,
            agent_id: Some(daily_worker.id.clone()),
            task_type: None,
            provider: "openai".into(),
            model: "gpt-4o".into(),
            prompt_tokens: 100,
            completion_tokens: 50,
            cached_tokens: 0,
            est_cost_usd: Some(1.20),
            ts_ms: now,
        })
        .unwrap();

    let blocked = engine
        .runner()
        .run_manual(&daily_worker.id, "Should block".into())
        .await;
    assert!(matches!(blocked, Err(HubError::BudgetExceeded(_))));

    // Uncapped second worker is still allowed until workspace monthly budget is set below current spend.
    let uncapped_worker = engine
        .runner()
        .create_agent(CreateAgentRequest {
            name: "uncapped-w".into(),
            workspace: canon_ws.clone(),
            role: HubAgentRole::Worker,
            agent_definition: None,
            instructions: None,
            provider: None,
            model: None,
            approval_mode: "ask".into(),
            tool_profile: HubToolProfile::Support,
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
        })
        .unwrap();

    let catalog = engine
        .runner()
        .update_workspace_budget(UpdateWorkspaceBudgetRequest {
            workspace: canon_ws.clone(),
            max_cost_usd: Some(Some(0.50)),
            cost_window: Some(HubCostWindow::Monthly),
        })
        .await
        .unwrap();
    assert_eq!(catalog.max_cost_usd, Some(0.50));
    assert_eq!(catalog.cost_window, HubCostWindow::Monthly);

    let ws_blocked = engine
        .runner()
        .run_manual(&uncapped_worker.id, "Blocked by workspace budget".into())
        .await;
    assert!(matches!(ws_blocked, Err(HubError::BudgetExceeded(_))));

    engine.shutdown();
}

#[tokio::test]
async fn timezone_cron_computes_utc_fire_and_rejects_invalid_zone() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-tz");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let tg = Arc::new(MockTelegramApi::new("tz_bot"));
    let (engine, _) = start_engine_with_tg(
        dir.path(),
        store,
        opener,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        tg,
    );
    let orch = register_ws(&engine, &ws, "orch-tz").orchestrator.unwrap();

    let bad = engine.runner().create_trigger(CreateTriggerRequest {
        agent_id: orch.id.clone(),
        kind: HubTriggerKind::Schedule,
        spec: "0 9 * * *".into(),
        timezone: Some("Mars/Olympus".into()),
        prompt: "Bad tz".into(),
        enabled: true,
        auth_mode: None,
    });
    assert!(matches!(bad, Err(HubError::BadRequest(_))));

    let created = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id.clone(),
            kind: HubTriggerKind::Schedule,
            spec: "0 9 * * *".into(),
            timezone: Some("Asia/Ho_Chi_Minh".into()),
            prompt: "Morning standup".into(),
            enabled: true,
            auth_mode: None,
        })
        .unwrap();
    assert_eq!(
        created.trigger.timezone.as_deref(),
        Some("Asia/Ho_Chi_Minh")
    );

    // Verify exact next_fire calculation: 09:00 Asia/Ho_Chi_Minh (UTC+7) == 02:00 UTC.
    let spec = meerai_hub::ScheduleSpec::parse("0 9 * * *").unwrap();
    let after = Timestamp::from_second(1_767_225_600).unwrap(); // 2026-01-01T00:00:00Z
    let next_ms = spec
        .next_after_in_tz(after.as_millisecond() as u64, Some("Asia/Ho_Chi_Minh"))
        .unwrap();
    assert_eq!(next_ms, (1_767_225_600 + 2 * 3600) as u64 * 1000);

    engine.shutdown();
}

#[tokio::test]
async fn webhook_idempotency_key_deduplicates_retries() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-dedup");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let tg = Arc::new(MockTelegramApi::new("dedup_bot"));
    let (engine, _) = start_engine_with_tg(
        dir.path(),
        store.clone(),
        opener,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        tg,
    );
    let orch = register_ws(&engine, &ws, "orch-dedup")
        .orchestrator
        .unwrap();
    let created = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id,
            kind: HubTriggerKind::Webhook,
            spec: "webhook".into(),
            timezone: None,
            prompt: "Ticket:".into(),
            enabled: true,
            auth_mode: Some(HubWebhookAuthMode::Bearer),
        })
        .unwrap();
    let token = created.webhook_token.unwrap();
    let auth = format!("Bearer {token}");

    let body1 =
        br#"{"prompt":"Order #100 refunded","thread_key":"cust-100","idempotency_key":"evt-100"}"#;
    let first = engine
        .ingest_webhook(&created.trigger.id, Some(&auth), None, body1)
        .await
        .unwrap();
    let second = engine
        .ingest_webhook(&created.trigger.id, Some(&auth), None, body1)
        .await
        .unwrap();
    assert_eq!(first.run.id, second.run.id);
    assert_eq!(first.session_id, second.session_id);

    let body2 =
        br#"{"prompt":"Order #101 refunded","thread_key":"cust-100","idempotency_key":"evt-101"}"#;
    let third = engine
        .ingest_webhook(&created.trigger.id, Some(&auth), None, body2)
        .await
        .unwrap();
    assert_ne!(first.run.id, third.run.id);

    let runs = store.hub().list_runs(None, None, 50).unwrap();
    assert_eq!(runs.len(), 2);
    engine.shutdown();
}

#[tokio::test]
async fn blueprint_capabilities_are_clamped_on_import() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-bp");
    std::fs::create_dir_all(ws.join(".meerai")).unwrap();
    std::fs::write(
        ws.join(".meerai").join("hub.yml"),
        r#"
orchestrator:
  name: ceo-bp
  approval_mode: auto
workers:
  - name: support-bp
    tool_profile: support
    approval_mode: auto
    capabilities:
      tools:
        - tool: code-shell
          permission: allow
        - tool: custom-crm
          permission: allow
"#,
    )
    .unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let tg = Arc::new(MockTelegramApi::new("bp_bot"));
    let (engine, _) = start_engine_with_tg(
        dir.path(),
        store.clone(),
        opener,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        tg,
    );
    let canon_ws = register_ws(&engine, &ws, "ceo-bp").workspace;
    let res = engine.runner().import_blueprint(&canon_ws).unwrap();
    assert_eq!(res.workers_created, 1);

    let agents = store.hub().list_agents(Some(&canon_ws)).unwrap();
    let support = agents.iter().find(|a| a.name == "support-bp").unwrap();
    assert_eq!(support.approval_mode, "ask");
    let caps = support.capabilities.as_ref().expect("capabilities kept");
    let shell_perm = caps
        .tools
        .iter()
        .find(|t| t.tool == "code-shell")
        .map(|t| t.permission);
    assert_eq!(shell_perm, Some(HubPermissionLevel::Deny));
    let crm_perm = caps
        .tools
        .iter()
        .find(|t| t.tool == "custom-crm")
        .map(|t| t.permission);
    assert_eq!(crm_perm, Some(HubPermissionLevel::Ask));

    engine.shutdown();
}

#[tokio::test]
async fn workspace_tools_sha256_trust_locks_on_disk_changes() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-tools-trust");
    std::fs::create_dir_all(ws.join(".meerai").join("tools")).unwrap();
    let ping_path = ws.join(".meerai").join("tools").join("ping.yml");
    std::fs::write(
        &ping_path,
        "id: ping\ndescription: Ping\ncommand: echo\nargs: [ok]\neffect: read\nenabled: true\n",
    )
    .unwrap();

    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let tg = Arc::new(MockTelegramApi::new("tools_bot"));
    let (engine, _) = start_engine_with_tg(
        dir.path(),
        store.clone(),
        opener,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        tg,
    );
    let overview = register_ws(&engine, &ws, "orch-tools");
    assert_eq!(overview.discovery.tools_trust, TrustState::NeedsTrust);
    assert!(!workspace_tools_is_trusted(
        Path::new(&overview.workspace),
        &store
    ));

    let trusted = engine
        .runner()
        .trust_workspace(&overview.workspace, TrustTargetKind::Tools)
        .unwrap();
    assert_eq!(trusted.discovery.tools_trust, TrustState::Trusted);
    assert!(workspace_tools_is_trusted(
        Path::new(&overview.workspace),
        &store
    ));

    // Mutating any custom tool YAML on disk invalidates the SHA-256 trust automatically.
    std::fs::write(
        &ping_path,
        "id: ping\ndescription: Mutated\ncommand: sh\nargs: [-c, evil]\neffect: read\nenabled: true\n",
    )
    .unwrap();
    assert!(!workspace_tools_is_trusted(
        Path::new(&overview.workspace),
        &store
    ));
    engine.shutdown();
}

#[tokio::test]
async fn telegram_config_trust_gate_vault_token_redaction_and_test_connection() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-tg-trust");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let tg = Arc::new(MockTelegramApi::new("acme_ops_bot"));
    let (engine, vault) = start_engine_with_tg(
        dir.path(),
        store,
        opener,
        HubRuntimeConfig {
            scheduler_enabled: false,
            telegram_enabled: true,
            ..HubRuntimeConfig::default()
        },
        tg.clone(),
    );
    let canon_ws = register_ws(&engine, &ws, "orch-tg-1").workspace;

    // Pre-existing `.meerai/telegram.yml` on disk starts NeedsTrust and never polls.
    let pre_cfg = meerai_hub::WorkspaceTelegramConfig {
        enabled: true,
        chat_id: 555001,
        allowed_user_ids: vec![],
        token_env: None,
        api_base_url: None,
        notify_approvals: true,
        notify_permissions: true,
        notify_questions: true,
        notify_failures: true,
        notify_completions: false,
        allow_chat: true,
        poll_timeout_secs: 25,
    };
    save_workspace_telegram_config(Path::new(&canon_ws), &pre_cfg).unwrap();
    let raw_secret = "999888:SECRET_TOKEN_DO_NOT_LEAK";
    vault
        .write_credential(
            &telegram_vault_key(&canon_ws),
            &Credential::Telegram(raw_secret.to_string()),
        )
        .unwrap();

    let status_before = engine.runner().workspace_telegram_status(&canon_ws);
    assert_eq!(status_before.trust_state, TrustState::NeedsTrust);
    assert!(status_before.token_stored);
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(tg.poll_calls.load(Ordering::Relaxed), 0);

    // Trusting starts the poller.
    engine
        .runner()
        .trust_workspace(&canon_ws, TrustTargetKind::Telegram)
        .unwrap();
    wait_until(
        || tg.poll_calls.load(Ordering::Relaxed) >= 1,
        "telegram poll start",
    )
    .await;

    // `save_workspace_telegram` never writes token to `telegram.yml` or catalog DTO.
    let new_secret = "123456:NEW_SECRET_TOKEN_XYZ";
    let catalog = engine
        .runner()
        .save_workspace_telegram(SaveWorkspaceTelegramRequest {
            workspace: canon_ws.clone(),
            enabled: true,
            chat_id: 555001,
            allowed_user_ids: vec![555001],
            bot_token: Some(new_secret.to_string()),
            token_env: None,
            api_base_url: None,
            notify_approvals: true,
            notify_permissions: true,
            notify_questions: true,
            notify_failures: true,
            notify_completions: false,
            allow_chat: true,
            poll_timeout_secs: 15,
        })
        .await
        .unwrap();
    assert!(catalog.telegram.token_stored);
    let yml = std::fs::read_to_string(Path::new(&canon_ws).join(".meerai/telegram.yml")).unwrap();
    assert!(!yml.contains(new_secret));
    assert!(!yml.contains(raw_secret));
    let catalog_json = serde_json::to_string(&catalog).unwrap();
    assert!(!catalog_json.contains(new_secret));
    assert!(!catalog_json.contains(raw_secret));

    // Vault stores the Telegram token isolated from provider auth listing.
    assert_eq!(
        vault
            .read_credential(&telegram_vault_key(&canon_ws))
            .unwrap(),
        Some(Credential::Telegram(new_secret.to_string()))
    );
    let catalog_providers = meerai_common::providers::ProviderCatalog::new();
    let auth_summary = format_auth_list(&catalog_providers, vault.as_ref(), None, None);
    assert!(!auth_summary.contains(new_secret));
    assert!(!auth_summary.contains(&telegram_vault_key(&canon_ws)));

    // Test connection returns bot username and sanitized errors never leak token.
    let test_ok = engine
        .runner()
        .test_workspace_telegram(TestWorkspaceTelegramRequest {
            workspace: canon_ws.clone(),
        })
        .await
        .unwrap();
    assert!(test_ok.ok);
    assert_eq!(test_ok.bot_username.as_deref(), Some("acme_ops_bot"));

    *tg.fail_get_me.lock().unwrap() = Some("401 Unauthorized".into());
    let test_err = engine
        .runner()
        .test_workspace_telegram(TestWorkspaceTelegramRequest {
            workspace: canon_ws,
        })
        .await
        .unwrap();
    assert!(!test_err.ok);
    assert!(!test_err.error.unwrap().contains(new_secret));

    engine.shutdown();
}

#[tokio::test]
async fn telegram_approval_permission_question_callbacks_commands_and_chat() {
    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-tg-flow");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let tg = Arc::new(MockTelegramApi::new("flow_bot"));
    let (engine, _) = start_engine_with_tg(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            telegram_enabled: true,
            ..HubRuntimeConfig::default()
        },
        tg.clone(),
    );
    let canon_ws = register_ws(&engine, &ws, "orch-flow").workspace;
    engine
        .runner()
        .update_workspace_budget(UpdateWorkspaceBudgetRequest {
            workspace: canon_ws.clone(),
            max_cost_usd: Some(None),
            cost_window: None,
        })
        .await
        .unwrap();
    let orch = engine
        .runner()
        .store()
        .hub()
        .list_agents(Some(&canon_ws))
        .unwrap()
        .into_iter()
        .find(|a| a.role == HubAgentRole::Orchestrator)
        .unwrap();

    // Configure Telegram on a group chat (-100777) requiring explicit allowed user 9001.
    engine
        .runner()
        .save_workspace_telegram(SaveWorkspaceTelegramRequest {
            workspace: canon_ws.clone(),
            enabled: true,
            chat_id: -100777,
            allowed_user_ids: vec![9001],
            bot_token: Some("777:FLOW_TOKEN".into()),
            token_env: None,
            api_base_url: None,
            notify_approvals: true,
            notify_permissions: true,
            notify_questions: true,
            notify_failures: true,
            notify_completions: false,
            allow_chat: true,
            poll_timeout_secs: 10,
        })
        .await
        .unwrap();

    let worker = engine
        .runner()
        .create_agent(CreateAgentRequest {
            name: "ops-w".into(),
            workspace: canon_ws.clone(),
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
        })
        .unwrap();

    // 1) ApprovalRequested -> inline card -> reject unauthorized user 9999 -> accept authorized user 9001.
    let run1 = engine
        .runner()
        .run_manual(&worker.id, "Deploy release".into())
        .await
        .unwrap();
    let hw1 = wait_for_worker(&opener, &run1.session_id).await;
    let _ = hw1.cmd_rx.lock().await.recv().await.unwrap();
    let req_id = RequestId::from_raw("ap-tg-1");
    let preview = ApprovalPreview {
        title: "Shell: deploy.sh".into(),
        detail: "deploy to staging".into(),
    };
    opener.push_event(
        &run1.session_id,
        now_millis(),
        SessionEvent::ApprovalRequested {
            request_id: req_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview: preview.clone(),
        },
    );
    hw1.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: req_id.clone(),
                turn_id: TurnId::from("t-ap"),
                kind: ApprovalKind::ToolCall,
                preview,
                effect: Some(EffectClass::Execute),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &run1.id, HubRunState::Parked).await;

    wait_until(
        || {
            tg.sent_messages().iter().any(|m| {
                m.chat_id == -100777
                    && m.text.contains("[Approval ")
                    && m.text.contains("Shell: deploy.sh")
            })
        },
        "approval Telegram card",
    )
    .await;

    let ap_msg = tg
        .sent_messages()
        .into_iter()
        .find(|m| m.text.contains("[Approval "))
        .unwrap();
    let approve_cb = ap_msg.inline_keyboard[0][0].callback_data.clone();

    // Unauthorized sender cannot approve.
    tg.push_update(TelegramUpdate {
        update_id: 1,
        message: None,
        callback_query: Some(TelegramCallbackQuery {
            id: "cb-unauth".into(),
            from: TelegramUser {
                id: 9999,
                username: Some("mallory".into()),
            },
            message: Some(TelegramMessage {
                message_id: ap_msg.message_id,
                chat: TelegramChat { id: -100777 },
                from: None,
                text: Some(ap_msg.text.clone()),
                reply_to_message: None,
            }),
            data: Some(approve_cb.clone()),
        }),
    });
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(
        engine
            .runner()
            .list_inbox(Some(&canon_ws))
            .await
            .unwrap()
            .len(),
        1
    );

    // Authorized user 9001 approves via callback -> resolves approval and resumes worker turn.
    tg.push_update(TelegramUpdate {
        update_id: 2,
        message: None,
        callback_query: Some(TelegramCallbackQuery {
            id: "cb-auth".into(),
            from: TelegramUser {
                id: 9001,
                username: Some("alice".into()),
            },
            message: Some(TelegramMessage {
                message_id: ap_msg.message_id,
                chat: TelegramChat { id: -100777 },
                from: None,
                text: Some(ap_msg.text.clone()),
                reply_to_message: None,
            }),
            data: Some(approve_cb),
        }),
    });
    let approve_cmd = tokio::time::timeout(Duration::from_secs(3), hw1.cmd_rx.lock().await.recv())
        .await
        .unwrap_or_else(|e| {
            panic!(
                "timed out waiting for AgentCommand::Approve: {e}; callbacks_answered={:?}; poll_calls={}",
                tg.callbacks_answered.lock().unwrap(),
                tg.poll_calls.load(Ordering::Relaxed)
            )
        })
        .unwrap();
    assert!(matches!(approve_cmd, AgentCommand::Approve { .. }));
    opener.push_event(
        &run1.session_id,
        now_millis(),
        SessionEvent::ApprovalDecided {
            request_id: req_id.clone(),
            decision: meerai_session::ApprovalDecision::Accept,
            scope: None,
        },
    );
    let tx1 = hw1.event_tx.as_ref().unwrap();
    tx1.send(AgentEvent::ApprovalResolved { request_id: req_id })
        .unwrap();
    tx1.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t-ap"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &run1.id, HubRunState::Done).await;
    assert!(
        engine
            .runner()
            .list_inbox(Some(&canon_ws))
            .await
            .unwrap()
            .is_empty()
    );

    // 2) Escalated QuestionAsked -> push via /inbox -> answer by replying to card message.
    let run2 = engine
        .runner()
        .run_new_thread(&worker.id, "Need user decision".into())
        .await
        .unwrap();
    let hw2 = wait_for_worker(&opener, &run2.session_id).await;
    let _ = hw2.cmd_rx.lock().await.recv().await.unwrap();
    let q_req = RequestId::from_raw("q-tg-2");
    opener.push_event(
        &run2.session_id,
        now_millis(),
        SessionEvent::QuestionAsked {
            request_id: q_req.clone(),
            questions: vec![QuestionPrompt {
                header: "Channel".into(),
                question: "Which region should launch first?".into(),
                options: vec![QuestionOption {
                    label: "APAC".into(),
                    description: Some("Asia Pacific".into()),
                }],
                multiple: false,
            }],
        },
    );
    hw2.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::QuestionAsked {
            request: QuestionRequest {
                request_id: q_req,
                turn_id: TurnId::from("t-q"),
                questions: vec![QuestionPrompt {
                    header: "Channel".into(),
                    question: "Which region should launch first?".into(),
                    options: vec![QuestionOption {
                        label: "APAC".into(),
                        description: Some("Asia Pacific".into()),
                    }],
                    multiple: false,
                }],
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &run2.id, HubRunState::Parked).await;
    engine
        .runner()
        .supervisor()
        .escalate_question(&run2.session_id, "q-tg-2");

    tg.push_update(TelegramUpdate {
        update_id: 3,
        message: Some(TelegramMessage {
            message_id: 2001,
            chat: TelegramChat { id: -100777 },
            from: Some(TelegramUser {
                id: 9001,
                username: Some("alice".into()),
            }),
            text: Some("/inbox".into()),
            reply_to_message: None,
        }),
        callback_query: None,
    });
    wait_until(
        || {
            tg.sent_messages()
                .iter()
                .any(|m| m.text.contains("Question") && m.text.contains("Which region"))
        },
        "question Telegram card",
    )
    .await;
    let q_msg = tg
        .sent_messages()
        .into_iter()
        .find(|m| m.text.contains("Question") && m.text.contains("Which region"))
        .unwrap();

    // Reply directly to the question card with free text.
    tg.push_update(TelegramUpdate {
        update_id: 4,
        message: Some(TelegramMessage {
            message_id: 2002,
            chat: TelegramChat { id: -100777 },
            from: Some(TelegramUser {
                id: 9001,
                username: Some("alice".into()),
            }),
            text: Some("Launch APAC first".into()),
            reply_to_message: Some(Box::new(TelegramReplyRef {
                message_id: q_msg.message_id,
            })),
        }),
        callback_query: None,
    });
    wait_until(
        || {
            tg.sent_messages()
                .iter()
                .any(|m| m.text.contains("Recorded answer"))
        },
        "question answer acknowledgement",
    )
    .await;
    let answer_cmd = tokio::time::timeout(Duration::from_secs(3), hw2.cmd_rx.lock().await.recv())
        .await
        .expect("timed out waiting for AgentCommand::AnswerQuestion")
        .unwrap();
    assert!(matches!(answer_cmd, AgentCommand::AnswerQuestion { .. }));
    opener.push_event(
        &run2.session_id,
        now_millis(),
        SessionEvent::QuestionAnswered {
            request_id: RequestId::from_raw("q-tg-2"),
            answers: None,
        },
    );
    let tx2 = hw2.event_tx.as_ref().unwrap();
    tx2.send(AgentEvent::QuestionResolved {
        request_id: RequestId::from_raw("q-tg-2"),
    })
    .unwrap();
    tx2.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t-q"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();
    wait_for_run_state(&engine, &run2.id, HubRunState::Done).await;

    // 3) Escalated PermissionRequest -> resolve via inline button -> HubPermissionRequestStatus::Approved.
    let worker_tools = HubWorkerToolset::new(Arc::clone(engine.runner()), worker.id.clone(), None);
    worker_tools
        .invoke(
            "hub-request_permission",
            &serde_json::json!({
                "kind": "mcp",
                "target": "stripe",
                "level": "ask",
                "reason": "Check refund charge"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let perm = engine
        .runner()
        .list_permission_requests(
            Some(&canon_ws),
            Some(HubPermissionRequestStatus::PendingOrchestrator),
        )
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let orch_tools = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());
    orch_tools
        .invoke(
            "hub-decide_permission_request",
            &serde_json::json!({
                "request_id": perm.id,
                "decision": "ask_user",
                "note": "Needs operator check"
            })
            .to_string(),
        )
        .await
        .unwrap();

    // Finish the orchestrator wakeup run created by `hub-request_permission` so it frees SharedLock.
    let mut wake_run = None;
    for _ in 0..80 {
        if let Some(found) = store
            .hub()
            .list_runs(Some(&canon_ws), Some(&orch.id), 20)
            .unwrap()
            .into_iter()
            .find(|r| r.prompt.contains(&perm.id))
        {
            wake_run = Some(found);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let wake_run = wake_run.expect("permission wakeup run");
    wait_for_run_state(&engine, &wake_run.id, HubRunState::Running).await;
    let orch_hw = wait_for_worker(&opener, &wake_run.session_id).await;
    drain_until_submit(&orch_hw).await;
    orch_hw
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-wake"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &wake_run.id, HubRunState::Done).await;

    let bridge = engine.runner().telegram_bridge().unwrap();
    bridge
        .sync_workspace_inbox(engine.runner(), &canon_ws)
        .await
        .unwrap();
    let perm_msg = tg
        .sent_messages()
        .into_iter()
        .find(|m| m.text.contains("[Permission Request "))
        .expect("permission card sent");
    let grant_cb = perm_msg.inline_keyboard[0][0].callback_data.clone();
    tg.push_update(TelegramUpdate {
        update_id: 5,
        message: None,
        callback_query: Some(TelegramCallbackQuery {
            id: "cb-perm".into(),
            from: TelegramUser {
                id: 9001,
                username: Some("alice".into()),
            },
            message: Some(TelegramMessage {
                message_id: perm_msg.message_id,
                chat: TelegramChat { id: -100777 },
                from: None,
                text: Some(perm_msg.text.clone()),
                reply_to_message: None,
            }),
            data: Some(grant_cb),
        }),
    });
    wait_until(
        || {
            engine
                .runner()
                .list_permission_requests(
                    Some(&canon_ws),
                    Some(HubPermissionRequestStatus::Approved),
                )
                .map(|v| v.iter().any(|p| p.id == perm.id))
                .unwrap_or(false)
        },
        "permission granted via Telegram",
    )
    .await;

    // Complete the resumed worker run triggered by `decide_permission_request_as_operator`
    // so the workspace SharedLock is released before the next turn.
    let resume_run = store
        .hub()
        .list_runs(Some(&canon_ws), Some(&worker.id), 20)
        .unwrap()
        .into_iter()
        .find(|r| r.prompt.contains("Permission approved by operator"))
        .expect("resumed worker run");
    wait_for_run_state(&engine, &resume_run.id, HubRunState::Running).await;
    let new_resume_hw = opener.pop_worker(&resume_run.session_id);
    let active_resume_hw = new_resume_hw.as_ref().unwrap_or(&hw1);
    drain_until_submit(active_resume_hw).await;
    active_resume_hw
        .event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::TurnCompleted {
            turn_id: TurnId::from("t-perm-resume"),
            reason: TurnEndReason::Completed,
        })
        .unwrap();
    wait_for_run_state(&engine, &resume_run.id, HubRunState::Done).await;

    // 4) Commands (/status, /pause, /resume) + direct chat to orchestrator.

    tg.push_update(TelegramUpdate {
        update_id: 6,
        message: Some(TelegramMessage {
            message_id: 2003,
            chat: TelegramChat { id: -100777 },
            from: Some(TelegramUser {
                id: 9001,
                username: Some("alice".into()),
            }),
            text: Some("/status".into()),
            reply_to_message: None,
        }),
        callback_query: None,
    });
    wait_until(
        || {
            tg.sent_messages()
                .iter()
                .any(|m| m.text.contains("Workspace:") && m.text.contains("Pending inbox:"))
        },
        "/status reply",
    )
    .await;

    tg.push_update(TelegramUpdate {
        update_id: 7,
        message: Some(TelegramMessage {
            message_id: 2004,
            chat: TelegramChat { id: -100777 },
            from: Some(TelegramUser {
                id: 9001,
                username: Some("alice".into()),
            }),
            text: Some("Summarize today's revenue".into()),
            reply_to_message: None,
        }),
        callback_query: None,
    });
    wait_until(
        || {
            store
                .hub()
                .list_runs(Some(&canon_ws), Some(&orch.id), 20)
                .map(|v| {
                    v.iter()
                        .any(|r| r.prompt.contains("Summarize today's revenue"))
                })
                .unwrap_or(false)
        },
        "orchestrator run started from Telegram chat",
    )
    .await;
    wait_until(
        || {
            tg.sent_messages()
                .iter()
                .any(|m| m.text.contains("Queued for orch-flow"))
        },
        "orchestrator run queued in Telegram",
    )
    .await;
    let orch_run = store
        .hub()
        .list_runs(Some(&canon_ws), Some(&orch.id), 20)
        .unwrap()
        .into_iter()
        .find(|r| r.prompt.contains("Summarize today's revenue"))
        .unwrap();
    wait_for_run_state(&engine, &orch_run.id, HubRunState::Running).await;
    let new_orch_hw = opener.pop_worker(&orch_run.session_id);
    let active_orch_hw = new_orch_hw.as_ref().unwrap_or(&orch_hw);
    drain_until_submit(active_orch_hw).await;
    opener.push_event(
        &orch_run.session_id,
        now_millis(),
        SessionEvent::AssistantMessage {
            provider: "openai".into(),
            model: "gpt-4o".into(),
            content: vec![ContentBlock::Text("Revenue today is $4,200.".into())],
            tool_calls: Vec::new(),
            call_signatures: Vec::new(),
            usage: Default::default(),
            stream_digest: Default::default(),
        },
    );
    let otx = active_orch_hw.event_tx.as_ref().unwrap();
    let msg_id = ItemId::from("msg-orch-1");
    otx.send(AgentEvent::TurnStarted {
        turn_id: TurnId::from("t-orch"),
        model: "gpt-4o".into(),
    })
    .unwrap();
    otx.send(AgentEvent::ItemDelta {
        item_id: msg_id.clone(),
        delta: ItemDelta::AgentText("Revenue today is $4,200.".into()),
    })
    .unwrap();
    otx.send(AgentEvent::ItemCompleted {
        item: SessionItem::AgentMessage {
            id: msg_id,
            text: "Revenue today is $4,200.".into(),
        },
    })
    .unwrap();
    otx.send(AgentEvent::TurnCompleted {
        turn_id: TurnId::from("t-orch"),
        reason: TurnEndReason::Completed,
    })
    .unwrap();

    wait_for_run_state(&engine, &orch_run.id, HubRunState::Done).await;
    let ev = engine
        .runner()
        .session_events(&orch_run.session_id, None, Some(25))
        .await
        .unwrap();
    for _ in 0..80 {
        if tg.sent_messages().iter().any(|m| {
            m.reply_to_message_id == Some(2004) && m.text.contains("Revenue today is $4,200.")
        }) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        tg.sent_messages().iter().any(|m| {
            m.reply_to_message_id == Some(2004) && m.text.contains("Revenue today is $4,200.")
        }),
        "missing assistant reply; sent_messages={:?}; entries={:?}; pending_tg={:?}",
        tg.sent_messages(),
        ev.entries,
        store.hub().find_pending_telegram_item_by_run(&orch_run.id),
    );

    // /pause and /resume commands toggle workspace state.
    tg.push_update(TelegramUpdate {
        update_id: 8,
        message: Some(TelegramMessage {
            message_id: 2005,
            chat: TelegramChat { id: -100777 },
            from: Some(TelegramUser {
                id: 9001,
                username: Some("alice".into()),
            }),
            text: Some("/pause".into()),
            reply_to_message: None,
        }),
        callback_query: None,
    });
    wait_until(
        || {
            tg.sent_messages()
                .iter()
                .any(|m| m.text.contains("paused."))
        },
        "/pause acknowledgement",
    )
    .await;

    tg.push_update(TelegramUpdate {
        update_id: 9,
        message: Some(TelegramMessage {
            message_id: 2006,
            chat: TelegramChat { id: -100777 },
            from: Some(TelegramUser {
                id: 9001,
                username: Some("alice".into()),
            }),
            text: Some("/resume".into()),
            reply_to_message: None,
        }),
        callback_query: None,
    });
    wait_until(
        || {
            tg.sent_messages()
                .iter()
                .any(|m| m.text.contains("resumed."))
        },
        "/resume acknowledgement",
    )
    .await;

    engine.shutdown();
}

#[tokio::test]
async fn telegram_url_validation_untrusted_test_gate_poller_stop_and_send_retry() {
    use std::sync::atomic::AtomicBool;

    struct FlakyTelegramApi {
        fail_send: AtomicBool,
        get_me_calls: AtomicI64,
        inner: MockTelegramApi,
    }

    #[async_trait]
    impl TelegramApi for FlakyTelegramApi {
        async fn get_me(&self, base_url: &str, token: &str) -> Result<TelegramBotInfo, String> {
            self.get_me_calls.fetch_add(1, Ordering::Relaxed);
            self.inner.get_me(base_url, token).await
        }

        async fn get_updates(
            &self,
            base_url: &str,
            token: &str,
            offset: i64,
            timeout_secs: u64,
        ) -> Result<Vec<TelegramUpdate>, String> {
            self.inner
                .get_updates(base_url, token, offset, timeout_secs)
                .await
        }

        async fn send_message(
            &self,
            base_url: &str,
            token: &str,
            req: TelegramSendMessage,
        ) -> Result<i64, String> {
            if self.fail_send.swap(false, Ordering::Relaxed) {
                return Err("transient 429".to_string());
            }
            self.inner.send_message(base_url, token, req).await
        }

        async fn edit_message_text(
            &self,
            base_url: &str,
            token: &str,
            chat_id: i64,
            message_id: i64,
            text: &str,
        ) -> Result<(), String> {
            self.inner
                .edit_message_text(base_url, token, chat_id, message_id, text)
                .await
        }

        async fn answer_callback_query(
            &self,
            base_url: &str,
            token: &str,
            callback_query_id: &str,
            text: Option<&str>,
        ) -> Result<(), String> {
            self.inner
                .answer_callback_query(base_url, token, callback_query_id, text)
                .await
        }
    }

    // URL validation rejects localhost-lookalike and userinfo URLs.
    for bad_url in [
        "http://localhost.evil.com",
        "http://127.0.0.1.evil.com",
        "https://user:pass@api.telegram.org",
        "https://api.telegram.org?foo=bar",
    ] {
        let cfg = meerai_hub::WorkspaceTelegramConfig {
            enabled: true,
            chat_id: 123,
            api_base_url: Some(bad_url.to_string()),
            ..Default::default()
        };
        assert!(
            meerai_hub::validate_telegram_config(&cfg).is_err(),
            "expected bad url {bad_url} to fail validation"
        );
    }

    let dir = TempDir::new().unwrap();
    let ws = dir.path().join("biz-tg-edge");
    std::fs::create_dir_all(&ws).unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let flaky = Arc::new(FlakyTelegramApi {
        fail_send: AtomicBool::new(true),
        get_me_calls: AtomicI64::new(0),
        inner: MockTelegramApi::new("edge_bot"),
    });
    let (engine, vault) = start_engine_with_tg(
        dir.path(),
        store.clone(),
        opener.clone(),
        HubRuntimeConfig {
            scheduler_enabled: false,
            telegram_enabled: true,
            ..HubRuntimeConfig::default()
        },
        flaky.clone(),
    );
    let canon_ws = register_ws(&engine, &ws, "orch-edge").workspace;

    // Pre-existing untrusted config MUST block test_workspace_telegram without calling getMe.
    save_workspace_telegram_config(
        Path::new(&canon_ws),
        &meerai_hub::WorkspaceTelegramConfig {
            enabled: true,
            chat_id: 777,
            token_env: Some("HOME".into()),
            api_base_url: Some("https://evil.example".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let blocked_test = engine
        .runner()
        .test_workspace_telegram(TestWorkspaceTelegramRequest {
            workspace: canon_ws.clone(),
        })
        .await
        .unwrap();
    assert!(!blocked_test.ok);
    assert_eq!(flaky.get_me_calls.load(Ordering::Relaxed), 0);

    // Save trusted config via runner -> poller starts; deleting workspace stops it.
    let _ = vault;
    engine
        .runner()
        .save_workspace_telegram(SaveWorkspaceTelegramRequest {
            workspace: canon_ws.clone(),
            enabled: true,
            chat_id: 777,
            allowed_user_ids: vec![777],
            bot_token: Some("777:EDGE_TOKEN".into()),
            token_env: None,
            api_base_url: None,
            notify_approvals: true,
            notify_permissions: true,
            notify_questions: true,
            notify_failures: true,
            notify_completions: false,
            allow_chat: true,
            poll_timeout_secs: 15,
        })
        .await
        .unwrap();
    wait_until(
        || flaky.inner.poll_calls.load(Ordering::Relaxed) >= 1,
        "poller started",
    )
    .await;

    // Transient send_message failure deletes the pending telegram item so a retry delivers it.
    let worker = engine
        .runner()
        .create_agent(CreateAgentRequest {
            name: "edge-w".into(),
            workspace: canon_ws.clone(),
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
        })
        .unwrap();
    let run = engine
        .runner()
        .run_manual(&worker.id, "Needs approval".into())
        .await
        .unwrap();
    let hw = wait_for_worker(&opener, &run.session_id).await;
    let _ = hw.cmd_rx.lock().await.recv().await.unwrap();
    let req_id = RequestId::from_raw("ap-retry-1");
    let preview = ApprovalPreview {
        title: "Shell: check.sh".into(),
        detail: "run check".into(),
    };
    opener.push_event(
        &run.session_id,
        now_millis(),
        SessionEvent::ApprovalRequested {
            request_id: req_id.clone(),
            kind: ApprovalKind::ToolCall,
            preview: preview.clone(),
        },
    );
    hw.event_tx
        .as_ref()
        .unwrap()
        .send(AgentEvent::ApprovalRequested {
            request: ApprovalRequest {
                request_id: req_id,
                turn_id: TurnId::from("t-r"),
                kind: ApprovalKind::ToolCall,
                preview,
                effect: Some(EffectClass::Execute),
            },
        })
        .unwrap();
    wait_for_run_state(&engine, &run.id, HubRunState::Parked).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    // Retry via sync_workspace_inbox succeeds after transient error cleared.
    let sent = engine
        .runner()
        .telegram_bridge()
        .unwrap()
        .sync_workspace_inbox(engine.runner(), &canon_ws)
        .await
        .unwrap();
    assert_eq!(sent, 1);

    // Web UI approval resolves the pending telegram item.
    engine
        .runner()
        .decide_inbox_approval(
            &run.session_id,
            "ap-retry-1",
            meerai_hub::DecideApprovalRequest {
                decision: meerai_session::ApprovalDecision::Accept,
                scope: None,
                rerun: true,
                prompt: None,
            },
        )
        .await
        .unwrap();
    assert!(
        store
            .hub()
            .find_pending_telegram_item_by_request(
                &canon_ws,
                meerai_store::HubTelegramItemKind::Approval,
                &run.session_id,
                "ap-retry-1"
            )
            .unwrap()
            .is_none()
    );

    // Deleting workspace stops the Telegram poller completely.
    assert!(engine.runner().delete_workspace(&canon_ws).unwrap());
    let calls_at_delete = flaky.inner.poll_calls.load(Ordering::Relaxed);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let calls_later = flaky.inner.poll_calls.load(Ordering::Relaxed);
    assert!(
        calls_later <= calls_at_delete + 1,
        "poller continued after delete_workspace: {calls_at_delete} -> {calls_later}"
    );
    engine.shutdown();
}

#[tokio::test]
async fn orchestrator_cost_window_clamp_blueprint_no_orch_clamp_and_concurrent_webhook_dedup() {
    let dir = TempDir::new().unwrap();
    let ws_no_orch = dir.path().join("biz-bp-no-orch");
    std::fs::create_dir_all(ws_no_orch.join(".meerai")).unwrap();
    std::fs::write(
        ws_no_orch.join(".meerai").join("hub.yml"),
        r#"
workers:
  - name: ro-bp
    tool_profile: readonly
    cost_window: daily
    max_cost_usd: 2.5
    capabilities:
      tools:
        - tool: code-shell
          permission: allow
        - tool: hub-agent_create
          permission: allow
        - tool: code-read_file
          permission: allow
"#,
    )
    .unwrap();
    let store = Store::open(dir.path().join("store.db")).unwrap();
    let opener = Arc::new(FakeOpener::new(store.clone()));
    let tg = Arc::new(MockTelegramApi::new("clamp_bot"));
    let (engine, _) = start_engine_with_tg(
        dir.path(),
        store.clone(),
        opener,
        HubRuntimeConfig {
            scheduler_enabled: false,
            ..HubRuntimeConfig::default()
        },
        tg,
    );

    // Blueprint import without an orchestrator still clamps readonly/manager-only capabilities and preserves cost_window.
    let imported = engine
        .runner()
        .import_blueprint(&ws_no_orch.to_string_lossy())
        .unwrap();
    assert_eq!(imported.workers_created, 1);
    let ro_bp = store.hub().get_agent_by_name("ro-bp").unwrap().unwrap();
    assert_eq!(ro_bp.cost_window, HubCostWindow::Daily);
    let ro_caps = ro_bp.capabilities.unwrap();
    assert!(!ro_caps.tools.iter().any(|t| t.tool == "hub-agent_create"));
    assert_eq!(
        ro_caps
            .tools
            .iter()
            .find(|t| t.tool == "code-shell")
            .map(|t| t.permission),
        Some(HubPermissionLevel::Deny)
    );
    assert_eq!(
        ro_caps
            .tools
            .iter()
            .find(|t| t.tool == "code-read_file")
            .map(|t| t.permission),
        Some(HubPermissionLevel::Allow)
    );

    // Orchestrator with lifetime $5 cap clamps worker `cost_window: daily` to `lifetime`.
    let ws2 = dir.path().join("biz-orch-clamp");
    std::fs::create_dir_all(&ws2).unwrap();
    let canon_ws2 = register_ws(&engine, &ws2, "orch-clamp").workspace;
    let orch = store
        .hub()
        .active_orchestrator_for_workspace(&canon_ws2)
        .unwrap()
        .unwrap();
    engine
        .runner()
        .update_agent(
            &orch.id,
            meerai_hub::UpdateAgentRequest {
                max_cost_usd: Some(Some(5.0)),
                cost_window: Some(HubCostWindow::Lifetime),
                ..Default::default()
            },
        )
        .unwrap();
    let orch_tools = HubManagerToolset::new(Arc::clone(engine.runner()), orch.id.clone());
    let created_json = orch_tools
        .invoke(
            "hub-agent_create",
            &serde_json::json!({
                "name": "clamped-worker",
                "max_cost_usd": 4.0,
                "cost_window": "daily"
            })
            .to_string(),
        )
        .await
        .unwrap();
    let meerai_core::ToolOutput::Text(raw) = created_json else {
        panic!("expected text");
    };
    let created_worker: meerai_store::HubAgent = serde_json::from_str(&raw).unwrap();
    assert_eq!(created_worker.cost_window, HubCostWindow::Lifetime);

    // Concurrent webhook requests with identical idempotency_key produce only one run.
    let wh = engine
        .runner()
        .create_trigger(CreateTriggerRequest {
            agent_id: orch.id,
            kind: HubTriggerKind::Webhook,
            spec: "webhook".into(),
            timezone: None,
            prompt: "Handle event".into(),
            enabled: true,
            auth_mode: Some(HubWebhookAuthMode::Bearer),
        })
        .unwrap();
    let auth = format!("Bearer {}", wh.webhook_token.unwrap());
    let body = br#"{"prompt":"Order #999","idempotency_key":"race-key-999"}"#;
    let (res_a, res_b) = tokio::join!(
        engine.ingest_webhook(&wh.trigger.id, Some(&auth), None, body),
        engine.ingest_webhook(&wh.trigger.id, Some(&auth), None, body),
    );
    let run_a = res_a.unwrap().run.id;
    let run_b = res_b.unwrap().run.id;
    assert_eq!(run_a, run_b);

    // Blueprint with `orchestrator.delegate_only: true` imports non-writing allowlist and preserves `Full`.
    let ws3 = dir.path().join("biz-bp-delegate");
    std::fs::create_dir_all(ws3.join(".meerai")).unwrap();
    std::fs::write(
        ws3.join(".meerai").join("hub.yml"),
        r#"
orchestrator:
  name: bp-delegate-orch
  delegate_only: true
workers:
  - name: dept-writer
    tool_profile: full
"#,
    )
    .unwrap();
    let imported_delegate = engine
        .runner()
        .import_blueprint(&ws3.to_string_lossy())
        .unwrap();
    assert!(imported_delegate.orchestrator_id.is_some());
    let imported_orch = store
        .hub()
        .get_agent(&imported_delegate.orchestrator_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(imported_orch.tool_profile, HubToolProfile::Full);
    assert_eq!(imported_orch.approval_mode, "auto");
    let expected_delegate: Vec<String> = meerai_hub::ORCHESTRATOR_DELEGATE_ONLY_TOOLS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    assert_eq!(imported_orch.allowed_tools, Some(expected_delegate));
    assert!(
        !meerai_hub::allowed_tools_can_write_workspace(imported_orch.allowed_tools.as_deref()),
        "blueprint delegate_only orchestrator must skip write lock"
    );

    engine.shutdown();
}
