use std::collections::HashSet;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use meerai_core::env::now_millis;
use meerai_store::Store;
use rusqlite::{OptionalExtension, params};

use crate::ids::{SessionId, TurnId};

const MAX_SNAPSHOT_BYTES: u64 = 2 * 1024 * 1024;
const KEEP_TURNS: usize = 100;

static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct SnapshotStore {
    store: Store,
    session_id: SessionId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub restored: Vec<PathBuf>,
    pub deleted: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
enum PreviousTarget {
    Missing,
    File(Vec<u8>),
}

#[derive(Clone, Debug)]
enum AppliedOp {
    Restored {
        target: PathBuf,
        previous: PreviousTarget,
    },
    Deleted {
        target: PathBuf,
        content: Option<Vec<u8>>,
    },
}

#[derive(Clone, Debug)]
struct SnapshotRow {
    rel_path: String,
    existed: bool,
    content_zstd: Option<Vec<u8>>,
}

enum CaptureSource {
    Missing,
    Skipped,
    File(Vec<u8>),
}

impl SnapshotStore {
    pub fn new(store: Store, session_id: SessionId) -> Self {
        Self { store, session_id }
    }

    pub async fn capture(
        &self,
        turn_id: &TurnId,
        workspace: &Path,
        path: &Path,
    ) -> Result<Option<PathBuf>> {
        let store = self.clone();
        let turn_id = turn_id.clone();
        let workspace = workspace.to_path_buf();
        let path = path.to_path_buf();
        tokio::task::spawn_blocking(move || store.capture_blocking(&turn_id, &workspace, &path))
            .await
            .context("snapshot task failed")?
    }

    pub async fn restore(&self, turn_id: &TurnId, workspace: &Path) -> Result<RestoreReport> {
        let store = self.clone();
        let turn_id = turn_id.clone();
        let workspace = workspace.to_path_buf();
        tokio::task::spawn_blocking(move || store.restore_blocking(&turn_id, &workspace))
            .await
            .context("restore task failed")?
    }

    pub async fn restore_turns(
        &self,
        turn_ids: &[TurnId],
        workspace: &Path,
    ) -> Result<RestoreReport> {
        if turn_ids.is_empty() {
            return Ok(RestoreReport::default());
        }
        let store = self.clone();
        let turn_ids = turn_ids.to_vec();
        let workspace = workspace.to_path_buf();
        tokio::task::spawn_blocking(move || store.restore_turns_blocking(&turn_ids, &workspace))
            .await
            .context("restore task failed")?
    }

    fn capture_blocking(
        &self,
        turn_id: &TurnId,
        workspace: &Path,
        path: &Path,
    ) -> Result<Option<PathBuf>> {
        let (full, relative) = resolve_capture_target(workspace, path)?;
        if self.entry_exists(turn_id, &relative)? {
            return Ok(None);
        }

        let bytes = match read_capture_source(&full)? {
            CaptureSource::Missing => {
                self.insert_entry(turn_id, &relative, false, None)?;
                return Ok(None);
            }
            CaptureSource::Skipped => return Ok(None),
            CaptureSource::File(bytes) => bytes,
        };

        let compressed =
            zstd::stream::encode_all(bytes.as_slice(), 3).context("compress snapshot content")?;
        self.insert_entry(turn_id, &relative, true, Some(compressed))?;
        self.prune_turns()?;
        Ok(Some(full))
    }

    fn restore_blocking(&self, turn_id: &TurnId, workspace: &Path) -> Result<RestoreReport> {
        let rows = self.rows(turn_id)?;
        apply_rows(workspace, &rows)
    }

    fn restore_turns_blocking(
        &self,
        turn_ids: &[TurnId],
        workspace: &Path,
    ) -> Result<RestoreReport> {
        let mut seen = HashSet::new();
        let mut merged = Vec::new();
        for turn_id in turn_ids {
            for row in self.rows(turn_id)? {
                if seen.insert(row.rel_path.clone()) {
                    merged.push(row);
                }
            }
        }
        merged.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        apply_rows(workspace, &merged)
    }

    fn entry_exists(&self, turn_id: &TurnId, relative: &str) -> Result<bool> {
        let exists: Option<bool> = self.store.read(|conn| {
            Ok(conn
                .query_row(
                    "SELECT 1 FROM session_snapshots
                     WHERE session_id = ?1 AND turn_id = ?2 AND rel_path = ?3",
                    params![self.session_id.as_str(), turn_id.as_str(), relative],
                    |_| Ok(true),
                )
                .optional()?)
        })?;
        Ok(exists.unwrap_or(false))
    }

    fn insert_entry(
        &self,
        turn_id: &TurnId,
        relative: &str,
        existed: bool,
        content: Option<Vec<u8>>,
    ) -> Result<()> {
        self.store.immediate(|tx| {
            // Concurrent captures of the same path must not turn into a constraint error; the first
            // capture of a turn wins.
            tx.execute(
                "INSERT INTO session_snapshots
                    (session_id, turn_id, rel_path, existed, content_zstd, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(session_id, turn_id, rel_path) DO NOTHING",
                params![
                    self.session_id.as_str(),
                    turn_id.as_str(),
                    relative,
                    i64::from(existed),
                    content,
                    now_millis() as i64
                ],
            )?;
            Ok(())
        })
    }

    fn rows(&self, turn_id: &TurnId) -> Result<Vec<SnapshotRow>> {
        self.store.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT rel_path, existed, content_zstd FROM session_snapshots
                 WHERE session_id = ?1 AND turn_id = ?2 ORDER BY rel_path",
            )?;
            let rows =
                stmt.query_map(params![self.session_id.as_str(), turn_id.as_str()], |row| {
                    Ok(SnapshotRow {
                        rel_path: row.get(0)?,
                        existed: row.get::<_, i64>(1)? != 0,
                        content_zstd: row.get(2)?,
                    })
                })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    fn prune_turns(&self) -> Result<usize> {
        self.store.immediate(|tx| {
            let mut stmt = tx.prepare(
                "SELECT turn_id FROM session_snapshots
                 WHERE session_id = ?1 GROUP BY turn_id
                 ORDER BY MAX(created_at_ms) DESC LIMIT -1 OFFSET ?2",
            )?;
            let stale: Vec<String> = stmt
                .query_map(
                    params![self.session_id.as_str(), KEEP_TURNS as i64],
                    |row| row.get(0),
                )?
                .collect::<rusqlite::Result<_>>()?;
            drop(stmt);
            let mut removed = 0;
            for turn_id in stale {
                removed += tx.execute(
                    "DELETE FROM session_snapshots WHERE session_id = ?1 AND turn_id = ?2",
                    params![self.session_id.as_str(), turn_id],
                )?;
            }
            Ok(removed)
        })
    }
}

fn apply_rows(workspace: &Path, rows: &[SnapshotRow]) -> Result<RestoreReport> {
    let mut report = RestoreReport::default();
    let mut applied = Vec::new();
    for row in rows {
        if let Err(error) = apply_entry(workspace, row, &mut applied, &mut report) {
            return Err(roll_back(error, &applied));
        }
    }
    Ok(report)
}

fn open_nofollow_readonly(path: &Path) -> std::io::Result<fs::File> {
    let mut opts = fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        #[cfg(target_os = "macos")]
        opts.custom_flags(0x0100);
        #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86")))]
        opts.custom_flags(0o400000);
        #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
        opts.custom_flags(0o100000);
    }
    opts.open(path)
}

fn read_capture_source(path: &Path) -> Result<CaptureSource> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(CaptureSource::Missing),
        Err(error) => {
            return Err(error)
                .with_context(|| format!("failed to stat snapshot source {}", path.display()));
        }
    };
    if metadata.file_type().is_symlink() {
        bail!("refusing to snapshot symlink {}", path.display());
    }
    if !metadata.is_file() || metadata.len() > MAX_SNAPSHOT_BYTES {
        return Ok(CaptureSource::Skipped);
    }
    let file = match open_nofollow_readonly(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(CaptureSource::Missing),
        Err(error) => {
            return Err(error)
                .with_context(|| format!("failed to read snapshot source {}", path.display()));
        }
    };
    let open_meta = file
        .metadata()
        .with_context(|| format!("failed to stat snapshot source {}", path.display()))?;
    if open_meta.file_type().is_symlink() {
        bail!("refusing to snapshot symlink {}", path.display());
    }
    if !open_meta.is_file() || open_meta.len() > MAX_SNAPSHOT_BYTES {
        return Ok(CaptureSource::Skipped);
    }
    let mut bytes = Vec::with_capacity((open_meta.len() as usize).min(MAX_SNAPSHOT_BYTES as usize));
    file.take(MAX_SNAPSHOT_BYTES + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("failed to read snapshot source {}", path.display()))?;
    if bytes.len() as u64 > MAX_SNAPSHOT_BYTES {
        return Ok(CaptureSource::Skipped);
    }
    Ok(CaptureSource::File(bytes))
}

fn read_regular_file_nofollow(path: &Path) -> std::io::Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(std::io::Error::new(
            ErrorKind::InvalidInput,
            format!("refusing to follow symlink {}", path.display()),
        ));
    }
    if !meta.is_file() {
        return Err(std::io::Error::new(
            ErrorKind::IsADirectory,
            format!("target is not a regular file {}", path.display()),
        ));
    }
    let file = open_nofollow_readonly(path)?;
    let open_meta = file.metadata()?;
    if open_meta.file_type().is_symlink() || !open_meta.is_file() {
        return Err(std::io::Error::new(
            ErrorKind::InvalidInput,
            format!("target is not a regular file {}", path.display()),
        ));
    }
    let mut bytes = Vec::new();
    let mut reader = file.take(MAX_SNAPSHOT_BYTES + 1);
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn apply_entry(
    workspace: &Path,
    row: &SnapshotRow,
    applied: &mut Vec<AppliedOp>,
    report: &mut RestoreReport,
) -> Result<()> {
    let target = safe_join(workspace, &row.rel_path)?;
    if !row.existed {
        match fs::symlink_metadata(&target) {
            Ok(meta) if meta.file_type().is_symlink() => {
                bail!("refusing to remove symlink {}", target.display());
            }
            Ok(meta) if !meta.is_file() => {
                return Err(std::io::Error::new(
                    ErrorKind::IsADirectory,
                    format!("not a regular file: {}", target.display()),
                ))
                .with_context(|| format!("failed to remove {}", target.display()));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(error).with_context(|| format!("failed to stat {}", target.display()));
            }
            Ok(_) => {}
        }
        let removed = read_regular_file_nofollow(&target)
            .with_context(|| format!("failed to read {}", target.display()))?;
        if let Err(error) = fs::remove_file(&target) {
            return Err(error).with_context(|| format!("failed to remove {}", target.display()));
        }
        report.deleted.push(target.clone());
        applied.push(AppliedOp::Deleted {
            target,
            content: Some(removed),
        });
        return Ok(());
    }

    let Some(compressed) = row.content_zstd.as_deref() else {
        report.skipped.push(target);
        return Ok(());
    };
    let bytes = match zstd::stream::decode_all(compressed) {
        Ok(bytes) => bytes,
        Err(_) => {
            report.skipped.push(target);
            return Ok(());
        }
    };
    let previous = match fs::symlink_metadata(&target) {
        Ok(meta) if meta.file_type().is_symlink() => {
            bail!("refusing to overwrite symlink {}", target.display());
        }
        Ok(meta) if !meta.is_file() => {
            return Err(std::io::Error::new(
                ErrorKind::IsADirectory,
                format!("not a regular file: {}", target.display()),
            ))
            .with_context(|| format!("failed to restore {}", target.display()));
        }
        Ok(_) => PreviousTarget::File(
            read_regular_file_nofollow(&target)
                .with_context(|| format!("failed to read {}", target.display()))?,
        ),
        Err(error) if error.kind() == ErrorKind::NotFound => PreviousTarget::Missing,
        Err(error) => {
            return Err(error).with_context(|| format!("failed to stat {}", target.display()));
        }
    };
    stage_into_place(&target, &bytes)?;
    applied.push(AppliedOp::Restored {
        target: target.clone(),
        previous,
    });
    report.restored.push(target);
    Ok(())
}

fn stage_into_place(target: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let temp = staging_path(target);
    let staged = fs::write(&temp, bytes)
        .with_context(|| format!("failed to stage {}", temp.display()))
        .and_then(|()| keep_permissions(target, &temp))
        .and_then(|()| {
            fs::rename(&temp, target)
                .with_context(|| format!("failed to restore {}", target.display()))
        });
    if staged.is_err() {
        let _ = fs::remove_file(&temp);
    }
    staged
}

fn staging_path(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
    target.with_file_name(format!(
        ".{name}.meerai-restore-{}-{seq}.tmp",
        std::process::id()
    ))
}

fn keep_permissions(from: &Path, to: &Path) -> Result<()> {
    match fs::symlink_metadata(from) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            bail!(
                "refusing to read permissions from symlink {}",
                from.display()
            );
        }
        Ok(metadata) => fs::set_permissions(to, metadata.permissions())
            .with_context(|| format!("failed to set permissions on {}", to.display())),
        Err(_) => Ok(()),
    }
}

fn roll_back(error: anyhow::Error, applied: &[AppliedOp]) -> anyhow::Error {
    let failures = rollback(applied);
    if failures.is_empty() {
        return error;
    }
    anyhow::anyhow!("{error:#}; rollback failed: {}", failures.join("; "))
}

fn rollback(applied: &[AppliedOp]) -> Vec<String> {
    let mut failures = Vec::new();
    for op in applied.iter().rev() {
        match op {
            AppliedOp::Restored { target, previous } => match previous {
                PreviousTarget::File(content) => {
                    if let Err(error) = stage_into_place(target, content) {
                        failures.push(format!("{}: {error}", target.display()));
                    }
                }
                PreviousTarget::Missing => {
                    if let Err(error) = fs::remove_file(target)
                        && error.kind() != ErrorKind::NotFound
                    {
                        failures.push(format!("{}: {error}", target.display()));
                    }
                }
            },
            AppliedOp::Deleted {
                target,
                content: Some(content),
            } => {
                if let Err(error) = stage_into_place(target, content) {
                    failures.push(format!("{}: {error}", target.display()));
                }
            }
            AppliedOp::Deleted { content: None, .. } => {}
        }
    }
    failures
}

fn canonical_workspace(workspace: &Path) -> Result<PathBuf> {
    fs::canonicalize(workspace).with_context(|| {
        format!(
            "failed to canonicalize snapshot workspace {}",
            workspace.display()
        )
    })
}

fn resolve_capture_target(workspace: &Path, path: &Path) -> Result<(PathBuf, String)> {
    let workspace_canon = canonical_workspace(workspace)?;
    let relative = if path.is_absolute() {
        path.strip_prefix(workspace)
            .or_else(|_| path.strip_prefix(&workspace_canon))
            .with_context(|| format!("snapshot path {} is outside the workspace", path.display()))?
    } else {
        path
    };
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(name) => parts.push(name.to_string_lossy().to_string()),
            Component::CurDir => {}
            _ => bail!("invalid snapshot path {}", relative.display()),
        }
    }
    if parts.is_empty() {
        bail!("snapshot path is empty");
    }
    let rel_str = parts.join("/");
    let resolved = walk_no_symlinks(&workspace_canon, &parts)?;
    Ok((resolved, rel_str))
}

fn safe_join(root: &Path, relative: &str) -> Result<PathBuf> {
    let workspace_canon = canonical_workspace(root)?;
    let mut parts = Vec::new();
    for part in relative.split('/') {
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.contains('\\')
            || part.contains('\0')
        {
            bail!("invalid snapshot entry {relative}");
        }
        parts.push(part.to_string());
    }
    if parts.is_empty() {
        bail!("invalid snapshot entry {relative}");
    }
    walk_no_symlinks(&workspace_canon, &parts)
}

fn walk_no_symlinks(workspace_canon: &Path, parts: &[String]) -> Result<PathBuf> {
    let mut cur = workspace_canon.to_path_buf();
    for part in parts {
        cur.push(part);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => {
                bail!("snapshot path {} traverses a symlink", cur.display());
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("failed to stat snapshot path {}", cur.display()));
            }
        }
    }
    Ok(cur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "meerai-snapshot-{name}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::canonicalize(&dir).unwrap()
    }

    fn snapshot_store() -> SnapshotStore {
        let store = Store::open(":memory:").unwrap();
        let session = SessionId::new();
        store
            .immediate(|tx| {
                tx.execute(
                    "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                     VALUES (?1, '/w', '/w', 0, 0)",
                    [session.as_str()],
                )?;
                Ok(())
            })
            .unwrap();
        SnapshotStore::new(store, session)
    }

    #[tokio::test]
    async fn captures_and_restores_modified_and_new_files() {
        let workspace = temp_dir("restore");
        let store = snapshot_store();
        let turn = TurnId::new();
        fs::write(workspace.join("a.txt"), "old").unwrap();

        store
            .capture(&turn, &workspace, Path::new("a.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("a.txt"), "new").unwrap();
        store
            .capture(&turn, &workspace, Path::new("b.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("b.txt"), "created").unwrap();

        let report = store.restore(&turn, &workspace).await.unwrap();
        assert_eq!(fs::read_to_string(workspace.join("a.txt")).unwrap(), "old");
        assert!(!workspace.join("b.txt").exists());
        assert_eq!(report.restored.len(), 1);
        assert_eq!(report.deleted.len(), 1);

        fs::remove_dir_all(&workspace).ok();
    }

    #[tokio::test]
    async fn rolls_back_earlier_restores_when_a_later_file_fails() {
        let workspace = temp_dir("rollback");
        let store = snapshot_store();
        let turn = TurnId::new();
        fs::write(workspace.join("a.txt"), "original-a").unwrap();
        fs::write(workspace.join("b.txt"), "original-b").unwrap();
        store
            .capture(&turn, &workspace, Path::new("a.txt"))
            .await
            .unwrap();
        store
            .capture(&turn, &workspace, Path::new("b.txt"))
            .await
            .unwrap();

        fs::write(workspace.join("a.txt"), "changed-a").unwrap();
        fs::remove_file(workspace.join("b.txt")).unwrap();
        fs::create_dir(workspace.join("b.txt")).unwrap();

        let error = store.restore(&turn, &workspace).await.unwrap_err();
        let message = format!("{error:#}");
        assert!(message.contains("b.txt"), "{message}");
        assert_eq!(
            fs::read_to_string(workspace.join("a.txt")).unwrap(),
            "changed-a"
        );
        assert!(workspace.join("b.txt").is_dir());
        let leftovers: Vec<String> = fs::read_dir(&workspace)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains("meerai-restore"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");

        fs::remove_dir_all(&workspace).ok();
    }

    #[tokio::test]
    async fn rollback_puts_back_files_that_the_restore_deleted() {
        let workspace = temp_dir("rollback-delete");
        let store = snapshot_store();
        let turn = TurnId::new();
        store
            .capture(&turn, &workspace, Path::new("a.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("a.txt"), "keep-me").unwrap();
        fs::write(workspace.join("b.txt"), "original-b").unwrap();
        store
            .capture(&turn, &workspace, Path::new("b.txt"))
            .await
            .unwrap();
        fs::remove_file(workspace.join("b.txt")).unwrap();
        fs::create_dir(workspace.join("b.txt")).unwrap();

        let error = store.restore(&turn, &workspace).await.unwrap_err();
        assert!(format!("{error:#}").contains("b.txt"));
        assert_eq!(
            fs::read_to_string(workspace.join("a.txt")).unwrap(),
            "keep-me"
        );

        fs::remove_dir_all(&workspace).ok();
    }

    #[tokio::test]
    async fn capturing_the_same_path_twice_keeps_the_first_capture() {
        let workspace = temp_dir("recapture");
        let store = snapshot_store();
        let turn = TurnId::new();
        fs::write(workspace.join("a.txt"), "first").unwrap();

        store
            .capture(&turn, &workspace, Path::new("a.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("a.txt"), "second").unwrap();
        store
            .capture(&turn, &workspace, Path::new("a.txt"))
            .await
            .unwrap();

        store.restore(&turn, &workspace).await.unwrap();
        assert_eq!(
            fs::read_to_string(workspace.join("a.txt")).unwrap(),
            "first"
        );

        fs::remove_dir_all(&workspace).ok();
    }

    #[tokio::test]
    async fn restores_a_tracked_deletion() {
        let workspace = temp_dir("delete");
        let store = snapshot_store();
        let turn = TurnId::new();
        store
            .capture(&turn, &workspace, Path::new("removed.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("removed.txt"), "created").unwrap();

        let report = store.restore(&turn, &workspace).await.unwrap();
        assert!(!workspace.join("removed.txt").exists());
        assert_eq!(report.deleted, vec![workspace.join("removed.txt")]);
        assert!(report.restored.is_empty());

        fs::remove_dir_all(&workspace).ok();
    }

    #[tokio::test]
    async fn rejects_paths_outside_the_workspace() {
        let workspace = temp_dir("outside");
        let store = snapshot_store();
        let error = store
            .capture(&TurnId::new(), &workspace, Path::new("../escape"))
            .await
            .unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains("outside the workspace") || message.contains("invalid snapshot path"),
            "{message}"
        );
        fs::remove_dir_all(&workspace).ok();
    }

    #[tokio::test]
    async fn rollback_removes_newly_restored_missing_file() {
        let workspace = temp_dir("rollback-missing");
        let store = snapshot_store();
        let turn = TurnId::new();
        fs::write(workspace.join("a.txt"), "original-a").unwrap();
        fs::write(workspace.join("b.txt"), "original-b").unwrap();
        store
            .capture(&turn, &workspace, Path::new("a.txt"))
            .await
            .unwrap();
        store
            .capture(&turn, &workspace, Path::new("b.txt"))
            .await
            .unwrap();

        fs::remove_file(workspace.join("a.txt")).unwrap();
        fs::remove_file(workspace.join("b.txt")).unwrap();
        fs::create_dir(workspace.join("b.txt")).unwrap();

        let error = store.restore(&turn, &workspace).await.unwrap_err();
        assert!(format!("{error:#}").contains("b.txt"));
        assert!(!workspace.join("a.txt").exists());
        assert!(workspace.join("b.txt").is_dir());

        fs::remove_dir_all(&workspace).ok();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn rejects_symlinks_on_capture_and_restore() {
        use std::os::unix::fs::symlink;

        let workspace = temp_dir("symlink");
        let outside = temp_dir("symlink-outside");
        let secret = outside.join("secret.txt");
        fs::write(&secret, "secret").unwrap();
        symlink(&outside, workspace.join("linkdir")).unwrap();
        symlink(&secret, workspace.join("link.txt")).unwrap();

        let store = snapshot_store();
        let turn = TurnId::new();
        let err_dir = store
            .capture(&turn, &workspace, Path::new("linkdir/secret.txt"))
            .await
            .unwrap_err();
        assert!(format!("{err_dir:#}").contains("symlink"), "{err_dir:#}");
        let err_file = store
            .capture(&turn, &workspace, Path::new("link.txt"))
            .await
            .unwrap_err();
        assert!(format!("{err_file:#}").contains("symlink"), "{err_file:#}");

        fs::write(workspace.join("normal.txt"), "v1").unwrap();
        store
            .capture(&turn, &workspace, Path::new("normal.txt"))
            .await
            .unwrap();
        fs::remove_file(workspace.join("normal.txt")).unwrap();
        symlink(&secret, workspace.join("normal.txt")).unwrap();

        let err_restore = store.restore(&turn, &workspace).await.unwrap_err();
        assert!(
            format!("{err_restore:#}").contains("symlink"),
            "{err_restore:#}"
        );
        assert_eq!(fs::read_to_string(&secret).unwrap(), "secret");

        fs::remove_dir_all(&workspace).ok();
        fs::remove_dir_all(&outside).ok();
    }

    #[tokio::test]
    async fn restore_turns_reverts_across_multiple_turns_keeping_earliest_state() {
        let workspace = temp_dir("multi-turn");
        let store = snapshot_store();
        let turn1 = TurnId::new();
        let turn2 = TurnId::new();
        fs::write(workspace.join("a.txt"), "v1").unwrap();

        store
            .capture(&turn1, &workspace, Path::new("a.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("a.txt"), "v2").unwrap();
        store
            .capture(&turn1, &workspace, Path::new("b.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("b.txt"), "created-t1").unwrap();

        store
            .capture(&turn2, &workspace, Path::new("a.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("a.txt"), "v3").unwrap();
        store
            .capture(&turn2, &workspace, Path::new("b.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("b.txt"), "edited-t2").unwrap();
        store
            .capture(&turn2, &workspace, Path::new("c.txt"))
            .await
            .unwrap();
        fs::write(workspace.join("c.txt"), "created-t2").unwrap();

        let report = store
            .restore_turns(&[turn1, turn2], &workspace)
            .await
            .unwrap();
        assert_eq!(fs::read_to_string(workspace.join("a.txt")).unwrap(), "v1");
        assert!(!workspace.join("b.txt").exists());
        assert!(!workspace.join("c.txt").exists());
        assert_eq!(report.restored.len(), 1);
        assert_eq!(report.deleted.len(), 2);

        fs::remove_dir_all(&workspace).ok();
    }
}
