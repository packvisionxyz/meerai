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
