use std::path::Path;

pub use meerai_host::{
    DiffCell, DiffRow, DiffRowKind, FileChangeEntry, FileDiffView, WorkspaceGitCommitReport,
};

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioGitChangesReport {
    pub project_id: String,
    pub is_git_repo: bool,
    pub entries: Vec<FileChangeEntry>,
}

impl StudioEngine {
    pub fn list_project_git_changes(
        &self,
        project_id: &str,
    ) -> Result<StudioGitChangesReport, StudioError> {
        let project = self.get_project(project_id)?;
        let report = meerai_host::list_workspace_git_changes(Path::new(&project.root_path));
        Ok(StudioGitChangesReport {
            project_id: project.id,
            is_git_repo: report.is_git_repo,
            entries: report.entries,
        })
    }

    pub fn diff_project_git_file(
        &self,
        project_id: &str,
        rel_path: &str,
        status: Option<&str>,
    ) -> Result<FileDiffView, StudioError> {
        let project = self.get_project(project_id)?;
        Ok(meerai_host::diff_workspace_git_file(
            Path::new(&project.root_path),
            rel_path,
            status,
        )?)
    }

    pub fn stage_project_git_file(
        &self,
        project_id: &str,
        rel_path: &str,
        staged: bool,
    ) -> Result<(), StudioError> {
        let project = self.get_project(project_id)?;
        let clean =
            meerai_host::stage_workspace_git_file(Path::new(&project.root_path), rel_path, staged)?;
        self.emit(StudioEvent::WorkspaceChanged {
            project_id: project.id,
            paths: vec![clean],
        });
        Ok(())
    }

    pub fn commit_project_git_changes(
        &self,
        project_id: &str,
        message: &str,
        paths: Option<&[String]>,
    ) -> Result<Option<WorkspaceGitCommitReport>, StudioError> {
        let project = self.get_project(project_id)?;
        crate::commit::validate_commit_message(
            message,
            crate::commit::StudioCommitRule::RequireScopeAndTicket,
        )?;
        let report = meerai_host::commit_workspace_changes(
            Path::new(&project.root_path),
            message,
            paths,
            None,
        )?;
        if report.is_some() {
            self.emit(StudioEvent::WorkspaceChanged {
                project_id: project.id,
                paths: paths.map(|items| items.to_vec()).unwrap_or_default(),
            });
        }
        Ok(report)
    }
}
