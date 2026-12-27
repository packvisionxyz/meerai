use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use meerai_core::ToolRun;

use crate::code::{CodeTools, failure_run, refused_run};

pub(crate) enum PathIssue {
    Missing(String),
    Escape(String),
    Denied(String),
    Failure(String),
}

impl PathIssue {
    pub(crate) fn into_run(self) -> ToolRun {
        match self {
            PathIssue::Escape(reason) | PathIssue::Denied(reason) => refused_run(reason),
            PathIssue::Missing(reason) | PathIssue::Failure(reason) => failure_run(reason),
        }
    }
}

pub fn is_sensitive_path(path: &Path) -> bool {
    let normalized = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    let parts: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();

    let norm_path = Path::new(&normalized);
    let Some(name) = norm_path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let ext = norm_path.extension().and_then(|ext| ext.to_str());

    let is_env_template = matches!(name, ".env.example" | ".env.sample" | ".env.template");
    if !is_env_template
        && (name == ".env"
            || name.starts_with(".env.")
            || name == ".envrc"
            || name.ends_with(".env"))
    {
        return true;
    }

    if let Some(ext) = ext
        && matches!(ext, "pem" | "key" | "p12" | "pfx" | "jks" | "keystore")
    {
        return true;
    }

    if matches!(
        name,
        "id_rsa"
            | "id_dsa"
            | "id_ecdsa"
            | "id_ed25519"
            | ".netrc"
            | "_netrc"
            | ".npmrc"
            | ".pypirc"
            | "auth.json"
            | "credentials.json"
            | "credentials"
            | ".htpasswd"
    ) {
        return true;
    }

    if parts.ends_with(&[".aws", "credentials"])
        || parts.ends_with(&[".docker", "config.json"])
        || parts.ends_with(&[".kube", "config"])
    {
        return true;
    }

    if parts.len() >= 2
        && parts[..parts.len() - 1].contains(&".ssh")
        && !(ext == Some("pub") || name == "known_hosts" || name == "config")
    {
        return true;
    }

    if name.contains("secret") || name.contains("credential") {
        if matches!(ext, Some("md" | "txt")) {
            if !is_documentation_path(&normalized, name) {
                return true;
            }
        } else if !is_source_or_doc_ext(ext) {
            return true;
        }
    }

    false
}

fn is_documentation_path(normalized: &str, name: &str) -> bool {
    ["docs/", "doc/", "documentation/", "notes/"]
        .iter()
        .any(|dir| normalized.contains(dir))
        || [
            "readme", "guide", "example", "template", "sample", "flow", "doc",
        ]
        .iter()
        .any(|marker| name.contains(marker))
}

fn is_source_or_doc_ext(ext: Option<&str>) -> bool {
    matches!(
        ext,
        Some(
            "rs" | "py"
                | "js"
                | "ts"
                | "tsx"
                | "jsx"
                | "mjs"
                | "cjs"
                | "go"
                | "md"
                | "txt"
                | "c"
                | "cc"
                | "cpp"
                | "h"
                | "hpp"
                | "java"
                | "kt"
                | "rb"
                | "php"
                | "swift"
                | "scala"
                | "html"
                | "css"
                | "scss"
        )
    )
}

impl CodeTools {
    pub(crate) async fn canonical_workspace_root(&self) -> PathBuf {
        canonicalize_or_keep(&self.workspace_root).await
    }

    pub(crate) async fn resolve_for_read(&self, raw: &str) -> Result<PathBuf, PathIssue> {
        let roots = self.effective_readable_roots();
        resolve_read_path_with_policy(
            &self.workspace_root,
            &roots,
            raw,
            self.allow_sensitive_files(),
        )
        .await
    }

    pub(crate) async fn resolve_for_write(&self, raw: &str) -> Result<PathBuf, PathIssue> {
        let roots = self.effective_writable_roots();
        resolve_write_path_with_policy(
            &self.workspace_root,
            &roots,
            raw,
            self.allow_sensitive_files(),
        )
        .await
    }
}

async fn locate(candidate: &Path) -> Result<(PathBuf, bool), PathIssue> {
    match tokio::fs::canonicalize(candidate).await {
        Ok(canonical) => Ok((canonical, true)),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let (existing, missing) = nearest_existing(candidate).await?;
            let canonical = tokio::fs::canonicalize(&existing).await.map_err(|error| {
                PathIssue::Failure(format!(
                    "cannot resolve directory {}: {error}",
                    existing.display()
                ))
            })?;
            let mut resolved = canonical;
            for component in missing.into_iter().rev() {
                resolved.push(component);
            }
            Ok((resolved, false))
        }
        Err(error) => Err(PathIssue::Failure(format!(
            "cannot resolve path {}: {error}",
            candidate.display()
        ))),
    }
}

async fn nearest_existing(candidate: &Path) -> Result<(PathBuf, Vec<OsString>), PathIssue> {
    let mut missing: Vec<OsString> = Vec::new();
    let mut probe = candidate;

    loop {
        match tokio::fs::symlink_metadata(probe).await {
            Ok(_) => return Ok((probe.to_path_buf(), missing)),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let Some(name) = probe.file_name() else {
                    return Err(PathIssue::Failure(format!(
                        "cannot resolve parent directory: {}",
                        candidate.display()
                    )));
                };
                missing.push(name.to_os_string());
                let Some(parent) = probe.parent() else {
                    return Err(PathIssue::Failure(format!(
                        "cannot resolve parent directory: {}",
                        candidate.display()
                    )));
                };
                probe = parent;
            }
            Err(error) => {
                return Err(PathIssue::Failure(format!(
                    "cannot inspect path {}: {error}",
                    probe.display()
                )));
            }
        }
    }
}

fn join(root: &Path, raw: &str) -> PathBuf {
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

pub(crate) async fn resolve_read_path_with_policy(
    workspace_root: &Path,
    readable_roots: &[PathBuf],
    raw: &str,
    allow_sensitive_files: bool,
) -> Result<PathBuf, PathIssue> {
    let workspace = canonicalize_or_keep(workspace_root).await;
    let workspace_display = workspace.display().to_string();
    let candidate = join(&workspace, raw);
    let (resolved, exists) = locate(&candidate).await?;

    let mut readable = vec![workspace];
    for root in readable_roots {
        readable.push(canonicalize_or_keep(root).await);
    }

    if !readable.iter().any(|root| resolved.starts_with(root)) {
        return Err(PathIssue::Escape(format!("path escapes workspace: {raw}")));
    }

    if !allow_sensitive_files && (is_sensitive_path(&resolved) || is_sensitive_path(Path::new(raw)))
    {
        return Err(PathIssue::Denied(format!(
            "access to sensitive file denied: {raw}"
        )));
    }

    if exists {
        Ok(resolved)
    } else {
        Err(PathIssue::Missing(format!(
            "path does not exist: {raw}\n(workspace root: {workspace_display})"
        )))
    }
}

pub(crate) async fn resolve_write_path_with_policy(
    workspace_root: &Path,
    writable_roots: &[PathBuf],
    raw: &str,
    allow_sensitive_files: bool,
) -> Result<PathBuf, PathIssue> {
    let workspace = canonicalize_or_keep(workspace_root).await;
    let candidate = join(&workspace, raw);
    let (resolved, _) = locate(&candidate).await?;

    let mut writable = vec![workspace];
    for root in writable_roots {
        writable.push(canonicalize_or_keep(root).await);
    }

    if !writable.iter().any(|root| resolved.starts_with(root)) {
        return Err(PathIssue::Escape(format!("path escapes workspace: {raw}")));
    }

    if !allow_sensitive_files && (is_sensitive_path(&resolved) || is_sensitive_path(Path::new(raw)))
    {
        return Err(PathIssue::Denied(format!(
            "access to sensitive file denied: {raw}"
        )));
    }

    Ok(resolved)
}

pub(crate) async fn canonicalize_or_keep(path: &Path) -> PathBuf {
    match tokio::fs::canonicalize(path).await {
        Ok(canon) => canon,
        Err(_) => {
            if let Ok((resolved, _)) = locate(path).await {
                resolved
            } else {
                path.to_path_buf()
            }
        }
    }
}

pub(crate) fn display_path(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(relative) if !relative.as_os_str().is_empty() => flatten(relative),
        Ok(_) => ".".to_string(),
        Err(_) => flatten(path),
    }
}

pub(crate) fn relative_path(workspace: &Path, root: &Path, path: &Path) -> String {
    if let Ok(relative) = path.strip_prefix(workspace)
        && !relative.as_os_str().is_empty()
    {
        return flatten(relative);
    }

    if let Ok(relative) = path.strip_prefix(root)
        && !relative.as_os_str().is_empty()
    {
        return flatten(relative);
    }

    flatten(path)
}

pub(crate) fn flatten(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
