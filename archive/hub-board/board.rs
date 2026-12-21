use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::discovery::canonicalize_workspace;
use crate::error::HubError;
use crate::workspace_config::atomic_write;

pub const WORKSPACE_BOARD_REL: &str = ".meerai/board.json";
pub const MAX_BOARD_BYTES: usize = 256 * 1024;
pub const MAX_BOARD_NODES: usize = 2_000;
pub const MAX_BOARD_NOTES: usize = 200;
pub const MAX_BOARD_GROUPS: usize = 50;
pub const MAX_NOTE_CHARS: usize = 2_000;
pub const MAX_GROUP_TITLE_CHARS: usize = 200;
pub const MAX_COORD_ABS: f64 = 1_000_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardColor {
    #[default]
    Neutral,
    Accent,
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardNodePosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardGroup {
    pub id: String,
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub color: BoardColor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardNote {
    pub id: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub color: BoardColor,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceBoard {
    #[serde(default = "default_board_version")]
    pub version: u32,
    #[serde(default)]
    pub nodes: BTreeMap<String, BoardNodePosition>,
    #[serde(default)]
    pub collapsed_lanes: Vec<String>,
    #[serde(default)]
    pub groups: Vec<BoardGroup>,
    #[serde(default)]
    pub notes: Vec<BoardNote>,
}

impl Default for WorkspaceBoard {
    fn default() -> Self {
        Self {
            version: default_board_version(),
            nodes: BTreeMap::new(),
            collapsed_lanes: Vec::new(),
            groups: Vec::new(),
            notes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceBoardResponse {
    pub board: WorkspaceBoard,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveWorkspaceBoardRequest {
    pub workspace: String,
    pub board: WorkspaceBoard,
    #[serde(default)]
    pub base_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BoardSaveOutcome {
    Saved(WorkspaceBoardResponse),
    Conflict(WorkspaceBoardResponse),
}

fn default_board_version() -> u32 {
    1
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn validate_coord(val: f64, label: &str) -> Result<(), HubError> {
    if !val.is_finite() || val.abs() > MAX_COORD_ABS {
        return Err(HubError::BadRequest(format!(
            "board {label} must be finite within ±{MAX_COORD_ABS}"
        )));
    }
    Ok(())
}

fn validate_dim(val: f64, label: &str) -> Result<(), HubError> {
    if !val.is_finite() || val <= 0.0 || val > MAX_COORD_ABS {
        return Err(HubError::BadRequest(format!(
            "board {label} must be finite in (0, {MAX_COORD_ABS}]"
        )));
    }
    Ok(())
}

pub fn validate_board(board: &WorkspaceBoard) -> Result<(), HubError> {
    if board.version != 1 {
        return Err(HubError::BadRequest(format!(
            "unsupported board version {}",
            board.version
        )));
    }
    if board.nodes.len() > MAX_BOARD_NODES {
        return Err(HubError::BadRequest(format!(
            "board exceeds maximum node limit ({MAX_BOARD_NODES})"
        )));
    }
    if board.notes.len() > MAX_BOARD_NOTES {
        return Err(HubError::BadRequest(format!(
            "board exceeds maximum note limit ({MAX_BOARD_NOTES})"
        )));
    }
    if board.groups.len() > MAX_BOARD_GROUPS {
        return Err(HubError::BadRequest(format!(
            "board exceeds maximum group limit ({MAX_BOARD_GROUPS})"
        )));
    }
    for (key, pos) in &board.nodes {
        if key.trim().is_empty() || key.len() > 256 {
            return Err(HubError::BadRequest(
                "board node key must be 1..=256 characters".to_string(),
            ));
        }
        validate_coord(pos.x, "node.x")?;
        validate_coord(pos.y, "node.y")?;
    }
    for group in &board.groups {
        if group.id.trim().is_empty() || group.id.len() > 128 {
            return Err(HubError::BadRequest(
                "board group id must be 1..=128 characters".to_string(),
            ));
        }
        if group.title.chars().count() > MAX_GROUP_TITLE_CHARS {
            return Err(HubError::BadRequest(format!(
                "board group title exceeds {MAX_GROUP_TITLE_CHARS} chars"
            )));
        }
        validate_coord(group.x, "group.x")?;
        validate_coord(group.y, "group.y")?;
        validate_dim(group.w, "group.w")?;
        validate_dim(group.h, "group.h")?;
    }
    for note in &board.notes {
        if note.id.trim().is_empty() || note.id.len() > 128 {
            return Err(HubError::BadRequest(
                "board note id must be 1..=128 characters".to_string(),
            ));
        }
        if note.text.chars().count() > MAX_NOTE_CHARS {
            return Err(HubError::BadRequest(format!(
                "board note text exceeds {MAX_NOTE_CHARS} chars"
            )));
        }
        validate_coord(note.x, "note.x")?;
        validate_coord(note.y, "note.y")?;
        validate_dim(note.w, "note.w")?;
        validate_dim(note.h, "note.h")?;
    }
    Ok(())
}

pub fn read_workspace_board(workspace: &Path) -> Result<WorkspaceBoardResponse, HubError> {
    let canonical =
        canonicalize_workspace(workspace).map_err(|err| HubError::BadRequest(err.to_string()))?;
    let path = Path::new(&canonical).join(WORKSPACE_BOARD_REL);
    if !path.exists() {
        return Ok(WorkspaceBoardResponse {
            board: WorkspaceBoard::default(),
            sha256: None,
        });
    }
    let meta = fs::metadata(&path).map_err(|err| HubError::Internal(err.into()))?;
    if meta.len() > MAX_BOARD_BYTES as u64 {
        return Err(HubError::BadRequest(format!(
            "board.json exceeds {MAX_BOARD_BYTES} byte limit"
        )));
    }
    let bytes = fs::read(&path).map_err(|err| HubError::Internal(err.into()))?;
    if bytes.len() > MAX_BOARD_BYTES {
        return Err(HubError::BadRequest(format!(
            "board.json exceeds {MAX_BOARD_BYTES} byte limit"
        )));
    }
    let board: WorkspaceBoard = serde_json::from_slice(&bytes)
        .map_err(|err| HubError::BadRequest(format!("invalid board.json: {err}")))?;
    validate_board(&board)?;
    Ok(WorkspaceBoardResponse {
        board,
        sha256: Some(sha256_hex(&bytes)),
    })
}

pub fn save_workspace_board(
    workspace: &Path,
    board: WorkspaceBoard,
    base_sha256: Option<&str>,
) -> Result<BoardSaveOutcome, HubError> {
    validate_board(&board)?;
    let canonical =
        canonicalize_workspace(workspace).map_err(|err| HubError::BadRequest(err.to_string()))?;
    let path = Path::new(&canonical).join(WORKSPACE_BOARD_REL);

    let current = read_workspace_board(Path::new(&canonical))?;
    let current_sha = current.sha256.as_deref();
    let expected_sha = base_sha256.map(str::trim).filter(|s| !s.is_empty());
    if current_sha != expected_sha {
        return Ok(BoardSaveOutcome::Conflict(current));
    }

    let serialized =
        serde_json::to_vec_pretty(&board).map_err(|err| HubError::Internal(err.into()))?;
    if serialized.len() > MAX_BOARD_BYTES {
        return Err(HubError::BadRequest(format!(
            "serialized board.json exceeds {MAX_BOARD_BYTES} byte limit"
        )));
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| HubError::Internal(err.into()))?;
    }
    atomic_write(&path, &serialized).map_err(HubError::Internal)?;
    Ok(BoardSaveOutcome::Saved(WorkspaceBoardResponse {
        board,
        sha256: Some(sha256_hex(&serialized)),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_bounds_and_counts() {
        let mut board = WorkspaceBoard::default();
        board.nodes.insert(
            "agent:orch".into(),
            BoardNodePosition {
                x: f64::NAN,
                y: 0.0,
            },
        );
        assert!(validate_board(&board).is_err());

        board.nodes.clear();
        board.nodes.insert(
            "agent:orch".into(),
            BoardNodePosition {
                x: 2_000_000.0,
                y: 0.0,
            },
        );
        assert!(validate_board(&board).is_err());

        board.nodes.clear();
        board.notes.push(BoardNote {
            id: "n1".into(),
            text: "x".repeat(MAX_NOTE_CHARS + 1),
            x: 0.0,
            y: 0.0,
            w: 160.0,
            h: 80.0,
            color: BoardColor::Neutral,
        });
        assert!(validate_board(&board).is_err());
    }

    #[test]
    fn atomic_save_enforces_base_sha256_conflict_detection() {
        let dir = tempfile::tempdir().unwrap();
        let initial = read_workspace_board(dir.path()).unwrap();
        assert_eq!(initial.sha256, None);

        let mut next = initial.board;
        next.nodes
            .insert("chat".into(), BoardNodePosition { x: 100.0, y: 200.0 });

        let first = save_workspace_board(dir.path(), next.clone(), None).unwrap();
        let sha = match first {
            BoardSaveOutcome::Saved(resp) => resp.sha256.unwrap(),
            BoardSaveOutcome::Conflict(_) => panic!("expected clean first save"),
        };

        let stale = save_workspace_board(dir.path(), next.clone(), Some("wrong")).unwrap();
        assert!(matches!(stale, BoardSaveOutcome::Conflict(_)));

        next.notes.push(BoardNote {
            id: "note-1".into(),
            text: "Check worker".into(),
            x: 40.0,
            y: 40.0,
            w: 200.0,
            h: 100.0,
            color: BoardColor::Info,
        });
        let second = save_workspace_board(dir.path(), next, Some(&sha)).unwrap();
        assert!(matches!(second, BoardSaveOutcome::Saved(_)));
    }
}
