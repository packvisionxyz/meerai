use std::path::Path;

use ignore::WalkBuilder;
use meerai_core::ToolDefinition;

use crate::code::paths::is_sensitive_path;
use crate::code::{
    CodeTools, MAX_OUTPUT_BYTES, ToolRun, cap_tool_output, failure_run, success_run,
};

const MAX_LIST_DIR_ENTRIES: usize = 500;
const MAX_LIST_DIR_DEPTH: usize = 4;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct ListDirArgs {
    #[schemars(
        description = "Directory path, relative to the workspace root or absolute. Defaults to `.`."
    )]
    #[serde(default, alias = "dir", alias = "directory", alias = "file_path")]
    pub(crate) path: Option<String>,

    #[schemars(
        range(min = 1, max = 4),
        description = "Recursion depth (1-4, defaults to 1)."
    )]
    #[serde(
        default,
        alias = "max_depth",
        deserialize_with = "meerai_core::lenient::option_usize_value"
    )]
    depth: Option<usize>,
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<ListDirArgs>(
        name,
        "List directory entries with sizes, optionally recursively up to depth 4. Respects .gitignore.",
    )
}

impl CodeTools {
    pub(crate) async fn list_dir(&self, args: ListDirArgs) -> ToolRun {
        let raw_path = args.path.as_deref().unwrap_or(".");
        let target = match self.resolve_for_read(raw_path).await {
            Ok(target) => target,
            Err(issue) => return issue.into_run(),
        };

        match tokio::fs::metadata(&target).await {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return failure_run(format!("path is not a directory: {raw_path}")),
            Err(error) => {
                return failure_run(format!("cannot inspect {raw_path}: {error}"));
            }
        }

        let allow_sensitive = self.allow_sensitive_files();
        let depth = args.depth.unwrap_or(1).clamp(1, MAX_LIST_DIR_DEPTH);
        let task_root = target.clone();
        let result = tokio::task::spawn_blocking(move || {
            collect_entries(&task_root, depth, allow_sensitive)
        })
        .await;

        match result {
            Ok(Ok(entries)) => success_run(render(entries)),
            Ok(Err(message)) => failure_run(message),
            Err(error) => failure_run(format!("list task failed: {error}")),
        }
    }
}

fn collect_entries(
    root: &Path,
    depth: usize,
    allow_sensitive: bool,
) -> Result<Vec<(String, bool, u64)>, String> {
    let mut entries = Vec::new();

    for entry in WalkBuilder::new(root)
        .require_git(false)
        .git_global(false)
        .max_depth(Some(depth))
        .build()
    {
        let entry = entry.map_err(|error| format!("cannot walk {}: {error}", root.display()))?;
        if entry.depth() == 0 {
            continue;
        }

        if !allow_sensitive && is_sensitive_path(entry.path()) {
            continue;
        }

        let name = if depth == 1 {
            entry.file_name().to_string_lossy().into_owned()
        } else {
            entry
                .path()
                .strip_prefix(root)
                .unwrap_or(entry.path())
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        };
        let metadata = entry.metadata().ok();
        let is_dir = metadata.as_ref().is_some_and(|metadata| metadata.is_dir());
        let size = metadata
            .as_ref()
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        entries.push((name, is_dir, size));
    }

    entries.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(entries)
}

fn render(entries: Vec<(String, bool, u64)>) -> String {
    if entries.is_empty() {
        return "(empty directory)".to_string();
    }

    let total = entries.len();
    let mut output = String::new();
    for (name, is_dir, size) in entries.into_iter().take(MAX_LIST_DIR_ENTRIES) {
        if is_dir {
            output.push_str(&format!("d {name}/\n"));
        } else {
            output.push_str(&format!("f {name} ({size} bytes)\n"));
        }
    }
    if total > MAX_LIST_DIR_ENTRIES {
        output.push_str(&format!(
            "(truncated: showing first {MAX_LIST_DIR_ENTRIES} of {total} entries)\n"
        ));
    }

    cap_tool_output(output, MAX_OUTPUT_BYTES)
}
