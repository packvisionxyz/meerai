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
    let collapsed = description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use meerai_store::{HubCostWindow, HubWorkspacePatch, NewHubWorkspace};

    use super::*;

    fn init_git_repo(root: &Path) {
        let status = Command::new("git")
            .args(["init", "-q"])
            .arg(root)
            .status()
            .unwrap();
        assert!(status.success());
        for args in [
            ["config", "user.name", "Test User"],
            ["config", "user.email", "test@example.com"],
        ] {
            let ok = Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .status()
                .unwrap();
            assert!(ok.success());
        }
        fs::write(root.join("README.md"), "# test\n").unwrap();
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(root)
                .args(["add", "."])
                .status()
                .unwrap()
                .success()
        );
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(root)
                .args(["commit", "-q", "-m", "init"])
                .status()
                .unwrap()
                .success()
        );
    }

    #[test]
    fn format_hub_commit_subject_sanitizes_scope_and_description() {
        assert_eq!(
            format_hub_commit_subject("Support Bot!", "  scheduled   run (abc). "),
            "chore(supportbot): scheduled run (abc)"
        );
        assert_eq!(
            format_hub_commit_subject("---", ""),
            "chore(hub): update workspace files"
        );
    }

    #[test]
    fn auto_commit_hub_paths_respects_policy_and_scopes_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        fs::create_dir_all(&ws).unwrap();
        init_git_repo(&ws);
        let canonical = fs::canonicalize(&ws).unwrap().to_string_lossy().to_string();

        let store = Store::open(":memory:").unwrap();
        let record = store
            .hub()
            .create_workspace(&NewHubWorkspace {
                name: "Pack".to_string(),
                path: canonical.clone(),
                orchestrator_provider: None,
                orchestrator_model: None,
                default_effort: None,
                default_temperature: None,
                max_cost_usd: None,
                cost_window: HubCostWindow::Lifetime,
                network_policy: None,
                dirs: Vec::new(),
            })
            .unwrap();

        fs::write(ws.join("unrelated.txt"), "dirty\n").unwrap();
        fs::write(ws.join("report.md"), "daily summary\n").unwrap();

        store
            .hub()
            .update_workspace(
                &record.id,
                &HubWorkspacePatch {
                    auto_commit: Some(false),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(
            auto_commit_hub_paths(
                &store,
                &canonical,
                "support",
                "add report",
                &["report.md".to_string()],
            )
            .is_none()
        );

        store
            .hub()
            .update_workspace(
                &record.id,
                &HubWorkspacePatch {
                    auto_commit: Some(true),
                    ..Default::default()
                },
            )
            .unwrap();
        let report = auto_commit_hub_paths(
            &store,
            &canonical,
            "support",
            "add report",
            &["report.md".to_string(), "report.md".to_string()],
        )
        .expect("expected scoped commit");
        assert_eq!(report.files_committed, 1);

        let changes = meerai_host::list_workspace_git_changes(&ws);
        assert!(changes.entries.iter().any(|e| e.path == "unrelated.txt"));
        assert!(!changes.entries.iter().any(|e| e.path == "report.md"));

        let non_git = tmp.path().join("plain");
        fs::create_dir_all(&non_git).unwrap();
        fs::write(non_git.join("a.txt"), "hello\n").unwrap();
        assert!(
            auto_commit_hub_paths(
                &store,
                &non_git.to_string_lossy(),
                "hub",
                "no-op",
                &["a.txt".to_string()],
            )
            .is_none()
        );
    }
}
