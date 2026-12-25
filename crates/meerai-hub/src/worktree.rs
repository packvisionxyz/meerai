use std::path::{Path, PathBuf};

pub use meerai_host::worktree::{WorktreeApplyReport, WorktreeDiff, WorktreeStatus};

use crate::error::HubError;

pub fn worktree_path(data_dir: &Path, agent_id: &str) -> PathBuf {
    meerai_host::worktree::worktree_path(data_dir, agent_id)
}

pub fn ensure_agent_worktree(
    data_dir: &Path,
    workspace: &Path,
    agent_id: &str,
) -> Result<PathBuf, HubError> {
    meerai_host::worktree::ensure_agent_worktree(data_dir, workspace, agent_id).map_err(Into::into)
}

pub fn is_worktree_dirty(data_dir: &Path, agent_id: &str) -> bool {
    meerai_host::worktree::is_worktree_dirty(data_dir, agent_id)
}

pub fn remove_agent_worktree(data_dir: &Path, workspace: &Path, agent_id: &str) {
    meerai_host::worktree::remove_agent_worktree(data_dir, workspace, agent_id);
}

pub fn inspect_worktree(data_dir: &Path, worktree_id: &str) -> WorktreeStatus {
    meerai_host::worktree::inspect_worktree(data_dir, worktree_id)
}

pub fn diff_worktree(
    data_dir: &Path,
    worktree_id: &str,
    include_patch: bool,
) -> Result<WorktreeDiff, HubError> {
    meerai_host::worktree::diff_worktree(data_dir, worktree_id, include_patch).map_err(Into::into)
}

pub fn apply_worktree_to_workspace(
    data_dir: &Path,
    workspace: &Path,
    worktree_id: &str,
    actor: &str,
    remove_after: bool,
) -> Result<WorktreeApplyReport, HubError> {
    meerai_host::worktree::apply_worktree_to_workspace(
        data_dir,
        workspace,
        worktree_id,
        actor,
        remove_after,
    )
    .map_err(Into::into)
}
