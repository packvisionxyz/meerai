use std::path::{Path, PathBuf};
use std::sync::Arc;

use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::sinks::UTF8;
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder};
use ignore::WalkBuilder;

const MAX_SCAN_DEPTH: usize = 16;
const MAX_SCAN_FILES: usize = 10_000;
const MAX_MATCHES_PER_FILE: usize = 50;
const MAX_SEARCH_RESULTS: usize = 100;
const SKIPPED_DIRS: &[&str] = &[".git", "target", "node_modules"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceMatch {
    pub path: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub snippet: String,
}

pub trait WorkspaceQuery: std::fmt::Debug + Send + Sync {
    fn list_files(&self) -> Vec<String>;
    fn list_dirs(&self) -> Vec<String> {
        derive_workspace_dirs(&self.list_files())
    }
    fn search_content(&self, files: &[String], query: &str) -> Vec<WorkspaceMatch>;
}

pub(crate) fn derive_workspace_dirs(files: &[String]) -> Vec<String> {
    let mut dirs = std::collections::BTreeSet::new();
    for file in files {
        let mut current = Path::new(file).parent();
        while let Some(parent) = current {
            let text = parent
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            if !text.is_empty() {
                dirs.insert(text);
            }
            current = parent.parent();
        }
    }
    dirs.into_iter().collect()
}

#[derive(Clone, Debug)]
pub struct LocalWorkspace {
    root: PathBuf,
}

impl LocalWorkspace {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

pub fn local_workspace(root: impl Into<PathBuf>) -> Arc<dyn WorkspaceQuery> {
    Arc::new(LocalWorkspace::new(root))
}

pub fn reveal_in_file_manager(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg("-R").arg(path);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("explorer");
        command.arg(path);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(path);
        command
    };
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn open_local_directory(path: &Path) -> std::io::Result<()> {
    if !path.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("directory does not exist: {}", path.display()),
        ));
    }
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(path);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("explorer");
        command.arg(path);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(path);
        command
    };
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn open_external_url(url: &str) -> std::io::Result<()> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "external URL must use http:// or https://",
        ));
    }
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(trimmed);
        command
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "start", ""]).arg(trimmed);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(trimmed);
        command
    };
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn build_matcher(pattern: &str, literal_fallback: bool) -> Result<RegexMatcher, String> {
    RegexMatcherBuilder::new()
        .case_smart(true)
        .line_terminator(Some(b'\n'))
        .build(pattern)
        .or_else(|error| {
            if !literal_fallback {
                return Err(format!("invalid pattern: {error}"));
            }
            RegexMatcherBuilder::new()
                .case_smart(true)
                .line_terminator(Some(b'\n'))
                .build(&regex::escape(pattern))
                .map_err(|err| format!("invalid pattern: {err}"))
        })
}

fn build_searcher() -> Searcher {
    SearcherBuilder::new()
        .binary_detection(BinaryDetection::quit(b'\x00'))
        .line_number(true)
        .build()
}

impl WorkspaceQuery for LocalWorkspace {
    fn list_files(&self) -> Vec<String> {
        let mut files = Vec::new();
        let skipped: Vec<String> = SKIPPED_DIRS.iter().map(|s| (*s).to_string()).collect();
        let walker = WalkBuilder::new(&self.root)
            .hidden(false)
            .parents(false)
            .git_ignore(true)
            .git_global(false)
            .git_exclude(true)
            .require_git(false)
            .max_depth(Some(MAX_SCAN_DEPTH))
            .filter_entry(move |entry| {
                if entry.depth() == 0 {
                    return true;
                }
                let name = entry.file_name().to_string_lossy();
                !skipped.iter().any(|skip| skip == name.as_ref())
            })
            .build();

        for entry in walker.flatten() {
            if files.len() >= MAX_SCAN_FILES {
                break;
            }
            if entry.file_type().is_some_and(|ft| ft.is_file())
                && let Ok(rel) = entry.path().strip_prefix(&self.root)
            {
                let normalized = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                if !normalized.is_empty() {
                    files.push(normalized);
                }
            }
        }

        files.sort();
        files.dedup();
        files
    }

    fn list_dirs(&self) -> Vec<String> {
        let mut dirs = Vec::new();
        let skipped: Vec<String> = SKIPPED_DIRS.iter().map(|s| (*s).to_string()).collect();
        let walker = WalkBuilder::new(&self.root)
            .hidden(false)
            .parents(false)
            .git_ignore(true)
            .git_global(false)
            .git_exclude(true)
            .require_git(false)
            .max_depth(Some(MAX_SCAN_DEPTH))
            .filter_entry(move |entry| {
                if entry.depth() == 0 {
                    return true;
                }
                let name = entry.file_name().to_string_lossy();
                !skipped.iter().any(|skip| skip == name.as_ref())
            })
            .build();

        for entry in walker.flatten() {
            if dirs.len() >= MAX_SCAN_FILES {
                break;
            }
            if entry.depth() > 0
                && entry.file_type().is_some_and(|ft| ft.is_dir())
                && let Ok(rel) = entry.path().strip_prefix(&self.root)
            {
                let normalized = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                if !normalized.is_empty() {
                    dirs.push(normalized);
                }
            }
        }

        dirs.sort();
        dirs.dedup();
        dirs
    }

    fn search_content(&self, files: &[String], query: &str) -> Vec<WorkspaceMatch> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let Ok(matcher) = build_matcher(trimmed, true) else {
            return Vec::new();
        };
        let mut searcher = build_searcher();
        let mut matches = Vec::new();
        for rel in files {
            if matches.len() >= MAX_SEARCH_RESULTS {
                break;
            }
            let full_path = self.root.join(rel);
            let remaining = MAX_SEARCH_RESULTS.saturating_sub(matches.len());
            let mut hits = Vec::new();
            let _ = searcher.search_path(
                &matcher,
                &full_path,
                UTF8(|line_num, line| {
                    let column = matcher
                        .find(line.as_bytes())
                        .ok()
                        .flatten()
                        .map(|m| line[..m.start().min(line.len())].chars().count() + 1);
                    hits.push(WorkspaceMatch {
                        path: rel.clone(),
                        line: Some(line_num as usize),
                        column,
                        snippet: line.trim_end_matches(['\n', '\r']).to_string(),
                    });
                    Ok(hits.len() < MAX_MATCHES_PER_FILE && hits.len() < remaining)
                }),
            );
            matches.extend(hits);
        }
        matches
    }
}
