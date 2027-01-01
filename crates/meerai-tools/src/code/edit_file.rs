use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::PathBuf;

use meerai_core::{FileChangeKind, FileDiff, ToolDefinition};

use crate::code::paths::display_path;
use crate::code::{CodeTools, ToolRun, diff, failure_run, success_run};

const MAX_REPORTED_LINES: usize = 20;
const MAX_BATCH_EDITS: usize = 20;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct EditOperation {
    #[schemars(
        description = "File path for this edit. Falls back to top-level `path` when omitted."
    )]
    #[serde(default, alias = "file", alias = "file_path", alias = "filename")]
    pub(crate) path: Option<String>,

    #[schemars(
        description = "Text to replace. Exact match wins; else unique normalized match is used."
    )]
    #[serde(alias = "old_text", alias = "old")]
    old_string: String,

    #[schemars(description = "Replacement text for old_string.")]
    #[serde(alias = "new_text", alias = "new")]
    new_string: String,

    #[schemars(description = "Replace every occurrence instead of requiring a unique match.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_bool_value")]
    replace_all: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct EditFileArgs {
    #[schemars(description = "File path, relative to the workspace root or absolute.")]
    #[serde(default, alias = "file", alias = "file_path", alias = "filename")]
    pub(crate) path: Option<String>,

    #[schemars(
        description = "Text to replace. Exact match wins; else unique normalized match is used."
    )]
    #[serde(default, alias = "old_text", alias = "old")]
    old_string: Option<String>,

    #[schemars(description = "Replacement text for old_string.")]
    #[serde(default, alias = "new_text", alias = "new")]
    new_string: Option<String>,

    #[schemars(description = "Replace every occurrence instead of requiring a unique match.")]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_bool_value")]
    replace_all: Option<bool>,

    #[schemars(
        description = "Atomic batch of up to 20 edits across one or more files. Do not mix with `old_string`/`new_string`."
    )]
    #[serde(default)]
    pub(crate) edits: Option<Vec<EditOperation>>,
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<EditFileArgs>(
        name,
        "Replace text in one or more files atomically. Use `old_string`/`new_string` for one edit or `edits` for up to 20 edits.",
    )
}

struct EditOutcome {
    updated: String,
    replaced: usize,
    repaired: bool,
}

struct StagedFile {
    target: PathBuf,
    display: String,
    original: String,
    working: String,
    replacements: usize,
    repaired: bool,
}

fn apply_edit_in_memory(
    display: &str,
    content: &str,
    old_string: &str,
    new_string: &str,
    replace_all: bool,
) -> Result<EditOutcome, String> {
    if old_string.is_empty() {
        return Err("old_string must not be empty".to_string());
    }

    let exact_lines = occurrence_lines(content, old_string);
    let (needle, repaired) = if exact_lines.is_empty() {
        match repair_anchor(content, old_string) {
            Repair::Unique { text } => (text, true),
            Repair::Ambiguous(lines) => {
                return Err(ambiguous_message(display, &lines));
            }
            Repair::Missing(candidates) => {
                return Err(missing_message(display, &candidates));
            }
        }
    } else {
        (old_string.to_string(), false)
    };

    let matches = occurrence_lines(content, &needle);
    if matches.is_empty() {
        return Err(format!("old_string not found in {display}"));
    }

    if matches.len() > 1 && !replace_all {
        let shown = matches
            .iter()
            .take(MAX_REPORTED_LINES)
            .map(usize::to_string)
            .collect::<Vec<String>>()
            .join(", ");
        let suffix = if matches.len() > MAX_REPORTED_LINES {
            ", ..."
        } else {
            ""
        };
        return Err(format!(
            "old_string occurs {} times in {display} (lines {shown}{suffix}); make the match unique or set replace_all to true",
            matches.len()
        ));
    }

    let replacement = if repaired {
        let line_ending = if content.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        normalize_newlines(new_string, line_ending)
    } else {
        new_string.to_string()
    };
    let replaced = if replace_all { matches.len() } else { 1 };
    let updated = if replace_all {
        content.replace(&needle, &replacement)
    } else {
        content.replacen(&needle, &replacement, 1)
    };

    Ok(EditOutcome {
        updated,
        replaced,
        repaired,
    })
}

impl CodeTools {
    pub(crate) async fn edit_file(&self, args: EditFileArgs) -> ToolRun {
        let has_single_fields = args.old_string.is_some() || args.new_string.is_some();
        match args.edits {
            Some(edits) => {
                if has_single_fields {
                    return failure_run(
                        "do not combine `edits` with top-level `old_string`/`new_string`"
                            .to_string(),
                    );
                }
                if edits.is_empty() {
                    return failure_run("edits must not be empty".to_string());
                }
                if edits.len() > MAX_BATCH_EDITS {
                    return failure_run(format!(
                        "too many edits in batch ({}); maximum is {MAX_BATCH_EDITS}",
                        edits.len()
                    ));
                }
                self.apply_batch_edits(args.path.as_deref(), edits).await
            }
            None => {
                let Some(path) = args.path.filter(|p| !p.trim().is_empty()) else {
                    return failure_run("missing required field `path`".to_string());
                };
                let Some(old_string) = args.old_string else {
                    return failure_run("missing required field `old_string`".to_string());
                };
                let Some(new_string) = args.new_string else {
                    return failure_run("missing required field `new_string`".to_string());
                };
                self.apply_single_edit(
                    &path,
                    &old_string,
                    &new_string,
                    args.replace_all.unwrap_or(false),
                )
                .await
            }
        }
    }

    async fn apply_single_edit(
        &self,
        raw_path: &str,
        old_string: &str,
        new_string: &str,
        replace_all: bool,
    ) -> ToolRun {
        if old_string.is_empty() {
            return failure_run("old_string must not be empty".to_string());
        }

        let target = match self.resolve_for_write(raw_path).await {
            Ok(target) => target,
            Err(issue) => return issue.into_run(),
        };
        let display = display_path(&self.canonical_workspace_root().await, &target);

        let content = match tokio::fs::read(&target).await {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(content) => content,
                Err(_) => return failure_run(format!("file is not valid UTF-8: {display}")),
            },
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return failure_run(format!("file does not exist: {display}"));
            }
            Err(error) => return failure_run(format!("cannot read {display}: {error}")),
        };

        let outcome =
            match apply_edit_in_memory(&display, &content, old_string, new_string, replace_all) {
                Ok(outcome) => outcome,
                Err(msg) => return failure_run(msg),
            };

        if let Err(error) = tokio::fs::write(&target, outcome.updated.as_bytes()).await {
            return failure_run(format!("cannot write {display}: {error}"));
        }

        let unified = diff::unified_diff(&display, &content, &outcome.updated);
        let label = if outcome.replaced == 1 {
            "occurrence"
        } else {
            "occurrences"
        };
        let mut summary = format!("Replaced {} {label} in {display}.", outcome.replaced);
        if outcome.repaired {
            summary.push_str(" Anchor repaired by normalizing whitespace or line prefixes.");
        }
        let stdout = if unified.is_empty() {
            summary.push_str(" No content change.");
            summary
        } else {
            format!("{summary}\n\n{unified}")
        };

        let mut run = success_run(stdout);
        run.file_changes = vec![FileDiff {
            path: display,
            kind: FileChangeKind::Modified,
            unified_diff: unified,
        }];
        run
    }

    async fn apply_batch_edits(
        &self,
        default_path: Option<&str>,
        edits: Vec<EditOperation>,
    ) -> ToolRun {
        let total = edits.len();
        let workspace = self.canonical_workspace_root().await;
        let mut staged: Vec<StagedFile> = Vec::new();
        let mut index_by_path: HashMap<PathBuf, usize> = HashMap::new();

        for (idx, op) in edits.into_iter().enumerate() {
            let number = idx + 1;
            let raw_path = op
                .path
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .or_else(|| default_path.filter(|p| !p.trim().is_empty()));
            let Some(raw_path) = raw_path else {
                return failure_run(format!(
                    "edit {number}/{total} failed: missing `path` and no top-level `path` provided\nNo files were modified."
                ));
            };
            let target = match self.resolve_for_write(raw_path).await {
                Ok(target) => target,
                Err(issue) => return issue.into_run(),
            };
            let display = display_path(&workspace, &target);

            let file_idx = if let Some(&existing) = index_by_path.get(&target) {
                existing
            } else {
                let content = match tokio::fs::read(&target).await {
                    Ok(bytes) => match String::from_utf8(bytes) {
                        Ok(content) => content,
                        Err(_) => {
                            return failure_run(format!(
                                "edit {number}/{total} failed in {display}: file is not valid UTF-8\nNo files were modified."
                            ));
                        }
                    },
                    Err(error) if error.kind() == ErrorKind::NotFound => {
                        return failure_run(format!(
                            "edit {number}/{total} failed in {display}: file does not exist\nNo files were modified."
                        ));
                    }
                    Err(error) => {
                        return failure_run(format!(
                            "edit {number}/{total} failed in {display}: cannot read {display}: {error}\nNo files were modified."
                        ));
                    }
                };
                let new_idx = staged.len();
                staged.push(StagedFile {
                    target: target.clone(),
                    display: display.clone(),
                    original: content.clone(),
                    working: content,
                    replacements: 0,
                    repaired: false,
                });
                index_by_path.insert(target, new_idx);
                new_idx
            };

            let file = &mut staged[file_idx];
            match apply_edit_in_memory(
                &file.display,
                &file.working,
                &op.old_string,
                &op.new_string,
                op.replace_all.unwrap_or(false),
            ) {
                Ok(outcome) => {
                    file.working = outcome.updated;
                    file.replacements += outcome.replaced;
                    file.repaired |= outcome.repaired;
                }
                Err(err) => {
                    return failure_run(format!(
                        "edit {number}/{total} failed in {}: {err}\nNo files were modified.",
                        file.display
                    ));
                }
            }
        }

        let mut total_replacements = 0usize;
        let mut repaired_any = false;
        let mut diffs: Vec<String> = Vec::new();
        let mut file_changes: Vec<FileDiff> = Vec::new();

        for file in staged {
            if let Err(error) = tokio::fs::write(&file.target, file.working.as_bytes()).await {
                return failure_run(format!("cannot write {}: {error}", file.display));
            }
            let unified = diff::unified_diff(&file.display, &file.original, &file.working);
            total_replacements += file.replacements;
            repaired_any |= file.repaired;
            if !unified.is_empty() {
                diffs.push(unified.clone());
            }
            file_changes.push(FileDiff {
                path: file.display,
                kind: FileChangeKind::Modified,
                unified_diff: unified,
            });
        }

        let file_count = file_changes.len();
        let mut summary = format!(
            "Applied {total} edits ({total_replacements} occurrences) across {file_count} file(s)."
        );
        if repaired_any {
            summary.push_str(" Anchor repaired by normalizing whitespace or line prefixes.");
        }
        let stdout = if diffs.is_empty() {
            summary.push_str(" No content change.");
            summary
        } else {
            format!("{summary}\n\n{}", diffs.join("\n"))
        };

        let mut run = success_run(stdout);
        run.file_changes = file_changes;
        run
    }
}

fn occurrence_lines(content: &str, needle: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut offset = 0;

    while let Some(index) = content[offset..].find(needle) {
        let position = offset + index;
        let line = content[..position]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count()
            + 1;
        lines.push(line);
        offset = position + needle.len();
    }

    lines
}

enum Repair {
    Unique { text: String },
    Ambiguous(Vec<usize>),
    Missing(Vec<(usize, String)>),
}

fn repair_anchor(content: &str, old: &str) -> Repair {
    let old_lines: Vec<&str> = old.lines().map(strip_line_prefix).map(str::trim).collect();
    if old_lines.is_empty() || old_lines.iter().all(|line| line.is_empty()) {
        return Repair::Missing(Vec::new());
    }
    let file_lines: Vec<&str> = content.split_inclusive('\n').collect();
    if old_lines.len() > file_lines.len() {
        return Repair::Missing(closest_lines(&file_lines, &old_lines));
    }

    let mut windows = Vec::new();
    for start in 0..=file_lines.len() - old_lines.len() {
        if old_lines
            .iter()
            .enumerate()
            .all(|(offset, old_line)| file_lines[start + offset].trim() == *old_line)
        {
            windows.push(start);
        }
    }

    match windows.as_slice() {
        [start] => {
            let mut text = file_lines[*start..*start + old_lines.len()].concat();
            if !old.ends_with('\n') {
                text = text.trim_end_matches(['\n', '\r']).to_string();
            }
            Repair::Unique { text }
        }
        [] => Repair::Missing(closest_lines(&file_lines, &old_lines)),
        _ => Repair::Ambiguous(windows.iter().map(|start| start + 1).collect()),
    }
}

fn strip_line_prefix(line: &str) -> &str {
    let trimmed = line.trim_start();
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return line;
    }
    let rest = &trimmed[digits..];
    if let Some(rest) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('|')) {
        return rest.trim_start();
    }
    line
}

fn closest_lines(file_lines: &[&str], old_lines: &[&str]) -> Vec<(usize, String)> {
    let Some(first) = old_lines.iter().find(|line| !line.is_empty()) else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    for (index, line) in file_lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed == *first || trimmed.contains(*first) || first.contains(trimmed) {
            candidates.push((index + 1, trimmed.to_string()));
            if candidates.len() == 3 {
                break;
            }
        }
    }
    candidates
}

fn ambiguous_message(display: &str, lines: &[usize]) -> String {
    let shown = lines
        .iter()
        .take(MAX_REPORTED_LINES)
        .map(usize::to_string)
        .collect::<Vec<String>>()
        .join(", ");
    let suffix = if lines.len() > MAX_REPORTED_LINES {
        ", ..."
    } else {
        ""
    };
    format!(
        "old_string not found in {display}; it matches {} places after normalizing whitespace or line prefixes (lines {shown}{suffix}). Include more context to make it unique.",
        lines.len()
    )
}

fn missing_message(display: &str, candidates: &[(usize, String)]) -> String {
    let mut message = format!("old_string not found in {display}.");
    if !candidates.is_empty() {
        message.push_str(" Closest lines:");
        for (line, text) in candidates {
            message.push_str(&format!("\n  {line}: {text}"));
        }
        message
            .push_str("\nCopy the exact text from the file, or use read_file with offset/limit.");
    }
    message
}

fn normalize_newlines(text: &str, line_ending: &str) -> String {
    if line_ending == "\n" {
        text.replace("\r\n", "\n")
    } else {
        text.replace("\r\n", "\n").replace('\n', line_ending)
    }
}
