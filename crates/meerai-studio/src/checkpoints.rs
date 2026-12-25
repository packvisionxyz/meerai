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

#[cfg(test)]
mod tests {
    use std::fs;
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

    #[test]
    fn studio_checkpoints_create_diff_and_restore_with_safety_checkpoint() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("proj");
        let data_dir = tmp.path().join("studio-data");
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

        let project = engine
            .create_project(CreateStudioProjectInput {
                name: "Checkpoint Demo".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        fs::write(proj_dir.join("notes.txt"), "v1\n").unwrap();
        let cp1 = engine
            .create_checkpoint(
                &project.id,
                "baseline".to_string(),
                Some("initial state".to_string()),
                None,
                vec!["milestone".to_string()],
            )
            .unwrap();
        assert_eq!(cp1.tags, vec!["milestone"]);

        fs::write(proj_dir.join("notes.txt"), "v2\n").unwrap();
        let diff = engine
            .diff_checkpoint(&project.id, &cp1.id, None, true)
            .unwrap();
        assert_eq!(diff.files_changed, 1);
        assert!(diff.patch.unwrap_or_default().contains("+v2"));

        let report = engine
            .restore_checkpoint(
                &project.id,
                &cp1.id,
                None,
                Some("revert".to_string()),
                false,
            )
            .unwrap();
        assert_eq!(
            fs::read_to_string(proj_dir.join("notes.txt")).unwrap(),
            "v1\n"
        );
        assert!(
            report
                .safety_checkpoint
                .label
                .starts_with("auto-pre-restore")
        );

        let listed = engine.list_checkpoints(&project.id, 10).unwrap();
        assert_eq!(listed.len(), 2);
    }
}
