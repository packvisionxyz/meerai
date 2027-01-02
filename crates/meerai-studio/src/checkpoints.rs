pub use meerai_host::checkpoints::{
    CheckpointCreateRequest, CheckpointDiff, CheckpointDiffEntry, CheckpointDiffKind,
    CheckpointRestoreReport, CheckpointSummary,
};
use meerai_store::StudioJobStatus;

use crate::board_store::normalize_optional_repo_alias;
use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

impl StudioEngine {
    pub fn list_checkpoints(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<CheckpointSummary>, StudioError> {
        self.list_checkpoints_in_repo(project_id, None, limit)
    }

    pub fn list_checkpoints_in_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CheckpointSummary>, StudioError> {
        let normalized = normalize_optional_repo_alias(repo_alias)?;
        let root = self.resolve_project_root_for_repo(project_id, normalized.as_deref(), false)?;
        Ok(meerai_host::checkpoints::list_checkpoints(
            &root,
            self.data_dir(),
            limit,
        )?)
    }

    pub fn create_checkpoint(
        &self,
        project_id: &str,
        label: String,
        reason: Option<String>,
        snapshot_id: Option<String>,
        tags: Vec<String>,
    ) -> Result<CheckpointSummary, StudioError> {
        self.create_checkpoint_in_repo(project_id, None, label, reason, snapshot_id, tags)
    }

    pub fn create_checkpoint_in_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
        label: String,
        reason: Option<String>,
        snapshot_id: Option<String>,
        tags: Vec<String>,
    ) -> Result<CheckpointSummary, StudioError> {
        let project = self.get_project(project_id)?;
        let normalized = normalize_optional_repo_alias(repo_alias)?;
        let root = self.resolve_project_root_for_repo(project_id, normalized.as_deref(), false)?;
        if let Some(sid) = snapshot_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let snap = self
                .store()
                .studio()
                .get_snapshot(sid)?
                .ok_or_else(|| StudioError::NotFound(format!("snapshot '{sid}'")))?;
            if snap.project_id != project_id {
                return Err(StudioError::Forbidden(
                    "snapshot does not belong to project".to_string(),
                ));
            }
        }
        let summary = meerai_host::checkpoints::create_checkpoint(
            &root,
            self.data_dir(),
            CheckpointCreateRequest {
                label,
                created_by: "operator".to_string(),
                reason,
                snapshot_id,
                tags,
            },
        )?;
        self.emit(StudioEvent::CheckpointCreated {
            project_id: project.id,
            checkpoint_id: summary.id.clone(),
        });
        Ok(summary)
    }

    pub fn diff_checkpoint(
        &self,
        project_id: &str,
        from_ref: &str,
        to_ref: Option<&str>,
        include_patch: bool,
    ) -> Result<CheckpointDiff, StudioError> {
        self.diff_checkpoint_in_repo(project_id, None, from_ref, to_ref, include_patch)
    }

    pub fn diff_checkpoint_in_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
        from_ref: &str,
        to_ref: Option<&str>,
        include_patch: bool,
    ) -> Result<CheckpointDiff, StudioError> {
        let normalized = normalize_optional_repo_alias(repo_alias)?;
        let root = self.resolve_project_root_for_repo(project_id, normalized.as_deref(), false)?;
        Ok(meerai_host::checkpoints::diff_checkpoint(
            &root,
            self.data_dir(),
            from_ref,
            to_ref,
            include_patch,
        )?)
    }

    pub fn restore_checkpoint(
        &self,
        project_id: &str,
        checkpoint_id: &str,
        paths: Option<Vec<String>>,
        reason: Option<String>,
        force: bool,
    ) -> Result<CheckpointRestoreReport, StudioError> {
        self.restore_checkpoint_in_repo(project_id, None, checkpoint_id, paths, reason, force)
    }

    pub fn restore_checkpoint_in_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
        checkpoint_id: &str,
        paths: Option<Vec<String>>,
        reason: Option<String>,
        force: bool,
    ) -> Result<CheckpointRestoreReport, StudioError> {
        let project = self.get_project(project_id)?;
        let normalized = normalize_optional_repo_alias(repo_alias)?;
        let root = self.resolve_project_root_for_repo(project_id, normalized.as_deref(), true)?;
        if !force {
            let active_jobs: Vec<String> = self
                .store()
                .studio()
                .list_jobs(project_id, 50)?
                .into_iter()
                .filter(|j| matches!(j.status, StudioJobStatus::Queued | StudioJobStatus::Running))
                .map(|j| format!("{} ({}: {})", j.worker_role, j.id, j.status.as_str()))
                .collect();
            if !active_jobs.is_empty() {
                return Err(StudioError::Conflict(format!(
                    "cannot restore checkpoint while studio jobs are active: {}. Cancel them first or force restore.",
                    active_jobs.join(", ")
                )));
            }
        }
        let report = meerai_host::checkpoints::restore_checkpoint(
            &root,
            self.data_dir(),
            checkpoint_id,
            paths.as_deref(),
            "operator",
            reason.as_deref(),
        )?;
        self.emit(StudioEvent::CheckpointCreated {
            project_id: project.id,
            checkpoint_id: report.safety_checkpoint.id.clone(),
        });
        self.emit(StudioEvent::WorkspaceChanged {
            project_id: project_id.to_string(),
            paths: Vec::new(),
        });
        if normalized.is_none() {
            let _ = self.reindex_project(project_id);
        }
        Ok(report)
    }
}
