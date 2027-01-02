use meerai_host::checkpoints::{
    CheckpointDiff, CheckpointDiffEntry, CheckpointDiffKind, CheckpointRestoreReport,
    CheckpointSummary,
};
use meerai_host::worktree::{WorktreeApplyReport, WorktreeDiff};
use meerai_protocol::checkpoints::{
    WorkspaceCheckpointDiffDto, WorkspaceCheckpointDiffEntryDto,
    WorkspaceCheckpointRestoreReportDto, WorkspaceCheckpointSummaryDto,
    WorkspaceWorktreeApplyReportDto, WorkspaceWorktreeDiffDto,
};

pub(super) fn map_checkpoint_summary(cp: CheckpointSummary) -> WorkspaceCheckpointSummaryDto {
    WorkspaceCheckpointSummaryDto {
        id: cp.id,
        label: cp.label,
        commit_oid: cp.commit_oid,
        tree_oid: cp.tree_oid,
        parent_id: cp.parent_id,
        created_at_ms: cp.created_at_ms,
        created_by: cp.created_by,
        reason: cp.reason,
        snapshot_id: cp.snapshot_id,
        tags: cp.tags,
        files_tracked: cp.files_tracked,
        files_changed: cp.files_changed,
    }
}

pub(super) fn map_checkpoint_diff_entry(
    entry: CheckpointDiffEntry,
) -> WorkspaceCheckpointDiffEntryDto {
    let kind = match entry.kind {
        CheckpointDiffKind::Added => "added",
        CheckpointDiffKind::Modified => "modified",
        CheckpointDiffKind::Deleted => "deleted",
        CheckpointDiffKind::TypeChanged => "type_changed",
    };
    WorkspaceCheckpointDiffEntryDto {
        path: entry.path,
        kind: kind.to_string(),
        added_lines: entry.added_lines,
        deleted_lines: entry.deleted_lines,
    }
}

pub(super) fn map_checkpoint_diff(diff: CheckpointDiff) -> WorkspaceCheckpointDiffDto {
    WorkspaceCheckpointDiffDto {
        from_ref: diff.from_ref,
        to_ref: diff.to_ref,
        files_changed: diff.files_changed,
        files: diff
            .files
            .into_iter()
            .map(map_checkpoint_diff_entry)
            .collect(),
        patch: diff.patch,
        patch_truncated: diff.patch_truncated,
    }
}

pub(super) fn map_checkpoint_restore(
    report: CheckpointRestoreReport,
) -> WorkspaceCheckpointRestoreReportDto {
    WorkspaceCheckpointRestoreReportDto {
        restored_to: map_checkpoint_summary(report.restored_to),
        safety_checkpoint: map_checkpoint_summary(report.safety_checkpoint),
        files_restored: report.files_restored,
        files_deleted: report.files_deleted,
        partial_paths: report.partial_paths,
        changed_paths: report.changed_paths,
    }
}

pub(super) fn map_worktree_diff(diff: WorktreeDiff) -> WorkspaceWorktreeDiffDto {
    WorkspaceWorktreeDiffDto {
        id: diff.id,
        path: diff.path,
        files_changed: diff.files_changed,
        files: diff
            .files
            .into_iter()
            .map(map_checkpoint_diff_entry)
            .collect(),
        patch: diff.patch,
        patch_truncated: diff.patch_truncated,
    }
}

pub(super) fn map_worktree_apply(report: WorktreeApplyReport) -> WorkspaceWorktreeApplyReportDto {
    WorkspaceWorktreeApplyReportDto {
        id: report.id,
        safety_checkpoint: map_checkpoint_summary(report.safety_checkpoint),
        applied_checkpoint: map_checkpoint_summary(report.applied_checkpoint),
        files_applied: report.files_applied,
        files_deleted: report.files_deleted,
        changed_paths: report.changed_paths,
        worktree_removed: report.worktree_removed,
    }
}

pub(super) fn map_git_change_entry(
    entry: meerai_host::FileChangeEntry,
) -> meerai_protocol::WorkspaceGitChangeEntryDto {
    meerai_protocol::WorkspaceGitChangeEntryDto {
        status: entry.status,
        path: entry.path,
        staged: entry.staged,
        unstaged: entry.unstaged,
    }
}

pub(super) fn map_git_file_diff(
    view: meerai_host::FileDiffView,
) -> meerai_protocol::WorkspaceGitFileDiffResponse {
    meerai_protocol::WorkspaceGitFileDiffResponse {
        path: view.path,
        status: view.status,
        additions: view.additions,
        deletions: view.deletions,
        rows: view
            .rows
            .into_iter()
            .map(|r| {
                let (kind, hunk_header) = match r.kind {
                    meerai_host::DiffRowKind::HunkHeader(h) => ("hunk_header", Some(h)),
                    meerai_host::DiffRowKind::Context => ("context", None),
                    meerai_host::DiffRowKind::Modified => ("modified", None),
                    meerai_host::DiffRowKind::Added => ("added", None),
                    meerai_host::DiffRowKind::Removed => ("removed", None),
                };
                meerai_protocol::WorkspaceGitDiffRowDto {
                    kind: kind.to_string(),
                    hunk_header,
                    left: r.left.map(|c| meerai_protocol::WorkspaceGitDiffCellDto {
                        line_no: c.line_no,
                        text: c.text,
                    }),
                    right: r.right.map(|c| meerai_protocol::WorkspaceGitDiffCellDto {
                        line_no: c.line_no,
                        text: c.text,
                    }),
                }
            })
            .collect(),
    }
}

pub(super) fn map_doc_proposal(
    prop: meerai_host::WorkspaceDocProposal,
) -> meerai_protocol::WorkspaceDocProposalResponse {
    meerai_protocol::WorkspaceDocProposalResponse {
        rel_path: prop.rel_path,
        base_sha256: prop.base_sha256,
        proposed_content: prop.proposed_content,
        diff_lines: prop
            .diff_lines
            .into_iter()
            .map(super::mapper::map_unified_line)
            .collect(),
        generated_by: prop.generated_by.as_str().to_string(),
    }
}
