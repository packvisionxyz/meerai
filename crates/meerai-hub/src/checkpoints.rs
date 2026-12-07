use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::HubError;

type HubResult<T> = Result<T, HubError>;

const EMPTY_TREE_OID: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const CHECKPOINTS_HEAD_REF: &str = "refs/heads/checkpoints";
const CHECKPOINTS_TAG_PREFIX: &str = "refs/meerai/checkpoints/";
const MAX_PATCH_BYTES: usize = 24 * 1024;
const SHADOW_EXCLUDE_CONTENT: &str = "\
.git
.git/**
.meerai/checkpoints
.meerai/checkpoints/**
.meerai/notifications.jsonc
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
) -> HubResult<CheckpointSummary> {
    let canon = validate_workspace(workspace)?;
    let label: String = req
        .label
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_string();
    if label.is_empty() {
        return Err(HubError::BadRequest(
            "checkpoint label cannot be empty".to_string(),
        ));
    }
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex
        .lock()
        .map_err(|_| HubError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned")))?;

    create_checkpoint_locked(&canon, &repo_dir, label, req.created_by, req.reason)
}

pub fn list_checkpoints(
    workspace: &Path,
    data_dir: Option<&Path>,
    limit: usize,
) -> HubResult<Vec<CheckpointSummary>> {
    let canon = validate_workspace(workspace)?;
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    if !repo_dir.join("HEAD").exists() {
        return Ok(Vec::new());
    }
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex
        .lock()
        .map_err(|_| HubError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned")))?;

    list_checkpoints_locked(&canon, &repo_dir, limit.clamp(1, 200))
}

pub fn diff_checkpoint(
    workspace: &Path,
    data_dir: Option<&Path>,
    from_ref: &str,
    to_ref: Option<&str>,
    include_patch: bool,
) -> HubResult<CheckpointDiff> {
    let canon = validate_workspace(workspace)?;
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    if !repo_dir.join("HEAD").exists() {
        return Err(HubError::NotFound(
            "no workspace checkpoints exist yet".to_string(),
        ));
    }
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex
        .lock()
        .map_err(|_| HubError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned")))?;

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
) -> HubResult<CheckpointRestoreReport> {
    let canon = validate_workspace(workspace)?;
    let normalized_paths = normalize_filter_paths(paths)?;
    let repo_dir = checkpoint_repo_dir(data_dir, &canon);
    if !repo_dir.join("HEAD").exists() {
        return Err(HubError::NotFound(
            "no workspace checkpoints exist yet".to_string(),
        ));
    }
    let repo_mutex = lock_repo(&repo_dir)?;
    let _guard = repo_mutex
        .lock()
        .map_err(|_| HubError::Internal(anyhow::anyhow!("checkpoint repo lock poisoned")))?;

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
                return Err(HubError::Internal(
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
        let content = blobs
            .get(&item.dst_oid)
            .ok_or_else(|| HubError::Internal(anyhow::anyhow!("missing blob {}", item.dst_oid)))?;
        write_restored_entry(&canon, &item.path, &item.dst_mode, content)?;
        files_restored += 1;
    }

    let index_path = repo_dir.join("index");
    let _ = run_git_status(&canon, &repo_dir, &index_path, &["add", "-A", "--", "."]);

    Ok(CheckpointRestoreReport {
        restored_to: target,
        safety_checkpoint: safety,
        files_restored,
        files_deleted,
        partial_paths: normalized_paths,
        changed_paths,
    })
}

fn create_checkpoint_locked(
    canon: &Path,
    repo_dir: &Path,
    label: String,
    created_by: String,
    reason: Option<String>,
) -> HubResult<CheckpointSummary> {
    ensure_shadow_repo(canon, repo_dir)?;
    let index_path = repo_dir.join("index");

    run_git_checked(canon, repo_dir, &index_path, &["add", "-A", "--", "."])?;
    let tree_oid = run_git_checked(canon, repo_dir, &index_path, &["write-tree"])?
        .trim()
        .to_string();

    let parent_commit = resolve_ref_oid(canon, repo_dir, &index_path, CHECKPOINTS_HEAD_REF)?;
    let parent_meta = if let Some(ref oid) = parent_commit {
        read_commit_summary(canon, repo_dir, &index_path, oid)?
    } else {
        None
    };

    let files_tracked = count_tree_files(canon, repo_dir, &index_path, &tree_oid)?;
    let base_tree = parent_meta
        .as_ref()
        .map(|p| p.tree_oid.as_str())
        .unwrap_or(EMPTY_TREE_OID);
    let files_changed = count_changed_files(canon, repo_dir, &index_path, base_tree, &tree_oid)?;

    let created_at_ms = now_ms();
    let id = allocate_checkpoint_id(canon, repo_dir, &index_path, created_at_ms)?;
    let parent_id = parent_meta.map(|p| p.id);

    let meta = StoredCommitMeta {
        id: id.clone(),
        label: label.clone(),
        tree_oid: tree_oid.clone(),
        parent_id: parent_id.clone(),
        created_at_ms,
        created_by: created_by.clone(),
        reason: reason.clone(),
        files_tracked,
        files_changed,
    };
    let meta_json = serde_json::to_string(&meta).context("serialize checkpoint metadata")?;
    let commit_msg = format!("{id}: {label}\n\n{meta_json}\n");

    let mut commit_args = vec!["commit-tree", &tree_oid];
    if let Some(ref parent_oid) = parent_commit {
        commit_args.push("-p");
        commit_args.push(parent_oid);
    }
    commit_args.push("-F");
    commit_args.push("-");

    let commit_oid = run_git_with_stdin(
        canon,
        repo_dir,
        &index_path,
        &commit_args,
        commit_msg.as_bytes(),
    )?
    .trim()
    .to_string();

    run_git_checked(
        canon,
        repo_dir,
        &index_path,
        &["update-ref", CHECKPOINTS_HEAD_REF, &commit_oid],
    )?;
    let tag_ref = format!("{CHECKPOINTS_TAG_PREFIX}{id}");
    run_git_checked(
        canon,
        repo_dir,
        &index_path,
        &["update-ref", &tag_ref, &commit_oid],
    )?;

    Ok(CheckpointSummary {
        id,
        label,
        commit_oid,
        tree_oid,
        parent_id,
        created_at_ms,
        created_by,
        reason,
        files_tracked,
        files_changed,
    })
}

fn list_checkpoints_locked(
    canon: &Path,
    repo_dir: &Path,
    limit: usize,
) -> HubResult<Vec<CheckpointSummary>> {
    let index_path = repo_dir.join("index");
    let Some(_head_oid) = resolve_ref_oid(canon, repo_dir, &index_path, CHECKPOINTS_HEAD_REF)?
    else {
        return Ok(Vec::new());
    };

    let limit_arg = limit.to_string();
    let raw = run_git_bytes(
        canon,
        repo_dir,
        &index_path,
        &[
            "log",
            "-z",
            "-n",
            &limit_arg,
            "--format=%H%x1e%T%x1e%B",
            CHECKPOINTS_HEAD_REF,
        ],
    )?;

    let mut out = Vec::new();
    for record in raw.split(|b| *b == 0) {
        let text = String::from_utf8_lossy(record);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(summary) = parse_log_record(trimmed) {
            out.push(summary);
        }
    }
    Ok(out)
}

fn resolve_checkpoint_locked(
    canon: &Path,
    repo_dir: &Path,
    spec: &str,
) -> HubResult<CheckpointSummary> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(HubError::BadRequest(
            "checkpoint id cannot be empty".to_string(),
        ));
    }
    let index_path = repo_dir.join("index");
    let oid = if trimmed.eq_ignore_ascii_case("latest") {
        resolve_ref_oid(canon, repo_dir, &index_path, CHECKPOINTS_HEAD_REF)?
            .ok_or_else(|| HubError::NotFound("no workspace checkpoints exist yet".to_string()))?
    } else {
        let tag_ref = format!("{CHECKPOINTS_TAG_PREFIX}{trimmed}");
        if let Some(oid) = resolve_ref_oid(canon, repo_dir, &index_path, &tag_ref)? {
            oid
        } else if trimmed.len() >= 6 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
            let commit_spec = format!("{trimmed}^{{commit}}");
            resolve_ref_oid(canon, repo_dir, &index_path, &commit_spec)?.ok_or_else(|| {
                HubError::NotFound(format!("workspace checkpoint '{trimmed}' not found"))
            })?
        } else {
            return Err(HubError::NotFound(format!(
                "workspace checkpoint '{trimmed}' not found"
            )));
        }
    };

    read_commit_summary(canon, repo_dir, &index_path, &oid)?.ok_or_else(|| {
        HubError::NotFound(format!("workspace checkpoint '{trimmed}' metadata missing"))
    })
}

fn snapshot_working_tree_readonly(
    canon: &Path,
    repo_dir: &Path,
) -> HubResult<(String, TempIndexGuard)> {
    let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_index = repo_dir.join(format!("tmp-diff-{}-{seq}.index", std::process::id()));
    let main_index = repo_dir.join("index");
    if main_index.exists() {
        let _ = fs::copy(&main_index, &tmp_index);
    }
    let guard = TempIndexGuard {
        path: tmp_index.clone(),
    };
    run_git_checked(canon, repo_dir, &tmp_index, &["add", "-A", "--", "."])?;
    let tree_oid = run_git_checked(canon, repo_dir, &tmp_index, &["write-tree"])?
        .trim()
        .to_string();
    Ok((tree_oid, guard))
}

fn ensure_shadow_repo(canon: &Path, repo_dir: &Path) -> HubResult<()> {
    if !repo_dir.join("HEAD").exists() {
        fs::create_dir_all(repo_dir)
            .with_context(|| format!("create shadow repo dir {}", repo_dir.display()))?;
        let output = Command::new("git")
            .args(["init", "--bare", repo_dir.to_string_lossy().as_ref()])
            .current_dir(canon)
            .output()
            .with_context(|| "execute git init --bare")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(HubError::Internal(anyhow::anyhow!(
                "git init --bare failed: {}",
                stderr.trim()
            )));
        }
    }
    ensure_shadow_exclude(repo_dir)
}

fn ensure_shadow_exclude(repo_dir: &Path) -> HubResult<()> {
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

fn validate_workspace(workspace: &Path) -> HubResult<PathBuf> {
    let canon = canonical_workspace(workspace);
    if !canon.is_dir() {
        return Err(HubError::BadRequest(format!(
            "workspace directory '{}' does not exist",
            workspace.display()
        )));
    }
    Ok(canon)
}

fn lock_repo(repo_dir: &Path) -> HubResult<Arc<Mutex<()>>> {
    let map = REPO_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map
        .lock()
        .map_err(|_| HubError::Internal(anyhow::anyhow!("checkpoint lock map poisoned")))?;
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

fn allocate_checkpoint_id(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    created_at_ms: i64,
) -> HubResult<String> {
    for _ in 0..16 {
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("chk-{created_at_ms}-{seq:04x}");
        let tag_ref = format!("{CHECKPOINTS_TAG_PREFIX}{id}");
        if resolve_ref_oid(canon, repo_dir, index_path, &tag_ref)?.is_none() {
            return Ok(id);
        }
    }
    Err(HubError::Internal(anyhow::anyhow!(
        "failed to allocate unique checkpoint id"
    )))
}

fn resolve_ref_oid(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    reference: &str,
) -> HubResult<Option<String>> {
    let output = git_command(canon, repo_dir, index_path)
        .args(["rev-parse", "--verify", "--quiet", reference])
        .output()
        .with_context(|| format!("git rev-parse {reference}"))?;
    if !output.status.success() {
        return Ok(None);
    }
    let oid = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if oid.is_empty() {
        Ok(None)
    } else {
        Ok(Some(oid))
    }
}

fn read_commit_summary(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    commit_oid: &str,
) -> HubResult<Option<CheckpointSummary>> {
    let raw = run_git_bytes(
        canon,
        repo_dir,
        index_path,
        &["show", "-s", "--format=%H%x1e%T%x1e%B", commit_oid],
    )?;
    let text = String::from_utf8_lossy(&raw);
    Ok(parse_log_record(text.trim()))
}

fn parse_log_record(record: &str) -> Option<CheckpointSummary> {
    let mut parts = record.splitn(3, '\x1e');
    let commit_oid = parts.next()?.trim().to_string();
    let tree_oid_hdr = parts.next()?.trim().to_string();
    let body = parts.next()?.trim();

    let json_line = body
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with('{'))?;
    let meta: StoredCommitMeta = serde_json::from_str(json_line).ok()?;
    Some(CheckpointSummary {
        id: meta.id,
        label: meta.label,
        commit_oid,
        tree_oid: if meta.tree_oid.is_empty() {
            tree_oid_hdr
        } else {
            meta.tree_oid
        },
        parent_id: meta.parent_id,
        created_at_ms: meta.created_at_ms,
        created_by: meta.created_by,
        reason: meta.reason,
        files_tracked: meta.files_tracked,
        files_changed: meta.files_changed,
    })
}

fn count_tree_files(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    tree_oid: &str,
) -> HubResult<u64> {
    let raw = run_git_bytes(
        canon,
        repo_dir,
        index_path,
        &["ls-tree", "-r", "-z", "--name-only", tree_oid],
    )?;
    Ok(raw.split(|b| *b == 0).filter(|s| !s.is_empty()).count() as u64)
}

fn count_changed_files(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    from_tree: &str,
    to_tree: &str,
) -> HubResult<u64> {
    if from_tree == to_tree {
        return Ok(0);
    }
    let raw = run_git_bytes(
        canon,
        repo_dir,
        index_path,
        &[
            "diff-tree",
            "-r",
            "--no-renames",
            "-z",
            "--name-only",
            from_tree,
            to_tree,
        ],
    )?;
    Ok(raw.split(|b| *b == 0).filter(|s| !s.is_empty()).count() as u64)
}

fn diff_trees(
    canon: &Path,
    repo_dir: &Path,
    from_tree: &str,
    to_tree: &str,
    filter_paths: &[String],
) -> HubResult<Vec<DiffTreeItem>> {
    if from_tree == to_tree {
        return Ok(Vec::new());
    }
    let index_path = repo_dir.join("index");
    let mut args: Vec<&str> = Vec::new();
    if !filter_paths.is_empty() {
        args.push("--literal-pathspecs");
    }
    args.extend(["diff-tree", "-r", "--no-renames", "-z", from_tree, to_tree]);
    if !filter_paths.is_empty() {
        args.push("--");
        for path in filter_paths {
            args.push(path.as_str());
        }
    }
    let raw = run_git_bytes(canon, repo_dir, &index_path, &args)?;
    parse_diff_tree_raw(&raw)
}

fn parse_diff_tree_raw(raw: &[u8]) -> HubResult<Vec<DiffTreeItem>> {
    let mut items = Vec::new();
    let mut tokens = raw.split(|b| *b == 0);
    while let Some(meta_bytes) = tokens.next() {
        if meta_bytes.is_empty() {
            continue;
        }
        let meta = String::from_utf8_lossy(meta_bytes);
        let Some(path_bytes) = tokens.next() else {
            break;
        };
        let path = String::from_utf8_lossy(path_bytes).to_string();
        let trimmed = meta.strip_prefix(':').unwrap_or(meta.as_ref());
        let cols: Vec<&str> = trimmed.split_whitespace().collect();
        if cols.len() < 5 {
            return Err(HubError::Internal(anyhow::anyhow!(
                "unexpected diff-tree record: {meta}"
            )));
        }
        let src_mode = cols[0].to_string();
        let dst_mode = cols[1].to_string();
        let dst_oid = cols[3].to_string();
        let status = cols[4];
        let kind = match status.chars().next() {
            Some('A') => CheckpointDiffKind::Added,
            Some('M') => CheckpointDiffKind::Modified,
            Some('D') => CheckpointDiffKind::Deleted,
            Some('T') => CheckpointDiffKind::TypeChanged,
            other => {
                return Err(HubError::Internal(anyhow::anyhow!(
                    "unsupported diff-tree status '{other:?}' for {path}"
                )));
            }
        };
        items.push(DiffTreeItem {
            src_mode,
            dst_mode,
            dst_oid,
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
) -> HubResult<HashMap<String, (u64, u64)>> {
    if from_tree == to_tree {
        return Ok(HashMap::new());
    }
    let index_path = repo_dir.join("index");
    let raw = run_git_bytes(
        canon,
        repo_dir,
        &index_path,
        &[
            "diff-tree",
            "-r",
            "--no-renames",
            "--numstat",
            "-z",
            from_tree,
            to_tree,
        ],
    )?;
    let mut stats = HashMap::new();
    for entry in raw.split(|b| *b == 0) {
        if entry.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(entry);
        let mut parts = text.splitn(3, '\t');
        let Some(added_s) = parts.next() else {
            continue;
        };
        let Some(deleted_s) = parts.next() else {
            continue;
        };
        let Some(path) = parts.next() else {
            continue;
        };
        if let (Ok(added), Ok(deleted)) = (added_s.parse::<u64>(), deleted_s.parse::<u64>()) {
            stats.insert(path.to_string(), (added, deleted));
        }
    }
    Ok(stats)
}

fn diff_patch(
    canon: &Path,
    repo_dir: &Path,
    from_tree: &str,
    to_tree: &str,
) -> HubResult<(String, bool)> {
    let index_path = repo_dir.join("index");
    let raw = run_git_bytes(
        canon,
        repo_dir,
        &index_path,
        &["diff", "--no-renames", "--no-color", from_tree, to_tree],
    )?;
    let text = String::from_utf8_lossy(&raw);
    if text.len() <= MAX_PATCH_BYTES {
        return Ok((text.into_owned(), false));
    }
    let mut end = MAX_PATCH_BYTES;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut truncated = text[..end].to_string();
    truncated.push_str("\n...[diff truncated]...");
    Ok((truncated, true))
}

fn read_blobs_batch(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    oids: &[&str],
) -> HubResult<HashMap<String, Vec<u8>>> {
    let mut map = HashMap::new();
    if oids.is_empty() {
        return Ok(map);
    }

    let mut unique_oids = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &oid in oids {
        if seen.insert(oid) {
            unique_oids.push(oid);
        }
    }

    let mut input = String::new();
    for oid in &unique_oids {
        input.push_str(oid);
        input.push('\n');
    }

    let mut child = git_command(canon, repo_dir, index_path)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("spawn git cat-file --batch")?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input.as_bytes())
            .context("write oids to git cat-file --batch")?;
    }

    let mut stdout_buf = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        stdout
            .read_to_end(&mut stdout_buf)
            .context("read git cat-file --batch output")?;
    }
    let status = child.wait().context("wait git cat-file --batch")?;
    if !status.success() {
        let mut stderr_buf = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut stderr_buf);
        }
        return Err(HubError::Internal(anyhow::anyhow!(
            "git cat-file --batch failed: {}",
            stderr_buf.trim()
        )));
    }

    let mut cursor = 0usize;
    for expected_oid in unique_oids {
        let nl_rel = stdout_buf[cursor..]
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(|| {
                HubError::Internal(anyhow::anyhow!(
                    "malformed git cat-file header for {expected_oid}"
                ))
            })?;
        let header = String::from_utf8_lossy(&stdout_buf[cursor..cursor + nl_rel]).to_string();
        cursor += nl_rel + 1;

        let cols: Vec<&str> = header.split_whitespace().collect();
        if cols.len() < 3 || cols[1] != "blob" {
            return Err(HubError::Internal(anyhow::anyhow!(
                "missing or non-blob git object in batch output: {header}"
            )));
        }
        let size: usize = cols[2]
            .parse()
            .with_context(|| format!("parse blob size from git cat-file header '{header}'"))?;
        let end = cursor + size;
        if end + 1 > stdout_buf.len() {
            return Err(HubError::Internal(anyhow::anyhow!(
                "truncated blob payload for {expected_oid}"
            )));
        }
        map.insert(cols[0].to_string(), stdout_buf[cursor..end].to_vec());
        cursor = end + 1;
    }

    Ok(map)
}

fn write_restored_entry(
    workspace: &Path,
    rel_path: &str,
    dst_mode: &str,
    content: &[u8],
) -> HubResult<()> {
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
        return Err(HubError::Internal(
            err.context(format!("restore file {}", target.display())),
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn create_symlink(target: &Path, link_bytes: &[u8]) -> HubResult<()> {
    use std::os::unix::ffi::OsStrExt;
    let link_target = Path::new(std::ffi::OsStr::from_bytes(link_bytes));
    std::os::unix::fs::symlink(link_target, target)
        .with_context(|| format!("create symlink {}", target.display()))?;
    Ok(())
}

#[cfg(not(unix))]
fn create_symlink(target: &Path, link_bytes: &[u8]) -> HubResult<()> {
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

fn prune_empty_parents(workspace: &Path, start: Option<&Path>) {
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

fn normalize_filter_paths(paths: Option<&[String]>) -> HubResult<Vec<String>> {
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

fn ensure_no_symlink_ancestors(workspace: &Path, rel: &str) -> HubResult<()> {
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
                    return Err(HubError::BadRequest(format!(
                        "refusing to traverse symlinked directory '{}' during checkpoint restore",
                        cur.display()
                    )));
                }
                if !meta.is_dir() {
                    return Err(HubError::BadRequest(format!(
                        "non-directory ancestor '{}' blocks checkpoint restore",
                        cur.display()
                    )));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
            Err(err) => {
                return Err(HubError::Internal(
                    anyhow::Error::from(err).context(format!("stat {}", cur.display())),
                ));
            }
        }
    }
    Ok(())
}

fn ensure_safe_rel_path(rel: &str) -> HubResult<()> {
    if rel.is_empty() {
        return Err(HubError::BadRequest(
            "checkpoint path cannot be empty".to_string(),
        ));
    }
    if rel.starts_with('/') || rel.starts_with('\\') || rel.contains('\0') {
        return Err(HubError::BadRequest(format!(
            "invalid relative checkpoint path '{rel}'"
        )));
    }
    let mut normalized = Vec::new();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(part) => normalized.push(part.to_string_lossy()),
            Component::CurDir => {}
            _ => {
                return Err(HubError::BadRequest(format!(
                    "unsafe checkpoint path '{rel}'"
                )));
            }
        }
    }
    if normalized.is_empty() {
        return Err(HubError::BadRequest(format!(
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
        return Err(HubError::BadRequest(format!(
            "protected path '{rel}' cannot be overwritten by checkpoint restore"
        )));
    }
    Ok(())
}

fn git_command(canon: &Path, repo_dir: &Path, index_path: &Path) -> Command {
    let mut cmd = Command::new("git");
    let git_dir_os: OsString = repo_dir.as_os_str().to_os_string();
    let work_tree_os: OsString = canon.as_os_str().to_os_string();
    let index_os: OsString = index_path.as_os_str().to_os_string();
    cmd.env("GIT_DIR", git_dir_os)
        .env("GIT_WORK_TREE", work_tree_os)
        .env("GIT_INDEX_FILE", index_os)
        .env("GIT_AUTHOR_NAME", "meerai-hub")
        .env("GIT_AUTHOR_EMAIL", "hub@meerai.local")
        .env("GIT_COMMITTER_NAME", "meerai-hub")
        .env("GIT_COMMITTER_EMAIL", "hub@meerai.local")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.quotepath=false",
            "-c",
            "core.fsmonitor=false",
        ])
        .current_dir(canon);
    cmd
}

fn run_git_status(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    args: &[&str],
) -> HubResult<()> {
    let _ = run_git_checked(canon, repo_dir, index_path, args)?;
    Ok(())
}

fn run_git_checked(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    args: &[&str],
) -> HubResult<String> {
    let bytes = run_git_bytes(canon, repo_dir, index_path, args)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn run_git_bytes(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    args: &[&str],
) -> HubResult<Vec<u8>> {
    let output = git_command(canon, repo_dir, index_path)
        .args(args)
        .output()
        .with_context(|| format!("execute git {:?}", args))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(HubError::Internal(anyhow::anyhow!(
            "git {:?} failed: {}",
            args,
            stderr.trim()
        )));
    }
    Ok(output.stdout)
}

fn run_git_with_stdin(
    canon: &Path,
    repo_dir: &Path,
    index_path: &Path,
    args: &[&str],
    stdin_bytes: &[u8],
) -> HubResult<String> {
    let mut child = git_command(canon, repo_dir, index_path)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("spawn git {:?}", args))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(stdin_bytes)
            .with_context(|| format!("write stdin to git {:?}", args))?;
    }
    let output = child
        .wait_with_output()
        .with_context(|| format!("wait git {:?}", args))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(HubError::Internal(anyhow::anyhow!(
            "git {:?} failed: {}",
            args,
            stderr.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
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
            },
        )
        .unwrap();
        assert_eq!(cp1.files_tracked, 2);
        assert_eq!(cp1.files_changed, 2);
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
        assert!(matches!(err1, HubError::BadRequest(_)));

        let err2 = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp.id,
            Some(&[".git/HEAD".to_string()]),
            "orch",
            None,
        )
        .unwrap_err();
        assert!(matches!(err2, HubError::BadRequest(_)));

        let err3 = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp.id,
            Some(&[".GIT/HEAD".to_string()]),
            "orch",
            None,
        )
        .unwrap_err();
        assert!(matches!(err3, HubError::BadRequest(_)));

        let err4 = restore_checkpoint(
            ws.path(),
            Some(data.path()),
            &cp.id,
            Some(&["./.MEERAI/Checkpoints/ref".to_string()]),
            "orch",
            None,
        )
        .unwrap_err();
        assert!(matches!(err4, HubError::BadRequest(_)));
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
        assert!(matches!(err_tree, HubError::NotFound(_)));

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
        assert!(matches!(err_escape, HubError::BadRequest(_)));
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
