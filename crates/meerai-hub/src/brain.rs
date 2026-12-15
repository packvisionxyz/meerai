use std::fmt::Write;

use std::path::Path;

use meerai_core::text::floor_char_boundary;
use meerai_session::SessionId;
use meerai_session::replay::{ReplayEntry, ToolCallStatus, replay_from_events};
use meerai_store::{
    HubRunState, MemoryCompactionOutcome, NewProjectMemory, ProjectMemory, ProjectMemoryKind,
    parse_compacted_memories_json, render_memories_for_compaction,
};

use crate::audit::{ACTION_BRAIN_COMPACT, AuditEvent, TARGET_BRAIN};
use crate::discovery::resolve_stored_workspace_path;
use crate::dto::{
    BrainCompactionInput, CompactHubBrainRequest, HubSseEvent, SaveHubMemoryRequest,
    SessionSummaryInput, SummarizeAndDeleteSessionOutcome,
};
use crate::error::HubError;
use crate::runner::{HubRunner, resolve_agent_effective_provider_model};

const MAX_TRANSCRIPT_BYTES: usize = 16 * 1024;
const MAX_SUMMARY_BYTES: usize = 4 * 1024;
const MAX_BRAIN_COMPACT_INPUT_BYTES: usize = 24 * 1024;
const MAX_BRAIN_COMPACT_ENTRIES: usize = 12;
const MAX_TITLE_CHARS: usize = 120;

impl HubRunner {
    fn resolve_brain_workspace(&self, workspace: &str) -> Result<String, HubError> {
        let resolved = resolve_stored_workspace_path(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let hub = self.store.hub();
        let registered = hub.get_workspace_by_path(&resolved)?.is_some()
            || hub.list_workspaces()?.iter().any(|w| w == &resolved);
        if !registered {
            return Err(HubError::NotFound(format!(
                "workspace '{resolved}' is not registered"
            )));
        }
        Ok(resolved)
    }

    pub fn list_workspace_memories(
        &self,
        workspace: &str,
        query: Option<&str>,
    ) -> Result<Vec<ProjectMemory>, HubError> {
        let resolved = self.resolve_brain_workspace(workspace)?;
        let repo = self.store.memories();
        match query.map(str::trim).filter(|q| !q.is_empty()) {
            Some(q) => repo.search(&resolved, q).map_err(HubError::Internal),
            None => repo.list(&resolved).map_err(HubError::Internal),
        }
    }

    pub fn save_workspace_memory(
        &self,
        req: SaveHubMemoryRequest,
    ) -> Result<ProjectMemory, HubError> {
        let resolved = self.resolve_brain_workspace(&req.workspace)?;
        let kind = ProjectMemoryKind::parse(&req.kind)
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let title = normalize_line(&req.title, MAX_TITLE_CHARS);
        if title.is_empty() {
            return Err(HubError::BadRequest(
                "memory title must not be empty".to_string(),
            ));
        }
        let body = truncate_tail(req.body.trim(), MAX_SUMMARY_BYTES);
        if body.is_empty() {
            return Err(HubError::BadRequest(
                "memory body must not be empty".to_string(),
            ));
        }
        let repo = self.store.memories();
        let saved = if let Some(id) = req.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let Some(mut updated) = repo
                .update(&resolved, id, Some(kind), Some(&title), Some(&body))
                .map_err(HubError::Internal)?
            else {
                return Err(HubError::NotFound(format!("memory {id} not found")));
            };
            if let Some(pinned) = req.pinned
                && let Some(next) = repo
                    .set_pinned(&resolved, id, pinned)
                    .map_err(HubError::Internal)?
            {
                updated = next;
            }
            updated
        } else {
            repo.insert(&NewProjectMemory {
                project_root: resolved.clone(),
                kind,
                title,
                body,
                source_session_id: None,
                pinned: req.pinned.unwrap_or(false),
            })
            .map_err(HubError::Internal)?
        };
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: resolved,
        });
        Ok(saved)
    }

    pub fn set_workspace_memory_pinned(
        &self,
        workspace: &str,
        id: &str,
        pinned: bool,
    ) -> Result<ProjectMemory, HubError> {
        let resolved = self.resolve_brain_workspace(workspace)?;
        let id = id.trim();
        if id.is_empty() {
            return Err(HubError::BadRequest("memory id is empty".to_string()));
        }
        let updated = self
            .store
            .memories()
            .set_pinned(&resolved, id, pinned)
            .map_err(HubError::Internal)?
            .ok_or_else(|| HubError::NotFound(format!("memory {id} not found")))?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: resolved,
        });
        Ok(updated)
    }

    pub fn delete_workspace_memory(&self, workspace: &str, id: &str) -> Result<(), HubError> {
        let resolved = self.resolve_brain_workspace(workspace)?;
        let id = id.trim();
        if id.is_empty() {
            return Err(HubError::BadRequest("memory id is empty".to_string()));
        }
        let removed = self
            .store
            .memories()
            .delete(&resolved, id)
            .map_err(HubError::Internal)?;
        if !removed {
            return Err(HubError::NotFound(format!("memory {id} not found")));
        }
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: resolved,
        });
        Ok(())
    }

    pub async fn prepare_session_summary_input(
        &self,
        session_id: &str,
        focus: Option<&str>,
    ) -> Result<SessionSummaryInput, HubError> {
        let hub = self.store.hub();
        let owner = hub
            .session_owner(session_id)?
            .ok_or_else(|| HubError::NotFound(format!("hub thread {session_id} not found")))?;
        let agent = hub
            .get_agent(&owner)?
            .ok_or_else(|| HubError::NotFound(format!("agent {owner} not found")))?;
        if hub
            .list_active_run_session_ids(&agent.workspace)?
            .contains(session_id)
        {
            return Err(HubError::Conflict(
                "session has an active run; stop it first".to_string(),
            ));
        }

        let threads = hub.list_agent_threads(&agent.id)?;
        let thread = threads.into_iter().find(|t| t.session_id == session_id);
        let thread_title = thread
            .as_ref()
            .and_then(|t| t.title.clone())
            .filter(|s| !s.trim().is_empty());

        let (fallback_provider, fallback_model) =
            resolve_agent_effective_provider_model(&self.store, &agent);
        let provider = thread
            .as_ref()
            .and_then(|t| t.provider.clone())
            .filter(|s| !s.trim().is_empty())
            .or(fallback_provider);
        let model = thread
            .as_ref()
            .and_then(|t| t.model.clone())
            .filter(|s| !s.trim().is_empty())
            .or(fallback_model);

        let sid = SessionId::from(session_id);
        let logged = self
            .opener
            .read_session_events(&sid)
            .await
            .map_err(HubError::Internal)?;
        let replayed = replay_from_events(&logged);
        let runs: Vec<_> = hub
            .list_runs(Some(&agent.workspace), Some(&agent.id), 50)?
            .into_iter()
            .filter(|r| r.session_id == session_id)
            .collect();

        let ended_with_error = runs.iter().any(|r| r.state == HubRunState::Failed)
            || replayed.iter().any(|entry| match entry {
                ReplayEntry::ToolCall(tc) => tc.status == ToolCallStatus::Failed,
                ReplayEntry::Subagent(sub) => sub.status == ToolCallStatus::Failed,
                _ => false,
            });

        let transcript = render_transcript(&replayed, &runs, MAX_TRANSCRIPT_BYTES);
        let fallback_summary = build_fallback_summary(
            &agent.name,
            thread_title.as_deref(),
            &replayed,
            &runs,
            focus,
        );
        let has_content = !replayed.is_empty() || !runs.is_empty();

        Ok(SessionSummaryInput {
            session_id: session_id.to_string(),
            agent_id: agent.id,
            workspace: agent.workspace,
            agent_name: agent.name,
            thread_title,
            focus: focus
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
            provider,
            model,
            transcript,
            fallback_summary,
            has_content,
            ended_with_error,
        })
    }

    pub async fn commit_session_summary_and_delete(
        &self,
        input: &SessionSummaryInput,
        summary: Option<String>,
        used_model: bool,
    ) -> Result<SummarizeAndDeleteSessionOutcome, HubError> {
        let hub = self.store.hub();
        if hub
            .list_active_run_session_ids(&input.workspace)?
            .contains(&input.session_id)
        {
            return Err(HubError::Conflict(
                "session has an active run; stop it first".to_string(),
            ));
        }

        let chosen_summary = summary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let used_model = used_model && chosen_summary.is_some();
        let final_summary = chosen_summary.unwrap_or_else(|| input.fallback_summary.clone());

        let memory = if input.has_content {
            let label = input
                .thread_title
                .as_deref()
                .unwrap_or_else(|| &input.session_id[..input.session_id.len().min(8)]);
            let title = normalize_line(
                &format!("Session summary ({}): {label}", input.agent_name),
                MAX_TITLE_CHARS,
            );
            let kind = if input.ended_with_error {
                ProjectMemoryKind::Notice
            } else {
                ProjectMemoryKind::Progress
            };
            let saved = self
                .store
                .memories()
                .insert(&NewProjectMemory {
                    project_root: input.workspace.clone(),
                    kind,
                    title,
                    body: truncate_tail(&final_summary, MAX_SUMMARY_BYTES),
                    source_session_id: Some(input.session_id.clone()),
                    pinned: false,
                })
                .map_err(HubError::Internal)?;
            Some(saved)
        } else {
            None
        };

        self.delete_thread(&input.session_id).await?;
        Ok(SummarizeAndDeleteSessionOutcome {
            deleted: true,
            memory,
            summary: final_summary,
            used_model,
        })
    }

    pub async fn summarize_and_delete_thread(
        &self,
        session_id: &str,
        focus: Option<&str>,
    ) -> Result<SummarizeAndDeleteSessionOutcome, HubError> {
        let input = self
            .prepare_session_summary_input(session_id, focus)
            .await?;
        self.commit_session_summary_and_delete(&input, None, false)
            .await
    }

    pub fn prepare_brain_compaction(
        &self,
        workspace: &str,
        include_pinned: bool,
        focus: Option<&str>,
    ) -> Result<BrainCompactionInput, HubError> {
        let resolved = self.resolve_brain_workspace(workspace)?;
        let memories = self
            .store
            .memories()
            .list(&resolved)
            .map_err(HubError::Internal)?;
        let before_count = memories.len();
        let candidates: Vec<ProjectMemory> = memories
            .into_iter()
            .filter(|m| include_pinned || !m.pinned)
            .collect();
        let candidate_ids: Vec<String> = candidates.iter().map(|m| m.id.clone()).collect();
        let rendered_memories =
            render_memories_for_compaction(&candidates, MAX_BRAIN_COMPACT_INPUT_BYTES);

        let hub = self.store.hub();
        let (ws_provider, ws_model) = hub
            .get_workspace_by_path(&resolved)?
            .map(|ws| (ws.orchestrator_provider, ws.orchestrator_model))
            .unwrap_or((None, None));
        let (orch_provider, orch_model) = hub
            .active_orchestrator_for_workspace(&resolved)?
            .map(|orch| resolve_agent_effective_provider_model(&self.store, &orch))
            .unwrap_or((None, None));

        Ok(BrainCompactionInput {
            workspace: resolved,
            include_pinned,
            focus: focus
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
            provider: orch_provider.or(ws_provider),
            model: orch_model.or(ws_model),
            candidate_ids,
            rendered_memories,
            before_count,
        })
    }

    pub fn commit_brain_compaction(
        &self,
        input: &BrainCompactionInput,
        llm_output: Option<&str>,
    ) -> Result<MemoryCompactionOutcome, HubError> {
        let repo = self.store.memories();
        if input.candidate_ids.len() <= 1 {
            let memories = repo.list(&input.workspace).map_err(HubError::Internal)?;
            let count = memories.len();
            return Ok(MemoryCompactionOutcome {
                before_count: count,
                after_count: count,
                removed_count: 0,
                merged_count: 0,
                used_model: false,
                memories,
            });
        }

        let llm_drafts = llm_output
            .and_then(|raw| {
                parse_compacted_memories_json(raw, input.include_pinned, MAX_BRAIN_COMPACT_ENTRIES)
            })
            .filter(|drafts| drafts.len() < input.candidate_ids.len());

        let outcome = if let Some(drafts) = llm_drafts {
            repo.replace_compacted(&input.workspace, &input.candidate_ids, &drafts, true)
                .map_err(HubError::Internal)?
        } else {
            repo.compact_deterministic(&input.workspace, input.include_pinned)
                .map_err(HubError::Internal)?
        };

        if outcome.removed_count > 0 || outcome.merged_count > 0 {
            self.emit_sse(HubSseEvent::WorkspaceUpdated {
                workspace: input.workspace.clone(),
            });
            self.record_audit(
                AuditEvent::operator(ACTION_BRAIN_COMPACT)
                    .workspace(input.workspace.clone())
                    .target(TARGET_BRAIN, input.workspace.clone())
                    .detail(format!(
                        "{} -> {} ({})",
                        outcome.before_count,
                        outcome.after_count,
                        if outcome.used_model {
                            "model"
                        } else {
                            "deterministic"
                        }
                    )),
            );
        }

        Ok(outcome)
    }

    pub fn compact_workspace_brain_deterministic(
        &self,
        req: CompactHubBrainRequest,
    ) -> Result<MemoryCompactionOutcome, HubError> {
        let input = self.prepare_brain_compaction(
            &req.workspace,
            req.include_pinned,
            req.focus.as_deref(),
        )?;
        self.commit_brain_compaction(&input, None)
    }
}

fn render_transcript(
    entries: &[ReplayEntry],
    runs: &[meerai_store::HubRun],
    max_bytes: usize,
) -> String {
    let mut lines = Vec::new();
    for entry in entries {
        match entry {
            ReplayEntry::User { text, .. } if !text.trim().is_empty() => {
                lines.push(format!("User: {}", text.trim()));
            }
            ReplayEntry::Assistant { text, .. } if !text.trim().is_empty() => {
                lines.push(format!("Assistant: {}", text.trim()));
            }
            ReplayEntry::ToolCall(tc) => {
                let status = match tc.status {
                    ToolCallStatus::Succeeded => "ok",
                    ToolCallStatus::Failed => "failed",
                    ToolCallStatus::Cancelled => "cancelled",
                    ToolCallStatus::Stopped => "stopped",
                    ToolCallStatus::Running => "running",
                    ToolCallStatus::Proposed => "proposed",
                };
                if tc.status == ToolCallStatus::Failed {
                    let snippet = tc
                        .output
                        .as_deref()
                        .map(|o| normalize_line(o, 240))
                        .unwrap_or_default();
                    lines.push(format!("Tool {} ({status}): {snippet}", tc.name));
                } else {
                    lines.push(format!("Tool {} ({status})", tc.name));
                }
            }
            ReplayEntry::Subagent(sub) => {
                let report = sub
                    .report
                    .as_deref()
                    .map(|r| normalize_line(r, 240))
                    .unwrap_or_default();
                lines.push(format!("Subagent {}: {report}", sub.agent));
            }
            ReplayEntry::System { text } if !text.trim().is_empty() => {
                lines.push(format!("System: {}", normalize_line(text, 240)));
            }
            _ => {}
        }
    }
    if lines.is_empty() {
        for run in runs.iter().rev() {
            let err = run
                .error
                .as_deref()
                .map(|e| format!(" | error: {}", normalize_line(e, 200)))
                .unwrap_or_default();
            lines.push(format!(
                "Run {} [{}]: {}{}",
                run.id,
                run.state.as_str(),
                normalize_line(&run.prompt, 240),
                err
            ));
        }
    }
    let joined = lines.join("\n\n");
    truncate_tail(&joined, max_bytes)
}

fn build_fallback_summary(
    agent_name: &str,
    thread_title: Option<&str>,
    entries: &[ReplayEntry],
    runs: &[meerai_store::HubRun],
    focus: Option<&str>,
) -> String {
    let mut user_turns = 0usize;
    let mut first_request: Option<String> = None;
    let mut last_reply: Option<String> = None;
    let mut failed_tools = Vec::new();
    for entry in entries {
        match entry {
            ReplayEntry::User { text, .. } if !text.trim().is_empty() => {
                user_turns += 1;
                if first_request.is_none() {
                    first_request = Some(normalize_line(text, 240));
                }
            }
            ReplayEntry::Assistant { text, .. } if !text.trim().is_empty() => {
                last_reply = Some(normalize_line(text, 600));
            }
            ReplayEntry::ToolCall(tc) if tc.status == ToolCallStatus::Failed => {
                let detail = tc
                    .output
                    .as_deref()
                    .map(|o| normalize_line(o, 180))
                    .unwrap_or_default();
                failed_tools.push(format!("{}: {detail}", tc.name));
            }
            _ => {}
        }
    }

    let mut out = String::new();
    if let Some(title) = thread_title {
        let _ = writeln!(
            out,
            "Thread: {title} ({agent_name}, {user_turns} prompt(s))"
        );
    } else {
        let _ = writeln!(out, "Agent: {agent_name} ({user_turns} prompt(s))");
    }
    if let Some(focus) = focus.map(str::trim).filter(|s| !s.is_empty()) {
        let _ = writeln!(out, "Focus: {focus}");
    }
    if let Some(req) = first_request {
        let _ = writeln!(out, "Initial request: {req}");
    } else if let Some(last_run) = runs.first() {
        let _ = writeln!(
            out,
            "Latest run ({}): {}",
            last_run.state.as_str(),
            normalize_line(&last_run.prompt, 240)
        );
    }
    if let Some(reply) = last_reply {
        let _ = writeln!(out, "Latest outcome: {reply}");
    }
    for run in runs {
        if let Some(err) = run.error.as_deref().filter(|e| !e.trim().is_empty()) {
            let _ = writeln!(out, "Run {} error: {}", run.id, normalize_line(err, 220));
        }
    }
    for err in failed_tools.into_iter().take(4) {
        let _ = writeln!(out, "Tool failure: {err}");
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "Empty session removed.".to_string()
    } else {
        truncate_tail(trimmed, MAX_SUMMARY_BYTES)
    }
}

fn normalize_line(raw: &str, max_chars: usize) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

fn truncate_tail(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let start = text.len().saturating_sub(limit);
    let mut aligned = start;
    while aligned < text.len() && !text.is_char_boundary(aligned) {
        aligned += 1;
    }
    let end = floor_char_boundary(&text[aligned..], limit);
    text[aligned..aligned + end].to_string()
}
