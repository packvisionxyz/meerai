pub use meerai_host::{
    DiffCell, DiffRow, DiffRowKind, FileChangeEntry, FileDiffView, WorkspaceGitCommitReport,
};

use crate::board_store::normalize_optional_repo_alias;
use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioGitChangesReport {
    pub project_id: String,
    pub repo_alias: Option<String>,
    pub is_git_repo: bool,
    pub entries: Vec<FileChangeEntry>,
}

fn qualify_repo_event_path(repo_alias: Option<&str>, rel_path: String) -> String {
    match repo_alias {
        Some(alias) => format!("{alias}:{rel_path}"),
        None => rel_path,
    }
}

impl StudioEngine {
    pub fn list_project_git_changes(
        &self,
        project_id: &str,
    ) -> Result<StudioGitChangesReport, StudioError> {
        self.list_project_git_changes_in_repo(project_id, None)
    }

    pub fn list_project_git_changes_in_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
    ) -> Result<StudioGitChangesReport, StudioError> {
        let project = self.get_project(project_id)?;
        let normalized = normalize_optional_repo_alias(repo_alias)?;
        let root = self.resolve_project_root_for_repo(project_id, normalized.as_deref(), false)?;
        let report = meerai_host::list_workspace_git_changes(&root);
        Ok(StudioGitChangesReport {
            project_id: project.id,
            repo_alias: normalized,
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
        self.diff_project_git_file_in_repo(project_id, None, rel_path, status)
    }

    pub fn diff_project_git_file_in_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
        rel_path: &str,
        status: Option<&str>,
    ) -> Result<FileDiffView, StudioError> {
        let normalized = normalize_optional_repo_alias(repo_alias)?;
        let root = self.resolve_project_root_for_repo(project_id, normalized.as_deref(), false)?;
        Ok(meerai_host::diff_workspace_git_file(
            &root, rel_path, status,
        )?)
    }

    pub fn stage_project_git_file(
        &self,
        project_id: &str,
        rel_path: &str,
        staged: bool,
    ) -> Result<(), StudioError> {
        self.stage_project_git_file_in_repo(project_id, None, rel_path, staged)
    }

    pub fn stage_project_git_file_in_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
        rel_path: &str,
        staged: bool,
    ) -> Result<(), StudioError> {
        let project = self.get_project(project_id)?;
        let normalized = normalize_optional_repo_alias(repo_alias)?;
        let root = self.resolve_project_root_for_repo(project_id, normalized.as_deref(), true)?;
        let clean = meerai_host::stage_workspace_git_file(&root, rel_path, staged)?;
        self.emit(StudioEvent::WorkspaceChanged {
            project_id: project.id,
            paths: vec![qualify_repo_event_path(normalized.as_deref(), clean)],
        });
        Ok(())
    }

    pub fn commit_project_git_changes(
        &self,
        project_id: &str,
        message: &str,
        paths: Option<&[String]>,
    ) -> Result<Option<WorkspaceGitCommitReport>, StudioError> {
        self.commit_project_git_changes_in_repo(project_id, None, message, paths)
    }

    pub fn commit_project_git_changes_in_repo(
        &self,
        project_id: &str,
        repo_alias: Option<&str>,
        message: &str,
        paths: Option<&[String]>,
    ) -> Result<Option<WorkspaceGitCommitReport>, StudioError> {
        let project = self.get_project(project_id)?;
        let normalized = normalize_optional_repo_alias(repo_alias)?;
        let root = self.resolve_project_root_for_repo(project_id, normalized.as_deref(), true)?;
        crate::commit::validate_commit_message(
            message,
            crate::commit::StudioCommitRule::RequireScopeAndTicket,
        )?;
        let report = meerai_host::commit_workspace_changes(&root, message, paths, None)?;
        if report.is_some() {
            let changed_paths = paths
                .map(|items| {
                    items
                        .iter()
                        .map(|p| qualify_repo_event_path(normalized.as_deref(), p.clone()))
                        .collect()
                })
                .unwrap_or_default();
            self.emit(StudioEvent::WorkspaceChanged {
                project_id: project.id,
                paths: changed_paths,
            });
        }
        Ok(report)
    }
}
