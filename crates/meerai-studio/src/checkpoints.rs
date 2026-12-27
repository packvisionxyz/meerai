use std::path::Path;

pub use meerai_host::checkpoints::{
    CheckpointCreateRequest, CheckpointDiff, CheckpointDiffEntry, CheckpointDiffKind,
    CheckpointRestoreReport, CheckpointSummary,
};
use meerai_store::StudioJobStatus;

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

impl StudioEngine {
    pub fn list_checkpoints(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<CheckpointSummary>, StudioError> {
        let project = self.get_project(project_id)?;
        Ok(meerai_host::checkpoints::list_checkpoints(
            Path::new(&project.root_path),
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
        let project = self.get_project(project_id)?;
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
            Path::new(&project.root_path),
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
        let project = self.get_project(project_id)?;
        Ok(meerai_host::checkpoints::diff_checkpoint(
            Path::new(&project.root_path),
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
        let project = self.get_project(project_id)?;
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
            Path::new(&project.root_path),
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
        let _ = self.reindex_project(project_id);
        Ok(report)
    }
}
