use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::checkpoints::{
    self, CheckpointCreateRequest, CheckpointSummary, VcsResult, WorkspaceVcsError,
};
use crate::diff::{UnifiedLine, build_edit_diff, validate_safe_git_rel_path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalSource {
    Llm,
    Structured,
}

impl ProposalSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Llm => "llm",
            Self::Structured => "structured",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceDocProposal {
    pub rel_path: String,
    pub base_sha256: String,
    pub proposed_content: String,
    pub diff_lines: Vec<UnifiedLine>,
    pub generated_by: ProposalSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceDocApplyReport {
    pub rel_path: String,
    pub content: String,
    pub sha256: String,
    pub checkpoint: Option<CheckpointSummary>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn propose_document_update(
    rel_path: &str,
    current_content: &str,
    prompt: &str,
    heading: &str,
    generated_content: Option<String>,
) -> VcsResult<WorkspaceDocProposal> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err(WorkspaceVcsError::BadRequest(
            "proposal prompt must not be empty".to_string(),
        ));
    }
    let clean_rel = validate_safe_git_rel_path(rel_path)?;
    let base_sha256 = sha256_hex(current_content.as_bytes());
    let (proposed_content, generated_by) = match generated_content
        .map(|s| s.trim_end().to_string())
        .filter(|s| !s.trim().is_empty())
    {
        Some(text) => (format!("{text}\n"), ProposalSource::Llm),
        None => {
            let base = if current_content.trim().is_empty() {
                format!("# {heading}\n")
            } else {
                current_content.trim_end().to_string()
            };
            (
                format!("{base}\n\n## {heading}\n\n- {trimmed}\n"),
                ProposalSource::Structured,
            )
        }
    };
    let diff_lines = build_edit_diff(&clean_rel, current_content, &proposed_content);
    Ok(WorkspaceDocProposal {
        rel_path: clean_rel,
        base_sha256,
        proposed_content,
        diff_lines,
        generated_by,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn apply_document_update_with_checkpoint(
    workspace_root: &Path,
    data_dir: Option<&Path>,
    rel_path: &str,
    content: &str,
    base_sha256: Option<&str>,
    checkpoint_label: String,
    created_by: &str,
    tags: Vec<String>,
) -> VcsResult<WorkspaceDocApplyReport> {
    let clean_rel = validate_safe_git_rel_path(rel_path)?;
    let root = fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
    checkpoints::ensure_no_symlink_ancestors(&root, &clean_rel)?;
    let target = root.join(&clean_rel);

    let current_bytes = if target.is_file() {
        fs::read(&target).map_err(|err| WorkspaceVcsError::Internal(err.into()))?
    } else {
        Vec::new()
    };
    let current_sha = sha256_hex(&current_bytes);
    if let Some(expected) = base_sha256
        && current_sha != expected
    {
        return Err(WorkspaceVcsError::Conflict(
            "document changed on disk (base_sha256 mismatch)".to_string(),
        ));
    }

    let checkpoint = checkpoints::create_checkpoint(
        &root,
        data_dir,
        CheckpointCreateRequest {
            label: checkpoint_label,
            created_by: created_by.to_string(),
            reason: Some(format!("Automatic checkpoint before updating {clean_rel}")),
            snapshot_id: None,
            tags,
        },
    )
    .ok();

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    }
    let tmp = target.with_extension("meerai-tmp");
    fs::write(&tmp, content.as_bytes()).map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    fs::rename(&tmp, &target).map_err(|err| WorkspaceVcsError::Internal(err.into()))?;

    Ok(WorkspaceDocApplyReport {
        rel_path: clean_rel,
        content: content.to_string(),
        sha256: sha256_hex(content.as_bytes()),
        checkpoint,
    })
}
