use std::path::{Path, PathBuf};

use meerai_agents::{AgentEvent, ItemDelta, QuestionAnswer};
use meerai_common::providers::canonical_provider_id;
use meerai_core::{EffectClass, GrantScope};
use meerai_host::{
    Backend, HostProvidersSnapshot, LiveEntry, ModelSampling, ResolvedAgentApplication,
    SessionStatus, UnifiedLine, compact_session_and_extract_memory, persist_handoff_memory,
    seed_session_with_compaction_memory,
};
use meerai_policy::ApprovalMode;
use meerai_session::{ApprovalDecision, QuestionPrompt, RequestId, SessionId};
use meerai_store::{
    NewStudioThread, StudioApprovalMode, StudioThread, StudioThreadKind, StudioThreadPatch,
    StudioThreadStatus,
};
use meerai_studio_core::kernel::{built_in_worker_roles, find_worker_role};

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::workers::{
    ResolvedStudioWorkerLlm, parse_effort_level, provider_default_model_from_snapshot,
};

#[derive(Clone, Debug, PartialEq)]
pub struct StudioChatEntry {
    pub id: String,
    pub kind: String,
    pub role: String,
    pub status: Option<String>,
    pub text: String,
    pub reasoning: Option<String>,
    pub tool_name: Option<String>,
    pub args: Option<String>,
    pub output: Option<String>,
    pub edit_diff: Vec<UnifiedLine>,
    pub agent: Option<String>,
    pub name: Option<String>,
    pub steps_used: Option<usize>,
    pub max_steps: Option<usize>,
    pub active_tool: Option<String>,
    pub est_cost_usd: Option<f64>,
    pub child_session_id: Option<String>,
    pub at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioChatApproval {
    pub request_id: String,
    pub tool_name: String,
    pub summary: String,
    pub effect: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioChatQuestionOption {
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioChatQuestionPrompt {
    pub header: String,
    pub question: String,
    pub options: Vec<StudioChatQuestionOption>,
    pub multi_select: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioChatQuestion {
    pub request_id: String,
    pub questions: Vec<StudioChatQuestionPrompt>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudioChatState {
    pub project_id: String,
    pub thread_id: Option<String>,
    pub session_id: Option<String>,
    pub role_id: String,
    pub role_label: String,
    pub provider: String,
    pub model: String,
    pub effort: Option<String>,
    pub temperature: Option<f32>,
    pub acp_preset: Option<String>,
    pub approval_mode: StudioApprovalMode,
    pub status: StudioThreadStatus,
    pub active_tool: Option<String>,
    pub streaming_text: String,
    pub streaming_reasoning: String,
    pub entries: Vec<StudioChatEntry>,
    pub pending_approvals: Vec<StudioChatApproval>,
    pub pending_questions: Vec<StudioChatQuestion>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioNeedsReviewApproval {
    pub project_id: String,
    pub thread_id: Option<String>,
    pub job_id: Option<String>,
    pub session_id: String,
    pub role_id: String,
    pub request_id: String,
    pub tool_name: String,
    pub summary: String,
    pub effect: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioNeedsReviewQuestion {
    pub project_id: String,
    pub thread_id: Option<String>,
    pub job_id: Option<String>,
    pub session_id: String,
    pub role_id: String,
    pub request_id: String,
    pub questions: Vec<StudioChatQuestionPrompt>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioNeedsReviewChangeRequest {
    pub id: String,
    pub issue_key: String,
    pub title: String,
    pub status: String,
    pub attention_reason: Option<String>,
    pub execution_mode: String,
    pub review_round: u32,
    pub max_review_rounds: u32,
    pub reviewer_running: bool,
    pub last_review_verdict: Option<String>,
    pub last_review_summary: Option<String>,
    pub subtasks_completed: usize,
    pub subtasks_total: usize,
    pub files_changed: usize,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioNeedsReview {
    pub approvals: Vec<StudioNeedsReviewApproval>,
    pub questions: Vec<StudioNeedsReviewQuestion>,
    pub change_requests_in_review: Vec<String>,
    pub change_requests: Vec<StudioNeedsReviewChangeRequest>,
    pub permission_requests: Vec<meerai_store::StudioPermissionRequest>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioCompactReplaceResult {
    pub thread: StudioThread,
    pub memory_summary: Option<String>,
    pub memory_saved: bool,
}

const SCOPE_PREFIXES: [&str; 4] = [
    "Board · ",
    "Git Changes · ",
    "Change Requests · ",
    "Changes · ",
];
const DEFAULT_THREAD_TITLE: &str = "New session";
const MAX_PROVISIONAL_TITLE_CHARS: usize = 60;

pub(crate) fn extract_scope_prefix(title: &str) -> (&str, &str) {
    for prefix in SCOPE_PREFIXES {
        if let Some(rest) = title.strip_prefix(prefix) {
            return (prefix, rest);
        }
    }
    ("", title)
}

pub(crate) fn is_placeholder_thread_title(title: &str) -> bool {
    let (_, raw_body) = extract_scope_prefix(title);
    let body = raw_body.trim();
    if body.is_empty() {
        return true;
    }
    let lower = body.to_ascii_lowercase();
    if matches!(lower.as_str(), "new session" | "new chat") {
        return true;
    }
    for role in built_in_worker_roles() {
        let role_label = role.label.to_ascii_lowercase();
        if lower == role_label {
            return true;
        }
        if let Some(rest) = lower.strip_prefix(&role_label) {
            let suffix = rest.trim_start();
            if !suffix.is_empty()
                && rest.len() > suffix.len()
                && suffix.chars().all(|c| c.is_ascii_digit())
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn provisional_thread_title(prompt: &str) -> Option<String> {
    let line = prompt.lines().find(|line| !line.trim().is_empty())?;
    let mut title = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return None;
    }
    if title.chars().count() > MAX_PROVISIONAL_TITLE_CHARS {
        let end = title
            .char_indices()
            .nth(MAX_PROVISIONAL_TITLE_CHARS)
            .map_or(title.len(), |(idx, _)| idx);
        title.truncate(end);
        title = title.trim_end().to_string();
    }
    Some(title)
}

fn new_thread_id() -> Result<String, StudioError> {
    crate::ids::new_prefixed_id::<10>("sthr")
}

fn parse_approval_decision(
    decision: &str,
    scope: Option<&str>,
    reason: Option<&str>,
) -> Result<(ApprovalDecision, Option<GrantScope>), StudioError> {
    let parsed = match decision.trim().to_ascii_lowercase().as_str() {
        "accept" | "approve" => ApprovalDecision::Accept,
        "accept_for_session" | "acceptforsession" => ApprovalDecision::AcceptForSession,
        "decline" | "deny" => ApprovalDecision::Decline,
        "decline_with_reason" | "declinewithreason" => {
            ApprovalDecision::DeclineWithReason(reason.unwrap_or_default().trim().to_string())
        }
        "cancel" => ApprovalDecision::Cancel,
        other => {
            return Err(StudioError::InvalidInput(format!(
                "invalid approval decision '{other}'"
            )));
        }
    };
    let parsed_scope = match scope.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("once") => match parsed {
            ApprovalDecision::AcceptForSession => Some(GrantScope::Session),
            _ => None,
        },
        Some("turn") => Some(GrantScope::Turn),
        Some("session") => Some(GrantScope::Session),
        Some(other) => {
            return Err(StudioError::InvalidInput(format!(
                "invalid approval scope '{other}'"
            )));
        }
    };
    Ok((parsed, parsed_scope))
}

fn map_question_prompts(prompts: Vec<QuestionPrompt>) -> Vec<StudioChatQuestionPrompt> {
    prompts
        .into_iter()
        .map(|p| StudioChatQuestionPrompt {
            header: p.header,
            question: p.question,
            options: p
                .options
                .into_iter()
                .map(|o| StudioChatQuestionOption {
                    label: o.label,
                    description: o.description.unwrap_or_default(),
                })
                .collect(),
            multi_select: p.multiple,
        })
        .collect()
}

fn thread_status_from_session(status: SessionStatus) -> StudioThreadStatus {
    match status {
        SessionStatus::Idle => StudioThreadStatus::Idle,
        SessionStatus::Running => StudioThreadStatus::Running,
        SessionStatus::WaitingApproval => StudioThreadStatus::WaitingApproval,
        SessionStatus::WaitingQuestion => StudioThreadStatus::WaitingQuestion,
    }
}

fn role_label_for(role_id: &str) -> String {
    find_worker_role(role_id)
        .map(|r| r.label)
        .unwrap_or_else(|| role_id.to_string())
}

impl StudioEngine {
    fn resolve_worker_acp_preset(
        &self,
        project_id: &str,
        role_id: &str,
    ) -> Result<Option<String>, StudioError> {
        let saved = self
            .store()
            .studio()
            .get_worker_config(project_id, role_id)?;
        Ok(saved
            .and_then(|cfg| cfg.acp_preset)
            .map(|preset| preset.trim().to_string())
            .filter(|preset| !preset.is_empty()))
    }

    fn resolve_worker_approval_mode(
        &self,
        project_id: &str,
        role_id: &str,
    ) -> Result<StudioApprovalMode, StudioError> {
        let saved = self
            .store()
            .studio()
            .get_worker_config(project_id, role_id)?;
        if let Some(cfg) = saved {
            return Ok(cfg.approval_mode);
        }
        if let Some(spec) = find_worker_role(role_id)
            && let Ok(mode) = StudioApprovalMode::parse(&spec.default_approval_mode)
        {
            return Ok(mode);
        }
        if let Some(custom) = self
            .list_custom_roles(project_id)
            .ok()
            .and_then(|roles| roles.into_iter().find(|r| r.role_id == role_id))
            && let Ok(mode) = StudioApprovalMode::parse(&custom.approval_mode)
        {
            return Ok(mode);
        }
        Ok(StudioApprovalMode::Auto)
    }

    pub fn update_thread_role(
        &self,
        project_id: &str,
        thread_id: &str,
        role_id: &str,
    ) -> Result<StudioThread, StudioError> {
        let _ = self.get_project(project_id)?;
        let next_role = role_id.trim();
        let valid_built_in = find_worker_role(next_role).is_some();
        let valid_custom = !valid_built_in
            && self
                .list_custom_roles(project_id)?
                .iter()
                .any(|r| r.role_id == next_role);
        if !valid_built_in && !valid_custom {
            return Err(StudioError::InvalidInput(format!(
                "unknown worker role '{next_role}'"
            )));
        }
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        if thread.session_id.is_some() {
            return Err(StudioError::Conflict(
                "cannot change role on a thread with an active session".to_string(),
            ));
        }
        let kind = if next_role == "director" {
            StudioThreadKind::Director
        } else {
            StudioThreadKind::DirectWorker
        };
        let updated = self
            .store()
            .studio()
            .update_thread(
                thread_id,
                StudioThreadPatch {
                    kind: Some(kind),
                    role_id: Some(Some(next_role.to_string())),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        self.emit(StudioEvent::ThreadUpdated {
            project_id: project_id.to_string(),
            thread_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
            title: None,
        });
        Ok(updated)
    }

    pub fn list_threads(&self, project_id: &str) -> Result<Vec<StudioThread>, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(self.store().studio().list_threads(project_id)?)
    }

    pub fn ensure_default_thread(
        &self,
        project_id: &str,
        role_id: &str,
    ) -> Result<StudioThread, StudioError> {
        let _ = self.get_project(project_id)?;
        let kind = if role_id == "director" {
            StudioThreadKind::Director
        } else {
            StudioThreadKind::DirectWorker
        };
        let existing = self.store().studio().list_threads(project_id)?;
        if let Some(found) = existing.into_iter().find(|t| {
            t.status != StudioThreadStatus::Archived
                && t.kind == kind
                && t.role_id.as_deref() == Some(role_id)
        }) {
            return Ok(found);
        }
        let title = DEFAULT_THREAD_TITLE.to_string();
        let thread = self.store().studio().create_thread(NewStudioThread {
            id: new_thread_id()?,
            project_id: project_id.to_string(),
            kind,
            role_id: Some(role_id.to_string()),
            change_request_id: None,
            session_id: None,
            title: title.clone(),
            status: StudioThreadStatus::Idle,
            worktree_path: None,
        })?;
        self.emit(StudioEvent::ThreadUpdated {
            project_id: project_id.to_string(),
            thread_id: thread.id.clone(),
            status: thread.status.as_str().to_string(),
            title: Some(title),
        });
        Ok(thread)
    }

    pub fn create_thread(
        &self,
        project_id: &str,
        kind: StudioThreadKind,
        role_id: Option<&str>,
        change_request_id: Option<&str>,
        title: Option<&str>,
    ) -> Result<StudioThread, StudioError> {
        let _ = self.get_project(project_id)?;
        let resolved_role = role_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("director")
            .to_string();
        let resolved_title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| DEFAULT_THREAD_TITLE.to_string());
        let thread = self.store().studio().create_thread(NewStudioThread {
            id: new_thread_id()?,
            project_id: project_id.to_string(),
            kind,
            role_id: Some(resolved_role),
            change_request_id: change_request_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
            session_id: None,
            title: resolved_title.clone(),
            status: StudioThreadStatus::Idle,
            worktree_path: None,
        })?;
        self.emit(StudioEvent::ThreadUpdated {
            project_id: project_id.to_string(),
            thread_id: thread.id.clone(),
            status: thread.status.as_str().to_string(),
            title: Some(resolved_title),
        });
        Ok(thread)
    }

    pub async fn delete_thread(
        &self,
        project_id: &str,
        thread_id: &str,
    ) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let Some(thread) = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
        else {
            return Ok(false);
        };
        if let Some(sid_raw) = thread.session_id.as_deref() {
            let sid = SessionId::from_raw(sid_raw);
            if self.registry().has_session(&sid) {
                let _ = self.registry().close_and_wait_session(&sid).await;
            }
            self.unmark_session_forwarded(sid_raw);
            self.clear_migration_notice_session(sid_raw);
        }
        let deleted = self.store().studio().delete_thread(thread_id)?;
        if deleted {
            self.emit(StudioEvent::ThreadUpdated {
                project_id: project_id.to_string(),
                thread_id: thread_id.to_string(),
                status: "deleted".to_string(),
                title: None,
            });
        }
        Ok(deleted)
    }

    pub async fn compact_and_replace_thread(
        &self,
        project_id: &str,
        thread_id: &str,
        focus: Option<&str>,
    ) -> Result<StudioCompactReplaceResult, StudioError> {
        let project = self.get_project(project_id)?;
        let old_thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        let (prefix, display_title) = extract_scope_prefix(&old_thread.title);
        let prefix = prefix.to_string();
        let display_label = display_title.trim().to_string();
        let role_id = old_thread
            .role_id
            .clone()
            .unwrap_or_else(|| "director".to_string());
        let configured_acp = self.resolve_worker_acp_preset(project_id, &role_id)?;
        let existing_is_acp = old_thread.session_id.as_deref().is_some_and(|sid| {
            self.registry()
                .session_summary(&SessionId::from_raw(sid))
                .is_some_and(|summary| matches!(summary.backend, Backend::Acp { .. }))
        });
        if configured_acp.is_some() || existing_is_acp {
            return Err(StudioError::InvalidInput(
                "compaction is not supported for ACP threads".to_string(),
            ));
        }
        let root_str = old_thread
            .worktree_path
            .clone()
            .unwrap_or_else(|| project.root_path.clone());
        let root = PathBuf::from(&root_str);
        let mut policy = self.build_worker_session_policy(project_id, &role_id)?;
        crate::workers::attach_worktree_parent_read_root(
            &mut policy,
            &root,
            Path::new(&project.root_path),
        );
        let providers_snapshot = self.opener().providers_snapshot().await.ok();
        let resolved_llm = self.resolve_worker_llm_with_snapshot(
            project_id,
            &role_id,
            providers_snapshot.as_ref(),
        )?;

        let mut memory_summary: Option<String> = None;
        let mut memory_saved = false;
        if let Some(old_sid_raw) = old_thread.session_id.as_deref() {
            let old_sid = SessionId::from_raw(old_sid_raw);
            if !self.registry().has_session(&old_sid)
                && let Ok(opened) = self
                    .opener()
                    .open_studio_session(&old_sid, &root, policy.clone())
                    .await
            {
                let _ = self.registry().register_opened(opened);
            }
            let focus_owned = focus
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            if let Ok(found) = compact_session_and_extract_memory(
                self.registry(),
                self.opener(),
                &old_sid,
                focus_owned,
                (!display_label.is_empty()).then_some(display_label.as_str()),
            )
            .await
            {
                memory_summary = found;
            }
            if let Some(summary) = memory_summary.as_deref() {
                memory_saved = persist_handoff_memory(
                    self.opener(),
                    &project.root_path,
                    &old_sid,
                    &display_label,
                    summary,
                )
                .await;
            }
        }

        let created_opened = self
            .opener()
            .create_studio_session(&root, policy.clone())
            .await
            .map_err(|err| StudioError::Internal(err.to_string()))?;
        let new_sid = created_opened.session_id.clone();
        drop(created_opened);

        if let Some(summary) = memory_summary.as_deref() {
            seed_session_with_compaction_memory(self.opener(), &new_sid, summary)
                .await
                .map_err(|err| StudioError::Internal(err.to_string()))?;
        }

        let reopened = self
            .opener()
            .open_studio_session(&new_sid, &root, policy)
            .await
            .map_err(|err| StudioError::Internal(err.to_string()))?;
        let summary = self.registry().register_opened(reopened);
        self.configure_opened_chat_session(
            project_id,
            &summary.session_id,
            &role_id,
            &resolved_llm,
            providers_snapshot.as_ref(),
        )?;

        let new_title = format!("{prefix}{DEFAULT_THREAD_TITLE}");
        let new_thread = self.store().studio().create_thread(NewStudioThread {
            id: new_thread_id()?,
            project_id: project_id.to_string(),
            kind: old_thread.kind,
            role_id: Some(role_id),
            change_request_id: old_thread.change_request_id.clone(),
            session_id: Some(summary.session_id.to_string()),
            title: new_title.clone(),
            status: StudioThreadStatus::Idle,
            worktree_path: old_thread.worktree_path.clone(),
        })?;
        self.spawn_thread_event_forwarder(
            project_id.to_string(),
            new_thread.id.clone(),
            summary.session_id,
        );
        self.emit(StudioEvent::ThreadUpdated {
            project_id: project_id.to_string(),
            thread_id: new_thread.id.clone(),
            status: new_thread.status.as_str().to_string(),
            title: Some(new_title),
        });

        let _ = self.delete_thread(project_id, thread_id).await?;
        Ok(StudioCompactReplaceResult {
            thread: new_thread,
            memory_summary,
            memory_saved,
        })
    }

    fn spawn_thread_event_forwarder(
        &self,
        project_id: String,
        thread_id: String,
        session_id: SessionId,
    ) {
        if !self.mark_session_forwarded(session_id.as_str()) {
            return;
        }
        let engine = self.clone();
        let mut rx = engine.registry().subscribe_agent_events();
        let mut reg_rx = match engine.registry().subscribe(None) {
            meerai_host::SubscribeResult::Replay { rx, .. }
            | meerai_host::SubscribeResult::ResyncRequired { rx, .. } => rx,
        };
        tokio::spawn(async move {
            let sync_status = |next_status: StudioThreadStatus| {
                if let Ok(Some(thread)) = engine.store().studio().get_thread(&thread_id)
                    && thread.status != next_status
                {
                    let _ = engine.store().studio().update_thread(
                        &thread_id,
                        StudioThreadPatch {
                            status: Some(next_status),
                            ..Default::default()
                        },
                    );
                    engine.emit(StudioEvent::ThreadUpdated {
                        project_id: project_id.clone(),
                        thread_id: thread_id.clone(),
                        status: next_status.as_str().to_string(),
                        title: None,
                    });
                }
            };
            loop {
                let (ev_sid, event) = tokio::select! {
                    msg = rx.recv() => match msg {
                        Ok(item) => item,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let Some(summary) = engine.registry().session_summary(&session_id) else {
                                break;
                            };
                            sync_status(thread_status_from_session(summary.status));
                            continue;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    },
                    reg = reg_rx.recv() => match reg {
                        Ok(ev)
                            if matches!(
                                &ev.kind,
                                meerai_host::RegistryEventKind::SessionClosed { session_id: closed_id, .. }
                                if closed_id == &session_id
                            ) =>
                        {
                            break;
                        }
                        Ok(_) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let Some(summary) = engine.registry().session_summary(&session_id) else {
                                break;
                            };
                            sync_status(thread_status_from_session(summary.status));
                            continue;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    },
                };
                if ev_sid != session_id {
                    continue;
                }
                match event {
                    AgentEvent::ItemDelta {
                        delta: ItemDelta::AgentText(text),
                        ..
                    } => {
                        engine.emit(StudioEvent::ChatDelta {
                            project_id: project_id.clone(),
                            thread_id: thread_id.clone(),
                            session_id: session_id.to_string(),
                            kind: "text".to_string(),
                            text,
                        });
                    }
                    AgentEvent::ItemDelta {
                        delta: ItemDelta::ReasoningSummary(text),
                        ..
                    } => {
                        engine.emit(StudioEvent::ChatDelta {
                            project_id: project_id.clone(),
                            thread_id: thread_id.clone(),
                            session_id: session_id.to_string(),
                            kind: "reasoning".to_string(),
                            text,
                        });
                    }
                    AgentEvent::ItemStarted {
                        item: meerai_agents::SessionItem::ToolCall { name, .. },
                        ..
                    } => {
                        engine.emit(StudioEvent::ChatToolCall {
                            project_id: project_id.clone(),
                            thread_id: thread_id.clone(),
                            session_id: session_id.to_string(),
                            tool_name: name,
                            status: "running".to_string(),
                        });
                    }
                    AgentEvent::ItemStarted {
                        item:
                            meerai_agents::SessionItem::SubagentRun {
                                id,
                                name,
                                agent,
                                status,
                                steps_used,
                                max_steps,
                                est_cost_usd,
                                active_tool,
                                ..
                            },
                    }
                    | AgentEvent::ItemCompleted {
                        item:
                            meerai_agents::SessionItem::SubagentRun {
                                id,
                                name,
                                agent,
                                status,
                                steps_used,
                                max_steps,
                                est_cost_usd,
                                active_tool,
                                ..
                            },
                    } => {
                        engine.emit(StudioEvent::ChatSubagentUpdated {
                            project_id: project_id.clone(),
                            thread_id: thread_id.clone(),
                            session_id: session_id.to_string(),
                            item_id: id.to_string(),
                            agent,
                            name,
                            status: format!("{status:?}").to_ascii_lowercase(),
                            steps_used,
                            max_steps,
                            active_tool,
                            est_cost_usd,
                        });
                    }
                    AgentEvent::ItemDelta {
                        item_id,
                        delta:
                            ItemDelta::SubagentProgress {
                                steps_used,
                                max_steps,
                                est_cost_usd,
                                active_tool,
                                ..
                            },
                    } => {
                        engine.emit(StudioEvent::ChatSubagentUpdated {
                            project_id: project_id.clone(),
                            thread_id: thread_id.clone(),
                            session_id: session_id.to_string(),
                            item_id: item_id.to_string(),
                            agent: String::new(),
                            name: None,
                            status: "running".to_string(),
                            steps_used,
                            max_steps,
                            active_tool,
                            est_cost_usd,
                        });
                    }
                    AgentEvent::ApprovalRequested { request } => {
                        let is_acp = engine
                            .registry()
                            .session_summary(&session_id)
                            .is_some_and(|s| matches!(s.backend, Backend::Acp { .. }));
                        if is_acp
                            && let Ok(Some(thread)) = engine.store().studio().get_thread(&thread_id)
                        {
                            let role_id = thread.role_id.as_deref().unwrap_or("director");
                            let mode = engine
                                .resolve_worker_approval_mode(&project_id, role_id)
                                .unwrap_or(StudioApprovalMode::Ask);
                            let root =
                                thread
                                    .worktree_path
                                    .as_deref()
                                    .map(PathBuf::from)
                                    .or_else(|| {
                                        engine
                                            .get_project(&project_id)
                                            .ok()
                                            .map(|p| PathBuf::from(p.root_path))
                                    });
                            if mode == StudioApprovalMode::Auto
                                && let Some(root) = root
                                && crate::workers::acp_permission_paths_within_root(
                                    &request.preview.detail,
                                    &root,
                                )
                            {
                                let _ = engine.registry().decide_approval(
                                    &session_id,
                                    request.request_id,
                                    ApprovalDecision::AcceptForSession,
                                    None,
                                );
                                continue;
                            }
                        }
                        let _ = engine.store().studio().update_thread(
                            &thread_id,
                            StudioThreadPatch {
                                status: Some(StudioThreadStatus::WaitingApproval),
                                ..Default::default()
                            },
                        );
                        engine.emit(StudioEvent::ApprovalRequested {
                            project_id: project_id.clone(),
                            thread_id: Some(thread_id.clone()),
                            job_id: None,
                            session_id: session_id.to_string(),
                            request_id: request.request_id.to_string(),
                            tool_name: request.preview.title,
                            summary: request.preview.detail,
                            effect: request.effect.map(|e| effect_label(e).to_string()),
                        });
                        engine.emit(StudioEvent::ThreadUpdated {
                            project_id: project_id.clone(),
                            thread_id: thread_id.clone(),
                            status: StudioThreadStatus::WaitingApproval.as_str().to_string(),
                            title: None,
                        });
                    }
                    AgentEvent::QuestionAsked { request } => {
                        let _ = engine.store().studio().update_thread(
                            &thread_id,
                            StudioThreadPatch {
                                status: Some(StudioThreadStatus::WaitingQuestion),
                                ..Default::default()
                            },
                        );
                        engine.emit(StudioEvent::QuestionRequested {
                            project_id: project_id.clone(),
                            thread_id: Some(thread_id.clone()),
                            job_id: None,
                            session_id: session_id.to_string(),
                            request_id: request.request_id.to_string(),
                        });
                        engine.emit(StudioEvent::ThreadUpdated {
                            project_id: project_id.clone(),
                            thread_id: thread_id.clone(),
                            status: StudioThreadStatus::WaitingQuestion.as_str().to_string(),
                            title: None,
                        });
                    }
                    AgentEvent::TitleUpdated { title } => {
                        let trimmed = title.trim();
                        if !trimmed.is_empty()
                            && let Ok(Some(thread)) = engine.store().studio().get_thread(&thread_id)
                        {
                            let (prefix, _) = extract_scope_prefix(&thread.title);
                            let next_title = format!("{prefix}{trimmed}");
                            let _ = engine.store().studio().update_thread(
                                &thread_id,
                                StudioThreadPatch {
                                    title: Some(next_title.clone()),
                                    ..Default::default()
                                },
                            );
                            engine.emit(StudioEvent::ThreadUpdated {
                                project_id: project_id.clone(),
                                thread_id: thread_id.clone(),
                                status: thread.status.as_str().to_string(),
                                title: Some(next_title),
                            });
                        }
                    }
                    AgentEvent::TurnCompleted { .. } | AgentEvent::Error { .. } => {
                        let _ = engine.store().studio().update_thread(
                            &thread_id,
                            StudioThreadPatch {
                                status: Some(StudioThreadStatus::Idle),
                                ..Default::default()
                            },
                        );
                        engine.emit(StudioEvent::ThreadUpdated {
                            project_id: project_id.clone(),
                            thread_id: thread_id.clone(),
                            status: StudioThreadStatus::Idle.as_str().to_string(),
                            title: None,
                        });
                    }
                    _ => {}
                }
            }
            if let Ok(Some(thread)) = engine.store().studio().get_thread(&thread_id)
                && matches!(
                    thread.status,
                    StudioThreadStatus::Running
                        | StudioThreadStatus::WaitingApproval
                        | StudioThreadStatus::WaitingQuestion
                )
            {
                sync_status(StudioThreadStatus::Idle);
            }
            engine.unmark_session_forwarded(session_id.as_str());
        });
    }

    async fn ensure_thread_session_open(
        &self,
        project_id: &str,
        thread: &StudioThread,
        resolved_llm: &ResolvedStudioWorkerLlm,
        providers_snapshot: Option<&HostProvidersSnapshot>,
    ) -> Result<SessionId, StudioError> {
        let project = self.get_project(project_id)?;
        let role_id = thread.role_id.as_deref().unwrap_or("director");
        let desired_acp = self.resolve_worker_acp_preset(project_id, role_id)?;
        let matches_desired_backend = |backend: &Backend| match (&desired_acp, backend) {
            (Some(want), Backend::Acp { preset, .. }) => preset == want,
            (None, Backend::Native) => true,
            _ => false,
        };
        if let Some(sid_raw) = thread.session_id.as_deref() {
            let sid = SessionId::from_raw(sid_raw);
            if self.registry().has_session(&sid) {
                let backend_ok = self
                    .registry()
                    .session_summary(&sid)
                    .is_some_and(|s| matches_desired_backend(&s.backend));
                if backend_ok {
                    self.spawn_thread_event_forwarder(
                        project_id.to_string(),
                        thread.id.clone(),
                        sid.clone(),
                    );
                    return Ok(sid);
                }
                let _ = self.registry().close_and_wait_session(&sid).await;
                self.unmark_session_forwarded(sid_raw);
            } else {
                let root = PathBuf::from(
                    thread
                        .worktree_path
                        .as_deref()
                        .unwrap_or(&project.root_path),
                );
                let mut policy = self.build_worker_session_policy(project_id, role_id)?;
                crate::workers::attach_worktree_parent_read_root(
                    &mut policy,
                    &root,
                    Path::new(&project.root_path),
                );
                if let Ok(opened) = self.opener().open_studio_session(&sid, &root, policy).await {
                    if matches_desired_backend(&opened.backend) {
                        let is_native = matches!(&opened.backend, Backend::Native);
                        let summary = self.registry().register_opened(opened);
                        if is_native {
                            let _ = self.apply_resolved_llm_to_session(
                                &summary.session_id,
                                resolved_llm,
                                providers_snapshot,
                            );
                        }
                        self.spawn_thread_event_forwarder(
                            project_id.to_string(),
                            thread.id.clone(),
                            summary.session_id.clone(),
                        );
                        return Ok(summary.session_id);
                    }
                    let _ = opened.cmd_tx.send(meerai_agents::AgentCommand::Quit);
                }
            }
        }
        let sid = self
            .open_configured_chat_session(
                project_id,
                thread
                    .worktree_path
                    .as_deref()
                    .unwrap_or(&project.root_path),
                role_id,
                resolved_llm,
                providers_snapshot,
            )
            .await?;
        let _ = self.store().studio().update_thread(
            &thread.id,
            StudioThreadPatch {
                session_id: Some(Some(sid.to_string())),
                ..Default::default()
            },
        );
        self.spawn_thread_event_forwarder(project_id.to_string(), thread.id.clone(), sid.clone());
        Ok(sid)
    }

    fn build_state_from_registry(
        &self,
        project_id: &str,
        thread_id: Option<String>,
        session_id: &SessionId,
        role_id: String,
    ) -> Option<StudioChatState> {
        let detail = self.registry().session_detail(session_id)?;
        let role_label = role_label_for(&role_id);
        let entries = detail
            .entries
            .into_iter()
            .filter_map(|entry| map_live_entry(entry, &role_id))
            .collect();
        let pending_approvals = detail
            .pending_approvals
            .into_iter()
            .map(|req| StudioChatApproval {
                request_id: req.request_id.to_string(),
                tool_name: req.preview.title,
                summary: req.preview.detail,
                effect: req.effect.map(|e| effect_label(e).to_string()),
            })
            .collect();
        let pending_questions = detail
            .pending_questions
            .into_iter()
            .map(|req| StudioChatQuestion {
                request_id: req.request_id.to_string(),
                questions: map_question_prompts(req.questions),
            })
            .collect();
        let status = thread_status_from_session(detail.summary.status);
        let approval_mode = match detail.summary.approval_mode {
            ApprovalMode::Plan => StudioApprovalMode::Plan,
            ApprovalMode::Ask => StudioApprovalMode::Ask,
            ApprovalMode::Auto => StudioApprovalMode::Auto,
        };
        Some(StudioChatState {
            project_id: project_id.to_string(),
            thread_id,
            session_id: Some(session_id.to_string()),
            role_id,
            role_label,
            provider: detail.summary.provider,
            model: detail.summary.model,
            effort: detail.summary.effort.map(|e| e.label().to_string()),
            temperature: detail
                .summary
                .temperature
                .and_then(meerai_common::settings::Temperature::effective),
            acp_preset: match detail.summary.backend {
                Backend::Acp { preset, .. } => Some(preset),
                Backend::Native => None,
            },
            approval_mode,
            status,
            active_tool: detail.summary.active_tool,
            streaming_text: detail.streaming_text,
            streaming_reasoning: detail.streaming_reasoning,
            entries,
            pending_approvals,
            pending_questions,
            error: None,
        })
    }

    pub async fn get_thread_state(
        &self,
        project_id: &str,
        thread_id: &str,
    ) -> Result<StudioChatState, StudioError> {
        let project = self.get_project(project_id)?;
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        let role_id = thread
            .role_id
            .clone()
            .unwrap_or_else(|| "director".to_string());
        if let Some(sid_raw) = thread.session_id.as_deref() {
            let sid = SessionId::from_raw(sid_raw);
            if !self.registry().has_session(&sid)
                && let Ok(mut policy) = self.build_worker_session_policy(project_id, &role_id)
            {
                let root = PathBuf::from(
                    thread
                        .worktree_path
                        .as_deref()
                        .unwrap_or(&project.root_path),
                );
                crate::workers::attach_worktree_parent_read_root(
                    &mut policy,
                    &root,
                    Path::new(&project.root_path),
                );
                if let Ok(opened) = self.opener().open_studio_session(&sid, &root, policy).await {
                    let _ = self.registry().register_opened(opened);
                    self.spawn_thread_event_forwarder(
                        project_id.to_string(),
                        thread.id.clone(),
                        sid.clone(),
                    );
                }
            }
            if let Some(state) = self.build_state_from_registry(
                project_id,
                Some(thread.id.clone()),
                &sid,
                role_id.clone(),
            ) {
                return Ok(state);
            }
        }
        let acp_preset = self.resolve_worker_acp_preset(project_id, &role_id)?;
        let (provider, model, effort) = if let Some(preset) = acp_preset.as_deref() {
            (
                Some(format!("acp:{preset}")),
                Some(preset.to_string()),
                None,
            )
        } else {
            self.resolve_effective_worker_llm(project_id, &role_id)?
        };
        let approval_mode = self.resolve_worker_approval_mode(project_id, &role_id)?;
        Ok(StudioChatState {
            project_id: project_id.to_string(),
            thread_id: Some(thread.id),
            session_id: thread.session_id,
            role_id: role_id.clone(),
            role_label: role_label_for(&role_id),
            provider: provider.unwrap_or_default(),
            model: model.unwrap_or_default(),
            effort,
            temperature: None,
            acp_preset,
            approval_mode,
            status: thread.status,
            active_tool: None,
            streaming_text: String::new(),
            streaming_reasoning: String::new(),
            entries: Vec::new(),
            pending_approvals: Vec::new(),
            pending_questions: Vec::new(),
            error: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_director_turn_prompt(
        &self,
        project_id: &str,
        session_id: &SessionId,
        role_id: &str,
        trimmed_prompt: &str,
        display_owned: Option<String>,
    ) -> (String, Option<String>, Option<(u32, u32)>) {
        if role_id != "director" {
            return (trimmed_prompt.to_string(), display_owned, None);
        }
        let Ok(report) = self.check_project_migration(project_id) else {
            return (trimmed_prompt.to_string(), display_owned, None);
        };
        let migration_key = (report.to_version, report.to_template_version.unwrap_or(0));
        if report.up_to_date
            || self.has_notified_migration_version(
                session_id.as_str(),
                migration_key.0,
                migration_key.1,
            )
        {
            return (trimmed_prompt.to_string(), display_owned, None);
        }
        let Some(notice) = crate::migrate::format_director_migration_notice(&report) else {
            return (trimmed_prompt.to_string(), display_owned, None);
        };
        let effective_prompt = if trimmed_prompt.is_empty() {
            notice
        } else {
            format!("{notice}\n\n{trimmed_prompt}")
        };
        let effective_display = display_owned
            .or_else(|| (!trimmed_prompt.is_empty()).then(|| trimmed_prompt.to_string()))
            .or_else(|| Some("Attached context".to_string()));
        (effective_prompt, effective_display, Some(migration_key))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_thread_prompt(
        &self,
        project_id: &str,
        thread_id: &str,
        prompt: &str,
        display: Option<&str>,
        provider_override: Option<&str>,
        model_override: Option<&str>,
        effort_override: Option<&str>,
        attachments: Vec<meerai_host::PromptAttachment>,
    ) -> Result<StudioChatState, StudioError> {
        let trimmed_prompt = prompt.trim();
        if trimmed_prompt.is_empty() && attachments.is_empty() {
            return Err(StudioError::InvalidInput(
                "prompt must not be empty".to_string(),
            ));
        }
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        let role_id = thread
            .role_id
            .clone()
            .unwrap_or_else(|| "director".to_string());
        let remaining_budget = self.check_worker_budget(project_id, &role_id, 0.0)?;
        let providers_snapshot = self.opener().providers_snapshot().await.ok();
        let base_llm = self.resolve_worker_llm_with_snapshot(
            project_id,
            &role_id,
            providers_snapshot.as_ref(),
        )?;
        let explicit_provider = provider_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(canonical_provider_id);
        let explicit_model = model_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let explicit_effort = effort_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let mut resolved_llm = base_llm;
        if let Some(p) = explicit_provider.clone() {
            let same_provider = resolved_llm
                .provider
                .as_deref()
                .is_some_and(|bp| canonical_provider_id(bp) == p);
            resolved_llm.provider = Some(p.clone());
            if explicit_model.is_none() && !same_provider {
                resolved_llm.model = providers_snapshot
                    .as_ref()
                    .and_then(|snap| provider_default_model_from_snapshot(snap, &p));
            }
        }
        if let Some(m) = explicit_model.clone() {
            resolved_llm.model = Some(m);
        }
        if let Some(e) = explicit_effort.clone() {
            resolved_llm.effort = Some(e);
        }

        let session_id = self
            .ensure_thread_session_open(
                project_id,
                &thread,
                &resolved_llm,
                providers_snapshot.as_ref(),
            )
            .await?;

        self.set_chat_session(project_id, session_id.clone(), role_id.clone());

        let is_acp = self
            .registry()
            .session_summary(&session_id)
            .is_some_and(|summary| matches!(summary.backend, Backend::Acp { .. }));
        if !is_acp {
            if (explicit_model.is_some() || explicit_provider.is_some())
                && let Some(summary) = self.registry().session_summary(&session_id)
                && summary.status == SessionStatus::Idle
            {
                let summary_provider = canonical_provider_id(&summary.provider);
                let provider_id = explicit_provider
                    .as_deref()
                    .unwrap_or(summary_provider.as_str());
                let model_opt = explicit_model
                    .clone()
                    .or_else(|| {
                        (provider_id == summary_provider && !summary.model.trim().is_empty())
                            .then(|| summary.model.clone())
                    })
                    .or_else(|| {
                        providers_snapshot.as_ref().and_then(|snap| {
                            provider_default_model_from_snapshot(snap, provider_id)
                        })
                    });
                if let Some(model_id) = model_opt
                    && (summary.model != model_id || summary_provider != provider_id)
                    && let Ok(resolved) = self
                        .opener()
                        .resolve_model_selection(provider_id, &model_id)
                {
                    let effort = explicit_effort.as_deref().and_then(parse_effort_level);
                    let _ = self.registry().set_model(
                        &session_id,
                        resolved.provider,
                        resolved.display_model,
                        resolved.command_model,
                        resolved.context_window_tokens,
                        ModelSampling {
                            effort,
                            effort_levels: resolved.effort_levels,
                            temperature: None,
                        },
                    );
                }
            } else if let Some(effort) = explicit_effort.as_deref().and_then(parse_effort_level) {
                let _ = self
                    .registry()
                    .set_sampling(&session_id, Some(effort), None);
            }

            let _ = self
                .registry()
                .set_budget(&session_id, None, remaining_budget);
        }
        let display_owned = display
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let title_source = if let Some(d) = display_owned.as_deref() {
            d.to_string()
        } else if !trimmed_prompt.is_empty() {
            trimmed_prompt.to_string()
        } else {
            attachments
                .first()
                .map(|item| item.path.clone())
                .unwrap_or_default()
        };
        let (effective_prompt, effective_display, mark_migration_version) = if is_acp {
            let has_prior_entries = self
                .registry()
                .session_detail(&session_id)
                .is_some_and(|detail| !detail.entries.is_empty());
            let prompt_with_role = if !has_prior_entries {
                let instructions = self
                    .resolve_acp_role_prompt(project_id, &role_id)
                    .unwrap_or_default();
                if instructions.trim().is_empty() {
                    trimmed_prompt.to_string()
                } else {
                    format!(
                        "[Studio Worker Role & Project Instructions]\n{}\n\n[Task]\n{}",
                        instructions.trim(),
                        trimmed_prompt
                    )
                }
            } else {
                trimmed_prompt.to_string()
            };
            let display_text = display_owned
                .or_else(|| (!trimmed_prompt.is_empty()).then(|| trimmed_prompt.to_string()))
                .or_else(|| Some("Attached context".to_string()));
            (prompt_with_role, display_text, None)
        } else {
            self.prepare_director_turn_prompt(
                project_id,
                &session_id,
                &role_id,
                trimmed_prompt,
                display_owned,
            )
        };
        self.registry()
            .submit_prompt_with_attachments(
                &session_id,
                effective_prompt,
                effective_display,
                attachments,
            )
            .map_err(|err| StudioError::Conflict(err.to_string()))?;
        if let Some((to_schema_version, to_template_version)) = mark_migration_version {
            self.mark_migration_notified(
                session_id.as_str(),
                to_schema_version,
                to_template_version,
            );
        }
        let provisional_title = if is_placeholder_thread_title(&thread.title) {
            provisional_thread_title(&title_source).map(|provisional| {
                let (prefix, _) = extract_scope_prefix(&thread.title);
                format!("{prefix}{provisional}")
            })
        } else {
            None
        };
        let _ = self.store().studio().update_thread(
            &thread.id,
            StudioThreadPatch {
                title: provisional_title.clone(),
                status: Some(StudioThreadStatus::Running),
                ..Default::default()
            },
        );
        self.emit(StudioEvent::ThreadUpdated {
            project_id: project_id.to_string(),
            thread_id: thread.id.clone(),
            status: StudioThreadStatus::Running.as_str().to_string(),
            title: provisional_title,
        });
        self.get_thread_state(project_id, &thread.id).await
    }

    pub fn cancel_thread(&self, project_id: &str, thread_id: &str) -> Result<(), StudioError> {
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        if let Some(sid) = thread.session_id.as_deref() {
            let _ = self.registry().cancel_turn(&SessionId::from_raw(sid));
        }
        let _ = self.store().studio().update_thread(
            thread_id,
            StudioThreadPatch {
                status: Some(StudioThreadStatus::Idle),
                ..Default::default()
            },
        );
        self.emit(StudioEvent::ThreadUpdated {
            project_id: project_id.to_string(),
            thread_id: thread_id.to_string(),
            status: StudioThreadStatus::Idle.as_str().to_string(),
            title: None,
        });
        Ok(())
    }

    pub fn approve_thread(
        &self,
        project_id: &str,
        thread_id: &str,
        request_id: &str,
        decision: &str,
        scope: Option<&str>,
        reason: Option<&str>,
    ) -> Result<(), StudioError> {
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        let Some(sid_raw) = thread.session_id.as_deref() else {
            return Err(StudioError::NotFound("thread session".to_string()));
        };
        let (parsed, parsed_scope) = parse_approval_decision(decision, scope, reason)?;
        self.registry()
            .decide_approval(
                &SessionId::from_raw(sid_raw),
                RequestId::from_raw(request_id),
                parsed,
                parsed_scope,
            )
            .map_err(|err| StudioError::Conflict(err.to_string()))?;
        if let Some(summary) = self
            .registry()
            .session_summary(&SessionId::from_raw(sid_raw))
        {
            let next_status = thread_status_from_session(summary.status);
            let _ = self.store().studio().update_thread(
                thread_id,
                StudioThreadPatch {
                    status: Some(next_status),
                    ..Default::default()
                },
            );
            self.emit(StudioEvent::ThreadUpdated {
                project_id: project_id.to_string(),
                thread_id: thread_id.to_string(),
                status: next_status.as_str().to_string(),
                title: None,
            });
        }
        self.emit(StudioEvent::ApprovalResolved {
            project_id: project_id.to_string(),
            thread_id: Some(thread_id.to_string()),
            session_id: sid_raw.to_string(),
            request_id: request_id.to_string(),
        });
        Ok(())
    }

    pub fn answer_thread_question(
        &self,
        project_id: &str,
        thread_id: &str,
        request_id: &str,
        answers: Vec<QuestionAnswer>,
        cancel: bool,
    ) -> Result<(), StudioError> {
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        let Some(sid_raw) = thread.session_id.as_deref() else {
            return Err(StudioError::NotFound("thread session".to_string()));
        };
        self.registry()
            .answer_question(
                &SessionId::from_raw(sid_raw),
                RequestId::from_raw(request_id),
                (!cancel).then_some(answers),
            )
            .map_err(|err| StudioError::Conflict(err.to_string()))?;
        if let Some(summary) = self
            .registry()
            .session_summary(&SessionId::from_raw(sid_raw))
        {
            let next_status = thread_status_from_session(summary.status);
            let _ = self.store().studio().update_thread(
                thread_id,
                StudioThreadPatch {
                    status: Some(next_status),
                    ..Default::default()
                },
            );
            self.emit(StudioEvent::ThreadUpdated {
                project_id: project_id.to_string(),
                thread_id: thread_id.to_string(),
                status: next_status.as_str().to_string(),
                title: None,
            });
        }
        self.emit(StudioEvent::QuestionResolved {
            project_id: project_id.to_string(),
            thread_id: Some(thread_id.to_string()),
            session_id: sid_raw.to_string(),
            request_id: request_id.to_string(),
        });
        Ok(())
    }

    pub fn approve_session(
        &self,
        project_id: &str,
        session_id: &str,
        request_id: &str,
        decision: &str,
        scope: Option<&str>,
        reason: Option<&str>,
    ) -> Result<(), StudioError> {
        let _ = self.get_project(project_id)?;
        let (parsed, parsed_scope) = parse_approval_decision(decision, scope, reason)?;
        self.registry()
            .decide_approval(
                &SessionId::from_raw(session_id),
                RequestId::from_raw(request_id),
                parsed,
                parsed_scope,
            )
            .map_err(|err| StudioError::Conflict(err.to_string()))?;
        let thread_id = self
            .store()
            .studio()
            .find_thread_by_session(session_id)
            .ok()
            .flatten()
            .filter(|t| t.project_id == project_id)
            .map(|t| t.id);
        if let Some(ref tid) = thread_id
            && let Some(summary) = self
                .registry()
                .session_summary(&SessionId::from_raw(session_id))
        {
            let next_status = thread_status_from_session(summary.status);
            let _ = self.store().studio().update_thread(
                tid,
                StudioThreadPatch {
                    status: Some(next_status),
                    ..Default::default()
                },
            );
            self.emit(StudioEvent::ThreadUpdated {
                project_id: project_id.to_string(),
                thread_id: tid.clone(),
                status: next_status.as_str().to_string(),
                title: None,
            });
        }
        self.emit(StudioEvent::ApprovalResolved {
            project_id: project_id.to_string(),
            thread_id,
            session_id: session_id.to_string(),
            request_id: request_id.to_string(),
        });
        Ok(())
    }

    pub fn answer_session_question(
        &self,
        project_id: &str,
        session_id: &str,
        request_id: &str,
        answers: Vec<QuestionAnswer>,
        cancel: bool,
    ) -> Result<(), StudioError> {
        let _ = self.get_project(project_id)?;
        self.registry()
            .answer_question(
                &SessionId::from_raw(session_id),
                RequestId::from_raw(request_id),
                (!cancel).then_some(answers),
            )
            .map_err(|err| StudioError::Conflict(err.to_string()))?;
        let thread_id = self
            .store()
            .studio()
            .find_thread_by_session(session_id)
            .ok()
            .flatten()
            .filter(|t| t.project_id == project_id)
            .map(|t| t.id);
        if let Some(ref tid) = thread_id
            && let Some(summary) = self
                .registry()
                .session_summary(&SessionId::from_raw(session_id))
        {
            let next_status = thread_status_from_session(summary.status);
            let _ = self.store().studio().update_thread(
                tid,
                StudioThreadPatch {
                    status: Some(next_status),
                    ..Default::default()
                },
            );
            self.emit(StudioEvent::ThreadUpdated {
                project_id: project_id.to_string(),
                thread_id: tid.clone(),
                status: next_status.as_str().to_string(),
                title: None,
            });
        }
        self.emit(StudioEvent::QuestionResolved {
            project_id: project_id.to_string(),
            thread_id,
            session_id: session_id.to_string(),
            request_id: request_id.to_string(),
        });
        Ok(())
    }

    pub fn list_needs_review(&self, project_id: &str) -> Result<StudioNeedsReview, StudioError> {
        let _ = self.get_project(project_id)?;
        let mut out = StudioNeedsReview::default();
        let mut seen_sessions = std::collections::HashSet::new();

        for thread in self.store().studio().list_threads(project_id)? {
            let Some(sid_raw) = thread.session_id else {
                continue;
            };
            if !seen_sessions.insert(sid_raw.clone()) {
                continue;
            }
            let sid = SessionId::from_raw(&sid_raw);
            let Some(detail) = self.registry().session_detail(&sid) else {
                continue;
            };
            let role_id = thread.role_id.unwrap_or_else(|| "director".to_string());
            for req in detail.pending_approvals {
                out.approvals.push(StudioNeedsReviewApproval {
                    project_id: project_id.to_string(),
                    thread_id: Some(thread.id.clone()),
                    job_id: None,
                    session_id: sid_raw.clone(),
                    role_id: role_id.clone(),
                    request_id: req.request_id.to_string(),
                    tool_name: req.preview.title,
                    summary: req.preview.detail,
                    effect: req.effect.map(|e| effect_label(e).to_string()),
                });
            }
            for req in detail.pending_questions {
                out.questions.push(StudioNeedsReviewQuestion {
                    project_id: project_id.to_string(),
                    thread_id: Some(thread.id.clone()),
                    job_id: None,
                    session_id: sid_raw.clone(),
                    role_id: role_id.clone(),
                    request_id: req.request_id.to_string(),
                    questions: map_question_prompts(req.questions),
                });
            }
        }

        for job in self.store().studio().list_jobs(project_id, 50)? {
            let Some(sid_raw) = serde_json::from_str::<serde_json::Value>(&job.params_json)
                .ok()
                .and_then(|v| {
                    v.get("sessionId")
                        .and_then(|s| s.as_str())
                        .map(String::from)
                })
            else {
                continue;
            };
            if !seen_sessions.insert(sid_raw.clone()) {
                continue;
            }
            let sid = SessionId::from_raw(&sid_raw);
            let Some(detail) = self.registry().session_detail(&sid) else {
                continue;
            };
            for req in detail.pending_approvals {
                out.approvals.push(StudioNeedsReviewApproval {
                    project_id: project_id.to_string(),
                    thread_id: None,
                    job_id: Some(job.id.clone()),
                    session_id: sid_raw.clone(),
                    role_id: job.worker_role.clone(),
                    request_id: req.request_id.to_string(),
                    tool_name: req.preview.title,
                    summary: req.preview.detail,
                    effect: req.effect.map(|e| effect_label(e).to_string()),
                });
            }
            for req in detail.pending_questions {
                out.questions.push(StudioNeedsReviewQuestion {
                    project_id: project_id.to_string(),
                    thread_id: None,
                    job_id: Some(job.id.clone()),
                    session_id: sid_raw.clone(),
                    role_id: job.worker_role.clone(),
                    request_id: req.request_id.to_string(),
                    questions: map_question_prompts(req.questions),
                });
            }
        }

        let policy = self
            .get_project_automation_policy(project_id)
            .unwrap_or_default();
        let in_review_crs = self.list_change_requests(
            project_id,
            None,
            Some(crate::board_store::StudioChangeRequestStatus::InReview),
        )?;
        out.change_requests_in_review = in_review_crs.iter().map(|cr| cr.id.clone()).collect();
        out.change_requests = in_review_crs
            .into_iter()
            .map(|cr| {
                let subtasks = self
                    .list_cr_subtasks(project_id, &cr.id)
                    .unwrap_or_default();
                let subtasks_total = subtasks.len();
                let subtasks_completed = subtasks
                    .iter()
                    .filter(|s| s.status == crate::board_store::StudioSubtaskStatus::Completed)
                    .count();
                let reviewer_running = subtasks.iter().any(|s| {
                    s.kind == crate::board_store::StudioSubtaskKind::Review
                        && s.status == crate::board_store::StudioSubtaskStatus::Running
                });
                let files_changed = self
                    .diff_change_request(project_id, &cr.id, false)
                    .map(|d| d.files_changed)
                    .unwrap_or(0);
                StudioNeedsReviewChangeRequest {
                    id: cr.id,
                    issue_key: cr.issue_key,
                    title: cr.title,
                    status: cr.status.as_str().to_string(),
                    attention_reason: cr.attention_reason.map(|r| r.as_str().to_string()),
                    execution_mode: cr.execution_mode.as_str().to_string(),
                    review_round: cr.review_round,
                    max_review_rounds: policy.max_review_rounds,
                    reviewer_running,
                    last_review_verdict: cr.last_review_verdict.map(|v| v.as_str().to_string()),
                    last_review_summary: cr.last_review_summary,
                    subtasks_completed,
                    subtasks_total,
                    files_changed,
                    updated_at_ms: cr.updated_at_ms,
                }
            })
            .collect();
        out.permission_requests = self.list_permission_requests(project_id, true)?;
        Ok(out)
    }

    pub fn get_chat_state(&self, project_id: &str) -> Result<StudioChatState, StudioError> {
        let _ = self.get_project(project_id)?;
        if let Some((session_id, role_id)) = self.get_chat_session(project_id)
            && let Some(state) =
                self.build_state_from_registry(project_id, None, &session_id, role_id)
        {
            return Ok(state);
        }
        self.clear_chat_session(project_id);
        let role_id = "director".to_string();
        let acp_preset = self.resolve_worker_acp_preset(project_id, &role_id)?;
        let (provider, model, effort) = self.resolve_effective_worker_llm(project_id, &role_id)?;
        let approval_mode = self.resolve_worker_approval_mode(project_id, &role_id)?;
        Ok(StudioChatState {
            project_id: project_id.to_string(),
            thread_id: None,
            session_id: None,
            role_id: role_id.clone(),
            role_label: role_label_for(&role_id),
            provider: provider.unwrap_or_default(),
            model: model.unwrap_or_default(),
            effort,
            temperature: None,
            acp_preset,
            approval_mode,
            status: StudioThreadStatus::Idle,
            active_tool: None,
            streaming_text: String::new(),
            streaming_reasoning: String::new(),
            entries: Vec::new(),
            pending_approvals: Vec::new(),
            pending_questions: Vec::new(),
            error: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn send_chat_prompt(
        &self,
        project_id: &str,
        role_id: Option<&str>,
        prompt: &str,
        display: Option<&str>,
        provider_override: Option<&str>,
        model_override: Option<&str>,
        effort_override: Option<&str>,
        attachments: Vec<meerai_host::PromptAttachment>,
    ) -> Result<StudioChatState, StudioError> {
        let effective_role = role_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("director")
            .to_string();
        let _ = self.resolve_worker_role(project_id, &effective_role)?;
        let thread = self.ensure_default_thread(project_id, &effective_role)?;
        self.send_thread_prompt(
            project_id,
            &thread.id,
            prompt,
            display,
            provider_override,
            model_override,
            effort_override,
            attachments,
        )
        .await
    }

    pub async fn apply_thread_skill(
        &self,
        project_id: &str,
        thread_id: &str,
        skill_name: &str,
    ) -> Result<StudioChatState, StudioError> {
        let trimmed = skill_name.trim();
        if trimmed.is_empty() {
            return Err(StudioError::InvalidInput(
                "skill name must not be empty".to_string(),
            ));
        }
        let _ = self.get_project(project_id)?;
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        let role_id = thread
            .role_id
            .clone()
            .unwrap_or_else(|| "director".to_string());
        let skills = self.resolve_project_skill_definitions(project_id)?;
        let skill = skills
            .into_iter()
            .find(|s| s.id == trimmed)
            .ok_or_else(|| StudioError::NotFound(format!("unknown skill '{trimmed}'")))?;
        let providers_snapshot = self.opener().providers_snapshot().await.ok();
        let resolved_llm = self.resolve_worker_llm_with_snapshot(
            project_id,
            &role_id,
            providers_snapshot.as_ref(),
        )?;
        let session_id = self
            .ensure_thread_session_open(
                project_id,
                &thread,
                &resolved_llm,
                providers_snapshot.as_ref(),
            )
            .await?;
        self.registry()
            .apply_skill(
                &session_id,
                meerai_host::ResolvedSkillApplication {
                    name: skill.id,
                    instructions: skill.body,
                },
            )
            .map_err(|err| match err {
                meerai_host::HostError::Busy => StudioError::Conflict(err.to_string()),
                meerai_host::HostError::UnsupportedBackend(msg) => StudioError::InvalidInput(msg),
                other => StudioError::Internal(other.to_string()),
            })?;
        self.get_thread_state(project_id, thread_id).await
    }

    pub async fn apply_chat_skill(
        &self,
        project_id: &str,
        role_id: Option<&str>,
        skill_name: &str,
    ) -> Result<StudioChatState, StudioError> {
        let effective_role = role_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("director")
            .to_string();
        let thread = self.ensure_default_thread(project_id, &effective_role)?;
        self.apply_thread_skill(project_id, &thread.id, skill_name)
            .await
    }

    pub async fn set_thread_model(
        &self,
        project_id: &str,
        thread_id: &str,
        provider: &str,
        model: &str,
    ) -> Result<StudioChatState, StudioError> {
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        let role_id = thread
            .role_id
            .clone()
            .unwrap_or_else(|| "director".to_string());
        let providers_snapshot = self.opener().providers_snapshot().await.ok();
        let resolved_llm = self.resolve_worker_llm_with_snapshot(
            project_id,
            &role_id,
            providers_snapshot.as_ref(),
        )?;
        let session_id = self
            .ensure_thread_session_open(
                project_id,
                &thread,
                &resolved_llm,
                providers_snapshot.as_ref(),
            )
            .await?;
        let resolved = self
            .opener()
            .select_model(provider.trim(), model.trim())
            .await
            .map_err(|err| StudioError::InvalidInput(format!("failed to select model: {err}")))?;
        self.registry()
            .set_model(
                &session_id,
                resolved.provider,
                resolved.display_model,
                resolved.command_model,
                resolved.context_window_tokens,
                ModelSampling {
                    effort: None,
                    effort_levels: resolved.effort_levels,
                    temperature: None,
                },
            )
            .map_err(|err| match err {
                meerai_host::HostError::Busy => StudioError::Conflict(err.to_string()),
                meerai_host::HostError::UnsupportedBackend(msg) => StudioError::InvalidInput(msg),
                other => StudioError::Internal(other.to_string()),
            })?;
        self.registry().emit_providers_updated();
        self.get_thread_state(project_id, thread_id).await
    }

    pub async fn set_chat_model(
        &self,
        project_id: &str,
        role_id: Option<&str>,
        provider: &str,
        model: &str,
    ) -> Result<StudioChatState, StudioError> {
        let effective_role = role_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("director")
            .to_string();
        let _ = self.resolve_worker_role(project_id, &effective_role)?;
        let thread = self.ensure_default_thread(project_id, &effective_role)?;
        self.set_thread_model(project_id, &thread.id, provider, model)
            .await
    }

    pub async fn set_thread_sampling(
        &self,
        project_id: &str,
        thread_id: &str,
        effort: Option<meerai_common::settings::EffortLevel>,
        temperature: Option<meerai_common::settings::Temperature>,
        clear_temperature: bool,
    ) -> Result<StudioChatState, StudioError> {
        let thread = self
            .store()
            .studio()
            .get_thread(thread_id)?
            .filter(|t| t.project_id == project_id)
            .ok_or_else(|| StudioError::NotFound(format!("studio thread '{thread_id}'")))?;
        let role_id = thread
            .role_id
            .clone()
            .unwrap_or_else(|| "director".to_string());
        let providers_snapshot = self.opener().providers_snapshot().await.ok();
        let resolved_llm = self.resolve_worker_llm_with_snapshot(
            project_id,
            &role_id,
            providers_snapshot.as_ref(),
        )?;
        let session_id = self
            .ensure_thread_session_open(
                project_id,
                &thread,
                &resolved_llm,
                providers_snapshot.as_ref(),
            )
            .await?;
        self.registry()
            .set_sampling_with_clear(&session_id, effort, temperature, clear_temperature)
            .map_err(|err| match err {
                meerai_host::HostError::Busy => StudioError::Conflict(err.to_string()),
                meerai_host::HostError::UnsupportedBackend(msg) => StudioError::InvalidInput(msg),
                other => StudioError::Internal(other.to_string()),
            })?;
        self.get_thread_state(project_id, thread_id).await
    }

    pub async fn set_chat_sampling(
        &self,
        project_id: &str,
        role_id: Option<&str>,
        effort: Option<meerai_common::settings::EffortLevel>,
        temperature: Option<meerai_common::settings::Temperature>,
        clear_temperature: bool,
    ) -> Result<StudioChatState, StudioError> {
        let effective_role = role_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("director")
            .to_string();
        let _ = self.resolve_worker_role(project_id, &effective_role)?;
        let thread = self.ensure_default_thread(project_id, &effective_role)?;
        self.set_thread_sampling(
            project_id,
            &thread.id,
            effort,
            temperature,
            clear_temperature,
        )
        .await
    }

    pub async fn sync_idle_chat_sessions_for_project(
        &self,
        project_id: &str,
        role_filter: Option<&str>,
    ) {
        let Ok(threads) = self.store().studio().list_threads(project_id) else {
            return;
        };
        let providers_snapshot = self.opener().providers_snapshot().await.ok();
        for thread in threads {
            let role_id = thread.role_id.as_deref().unwrap_or("director");
            if let Some(filter) = role_filter
                && role_id != filter
            {
                continue;
            }
            let Some(sid_raw) = thread.session_id.as_deref() else {
                continue;
            };
            let sid = SessionId::from_raw(sid_raw);
            if !self.registry().has_session(&sid) {
                continue;
            }
            if let Ok(resolved) = self.resolve_worker_llm_with_snapshot(
                project_id,
                role_id,
                providers_snapshot.as_ref(),
            ) {
                let _ = self.apply_resolved_llm_to_session(
                    &sid,
                    &resolved,
                    providers_snapshot.as_ref(),
                );
            }
        }
    }

    pub async fn sync_idle_chat_sessions_all(&self) {
        let Ok(projects) = self.list_projects() else {
            return;
        };
        for project in projects {
            self.sync_idle_chat_sessions_for_project(&project.id, None)
                .await;
        }
    }

    async fn open_configured_chat_session(
        &self,
        project_id: &str,
        root_path: &str,
        role_id: &str,
        resolved_llm: &ResolvedStudioWorkerLlm,
        providers_snapshot: Option<&HostProvidersSnapshot>,
    ) -> Result<SessionId, StudioError> {
        let root = PathBuf::from(root_path);
        if let Some(preset) = self.resolve_worker_acp_preset(project_id, role_id)? {
            let saved = self
                .store()
                .studio()
                .get_worker_config(project_id, role_id)?;
            let approval_mode = self.resolve_worker_approval_mode(project_id, role_id)?;
            let tool_profile = saved
                .as_ref()
                .map(|c| c.tool_profile)
                .unwrap_or(meerai_store::StudioToolProfile::Creative);
            crate::workers::validate_worker_acp_config(
                role_id,
                Some(&preset),
                tool_profile,
                approval_mode,
            )?;
            let opened = self
                .opener()
                .create_acp_session_at(&root, &preset)
                .await
                .map_err(|err| StudioError::Internal(err.to_string()))?;
            let summary = self.registry().register_opened(opened);
            let session_id = summary.session_id;
            self.set_chat_session(project_id, session_id.clone(), role_id.to_string());
            return Ok(session_id);
        }
        let mut policy = self.build_worker_session_policy(project_id, role_id)?;
        if let Ok(proj) = self.get_project(project_id) {
            crate::workers::attach_worktree_parent_read_root(
                &mut policy,
                &root,
                Path::new(&proj.root_path),
            );
        }
        let opened = self
            .opener()
            .create_studio_session(&root, policy)
            .await
            .map_err(|err| StudioError::Internal(err.to_string()))?;
        let summary = self.registry().register_opened(opened);
        let session_id = summary.session_id.clone();
        self.configure_opened_chat_session(
            project_id,
            &session_id,
            role_id,
            resolved_llm,
            providers_snapshot,
        )?;
        Ok(session_id)
    }

    fn configure_opened_chat_session(
        &self,
        project_id: &str,
        session_id: &SessionId,
        role_id: &str,
        resolved_llm: &ResolvedStudioWorkerLlm,
        providers_snapshot: Option<&HostProvidersSnapshot>,
    ) -> Result<(), StudioError> {
        let instructions = self.resolve_role_prompt(project_id, role_id)?;
        let _ = self.registry().apply_agent(
            session_id,
            ResolvedAgentApplication {
                name: role_id.to_string(),
                instructions,
                model: None,
                context_window_tokens: None,
                effort_levels: None,
            },
        );

        let approval_mode = self.resolve_worker_approval_mode(project_id, role_id)?;
        let host_mode = match approval_mode {
            StudioApprovalMode::Plan => ApprovalMode::Plan,
            StudioApprovalMode::Ask => ApprovalMode::Ask,
            StudioApprovalMode::Auto => ApprovalMode::Auto,
        };
        let _ = self.registry().set_approval_mode(session_id, host_mode);

        let _ = self.apply_resolved_llm_to_session(session_id, resolved_llm, providers_snapshot);

        self.set_chat_session(project_id, session_id.clone(), role_id.to_string());
        Ok(())
    }

    pub fn cancel_chat(&self, project_id: &str) -> Result<(), StudioError> {
        let Some((session_id, _)) = self.get_chat_session(project_id) else {
            return Ok(());
        };
        let _ = self.registry().cancel_turn(&session_id);
        if let Some(thread) = self
            .store()
            .studio()
            .find_thread_by_session(session_id.as_str())
            .ok()
            .flatten()
            .filter(|t| t.project_id == project_id)
        {
            let _ = self.store().studio().update_thread(
                &thread.id,
                StudioThreadPatch {
                    status: Some(StudioThreadStatus::Idle),
                    ..Default::default()
                },
            );
            self.emit(StudioEvent::ThreadUpdated {
                project_id: project_id.to_string(),
                thread_id: thread.id,
                status: StudioThreadStatus::Idle.as_str().to_string(),
                title: None,
            });
        }
        Ok(())
    }

    pub fn approve_chat(
        &self,
        project_id: &str,
        request_id: &str,
        decision: &str,
        scope: Option<&str>,
        reason: Option<&str>,
    ) -> Result<(), StudioError> {
        let Some((session_id, _)) = self.get_chat_session(project_id) else {
            return Err(StudioError::NotFound("studio chat session".to_string()));
        };
        let (parsed, parsed_scope) = parse_approval_decision(decision, scope, reason)?;
        self.registry()
            .decide_approval(
                &session_id,
                RequestId::from_raw(request_id),
                parsed,
                parsed_scope,
            )
            .map_err(|err| StudioError::Conflict(err.to_string()))?;
        let thread_id = self
            .store()
            .studio()
            .find_thread_by_session(session_id.as_str())
            .ok()
            .flatten()
            .filter(|t| t.project_id == project_id)
            .map(|t| t.id);
        if let Some(ref tid) = thread_id
            && let Some(summary) = self.registry().session_summary(&session_id)
        {
            let next_status = thread_status_from_session(summary.status);
            let _ = self.store().studio().update_thread(
                tid,
                StudioThreadPatch {
                    status: Some(next_status),
                    ..Default::default()
                },
            );
            self.emit(StudioEvent::ThreadUpdated {
                project_id: project_id.to_string(),
                thread_id: tid.clone(),
                status: next_status.as_str().to_string(),
                title: None,
            });
        }
        self.emit(StudioEvent::ApprovalResolved {
            project_id: project_id.to_string(),
            thread_id,
            session_id: session_id.to_string(),
            request_id: request_id.to_string(),
        });
        Ok(())
    }

    pub async fn reset_chat(
        &self,
        project_id: &str,
        role_id: Option<&str>,
    ) -> Result<StudioChatState, StudioError> {
        let next_role = role_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("director");
        let thread = self.ensure_default_thread(project_id, next_role)?;
        if let Some(sid_raw) = thread.session_id.as_deref() {
            let sid = SessionId::from_raw(sid_raw);
            if self.registry().has_session(&sid) {
                self.set_chat_session(project_id, sid, next_role.to_string());
            } else {
                self.clear_chat_session(project_id);
            }
        } else {
            self.clear_chat_session(project_id);
        }
        self.get_thread_state(project_id, &thread.id).await
    }
}

fn effect_label(effect: EffectClass) -> &'static str {
    match effect {
        EffectClass::Read => "read",
        EffectClass::Write => "write",
        EffectClass::Execute => "execute",
        EffectClass::External => "external",
    }
}

fn map_live_entry(entry: LiveEntry, role_id: &str) -> Option<StudioChatEntry> {
    match entry {
        LiveEntry::User {
            id, text, at_ms, ..
        } => Some(StudioChatEntry {
            id,
            kind: "user".to_string(),
            role: "operator".to_string(),
            status: None,
            text,
            reasoning: None,
            tool_name: None,
            args: None,
            output: None,
            edit_diff: Vec::new(),
            agent: None,
            name: None,
            steps_used: None,
            max_steps: None,
            active_tool: None,
            est_cost_usd: None,
            child_session_id: None,
            at_ms: at_ms as i64,
        }),
        LiveEntry::Assistant {
            id,
            text,
            reasoning,
            at_ms,
        } => {
            if text.trim().is_empty() && reasoning.trim().is_empty() {
                return None;
            }
            Some(StudioChatEntry {
                id,
                kind: "assistant".to_string(),
                role: role_id.to_string(),
                status: None,
                text,
                reasoning: (!reasoning.is_empty()).then_some(reasoning),
                tool_name: None,
                args: None,
                output: None,
                edit_diff: Vec::new(),
                agent: None,
                name: None,
                steps_used: None,
                max_steps: None,
                active_tool: None,
                est_cost_usd: None,
                child_session_id: None,
                at_ms: at_ms as i64,
            })
        }
        LiveEntry::ToolCall {
            id,
            name,
            status,
            output,
            args,
            edit_diff,
        } => Some(StudioChatEntry {
            id,
            kind: "tool".to_string(),
            role: role_id.to_string(),
            status: Some(status),
            text: output.clone().unwrap_or_else(|| args.clone()),
            reasoning: None,
            tool_name: Some(name),
            args: (!args.is_empty()).then_some(args),
            output,
            edit_diff: edit_diff.unwrap_or_default(),
            agent: None,
            name: None,
            steps_used: None,
            max_steps: None,
            active_tool: None,
            est_cost_usd: None,
            child_session_id: None,
            at_ms: 0,
        }),
        LiveEntry::Subagent {
            id,
            name,
            agent,
            status,
            report,
            child_session_id,
            steps_used,
            max_steps,
            est_cost_usd,
            active_tool,
            ..
        } => Some(StudioChatEntry {
            id,
            kind: "subagent".to_string(),
            role: role_id.to_string(),
            status: Some(status),
            text: report.clone().unwrap_or_default(),
            reasoning: None,
            tool_name: None,
            args: None,
            output: report,
            edit_diff: Vec::new(),
            agent: Some(agent),
            name,
            steps_used: Some(steps_used),
            max_steps: Some(max_steps),
            active_tool,
            est_cost_usd,
            child_session_id,
            at_ms: 0,
        }),
        LiveEntry::System { id, text } => {
            if text.trim().starts_with("Applied agent @") {
                return None;
            }
            Some(StudioChatEntry {
                id,
                kind: "system".to_string(),
                role: "system".to_string(),
                status: None,
                text,
                reasoning: None,
                tool_name: None,
                args: None,
                output: None,
                edit_diff: Vec::new(),
                agent: None,
                name: None,
                steps_used: None,
                max_steps: None,
                active_tool: None,
                est_cost_usd: None,
                child_session_id: None,
                at_ms: 0,
            })
        }
        LiveEntry::Error { id, message } => Some(StudioChatEntry {
            id,
            kind: "error".to_string(),
            role: "system".to_string(),
            status: Some("failed".to_string()),
            text: message,
            reasoning: None,
            tool_name: None,
            args: None,
            output: None,
            edit_diff: Vec::new(),
            agent: None,
            name: None,
            steps_used: None,
            max_steps: None,
            active_tool: None,
            est_cost_usd: None,
            child_session_id: None,
            at_ms: 0,
        }),
        _ => None,
    }
}
