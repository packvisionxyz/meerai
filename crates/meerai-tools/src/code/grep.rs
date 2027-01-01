use std::io;
use std::path::{Path, PathBuf};

use globset::{Glob, GlobMatcher};
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkContext, SinkMatch};
use ignore::WalkBuilder;
use meerai_core::ToolDefinition;

use crate::code::paths::{display_path, is_sensitive_path, relative_path};
use crate::code::{
    CodeTools, MAX_OUTPUT_BYTES, ToolRun, cap_tool_output, failure_run, success_run,
};
use crate::workspace_search::{build_searcher, build_smart_matcher, search_file_with_matcher};

const MAX_MATCHES_PER_FILE: usize = 50;
const MAX_TOTAL_MATCHES: usize = 200;
const MAX_REPORTED_FILES: usize = 10;
const MAX_CONTEXT_LINES: usize = 10;
const MAX_PATHS: usize = 10;
const MAX_SUMMARY_FILES: usize = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GrepOutputMode {
    #[default]
    Content,
    FilesOnly,
    Count,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct GrepArgs {
    #[schemars(description = "Regex to search (case-insensitive unless uppercase is present).")]
    #[serde(alias = "query", alias = "regex")]
    pattern: String,

    #[schemars(description = "File or directory to search. Defaults to the workspace root.")]
    #[serde(default, alias = "file", alias = "file_path")]
    pub(crate) path: Option<String>,

    #[schemars(description = "Multiple files or directories to search (up to 10).")]
    #[serde(default)]
    pub(crate) paths: Option<Vec<String>>,

    #[schemars(description = "Glob filter for file paths, for example \"*.rs\".")]
    #[serde(default, alias = "glob")]
    include: Option<String>,

    #[schemars(description = "Glob pattern for file paths to exclude.")]
    #[serde(default)]
    exclude: Option<String>,

    #[schemars(description = "Output format: content (default), files_only, or count.")]
    #[serde(default)]
    output_mode: GrepOutputMode,

    #[schemars(description = "Context lines before and after each match (max 10).")]
    #[serde(
        default,
        alias = "C",
        deserialize_with = "meerai_core::lenient::option_usize_value"
    )]
    context: Option<usize>,

    #[schemars(description = "Context lines before each match (max 10).")]
    #[serde(
        default,
        alias = "B",
        alias = "before_context",
        deserialize_with = "meerai_core::lenient::option_usize_value"
    )]
    before: Option<usize>,

    #[schemars(description = "Context lines after each match (max 10).")]
    #[serde(
        default,
        alias = "A",
        alias = "after_context",
        deserialize_with = "meerai_core::lenient::option_usize_value"
    )]
    after: Option<usize>,

    #[schemars(description = "Treat pattern as a literal string instead of a regex.")]
    #[serde(
        default,
        alias = "literal",
        deserialize_with = "meerai_core::lenient::option_bool_value"
    )]
    fixed_strings: Option<bool>,
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<GrepArgs>(
        name,
        "Search files by regex or literal string. Supports context lines, files_only/count modes, include/exclude globs, and multiple paths.",
    )
}

pub(crate) fn collect_raw_paths(args: &GrepArgs) -> Vec<String> {
    let mut raw = Vec::new();
    if let Some(path) = args
        .path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        raw.push(path.to_string());
    }
    if let Some(paths) = &args.paths {
        for path in paths {
            let trimmed = path.trim();
            if !trimmed.is_empty() && !raw.iter().any(|existing| existing == trimmed) {
                raw.push(trimmed.to_string());
            }
        }
    }
    raw
}

struct SearchOptions {
    pattern: String,
    include: Option<String>,
    exclude: Option<String>,
    output_mode: GrepOutputMode,
    before_lines: usize,
    after_lines: usize,
    fixed_strings: bool,
    allow_sensitive: bool,
}

struct ContextSink<'a> {
    display_path: &'a str,
    max_per_file: usize,
    max_remaining: usize,
    lines: Vec<String>,
    match_count: usize,
    file_capped: bool,
}

impl Sink for ContextSink<'_> {
    type Error = io::Error;

    fn matched(&mut self, _searcher: &Searcher, mat: &SinkMatch<'_>) -> Result<bool, Self::Error> {
        let line_num = mat.line_number().unwrap_or(0);
        let text = String::from_utf8_lossy(mat.bytes());
        let text = text.trim_end_matches(['\n', '\r']);
        self.lines
            .push(format!("{}:{line_num}:{text}", self.display_path));
        self.match_count += 1;
        if self.match_count >= self.max_per_file {
            self.file_capped = true;
        }
        Ok(self.match_count < self.max_per_file && self.match_count < self.max_remaining)
    }

    fn context(
        &mut self,
        _searcher: &Searcher,
        context: &SinkContext<'_>,
    ) -> Result<bool, Self::Error> {
        let line_num = context.line_number().unwrap_or(0);
        let text = String::from_utf8_lossy(context.bytes());
        let text = text.trim_end_matches(['\n', '\r']);
        self.lines
            .push(format!("{}-{line_num}-{text}", self.display_path));
        Ok(true)
    }

    fn context_break(&mut self, _searcher: &Searcher) -> Result<bool, Self::Error> {
        if !self.lines.is_empty() && self.lines.last().map(String::as_str) != Some("--") {
            self.lines.push("--".to_string());
        }
        Ok(true)
    }
}

struct CountSink {
    count: usize,
    stop_at_first: bool,
}

impl Sink for CountSink {
    type Error = io::Error;

    fn matched(&mut self, _searcher: &Searcher, _mat: &SinkMatch<'_>) -> Result<bool, Self::Error> {
        self.count += 1;
        Ok(!self.stop_at_first)
    }
}

impl CodeTools {
    pub(crate) async fn grep(&self, args: GrepArgs) -> ToolRun {
        if args.pattern.is_empty() {
            return failure_run("pattern must not be empty".to_string());
        }

        let mut raw_roots = collect_raw_paths(&args);
        if raw_roots.is_empty() {
            raw_roots.push(".".to_string());
        }
        if raw_roots.len() > MAX_PATHS {
            return failure_run(format!(
                "too many paths ({}); maximum is {MAX_PATHS}",
                raw_roots.len()
            ));
        }

        let mut roots = Vec::with_capacity(raw_roots.len());
        for raw in &raw_roots {
            match self.resolve_for_read(raw).await {
                Ok(root) => roots.push(root),
                Err(issue) => return issue.into_run(),
            }
        }

        let workspace = self.canonical_workspace_root().await;
        let opts = SearchOptions {
            pattern: args.pattern,
            include: args.include,
            exclude: args.exclude,
            output_mode: args.output_mode,
            before_lines: args
                .before
                .or(args.context)
                .unwrap_or(0)
                .min(MAX_CONTEXT_LINES),
            after_lines: args
                .after
                .or(args.context)
                .unwrap_or(0)
                .min(MAX_CONTEXT_LINES),
            fixed_strings: args.fixed_strings.unwrap_or(false),
            allow_sensitive: self.allow_sensitive_files(),
        };
        let task_workspace = workspace.clone();

        let result =
            tokio::task::spawn_blocking(move || search(&task_workspace, &roots, &opts)).await;

        match result {
            Ok(Ok(output)) => success_run(output),
            Ok(Err(message)) => failure_run(message),
            Err(error) => failure_run(format!("search task failed: {error}")),
        }
    }
}

fn compile_glob(pattern: Option<&str>, label: &str) -> Result<Option<GlobMatcher>, String> {
    pattern
        .map(|glob| {
            Glob::new(glob)
                .map(|glob| glob.compile_matcher())
                .map_err(|error| format!("invalid {label} glob: {error}"))
        })
        .transpose()
}

fn search(workspace: &Path, roots: &[PathBuf], opts: &SearchOptions) -> Result<String, String> {
    let effective_pattern = if opts.fixed_strings {
        regex::escape(&opts.pattern)
    } else {
        opts.pattern.clone()
    };
    let matcher = build_smart_matcher(&effective_pattern, false)?;
    let include = compile_glob(opts.include.as_deref(), "include")?;
    let exclude = compile_glob(opts.exclude.as_deref(), "exclude")?;

    let mut files: Vec<(PathBuf, String)> = Vec::new();
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for root in roots {
        for file in collect_files(root, opts.allow_sensitive) {
            if !seen.insert(file.clone()) {
                continue;
            }
            let path = relative_path(workspace, root, &file);
            if include
                .as_ref()
                .is_some_and(|include| !include.is_match(&path))
            {
                continue;
            }
            if exclude
                .as_ref()
                .is_some_and(|exclude| exclude.is_match(&path))
            {
                continue;
            }
            files.push((file, path));
        }
    }
    files.sort_by(|a, b| a.1.cmp(&b.1));

    let scope_label = if roots.len() == 1 {
        display_path(workspace, &roots[0])
    } else {
        format!("{} paths", roots.len())
    };

    match opts.output_mode {
        GrepOutputMode::FilesOnly => {
            let mut searcher = build_searcher();
            let mut matched_files: Vec<String> = Vec::new();
            let mut truncated = false;
            for (file, path) in files {
                let mut sink = CountSink {
                    count: 0,
                    stop_at_first: true,
                };
                let _ = searcher.search_path(&matcher, &file, &mut sink);
                if sink.count > 0 {
                    if matched_files.len() >= MAX_SUMMARY_FILES {
                        truncated = true;
                        break;
                    }
                    matched_files.push(path);
                }
            }
            if matched_files.is_empty() {
                return Ok(format!(
                    "No matches for \"{}\" in {scope_label}",
                    opts.pattern
                ));
            }
            let mut output = matched_files.join("\n");
            if truncated {
                output.push_str(&format!(
                    "\n(truncated: showing first {MAX_SUMMARY_FILES} matching files)"
                ));
            }
            Ok(cap_tool_output(output, MAX_OUTPUT_BYTES))
        }
        GrepOutputMode::Count => {
            let mut searcher = build_searcher();
            let mut rows: Vec<String> = Vec::new();
            let mut truncated = false;
            for (file, path) in files {
                let mut sink = CountSink {
                    count: 0,
                    stop_at_first: false,
                };
                let _ = searcher.search_path(&matcher, &file, &mut sink);
                if sink.count > 0 {
                    if rows.len() >= MAX_SUMMARY_FILES {
                        truncated = true;
                        break;
                    }
                    rows.push(format!("{path}:{}", sink.count));
                }
            }
            if rows.is_empty() {
                return Ok(format!(
                    "No matches for \"{}\" in {scope_label}",
                    opts.pattern
                ));
            }
            let mut output = rows.join("\n");
            if truncated {
                output.push_str(&format!(
                    "\n(truncated: showing first {MAX_SUMMARY_FILES} matching files)"
                ));
            }
            Ok(cap_tool_output(output, MAX_OUTPUT_BYTES))
        }
        GrepOutputMode::Content => {
            let has_context = opts.before_lines > 0 || opts.after_lines > 0;
            let mut searcher = if has_context {
                SearcherBuilder::new()
                    .binary_detection(BinaryDetection::quit(b'\x00'))
                    .line_number(true)
                    .before_context(opts.before_lines)
                    .after_context(opts.after_lines)
                    .build()
            } else {
                build_searcher()
            };

            let mut lines: Vec<String> = Vec::new();
            let mut per_file_capped: Vec<String> = Vec::new();
            let mut match_total = 0usize;

            for (file, path) in files {
                if match_total >= MAX_TOTAL_MATCHES {
                    break;
                }
                let remaining = MAX_TOTAL_MATCHES.saturating_sub(match_total);
                if has_context {
                    let mut sink = ContextSink {
                        display_path: &path,
                        max_per_file: MAX_MATCHES_PER_FILE,
                        max_remaining: remaining,
                        lines: Vec::new(),
                        match_count: 0,
                        file_capped: false,
                    };
                    let _ = searcher.search_path(&matcher, &file, &mut sink);
                    if sink.match_count > 0 {
                        if !lines.is_empty() {
                            lines.push("--".to_string());
                        }
                        lines.extend(sink.lines);
                        match_total += sink.match_count;
                        if sink.file_capped {
                            per_file_capped.push(path);
                        }
                    }
                } else {
                    let (hits, file_capped) = search_file_with_matcher(
                        &mut searcher,
                        &matcher,
                        &file,
                        &path,
                        MAX_MATCHES_PER_FILE,
                        remaining,
                        false,
                    );
                    match_total += hits.len();
                    for hit in hits {
                        lines.push(format!("{}:{}:{}", hit.path, hit.line, hit.text));
                    }
                    if file_capped {
                        per_file_capped.push(path);
                    }
                }
            }

            if lines.is_empty() {
                return Ok(format!(
                    "No matches for \"{}\" in {scope_label}",
                    opts.pattern
                ));
            }

            let mut output = lines.join("\n");
            if match_total >= MAX_TOTAL_MATCHES {
                output.push_str(&format!(
                    "\n(truncated: capped at {MAX_TOTAL_MATCHES} matches)"
                ));
            }
            for path in per_file_capped.iter().take(MAX_REPORTED_FILES) {
                output.push_str(&format!(
                    "\n(truncated: stopped after {MAX_MATCHES_PER_FILE} matches in {path})"
                ));
            }

            Ok(cap_tool_output(output, MAX_OUTPUT_BYTES))
        }
    }
}

fn collect_files(root: &Path, allow_sensitive: bool) -> Vec<PathBuf> {
    if root.is_file() {
        if !allow_sensitive && is_sensitive_path(root) {
            return Vec::new();
        }
        return vec![root.to_path_buf()];
    }

    let mut files: Vec<PathBuf> = WalkBuilder::new(root)
        .require_git(false)
        .git_global(false)
        .build()
        .flatten()
        .filter(|entry| {
            entry
                .file_type()
                .is_some_and(|file_type| file_type.is_file())
                && (allow_sensitive || !is_sensitive_path(entry.path()))
        })
        .map(|entry| entry.into_path())
        .collect();

    files.sort();
    files
}
