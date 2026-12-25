use std::fs;
use std::io::Write;
use std::path::Path;

use anyhow::Context;
use git2::{Config, IndexAddOption, Repository, Signature};

use crate::checkpoints::{VcsResult, WorkspaceVcsError};
use crate::diff::is_git_repo;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceGitAuthor {
    pub name: Option<String>,
    pub email: Option<String>,
}

fn trim_non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn read_config_string(config: &Config, key: &str) -> Option<String> {
    let raw = config.get_string(key).ok()?;
    trim_non_empty(Some(&raw))
}

pub fn detect_default_git_author() -> WorkspaceGitAuthor {
    let Ok(mut config) = Config::open_default() else {
        return WorkspaceGitAuthor::default();
    };
    let Ok(snapshot) = config.snapshot() else {
        return WorkspaceGitAuthor::default();
    };
    WorkspaceGitAuthor {
        name: read_config_string(&snapshot, "user.name"),
        email: read_config_string(&snapshot, "user.email"),
    }
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing parent"))?;
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("meerai.tmp");
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(".{name}.{}.{nonce}.tmp", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_res
}

pub fn ensure_gitkeep_if_empty(dir: &Path) {
    if !dir.is_dir() {
        return;
    }
    let is_empty = fs::read_dir(dir)
        .ok()
        .is_some_and(|mut entries| entries.next().is_none());
    if is_empty {
        let _ = write_file_atomic(&dir.join(".gitkeep"), b"");
    }
}

pub fn init_workspace_git_repo(
    root: &Path,
    gitignore_content: Option<&str>,
    git_author: Option<&WorkspaceGitAuthor>,
    default_author_name: &str,
    default_author_email: &str,
    initial_commit_message: &str,
) -> VcsResult<bool> {
    if let Some(content) = gitignore_content {
        let gitignore_path = root.join(".gitignore");
        if !gitignore_path.exists() {
            let _ = write_file_atomic(&gitignore_path, content.as_bytes());
        }
    }
    if is_git_repo(root) {
        return Ok(false);
    }
    let repo = Repository::init(root)
        .with_context(|| format!("git2 init failed at {}", root.display()))?;
    let explicit_name = git_author.and_then(|a| trim_non_empty(a.name.as_deref()));
    let explicit_email = git_author.and_then(|a| trim_non_empty(a.email.as_deref()));
    if let Ok(mut config) = repo.config() {
        if let Some(name) = explicit_name.as_deref() {
            let _ = config.set_str("user.name", name);
        }
        if let Some(email) = explicit_email.as_deref() {
            let _ = config.set_str("user.email", email);
        }
    }
    let snapshot_author = repo
        .config()
        .ok()
        .and_then(|mut c| c.snapshot().ok())
        .map(|s| {
            (
                read_config_string(&s, "user.name"),
                read_config_string(&s, "user.email"),
            )
        });
    let commit_name = explicit_name
        .or_else(|| snapshot_author.as_ref().and_then(|(n, _)| n.clone()))
        .unwrap_or_else(|| default_author_name.to_string());
    let commit_email = explicit_email
        .or_else(|| snapshot_author.as_ref().and_then(|(_, e)| e.clone()))
        .unwrap_or_else(|| default_author_email.to_string());

    let mut index = repo
        .index()
        .context("open git2 index for initial workspace commit")?;
    index
        .add_all(["*"], IndexAddOption::DEFAULT, None)
        .context("stage files for initial workspace commit")?;
    index
        .write()
        .context("write git2 index for initial workspace commit")?;
    let tree_id = index
        .write_tree()
        .context("write git2 tree for initial workspace commit")?;
    let tree = repo
        .find_tree(tree_id)
        .context("find git2 tree for initial workspace commit")?;
    let sig = Signature::now(&commit_name, &commit_email)
        .map_err(|err| WorkspaceVcsError::Internal(err.into()))?;
    repo.commit(Some("HEAD"), &sig, &sig, initial_commit_message, &tree, &[])
        .context("create initial workspace commit")?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::StatusOptions;
    use tempfile::TempDir;

    #[test]
    fn initializes_repo_with_author_gitignore_and_gitkeep_via_git2() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("empty_dir")).unwrap();
        fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        fs::write(root.join("node_modules/pkg/index.js"), "ignored").unwrap();
        fs::write(root.join(".env"), "SECRET=1").unwrap();
        fs::write(root.join("README.md"), "# hello\n").unwrap();
        ensure_gitkeep_if_empty(&root.join("empty_dir"));
        assert!(root.join("empty_dir/.gitkeep").is_file());

        let author = WorkspaceGitAuthor {
            name: Some("Alice Dev".to_string()),
            email: Some("alice@example.com".to_string()),
        };
        let created = init_workspace_git_repo(
            root,
            Some("node_modules/\n.env\n"),
            Some(&author),
            "Meerai",
            "meerai@meerai.local",
            "Initial commit",
        )
        .unwrap();
        assert!(created);
        assert!(root.join(".git").exists());

        let repo = Repository::open(root).unwrap();
        let cfg = repo.config().unwrap();
        assert_eq!(cfg.get_string("user.name").unwrap(), "Alice Dev");
        assert_eq!(cfg.get_string("user.email").unwrap(), "alice@example.com");

        let head = repo.head().unwrap().peel_to_commit().unwrap();
        assert_eq!(head.message().ok(), Some("Initial commit"));
        assert_eq!(head.author().name().ok(), Some("Alice Dev"));
        assert_eq!(head.author().email().ok(), Some("alice@example.com"));

        let tree = head.tree().unwrap();
        assert!(tree.get_path(Path::new(".gitignore")).is_ok());
        assert!(tree.get_path(Path::new("empty_dir/.gitkeep")).is_ok());
        assert!(tree.get_path(Path::new("README.md")).is_ok());
        assert!(tree.get_path(Path::new(".env")).is_err());
        assert!(
            tree.get_path(Path::new("node_modules/pkg/index.js"))
                .is_err()
        );

        let mut opts = StatusOptions::new();
        opts.include_untracked(true).include_ignored(false);
        assert!(repo.statuses(Some(&mut opts)).unwrap().is_empty());
    }

    #[test]
    fn skips_nested_init_inside_existing_git_repo() {
        let dir = TempDir::new().unwrap();
        let parent = dir.path();
        let parent_repo = Repository::init(parent).unwrap();
        fs::write(parent.join("README.md"), "# parent\n").unwrap();
        let mut idx = parent_repo.index().unwrap();
        idx.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
        idx.write().unwrap();
        let tree = parent_repo.find_tree(idx.write_tree().unwrap()).unwrap();
        let sig = Signature::now("Parent", "parent@example.com").unwrap();
        let parent_head = parent_repo
            .commit(Some("HEAD"), &sig, &sig, "parent init", &tree, &[])
            .unwrap();

        let nested = parent.join("nested");
        fs::create_dir_all(&nested).unwrap();
        let created = init_workspace_git_repo(
            &nested,
            Some("node_modules/\n"),
            None,
            "Meerai",
            "meerai@meerai.local",
            "Nested commit",
        )
        .unwrap();
        assert!(!created);
        assert!(nested.join(".gitignore").is_file());
        assert!(!nested.join(".git").exists());
        assert_eq!(parent_repo.head().unwrap().target(), Some(parent_head));
    }
}
