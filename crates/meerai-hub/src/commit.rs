use std::collections::HashSet;
use std::path::Path;

use meerai_host::WorkspaceGitCommitReport;
use meerai_store::Store;

pub(crate) fn workspace_auto_commit_enabled(store: &Store, canonical_workspace: &str) -> bool {
    store
        .hub()
        .get_workspace_by_path(canonical_workspace)
        .ok()
        .flatten()
        .map_or(true, |ws| ws.auto_commit)
}

pub(crate) fn format_hub_commit_subject(scope: &str, description: &str) -> String {
    let cleaned_scope: String = scope
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let scope_part = cleaned_scope.trim_matches(|c| matches!(c, '-' | '_'));
    let effective_scope = if scope_part.is_empty() {
        "hub"
    } else {
        scope_part
    };
    let collapsed = description.split_whitespace().collect::<Vec<_>>().join(" ");
    let desc_part = collapsed.trim_end_matches('.').trim();
    let effective_desc = if desc_part.is_empty() {
        "update workspace files"
    } else {
        desc_part
    };
    format!("chore({effective_scope}): {effective_desc}")
}

pub(crate) fn auto_commit_hub_paths(
    store: &Store,
    canonical_workspace: &str,
    scope: &str,
    description: &str,
    rel_paths: &[String],
) -> Option<WorkspaceGitCommitReport> {
    if rel_paths.is_empty() || !workspace_auto_commit_enabled(store, canonical_workspace) {
        return None;
    }
    let root = Path::new(canonical_workspace);
    if !meerai_host::is_git_repo(root) {
        return None;
    }
    let mut seen = HashSet::new();
    let mut unique_paths = Vec::with_capacity(rel_paths.len());
    for raw in rel_paths {
        let normalized = raw.trim().replace('\\', "/");
        if !normalized.is_empty() && seen.insert(normalized.clone()) {
            unique_paths.push(normalized);
        }
    }
    if unique_paths.is_empty() {
        return None;
    }
    let subject = format_hub_commit_subject(scope, description);
    match meerai_host::commit_workspace_changes(root, &subject, Some(&unique_paths), None) {
        Ok(Some(report)) => Some(report),
        Ok(None) => None,
        Err(err) => {
            eprintln!("meerai-hub: auto-commit skipped for {canonical_workspace}: {err}");
            None
        }
    }
}
