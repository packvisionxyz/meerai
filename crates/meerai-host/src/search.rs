use std::fs;
use std::path::Path;

use crate::workspace::{LocalWorkspace, WorkspaceQuery};

const MAX_PREVIEW_LINES: usize = 500;
const MAX_SEARCH_RESULTS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchMode {
    Files,
    Content,
}

impl SearchMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Files => Self::Content,
            Self::Content => Self::Files,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Files => "Files",
            Self::Content => "Content (rg)",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchMatch {
    pub path: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub snippet: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchPreview {
    pub title: String,
    pub lines: Vec<(usize, String, bool)>,
    pub scroll: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MatchRank {
    pub tier: u8,
    pub pos: usize,
    pub len: usize,
}

pub fn score_candidate(candidate: &str, query: &str) -> Option<MatchRank> {
    if query.is_empty() {
        return Some(MatchRank {
            tier: 0,
            pos: 0,
            len: candidate.len(),
        });
    }

    let cand_lower = candidate.to_lowercase();
    let query_lower = query.to_lowercase();

    if cand_lower.starts_with(&query_lower) {
        return Some(MatchRank {
            tier: 0,
            pos: 0,
            len: candidate.len(),
        });
    }

    if let Some(slash_idx) = cand_lower.rfind('/') {
        let basename = &cand_lower[slash_idx + 1..];
        if basename.starts_with(&query_lower) {
            return Some(MatchRank {
                tier: 1,
                pos: slash_idx + 1,
                len: candidate.len(),
            });
        }
    }

    if let Some(pos) = cand_lower.find(&query_lower) {
        return Some(MatchRank {
            tier: 2,
            pos,
            len: candidate.len(),
        });
    }

    let mut query_chars = query_lower.chars();
    let mut current = query_chars.next()?;
    let mut first_pos = None;
    for (idx, ch) in cand_lower.char_indices() {
        if ch == current {
            if first_pos.is_none() {
                first_pos = Some(idx);
            }
            match query_chars.next() {
                Some(next) => current = next,
                None => {
                    return Some(MatchRank {
                        tier: 3,
                        pos: first_pos.unwrap_or(0),
                        len: candidate.len(),
                    });
                }
            }
        }
    }

    None
}

pub fn discover_workspace_files(workspace: &dyn WorkspaceQuery) -> Vec<String> {
    workspace.list_files()
}

pub fn discover_workspace_dirs(workspace: &dyn WorkspaceQuery) -> Vec<String> {
    workspace.list_dirs()
}

pub fn local_workspace_files(workspace_root: &Path) -> Vec<String> {
    LocalWorkspace::new(workspace_root).list_files()
}

pub fn local_workspace_dirs(workspace_root: &Path) -> Vec<String> {
    LocalWorkspace::new(workspace_root).list_dirs()
}

pub fn search_files(files: &[String], query: &str) -> Vec<SearchMatch> {
    let trimmed = query.trim();
    let mut scored: Vec<(MatchRank, &str)> = files
        .iter()
        .filter_map(|path| score_candidate(path, trimmed).map(|rank| (rank, path.as_str())))
        .collect();

    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(MAX_SEARCH_RESULTS)
        .map(|(_, path)| SearchMatch {
            path: path.to_string(),
            line: None,
            column: None,
            snippet: String::new(),
        })
        .collect()
}

pub fn search_content(
    workspace: &dyn WorkspaceQuery,
    files: &[String],
    query: &str,
) -> Vec<SearchMatch> {
    workspace
        .search_content(files, query)
        .into_iter()
        .map(|hit| SearchMatch {
            path: hit.path,
            line: hit.line,
            column: hit.column,
            snippet: hit.snippet,
        })
        .collect()
}

pub fn resolve_preview_path(
    workspace_root: &Path,
    relative_path: &str,
) -> Option<std::path::PathBuf> {
    let rel = Path::new(relative_path);
    let root_canon = fs::canonicalize(workspace_root).ok()?;
    if rel.is_absolute() {
        let target_canon = fs::canonicalize(rel).ok()?;
        return target_canon
            .starts_with(&root_canon)
            .then_some(target_canon);
    }
    if rel.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    }) {
        return None;
    }
    let candidate = workspace_root.join(rel);
    let target_canon = fs::canonicalize(&candidate).ok()?;
    if target_canon.starts_with(&root_canon) {
        Some(target_canon)
    } else {
        None
    }
}

pub fn resolve_attachment_path(workspace_root: &Path, path: &str) -> Option<std::path::PathBuf> {
    let normalized = path.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    resolve_preview_path(workspace_root, trimmed)
}

pub fn resolve_attached_image_path(path: &str) -> Option<std::path::PathBuf> {
    let normalized = path.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let candidate = Path::new(trimmed);
    if !candidate.is_absolute() {
        return None;
    }
    fs::canonicalize(candidate).ok()
}

pub fn build_search_preview(
    workspace_root: &Path,
    item: &SearchMatch,
    viewport_height: usize,
) -> SearchPreview {
    let title = match item.line {
        Some(ln) => format!("{}:{ln}", item.path),
        None => item.path.clone(),
    };
    let Some(target_path) = resolve_preview_path(workspace_root, &item.path) else {
        return SearchPreview {
            title,
            lines: vec![(1, "(binary or unreadable file)".to_string(), false)],
            scroll: 0,
        };
    };
    let Ok(content) = fs::read_to_string(&target_path) else {
        return SearchPreview {
            title,
            lines: vec![(1, "(binary or unreadable file)".to_string(), false)],
            scroll: 0,
        };
    };

    let all_lines: Vec<&str> = content.lines().collect();
    if all_lines.is_empty() {
        return SearchPreview {
            title,
            lines: vec![(1, "(empty file)".to_string(), false)],
            scroll: 0,
        };
    }

    let focus_line = item.line.unwrap_or(1).clamp(1, all_lines.len());
    let half_window = MAX_PREVIEW_LINES / 2;
    let start_idx = focus_line.saturating_sub(1).saturating_sub(half_window);
    let end_idx = (start_idx + MAX_PREVIEW_LINES).min(all_lines.len());
    let start_idx = end_idx.saturating_sub(MAX_PREVIEW_LINES);

    let highlight_line = item.line.unwrap_or(0);
    let mut lines = Vec::with_capacity(end_idx - start_idx);
    let mut target_rel_idx = 0usize;

    for (offset, text) in all_lines[start_idx..end_idx].iter().enumerate() {
        let line_no = start_idx + offset + 1;
        let is_highlighted = line_no == highlight_line;
        if is_highlighted {
            target_rel_idx = offset;
        }
        lines.push((line_no, (*text).to_string(), is_highlighted));
    }

    let view_h = viewport_height.max(6);
    let max_scroll = lines.len().saturating_sub(view_h);
    let scroll = if item.line.is_some() {
        target_rel_idx.saturating_sub(view_h / 2).min(max_scroll)
    } else {
        0
    };

    SearchPreview {
        title,
        lines,
        scroll,
    }
}
