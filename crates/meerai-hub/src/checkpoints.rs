use std::path::{Path, PathBuf};

pub use meerai_host::checkpoints::{
    CheckpointCreateRequest, CheckpointDiff, CheckpointDiffEntry, CheckpointDiffKind,
    CheckpointRestoreReport, CheckpointSummary,
};

use crate::error::HubError;

pub fn checkpoint_repo_dir(data_dir: Option<&Path>, workspace: &Path) -> PathBuf {
    meerai_host::checkpoints::checkpoint_repo_dir(data_dir, workspace)
}

pub fn create_checkpoint(
    workspace: &Path,
    data_dir: Option<&Path>,
    req: CheckpointCreateRequest,
) -> Result<CheckpointSummary, HubError> {
    meerai_host::checkpoints::create_checkpoint(workspace, data_dir, req).map_err(Into::into)
}

pub fn list_checkpoints(
    workspace: &Path,
    data_dir: Option<&Path>,
    limit: usize,
) -> Result<Vec<CheckpointSummary>, HubError> {
    meerai_host::checkpoints::list_checkpoints(workspace, data_dir, limit).map_err(Into::into)
}

pub fn diff_checkpoint(
    workspace: &Path,
    data_dir: Option<&Path>,
    from_ref: &str,
    to_ref: Option<&str>,
    include_patch: bool,
) -> Result<CheckpointDiff, HubError> {
    meerai_host::checkpoints::diff_checkpoint(workspace, data_dir, from_ref, to_ref, include_patch)
        .map_err(Into::into)
}

pub fn restore_checkpoint(
    workspace: &Path,
    data_dir: Option<&Path>,
    target_ref: &str,
    paths: Option<&[String]>,
    actor: &str,
    reason: Option<&str>,
) -> Result<CheckpointRestoreReport, HubError> {
    meerai_host::checkpoints::restore_checkpoint(
        workspace, data_dir, target_ref, paths, actor, reason,
    )
    .map_err(Into::into)
}

pub fn prune_checkpoints(
    workspace: &Path,
    data_dir: Option<&Path>,
    keep_latest: usize,
) -> Result<usize, HubError> {
    meerai_host::checkpoints::prune_checkpoints(workspace, data_dir, keep_latest)
        .map_err(Into::into)
}
