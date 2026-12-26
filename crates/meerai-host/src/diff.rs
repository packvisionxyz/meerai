use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path};

use git2::{
    Index, IndexAddOption, IndexEntry, IndexTime, Repository, Signature, Sort, Status,
    StatusOptions,
};
use serde::{Deserialize, Serialize};
use similar::{DiffOp, TextDiff};

use crate::checkpoints::{VcsResult, WorkspaceVcsError};
use crate::git_init::WorkspaceGitAuthor;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceGitCommitReport {
    pub commit_oid: String,
    pub short_oid: String,
    pub message: String,
    pub files_committed: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceGitChangesReport {
    pub workspace_root: String,
    pub is_git_repo: bool,
    pub entries: Vec<FileChangeEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceTicketCommit {
    pub sha: String,
    pub short_sha: String,
    pub summary: String,
    pub committed_at_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceCommitLookup {
    by_ticket_key: HashMap<String, Vec<WorkspaceTicketCommit>>,
}

impl WorkspaceCommitLookup {
    pub fn commits_for(&self, ticket_key: &str) -> Vec<WorkspaceTicketCommit> {
        let normalized_key = ticket_key.trim().to_ascii_uppercase();
        if normalized_key.is_empty() {
            return Vec::new();
        }
        self.by_ticket_key
            .get(&normalized_key)
            .cloned()
            .unwrap_or_default()
    }
}

fn is_ticket_key(raw: &str) -> bool {
    let Some((prefix, digits)) = raw.split_once('-') else {
        return false;
    };
    (2..=10).contains(&prefix.len())
        && prefix.bytes().all(|b| b.is_ascii_uppercase())
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
}

pub fn extract_ticket_keys_from_message(message: &str) -> Vec<String> {
    let bytes = message.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let is_start = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if is_start && bytes[i].is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'-' {
                i += 1;
                let digits_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let is_end = i == bytes.len() || !bytes[i].is_ascii_alphanumeric();
                if i > digits_start && is_end {
                    let candidate = message[start..i].to_ascii_uppercase();
                    if is_ticket_key(&candidate) && !out.contains(&candidate) {
                        out.push(candidate);
                    }
                    continue;
                }
            }
            continue;
        }
        i += 1;
    }
    out
}

pub fn scan_workspace_ticket_commits(
    workspace_root: &Path,
    max_commits: usize,
) -> WorkspaceCommitLookup {
    if !workspace_root.join(".git").exists() {
        return WorkspaceCommitLookup::default();
    }
    let Ok(repo) = Repository::open(workspace_root) else {
        return WorkspaceCommitLookup::default();
    };
    let Ok(mut revwalk) = repo.revwalk() else {
        return WorkspaceCommitLookup::default();
    };
    if revwalk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME).is_err() || revwalk.push_head().is_err()
    {
        return WorkspaceCommitLookup::default();
    }
    let mut lookup = WorkspaceCommitLookup::default();
    for oid_res in revwalk.take(max_commits) {
        let Ok(oid) = oid_res else {
            continue;
        };
        let Ok(commit) = repo.find_commit(oid) else {
            continue;
        };
        let Ok(message) = commit.message() else {
            continue;
        };
        let keys = extract_ticket_keys_from_message(message);
        if keys.is_empty() {
            continue;
        }
        let sha = oid.to_string();
        let short_sha = sha[..7.min(sha.len())].to_string();
        let summary = commit
            .summary()
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_string();
        let entry = WorkspaceTicketCommit {
            sha,
            short_sha,
            summary,
            committed_at_ms: commit.time().seconds() * 1000,
        };
        for key in keys {
            lookup.by_ticket_key.entry(key).or_default().push(entry.clone());
        }
    }
    lookup
}

pub fn is_git_repo(root: &Path) -> bool {
    if root.join(".git").exists() {
        return true;
    }
    Repository::discover(root).is_ok_and(|repo| !repo.is_bare())
}

pub fn validate_safe_git_rel_path(rel_path: &str) -> VcsResult<String> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(WorkspaceVcsError::BadRequest(
            "invalid relative path".to_string(),
        ));
    }
    let (left, right) = trimmed.split_once(" -> ").unwrap_or((trimmed, trimmed));
    for part in [left, right] {
        let p = Path::new(part);
        if p.is_absolute()
            || p.components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(WorkspaceVcsError::BadRequest(format!(
                "path escapes workspace root: {trimmed}"
            )));
        }
    }
    Ok(trimmed.to_string())
}

pub fn list_workspace_git_changes(workspace_root: &Path) -> WorkspaceGitChangesReport {
    let git_repo = is_git_repo(workspace_root);
    let entries = if git_repo {
        list_git_changes(workspace_root)
    } else {
        Vec::new()
    };
    WorkspaceGitChangesReport {
        workspace_root: workspace_root.to_string_lossy().to_string(),
        is_git_repo: git_repo,
        entries,
    }
}

pub fn diff_workspace_git_file(
    workspace_root: &Path,
    rel_path: &str,
    status: Option<&str>,
) -> VcsResult<FileDiffView> {
    let clean = validate_safe_git_rel_path(rel_path)?;
    Ok(build_file_diff(
        workspace_root,
        &clean,
        status.unwrap_or("M"),
    ))
}

pub fn stage_workspace_git_file(
    workspace_root: &Path,
    rel_path: &str,
    staged: bool,
) -> VcsResult<String> {
    let clean = validate_safe_git_rel_path(rel_path)?;
    let res = if staged {
        stage_file(workspace_root, &clean)
    } else {
        unstage_file(workspace_root, &clean)
    };
    res.map_err(WorkspaceVcsError::BadRequest)?;
    Ok(clean)
}

fn trim_non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn resolve_commit_signature(
    repo: &Repository,
    author: Option<&WorkspaceGitAuthor>,
) -> VcsResult<Signature<'static>> {
    let snapshot_author = repo
        .config()
        .ok()
        .and_then(|mut c| c.snapshot().ok())
        .map(|s| {
            (
                s.get_string("user.name")
                    .ok()
                    .and_then(|v| trim_non_empty(Some(&v))),
                s.get_string("user.email")
                    .ok()
                    .and_then(|v| trim_non_empty(Some(&v))),
            )
        });
    let name = author
        .and_then(|a| trim_non_empty(a.name.as_deref()))
        .or_else(|| snapshot_author.as_ref().and_then(|(n, _)| n.clone()))
        .unwrap_or_else(|| "Meerai Studio".to_string());
    let email = author
        .and_then(|a| trim_non_empty(a.email.as_deref()))
        .or_else(|| snapshot_author.as_ref().and_then(|(_, e)| e.clone()))
        .unwrap_or_else(|| "studio@meerai.local".to_string());
    Signature::now(&name, &email).map_err(|err| WorkspaceVcsError::Internal(err.into()))
}

fn make_index_entry(path: &str, oid: git2::Oid, mode: u32, file_size: u32) -> IndexEntry {
    IndexEntry {
        ctime: IndexTime::new(0, 0),
        mtime: IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size,
        id: oid,
        flags: 0,
        flags_extended: 0,
        path: path.as_bytes().to_vec(),
    }
}

pub fn commit_workspace_changes(
    workspace_root: &Path,
    message: &str,
    paths: Option<&[String]>,
    author: Option<&WorkspaceGitAuthor>,
) -> VcsResult<Option<WorkspaceGitCommitReport>> {
    let trimmed_msg = message.trim();
    if trimmed_msg.is_empty() {
        return Err(WorkspaceVcsError::BadRequest(
            "commit message must not be empty".to_string(),
        ));
    }
    let repo = Repository::discover(workspace_root).map_err(|_| {
        WorkspaceVcsError::BadRequest(format!(
            "git commit requires {} to be inside a git repository",
            workspace_root.display()
        ))
    })?;
    if repo.is_bare() {
        return Err(WorkspaceVcsError::BadRequest(format!(
            "git commit requires {} to be inside a git repository",
            workspace_root.display()
        )));
    }
    let workdir = repo
        .workdir()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| workspace_root.to_path_buf());
    let sig = resolve_commit_signature(&repo, author)?;
    let head_commit = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    let head_tree = head_commit.as_ref().and_then(|c| c.tree().ok());

    if let Some(raw_paths) = paths {
        // Seed an isolated in-memory index from HEAD so unrelated staged files stay out of this commit.
        let mut commit_index =
            Index::new().map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        if let Some(tree) = head_tree.as_ref() {
            commit_index
                .read_tree(tree)
                .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        }
        let mut real_index = repo
            .index()
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;

        let mut seen = HashSet::new();
        for raw in raw_paths {
            let clean = validate_safe_git_rel_path(raw)?;
            let normalized = clean.replace('\\', "/");
            if !seen.insert(normalized.clone()) {
                continue;
            }
            let rel = Path::new(&normalized);
            let tracked_in_head = head_tree
                .as_ref()
                .is_some_and(|tree| tree.get_path(rel).is_ok());
            let full = workdir.join(rel);
            match fs::symlink_metadata(&full) {
                Ok(meta) => {
                    if !tracked_in_head && repo.status_should_ignore(rel).unwrap_or(false) {
                        continue;
                    }
                    if meta.file_type().is_symlink() {
                        let target = fs::read_link(&full)
                            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                        #[cfg(unix)]
                        let bytes = {
                            use std::os::unix::ffi::OsStrExt;
                            target.as_os_str().as_bytes().to_vec()
                        };
                        #[cfg(not(unix))]
                        let bytes = target.to_string_lossy().into_bytes();
                        let oid = repo
                            .blob(&bytes)
                            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                        let entry =
                            make_index_entry(&normalized, oid, 0o120000, bytes.len() as u32);
                        commit_index
                            .add(&entry)
                            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                        let _ = real_index.add_path(rel);
                    } else if meta.is_file() {
                        let oid = repo
                            .blob_path(&full)
                            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                        #[cfg(unix)]
                        let mode = {
                            use std::os::unix::fs::PermissionsExt;
                            if meta.permissions().mode() & 0o111 != 0 {
                                0o100755
                            } else {
                                0o100644
                            }
                        };
                        #[cfg(not(unix))]
                        let mode = 0o100644;
                        let entry = make_index_entry(&normalized, oid, mode, meta.len() as u32);
                        commit_index
                            .add(&entry)
                            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                        let _ = real_index.add_path(rel);
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    let _ = commit_index.remove_path(rel);
                    let _ = real_index.remove_path(rel);
                }
                Err(err) => return Err(WorkspaceVcsError::Internal(err.into())),
            }
        }

        let tree_id = commit_index
            .write_tree_to(&repo)
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        if head_tree.as_ref().map(|t| t.id()) == Some(tree_id) {
            return Ok(None);
        }
        let new_tree = repo
            .find_tree(tree_id)
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        let diff = repo
            .diff_tree_to_tree(head_tree.as_ref(), Some(&new_tree), None)
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        let files_committed = diff.deltas().len();
        if files_committed == 0 {
            return Ok(None);
        }
        let parent_refs: Vec<&git2::Commit<'_>> = head_commit.iter().collect();
        let commit_oid = repo
            .commit(
                Some("HEAD"),
                &sig,
                &sig,
                trimmed_msg,
                &new_tree,
                &parent_refs,
            )
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        let _ = real_index.write();
        let oid_str = commit_oid.to_string();
        let short_oid = oid_str.chars().take(7).collect();
        return Ok(Some(WorkspaceGitCommitReport {
            commit_oid: oid_str,
            short_oid,
            message: trimmed_msg.to_string(),
            files_committed,
        }));
    }

    let mut index = repo
        .index()
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    let mut tree_id = index
        .write_tree()
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    if head_tree.as_ref().map(|t| t.id()) == Some(tree_id) {
        let mut opts = StatusOptions::new();
        opts.include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_ignored(false)
            .exclude_submodules(true);
        let statuses = repo
            .statuses(Some(&mut opts))
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        let mut touched = false;
        for entry in statuses.iter() {
            let st = entry.status();
            let Ok(path) = entry.path() else {
                continue;
            };
            let rel = Path::new(path);
            if st.intersects(Status::WT_DELETED) {
                let _ = index.remove_path(rel);
                touched = true;
            } else if st.intersects(
                Status::WT_NEW | Status::WT_MODIFIED | Status::WT_TYPECHANGE | Status::WT_RENAMED,
            ) {
                index
                    .add_all([path], IndexAddOption::DEFAULT, None)
                    .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
                touched = true;
            }
        }
        if !touched {
            return Ok(None);
        }
        index
            .write()
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
        tree_id = index
            .write_tree()
            .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    }
    if head_tree.as_ref().map(|t| t.id()) == Some(tree_id) {
        return Ok(None);
    }
    let new_tree = repo
        .find_tree(tree_id)
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    let diff = repo
        .diff_tree_to_tree(head_tree.as_ref(), Some(&new_tree), None)
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    let files_committed = diff.deltas().len();
    if files_committed == 0 {
        return Ok(None);
    }
    let parent_refs: Vec<&git2::Commit<'_>> = head_commit.iter().collect();
    let commit_oid = repo
        .commit(
            Some("HEAD"),
            &sig,
            &sig,
            trimmed_msg,
            &new_tree,
            &parent_refs,
        )
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    let oid_str = commit_oid.to_string();
    let short_oid = oid_str.chars().take(7).collect();
    Ok(Some(WorkspaceGitCommitReport {
        commit_oid: oid_str,
        short_oid,
        message: trimmed_msg.to_string(),
        files_committed,
    }))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChangeEntry {
    pub status: String,
    pub path: String,
    #[serde(default)]
    pub staged: bool,
    #[serde(default)]
    pub unstaged: bool,
}

impl FileChangeEntry {
    pub fn can_stage(&self) -> bool {
        self.unstaged
    }

    pub fn can_unstage(&self) -> bool {
        self.staged
    }

    pub fn action_label(&self) -> &'static str {
        match (self.staged, self.unstaged) {
            (true, true) => "stage+unstage",
            (false, true) => "stage",
            (true, false) => "unstage",
            (false, false) => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "data")]
pub enum DiffRowKind {
    HunkHeader(String),
    Context,
    Modified,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffCell {
    pub line_no: Option<usize>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffRow {
    pub kind: DiffRowKind,
    pub left: Option<DiffCell>,
    pub right: Option<DiffCell>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiffView {
    pub path: String,
    pub status: String,
    pub additions: usize,
    pub deletions: usize,
    pub rows: Vec<DiffRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnifiedLineKind {
    FileHeader,
    HunkHeader,
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedLine {
    pub kind: UnifiedLineKind,
    pub text: String,
}

pub fn parse_unified_diff(text: &str) -> Vec<UnifiedLine> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let parsed = if line.starts_with("--- ") || line.starts_with("+++ ") {
            UnifiedLine {
                kind: UnifiedLineKind::FileHeader,
                text: line.to_string(),
            }
        } else if line.starts_with("@@") {
            UnifiedLine {
                kind: UnifiedLineKind::HunkHeader,
                text: line.to_string(),
            }
        } else if let Some(rest) = line.strip_prefix('+') {
            UnifiedLine {
                kind: UnifiedLineKind::Added,
                text: rest.to_string(),
            }
        } else if let Some(rest) = line.strip_prefix('-') {
            UnifiedLine {
                kind: UnifiedLineKind::Removed,
                text: rest.to_string(),
            }
        } else if let Some(rest) = line.strip_prefix(' ') {
            UnifiedLine {
                kind: UnifiedLineKind::Context,
                text: rest.to_string(),
            }
        } else {
            continue;
        };
        lines.push(parsed);
    }
    lines
}

pub fn diff_counts(lines: &[UnifiedLine]) -> (usize, usize) {
    let added = lines
        .iter()
        .filter(|line| line.kind == UnifiedLineKind::Added)
        .count();
    let removed = lines
        .iter()
        .filter(|line| line.kind == UnifiedLineKind::Removed)
        .count();
    (added, removed)
}

pub fn build_edit_diff(path: &str, old: &str, new: &str) -> Vec<UnifiedLine> {
    if old == new {
        return Vec::new();
    }
    let unified = TextDiff::from_lines(old, new)
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{path}"), &format!("b/{path}"))
        .to_string();
    parse_unified_diff(&unified)
}

pub fn tool_edit_diff(name: &str, args: &str, output: Option<&str>) -> Option<Vec<UnifiedLine>> {
    if !matches!(name, "code-write_file" | "code-edit_file") {
        return None;
    }
    if let Some(output) = output {
        let parsed = parse_unified_diff(output);
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }
    let value = serde_json::from_str::<serde_json::Value>(args).ok()?;
    let path = value.get("path").and_then(|v| v.as_str())?;
    let old = value
        .get("old_string")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let new = value
        .get("new_string")
        .and_then(|v| v.as_str())
        .or_else(|| value.get("content").and_then(|v| v.as_str()))?;
    let lines = build_edit_diff(path, old, new);
    (!lines.is_empty()).then_some(lines)
}

pub fn list_git_changes(workspace_root: &Path) -> Vec<FileChangeEntry> {
    let Ok(repo) = Repository::discover(workspace_root) else {
        return Vec::new();
    };
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .renames_head_to_index(true)
        .include_ignored(false);

    let Ok(statuses) = repo.statuses(Some(&mut opts)) else {
        return Vec::new();
    };

    let mut entries = Vec::new();
    for entry in statuses.iter() {
        let status = entry.status();
        if status.is_ignored() {
            continue;
        }
        let Some(code) = status_label(status) else {
            continue;
        };
        let staged = status.intersects(index_flags());
        let unstaged = status.intersects(worktree_flags());
        let path = if status.is_index_renamed()
            && let Some(delta) = entry.head_to_index()
            && let (Some(old), Some(new)) = (delta.old_file().path(), delta.new_file().path())
        {
            format!("{} -> {}", old.to_string_lossy(), new.to_string_lossy())
        } else if let Ok(p) = entry.path() {
            p.to_string()
        } else {
            continue;
        };
        entries.push(FileChangeEntry {
            status: code.to_string(),
            path,
            staged,
            unstaged,
        });
    }
    entries
}

fn index_flags() -> Status {
    Status::INDEX_NEW
        | Status::INDEX_MODIFIED
        | Status::INDEX_DELETED
        | Status::INDEX_RENAMED
        | Status::INDEX_TYPECHANGE
}

fn worktree_flags() -> Status {
    Status::WT_NEW
        | Status::WT_MODIFIED
        | Status::WT_DELETED
        | Status::WT_RENAMED
        | Status::WT_TYPECHANGE
}

fn status_label(status: Status) -> Option<&'static str> {
    if status.is_conflicted() {
        return Some("U");
    }
    if status.is_wt_new() && !status.intersects(index_flags()) {
        return Some("??");
    }
    if status.is_index_new() {
        return Some("A");
    }
    if status.is_index_renamed() || status.is_wt_renamed() {
        return Some("R");
    }
    if status.is_wt_deleted() || (status.is_index_deleted() && !status.is_wt_new()) {
        return Some("D");
    }
    if status.intersects(
        Status::INDEX_MODIFIED
            | Status::INDEX_TYPECHANGE
            | Status::WT_MODIFIED
            | Status::WT_TYPECHANGE,
    ) {
        return Some("M");
    }
    None
}

pub fn stage_file(workspace_root: &Path, path: &str) -> Result<(), String> {
    let repo = Repository::discover(workspace_root).map_err(|err| err.to_string())?;
    let workdir = repo.workdir().unwrap_or(workspace_root).to_path_buf();
    let mut index = repo.index().map_err(|err| err.to_string())?;
    let (old, new) = split_rename(path);
    if let Some(old) = old {
        let _ = index.remove_path(Path::new(old));
    }
    let full = workdir.join(new);
    if full.exists() {
        index
            .add_path(Path::new(new))
            .map_err(|err| err.to_string())?;
    } else {
        index
            .remove_path(Path::new(new))
            .map_err(|err| err.to_string())?;
    }
    index.write().map_err(|err| err.to_string())
}

pub fn unstage_file(workspace_root: &Path, path: &str) -> Result<(), String> {
    let repo = Repository::discover(workspace_root).map_err(|err| err.to_string())?;
    let tree = repo.head().ok().and_then(|head| head.peel_to_tree().ok());
    let (old, new) = split_rename(path);
    let mut paths = Vec::new();
    if let Some(old) = old {
        paths.push(old);
    }
    paths.push(new);

    let mut index = repo.index().map_err(|err| err.to_string())?;
    for path in paths {
        if let Some(tree) = &tree
            && let Ok(entry) = tree.get_path(Path::new(path))
        {
            let size = entry
                .to_object(&repo)
                .ok()
                .and_then(|object| object.peel_to_blob().ok().map(|blob| blob.size()))
                .unwrap_or(0);
            index
                .add(&git2::IndexEntry {
                    ctime: git2::IndexTime::new(0, 0),
                    mtime: git2::IndexTime::new(0, 0),
                    dev: 0,
                    ino: 0,
                    mode: entry.filemode() as u32,
                    uid: 0,
                    gid: 0,
                    file_size: size as u32,
                    id: entry.id(),
                    flags: 0,
                    flags_extended: 0,
                    path: path.as_bytes().to_vec(),
                })
                .map_err(|err| err.to_string())?;
            continue;
        }
        let _ = index.remove_path(Path::new(path));
    }
    index.write().map_err(|err| err.to_string())
}

fn split_rename(path: &str) -> (Option<&str>, &str) {
    match path.split_once(" -> ") {
        Some((old, new)) => (Some(old), new),
        None => (None, path),
    }
}

pub fn build_file_diff(workspace_root: &Path, path: &str, status: &str) -> FileDiffView {
    let (old_rel, new_rel) = path.split_once(" -> ").unwrap_or((path, path));
    let repo = Repository::discover(workspace_root).ok();
    let repo_root = repo
        .as_ref()
        .and_then(|r| r.workdir())
        .map(Path::to_path_buf);

    let resolve_wt_path = |rel: &str| {
        if let Some(root) = &repo_root {
            let candidate = root.join(rel);
            if candidate.exists() || !workspace_root.join(rel).exists() {
                return candidate;
            }
        }
        workspace_root.join(rel)
    };

    if status == "??" {
        return build_untracked_or_fallback_diff(&resolve_wt_path(new_rel), path, status);
    }

    let Some(repo) = repo else {
        return build_untracked_or_fallback_diff(&workspace_root.join(new_rel), path, status);
    };

    let head_bytes = read_head_blob(&repo, old_rel);
    let index_bytes = read_index_blob(&repo, new_rel).or_else(|| read_index_blob(&repo, old_rel));
    let wt_bytes = fs::read(resolve_wt_path(new_rel)).ok();

    let pair = match (head_bytes, wt_bytes) {
        (Some(head), Some(wt)) if head != wt => Some((head, wt)),
        (Some(head), Some(_)) if index_bytes.as_deref() != Some(head.as_slice()) => {
            Some((head, index_bytes.unwrap_or_default()))
        }
        (Some(head), None) => Some((head, Vec::new())),
        (None, Some(wt)) => Some((Vec::new(), wt)),
        (None, None) => index_bytes.map(|idx| (Vec::new(), idx)),
        _ => None,
    };

    if let Some((old_bytes, new_bytes)) = pair {
        let (Ok(old_text), Ok(new_text)) =
            (decode_text_bytes(&old_bytes), decode_text_bytes(&new_bytes))
        else {
            return FileDiffView {
                path: path.to_string(),
                status: status.to_string(),
                additions: 0,
                deletions: 0,
                rows: vec![notice_row("(binary)", "(binary file changed)")],
            };
        };

        let (rows, additions, deletions) = diff_texts(old_text, new_text);
        if !rows.is_empty() {
            return FileDiffView {
                path: path.to_string(),
                status: status.to_string(),
                additions,
                deletions,
                rows,
            };
        }
    }

    build_untracked_or_fallback_diff(&resolve_wt_path(new_rel), path, status)
}

fn read_head_blob(repo: &Repository, rel: &str) -> Option<Vec<u8>> {
    let head = repo.head().ok()?;
    let tree = head.peel_to_tree().ok()?;
    let entry = tree.get_path(Path::new(rel)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    Some(blob.content().to_vec())
}

fn read_index_blob(repo: &Repository, rel: &str) -> Option<Vec<u8>> {
    let index = repo.index().ok()?;
    let entry = index.get_path(Path::new(rel), 0)?;
    let blob = repo.find_blob(entry.id).ok()?;
    Some(blob.content().to_vec())
}

fn decode_text_bytes(bytes: &[u8]) -> Result<&str, ()> {
    if bytes.contains(&0) {
        return Err(());
    }
    std::str::from_utf8(bytes).map_err(|_| ())
}

fn notice_row(left: &str, right: &str) -> DiffRow {
    DiffRow {
        kind: DiffRowKind::Context,
        left: Some(DiffCell {
            line_no: None,
            text: left.to_string(),
        }),
        right: Some(DiffCell {
            line_no: None,
            text: right.to_string(),
        }),
    }
}

fn build_untracked_or_fallback_diff(
    full_path: &Path,
    display_path: &str,
    status: &str,
) -> FileDiffView {
    let is_added = status == "??" || status.to_ascii_uppercase().starts_with('A');
    match fs::read_to_string(full_path) {
        Ok(content) => {
            let mut rows = Vec::new();
            for (idx, line) in content.lines().enumerate() {
                let text = line.to_string();
                let cell = DiffCell {
                    line_no: Some(idx + 1),
                    text,
                };
                if is_added {
                    rows.push(DiffRow {
                        kind: DiffRowKind::Added,
                        left: None,
                        right: Some(cell),
                    });
                } else {
                    rows.push(DiffRow {
                        kind: DiffRowKind::Context,
                        left: Some(cell.clone()),
                        right: Some(cell),
                    });
                }
            }
            if rows.is_empty() {
                rows.push(notice_row("(empty file)", "(empty file)"));
                return FileDiffView {
                    path: display_path.to_string(),
                    status: status.to_string(),
                    additions: 0,
                    deletions: 0,
                    rows,
                };
            }
            let additions = if is_added { rows.len() } else { 0 };
            FileDiffView {
                path: display_path.to_string(),
                status: status.to_string(),
                additions,
                deletions: 0,
                rows,
            }
        }
        Err(_) => FileDiffView {
            path: display_path.to_string(),
            status: status.to_string(),
            additions: 0,
            deletions: 0,
            rows: vec![notice_row(
                "(unavailable)",
                "(file not readable or deleted)",
            )],
        },
    }
}

pub fn diff_texts(old: &str, new: &str) -> (Vec<DiffRow>, usize, usize) {
    let diff = TextDiff::from_lines(old, new);
    let mut rows = Vec::new();
    let mut additions = 0usize;
    let mut deletions = 0usize;

    for group in diff.grouped_ops(3) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        let old_start = first.old_range().start;
        let old_end = last.old_range().end;
        let new_start = first.new_range().start;
        let new_end = last.new_range().end;
        let old_len = old_end - old_start;
        let new_len = new_end - new_start;
        let header = format!(
            "@@ -{},{} +{},{} @@",
            if old_len == 0 {
                old_start
            } else {
                old_start + 1
            },
            old_len,
            if new_len == 0 {
                new_start
            } else {
                new_start + 1
            },
            new_len,
        );
        rows.push(DiffRow {
            kind: DiffRowKind::HunkHeader(header),
            left: None,
            right: None,
        });

        for op in group {
            match op {
                DiffOp::Equal {
                    old_index,
                    new_index,
                    len,
                } => {
                    for offset in 0..len {
                        let old_ln = old_index + offset;
                        let new_ln = new_index + offset;
                        rows.push(DiffRow {
                            kind: DiffRowKind::Context,
                            left: Some(DiffCell {
                                line_no: Some(old_ln + 1),
                                text: trim_line_end(diff.old_slice(old_ln).unwrap_or_default())
                                    .to_string(),
                            }),
                            right: Some(DiffCell {
                                line_no: Some(new_ln + 1),
                                text: trim_line_end(diff.new_slice(new_ln).unwrap_or_default())
                                    .to_string(),
                            }),
                        });
                    }
                }
                DiffOp::Delete {
                    old_index, old_len, ..
                } => {
                    for offset in 0..old_len {
                        let old_ln = old_index + offset;
                        deletions += 1;
                        rows.push(DiffRow {
                            kind: DiffRowKind::Removed,
                            left: Some(DiffCell {
                                line_no: Some(old_ln + 1),
                                text: trim_line_end(diff.old_slice(old_ln).unwrap_or_default())
                                    .to_string(),
                            }),
                            right: None,
                        });
                    }
                }
                DiffOp::Insert {
                    new_index, new_len, ..
                } => {
                    for offset in 0..new_len {
                        let new_ln = new_index + offset;
                        additions += 1;
                        rows.push(DiffRow {
                            kind: DiffRowKind::Added,
                            left: None,
                            right: Some(DiffCell {
                                line_no: Some(new_ln + 1),
                                text: trim_line_end(diff.new_slice(new_ln).unwrap_or_default())
                                    .to_string(),
                            }),
                        });
                    }
                }
                DiffOp::Replace {
                    old_index,
                    old_len,
                    new_index,
                    new_len,
                } => {
                    let pair_count = old_len.max(new_len);
                    for offset in 0..pair_count {
                        let left = (offset < old_len).then(|| DiffCell {
                            line_no: Some(old_index + offset + 1),
                            text: trim_line_end(
                                diff.old_slice(old_index + offset).unwrap_or_default(),
                            )
                            .to_string(),
                        });
                        let right = (offset < new_len).then(|| DiffCell {
                            line_no: Some(new_index + offset + 1),
                            text: trim_line_end(
                                diff.new_slice(new_index + offset).unwrap_or_default(),
                            )
                            .to_string(),
                        });
                        let kind = match (&left, &right) {
                            (Some(_), Some(_)) => {
                                deletions += 1;
                                additions += 1;
                                DiffRowKind::Modified
                            }
                            (Some(_), None) => {
                                deletions += 1;
                                DiffRowKind::Removed
                            }
                            (None, Some(_)) => {
                                additions += 1;
                                DiffRowKind::Added
                            }
                            (None, None) => continue,
                        };
                        rows.push(DiffRow { kind, left, right });
                    }
                }
            }
        }
    }

    (rows, additions, deletions)
}

fn trim_line_end(line: &str) -> &str {
    line.trim_end_matches(&['\r', '\n'][..])
}

pub fn current_branch(root: &Path) -> Option<String> {
    let repo = git2::Repository::discover(root).ok()?;
    let head = repo.head().ok()?;
    head.shorthand().ok().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::Signature;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "meerai_diff_{label}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn init_repo_with_commit(root: &Path, files: &[(&str, &str)]) -> Repository {
        let repo = Repository::init(root).unwrap();
        let sig = Signature::now("Test", "test@example.com").unwrap();
        let mut index = repo.index().unwrap();
        for (rel, body) in files {
            let full = root.join(rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(full, body).unwrap();
            index.add_path(Path::new(rel)).unwrap();
        }
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
            .unwrap();
        drop(tree);
        repo
    }

    #[test]
    fn diff_texts_pairs_modified_and_added_lines() {
        let old = "let a = 1;\nlet b = 2;\nreturn a + b;\n";
        let new = "let a = 1;\nlet b = 20;\nlet c = 30;\nreturn a + b;\n";
        let (rows, additions, deletions) = diff_texts(old, new);
        assert_eq!(additions, 2);
        assert_eq!(deletions, 1);
        assert_eq!(rows.len(), 5);
        assert!(matches!(rows[0].kind, DiffRowKind::HunkHeader(_)));
        assert_eq!(rows[1].kind, DiffRowKind::Context);
        assert_eq!(rows[1].left.as_ref().unwrap().line_no, Some(1));
        assert_eq!(rows[1].right.as_ref().unwrap().line_no, Some(1));

        assert_eq!(rows[2].kind, DiffRowKind::Modified);
        assert_eq!(rows[2].left.as_ref().unwrap().text, "let b = 2;");
        assert_eq!(rows[2].right.as_ref().unwrap().text, "let b = 20;");

        assert_eq!(rows[3].kind, DiffRowKind::Added);
        assert!(rows[3].left.is_none());
        assert_eq!(rows[3].right.as_ref().unwrap().line_no, Some(3));
        assert_eq!(rows[3].right.as_ref().unwrap().text, "let c = 30;");

        assert_eq!(rows[4].kind, DiffRowKind::Context);
        assert_eq!(rows[4].left.as_ref().unwrap().line_no, Some(3));
        assert_eq!(rows[4].right.as_ref().unwrap().line_no, Some(4));
    }

    #[test]
    fn build_file_diff_reads_untracked_file() {
        let root = temp_dir("untracked");
        fs::write(root.join("notes.txt"), "line one\nline two\n").unwrap();

        let diff = build_file_diff(&root, "notes.txt", "??");
        assert_eq!(diff.additions, 2);
        assert_eq!(diff.deletions, 0);
        assert_eq!(diff.rows.len(), 2);
        assert_eq!(diff.rows[0].kind, DiffRowKind::Added);
        assert_eq!(diff.rows[0].right.as_ref().unwrap().text, "line one");
        assert_eq!(diff.rows[1].right.as_ref().unwrap().line_no, Some(2));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stage_and_unstage_move_a_file_between_worktree_and_index() {
        let root = temp_dir("stage");
        init_repo_with_commit(&root, &[("src/lib.rs", "one\n")]);

        fs::write(root.join("src/lib.rs"), "one\ntwo\n").unwrap();
        let changes = list_git_changes(&root);
        let entry = changes
            .iter()
            .find(|entry| entry.path == "src/lib.rs")
            .unwrap();
        assert!(entry.can_stage());
        assert!(!entry.can_unstage());

        stage_file(&root, "src/lib.rs").unwrap();
        let changes = list_git_changes(&root);
        let entry = changes
            .iter()
            .find(|entry| entry.path == "src/lib.rs")
            .unwrap();
        assert!(!entry.can_stage());
        assert!(entry.can_unstage());

        unstage_file(&root, "src/lib.rs").unwrap();
        let changes = list_git_changes(&root);
        let entry = changes
            .iter()
            .find(|entry| entry.path == "src/lib.rs")
            .unwrap();
        assert!(entry.can_stage());
        assert!(!entry.can_unstage());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stage_and_unstage_handle_untracked_files() {
        let root = temp_dir("stage-untracked");
        init_repo_with_commit(&root, &[("README.md", "readme\n")]);
        fs::write(root.join("new.txt"), "new\n").unwrap();

        stage_file(&root, "new.txt").unwrap();
        let changes = list_git_changes(&root);
        let entry = changes
            .iter()
            .find(|entry| entry.path == "new.txt")
            .unwrap();
        assert_eq!(entry.status, "A");
        assert!(entry.can_unstage());
        assert!(!entry.can_stage());

        unstage_file(&root, "new.txt").unwrap();
        let changes = list_git_changes(&root);
        let entry = changes
            .iter()
            .find(|entry| entry.path == "new.txt")
            .unwrap();
        assert_eq!(entry.status, "??");
        assert!(entry.can_stage());
        assert!(!entry.can_unstage());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn list_changes_and_build_file_diff_use_git2_and_similar() {
        let root = temp_dir("git2");
        let repo = init_repo_with_commit(
            &root,
            &[("src/lib.rs", "one\ntwo\nthree\n"), ("old.txt", "bye\n")],
        );

        fs::write(root.join("src/lib.rs"), "one\nTWO\nthree\nfour\n").unwrap();
        fs::write(root.join("new.txt"), "added line\n").unwrap();
        fs::write(root.join("notes.md"), "untracked\n").unwrap();
        fs::remove_file(root.join("old.txt")).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("new.txt")).unwrap();
        index.write().unwrap();

        let changes = list_git_changes(&root);
        assert!(changes.contains(&FileChangeEntry {
            status: "M".to_string(),
            path: "src/lib.rs".to_string(),
            staged: false,
            unstaged: true,
        }));
        assert!(changes.contains(&FileChangeEntry {
            status: "A".to_string(),
            path: "new.txt".to_string(),
            staged: true,
            unstaged: false,
        }));
        assert!(changes.contains(&FileChangeEntry {
            status: "D".to_string(),
            path: "old.txt".to_string(),
            staged: false,
            unstaged: true,
        }));
        assert!(changes.contains(&FileChangeEntry {
            status: "??".to_string(),
            path: "notes.md".to_string(),
            staged: false,
            unstaged: true,
        }));

        let modified = build_file_diff(&root, "src/lib.rs", "M");
        assert_eq!(modified.additions, 2);
        assert_eq!(modified.deletions, 1);
        assert!(
            modified
                .rows
                .iter()
                .any(|row| row.kind == DiffRowKind::Modified
                    && row.left.as_ref().is_some_and(|c| c.text == "two")
                    && row.right.as_ref().is_some_and(|c| c.text == "TWO"))
        );

        let added = build_file_diff(&root, "new.txt", "A");
        assert_eq!(added.additions, 1);
        assert_eq!(added.deletions, 0);

        let deleted = build_file_diff(&root, "old.txt", "D");
        assert_eq!(deleted.additions, 0);
        assert_eq!(deleted.deletions, 1);

        let untracked = build_file_diff(&root, "notes.md", "??");
        assert_eq!(untracked.additions, 1);
        assert_eq!(untracked.deletions, 0);
        assert!(
            untracked
                .rows
                .iter()
                .all(|row| row.kind == DiffRowKind::Added)
        );

        let clean_root = temp_dir("git2-clean");
        init_repo_with_commit(&clean_root, &[("clean.rs", "fn main() {}\n")]);
        let unchanged = build_file_diff(&clean_root, "clean.rs", "V");
        assert_eq!(unchanged.additions, 0);
        assert_eq!(unchanged.deletions, 0);
        assert!(!unchanged.rows.is_empty());
        assert!(
            unchanged
                .rows
                .iter()
                .all(|row| row.kind == DiffRowKind::Context)
        );

        let _ = fs::remove_dir_all(&clean_root);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn shared_git_helpers_validate_paths_and_report_repo_state() {
        assert!(validate_safe_git_rel_path("").is_err());
        assert!(validate_safe_git_rel_path("../secret").is_err());
        assert!(validate_safe_git_rel_path("/etc/passwd").is_err());
        assert!(validate_safe_git_rel_path("a/b.txt -> ../c.txt").is_err());
        assert_eq!(
            validate_safe_git_rel_path("src/main.rs").unwrap(),
            "src/main.rs"
        );

        let non_git = temp_dir("non-git-changes");
        fs::create_dir_all(&non_git).unwrap();
        let report = list_workspace_git_changes(&non_git);
        assert!(!report.is_git_repo);
        assert!(report.entries.is_empty());
        let _ = fs::remove_dir_all(&non_git);

        let git_root = temp_dir("git-shared-stage");
        init_repo_with_commit(&git_root, &[("README.md", "# hi\n")]);
        fs::write(git_root.join("README.md"), "# updated\n").unwrap();
        let report = list_workspace_git_changes(&git_root);
        assert!(report.is_git_repo);
        assert!(report.entries.iter().any(|e| e.path == "README.md"));
        let diff = diff_workspace_git_file(&git_root, "README.md", Some("M")).unwrap();
        assert_eq!(diff.additions, 1);
        stage_workspace_git_file(&git_root, "README.md", true).unwrap();
        let after = list_workspace_git_changes(&git_root);
        assert!(
            after
                .entries
                .iter()
                .any(|e| e.path == "README.md" && e.staged)
        );
        let _ = fs::remove_dir_all(&git_root);
    }

    #[test]
    fn scoped_commit_commits_only_listed_paths_and_leaves_unrelated_changes() {
        let root = temp_dir("git-scoped-commit");
        let repo = init_repo_with_commit(
            &root,
            &[
                (".gitignore", "ignored.log\n"),
                ("keep.txt", "v1\n"),
                ("remove.txt", "bye\n"),
                ("staged_other.txt", "base\n"),
            ],
        );
        fs::write(root.join("keep.txt"), "v2\n").unwrap();
        fs::write(root.join("added.txt"), "new\n").unwrap();
        fs::remove_file(root.join("remove.txt")).unwrap();
        fs::write(root.join("ignored.log"), "noise\n").unwrap();
        fs::write(root.join("unstaged_other.txt"), "leave unstaged\n").unwrap();
        fs::write(root.join("staged_other.txt"), "leave staged\n").unwrap();
        stage_workspace_git_file(&root, "staged_other.txt", true).unwrap();

        let paths = vec![
            "keep.txt".to_string(),
            "added.txt".to_string(),
            "remove.txt".to_string(),
            "ignored.log".to_string(),
        ];
        let report = commit_workspace_changes(&root, "CR-1: scoped update", Some(&paths), None)
            .unwrap()
            .expect("commit report");
        assert_eq!(report.files_committed, 3);
        assert_eq!(report.message, "CR-1: scoped update");

        let head = repo.head().unwrap().peel_to_commit().unwrap();
        let tree = head.tree().unwrap();
        assert!(tree.get_path(Path::new("keep.txt")).is_ok());
        assert!(tree.get_path(Path::new("added.txt")).is_ok());
        assert!(tree.get_path(Path::new("remove.txt")).is_err());
        assert!(tree.get_path(Path::new("ignored.log")).is_err());
        assert!(tree.get_path(Path::new("unstaged_other.txt")).is_err());

        let staged_blob = tree
            .get_path(Path::new("staged_other.txt"))
            .unwrap()
            .to_object(&repo)
            .unwrap()
            .peel_to_blob()
            .unwrap();
        assert_eq!(staged_blob.content(), b"base\n");

        let remaining = list_workspace_git_changes(&root);
        assert!(
            remaining
                .entries
                .iter()
                .any(|e| e.path == "staged_other.txt" && e.staged)
        );
        assert!(
            remaining
                .entries
                .iter()
                .any(|e| e.path == "unstaged_other.txt" && e.unstaged)
        );
        assert!(!remaining.entries.iter().any(|e| e.path == "keep.txt"));
        assert!(!remaining.entries.iter().any(|e| e.path == "added.txt"));
        assert!(!remaining.entries.iter().any(|e| e.path == "remove.txt"));

        let noop = commit_workspace_changes(&root, "CR-1: no-op", Some(&paths), None).unwrap();
        assert!(noop.is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_workspace_ticket_commits_resolves_amended_and_untracked_shas() {
        let root = std::env::temp_dir().join(format!(
            "meerai_ticket_commit_lookup_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let run_git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(&root)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@meerai.local",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };

        run_git(&["init"]);
        fs::write(root.join("a.txt"), "v1\n").unwrap();
        run_git(&["add", "a.txt"]);
        run_git(&["commit", "-m", "feat(rules): add core (DEF-1)"]);
        let first_sha = run_git(&["rev-parse", "HEAD"]);

        let initial_lookup = scan_workspace_ticket_commits(&root, 100);
        let initial = initial_lookup.commits_for("DEF-1");
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].sha, first_sha);
        assert_eq!(initial[0].short_sha, &first_sha[..7]);

        run_git(&[
            "commit",
            "--amend",
            "-m",
            "feat(rules): add core refined (DEF-1)",
        ]);
        let amended_sha = run_git(&["rev-parse", "HEAD"]);
        assert_ne!(first_sha, amended_sha);

        let amended_lookup = scan_workspace_ticket_commits(&root, 100);
        let amended = amended_lookup.commits_for("DEF-1");
        assert_eq!(amended.len(), 1);
        assert_eq!(amended[0].sha, amended_sha);

        fs::write(root.join("a2.txt"), "v2\n").unwrap();
        run_git(&["add", "a2.txt"]);
        run_git(&[
            "commit",
            "-m",
            "fix(rules): follow-up edge case\n\nRefs: def-1, DEF-10",
        ]);
        let second_sha = run_git(&["rev-parse", "HEAD"]);

        let multi = scan_workspace_ticket_commits(&root, 100);
        let def1 = multi.commits_for("DEF-1");
        assert_eq!(def1.len(), 2);
        assert_eq!(def1[0].sha, second_sha);
        assert_eq!(def1[1].sha, amended_sha);
        assert_eq!(multi.commits_for("DEF-10").len(), 1);
        assert!(multi.commits_for("XDEF-1").is_empty());

        run_git(&["commit", "--amend", "-m", "fix(rules): untagged follow-up"]);
        let untagged = scan_workspace_ticket_commits(&root, 100);
        assert_eq!(untagged.commits_for("DEF-1").len(), 1);
        assert_eq!(untagged.commits_for("DEF-1")[0].sha, amended_sha);

        let _ = fs::remove_dir_all(&root);
    }
}
