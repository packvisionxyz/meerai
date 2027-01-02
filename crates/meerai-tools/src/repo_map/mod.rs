mod extract;
mod rank;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use ignore::WalkBuilder;
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    ToolRun, Toolset, async_trait,
};

use crate::code::{CodeTools, definition_for, failure_run, parse_args, success_run};
use extract::{FileTags, SourceLang, extract_tags};
use rank::{normalize_rel, rank_files, render_repo_map};

const DEFAULT_MAX_TOKENS: usize = 1500;
const MIN_TOKENS: usize = 200;
const MAX_TOKENS: usize = 4000;
const MAX_FILE_BYTES: u64 = 512 * 1024;
const SKIPPED_DIRS: [&str; 8] = [
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    "__pycache__",
    ".venv",
    "venv",
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

#[derive(Clone, Debug)]
struct CachedFileEntry {
    stamp: FileStamp,
    rel_path: String,
    tags: FileTags,
}

#[derive(Clone, Debug)]
struct RenderedCache {
    snapshot: Vec<(PathBuf, FileStamp)>,
    max_tokens: usize,
    focus_files: Vec<String>,
    output: String,
}

#[derive(Debug, Default)]
struct RepoMapCache {
    entries: HashMap<PathBuf, CachedFileEntry>,
    rendered: Option<RenderedCache>,
    parse_count: usize,
}

#[derive(Clone, Debug)]
pub struct RepoMapToolset {
    workspace_root: PathBuf,
    readable_roots: Vec<PathBuf>,
    cache: Arc<Mutex<RepoMapCache>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct RepoMapArgs {
    #[schemars(
        range(min = 200, max = 4000),
        description = "Approximate token budget for the rendered repo map (200..=4000, default 1500)."
    )]
    #[serde(
        default,
        alias = "budget",
        deserialize_with = "meerai_core::lenient::option_usize_value"
    )]
    max_tokens: Option<usize>,
    #[schemars(description = "Optional workspace-relative file paths to boost in ranking.")]
    focus_files: Option<Vec<String>>,
}

impl RepoMapToolset {
    pub fn new(workspace_root: impl Into<PathBuf>) -> Self {
        Self {
            workspace_root: workspace_root.into(),
            readable_roots: Vec::new(),
            cache: Arc::new(Mutex::new(RepoMapCache::default())),
        }
    }

    pub fn with_readable_roots(mut self, roots: Vec<PathBuf>) -> Self {
        self.readable_roots = roots;
        self
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    pub fn readable_roots(&self) -> &[PathBuf] {
        &self.readable_roots
    }

    async fn build_repo_map(&self, args: &RepoMapArgs) -> ToolRun {
        let root = CodeTools::new(&self.workspace_root)
            .canonical_workspace_root()
            .await;
        match tokio::fs::metadata(&root).await {
            Ok(meta) if meta.is_dir() => {}
            _ => {
                return failure_run(format!(
                    "workspace root is not a directory: {}",
                    root.display()
                ));
            }
        }

        let max_tokens = args
            .max_tokens
            .unwrap_or(DEFAULT_MAX_TOKENS)
            .clamp(MIN_TOKENS, MAX_TOKENS);
        let focus_files: Vec<String> = args
            .focus_files
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|s| normalize_rel(&s))
            .filter(|s| !s.is_empty())
            .collect();

        let cache = Arc::clone(&self.cache);
        let result = tokio::task::spawn_blocking(move || {
            generate_map(&root, &cache, max_tokens, focus_files)
        })
        .await;

        match result {
            Ok(Ok(rendered)) => success_run(rendered),
            Ok(Err(err)) => failure_run(err),
            Err(err) => failure_run(format!("repo map task failed: {err}")),
        }
    }
}

fn generate_map(
    root: &Path,
    cache: &Mutex<RepoMapCache>,
    max_tokens: usize,
    focus_files: Vec<String>,
) -> Result<String, String> {
    let discovered = discover_source_files(root);

    let mut guard = cache
        .lock()
        .map_err(|_| "repo map cache lock poisoned".to_string())?;

    let current_paths: HashSet<PathBuf> = discovered
        .iter()
        .map(|(path, _, _, _)| path.clone())
        .collect();
    guard.entries.retain(|path, _| current_paths.contains(path));

    let mut snapshot = Vec::with_capacity(discovered.len());
    for (path, rel_path, lang, stamp) in discovered {
        snapshot.push((path.clone(), stamp.clone()));
        let needs_parse = guard
            .entries
            .get(&path)
            .is_none_or(|entry| entry.stamp != stamp);
        if needs_parse {
            let Ok(content) = std::fs::read_to_string(&path) else {
                guard.entries.remove(&path);
                continue;
            };
            let tags = extract_tags(lang, &content);
            guard.parse_count += 1;
            guard.entries.insert(
                path,
                CachedFileEntry {
                    stamp,
                    rel_path,
                    tags,
                },
            );
        }
    }
    snapshot.sort_by(|a, b| a.0.cmp(&b.0));

    let mut focus_sorted = focus_files;
    focus_sorted.sort();
    focus_sorted.dedup();

    if let Some(rendered) = &guard.rendered
        && rendered.max_tokens == max_tokens
        && rendered.focus_files == focus_sorted
        && rendered.snapshot == snapshot
    {
        return Ok(rendered.output.clone());
    }

    let mut files: Vec<(String, &FileTags)> = guard
        .entries
        .values()
        .map(|entry| (entry.rel_path.clone(), &entry.tags))
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let order = rank_files(&files, &focus_sorted);
    let output = render_repo_map(&files, &order, max_tokens);

    guard.rendered = Some(RenderedCache {
        snapshot,
        max_tokens,
        focus_files: focus_sorted,
        output: output.clone(),
    });

    Ok(output)
}

fn discover_source_files(root: &Path) -> Vec<(PathBuf, String, SourceLang, FileStamp)> {
    let mut files = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .parents(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .require_git(false)
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_ref())
        })
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let path = entry.path();
        let Some(lang) = SourceLang::from_path(path) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let len = meta.len();
        if len > MAX_FILE_BYTES {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_path = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if rel_path.is_empty() {
            continue;
        }
        let stamp = FileStamp {
            modified: meta.modified().ok(),
            len,
        };
        files.push((path.to_path_buf(), rel_path, lang, stamp));
    }

    files
}

#[async_trait]
impl Toolset for RepoMapToolset {
    fn name(&self) -> String {
        "retrieval".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![definition_for::<RepoMapArgs>(
            "retrieval-repo_map",
            "Build an AST-based repository map of symbols ranked by cross-file references within a token budget.",
        )]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "retrieval-repo_map"
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        (fn_name == "retrieval-repo_map").then_some(ToolPermissionSpec {
            action: PermissionAction::Read,
            resource_arg: None,
        })
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        true
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        if fn_name != "retrieval-repo_map" {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }
        let parsed: RepoMapArgs = parse_args(args)?;
        Ok(self.build_repo_map(&parsed).await.output)
    }
}
