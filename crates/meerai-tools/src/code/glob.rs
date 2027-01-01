use std::path::Path;

use globset::{Glob, GlobMatcher, GlobSetBuilder};
use ignore::WalkBuilder;
use meerai_core::ToolDefinition;

use crate::code::paths::{display_path, is_sensitive_path, relative_path};
use crate::code::{
    CodeTools, MAX_OUTPUT_BYTES, ToolRun, cap_tool_output, failure_run, success_run,
};

const MAX_GLOB_RESULTS: usize = 500;
const MAX_GLOB_PATTERNS: usize = 10;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct GlobArgs {
    #[schemars(
        description = "Glob pattern matched against workspace-relative paths, e.g. \"**/*.rs\"."
    )]
    #[serde(default, alias = "query", alias = "glob")]
    pattern: Option<String>,

    #[schemars(description = "Multiple glob patterns combined with OR (up to 10).")]
    #[serde(default)]
    patterns: Option<Vec<String>>,

    #[schemars(description = "Glob pattern for file paths to exclude.")]
    #[serde(default)]
    exclude: Option<String>,

    #[schemars(description = "Directory to search. Defaults to the workspace root.")]
    #[serde(default, alias = "dir", alias = "file_path")]
    pub(crate) path: Option<String>,
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<GlobArgs>(
        name,
        "Find files matching one or more glob patterns, with optional exclude filter. Respects .gitignore and sorts results.",
    )
}

impl CodeTools {
    pub(crate) async fn glob(&self, args: GlobArgs) -> ToolRun {
        let mut patterns: Vec<String> = Vec::new();
        if let Some(p) = args
            .pattern
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            patterns.push(p.to_string());
        }
        if let Some(list) = args.patterns {
            for p in list {
                let trimmed = p.trim();
                if !trimmed.is_empty() && !patterns.iter().any(|existing| existing == trimmed) {
                    patterns.push(trimmed.to_string());
                }
            }
        }
        if patterns.is_empty() {
            return failure_run("provide `pattern` or non-empty `patterns`".to_string());
        }
        if patterns.len() > MAX_GLOB_PATTERNS {
            return failure_run(format!(
                "too many glob patterns ({}); maximum is {MAX_GLOB_PATTERNS}",
                patterns.len()
            ));
        }

        let raw_root = args.path.clone().unwrap_or_else(|| ".".to_string());
        let root = match self.resolve_for_read(&raw_root).await {
            Ok(root) => root,
            Err(issue) => return issue.into_run(),
        };

        let workspace = self.canonical_workspace_root().await;
        let exclude = args.exclude.clone();
        let allow_sensitive = self.allow_sensitive_files();
        let label = if patterns.len() == 1 {
            format!("\"{}\"", patterns[0])
        } else {
            format!("{} patterns", patterns.len())
        };
        let task_patterns = patterns;
        let task_workspace = workspace.clone();
        let task_root = root.clone();

        let result = tokio::task::spawn_blocking(move || {
            collect(
                &task_workspace,
                &task_root,
                &task_patterns,
                exclude.as_deref(),
                allow_sensitive,
            )
        })
        .await;

        match result {
            Ok(Ok((matches, truncated))) => {
                if matches.is_empty() {
                    return success_run(format!(
                        "No files matching {label} in {}",
                        display_path(&workspace, &root)
                    ));
                }

                let mut output = matches.join("\n");
                if truncated {
                    output.push_str(&format!(
                        "\n(truncated: showing first {MAX_GLOB_RESULTS} files)"
                    ));
                }
                success_run(cap_tool_output(output, MAX_OUTPUT_BYTES))
            }
            Ok(Err(message)) => failure_run(message),
            Err(error) => failure_run(format!("glob task failed: {error}")),
        }
    }
}

fn collect(
    workspace: &Path,
    root: &Path,
    patterns: &[String],
    exclude: Option<&str>,
    allow_sensitive: bool,
) -> Result<(Vec<String>, bool), String> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = Glob::new(pattern).map_err(|error| format!("invalid glob pattern: {error}"))?;
        builder.add(glob);
    }
    let matcher = builder
        .build()
        .map_err(|error| format!("invalid glob pattern: {error}"))?;
    let exclude: Option<GlobMatcher> = exclude
        .map(|glob| {
            Glob::new(glob)
                .map(|glob| glob.compile_matcher())
                .map_err(|error| format!("invalid exclude glob: {error}"))
        })
        .transpose()?;

    let mut matches: Vec<String> = Vec::new();
    let mut truncated = false;

    if root.is_file() {
        if allow_sensitive || !is_sensitive_path(root) {
            let display = relative_path(workspace, root, root);
            if matcher.is_match(&display)
                && exclude.as_ref().is_none_or(|ex| !ex.is_match(&display))
            {
                matches.push(display);
            }
        }
        return Ok((matches, false));
    }

    for entry in WalkBuilder::new(root)
        .require_git(false)
        .git_global(false)
        .build()
        .flatten()
    {
        if !entry
            .file_type()
            .is_some_and(|file_type| file_type.is_file())
        {
            continue;
        }

        if !allow_sensitive && is_sensitive_path(entry.path()) {
            continue;
        }

        let display = relative_path(workspace, root, entry.path());
        if !matcher.is_match(&display) {
            continue;
        }
        if exclude.as_ref().is_some_and(|ex| ex.is_match(&display)) {
            continue;
        }

        if matches.len() >= MAX_GLOB_RESULTS {
            truncated = true;
            break;
        }

        matches.push(display);
    }

    matches.sort();
    matches.dedup();

    Ok((matches, truncated))
}
