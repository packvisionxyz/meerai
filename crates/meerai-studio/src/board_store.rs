use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use meerai_core::env::now_millis;
use meerai_studio_core::kernel::{
    STUDIO_BOARD_RUNTIME_REL_PATH, STUDIO_PLAN_REL_PATH, STUDIO_REVIEWS_REL_PATH,
};
use serde::{Deserialize, Serialize};

pub use meerai_host::WorkspaceTicketCommit as StudioTicketCommit;

use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

const PORTABLE_SCHEMA_VERSION: u32 = 1;
const DEFAULT_FIRST_ISSUE_NUMBER: u32 = 1;
const BUILT_IN_COLUMN_IDS: &[&str] = &["backlog", "todo", "in_progress", "in_review", "done"];

fn default_schema_version() -> u32 {
    PORTABLE_SCHEMA_VERSION
}

fn default_next_issue_number() -> u32 {
    DEFAULT_FIRST_ISSUE_NUMBER
}

pub(crate) fn normalize_owned_paths(raw: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for item in raw {
        let mut norm = item.trim().replace('\\', "/");
        while let Some(stripped) = norm.strip_prefix("./") {
            norm = stripped.to_string();
        }
        let norm = norm.trim_matches('/').to_string();
        if !norm.is_empty() && !out.iter().any(|existing: &String| existing == &norm) {
            out.push(norm);
        }
    }
    out
}

fn resolve_and_validate_cr_depends_on(
    existing: &[StoredChangeRequest],
    cr_id: &str,
    raw_deps: &[String],
) -> Result<Vec<String>, StudioError> {
    let mut resolved = Vec::new();
    for raw in raw_deps {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let dep_id = if let Some(found) = existing
            .iter()
            .find(|c| c.id == trimmed || c.issue_key.eq_ignore_ascii_case(trimmed))
        {
            found.id.clone()
        } else {
            trimmed.to_string()
        };
        if dep_id == cr_id {
            return Err(StudioError::InvalidInput(format!(
                "change request '{cr_id}' cannot depend on itself"
            )));
        }
        if !resolved
            .iter()
            .any(|existing_id: &String| existing_id == &dep_id)
        {
            resolved.push(dep_id);
        }
    }

    let dep_map: BTreeMap<&str, Vec<&str>> = existing
        .iter()
        .map(|c| {
            (
                c.id.as_str(),
                c.depends_on.iter().map(String::as_str).collect::<Vec<_>>(),
            )
        })
        .collect();
    let mut stack: Vec<&str> = resolved.iter().map(String::as_str).collect();
    let mut visited = HashSet::new();
    while let Some(node) = stack.pop() {
        if node == cr_id {
            return Err(StudioError::InvalidInput(format!(
                "dependency cycle detected involving change request '{cr_id}'"
            )));
        }
        if !visited.insert(node) {
            continue;
        }
        if let Some(next_deps) = dep_map.get(node) {
            stack.extend(next_deps.iter().copied());
        }
    }
    Ok(resolved)
}

pub fn default_board_columns() -> Vec<StudioBoardColumn> {
    vec![
        StudioBoardColumn {
            id: "backlog".to_string(),
            label: "Backlog".to_string(),
            sort_order: 0,
        },
        StudioBoardColumn {
            id: "todo".to_string(),
            label: "To Do".to_string(),
            sort_order: 1,
        },
        StudioBoardColumn {
            id: "in_progress".to_string(),
            label: "In Progress".to_string(),
            sort_order: 2,
        },
        StudioBoardColumn {
            id: "in_review".to_string(),
            label: "In Review".to_string(),
            sort_order: 3,
        },
        StudioBoardColumn {
            id: "done".to_string(),
            label: "Done".to_string(),
            sort_order: 4,
        },
    ]
}

pub fn is_built_in_board_column(id: &str) -> bool {
    BUILT_IN_COLUMN_IDS.contains(&id)
}

fn slugify_column_id(label: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in label.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "column".to_string()
    } else {
        trimmed
    }
}

macro_rules! board_enum {
    ($name:ident { $($variant:ident => $text:literal $(| $alias:literal)*),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(raw: &str) -> Result<Self, StudioError> {
                match raw.trim().to_ascii_lowercase().as_str() {
                    $($text $(| $alias)* => Ok(Self::$variant),)+
                    other => Err(StudioError::InvalidInput(format!(
                        "invalid {}: {other}",
                        stringify!($name)
                    ))),
                }
            }
        }
    };
}

board_enum!(StudioInitiativeStatus {
    Planned => "planned",
    Active => "active",
    Completed => "completed",
    Archived => "archived",
});

board_enum!(StudioEpicStatus {
    Planned => "planned",
    Active => "active",
    Completed => "completed",
    Archived => "archived",
});

board_enum!(StudioChangeRequestStatus {
    Draft => "draft",
    Planned => "planned",
    Blocked => "blocked",
    Queued => "queued",
    Paused => "paused",
    InProgress => "in_progress",
    InReview => "in_review",
    ChangesRequested => "changes_requested",
    Applied => "applied",
    Cancelled => "cancelled",
});

impl StudioChangeRequestStatus {
    pub fn can_need_attention(self) -> bool {
        matches!(self, Self::Paused | Self::InReview)
    }
}

board_enum!(StudioAttentionReason {
    NeedsOperator => "needs_operator",
    WorkIncomplete => "work_incomplete",
    ReviewStalled => "review_stalled",
    ReviewExhausted => "review_exhausted",
    ReviewFailed => "review_failed",
    ApplyFailed => "apply_failed",
    SubtaskFailed => "subtask_failed",
    ProviderUnavailable => "provider_unavailable",
    BudgetExceeded => "budget_exceeded",
    Interrupted => "interrupted",
});

board_enum!(StudioRequirementBlockerKind {
    Information => "information",
    Mcp => "mcp",
    Tool => "tool",
    Asset => "asset",
    Connection => "connection",
    MediaProvider => "media_provider",
    Decision => "decision",
    Other => "other",
});

board_enum!(StudioRequirementBlockerStatus {
    Open => "open",
    Resolved => "resolved",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioRequirementBlocker {
    pub id: String,
    pub kind: StudioRequirementBlockerKind,
    pub status: StudioRequirementBlockerStatus,
    pub title: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at_ms: Option<i64>,
}

board_enum!(StudioIssuePriority {
    Low => "low",
    Medium => "medium",
    High => "high",
    Urgent => "urgent",
});

board_enum!(StudioTicketOrigin {
    Operator => "operator",
    ProductManager => "product_manager",
    Director => "director",
    Review => "review",
    Agent => "agent",
});

const MAX_TICKET_HISTORY_ENTRIES: usize = 100;

fn default_ticket_origin() -> StudioTicketOrigin {
    StudioTicketOrigin::Operator
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioTicketHistoryEntry {
    pub timestamp_ms: i64,
    pub actor: String,
    pub kind: String,
    pub summary: String,
}

fn push_history(
    history: &mut Vec<StudioTicketHistoryEntry>,
    timestamp_ms: i64,
    actor: &str,
    kind: &str,
    summary: impl Into<String>,
) {
    history.push(StudioTicketHistoryEntry {
        timestamp_ms,
        actor: actor.to_string(),
        kind: kind.to_string(),
        summary: summary.into(),
    });
    if history.len() > MAX_TICKET_HISTORY_ENTRIES {
        let drop_count = history.len() - MAX_TICKET_HISTORY_ENTRIES;
        history.drain(0..drop_count);
    }
}

board_enum!(StudioExecutionMode {
    Auto => "auto",
    CheckpointDirect => "checkpoint_direct",
    GitWorktree => "git_worktree",
});

impl StudioExecutionMode {
    pub fn is_auto(self) -> bool {
        matches!(self, Self::Auto)
    }
}

board_enum!(StudioSubtaskStatus {
    Pending => "pending",
    Running => "running",
    Paused => "paused",
    WaitingApproval => "waiting_approval",
    WaitingQuestion => "waiting_question",
    Completed => "completed",
    Failed => "failed",
    Cancelled => "cancelled",
});

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioSubtaskKind {
    #[default]
    Implementation,
    Review,
    Fix,
}

impl StudioSubtaskKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Implementation => "implementation",
            Self::Review => "review",
            Self::Fix => "fix",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, StudioError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "implementation" => Ok(Self::Implementation),
            "review" => Ok(Self::Review),
            "fix" => Ok(Self::Fix),
            other => Err(StudioError::InvalidInput(format!(
                "invalid StudioSubtaskKind: {other}"
            ))),
        }
    }
}

board_enum!(StudioReviewVerdict {
    Approved => "approved",
    ChangesRequested => "changes_requested",
    Escalated => "escalated",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCrReviewOutcome {
    pub verdict: StudioReviewVerdict,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feedback: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_hash: Option<String>,
}

board_enum!(StudioReviewStatus {
    Open => "open",
    ChangesRequested => "changes_requested",
    Approved => "approved",
    Resolved => "resolved",
});

board_enum!(StudioReviewSeverity {
    Note => "note",
    Minor => "minor",
    Major => "major",
    Blocker => "blocker",
});

board_enum!(StudioAnchorKind {
    Image2d => "image_2d",
    SpriteFrame => "sprite_frame",
    SpinePose => "spine_pose",
    ScreenNode => "screen_node",
    Camera3d => "camera_3d",
    MapCoord => "map_coord",
    PhysicsBody => "physics_body",
    VideoFrame => "video_frame",
    AudioRegion => "audio_region",
    DesignNode => "design_node",
    EvalCase => "eval_case",
});

board_enum!(StudioAuthorKind {
    Operator => "operator",
    Agent => "agent",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioInitiative {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub non_goals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<String>,
    pub status: StudioInitiativeStatus,
    pub sort_order: i64,
    pub target_date: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioInitiative {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub goals: Vec<String>,
    pub non_goals: Vec<String>,
    pub constraints: Vec<String>,
    pub status: StudioInitiativeStatus,
    pub sort_order: i64,
    pub target_date: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioInitiativePatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub goals: Option<Vec<String>>,
    pub non_goals: Option<Vec<String>>,
    pub constraints: Option<Vec<String>>,
    pub status: Option<StudioInitiativeStatus>,
    pub sort_order: Option<i64>,
    pub target_date: Option<Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioEpic {
    pub id: String,
    pub project_id: String,
    pub initiative_id: Option<String>,
    pub title: String,
    pub brief: String,
    pub status: StudioEpicStatus,
    pub priority: StudioIssuePriority,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance_goals: Vec<String>,
    pub sort_order: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioEpic {
    pub id: String,
    pub project_id: String,
    pub initiative_id: Option<String>,
    pub title: String,
    pub brief: String,
    pub status: StudioEpicStatus,
    pub priority: StudioIssuePriority,
    pub acceptance_goals: Vec<String>,
    pub sort_order: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioEpicPatch {
    pub initiative_id: Option<Option<String>>,
    pub title: Option<String>,
    pub brief: Option<String>,
    pub status: Option<StudioEpicStatus>,
    pub priority: Option<StudioIssuePriority>,
    pub acceptance_goals: Option<Vec<String>>,
    pub sort_order: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioBoardColumn {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub sort_order: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioChangeRequest {
    pub id: String,
    pub project_id: String,
    pub issue_key: String,
    pub initiative_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epic_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_review_id: Option<String>,
    pub title: String,
    pub brief: String,
    pub acceptance_criteria: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owned_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirement_blockers: Vec<StudioRequirementBlocker>,
    pub status: StudioChangeRequestStatus,
    pub attention_reason: Option<StudioAttentionReason>,
    pub priority: StudioIssuePriority,
    pub assignee: Option<String>,
    pub column_id: Option<String>,
    pub origin: StudioTicketOrigin,
    pub history: Vec<StudioTicketHistoryEntry>,
    pub execution_mode: StudioExecutionMode,
    pub worktree_path: Option<String>,
    pub base_checkpoint_id: Option<String>,
    pub head_checkpoint_id: Option<String>,
    pub thread_id: Option<String>,
    pub commit_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<StudioTicketCommit>,
    pub review_round: u32,
    pub last_review_verdict: Option<StudioReviewVerdict>,
    pub last_review_summary: Option<String>,
    pub sort_order: i64,
    pub total_cost_usd: f64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at_ms: Option<i64>,
}

fn is_done_status(status: StudioChangeRequestStatus) -> bool {
    matches!(
        status,
        StudioChangeRequestStatus::Applied | StudioChangeRequestStatus::Cancelled
    )
}

impl StudioChangeRequest {
    pub fn effective_repo_alias(&self) -> &str {
        self.repo_alias.as_deref().unwrap_or("primary")
    }

    pub fn open_requirement_blockers(&self) -> Vec<&StudioRequirementBlocker> {
        self.requirement_blockers
            .iter()
            .filter(|b| b.status == StudioRequirementBlockerStatus::Open)
            .collect()
    }

    pub fn has_open_requirement_blockers(&self) -> bool {
        self.requirement_blockers
            .iter()
            .any(|b| b.status == StudioRequirementBlockerStatus::Open)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioChangeRequest {
    pub id: String,
    pub project_id: String,
    pub initiative_id: Option<String>,
    pub epic_id: Option<String>,
    pub repo_alias: Option<String>,
    pub source_review_id: Option<String>,
    pub title: String,
    pub brief: String,
    pub acceptance_criteria: Vec<String>,
    pub depends_on: Vec<String>,
    pub owned_paths: Vec<String>,
    pub requirement_blockers: Vec<StudioRequirementBlocker>,
    pub status: StudioChangeRequestStatus,
    pub priority: StudioIssuePriority,
    pub assignee: Option<String>,
    pub column_id: Option<String>,
    pub origin: StudioTicketOrigin,
    pub execution_mode: StudioExecutionMode,
    pub worktree_path: Option<String>,
    pub base_checkpoint_id: Option<String>,
    pub head_checkpoint_id: Option<String>,
    pub thread_id: Option<String>,
    pub sort_order: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudioChangeRequestPatch {
    pub initiative_id: Option<Option<String>>,
    pub epic_id: Option<Option<String>>,
    pub repo_alias: Option<Option<String>>,
    pub title: Option<String>,
    pub brief: Option<String>,
    pub acceptance_criteria: Option<Vec<String>>,
    pub depends_on: Option<Vec<String>>,
    pub owned_paths: Option<Vec<String>>,
    pub requirement_blockers: Option<Vec<StudioRequirementBlocker>>,
    pub status: Option<StudioChangeRequestStatus>,
    pub attention_reason: Option<Option<StudioAttentionReason>>,
    pub priority: Option<StudioIssuePriority>,
    pub assignee: Option<Option<String>>,
    pub column_id: Option<Option<String>>,
    pub execution_mode: Option<StudioExecutionMode>,
    pub worktree_path: Option<Option<String>>,
    pub base_checkpoint_id: Option<Option<String>>,
    pub head_checkpoint_id: Option<Option<String>>,
    pub thread_id: Option<Option<String>>,
    pub review_round: Option<u32>,
    pub last_review_verdict: Option<Option<StudioReviewVerdict>>,
    pub last_review_summary: Option<Option<String>>,
    pub sort_order: Option<i64>,
    pub total_cost_usd: Option<f64>,
    pub actor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudioCrSubtask {
    pub id: String,
    pub change_request_id: String,
    pub project_id: String,
    pub role_id: String,
    pub title: String,
    pub prompt_text: String,
    pub depends_on: Vec<String>,
    pub status: StudioSubtaskStatus,
    pub kind: StudioSubtaskKind,
    pub review_outcome: Option<StudioCrReviewOutcome>,
    pub sort_order: i64,
    pub job_id: Option<String>,
    pub thread_id: Option<String>,
    pub output_paths: Vec<String>,
    pub handoff_note: Option<String>,
    pub cost_usd: f64,
    pub created_at_ms: i64,
    pub completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioCrSubtask {
    pub id: String,
    pub change_request_id: String,
    pub project_id: String,
    pub role_id: String,
    pub title: String,
    pub prompt_text: String,
    pub depends_on: Vec<String>,
    pub status: StudioSubtaskStatus,
    pub kind: StudioSubtaskKind,
    pub sort_order: Option<i64>,
    pub job_id: Option<String>,
    pub thread_id: Option<String>,
    pub output_paths: Vec<String>,
    pub handoff_note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudioCrSubtaskPatch {
    pub role_id: Option<String>,
    pub title: Option<String>,
    pub prompt_text: Option<String>,
    pub depends_on: Option<Vec<String>>,
    pub status: Option<StudioSubtaskStatus>,
    pub kind: Option<StudioSubtaskKind>,
    pub review_outcome: Option<Option<StudioCrReviewOutcome>>,
    pub sort_order: Option<i64>,
    pub job_id: Option<Option<String>>,
    pub thread_id: Option<Option<String>>,
    pub output_paths: Option<Vec<String>>,
    pub handoff_note: Option<Option<String>>,
    pub cost_usd: Option<f64>,
    pub completed_at_ms: Option<Option<i64>>,
    pub actor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioReview {
    pub id: String,
    pub project_id: String,
    pub asset_id: String,
    pub snapshot_id: Option<String>,
    pub title: String,
    pub status: StudioReviewStatus,
    pub severity: StudioReviewSeverity,
    pub anchor_kind: StudioAnchorKind,
    pub anchor_json: String,
    pub session_id: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioReview {
    pub id: String,
    pub project_id: String,
    pub asset_id: String,
    pub snapshot_id: Option<String>,
    pub title: String,
    pub severity: StudioReviewSeverity,
    pub anchor_kind: StudioAnchorKind,
    pub anchor_json: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioReviewComment {
    pub id: String,
    pub review_id: String,
    pub author_kind: StudioAuthorKind,
    pub body: String,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStudioReviewComment {
    pub id: String,
    pub review_id: String,
    pub author_kind: StudioAuthorKind,
    pub body: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanFile {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default = "default_next_issue_number")]
    next_issue_number: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    repo_issue_numbers: BTreeMap<String, u32>,
    #[serde(default)]
    columns: Vec<StudioBoardColumn>,
    #[serde(default)]
    initiatives: Vec<StoredInitiative>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    epics: Vec<StoredEpic>,
    #[serde(default)]
    change_requests: Vec<StoredChangeRequest>,
}

impl Default for PlanFile {
    fn default() -> Self {
        Self {
            schema_version: PORTABLE_SCHEMA_VERSION,
            next_issue_number: DEFAULT_FIRST_ISSUE_NUMBER,
            repo_issue_numbers: BTreeMap::new(),
            columns: Vec::new(),
            initiatives: Vec::new(),
            epics: Vec::new(),
            change_requests: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredInitiative {
    id: String,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    goals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    non_goals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    constraints: Vec<String>,
    #[serde(default = "default_initiative_status")]
    status: StudioInitiativeStatus,
    #[serde(default)]
    sort_order: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target_date: Option<String>,
    #[serde(default)]
    created_at_ms: i64,
    #[serde(default)]
    updated_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredEpic {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initiative_id: Option<String>,
    title: String,
    #[serde(default)]
    brief: String,
    #[serde(default = "default_epic_status")]
    status: StudioEpicStatus,
    #[serde(default = "default_issue_priority")]
    priority: StudioIssuePriority,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    acceptance_goals: Vec<String>,
    #[serde(default)]
    sort_order: i64,
    #[serde(default)]
    created_at_ms: i64,
    #[serde(default)]
    updated_at_ms: i64,
}

fn default_epic_status() -> StudioEpicStatus {
    StudioEpicStatus::Planned
}

fn default_initiative_status() -> StudioInitiativeStatus {
    StudioInitiativeStatus::Planned
}

fn default_cr_status() -> StudioChangeRequestStatus {
    StudioChangeRequestStatus::Planned
}

fn default_exec_mode() -> StudioExecutionMode {
    StudioExecutionMode::Auto
}

fn default_issue_priority() -> StudioIssuePriority {
    StudioIssuePriority::Medium
}

fn default_subtask_status() -> StudioSubtaskStatus {
    StudioSubtaskStatus::Pending
}

fn default_subtask_kind() -> StudioSubtaskKind {
    StudioSubtaskKind::Implementation
}

fn default_review_status() -> StudioReviewStatus {
    StudioReviewStatus::Open
}

fn default_review_severity() -> StudioReviewSeverity {
    StudioReviewSeverity::Minor
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredChangeRequest {
    id: String,
    #[serde(default)]
    issue_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initiative_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    epic_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repo_alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_review_id: Option<String>,
    title: String,
    #[serde(default)]
    brief: String,
    #[serde(default)]
    acceptance_criteria: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    depends_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    owned_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    requirement_blockers: Vec<StudioRequirementBlocker>,
    #[serde(default = "default_cr_status")]
    status: StudioChangeRequestStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attention_reason: Option<StudioAttentionReason>,
    #[serde(default = "default_issue_priority")]
    priority: StudioIssuePriority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    assignee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    column_id: Option<String>,
    #[serde(default = "default_ticket_origin")]
    origin: StudioTicketOrigin,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    history: Vec<StudioTicketHistoryEntry>,
    #[serde(default = "default_exec_mode")]
    execution_mode: StudioExecutionMode,
    #[serde(default)]
    review_round: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_review_verdict: Option<StudioReviewVerdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_review_summary: Option<String>,
    #[serde(default)]
    sort_order: i64,
    #[serde(default)]
    total_cost_usd: f64,
    #[serde(default)]
    subtasks: Vec<StoredSubtask>,
    #[serde(default)]
    created_at_ms: i64,
    #[serde(default)]
    updated_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredSubtask {
    id: String,
    role_id: String,
    title: String,
    #[serde(default)]
    prompt_text: String,
    #[serde(default)]
    depends_on: Vec<String>,
    #[serde(default = "default_subtask_status")]
    status: StudioSubtaskStatus,
    #[serde(default = "default_subtask_kind")]
    kind: StudioSubtaskKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    review_outcome: Option<StudioCrReviewOutcome>,
    #[serde(default)]
    sort_order: i64,
    #[serde(default)]
    output_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handoff_note: Option<String>,
    #[serde(default)]
    cost_usd: f64,
    #[serde(default)]
    created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BoardRuntimeFile {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    change_requests: BTreeMap<String, CrRuntimeEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    subtasks: BTreeMap<String, SubtaskRuntimeEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CrRuntimeEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worktree_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_checkpoint_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    head_checkpoint_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    live_status: Option<StudioChangeRequestStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    live_execution_mode: Option<StudioExecutionMode>,
}

impl CrRuntimeEntry {
    fn is_empty(&self) -> bool {
        self.worktree_path.is_none()
            && self.base_checkpoint_id.is_none()
            && self.head_checkpoint_id.is_none()
            && self.thread_id.is_none()
            && self.live_status.is_none()
            && self.live_execution_mode.is_none()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubtaskRuntimeEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    live_status: Option<StudioSubtaskStatus>,
}

impl SubtaskRuntimeEntry {
    fn is_empty(&self) -> bool {
        self.job_id.is_none() && self.thread_id.is_none() && self.live_status.is_none()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReviewsFile {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default)]
    reviews: Vec<StoredReview>,
}

impl Default for ReviewsFile {
    fn default() -> Self {
        Self {
            schema_version: PORTABLE_SCHEMA_VERSION,
            reviews: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredReview {
    id: String,
    asset_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    snapshot_id: Option<String>,
    title: String,
    #[serde(default = "default_review_status")]
    status: StudioReviewStatus,
    #[serde(default = "default_review_severity")]
    severity: StudioReviewSeverity,
    anchor_kind: StudioAnchorKind,
    #[serde(default)]
    anchor_json: String,
    #[serde(default)]
    comments: Vec<StoredReviewComment>,
    #[serde(default)]
    created_at_ms: i64,
    #[serde(default)]
    updated_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredReviewComment {
    id: String,
    author_kind: StudioAuthorKind,
    body: String,
    #[serde(default)]
    created_at_ms: i64,
}

fn plan_path(root: &Path) -> PathBuf {
    root.join(STUDIO_PLAN_REL_PATH)
}

fn runtime_path(root: &Path) -> PathBuf {
    root.join(STUDIO_BOARD_RUNTIME_REL_PATH)
}

fn reviews_path(root: &Path) -> PathBuf {
    root.join(STUDIO_REVIEWS_REL_PATH)
}

fn load_plan_file(root: &Path) -> Result<PlanFile, StudioError> {
    let path = plan_path(root);
    if !path.is_file() {
        return Ok(PlanFile::default());
    }
    let raw = fs::read_to_string(&path)?;
    if raw.trim().is_empty() {
        return Ok(PlanFile::default());
    }
    serde_json::from_str(&raw).map_err(|err| {
        StudioError::InvalidInput(format!("invalid {}: {err}", STUDIO_PLAN_REL_PATH))
    })
}

fn save_plan_file(root: &Path, plan: &mut PlanFile) -> Result<(), StudioError> {
    plan.schema_version = PORTABLE_SCHEMA_VERSION;
    plan.initiatives.sort_by(|a, b| {
        (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
    });
    plan.epics.sort_by(|a, b| {
        (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
    });
    plan.columns
        .sort_by(|a, b| (a.sort_order, &a.id).cmp(&(b.sort_order, &b.id)));
    plan.change_requests.sort_by(|a, b| {
        (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
    });
    for cr in &mut plan.change_requests {
        cr.subtasks.sort_by(|a, b| {
            (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
        });
    }
    let mut json =
        serde_json::to_string_pretty(plan).map_err(|err| StudioError::Internal(err.to_string()))?;
    json.push('\n');
    write_file_atomic(&plan_path(root), json.as_bytes())
}

fn load_runtime_file(root: &Path) -> BoardRuntimeFile {
    let path = runtime_path(root);
    if !path.is_file() {
        return BoardRuntimeFile::default();
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_runtime_file(
    root: &Path,
    plan: &PlanFile,
    runtime: &mut BoardRuntimeFile,
) -> Result<(), StudioError> {
    let valid_crs: HashSet<&str> = plan.change_requests.iter().map(|c| c.id.as_str()).collect();
    let valid_sts: HashSet<&str> = plan
        .change_requests
        .iter()
        .flat_map(|c| c.subtasks.iter().map(|s| s.id.as_str()))
        .collect();
    runtime
        .change_requests
        .retain(|id, entry| valid_crs.contains(id.as_str()) && !entry.is_empty());
    runtime
        .subtasks
        .retain(|id, entry| valid_sts.contains(id.as_str()) && !entry.is_empty());
    let path = runtime_path(root);
    if runtime.change_requests.is_empty() && runtime.subtasks.is_empty() {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        return Ok(());
    }
    let mut json = serde_json::to_string_pretty(runtime)
        .map_err(|err| StudioError::Internal(err.to_string()))?;
    json.push('\n');
    write_file_atomic(&path, json.as_bytes())
}

fn load_reviews_file(root: &Path) -> Result<ReviewsFile, StudioError> {
    let path = reviews_path(root);
    if !path.is_file() {
        return Ok(ReviewsFile::default());
    }
    let raw = fs::read_to_string(&path)?;
    if raw.trim().is_empty() {
        return Ok(ReviewsFile::default());
    }
    serde_json::from_str(&raw).map_err(|err| {
        StudioError::InvalidInput(format!("invalid {}: {err}", STUDIO_REVIEWS_REL_PATH))
    })
}

fn save_reviews_file(root: &Path, reviews: &mut ReviewsFile) -> Result<(), StudioError> {
    reviews.schema_version = PORTABLE_SCHEMA_VERSION;
    reviews
        .reviews
        .sort_by(|a, b| (b.updated_at_ms, &a.id).cmp(&(a.updated_at_ms, &b.id)));
    for rev in &mut reviews.reviews {
        rev.comments
            .sort_by(|a, b| (a.created_at_ms, &a.id).cmp(&(b.created_at_ms, &b.id)));
    }
    let mut json = serde_json::to_string_pretty(reviews)
        .map_err(|err| StudioError::Internal(err.to_string()))?;
    json.push('\n');
    write_file_atomic(&reviews_path(root), json.as_bytes())
}

fn hydrate_initiative(project_id: &str, m: StoredInitiative) -> StudioInitiative {
    StudioInitiative {
        id: m.id,
        project_id: project_id.to_string(),
        title: m.title,
        description: m.description,
        goals: m.goals,
        non_goals: m.non_goals,
        constraints: m.constraints,
        status: m.status,
        sort_order: m.sort_order,
        target_date: m.target_date,
        created_at_ms: m.created_at_ms,
        updated_at_ms: m.updated_at_ms,
    }
}

fn hydrate_epic(project_id: &str, e: StoredEpic) -> StudioEpic {
    StudioEpic {
        id: e.id,
        project_id: project_id.to_string(),
        initiative_id: e.initiative_id,
        title: e.title,
        brief: e.brief,
        status: e.status,
        priority: e.priority,
        acceptance_goals: e.acceptance_goals,
        sort_order: e.sort_order,
        created_at_ms: e.created_at_ms,
        updated_at_ms: e.updated_at_ms,
    }
}

fn hydrate_cr(
    project_id: &str,
    fallback_issue_key: String,
    cr: StoredChangeRequest,
    runtime: &BoardRuntimeFile,
    commit_lookup: Option<&meerai_host::WorkspaceCommitLookup>,
) -> StudioChangeRequest {
    let rt = runtime.change_requests.get(&cr.id);
    let issue_key = if cr.issue_key.trim().is_empty() {
        fallback_issue_key
    } else {
        cr.issue_key
    };
    let commits = commit_lookup
        .map(|lookup| lookup.commits_for(&issue_key))
        .unwrap_or_default();
    let commit_sha = commits.first().map(|c| c.sha.clone());
    let effective_status = rt.and_then(|r| r.live_status).unwrap_or(cr.status);
    let completed_at_ms = cr.completed_at_ms.or_else(|| {
        is_done_status(effective_status).then(|| {
            cr.history
                .iter()
                .rev()
                .find(|h| {
                    h.kind == "applied"
                        || (h.kind == "status"
                            && (h.summary.ends_with("-> applied")
                                || h.summary.ends_with("-> cancelled")))
                })
                .map(|h| h.timestamp_ms)
                .unwrap_or(cr.updated_at_ms)
        })
    });
    StudioChangeRequest {
        id: cr.id,
        project_id: project_id.to_string(),
        issue_key,
        initiative_id: cr.initiative_id,
        epic_id: cr.epic_id,
        repo_alias: cr.repo_alias,
        source_review_id: cr.source_review_id,
        title: cr.title,
        brief: cr.brief,
        acceptance_criteria: cr.acceptance_criteria,
        depends_on: cr.depends_on,
        owned_paths: cr.owned_paths,
        requirement_blockers: cr.requirement_blockers,
        status: effective_status,
        attention_reason: cr.attention_reason,
        priority: cr.priority,
        assignee: cr.assignee,
        column_id: cr.column_id,
        origin: cr.origin,
        history: cr.history,
        execution_mode: rt
            .and_then(|r| r.live_execution_mode)
            .or_else(|| {
                (cr.execution_mode == StudioExecutionMode::Auto
                    && rt.and_then(|r| r.worktree_path.as_deref()).is_some())
                .then_some(StudioExecutionMode::GitWorktree)
            })
            .unwrap_or(cr.execution_mode),
        worktree_path: rt.and_then(|r| r.worktree_path.clone()),
        base_checkpoint_id: rt.and_then(|r| r.base_checkpoint_id.clone()),
        head_checkpoint_id: rt.and_then(|r| r.head_checkpoint_id.clone()),
        thread_id: rt.and_then(|r| r.thread_id.clone()),
        commit_sha,
        commits,
        review_round: cr.review_round,
        last_review_verdict: cr.last_review_verdict,
        last_review_summary: cr.last_review_summary,
        sort_order: cr.sort_order,
        total_cost_usd: cr.total_cost_usd,
        created_at_ms: cr.created_at_ms,
        updated_at_ms: cr.updated_at_ms,
        completed_at_ms,
    }
}

fn fallback_issue_keys(plan: &PlanFile, prefix: &str) -> BTreeMap<String, String> {
    let mut ordered: Vec<&StoredChangeRequest> = plan.change_requests.iter().collect();
    ordered.sort_by(|a, b| (a.created_at_ms, &a.id).cmp(&(b.created_at_ms, &b.id)));
    let mut out = BTreeMap::new();
    for (idx, cr) in ordered.into_iter().enumerate() {
        out.insert(
            cr.id.clone(),
            format!("{prefix}-{}", DEFAULT_FIRST_ISSUE_NUMBER + idx as u32),
        );
    }
    out
}

fn hydrate_subtask(
    project_id: &str,
    cr_id: &str,
    st: StoredSubtask,
    runtime: &BoardRuntimeFile,
) -> StudioCrSubtask {
    let rt = runtime.subtasks.get(&st.id);
    StudioCrSubtask {
        id: st.id,
        change_request_id: cr_id.to_string(),
        project_id: project_id.to_string(),
        role_id: st.role_id,
        title: st.title,
        prompt_text: st.prompt_text,
        depends_on: st.depends_on,
        status: rt.and_then(|r| r.live_status).unwrap_or(st.status),
        kind: st.kind,
        review_outcome: st.review_outcome,
        sort_order: st.sort_order,
        job_id: rt.and_then(|r| r.job_id.clone()),
        thread_id: rt.and_then(|r| r.thread_id.clone()),
        output_paths: st.output_paths,
        handoff_note: st.handoff_note,
        cost_usd: st.cost_usd,
        created_at_ms: st.created_at_ms,
        completed_at_ms: st.completed_at_ms,
    }
}

fn hydrate_review(project_id: &str, r: StoredReview) -> StudioReview {
    StudioReview {
        id: r.id,
        project_id: project_id.to_string(),
        asset_id: r.asset_id,
        snapshot_id: r.snapshot_id,
        title: r.title,
        status: r.status,
        severity: r.severity,
        anchor_kind: r.anchor_kind,
        anchor_json: r.anchor_json,
        session_id: None,
        created_at_ms: r.created_at_ms,
        updated_at_ms: r.updated_at_ms,
    }
}

fn hydrate_comment(review_id: &str, c: StoredReviewComment) -> StudioReviewComment {
    StudioReviewComment {
        id: c.id,
        review_id: review_id.to_string(),
        author_kind: c.author_kind,
        body: c.body,
        created_at_ms: c.created_at_ms,
    }
}

pub(crate) fn normalize_optional_repo_alias(
    raw: Option<&str>,
) -> Result<Option<String>, StudioError> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if trimmed.eq_ignore_ascii_case("primary") {
        return Ok(None);
    }
    let valid = meerai_studio_core::kernel::validate_repo_alias(trimmed)
        .map_err(|err| StudioError::InvalidInput(err.to_string()))?;
    Ok(Some(valid))
}

fn max_existing_issue_number_for_prefix(plan: &PlanFile, prefix: &str) -> u32 {
    let tag = format!("{prefix}-");
    let mut max_num = 0u32;
    for cr in &plan.change_requests {
        if let Some(rest) = cr.issue_key.strip_prefix(&tag)
            && let Ok(num) = rest.parse::<u32>()
            && num > max_num
        {
            max_num = num;
        }
    }
    max_num
}

impl StudioEngine {
    fn project_root_for_board(&self, project_id: &str) -> Result<PathBuf, StudioError> {
        let project = self.get_project(project_id)?;
        Ok(PathBuf::from(project.root_path))
    }

    fn project_root_and_prefix(&self, project_id: &str) -> Result<(PathBuf, String), StudioError> {
        let project = self.get_project(project_id)?;
        let prefix = self
            .read_manifest(project_id)
            .ok()
            .map(|doc| doc.manifest.issue_key_prefix)
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| meerai_studio_core::kernel::default_issue_key_prefix(&project.name));
        Ok((PathBuf::from(project.root_path), prefix))
    }

    fn build_repo_commit_lookups(
        &self,
        project_id: &str,
        primary_root: &Path,
    ) -> BTreeMap<String, meerai_host::WorkspaceCommitLookup> {
        let mut lookups = BTreeMap::new();
        if primary_root.join(".git").exists() {
            lookups.insert(
                "primary".to_string(),
                meerai_host::scan_workspace_ticket_commits(primary_root, 500),
            );
        }
        if let Ok(repos) = self.list_project_repos(project_id) {
            for repo in repos {
                if !repo.bound
                    || !repo.exists_on_disk
                    || repo.access_mode == meerai_store::StudioRepoAccessMode::None
                {
                    continue;
                }
                let Some(root_str) = repo.root_path.as_deref() else {
                    continue;
                };
                let repo_root = Path::new(root_str);
                if repo_root.join(".git").exists() {
                    lookups.insert(
                        repo.alias,
                        meerai_host::scan_workspace_ticket_commits(repo_root, 500),
                    );
                }
            }
        }
        lookups
    }

    pub(crate) fn store_list_board_columns(
        &self,
        project_id: &str,
    ) -> Result<Vec<StudioBoardColumn>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let plan = load_plan_file(&root)?;
            let mut cols = if plan.columns.is_empty() {
                default_board_columns()
            } else {
                plan.columns
            };
            cols.sort_by(|a, b| (a.sort_order, &a.id).cmp(&(b.sort_order, &b.id)));
            Ok(cols)
        })
    }

    pub(crate) fn store_create_board_column(
        &self,
        project_id: &str,
        label: &str,
    ) -> Result<StudioBoardColumn, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            if plan.columns.is_empty() {
                plan.columns = default_board_columns();
            }
            let base_id = slugify_column_id(label);
            let mut candidate = base_id.clone();
            let mut n = 2usize;
            while plan.columns.iter().any(|c| c.id == candidate) {
                candidate = format!("{base_id}_{n}");
                n += 1;
            }
            let sort_order = plan
                .columns
                .iter()
                .map(|c| c.sort_order)
                .max()
                .unwrap_or(-1)
                + 1;
            let col = StudioBoardColumn {
                id: candidate,
                label: label.trim().to_string(),
                sort_order,
            };
            plan.columns.push(col.clone());
            save_plan_file(&root, &mut plan)?;
            Ok(col)
        })
    }

    pub(crate) fn store_rename_board_column(
        &self,
        project_id: &str,
        column_id: &str,
        label: &str,
    ) -> Result<Option<StudioBoardColumn>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            if plan.columns.is_empty() {
                plan.columns = default_board_columns();
            }
            let Some(col) = plan.columns.iter_mut().find(|c| c.id == column_id) else {
                return Ok(None);
            };
            col.label = label.trim().to_string();
            let out = col.clone();
            save_plan_file(&root, &mut plan)?;
            Ok(Some(out))
        })
    }

    pub(crate) fn store_delete_board_column(
        &self,
        project_id: &str,
        column_id: &str,
    ) -> Result<bool, StudioError> {
        if is_built_in_board_column(column_id) {
            return Err(StudioError::InvalidInput(format!(
                "built-in column '{column_id}' cannot be deleted"
            )));
        }
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            if plan.columns.is_empty() {
                return Ok(false);
            }
            let before = plan.columns.len();
            plan.columns.retain(|c| c.id != column_id);
            if plan.columns.len() == before {
                return Ok(false);
            }
            for cr in &mut plan.change_requests {
                if cr.column_id.as_deref() == Some(column_id) {
                    cr.column_id = None;
                    cr.updated_at_ms = now;
                }
            }
            save_plan_file(&root, &mut plan)?;
            Ok(true)
        })
    }

    pub(crate) fn store_list_initiatives(
        &self,
        project_id: &str,
    ) -> Result<Vec<StudioInitiative>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            plan.initiatives.sort_by(|a, b| {
                (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
            });
            Ok(plan
                .initiatives
                .into_iter()
                .map(|m| hydrate_initiative(project_id, m))
                .collect())
        })
    }

    pub(crate) fn store_create_initiative(
        &self,
        input: NewStudioInitiative,
    ) -> Result<StudioInitiative, StudioError> {
        let root = self.project_root_for_board(&input.project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let stored = StoredInitiative {
                id: input.id,
                title: input.title,
                description: input.description,
                goals: input.goals,
                non_goals: input.non_goals,
                constraints: input.constraints,
                status: input.status,
                sort_order: input.sort_order,
                target_date: input.target_date,
                created_at_ms: now,
                updated_at_ms: now,
            };
            let out = hydrate_initiative(&input.project_id, stored.clone());
            plan.initiatives.push(stored);
            save_plan_file(&root, &mut plan)?;
            Ok(out)
        })
    }

    pub(crate) fn store_get_initiative(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<Option<StudioInitiative>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let plan = load_plan_file(&root)?;
            Ok(plan
                .initiatives
                .into_iter()
                .find(|m| m.id == id)
                .map(|m| hydrate_initiative(project_id, m)))
        })
    }

    pub(crate) fn store_update_initiative(
        &self,
        project_id: &str,
        id: &str,
        patch: StudioInitiativePatch,
    ) -> Result<Option<StudioInitiative>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let Some(m) = plan.initiatives.iter_mut().find(|m| m.id == id) else {
                return Ok(None);
            };
            if let Some(title) = patch.title {
                m.title = title;
            }
            if let Some(description) = patch.description {
                m.description = description;
            }
            if let Some(goals) = patch.goals {
                m.goals = goals;
            }
            if let Some(non_goals) = patch.non_goals {
                m.non_goals = non_goals;
            }
            if let Some(constraints) = patch.constraints {
                m.constraints = constraints;
            }
            if let Some(status) = patch.status {
                m.status = status;
            }
            if let Some(sort_order) = patch.sort_order {
                m.sort_order = sort_order;
            }
            if let Some(target_date) = patch.target_date {
                m.target_date = target_date;
            }
            m.updated_at_ms = now;
            let out = hydrate_initiative(project_id, m.clone());
            save_plan_file(&root, &mut plan)?;
            Ok(Some(out))
        })
    }

    pub(crate) fn store_delete_initiative(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<bool, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let before = plan.initiatives.len();
            plan.initiatives.retain(|m| m.id != id);
            if plan.initiatives.len() == before {
                return Ok(false);
            }
            for epic in &mut plan.epics {
                if epic.initiative_id.as_deref() == Some(id) {
                    epic.initiative_id = None;
                }
            }
            for cr in &mut plan.change_requests {
                if cr.initiative_id.as_deref() == Some(id) {
                    cr.initiative_id = None;
                }
            }
            save_plan_file(&root, &mut plan)?;
            Ok(true)
        })
    }

    pub(crate) fn store_list_epics(
        &self,
        project_id: &str,
        initiative_id: Option<&str>,
    ) -> Result<Vec<StudioEpic>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let filter = initiative_id.map(str::trim).filter(|s| !s.is_empty());
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            plan.epics.sort_by(|a, b| {
                (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
            });
            Ok(plan
                .epics
                .into_iter()
                .filter(|e| filter.is_none_or(|mid| e.initiative_id.as_deref() == Some(mid)))
                .map(|e| hydrate_epic(project_id, e))
                .collect())
        })
    }

    pub(crate) fn store_get_epic(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<Option<StudioEpic>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let plan = load_plan_file(&root)?;
            Ok(plan
                .epics
                .into_iter()
                .find(|e| e.id == id)
                .map(|e| hydrate_epic(project_id, e)))
        })
    }

    pub(crate) fn store_create_epic(
        &self,
        input: NewStudioEpic,
    ) -> Result<StudioEpic, StudioError> {
        let root = self.project_root_for_board(&input.project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            if let Some(ref mid) = input.initiative_id
                && !plan.initiatives.iter().any(|m| m.id == *mid)
            {
                return Err(StudioError::NotFound(format!("initiative '{mid}'")));
            }
            let stored = StoredEpic {
                id: input.id,
                initiative_id: input.initiative_id,
                title: input.title,
                brief: input.brief,
                status: input.status,
                priority: input.priority,
                acceptance_goals: input.acceptance_goals,
                sort_order: input.sort_order,
                created_at_ms: now,
                updated_at_ms: now,
            };
            let out = hydrate_epic(&input.project_id, stored.clone());
            plan.epics.push(stored);
            save_plan_file(&root, &mut plan)?;
            Ok(out)
        })
    }

    pub(crate) fn store_update_epic(
        &self,
        project_id: &str,
        id: &str,
        patch: StudioEpicPatch,
    ) -> Result<Option<StudioEpic>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            if let Some(Some(ref mid)) = patch.initiative_id
                && !plan.initiatives.iter().any(|m| m.id == *mid)
            {
                return Err(StudioError::NotFound(format!("initiative '{mid}'")));
            }
            let Some(e) = plan.epics.iter_mut().find(|e| e.id == id) else {
                return Ok(None);
            };
            if let Some(initiative_id) = patch.initiative_id {
                e.initiative_id = initiative_id;
            }
            if let Some(title) = patch.title {
                e.title = title;
            }
            if let Some(brief) = patch.brief {
                e.brief = brief;
            }
            if let Some(status) = patch.status {
                e.status = status;
            }
            if let Some(priority) = patch.priority {
                e.priority = priority;
            }
            if let Some(acceptance_goals) = patch.acceptance_goals {
                e.acceptance_goals = acceptance_goals;
            }
            if let Some(sort_order) = patch.sort_order {
                e.sort_order = sort_order;
            }
            e.updated_at_ms = now;
            let out = hydrate_epic(project_id, e.clone());
            save_plan_file(&root, &mut plan)?;
            Ok(Some(out))
        })
    }

    pub(crate) fn store_delete_epic(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<bool, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let before = plan.epics.len();
            plan.epics.retain(|e| e.id != id);
            if plan.epics.len() == before {
                return Ok(false);
            }
            for cr in &mut plan.change_requests {
                if cr.epic_id.as_deref() == Some(id) {
                    cr.epic_id = None;
                }
            }
            save_plan_file(&root, &mut plan)?;
            Ok(true)
        })
    }

    pub(crate) fn store_list_change_requests(
        &self,
        project_id: &str,
        status_filter: Option<StudioChangeRequestStatus>,
    ) -> Result<Vec<StudioChangeRequest>, StudioError> {
        let (root, prefix) = self.project_root_and_prefix(project_id)?;
        let lookups = self.build_repo_commit_lookups(project_id, &root);
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let runtime = load_runtime_file(&root);
            let fallbacks = fallback_issue_keys(&plan, &prefix);
            plan.change_requests.sort_by(|a, b| {
                (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
            });
            Ok(plan
                .change_requests
                .into_iter()
                .filter(|cr| {
                    let effective_status = runtime
                        .change_requests
                        .get(&cr.id)
                        .and_then(|r| r.live_status)
                        .unwrap_or(cr.status);
                    status_filter.is_none_or(|st| effective_status == st)
                })
                .map(|cr| {
                    let fb = fallbacks
                        .get(&cr.id)
                        .cloned()
                        .unwrap_or_else(|| format!("{prefix}-{DEFAULT_FIRST_ISSUE_NUMBER}"));
                    let lookup = lookups.get(cr.repo_alias.as_deref().unwrap_or("primary"));
                    hydrate_cr(project_id, fb, cr, &runtime, lookup)
                })
                .collect())
        })
    }

    pub(crate) fn store_create_change_request(
        &self,
        input: NewStudioChangeRequest,
    ) -> Result<StudioChangeRequest, StudioError> {
        let (root, primary_prefix) = self.project_root_and_prefix(&input.project_id)?;
        let repo_alias = normalize_optional_repo_alias(input.repo_alias.as_deref())?;
        let repo_prefix = if let Some(alias) = repo_alias.as_deref() {
            let repos = self.list_project_repos(&input.project_id)?;
            let Some(repo) = repos.iter().find(|r| r.alias == alias) else {
                return Err(StudioError::InvalidInput(format!(
                    "repository '{alias}' is not declared or bound in this project"
                )));
            };
            repo.issue_key_prefix
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| meerai_studio_core::kernel::default_issue_key_prefix(alias))
        } else {
            primary_prefix
        };
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let mut runtime = load_runtime_file(&root);
            let sort_order = input.sort_order.unwrap_or_else(|| {
                plan.change_requests
                    .iter()
                    .map(|c| c.sort_order)
                    .max()
                    .unwrap_or(-1)
                    + 1
            });
            let num = max_existing_issue_number_for_prefix(&plan, &repo_prefix)
                .saturating_add(1)
                .max(DEFAULT_FIRST_ISSUE_NUMBER);
            let issue_key = format!("{repo_prefix}-{num}");
            if let Some(ref alias) = repo_alias {
                plan.repo_issue_numbers.insert(alias.clone(), num + 1);
            } else {
                plan.next_issue_number = num + 1;
            }
            let mut history = Vec::new();
            push_history(
                &mut history,
                now,
                input.origin.as_str(),
                "created",
                "Created ticket",
            );
            let normalized_owned = normalize_owned_paths(&input.owned_paths);
            let normalized_deps = resolve_and_validate_cr_depends_on(
                &plan.change_requests,
                &input.id,
                &input.depends_on,
            )?;
            let has_open_blockers = input
                .requirement_blockers
                .iter()
                .any(|b| b.status == StudioRequirementBlockerStatus::Open);
            let stored_status = if input.status == StudioChangeRequestStatus::InProgress {
                if has_open_blockers {
                    StudioChangeRequestStatus::Blocked
                } else {
                    StudioChangeRequestStatus::Planned
                }
            } else if has_open_blockers
                && matches!(
                    input.status,
                    StudioChangeRequestStatus::Planned
                        | StudioChangeRequestStatus::Draft
                        | StudioChangeRequestStatus::Queued
                )
            {
                StudioChangeRequestStatus::Blocked
            } else {
                input.status
            };
            let rt_entry = CrRuntimeEntry {
                worktree_path: input.worktree_path,
                base_checkpoint_id: input.base_checkpoint_id,
                head_checkpoint_id: input.head_checkpoint_id,
                thread_id: input.thread_id,
                live_status: (input.status == StudioChangeRequestStatus::InProgress
                    && !has_open_blockers)
                    .then_some(StudioChangeRequestStatus::InProgress),
                live_execution_mode: None,
            };
            let resolved_initiative_id = if let Some(ref eid) = input.epic_id {
                let Some(epic) = plan.epics.iter().find(|e| e.id == *eid) else {
                    return Err(StudioError::NotFound(format!("epic '{eid}'")));
                };
                input.initiative_id.or_else(|| epic.initiative_id.clone())
            } else {
                input.initiative_id
            };
            let stored = StoredChangeRequest {
                id: input.id.clone(),
                issue_key: issue_key.clone(),
                initiative_id: resolved_initiative_id,
                epic_id: input.epic_id,
                repo_alias,
                source_review_id: input.source_review_id,
                title: input.title,
                brief: input.brief,
                acceptance_criteria: input.acceptance_criteria,
                depends_on: normalized_deps,
                owned_paths: normalized_owned,
                requirement_blockers: input.requirement_blockers,
                status: stored_status,
                attention_reason: None,
                priority: input.priority,
                assignee: input.assignee,
                column_id: input.column_id,
                origin: input.origin,
                history,
                execution_mode: input.execution_mode,
                review_round: 0,
                last_review_verdict: None,
                last_review_summary: None,
                sort_order,
                total_cost_usd: 0.0,
                subtasks: Vec::new(),
                created_at_ms: now,
                updated_at_ms: now,
                completed_at_ms: is_done_status(stored_status).then_some(now),
            };
            if !rt_entry.is_empty() {
                runtime.change_requests.insert(input.id.clone(), rt_entry);
            }
            let out = hydrate_cr(&input.project_id, issue_key, stored.clone(), &runtime, None);
            plan.change_requests.push(stored);
            save_plan_file(&root, &mut plan)?;
            save_runtime_file(&root, &plan, &mut runtime)?;
            Ok(out)
        })
    }

    pub(crate) fn store_get_change_request(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<Option<StudioChangeRequest>, StudioError> {
        let (root, prefix) = self.project_root_and_prefix(project_id)?;
        let lookups = self.build_repo_commit_lookups(project_id, &root);
        self.with_board_lock(|| {
            let plan = load_plan_file(&root)?;
            let runtime = load_runtime_file(&root);
            let fallbacks = fallback_issue_keys(&plan, &prefix);
            Ok(plan
                .change_requests
                .into_iter()
                .find(|c| c.id == id)
                .map(|c| {
                    let fb = fallbacks
                        .get(&c.id)
                        .cloned()
                        .unwrap_or_else(|| format!("{prefix}-{DEFAULT_FIRST_ISSUE_NUMBER}"));
                    let lookup = lookups.get(c.repo_alias.as_deref().unwrap_or("primary"));
                    hydrate_cr(project_id, fb, c, &runtime, lookup)
                }))
        })
    }

    pub(crate) fn store_reorder_change_requests(
        &self,
        project_id: &str,
        ordered_ids: &[String],
    ) -> Result<(), StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            for (idx, cr_id) in ordered_ids.iter().enumerate() {
                if let Some(cr) = plan.change_requests.iter_mut().find(|c| c.id == *cr_id) {
                    cr.sort_order = idx as i64;
                    cr.updated_at_ms = now;
                }
            }
            save_plan_file(&root, &mut plan)
        })
    }

    pub(crate) fn store_update_change_request(
        &self,
        project_id: &str,
        id: &str,
        patch: StudioChangeRequestPatch,
    ) -> Result<Option<StudioChangeRequest>, StudioError> {
        let (root, prefix) = self.project_root_and_prefix(project_id)?;
        let normalized_repo_patch = match patch.repo_alias {
            Some(ref inner) => {
                let norm = normalize_optional_repo_alias(inner.as_deref())?;
                if let Some(ref alias) = norm {
                    let repos = self.list_project_repos(project_id)?;
                    if !repos.iter().any(|r| r.alias == *alias) {
                        return Err(StudioError::InvalidInput(format!(
                            "repository '{alias}' is not declared or bound in this project"
                        )));
                    }
                }
                Some(norm)
            }
            None => None,
        };
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let mut runtime = load_runtime_file(&root);
            let fallbacks = fallback_issue_keys(&plan, &prefix);
            let validated_deps = match patch.depends_on {
                Some(raw_deps) => {
                    let others: Vec<StoredChangeRequest> = plan
                        .change_requests
                        .iter()
                        .filter(|c| c.id != id)
                        .cloned()
                        .collect();
                    Some(resolve_and_validate_cr_depends_on(&others, id, &raw_deps)?)
                }
                None => None,
            };
            let validated_epic_initiative = match patch.epic_id {
                Some(Some(ref eid)) => {
                    let Some(epic) = plan.epics.iter().find(|e| e.id == *eid) else {
                        return Err(StudioError::NotFound(format!("epic '{eid}'")));
                    };
                    Some(epic.initiative_id.clone())
                }
                _ => None,
            };
            let Some(cr) = plan.change_requests.iter_mut().find(|c| c.id == id) else {
                return Ok(None);
            };
            let actor = patch
                .actor
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("operator");
            let mut portable_changed = false;
            let mut runtime_changed = false;
            let rt = runtime.change_requests.entry(id.to_string()).or_default();
            let is_entering_in_progress =
                patch.status == Some(StudioChangeRequestStatus::InProgress);
            if let Some(initiative_id) = patch.initiative_id
                && cr.initiative_id != initiative_id
            {
                cr.initiative_id = initiative_id;
                portable_changed = true;
            }
            if let Some(epic_id) = patch.epic_id
                && cr.epic_id != epic_id
            {
                cr.epic_id = epic_id;
                if cr.initiative_id.is_none()
                    && let Some(Some(epic_mid)) = validated_epic_initiative
                {
                    cr.initiative_id = Some(epic_mid);
                }
                portable_changed = true;
            }
            if let Some(next_repo) = normalized_repo_patch
                && cr.repo_alias != next_repo
            {
                let label = next_repo.as_deref().unwrap_or("primary");
                push_history(
                    &mut cr.history,
                    now,
                    actor,
                    "updated",
                    format!("Target repository set to '{label}'"),
                );
                cr.repo_alias = next_repo;
                portable_changed = true;
            }
            if let Some(title) = patch.title
                && cr.title != title
            {
                push_history(&mut cr.history, now, actor, "updated", "Updated title");
                cr.title = title;
                portable_changed = true;
            }
            if let Some(brief) = patch.brief
                && cr.brief != brief
            {
                push_history(
                    &mut cr.history,
                    now,
                    actor,
                    "updated",
                    "Updated description",
                );
                cr.brief = brief;
                portable_changed = true;
            }
            if let Some(ac) = patch.acceptance_criteria
                && cr.acceptance_criteria != ac
            {
                cr.acceptance_criteria = ac;
                portable_changed = true;
            }
            if let Some(next_deps) = validated_deps
                && cr.depends_on != next_deps
            {
                push_history(
                    &mut cr.history,
                    now,
                    actor,
                    "updated",
                    format!("Dependencies updated ({})", next_deps.len()),
                );
                cr.depends_on = next_deps;
                portable_changed = true;
            }
            if let Some(raw_paths) = patch.owned_paths {
                let next_paths = normalize_owned_paths(&raw_paths);
                if cr.owned_paths != next_paths {
                    push_history(
                        &mut cr.history,
                        now,
                        actor,
                        "updated",
                        format!("Owned paths updated ({})", next_paths.len()),
                    );
                    cr.owned_paths = next_paths;
                    portable_changed = true;
                }
            }
            if let Some(next_blockers) = patch.requirement_blockers
                && cr.requirement_blockers != next_blockers
            {
                let open_count = next_blockers
                    .iter()
                    .filter(|b| b.status == StudioRequirementBlockerStatus::Open)
                    .count();
                push_history(
                    &mut cr.history,
                    now,
                    actor,
                    "requirements",
                    format!(
                        "Requirement blockers updated ({open_count} open / {} total)",
                        next_blockers.len()
                    ),
                );
                cr.requirement_blockers = next_blockers;
                portable_changed = true;
            }
            if let Some(status) = patch.status {
                if status == StudioChangeRequestStatus::InProgress {
                    if rt.live_status != Some(StudioChangeRequestStatus::InProgress) {
                        rt.live_status = Some(StudioChangeRequestStatus::InProgress);
                        runtime_changed = true;
                    }
                    if cr.completed_at_ms.take().is_some() {
                        portable_changed = true;
                    }
                } else {
                    let prev_effective = rt.live_status.unwrap_or(cr.status);
                    if rt.live_status.take().is_some() {
                        runtime_changed = true;
                    }
                    if matches!(
                        status,
                        StudioChangeRequestStatus::Draft
                            | StudioChangeRequestStatus::Planned
                            | StudioChangeRequestStatus::Queued
                            | StudioChangeRequestStatus::Applied
                            | StudioChangeRequestStatus::Cancelled
                    ) && rt.live_execution_mode.take().is_some()
                    {
                        runtime_changed = true;
                    }
                    if cr.status != status {
                        push_history(
                            &mut cr.history,
                            now,
                            actor,
                            "status",
                            format!("Status: {} -> {}", prev_effective.as_str(), status.as_str()),
                        );
                        cr.status = status;
                        if is_done_status(status) {
                            cr.completed_at_ms = Some(now);
                        } else {
                            cr.completed_at_ms = None;
                        }
                        portable_changed = true;
                    } else if !is_done_status(status) && cr.completed_at_ms.take().is_some() {
                        portable_changed = true;
                    }
                }
            }
            if let Some(priority) = patch.priority
                && cr.priority != priority
            {
                push_history(
                    &mut cr.history,
                    now,
                    actor,
                    "priority",
                    format!(
                        "Priority: {} -> {}",
                        cr.priority.as_str(),
                        priority.as_str()
                    ),
                );
                cr.priority = priority;
                portable_changed = true;
            }
            if let Some(assignee) = patch.assignee
                && cr.assignee != assignee
            {
                let prev_label = cr.assignee.as_deref().unwrap_or("director");
                let next_label = assignee.as_deref().unwrap_or("director");
                push_history(
                    &mut cr.history,
                    now,
                    actor,
                    "agent",
                    format!("Lead agent: {prev_label} -> {next_label}"),
                );
                cr.assignee = assignee;
                portable_changed = true;
            }
            if let Some(column_id) = patch.column_id
                && cr.column_id != column_id
            {
                let summary = match column_id.as_deref() {
                    Some(col) => format!("Moved to column {col}"),
                    None => "Cleared custom column".to_string(),
                };
                push_history(&mut cr.history, now, actor, "column", summary);
                cr.column_id = column_id;
                portable_changed = true;
            }
            if let Some(execution_mode) = patch.execution_mode {
                if is_entering_in_progress
                    || (patch.status == Some(StudioChangeRequestStatus::InReview)
                        && cr.execution_mode == StudioExecutionMode::Auto)
                {
                    if rt.live_execution_mode != Some(execution_mode) {
                        rt.live_execution_mode = Some(execution_mode);
                        runtime_changed = true;
                    }
                } else if cr.execution_mode != execution_mode {
                    cr.execution_mode = execution_mode;
                    portable_changed = true;
                }
            }
            if let Some(review_round) = patch.review_round
                && cr.review_round != review_round
            {
                cr.review_round = review_round;
                portable_changed = true;
            }
            if let Some(verdict) = patch.last_review_verdict
                && cr.last_review_verdict != verdict
            {
                cr.last_review_verdict = verdict;
                portable_changed = true;
            }
            if let Some(summary) = patch.last_review_summary
                && cr.last_review_summary != summary
            {
                cr.last_review_summary = summary;
                portable_changed = true;
            }
            let next_attention = match patch.attention_reason {
                Some(reason) => reason,
                None if patch.status.is_some_and(|s| !s.can_need_attention())
                    || patch
                        .last_review_verdict
                        .is_some_and(|v| v != Some(StudioReviewVerdict::Escalated)) =>
                {
                    None
                }
                None => cr.attention_reason,
            };
            if cr.attention_reason != next_attention {
                cr.attention_reason = next_attention;
                portable_changed = true;
            }
            if let Some(sort_order) = patch.sort_order
                && cr.sort_order != sort_order
            {
                cr.sort_order = sort_order;
                portable_changed = true;
            }
            if let Some(total_cost_usd) = patch.total_cost_usd
                && cr.total_cost_usd != total_cost_usd
            {
                cr.total_cost_usd = total_cost_usd;
                portable_changed = true;
            }
            if let Some(worktree_path) = patch.worktree_path
                && rt.worktree_path != worktree_path
            {
                rt.worktree_path = worktree_path;
                runtime_changed = true;
            }
            if let Some(base_cp) = patch.base_checkpoint_id
                && rt.base_checkpoint_id != base_cp
            {
                rt.base_checkpoint_id = base_cp;
                runtime_changed = true;
            }
            if let Some(head_cp) = patch.head_checkpoint_id
                && rt.head_checkpoint_id != head_cp
            {
                rt.head_checkpoint_id = head_cp;
                runtime_changed = true;
            }
            if let Some(thread_id) = patch.thread_id
                && rt.thread_id != thread_id
            {
                rt.thread_id = thread_id;
                runtime_changed = true;
            }
            if portable_changed {
                cr.updated_at_ms = now;
            }
            let fb = fallbacks
                .get(id)
                .cloned()
                .unwrap_or_else(|| format!("{prefix}-{DEFAULT_FIRST_ISSUE_NUMBER}"));
            let out = hydrate_cr(project_id, fb, cr.clone(), &runtime, None);
            if portable_changed {
                save_plan_file(&root, &mut plan)?;
            }
            if runtime_changed {
                save_runtime_file(&root, &plan, &mut runtime)?;
            }
            Ok(Some(out))
        })
    }

    pub(crate) fn store_delete_change_request(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<bool, StudioError> {
        let (root, primary_prefix) = self.project_root_and_prefix(project_id)?;
        let repos = self.list_project_repos(project_id).unwrap_or_default();
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let mut runtime = load_runtime_file(&root);
            let Some(pos) = plan.change_requests.iter().position(|c| c.id == id) else {
                return Ok(false);
            };
            let removed = plan.change_requests.remove(pos);
            if let Some(alias) = removed.repo_alias {
                let repo_prefix = repos
                    .iter()
                    .find(|r| r.alias == alias)
                    .and_then(|r| r.issue_key_prefix.as_deref())
                    .filter(|p| !p.trim().is_empty())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| {
                        meerai_studio_core::kernel::default_issue_key_prefix(&alias)
                    });
                let next_num = max_existing_issue_number_for_prefix(&plan, &repo_prefix)
                    .saturating_add(1)
                    .max(DEFAULT_FIRST_ISSUE_NUMBER);
                if next_num == DEFAULT_FIRST_ISSUE_NUMBER {
                    plan.repo_issue_numbers.remove(&alias);
                } else {
                    plan.repo_issue_numbers.insert(alias, next_num);
                }
            } else {
                plan.next_issue_number =
                    max_existing_issue_number_for_prefix(&plan, &primary_prefix)
                        .saturating_add(1)
                        .max(DEFAULT_FIRST_ISSUE_NUMBER);
            }
            save_plan_file(&root, &mut plan)?;
            save_runtime_file(&root, &plan, &mut runtime)?;
            Ok(true)
        })
    }

    pub fn list_cr_subtasks(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<Vec<StudioCrSubtask>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let plan = load_plan_file(&root)?;
            let runtime = load_runtime_file(&root);
            let Some(cr) = plan.change_requests.into_iter().find(|c| c.id == cr_id) else {
                return Ok(Vec::new());
            };
            let mut subtasks = cr.subtasks;
            subtasks.sort_by(|a, b| {
                (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
            });
            Ok(subtasks
                .into_iter()
                .map(|st| hydrate_subtask(project_id, cr_id, st, &runtime))
                .collect())
        })
    }

    pub fn get_cr_subtask(
        &self,
        project_id: &str,
        subtask_id: &str,
    ) -> Result<Option<StudioCrSubtask>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let plan = load_plan_file(&root)?;
            let runtime = load_runtime_file(&root);
            for cr in plan.change_requests {
                if let Some(st) = cr.subtasks.into_iter().find(|s| s.id == subtask_id) {
                    return Ok(Some(hydrate_subtask(project_id, &cr.id, st, &runtime)));
                }
            }
            Ok(None)
        })
    }

    pub fn create_cr_subtask(
        &self,
        project_id: &str,
        input: NewStudioCrSubtask,
    ) -> Result<StudioCrSubtask, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let mut runtime = load_runtime_file(&root);
            let Some(cr) = plan
                .change_requests
                .iter_mut()
                .find(|c| c.id == input.change_request_id)
            else {
                return Err(StudioError::NotFound(format!(
                    "change request '{}'",
                    input.change_request_id
                )));
            };
            let sort_order = input.sort_order.unwrap_or_else(|| {
                cr.subtasks.iter().map(|s| s.sort_order).max().unwrap_or(-1) + 1
            });
            let rt_entry = SubtaskRuntimeEntry {
                job_id: input.job_id,
                thread_id: input.thread_id,
                live_status: (input.status == StudioSubtaskStatus::Running)
                    .then_some(StudioSubtaskStatus::Running),
            };
            let stored_status = if input.status == StudioSubtaskStatus::Running {
                StudioSubtaskStatus::Pending
            } else {
                input.status
            };
            let stored = StoredSubtask {
                id: input.id.clone(),
                role_id: input.role_id,
                title: input.title,
                prompt_text: input.prompt_text,
                depends_on: input.depends_on,
                status: stored_status,
                kind: input.kind,
                review_outcome: None,
                sort_order,
                output_paths: input.output_paths,
                handoff_note: input.handoff_note,
                cost_usd: 0.0,
                created_at_ms: now,
                completed_at_ms: None,
            };
            if !rt_entry.is_empty() {
                runtime.subtasks.insert(input.id.clone(), rt_entry);
            }
            let out = hydrate_subtask(project_id, &cr.id, stored.clone(), &runtime);
            push_history(
                &mut cr.history,
                now,
                "operator",
                "subtask_added",
                format!("Added subtask \"{}\" ({})", stored.title, stored.role_id),
            );
            cr.subtasks.push(stored);
            cr.updated_at_ms = now;
            save_plan_file(&root, &mut plan)?;
            save_runtime_file(&root, &plan, &mut runtime)?;
            Ok(out)
        })
    }

    pub fn update_cr_subtask(
        &self,
        project_id: &str,
        subtask_id: &str,
        patch: StudioCrSubtaskPatch,
    ) -> Result<Option<StudioCrSubtask>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let mut runtime = load_runtime_file(&root);
            let actor = patch
                .actor
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("operator");
            let mut found: Option<(String, StoredSubtask)> = None;
            let mut portable_changed = false;
            let mut runtime_changed = false;
            for cr in &mut plan.change_requests {
                if let Some(st_idx) = cr.subtasks.iter().position(|s| s.id == subtask_id) {
                    let mut history_notes = Vec::new();
                    let st = &mut cr.subtasks[st_idx];
                    let rt = runtime.subtasks.entry(subtask_id.to_string()).or_default();
                    if let Some(role_id) = patch.role_id
                        && st.role_id != role_id
                    {
                        history_notes.push(format!(
                            "Subtask \"{}\" agent: {} -> {}",
                            st.title, st.role_id, role_id
                        ));
                        st.role_id = role_id;
                        portable_changed = true;
                    }
                    if let Some(title) = patch.title
                        && st.title != title
                    {
                        history_notes
                            .push(format!("Renamed subtask \"{}\" -> \"{}\"", st.title, title));
                        st.title = title;
                        portable_changed = true;
                    }
                    if let Some(prompt_text) = patch.prompt_text
                        && st.prompt_text != prompt_text
                    {
                        st.prompt_text = prompt_text;
                        portable_changed = true;
                    }
                    if let Some(depends_on) = patch.depends_on
                        && st.depends_on != depends_on
                    {
                        st.depends_on = depends_on;
                        portable_changed = true;
                    }
                    if let Some(status) = patch.status {
                        if status == StudioSubtaskStatus::Running {
                            if rt.live_status != Some(StudioSubtaskStatus::Running) {
                                rt.live_status = Some(StudioSubtaskStatus::Running);
                                runtime_changed = true;
                            }
                        } else {
                            let prev_effective = rt.live_status.unwrap_or(st.status);
                            if rt.live_status.take().is_some() {
                                runtime_changed = true;
                            }
                            if st.status != status {
                                history_notes.push(format!(
                                    "Subtask \"{}\": {} -> {}",
                                    st.title,
                                    prev_effective.as_str(),
                                    status.as_str()
                                ));
                                st.status = status;
                                portable_changed = true;
                            }
                        }
                    }
                    if let Some(kind) = patch.kind
                        && st.kind != kind
                    {
                        st.kind = kind;
                        portable_changed = true;
                    }
                    if let Some(review_outcome) = patch.review_outcome
                        && st.review_outcome != review_outcome
                    {
                        st.review_outcome = review_outcome;
                        portable_changed = true;
                    }
                    if let Some(sort_order) = patch.sort_order
                        && st.sort_order != sort_order
                    {
                        st.sort_order = sort_order;
                        portable_changed = true;
                    }
                    if let Some(output_paths) = patch.output_paths
                        && st.output_paths != output_paths
                    {
                        st.output_paths = output_paths;
                        portable_changed = true;
                    }
                    if let Some(handoff_note) = patch.handoff_note
                        && st.handoff_note != handoff_note
                    {
                        st.handoff_note = handoff_note;
                        portable_changed = true;
                    }
                    if let Some(cost_usd) = patch.cost_usd
                        && st.cost_usd != cost_usd
                    {
                        st.cost_usd = cost_usd;
                        portable_changed = true;
                    }
                    if let Some(completed_at_ms) = patch.completed_at_ms
                        && st.completed_at_ms != completed_at_ms
                    {
                        st.completed_at_ms = completed_at_ms;
                        portable_changed = true;
                    }
                    if let Some(job_id) = patch.job_id
                        && rt.job_id != job_id
                    {
                        rt.job_id = job_id;
                        runtime_changed = true;
                    }
                    if let Some(thread_id) = patch.thread_id
                        && rt.thread_id != thread_id
                    {
                        rt.thread_id = thread_id;
                        runtime_changed = true;
                    }
                    let snapshot = st.clone();
                    if portable_changed {
                        for note in history_notes {
                            push_history(&mut cr.history, now, actor, "subtask_updated", note);
                        }
                        cr.updated_at_ms = now;
                    }
                    found = Some((cr.id.clone(), snapshot));
                    break;
                }
            }
            let Some((cr_id, stored)) = found else {
                return Ok(None);
            };
            let out = hydrate_subtask(project_id, &cr_id, stored, &runtime);
            if portable_changed {
                save_plan_file(&root, &mut plan)?;
            }
            if runtime_changed {
                save_runtime_file(&root, &plan, &mut runtime)?;
            }
            Ok(Some(out))
        })
    }

    pub fn delete_cr_subtask(
        &self,
        project_id: &str,
        subtask_id: &str,
    ) -> Result<bool, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let mut runtime = load_runtime_file(&root);
            let mut removed = false;
            for cr in &mut plan.change_requests {
                if let Some(pos) = cr.subtasks.iter().position(|s| s.id == subtask_id) {
                    let removed_st = cr.subtasks.remove(pos);
                    push_history(
                        &mut cr.history,
                        now,
                        "operator",
                        "subtask_deleted",
                        format!("Deleted subtask \"{}\"", removed_st.title),
                    );
                    cr.updated_at_ms = now;
                    removed = true;
                    break;
                }
            }
            if !removed {
                return Ok(false);
            }
            save_plan_file(&root, &mut plan)?;
            save_runtime_file(&root, &plan, &mut runtime)?;
            Ok(true)
        })
    }

    pub(crate) fn store_move_cr_subtask(
        &self,
        project_id: &str,
        subtask_id: &str,
        target_cr_id: &str,
        target_index: usize,
    ) -> Result<(String, StudioCrSubtask), StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let runtime = load_runtime_file(&root);
            if !plan.change_requests.iter().any(|c| c.id == target_cr_id) {
                return Err(StudioError::NotFound(format!(
                    "change request '{target_cr_id}'"
                )));
            }
            let mut extracted: Option<(String, StoredSubtask)> = None;
            for cr in &mut plan.change_requests {
                cr.subtasks.sort_by(|a, b| {
                    (a.sort_order, a.created_at_ms, &a.id).cmp(&(
                        b.sort_order,
                        b.created_at_ms,
                        &b.id,
                    ))
                });
                if let Some(pos) = cr.subtasks.iter().position(|s| s.id == subtask_id) {
                    let st = cr.subtasks.remove(pos);
                    for (idx, rem) in cr.subtasks.iter_mut().enumerate() {
                        rem.sort_order = idx as i64;
                    }
                    cr.updated_at_ms = now;
                    extracted = Some((cr.id.clone(), st));
                    break;
                }
            }
            let Some((source_cr_id, mut moved)) = extracted else {
                return Err(StudioError::NotFound(format!("subtask '{subtask_id}'")));
            };
            let moved_title = moved.title.clone();
            let same_parent = source_cr_id == target_cr_id;
            if !same_parent {
                moved.depends_on.clear();
                let source_key = plan
                    .change_requests
                    .iter()
                    .find(|c| c.id == source_cr_id)
                    .map(|c| {
                        if c.issue_key.is_empty() {
                            c.id.clone()
                        } else {
                            c.issue_key.clone()
                        }
                    })
                    .unwrap_or_else(|| source_cr_id.clone());
                let target_key = plan
                    .change_requests
                    .iter()
                    .find(|c| c.id == target_cr_id)
                    .map(|c| {
                        if c.issue_key.is_empty() {
                            c.id.clone()
                        } else {
                            c.issue_key.clone()
                        }
                    })
                    .unwrap_or_else(|| target_cr_id.to_string());
                if let Some(src) = plan
                    .change_requests
                    .iter_mut()
                    .find(|c| c.id == source_cr_id)
                {
                    push_history(
                        &mut src.history,
                        now,
                        "operator",
                        "subtask_moved",
                        format!("Moved subtask \"{moved_title}\" to {target_key}"),
                    );
                }
                if let Some(tgt) = plan
                    .change_requests
                    .iter_mut()
                    .find(|c| c.id == target_cr_id)
                {
                    push_history(
                        &mut tgt.history,
                        now,
                        "operator",
                        "subtask_moved",
                        format!("Moved subtask \"{moved_title}\" from {source_key}"),
                    );
                }
            } else if let Some(tgt) = plan
                .change_requests
                .iter_mut()
                .find(|c| c.id == target_cr_id)
            {
                push_history(
                    &mut tgt.history,
                    now,
                    "operator",
                    "subtask_reordered",
                    format!("Reordered subtask \"{moved_title}\""),
                );
            }
            let target_cr = plan
                .change_requests
                .iter_mut()
                .find(|c| c.id == target_cr_id)
                .expect("target CR checked above");
            target_cr.subtasks.sort_by(|a, b| {
                (a.sort_order, a.created_at_ms, &a.id).cmp(&(b.sort_order, b.created_at_ms, &b.id))
            });
            let insert_at = target_index.min(target_cr.subtasks.len());
            target_cr.subtasks.insert(insert_at, moved);
            for (idx, st) in target_cr.subtasks.iter_mut().enumerate() {
                st.sort_order = idx as i64;
            }
            target_cr.updated_at_ms = now;
            let result_subtask = hydrate_subtask(
                project_id,
                target_cr_id,
                target_cr.subtasks[insert_at].clone(),
                &runtime,
            );
            save_plan_file(&root, &mut plan)?;
            Ok((source_cr_id, result_subtask))
        })
    }

    pub(crate) fn store_append_cr_history(
        &self,
        project_id: &str,
        cr_id: &str,
        actor: &str,
        kind: &str,
        summary: impl Into<String>,
    ) -> Result<(), StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        let summary = summary.into();
        self.with_board_lock(|| {
            let mut plan = load_plan_file(&root)?;
            let Some(cr) = plan.change_requests.iter_mut().find(|c| c.id == cr_id) else {
                return Ok(());
            };
            push_history(&mut cr.history, now, actor, kind, summary);
            cr.updated_at_ms = now;
            save_plan_file(&root, &mut plan)
        })
    }

    pub(crate) fn store_create_review(
        &self,
        input: NewStudioReview,
    ) -> Result<StudioReview, StudioError> {
        let root = self.project_root_for_board(&input.project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut reviews = load_reviews_file(&root)?;
            let stored = StoredReview {
                id: input.id,
                asset_id: input.asset_id,
                snapshot_id: input.snapshot_id,
                title: input.title,
                status: StudioReviewStatus::Open,
                severity: input.severity,
                anchor_kind: input.anchor_kind,
                anchor_json: input.anchor_json,
                comments: Vec::new(),
                created_at_ms: now,
                updated_at_ms: now,
            };
            let out = hydrate_review(&input.project_id, stored.clone());
            reviews.reviews.push(stored);
            save_reviews_file(&root, &mut reviews)?;
            Ok(out)
        })
    }

    pub(crate) fn store_get_review(
        &self,
        project_id: &str,
        id: &str,
    ) -> Result<Option<StudioReview>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let reviews = load_reviews_file(&root)?;
            Ok(reviews
                .reviews
                .into_iter()
                .find(|r| r.id == id)
                .map(|r| hydrate_review(project_id, r)))
        })
    }

    pub(crate) fn store_list_reviews(
        &self,
        project_id: &str,
        status: Option<StudioReviewStatus>,
    ) -> Result<Vec<StudioReview>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let mut reviews = load_reviews_file(&root)?;
            reviews
                .reviews
                .sort_by(|a, b| (b.updated_at_ms, &a.id).cmp(&(a.updated_at_ms, &b.id)));
            Ok(reviews
                .reviews
                .into_iter()
                .filter(|r| status.is_none_or(|st| r.status == st))
                .map(|r| hydrate_review(project_id, r))
                .collect())
        })
    }

    pub(crate) fn store_update_review_status(
        &self,
        project_id: &str,
        id: &str,
        status: StudioReviewStatus,
    ) -> Result<Option<StudioReview>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut reviews = load_reviews_file(&root)?;
            let Some(rev) = reviews.reviews.iter_mut().find(|r| r.id == id) else {
                return Ok(None);
            };
            rev.status = status;
            rev.updated_at_ms = now;
            let out = hydrate_review(project_id, rev.clone());
            save_reviews_file(&root, &mut reviews)?;
            Ok(Some(out))
        })
    }

    pub(crate) fn store_add_review_comment(
        &self,
        project_id: &str,
        input: NewStudioReviewComment,
    ) -> Result<Option<StudioReviewComment>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        let now = now_millis() as i64;
        self.with_board_lock(|| {
            let mut reviews = load_reviews_file(&root)?;
            let Some(rev) = reviews.reviews.iter_mut().find(|r| r.id == input.review_id) else {
                return Ok(None);
            };
            let stored = StoredReviewComment {
                id: input.id,
                author_kind: input.author_kind,
                body: input.body,
                created_at_ms: now,
            };
            let out = hydrate_comment(&rev.id, stored.clone());
            rev.comments.push(stored);
            rev.updated_at_ms = now;
            save_reviews_file(&root, &mut reviews)?;
            Ok(Some(out))
        })
    }

    pub(crate) fn store_list_review_comments(
        &self,
        project_id: &str,
        review_id: &str,
    ) -> Result<Vec<StudioReviewComment>, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let reviews = load_reviews_file(&root)?;
            let Some(rev) = reviews.reviews.into_iter().find(|r| r.id == review_id) else {
                return Ok(Vec::new());
            };
            let mut comments = rev.comments;
            comments.sort_by(|a, b| (a.created_at_ms, &a.id).cmp(&(b.created_at_ms, &b.id)));
            Ok(comments
                .into_iter()
                .map(|c| hydrate_comment(review_id, c))
                .collect())
        })
    }

    pub(crate) fn store_delete_reviews_for_asset(
        &self,
        project_id: &str,
        asset_id: &str,
    ) -> Result<usize, StudioError> {
        let root = self.project_root_for_board(project_id)?;
        self.with_board_lock(|| {
            let mut reviews = load_reviews_file(&root)?;
            let before = reviews.reviews.len();
            reviews.reviews.retain(|r| r.asset_id != asset_id);
            let removed = before.saturating_sub(reviews.reviews.len());
            if removed > 0 {
                save_reviews_file(&root, &mut reviews)?;
            }
            Ok(removed)
        })
    }
}
