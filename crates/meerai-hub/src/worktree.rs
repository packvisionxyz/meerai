use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use sha2::{Digest, Sha256};

use crate::error::HubError;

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

pub fn worktree_path(data_dir: &Path, agent_id: &str) -> PathBuf {
    let clean = !agent_id.is_empty()
        && agent_id != "."
        && agent_id != ".."
        && agent_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_');
    let dir_name = if clean {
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
    };
    data_dir.join("worktrees").join(dir_name)
}

pub fn ensure_agent_worktree(
    data_dir: &Path,
    workspace: &Path,
    agent_id: &str,
) -> Result<PathBuf, HubError> {
    let top = Command::new("git")
        .arg("-C")
        .arg(workspace)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .map_err(|err| HubError::Internal(err.into()))?;
    if !top.status.success() {
        return Err(HubError::BadRequest(format!(
            "git_worktree isolation requires {} to be inside a git repository",
            workspace.display()
        )));
    }

    let target = worktree_path(data_dir, agent_id);
    let lock = worktree_lock(&target);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    if target.join(".git").exists() {
        return Ok(target);
    }
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(|err| HubError::Internal(err.into()))?;
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|err| HubError::Internal(err.into()))?;
    }
    let _ = Command::new("git")
        .arg("-C")
        .arg(workspace)
        .args(["worktree", "prune"])
        .output();

    let out = Command::new("git")
        .arg("-C")
        .arg(workspace)
        .arg("worktree")
        .arg("add")
        .arg("--detach")
        .arg(&target)
        .arg("HEAD")
        .output()
        .map_err(|err| HubError::Internal(err.into()))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(HubError::Internal(anyhow::anyhow!(
            "failed to create git worktree at {}: {stderr}",
            target.display()
        )));
    }
    Ok(target)
}

pub fn is_worktree_dirty(data_dir: &Path, agent_id: &str) -> bool {
    let target = worktree_path(data_dir, agent_id);
    if !target.exists() {
        return false;
    }
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(&target)
        .args(["status", "--porcelain"])
        .output()
    else {
        return true;
    };
    if !out.status.success() {
        return true;
    }
    !String::from_utf8_lossy(&out.stdout).trim().is_empty()
}

pub fn remove_agent_worktree(data_dir: &Path, workspace: &Path, agent_id: &str) {
    let target = worktree_path(data_dir, agent_id);
    let lock = worktree_lock(&target);
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !target.exists() {
        return;
    }
    let _ = Command::new("git")
        .arg("-C")
        .arg(workspace)
        .arg("worktree")
        .arg("remove")
        .arg("--force")
        .arg(&target)
        .output();
    if target.exists() {
        let _ = std::fs::remove_dir_all(&target);
    }
    let _ = Command::new("git")
        .arg("-C")
        .arg(workspace)
        .args(["worktree", "prune"])
        .output();
}

#[cfg(test)]
mod tests {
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
        std::fs::write(dir.join("README.md"), "hello\n").unwrap();
        ok(&["add", "README.md"]);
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
        std::fs::create_dir_all(&ws).unwrap();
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
        std::fs::create_dir_all(&ws).unwrap();

        let err = ensure_agent_worktree(&data_dir, &ws, "worker-2").unwrap_err();
        assert!(matches!(err, HubError::BadRequest(_)));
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
        std::fs::create_dir_all(&ws).unwrap();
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
}
