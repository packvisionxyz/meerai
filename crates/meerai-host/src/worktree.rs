use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use git2::{
    BranchType, Delta, DiffFormat, DiffOptions, MergeFileInput, MergeFileOptions, Repository,
    Status, StatusOptions, WorktreeAddOptions, WorktreePruneOptions,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::checkpoints::{
    self, CheckpointCreateRequest, CheckpointDiffEntry, CheckpointDiffKind, CheckpointSummary,
    VcsResult, WorkspaceVcsError, ensure_no_symlink_ancestors, ensure_safe_rel_path,
    prune_empty_parents, truncate_patch,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeStatus {
    pub id: String,
    pub path: String,
    pub exists: bool,
    pub dirty: bool,
    pub changed_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeDiff {
    pub id: String,
    pub path: String,
    pub files_changed: usize,
    pub files: Vec<CheckpointDiffEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    pub patch_truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceWorktreeEligibility {
    pub is_git_repo: bool,
    pub has_head_commit: bool,
    pub workspace_dirty: bool,
    pub has_untracked_build_deps: bool,
}

impl WorkspaceWorktreeEligibility {
    pub fn can_use_worktree(self) -> bool {
        self.is_git_repo && self.has_head_commit
    }
}

pub fn probe_worktree_eligibility(root: &Path) -> WorkspaceWorktreeEligibility {
    let has_untracked_build_deps = [
        "node_modules",
        "target",
        ".venv",
        "venv",
        "vendor",
        ".gradle",
    ]
    .iter()
    .any(|dir| root.join(dir).is_dir());

    let Ok(repo) = Repository::discover(root) else {
        return WorkspaceWorktreeEligibility {
            is_git_repo: false,
            has_head_commit: false,
            workspace_dirty: false,
            has_untracked_build_deps,
        };
    };
    if repo.is_bare() {
        return WorkspaceWorktreeEligibility {
            is_git_repo: false,
            has_head_commit: false,
            workspace_dirty: false,
            has_untracked_build_deps,
        };
    }

    let has_head_commit = repo.head().and_then(|h| h.peel_to_commit()).is_ok();
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(false)
        .exclude_submodules(true);
    let workspace_dirty = repo
        .statuses(Some(&mut opts))
        .ok()
        .is_some_and(|statuses| {
            statuses.iter().any(|entry| {
                let status = entry.status();
                if status.is_empty() || status == Status::IGNORED || status == Status::CURRENT {
                    return false;
                }
                let path = entry.path().unwrap_or("");
                !path.starts_with(".meerai/") && path != ".meerai"
            })
        });

    WorkspaceWorktreeEligibility {
        is_git_repo: true,
        has_head_commit,
        workspace_dirty,
        has_untracked_build_deps,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeApplyReport {
    pub id: String,
    pub safety_checkpoint: CheckpointSummary,
    pub applied_checkpoint: CheckpointSummary,
    pub files_applied: usize,
    pub files_deleted: usize,
    pub changed_paths: Vec<String>,
    pub worktree_removed: bool,
}

fn worktree_lock(target: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let table = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = table
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Arc::clone(
        guard
            .entry(target.to_path_buf())
            .or_insert_with(|| Arc::new(Mutex::new(()))),
    )
}

fn worktree_name(agent_id: &str) -> String {
    let clean = !agent_id.is_empty()
        && agent_id != "."
        && agent_id != ".."
        && agent_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_');
    if clean {
        agent_id.to_string()
    } else {
        let safe_prefix: String = agent_id
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                    ch
                } else {
                    '_'
                }
            })
            .collect();
        let digest = Sha256::digest(agent_id.as_bytes());
        let mut suffix = String::with_capacity(12);
        for byte in &digest[..6] {
            use std::fmt::Write;
            let _ = write!(suffix, "{byte:02x}");
        }
        format!("{safe_prefix}_{suffix}")
    }
}

fn temp_worktree_branch_name(wt_name: &str) -> String {
    format!("meerai-wt-{wt_name}")
}

pub fn worktree_path(data_dir: &Path, agent_id: &str) -> PathBuf {
    data_dir.join("worktrees").join(worktree_name(agent_id))
}

fn prune_worktree_entry(repo: &Repository, wt_name: &str, temp_branch: &str) {
    if let Ok(wt) = repo.find_worktree(wt_name) {
        let mut prune_opts = WorktreePruneOptions::new();
        prune_opts.valid(true).working_tree(true).locked(true);
        let _ = wt.prune(Some(&mut prune_opts));
    }
    if let Ok(mut branch) = repo.find_branch(temp_branch, BranchType::Local) {
        let _ = branch.delete();
    }
}

pub fn ensure_agent_worktree(
    data_dir: &Path,
    workspace: &Path,
    agent_id: &str,
) -> VcsResult<PathBuf> {
    let repo = Repository::discover(workspace).map_err(|_| {
        WorkspaceVcsError::BadRequest(format!(
            "git_worktree isolation requires {} to be inside a git repository",
            workspace.display()
        ))
    })?;
    if repo.is_bare() {
        return Err(WorkspaceVcsError::BadRequest(format!(
            "git_worktree isolation requires {} to be inside a git repository",
            workspace.display()
        )));
    }

    let wt_name = worktree_name(agent_id);
    let temp_branch = temp_worktree_branch_name(&wt_name);
    let target = data_dir.join("worktrees").join(&wt_name);
    let lock = worktree_lock(&target);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    if target.join(".git").exists() {
        return Ok(target);
    }
    if target.exists() {
        fs::remove_dir_all(&target).map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    }

    prune_worktree_entry(&repo, &wt_name, &temp_branch);

    let head_commit = repo
        .head()
        .and_then(|h| h.peel_to_commit())
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    let head_oid = head_commit.id();
    let branch = repo
        .branch(&temp_branch, &head_commit, true)
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    let mut opts = WorktreeAddOptions::new();
    opts.reference(Some(branch.get()));
    let add_res = repo.worktree(&wt_name, &target, Some(&opts));
    drop(branch);
    if let Err(err) = add_res {
        prune_worktree_entry(&repo, &wt_name, &temp_branch);
        return Err(WorkspaceVcsError::Internal(anyhow::anyhow!(
            "failed to create git worktree at {}: {err}",
            target.display()
        )));
    }
    let wt_repo = Repository::open(&target).map_err(|err| {
        prune_worktree_entry(&repo, &wt_name, &temp_branch);
        WorkspaceVcsError::Internal(err.into())
    })?;
    wt_repo.set_head_detached(head_oid).map_err(|err| {
        prune_worktree_entry(&repo, &wt_name, &temp_branch);
        WorkspaceVcsError::Internal(err.into())
    })?;
    drop(wt_repo);
    if let Ok(mut temp) = repo.find_branch(&temp_branch, BranchType::Local) {
        let _ = temp.delete();
    }
    Ok(target)
}

pub fn is_worktree_dirty(data_dir: &Path, agent_id: &str) -> bool {
    let target = worktree_path(data_dir, agent_id);
    if !target.exists() {
        return false;
    }
    match parse_porcelain_changes(&target) {
        Ok(items) => !items.is_empty(),
        Err(_) => true,
    }
}

pub fn remove_agent_worktree(data_dir: &Path, workspace: &Path, agent_id: &str) {
    let wt_name = worktree_name(agent_id);
    let temp_branch = temp_worktree_branch_name(&wt_name);
    let target = data_dir.join("worktrees").join(&wt_name);
    let lock = worktree_lock(&target);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !target.exists() {
        if let Ok(repo) = Repository::discover(workspace) {
            prune_worktree_entry(&repo, &wt_name, &temp_branch);
        }
        return;
    }
    if let Ok(repo) = Repository::discover(workspace) {
        prune_worktree_entry(&repo, &wt_name, &temp_branch);
    }
    if target.exists() {
        let _ = fs::remove_dir_all(&target);
    }
}

pub fn inspect_worktree(data_dir: &Path, worktree_id: &str) -> WorktreeStatus {
    let target = worktree_path(data_dir, worktree_id);
    let path_str = target.to_string_lossy().to_string();
    if !target.exists() {
        return WorktreeStatus {
            id: worktree_id.to_string(),
            path: path_str,
            exists: false,
            dirty: false,
            changed_files: Vec::new(),
        };
    }
    match parse_porcelain_changes(&target) {
        Ok(items) => {
            let changed_files: Vec<String> = items.into_iter().map(|(p, _)| p).collect();
            let dirty = !changed_files.is_empty();
            WorktreeStatus {
                id: worktree_id.to_string(),
                path: path_str,
                exists: true,
                dirty,
                changed_files,
            }
        }
        Err(_) => WorktreeStatus {
            id: worktree_id.to_string(),
            path: path_str,
            exists: true,
            dirty: true,
            changed_files: Vec::new(),
        },
    }
}

pub fn diff_worktree(
    data_dir: &Path,
    worktree_id: &str,
    include_patch: bool,
) -> VcsResult<WorktreeDiff> {
    let target = worktree_path(data_dir, worktree_id);
    if !target.exists() {
        return Err(WorkspaceVcsError::NotFound(format!(
            "worktree '{worktree_id}' does not exist"
        )));
    }
    let lock = worktree_lock(&target);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    let changes = parse_porcelain_changes(&target)?;
    let numstats = worktree_numstat(&target)?;

    let files: Vec<CheckpointDiffEntry> = changes
        .iter()
        .map(|(rel, kind)| {
            let counts = numstats.get(rel).copied().or_else(|| {
                if *kind == CheckpointDiffKind::Added {
                    count_text_lines(&target.join(rel)).map(|lines| (lines, 0))
                } else {
                    None
                }
            });
            CheckpointDiffEntry {
                path: rel.clone(),
                kind: *kind,
                added_lines: counts.map(|(a, _)| a),
                deleted_lines: counts.map(|(_, d)| d),
            }
        })
        .collect();

    let (patch, patch_truncated) = if include_patch && !changes.is_empty() {
        let mut combined = String::new();
        if let Ok(tracked) = render_tracked_diff_patch(&target) {
            combined.push_str(&tracked);
        }
        for (rel, kind) in &changes {
            if *kind != CheckpointDiffKind::Added {
                continue;
            }
            if let Ok(text) = fs::read_to_string(target.join(rel)) {
                if !combined.is_empty() && !combined.ends_with('\n') {
                    combined.push('\n');
                }
                combined.push_str(&format!(
                    "diff --git a/{rel} b/{rel}\nnew file mode 100644\n--- /dev/null\n+++ b/{rel}\n"
                ));
                let lines: Vec<&str> = text.lines().collect();
                if !lines.is_empty() {
                    combined.push_str(&format!("@@ -0,0 +1,{} @@\n", lines.len()));
                    for line in lines {
                        combined.push('+');
                        combined.push_str(line);
                        combined.push('\n');
                    }
                }
            }
        }
        let (text, truncated) = truncate_patch(&combined);
        (Some(text), truncated)
    } else {
        (None, false)
    };

    Ok(WorktreeDiff {
        id: worktree_id.to_string(),
        path: target.to_string_lossy().to_string(),
        files_changed: files.len(),
        files,
        patch,
        patch_truncated,
    })
}

pub fn apply_worktree_to_workspace(
    data_dir: &Path,
    workspace: &Path,
    worktree_id: &str,
    actor: &str,
    remove_after: bool,
) -> VcsResult<WorktreeApplyReport> {
    let target = worktree_path(data_dir, worktree_id);
    if !target.exists() {
        return Err(WorkspaceVcsError::NotFound(format!(
            "worktree '{worktree_id}' does not exist"
        )));
    }
    let ws_canon = fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    if !ws_canon.is_dir() {
        return Err(WorkspaceVcsError::BadRequest(format!(
            "workspace directory '{}' does not exist",
            workspace.display()
        )));
    }

    let lock = worktree_lock(&target);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    let changes = parse_porcelain_changes(&target)?;
    if changes.is_empty() {
        return Err(WorkspaceVcsError::BadRequest(format!(
            "worktree '{worktree_id}' has no changes to apply"
        )));
    }
    for (rel, _) in &changes {
        ensure_safe_rel_path(rel)?;
    }

    let ws_dirty: HashSet<String> = parse_porcelain_changes(&ws_canon)?
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let overlapping: Vec<String> = changes
        .iter()
        .map(|(p, _)| p)
        .filter(|p| ws_dirty.contains(*p))
        .cloned()
        .collect();
    if !overlapping.is_empty() {
        return Err(WorkspaceVcsError::Conflict(format!(
            "workspace has uncommitted changes overlapping worktree '{worktree_id}': {}",
            overlapping.join(", ")
        )));
    }

    let ws_repo = open_repo(&ws_canon)?;
    let wt_repo = open_repo(&target)?;
    let ws_head_tree = ws_repo.head().ok().and_then(|h| h.peel_to_tree().ok());
    let wt_base_tree = wt_repo.head().ok().and_then(|h| h.peel_to_tree().ok());

    enum PreparedApplyOp {
        CopyFromWorktree { rel: String },
        WriteMerged { rel: String, bytes: Vec<u8> },
        Delete { rel: String },
        Skip,
    }

    let mut ops = Vec::with_capacity(changes.len());
    let mut conflicts = Vec::new();
    for (rel, kind) in &changes {
        let rel_path = Path::new(rel);
        let base_oid = wt_base_tree
            .as_ref()
            .and_then(|t| t.get_path(rel_path).ok())
            .map(|e| e.id());
        let ws_oid = ws_head_tree
            .as_ref()
            .and_then(|t| t.get_path(rel_path).ok())
            .map(|e| e.id());

        if base_oid == ws_oid {
            if *kind == CheckpointDiffKind::Deleted {
                ops.push(PreparedApplyOp::Delete { rel: rel.clone() });
            } else {
                ops.push(PreparedApplyOp::CopyFromWorktree { rel: rel.clone() });
            }
            continue;
        }

        if *kind == CheckpointDiffKind::Deleted {
            if ws_oid.is_none() {
                ops.push(PreparedApplyOp::Skip);
            } else {
                conflicts.push(format!("{rel} (deleted in worktree, modified on main)"));
            }
            continue;
        }

        let src = target.join(rel);
        let dst = ws_canon.join(rel);
        let src_is_symlink = fs::symlink_metadata(&src)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let dst_is_symlink = fs::symlink_metadata(&dst)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        if src_is_symlink || dst_is_symlink {
            conflicts.push(format!(
                "{rel} (symlink modified on both main and worktree)"
            ));
            continue;
        }

        let wt_bytes = fs::read(&src).map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        let ws_bytes = if dst.is_file() {
            fs::read(&dst).map_err(|err| WorkspaceVcsError::Internal(err.into()))?
        } else {
            Vec::new()
        };
        if wt_bytes == ws_bytes {
            ops.push(PreparedApplyOp::Skip);
            continue;
        }
        let base_bytes = base_oid
            .and_then(|oid| wt_repo.find_blob(oid).ok())
            .map(|b| b.content().to_vec())
            .unwrap_or_default();
        if base_bytes.contains(&0u8) || ws_bytes.contains(&0u8) || wt_bytes.contains(&0u8) {
            conflicts.push(format!(
                "{rel} (binary file modified on both main and worktree)"
            ));
            continue;
        }

        let mut base_input = MergeFileInput::new();
        base_input.content(&base_bytes);
        let mut ours_input = MergeFileInput::new();
        ours_input.content(&ws_bytes);
        let mut theirs_input = MergeFileInput::new();
        theirs_input.content(&wt_bytes);
        let mut merge_opts = MergeFileOptions::new();
        let merged = git2::merge_file(
            &base_input,
            &ours_input,
            &theirs_input,
            Some(&mut merge_opts),
        )
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        if merged.is_automergeable() {
            ops.push(PreparedApplyOp::WriteMerged {
                rel: rel.clone(),
                bytes: merged.content().to_vec(),
            });
        } else {
            conflicts.push(format!("{rel} (conflicting edits on main and worktree)"));
        }
    }
    if !conflicts.is_empty() {
        return Err(WorkspaceVcsError::Conflict(format!(
            "worktree '{worktree_id}' conflicts with changes committed since it branched: {}",
            conflicts.join("; ")
        )));
    }

    let safety_checkpoint = checkpoints::create_checkpoint(
        &ws_canon,
        Some(data_dir),
        CheckpointCreateRequest {
            label: format!("auto-pre-apply-worktree ({worktree_id})"),
            created_by: actor.to_string(),
            reason: Some(format!(
                "auto safety checkpoint before applying worktree '{worktree_id}'"
            )),
            snapshot_id: None,
            tags: vec!["pre-apply".to_string(), "worktree".to_string()],
        },
    )?;

    let mut files_applied = 0usize;
    let mut files_deleted = 0usize;
    let mut changed_paths = Vec::with_capacity(ops.len());
    for op in ops {
        match op {
            PreparedApplyOp::Skip => {}
            PreparedApplyOp::Delete { rel } => {
                ensure_no_symlink_ancestors(&ws_canon, &rel)?;
                let dst = ws_canon.join(&rel);
                changed_paths.push(rel);
                match fs::symlink_metadata(&dst) {
                    Ok(meta) => {
                        if meta.file_type().is_symlink() || !meta.is_dir() {
                            fs::remove_file(&dst)
                                .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                        } else {
                            fs::remove_dir_all(&dst)
                                .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                        }
                        prune_empty_parents(&ws_canon, dst.parent());
                        files_deleted += 1;
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                    Err(err) => return Err(WorkspaceVcsError::Internal(err.into())),
                }
            }
            PreparedApplyOp::CopyFromWorktree { rel } => {
                ensure_no_symlink_ancestors(&ws_canon, &rel)?;
                let src = target.join(&rel);
                let dst = ws_canon.join(&rel);
                changed_paths.push(rel);
                let meta = fs::symlink_metadata(&src)
                    .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                }
                if meta.file_type().is_symlink() {
                    #[cfg(unix)]
                    {
                        if dst.exists() || fs::symlink_metadata(&dst).is_ok() {
                            let _ = fs::remove_file(&dst);
                        }
                        let link_target = fs::read_link(&src)
                            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                        std::os::unix::fs::symlink(link_target, &dst)
                            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                    }
                    #[cfg(not(unix))]
                    {
                        fs::copy(&src, &dst)
                            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                    }
                } else {
                    fs::copy(&src, &dst).map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                }
                files_applied += 1;
            }
            PreparedApplyOp::WriteMerged { rel, bytes } => {
                ensure_no_symlink_ancestors(&ws_canon, &rel)?;
                let dst = ws_canon.join(&rel);
                changed_paths.push(rel);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                }
                fs::write(&dst, &bytes).map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                files_applied += 1;
            }
        }
    }

    let applied_checkpoint = checkpoints::create_checkpoint(
        &ws_canon,
        Some(data_dir),
        CheckpointCreateRequest {
            label: format!("applied worktree ({worktree_id})"),
            created_by: actor.to_string(),
            reason: Some(format!(
                "applied {} change(s) from worktree '{worktree_id}'",
                changed_paths.len()
            )),
            snapshot_id: None,
            tags: vec!["worktree-apply".to_string()],
        },
    )?;

    drop(_guard);

    if remove_after {
        remove_agent_worktree(data_dir, &ws_canon, worktree_id);
    }

    Ok(WorktreeApplyReport {
        id: worktree_id.to_string(),
        safety_checkpoint,
        applied_checkpoint,
        files_applied,
        files_deleted,
        changed_paths,
        worktree_removed: remove_after,
    })
}

fn open_repo(repo_path: &Path) -> VcsResult<Repository> {
    Repository::open(repo_path)
        .or_else(|_| Repository::discover(repo_path))
        .map_err(|err| {
            WorkspaceVcsError::Internal(anyhow::anyhow!(
                "failed to open git repository at {}: {err}",
                repo_path.display()
            ))
        })
}

fn parse_porcelain_changes(repo_path: &Path) -> VcsResult<Vec<(String, CheckpointDiffKind)>> {
    let repo = open_repo(repo_path)?;
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .exclude_submodules(true)
        .renames_head_to_index(false)
        .renames_index_to_workdir(false);
    let statuses = repo.statuses(Some(&mut opts)).map_err(|err| {
        WorkspaceVcsError::Internal(anyhow::anyhow!(
            "git2 status failed in {}: {err}",
            repo_path.display()
        ))
    })?;
    let mut entries = Vec::new();
    for entry in statuses.iter() {
        let status = entry.status();
        let Ok(rel) = entry.path().map(ToOwned::to_owned) else {
            continue;
        };
        if rel.is_empty() || status == Status::CURRENT || status.contains(Status::IGNORED) {
            continue;
        }
        let kind = if status.intersects(Status::INDEX_DELETED | Status::WT_DELETED) {
            CheckpointDiffKind::Deleted
        } else if status.intersects(Status::INDEX_TYPECHANGE | Status::WT_TYPECHANGE) {
            CheckpointDiffKind::TypeChanged
        } else if status.intersects(Status::INDEX_NEW | Status::WT_NEW) {
            CheckpointDiffKind::Added
        } else {
            CheckpointDiffKind::Modified
        };
        entries.push((rel, kind));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.dedup_by(|a, b| a.0 == b.0);
    Ok(entries)
}

fn head_tree_diff<'a>(repo: &'a Repository) -> VcsResult<git2::Diff<'a>> {
    let head_tree = repo.head().ok().and_then(|h| h.peel_to_tree().ok());
    let mut opts = DiffOptions::new();
    opts.include_untracked(false).ignore_submodules(true);
    repo.diff_tree_to_workdir_with_index(head_tree.as_ref(), Some(&mut opts))
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))
}

fn worktree_numstat(repo_path: &Path) -> VcsResult<HashMap<String, (u64, u64)>> {
    let repo = open_repo(repo_path)?;
    let diff = head_tree_diff(&repo)?;
    let mut stats: HashMap<String, (u64, u64)> = HashMap::new();
    for delta in diff.deltas() {
        if let Some(p) = delta.new_file().path().or_else(|| delta.old_file().path()) {
            stats
                .entry(p.to_string_lossy().into_owned())
                .or_insert((0, 0));
        }
    }
    let _ = diff.foreach(
        &mut |_, _| true,
        None,
        None,
        Some(&mut |delta, _, line| {
            let Some(p) = delta.new_file().path().or_else(|| delta.old_file().path()) else {
                return true;
            };
            let entry = stats
                .entry(p.to_string_lossy().into_owned())
                .or_insert((0, 0));
            match line.origin() {
                '+' => entry.0 += 1,
                '-' => entry.1 += 1,
                _ => {}
            }
            true
        }),
    );
    Ok(stats)
}

fn render_tracked_diff_patch(repo_path: &Path) -> VcsResult<String> {
    let repo = open_repo(repo_path)?;
    let diff = head_tree_diff(&repo)?;
    let mut out = String::new();
    let _ = diff.print(DiffFormat::Patch, |delta, _, line| {
        if matches!(delta.status(), Delta::Untracked | Delta::Ignored) {
            return true;
        }
        let origin = line.origin();
        if matches!(origin, '+' | '-' | ' ') {
            out.push(origin);
        }
        out.push_str(&String::from_utf8_lossy(line.content()));
        true
    });
    Ok(out)
}

fn count_text_lines(path: &Path) -> Option<u64> {
    let bytes = fs::read(path).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).lines().count() as u64)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use tempfile::TempDir;

    use super::*;

    fn init_git_repo(dir: &Path) {
        let ok = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        ok(&["init"]);
        fs::write(dir.join("README.md"), "hello\n").unwrap();
        fs::write(dir.join("remove_me.txt"), "bye\n").unwrap();
        ok(&["add", "README.md", "remove_me.txt"]);
        ok(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-m",
            "init",
        ]);
    }

    #[test]
    fn creates_reuses_and_removes_agent_worktree() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("repo");
        let data_dir = dir.path().join("hub-data");
        fs::create_dir_all(&ws).unwrap();
        init_git_repo(&ws);

        let wt1 = ensure_agent_worktree(&data_dir, &ws, "worker-1").unwrap();
        assert!(wt1.join(".git").exists());
        assert!(wt1.join("README.md").exists());
        assert_ne!(wt1.canonicalize().unwrap(), ws.canonicalize().unwrap());

        let wt2 = ensure_agent_worktree(&data_dir, &ws, "worker-1").unwrap();
        assert_eq!(wt1, wt2);

        remove_agent_worktree(&data_dir, &ws, "worker-1");
        assert!(!wt1.exists());
    }

    #[test]
    fn non_git_workspace_rejects_git_worktree_isolation() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("plain-dir");
        let data_dir = dir.path().join("hub-data");
        fs::create_dir_all(&ws).unwrap();

        let err = ensure_agent_worktree(&data_dir, &ws, "worker-2").unwrap_err();
        assert!(matches!(err, WorkspaceVcsError::BadRequest(_)));
    }

    #[test]
    fn worktree_path_avoids_collisions_and_concurrent_ensure_is_safe() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("hub-data");
        assert_ne!(
            worktree_path(&data_dir, "a/b"),
            worktree_path(&data_dir, "a:b")
        );
        assert_ne!(
            worktree_path(&data_dir, ".."),
            data_dir.join("worktrees").join("..")
        );

        let ws = dir.path().join("repo");
        fs::create_dir_all(&ws).unwrap();
        init_git_repo(&ws);
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let d = data_dir.clone();
                let w = ws.clone();
                std::thread::spawn(move || ensure_agent_worktree(&d, &w, "worker-race").unwrap())
            })
            .collect();
        let paths: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        for p in &paths {
            assert_eq!(p, &paths[0]);
            assert!(p.join(".git").exists());
        }
    }

    #[test]
    fn inspect_diff_and_apply_worktree_with_safety_checkpoint() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("repo");
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&ws).unwrap();
        init_git_repo(&ws);

        let wt = ensure_agent_worktree(&data_dir, &ws, "worker-apply").unwrap();
        fs::write(wt.join("README.md"), "updated from wt\n").unwrap();
        fs::write(wt.join("new_file.txt"), "brand new\n").unwrap();
        fs::remove_file(wt.join("remove_me.txt")).unwrap();

        let status = inspect_worktree(&data_dir, "worker-apply");
        assert!(status.exists);
        assert!(status.dirty);
        assert_eq!(
            status.changed_files,
            vec!["README.md", "new_file.txt", "remove_me.txt"]
        );

        let diff = diff_worktree(&data_dir, "worker-apply", true).unwrap();
        assert_eq!(diff.files_changed, 3);
        let patch = diff.patch.unwrap();
        assert!(patch.contains("+updated from wt"));
        assert!(patch.contains("+brand new"));

        let report =
            apply_worktree_to_workspace(&data_dir, &ws, "worker-apply", "operator", true).unwrap();
        assert_eq!(report.files_applied, 2);
        assert_eq!(report.files_deleted, 1);
        assert!(report.worktree_removed);
        assert!(!wt.exists());
        assert_eq!(
            fs::read_to_string(ws.join("README.md")).unwrap(),
            "updated from wt\n"
        );
        assert_eq!(
            fs::read_to_string(ws.join("new_file.txt")).unwrap(),
            "brand new\n"
        );
        assert!(!ws.join("remove_me.txt").exists());
        assert!(
            report
                .safety_checkpoint
                .tags
                .contains(&"pre-apply".to_string())
        );
        assert!(
            report
                .applied_checkpoint
                .tags
                .contains(&"worktree-apply".to_string())
        );
    }

    #[test]
    fn apply_worktree_conflicts_on_overlapping_workspace_edits() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("repo");
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&ws).unwrap();
        init_git_repo(&ws);

        let wt = ensure_agent_worktree(&data_dir, &ws, "worker-conflict").unwrap();
        fs::write(wt.join("README.md"), "wt edit\n").unwrap();
        fs::write(ws.join("README.md"), "ws edit\n").unwrap();

        let err = apply_worktree_to_workspace(&data_dir, &ws, "worker-conflict", "operator", false)
            .unwrap_err();
        assert!(matches!(err, WorkspaceVcsError::Conflict(_)));
        assert_eq!(
            fs::read_to_string(ws.join("README.md")).unwrap(),
            "ws edit\n"
        );
    }

    fn commit_ws_file(ws: &Path, rel: &str, content: &str, msg: &str) {
        fs::write(ws.join(rel), content).unwrap();
        let repo = Repository::open(ws).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new(rel)).unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let parent = repo.head().unwrap().peel_to_commit().unwrap();
        let sig = git2::Signature::now("Test", "test@example.com").unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, msg, &tree, &[&parent])
            .unwrap();
    }

    #[test]
    fn apply_worktree_three_way_merges_non_overlapping_committed_edits() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("repo");
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&ws).unwrap();
        init_git_repo(&ws);

        let base = "line1\nline2\nline3\nline4\nline5\nline6\nline7\nline8\n";
        commit_ws_file(&ws, "shared.txt", base, "add shared");

        let wt = ensure_agent_worktree(&data_dir, &ws, "worker-merge-ok").unwrap();
        commit_ws_file(
            &ws,
            "shared.txt",
            "line1-main\nline2\nline3\nline4\nline5\nline6\nline7\nline8\n",
            "ticket A top edit",
        );
        fs::write(
            wt.join("shared.txt"),
            "line1\nline2\nline3\nline4\nline5\nline6\nline7\nline8-wt\n",
        )
        .unwrap();

        let report =
            apply_worktree_to_workspace(&data_dir, &ws, "worker-merge-ok", "operator", true)
                .unwrap();
        assert_eq!(report.files_applied, 1);
        assert_eq!(
            fs::read_to_string(ws.join("shared.txt")).unwrap(),
            "line1-main\nline2\nline3\nline4\nline5\nline6\nline7\nline8-wt\n"
        );
    }

    #[test]
    fn apply_worktree_rejects_conflicting_committed_edits_without_overwriting() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("repo");
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&ws).unwrap();
        init_git_repo(&ws);

        let wt = ensure_agent_worktree(&data_dir, &ws, "worker-merge-conflict").unwrap();
        commit_ws_file(&ws, "README.md", "ticket A line 1\n", "ticket A edit");
        fs::write(wt.join("README.md"), "ticket B line 1\n").unwrap();

        let err = apply_worktree_to_workspace(
            &data_dir,
            &ws,
            "worker-merge-conflict",
            "operator",
            false,
        )
        .unwrap_err();
        assert!(matches!(err, WorkspaceVcsError::Conflict(_)));
        assert_eq!(
            fs::read_to_string(ws.join("README.md")).unwrap(),
            "ticket A line 1\n"
        );
    }

    #[test]
    fn apply_worktree_rejects_delete_vs_modify_committed_conflict() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path().join("repo");
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&ws).unwrap();
        init_git_repo(&ws);

        let wt = ensure_agent_worktree(&data_dir, &ws, "worker-del-conflict").unwrap();
        commit_ws_file(&ws, "remove_me.txt", "kept and edited\n", "modify on main");
        fs::remove_file(wt.join("remove_me.txt")).unwrap();

        let err = apply_worktree_to_workspace(
            &data_dir,
            &ws,
            "worker-del-conflict",
            "operator",
            false,
        )
        .unwrap_err();
        assert!(matches!(err, WorkspaceVcsError::Conflict(_)));
        assert_eq!(
            fs::read_to_string(ws.join("remove_me.txt")).unwrap(),
            "kept and edited\n"
        );
    }

    #[test]
    fn probe_worktree_eligibility_classifies_workspace_states() {
        let dir = TempDir::new().unwrap();
        let non_git = dir.path().join("non-git");
        fs::create_dir_all(non_git.join("node_modules")).unwrap();
        let non_git_probe = probe_worktree_eligibility(&non_git);
        assert!(!non_git_probe.is_git_repo);
        assert!(!non_git_probe.has_head_commit);
        assert!(!non_git_probe.workspace_dirty);
        assert!(non_git_probe.has_untracked_build_deps);
        assert!(!non_git_probe.can_use_worktree());

        let unborn = dir.path().join("unborn");
        fs::create_dir_all(&unborn).unwrap();
        Repository::init(&unborn).unwrap();
        let unborn_probe = probe_worktree_eligibility(&unborn);
        assert!(unborn_probe.is_git_repo);
        assert!(!unborn_probe.has_head_commit);
        assert!(!unborn_probe.can_use_worktree());

        let clean = dir.path().join("clean");
        fs::create_dir_all(&clean).unwrap();
        init_git_repo(&clean);
        let clean_probe = probe_worktree_eligibility(&clean);
        assert!(clean_probe.is_git_repo);
        assert!(clean_probe.has_head_commit);
        assert!(!clean_probe.workspace_dirty);
        assert!(!clean_probe.has_untracked_build_deps);
        assert!(clean_probe.can_use_worktree());

        fs::create_dir_all(clean.join(".meerai")).unwrap();
        fs::write(clean.join(".meerai/plan.json"), "{}\n").unwrap();
        let meerai_only_probe = probe_worktree_eligibility(&clean);
        assert!(!meerai_only_probe.workspace_dirty);

        fs::write(clean.join("dirty.txt"), "changed\n").unwrap();
        let dirty_probe = probe_worktree_eligibility(&clean);
        assert!(dirty_probe.workspace_dirty);
        assert!(dirty_probe.can_use_worktree());
    }
}
