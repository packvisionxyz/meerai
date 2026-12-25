use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use git2::{
    Delta, DiffFormat, DiffOptions, ErrorCode, Index, IndexAddOption, Oid, Repository, Signature,
    Sort, TreeWalkMode, TreeWalkResult,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub enum WorkspaceVcsError {
    BadRequest(String),
    NotFound(String),
    Conflict(String),
    Internal(anyhow::Error),
}

impl fmt::Display for WorkspaceVcsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest(msg) | Self::NotFound(msg) | Self::Conflict(msg) => f.write_str(msg),
            Self::Internal(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for WorkspaceVcsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Internal(err) => Some(err.as_ref()),
            _ => None,
        }
    }
}

impl From<anyhow::Error> for WorkspaceVcsError {
    fn from(err: anyhow::Error) -> Self {
        Self::Internal(err)
    }
}

pub type VcsResult<T> = Result<T, WorkspaceVcsError>;

const EMPTY_TREE_OID: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const CHECKPOINTS_HEAD_REF: &str = "refs/heads/checkpoints";
const CHECKPOINTS_TAG_PREFIX: &str = "refs/meerai/checkpoints/";
pub(crate) const MAX_PATCH_BYTES: usize = 24 * 1024;
const SHADOW_EXCLUDE_CONTENT: &str = "\
.git
.git/**
.meerai/checkpoints
.meerai/checkpoints/**
.meerai/notifications.jsonc
studio/renders/**
studio/proxies/**
";

static REPO_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
static NEXT_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckpointSummary {
    pub id: String,
    pub label: String,
    pub commit_oid: String,
    pub tree_oid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub created_at_ms: i64,
    pub created_by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub files_tracked: u64,
    pub files_changed: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckpointDiffKind {
    Added,
    Modified,
    Deleted,
    TypeChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckpointDiffEntry {
    pub path: String,
    pub kind: CheckpointDiffKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_lines: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_lines: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckpointDiff {
    pub from_ref: String,
    pub to_ref: String,
    pub files_changed: usize,
    pub files: Vec<CheckpointDiffEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    pub patch_truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckpointRestoreReport {
    pub restored_to: CheckpointSummary,
    pub safety_checkpoint: CheckpointSummary,
    pub files_restored: usize,
    pub files_deleted: usize,
    pub partial_paths: Vec<String>,
    pub changed_paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CheckpointCreateRequest {
    pub label: String,
    pub created_by: String,
    pub reason: Option<String>,
    pub snapshot_id: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredCommitMeta {
    id: String,
    label: String,
    tree_oid: String,
    #[serde(default)]
    parent_id: Option<String>,
    created_at_ms: i64,
    created_by: String,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    snapshot_id: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    files_tracked: u64,
    files_changed: u64,
}

struct TempIndexGuard {
    path: PathBuf,
}

impl Drop for TempIndexGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[derive(Debug, Clone)]
struct DiffTreeItem {
    src_mode: String,
    dst_mode: String,
    dst_oid: String,
    kind: CheckpointDiffKind,
    path: String,
}

fn absolutize_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir()
        .map(|cwd| cwd.join(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

pub fn checkpoint_repo_dir(data_dir: Option<&Path>, workspace: &Path) -> PathBuf {
    let canon = canonical_workspace(workspace);
    let mut hasher = Sha256::new();
    hasher.update(canon.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    let short_hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    match data_dir {
        Some(dir) => {
            let base = fs::canonicalize(dir).unwrap_or_else(|_| absolutize_path(dir));
            base.join("checkpoints").join(format!("{short_hex}.git"))
        }
        None => canon
            .join(".meerai")
            .join("checkpoints")
            .join(format!("{short_hex}.git")),
    }
}

pub fn create_checkpoint(
    workspace: &Path,
    data_dir: Option<&Path>,
    req: CheckpointCreateRequest,
) -> VcsResult<CheckpointSummary> {
    let canon = validate_workspace(workspace)?;
    let label = sanitize_label(&req.label);
    if label.is_empty() {
        return Err(WorkspaceVcsError::BadRequest(
            "checkpoint label cannot be empty".to_string(),
        ));
    }
    let snapshot_id = req
        .snapshot_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let tags = normalize_tags(req.tags);
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex.lock().map_err(|_| {
        WorkspaceVcsError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned"))
    })?;

    create_checkpoint_locked(
        &canon,
        &repo_dir,
        label,
        req.created_by,
        req.reason,
        snapshot_id,
        tags,
    )
}

pub fn list_checkpoints(
    workspace: &Path,
    data_dir: Option<&Path>,
    limit: usize,
) -> VcsResult<Vec<CheckpointSummary>> {
    let canon = validate_workspace(workspace)?;
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    if !repo_dir.join("HEAD").exists() {
        return Ok(Vec::new());
    }
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex.lock().map_err(|_| {
        WorkspaceVcsError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned"))
    })?;

    list_checkpoints_locked(&canon, &repo_dir, limit.clamp(1, 200))
}

pub fn diff_checkpoint(
    workspace: &Path,
    data_dir: Option<&Path>,
    from_ref: &str,
    to_ref: Option<&str>,
    include_patch: bool,
) -> VcsResult<CheckpointDiff> {
    let canon = validate_workspace(workspace)?;
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    if !repo_dir.join("HEAD").exists() {
        return Err(WorkspaceVcsError::NotFound(
            "no workspace checkpoints exist yet".to_string(),
        ));
    }
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex.lock().map_err(|_| {
        WorkspaceVcsError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned"))
    })?;

    ensure_shadow_exclude(&repo_dir)?;

    let from_cp = resolve_checkpoint_locked(&canon, &repo_dir, from_ref)?;
    let (to_label, to_tree, _tmp_guard) = match to_ref.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("working_tree") => {
            let (tree_oid, guard) = snapshot_working_tree_readonly(&canon, &repo_dir)?;
            ("working_tree".to_string(), tree_oid, Some(guard))
        }
        Some(target) => {
            let cp = resolve_checkpoint_locked(&canon, &repo_dir, target)?;
            (cp.id, cp.tree_oid, None)
        }
    };

    let diff_items = diff_trees(&canon, &repo_dir, &from_cp.tree_oid, &to_tree, &[])?;
    let numstats = diff_numstat(&canon, &repo_dir, &from_cp.tree_oid, &to_tree)?;
    let files: Vec<CheckpointDiffEntry> = diff_items
        .into_iter()
        .map(|item| {
            let counts = numstats.get(&item.path).copied();
            CheckpointDiffEntry {
                path: item.path,
                kind: item.kind,
                added_lines: counts.map(|(a, _)| a),
                deleted_lines: counts.map(|(_, d)| d),
            }
        })
        .collect();

    let (patch, patch_truncated) = if include_patch && !files.is_empty() {
        let (text, truncated) = diff_patch(&canon, &repo_dir, &from_cp.tree_oid, &to_tree)?;
        (Some(text), truncated)
    } else {
        (None, false)
    };

    Ok(CheckpointDiff {
        from_ref: from_cp.id,
        to_ref: to_label,
        files_changed: files.len(),
        files,
        patch,
        patch_truncated,
    })
}

pub fn restore_checkpoint(
    workspace: &Path,
    data_dir: Option<&Path>,
    target_ref: &str,
    paths: Option<&[String]>,
    actor: &str,
    reason: Option<&str>,
) -> VcsResult<CheckpointRestoreReport> {
    let canon = validate_workspace(workspace)?;
    let normalized_paths = normalize_filter_paths(paths)?;
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    if !repo_dir.join("HEAD").exists() {
        return Err(WorkspaceVcsError::NotFound(
            "no workspace checkpoints exist yet".to_string(),
        ));
    }
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex.lock().map_err(|_| {
        WorkspaceVcsError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned"))
    })?;

    let target = resolve_checkpoint_locked(&canon, &repo_dir, target_ref)?;
    let safety_reason = reason
        .map(|r| format!("auto safety checkpoint before restoring {}: {r}", target.id))
        .or_else(|| {
            Some(format!(
                "auto safety checkpoint before restoring {}",
                target.id
            ))
        });
    let safety = create_checkpoint_locked(
        &canon,
        &repo_dir,
        format!("auto-pre-restore ({})", target.id),
        actor.to_string(),
        safety_reason,
        None,
        vec!["auto-pre-restore".to_string()],
    )?;

    let diff_items = diff_trees(
        &canon,
        &repo_dir,
        &safety.tree_oid,
        &target.tree_oid,
        &normalized_paths,
    )?;

    let mut deletions = Vec::new();
    let mut writes = Vec::new();
    let mut changed_paths = Vec::new();
    for item in &diff_items {
        if item.src_mode == "160000" || item.dst_mode == "160000" {
            continue;
        }
        ensure_safe_rel_path(&item.path)?;
        changed_paths.push(item.path.clone());
        match item.kind {
            CheckpointDiffKind::Deleted => deletions.push(item.path.clone()),
            CheckpointDiffKind::Added
            | CheckpointDiffKind::Modified
            | CheckpointDiffKind::TypeChanged => writes.push(item.clone()),
        }
    }

    let mut files_deleted = 0usize;
    for rel in &deletions {
        ensure_no_symlink_ancestors(&canon, rel)?;
        let abs = canon.join(rel);
        match fs::symlink_metadata(&abs) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    fs::remove_file(&abs)
                        .with_context(|| format!("remove file {}", abs.display()))?;
                } else {
                    fs::remove_dir_all(&abs)
                        .with_context(|| format!("remove dir {}", abs.display()))?;
                }
                prune_empty_parents(&canon, abs.parent());
                files_deleted += 1;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(WorkspaceVcsError::Internal(
                    anyhow::Error::from(err).context(format!("stat {}", abs.display())),
                ));
            }
        }
    }

    let mut blob_oids = Vec::new();
    for item in &writes {
        blob_oids.push(item.dst_oid.as_str());
    }
    let blobs = read_blobs_batch(&canon, &repo_dir, &repo_dir.join("index"), &blob_oids)?;

    let mut files_restored = 0usize;
    for item in &writes {
        let content = blobs.get(&item.dst_oid).ok_or_else(|| {
            WorkspaceVcsError::Internal(anyhow::anyhow!("missing blob {}", item.dst_oid))
        })?;
        write_restored_entry(&canon, &item.path, &item.dst_mode, content)?;
        files_restored += 1;
    }

    let repo = open_shadow_repo(&canon, &repo_dir)?;
    let _ = stage_workspace_to_tree(&repo, &repo_dir.join("index"));

    Ok(CheckpointRestoreReport {
        restored_to: target,
        safety_checkpoint: safety,
        files_restored,
        files_deleted,
        partial_paths: normalized_paths,
        changed_paths,
    })
}

pub fn prune_checkpoints(
    workspace: &Path,
    data_dir: Option<&Path>,
    keep_latest: usize,
) -> VcsResult<usize> {
    let canon = validate_workspace(workspace)?;
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    if !repo_dir.join("HEAD").exists() {
        return Ok(0);
    }
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex.lock().map_err(|_| {
        WorkspaceVcsError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned"))
    })?;

    let repo = open_shadow_repo(&canon, &repo_dir)?;
    let Some(head_oid) = resolve_ref_oid(&repo, CHECKPOINTS_HEAD_REF)? else {
        return Ok(0);
    };

    let keep = keep_latest.max(1);
    let ordered = walk_checkpoint_summaries(&repo, usize::MAX)?;

    let mut deleted = 0usize;
    for summary in ordered.into_iter().skip(keep) {
        if summary.commit_oid == head_oid {
            continue;
        }
        let tag_ref = format!("{CHECKPOINTS_TAG_PREFIX}{}", summary.id);
        if let Ok(mut reference) = repo.find_reference(&tag_ref) {
            reference
                .delete()
                .with_context(|| format!("delete checkpoint ref {tag_ref}"))?;
            deleted += 1;
        }
    }
    Ok(deleted)
}

fn sanitize_label(raw: &str) -> String {
    raw.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_string()
}

fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for raw in tags {
        let clean = sanitize_label(&raw);
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

fn create_checkpoint_locked(
    canon: &Path,
    repo_dir: &Path,
    label: String,
    created_by: String,
    reason: Option<String>,
    snapshot_id: Option<String>,
    tags: Vec<String>,
) -> VcsResult<CheckpointSummary> {
    ensure_shadow_repo(canon, repo_dir)?;
    let repo = open_shadow_repo(canon, repo_dir)?;
    let index_path = repo_dir.join("index");

    let tree_oid = stage_workspace_to_tree(&repo, &index_path)?;
    let tree_oid_str = tree_oid.to_string();

    let parent_commit_oid = resolve_ref_oid(&repo, CHECKPOINTS_HEAD_REF)?;
    let parent_meta = if let Some(ref oid) = parent_commit_oid {
        read_commit_summary(&repo, oid)?
    } else {
        None
    };

    let files_tracked = count_tree_files(&repo, &tree_oid_str)?;
    let base_tree = parent_meta
        .as_ref()
        .map(|p| p.tree_oid.as_str())
        .unwrap_or(EMPTY_TREE_OID);
    let files_changed = count_changed_files(&repo, base_tree, &tree_oid_str)?;

    let created_at_ms = now_ms();
    let id = allocate_checkpoint_id(&repo, created_at_ms)?;
    let parent_id = parent_meta.map(|p| p.id);

    let meta = StoredCommitMeta {
        id: id.clone(),
        label: label.clone(),
        tree_oid: tree_oid_str.clone(),
        parent_id: parent_id.clone(),
        created_at_ms,
        created_by: created_by.clone(),
        reason: reason.clone(),
        snapshot_id: snapshot_id.clone(),
        tags: tags.clone(),
        files_tracked,
        files_changed,
    };
    let meta_json = serde_json::to_string(&meta).context("serialize checkpoint metadata")?;
    let commit_msg = format!("{id}: {label}\n\n{meta_json}\n");

    let tree = repo
        .find_tree(tree_oid)
        .context("find staged checkpoint tree")?;
    let sig = Signature::now("meerai", "meerai@meerai.local")
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    let parent_commit = if let Some(ref oid_str) = parent_commit_oid {
        let oid = Oid::from_str(oid_str).context("parse parent checkpoint oid")?;
        Some(repo.find_commit(oid).context("find parent checkpoint")?)
    } else {
        None
    };
    let parents: Vec<&git2::Commit<'_>> = parent_commit.iter().collect();
    let commit_oid = repo
        .commit(None, &sig, &sig, &commit_msg, &tree, &parents)
        .context("create checkpoint commit")?;

    repo.reference(CHECKPOINTS_HEAD_REF, commit_oid, true, "checkpoint")
        .context("update checkpoints head ref")?;
    let tag_ref = format!("{CHECKPOINTS_TAG_PREFIX}{id}");
    repo.reference(&tag_ref, commit_oid, true, "checkpoint")
        .context("create checkpoint tag ref")?;

    Ok(CheckpointSummary {
        id,
        label,
        commit_oid: commit_oid.to_string(),
        tree_oid: tree_oid_str,
        parent_id,
        created_at_ms,
        created_by,
        reason,
        snapshot_id,
        tags,
        files_tracked,
        files_changed,
    })
}

fn walk_checkpoint_summaries(repo: &Repository, limit: usize) -> VcsResult<Vec<CheckpointSummary>> {
    let Some(_head_oid) = resolve_ref_oid(repo, CHECKPOINTS_HEAD_REF)? else {
        return Ok(Vec::new());
    };
    let mut revwalk = repo.revwalk().context("create checkpoint revwalk")?;
    revwalk
        .set_sorting(Sort::TOPOLOGICAL | Sort::TIME)
        .context("sort checkpoint revwalk")?;
    revwalk
        .push_ref(CHECKPOINTS_HEAD_REF)
        .context("push checkpoints head ref")?;

    let mut out = Vec::new();
    for oid_res in revwalk.take(limit) {
        let oid = oid_res.context("step checkpoint revwalk")?;
        let commit = repo.find_commit(oid).context("find checkpoint commit")?;
        if let Some(summary) = parse_commit_summary(&commit) {
            out.push(summary);
        }
    }
    Ok(out)
}

fn list_checkpoints_locked(
    canon: &Path,
    repo_dir: &Path,
    limit: usize,
) -> VcsResult<Vec<CheckpointSummary>> {
    let repo = open_shadow_repo(canon, repo_dir)?;
    walk_checkpoint_summaries(&repo, limit)
}

fn resolve_checkpoint_locked(
    canon: &Path,
    repo_dir: &Path,
    spec: &str,
) -> VcsResult<CheckpointSummary> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(WorkspaceVcsError::BadRequest(
            "checkpoint id cannot be empty".to_string(),
        ));
    }
    let repo = open_shadow_repo(canon, repo_dir)?;
    let oid = if trimmed.eq_ignore_ascii_case("latest") {
        resolve_ref_oid(&repo, CHECKPOINTS_HEAD_REF)?.ok_or_else(|| {
            WorkspaceVcsError::NotFound("no workspace checkpoints exist yet".to_string())
        })?
    } else {
        let tag_ref = format!("{CHECKPOINTS_TAG_PREFIX}{trimmed}");
        if let Some(oid) = resolve_ref_oid(&repo, &tag_ref)? {
            oid
        } else if trimmed.len() >= 6 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
            let commit_spec = format!("{trimmed}^{{commit}}");
            repo.revparse_single(&commit_spec)
                .ok()
                .map(|obj| obj.id().to_string())
                .ok_or_else(|| {
                    WorkspaceVcsError::NotFound(format!(
                        "workspace checkpoint '{trimmed}' not found"
                    ))
                })?
        } else {
            return Err(WorkspaceVcsError::NotFound(format!(
                "workspace checkpoint '{trimmed}' not found"
            )));
        }
    };

    read_commit_summary(&repo, &oid)?.ok_or_else(|| {
        WorkspaceVcsError::NotFound(format!("workspace checkpoint '{trimmed}' metadata missing"))
    })
}

fn snapshot_working_tree_readonly(
    canon: &Path,
    repo_dir: &Path,
) -> VcsResult<(String, TempIndexGuard)> {
    let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_index = repo_dir.join(format!("tmp-diff-{}-{seq}.index", std::process::id()));
    let main_index = repo_dir.join("index");
    if main_index.exists() {
        let _ = fs::copy(&main_index, &tmp_index);
    }
    let guard = TempIndexGuard {
        path: tmp_index.clone(),
    };
    let repo = open_shadow_repo(canon, repo_dir)?;
    let tree_oid = stage_workspace_to_tree(&repo, &tmp_index)?;
    Ok((tree_oid.to_string(), guard))
}

fn open_shadow_repo(canon: &Path, repo_dir: &Path) -> VcsResult<Repository> {
    let mut repo = Repository::open_bare(repo_dir)
        .with_context(|| format!("open bare shadow repo {}", repo_dir.display()))?;
    repo.set_workdir(canon, false)
        .with_context(|| format!("set shadow workdir {}", canon.display()))?;
    Ok(repo)
}

fn stage_workspace_to_tree(repo: &Repository, index_path: &Path) -> VcsResult<Oid> {
    let mut index = Index::open(index_path)
        .with_context(|| format!("open shadow index {}", index_path.display()))?;
    repo.set_index(&mut index).context("attach shadow index")?;
    index.clear().context("clear shadow index")?;
    let workdir = repo.workdir().map(Path::to_path_buf);
    let mut skip_nested = |path: &Path, _spec: &[u8]| -> i32 {
        let raw = path.as_os_str().to_string_lossy();
        if raw.ends_with('/') || raw.ends_with('\\') {
            return 1;
        }
        if let Some(root) = workdir.as_deref() {
            let abs = root.join(path);
            if abs.is_dir() && abs.join(".git").exists() {
                return 1;
            }
        }
        0
    };
    index
        .add_all(["*"], IndexAddOption::DEFAULT, Some(&mut skip_nested))
        .context("stage workspace files into shadow index")?;
    index.write().context("write shadow index")?;
    Ok(index.write_tree().context("write shadow tree")?)
}

fn ensure_shadow_repo(_canon: &Path, repo_dir: &Path) -> VcsResult<()> {
    if !repo_dir.join("HEAD").exists() {
        fs::create_dir_all(repo_dir)
            .with_context(|| format!("create shadow repo dir {}", repo_dir.display()))?;
        Repository::init_bare(repo_dir)
            .with_context(|| format!("git2 init_bare failed at {}", repo_dir.display()))?;
    }
    ensure_shadow_exclude(repo_dir)
}

fn ensure_shadow_exclude(repo_dir: &Path) -> VcsResult<()> {
    let info_dir = repo_dir.join("info");
    fs::create_dir_all(&info_dir)
        .with_context(|| format!("create info dir {}", info_dir.display()))?;
    let exclude_path = info_dir.join("exclude");
    let existing = fs::read_to_string(&exclude_path).unwrap_or_default();
    if existing != SHADOW_EXCLUDE_CONTENT {
        fs::write(&exclude_path, SHADOW_EXCLUDE_CONTENT)
            .with_context(|| format!("write shadow exclude {}", exclude_path.display()))?;
    }
    Ok(())
}

fn canonical_workspace(workspace: &Path) -> PathBuf {
    fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf())
}

fn validate_workspace(workspace: &Path) -> VcsResult<PathBuf> {
    let canon = canonical_workspace(workspace);
    if !canon.is_dir() {
        return Err(WorkspaceVcsError::BadRequest(format!(
            "workspace directory '{}' does not exist",
            workspace.display()
        )));
    }
    Ok(canon)
}

fn lock_repo(repo_dir: &Path) -> VcsResult<Arc<Mutex<()>>> {
    let map = REPO_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().map_err(|_| {
        WorkspaceVcsError::Internal(anyhow::anyhow!("checkpoint lock map poisoned"))
    })?;
    let entry = guard
        .entry(repo_dir.to_path_buf())
        .or_insert_with(|| Arc::new(Mutex::new(())));
    Ok(Arc::clone(entry))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn allocate_checkpoint_id(repo: &Repository, created_at_ms: i64) -> VcsResult<String> {
    for _ in 0..16 {
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("chk-{created_at_ms}-{seq:04x}");
        let tag_ref = format!("{CHECKPOINTS_TAG_PREFIX}{id}");
        if resolve_ref_oid(repo, &tag_ref)?.is_none() {
            return Ok(id);
        }
    }
    Err(WorkspaceVcsError::Internal(anyhow::anyhow!(
        "failed to allocate unique checkpoint id"
    )))
}

fn resolve_ref_oid(repo: &Repository, reference: &str) -> VcsResult<Option<String>> {
    match repo.refname_to_id(reference) {
        Ok(oid) => Ok(Some(oid.to_string())),
        Err(err) if err.code() == ErrorCode::NotFound => Ok(None),
        Err(err) => Err(WorkspaceVcsError::Internal(err.into())),
    }
}

fn read_commit_summary(
    repo: &Repository,
    commit_oid: &str,
) -> VcsResult<Option<CheckpointSummary>> {
    let oid = Oid::from_str(commit_oid).context("parse checkpoint commit oid")?;
    let commit = repo.find_commit(oid).context("find checkpoint commit")?;
    Ok(parse_commit_summary(&commit))
}

fn parse_commit_body(
    commit_oid: &str,
    tree_oid_hdr: &str,
    body: &str,
) -> Option<CheckpointSummary> {
    let json_line = body
        .trim()
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with('{'))?;
    let meta: StoredCommitMeta = serde_json::from_str(json_line).ok()?;
    Some(CheckpointSummary {
        id: meta.id,
        label: meta.label,
        commit_oid: commit_oid.to_string(),
        tree_oid: if meta.tree_oid.is_empty() {
            tree_oid_hdr.to_string()
        } else {
            meta.tree_oid
        },
        parent_id: meta.parent_id,
        created_at_ms: meta.created_at_ms,
        created_by: meta.created_by,
        reason: meta.reason,
        snapshot_id: meta.snapshot_id,
        tags: meta.tags,
        files_tracked: meta.files_tracked,
        files_changed: meta.files_changed,
    })
}

fn parse_commit_summary(commit: &git2::Commit<'_>) -> Option<CheckpointSummary> {
    let body = commit.message().ok()?;
    parse_commit_body(
        &commit.id().to_string(),
        &commit.tree_id().to_string(),
        body,
    )
}

fn find_optional_tree<'a>(
    repo: &'a Repository,
    tree_oid: &str,
) -> VcsResult<Option<git2::Tree<'a>>> {
    if tree_oid == EMPTY_TREE_OID || tree_oid.is_empty() {
        return Ok(None);
    }
    let oid = Oid::from_str(tree_oid).context("parse tree oid")?;
    Ok(Some(repo.find_tree(oid).context("find tree")?))
}

fn count_tree_files(repo: &Repository, tree_oid: &str) -> VcsResult<u64> {
    let Some(tree) = find_optional_tree(repo, tree_oid)? else {
        return Ok(0);
    };
    let mut count = 0u64;
    let _ = tree.walk(TreeWalkMode::PreOrder, |_, entry| {
        if entry.kind() != Some(git2::ObjectType::Tree) {
            count += 1;
        }
        TreeWalkResult::Ok
    });
    Ok(count)
}

fn count_changed_files(repo: &Repository, from_tree: &str, to_tree: &str) -> VcsResult<u64> {
    if from_tree == to_tree {
        return Ok(0);
    }
    let old_tree = find_optional_tree(repo, from_tree)?;
    let new_tree = find_optional_tree(repo, to_tree)?;
    let diff = repo
        .diff_tree_to_tree(old_tree.as_ref(), new_tree.as_ref(), None)
        .context("diff trees for count")?;
    Ok(diff.deltas().count() as u64)
}

fn diff_trees(
    canon: &Path,
    repo_dir: &Path,
    from_tree: &str,
    to_tree: &str,
    filter_paths: &[String],
) -> VcsResult<Vec<DiffTreeItem>> {
    if from_tree == to_tree {
        return Ok(Vec::new());
    }
    let repo = open_shadow_repo(canon, repo_dir)?;
    let old_tree = find_optional_tree(&repo, from_tree)?;
    let new_tree = find_optional_tree(&repo, to_tree)?;
    let mut opts = DiffOptions::new();
    opts.ignore_submodules(false);
    if !filter_paths.is_empty() {
        opts.disable_pathspec_match(true);
        for path in filter_paths {
            let _ = opts.pathspec(path);
        }
    }
    let diff = repo
        .diff_tree_to_tree(old_tree.as_ref(), new_tree.as_ref(), Some(&mut opts))
        .context("diff checkpoint trees")?;
    let mut items = Vec::new();
    for delta in diff.deltas() {
        let kind = match delta.status() {
            Delta::Added => CheckpointDiffKind::Added,
            Delta::Deleted => CheckpointDiffKind::Deleted,
            Delta::Modified => CheckpointDiffKind::Modified,
            Delta::Typechange => CheckpointDiffKind::TypeChanged,
            other => {
                return Err(WorkspaceVcsError::Internal(anyhow::anyhow!(
                    "unsupported diff status '{other:?}'"
                )));
            }
        };
        let path = delta
            .new_file()
            .path()
            .or_else(|| delta.old_file().path())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        items.push(DiffTreeItem {
            src_mode: format!("{:06o}", u32::from(delta.old_file().mode())),
            dst_mode: format!("{:06o}", u32::from(delta.new_file().mode())),
            dst_oid: delta.new_file().id().to_string(),
            kind,
            path,
        });
    }
    Ok(items)
}

fn diff_numstat(
    canon: &Path,
    repo_dir: &Path,
    from_tree: &str,
    to_tree: &str,
) -> VcsResult<HashMap<String, (u64, u64)>> {
    if from_tree == to_tree {
        return Ok(HashMap::new());
    }
    let repo = open_shadow_repo(canon, repo_dir)?;
    let old_tree = find_optional_tree(&repo, from_tree)?;
    let new_tree = find_optional_tree(&repo, to_tree)?;
    let diff = repo
        .diff_tree_to_tree(old_tree.as_ref(), new_tree.as_ref(), None)
        .context("diff checkpoint numstat")?;
    let mut stats: HashMap<String, (u64, u64)> = HashMap::new();
    for delta in diff.deltas() {
        if let Some(p) = delta.new_file().path().or_else(|| delta.old_file().path()) {
            stats
                .entry(p.to_string_lossy().replace('\\', "/"))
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
                .entry(p.to_string_lossy().replace('\\', "/"))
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

fn diff_patch(
    canon: &Path,
    repo_dir: &Path,
    from_tree: &str,
    to_tree: &str,
) -> VcsResult<(String, bool)> {
    let repo = open_shadow_repo(canon, repo_dir)?;
    let old_tree = find_optional_tree(&repo, from_tree)?;
    let new_tree = find_optional_tree(&repo, to_tree)?;
    let diff = repo
        .diff_tree_to_tree(old_tree.as_ref(), new_tree.as_ref(), None)
        .context("diff checkpoint patch")?;
    let mut out = String::new();
    let _ = diff.print(DiffFormat::Patch, |_, _, line| {
        let origin = line.origin();
        if matches!(origin, '+' | '-' | ' ') {
            out.push(origin);
        }
        out.push_str(&String::from_utf8_lossy(line.content()));
        true
    });
    Ok(truncate_patch(&out))
}

pub(crate) fn truncate_patch(text: &str) -> (String, bool) {
    if text.len() <= MAX_PATCH_BYTES {
        return (text.to_string(), false);
    }
    let mut end = MAX_PATCH_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut truncated = text[..end].to_string();
    truncated.push_str("\n...[diff truncated]...");
    (truncated, true)
}

fn read_blobs_batch(
    canon: &Path,
    repo_dir: &Path,
    _index_path: &Path,
    oids: &[&str],
) -> VcsResult<HashMap<String, Vec<u8>>> {
    let mut map = HashMap::new();
    if oids.is_empty() {
        return Ok(map);
    }
    let repo = open_shadow_repo(canon, repo_dir)?;
    for &oid_str in oids {
        if map.contains_key(oid_str) {
            continue;
        }
        let oid = Oid::from_str(oid_str).with_context(|| format!("parse blob oid {oid_str}"))?;
        let blob = repo
            .find_blob(oid)
            .with_context(|| format!("find blob {oid_str}"))?;
        map.insert(oid_str.to_string(), blob.content().to_vec());
    }
    Ok(map)
}

fn write_restored_entry(
    workspace: &Path,
    rel_path: &str,
    dst_mode: &str,
    content: &[u8],
) -> VcsResult<()> {
    ensure_no_symlink_ancestors(workspace, rel_path)?;
    let target = workspace.join(rel_path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("create parent dirs for {}", target.display()))?;
    }
    if let Ok(meta) = fs::symlink_metadata(&target) {
        if meta.is_dir() {
            fs::remove_dir_all(&target)
                .with_context(|| format!("replace existing dir {}", target.display()))?;
        } else if meta.file_type().is_symlink() || dst_mode == "120000" {
            fs::remove_file(&target)
                .with_context(|| format!("replace existing entry {}", target.display()))?;
        }
    }

    if dst_mode == "120000" {
        create_symlink(&target, content)?;
        return Ok(());
    }

    let parent = target.parent().unwrap_or(workspace);
    let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".meerai-restore-{}-{seq}.tmp", std::process::id()));
    let write_res = (|| -> anyhow::Result<()> {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(content)?;
        f.sync_all()?;
        set_mode_if_unix(&tmp_path, dst_mode)?;
        fs::rename(&tmp_path, &target)?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(WorkspaceVcsError::Internal(
            err.context(format!("restore file {}", target.display())),
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn create_symlink(target: &Path, link_bytes: &[u8]) -> VcsResult<()> {
    use std::os::unix::ffi::OsStrExt;
    let link_target = Path::new(std::ffi::OsStr::from_bytes(link_bytes));
    std::os::unix::fs::symlink(link_target, target)
        .with_context(|| format!("create symlink {}", target.display()))?;
    Ok(())
}

#[cfg(not(unix))]
fn create_symlink(target: &Path, link_bytes: &[u8]) -> VcsResult<()> {
    fs::write(target, link_bytes)
        .with_context(|| format!("write symlink fallback {}", target.display()))?;
    Ok(())
}

#[cfg(unix)]
fn set_mode_if_unix(path: &Path, dst_mode: &str) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if dst_mode == "100755" { 0o755 } else { 0o644 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_mode_if_unix(_path: &Path, _dst_mode: &str) -> anyhow::Result<()> {
    Ok(())
}

pub(crate) fn prune_empty_parents(workspace: &Path, start: Option<&Path>) {
    let mut cur = start;
    while let Some(dir) = cur {
        if dir == workspace || !dir.starts_with(workspace) {
            break;
        }
        match fs::read_dir(dir) {
            Ok(mut entries) => {
                if entries.next().is_some() {
                    break;
                }
                if fs::remove_dir(dir).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
        cur = dir.parent();
    }
}

fn normalize_filter_paths(paths: Option<&[String]>) -> VcsResult<Vec<String>> {
    let Some(raw) = paths else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        let trimmed = item.trim().trim_start_matches("./");
        ensure_safe_rel_path(trimmed)?;
        out.push(trimmed.to_string());
    }
    Ok(out)
}

pub(crate) fn ensure_no_symlink_ancestors(workspace: &Path, rel: &str) -> VcsResult<()> {
    let comps: Vec<_> = Path::new(rel)
        .components()
        .filter_map(|comp| match comp {
            Component::Normal(part) => Some(part),
            _ => None,
        })
        .collect();
    if comps.len() <= 1 {
        return Ok(());
    }
    let mut cur = workspace.to_path_buf();
    for part in &comps[..comps.len() - 1] {
        cur.push(part);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(WorkspaceVcsError::BadRequest(format!(
                        "refusing to traverse symlinked directory '{}' during checkpoint restore",
                        cur.display()
                    )));
                }
                if !meta.is_dir() {
                    return Err(WorkspaceVcsError::BadRequest(format!(
                        "non-directory ancestor '{}' blocks checkpoint restore",
                        cur.display()
                    )));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
            Err(err) => {
                return Err(WorkspaceVcsError::Internal(
                    anyhow::Error::from(err).context(format!("stat {}", cur.display())),
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn ensure_safe_rel_path(rel: &str) -> VcsResult<()> {
    if rel.is_empty() {
        return Err(WorkspaceVcsError::BadRequest(
            "checkpoint path cannot be empty".to_string(),
        ));
    }
    if rel.starts_with('/') || rel.starts_with('\\') || rel.contains('\0') {
        return Err(WorkspaceVcsError::BadRequest(format!(
            "invalid relative checkpoint path '{rel}'"
        )));
    }
    let mut normalized = Vec::new();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(part) => normalized.push(part.to_string_lossy()),
            Component::CurDir => {}
            _ => {
                return Err(WorkspaceVcsError::BadRequest(format!(
                    "unsafe checkpoint path '{rel}'"
                )));
            }
        }
    }
    if normalized.is_empty() {
        return Err(WorkspaceVcsError::BadRequest(format!(
            "invalid relative checkpoint path '{rel}'"
        )));
    }
    let first = normalized[0].as_ref();
    let lower_first = first.to_ascii_lowercase();
    let is_protected_git = lower_first == ".git"
        || lower_first.starts_with(".git\\")
        || lower_first.starts_with(".git/");
    let is_protected_checkpoints = lower_first == ".meerai"
        && normalized
            .get(1)
            .is_some_and(|second| second.eq_ignore_ascii_case("checkpoints"));
    if is_protected_git || is_protected_checkpoints {
        return Err(WorkspaceVcsError::BadRequest(format!(
            "protected path '{rel}' cannot be overwritten by checkpoint restore"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;
    use tempfile::TempDir;

    fn run_real_git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn init_real_git_repo(dir: &Path) {
        run_real_git(dir, &["init", "-b", "main"]);
        run_real_git(dir, &["config", "user.name", "Test"]);
        run_real_git(dir, &["config", "user.email", "test@example.com"]);
        run_real_git(dir, &["config", "commit.gpgsign", "false"]);
    }

    #[test]
    fn checkpoints_plain_directory_lifecycle_diff_and_undo() {
        let ws = TempDir::new().unwrap();
        let data = TempDir::new().unwrap();
        fs::write(ws.path().join("README.md"), "v1\n").unwrap();
        fs::create_dir_all(ws.path().join("src")).unwrap();
        fs::write(ws.path().join("src/main.rs"), "fn main() {}\n").unwrap();

        let cp1 = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "initial".to_string(),
                created_by: "orch".to_string(),
                reason: Some("baseline".to_string()),
                snapshot_id: Some("ssnap_01".to_string()),
                tags: vec!["milestone".to_string(), "milestone".to_string()],
            },
        )
        .unwrap();
        assert_eq!(cp1.files_tracked, 2);
        assert_eq!(cp1.files_changed, 2);
        assert_eq!(cp1.snapshot_id.as_deref(), Some("ssnap_01"));
        assert_eq!(cp1.tags, vec!["milestone"]);
        assert!(!ws.path().join(".git").exists());

        fs::write(ws.path().join("README.md"), "v2\n").unwrap();
        fs::write(ws.path().join("extra.txt"), "added\n").unwrap();
        fs::remove_file(ws.path().join("src/main.rs")).unwrap();

        let diff = diff_checkpoint(ws.path(), Some(data.path()), &cp1.id, None, true).unwrap();
        assert_eq!(diff.files_changed, 3);
        assert_eq!(diff.to_ref, "working_tree");
        assert!(diff.patch.as_deref().unwrap_or("").contains("+v2"));

        let restore = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp1.id,
            None,
            "orch",
            Some("revert bad edits"),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(ws.path().join("README.md")).unwrap(),
            "v1\n"
        );
        assert_eq!(
            fs::read_to_string(ws.path().join("src/main.rs")).unwrap(),
            "fn main() {}\n"
        );
        assert!(!ws.path().join("extra.txt").exists());
        assert!(
            restore
                .safety_checkpoint
                .label
                .starts_with("auto-pre-restore")
        );

        restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &restore.safety_checkpoint.id,
            None,
            "orch",
            None,
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(ws.path().join("README.md")).unwrap(),
            "v2\n"
        );
        assert_eq!(
            fs::read_to_string(ws.path().join("extra.txt")).unwrap(),
            "added\n"
        );
        assert!(!ws.path().join("src/main.rs").exists());

        let listed = list_checkpoints(ws.path(), Some(data.path()), 10).unwrap();
        assert_eq!(listed.len(), 3);
    }

    #[test]
    fn legacy_commit_metadata_deserializes_without_snapshot_or_tags() {
        let body = "chk-1: old\n\n{\"id\":\"chk-1\",\"label\":\"old\",\"tree_oid\":\"def456\",\"created_at_ms\":1,\"created_by\":\"orch\",\"files_tracked\":2,\"files_changed\":1}\n";
        let summary = parse_commit_body("abc123", "def456", body).unwrap();
        assert_eq!(summary.id, "chk-1");
        assert_eq!(summary.snapshot_id, None);
        assert!(summary.tags.is_empty());
    }

    #[test]
    fn prune_checkpoints_removes_old_tags_and_keeps_head() {
        let ws = TempDir::new().unwrap();
        let data = TempDir::new().unwrap();
        fs::write(ws.path().join("f.txt"), "1\n").unwrap();
        let c1 = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "one".to_string(),
                created_by: "test".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();
        fs::write(ws.path().join("f.txt"), "2\n").unwrap();
        let c2 = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "two".to_string(),
                created_by: "test".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();
        fs::write(ws.path().join("f.txt"), "3\n").unwrap();
        let c3 = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "three".to_string(),
                created_by: "test".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();

        let removed = prune_checkpoints(ws.path(), Some(data.path()), 2).unwrap();
        assert_eq!(removed, 1);

        let repo_dir = checkpoint_repo_dir(Some(data.path()), ws.path());
        let repo = open_shadow_repo(&canonical_workspace(ws.path()), &repo_dir).unwrap();
        assert!(
            resolve_ref_oid(&repo, &format!("{CHECKPOINTS_TAG_PREFIX}{}", c1.id))
                .unwrap()
                .is_none()
        );
        assert!(
            resolve_ref_oid(&repo, &format!("{CHECKPOINTS_TAG_PREFIX}{}", c2.id))
                .unwrap()
                .is_some()
        );
        assert!(
            resolve_ref_oid(&repo, &format!("{CHECKPOINTS_TAG_PREFIX}{}", c3.id))
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn checkpoints_preserve_real_git_head_index_and_ignored_files() {
        let ws = TempDir::new().unwrap();
        let data = TempDir::new().unwrap();
        init_real_git_repo(ws.path());

        fs::write(ws.path().join(".gitignore"), "target/\n").unwrap();
        fs::write(ws.path().join("app.txt"), "committed\n").unwrap();
        fs::write(ws.path().join("staged.txt"), "stage v1\n").unwrap();
        run_real_git(ws.path(), &["add", ".gitignore", "app.txt"]);
        run_real_git(ws.path(), &["commit", "-m", "initial commit"]);
        run_real_git(ws.path(), &["add", "staged.txt"]);
        fs::create_dir_all(ws.path().join("target")).unwrap();
        fs::write(ws.path().join("target/build.bin"), "keep-me").unwrap();

        let head_before = run_real_git(ws.path(), &["rev-parse", "HEAD"]);
        let status_before = run_real_git(ws.path(), &["status", "--porcelain"]);

        let cp1 = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "before worker".to_string(),
                created_by: "orch".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();

        assert_eq!(run_real_git(ws.path(), &["rev-parse", "HEAD"]), head_before);
        assert_eq!(
            run_real_git(ws.path(), &["status", "--porcelain"]),
            status_before
        );

        fs::write(ws.path().join("app.txt"), "corrupted\n").unwrap();
        fs::write(ws.path().join("other.txt"), "touched\n").unwrap();
        let _cp2 = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "after worker".to_string(),
                created_by: "orch".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();

        restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp1.id,
            Some(&["app.txt".to_string()]),
            "orch",
            None,
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(ws.path().join("app.txt")).unwrap(),
            "committed\n"
        );
        assert_eq!(
            fs::read_to_string(ws.path().join("other.txt")).unwrap(),
            "touched\n"
        );
        assert_eq!(
            fs::read_to_string(ws.path().join("target/build.bin")).unwrap(),
            "keep-me"
        );
        assert_eq!(run_real_git(ws.path(), &["rev-parse", "HEAD"]), head_before);
    }

    #[test]
    fn studio_snapshot_and_proxy_caches_are_excluded() {
        let ws = TempDir::new().unwrap();
        let data = TempDir::new().unwrap();
        fs::write(ws.path().join("README.md"), "ok\n").unwrap();
        fs::create_dir_all(ws.path().join("studio/renders")).unwrap();
        fs::write(ws.path().join("studio/renders/render.png"), "png").unwrap();
        fs::create_dir_all(ws.path().join("studio/proxies")).unwrap();
        fs::write(ws.path().join("studio/proxies/frame.jpg"), "jpg").unwrap();

        let cp = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "exclude caches".to_string(),
                created_by: "studio".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();
        assert_eq!(cp.files_tracked, 1);
    }

    #[test]
    fn restore_rejects_unsafe_paths() {
        let ws = TempDir::new().unwrap();
        let data = TempDir::new().unwrap();
        fs::write(ws.path().join("a.txt"), "ok\n").unwrap();
        let cp = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "init".to_string(),
                created_by: "orch".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();

        let err1 = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp.id,
            Some(&["../escape.txt".to_string()]),
            "orch",
            None,
        )
        .unwrap_err();
        assert!(matches!(err1, WorkspaceVcsError::BadRequest(_)));

        let err2 = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp.id,
            Some(&[".git/HEAD".to_string()]),
            "orch",
            None,
        )
        .unwrap_err();
        assert!(matches!(err2, WorkspaceVcsError::BadRequest(_)));

        let err3 = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp.id,
            Some(&[".GIT/HEAD".to_string()]),
            "orch",
            None,
        )
        .unwrap_err();
        assert!(matches!(err3, WorkspaceVcsError::BadRequest(_)));

        let err4 = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp.id,
            Some(&["./.MEERAI/Checkpoints/ref".to_string()]),
            "orch",
            None,
        )
        .unwrap_err();
        assert!(matches!(err4, WorkspaceVcsError::BadRequest(_)));
    }

    #[cfg(unix)]
    #[test]
    fn restore_replaces_regular_file_with_symlink_and_blocks_symlink_ancestor_traversal() {
        let ws = TempDir::new().unwrap();
        let data = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let outside_file = outside.path().join("file.txt");
        fs::write(&outside_file, "untouched\n").unwrap();

        fs::write(ws.path().join("target.txt"), "real\n").unwrap();
        std::os::unix::fs::symlink("target.txt", ws.path().join("link")).unwrap();
        fs::create_dir_all(ws.path().join("sub")).unwrap();
        fs::write(ws.path().join("sub/file.txt"), "inside\n").unwrap();

        let cp1 = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "with\x1esymlink\x1d\nlabel".to_string(),
                created_by: "orch".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();
        assert!(!cp1.label.contains('\x1e'));
        assert!(!cp1.label.contains('\x1d'));

        let listed = list_checkpoints(ws.path(), Some(data.path()), 10).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, cp1.id);

        let tree_oid_prefix = &cp1.tree_oid[..8];
        let err_tree = diff_checkpoint(ws.path(), Some(data.path()), tree_oid_prefix, None, false)
            .unwrap_err();
        assert!(matches!(err_tree, WorkspaceVcsError::NotFound(_)));

        fs::remove_file(ws.path().join("link")).unwrap();
        fs::write(ws.path().join("link"), "regular file now\n").unwrap();

        restore_checkpoint(ws.path(), Some(data.path()), &cp1.id, None, "orch", None).unwrap();
        let link_meta = fs::symlink_metadata(ws.path().join("link")).unwrap();
        assert!(link_meta.file_type().is_symlink());

        fs::remove_dir_all(ws.path().join("sub")).unwrap();
        std::os::unix::fs::symlink(outside.path(), ws.path().join("sub")).unwrap();

        let err_escape = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp1.id,
            Some(&["sub/file.txt".to_string()]),
            "orch",
            None,
        )
        .unwrap_err();
        assert!(matches!(err_escape, WorkspaceVcsError::BadRequest(_)));
        assert_eq!(fs::read_to_string(&outside_file).unwrap(), "untouched\n");

        restore_checkpoint(ws.path(), Some(data.path()), &cp1.id, None, "orch", None).unwrap();
        assert!(
            !fs::symlink_metadata(ws.path().join("sub"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(ws.path().join("sub/file.txt")).unwrap(),
            "inside\n"
        );
        assert_eq!(fs::read_to_string(&outside_file).unwrap(), "untouched\n");
    }

    #[test]
    fn restore_does_not_delete_nested_git_repository() {
        let ws = TempDir::new().unwrap();
        let data = TempDir::new().unwrap();
        fs::write(ws.path().join("root.txt"), "v1\n").unwrap();

        let cp1 = create_checkpoint(
            ws.path(),
            Some(data.path()),
            CheckpointCreateRequest {
                label: "before nested repo".to_string(),
                created_by: "orch".to_string(),
                reason: None,
                snapshot_id: None,
                tags: vec![],
            },
        )
        .unwrap();

        let nested = ws.path().join("vendor/sub");
        fs::create_dir_all(&nested).unwrap();
        init_real_git_repo(&nested);
        fs::write(nested.join("lib.rs"), "pub fn ok() {}\n").unwrap();
        run_real_git(&nested, &["add", "lib.rs"]);
        run_real_git(&nested, &["commit", "-m", "nested"]);

        let report =
            restore_checkpoint(ws.path(), Some(data.path()), &cp1.id, None, "orch", None).unwrap();
        assert!(nested.join("lib.rs").exists());
        assert!(report.changed_paths.is_empty());
    }

    #[test]
    fn checkpoint_repo_dir_absolutizes_relative_data_dir() {
        let ws = TempDir::new().unwrap();
        fs::write(ws.path().join("a.txt"), "hello\n").unwrap();
        let rel_data = Path::new("target/test-rel-checkpoints-data");
        let resolved = checkpoint_repo_dir(Some(rel_data), ws.path());
        assert!(resolved.is_absolute());
    }
}
