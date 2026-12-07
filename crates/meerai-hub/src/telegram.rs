use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use async_trait::async_trait;
use meerai_core::env::now_millis;
use meerai_host::LiveEntry;
use meerai_session::{ApprovalDecision, GrantScope, QuestionAnswer};
use meerai_store::{
    HubAgentRole, HubAgentState, HubCostWindow, HubPermissionRequestStatus, HubRunState,
    HubTelegramItemKind, HubTelegramItemStatus, NewHubTelegramItem,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::discovery::TrustState;
use crate::dto::{
    AnswerQuestionRequest, DecideApprovalRequest, DecidePermissionRequest, HubSseEvent,
    InboxItemDto, InboxItemKind,
};
use crate::runner::HubRunner;
use crate::telegram_config::{
    WorkspaceTelegramConfig, load_workspace_telegram_config, resolve_telegram_bot_token,
    workspace_telegram_trust_state,
};

const MAX_TELEGRAM_MESSAGE_CHARS: usize = 3900;
const TELEGRAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TELEGRAM_MIN_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramBotInfo {
    pub id: i64,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub first_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramUser {
    pub id: i64,
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramChat {
    pub id: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramReplyRef {
    pub message_id: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramMessage {
    pub message_id: i64,
    pub chat: TelegramChat,
    #[serde(default)]
    pub from: Option<TelegramUser>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub reply_to_message: Option<Box<TelegramReplyRef>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramCallbackQuery {
    pub id: String,
    pub from: TelegramUser,
    #[serde(default)]
    pub message: Option<TelegramMessage>,
    #[serde(default)]
    pub data: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramUpdate {
    pub update_id: i64,
    #[serde(default)]
    pub message: Option<TelegramMessage>,
    #[serde(default)]
    pub callback_query: Option<TelegramCallbackQuery>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramInlineButton {
    pub text: String,
    pub callback_data: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelegramSendMessage {
    pub chat_id: i64,
    pub text: String,
    pub inline_keyboard: Vec<Vec<TelegramInlineButton>>,
    pub reply_to_message_id: Option<i64>,
}

#[async_trait]
pub trait TelegramApi: Send + Sync {
    async fn get_me(&self, base_url: &str, token: &str) -> Result<TelegramBotInfo, String>;
    async fn get_updates(
        &self,
        base_url: &str,
        token: &str,
        offset: i64,
        timeout_secs: u64,
    ) -> Result<Vec<TelegramUpdate>, String>;
    async fn send_message(
        &self,
        base_url: &str,
        token: &str,
        req: TelegramSendMessage,
    ) -> Result<i64, String>;
    async fn edit_message_text(
        &self,
        base_url: &str,
        token: &str,
        chat_id: i64,
        message_id: i64,
        text: &str,
    ) -> Result<(), String>;
    async fn answer_callback_query(
        &self,
        base_url: &str,
        token: &str,
        callback_query_id: &str,
        text: Option<&str>,
    ) -> Result<(), String>;
}

pub struct HttpTelegramApi {
    client: reqwest::Client,
}

impl HttpTelegramApi {
    pub fn new() -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .connect_timeout(TELEGRAM_CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "failed to construct HTTP client".to_string())?;
        Ok(Self { client })
    }

    fn endpoint(base_url: &str, token: &str, method: &str) -> String {
        let trimmed = base_url.trim().trim_end_matches('/');
        format!("{trimmed}/bot{token}/{method}")
    }

    fn sanitize_reqwest_err(err: &reqwest::Error) -> String {
        if err.is_timeout() {
            "Telegram request timed out".to_string()
        } else if err.is_connect() {
            "Telegram connection failed".to_string()
        } else if let Some(status) = err.status() {
            format!("Telegram HTTP error {}", status.as_u16())
        } else {
            "Telegram HTTP request failed".to_string()
        }
    }

    async fn post_json<T: for<'de> Deserialize<'de>, B: Serialize>(
        &self,
        base_url: &str,
        token: &str,
        method: &str,
        body: &B,
        timeout: Duration,
    ) -> Result<T, String> {
        fn default_none<U>() -> Option<U> {
            None
        }

        #[derive(Deserialize)]
        struct Envelope<R> {
            ok: bool,
            #[serde(default = "default_none")]
            result: Option<R>,
            #[serde(default)]
            description: Option<String>,
            #[serde(default)]
            error_code: Option<i64>,
        }

        let url = Self::endpoint(base_url, token, method);
        let resp = self
            .client
            .post(&url)
            .timeout(timeout)
            .json(body)
            .send()
            .await
            .map_err(|err| Self::sanitize_reqwest_err(&err))?;

        let status = resp.status();
        let envelope: Envelope<T> = resp
            .json()
            .await
            .map_err(|_| format!("invalid Telegram response (HTTP {})", status.as_u16()))?;
        if !envelope.ok {
            let code = envelope
                .error_code
                .map(|c| format!(" {c}"))
                .unwrap_or_default();
            let desc = envelope
                .description
                .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
            return Err(format!("Telegram API error{code}: {desc}"));
        }
        envelope
            .result
            .ok_or_else(|| "Telegram API response missing result".to_string())
    }
}

#[async_trait]
impl TelegramApi for HttpTelegramApi {
    async fn get_me(&self, base_url: &str, token: &str) -> Result<TelegramBotInfo, String> {
        self.post_json(
            base_url,
            token,
            "getMe",
            &serde_json::json!({}),
            TELEGRAM_MIN_REQUEST_TIMEOUT,
        )
        .await
    }

    async fn get_updates(
        &self,
        base_url: &str,
        token: &str,
        offset: i64,
        timeout_secs: u64,
    ) -> Result<Vec<TelegramUpdate>, String> {
        let timeout =
            Duration::from_secs(timeout_secs.saturating_add(10)).max(TELEGRAM_MIN_REQUEST_TIMEOUT);
        self.post_json(
            base_url,
            token,
            "getUpdates",
            &serde_json::json!({
                "offset": offset,
                "timeout": timeout_secs,
                "allowed_updates": ["message", "callback_query"]
            }),
            timeout,
        )
        .await
    }

    async fn send_message(
        &self,
        base_url: &str,
        token: &str,
        req: TelegramSendMessage,
    ) -> Result<i64, String> {
        #[derive(Deserialize)]
        struct Sent {
            message_id: i64,
        }
        let mut payload = serde_json::json!({
            "chat_id": req.chat_id,
            "text": req.text,
        });
        if !req.inline_keyboard.is_empty() {
            payload["reply_markup"] = serde_json::json!({
                "inline_keyboard": req.inline_keyboard,
            });
        }
        if let Some(reply_id) = req.reply_to_message_id {
            payload["reply_to_message_id"] = serde_json::json!(reply_id);
        }
        let sent: Sent = self
            .post_json(
                base_url,
                token,
                "sendMessage",
                &payload,
                TELEGRAM_MIN_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(sent.message_id)
    }

    async fn edit_message_text(
        &self,
        base_url: &str,
        token: &str,
        chat_id: i64,
        message_id: i64,
        text: &str,
    ) -> Result<(), String> {
        let _: serde_json::Value = self
            .post_json(
                base_url,
                token,
                "editMessageText",
                &serde_json::json!({
                    "chat_id": chat_id,
                    "message_id": message_id,
                    "text": text,
                }),
                TELEGRAM_MIN_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(())
    }

    async fn answer_callback_query(
        &self,
        base_url: &str,
        token: &str,
        callback_query_id: &str,
        text: Option<&str>,
    ) -> Result<(), String> {
        let mut payload = serde_json::json!({
            "callback_query_id": callback_query_id,
        });
        if let Some(note) = text {
            payload["text"] = serde_json::json!(note);
        }
        let _: serde_json::Value = self
            .post_json(
                base_url,
                token,
                "answerCallbackQuery",
                &payload,
                TELEGRAM_MIN_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct TelegramRuntimeStatus {
    pub connected: bool,
    pub bot_username: Option<String>,
    pub last_error: Option<String>,
    pub last_poll_at_ms: Option<u64>,
}

struct PollerEntry {
    token_hash: String,
    cfg: WorkspaceTelegramConfig,
    token: String,
    handle: JoinHandle<()>,
}

pub struct HubTelegramBridge {
    api: Arc<dyn TelegramApi>,
    enabled: bool,
    runner: Weak<HubRunner>,
    statuses: Mutex<HashMap<String, TelegramRuntimeStatus>>,
    pollers: Mutex<HashMap<String, PollerEntry>>,
    sync_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    sse_task: Mutex<Option<JoinHandle<()>>>,
}

impl HubTelegramBridge {
    pub fn default_http_api() -> Arc<dyn TelegramApi> {
        match HttpTelegramApi::new() {
            Ok(api) => Arc::new(api),
            Err(err) => Arc::new(BrokenTelegramApi(err)),
        }
    }

    pub fn start(runner: Weak<HubRunner>, api: Arc<dyn TelegramApi>, enabled: bool) -> Arc<Self> {
        let bridge = Arc::new(Self {
            api,
            enabled,
            runner: runner.clone(),
            statuses: Mutex::new(HashMap::new()),
            pollers: Mutex::new(HashMap::new()),
            sync_locks: Mutex::new(HashMap::new()),
            sse_task: Mutex::new(None),
        });
        if enabled && let Some(strong) = runner.upgrade() {
            let sse_rx = strong.subscribe_sse();
            let sse_handle = bridge.spawn_sse_loop(sse_rx);
            if let Ok(mut slot) = bridge.sse_task.lock() {
                *slot = Some(sse_handle);
            }
            if let Ok(workspaces) = strong.store().hub().list_workspaces() {
                for ws in workspaces {
                    bridge.reload_workspace(&strong, &ws);
                }
            }
        }
        bridge
    }

    pub fn api(&self) -> &Arc<dyn TelegramApi> {
        &self.api
    }

    pub fn runtime_status(&self, workspace: &str) -> TelegramRuntimeStatus {
        self.statuses
            .lock()
            .ok()
            .and_then(|map| map.get(workspace).cloned())
            .unwrap_or_default()
    }

    fn set_status(&self, workspace: &str, status: TelegramRuntimeStatus) {
        if let Ok(mut map) = self.statuses.lock() {
            map.insert(workspace.to_string(), status);
        }
    }

    pub fn stop_workspace(&self, canonical_workspace: &str) {
        if let Ok(mut pollers) = self.pollers.lock()
            && let Some(prev) = pollers.remove(canonical_workspace)
        {
            prev.handle.abort();
        }
        if let Ok(mut map) = self.statuses.lock() {
            map.remove(canonical_workspace);
        }
        if let Ok(mut locks) = self.sync_locks.lock() {
            locks.remove(canonical_workspace);
        }
    }

    pub fn reload_workspace_from_self(self: &Arc<Self>, canonical_workspace: &str) {
        if let Some(runner) = self.runner.upgrade() {
            self.reload_workspace(&runner, canonical_workspace);
        }
    }

    pub fn reload_workspace(self: &Arc<Self>, runner: &Arc<HubRunner>, canonical_workspace: &str) {
        if let Ok(mut pollers) = self.pollers.lock()
            && let Some(prev) = pollers.remove(canonical_workspace)
        {
            prev.handle.abort();
        }
        if !self.enabled {
            return;
        }
        let is_registered = runner
            .store()
            .hub()
            .list_workspaces()
            .is_ok_and(|list| list.iter().any(|ws| ws == canonical_workspace));
        if !is_registered {
            self.stop_workspace(canonical_workspace);
            return;
        }
        let ws_path = Path::new(canonical_workspace);
        if !ws_path.is_dir() {
            self.set_status(canonical_workspace, TelegramRuntimeStatus::default());
            return;
        }
        let trust = workspace_telegram_trust_state(ws_path, Some(runner.store()));
        if trust != TrustState::Trusted {
            self.set_status(canonical_workspace, TelegramRuntimeStatus::default());
            return;
        }
        let cfg = match load_workspace_telegram_config(ws_path) {
            Ok(Some(cfg)) => cfg,
            Ok(None) => {
                self.set_status(canonical_workspace, TelegramRuntimeStatus::default());
                return;
            }
            Err(err) => {
                self.set_status(
                    canonical_workspace,
                    TelegramRuntimeStatus {
                        connected: false,
                        bot_username: None,
                        last_error: Some(err),
                        last_poll_at_ms: None,
                    },
                );
                return;
            }
        };
        if !cfg.enabled {
            self.set_status(canonical_workspace, TelegramRuntimeStatus::default());
            return;
        }
        let Some(token) =
            resolve_telegram_bot_token(canonical_workspace, &cfg, runner.secrets.as_ref())
        else {
            self.set_status(
                canonical_workspace,
                TelegramRuntimeStatus {
                    connected: false,
                    bot_username: None,
                    last_error: Some("Telegram bot token is missing".to_string()),
                    last_poll_at_ms: None,
                },
            );
            return;
        };

        let token_hash = hash_token(&token);
        let Ok(mut pollers) = self.pollers.lock() else {
            return;
        };
        if let Some((other_ws, _)) = pollers.iter().find(|(ws, entry)| {
            ws.as_str() != canonical_workspace && entry.token_hash == token_hash
        }) {
            self.set_status(
                canonical_workspace,
                TelegramRuntimeStatus {
                    connected: false,
                    bot_username: None,
                    last_error: Some(format!(
                        "bot token is already in use by workspace '{other_ws}'"
                    )),
                    last_poll_at_ms: None,
                },
            );
            return;
        }

        let bridge = Arc::clone(self);
        let runner_weak = Arc::downgrade(runner);
        let ws = canonical_workspace.to_string();
        let poller_cfg = cfg.clone();
        let poller_token = token.clone();
        let handle = tokio::spawn(async move {
            bridge
                .run_poller_loop(runner_weak, ws, poller_cfg, poller_token)
                .await;
        });
        pollers.insert(
            canonical_workspace.to_string(),
            PollerEntry {
                token_hash,
                cfg,
                token,
                handle,
            },
        );
    }

    pub fn shutdown(&self) {
        if let Ok(mut slot) = self.sse_task.lock()
            && let Some(handle) = slot.take()
        {
            handle.abort();
        }
        if let Ok(mut pollers) = self.pollers.lock() {
            for (_, entry) in pollers.drain() {
                entry.handle.abort();
            }
        }
    }

    fn spawn_sse_loop(
        self: &Arc<Self>,
        mut rx: broadcast::Receiver<HubSseEvent>,
    ) -> JoinHandle<()> {
        let bridge = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(event) => {
                        if let Some(runner) = bridge.runner.upgrade() {
                            let bridge_clone = Arc::clone(&bridge);
                            tokio::spawn(async move {
                                bridge_clone.handle_sse_event(&runner, event).await;
                            });
                        } else {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        if let Some(runner) = bridge.runner.upgrade() {
                            let bridge_clone = Arc::clone(&bridge);
                            tokio::spawn(async move {
                                bridge_clone.sync_all_workspaces(&runner).await;
                            });
                        } else {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        })
    }

    async fn run_poller_loop(
        self: Arc<Self>,
        runner_weak: Weak<HubRunner>,
        workspace: String,
        cfg: WorkspaceTelegramConfig,
        token: String,
    ) {
        let base_url = cfg.effective_base_url().to_string();
        let poll_timeout = cfg.effective_poll_timeout_secs();
        let bot_username = match self.api.get_me(&base_url, &token).await {
            Ok(me) => {
                self.set_status(
                    &workspace,
                    TelegramRuntimeStatus {
                        connected: true,
                        bot_username: me.username.clone(),
                        last_error: None,
                        last_poll_at_ms: Some(now_millis()),
                    },
                );
                me.username
            }
            Err(err) => {
                self.set_status(
                    &workspace,
                    TelegramRuntimeStatus {
                        connected: false,
                        bot_username: None,
                        last_error: Some(err),
                        last_poll_at_ms: None,
                    },
                );
                None
            }
        };

        if let Some(runner) = runner_weak.upgrade() {
            let _ = self.sync_workspace_inbox(&runner, &workspace).await;
        }

        let mut offset = runner_weak
            .upgrade()
            .and_then(|r| r.store().hub().telegram_last_update_id(&workspace).ok())
            .filter(|id| *id > 0)
            .map(|id| id.saturating_add(1))
            .unwrap_or(0);

        loop {
            let Some(runner) = runner_weak.upgrade() else {
                break;
            };
            match self
                .api
                .get_updates(&base_url, &token, offset, poll_timeout)
                .await
            {
                Ok(updates) => {
                    self.set_status(
                        &workspace,
                        TelegramRuntimeStatus {
                            connected: true,
                            bot_username: bot_username.clone(),
                            last_error: None,
                            last_poll_at_ms: Some(now_millis()),
                        },
                    );
                    for update in updates {
                        let uid = update.update_id;
                        if uid >= offset {
                            offset = uid.saturating_add(1);
                            let _ = runner
                                .store()
                                .hub()
                                .set_telegram_last_update_id(&workspace, uid);
                        }
                        self.handle_update(&runner, &workspace, &cfg, &token, update)
                            .await;
                    }
                }
                Err(err) => {
                    self.set_status(
                        &workspace,
                        TelegramRuntimeStatus {
                            connected: false,
                            bot_username: bot_username.clone(),
                            last_error: Some(err),
                            last_poll_at_ms: Some(now_millis()),
                        },
                    );
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    }

    async fn sync_all_workspaces(&self, runner: &Arc<HubRunner>) {
        let active: Vec<String> = if self.enabled {
            self.pollers
                .lock()
                .ok()
                .map(|map| map.keys().cloned().collect())
                .unwrap_or_default()
        } else {
            runner.store().hub().list_workspaces().unwrap_or_default()
        };
        futures::future::join_all(
            active
                .iter()
                .map(|ws| self.sync_workspace_inbox(runner, ws)),
        )
        .await;
    }

    async fn deliver_orchestrator_run_reply(
        &self,
        runner: &Arc<HubRunner>,
        run: &meerai_store::HubRun,
    ) {
        if !matches!(
            run.state,
            HubRunState::Done
                | HubRunState::Failed
                | HubRunState::Cancelled
                | HubRunState::Interrupted
        ) {
            return;
        }
        let hub = runner.store().hub();
        let Ok(Some(item)) = hub.find_pending_telegram_item_by_run(&run.id) else {
            return;
        };
        if !hub
            .resolve_telegram_item(&item.short_id, HubTelegramItemStatus::Resolved)
            .unwrap_or(false)
        {
            return;
        }
        let Some((cfg, token)) = self.active_workspace_cfg(runner, &item.workspace) else {
            return;
        };
        let reply = if run.state == HubRunState::Done {
            match runner.session_events(&run.session_id, None, Some(25)).await {
                Ok(events) => last_assistant_text(&events.entries)
                    .unwrap_or_else(|| "(orchestrator finished with no text)".to_string()),
                Err(_) => "Orchestrator finished.".to_string(),
            }
        } else {
            let err = run.error.as_deref().unwrap_or("run did not finish cleanly");
            format!("Run {}: {err}", run.state.as_str())
        };
        for chunk in chunk_text(&reply, MAX_TELEGRAM_MESSAGE_CHARS) {
            let _ = self
                .api
                .send_message(
                    cfg.effective_base_url(),
                    &token,
                    TelegramSendMessage {
                        chat_id: item.chat_id,
                        text: chunk,
                        inline_keyboard: Vec::new(),
                        reply_to_message_id: item.message_id,
                    },
                )
                .await;
        }
    }

    pub async fn handle_sse_event(&self, runner: &Arc<HubRunner>, event: HubSseEvent) {
        match event {
            HubSseEvent::InboxUpdated => {
                self.sync_all_workspaces(runner).await;
            }
            HubSseEvent::NotificationAdded { notification } => {
                let Some((cfg, token)) = self.active_workspace_cfg(runner, &notification.workspace)
                else {
                    return;
                };
                let is_failure = matches!(
                    notification.state,
                    HubRunState::Failed | HubRunState::Interrupted | HubRunState::Cancelled
                );
                let should_send = (is_failure && cfg.notify_failures)
                    || (notification.state == HubRunState::Done && cfg.notify_completions);
                if !should_send {
                    return;
                }
                if runner
                    .store()
                    .hub()
                    .has_telegram_item_for_run(&notification.run_id)
                    .unwrap_or(false)
                {
                    return;
                }
                let cost_str = notification
                    .est_cost_usd
                    .map(|c| format!(" (${c:.4})"))
                    .unwrap_or_default();
                let header = if is_failure {
                    "Hub Alert"
                } else {
                    "Hub Completed"
                };
                let text = format!(
                    "[{header}] {}\n{}{cost_str}",
                    short_ws(&notification.workspace),
                    notification.summary
                );
                let _ = self
                    .api
                    .send_message(
                        cfg.effective_base_url(),
                        &token,
                        TelegramSendMessage {
                            chat_id: cfg.chat_id,
                            text: truncate_chars(&text, MAX_TELEGRAM_MESSAGE_CHARS),
                            inline_keyboard: Vec::new(),
                            reply_to_message_id: None,
                        },
                    )
                    .await;
            }
            HubSseEvent::RunUpdated { run } => {
                self.deliver_orchestrator_run_reply(runner, &run).await;
            }
            _ => {}
        }
    }

    fn active_workspace_cfg(
        &self,
        runner: &Arc<HubRunner>,
        canonical_workspace: &str,
    ) -> Option<(WorkspaceTelegramConfig, String)> {
        if let Ok(pollers) = self.pollers.lock()
            && let Some(entry) = pollers.get(canonical_workspace)
        {
            return Some((entry.cfg.clone(), entry.token.clone()));
        }
        if self.enabled {
            return None;
        }
        let ws_path = Path::new(canonical_workspace);
        if workspace_telegram_trust_state(ws_path, Some(runner.store())) != TrustState::Trusted {
            return None;
        }
        let cfg = load_workspace_telegram_config(ws_path).ok().flatten()?;
        if !cfg.enabled {
            return None;
        }
        let token = resolve_telegram_bot_token(canonical_workspace, &cfg, runner.secrets.as_ref())?;
        Some((cfg, token))
    }

    fn sync_lock_for(&self, workspace: &str) -> Arc<tokio::sync::Mutex<()>> {
        let Ok(mut guard) = self.sync_locks.lock() else {
            return Arc::new(tokio::sync::Mutex::new(()));
        };
        Arc::clone(
            guard
                .entry(workspace.to_string())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
        )
    }

    pub async fn sync_workspace_inbox(
        &self,
        runner: &Arc<HubRunner>,
        canonical_workspace: &str,
    ) -> Result<usize, String> {
        let sync_lock = self.sync_lock_for(canonical_workspace);
        let _sync_guard = sync_lock.lock().await;
        let Some((cfg, token)) = self.active_workspace_cfg(runner, canonical_workspace) else {
            return Ok(0);
        };
        let hub = runner.store().hub();
        let inbox = runner
            .list_inbox(Some(canonical_workspace))
            .await
            .map_err(|e| e.to_string())?;
        let mut sent_count = 0usize;

        for item in &inbox {
            let tg_kind = match item.kind {
                InboxItemKind::Approval => {
                    if !cfg.notify_approvals {
                        continue;
                    }
                    HubTelegramItemKind::Approval
                }
                InboxItemKind::Question => {
                    if !cfg.notify_questions {
                        continue;
                    }
                    HubTelegramItemKind::Question
                }
            };
            if hub
                .find_pending_telegram_item_by_request(
                    canonical_workspace,
                    tg_kind,
                    &item.session_id,
                    &item.request_id,
                )
                .map_err(|e| e.to_string())?
                .is_some()
            {
                continue;
            }
            let record = hub
                .create_telegram_item(&NewHubTelegramItem {
                    short_id: None,
                    workspace: canonical_workspace.to_string(),
                    kind: tg_kind,
                    session_id: Some(item.session_id.clone()),
                    request_id: Some(item.request_id.clone()),
                    permission_request_id: None,
                    chat_id: cfg.chat_id,
                    message_id: None,
                })
                .map_err(|e| e.to_string())?;

            let (text, inline_keyboard) = format_inbox_card(&record.short_id, item);
            match self
                .api
                .send_message(
                    cfg.effective_base_url(),
                    &token,
                    TelegramSendMessage {
                        chat_id: cfg.chat_id,
                        text,
                        inline_keyboard,
                        reply_to_message_id: None,
                    },
                )
                .await
            {
                Ok(msg_id) => {
                    let _ = hub.update_telegram_item_message_id(&record.short_id, msg_id);
                    sent_count += 1;
                }
                Err(_) => {
                    let _ = hub.delete_telegram_item(&record.short_id);
                }
            }
        }

        if cfg.notify_permissions {
            let perms = runner
                .list_permission_requests(
                    Some(canonical_workspace),
                    Some(HubPermissionRequestStatus::Escalated),
                )
                .map_err(|e| e.to_string())?;
            for perm in perms {
                if hub
                    .find_pending_telegram_item_by_permission(&perm.id)
                    .map_err(|e| e.to_string())?
                    .is_some()
                {
                    continue;
                }
                let record = hub
                    .create_telegram_item(&NewHubTelegramItem {
                        short_id: None,
                        workspace: canonical_workspace.to_string(),
                        kind: HubTelegramItemKind::PermissionRequest,
                        session_id: perm.session_id.clone(),
                        request_id: None,
                        permission_request_id: Some(perm.id.clone()),
                        chat_id: cfg.chat_id,
                        message_id: None,
                    })
                    .map_err(|e| e.to_string())?;
                let text = format!(
                    "[Permission Request {}]\nWorkspace: {}\nWorker: {}\nKind: {} {}\nLevel: {}\nReason: {}",
                    record.short_id,
                    short_ws(&perm.workspace),
                    perm.worker_name,
                    perm.kind.as_str(),
                    perm.target,
                    perm.requested_level,
                    truncate_chars(&perm.reason, 600),
                );
                let buttons = vec![vec![
                    TelegramInlineButton {
                        text: "Grant".to_string(),
                        callback_data: format!("pm:{}:g", record.short_id),
                    },
                    TelegramInlineButton {
                        text: "Deny".to_string(),
                        callback_data: format!("pm:{}:d", record.short_id),
                    },
                ]];
                match self
                    .api
                    .send_message(
                        cfg.effective_base_url(),
                        &token,
                        TelegramSendMessage {
                            chat_id: cfg.chat_id,
                            text,
                            inline_keyboard: buttons,
                            reply_to_message_id: None,
                        },
                    )
                    .await
                {
                    Ok(msg_id) => {
                        let _ = hub.update_telegram_item_message_id(&record.short_id, msg_id);
                        sent_count += 1;
                    }
                    Err(_) => {
                        let _ = hub.delete_telegram_item(&record.short_id);
                    }
                }
            }
        }

        Ok(sent_count)
    }

    pub async fn handle_update(
        &self,
        runner: &Arc<HubRunner>,
        canonical_workspace: &str,
        cfg: &WorkspaceTelegramConfig,
        token: &str,
        update: TelegramUpdate,
    ) {
        if let Some(cb) = update.callback_query {
            self.handle_callback(runner, canonical_workspace, cfg, token, cb)
                .await;
            return;
        }
        if let Some(msg) = update.message {
            self.handle_message(runner, canonical_workspace, cfg, token, msg)
                .await;
        }
    }

    async fn handle_callback(
        &self,
        runner: &Arc<HubRunner>,
        canonical_workspace: &str,
        cfg: &WorkspaceTelegramConfig,
        token: &str,
        cb: TelegramCallbackQuery,
    ) {
        let Some(msg) = &cb.message else {
            return;
        };
        if !cfg.is_sender_authorized(msg.chat.id, Some(cb.from.id)) {
            return;
        }
        let Some(data) = cb.data.as_deref() else {
            return;
        };
        let parts: Vec<&str> = data.split(':').collect();
        if parts.len() != 3 {
            let _ = self
                .api
                .answer_callback_query(
                    cfg.effective_base_url(),
                    token,
                    &cb.id,
                    Some("Invalid action"),
                )
                .await;
            return;
        }
        let (prefix, short_id, action) = (parts[0], parts[1], parts[2]);
        let hub = runner.store().hub();
        let Ok(Some(item)) = hub.get_telegram_item(short_id) else {
            let _ = self
                .api
                .answer_callback_query(
                    cfg.effective_base_url(),
                    token,
                    &cb.id,
                    Some("Item not found"),
                )
                .await;
            return;
        };
        if item.workspace != canonical_workspace || item.status != HubTelegramItemStatus::Pending {
            let _ = self
                .api
                .answer_callback_query(
                    cfg.effective_base_url(),
                    token,
                    &cb.id,
                    Some("Already resolved"),
                )
                .await;
            return;
        }

        let base_url = cfg.effective_base_url();
        match (prefix, item.kind) {
            ("ap", HubTelegramItemKind::Approval) => {
                let (decision, scope, label) = match action {
                    "a" => (ApprovalDecision::Accept, None, "Approved"),
                    "s" => (
                        ApprovalDecision::AcceptForSession,
                        Some(GrantScope::Session),
                        "Allowed for session",
                    ),
                    "d" => (ApprovalDecision::Decline, None, "Declined"),
                    _ => {
                        let _ = self
                            .api
                            .answer_callback_query(base_url, token, &cb.id, Some("Invalid action"))
                            .await;
                        return;
                    }
                };
                let (Some(sid), Some(rid)) =
                    (item.session_id.as_deref(), item.request_id.as_deref())
                else {
                    let _ = self
                        .api
                        .answer_callback_query(base_url, token, &cb.id, Some("Invalid item"))
                        .await;
                    return;
                };
                match runner
                    .decide_inbox_approval(
                        sid,
                        rid,
                        DecideApprovalRequest {
                            decision,
                            scope,
                            rerun: true,
                            prompt: None,
                        },
                    )
                    .await
                {
                    Ok(_) => {
                        let _ =
                            hub.resolve_telegram_item(short_id, HubTelegramItemStatus::Resolved);
                        let _ = self
                            .api
                            .answer_callback_query(base_url, token, &cb.id, Some(label))
                            .await;
                        if let Some(orig) = msg.text.as_deref() {
                            let updated = format!("{orig}\n\nDecision: {label} (Telegram)");
                            let _ = self
                                .api
                                .edit_message_text(
                                    base_url,
                                    token,
                                    msg.chat.id,
                                    msg.message_id,
                                    &truncate_chars(&updated, MAX_TELEGRAM_MESSAGE_CHARS),
                                )
                                .await;
                        }
                    }
                    Err(err) => {
                        let _ = self
                            .api
                            .answer_callback_query(
                                base_url,
                                token,
                                &cb.id,
                                Some(&truncate_chars(&err.to_string(), 150)),
                            )
                            .await;
                    }
                }
            }
            ("pm", HubTelegramItemKind::PermissionRequest) => {
                let (approve, label) = match action {
                    "g" => (true, "Granted"),
                    "d" => (false, "Denied"),
                    _ => {
                        let _ = self
                            .api
                            .answer_callback_query(base_url, token, &cb.id, Some("Invalid action"))
                            .await;
                        return;
                    }
                };
                let Some(perm_id) = item.permission_request_id.as_deref() else {
                    let _ = self
                        .api
                        .answer_callback_query(base_url, token, &cb.id, Some("Invalid item"))
                        .await;
                    return;
                };
                match runner
                    .decide_permission_request_as_operator(
                        perm_id,
                        DecidePermissionRequest {
                            approve,
                            granted_level: None,
                            note: Some("Decided via Telegram".to_string()),
                            resume_worker: true,
                        },
                    )
                    .await
                {
                    Ok(_) => {
                        let _ =
                            hub.resolve_telegram_item(short_id, HubTelegramItemStatus::Resolved);
                        let _ = self
                            .api
                            .answer_callback_query(base_url, token, &cb.id, Some(label))
                            .await;
                        if let Some(orig) = msg.text.as_deref() {
                            let updated = format!("{orig}\n\nDecision: {label} (Telegram)");
                            let _ = self
                                .api
                                .edit_message_text(
                                    base_url,
                                    token,
                                    msg.chat.id,
                                    msg.message_id,
                                    &truncate_chars(&updated, MAX_TELEGRAM_MESSAGE_CHARS),
                                )
                                .await;
                        }
                    }
                    Err(err) => {
                        let _ = self
                            .api
                            .answer_callback_query(
                                base_url,
                                token,
                                &cb.id,
                                Some(&truncate_chars(&err.to_string(), 150)),
                            )
                            .await;
                    }
                }
            }
            ("qs", HubTelegramItemKind::Question) => {
                let Ok(idx) = action.parse::<usize>() else {
                    let _ = self
                        .api
                        .answer_callback_query(base_url, token, &cb.id, Some("Invalid option"))
                        .await;
                    return;
                };
                let (Some(sid), Some(rid)) =
                    (item.session_id.as_deref(), item.request_id.as_deref())
                else {
                    let _ = self
                        .api
                        .answer_callback_query(base_url, token, &cb.id, Some("Invalid item"))
                        .await;
                    return;
                };
                let inbox = runner.list_inbox(Some(canonical_workspace)).await.ok();
                let prompt = inbox.and_then(|list| {
                    list.into_iter().find(|entry| {
                        entry.kind == InboxItemKind::Question
                            && entry.session_id == sid
                            && entry.request_id == rid
                    })
                });
                let Some(q) = prompt
                    .and_then(|p| p.questions)
                    .and_then(|qs| qs.into_iter().next())
                else {
                    let _ = self
                        .api
                        .answer_callback_query(
                            base_url,
                            token,
                            &cb.id,
                            Some("Question no longer pending"),
                        )
                        .await;
                    return;
                };
                let Some(opt) = q.options.get(idx) else {
                    let _ = self
                        .api
                        .answer_callback_query(base_url, token, &cb.id, Some("Invalid option"))
                        .await;
                    return;
                };
                let answers = vec![QuestionAnswer {
                    header: q.header,
                    selected: vec![opt.label.clone()],
                }];
                match runner
                    .answer_inbox_question(
                        sid,
                        rid,
                        AnswerQuestionRequest {
                            answers: Some(answers),
                            rerun: true,
                            prompt: None,
                        },
                    )
                    .await
                {
                    Ok(_) => {
                        let _ =
                            hub.resolve_telegram_item(short_id, HubTelegramItemStatus::Resolved);
                        let label = format!("Answered: {}", opt.label);
                        let _ = self
                            .api
                            .answer_callback_query(
                                base_url,
                                token,
                                &cb.id,
                                Some(&truncate_chars(&label, 150)),
                            )
                            .await;
                        if let Some(orig) = msg.text.as_deref() {
                            let updated = format!("{orig}\n\n{label}");
                            let _ = self
                                .api
                                .edit_message_text(
                                    base_url,
                                    token,
                                    msg.chat.id,
                                    msg.message_id,
                                    &truncate_chars(&updated, MAX_TELEGRAM_MESSAGE_CHARS),
                                )
                                .await;
                        }
                    }
                    Err(err) => {
                        let _ = self
                            .api
                            .answer_callback_query(
                                base_url,
                                token,
                                &cb.id,
                                Some(&truncate_chars(&err.to_string(), 150)),
                            )
                            .await;
                    }
                }
            }
            _ => {
                let _ = self
                    .api
                    .answer_callback_query(base_url, token, &cb.id, Some("Invalid action"))
                    .await;
            }
        }
    }

    async fn handle_message(
        &self,
        runner: &Arc<HubRunner>,
        canonical_workspace: &str,
        cfg: &WorkspaceTelegramConfig,
        token: &str,
        msg: TelegramMessage,
    ) {
        let user_id = msg.from.as_ref().map(|u| u.id);
        if !cfg.is_sender_authorized(msg.chat.id, user_id) {
            return;
        }
        let Some(raw_text) = msg.text.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            return;
        };
        let base_url = cfg.effective_base_url();

        if let Some(reply) = &msg.reply_to_message
            && let Ok(Some(item)) = runner.store().hub().find_telegram_item_by_message(
                canonical_workspace,
                msg.chat.id,
                reply.message_id,
            )
            && item.status == HubTelegramItemStatus::Pending
            && item.kind == HubTelegramItemKind::Question
        {
            self.answer_question_with_text(
                runner,
                canonical_workspace,
                cfg,
                token,
                &item.short_id,
                raw_text,
                msg.message_id,
            )
            .await;
            return;
        }

        if let Some(rest) = raw_text.strip_prefix("/answer ") {
            let mut parts = rest.trim().splitn(2, char::is_whitespace);
            if let (Some(short_id), Some(answer_text)) = (parts.next(), parts.next()) {
                self.answer_question_with_text(
                    runner,
                    canonical_workspace,
                    cfg,
                    token,
                    short_id.trim(),
                    answer_text.trim(),
                    msg.message_id,
                )
                .await;
                return;
            }
        }

        let cmd = raw_text.split_whitespace().next().unwrap_or("");
        let cmd_name = cmd.split('@').next().unwrap_or(cmd);
        match cmd_name {
            "/help" | "/start" => {
                let text = "Hub Telegram commands:\n\
                    /status - Workspace status, runs, inbox, and spend\n\
                    /inbox - Push pending approvals, questions, and permission requests\n\
                    /answer <id> <text> - Answer a pending question (or reply to its message)\n\
                    /pause - Pause this workspace\n\
                    /resume - Resume this workspace\n\
                    Send any plain message to talk to the workspace orchestrator.";
                let _ = self
                    .api
                    .send_message(
                        base_url,
                        token,
                        TelegramSendMessage {
                            chat_id: msg.chat.id,
                            text: text.to_string(),
                            inline_keyboard: Vec::new(),
                            reply_to_message_id: Some(msg.message_id),
                        },
                    )
                    .await;
                return;
            }
            "/status" => {
                let text = build_workspace_status_text(runner, canonical_workspace).await;
                let _ = self
                    .api
                    .send_message(
                        base_url,
                        token,
                        TelegramSendMessage {
                            chat_id: msg.chat.id,
                            text,
                            inline_keyboard: Vec::new(),
                            reply_to_message_id: Some(msg.message_id),
                        },
                    )
                    .await;
                return;
            }
            "/inbox" => {
                let reply = match self.sync_workspace_inbox(runner, canonical_workspace).await {
                    Ok(sent) if sent > 0 => format!("Sent {sent} pending inbox item(s)."),
                    Ok(_) => {
                        let count = runner
                            .list_inbox(Some(canonical_workspace))
                            .await
                            .map(|v| v.len())
                            .unwrap_or(0)
                            + runner
                                .list_permission_requests(
                                    Some(canonical_workspace),
                                    Some(HubPermissionRequestStatus::Escalated),
                                )
                                .map(|v| v.len())
                                .unwrap_or(0);
                        if count == 0 {
                            "Inbox is clear.".to_string()
                        } else {
                            format!("{count} item(s) already posted above.")
                        }
                    }
                    Err(err) => format!("Failed to read inbox: {err}"),
                };
                let _ = self
                    .api
                    .send_message(
                        base_url,
                        token,
                        TelegramSendMessage {
                            chat_id: msg.chat.id,
                            text: reply,
                            inline_keyboard: Vec::new(),
                            reply_to_message_id: Some(msg.message_id),
                        },
                    )
                    .await;
                return;
            }
            "/pause" => {
                let reply = match runner.stop_workspace(canonical_workspace) {
                    Ok(ws) => format!("Workspace '{}' paused.", ws.name),
                    Err(err) => format!("Pause failed: {err}"),
                };
                let _ = self
                    .api
                    .send_message(
                        base_url,
                        token,
                        TelegramSendMessage {
                            chat_id: msg.chat.id,
                            text: reply,
                            inline_keyboard: Vec::new(),
                            reply_to_message_id: Some(msg.message_id),
                        },
                    )
                    .await;
                return;
            }
            "/resume" => {
                let reply = match runner.start_workspace(canonical_workspace) {
                    Ok(ws) => format!("Workspace '{}' resumed.", ws.name),
                    Err(err) => format!("Resume failed: {err}"),
                };
                let _ = self
                    .api
                    .send_message(
                        base_url,
                        token,
                        TelegramSendMessage {
                            chat_id: msg.chat.id,
                            text: reply,
                            inline_keyboard: Vec::new(),
                            reply_to_message_id: Some(msg.message_id),
                        },
                    )
                    .await;
                return;
            }
            _ => {}
        }

        if !cfg.allow_chat {
            return;
        }
        let Ok(Some(orch)) = runner
            .store()
            .hub()
            .active_orchestrator_for_workspace(canonical_workspace)
        else {
            let _ = self
                .api
                .send_message(
                    base_url,
                    token,
                    TelegramSendMessage {
                        chat_id: msg.chat.id,
                        text: "No active orchestrator in this workspace.".to_string(),
                        inline_keyboard: Vec::new(),
                        reply_to_message_id: Some(msg.message_id),
                    },
                )
                .await;
            return;
        };

        match runner.run_manual(&orch.id, raw_text.to_string()).await {
            Ok(run) => {
                let _ = runner
                    .store()
                    .hub()
                    .create_telegram_item(&NewHubTelegramItem {
                        short_id: None,
                        workspace: canonical_workspace.to_string(),
                        kind: HubTelegramItemKind::OrchestratorRun,
                        session_id: Some(run.session_id.clone()),
                        request_id: Some(run.id.clone()),
                        permission_request_id: None,
                        chat_id: msg.chat.id,
                        message_id: Some(msg.message_id),
                    });
                let short_run: String = run.id.chars().take(8).collect();
                let _ = self
                    .api
                    .send_message(
                        base_url,
                        token,
                        TelegramSendMessage {
                            chat_id: msg.chat.id,
                            text: format!("Queued for {} (run {short_run}).", orch.name),
                            inline_keyboard: Vec::new(),
                            reply_to_message_id: Some(msg.message_id),
                        },
                    )
                    .await;
                if let Ok(Some(latest)) = runner.store().hub().get_run(&run.id) {
                    self.deliver_orchestrator_run_reply(runner, &latest).await;
                }
            }
            Err(err) => {
                let _ = self
                    .api
                    .send_message(
                        base_url,
                        token,
                        TelegramSendMessage {
                            chat_id: msg.chat.id,
                            text: format!("Could not run orchestrator: {err}"),
                            inline_keyboard: Vec::new(),
                            reply_to_message_id: Some(msg.message_id),
                        },
                    )
                    .await;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn answer_question_with_text(
        &self,
        runner: &Arc<HubRunner>,
        canonical_workspace: &str,
        cfg: &WorkspaceTelegramConfig,
        token: &str,
        short_id: &str,
        answer_text: &str,
        reply_msg_id: i64,
    ) {
        let base_url = cfg.effective_base_url();
        let hub = runner.store().hub();
        let Ok(Some(item)) = hub.get_telegram_item(short_id) else {
            return;
        };
        if item.workspace != canonical_workspace || item.status != HubTelegramItemStatus::Pending {
            return;
        }
        let (Some(sid), Some(rid)) = (item.session_id.as_deref(), item.request_id.as_deref())
        else {
            return;
        };
        let questions = runner
            .list_inbox(Some(canonical_workspace))
            .await
            .ok()
            .and_then(|list| {
                list.into_iter().find(|entry| {
                    entry.kind == InboxItemKind::Question
                        && entry.session_id == sid
                        && entry.request_id == rid
                })
            })
            .and_then(|entry| entry.questions)
            .unwrap_or_default();

        let answers = if questions.is_empty() {
            vec![QuestionAnswer {
                header: "Answer".to_string(),
                selected: vec![answer_text.to_string()],
            }]
        } else if questions.len() == 1 {
            vec![QuestionAnswer {
                header: questions[0].header.clone(),
                selected: vec![answer_text.to_string()],
            }]
        } else {
            let lines: Vec<&str> = answer_text
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            questions
                .into_iter()
                .enumerate()
                .map(|(idx, q)| QuestionAnswer {
                    header: q.header,
                    selected: vec![lines.get(idx).copied().unwrap_or(answer_text).to_string()],
                })
                .collect()
        };

        let reply = match runner
            .answer_inbox_question(
                sid,
                rid,
                AnswerQuestionRequest {
                    answers: Some(answers),
                    rerun: true,
                    prompt: None,
                },
            )
            .await
        {
            Ok(_) => {
                let _ = hub.resolve_telegram_item(short_id, HubTelegramItemStatus::Resolved);
                format!("Recorded answer for question {short_id}.")
            }
            Err(err) => format!("Failed to submit answer: {err}"),
        };
        let _ = self
            .api
            .send_message(
                base_url,
                token,
                TelegramSendMessage {
                    chat_id: cfg.chat_id,
                    text: reply,
                    inline_keyboard: Vec::new(),
                    reply_to_message_id: Some(reply_msg_id),
                },
            )
            .await;
    }
}

struct BrokenTelegramApi(String);

#[async_trait]
impl TelegramApi for BrokenTelegramApi {
    async fn get_me(&self, _base_url: &str, _token: &str) -> Result<TelegramBotInfo, String> {
        Err(self.0.clone())
    }

    async fn get_updates(
        &self,
        _base_url: &str,
        _token: &str,
        _offset: i64,
        _timeout_secs: u64,
    ) -> Result<Vec<TelegramUpdate>, String> {
        Err(self.0.clone())
    }

    async fn send_message(
        &self,
        _base_url: &str,
        _token: &str,
        _req: TelegramSendMessage,
    ) -> Result<i64, String> {
        Err(self.0.clone())
    }

    async fn edit_message_text(
        &self,
        _base_url: &str,
        _token: &str,
        _chat_id: i64,
        _message_id: i64,
        _text: &str,
    ) -> Result<(), String> {
        Err(self.0.clone())
    }

    async fn answer_callback_query(
        &self,
        _base_url: &str,
        _token: &str,
        _callback_query_id: &str,
        _text: Option<&str>,
    ) -> Result<(), String> {
        Err(self.0.clone())
    }
}

fn format_inbox_card(
    short_id: &str,
    item: &InboxItemDto,
) -> (String, Vec<Vec<TelegramInlineButton>>) {
    let ws = short_ws(&item.workspace);
    match item.kind {
        InboxItemKind::Approval => {
            let preview = item.preview.as_ref();
            let title = preview.map(|p| p.title.as_str()).unwrap_or("Approval");
            let detail = preview
                .map(|p| p.detail.as_str())
                .filter(|d| !d.trim().is_empty())
                .map(|d| format!("\nDetail: {}", truncate_chars(d, 900)))
                .unwrap_or_default();
            let text = format!(
                "[Approval {short_id}]\nWorkspace: {ws}\nAgent: {}\nRequest: {title}{detail}",
                item.agent_name
            );
            let buttons = vec![vec![
                TelegramInlineButton {
                    text: "Approve".to_string(),
                    callback_data: format!("ap:{short_id}:a"),
                },
                TelegramInlineButton {
                    text: "Allow session".to_string(),
                    callback_data: format!("ap:{short_id}:s"),
                },
                TelegramInlineButton {
                    text: "Decline".to_string(),
                    callback_data: format!("ap:{short_id}:d"),
                },
            ]];
            (truncate_chars(&text, MAX_TELEGRAM_MESSAGE_CHARS), buttons)
        }
        InboxItemKind::Question => {
            let questions = item.questions.as_deref().unwrap_or(&[]);
            let mut body = format!(
                "[Question {short_id}]\nWorkspace: {ws}\nAgent: {}\n",
                item.agent_name
            );
            let mut buttons = Vec::new();
            for (idx, q) in questions.iter().enumerate() {
                body.push_str(&format!("\n{}. {}: {}\n", idx + 1, q.header, q.question));
                if !q.options.is_empty() {
                    for (oidx, opt) in q.options.iter().enumerate() {
                        body.push_str(&format!("  - {}) {}\n", oidx + 1, opt.label));
                    }
                }
            }
            if questions.len() == 1
                && !questions[0].multiple
                && (1..=6).contains(&questions[0].options.len())
            {
                let indexed: Vec<(usize, &_)> = questions[0].options.iter().enumerate().collect();
                for row in indexed.chunks(2) {
                    let mut btn_row = Vec::new();
                    for (idx, opt) in row {
                        btn_row.push(TelegramInlineButton {
                            text: truncate_chars(&opt.label, 32),
                            callback_data: format!("qs:{short_id}:{idx}"),
                        });
                    }
                    if !btn_row.is_empty() {
                        buttons.push(btn_row);
                    }
                }
            }
            body.push_str(&format!(
                "\nReply to this message or send: /answer {short_id} <your answer>"
            ));
            (truncate_chars(&body, MAX_TELEGRAM_MESSAGE_CHARS), buttons)
        }
    }
}

async fn build_workspace_status_text(runner: &Arc<HubRunner>, workspace: &str) -> String {
    let hub = runner.store().hub();
    let agents = hub.list_agents(Some(workspace)).unwrap_or_default();
    let active_workers = agents
        .iter()
        .filter(|a| a.role == HubAgentRole::Worker && a.state == HubAgentState::Active)
        .count();
    let runs = hub
        .list_runs(Some(workspace), None, 200)
        .unwrap_or_default();
    let running = runs
        .iter()
        .filter(|r| r.state == HubRunState::Running)
        .count();
    let parked = runs
        .iter()
        .filter(|r| r.state == HubRunState::Parked)
        .count();
    let failed = runs
        .iter()
        .filter(|r| matches!(r.state, HubRunState::Failed | HubRunState::Interrupted))
        .count();
    let inbox_count = runner
        .list_inbox(Some(workspace))
        .await
        .map(|v| v.len())
        .unwrap_or(0)
        + runner
            .list_permission_requests(Some(workspace), Some(HubPermissionRequestStatus::Escalated))
            .map(|v| v.len())
            .unwrap_or(0);
    let ws_record = hub.get_workspace_by_path(workspace).ok().flatten();
    let window = ws_record
        .as_ref()
        .map_or(HubCostWindow::Lifetime, |w| w.cost_window);
    let spent = runner
        .store()
        .usage()
        .cost_by_workspace_since(workspace, window.window_start_ms(now_millis()))
        .unwrap_or(0.0);
    let cap_str = ws_record
        .and_then(|w| w.max_cost_usd)
        .map(|cap| format!(" / ${cap:.2}"))
        .unwrap_or_default();
    format!(
        "Workspace: {}\nActive workers: {}\nRuns: running={}, parked={}, failed/interrupted={}\nPending inbox: {}\nSpend ({}): ${spent:.4}{cap_str}",
        short_ws(workspace),
        active_workers,
        running,
        parked,
        failed,
        inbox_count,
        window.as_str(),
    )
}

fn last_assistant_text(entries: &[LiveEntry]) -> Option<String> {
    entries.iter().rev().find_map(|entry| match entry {
        LiveEntry::Assistant { text, .. } if !text.trim().is_empty() => Some(text.clone()),
        _ => None,
    })
}

fn short_ws(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
        .to_string()
}

fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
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

fn chunk_text(text: &str, max_chars: usize) -> Vec<String> {
    if text.chars().count() <= max_chars {
        return vec![text.to_string()];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    let mut count = 0usize;
    for ch in text.chars() {
        current.push(ch);
        count += 1;
        if count >= max_chars {
            out.push(std::mem::take(&mut current));
            count = 0;
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}
