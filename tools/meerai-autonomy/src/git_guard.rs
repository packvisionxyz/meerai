use std::collections::BTreeSet;
use std::path::Path;

use globset::{Glob, GlobSetBuilder};
use tokio::process::Command;

use crate::error::{AutonomyError, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeSnapshot {
    pub branch: String,
    pub head_sha: String,
}

async fn run_git(worktree: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-c")
        .arg("core.quotePath=false")
        .arg("-C")
        .arg(worktree)
        .args(args)
        .output()
        .await
        .map_err(|err| {
            AutonomyError::Git(format!("failed to execute git {}: {err}", args.join(" ")))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AutonomyError::Git(format!(
            "git {} failed ({}): {stderr}",
            args.join(" "),
            output.status
        )));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub async fn current_branch(worktree: &Path) -> Result<String> {
    let branch = run_git(worktree, &["rev-parse", "--abbrev-ref", "HEAD"]).await?;
    if branch.is_empty() {
        return Err(AutonomyError::Git("empty branch name".to_string()));
    }
    Ok(branch)
}

pub async fn head_sha(worktree: &Path) -> Result<String> {
    let sha = run_git(worktree, &["rev-parse", "HEAD"]).await?;
    if sha.is_empty() {
        return Err(AutonomyError::Git("empty HEAD sha".to_string()));
    }
    Ok(sha)
}

pub async fn changed_paths(worktree: &Path, base_ref: Option<&str>) -> Result<Vec<String>> {
    let mut paths = BTreeSet::new();
    if let Some(trimmed_base) = base_ref.map(str::trim).filter(|s| !s.is_empty()) {
        let range = format!("{trimmed_base}...HEAD");
        let committed = run_git(worktree, &["diff", "--name-only", "--no-renames", &range]).await?;
        collect_lines(&committed, &mut paths);
    }

    let staged = run_git(
        worktree,
        &["diff", "--name-only", "--no-renames", "--cached"],
    )
    .await?;
    collect_lines(&staged, &mut paths);

    let tracked = run_git(worktree, &["diff", "--name-only", "--no-renames", "HEAD"]).await?;
    collect_lines(&tracked, &mut paths);

    let untracked = run_git(worktree, &["ls-files", "--others", "--exclude-standard"]).await?;
    collect_lines(&untracked, &mut paths);

    Ok(paths.into_iter().collect())
}

fn collect_lines(raw: &str, out: &mut BTreeSet<String>) {
    for line in raw.lines() {
        let clean = normalize_repo_path(line);
        if !clean.is_empty() {
            out.insert(clean);
        }
    }
}

fn normalize_repo_path(raw: &str) -> String {
    let mut normalized = raw.trim().replace('\\', "/");
    while let Some(stripped) = normalized.strip_prefix("./") {
        normalized = stripped.to_string();
    }
    normalized
}

pub fn check_protected_paths(paths: &[String], patterns: &[String]) -> Result<()> {
    let mut builder = GlobSetBuilder::new();
    for raw_pattern in patterns {
        let normalized = normalize_repo_path(raw_pattern);
        if normalized.is_empty() {
            continue;
        }
        let glob = Glob::new(&normalized).map_err(|err| {
            AutonomyError::Config(format!(
                "invalid protected path pattern '{raw_pattern}': {err}"
            ))
        })?;
        builder.add(glob);
    }
    let set = builder.build().map_err(|err| {
        AutonomyError::Config(format!("failed to compile protected path patterns: {err}"))
    })?;

    let mut violations = Vec::new();
    for path in paths {
        let normalized = normalize_repo_path(path);
        if set.is_match(&normalized) {
            violations.push(normalized);
        }
    }
    if !violations.is_empty() {
        return Err(AutonomyError::ProtectedPathModified { paths: violations });
    }
    Ok(())
}

pub async fn validate_worktree(
    worktree: &Path,
    base_ref: Option<&str>,
    protected_patterns: &[String],
) -> Result<WorktreeSnapshot> {
    let branch = current_branch(worktree).await?;
    let head_sha = head_sha(worktree).await?;
    let changed = changed_paths(worktree, base_ref).await?;
    check_protected_paths(&changed, protected_patterns)?;
    Ok(WorktreeSnapshot { branch, head_sha })
}

pub fn resolve_session_base_ref(configured: Option<&str>, snapshot: &WorktreeSnapshot) -> String {
    match configured.map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) if r != snapshot.branch && r != "HEAD" => r.to_string(),
        _ => snapshot.head_sha.clone(),
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command as StdCommand;

    use tempfile::TempDir;

    use super::*;
    use crate::config::DEFAULT_PROTECTED_PATHS;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = StdCommand::new("git")
            .arg("-C")
            .arg(dir)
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
    }

    fn init_repo() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-b", "main"]);
        git(dir.path(), &["config", "user.name", "Test"]);
        git(dir.path(), &["config", "user.email", "test@example.com"]);
        std::fs::create_dir_all(dir.path().join("meerai-hub/src")).unwrap();
        std::fs::create_dir_all(dir.path().join("meerai-autonomy/src")).unwrap();
        std::fs::create_dir_all(dir.path().join(".meerai")).unwrap();
        std::fs::write(dir.path().join("README.md"), "init\n").unwrap();
        std::fs::write(dir.path().join("Makefile"), "verify:\n").unwrap();
        std::fs::write(dir.path().join("meerai-hub/src/lib.rs"), "// hub\n").unwrap();
        std::fs::write(
            dir.path().join("meerai-autonomy/src/lib.rs"),
            "// autonomy\n",
        )
        .unwrap();
        std::fs::write(dir.path().join(".meerai/settings.yml"), "rules: []\n").unwrap();
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-m", "initial"]);
        dir
    }

    fn default_patterns() -> Vec<String> {
        DEFAULT_PROTECTED_PATHS
            .iter()
            .map(|s| (*s).to_string())
            .collect()
    }

    #[tokio::test]
    async fn allows_main_branch_and_catches_committed_protected_edits_via_pinned_sha() {
        let repo = init_repo();
        let snap = validate_worktree(repo.path(), None, &default_patterns())
            .await
            .unwrap();
        assert_eq!(snap.branch, "main");

        let pinned = resolve_session_base_ref(None, &snap);
        assert_eq!(pinned, snap.head_sha);
        assert_eq!(resolve_session_base_ref(Some("main"), &snap), snap.head_sha);

        let feature_snap = WorktreeSnapshot {
            branch: "auto/improve".to_string(),
            head_sha: snap.head_sha.clone(),
        };
        assert_eq!(
            resolve_session_base_ref(Some("main"), &feature_snap),
            "main"
        );

        std::fs::write(
            dir_file(repo.path(), "meerai-hub/src/lib.rs"),
            "// checkpoint on main\n",
        )
        .unwrap();
        git(repo.path(), &["add", "meerai-hub/src/lib.rs"]);
        git(repo.path(), &["commit", "-m", "checkpoint on main"]);

        let next_snap = validate_worktree(repo.path(), Some(&pinned), &default_patterns())
            .await
            .unwrap();
        assert_eq!(next_snap.branch, "main");
        assert_ne!(next_snap.head_sha, snap.head_sha);

        std::fs::write(
            dir_file(repo.path(), "meerai-autonomy/src/lib.rs"),
            "// tampered on main\n",
        )
        .unwrap();
        git(repo.path(), &["add", "meerai-autonomy/src/lib.rs"]);
        git(repo.path(), &["commit", "-m", "tamper on main"]);

        let err = validate_worktree(repo.path(), Some(&pinned), &default_patterns())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            AutonomyError::ProtectedPathModified { ref paths }
            if paths.iter().any(|p| p == "meerai-autonomy/src/lib.rs")
        ));
    }

    #[tokio::test]
    async fn allows_normal_crate_edits_on_feature_branch() {
        let repo = init_repo();
        git(repo.path(), &["checkout", "-b", "auto/improve"]);
        std::fs::write(
            dir_file(repo.path(), "meerai-hub/src/lib.rs"),
            "// changed\n",
        )
        .unwrap();
        git(repo.path(), &["add", "meerai-hub/src/lib.rs"]);
        git(repo.path(), &["commit", "-m", "improve hub"]);

        let snap = validate_worktree(repo.path(), Some("main"), &default_patterns())
            .await
            .unwrap();
        assert_eq!(snap.branch, "auto/improve");
        assert!(!snap.head_sha.is_empty());
    }

    #[tokio::test]
    async fn rejects_committed_and_untracked_protected_paths() {
        let repo = init_repo();
        git(repo.path(), &["checkout", "-b", "auto/improve"]);
        std::fs::write(
            dir_file(repo.path(), "meerai-autonomy/src/lib.rs"),
            "// tampered\n",
        )
        .unwrap();
        git(repo.path(), &["add", "meerai-autonomy/src/lib.rs"]);
        git(repo.path(), &["commit", "-m", "tamper"]);

        let err = validate_worktree(repo.path(), Some("main"), &default_patterns())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            AutonomyError::ProtectedPathModified { ref paths }
            if paths.iter().any(|p| p == "meerai-autonomy/src/lib.rs")
        ));

        let repo2 = init_repo();
        git(repo2.path(), &["checkout", "-b", "auto/improve"]);
        std::fs::write(dir_file(repo2.path(), ".meerai/mcp.json"), "{}").unwrap();
        let err2 = validate_worktree(repo2.path(), Some("main"), &default_patterns())
            .await
            .unwrap_err();
        assert!(matches!(
            err2,
            AutonomyError::ProtectedPathModified { ref paths }
            if paths.iter().any(|p| p == ".meerai/mcp.json")
        ));

        let repo3 = init_repo();
        git(repo3.path(), &["checkout", "-b", "auto/improve"]);
        std::fs::write(dir_file(repo3.path(), "Makefile"), "changed:\n").unwrap();
        let err3 = validate_worktree(repo3.path(), Some("main"), &default_patterns())
            .await
            .unwrap_err();
        assert!(matches!(
            err3,
            AutonomyError::ProtectedPathModified { ref paths }
            if paths.iter().any(|p| p == "Makefile")
        ));
    }

    #[tokio::test]
    async fn allows_base_branch_advancing_on_protected_paths() {
        let repo = init_repo();
        git(repo.path(), &["checkout", "-b", "auto/improve"]);
        git(repo.path(), &["checkout", "main"]);
        std::fs::write(dir_file(repo.path(), "Makefile"), "verify:\n\techo ok\n").unwrap();
        std::fs::write(
            dir_file(repo.path(), "meerai-autonomy/src/lib.rs"),
            "// updated on main\n",
        )
        .unwrap();
        std::fs::write(
            dir_file(repo.path(), "meerai-autonomy/src/extra.rs"),
            "// new on main\n",
        )
        .unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "-m", "advance main"]);

        git(repo.path(), &["checkout", "auto/improve"]);
        let snap = validate_worktree(repo.path(), Some("main"), &default_patterns())
            .await
            .unwrap();
        assert_eq!(snap.branch, "auto/improve");

        std::fs::write(
            dir_file(repo.path(), "meerai-hub/src/lib.rs"),
            "// diverged change\n",
        )
        .unwrap();
        git(repo.path(), &["add", "meerai-hub/src/lib.rs"]);
        git(repo.path(), &["commit", "-m", "improve hub"]);

        let diverged_snap = validate_worktree(repo.path(), Some("main"), &default_patterns())
            .await
            .unwrap();
        assert_eq!(diverged_snap.branch, "auto/improve");
        assert_ne!(diverged_snap.head_sha, snap.head_sha);
    }

    #[tokio::test]
    async fn rejects_worktree_protected_edits_and_renames_when_base_advanced() {
        let repo = init_repo();
        git(repo.path(), &["checkout", "-b", "auto/improve"]);
        git(repo.path(), &["checkout", "main"]);
        std::fs::write(dir_file(repo.path(), "Makefile"), "verify:\n\techo ok\n").unwrap();
        std::fs::write(
            dir_file(repo.path(), "meerai-autonomy/src/extra.rs"),
            "// new on main\n",
        )
        .unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "-m", "advance main"]);

        git(repo.path(), &["checkout", "auto/improve"]);
        std::fs::write(
            dir_file(repo.path(), "meerai-autonomy/src/lib.rs"),
            "// tampered on branch\n",
        )
        .unwrap();
        git(repo.path(), &["add", "meerai-autonomy/src/lib.rs"]);
        git(repo.path(), &["commit", "-m", "tamper branch"]);

        let err = validate_worktree(repo.path(), Some("main"), &default_patterns())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            AutonomyError::ProtectedPathModified { ref paths }
            if paths == &vec!["meerai-autonomy/src/lib.rs".to_string()]
        ));

        let repo2 = init_repo();
        git(repo2.path(), &["checkout", "-b", "auto/improve"]);
        git(repo2.path(), &["mv", "Makefile", "Makefile.bak"]);
        git(repo2.path(), &["commit", "-m", "rename makefile"]);

        let err2 = validate_worktree(repo2.path(), Some("main"), &default_patterns())
            .await
            .unwrap_err();
        assert!(matches!(
            err2,
            AutonomyError::ProtectedPathModified { ref paths }
            if paths.iter().any(|p| p == "Makefile")
        ));
    }

    fn dir_file(root: &Path, rel: &str) -> std::path::PathBuf {
        root.join(rel)
    }
}
