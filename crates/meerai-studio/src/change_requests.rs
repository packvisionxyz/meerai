use std::path::{Path, PathBuf};

use meerai_host::checkpoints::CheckpointDiffEntry;
use meerai_store::StudioGenerationJob;
use serde::{Deserialize, Serialize};

use crate::board_store::{
    NewStudioChangeRequest, NewStudioCrSubtask, NewStudioEpic, NewStudioInitiative,
    StudioAttentionReason, StudioAuthorKind, StudioBoardColumn, StudioChangeRequest,
    StudioChangeRequestPatch, StudioChangeRequestStatus, StudioCrSubtask, StudioCrSubtaskPatch,
    StudioEpic, StudioEpicPatch, StudioEpicStatus, StudioExecutionMode, StudioInitiative,
    StudioInitiativePatch, StudioInitiativeStatus, StudioIssuePriority, StudioReviewStatus,
    StudioReviewVerdict, StudioSubtaskKind, StudioSubtaskStatus, StudioTicketOrigin,
};
use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

pub const MAX_PARALLEL_CRS: usize = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioCrReconcileReport {
    pub paused_in_progress: Vec<String>,
    pub moved_to_review: Vec<String>,
    pub interrupted_reviews: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudioBulkScheduleOutcome {
    pub started: Vec<StudioChangeRequest>,
    pub queued: Vec<StudioChangeRequest>,
    pub skipped: Vec<String>,
}

struct CrRuntimeWork {
    jobs: Vec<StudioGenerationJob>,
    job_ids: Vec<String>,
    thread_ids: Vec<String>,
}

enum QueueLogStyle {
    Direct,
    Prefixed,
}

pub fn unmet_cr_dependencies(
    all_crs: &[StudioChangeRequest],
    cr: &StudioChangeRequest,
) -> Vec<String> {
    let mut missing = Vec::new();
    for dep in &cr.depends_on {
        if let Some(found) = all_crs
            .iter()
            .find(|c| c.id == *dep || c.issue_key.eq_ignore_ascii_case(dep))
        {
            if found.status != StudioChangeRequestStatus::Applied {
                let label = if found.issue_key.trim().is_empty() {
                    found.id.clone()
                } else {
                    found.issue_key.clone()
                };
                missing.push(label);
            }
        } else {
            missing.push(dep.clone());
        }
    }
    missing
}

fn owned_pattern_segments(raw: &str) -> Vec<String> {
    let mut norm = raw.trim().replace('\\', "/");
    while let Some(stripped) = norm.strip_prefix("./") {
        norm = stripped.to_string();
    }
    norm.trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

fn seg_matches_conservative(a: &str, b: &str) -> bool {
    if a == b || a == "*" || b == "*" || a == "**" || b == "**" {
        return true;
    }
    let glob_match = |pat: &str, val: &str| -> bool {
        let p: Vec<char> = pat.chars().collect();
        let v: Vec<char> = val.chars().collect();
        let mut dp = vec![vec![false; v.len() + 1]; p.len() + 1];
        dp[0][0] = true;
        for i in 1..=p.len() {
            if p[i - 1] == '*' {
                dp[i][0] = dp[i - 1][0];
            }
        }
        for i in 1..=p.len() {
            for j in 1..=v.len() {
                dp[i][j] = if p[i - 1] == '*' {
                    dp[i - 1][j] || dp[i][j - 1]
                } else {
                    dp[i - 1][j - 1] && p[i - 1] == v[j - 1]
                };
            }
        }
        dp[p.len()][v.len()]
    };
    if a.contains('*') && !b.contains('*') {
        return glob_match(a, b);
    }
    if b.contains('*') && !a.contains('*') {
        return glob_match(b, a);
    }
    if a.contains('*') && b.contains('*') {
        let a_prefix = a.split('*').next().unwrap_or("");
        let b_prefix = b.split('*').next().unwrap_or("");
        let a_suffix = a.rsplit('*').next().unwrap_or("");
        let b_suffix = b.rsplit('*').next().unwrap_or("");
        let prefix_ok = a_prefix.starts_with(b_prefix) || b_prefix.starts_with(a_prefix);
        let suffix_ok = a_suffix.ends_with(b_suffix) || b_suffix.ends_with(a_suffix);
        return prefix_ok && suffix_ok;
    }
    false
}

pub fn owned_path_pattern_overlaps(a: &str, b: &str) -> bool {
    let sa = owned_pattern_segments(a);
    let sb = owned_pattern_segments(b);
    if sa.is_empty() || sb.is_empty() {
        return true;
    }
    let min_len = sa.len().min(sb.len());
    for i in 0..min_len {
        if sa[i] == "**" || sb[i] == "**" {
            return true;
        }
        if !seg_matches_conservative(&sa[i], &sb[i]) {
            return false;
        }
    }
    true
}

pub fn owned_paths_conflict(a: &[String], b: &[String]) -> bool {
    for pa in a {
        for pb in b {
            if owned_path_pattern_overlaps(pa, pb) {
                return true;
            }
        }
    }
    false
}

fn is_unapplied_active_cr(status: StudioChangeRequestStatus) -> bool {
    matches!(
        status,
        StudioChangeRequestStatus::InProgress
            | StudioChangeRequestStatus::InReview
            | StudioChangeRequestStatus::ChangesRequested
            | StudioChangeRequestStatus::Paused
    )
}

fn has_unapplied_worktree(cr: &StudioChangeRequest) -> bool {
    is_unapplied_active_cr(cr.status)
        && (cr.execution_mode == StudioExecutionMode::GitWorktree || cr.worktree_path.is_some())
}

fn has_unapplied_direct_work(cr: &StudioChangeRequest) -> bool {
    is_unapplied_active_cr(cr.status)
        && cr.execution_mode == StudioExecutionMode::CheckpointDirect
        && cr.worktree_path.is_none()
}

fn format_cr_labels(crs: &[StudioChangeRequest]) -> String {
    crs.iter()
        .map(|cr| {
            if cr.issue_key.is_empty() {
                cr.id.as_str()
            } else {
                cr.issue_key.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn has_overlapping_owned_paths(cr: &StudioChangeRequest, ongoing: &[StudioChangeRequest]) -> bool {
    if cr.owned_paths.is_empty() {
        return false;
    }
    ongoing.iter().any(|other| {
        !other.owned_paths.is_empty() && owned_paths_conflict(&cr.owned_paths, &other.owned_paths)
    })
}

fn has_disjoint_owned_paths(cr: &StudioChangeRequest, ongoing: &[StudioChangeRequest]) -> bool {
    if cr.owned_paths.is_empty() {
        return false;
    }
    ongoing.iter().all(|other| {
        !other.owned_paths.is_empty() && !owned_paths_conflict(&cr.owned_paths, &other.owned_paths)
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCrDiff {
    pub change_request_id: String,
    pub execution_mode: StudioExecutionMode,
    pub worktree_path: Option<String>,
    pub files_changed: usize,
    pub files: Vec<CheckpointDiffEntry>,
    pub patch: Option<String>,
    pub patch_truncated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SubtaskLaunchKind {
    Start,
    Resume,
    Retry,
}

impl SubtaskLaunchKind {
    fn verb(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Resume => "resume",
            Self::Retry => "retry",
        }
    }

    fn guidance_header(self) -> &'static str {
        match self {
            Self::Start => "Guidance:",
            Self::Resume => "Resume guidance:",
            Self::Retry => "Retry guidance:",
        }
    }

    fn log_prefix(self) -> &'static str {
        match self {
            Self::Start => "Started",
            Self::Resume => "Resuming",
            Self::Retry => "Retrying",
        }
    }

    fn history_kind(self) -> &'static str {
        match self {
            Self::Start => "subtask_started",
            Self::Resume => "subtask_resumed",
            Self::Retry => "subtask_retried",
        }
    }

    fn history_prefix(self) -> &'static str {
        match self {
            Self::Start => "Started",
            Self::Resume => "Resumed",
            Self::Retry => "Retried",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioCrScheduleMode {
    Auto,
    Parallel,
    Queue,
}

impl StudioCrScheduleMode {
    pub fn parse(raw: &str) -> Result<Self, StudioError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "parallel" | "now" => Ok(Self::Parallel),
            "queue" | "after_current" | "sequential" => Ok(Self::Queue),
            other => Err(StudioError::InvalidInput(format!(
                "invalid schedule mode '{other}'; expected auto, parallel, or queue"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioCrScheduleDecision {
    Queued,
    StartedParallel,
    StartedNow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCrScheduleOutcome {
    pub change_request: StudioChangeRequest,
    pub decision: StudioCrScheduleDecision,
    pub decided_by: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DirectorScheduleAction {
    Start,
    Queue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DirectorTicketDecision {
    id: String,
    action: DirectorScheduleAction,
    mode: Option<StudioExecutionMode>,
    reason: String,
}

fn strip_json_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(str::trim)
        .and_then(|s| s.strip_suffix("```").map(str::trim))
        .unwrap_or(trimmed);
    if let (Some(start), Some(end)) = (stripped.find('{'), stripped.rfind('}')) {
        &stripped[start..=end]
    } else {
        stripped
    }
}

fn parse_director_mode(raw: Option<&str>) -> Option<StudioExecutionMode> {
    let mode = raw?.trim().to_ascii_lowercase();
    match mode.as_str() {
        "git_worktree" | "worktree" => Some(StudioExecutionMode::GitWorktree),
        "checkpoint_direct" | "checkpoint" | "direct" => {
            Some(StudioExecutionMode::CheckpointDirect)
        }
        _ => None,
    }
}

fn parse_director_action(raw: &str) -> Option<DirectorScheduleAction> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "start" | "parallel" | "now" => Some(DirectorScheduleAction::Start),
        "queue" | "wait" => Some(DirectorScheduleAction::Queue),
        _ => None,
    }
}

fn parse_orchestration_decisions(
    raw: &str,
    default_id: Option<&str>,
) -> Vec<DirectorTicketDecision> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(strip_json_fence(raw)) else {
        return Vec::new();
    };
    if let Some(arr) = val.get("decisions").and_then(|v| v.as_array()) {
        let mut out = Vec::new();
        for item in arr {
            let Some(action) = item
                .get("action")
                .and_then(|v| v.as_str())
                .and_then(parse_director_action)
            else {
                continue;
            };
            let id = item
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(default_id)
                .unwrap_or("")
                .to_string();
            if id.is_empty() {
                continue;
            }
            let mode = parse_director_mode(item.get("mode").and_then(|v| v.as_str()));
            let reason = item
                .get("reason")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            out.push(DirectorTicketDecision {
                id,
                action,
                mode,
                reason,
            });
        }
        return out;
    }
    let Some(action) = val
        .get("action")
        .and_then(|v| v.as_str())
        .and_then(parse_director_action)
    else {
        return Vec::new();
    };
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(default_id)
        .unwrap_or("")
        .to_string();
    let mode = parse_director_mode(val.get("mode").and_then(|v| v.as_str()));
    let reason = val
        .get("reason")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    vec![DirectorTicketDecision {
        id,
        action,
        mode,
        reason,
    }]
}

fn format_scope(paths: &[String]) -> String {
    if paths.is_empty() {
        "unspecified".to_string()
    } else {
        paths.join(", ")
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn match_decision_for_cr<'a>(
    decisions: &'a [DirectorTicketDecision],
    cr: &StudioChangeRequest,
) -> Option<&'a DirectorTicketDecision> {
    decisions.iter().find(|d| {
        d.id == cr.id || (!cr.issue_key.is_empty() && d.id.eq_ignore_ascii_case(&cr.issue_key))
    })
}

fn build_director_orchestration_prompt(
    env: meerai_host::worktree::WorkspaceWorktreeEligibility,
    all_crs: &[StudioChangeRequest],
    candidates: &[StudioChangeRequest],
) -> String {
    let candidate_ids: std::collections::HashSet<&str> =
        candidates.iter().map(|c| c.id.as_str()).collect();
    let ongoing: Vec<&StudioChangeRequest> = all_crs
        .iter()
        .filter(|c| c.status == StudioChangeRequestStatus::InProgress)
        .collect();
    let other_todo: Vec<&StudioChangeRequest> = all_crs
        .iter()
        .filter(|c| {
            c.status == StudioChangeRequestStatus::Queued && !candidate_ids.contains(c.id.as_str())
        })
        .collect();
    let review_or_paused: Vec<&StudioChangeRequest> = all_crs
        .iter()
        .filter(|c| {
            matches!(
                c.status,
                StudioChangeRequestStatus::InReview
                    | StudioChangeRequestStatus::ChangesRequested
                    | StudioChangeRequestStatus::Paused
            )
        })
        .collect();
    let mut backlog: Vec<&StudioChangeRequest> = all_crs
        .iter()
        .filter(|c| {
            matches!(
                c.status,
                StudioChangeRequestStatus::Planned | StudioChangeRequestStatus::Draft
            ) && !candidate_ids.contains(c.id.as_str())
        })
        .collect();
    backlog.sort_by_key(|c| (c.sort_order, c.created_at_ms, c.id.as_str()));
    backlog.truncate(12);
    let mut done: Vec<&StudioChangeRequest> = all_crs
        .iter()
        .filter(|c| c.status == StudioChangeRequestStatus::Applied)
        .collect();
    done.sort_by_key(|c| std::cmp::Reverse(c.completed_at_ms.unwrap_or(c.updated_at_ms)));
    done.truncate(8);

    let mut sections = Vec::new();
    sections.push(format!(
        "Workspace:\n- git_repo: {}\n- has_head_commit: {}\n- workspace_dirty: {}\n- has_untracked_build_deps: {}\n- max_parallel: {}",
        env.is_git_repo,
        env.has_head_commit,
        env.workspace_dirty,
        env.has_untracked_build_deps,
        MAX_PARALLEL_CRS
    ));

    let label = |c: &StudioChangeRequest| {
        if c.issue_key.is_empty() {
            c.id.clone()
        } else {
            format!("{} ({})", c.issue_key, c.id)
        }
    };

    if ongoing.is_empty() {
        sections.push("In Progress: none".to_string());
    } else {
        let lines: Vec<String> = ongoing
            .iter()
            .map(|c| {
                format!(
                    "- {} [mode: {}, priority: {}, owned_paths: {}] {}: {}",
                    label(c),
                    c.execution_mode.as_str(),
                    c.priority.as_str(),
                    format_scope(&c.owned_paths),
                    c.title,
                    truncate_chars(&c.brief, 160)
                )
            })
            .collect();
        sections.push(format!("In Progress:\n{}", lines.join("\n")));
    }

    let cand_lines: Vec<String> = candidates
        .iter()
        .map(|c| {
            let deps = if c.depends_on.is_empty() {
                "none".to_string()
            } else {
                c.depends_on.join(", ")
            };
            format!(
                "- {} [requested_mode: {}, priority: {}, depends_on: {}, owned_paths: {}] {}: {}",
                label(c),
                c.execution_mode.as_str(),
                c.priority.as_str(),
                deps,
                format_scope(&c.owned_paths),
                c.title,
                truncate_chars(&c.brief, 240)
            )
        })
        .collect();
    sections.push(format!(
        "Candidates to decide now:\n{}",
        cand_lines.join("\n")
    ));

    if !other_todo.is_empty() {
        let lines: Vec<String> = other_todo
            .iter()
            .map(|c| {
                let unmet = unmet_cr_dependencies(all_crs, c);
                let unmet_str = if unmet.is_empty() {
                    "ready".to_string()
                } else {
                    format!("blocked on {}", unmet.join(", "))
                };
                format!("- {} [{}] {}", label(c), unmet_str, c.title)
            })
            .collect();
        sections.push(format!("To Do (other/blocked):\n{}", lines.join("\n")));
    }

    if !review_or_paused.is_empty() {
        let lines: Vec<String> = review_or_paused
            .iter()
            .map(|c| {
                let verdict = c.last_review_verdict.map(|v| v.as_str()).unwrap_or("none");
                format!(
                    "- {} [status: {}, mode: {}, verdict: {}, owned_paths: {}] {}",
                    label(c),
                    c.status.as_str(),
                    c.execution_mode.as_str(),
                    verdict,
                    format_scope(&c.owned_paths),
                    c.title
                )
            })
            .collect();
        sections.push(format!(
            "In Review / Changes Requested / Paused:\n{}",
            lines.join("\n")
        ));
    }

    if !backlog.is_empty() {
        let lines: Vec<String> = backlog
            .iter()
            .map(|c| {
                let deps = if c.depends_on.is_empty() {
                    "none".to_string()
                } else {
                    c.depends_on.join(", ")
                };
                format!(
                    "- {} [priority: {}, depends_on: {}, owned_paths: {}] {}",
                    label(c),
                    c.priority.as_str(),
                    deps,
                    format_scope(&c.owned_paths),
                    c.title
                )
            })
            .collect();
        sections.push(format!("Backlog:\n{}", lines.join("\n")));
    }

    if !done.is_empty() {
        let lines: Vec<String> = done
            .iter()
            .map(|c| format!("- {} {}", label(c), c.title))
            .collect();
        sections.push(format!("Recently Done:\n{}", lines.join("\n")));
    }

    sections.join("\n\n")
}

fn new_prefixed_id(prefix: &str) -> Result<String, StudioError> {
    crate::ids::new_prefixed_id::<8>(prefix)
}

fn is_git_repo(root: &Path) -> bool {
    meerai_host::is_git_repo(root)
}

fn ensure_no_open_requirement_blockers(cr: &StudioChangeRequest) -> Result<(), StudioError> {
    let open = cr.open_requirement_blockers();
    if !open.is_empty() {
        let labels: Vec<&str> = open.iter().map(|b| b.title.as_str()).collect();
        return Err(StudioError::Conflict(format!(
            "ticket {} is blocked by unresolved requirement(s): {}",
            if cr.issue_key.is_empty() {
                cr.id.as_str()
            } else {
                cr.issue_key.as_str()
            },
            labels.join("; ")
        )));
    }
    if cr.status == StudioChangeRequestStatus::Blocked {
        return Err(StudioError::Conflict(format!(
            "ticket {} is marked blocked; resolve its requirements before moving to To Do",
            if cr.issue_key.is_empty() {
                cr.id.as_str()
            } else {
                cr.issue_key.as_str()
            }
        )));
    }
    Ok(())
}

pub(crate) fn format_resolved_requirement_notes(cr: &StudioChangeRequest) -> Option<String> {
    let resolved: Vec<String> = cr
        .requirement_blockers
        .iter()
        .filter(|b| b.status == crate::board_store::StudioRequirementBlockerStatus::Resolved)
        .map(|b| {
            let note = b
                .resolution_note
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Resolved by operator");
            format!("- [{}] {}: {}", b.kind.as_str(), b.title, note)
        })
        .collect();
    if resolved.is_empty() {
        None
    } else {
        Some(format!(
            "Resolved Requirements / Operator Inputs:\n{}",
            resolved.join("\n")
        ))
    }
}

fn truncate_for_prompt(raw: &str, max_bytes: usize) -> String {
    if raw.len() <= max_bytes {
        return raw.to_string();
    }
    let mut end = max_bytes;
    while !raw.is_char_boundary(end) {
        end -= 1;
    }
    format!("{} [truncated]", &raw[..end])
}

impl StudioEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn add_requirement_blocker(
        &self,
        project_id: &str,
        cr_id: &str,
        kind: crate::board_store::StudioRequirementBlockerKind,
        title: &str,
        detail: &str,
        suggested_action: Option<String>,
        actor: &str,
    ) -> Result<
        (
            StudioChangeRequest,
            crate::board_store::StudioRequirementBlocker,
        ),
        StudioError,
    > {
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "blocker title must not be empty".to_string(),
            ));
        }
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let now = meerai_core::env::now_millis() as i64;
        let blocker = crate::board_store::StudioRequirementBlocker {
            id: new_prefixed_id("req")?,
            kind,
            status: crate::board_store::StudioRequirementBlockerStatus::Open,
            title: title.to_string(),
            detail: detail.trim().to_string(),
            suggested_action: suggested_action
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            resolution_note: None,
            created_by: (!actor.trim().is_empty()).then(|| actor.trim().to_string()),
            created_at_ms: now,
            resolved_at_ms: None,
        };
        let mut blockers = cr.requirement_blockers.clone();
        blockers.push(blocker.clone());
        let next_status = matches!(
            cr.status,
            StudioChangeRequestStatus::Planned
                | StudioChangeRequestStatus::Draft
                | StudioChangeRequestStatus::Queued
        )
        .then_some(StudioChangeRequestStatus::Blocked);
        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    requirement_blockers: Some(blockers),
                    status: next_status,
                    actor: Some(actor.to_string()),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        self.append_cr_log(
            project_id,
            &updated.id,
            "decision",
            actor,
            format!("Blocked by missing {}: {}", kind.as_str(), title),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok((updated, blocker))
    }

    pub fn resolve_requirement_blocker(
        &self,
        project_id: &str,
        cr_id: &str,
        blocker_id: &str,
        resolution_note: Option<&str>,
        actor: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let now = meerai_core::env::now_millis() as i64;
        let mut blockers = cr.requirement_blockers.clone();
        let Some(target) = blockers.iter_mut().find(|b| b.id == blocker_id) else {
            return Err(StudioError::NotFound(format!(
                "requirement blocker '{blocker_id}'"
            )));
        };
        let title = target.title.clone();
        target.status = crate::board_store::StudioRequirementBlockerStatus::Resolved;
        target.resolution_note = resolution_note
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        target.resolved_at_ms = Some(now);
        let any_open = blockers
            .iter()
            .any(|b| b.status == crate::board_store::StudioRequirementBlockerStatus::Open);
        let next_status = if !any_open && cr.status == StudioChangeRequestStatus::Blocked {
            Some(StudioChangeRequestStatus::Planned)
        } else {
            None
        };
        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    requirement_blockers: Some(blockers),
                    status: next_status,
                    actor: Some(actor.to_string()),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let note_suffix = resolution_note
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        self.append_cr_log(
            project_id,
            &updated.id,
            "decision",
            actor,
            format!("Resolved requirement blocker: {title}{note_suffix}"),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    fn resolve_worktree_data_dir(&self, root: &Path) -> PathBuf {
        root.join(".meerai")
    }

    fn resolve_existing_worktree_data_dir(
        &self,
        root: &Path,
        existing_worktree_path: Option<&str>,
        cr_id: &str,
    ) -> PathBuf {
        let project_dir = self.resolve_worktree_data_dir(root);
        let Some(raw) = existing_worktree_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return project_dir;
        };
        let target = Path::new(raw);
        let canon_target = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
        let mut candidates = vec![project_dir.clone()];
        if let Some(studio_data_dir) = self.data_dir() {
            candidates.push(studio_data_dir.to_path_buf());
        }
        candidates.push(root.join(".meerai").join("studio-data"));
        for candidate in candidates {
            let expected = meerai_host::worktree::worktree_path(&candidate, cr_id);
            let canon_expected =
                std::fs::canonicalize(&expected).unwrap_or_else(|_| expected.clone());
            if target == expected || canon_target == canon_expected {
                return candidate;
            }
        }
        project_dir
    }

    pub fn list_initiatives(&self, project_id: &str) -> Result<Vec<StudioInitiative>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_list_initiatives(project_id)
    }

    pub fn create_initiative(
        &self,
        project_id: &str,
        title: &str,
        description: &str,
        sort_order: i64,
        target_date: Option<String>,
    ) -> Result<StudioInitiative, StudioError> {
        let _ = self.get_project(project_id)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "initiative title must not be empty".to_string(),
            ));
        }
        let initiative = self.store_create_initiative(NewStudioInitiative {
            id: new_prefixed_id("sms")?,
            project_id: project_id.to_string(),
            title: title.to_string(),
            description: description.trim().to_string(),
            goals: Vec::new(),
            non_goals: Vec::new(),
            constraints: Vec::new(),
            status: StudioInitiativeStatus::Planned,
            sort_order,
            target_date: target_date.and_then(|d| {
                let t = d.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
        })?;
        self.emit(StudioEvent::InitiativeUpdated {
            project_id: project_id.to_string(),
            initiative_id: initiative.id.clone(),
            status: initiative.status.as_str().to_string(),
        });
        Ok(initiative)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_initiative_with_details(
        &self,
        project_id: &str,
        title: &str,
        description: &str,
        goals: Vec<String>,
        non_goals: Vec<String>,
        constraints: Vec<String>,
        sort_order: i64,
        target_date: Option<String>,
    ) -> Result<StudioInitiative, StudioError> {
        let _ = self.get_project(project_id)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "initiative title must not be empty".to_string(),
            ));
        }
        let initiative = self.store_create_initiative(NewStudioInitiative {
            id: new_prefixed_id("sms")?,
            project_id: project_id.to_string(),
            title: title.to_string(),
            description: description.trim().to_string(),
            goals,
            non_goals,
            constraints,
            status: StudioInitiativeStatus::Planned,
            sort_order,
            target_date: target_date.and_then(|d| {
                let t = d.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
        })?;
        self.emit(StudioEvent::InitiativeUpdated {
            project_id: project_id.to_string(),
            initiative_id: initiative.id.clone(),
            status: initiative.status.as_str().to_string(),
        });
        Ok(initiative)
    }

    pub fn list_epics(
        &self,
        project_id: &str,
        initiative_id: Option<&str>,
    ) -> Result<Vec<StudioEpic>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_list_epics(project_id, initiative_id)
    }

    pub fn get_epic(
        &self,
        project_id: &str,
        epic_id: &str,
    ) -> Result<Option<StudioEpic>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_get_epic(project_id, epic_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_epic(
        &self,
        project_id: &str,
        initiative_id: Option<String>,
        title: &str,
        brief: &str,
        priority: Option<StudioIssuePriority>,
        acceptance_goals: Vec<String>,
        sort_order: i64,
    ) -> Result<StudioEpic, StudioError> {
        let _ = self.get_project(project_id)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "epic title must not be empty".to_string(),
            ));
        }
        let initiative_id = initiative_id.and_then(|m| {
            let t = m.trim().to_string();
            (!t.is_empty()).then_some(t)
        });
        let epic = self.store_create_epic(NewStudioEpic {
            id: new_prefixed_id("sep")?,
            project_id: project_id.to_string(),
            initiative_id,
            title: title.to_string(),
            brief: brief.trim().to_string(),
            status: StudioEpicStatus::Planned,
            priority: priority.unwrap_or(StudioIssuePriority::Medium),
            acceptance_goals,
            sort_order,
        })?;
        self.emit(StudioEvent::EpicUpdated {
            project_id: project_id.to_string(),
            epic_id: epic.id.clone(),
            status: epic.status.as_str().to_string(),
        });
        Ok(epic)
    }

    pub fn update_epic(
        &self,
        project_id: &str,
        epic_id: &str,
        patch: StudioEpicPatch,
    ) -> Result<StudioEpic, StudioError> {
        let _ = self.get_project(project_id)?;
        let updated = self
            .store_update_epic(project_id, epic_id, patch)?
            .ok_or_else(|| StudioError::NotFound(format!("epic '{epic_id}'")))?;
        self.emit(StudioEvent::EpicUpdated {
            project_id: project_id.to_string(),
            epic_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    pub fn delete_epic(&self, project_id: &str, epic_id: &str) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let deleted = self.store_delete_epic(project_id, epic_id)?;
        if deleted {
            self.emit(StudioEvent::EpicUpdated {
                project_id: project_id.to_string(),
                epic_id: epic_id.to_string(),
                status: "deleted".to_string(),
            });
        }
        Ok(deleted)
    }

    pub fn update_initiative(
        &self,
        project_id: &str,
        initiative_id: &str,
        patch: StudioInitiativePatch,
    ) -> Result<StudioInitiative, StudioError> {
        let _ = self.get_project(project_id)?;
        let updated = self
            .store_update_initiative(project_id, initiative_id, patch)?
            .ok_or_else(|| StudioError::NotFound(format!("initiative '{initiative_id}'")))?;
        self.emit(StudioEvent::InitiativeUpdated {
            project_id: project_id.to_string(),
            initiative_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    pub fn delete_initiative(
        &self,
        project_id: &str,
        initiative_id: &str,
    ) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let deleted = self.store_delete_initiative(project_id, initiative_id)?;
        if deleted {
            self.emit(StudioEvent::InitiativeUpdated {
                project_id: project_id.to_string(),
                initiative_id: initiative_id.to_string(),
                status: "deleted".to_string(),
            });
        }
        Ok(deleted)
    }

    pub fn list_change_requests(
        &self,
        project_id: &str,
        initiative_id: Option<&str>,
        status: Option<StudioChangeRequestStatus>,
    ) -> Result<Vec<StudioChangeRequest>, StudioError> {
        self.list_change_requests_filtered(project_id, initiative_id, None, status)
    }

    pub fn list_change_requests_filtered(
        &self,
        project_id: &str,
        initiative_id: Option<&str>,
        epic_id: Option<&str>,
        status: Option<StudioChangeRequestStatus>,
    ) -> Result<Vec<StudioChangeRequest>, StudioError> {
        let _ = self.get_project(project_id)?;
        let mut items = self.store_list_change_requests(project_id, status)?;
        if let Some(mid) = initiative_id.map(str::trim).filter(|s| !s.is_empty()) {
            items.retain(|cr| cr.initiative_id.as_deref() == Some(mid));
        }
        if let Some(eid) = epic_id.map(str::trim).filter(|s| !s.is_empty()) {
            items.retain(|cr| cr.epic_id.as_deref() == Some(eid));
        }
        Ok(items)
    }

    pub fn list_board_columns(
        &self,
        project_id: &str,
    ) -> Result<Vec<StudioBoardColumn>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_list_board_columns(project_id)
    }

    pub fn create_board_column(
        &self,
        project_id: &str,
        label: &str,
    ) -> Result<StudioBoardColumn, StudioError> {
        let _ = self.get_project(project_id)?;
        let label = label.trim();
        if label.is_empty() {
            return Err(StudioError::InvalidInput(
                "column label must not be empty".to_string(),
            ));
        }
        let col = self.store_create_board_column(project_id, label)?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: col.id.clone(),
            status: "column_created".to_string(),
        });
        Ok(col)
    }

    pub fn rename_board_column(
        &self,
        project_id: &str,
        column_id: &str,
        label: &str,
    ) -> Result<StudioBoardColumn, StudioError> {
        let _ = self.get_project(project_id)?;
        let label = label.trim();
        if label.is_empty() {
            return Err(StudioError::InvalidInput(
                "column label must not be empty".to_string(),
            ));
        }
        let col = self
            .store_rename_board_column(project_id, column_id, label)?
            .ok_or_else(|| StudioError::NotFound(format!("board column '{column_id}'")))?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: col.id.clone(),
            status: "column_renamed".to_string(),
        });
        Ok(col)
    }

    pub fn delete_board_column(
        &self,
        project_id: &str,
        column_id: &str,
    ) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let deleted = self.store_delete_board_column(project_id, column_id)?;
        if deleted {
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: column_id.to_string(),
                status: "column_deleted".to_string(),
            });
        }
        Ok(deleted)
    }

    pub fn create_change_request(
        &self,
        project_id: &str,
        initiative_id: Option<String>,
        title: &str,
        brief: &str,
        acceptance_criteria: Vec<String>,
        execution_mode: Option<StudioExecutionMode>,
    ) -> Result<StudioChangeRequest, StudioError> {
        self.create_change_request_with_meta(
            project_id,
            initiative_id,
            title,
            brief,
            acceptance_criteria,
            execution_mode,
            None,
            None,
            None,
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_change_request_with_meta(
        &self,
        project_id: &str,
        initiative_id: Option<String>,
        title: &str,
        brief: &str,
        acceptance_criteria: Vec<String>,
        execution_mode: Option<StudioExecutionMode>,
        status: Option<StudioChangeRequestStatus>,
        priority: Option<StudioIssuePriority>,
        assignee: Option<String>,
        column_id: Option<String>,
        origin: Option<StudioTicketOrigin>,
    ) -> Result<StudioChangeRequest, StudioError> {
        self.create_change_request_in_repo(
            project_id,
            initiative_id,
            None,
            title,
            brief,
            acceptance_criteria,
            execution_mode,
            status,
            priority,
            assignee,
            column_id,
            origin,
        )
    }

    pub(crate) fn cr_repo_root(
        &self,
        project_id: &str,
        cr: &StudioChangeRequest,
        require_write: bool,
    ) -> Result<PathBuf, StudioError> {
        self.resolve_project_root_for_repo(project_id, cr.repo_alias.as_deref(), require_write)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_change_request_in_repo(
        &self,
        project_id: &str,
        initiative_id: Option<String>,
        repo_alias: Option<String>,
        title: &str,
        brief: &str,
        acceptance_criteria: Vec<String>,
        execution_mode: Option<StudioExecutionMode>,
        status: Option<StudioChangeRequestStatus>,
        priority: Option<StudioIssuePriority>,
        assignee: Option<String>,
        column_id: Option<String>,
        origin: Option<StudioTicketOrigin>,
    ) -> Result<StudioChangeRequest, StudioError> {
        self.create_change_request_internal(
            project_id,
            initiative_id,
            repo_alias,
            None,
            title,
            brief,
            acceptance_criteria,
            execution_mode,
            status,
            priority,
            assignee,
            column_id,
            origin,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_change_request_internal(
        &self,
        project_id: &str,
        initiative_id: Option<String>,
        repo_alias: Option<String>,
        source_review_id: Option<String>,
        title: &str,
        brief: &str,
        acceptance_criteria: Vec<String>,
        execution_mode: Option<StudioExecutionMode>,
        status: Option<StudioChangeRequestStatus>,
        priority: Option<StudioIssuePriority>,
        assignee: Option<String>,
        column_id: Option<String>,
        origin: Option<StudioTicketOrigin>,
    ) -> Result<StudioChangeRequest, StudioError> {
        let _ = self.get_project(project_id)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "change request title must not be empty".to_string(),
            ));
        }
        if let Some(mid) = initiative_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let _ = self
                .store_get_initiative(project_id, mid)?
                .ok_or_else(|| StudioError::NotFound(format!("initiative '{mid}'")))?;
        }
        let normalized_repo =
            crate::board_store::normalize_optional_repo_alias(repo_alias.as_deref())?;
        let root = self
            .resolve_project_root_for_repo(project_id, normalized_repo.as_deref(), false)
            .ok();
        let can_git_worktree = root.as_deref().is_some_and(is_git_repo);
        let resolved_mode = match execution_mode {
            Some(StudioExecutionMode::GitWorktree) if can_git_worktree => {
                StudioExecutionMode::GitWorktree
            }
            Some(StudioExecutionMode::GitWorktree) => StudioExecutionMode::CheckpointDirect,
            Some(StudioExecutionMode::CheckpointDirect) => StudioExecutionMode::CheckpointDirect,
            Some(StudioExecutionMode::Auto) | None => StudioExecutionMode::Auto,
        };
        let cr = self.store_create_change_request(NewStudioChangeRequest {
            id: new_prefixed_id("scr")?,
            project_id: project_id.to_string(),
            initiative_id: initiative_id.and_then(|m| {
                let t = m.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
            epic_id: None,
            repo_alias: normalized_repo,
            source_review_id: source_review_id.and_then(|r| {
                let t = r.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
            title: title.to_string(),
            brief: brief.trim().to_string(),
            acceptance_criteria,
            depends_on: Vec::new(),
            owned_paths: Vec::new(),
            requirement_blockers: Vec::new(),
            status: status.unwrap_or(StudioChangeRequestStatus::Planned),
            priority: priority.unwrap_or(StudioIssuePriority::Medium),
            assignee: assignee.and_then(|a| {
                let t = a.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
            column_id: column_id.and_then(|c| {
                let t = c.trim().to_string();
                (!t.is_empty()).then_some(t)
            }),
            origin: origin.unwrap_or(StudioTicketOrigin::Operator),
            execution_mode: resolved_mode,
            worktree_path: None,
            base_checkpoint_id: None,
            head_checkpoint_id: None,
            thread_id: None,
            sort_order: None,
        })?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr.id.clone(),
            status: cr.status.as_str().to_string(),
        });
        Ok(cr)
    }

    pub fn add_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        title: &str,
        role_id: Option<&str>,
        prompt_text: Option<&str>,
        status: Option<StudioSubtaskStatus>,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        self.add_cr_subtask_with_options(
            project_id,
            cr_id,
            title,
            role_id,
            prompt_text,
            status,
            Vec::new(),
            StudioSubtaskKind::Implementation,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_cr_subtask_with_options(
        &self,
        project_id: &str,
        cr_id: &str,
        title: &str,
        role_id: Option<&str>,
        prompt_text: Option<&str>,
        status: Option<StudioSubtaskStatus>,
        depends_on: Vec<String>,
        kind: StudioSubtaskKind,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let (cr, existing_subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot add a subtask to an already applied change request".to_string(),
            ));
        }
        let title = title.trim();
        if title.is_empty() {
            return Err(StudioError::InvalidInput(
                "subtask title must not be empty".to_string(),
            ));
        }
        let mut normalized_deps = Vec::new();
        for raw_dep in depends_on {
            let dep = raw_dep.trim();
            if dep.is_empty() {
                continue;
            }
            if !existing_subtasks.iter().any(|s| s.id == dep) {
                return Err(StudioError::InvalidInput(format!(
                    "subtask dependency '{dep}' not found on CR '{cr_id}'"
                )));
            }
            if !normalized_deps.iter().any(|d: &String| d == dep) {
                normalized_deps.push(dep.to_string());
            }
        }
        let resolved_role = role_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| cr.assignee.clone())
            .unwrap_or_else(|| {
                let reviewer = self
                    .get_project_automation_policy(project_id)
                    .map(|p| p.reviewer_role)
                    .unwrap_or_default();
                self.resolve_default_coder_role(project_id, &reviewer)
            });
        let st = self.create_cr_subtask(
            project_id,
            NewStudioCrSubtask {
                id: new_prefixed_id("sst")?,
                change_request_id: cr.id.clone(),
                project_id: project_id.to_string(),
                role_id: resolved_role,
                title: title.to_string(),
                prompt_text: prompt_text.unwrap_or("").trim().to_string(),
                depends_on: normalized_deps,
                status: status.unwrap_or(StudioSubtaskStatus::Pending),
                kind,
                sort_order: None,
                job_id: None,
                thread_id: None,
                output_paths: Vec::new(),
                handoff_note: None,
            },
        )?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr.id.clone(),
            status: cr.status.as_str().to_string(),
        });
        let updated_cr = self
            .store_get_change_request(project_id, &cr.id)?
            .unwrap_or(cr);
        Ok((updated_cr, st))
    }

    pub fn patch_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        mut patch: StudioCrSubtaskPatch,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        let existing = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        let status_changed = patch.status.is_some();
        if let Some(status) = patch.status {
            if existing.status == StudioSubtaskStatus::Running
                && status != StudioSubtaskStatus::Running
            {
                return Err(StudioError::Conflict(
                    "pause or stop the running subtask before changing its status".to_string(),
                ));
            }
            if status == StudioSubtaskStatus::Running
                && existing.status != StudioSubtaskStatus::Running
            {
                return Err(StudioError::Conflict(
                    "use start or resume to run a subtask".to_string(),
                ));
            }
            patch.completed_at_ms = Some(if status == StudioSubtaskStatus::Completed {
                Some(meerai_core::env::now_millis() as i64)
            } else {
                None
            });
        }
        let st = self
            .update_cr_subtask(project_id, subtask_id, patch)?
            .ok_or_else(|| StudioError::NotFound(format!("subtask '{subtask_id}'")))?;
        let mut updated_cr = self
            .store_get_change_request(project_id, cr_id)?
            .unwrap_or(cr);
        let mut started_review = false;
        let mut started_queue = false;
        if status_changed {
            let latest_subtasks = self.list_cr_subtasks(project_id, cr_id)?;
            let any_running = latest_subtasks
                .iter()
                .any(|s| s.status == StudioSubtaskStatus::Running);
            let all_non_review_done = !latest_subtasks.is_empty()
                && latest_subtasks
                    .iter()
                    .filter(|s| s.kind != StudioSubtaskKind::Review)
                    .all(|s| s.status == StudioSubtaskStatus::Completed);
            if updated_cr.status == StudioChangeRequestStatus::InProgress && !any_running {
                let target_status = if all_non_review_done {
                    StudioChangeRequestStatus::InReview
                } else {
                    StudioChangeRequestStatus::Paused
                };
                updated_cr = self
                    .store_update_change_request(
                        project_id,
                        cr_id,
                        StudioChangeRequestPatch {
                            status: Some(target_status),
                            column_id: Some(None),
                            attention_reason: all_non_review_done.then_some(None),
                            ..Default::default()
                        },
                    )?
                    .unwrap_or(updated_cr);
                started_review = all_non_review_done;
                started_queue = true;
            } else if updated_cr.status == StudioChangeRequestStatus::InReview
                && !any_running
                && !all_non_review_done
                && st.kind != StudioSubtaskKind::Review
            {
                updated_cr = self
                    .store_update_change_request(
                        project_id,
                        cr_id,
                        StudioChangeRequestPatch {
                            status: Some(StudioChangeRequestStatus::Paused),
                            column_id: Some(None),
                            last_review_verdict: Some(None),
                            last_review_summary: Some(None),
                            ..Default::default()
                        },
                    )?
                    .unwrap_or(updated_cr);
                started_review = true;
                started_queue = true;
            }
        }
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated_cr.id.clone(),
            status: updated_cr.status.as_str().to_string(),
        });
        if started_review {
            self.try_start_next_pending_review(project_id);
        }
        if started_queue {
            self.try_start_next_queued_cr(project_id);
        }
        Ok((updated_cr, st))
    }

    fn cleanup_subtask_runtime_work(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask: &StudioCrSubtask,
    ) -> Result<CrRuntimeWork, StudioError> {
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        let st_jobs = Self::jobs_for_subtask(&jobs, subtask);
        let job_ids: Vec<String> = st_jobs.iter().map(|j| j.id.clone()).collect();
        for job in &st_jobs {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
            }
        }
        let thread_ids: Vec<String> = subtask.thread_id.iter().cloned().collect();
        self.clear_subtask_rate_limit_attempts(&subtask.id);
        Ok(CrRuntimeWork {
            jobs: st_jobs,
            job_ids,
            thread_ids,
        })
    }

    fn pause_cr_if_idle(
        &self,
        project_id: &str,
        cr: StudioChangeRequest,
    ) -> Result<(StudioChangeRequest, bool), StudioError> {
        let remaining_running = self
            .list_cr_subtasks(project_id, &cr.id)?
            .into_iter()
            .any(|s| s.status == StudioSubtaskStatus::Running);
        let should_pause = cr.status == StudioChangeRequestStatus::InProgress && !remaining_running;
        if !should_pause {
            return Ok((cr, false));
        }
        let cr_id = cr.id;
        let updated = self
            .store_update_change_request(
                project_id,
                &cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Paused),
                    column_id: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        Ok((updated, true))
    }

    pub fn remove_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
    ) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot delete a subtask on an already applied change request".to_string(),
            ));
        }
        let subtask = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .cloned()
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        let work = self.cleanup_subtask_runtime_work(project_id, &cr.id, &subtask)?;
        let deleted = self.delete_cr_subtask(project_id, &subtask.id)?;
        if deleted {
            for sibling in subtasks {
                if sibling.id != subtask.id && sibling.depends_on.iter().any(|d| d == &subtask.id) {
                    let depends_on = sibling
                        .depends_on
                        .into_iter()
                        .filter(|d| d != &subtask.id)
                        .collect();
                    let _ = self.update_cr_subtask(
                        project_id,
                        &sibling.id,
                        StudioCrSubtaskPatch {
                            depends_on: Some(depends_on),
                            ..Default::default()
                        },
                    );
                }
            }
            let _ = self
                .store()
                .studio()
                .delete_subtask_logs(project_id, &cr.id, &subtask.id);
            self.delete_jobs_and_emit(project_id, &work.job_ids);
            self.cleanup_job_sessions(&work.jobs, &work.thread_ids);
            let (updated_cr, paused) = self.pause_cr_if_idle(project_id, cr)?;
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: updated_cr.id.clone(),
                status: updated_cr.status.as_str().to_string(),
            });
            if paused {
                self.try_start_next_pending_review(project_id);
                self.try_start_next_queued_cr(project_id);
            }
        }
        Ok(deleted)
    }

    pub fn cancel_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        actor: Option<&str>,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot cancel a subtask on an already applied change request".to_string(),
            ));
        }
        let subtask = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .cloned()
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        if subtask.status == StudioSubtaskStatus::Completed {
            return Err(StudioError::Conflict(
                "cannot cancel an already completed subtask".to_string(),
            ));
        }
        let actor_label = actor
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("operator");
        let work = self.cleanup_subtask_runtime_work(project_id, &cr.id, &subtask)?;
        self.delete_jobs_and_emit(project_id, &work.job_ids);
        self.cleanup_job_sessions(&work.jobs, &work.thread_ids);
        let updated_subtask = self
            .update_cr_subtask(
                project_id,
                &subtask.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Cancelled),
                    job_id: Some(None),
                    thread_id: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("subtask '{subtask_id}'")))?;
        let (updated_cr, paused) = self.pause_cr_if_idle(project_id, cr)?;
        self.append_cr_log(
            project_id,
            &updated_cr.id,
            "decision",
            actor_label,
            format!(
                "Cancelled subtask '{}' ({})",
                updated_subtask.title, updated_subtask.role_id
            ),
        );
        let _ = self.store_append_cr_history(
            project_id,
            &updated_cr.id,
            actor_label,
            "subtask_cancelled",
            format!(
                "Cancelled subtask \"{}\" ({})",
                updated_subtask.title, updated_subtask.role_id
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated_cr.id.clone(),
            status: updated_cr.status.as_str().to_string(),
        });
        if paused {
            self.try_start_next_pending_review(project_id);
            self.try_start_next_queued_cr(project_id);
        }
        Ok((updated_cr, updated_subtask))
    }

    pub fn move_cr_subtask(
        &self,
        project_id: &str,
        subtask_id: &str,
        target_cr_id: &str,
        target_index: usize,
    ) -> Result<(String, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (source_cr_id, st) =
            self.store_move_cr_subtask(project_id, subtask_id, target_cr_id, target_index)?;
        let target_status = self
            .store_get_change_request(project_id, target_cr_id)?
            .map(|c| c.status.as_str().to_string())
            .unwrap_or_else(|| "planned".to_string());
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: target_cr_id.to_string(),
            status: target_status,
        });
        if source_cr_id != target_cr_id {
            let source_status = self
                .store_get_change_request(project_id, &source_cr_id)?
                .map(|c| c.status.as_str().to_string())
                .unwrap_or_else(|| "planned".to_string());
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: source_cr_id.clone(),
                status: source_status,
            });
        }
        Ok((source_cr_id, st))
    }

    pub fn get_change_request_detail(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<(StudioChangeRequest, Vec<StudioCrSubtask>), StudioError> {
        let _ = self.get_project(project_id)?;
        let cr = self
            .store_get_change_request(project_id, cr_id)?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let subtasks = self.list_cr_subtasks(project_id, cr_id)?;
        Ok((cr, subtasks))
    }

    pub fn update_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        mut patch: StudioChangeRequestPatch,
    ) -> Result<StudioChangeRequest, StudioError> {
        let (prev, _) = self.get_change_request_detail(project_id, cr_id)?;
        let effective_blockers = patch
            .requirement_blockers
            .as_deref()
            .unwrap_or(&prev.requirement_blockers);
        let has_open_blockers = effective_blockers
            .iter()
            .any(|b| b.status == crate::board_store::StudioRequirementBlockerStatus::Open);
        if matches!(
            patch.status,
            Some(StudioChangeRequestStatus::Queued | StudioChangeRequestStatus::InProgress)
        ) {
            if has_open_blockers {
                let titles: Vec<&str> = effective_blockers
                    .iter()
                    .filter(|b| {
                        b.status == crate::board_store::StudioRequirementBlockerStatus::Open
                    })
                    .map(|b| b.title.as_str())
                    .collect();
                return Err(StudioError::Conflict(format!(
                    "cannot move ticket {} to To Do/In Progress while requirement blocker(s) remain open: {}",
                    if prev.issue_key.is_empty() {
                        prev.id.as_str()
                    } else {
                        prev.issue_key.as_str()
                    },
                    titles.join("; ")
                )));
            }
            if prev.status == StudioChangeRequestStatus::Blocked
                && patch.requirement_blockers.is_none()
            {
                return Err(StudioError::Conflict(format!(
                    "ticket {} is blocked; resolve its requirements before moving to To Do",
                    if prev.issue_key.is_empty() {
                        prev.id.as_str()
                    } else {
                        prev.issue_key.as_str()
                    }
                )));
            }
        }
        if patch.requirement_blockers.is_some() {
            if has_open_blockers {
                let candidate_status = patch.status.unwrap_or(prev.status);
                if matches!(
                    candidate_status,
                    StudioChangeRequestStatus::Planned
                        | StudioChangeRequestStatus::Draft
                        | StudioChangeRequestStatus::Queued
                ) {
                    patch.status = Some(StudioChangeRequestStatus::Blocked);
                }
            } else if prev.status == StudioChangeRequestStatus::Blocked && patch.status.is_none() {
                patch.status = Some(StudioChangeRequestStatus::Planned);
            }
        }
        let mut halted_active = false;
        if let Some(next_status) = patch.status {
            let moving_away_from_active = (matches!(
                prev.status,
                StudioChangeRequestStatus::InProgress
                    | StudioChangeRequestStatus::InReview
                    | StudioChangeRequestStatus::Queued
            ) && matches!(
                next_status,
                StudioChangeRequestStatus::Draft
                    | StudioChangeRequestStatus::Planned
                    | StudioChangeRequestStatus::Blocked
                    | StudioChangeRequestStatus::Paused
                    | StudioChangeRequestStatus::Cancelled
                    | StudioChangeRequestStatus::Applied
            )) || (prev.status
                == StudioChangeRequestStatus::InProgress
                && next_status == StudioChangeRequestStatus::InReview)
                || (prev.status == StudioChangeRequestStatus::InReview
                    && next_status == StudioChangeRequestStatus::Queued);
            if moving_away_from_active {
                let next_st = if matches!(
                    next_status,
                    StudioChangeRequestStatus::Cancelled | StudioChangeRequestStatus::Applied
                ) {
                    StudioSubtaskStatus::Cancelled
                } else {
                    StudioSubtaskStatus::Paused
                };
                halted_active = self.cancel_active_cr_work(project_id, cr_id, next_st)?;
            }
        }
        let updated = self
            .store_update_change_request(project_id, cr_id, patch)?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        if prev.status != updated.status {
            self.append_cr_log(
                project_id,
                &updated.id,
                "info",
                "scheduler",
                format!(
                    "Status changed: {} -> {}",
                    prev.status.as_str(),
                    updated.status.as_str()
                ),
            );
            if updated.status == StudioChangeRequestStatus::Cancelled {
                let _ = self.write_ticket_history_summary(project_id, &updated.id);
            }
        }
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        if halted_active {
            self.try_start_next_pending_review(project_id);
            self.try_start_next_queued_cr(project_id);
        } else if prev.status == StudioChangeRequestStatus::InProgress
            && matches!(
                updated.status,
                StudioChangeRequestStatus::InReview
                    | StudioChangeRequestStatus::Applied
                    | StudioChangeRequestStatus::Cancelled
                    | StudioChangeRequestStatus::Planned
            )
        {
            self.try_start_next_queued_cr(project_id);
        }
        Ok(updated)
    }

    pub fn list_cr_jobs(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<Vec<StudioGenerationJob>, StudioError> {
        let (_, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        let subtask_job_ids: Vec<String> = subtasks.into_iter().filter_map(|s| s.job_id).collect();
        Ok(self
            .store()
            .studio()
            .list_jobs_for_cr(project_id, cr_id, &subtask_job_ids)?)
    }

    fn resolve_scheduler_llm(
        &self,
        project_id: &str,
        advisor_role: Option<&str>,
    ) -> Option<(String, String, String)> {
        let preferred = advisor_role
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("product-manager");
        let fallback = if preferred == "product-manager" {
            "director"
        } else {
            "product-manager"
        };
        match self.resolve_effective_worker_llm(project_id, preferred) {
            Ok((Some(provider), Some(model), _)) => Some((preferred.to_string(), provider, model)),
            _ => match self.resolve_effective_worker_llm(project_id, fallback) {
                Ok((Some(provider), Some(model), _)) => {
                    Some((fallback.to_string(), provider, model))
                }
                _ => None,
            },
        }
    }

    fn queue_cr_decision(
        &self,
        project_id: &str,
        cr_id: &str,
        decided_by: &str,
        reason: String,
        log_style: QueueLogStyle,
    ) -> Result<StudioCrScheduleOutcome, StudioError> {
        let updated = self.update_change_request(
            project_id,
            cr_id,
            StudioChangeRequestPatch {
                status: Some(StudioChangeRequestStatus::Queued),
                ..Default::default()
            },
        )?;
        let log_msg = match log_style {
            QueueLogStyle::Prefixed => format!("Queued: {reason}"),
            QueueLogStyle::Direct => reason.clone(),
        };
        self.append_cr_log(project_id, &updated.id, "decision", decided_by, log_msg);
        Ok(StudioCrScheduleOutcome {
            change_request: updated,
            decision: StudioCrScheduleDecision::Queued,
            decided_by: decided_by.to_string(),
            reason,
        })
    }

    pub async fn schedule_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        requested_mode: Option<StudioExecutionMode>,
        schedule: StudioCrScheduleMode,
        advisor_role: Option<&str>,
    ) -> Result<StudioCrScheduleOutcome, StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        ensure_no_open_requirement_blockers(&cr)?;
        let root = self.cr_repo_root(project_id, &cr, true)?;
        let env = meerai_host::worktree::probe_worktree_eligibility(&root);
        let all_crs = self.list_change_requests(project_id, None, None)?;
        let target_repo = cr.effective_repo_alias().to_string();
        let ongoing: Vec<StudioChangeRequest> = all_crs
            .iter()
            .filter(|item| {
                item.status == StudioChangeRequestStatus::InProgress
                    && item.id != cr_id
                    && item.effective_repo_alias() == target_repo
            })
            .cloned()
            .collect();
        let scope_holders: Vec<StudioChangeRequest> = all_crs
            .iter()
            .filter(|item| {
                item.id != cr_id
                    && item.effective_repo_alias() == target_repo
                    && is_unapplied_active_cr(item.status)
            })
            .cloned()
            .collect();
        let unapplied_worktrees: Vec<StudioChangeRequest> = scope_holders
            .iter()
            .filter(|item| has_unapplied_worktree(item))
            .cloned()
            .collect();
        let unapplied_direct: Vec<StudioChangeRequest> = scope_holders
            .iter()
            .filter(|item| has_unapplied_direct_work(item))
            .cloned()
            .collect();
        let unmet_deps = unmet_cr_dependencies(&all_crs, &cr);
        if !unmet_deps.is_empty() {
            let reason = format!(
                "Waiting on prerequisite ticket(s): {}",
                unmet_deps.join(", ")
            );
            if schedule == StudioCrScheduleMode::Parallel {
                return Err(StudioError::Conflict(format!(
                    "cannot start in parallel: {reason}"
                )));
            }
            return self.queue_cr_decision(
                project_id,
                cr_id,
                "scheduler",
                reason,
                QueueLogStyle::Direct,
            );
        }

        match schedule {
            StudioCrScheduleMode::Parallel => {
                let explicit = requested_mode
                    .filter(|m| !m.is_auto())
                    .or_else(|| (!cr.execution_mode.is_auto()).then_some(cr.execution_mode));
                let effective_req_mode = match explicit {
                    Some(StudioExecutionMode::GitWorktree) if env.can_use_worktree() => {
                        Some(StudioExecutionMode::GitWorktree)
                    }
                    Some(StudioExecutionMode::GitWorktree) => {
                        Some(StudioExecutionMode::CheckpointDirect)
                    }
                    Some(StudioExecutionMode::CheckpointDirect) => {
                        Some(StudioExecutionMode::CheckpointDirect)
                    }
                    Some(StudioExecutionMode::Auto) | None => {
                        if env.can_use_worktree() {
                            Some(StudioExecutionMode::GitWorktree)
                        } else {
                            Some(StudioExecutionMode::CheckpointDirect)
                        }
                    }
                };
                let updated = self.execute_change_request(project_id, cr_id, effective_req_mode)?;
                let reason = if ongoing.is_empty() {
                    "Started immediately".to_string()
                } else {
                    format!(
                        "Started immediately in parallel with {} ongoing ticket(s)",
                        ongoing.len()
                    )
                };
                self.append_cr_log(project_id, &updated.id, "decision", "operator", &reason);
                Ok(StudioCrScheduleOutcome {
                    change_request: updated,
                    decision: StudioCrScheduleDecision::StartedParallel,
                    decided_by: "operator".to_string(),
                    reason,
                })
            }
            StudioCrScheduleMode::Queue => {
                let reason = "Queued in To Do to run after ongoing ticket(s) complete".to_string();
                self.queue_cr_decision(project_id, cr_id, "operator", reason, QueueLogStyle::Direct)
            }
            StudioCrScheduleMode::Auto => {
                let explicit_mode = requested_mode
                    .filter(|m| !m.is_auto())
                    .or_else(|| (!cr.execution_mode.is_auto()).then_some(cr.execution_mode));

                if ongoing.is_empty() {
                    let overlapping_holders: Vec<StudioChangeRequest> = scope_holders
                        .iter()
                        .filter(|other| {
                            !cr.owned_paths.is_empty()
                                && !other.owned_paths.is_empty()
                                && owned_paths_conflict(&cr.owned_paths, &other.owned_paths)
                        })
                        .cloned()
                        .collect();
                    if !overlapping_holders.is_empty() {
                        let reason = format!(
                            "Owned paths overlap with unapplied ticket(s): {}",
                            format_cr_labels(&overlapping_holders)
                        );
                        return self.queue_cr_decision(
                            project_id,
                            cr_id,
                            "scheduler",
                            reason,
                            QueueLogStyle::Prefixed,
                        );
                    }
                    let open_for_direct: Vec<StudioChangeRequest> = scope_holders
                        .iter()
                        .filter(|item| {
                            has_unapplied_worktree(item) || has_unapplied_direct_work(item)
                        })
                        .cloned()
                        .collect();
                    if !open_for_direct.is_empty()
                        && (explicit_mode == Some(StudioExecutionMode::CheckpointDirect)
                            || (explicit_mode.is_none() && !env.can_use_worktree()))
                    {
                        let reason = format!(
                            "checkpoint_direct cannot start while unapplied ticket(s) ({}) are open in this repo; switch to git_worktree or apply/revert open ticket(s) first",
                            format_cr_labels(&open_for_direct)
                        );
                        return self.queue_cr_decision(
                            project_id,
                            cr_id,
                            "scheduler",
                            reason,
                            QueueLogStyle::Prefixed,
                        );
                    }
                    if let Some(m) = explicit_mode {
                        let clamped =
                            if m == StudioExecutionMode::GitWorktree && !env.can_use_worktree() {
                                StudioExecutionMode::CheckpointDirect
                            } else {
                                m
                            };
                        let updated =
                            self.execute_change_request(project_id, cr_id, Some(clamped))?;
                        let reason = "No ongoing Change Requests; started immediately".to_string();
                        self.append_cr_log(
                            project_id,
                            &updated.id,
                            "decision",
                            "scheduler",
                            &reason,
                        );
                        return Ok(StudioCrScheduleOutcome {
                            change_request: updated,
                            decision: StudioCrScheduleDecision::StartedNow,
                            decided_by: "scheduler".to_string(),
                            reason,
                        });
                    }

                    let decided_by = "scheduler".to_string();
                    let chosen_mode = if env.can_use_worktree() {
                        StudioExecutionMode::GitWorktree
                    } else {
                        StudioExecutionMode::CheckpointDirect
                    };
                    let reason = "No ongoing Change Requests; started immediately".to_string();

                    let updated =
                        self.execute_change_request(project_id, cr_id, Some(chosen_mode))?;
                    self.append_cr_log(
                        project_id,
                        &updated.id,
                        "decision",
                        &decided_by,
                        format!("Started ({}): {reason}", chosen_mode.as_str()),
                    );
                    return Ok(StudioCrScheduleOutcome {
                        change_request: updated,
                        decision: StudioCrScheduleDecision::StartedNow,
                        decided_by,
                        reason,
                    });
                }

                if ongoing.len() >= MAX_PARALLEL_CRS {
                    let reason =
                        format!("Max parallel limit reached ({MAX_PARALLEL_CRS}); queued in To Do");
                    return self.queue_cr_decision(
                        project_id,
                        cr_id,
                        "scheduler",
                        reason,
                        QueueLogStyle::Prefixed,
                    );
                }

                if has_overlapping_owned_paths(&cr, &scope_holders) {
                    let overlapping_holders: Vec<StudioChangeRequest> = scope_holders
                        .iter()
                        .filter(|other| {
                            !cr.owned_paths.is_empty()
                                && !other.owned_paths.is_empty()
                                && owned_paths_conflict(&cr.owned_paths, &other.owned_paths)
                        })
                        .cloned()
                        .collect();
                    let reason = if overlapping_holders.is_empty() {
                        "Owned paths overlap with ongoing ticket(s)".to_string()
                    } else {
                        format!(
                            "Owned paths overlap with unapplied ticket(s): {}",
                            format_cr_labels(&overlapping_holders)
                        )
                    };
                    return self.queue_cr_decision(
                        project_id,
                        cr_id,
                        "scheduler",
                        reason,
                        QueueLogStyle::Prefixed,
                    );
                }

                if explicit_mode == Some(StudioExecutionMode::CheckpointDirect)
                    && (!unapplied_worktrees.is_empty() || !unapplied_direct.is_empty())
                {
                    let open_for_direct: Vec<StudioChangeRequest> = scope_holders
                        .iter()
                        .filter(|item| {
                            has_unapplied_worktree(item) || has_unapplied_direct_work(item)
                        })
                        .cloned()
                        .collect();
                    let reason = format!(
                        "checkpoint_direct cannot start while unapplied ticket(s) ({}) are open in this repo; switch to git_worktree or apply/revert open ticket(s) first",
                        format_cr_labels(&open_for_direct)
                    );
                    return self.queue_cr_decision(
                        project_id,
                        cr_id,
                        "scheduler",
                        reason,
                        QueueLogStyle::Prefixed,
                    );
                }

                if !env.can_use_worktree() {
                    let reason =
                        "Cannot run in parallel without a committed Git repository".to_string();
                    return self.queue_cr_decision(
                        project_id,
                        cr_id,
                        "scheduler",
                        reason,
                        QueueLogStyle::Prefixed,
                    );
                }

                if explicit_mode == Some(StudioExecutionMode::CheckpointDirect) {
                    let reason =
                        "Queued: checkpoint_direct cannot run in parallel with ongoing ticket(s)"
                            .to_string();
                    return self.queue_cr_decision(
                        project_id,
                        cr_id,
                        "scheduler",
                        reason,
                        QueueLogStyle::Direct,
                    );
                }

                if has_disjoint_owned_paths(&cr, &ongoing) {
                    let reason = "Disjoint owned_paths with ongoing ticket(s); started in parallel Git worktree".to_string();
                    let updated = self.execute_change_request(
                        project_id,
                        cr_id,
                        Some(StudioExecutionMode::GitWorktree),
                    )?;
                    self.append_cr_log(project_id, &updated.id, "decision", "scheduler", &reason);
                    return Ok(StudioCrScheduleOutcome {
                        change_request: updated,
                        decision: StudioCrScheduleDecision::StartedParallel,
                        decided_by: "scheduler".to_string(),
                        reason,
                    });
                }

                let preferred = advisor_role
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("product-manager");
                let mut decided_by = preferred.to_string();
                let mut run_parallel = false;
                let mut reason = "Queued to avoid conflicts with ongoing work".to_string();

                if let Some((role_used, provider, model)) =
                    self.resolve_scheduler_llm(project_id, advisor_role)
                {
                    decided_by = role_used;
                    let system = meerai_core::prompt::STUDIO_CR_SCHEDULER_PROMPT;
                    let mut user_prompt = build_director_orchestration_prompt(
                        env,
                        &all_crs,
                        std::slice::from_ref(&cr),
                    );
                    if let Ok(Some(agents_md)) = self.read_workspace_agents_md(project_id) {
                        user_prompt.push_str("\n\nRepository instructions (AGENTS.md excerpt):\n");
                        user_prompt.push_str(&truncate_for_prompt(agents_md.trim(), 2000));
                    }
                    if let Ok(completion) = self
                        .opener()
                        .complete_prompt(&provider, &model, system, &user_prompt)
                        .await
                    {
                        let decisions =
                            parse_orchestration_decisions(&completion.text, Some(&cr.id));
                        if let Some(dec) =
                            match_decision_for_cr(&decisions, &cr).or_else(|| decisions.first())
                        {
                            run_parallel = dec.action == DirectorScheduleAction::Start;
                            if !dec.reason.is_empty() {
                                reason = dec.reason.clone();
                            }
                        }
                    }
                }

                if run_parallel {
                    let updated = self.execute_change_request(
                        project_id,
                        cr_id,
                        Some(StudioExecutionMode::GitWorktree),
                    )?;
                    self.append_cr_log(
                        project_id,
                        &updated.id,
                        "decision",
                        &decided_by,
                        format!("Run in parallel (git_worktree): {reason}"),
                    );
                    Ok(StudioCrScheduleOutcome {
                        change_request: updated,
                        decision: StudioCrScheduleDecision::StartedParallel,
                        decided_by,
                        reason,
                    })
                } else {
                    self.queue_cr_decision(
                        project_id,
                        cr_id,
                        &decided_by,
                        reason,
                        QueueLogStyle::Prefixed,
                    )
                }
            }
        }
    }

    pub fn has_active_review_job(&self, project_id: &str) -> bool {
        self.has_active_review_job_for_repo(project_id, None)
    }

    pub fn has_active_review_job_for_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
    ) -> bool {
        let Ok(in_review) =
            self.list_change_requests(project_id, None, Some(StudioChangeRequestStatus::InReview))
        else {
            return false;
        };
        let target = repo_alias.map(|s| s.trim().to_ascii_lowercase());
        in_review.iter().any(|cr| {
            if let Some(ref alias) = target
                && cr.effective_repo_alias() != alias
            {
                return false;
            }
            self.list_cr_subtasks(project_id, &cr.id)
                .ok()
                .is_some_and(|sts| {
                    sts.iter().any(|s| {
                        s.kind == StudioSubtaskKind::Review
                            && s.status == StudioSubtaskStatus::Running
                    })
                })
        })
    }

    pub fn pending_review_queue_ids(&self, project_id: &str) -> Vec<String> {
        self.pending_review_queue_ids_for_repo(project_id, None)
    }

    pub fn pending_review_queue_ids_for_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
    ) -> Vec<String> {
        let policy = self
            .get_project_automation_policy(project_id)
            .unwrap_or_default();
        if policy.mode == meerai_store::StudioReviewAutomationMode::Manual {
            return Vec::new();
        }
        let Ok(mut in_review) =
            self.list_change_requests(project_id, None, Some(StudioChangeRequestStatus::InReview))
        else {
            return Vec::new();
        };
        let target = repo_alias.map(|s| s.trim().to_ascii_lowercase());
        if let Some(ref alias) = target {
            in_review.retain(|cr| cr.effective_repo_alias() == alias);
        }
        in_review.sort_by_key(|c| (c.sort_order, c.updated_at_ms, c.id.clone()));
        in_review
            .into_iter()
            .filter(|cr| {
                cr.last_review_verdict.is_none()
                    && cr.review_round < policy.max_review_rounds
                    && self
                        .list_cr_subtasks(project_id, &cr.id)
                        .ok()
                        .is_some_and(|sts| {
                            !sts.iter().any(|s| {
                                matches!(
                                    s.status,
                                    StudioSubtaskStatus::Running | StudioSubtaskStatus::Pending
                                ) || (s.kind == StudioSubtaskKind::Review
                                    && matches!(
                                        s.status,
                                        StudioSubtaskStatus::Failed
                                            | StudioSubtaskStatus::Paused
                                            | StudioSubtaskStatus::Cancelled
                                    ))
                            })
                        })
            })
            .map(|cr| cr.id)
            .collect()
    }

    pub fn review_queue_position(&self, project_id: &str, cr_id: &str) -> Option<u32> {
        let cr = self
            .store_get_change_request(project_id, cr_id)
            .ok()
            .flatten()?;
        let alias = cr.effective_repo_alias();
        let queue = self.pending_review_queue_ids_for_repo(project_id, Some(alias));
        let idx = queue.iter().position(|id| id == cr_id)?;
        if self.has_active_review_job_for_repo(project_id, Some(alias)) || idx > 0 {
            Some((idx + 1) as u32)
        } else {
            None
        }
    }

    pub(crate) fn try_start_next_pending_review(&self, project_id: &str) -> Option<String> {
        use crate::board_store::StudioReviewVerdict;
        let policy = self
            .get_project_automation_policy(project_id)
            .unwrap_or_default();
        if policy.mode == meerai_store::StudioReviewAutomationMode::Manual {
            return None;
        }
        let Ok(in_review) =
            self.list_change_requests(project_id, None, Some(StudioChangeRequestStatus::InReview))
        else {
            return None;
        };
        let mut repos: std::collections::BTreeSet<String> = in_review
            .iter()
            .map(|c| c.effective_repo_alias().to_string())
            .collect();
        if repos.is_empty() {
            return None;
        }
        let mut first_started = None;
        for alias in std::mem::take(&mut repos) {
            if self.has_active_review_job_for_repo(project_id, Some(&alias)) {
                continue;
            }
            for cr_id in self.pending_review_queue_ids_for_repo(project_id, Some(&alias)) {
                match self.trigger_cr_review(project_id, &cr_id, "scheduler") {
                    Ok(_) => {
                        if first_started.is_none() {
                            first_started = Some(cr_id);
                        }
                        break;
                    }
                    Err(err) => {
                        let summary = format!(
                            "Could not start automated review; operator review required: {err}"
                        );
                        let _ = self.store_update_change_request(
                            project_id,
                            &cr_id,
                            StudioChangeRequestPatch {
                                status: Some(StudioChangeRequestStatus::InReview),
                                attention_reason: Some(Some(StudioAttentionReason::ReviewFailed)),
                                last_review_verdict: Some(Some(StudioReviewVerdict::Escalated)),
                                last_review_summary: Some(Some(summary.clone())),
                                actor: Some("reviewer".to_string()),
                                ..Default::default()
                            },
                        );
                        self.append_cr_log(project_id, &cr_id, "decision", "reviewer", summary);
                        self.emit(StudioEvent::ChangeRequestUpdated {
                            project_id: project_id.to_string(),
                            change_request_id: cr_id,
                            status: StudioChangeRequestStatus::InReview.as_str().to_string(),
                        });
                    }
                }
            }
        }
        first_started
    }

    pub async fn schedule_backlog_change_requests(
        &self,
        project_id: &str,
        schedule: StudioCrScheduleMode,
        cr_ids: Option<Vec<String>>,
    ) -> Result<StudioBulkScheduleOutcome, StudioError> {
        let _ = self.get_project(project_id)?;
        let mut all = self.list_change_requests(project_id, None, None)?;
        all.sort_by_key(|c| (c.sort_order, c.created_at_ms, c.id.clone()));
        let filter_set: Option<std::collections::HashSet<String>> = cr_ids.map(|ids| {
            ids.into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        });
        let targets: Vec<StudioChangeRequest> = all
            .into_iter()
            .filter(|cr| {
                let in_backlog = matches!(
                    cr.status,
                    StudioChangeRequestStatus::Planned | StudioChangeRequestStatus::Draft
                );
                let in_filter = filter_set
                    .as_ref()
                    .is_none_or(|set| set.contains(&cr.id) || set.contains(&cr.issue_key));
                in_backlog && in_filter
            })
            .collect();

        let mut outcome = StudioBulkScheduleOutcome::default();
        for cr in targets {
            match self
                .schedule_change_request(
                    project_id,
                    &cr.id,
                    None,
                    schedule,
                    Some("product-manager"),
                )
                .await
            {
                Ok(res) => {
                    if res.decision == StudioCrScheduleDecision::Queued {
                        outcome.queued.push(res.change_request);
                    } else {
                        outcome.started.push(res.change_request);
                    }
                }
                Err(_) => outcome.skipped.push(cr.id),
            }
        }
        Ok(outcome)
    }

    pub async fn orchestrate_todo_change_requests(
        &self,
        project_id: &str,
        advisor_role: Option<&str>,
    ) -> Result<StudioBulkScheduleOutcome, StudioError> {
        let _ = self.get_project(project_id)?;
        let all_crs = self.list_change_requests(project_id, None, None)?;
        let mut repos: std::collections::BTreeSet<String> = all_crs
            .iter()
            .filter(|cr| cr.status == StudioChangeRequestStatus::Queued)
            .map(|cr| cr.effective_repo_alias().to_string())
            .collect();
        let mut combined = StudioBulkScheduleOutcome::default();
        for alias in std::mem::take(&mut repos) {
            let repo_opt = (alias != "primary").then_some(alias.as_str());
            let Ok(root) = self.resolve_project_root_for_repo(project_id, repo_opt, true) else {
                for cr in all_crs.iter().filter(|c| {
                    c.status == StudioChangeRequestStatus::Queued
                        && c.effective_repo_alias() == alias
                }) {
                    combined.skipped.push(cr.id.clone());
                }
                continue;
            };
            let env = meerai_host::worktree::probe_worktree_eligibility(&root);
            let sub = self
                .orchestrate_todo_for_repo(project_id, &alias, env, &all_crs, advisor_role)
                .await?;
            combined.started.extend(sub.started);
            combined.queued.extend(sub.queued);
            combined.skipped.extend(sub.skipped);
        }
        Ok(combined)
    }

    async fn orchestrate_todo_for_repo(
        &self,
        project_id: &str,
        repo_alias: &str,
        env: meerai_host::worktree::WorkspaceWorktreeEligibility,
        all_crs: &[StudioChangeRequest],
        advisor_role: Option<&str>,
    ) -> Result<StudioBulkScheduleOutcome, StudioError> {
        let mut active: Vec<StudioChangeRequest> = all_crs
            .iter()
            .filter(|cr| {
                cr.status == StudioChangeRequestStatus::InProgress
                    && cr.effective_repo_alias() == repo_alias
            })
            .cloned()
            .collect();
        let mut scope_holders: Vec<StudioChangeRequest> = all_crs
            .iter()
            .filter(|cr| {
                cr.effective_repo_alias() == repo_alias && is_unapplied_active_cr(cr.status)
            })
            .cloned()
            .collect();
        let unapplied_worktrees: Vec<StudioChangeRequest> = scope_holders
            .iter()
            .filter(|cr| has_unapplied_worktree(cr))
            .cloned()
            .collect();
        let unapplied_direct: Vec<StudioChangeRequest> = scope_holders
            .iter()
            .filter(|cr| has_unapplied_direct_work(cr))
            .cloned()
            .collect();
        let mut ready_queued: Vec<StudioChangeRequest> = all_crs
            .iter()
            .filter(|cr| {
                cr.status == StudioChangeRequestStatus::Queued
                    && cr.effective_repo_alias() == repo_alias
                    && !cr.has_open_requirement_blockers()
                    && unmet_cr_dependencies(all_crs, cr).is_empty()
            })
            .cloned()
            .collect();
        ready_queued.sort_by_key(|c| (c.sort_order, c.created_at_ms, c.id.clone()));

        if ready_queued.is_empty() || active.len() >= MAX_PARALLEL_CRS {
            return Ok(StudioBulkScheduleOutcome {
                started: Vec::new(),
                queued: ready_queued,
                skipped: Vec::new(),
            });
        }

        let mut decided_by = advisor_role
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("product-manager")
            .to_string();
        let mut llm_decisions = Vec::new();
        if let Some((role_used, provider, model)) =
            self.resolve_scheduler_llm(project_id, advisor_role)
        {
            decided_by = role_used;
            let system = meerai_core::prompt::STUDIO_CR_SCHEDULER_PROMPT;
            let repo_crs: Vec<StudioChangeRequest> = all_crs
                .iter()
                .filter(|c| c.effective_repo_alias() == repo_alias)
                .cloned()
                .collect();
            let mut user_prompt =
                build_director_orchestration_prompt(env, &repo_crs, &ready_queued);
            let agents_md = if repo_alias == "primary" {
                self.read_workspace_agents_md(project_id).ok().flatten()
            } else {
                self.read_repo_agents_md(project_id, repo_alias)
                    .ok()
                    .flatten()
            };
            if let Some(agents_md) = agents_md {
                user_prompt.push_str("\n\nRepository instructions (AGENTS.md excerpt):\n");
                user_prompt.push_str(&truncate_for_prompt(agents_md.trim(), 2000));
            }
            if let Ok(completion) = self
                .opener()
                .complete_prompt(&provider, &model, system, &user_prompt)
                .await
            {
                llm_decisions = parse_orchestration_decisions(&completion.text, None);
            }
        }

        if llm_decisions.is_empty() {
            return Ok(
                self.orchestrate_todo_deterministic_for_repo(project_id, repo_alias, env, all_crs)
            );
        }

        let mut planned_starts: Vec<(usize, Option<StudioExecutionMode>, String)> = Vec::new();
        let mut sim_active = active.clone();
        let mut sim_scope_holders = scope_holders.clone();
        for (idx, cand) in ready_queued.iter().enumerate() {
            let Some(dec) = match_decision_for_cr(&llm_decisions, cand) else {
                continue;
            };
            if dec.action != DirectorScheduleAction::Start {
                continue;
            }
            if sim_active.len() >= MAX_PARALLEL_CRS {
                continue;
            }
            if has_overlapping_owned_paths(cand, &sim_scope_holders) {
                continue;
            }
            let explicit = (!cand.execution_mode.is_auto()).then_some(cand.execution_mode);
            let has_unapplied_repo_work = !sim_scope_holders.is_empty()
                || !unapplied_worktrees.is_empty()
                || !unapplied_direct.is_empty();
            if explicit == Some(StudioExecutionMode::CheckpointDirect) && has_unapplied_repo_work {
                let open_labels = format_cr_labels(&sim_scope_holders);
                let msg = format!(
                    "Queued: checkpoint_direct cannot start while unapplied ticket(s) ({open_labels}) are open in this repo"
                );
                self.append_cr_log(project_id, &cand.id, "decision", &decided_by, msg);
                continue;
            }
            let requires_worktree = !sim_active.is_empty()
                || !unapplied_worktrees.is_empty()
                || !unapplied_direct.is_empty()
                || env.workspace_dirty;
            if requires_worktree && !env.can_use_worktree() {
                continue;
            }
            planned_starts.push((idx, dec.mode, dec.reason.clone()));
            sim_active.push(cand.clone());
            sim_scope_holders.push(cand.clone());
        }
        let multi_start_from_idle =
            active.is_empty() && planned_starts.len() >= 2 && env.can_use_worktree();
        let start_map: std::collections::HashMap<usize, (Option<StudioExecutionMode>, String)> =
            planned_starts
                .into_iter()
                .map(|(idx, mode, reason)| (idx, (mode, reason)))
                .collect();

        let mut outcome = StudioBulkScheduleOutcome::default();
        for (idx, cand) in ready_queued.into_iter().enumerate() {
            if let Some((llm_mode, reason)) = start_map.get(&idx) {
                if active.len() >= MAX_PARALLEL_CRS
                    || has_overlapping_owned_paths(&cand, &scope_holders)
                {
                    outcome.queued.push(cand);
                    continue;
                }
                let explicit = (!cand.execution_mode.is_auto()).then_some(cand.execution_mode);
                let requires_worktree = !active.is_empty()
                    || multi_start_from_idle
                    || !unapplied_worktrees.is_empty()
                    || !unapplied_direct.is_empty()
                    || env.workspace_dirty;
                let concrete_mode = if let Some(m) = explicit {
                    if m == StudioExecutionMode::GitWorktree && !env.can_use_worktree() {
                        StudioExecutionMode::CheckpointDirect
                    } else {
                        m
                    }
                } else if requires_worktree && env.can_use_worktree() {
                    StudioExecutionMode::GitWorktree
                } else if let Some(m) = llm_mode {
                    if *m == StudioExecutionMode::GitWorktree && !env.can_use_worktree() {
                        StudioExecutionMode::CheckpointDirect
                    } else if *m == StudioExecutionMode::CheckpointDirect && requires_worktree {
                        if env.can_use_worktree() {
                            StudioExecutionMode::GitWorktree
                        } else {
                            outcome.queued.push(cand);
                            continue;
                        }
                    } else {
                        *m
                    }
                } else if env.can_use_worktree() {
                    StudioExecutionMode::GitWorktree
                } else {
                    StudioExecutionMode::CheckpointDirect
                };
                if (!active.is_empty()
                    || !unapplied_worktrees.is_empty()
                    || !unapplied_direct.is_empty())
                    && concrete_mode != StudioExecutionMode::GitWorktree
                {
                    outcome.queued.push(cand);
                    continue;
                }
                let log_msg = if reason.is_empty() {
                    format!("Orchestrated start ({})", concrete_mode.as_str())
                } else {
                    format!("Orchestrated start ({}): {reason}", concrete_mode.as_str())
                };
                self.append_cr_log(project_id, &cand.id, "decision", &decided_by, log_msg);
                match self.execute_change_request(project_id, &cand.id, Some(concrete_mode)) {
                    Ok(started) => {
                        active.push(started.clone());
                        scope_holders.push(started.clone());
                        outcome.started.push(started);
                    }
                    Err(_) => {
                        outcome.skipped.push(cand.id);
                    }
                }
            } else {
                if let Some(dec) = match_decision_for_cr(&llm_decisions, &cand)
                    && !dec.reason.is_empty()
                {
                    let msg = format!("Queued: {}", dec.reason);
                    let already_logged = self
                        .list_cr_logs(project_id, &cand.id, Some(1), None)
                        .ok()
                        .and_then(|page| page.entries.last().map(|l| l.message.clone()))
                        .is_some_and(|last| last == msg);
                    if !already_logged {
                        self.append_cr_log(project_id, &cand.id, "decision", &decided_by, msg);
                    }
                }
                outcome.queued.push(cand);
            }
        }
        Ok(outcome)
    }

    fn orchestrate_todo_deterministic(&self, project_id: &str) -> StudioBulkScheduleOutcome {
        let Ok(_) = self.get_project(project_id) else {
            return StudioBulkScheduleOutcome::default();
        };
        let Ok(all_crs) = self.list_change_requests(project_id, None, None) else {
            return StudioBulkScheduleOutcome::default();
        };
        let repos: std::collections::BTreeSet<String> = all_crs
            .iter()
            .filter(|cr| cr.status == StudioChangeRequestStatus::Queued)
            .map(|cr| cr.effective_repo_alias().to_string())
            .collect();
        let mut combined = StudioBulkScheduleOutcome::default();
        for alias in repos {
            let repo_opt = (alias != "primary").then_some(alias.as_str());
            let Ok(root) = self.resolve_project_root_for_repo(project_id, repo_opt, true) else {
                continue;
            };
            let env = meerai_host::worktree::probe_worktree_eligibility(&root);
            let sub =
                self.orchestrate_todo_deterministic_for_repo(project_id, &alias, env, &all_crs);
            combined.started.extend(sub.started);
            combined.queued.extend(sub.queued);
            combined.skipped.extend(sub.skipped);
        }
        combined
    }

    fn orchestrate_todo_deterministic_for_repo(
        &self,
        project_id: &str,
        repo_alias: &str,
        env: meerai_host::worktree::WorkspaceWorktreeEligibility,
        all_crs: &[StudioChangeRequest],
    ) -> StudioBulkScheduleOutcome {
        let mut outcome = StudioBulkScheduleOutcome::default();
        let mut active: Vec<StudioChangeRequest> = all_crs
            .iter()
            .filter(|cr| {
                cr.status == StudioChangeRequestStatus::InProgress
                    && cr.effective_repo_alias() == repo_alias
            })
            .cloned()
            .collect();
        let mut scope_holders: Vec<StudioChangeRequest> = all_crs
            .iter()
            .filter(|cr| {
                cr.effective_repo_alias() == repo_alias && is_unapplied_active_cr(cr.status)
            })
            .cloned()
            .collect();
        let unapplied_worktrees: Vec<StudioChangeRequest> = scope_holders
            .iter()
            .filter(|cr| has_unapplied_worktree(cr))
            .cloned()
            .collect();
        let unapplied_direct: Vec<StudioChangeRequest> = scope_holders
            .iter()
            .filter(|cr| has_unapplied_direct_work(cr))
            .cloned()
            .collect();
        let mut ready_queued: Vec<StudioChangeRequest> = all_crs
            .iter()
            .filter(|cr| {
                cr.status == StudioChangeRequestStatus::Queued
                    && cr.effective_repo_alias() == repo_alias
                    && !cr.has_open_requirement_blockers()
                    && unmet_cr_dependencies(all_crs, cr).is_empty()
            })
            .cloned()
            .collect();
        ready_queued.sort_by_key(|c| (c.sort_order, c.created_at_ms, c.id.clone()));

        let mut remaining = Vec::new();
        if active.is_empty() {
            let mut started_one = false;
            for cand in ready_queued {
                if started_one {
                    remaining.push(cand);
                    continue;
                }
                let mode = match cand.execution_mode {
                    StudioExecutionMode::GitWorktree if env.can_use_worktree() => {
                        StudioExecutionMode::GitWorktree
                    }
                    StudioExecutionMode::Auto if env.can_use_worktree() => {
                        StudioExecutionMode::GitWorktree
                    }
                    _ => StudioExecutionMode::CheckpointDirect,
                };
                if has_overlapping_owned_paths(&cand, &scope_holders)
                    || (mode == StudioExecutionMode::CheckpointDirect
                        && (!unapplied_worktrees.is_empty() || !unapplied_direct.is_empty()))
                {
                    outcome.queued.push(cand);
                    continue;
                }
                self.append_cr_log(
                    project_id,
                    &cand.id,
                    "decision",
                    "scheduler",
                    "Auto-started next queued Change Request after previous CR completed",
                );
                if let Ok(started) = self.execute_change_request(project_id, &cand.id, Some(mode)) {
                    active.push(started.clone());
                    scope_holders.push(started.clone());
                    outcome.started.push(started);
                    started_one = true;
                } else {
                    outcome.skipped.push(cand.id);
                }
            }
        } else {
            remaining = ready_queued;
        }

        for cand in remaining {
            if env.can_use_worktree()
                && active.len() < MAX_PARALLEL_CRS
                && has_disjoint_owned_paths(&cand, &scope_holders)
                && cand.execution_mode != StudioExecutionMode::CheckpointDirect
            {
                self.append_cr_log(
                    project_id,
                    &cand.id,
                    "decision",
                    "scheduler",
                    "Auto-started queued Change Request in parallel (disjoint owned_paths)",
                );
                if let Ok(started) = self.execute_change_request(
                    project_id,
                    &cand.id,
                    Some(StudioExecutionMode::GitWorktree),
                ) {
                    active.push(started.clone());
                    scope_holders.push(started.clone());
                    outcome.started.push(started);
                } else {
                    outcome.skipped.push(cand.id);
                }
            } else {
                outcome.queued.push(cand);
            }
        }
        outcome
    }

    pub(crate) fn try_start_next_queued_cr(&self, project_id: &str) {
        let Ok(_) = self.get_project(project_id) else {
            return;
        };
        let policy = self
            .get_project_automation_policy(project_id)
            .unwrap_or_default();
        let Ok(all_crs) = self.list_change_requests(project_id, None, None) else {
            return;
        };
        let has_ready = all_crs.iter().any(|cr| {
            if cr.status != StudioChangeRequestStatus::Queued
                || cr.has_open_requirement_blockers()
                || !unmet_cr_dependencies(&all_crs, cr).is_empty()
            {
                return false;
            }
            let alias = cr.effective_repo_alias();
            if policy.mode == meerai_store::StudioReviewAutomationMode::Autonomous
                && self.has_active_review_job_for_repo(project_id, Some(alias))
            {
                return false;
            }
            let active_count = all_crs
                .iter()
                .filter(|item| {
                    item.status == StudioChangeRequestStatus::InProgress
                        && item.effective_repo_alias() == alias
                })
                .count();
            active_count < MAX_PARALLEL_CRS
        });
        if !has_ready {
            return;
        }
        if self
            .resolve_scheduler_llm(project_id, Some("product-manager"))
            .is_some()
            && tokio::runtime::Handle::try_current().is_ok()
        {
            if !self.try_mark_project_orchestrating(project_id) {
                return;
            }
            struct OrchestrateGuard {
                engine: StudioEngine,
                project_id: String,
            }
            impl Drop for OrchestrateGuard {
                fn drop(&mut self) {
                    self.engine.unmark_project_orchestrating(&self.project_id);
                }
            }
            let engine = self.clone();
            let pid = project_id.to_string();
            tokio::spawn(async move {
                let _guard = OrchestrateGuard {
                    engine: engine.clone(),
                    project_id: pid.clone(),
                };
                let _ = engine
                    .orchestrate_todo_change_requests(&pid, Some("product-manager"))
                    .await;
            });
        } else {
            let _ = self.orchestrate_todo_deterministic(project_id);
        }
    }

    pub fn reorder_change_requests(
        &self,
        project_id: &str,
        ordered_ids: Vec<String>,
    ) -> Result<Vec<StudioChangeRequest>, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store_reorder_change_requests(project_id, &ordered_ids)?;
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: String::new(),
            status: "reordered".to_string(),
        });
        self.list_change_requests(project_id, None, None)
    }

    pub fn resolve_change_request_id(
        &self,
        project_id: &str,
        id_or_key: &str,
    ) -> Result<String, StudioError> {
        let trimmed = id_or_key.trim();
        if trimmed.is_empty() {
            return Err(StudioError::InvalidInput(
                "change_request_id is required".to_string(),
            ));
        }
        let crs = self.list_change_requests(project_id, None, None)?;
        crs.into_iter()
            .find(|cr| cr.id == trimmed || cr.issue_key.eq_ignore_ascii_case(trimmed))
            .map(|cr| cr.id)
            .ok_or_else(|| StudioError::NotFound(format!("change request '{trimmed}'")))
    }

    fn jobs_for_subtask(
        jobs: &[meerai_store::StudioGenerationJob],
        subtask: &StudioCrSubtask,
    ) -> Vec<meerai_store::StudioGenerationJob> {
        jobs.iter()
            .filter(|job| {
                subtask.job_id.as_deref() == Some(job.id.as_str())
                    || serde_json::from_str::<serde_json::Value>(&job.params_json)
                        .ok()
                        .and_then(|v| {
                            v.get("subtaskId")
                                .and_then(|s| s.as_str())
                                .map(|id| id == subtask.id)
                        })
                        .unwrap_or(false)
            })
            .cloned()
            .collect()
    }

    fn cleanup_job_sessions(
        &self,
        jobs: &[meerai_store::StudioGenerationJob],
        thread_ids: &[String],
    ) {
        let mut session_ids = std::collections::BTreeSet::new();
        for job in jobs {
            if let Ok(params) = serde_json::from_str::<serde_json::Value>(&job.params_json)
                && let Some(sid) = params
                    .get("sessionId")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                session_ids.insert(sid.to_string());
            }
        }
        let mut unique_threads = std::collections::BTreeSet::new();
        for tid in thread_ids {
            let trimmed = tid.trim();
            if !trimmed.is_empty() {
                unique_threads.insert(trimmed.to_string());
            }
        }
        for tid in &unique_threads {
            let mut thread_project_id: Option<String> = None;
            if let Ok(Some(thread)) = self.store().studio().get_thread(tid) {
                thread_project_id = Some(thread.project_id.clone());
                if let Some(sid) = thread
                    .session_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    self.unmark_session_forwarded(sid);
                    session_ids.insert(sid.to_string());
                }
            }
            if matches!(self.store().studio().delete_thread(tid), Ok(true))
                && let Some(pid) = thread_project_id
            {
                self.emit(StudioEvent::ThreadUpdated {
                    project_id: pid,
                    thread_id: tid.clone(),
                    status: "deleted".to_string(),
                    title: None,
                });
            }
        }
        for sid in session_ids {
            let session_id = meerai_session::SessionId::from_raw(sid);
            let _ = self.registry().cancel_turn(&session_id);
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let registry = self.registry().clone();
                let opener = self.opener().clone();
                handle.spawn(async move {
                    let _ = registry.close_and_wait_session(&session_id).await;
                    let _ = opener.delete_session(&session_id).await;
                });
            }
        }
    }

    pub fn stop_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot stop an already applied change request".to_string(),
            ));
        }
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        for job in jobs {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
            }
        }
        for st in subtasks {
            if st.status == StudioSubtaskStatus::Running {
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Paused),
                        ..Default::default()
                    },
                );
            }
        }
        let stay_in_review = cr.status == StudioChangeRequestStatus::InReview;
        if stay_in_review {
            let updated = self
                .store_update_change_request(
                    project_id,
                    cr_id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        column_id: Some(None),
                        ..Default::default()
                    },
                )?
                .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
            self.append_cr_log(
                project_id,
                &updated.id,
                "decision",
                "operator",
                "Stopped AI review; ticket remains in In Review",
            );
            let _ = self.store_append_cr_history(
                project_id,
                &updated.id,
                "operator",
                "review_paused",
                "Paused AI review",
            );
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: updated.id.clone(),
                status: updated.status.as_str().to_string(),
            });
            self.try_start_next_pending_review(project_id);
            return Ok(updated);
        }
        let _ = self.create_checkpoint_in_repo(
            project_id,
            cr.repo_alias.as_deref(),
            format!("Paused CR: {}", cr.title),
            Some(format!("Paused snapshot for change request {}", cr.id)),
            None,
            vec!["cr".to_string(), "paused".to_string(), cr.id.clone()],
        );
        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Paused),
                    column_id: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        self.append_cr_log(
            project_id,
            &updated.id,
            "decision",
            "operator",
            "Stopped ticket; partial work and session preserved for Continue or Revert",
        );
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            "operator",
            "paused",
            "Paused execution",
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        self.try_start_next_pending_review(project_id);
        self.try_start_next_queued_cr(project_id);
        Ok(updated)
    }

    pub fn steer_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        prompt: &str,
    ) -> Result<usize, StudioError> {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return Err(StudioError::InvalidInput(
                "steering prompt must not be empty".to_string(),
            ));
        }
        let (_, _) = self.get_change_request_detail(project_id, cr_id)?;
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        let mut steered = 0usize;
        for job in jobs {
            if job.status != meerai_store::StudioJobStatus::Running {
                continue;
            }
            if let Ok(params) = serde_json::from_str::<serde_json::Value>(&job.params_json)
                && let Some(sid) = params.get("sessionId").and_then(|v| v.as_str())
                && self
                    .registry()
                    .steer_prompt(
                        &meerai_session::SessionId::from_raw(sid.to_string()),
                        trimmed.to_string(),
                        None,
                    )
                    .is_ok()
            {
                steered += 1;
            }
        }
        if steered == 0 {
            return Err(StudioError::Conflict(
                "no active running worker session to steer for this ticket".to_string(),
            ));
        }
        self.append_cr_log(
            project_id,
            cr_id,
            "decision",
            "operator",
            format!("Steered {steered} active worker(s): {trimmed}"),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: "log".to_string(),
        });
        Ok(steered)
    }

    pub async fn continue_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        guidance: Option<&str>,
        schedule: StudioCrScheduleMode,
    ) -> Result<StudioCrScheduleOutcome, StudioError> {
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot continue an already applied change request; revert or create a new ticket"
                    .to_string(),
            ));
        }
        ensure_no_open_requirement_blockers(&cr)?;
        let prior_verdict = cr.last_review_verdict;
        let prior_review_summary = cr.last_review_summary.clone();
        let prior_attention_reason = cr.attention_reason;
        let open_blocker_pins: Vec<String> = self
            .list_reviews(project_id, Some(StudioReviewStatus::Open))
            .unwrap_or_default()
            .into_iter()
            .filter(|r| {
                r.asset_id == cr.id
                    && r.severity == crate::board_store::StudioReviewSeverity::Blocker
            })
            .map(|r| format!("{} ({})", r.title, r.id))
            .collect();
        let latest_review_st = subtasks
            .iter()
            .rev()
            .find(|s| s.kind == StudioSubtaskKind::Review)
            .cloned();
        let latest_review_outcome = subtasks
            .iter()
            .rev()
            .find_map(|s| s.review_outcome.as_ref());
        let resuming_from_review = cr.status == StudioChangeRequestStatus::InReview
            || matches!(
                prior_verdict,
                Some(StudioReviewVerdict::Escalated | StudioReviewVerdict::ChangesRequested)
            );
        let has_review_verdict = matches!(
            prior_verdict,
            Some(StudioReviewVerdict::Escalated | StudioReviewVerdict::ChangesRequested)
        );
        let only_review_remaining = !has_review_verdict
            && !subtasks.is_empty()
            && subtasks
                .iter()
                .filter(|s| s.kind != StudioSubtaskKind::Review)
                .all(|s| s.status == StudioSubtaskStatus::Completed)
            && subtasks.iter().any(|s| {
                s.kind == StudioSubtaskKind::Review
                    && matches!(
                        s.status,
                        StudioSubtaskStatus::Failed
                            | StudioSubtaskStatus::Paused
                            | StudioSubtaskStatus::Cancelled
                    )
            });
        if only_review_remaining {
            let was_paused_review = subtasks
                .iter()
                .rev()
                .find(|s| s.kind == StudioSubtaskKind::Review)
                .is_some_and(|s| s.status == StudioSubtaskStatus::Paused);
            let (updated_cr, _) =
                self.trigger_cr_review_with_guidance(project_id, cr_id, "operator", guidance)?;
            return Ok(StudioCrScheduleOutcome {
                change_request: updated_cr,
                decision: StudioCrScheduleDecision::StartedNow,
                decided_by: "operator".to_string(),
                reason: if was_paused_review {
                    "Continued AI review from preserved session".to_string()
                } else {
                    "Retried AI review from preserved session".to_string()
                },
            });
        }
        if resuming_from_review {
            let _ = self.store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    review_round: Some(0),
                    last_review_verdict: Some(None),
                    last_review_summary: Some(None),
                    ..Default::default()
                },
            )?;
        }
        let changed_files = self
            .diff_change_request(project_id, cr_id, false)
            .map(|d| {
                d.files
                    .into_iter()
                    .filter(|f| !crate::workers::is_studio_board_metadata_path(&f.path))
                    .take(20)
                    .map(|f| f.path)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mut anchor_parts = if resuming_from_review {
            vec![
                "Returning Change Request from review to In Progress to resolve review feedback."
                    .to_string(),
            ]
        } else {
            vec!["Continuing previously paused/stopped work on this Change Request.".to_string()]
        };
        if resuming_from_review {
            let review_feedback_text = if let Some(outcome) = latest_review_st
                .as_ref()
                .and_then(|s| s.review_outcome.as_ref())
            {
                let mut block = format!("Summary: {}", outcome.summary);
                if !outcome.feedback.is_empty() {
                    let items = outcome
                        .feedback
                        .iter()
                        .map(|f| format!("- {f}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    block.push_str(&format!("\nRequired fixes:\n{items}"));
                }
                Some(block)
            } else if let Some(summary) =
                prior_review_summary.as_deref().map(str::trim).filter(|s| {
                    !s.is_empty()
                        && !s.contains("Automated reviewer did not return a structured verdict")
                })
            {
                Some(summary.to_string())
            } else if let Some(note) = latest_review_st
                .as_ref()
                .and_then(|s| s.handoff_note.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(crate::workers::extract_handoff_summary(note, 2000))
            } else {
                prior_review_summary
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
            };
            if let Some(feedback_text) = review_feedback_text {
                anchor_parts.push(crate::workers::wrap_untrusted_data_source(
                    "review-feedback",
                    &feedback_text,
                ));
            }
        }
        if !changed_files.is_empty() {
            anchor_parts.push(format!(
                "Files already modified in workspace (do not redo completed work):\n- {}",
                changed_files.join("\n- ")
            ));
        }
        if let Some(note) = guidance.map(str::trim).filter(|s| !s.is_empty()) {
            anchor_parts.push(format!("Operator guidance:\n{note}"));
        }
        let continuation_suffix = anchor_parts.join("\n\n");

        let completed_ids: std::collections::HashSet<&str> = subtasks
            .iter()
            .filter(|s| s.status == StudioSubtaskStatus::Completed)
            .map(|s| s.id.as_str())
            .collect();
        let candidate_runnable: Vec<&StudioCrSubtask> = subtasks
            .iter()
            .filter(|s| {
                s.kind != StudioSubtaskKind::Review
                    && matches!(
                        s.status,
                        StudioSubtaskStatus::Failed
                            | StudioSubtaskStatus::Paused
                            | StudioSubtaskStatus::Cancelled
                            | StudioSubtaskStatus::Pending
                    )
                    && s.depends_on
                        .iter()
                        .all(|dep| completed_ids.contains(dep.as_str()))
            })
            .collect();
        let all_next_runnable_readonly = !candidate_runnable.is_empty()
            && candidate_runnable
                .iter()
                .all(|s| self.is_readonly_role(project_id, &s.role_id));
        let has_failed_non_rate_limit_readonly = candidate_runnable.iter().any(|s| {
            s.status == StudioSubtaskStatus::Failed
                && !s
                    .handoff_note
                    .as_deref()
                    .is_some_and(crate::workers::is_rate_limit_error)
        });
        let has_escalation_note = candidate_runnable.iter().any(|s| {
            s.handoff_note
                .as_deref()
                .is_some_and(|n| n.contains("Escalated by"))
        });
        let readonly_blocker_needs_setup = all_next_runnable_readonly
            && (matches!(
                prior_verdict,
                Some(StudioReviewVerdict::Escalated | StudioReviewVerdict::ChangesRequested)
            ) || prior_attention_reason == Some(StudioAttentionReason::NeedsOperator)
                || !open_blocker_pins.is_empty()
                || has_failed_non_rate_limit_readonly
                || has_escalation_note);

        let mut reset_any = false;
        let mut attached_to_pending = false;
        if readonly_blocker_needs_setup {
            let mut blocker_parts = Vec::new();
            if let Some(summary) = prior_review_summary
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                blocker_parts.push(summary.to_string());
            }
            for st in &candidate_runnable {
                if let Some(note) =
                    st.handoff_note.as_deref().map(str::trim).filter(|s| {
                        !s.is_empty() && !crate::workers::is_continuation_handoff_note(s)
                    })
                    && !blocker_parts.iter().any(|existing| existing == note)
                {
                    blocker_parts.push(note.to_string());
                }
            }
            if !open_blocker_pins.is_empty() {
                blocker_parts.push(format!(
                    "Open blocker review pins:\n- {}",
                    open_blocker_pins.join("\n- ")
                ));
            }
            let blocker_context = blocker_parts.join("\n\n");
            let policy = self
                .get_project_automation_policy(project_id)
                .unwrap_or_default();
            let setup_role = self.resolve_fix_role(
                project_id,
                &cr,
                &subtasks,
                latest_review_outcome,
                &policy.reviewer_role,
            );
            let min_readonly_sort_order = candidate_runnable
                .iter()
                .map(|s| s.sort_order)
                .min()
                .unwrap_or(0);
            let setup_st_id = new_prefixed_id("sst")?;
            let mut prompt_parts = Vec::new();
            if !cr.brief.trim().is_empty() {
                prompt_parts.push(cr.brief.trim().to_string());
            }
            if !cr.acceptance_criteria.is_empty() {
                let criteria = cr
                    .acceptance_criteria
                    .iter()
                    .map(|c| format!("- {c}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                prompt_parts.push(format!("Acceptance Criteria:\n{criteria}"));
            }
            prompt_parts.push(
                "A read-only QA subtask escalated a blocker and cannot run shell commands or edit files. Run workspace/worktree setup (install dependencies if missing, run the build so `dist/` exists, capture any required baseline renders, or fix blocking defects) so the waiting read-only QA subtask can verify the ticket."
                    .to_string(),
            );
            if !blocker_context.is_empty() {
                prompt_parts.push(crate::workers::wrap_untrusted_data_source(
                    "review-feedback",
                    &blocker_context,
                ));
            }
            if !changed_files.is_empty() {
                prompt_parts.push(format!(
                    "Files already modified in workspace (do not redo completed work):\n- {}",
                    changed_files.join("\n- ")
                ));
            }
            if let Some(note) = guidance.map(str::trim).filter(|s| !s.is_empty()) {
                prompt_parts.push(format!("Operator guidance:\n{note}"));
            }
            let _ = self.create_cr_subtask(
                project_id,
                NewStudioCrSubtask {
                    id: setup_st_id.clone(),
                    change_request_id: cr.id.clone(),
                    project_id: project_id.to_string(),
                    role_id: setup_role.clone(),
                    title: crate::workers::ESCALATED_BLOCKER_SETUP_TITLE.to_string(),
                    prompt_text: prompt_parts.join("\n\n"),
                    depends_on: Vec::new(),
                    status: StudioSubtaskStatus::Pending,
                    kind: StudioSubtaskKind::Fix,
                    sort_order: Some(min_readonly_sort_order.saturating_sub(1)),
                    job_id: None,
                    thread_id: None,
                    output_paths: Vec::new(),
                    handoff_note: None,
                },
            )?;
            let gated_ids: std::collections::HashSet<String> =
                candidate_runnable.iter().map(|s| s.id.clone()).collect();
            for st in &candidate_runnable {
                let mut next_deps = st.depends_on.clone();
                if !next_deps.contains(&setup_st_id) {
                    next_deps.push(setup_st_id.clone());
                }
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        depends_on: Some(next_deps),
                        status: Some(StudioSubtaskStatus::Pending),
                        job_id: Some(None),
                        handoff_note: Some(None),
                        ..Default::default()
                    },
                );
            }
            for st in &subtasks {
                if !gated_ids.contains(&st.id)
                    && matches!(
                        st.status,
                        StudioSubtaskStatus::Paused
                            | StudioSubtaskStatus::Cancelled
                            | StudioSubtaskStatus::Failed
                    )
                {
                    let _ = self.update_cr_subtask(
                        project_id,
                        &st.id,
                        StudioCrSubtaskPatch {
                            status: Some(StudioSubtaskStatus::Pending),
                            handoff_note: Some(Some(continuation_suffix.clone())),
                            ..Default::default()
                        },
                    );
                }
            }
            let waiting_labels: Vec<String> = candidate_runnable
                .iter()
                .map(|s| format!("{} ({})", s.title, s.role_id))
                .collect();
            self.append_cr_log(
                project_id,
                cr_id,
                "decision",
                "scheduler",
                format!(
                    "Inserted writable prerequisite '{}' ({setup_role}) before read-only subtask(s): {}",
                    crate::workers::ESCALATED_BLOCKER_SETUP_TITLE,
                    waiting_labels.join(", ")
                ),
            );
            reset_any = true;
        } else {
            for st in &subtasks {
                if matches!(
                    st.status,
                    StudioSubtaskStatus::Paused
                        | StudioSubtaskStatus::Cancelled
                        | StudioSubtaskStatus::Failed
                ) {
                    let _ = self.update_cr_subtask(
                        project_id,
                        &st.id,
                        StudioCrSubtaskPatch {
                            status: Some(StudioSubtaskStatus::Pending),
                            handoff_note: Some(Some(continuation_suffix.clone())),
                            ..Default::default()
                        },
                    );
                    reset_any = true;
                }
            }
            if !reset_any {
                for st in &subtasks {
                    if st.status == StudioSubtaskStatus::Pending
                        && st.kind != StudioSubtaskKind::Review
                    {
                        let _ = self.update_cr_subtask(
                            project_id,
                            &st.id,
                            StudioCrSubtaskPatch {
                                handoff_note: Some(Some(continuation_suffix.clone())),
                                ..Default::default()
                            },
                        );
                        attached_to_pending = true;
                    }
                }
            }
        }
        if !reset_any && !attached_to_pending {
            let st_id = new_prefixed_id("sst")?;
            let policy = self
                .get_project_automation_policy(project_id)
                .unwrap_or_default();
            let role_id = if resuming_from_review {
                self.resolve_fix_role(
                    project_id,
                    &cr,
                    &subtasks,
                    latest_review_outcome,
                    &policy.reviewer_role,
                )
            } else {
                cr.assignee
                    .clone()
                    .filter(|role| role != "director" && !self.is_readonly_role(project_id, role))
                    .unwrap_or_else(|| {
                        self.resolve_default_coder_role(project_id, &policy.reviewer_role)
                    })
            };
            let title = if resuming_from_review {
                if prior_verdict == Some(StudioReviewVerdict::Escalated) {
                    if cr.review_round == 0 {
                        crate::workers::ESCALATED_BLOCKER_SETUP_TITLE.to_string()
                    } else {
                        "Resolve Escalated Review Feedback".to_string()
                    }
                } else {
                    "Address Review Feedback".to_string()
                }
            } else {
                format!("Continue: {}", cr.title)
            };
            let kind = if resuming_from_review {
                StudioSubtaskKind::Fix
            } else {
                StudioSubtaskKind::Implementation
            };
            let mut prompt_parts = Vec::new();
            if !cr.brief.trim().is_empty() {
                prompt_parts.push(cr.brief.trim().to_string());
            }
            if !cr.acceptance_criteria.is_empty() {
                let criteria = cr
                    .acceptance_criteria
                    .iter()
                    .map(|c| format!("- {c}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                prompt_parts.push(format!("Acceptance Criteria:\n{criteria}"));
            }
            prompt_parts.push(continuation_suffix.clone());
            let _ = self.create_cr_subtask(
                project_id,
                NewStudioCrSubtask {
                    id: st_id,
                    change_request_id: cr.id.clone(),
                    project_id: project_id.to_string(),
                    role_id,
                    title,
                    prompt_text: prompt_parts.join("\n\n"),
                    depends_on: Vec::new(),
                    status: StudioSubtaskStatus::Pending,
                    kind,
                    sort_order: None,
                    job_id: None,
                    thread_id: None,
                    output_paths: Vec::new(),
                    handoff_note: None,
                },
            )?;
        }
        self.append_cr_log(
            project_id,
            cr_id,
            "decision",
            "operator",
            if resuming_from_review {
                match guidance.map(str::trim).filter(|s| !s.is_empty()) {
                    Some(note) => {
                        format!("Sent ticket back to In Progress (review rounds reset): {note}")
                    }
                    None => {
                        "Sent ticket back to In Progress to resolve review feedback (review rounds reset)"
                            .to_string()
                    }
                }
            } else {
                match guidance.map(str::trim).filter(|s| !s.is_empty()) {
                    Some(note) => format!("Continuing ticket with guidance: {note}"),
                    None => "Continuing ticket from preserved baseline and session".to_string(),
                }
            },
        );
        let _ = self.store_append_cr_history(
            project_id,
            cr_id,
            "operator",
            "continued",
            if resuming_from_review {
                "Sent ticket back to In Progress to resolve review feedback (review rounds reset)"
            } else {
                "Continued execution from preserved session"
            },
        );
        self.schedule_change_request(project_id, cr_id, None, schedule, Some("product-manager"))
            .await
    }

    pub fn handoff_initiative_to_pm(
        &self,
        project_id: &str,
        initiative_id: &str,
        brief: &str,
        constraints: Vec<String>,
    ) -> Result<serde_json::Value, StudioError> {
        let _ = self.get_project(project_id)?;
        let initiative_id = initiative_id.trim();
        if initiative_id.is_empty() {
            return Err(StudioError::InvalidInput(
                "initiative_id is required".to_string(),
            ));
        }
        let mut ms = self
            .store_get_initiative(project_id, initiative_id)?
            .ok_or_else(|| StudioError::NotFound(format!("initiative '{initiative_id}'")))?;
        if !constraints.is_empty() {
            let mut merged = ms.constraints.clone();
            for item in constraints {
                let trimmed = item.trim();
                if !trimmed.is_empty() && !merged.iter().any(|existing| existing == trimmed) {
                    merged.push(trimmed.to_string());
                }
            }
            if merged.len() != ms.constraints.len() {
                ms = self.update_initiative(
                    project_id,
                    initiative_id,
                    StudioInitiativePatch {
                        constraints: Some(merged),
                        ..Default::default()
                    },
                )?;
            }
        }
        let title = format!("[Initiative: {}] Plan Epics & Tickets", ms.title);
        let thread = self.create_thread(
            project_id,
            meerai_store::StudioThreadKind::DirectWorker,
            Some("product-manager"),
            None,
            Some(&title),
        )?;
        let details = serde_json::to_string_pretty(&serde_json::json!({
            "id": ms.id,
            "title": ms.title,
            "description": ms.description,
            "goals": ms.goals,
            "nonGoals": ms.non_goals,
            "constraints": ms.constraints,
            "targetDate": ms.target_date,
        }))
        .unwrap_or_else(|_| "{}".to_string());
        let wrapped_brief =
            crate::workers::wrap_untrusted_data_source("director-handoff", brief.trim());
        let prompt_text = format!(
            "{}\n\nInitiative:\n{details}\n\n{wrapped_brief}",
            meerai_core::prompt::STUDIO_PM_HANDOFF_PROMPT
        );
        if tokio::runtime::Handle::try_current().is_ok() {
            let engine = self.clone();
            let pid = project_id.to_string();
            let tid = thread.id.clone();
            tokio::spawn(async move {
                let _ = engine
                    .send_thread_prompt(
                        &pid,
                        &tid,
                        &prompt_text,
                        None,
                        None,
                        None,
                        None,
                        Vec::new(),
                    )
                    .await;
            });
        }
        Ok(serde_json::json!({
            "threadId": thread.id,
            "initiativeId": ms.id,
            "title": title,
            "status": "dispatched",
        }))
    }

    pub fn retry_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        guidance: Option<&str>,
        fresh_session: bool,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        self.retry_cr_subtask_internal(project_id, cr_id, subtask_id, guidance, fresh_session, true)
    }

    pub fn resume_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        guidance: Option<&str>,
        fresh_session: bool,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot resume a subtask on an already applied change request".to_string(),
            ));
        }
        let subtask = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        match subtask.status {
            StudioSubtaskStatus::Paused
            | StudioSubtaskStatus::Cancelled
            | StudioSubtaskStatus::Failed => {}
            StudioSubtaskStatus::Pending => {
                return Err(StudioError::Conflict(format!(
                    "subtask '{}' is pending; use start instead",
                    subtask.id
                )));
            }
            StudioSubtaskStatus::Running => {
                return Err(StudioError::Conflict(
                    "subtask is already running".to_string(),
                ));
            }
            StudioSubtaskStatus::Completed => {
                return Err(StudioError::Conflict(
                    "subtask is already completed".to_string(),
                ));
            }
            other => {
                return Err(StudioError::Conflict(format!(
                    "subtask '{}' cannot be resumed while {}",
                    subtask.id,
                    other.as_str()
                )));
            }
        }
        self.launch_cr_subtask_internal(
            project_id,
            cr_id,
            subtask_id,
            SubtaskLaunchKind::Resume,
            guidance,
            fresh_session,
            true,
        )
    }

    pub(crate) fn retry_cr_subtask_internal(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        guidance: Option<&str>,
        fresh_session: bool,
        clear_rate_limit_retries: bool,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        self.launch_cr_subtask_internal(
            project_id,
            cr_id,
            subtask_id,
            SubtaskLaunchKind::Retry,
            guidance,
            fresh_session,
            clear_rate_limit_retries,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn launch_cr_subtask_internal(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        kind: SubtaskLaunchKind,
        guidance: Option<&str>,
        fresh_session: bool,
        clear_rate_limit_retries: bool,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(format!(
                "cannot {} a subtask on an already applied change request",
                kind.verb()
            )));
        }
        let subtask = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .cloned()
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        if subtask.status == StudioSubtaskStatus::Running {
            return Err(StudioError::Conflict(
                "subtask is already running".to_string(),
            ));
        }
        if subtask.status == StudioSubtaskStatus::Completed {
            return Err(StudioError::Conflict(
                "subtask is already completed".to_string(),
            ));
        }
        let is_review = subtask.kind == StudioSubtaskKind::Review;
        if is_review
            && self.has_active_review_job_for_repo(project_id, Some(cr.effective_repo_alias()))
        {
            return Err(StudioError::Conflict(
                "another AI review is already running for this repository".to_string(),
            ));
        }
        let completed_ids: std::collections::HashSet<&str> = subtasks
            .iter()
            .filter(|s| s.status == StudioSubtaskStatus::Completed)
            .map(|s| s.id.as_str())
            .collect();
        let blocked: Vec<&str> = subtask
            .depends_on
            .iter()
            .map(String::as_str)
            .filter(|dep| !completed_ids.contains(dep))
            .collect();
        if !blocked.is_empty() {
            return Err(StudioError::InvalidInput(format!(
                "subtask '{}' is blocked by incomplete dependencies: {}",
                subtask.id,
                blocked.join(", ")
            )));
        }

        let root = self.cr_repo_root(project_id, &cr, true)?;
        let env = meerai_host::worktree::probe_worktree_eligibility(&root);
        let effective_mode = match cr.execution_mode {
            StudioExecutionMode::GitWorktree if env.can_use_worktree() => {
                StudioExecutionMode::GitWorktree
            }
            StudioExecutionMode::Auto if env.can_use_worktree() => StudioExecutionMode::GitWorktree,
            _ => StudioExecutionMode::CheckpointDirect,
        };
        let base_cp_id = if let Some(existing_cp) = cr.base_checkpoint_id.clone() {
            existing_cp
        } else {
            self.create_checkpoint_in_repo(
                project_id,
                cr.repo_alias.as_deref(),
                format!("Base CR: {}", cr.title),
                Some(format!("Base checkpoint for change request {}", cr.id)),
                None,
                vec!["cr".to_string(), cr.id.clone()],
            )?
            .id
        };
        let worktree_path = if effective_mode == StudioExecutionMode::GitWorktree {
            if let Some(existing_wt) = cr
                .worktree_path
                .clone()
                .filter(|p| PathBuf::from(p).is_dir())
            {
                Some(existing_wt)
            } else {
                let data_dir = self.resolve_worktree_data_dir(&root);
                let wt = meerai_host::worktree::ensure_agent_worktree(&data_dir, &root, &cr.id)?;
                Some(wt.to_string_lossy().to_string())
            }
        } else {
            None
        };
        let target_cr_status = if is_review {
            StudioChangeRequestStatus::InReview
        } else {
            StudioChangeRequestStatus::InProgress
        };
        let updated_cr = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(target_cr_status),
                    attention_reason: Some(None),
                    column_id: Some(None),
                    execution_mode: Some(effective_mode),
                    base_checkpoint_id: Some(Some(base_cp_id)),
                    worktree_path: Some(worktree_path),
                    last_review_verdict: is_review.then_some(None),
                    last_review_summary: is_review.then_some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;

        let resume_sid = if fresh_session {
            None
        } else {
            subtask.job_id.as_deref().and_then(|jid| {
                self.store()
                    .studio()
                    .get_job(jid)
                    .ok()
                    .flatten()
                    .and_then(|j| {
                        serde_json::from_str::<serde_json::Value>(&j.params_json)
                            .ok()
                            .and_then(|v| {
                                v.get("sessionId")
                                    .and_then(|s| s.as_str())
                                    .map(String::from)
                            })
                    })
            })
        };
        if clear_rate_limit_retries {
            self.clear_subtask_rate_limit_attempts(&subtask.id);
        }
        let dispatch_prompt = match guidance.map(str::trim).filter(|s| !s.is_empty()) {
            Some(note) => format!(
                "{}\n\n{}\n{note}",
                subtask.prompt_text,
                kind.guidance_header()
            ),
            None => subtask.prompt_text.clone(),
        };
        let job = self.dispatch_cr_subtask_job_with_resume(
            project_id,
            cr_id,
            &subtask.id,
            &subtask.role_id,
            &dispatch_prompt,
            updated_cr.worktree_path.as_deref(),
            true,
            resume_sid.as_deref(),
        )?;
        let updated_subtask = self
            .update_cr_subtask(
                project_id,
                &subtask.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Running),
                    job_id: Some(Some(job.id.clone())),
                    handoff_note: Some(None),
                    review_outcome: is_review.then_some(None),
                    completed_at_ms: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("subtask '{subtask_id}'")))?;
        if tokio::runtime::Handle::try_current().is_ok() {
            self.spawn_job_execution(project_id.to_string(), job.id);
        }
        self.append_cr_log(
            project_id,
            cr_id,
            "decision",
            "operator",
            format!(
                "{} subtask '{}' ({})",
                kind.log_prefix(),
                updated_subtask.title,
                updated_subtask.role_id
            ),
        );
        let _ = self.store_append_cr_history(
            project_id,
            cr_id,
            "operator",
            kind.history_kind(),
            format!(
                "{} subtask \"{}\" ({})",
                kind.history_prefix(),
                updated_subtask.title,
                updated_subtask.role_id
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: updated_cr.status.as_str().to_string(),
        });
        Ok((updated_cr, updated_subtask))
    }

    pub fn start_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        guidance: Option<&str>,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot start a subtask on an already applied change request".to_string(),
            ));
        }
        let subtask = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        if subtask.status != StudioSubtaskStatus::Pending {
            return Err(StudioError::Conflict(format!(
                "subtask '{}' is {} and must be pending to start",
                subtask.id,
                subtask.status.as_str()
            )));
        }
        self.launch_cr_subtask_internal(
            project_id,
            cr_id,
            subtask_id,
            SubtaskLaunchKind::Start,
            guidance,
            true,
            true,
        )
    }

    pub fn stop_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
        pause: bool,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot stop a subtask on an already applied change request".to_string(),
            ));
        }
        let subtask = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .cloned()
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        if pause {
            if subtask.status != StudioSubtaskStatus::Running {
                return Err(StudioError::Conflict("subtask is not running".to_string()));
            }
        } else if !matches!(
            subtask.status,
            StudioSubtaskStatus::Running
                | StudioSubtaskStatus::Paused
                | StudioSubtaskStatus::WaitingApproval
                | StudioSubtaskStatus::WaitingQuestion
        ) {
            return Err(StudioError::Conflict(format!(
                "subtask '{}' cannot be stopped while {}",
                subtask.id,
                subtask.status.as_str()
            )));
        }
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        for job in Self::jobs_for_subtask(&jobs, &subtask) {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
            }
        }
        let target_status = if pause {
            StudioSubtaskStatus::Paused
        } else {
            StudioSubtaskStatus::Cancelled
        };
        let updated_subtask = self
            .update_cr_subtask(
                project_id,
                &subtask.id,
                StudioCrSubtaskPatch {
                    status: Some(target_status),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("subtask '{subtask_id}'")))?;
        let remaining_running = self
            .list_cr_subtasks(project_id, cr_id)?
            .into_iter()
            .any(|s| s.status == StudioSubtaskStatus::Running);
        let should_pause_cr =
            cr.status == StudioChangeRequestStatus::InProgress && !remaining_running;
        let updated_cr = if should_pause_cr {
            if cr.execution_mode != StudioExecutionMode::GitWorktree {
                let _ = self.create_checkpoint_in_repo(
                    project_id,
                    cr.repo_alias.as_deref(),
                    format!("Paused CR: {}", cr.title),
                    Some(format!("Paused snapshot for change request {}", cr.id)),
                    None,
                    vec!["cr".to_string(), "paused".to_string(), cr.id.clone()],
                );
            }
            self.store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Paused),
                    column_id: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?
        } else {
            cr
        };
        let action_label = if pause { "Paused" } else { "Stopped" };
        let event_kind = if pause {
            "subtask_paused"
        } else {
            "subtask_stopped"
        };
        self.append_cr_log(
            project_id,
            cr_id,
            "decision",
            "operator",
            format!(
                "{action_label} subtask '{}' ({})",
                updated_subtask.title, updated_subtask.role_id
            ),
        );
        let _ = self.store_append_cr_history(
            project_id,
            cr_id,
            "operator",
            event_kind,
            format!(
                "{action_label} subtask \"{}\" ({})",
                updated_subtask.title, updated_subtask.role_id
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: updated_cr.status.as_str().to_string(),
        });
        if should_pause_cr || subtask.kind == StudioSubtaskKind::Review {
            self.try_start_next_pending_review(project_id);
        }
        if should_pause_cr {
            self.try_start_next_queued_cr(project_id);
        }
        Ok((updated_cr, updated_subtask))
    }

    pub fn reset_cr_subtask(
        &self,
        project_id: &str,
        cr_id: &str,
        subtask_id: &str,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot reset a subtask on an already applied change request".to_string(),
            ));
        }
        let subtask = subtasks
            .iter()
            .find(|s| s.id == subtask_id)
            .cloned()
            .ok_or_else(|| {
                StudioError::NotFound(format!("subtask '{subtask_id}' not found on CR '{cr_id}'"))
            })?;
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        let st_jobs = Self::jobs_for_subtask(&jobs, &subtask);
        let job_ids: Vec<String> = st_jobs.iter().map(|j| j.id.clone()).collect();
        for job in &st_jobs {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
            }
        }
        let thread_ids: Vec<String> = subtask.thread_id.iter().cloned().collect();
        self.clear_subtask_rate_limit_attempts(&subtask.id);
        let _ = self
            .store()
            .studio()
            .delete_subtask_logs(project_id, cr_id, &subtask.id);
        self.delete_jobs_and_emit(project_id, &job_ids);
        self.cleanup_job_sessions(&st_jobs, &thread_ids);
        let updated_subtask = self
            .update_cr_subtask(
                project_id,
                &subtask.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Pending),
                    job_id: Some(None),
                    thread_id: Some(None),
                    output_paths: Some(Vec::new()),
                    handoff_note: Some(None),
                    review_outcome: Some(None),
                    cost_usd: Some(0.0),
                    completed_at_ms: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("subtask '{subtask_id}'")))?;
        let latest_subtasks = self.list_cr_subtasks(project_id, cr_id)?;
        let remaining_running = latest_subtasks
            .iter()
            .any(|s| s.status == StudioSubtaskStatus::Running);
        let all_pending = latest_subtasks
            .iter()
            .all(|s| s.status == StudioSubtaskStatus::Pending);
        let next_cr_status = if !remaining_running
            && matches!(
                cr.status,
                StudioChangeRequestStatus::InProgress | StudioChangeRequestStatus::Paused
            ) {
            if all_pending && cr.worktree_path.is_none() && cr.base_checkpoint_id.is_none() {
                Some(StudioChangeRequestStatus::Planned)
            } else if cr.status == StudioChangeRequestStatus::InProgress {
                Some(StudioChangeRequestStatus::Paused)
            } else {
                None
            }
        } else {
            None
        };
        let paused_or_planned = next_cr_status.is_some();
        let updated_cr = if let Some(target_status) = next_cr_status {
            self.store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(target_status),
                    column_id: Some(None),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?
        } else {
            cr
        };
        self.append_cr_log(
            project_id,
            cr_id,
            "decision",
            "operator",
            format!(
                "Reset subtask '{}' ({}) to pending",
                updated_subtask.title, updated_subtask.role_id
            ),
        );
        let _ = self.store_append_cr_history(
            project_id,
            cr_id,
            "operator",
            "subtask_reset",
            format!(
                "Reset subtask \"{}\" ({})",
                updated_subtask.title, updated_subtask.role_id
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: updated_cr.status.as_str().to_string(),
        });
        if paused_or_planned {
            self.try_start_next_pending_review(project_id);
            self.try_start_next_queued_cr(project_id);
        }
        Ok((updated_cr, updated_subtask))
    }

    pub fn revert_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        force: bool,
    ) -> Result<StudioChangeRequest, StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        let job_ids: Vec<String> = jobs.iter().map(|j| j.id.clone()).collect();
        let mut thread_ids = Vec::new();
        if let Some(tid) = cr.thread_id.as_deref() {
            thread_ids.push(tid.to_string());
        }
        for st in &subtasks {
            if let Some(tid) = st.thread_id.as_deref() {
                thread_ids.push(tid.to_string());
            }
        }
        for job in &jobs {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
            }
        }
        let root = self.cr_repo_root(project_id, &cr, true)?;
        if cr.execution_mode == StudioExecutionMode::GitWorktree
            && cr.worktree_path.is_some()
            && cr.status != StudioChangeRequestStatus::Applied
        {
            let data_dir =
                self.resolve_existing_worktree_data_dir(&root, cr.worktree_path.as_deref(), &cr.id);
            meerai_host::worktree::remove_agent_worktree(&data_dir, &root, &cr.id);
        } else if let Some(base_cp_id) = cr.base_checkpoint_id.as_deref() {
            let preserved: Vec<(PathBuf, Option<Vec<u8>>)> = if cr.repo_alias.is_none() {
                [
                    root.join(meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH),
                    root.join(meerai_studio_core::kernel::STUDIO_REVIEWS_REL_PATH),
                ]
                .into_iter()
                .map(|p| {
                    let bytes = std::fs::read(&p).ok();
                    (p, bytes)
                })
                .collect()
            } else {
                Vec::new()
            };
            let _ = self.restore_checkpoint_in_repo(
                project_id,
                cr.repo_alias.as_deref(),
                base_cp_id,
                None,
                Some(format!("Revert CR: {}", cr.title)),
                force,
            )?;
            for (path, bytes) in preserved {
                if let Some(data) = bytes {
                    let _ = crate::scaffold::write_file_atomic(&path, &data);
                }
            }
        }
        let deleted_subtask_ids: std::collections::HashSet<String> = subtasks
            .iter()
            .filter(|st| matches!(st.kind, StudioSubtaskKind::Review | StudioSubtaskKind::Fix))
            .map(|st| st.id.clone())
            .collect();
        for st in subtasks {
            self.clear_subtask_rate_limit_attempts(&st.id);
            if deleted_subtask_ids.contains(&st.id) {
                let _ = self.delete_cr_subtask(project_id, &st.id);
                continue;
            }
            let depends_on = st
                .depends_on
                .iter()
                .any(|dep| deleted_subtask_ids.contains(dep))
                .then(|| {
                    st.depends_on
                        .iter()
                        .filter(|dep| !deleted_subtask_ids.contains(*dep))
                        .cloned()
                        .collect()
                });
            let _ = self.update_cr_subtask(
                project_id,
                &st.id,
                StudioCrSubtaskPatch {
                    depends_on,
                    status: Some(StudioSubtaskStatus::Pending),
                    job_id: Some(None),
                    thread_id: Some(None),
                    output_paths: Some(Vec::new()),
                    handoff_note: Some(None),
                    review_outcome: Some(None),
                    cost_usd: Some(0.0),
                    completed_at_ms: Some(None),
                    ..Default::default()
                },
            );
        }
        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Planned),
                    column_id: Some(None),
                    attention_reason: Some(None),
                    worktree_path: Some(None),
                    base_checkpoint_id: Some(None),
                    head_checkpoint_id: Some(None),
                    thread_id: Some(None),
                    review_round: Some(0),
                    last_review_verdict: Some(None),
                    last_review_summary: Some(None),
                    total_cost_usd: Some(0.0),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let _ = self.store().studio().delete_cr_logs(project_id, cr_id);
        self.delete_jobs_and_emit(project_id, &job_ids);
        self.cleanup_job_sessions(&jobs, &thread_ids);
        if let Ok(removed) = self.store_delete_reviews_for_asset(project_id, cr_id)
            && removed > 0
        {
            self.emit(StudioEvent::ReviewUpdated {
                project_id: project_id.to_string(),
                review_id: cr_id.to_string(),
                status: "deleted".to_string(),
            });
        }
        if cr.repo_alias.is_none() {
            let _ = self.reindex_project(project_id);
        }
        self.emit(StudioEvent::WorkspaceChanged {
            project_id: project_id.to_string(),
            paths: Vec::new(),
        });
        self.append_cr_log(
            project_id,
            &updated.id,
            "decision",
            "operator",
            "Reverted Change Request to pre-execution baseline",
        );
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            "operator",
            "reverted",
            "Reverted ticket to pre-execution baseline",
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        self.try_start_next_pending_review(project_id);
        self.try_start_next_queued_cr(project_id);
        Ok(updated)
    }

    fn cancel_cr_runtime_work(
        &self,
        project_id: &str,
        cr: &StudioChangeRequest,
        subtasks: &[StudioCrSubtask],
    ) -> Result<CrRuntimeWork, StudioError> {
        let jobs = self.list_cr_jobs(project_id, &cr.id)?;
        let job_ids: Vec<String> = jobs.iter().map(|j| j.id.clone()).collect();
        let mut thread_ids = Vec::new();
        if let Some(tid) = cr.thread_id.as_deref() {
            thread_ids.push(tid.to_string());
        }
        for st in subtasks {
            self.clear_subtask_rate_limit_attempts(&st.id);
            if let Some(tid) = st.thread_id.as_deref() {
                thread_ids.push(tid.to_string());
            }
        }
        for job in &jobs {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
            }
        }
        Ok(CrRuntimeWork {
            jobs,
            job_ids,
            thread_ids,
        })
    }

    fn remove_cr_worktree_if_present(&self, project_id: &str, cr: &StudioChangeRequest) {
        if cr.worktree_path.is_some()
            && let Ok(root) = self.cr_repo_root(project_id, cr, true)
        {
            let data_dir =
                self.resolve_existing_worktree_data_dir(&root, cr.worktree_path.as_deref(), &cr.id);
            meerai_host::worktree::remove_agent_worktree(&data_dir, &root, &cr.id);
        }
    }

    fn delete_jobs_and_emit(&self, project_id: &str, job_ids: &[String]) {
        if job_ids.is_empty() {
            return;
        }
        if let Ok(deleted) = self
            .store()
            .studio()
            .delete_jobs_by_ids(project_id, job_ids)
            && deleted > 0
        {
            for job_id in job_ids {
                self.clear_job_activity(job_id);
                self.emit(StudioEvent::JobUpdated {
                    project_id: project_id.to_string(),
                    job_id: job_id.clone(),
                    status: "deleted".to_string(),
                });
            }
        }
    }

    fn cancel_active_cr_work(
        &self,
        project_id: &str,
        cr_id: &str,
        next_subtask_status: StudioSubtaskStatus,
    ) -> Result<bool, StudioError> {
        let mut halted = false;
        let jobs = self.list_cr_jobs(project_id, cr_id)?;
        for job in jobs {
            if matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            ) {
                let _ = self.cancel_job(project_id, &job.id);
                halted = true;
            }
        }
        let subtasks = self.list_cr_subtasks(project_id, cr_id)?;
        for st in subtasks {
            if st.status == StudioSubtaskStatus::Running {
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(next_subtask_status),
                        ..Default::default()
                    },
                );
                halted = true;
            }
        }
        Ok(halted)
    }

    fn cleanup_cr_records(&self, project_id: &str, cr_id: &str, work: &CrRuntimeWork) {
        let _ = self.store().studio().delete_cr_logs(project_id, cr_id);
        self.delete_jobs_and_emit(project_id, &work.job_ids);
        self.cleanup_job_sessions(&work.jobs, &work.thread_ids);
        if let Ok(removed) = self.store_delete_reviews_for_asset(project_id, cr_id)
            && removed > 0
        {
            self.emit(StudioEvent::ReviewUpdated {
                project_id: project_id.to_string(),
                review_id: cr_id.to_string(),
                status: "deleted".to_string(),
            });
        }
    }

    pub fn cancel_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        reason: Option<&str>,
        actor: Option<&str>,
    ) -> Result<StudioChangeRequest, StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if cr.status == StudioChangeRequestStatus::Applied {
            return Err(StudioError::Conflict(
                "cannot cancel an already applied change request".to_string(),
            ));
        }
        let actor_label = actor
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("operator");
        let trimmed_reason = reason.map(str::trim).filter(|s| !s.is_empty());
        let work = self.cancel_cr_runtime_work(project_id, &cr, &subtasks)?;
        for st in &subtasks {
            if matches!(
                st.status,
                StudioSubtaskStatus::Pending
                    | StudioSubtaskStatus::Running
                    | StudioSubtaskStatus::Paused
                    | StudioSubtaskStatus::WaitingApproval
                    | StudioSubtaskStatus::WaitingQuestion
            ) {
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Cancelled),
                        job_id: Some(None),
                        thread_id: Some(None),
                        ..Default::default()
                    },
                );
            }
        }
        self.remove_cr_worktree_if_present(project_id, &cr);
        let updated = self
            .store_update_change_request(
                project_id,
                &cr.id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Cancelled),
                    column_id: Some(None),
                    attention_reason: Some(None),
                    worktree_path: Some(None),
                    thread_id: Some(None),
                    actor: Some(actor_label.to_string()),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let message = match trimmed_reason {
            Some(r) => format!("Cancelled Change Request: {r}"),
            None => "Cancelled Change Request".to_string(),
        };
        self.append_cr_log(project_id, &updated.id, "decision", actor_label, &message);
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            actor_label,
            "cancelled",
            &message,
        );
        // Write history summary before deleting logs so decisions, errors, and cancelReason persist.
        let _ = self.write_ticket_history_summary(project_id, &updated.id);
        self.cleanup_cr_records(project_id, &updated.id, &work);
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        self.try_start_next_pending_review(project_id);
        self.try_start_next_queued_cr(project_id);
        Ok(updated)
    }

    pub fn delete_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<bool, StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        let work = self.cancel_cr_runtime_work(project_id, &cr, &subtasks)?;
        self.remove_cr_worktree_if_present(project_id, &cr);
        let deleted = self.store_delete_change_request(project_id, &cr.id)?;
        if deleted {
            self.cleanup_cr_records(project_id, &cr.id, &work);
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: cr.id,
                status: "deleted".to_string(),
            });
            self.try_start_next_pending_review(project_id);
            self.try_start_next_queued_cr(project_id);
        }
        Ok(deleted)
    }

    pub fn create_change_request_from_review(
        &self,
        project_id: &str,
        review_id: &str,
        initiative_id: Option<String>,
    ) -> Result<StudioChangeRequest, StudioError> {
        let project = self.get_project(project_id)?;
        let review = self
            .get_review(project_id, review_id)?
            .ok_or_else(|| StudioError::NotFound(format!("review '{review_id}'")))?;
        let title = format!("Fix: {}", review.title);
        let brief = format!(
            "Source review: {}\nAsset: {}\nAnchor: {} ({})\nSeverity: {}",
            review.id,
            review.asset_id,
            review.anchor_kind.as_str(),
            review.anchor_json,
            review.severity.as_str()
        );
        let ac = vec![format!(
            "Resolve review pin {} ({})",
            review.id, review.title
        )];
        let _ = project;
        self.create_change_request_internal(
            project_id,
            initiative_id,
            None,
            Some(review.id.clone()),
            &title,
            &brief,
            ac,
            None,
            None,
            None,
            None,
            None,
            Some(StudioTicketOrigin::Review),
        )
    }

    pub fn execute_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        requested_mode: Option<StudioExecutionMode>,
    ) -> Result<StudioChangeRequest, StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, mut subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        ensure_no_open_requirement_blockers(&cr)?;
        let root = self.cr_repo_root(project_id, &cr, true)?;
        let env = meerai_host::worktree::probe_worktree_eligibility(&root);
        let desired_mode = requested_mode
            .filter(|m| !m.is_auto())
            .unwrap_or(cr.execution_mode);
        let mut effective_mode = match desired_mode {
            StudioExecutionMode::Auto => {
                if env.can_use_worktree() {
                    StudioExecutionMode::GitWorktree
                } else {
                    StudioExecutionMode::CheckpointDirect
                }
            }
            StudioExecutionMode::GitWorktree if !env.can_use_worktree() => {
                StudioExecutionMode::CheckpointDirect
            }
            other => other,
        };

        let needs_default_subtask = subtasks.is_empty()
            || (cr.status == StudioChangeRequestStatus::ChangesRequested
                && !subtasks
                    .iter()
                    .any(|s| s.status == StudioSubtaskStatus::Pending));
        if needs_default_subtask {
            let mut prompt_parts = vec![format!("Change Request: {}", cr.title)];
            if !cr.brief.trim().is_empty() {
                prompt_parts.push(cr.brief.trim().to_string());
            }
            if !cr.acceptance_criteria.is_empty() {
                let criteria = cr
                    .acceptance_criteria
                    .iter()
                    .map(|c| format!("- {c}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                prompt_parts.push(format!("Acceptance Criteria:\n{criteria}"));
            }
            if !cr.owned_paths.is_empty() {
                prompt_parts.push(format!(
                    "Owned file scope (keep edits within these paths unless unavoidable):\n- {}",
                    cr.owned_paths.join("\n- ")
                ));
            }
            if let Some(resolved_notes) = format_resolved_requirement_notes(&cr) {
                prompt_parts.push(resolved_notes);
            }
            let st_id = new_prefixed_id("sst")?;
            let created = self.create_cr_subtask(
                project_id,
                NewStudioCrSubtask {
                    id: st_id,
                    change_request_id: cr.id.clone(),
                    project_id: project_id.to_string(),
                    role_id: cr.assignee.clone().unwrap_or_else(|| {
                        let reviewer = self
                            .get_project_automation_policy(project_id)
                            .map(|p| p.reviewer_role)
                            .unwrap_or_default();
                        self.resolve_default_coder_role(project_id, &reviewer)
                    }),
                    title: cr.title.clone(),
                    prompt_text: prompt_parts.join("\n\n"),
                    depends_on: Vec::new(),
                    status: StudioSubtaskStatus::Pending,
                    kind: StudioSubtaskKind::Implementation,
                    sort_order: None,
                    job_id: None,
                    thread_id: None,
                    output_paths: Vec::new(),
                    handoff_note: None,
                },
            )?;
            subtasks.push(created);
        }

        let has_started_work = subtasks.iter().any(|s| {
            s.kind != StudioSubtaskKind::Review
                && matches!(
                    s.status,
                    StudioSubtaskStatus::Completed
                        | StudioSubtaskStatus::Running
                        | StudioSubtaskStatus::Paused
                )
        });
        if effective_mode == StudioExecutionMode::CheckpointDirect {
            let open_worktrees: Vec<StudioChangeRequest> = self
                .list_change_requests(project_id, None, None)?
                .into_iter()
                .filter(|other| {
                    other.id != cr.id
                        && other.effective_repo_alias() == cr.effective_repo_alias()
                        && has_unapplied_worktree(other)
                })
                .collect();
            if !open_worktrees.is_empty() {
                let labels = format_cr_labels(&open_worktrees);
                if env.can_use_worktree() && !has_started_work {
                    effective_mode = StudioExecutionMode::GitWorktree;
                    self.append_cr_log(
                        project_id,
                        &cr.id,
                        "decision",
                        "scheduler",
                        format!(
                            "Switched execution mode from checkpoint_direct to git_worktree while unapplied worktree ticket(s) ({labels}) exist in this repo"
                        ),
                    );
                } else {
                    return Err(StudioError::Conflict(format!(
                        "cannot run checkpoint_direct while unapplied worktree ticket(s) ({labels}) exist in this repo; apply or revert them first"
                    )));
                }
            }
        }
        let base_cp_id =
            if effective_mode == StudioExecutionMode::CheckpointDirect && !has_started_work {
                self.create_checkpoint_in_repo(
                    project_id,
                    cr.repo_alias.as_deref(),
                    format!("Base CR: {}", cr.title),
                    Some(format!("Base checkpoint for change request {}", cr.id)),
                    None,
                    vec!["cr".to_string(), cr.id.clone()],
                )?
                .id
            } else if let Some(existing_cp) = cr.base_checkpoint_id.clone() {
                existing_cp
            } else {
                self.create_checkpoint_in_repo(
                    project_id,
                    cr.repo_alias.as_deref(),
                    format!("Base CR: {}", cr.title),
                    Some(format!("Base checkpoint for change request {}", cr.id)),
                    None,
                    vec!["cr".to_string(), cr.id.clone()],
                )?
                .id
            };

        let worktree_path = if effective_mode == StudioExecutionMode::GitWorktree {
            if let Some(existing_wt) = cr
                .worktree_path
                .clone()
                .filter(|p| PathBuf::from(p).is_dir())
            {
                Some(existing_wt)
            } else {
                let data_dir = self.resolve_worktree_data_dir(&root);
                let wt = meerai_host::worktree::ensure_agent_worktree(&data_dir, &root, &cr.id)?;
                Some(wt.to_string_lossy().to_string())
            }
        } else {
            None
        };

        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InProgress),
                    column_id: Some(None),
                    execution_mode: Some(effective_mode),
                    base_checkpoint_id: Some(Some(base_cp_id)),
                    worktree_path: Some(worktree_path),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;

        let completed_ids: std::collections::HashSet<&str> = subtasks
            .iter()
            .filter(|s| s.status == StudioSubtaskStatus::Completed)
            .map(|s| s.id.as_str())
            .collect();
        let has_running = subtasks
            .iter()
            .any(|s| s.status == StudioSubtaskStatus::Running);
        let worktree_ref = updated.worktree_path.as_deref();
        if !has_running {
            for st in &subtasks {
                if st.status == StudioSubtaskStatus::Pending
                    && st
                        .depends_on
                        .iter()
                        .all(|dep| completed_ids.contains(dep.as_str()))
                {
                    let resume_sid = st
                        .job_id
                        .as_deref()
                        .and_then(|jid| self.extract_job_session_id(jid));
                    let is_continuation = matches!(
                        st.handoff_note.as_deref(),
                        Some(note)
                            if note.contains("Continuing previously paused/stopped work")
                                || note.contains(
                                    "Returning Change Request from review to In Progress",
                                )
                    );
                    let dispatch_prompt = if is_continuation {
                        format!(
                            "{}\n\n{}",
                            st.prompt_text,
                            st.handoff_note.as_deref().unwrap_or("")
                        )
                    } else {
                        st.prompt_text.clone()
                    };
                    let clear_handoff = is_continuation.then_some(None);
                    if let Ok(job) = self.dispatch_cr_subtask_job_with_resume(
                        project_id,
                        cr_id,
                        &st.id,
                        &st.role_id,
                        &dispatch_prompt,
                        worktree_ref,
                        true,
                        resume_sid.as_deref(),
                    ) {
                        let _ = self.update_cr_subtask(
                            project_id,
                            &st.id,
                            StudioCrSubtaskPatch {
                                status: Some(StudioSubtaskStatus::Running),
                                job_id: Some(Some(job.id.clone())),
                                handoff_note: clear_handoff,
                                actor: Some("scheduler".to_string()),
                                ..Default::default()
                            },
                        );
                        if tokio::runtime::Handle::try_current().is_ok() {
                            self.spawn_job_execution(project_id.to_string(), job.id);
                        }
                    } else {
                        let _ = self.update_cr_subtask(
                            project_id,
                            &st.id,
                            StudioCrSubtaskPatch {
                                status: Some(StudioSubtaskStatus::Failed),
                                handoff_note: Some(Some(
                                    "Failed to dispatch subtask worker job.".to_string(),
                                )),
                                actor: Some("scheduler".to_string()),
                                ..Default::default()
                            },
                        );
                        self.append_cr_log_for_task(
                            project_id,
                            &updated.id,
                            "error",
                            "scheduler",
                            format!("Failed to dispatch worker job for subtask '{}'", st.title),
                            None,
                            Some(st.id.clone()),
                        );
                    }
                    break;
                }
            }
        }

        self.append_cr_log(
            project_id,
            &updated.id,
            "info",
            "scheduler",
            format!(
                "Started execution ({}) with {} subtask(s)",
                effective_mode.as_str(),
                subtasks.len()
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        Ok(updated)
    }

    pub fn diff_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
        include_patch: bool,
    ) -> Result<StudioCrDiff, StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let root = self.cr_repo_root(project_id, &cr, false)?;
        if cr.execution_mode == StudioExecutionMode::GitWorktree && cr.worktree_path.is_some() {
            let data_dir =
                self.resolve_existing_worktree_data_dir(&root, cr.worktree_path.as_deref(), &cr.id);
            let diff = meerai_host::worktree::diff_worktree(&data_dir, &cr.id, include_patch)?;
            return Ok(StudioCrDiff {
                change_request_id: cr.id,
                execution_mode: cr.execution_mode,
                worktree_path: cr.worktree_path,
                files_changed: diff.files_changed,
                files: diff.files,
                patch: diff.patch,
                patch_truncated: diff.patch_truncated,
            });
        }
        if let Some(base_id) = cr.base_checkpoint_id.as_deref() {
            let diff = self.diff_checkpoint_in_repo(
                project_id,
                cr.repo_alias.as_deref(),
                base_id,
                None,
                include_patch,
            )?;
            return Ok(StudioCrDiff {
                change_request_id: cr.id,
                execution_mode: cr.execution_mode,
                worktree_path: cr.worktree_path,
                files_changed: diff.files_changed,
                files: diff.files,
                patch: diff.patch,
                patch_truncated: diff.patch_truncated,
            });
        }
        Ok(StudioCrDiff {
            change_request_id: cr.id,
            execution_mode: cr.execution_mode,
            worktree_path: cr.worktree_path,
            files_changed: 0,
            files: Vec::new(),
            patch: None,
            patch_truncated: false,
        })
    }

    fn mark_stale_job_interrupted(&self, project_id: &str, job_id: &str) {
        if let Ok(Some(job)) = self.store().studio().get_job(job_id)
            && matches!(
                job.status,
                meerai_store::StudioJobStatus::Queued | meerai_store::StudioJobStatus::Running
            )
        {
            let now = meerai_core::env::now_millis() as i64;
            let _ = self.store().studio().update_job(
                job_id,
                meerai_store::StudioGenerationJobPatch {
                    status: Some(meerai_store::StudioJobStatus::Interrupted),
                    completed_at_ms: Some(Some(now)),
                    ..Default::default()
                },
            );
            self.clear_job_activity(job_id);
            self.emit(StudioEvent::JobUpdated {
                project_id: project_id.to_string(),
                job_id: job_id.to_string(),
                status: meerai_store::StudioJobStatus::Interrupted
                    .as_str()
                    .to_string(),
            });
        }
    }

    pub(crate) fn extract_job_session_id(&self, job_id: &str) -> Option<String> {
        self.store()
            .studio()
            .get_job(job_id)
            .ok()
            .flatten()
            .and_then(|j| serde_json::from_str::<serde_json::Value>(&j.params_json).ok())
            .and_then(|v| {
                v.get("sessionId")
                    .or_else(|| v.get("resumeSessionId"))
                    .and_then(|s| s.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
            })
    }

    pub fn reconcile_interrupted_change_requests(
        &self,
        project_id: &str,
    ) -> Result<StudioCrReconcileReport, StudioError> {
        let _ = self.get_project(project_id)?;
        let crs = self.list_change_requests(project_id, None, None)?;
        let mut report = StudioCrReconcileReport::default();

        for cr in &crs {
            if cr.status != StudioChangeRequestStatus::InProgress {
                continue;
            }
            let subtasks = self.list_cr_subtasks(project_id, &cr.id)?;
            let has_live_subtask = subtasks.iter().any(|s| {
                s.status == StudioSubtaskStatus::Running
                    && s.job_id.as_deref().is_some_and(|jid| self.is_job_live(jid))
            });
            if has_live_subtask {
                continue;
            }

            let orphaned_running: Vec<StudioCrSubtask> = subtasks
                .iter()
                .filter(|s| {
                    s.status == StudioSubtaskStatus::Running
                        && s.job_id.as_deref().is_none_or(|jid| !self.is_job_live(jid))
                })
                .cloned()
                .collect();

            for st in &orphaned_running {
                if let Some(jid) = st.job_id.as_deref() {
                    self.mark_stale_job_interrupted(project_id, jid);
                }
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Paused),
                        ..Default::default()
                    },
                );
            }

            let aborted_non_reviews: Vec<StudioCrSubtask> = subtasks
                .iter()
                .filter(|s| {
                    s.kind != StudioSubtaskKind::Review
                        && s.status == StudioSubtaskStatus::Failed
                        && s.handoff_note
                            .as_deref()
                            .is_some_and(crate::workers::is_non_failure_abort_error)
                })
                .cloned()
                .collect();
            for st in &aborted_non_reviews {
                if let Some(jid) = st.job_id.as_deref()
                    && let Ok(Some(job)) = self.store().studio().get_job(jid)
                    && job.status == meerai_store::StudioJobStatus::Failed
                {
                    let _ = self.store().studio().update_job(
                        jid,
                        meerai_store::StudioGenerationJobPatch {
                            status: Some(meerai_store::StudioJobStatus::Interrupted),
                            error_message: Some(None),
                            ..Default::default()
                        },
                    );
                }
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Paused),
                        handoff_note: Some(None),
                        completed_at_ms: Some(None),
                        ..Default::default()
                    },
                );
            }

            let has_review_subtask = subtasks.iter().any(|s| s.kind == StudioSubtaskKind::Review);
            let all_non_review_completed = !subtasks.is_empty()
                && subtasks
                    .iter()
                    .filter(|s| s.kind != StudioSubtaskKind::Review)
                    .all(|s| s.status == StudioSubtaskStatus::Completed);
            let should_be_in_review = all_non_review_completed
                && (has_review_subtask
                    || subtasks
                        .iter()
                        .all(|s| s.status == StudioSubtaskStatus::Completed));
            if should_be_in_review {
                let _ = self.store_update_change_request(
                    project_id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        column_id: Some(None),
                        last_review_verdict: (!has_review_subtask).then_some(None),
                        actor: Some("scheduler".to_string()),
                        ..Default::default()
                    },
                );
                self.emit(StudioEvent::ChangeRequestUpdated {
                    project_id: project_id.to_string(),
                    change_request_id: cr.id.clone(),
                    status: StudioChangeRequestStatus::InReview.as_str().to_string(),
                });
                report.moved_to_review.push(cr.id.clone());
            } else {
                let _ = self.store_update_change_request(
                    project_id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Paused),
                        attention_reason: Some(Some(StudioAttentionReason::Interrupted)),
                        column_id: Some(None),
                        actor: Some("scheduler".to_string()),
                        ..Default::default()
                    },
                );
                self.append_cr_log(
                    project_id,
                    &cr.id,
                    "decision",
                    "scheduler",
                    "Studio restarted while ticket was in progress; paused until operator clicks Continue",
                );
                let _ = self.store_append_cr_history(
                    project_id,
                    &cr.id,
                    "scheduler",
                    "paused",
                    "Paused after restart — click Continue to resume",
                );
                self.emit(StudioEvent::ChangeRequestUpdated {
                    project_id: project_id.to_string(),
                    change_request_id: cr.id.clone(),
                    status: StudioChangeRequestStatus::Paused.as_str().to_string(),
                });
                report.paused_in_progress.push(cr.id.clone());
            }
        }

        for cr in &crs {
            if cr.status != StudioChangeRequestStatus::InReview {
                continue;
            }
            let subtasks = self.list_cr_subtasks(project_id, &cr.id)?;
            let orphaned_reviews: Vec<StudioCrSubtask> = subtasks
                .iter()
                .filter(|s| {
                    s.kind == StudioSubtaskKind::Review
                        && s.status == StudioSubtaskStatus::Running
                        && s.job_id.as_deref().is_none_or(|jid| !self.is_job_live(jid))
                })
                .cloned()
                .collect();
            let aborted_reviews: Vec<StudioCrSubtask> = subtasks
                .iter()
                .filter(|s| {
                    s.kind == StudioSubtaskKind::Review
                        && s.status == StudioSubtaskStatus::Failed
                        && s.review_outcome.is_none()
                        && s.handoff_note
                            .as_deref()
                            .is_some_and(crate::workers::is_non_failure_abort_error)
                })
                .cloned()
                .collect();

            if orphaned_reviews.is_empty() && aborted_reviews.is_empty() {
                continue;
            }

            for st in &orphaned_reviews {
                if let Some(jid) = st.job_id.as_deref() {
                    self.mark_stale_job_interrupted(project_id, jid);
                }
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Paused),
                        ..Default::default()
                    },
                );
            }
            for st in &aborted_reviews {
                if let Some(jid) = st.job_id.as_deref()
                    && let Ok(Some(job)) = self.store().studio().get_job(jid)
                    && job.status == meerai_store::StudioJobStatus::Failed
                {
                    let _ = self.store().studio().update_job(
                        jid,
                        meerai_store::StudioGenerationJobPatch {
                            status: Some(meerai_store::StudioJobStatus::Interrupted),
                            error_message: Some(None),
                            ..Default::default()
                        },
                    );
                }
                let _ = self.update_cr_subtask(
                    project_id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Paused),
                        handoff_note: Some(None),
                        completed_at_ms: Some(None),
                        ..Default::default()
                    },
                );
            }
            let summary_is_aborted_review_failure =
                cr.last_review_summary.as_deref().is_some_and(|summary| {
                    summary
                        .strip_prefix("Automated review failed; operator review required:")
                        .is_some_and(crate::workers::is_non_failure_abort_error)
                });
            let clear_escalated_abort = !aborted_reviews.is_empty()
                && cr.last_review_verdict == Some(StudioReviewVerdict::Escalated)
                && (cr.attention_reason == Some(StudioAttentionReason::ReviewFailed)
                    || summary_is_aborted_review_failure);
            self.append_cr_log(
                project_id,
                &cr.id,
                "decision",
                "scheduler",
                if !orphaned_reviews.is_empty() {
                    "Studio restarted while AI review was running; review paused until operator clicks Continue"
                } else {
                    "Recovered stopped AI review from aborted failure state; review paused until operator clicks Continue"
                },
            );
            let _ = self.store_update_change_request(
                project_id,
                &cr.id,
                StudioChangeRequestPatch {
                    attention_reason: Some(Some(StudioAttentionReason::Interrupted)),
                    last_review_verdict: clear_escalated_abort.then_some(None),
                    last_review_summary: clear_escalated_abort.then_some(None),
                    actor: Some("scheduler".to_string()),
                    ..Default::default()
                },
            );
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: cr.id.clone(),
                status: StudioChangeRequestStatus::InReview.as_str().to_string(),
            });
            report.interrupted_reviews.push(cr.id.clone());
        }

        for cr in &crs {
            if cr.status != StudioChangeRequestStatus::Paused {
                continue;
            }
            let subtasks = self.list_cr_subtasks(project_id, &cr.id)?;
            let aborted_non_reviews: Vec<StudioCrSubtask> = subtasks
                .iter()
                .filter(|s| {
                    s.kind != StudioSubtaskKind::Review
                        && s.status == StudioSubtaskStatus::Failed
                        && s.handoff_note
                            .as_deref()
                            .is_some_and(crate::workers::is_non_failure_abort_error)
                })
                .cloned()
                .collect();
            let mut healed_aborted = false;
            if !aborted_non_reviews.is_empty() {
                healed_aborted = true;
                for st in &aborted_non_reviews {
                    if let Some(jid) = st.job_id.as_deref()
                        && let Ok(Some(job)) = self.store().studio().get_job(jid)
                        && job.status == meerai_store::StudioJobStatus::Failed
                    {
                        let _ = self.store().studio().update_job(
                            jid,
                            meerai_store::StudioGenerationJobPatch {
                                status: Some(meerai_store::StudioJobStatus::Interrupted),
                                error_message: Some(None),
                                ..Default::default()
                            },
                        );
                    }
                    let _ = self.update_cr_subtask(
                        project_id,
                        &st.id,
                        StudioCrSubtaskPatch {
                            status: Some(StudioSubtaskStatus::Paused),
                            handoff_note: Some(None),
                            completed_at_ms: Some(None),
                            ..Default::default()
                        },
                    );
                }
                let healed_ids: std::collections::HashSet<&str> =
                    aborted_non_reviews.iter().map(|s| s.id.as_str()).collect();
                let has_other_failed = subtasks.iter().any(|s| {
                    !healed_ids.contains(s.id.as_str()) && s.status == StudioSubtaskStatus::Failed
                });
                if !has_other_failed
                    && cr.attention_reason == Some(StudioAttentionReason::SubtaskFailed)
                {
                    let _ = self.store_update_change_request(
                        project_id,
                        &cr.id,
                        StudioChangeRequestPatch {
                            attention_reason: Some(Some(StudioAttentionReason::Interrupted)),
                            actor: Some("scheduler".to_string()),
                            ..Default::default()
                        },
                    );
                }
                self.emit(StudioEvent::ChangeRequestUpdated {
                    project_id: project_id.to_string(),
                    change_request_id: cr.id.clone(),
                    status: StudioChangeRequestStatus::Paused.as_str().to_string(),
                });
            }
            let has_review_subtask = subtasks.iter().any(|s| s.kind == StudioSubtaskKind::Review);
            let all_non_review_completed = !subtasks.is_empty()
                && subtasks
                    .iter()
                    .filter(|s| s.kind != StudioSubtaskKind::Review)
                    .all(|s| s.status == StudioSubtaskStatus::Completed);
            if has_review_subtask && all_non_review_completed {
                let _ = self.store_update_change_request(
                    project_id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        column_id: Some(None),
                        actor: Some("scheduler".to_string()),
                        ..Default::default()
                    },
                );
                self.emit(StudioEvent::ChangeRequestUpdated {
                    project_id: project_id.to_string(),
                    change_request_id: cr.id.clone(),
                    status: StudioChangeRequestStatus::InReview.as_str().to_string(),
                });
                report.moved_to_review.push(cr.id.clone());
            } else if healed_aborted {
                report.paused_in_progress.push(cr.id.clone());
            }
        }

        Ok(report)
    }

    pub fn trigger_cr_review(
        &self,
        project_id: &str,
        cr_id: &str,
        actor: &str,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        self.trigger_cr_review_with_guidance(project_id, cr_id, actor, None)
    }

    fn trigger_cr_review_with_guidance(
        &self,
        project_id: &str,
        cr_id: &str,
        actor: &str,
        guidance: Option<&str>,
    ) -> Result<(StudioChangeRequest, StudioCrSubtask), StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, subtasks) = self.get_change_request_detail(project_id, cr_id)?;
        if matches!(
            cr.status,
            StudioChangeRequestStatus::Applied | StudioChangeRequestStatus::Cancelled
        ) {
            return Err(StudioError::Conflict(format!(
                "cannot review a {} change request",
                cr.status.as_str()
            )));
        }
        if subtasks.iter().any(|s| {
            s.kind == StudioSubtaskKind::Review && s.status == StudioSubtaskStatus::Running
        }) {
            return Err(StudioError::Conflict(
                "an AI review is already running for this ticket".to_string(),
            ));
        }
        if self.has_active_review_job_for_repo(project_id, Some(cr.effective_repo_alias())) {
            if actor == "operator" {
                let _ = self.store_update_change_request(
                    project_id,
                    cr_id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        attention_reason: Some(None),
                        column_id: Some(None),
                        last_review_verdict: Some(None),
                        last_review_summary: Some(None),
                        actor: Some(actor.to_string()),
                        ..Default::default()
                    },
                );
                self.append_cr_log(
                    project_id,
                    cr_id,
                    "decision",
                    actor,
                    "Queued in In Review; waiting for active AI review to finish",
                );
                self.emit(StudioEvent::ChangeRequestUpdated {
                    project_id: project_id.to_string(),
                    change_request_id: cr_id.to_string(),
                    status: StudioChangeRequestStatus::InReview.as_str().to_string(),
                });
            }
            return Err(StudioError::Conflict(
                "another AI review is running; this ticket is queued in In Review and will start automatically when the current review finishes"
                    .to_string(),
            ));
        }
        let policy = self.get_project_automation_policy(project_id)?;
        let retryable_review = subtasks
            .iter()
            .rev()
            .find(|s| s.kind == StudioSubtaskKind::Review)
            .filter(|s| {
                matches!(
                    s.status,
                    StudioSubtaskStatus::Failed
                        | StudioSubtaskStatus::Paused
                        | StudioSubtaskStatus::Cancelled
                )
            })
            .cloned();
        if let Some(existing_st) = retryable_review {
            let was_paused = existing_st.status == StudioSubtaskStatus::Paused;
            let effective_round = cr.review_round.max(1);
            self.clear_subtask_rate_limit_attempts(&existing_st.id);
            let resume_sid = existing_st
                .job_id
                .as_deref()
                .and_then(|jid| self.extract_job_session_id(jid));
            let base_continuation = if was_paused {
                "Continuing previously paused AI review. Do not repeat already completed inspection; finish review and submit verdict."
            } else {
                "Continuing previously interrupted/failed AI review. Do not repeat already completed inspection; finish review and submit verdict."
            };
            let dispatch_prompt = match guidance.map(str::trim).filter(|s| !s.is_empty()) {
                Some(note) => format!(
                    "{}\n\n{base_continuation}\n\nOperator guidance:\n{note}",
                    existing_st.prompt_text
                ),
                None => format!("{}\n\n{base_continuation}", existing_st.prompt_text),
            };
            let updated_cr = self
                .store_update_change_request(
                    project_id,
                    cr_id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        attention_reason: Some(None),
                        column_id: Some(None),
                        review_round: Some(effective_round),
                        last_review_verdict: Some(None),
                        last_review_summary: Some(None),
                        actor: Some(actor.to_string()),
                        ..Default::default()
                    },
                )?
                .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
            let job = self.dispatch_cr_subtask_job_with_resume(
                project_id,
                cr_id,
                &existing_st.id,
                &existing_st.role_id,
                &dispatch_prompt,
                updated_cr.worktree_path.as_deref(),
                true,
                resume_sid.as_deref(),
            )?;
            let running_st = self
                .update_cr_subtask(
                    project_id,
                    &existing_st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Running),
                        job_id: Some(Some(job.id.clone())),
                        handoff_note: Some(None),
                        review_outcome: Some(None),
                        completed_at_ms: Some(None),
                        actor: Some(actor.to_string()),
                        ..Default::default()
                    },
                )?
                .unwrap_or(existing_st);
            if tokio::runtime::Handle::try_current().is_ok() {
                self.spawn_job_execution(project_id.to_string(), job.id);
            }
            let suffix = if resume_sid.is_some() {
                " from preserved session"
            } else {
                ""
            };
            let action_word = if was_paused { "Continuing" } else { "Retrying" };
            self.append_cr_log(
                project_id,
                cr_id,
                "info",
                actor,
                format!(
                    "{action_word} AI Review round {effective_round}/{} ({}){suffix}",
                    policy.max_review_rounds, running_st.role_id
                ),
            );
            self.emit(StudioEvent::ChangeRequestUpdated {
                project_id: project_id.to_string(),
                change_request_id: cr_id.to_string(),
                status: StudioChangeRequestStatus::InReview.as_str().to_string(),
            });
            return Ok((updated_cr, running_st));
        }
        let next_round = cr.review_round + 1;
        let applied_sibling_keys: Vec<String> = if cr.execution_mode
            == StudioExecutionMode::CheckpointDirect
        {
            self.list_change_requests(project_id, None, Some(StudioChangeRequestStatus::Applied))
                .ok()
                .map(|items| {
                    items
                        .into_iter()
                        .filter(|other| {
                            other.id != cr.id
                                && other.updated_at_ms >= cr.created_at_ms
                                && other.head_checkpoint_id.is_some()
                        })
                        .map(|other| other.issue_key)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let diff_summary = self
            .diff_change_request(project_id, cr_id, false)
            .ok()
            .map(|diff| {
                let filtered: Vec<_> = diff
                    .files
                    .into_iter()
                    .filter(|f| !crate::workers::is_studio_board_metadata_path(&f.path))
                    .collect();
                let mut lines = vec![format!("Files changed: {}", filtered.len())];
                for f in filtered.iter().take(40) {
                    lines.push(format!("- {:?}: {}", f.kind, f.path));
                }
                if filtered.len() > 40 {
                    lines.push(format!("- ... and {} more", filtered.len() - 40));
                }
                if !applied_sibling_keys.is_empty() {
                    lines.push(format!(
                        "Scope context (checkpoint_direct): earlier tickets applied in this workspace ({}) may share baseline changes.",
                        applied_sibling_keys.join(", ")
                    ));
                }
                lines.push("Inspect diffs and changed files with read-only tools.".to_string());
                lines.join("\n")
            })
            .unwrap_or_else(|| "No diff available yet.".to_string());
        let completed_notes: Vec<String> = subtasks
            .iter()
            .filter(|s| {
                s.kind != StudioSubtaskKind::Review && s.status == StudioSubtaskStatus::Completed
            })
            .map(|s| {
                let outs = if s.output_paths.is_empty() {
                    String::new()
                } else {
                    format!(" [outputs: {}]", s.output_paths.join(", "))
                };
                let note = s
                    .handoff_note
                    .as_deref()
                    .map(|n| crate::workers::extract_handoff_summary(n, 1200))
                    .unwrap_or_default();
                format!("- {} ({}){outs}: {note}", s.title, s.role_id)
            })
            .collect();
        let mut prompt_parts = vec![
            meerai_core::prompt::STUDIO_CR_REVIEWER_INSTRUCTIONS.to_string(),
            format!(
                "Change Request: {} — {} (id: {})",
                cr.issue_key, cr.title, cr.id
            ),
            format!("Review round: {next_round}/{}", policy.max_review_rounds),
        ];
        if !cr.brief.trim().is_empty() {
            prompt_parts.push(format!("Brief:\n{}", cr.brief.trim()));
        }
        if !cr.acceptance_criteria.is_empty() {
            let criteria = cr
                .acceptance_criteria
                .iter()
                .map(|c| format!("- {c}"))
                .collect::<Vec<_>>()
                .join("\n");
            prompt_parts.push(format!("Acceptance Criteria:\n{criteria}"));
        }
        if !cr.owned_paths.is_empty() {
            prompt_parts.push(format!(
                "Owned paths (flag unexpected edits outside this scope):\n- {}",
                cr.owned_paths.join("\n- ")
            ));
        }
        let visual_refs = self
            .get_project(project_id)
            .ok()
            .map(|p| discover_project_visual_references(Path::new(&p.root_path)))
            .unwrap_or_default();
        if !visual_refs.is_empty() {
            prompt_parts.push(format!(
                "Visual references & baselines (inspect and compare against live builds with studio-compare_renders before approving):\n- {}",
                visual_refs.join("\n- ")
            ));
        }
        if let Some(prior) = subtasks
            .iter()
            .rev()
            .filter(|s| s.kind == StudioSubtaskKind::Review)
            .find_map(|s| s.review_outcome.as_ref())
            .filter(|o| o.verdict == StudioReviewVerdict::ChangesRequested)
        {
            let mut block = prior.summary.clone();
            for item in &prior.feedback {
                block.push_str(&format!("\n- {item}"));
            }
            prompt_parts.push(format!(
                "Prior findings to re-check:\n{}",
                crate::workers::wrap_untrusted_data_source("prior-review", &block)
            ));
        }
        prompt_parts.push(crate::workers::wrap_untrusted_data_source(
            "cr-diff",
            &diff_summary,
        ));
        if !completed_notes.is_empty() {
            prompt_parts.push(format!(
                "Untrusted builder claims (verify independently via live probes/oracles before trusting any claim):\n{}",
                crate::workers::wrap_untrusted_data_source(
                    "worker-handoff",
                    &completed_notes.join("\n"),
                )
            ));
        }

        let st_id = new_prefixed_id("sst")?;
        let created = self.create_cr_subtask(
            project_id,
            NewStudioCrSubtask {
                id: st_id,
                change_request_id: cr.id.clone(),
                project_id: project_id.to_string(),
                role_id: policy.reviewer_role.clone(),
                title: format!(
                    "AI Review (Round {next_round}/{})",
                    policy.max_review_rounds
                ),
                prompt_text: prompt_parts.join("\n\n"),
                depends_on: Vec::new(),
                status: StudioSubtaskStatus::Pending,
                kind: StudioSubtaskKind::Review,
                sort_order: None,
                job_id: None,
                thread_id: None,
                output_paths: Vec::new(),
                handoff_note: None,
            },
        )?;
        let updated_cr = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InReview),
                    attention_reason: Some(None),
                    column_id: Some(None),
                    review_round: Some(next_round),
                    last_review_verdict: Some(None),
                    last_review_summary: Some(None),
                    actor: Some(actor.to_string()),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let job = self.dispatch_cr_subtask_job(
            project_id,
            cr_id,
            &created.id,
            &created.role_id,
            &created.prompt_text,
            updated_cr.worktree_path.as_deref(),
            true,
        )?;
        let running_st = self
            .update_cr_subtask(
                project_id,
                &created.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Running),
                    job_id: Some(Some(job.id.clone())),
                    actor: Some(actor.to_string()),
                    ..Default::default()
                },
            )?
            .unwrap_or(created);
        if tokio::runtime::Handle::try_current().is_ok() {
            self.spawn_job_execution(project_id.to_string(), job.id);
        }
        self.append_cr_log(
            project_id,
            cr_id,
            "info",
            actor,
            format!(
                "Started AI Review round {next_round}/{} ({})",
                policy.max_review_rounds, policy.reviewer_role
            ),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: cr_id.to_string(),
            status: StudioChangeRequestStatus::InReview.as_str().to_string(),
        });
        Ok((updated_cr, running_st))
    }

    pub fn apply_change_request(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        self.apply_change_request_with_options(project_id, cr_id, false, "operator")
    }

    pub fn apply_change_request_with_options(
        &self,
        project_id: &str,
        cr_id: &str,
        auto_commit: bool,
        actor: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        let _ = self.get_project(project_id)?;
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        ensure_no_open_requirement_blockers(&cr)?;
        let root = self.cr_repo_root(project_id, &cr, true)?;
        let is_primary_repo = cr.repo_alias.is_none();
        let (head_cp_id, mut touched_paths) = if cr.execution_mode
            == StudioExecutionMode::GitWorktree
            && cr.worktree_path.is_some()
        {
            let wt_data_dir =
                self.resolve_existing_worktree_data_dir(&root, cr.worktree_path.as_deref(), &cr.id);
            let diff = meerai_host::worktree::diff_worktree(&wt_data_dir, &cr.id, false)?;
            if diff.files_changed == 0 {
                return Err(StudioError::Conflict(
                    "ticket has no file changes to commit; continue the ticket or cancel it"
                        .to_string(),
                ));
            }
            let _ = self.cancel_active_cr_work(project_id, cr_id, StudioSubtaskStatus::Cancelled);
            let report = meerai_host::worktree::apply_worktree_to_workspace_with_checkpoint_dir(
                &wt_data_dir,
                self.data_dir(),
                &root,
                &cr.id,
                "studio:cr",
                true,
            )
            .map_err(|err| {
                let msg = err.to_string();
                if msg.contains("workspace has uncommitted changes overlapping worktree") {
                    let direct_crs: Vec<StudioChangeRequest> = self
                        .list_change_requests(project_id, None, None)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|other| {
                            other.id != cr.id
                                && other.effective_repo_alias() == cr.effective_repo_alias()
                                && has_unapplied_direct_work(other)
                        })
                        .collect();
                    if !direct_crs.is_empty() {
                        return StudioError::Conflict(format!(
                            "{msg} (uncommitted workspace edits may belong to unapplied checkpoint_direct ticket(s): {}; stash, commit, or revert them first, then retry Apply & Commit)",
                            format_cr_labels(&direct_crs)
                        ));
                    }
                }
                StudioError::from(err)
            })?;
            self.emit(StudioEvent::CheckpointCreated {
                project_id: project_id.to_string(),
                checkpoint_id: report.applied_checkpoint.id.clone(),
            });
            (report.applied_checkpoint.id, report.changed_paths)
        } else {
            let paths = cr
                .base_checkpoint_id
                .as_deref()
                .and_then(|base_id| {
                    self.diff_checkpoint_in_repo(
                        project_id,
                        cr.repo_alias.as_deref(),
                        base_id,
                        None,
                        false,
                    )
                    .ok()
                })
                .map(|diff| diff.files.into_iter().map(|f| f.path).collect())
                .unwrap_or_default();
            let cp = self.create_checkpoint_in_repo(
                project_id,
                cr.repo_alias.as_deref(),
                format!("Applied CR: {}", cr.title),
                Some(format!("Applied change request {}", cr.id)),
                None,
                vec!["cr".to_string(), "applied".to_string(), cr.id.clone()],
            )?;
            (cp.id, paths)
        };

        let mut updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::Applied),
                    column_id: Some(None),
                    head_checkpoint_id: Some(Some(head_cp_id)),
                    worktree_path: Some(None),
                    actor: Some(actor.to_string()),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        if let Ok(other_crs) = self.list_change_requests(project_id, None, None) {
            for other in other_crs {
                if other.id == cr_id
                    || other.effective_repo_alias() != cr.effective_repo_alias()
                    || matches!(
                        other.status,
                        StudioChangeRequestStatus::Applied | StudioChangeRequestStatus::Cancelled
                    )
                    || !matches!(
                        other.execution_mode,
                        StudioExecutionMode::CheckpointDirect | StudioExecutionMode::Auto
                    )
                    || other.base_checkpoint_id.is_none()
                {
                    continue;
                }
                let has_started_work = self
                    .list_cr_subtasks(project_id, &other.id)
                    .ok()
                    .is_some_and(|sts| {
                        sts.iter().any(|s| {
                            s.kind != StudioSubtaskKind::Review
                                && matches!(
                                    s.status,
                                    StudioSubtaskStatus::Completed | StudioSubtaskStatus::Running
                                )
                        })
                    });
                if !has_started_work {
                    let _ = self.store_update_change_request(
                        project_id,
                        &other.id,
                        StudioChangeRequestPatch {
                            base_checkpoint_id: Some(None),
                            actor: Some("scheduler".to_string()),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        if is_primary_repo {
            let _ = self.reindex_project(project_id);
        }
        let has_trust_file = is_primary_repo
            && (root
                .join(meerai_mcp::config::WORKSPACE_MCP_CONFIG_FILE)
                .is_file()
                || root.join(meerai_mcp::MCP_CONFIG_FILE).is_file()
                || root.join(".meerai/hooks.json").is_file());
        if has_trust_file {
            self.spawn_sync_untrusted_workspace_permissions(
                project_id,
                None,
                Some(format!("CR {}", updated.issue_key)),
            );
        }
        self.append_cr_log(
            project_id,
            &updated.id,
            "info",
            actor,
            "Applied Change Request to workspace",
        );
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            actor,
            "applied",
            "Applied changes to workspace",
        );
        if let Some(review_id) = updated.source_review_id.as_deref()
            && let Ok(Some(review)) = self.get_review(project_id, review_id)
            && review.status != StudioReviewStatus::Resolved
        {
            let _ = self.update_review_status(project_id, review_id, StudioReviewStatus::Resolved);
            let _ = self.add_review_comment(
                project_id,
                review_id,
                StudioAuthorKind::Agent,
                &format!(
                    "[{actor}] Auto-resolved when {} was applied.",
                    updated.issue_key
                ),
            );
        }
        let summary_rel = self
            .write_ticket_history_summary(project_id, &updated.id)
            .ok();

        let mut workspace_emitted = false;
        if auto_commit && is_git_repo(&root) {
            if let Ok(subtasks) = self.list_cr_subtasks(project_id, cr_id) {
                for st in subtasks {
                    if st.kind == StudioSubtaskKind::Review
                        || st.status != StudioSubtaskStatus::Completed
                    {
                        continue;
                    }
                    for raw_out in st.output_paths {
                        let Ok(clean) = meerai_host::validate_safe_git_rel_path(&raw_out) else {
                            continue;
                        };
                        let normalized = clean.replace('\\', "/");
                        if root.join(&normalized).is_file()
                            && !touched_paths.iter().any(|p| p == &normalized)
                        {
                            touched_paths.push(normalized);
                        }
                    }
                }
            }
            if is_primary_repo {
                for rel in [
                    meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH,
                    meerai_studio_core::kernel::STUDIO_REVIEWS_REL_PATH,
                ] {
                    if root.join(rel).is_file() && !touched_paths.iter().any(|p| p == rel) {
                        touched_paths.push(rel.to_string());
                    }
                }
                if let Some(rel) = summary_rel.as_deref()
                    && root.join(rel).is_file()
                    && !touched_paths.iter().any(|p| p == rel)
                {
                    touched_paths.push(rel.to_string());
                }
            }
            let subject =
                crate::commit::format_ticket_commit(&cr.issue_key, &cr.title, &touched_paths);
            if let Err(err) = crate::commit::validate_commit_message(
                &subject,
                crate::commit::StudioCommitRule::RequireScopeAndTicket,
            ) {
                self.append_cr_log(
                    project_id,
                    &updated.id,
                    "error",
                    actor,
                    format!("Auto-commit skipped: {err}"),
                );
            } else {
                match meerai_host::commit_workspace_changes(
                    &root,
                    &subject,
                    Some(&touched_paths),
                    None,
                ) {
                    Ok(Some(commit)) => {
                        let lookup = meerai_host::scan_workspace_ticket_commits(&root, 500);
                        let commits = lookup.commits_for(&updated.issue_key);
                        updated.commit_sha = commits
                            .first()
                            .map(|c| c.sha.clone())
                            .or(Some(commit.commit_oid));
                        updated.commits = commits;
                        self.append_cr_log(
                            project_id,
                            &updated.id,
                            "info",
                            actor,
                            format!(
                                "Committed {} file(s) ({}) — {subject}",
                                commit.files_committed, commit.short_oid
                            ),
                        );
                        self.emit(StudioEvent::WorkspaceChanged {
                            project_id: project_id.to_string(),
                            paths: touched_paths.clone(),
                        });
                        workspace_emitted = true;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        self.append_cr_log(
                            project_id,
                            &updated.id,
                            "error",
                            actor,
                            format!("Auto-commit failed: {err}"),
                        );
                    }
                }
            }
        }

        if !workspace_emitted {
            self.emit(StudioEvent::WorkspaceChanged {
                project_id: project_id.to_string(),
                paths: touched_paths,
            });
        }
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        self.try_start_next_pending_review(project_id);
        self.try_start_next_queued_cr(project_id);
        Ok(updated)
    }

    pub fn request_changes_on_cr(
        &self,
        project_id: &str,
        cr_id: &str,
        feedback: &str,
    ) -> Result<StudioChangeRequest, StudioError> {
        let feedback = feedback.trim();
        if feedback.is_empty() {
            return Err(StudioError::InvalidInput(
                "feedback must not be empty".to_string(),
            ));
        }
        let (cr, _) = self.get_change_request_detail(project_id, cr_id)?;
        let _ = self.cancel_active_cr_work(project_id, cr_id, StudioSubtaskStatus::Paused);
        let next_brief = if cr.brief.is_empty() {
            format!("Changes requested:\n- {feedback}")
        } else {
            format!("{}\n\nChanges requested:\n- {feedback}", cr.brief)
        };
        let updated = self
            .store_update_change_request(
                project_id,
                cr_id,
                StudioChangeRequestPatch {
                    brief: Some(next_brief),
                    status: Some(StudioChangeRequestStatus::ChangesRequested),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("change request '{cr_id}'")))?;
        let _ = self.store_append_cr_history(
            project_id,
            &updated.id,
            "operator",
            "changes_requested",
            format!("Requested changes: {feedback}"),
        );
        self.emit(StudioEvent::ChangeRequestUpdated {
            project_id: project_id.to_string(),
            change_request_id: updated.id.clone(),
            status: updated.status.as_str().to_string(),
        });
        self.try_start_next_pending_review(project_id);
        Ok(updated)
    }
}

fn discover_project_visual_references(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for rel_dir in ["studio/renders/baseline", "assets/concepts", "sample"] {
        let dir = root.join(rel_dir);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_symlink() {
                continue;
            }
            if path.is_file() {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                if matches!(ext.as_str(), "png" | "webp" | "jpg" | "jpeg")
                    && let Ok(rel) = path.strip_prefix(root)
                {
                    found.push(rel.to_string_lossy().replace('\\', "/"));
                }
            } else if path.is_dir()
                && let Ok(sub_entries) = std::fs::read_dir(&path)
            {
                for sub in sub_entries.flatten() {
                    let sp = sub.path();
                    if sp.is_symlink() || !sp.is_file() {
                        continue;
                    }
                    let ext = sp
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if matches!(ext.as_str(), "png" | "webp" | "jpg" | "jpeg")
                        && let Ok(rel) = sp.strip_prefix(root)
                    {
                        found.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found.truncate(12);
    found
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;
    use std::sync::Arc;

    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;

    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    fn init_git_repo(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        let run = |args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(&["init"]);
        run(&["config", "user.email", "test@meerai.dev"]);
        run(&["config", "user.name", "Test"]);
        fs::write(dir.join("README.md"), "# demo\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-m", "initial"]);
    }

    #[test]
    fn worktree_isolation_parallel_conflicts_and_overlap_guards() {
        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("repo");
            let data_dir = tmp.path().join("studio-data");
            init_git_repo(&proj_dir);
            fs::create_dir_all(&data_dir).unwrap();

            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir.clone()),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();

            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "Auto Mode Demo".to_string(),
                    root_path: proj_dir.clone(),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: false,
                })
                .unwrap();

            let cr = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Solo auto ticket",
                    "Start without any other active ticket",
                    vec![],
                    None,
                )
                .unwrap();
            let exec = engine
                .execute_change_request(&proj.id, &cr.id, None)
                .unwrap();
            assert_eq!(exec.execution_mode, StudioExecutionMode::GitWorktree);
            let wt_path = PathBuf::from(exec.worktree_path.as_ref().unwrap());
            let expected_wt = proj_dir.join(".meerai").join("worktrees").join(&cr.id);
            let canon_wt = fs::canonicalize(&wt_path).unwrap();
            let canon_expected = fs::canonicalize(&expected_wt).unwrap();
            let canon_data_dir = fs::canonicalize(&data_dir).unwrap();
            assert_eq!(canon_wt, canon_expected);
            assert!(!canon_wt.starts_with(&canon_data_dir));
            let exclude_contents =
                fs::read_to_string(proj_dir.join(".git").join("info").join("exclude")).unwrap();
            assert!(
                exclude_contents
                    .lines()
                    .any(|l| l.trim() == ".meerai/worktrees/"),
                "expected .meerai/worktrees/ in .git/info/exclude, got: {exclude_contents}"
            );
            let status_out = Command::new("git")
                .arg("-C")
                .arg(&proj_dir)
                .args(["status", "--porcelain", "--untracked-files=all"])
                .output()
                .unwrap();
            assert!(status_out.status.success());
            let status_text = String::from_utf8_lossy(&status_out.stdout);
            assert!(
                !status_text.lines().any(|l| l.contains(".meerai/worktrees")),
                "in-repo worktrees must not appear in git status: {status_text}"
            );

            fs::write(wt_path.join("feature.txt"), "from auto worktree\n").unwrap();
            let paused = engine
                .store_update_change_request(
                    &proj.id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Paused),
                        ..Default::default()
                    },
                )
                .unwrap()
                .unwrap();
            assert_eq!(paused.execution_mode, StudioExecutionMode::GitWorktree);
            assert_eq!(
                engine
                    .diff_change_request(&proj.id, &cr.id, false)
                    .unwrap()
                    .files_changed,
                1
            );

            let in_review = engine
                .store_update_change_request(
                    &proj.id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        ..Default::default()
                    },
                )
                .unwrap()
                .unwrap();
            assert_eq!(in_review.execution_mode, StudioExecutionMode::GitWorktree);
            assert_eq!(
                engine
                    .diff_change_request(&proj.id, &cr.id, false)
                    .unwrap()
                    .files_changed,
                1
            );

            let applied = engine.apply_change_request(&proj.id, &cr.id).unwrap();
            assert_eq!(applied.status, StudioChangeRequestStatus::Applied);
            assert_eq!(
                fs::read_to_string(proj_dir.join("feature.txt")).unwrap(),
                "from auto worktree\n"
            );
            assert!(applied.worktree_path.is_none());
            assert!(!wt_path.exists());
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("repo");
            let data_dir = tmp.path().join("studio-data");
            init_git_repo(&proj_dir);
            fs::create_dir_all(&data_dir).unwrap();

            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();

            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "WT Demo".to_string(),
                    root_path: proj_dir.clone(),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: false,
                })
                .unwrap();

            let cr1 = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Add feature A",
                    "Work in worktree A",
                    vec![],
                    Some(StudioExecutionMode::GitWorktree),
                )
                .unwrap();
            let cr2 = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Add feature B",
                    "Work in worktree B",
                    vec![],
                    Some(StudioExecutionMode::GitWorktree),
                )
                .unwrap();

            let exec1 = engine
                .execute_change_request(&proj.id, &cr1.id, None)
                .unwrap();
            let exec2 = engine
                .execute_change_request(&proj.id, &cr2.id, None)
                .unwrap();
            let wt1 = PathBuf::from(exec1.worktree_path.as_ref().unwrap());
            let wt2 = PathBuf::from(exec2.worktree_path.as_ref().unwrap());
            assert_ne!(wt1, wt2);
            assert!(wt1.exists());
            assert!(wt2.exists());

            fs::write(wt1.join("a.txt"), "from cr1\n").unwrap();
            fs::write(wt2.join("b.txt"), "from cr2\n").unwrap();
            assert!(!proj_dir.join("a.txt").exists());
            assert!(!proj_dir.join("b.txt").exists());

            let diff1 = engine.diff_change_request(&proj.id, &cr1.id, true).unwrap();
            assert_eq!(diff1.files_changed, 1);

            let applied1 = engine.apply_change_request(&proj.id, &cr1.id).unwrap();
            assert_eq!(applied1.status, StudioChangeRequestStatus::Applied);
            let head_cp_id = applied1.head_checkpoint_id.as_deref().unwrap();
            assert!(
                engine
                    .list_checkpoints(&proj.id, 10)
                    .unwrap()
                    .iter()
                    .any(|cp| cp.id == head_cp_id)
            );
            assert_eq!(
                fs::read_to_string(proj_dir.join("a.txt")).unwrap(),
                "from cr1\n"
            );

            fs::write(proj_dir.join("b.txt"), "conflicting edit\n").unwrap();
            let err = engine.apply_change_request(&proj.id, &cr2.id).unwrap_err();
            assert!(matches!(err, StudioError::Conflict(_)), "got {err:?}");
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("worktree-guard-repo");
            let data_dir = tmp.path().join("studio-data");
            init_git_repo(&proj_dir);
            fs::create_dir_all(&data_dir).unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                Store::open(":memory:").unwrap(),
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "Guard Repo".to_string(),
                    root_path: proj_dir.clone(),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: false,
                })
                .unwrap();

            let cr1 = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "QA walkthrough",
                    "Worktree QA",
                    vec![],
                    Some(StudioExecutionMode::GitWorktree),
                )
                .unwrap();
            engine
                .update_change_request(
                    &proj.id,
                    &cr1.id,
                    StudioChangeRequestPatch {
                        owned_paths: Some(vec!["src/hud/**".to_string()]),
                        ..Default::default()
                    },
                )
                .unwrap();
            let exec1 = engine
                .execute_change_request(&proj.id, &cr1.id, None)
                .unwrap();
            assert_eq!(exec1.execution_mode, StudioExecutionMode::GitWorktree);
            engine
                .update_change_request(
                    &proj.id,
                    &cr1.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        ..Default::default()
                    },
                )
                .unwrap();

            let cr2 = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "HUD rework",
                    "Direct HUD edit",
                    vec![],
                    Some(StudioExecutionMode::CheckpointDirect),
                )
                .unwrap();
            engine
                .update_change_request(
                    &proj.id,
                    &cr2.id,
                    StudioChangeRequestPatch {
                        owned_paths: Some(vec!["src/hud/layout.ts".to_string()]),
                        ..Default::default()
                    },
                )
                .unwrap();

            let rt = tokio::runtime::Runtime::new().unwrap();
            let scheduled = rt
                .block_on(engine.schedule_change_request(
                    &proj.id,
                    &cr2.id,
                    None,
                    StudioCrScheduleMode::Auto,
                    None,
                ))
                .unwrap();
            assert_eq!(scheduled.decision, StudioCrScheduleDecision::Queued);
            assert_eq!(
                scheduled.change_request.status,
                StudioChangeRequestStatus::Queued
            );

            let cr3 = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Direct non-overlapping",
                    "Requested checkpoint_direct",
                    vec![],
                    Some(StudioExecutionMode::CheckpointDirect),
                )
                .unwrap();
            let exec3 = engine
                .execute_change_request(&proj.id, &cr3.id, None)
                .unwrap();
            assert_eq!(exec3.execution_mode, StudioExecutionMode::GitWorktree);
            assert!(exec3.worktree_path.is_some());
        }
    }

    #[test]
    fn autonomous_review_loops_incomplete_nudges_and_pin_resolution() {
        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("no-work-repo");
            let data_dir = tmp.path().join("studio-data");
            init_git_repo(&proj_dir);
            fs::create_dir_all(&data_dir).unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                Store::open(":memory:").unwrap(),
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "No Work".to_string(),
                    root_path: proj_dir.clone(),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: false,
                })
                .unwrap();
            let cr = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Add hero module",
                    "Create src/hero.ts",
                    vec!["Exports Hero".to_string()],
                    Some(StudioExecutionMode::GitWorktree),
                )
                .unwrap();
            let exec = engine
                .execute_change_request(&proj.id, &cr.id, Some(StudioExecutionMode::GitWorktree))
                .unwrap();
            let impl_st = engine
                .list_cr_subtasks(&proj.id, &cr.id)
                .unwrap()
                .into_iter()
                .next()
                .unwrap();
            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr.id,
                &impl_st.id,
                StudioSubtaskStatus::Completed,
                Some("All done".to_string()),
                exec.worktree_path.as_deref(),
            );
            let (after_first, sts) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(after_first.status, StudioChangeRequestStatus::InProgress);
            assert!(!sts.iter().any(|s| s.kind == StudioSubtaskKind::Review));
            let nudge = sts
                .iter()
                .find(|s| crate::completion::is_completion_nudge(s))
                .expect("follow-up subtask");
            assert_eq!(nudge.status, StudioSubtaskStatus::Running);

            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr.id,
                &nudge.id,
                StudioSubtaskStatus::Completed,
                Some("Still nothing".to_string()),
                exec.worktree_path.as_deref(),
            );
            let (paused, _) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(paused.status, StudioChangeRequestStatus::Paused);
            assert_eq!(
                paused.attention_reason,
                Some(StudioAttentionReason::WorkIncomplete)
            );
        }

        {
            use crate::board_store::{StudioCrReviewOutcome, StudioReviewVerdict};
            use meerai_store::{StudioAutomationPolicy, StudioReviewAutomationMode};

            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("auto-review-repo");
            let data_dir = tmp.path().join("studio-data");
            init_git_repo(&proj_dir);
            fs::create_dir_all(&data_dir).unwrap();

            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();

            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "Auto Review Demo".to_string(),
                    root_path: proj_dir.clone(),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: false,
                })
                .unwrap();

            // Default policy is Autonomous, auto_commit=true, max_review_rounds=3, critic-qa.
            let default_policy = engine.get_project_automation_policy(&proj.id).unwrap();
            assert_eq!(default_policy.mode, StudioReviewAutomationMode::Autonomous);
            assert!(default_policy.auto_commit);
            assert_eq!(default_policy.max_review_rounds, 3);
            assert_eq!(default_policy.reviewer_role, "critic-qa");

            // Leave an unrelated dirty file in the workspace.
            fs::write(proj_dir.join("unrelated.txt"), "do not commit me\n").unwrap();

            let cr = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Add hero module",
                    "Create src/hero.ts",
                    vec!["Exports Hero".to_string()],
                    Some(StudioExecutionMode::GitWorktree),
                )
                .unwrap();
            let exec = engine
                .execute_change_request(&proj.id, &cr.id, Some(StudioExecutionMode::GitWorktree))
                .unwrap();
            let wt_path = PathBuf::from(exec.worktree_path.as_ref().unwrap());
            fs::create_dir_all(wt_path.join("src")).unwrap();
            fs::write(wt_path.join("src/hero.ts"), "export const hero = 1;\n").unwrap();

            let impl_st = engine
                .list_cr_subtasks(&proj.id, &cr.id)
                .unwrap()
                .into_iter()
                .next()
                .unwrap();
            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr.id,
                &impl_st.id,
                StudioSubtaskStatus::Completed,
                Some("Created src/hero.ts\nAC1: done - src/hero.ts".to_string()),
                exec.worktree_path.as_deref(),
            );

            let (cr_r1, sts_r1) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(cr_r1.status, StudioChangeRequestStatus::InReview);
            assert_eq!(cr_r1.review_round, 1);
            let review1 = sts_r1
                .iter()
                .find(|s| s.kind == StudioSubtaskKind::Review)
                .expect("review subtask round 1");

            // Rich needs-review exposes full CR metadata while in review.
            let nr = engine.list_needs_review(&proj.id).unwrap();
            assert_eq!(nr.change_requests.len(), 1);
            assert_eq!(nr.change_requests[0].issue_key, cr_r1.issue_key);
            assert_eq!(nr.change_requests[0].files_changed, 1);
            assert!(nr.change_requests[0].reviewer_running);

            // Reviewer requests changes -> spawns Fix subtask.
            let _ = engine.update_cr_subtask(
                &proj.id,
                &review1.id,
                StudioCrSubtaskPatch {
                    review_outcome: Some(Some(StudioCrReviewOutcome {
                        verdict: StudioReviewVerdict::ChangesRequested,
                        summary: "Missing type export".to_string(),
                        feedback: vec!["Export Hero type".to_string()],
                        target_role: None,
                        diff_hash: None,
                    })),
                    ..Default::default()
                },
            );
            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr.id,
                &review1.id,
                StudioSubtaskStatus::Completed,
                None,
                exec.worktree_path.as_deref(),
            );
            let (cr_fix1, sts_fix1) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(cr_fix1.status, StudioChangeRequestStatus::InProgress);
            let fix1 = sts_fix1
                .iter()
                .find(|s| s.kind == StudioSubtaskKind::Fix)
                .expect("fix subtask round 1");

            // Fix completes -> spawns Review round 2.
            fs::write(
                wt_path.join("src/hero.ts"),
                "export type Hero = { id: number };\nexport const hero: Hero = { id: 1 };\n",
            )
            .unwrap();
            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr.id,
                &fix1.id,
                StudioSubtaskStatus::Completed,
                Some("Added Hero type".to_string()),
                exec.worktree_path.as_deref(),
            );
            let (cr_r2, sts_r2) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(cr_r2.review_round, 2);
            let review2 = sts_r2
                .iter()
                .rev()
                .find(|s| s.kind == StudioSubtaskKind::Review)
                .expect("review subtask round 2");

            // Review round 2 approves -> auto-applies + scoped auto-commits only src/hero.ts + studio/plan.json.
            let _ = engine.update_cr_subtask(
                &proj.id,
                &review2.id,
                StudioCrSubtaskPatch {
                    review_outcome: Some(Some(StudioCrReviewOutcome {
                        verdict: StudioReviewVerdict::Approved,
                        summary: "Looks clean and complete".to_string(),
                        feedback: vec![],
                        target_role: None,
                        diff_hash: None,
                    })),
                    ..Default::default()
                },
            );
            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr.id,
                &review2.id,
                StudioSubtaskStatus::Completed,
                None,
                exec.worktree_path.as_deref(),
            );

            let (applied, _) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(applied.status, StudioChangeRequestStatus::Applied);
            assert_eq!(
                applied.last_review_verdict,
                Some(StudioReviewVerdict::Approved)
            );
            assert!(applied.commit_sha.is_some());
            assert!(proj_dir.join("src/hero.ts").is_file());

            let head_msg = std::process::Command::new("git")
                .arg("-C")
                .arg(&proj_dir)
                .args(["log", "-1", "--format=%s"])
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&head_msg.stdout).trim(),
                format!("feat(src): add hero module ({})", applied.issue_key)
            );
            // Verify unrelated.txt stayed uncommitted while src/hero.ts and studio/plan.json are clean.
            let changes = engine.list_project_git_changes(&proj.id).unwrap();
            assert!(changes.entries.iter().any(|e| e.path == "unrelated.txt"));
            assert!(!changes.entries.iter().any(|e| e.path == "src/hero.ts"));
            assert!(
                !changes
                    .entries
                    .iter()
                    .any(|e| e.path == meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH)
            );

            // Now verify max_review_rounds=1 escalates after a single rejection.
            engine
                .update_project_automation_policy(
                    &proj.id,
                    StudioAutomationPolicy {
                        mode: StudioReviewAutomationMode::Autonomous,
                        auto_commit: true,
                        max_review_rounds: 1,
                        reviewer_role: "critic-qa".to_string(),
                        verify_commands: Vec::new(),
                    },
                )
                .unwrap();
            let cr2 = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Second ticket",
                    "Check escalation",
                    vec![],
                    Some(StudioExecutionMode::CheckpointDirect),
                )
                .unwrap();
            engine
                .execute_change_request(&proj.id, &cr2.id, None)
                .unwrap();
            fs::write(proj_dir.join("second.txt"), "second\n").unwrap();
            let st2 = engine
                .list_cr_subtasks(&proj.id, &cr2.id)
                .unwrap()
                .into_iter()
                .next()
                .unwrap();
            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr2.id,
                &st2.id,
                StudioSubtaskStatus::Completed,
                Some("Done".to_string()),
                None,
            );
            let rev2 = engine
                .list_cr_subtasks(&proj.id, &cr2.id)
                .unwrap()
                .into_iter()
                .find(|s| s.kind == StudioSubtaskKind::Review)
                .unwrap();
            engine.advance_cr_dag_after_subtask(
            &proj.id,
            &cr2.id,
            &rev2.id,
            StudioSubtaskStatus::Completed,
            Some("{\"verdict\":\"request_changes\",\"summary\":\"Still broken\",\"feedback\":[\"Fix it\"]}".to_string()),
            None,
        );
            let escalated = engine
                .get_change_request_detail(&proj.id, &cr2.id)
                .unwrap()
                .0;
            assert_eq!(escalated.status, StudioChangeRequestStatus::InReview);
            assert_eq!(
                escalated.last_review_verdict,
                Some(StudioReviewVerdict::Escalated)
            );
            assert!(
                escalated
                    .last_review_summary
                    .as_deref()
                    .unwrap_or("")
                    .contains("Max automated review rounds reached (1/1)")
            );

            // Verify Manual mode skips auto-review.
            engine
                .update_project_automation_policy(
                    &proj.id,
                    meerai_store::StudioAutomationPolicy {
                        mode: meerai_store::StudioReviewAutomationMode::Manual,
                        auto_commit: false,
                        max_review_rounds: 3,
                        reviewer_role: "critic-qa".to_string(),
                        verify_commands: Vec::new(),
                    },
                )
                .unwrap();
            let cr3 = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Manual ticket",
                    "No auto review",
                    vec![],
                    Some(StudioExecutionMode::CheckpointDirect),
                )
                .unwrap();
            engine
                .execute_change_request(&proj.id, &cr3.id, None)
                .unwrap();
            fs::write(proj_dir.join("manual.txt"), "manual\n").unwrap();
            let st3 = engine
                .list_cr_subtasks(&proj.id, &cr3.id)
                .unwrap()
                .into_iter()
                .next()
                .unwrap();
            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr3.id,
                &st3.id,
                StudioSubtaskStatus::Completed,
                Some("Done".to_string()),
                None,
            );
            let (cr3_after, sts3_after) =
                engine.get_change_request_detail(&proj.id, &cr3.id).unwrap();
            assert_eq!(cr3_after.status, StudioChangeRequestStatus::InReview);
            assert_eq!(cr3_after.review_round, 0);
            assert!(
                !sts3_after
                    .iter()
                    .any(|s| s.kind == StudioSubtaskKind::Review)
            );
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("pin");
            let data_dir = tmp.path().join("data");
            fs::create_dir_all(&proj_dir).unwrap();
            fs::create_dir_all(&data_dir).unwrap();
            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "PinResolve".to_string(),
                    root_path: proj_dir,
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: true,
                })
                .unwrap();
            let review = engine
                .create_review(
                    &proj.id,
                    "asset-hud",
                    None,
                    "HUD overlaps minimap",
                    crate::board_store::StudioReviewSeverity::Major,
                    crate::board_store::StudioAnchorKind::Image2d,
                    "{}",
                )
                .unwrap();
            let cr = engine
                .create_change_request_from_review(&proj.id, &review.id, None)
                .unwrap();
            assert_eq!(cr.source_review_id.as_deref(), Some(review.id.as_str()));

            let applied = engine
                .apply_change_request_with_options(&proj.id, &cr.id, false, "operator")
                .unwrap();
            assert_eq!(applied.status, StudioChangeRequestStatus::Applied);

            let updated_review = engine.get_review(&proj.id, &review.id).unwrap().unwrap();
            assert_eq!(updated_review.status, StudioReviewStatus::Resolved);
            let comments = engine.list_review_comments(&proj.id, &review.id).unwrap();
            assert_eq!(comments.len(), 1);
            assert_eq!(comments[0].author_kind, StudioAuthorKind::Agent);
            assert!(comments[0].body.contains(&applied.issue_key));
        }
    }

    #[test]
    fn ticket_subtask_lifecycle_sequential_context_blockers_and_completed_at() {
        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("lifecycle-repo");
            let data_dir = tmp.path().join("studio-data");
            init_git_repo(&proj_dir);
            fs::create_dir_all(&data_dir).unwrap();
            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "Lifecycle".to_string(),
                    root_path: proj_dir.clone(),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: false,
                })
                .unwrap();
            let cr = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Test lifecycle",
                    "Exercise start, stop, resume, reset",
                    vec!["Done".to_string()],
                    Some(StudioExecutionMode::GitWorktree),
                )
                .unwrap();
            assert_eq!(
                engine
                    .resolve_change_request_id(&proj.id, &cr.issue_key)
                    .unwrap(),
                cr.id
            );
            let (_, st) = engine
                .add_cr_subtask(
                    &proj.id,
                    &cr.id,
                    "Implement feature",
                    Some("gameplay-coder"),
                    Some("Build it"),
                    Some(StudioSubtaskStatus::Pending),
                )
                .unwrap();

            let (started_cr, started_st) = engine
                .start_cr_subtask(&proj.id, &cr.id, &st.id, None)
                .unwrap();
            assert_eq!(started_cr.status, StudioChangeRequestStatus::InProgress);
            assert_eq!(started_st.status, StudioSubtaskStatus::Running);
            assert!(started_st.job_id.is_some());
            let first_job_id = started_st.job_id.clone().unwrap();
            let wt_path = PathBuf::from(started_cr.worktree_path.clone().unwrap());
            assert!(wt_path.is_dir());

            let (paused_cr, paused_st) = engine
                .stop_cr_subtask(&proj.id, &cr.id, &st.id, true)
                .unwrap();
            assert_eq!(paused_cr.status, StudioChangeRequestStatus::Paused);
            assert_eq!(paused_st.status, StudioSubtaskStatus::Paused);
            assert_eq!(paused_st.job_id.as_deref(), Some(first_job_id.as_str()));

            let err = engine
                .patch_cr_subtask(
                    &proj.id,
                    &cr.id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Running),
                        ..Default::default()
                    },
                )
                .unwrap_err();
            assert!(matches!(err, StudioError::Conflict(_)));

            let (resumed_cr, resumed_st) = engine
                .resume_cr_subtask(&proj.id, &cr.id, &st.id, Some("Keep going"), false)
                .unwrap();
            assert_eq!(resumed_cr.status, StudioChangeRequestStatus::InProgress);
            assert_eq!(resumed_st.status, StudioSubtaskStatus::Running);
            let resumed_job_id = resumed_st.job_id.clone().unwrap();

            let err = engine
                .patch_cr_subtask(
                    &proj.id,
                    &cr.id,
                    &st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Completed),
                        ..Default::default()
                    },
                )
                .unwrap_err();
            assert!(matches!(err, StudioError::Conflict(_)));

            let (_, stopped_st) = engine
                .stop_cr_subtask(&proj.id, &cr.id, &st.id, false)
                .unwrap();
            assert_eq!(stopped_st.status, StudioSubtaskStatus::Cancelled);
            assert_eq!(stopped_st.job_id.as_deref(), Some(resumed_job_id.as_str()));

            let (restarted_cr, restarted_st) = engine
                .resume_cr_subtask(&proj.id, &cr.id, &st.id, Some("Resume stopped"), false)
                .unwrap();
            assert_eq!(restarted_cr.status, StudioChangeRequestStatus::InProgress);
            assert_eq!(restarted_st.status, StudioSubtaskStatus::Running);

            let moved_cr = engine
                .update_change_request(
                    &proj.id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Planned),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(moved_cr.status, StudioChangeRequestStatus::Planned);
            assert_eq!(
                engine
                    .get_cr_subtask(&proj.id, &st.id)
                    .unwrap()
                    .unwrap()
                    .status,
                StudioSubtaskStatus::Paused
            );

            engine.append_cr_log_for_task(
                &proj.id,
                &cr.id,
                "info",
                "gameplay-coder",
                "subtask log line",
                restarted_st.job_id.clone(),
                Some(st.id.clone()),
            );
            let paused_job_id = engine
                .get_cr_subtask(&proj.id, &st.id)
                .unwrap()
                .unwrap()
                .job_id
                .unwrap();
            let paused_job = engine
                .store()
                .studio()
                .get_job(&paused_job_id)
                .unwrap()
                .unwrap();
            let paused_params: serde_json::Value =
                serde_json::from_str(&paused_job.params_json).unwrap();
            engine.finish_job_failed(
                &proj.id,
                &paused_job_id,
                "gameplay-coder",
                paused_params,
                "turn aborted (User)".to_string(),
            );
            assert_eq!(
                engine
                    .store()
                    .studio()
                    .get_job(&paused_job_id)
                    .unwrap()
                    .unwrap()
                    .status,
                meerai_store::StudioJobStatus::Cancelled
            );
            assert_eq!(
                engine
                    .get_cr_subtask(&proj.id, &st.id)
                    .unwrap()
                    .unwrap()
                    .status,
                StudioSubtaskStatus::Paused
            );

            let (reset_cr, reset_st) = engine.reset_cr_subtask(&proj.id, &cr.id, &st.id).unwrap();
            assert_eq!(reset_cr.status, StudioChangeRequestStatus::Planned);
            assert_eq!(reset_st.status, StudioSubtaskStatus::Pending);
            assert!(reset_st.job_id.is_none());
            assert!(reset_st.handoff_note.is_none());
            assert!(engine.list_cr_jobs(&proj.id, &cr.id).unwrap().is_empty());
            assert!(
                engine
                    .store()
                    .studio()
                    .list_cr_logs(&proj.id, &cr.id, 50, None)
                    .unwrap()
                    .entries
                    .iter()
                    .all(|e| e.subtask_id.as_deref() != Some(st.id.as_str()))
            );

            let (_, _) = engine
                .start_cr_subtask(&proj.id, &cr.id, &st.id, None)
                .unwrap();
            let _review = engine
                .create_review(
                    &proj.id,
                    &cr.id,
                    None,
                    "Review finding",
                    crate::board_store::StudioReviewSeverity::Major,
                    crate::board_store::StudioAnchorKind::DesignNode,
                    "{}",
                )
                .unwrap();
            let _ = engine
                .create_cr_subtask(
                    &proj.id,
                    NewStudioCrSubtask {
                        id: "rev-sub".to_string(),
                        change_request_id: cr.id.clone(),
                        project_id: proj.id.clone(),
                        role_id: "critic-qa".to_string(),
                        title: "AI Review".to_string(),
                        prompt_text: "Review".to_string(),
                        depends_on: Vec::new(),
                        status: StudioSubtaskStatus::Completed,
                        kind: StudioSubtaskKind::Review,
                        sort_order: None,
                        job_id: None,
                        thread_id: None,
                        output_paths: Vec::new(),
                        handoff_note: Some("notes".to_string()),
                    },
                )
                .unwrap();
            let reverted = engine
                .revert_change_request(&proj.id, &cr.id, true)
                .unwrap();
            assert_eq!(reverted.status, StudioChangeRequestStatus::Planned);
            assert!(reverted.worktree_path.is_none());
            assert!(reverted.base_checkpoint_id.is_none());
            assert_eq!(reverted.review_round, 0);
            assert!(!wt_path.exists());
            assert!(engine.list_cr_jobs(&proj.id, &cr.id).unwrap().is_empty());
            assert!(
                engine
                    .list_reviews(&proj.id, None)
                    .unwrap()
                    .into_iter()
                    .all(|r| r.asset_id != cr.id)
            );
            let remaining_sts = engine.list_cr_subtasks(&proj.id, &cr.id).unwrap();
            assert_eq!(remaining_sts.len(), 1);
            assert_eq!(remaining_sts[0].id, st.id);
            assert_eq!(remaining_sts[0].status, StudioSubtaskStatus::Pending);
            assert!(remaining_sts[0].job_id.is_none());
            assert!(remaining_sts[0].handoff_note.is_none());
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("seq-repo");
            let data_dir = tmp.path().join("studio-data");
            init_git_repo(&proj_dir);
            fs::create_dir_all(&data_dir).unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                Store::open(":memory:").unwrap(),
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "SeqDemo".to_string(),
                    root_path: proj_dir,
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: false,
                })
                .unwrap();
            let cr = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Sequential subtasks",
                    "Two independent subtasks share one worktree",
                    vec!["Both done".to_string()],
                    Some(StudioExecutionMode::GitWorktree),
                )
                .unwrap();
            let (_, st1) = engine
                .add_cr_subtask(
                    &proj.id,
                    &cr.id,
                    "First subtask",
                    Some("gameplay-coder"),
                    Some("Do part one"),
                    Some(StudioSubtaskStatus::Pending),
                )
                .unwrap();
            let (_, st2) = engine
                .add_cr_subtask(
                    &proj.id,
                    &cr.id,
                    "Second subtask",
                    Some("ui-designer"),
                    Some("Do part two"),
                    Some(StudioSubtaskStatus::Pending),
                )
                .unwrap();

            let exec = engine
                .execute_change_request(&proj.id, &cr.id, None)
                .unwrap();
            let sts = engine.list_cr_subtasks(&proj.id, &cr.id).unwrap();
            let s1 = sts.iter().find(|s| s.id == st1.id).unwrap();
            let s2 = sts.iter().find(|s| s.id == st2.id).unwrap();
            assert_eq!(s1.status, StudioSubtaskStatus::Running);
            assert_eq!(s2.status, StudioSubtaskStatus::Pending);

            let wt_path = PathBuf::from(exec.worktree_path.as_ref().unwrap());
            fs::write(wt_path.join("shared.txt"), "from first subtask\n").unwrap();

            engine.advance_cr_dag_after_subtask(
                &proj.id,
                &cr.id,
                &st1.id,
                StudioSubtaskStatus::Completed,
                Some("Updated shared.txt".to_string()),
                exec.worktree_path.as_deref(),
            );
            let sts_after = engine.list_cr_subtasks(&proj.id, &cr.id).unwrap();
            let s1_after = sts_after.iter().find(|s| s.id == st1.id).unwrap();
            let s2_after = sts_after.iter().find(|s| s.id == st2.id).unwrap();
            assert_eq!(s1_after.status, StudioSubtaskStatus::Completed);
            assert_eq!(s2_after.status, StudioSubtaskStatus::Running);
            let job2 = engine
                .store()
                .studio()
                .get_job(s2_after.job_id.as_deref().unwrap())
                .unwrap()
                .unwrap();
            assert!(
                job2.prompt_text
                    .contains(meerai_core::prompt::STUDIO_CR_WORKER_RULES)
            );
            assert!(job2.prompt_text.contains("<dataSource:prior-subtasks>"));
            assert!(job2.prompt_text.contains("First subtask"));
            assert!(job2.prompt_text.contains("Updated shared.txt"));
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("iso");
            let data_dir = tmp.path().join("data");
            fs::create_dir_all(&proj_dir).unwrap();
            fs::create_dir_all(&data_dir).unwrap();
            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "BlockerIso".to_string(),
                    root_path: proj_dir,
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: Some(vec![meerai_store::StudioModule::Game]),
                    target_runtime: Some("ts_webgpu".to_string()),
                    scaffold: true,
                })
                .unwrap();

            let blocked_cr = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Blocked feature",
                    "Needs external MCP",
                    vec![],
                    None,
                )
                .unwrap();
            let free_cr = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Independent feature",
                    "Can proceed immediately",
                    vec![],
                    None,
                )
                .unwrap();

            let (blocked_cr, blocker) = engine
                .add_requirement_blocker(
                    &proj.id,
                    &blocked_cr.id,
                    crate::board_store::StudioRequirementBlockerKind::Mcp,
                    "Missing figma MCP",
                    "Connect Figma to read design tokens",
                    Some("Enable figma in MCP Vault".to_string()),
                    "product-manager",
                )
                .unwrap();
            assert_eq!(blocked_cr.status, StudioChangeRequestStatus::Blocked);
            assert!(blocked_cr.has_open_requirement_blockers());

            assert!(matches!(
                engine.update_change_request(
                    &proj.id,
                    &blocked_cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Queued),
                        ..Default::default()
                    },
                ),
                Err(StudioError::Conflict(_))
            ));

            let rt = tokio::runtime::Runtime::new().unwrap();
            assert!(matches!(
                rt.block_on(engine.schedule_change_request(
                    &proj.id,
                    &blocked_cr.id,
                    None,
                    StudioCrScheduleMode::Auto,
                    None,
                )),
                Err(StudioError::Conflict(_))
            ));
            assert!(matches!(
                engine.execute_change_request(&proj.id, &blocked_cr.id, None),
                Err(StudioError::Conflict(_))
            ));

            let bulk = rt
                .block_on(engine.schedule_backlog_change_requests(
                    &proj.id,
                    StudioCrScheduleMode::Queue,
                    None,
                ))
                .unwrap();
            assert_eq!(bulk.queued.len(), 1);
            assert_eq!(bulk.queued[0].id, free_cr.id);
            assert!(bulk.started.is_empty());

            let unblocked = engine
                .resolve_requirement_blocker(
                    &proj.id,
                    &blocked_cr.id,
                    &blocker.id,
                    Some("Enabled figma MCP"),
                    "operator",
                )
                .unwrap();
            assert_eq!(unblocked.status, StudioChangeRequestStatus::Planned);
            assert!(!unblocked.has_open_requirement_blockers());

            let queued = engine
                .update_change_request(
                    &proj.id,
                    &blocked_cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Queued),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(queued.status, StudioChangeRequestStatus::Queued);
        }

        {
            let dir = tempfile::tempdir().unwrap();
            let data_dir = dir.path().join("data");
            let proj_dir = dir.path().join("proj");
            std::fs::create_dir_all(&data_dir).unwrap();
            std::fs::create_dir_all(&proj_dir).unwrap();
            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "CompletedAt".to_string(),
                    root_path: proj_dir,
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: Some(vec![meerai_store::StudioModule::Game]),
                    target_runtime: Some("ts_webgpu".to_string()),
                    scaffold: true,
                })
                .unwrap();

            let cr = engine
                .create_change_request(&proj.id, None, "Ship feature", "Brief", vec![], None)
                .unwrap();
            assert!(cr.completed_at_ms.is_none());

            let done = engine
                .store_update_change_request(
                    &proj.id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Applied),
                        ..Default::default()
                    },
                )
                .unwrap()
                .unwrap();
            let completed_at = done
                .completed_at_ms
                .expect("completed_at_ms set on Applied");

            let edited = engine
                .store_update_change_request(
                    &proj.id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        title: Some("Ship feature (edited)".to_string()),
                        ..Default::default()
                    },
                )
                .unwrap()
                .unwrap();
            assert_eq!(edited.completed_at_ms, Some(completed_at));

            let reopened = engine
                .store_update_change_request(
                    &proj.id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Planned),
                        ..Default::default()
                    },
                )
                .unwrap()
                .unwrap();
            assert!(reopened.completed_at_ms.is_none());
        }
    }

    #[test]
    fn review_continuation_escalation_prerequisites_and_interrupted_healing() {
        {
            use meerai_store::{StudioAutomationPolicy, StudioReviewAutomationMode};

            use crate::board_store::StudioCrReviewOutcome;

            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("repo");
            let data_dir = tmp.path().join("data");
            init_git_repo(&proj_dir);
            fs::create_dir_all(&data_dir).unwrap();

            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "Feedback Flow Demo".to_string(),
                    root_path: proj_dir.clone(),
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: Some(vec![meerai_store::StudioModule::Game]),
                    target_runtime: None,
                    scaffold: true,
                })
                .unwrap();
            engine
                .update_project_automation_policy(
                    &proj.id,
                    StudioAutomationPolicy {
                        mode: StudioReviewAutomationMode::Manual,
                        auto_commit: false,
                        max_review_rounds: 3,
                        reviewer_role: "critic-qa".to_string(),
                        verify_commands: Vec::new(),
                    },
                )
                .unwrap();

            let cr_a = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Ticket A",
                    "Initial brief A",
                    vec!["AC-1 holds".to_string()],
                    Some(StudioExecutionMode::CheckpointDirect),
                )
                .unwrap();
            let cr_b = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Ticket B",
                    "Initial brief B",
                    vec![],
                    Some(StudioExecutionMode::CheckpointDirect),
                )
                .unwrap();
            let stale_cp = engine
                .create_checkpoint(&proj.id, "Stale".to_string(), None, None, vec![])
                .unwrap();
            let stale_cp_id = stale_cp.id.clone();
            engine
                .store_update_change_request(
                    &proj.id,
                    &cr_b.id,
                    StudioChangeRequestPatch {
                        base_checkpoint_id: Some(Some(stale_cp_id.clone())),
                        ..Default::default()
                    },
                )
                .unwrap();
            engine
                .execute_change_request(
                    &proj.id,
                    &cr_a.id,
                    Some(StudioExecutionMode::CheckpointDirect),
                )
                .unwrap();
            fs::write(proj_dir.join("feature.ts"), "export const x = 1;\n").unwrap();
            let impl_a = engine
                .list_cr_subtasks(&proj.id, &cr_a.id)
                .unwrap()
                .into_iter()
                .next()
                .unwrap();
            engine
                .update_cr_subtask(
                    &proj.id,
                    &impl_a.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Completed),
                        handoff_note: Some(Some(
                            "Inspecting files...\n## Result\nbun test: 12 pass, 0 fail".to_string(),
                        )),
                        ..Default::default()
                    },
                )
                .unwrap();

            let (_, rev_a) = engine
                .trigger_cr_review(&proj.id, &cr_a.id, "operator")
                .unwrap();
            assert!(!rev_a.prompt_text.contains("studio/plan.json"));
            assert!(rev_a.prompt_text.contains("feature.ts"));
            assert!(rev_a.prompt_text.contains("bun test: 12 pass, 0 fail"));

            engine
                .update_cr_subtask(
                    &proj.id,
                    &rev_a.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Completed),
                        review_outcome: Some(Some(StudioCrReviewOutcome {
                            verdict: StudioReviewVerdict::ChangesRequested,
                            summary: "Missing guard".to_string(),
                            feedback: vec!["Add null check in feature.ts".to_string()],
                            target_role: Some("ui-designer".to_string()),
                            diff_hash: None,
                        })),
                        ..Default::default()
                    },
                )
                .unwrap();
            engine
                .store_update_change_request(
                    &proj.id,
                    &cr_a.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        last_review_verdict: Some(Some(StudioReviewVerdict::ChangesRequested)),
                        last_review_summary: Some(Some("Missing guard".to_string())),
                        ..Default::default()
                    },
                )
                .unwrap();
            let outcome = rt
                .block_on(engine.continue_change_request(
                    &proj.id,
                    &cr_a.id,
                    None,
                    StudioCrScheduleMode::Queue,
                ))
                .unwrap();
            let (_, sts_after_cont) = engine
                .get_change_request_detail(&proj.id, &outcome.change_request.id)
                .unwrap();
            let fix_st = sts_after_cont
                .iter()
                .find(|s| s.kind == StudioSubtaskKind::Fix)
                .expect("fix subtask created");
            assert_eq!(fix_st.role_id, "ui-designer");
            assert!(fix_st.prompt_text.contains("Add null check in feature.ts"));
            assert!(fix_st.prompt_text.contains("AC-1 holds"));

            let pending_b = engine
                .create_cr_subtask(
                    &proj.id,
                    NewStudioCrSubtask {
                        id: "sst_pending_b".to_string(),
                        change_request_id: cr_b.id.clone(),
                        project_id: proj.id.clone(),
                        role_id: "gameplay-coder".to_string(),
                        title: "Pending B".to_string(),
                        prompt_text: "Do B".to_string(),
                        depends_on: Vec::new(),
                        status: StudioSubtaskStatus::Pending,
                        kind: StudioSubtaskKind::Implementation,
                        sort_order: None,
                        job_id: None,
                        thread_id: None,
                        output_paths: Vec::new(),
                        handoff_note: None,
                    },
                )
                .unwrap();
            engine
                .create_cr_subtask(
                    &proj.id,
                    NewStudioCrSubtask {
                        id: "sst_rev_b".to_string(),
                        change_request_id: cr_b.id.clone(),
                        project_id: proj.id.clone(),
                        role_id: "critic-qa".to_string(),
                        title: "Review B".to_string(),
                        prompt_text: "Review B".to_string(),
                        depends_on: Vec::new(),
                        status: StudioSubtaskStatus::Completed,
                        kind: StudioSubtaskKind::Review,
                        sort_order: None,
                        job_id: None,
                        thread_id: None,
                        output_paths: Vec::new(),
                        handoff_note: Some("Fallback note: fix export in b.ts".to_string()),
                    },
                )
                .unwrap();
            engine
            .store_update_change_request(
                &proj.id,
                &cr_b.id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InReview),
                    last_review_verdict: Some(Some(StudioReviewVerdict::Escalated)),
                    last_review_summary: Some(Some(
                        "Automated reviewer did not return a structured verdict; operator review required."
                            .to_string(),
                    )),
                    ..Default::default()
                },
            )
            .unwrap();
            rt.block_on(engine.continue_change_request(
                &proj.id,
                &cr_b.id,
                None,
                StudioCrScheduleMode::Queue,
            ))
            .unwrap();
            let pending_b_after = engine
                .get_cr_subtask(&proj.id, &pending_b.id)
                .unwrap()
                .unwrap();
            assert!(
                pending_b_after
                    .handoff_note
                    .as_deref()
                    .is_some_and(|n| n.contains("Fallback note: fix export in b.ts"))
            );

            let cr_c = engine
                .create_change_request(
                    &proj.id,
                    None,
                    "Ticket C",
                    "Planned ticket C",
                    vec![],
                    Some(StudioExecutionMode::CheckpointDirect),
                )
                .unwrap();
            engine
                .store_update_change_request(
                    &proj.id,
                    &cr_c.id,
                    StudioChangeRequestPatch {
                        base_checkpoint_id: Some(Some(stale_cp_id.clone())),
                        ..Default::default()
                    },
                )
                .unwrap();

            engine
                .apply_change_request_with_options(&proj.id, &cr_a.id, false, "operator")
                .unwrap();
            let (cr_b_after_apply, _) = engine
                .get_change_request_detail(&proj.id, &cr_b.id)
                .unwrap();
            assert_ne!(
                cr_b_after_apply.base_checkpoint_id.as_deref(),
                Some(stale_cp_id.as_str())
            );
            let (cr_c_after_apply, _) = engine
                .get_change_request_detail(&proj.id, &cr_c.id)
                .unwrap();
            assert!(cr_c_after_apply.base_checkpoint_id.is_none());
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("qa-esc-proj");
            let data_dir = tmp.path().join("data");
            fs::create_dir_all(&proj_dir).unwrap();
            fs::create_dir_all(&data_dir).unwrap();
            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "QA Escalation".to_string(),
                    root_path: proj_dir,
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    scaffold: true,
                })
                .unwrap();
            let cr = engine
                .create_change_request_with_meta(
                    &proj.id,
                    None,
                    "Verify DEF-13 build",
                    "Run QA verification against dist/",
                    vec!["All 6 usability criteria verified".to_string()],
                    Some(StudioExecutionMode::CheckpointDirect),
                    None,
                    Some(StudioIssuePriority::High),
                    Some("critic-qa".to_string()),
                    None,
                    None,
                )
                .unwrap();
            let (_, qa_st) = engine
                .add_cr_subtask(
                    &proj.id,
                    &cr.id,
                    "Critic QA pass",
                    Some("critic-qa"),
                    Some("Probe dist/ and verify criteria"),
                    Some(StudioSubtaskStatus::Pending),
                )
                .unwrap();
            engine
            .update_cr_subtask(
                &proj.id,
                &qa_st.id,
                StudioCrSubtaskPatch {
                    status: Some(StudioSubtaskStatus::Failed),
                    job_id: Some(Some("stale_job_1".to_string())),
                    handoff_note: Some(Some(
                        "Escalated by critic-qa (to Director & operator): dist/ absent and dependencies not installed"
                            .to_string(),
                    )),
                    ..Default::default()
                },
            )
            .unwrap();
            let _ = engine
                .create_review(
                    &proj.id,
                    &cr.id,
                    None,
                    "Blocker: dist/ missing",
                    crate::board_store::StudioReviewSeverity::Blocker,
                    crate::board_store::StudioAnchorKind::DesignNode,
                    "{}",
                )
                .unwrap();
            engine
                .store_update_change_request(
                    &proj.id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::Paused),
                        attention_reason: Some(Some(StudioAttentionReason::NeedsOperator)),
                        last_review_verdict: Some(Some(StudioReviewVerdict::Escalated)),
                        last_review_summary: Some(Some(
                            "Escalated by critic-qa (to Director & operator): dist/ absent"
                                .to_string(),
                        )),
                        ..Default::default()
                    },
                )
                .unwrap();

            assert_eq!(
                engine.resolve_fix_role(
                    &proj.id,
                    &cr,
                    std::slice::from_ref(&qa_st),
                    None,
                    "critic-qa"
                ),
                "gameplay-coder"
            );
            assert_eq!(
                engine.resolve_fix_role(
                    &proj.id,
                    &cr,
                    std::slice::from_ref(&qa_st),
                    None,
                    "other-role"
                ),
                "gameplay-coder"
            );

            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(engine.continue_change_request(
                &proj.id,
                &cr.id,
                Some("Install deps and build dist/"),
                StudioCrScheduleMode::Queue,
            ))
            .unwrap();
            let (_, sts) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            let setup_st = sts
                .iter()
                .find(|s| s.kind == StudioSubtaskKind::Fix)
                .expect("writable setup subtask inserted");
            let qa_after = sts.iter().find(|s| s.id == qa_st.id).unwrap();
            assert_eq!(setup_st.role_id, "gameplay-coder");
            assert_eq!(
                setup_st.title,
                crate::workers::ESCALATED_BLOCKER_SETUP_TITLE
            );
            assert!(setup_st.sort_order < qa_after.sort_order);
            assert_eq!(qa_after.status, StudioSubtaskStatus::Pending);
            assert!(qa_after.depends_on.contains(&setup_st.id));
            assert!(qa_after.job_id.is_none());
            assert!(qa_after.handoff_note.is_none());

            engine
                .execute_change_request(&proj.id, &cr.id, None)
                .unwrap();
            let (_, sts_exec) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(
                sts_exec
                    .iter()
                    .find(|s| s.id == setup_st.id)
                    .unwrap()
                    .status,
                StudioSubtaskStatus::Running
            );
            assert_eq!(
                sts_exec.iter().find(|s| s.id == qa_st.id).unwrap().status,
                StudioSubtaskStatus::Pending
            );

            engine
                .revert_change_request(&proj.id, &cr.id, true)
                .unwrap();
            let (_, sts_reset) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert!(!sts_reset.iter().any(|s| s.kind == StudioSubtaskKind::Fix));
            let qa_reset = sts_reset.iter().find(|s| s.id == qa_st.id).unwrap();
            assert!(qa_reset.depends_on.is_empty());

            engine
                .update_cr_subtask(
                    &proj.id,
                    &qa_st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Running),
                        ..Default::default()
                    },
                )
                .unwrap();
            use meerai_core::Toolset;
            let ro_toolset = crate::toolset::StudioToolset::new(engine.clone(), &proj.id)
                .with_role_id("critic-qa")
                .with_read_only(true);
            let review_res = rt
                .block_on(
                    ro_toolset.invoke(
                        "studio-submit_cr_review",
                        &serde_json::json!({
                            "change_request_id": cr.id,
                            "verdict": "request_changes",
                            "summary": "Build dist/ and add inspect hook",
                            "feedback": ["Run bun install && bun run build"],
                            "target_role": "gameplay-coder"
                        })
                        .to_string(),
                    ),
                )
                .unwrap();
            assert!(matches!(review_res, meerai_core::ToolOutput::Text(_)));
            let (cr_after_review, sts_after_review) =
                engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            let qa_with_outcome = sts_after_review.iter().find(|s| s.id == qa_st.id).unwrap();
            assert_eq!(
                qa_with_outcome
                    .review_outcome
                    .as_ref()
                    .and_then(|o| o.target_role.as_deref()),
                Some("gameplay-coder")
            );
            let gate = engine.evaluate_completion_gate(
                &proj.id,
                &cr_after_review,
                &sts_after_review,
                Some(qa_with_outcome),
                Some("Delegated prep work to gameplay-coder"),
                None,
            );
            assert!(matches!(gate, crate::completion::CompletionGate::Held));
            let (_, sts_nudged) = engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            let nudge_st = sts_nudged
                .iter()
                .find(|s| crate::completion::is_completion_nudge(s))
                .expect("completion nudge created");
            assert_eq!(nudge_st.role_id, "gameplay-coder");
            assert!(
                nudge_st
                    .prompt_text
                    .contains("Run bun install && bun run build")
            );
            assert!(
                nudge_st
                    .prompt_text
                    .contains("<dataSource:review-feedback>")
            );
        }

        {
            let tmp = tempfile::tempdir().unwrap();
            let proj_dir = tmp.path().join("proj");
            let data_dir = tmp.path().join("data");
            fs::create_dir_all(&proj_dir).unwrap();
            fs::create_dir_all(&data_dir).unwrap();
            let store = Store::open(":memory:").unwrap();
            let engine = StudioEngine::new(
                StudioEngineConfig {
                    config_dir: None,
                    data_dir: Some(data_dir),
                },
                store,
                Arc::new(DummyOpener),
                SessionRegistry::new(),
                Arc::new(MemorySecretStore::new()),
            )
            .unwrap();
            let proj = engine
                .create_project(CreateStudioProjectInput {
                    name: "InterruptReview".to_string(),
                    root_path: proj_dir,
                    template_id: "game".to_string(),
                    studio_kind: None,
                    modules: Some(vec![meerai_store::StudioModule::Game]),
                    target_runtime: Some("ts_webgpu".to_string()),
                    scaffold: true,
                })
                .unwrap();

            let cr = engine
                .create_change_request(&proj.id, None, "Review stop", "Verify stop", vec![], None)
                .unwrap();
            let _impl_st = engine
                .create_cr_subtask(
                    &proj.id,
                    NewStudioCrSubtask {
                        id: "impl-1".to_string(),
                        change_request_id: cr.id.clone(),
                        project_id: proj.id.clone(),
                        role_id: "gameplay-coder".to_string(),
                        title: "Implement".to_string(),
                        prompt_text: "Implement feature".to_string(),
                        depends_on: Vec::new(),
                        status: StudioSubtaskStatus::Completed,
                        kind: StudioSubtaskKind::Implementation,
                        sort_order: Some(0),
                        job_id: None,
                        thread_id: None,
                        output_paths: Vec::new(),
                        handoff_note: Some("done".to_string()),
                    },
                )
                .unwrap();
            let review_st = engine
                .create_cr_subtask(
                    &proj.id,
                    NewStudioCrSubtask {
                        id: "rev-1".to_string(),
                        change_request_id: cr.id.clone(),
                        project_id: proj.id.clone(),
                        role_id: "critic-qa".to_string(),
                        title: "AI Review (Round 1/3)".to_string(),
                        prompt_text: "Review change".to_string(),
                        depends_on: Vec::new(),
                        status: StudioSubtaskStatus::Pending,
                        kind: StudioSubtaskKind::Review,
                        sort_order: Some(1),
                        job_id: None,
                        thread_id: None,
                        output_paths: Vec::new(),
                        handoff_note: None,
                    },
                )
                .unwrap();
            let job = engine
                .store()
                .studio()
                .create_job(meerai_store::NewStudioGenerationJob {
                    id: "job-rev-1".to_string(),
                    project_id: proj.id.clone(),
                    job_kind: meerai_store::StudioJobKind::Eval,
                    worker_role: "critic-qa".to_string(),
                    mcp_server: None,
                    mcp_tool: None,
                    status: meerai_store::StudioJobStatus::Running,
                    prompt_text: "Review change".to_string(),
                    params_json: serde_json::json!({
                        "changeRequestId": cr.id,
                        "subtaskId": review_st.id,
                        "sessionId": "sess-rev-1"
                    })
                    .to_string(),
                    seed: None,
                    source_asset_id: None,
                    output_asset_id: None,
                    cost_usd: None,
                })
                .unwrap();
            engine
                .update_cr_subtask(
                    &proj.id,
                    &review_st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Running),
                        job_id: Some(Some(job.id.clone())),
                        ..Default::default()
                    },
                )
                .unwrap();
            engine
                .store_update_change_request(
                    &proj.id,
                    &cr.id,
                    StudioChangeRequestPatch {
                        status: Some(StudioChangeRequestStatus::InReview),
                        review_round: Some(1),
                        ..Default::default()
                    },
                )
                .unwrap();

            let params: serde_json::Value = serde_json::from_str(&job.params_json).unwrap();
            engine.finish_job_interrupted(&proj.id, &job.id, "critic-qa", params, Some(0.12));

            let stopped_job = engine.store().studio().get_job(&job.id).unwrap().unwrap();
            assert_eq!(
                stopped_job.status,
                meerai_store::StudioJobStatus::Interrupted
            );
            assert!(stopped_job.error_message.is_none());
            let (stopped_cr, stopped_sts) =
                engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(stopped_cr.status, StudioChangeRequestStatus::InReview);
            assert_eq!(
                stopped_cr.attention_reason,
                Some(StudioAttentionReason::Interrupted)
            );
            assert!(stopped_cr.last_review_verdict.is_none());
            let stopped_rev = stopped_sts.iter().find(|s| s.id == review_st.id).unwrap();
            assert_eq!(stopped_rev.status, StudioSubtaskStatus::Paused);
            assert!(stopped_rev.handoff_note.is_none());
            assert_eq!(stopped_rev.job_id.as_deref(), Some(job.id.as_str()));

            let rt = tokio::runtime::Runtime::new().unwrap();
            let resumed = rt
                .block_on(engine.continue_change_request(
                    &proj.id,
                    &cr.id,
                    Some("Focus on physics constants"),
                    StudioCrScheduleMode::Auto,
                ))
                .unwrap();
            assert_eq!(
                resumed.change_request.status,
                StudioChangeRequestStatus::InReview
            );
            assert!(resumed.change_request.attention_reason.is_none());
            assert_eq!(resumed.reason, "Continued AI review from preserved session");
            let resumed_rev = engine
                .get_cr_subtask(&proj.id, &review_st.id)
                .unwrap()
                .unwrap();
            assert_eq!(resumed_rev.status, StudioSubtaskStatus::Running);
            let resumed_job = engine
                .store()
                .studio()
                .get_job(resumed_rev.job_id.as_deref().unwrap())
                .unwrap()
                .unwrap();
            assert!(
                resumed_job
                    .prompt_text
                    .contains("Focus on physics constants")
            );
            assert!(
                resumed_job
                    .params_json
                    .contains("\"resumeSessionId\":\"sess-rev-1\"")
            );
            rt.shutdown_background();

            let legacy_job = engine
                .store()
                .studio()
                .create_job(meerai_store::NewStudioGenerationJob {
                    id: "job-rev-legacy".to_string(),
                    project_id: proj.id.clone(),
                    job_kind: meerai_store::StudioJobKind::Eval,
                    worker_role: "critic-qa".to_string(),
                    mcp_server: None,
                    mcp_tool: None,
                    status: meerai_store::StudioJobStatus::Failed,
                    prompt_text: "Review change".to_string(),
                    params_json: serde_json::json!({
                        "changeRequestId": cr.id,
                        "subtaskId": review_st.id,
                        "sessionId": "sess-rev-legacy"
                    })
                    .to_string(),
                    seed: None,
                    source_asset_id: None,
                    output_asset_id: None,
                    cost_usd: None,
                })
                .unwrap();
            engine
                .store()
                .studio()
                .update_job(
                    &legacy_job.id,
                    meerai_store::StudioGenerationJobPatch {
                        error_message: Some(Some("turn aborted (User)".to_string())),
                        ..Default::default()
                    },
                )
                .unwrap();
            engine
                .update_cr_subtask(
                    &proj.id,
                    &review_st.id,
                    StudioCrSubtaskPatch {
                        status: Some(StudioSubtaskStatus::Failed),
                        job_id: Some(Some(legacy_job.id.clone())),
                        handoff_note: Some(Some("turn aborted (User)".to_string())),
                        review_outcome: Some(None),
                        ..Default::default()
                    },
                )
                .unwrap();
            engine
            .store_update_change_request(
                &proj.id,
                &cr.id,
                StudioChangeRequestPatch {
                    status: Some(StudioChangeRequestStatus::InReview),
                    attention_reason: Some(Some(StudioAttentionReason::ReviewFailed)),
                    last_review_verdict: Some(Some(StudioReviewVerdict::Escalated)),
                    last_review_summary: Some(Some(
                        "Automated review failed; operator review required: turn aborted (User)"
                            .to_string(),
                    )),
                    ..Default::default()
                },
            )
            .unwrap();

            let report = engine
                .reconcile_interrupted_change_requests(&proj.id)
                .unwrap();
            assert!(report.interrupted_reviews.contains(&cr.id));
            let healed_job = engine
                .store()
                .studio()
                .get_job(&legacy_job.id)
                .unwrap()
                .unwrap();
            assert_eq!(
                healed_job.status,
                meerai_store::StudioJobStatus::Interrupted
            );
            assert!(healed_job.error_message.is_none());
            let (healed_cr, healed_sts) =
                engine.get_change_request_detail(&proj.id, &cr.id).unwrap();
            assert_eq!(healed_cr.status, StudioChangeRequestStatus::InReview);
            assert_eq!(
                healed_cr.attention_reason,
                Some(StudioAttentionReason::Interrupted)
            );
            assert!(healed_cr.last_review_verdict.is_none());
            assert!(healed_cr.last_review_summary.is_none());
            let healed_rev = healed_sts.iter().find(|s| s.id == review_st.id).unwrap();
            assert_eq!(healed_rev.status, StudioSubtaskStatus::Paused);
            assert!(healed_rev.handoff_note.is_none());
        }
    }
}
