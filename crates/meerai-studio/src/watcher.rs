use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::indexer::is_sensitive_rel_path;

type FileSnapshot = HashMap<String, (u64, u128)>;

fn build_ignore_set(globs: &[String]) -> GlobSet {
    let mut builder = GlobSetBuilder::new();
    for g in globs {
        if let Ok(glob) = Glob::new(g) {
            builder.add(glob);
        }
    }
    builder.build().unwrap_or_else(|_| GlobSet::empty())
}

const WATCHED_WORKSPACE_TRUST_FILES: &[&str] = &[
    meerai_mcp::config::WORKSPACE_MCP_CONFIG_FILE,
    meerai_mcp::MCP_CONFIG_FILE,
    ".meerai/hooks.json",
];

fn insert_file_meta(map: &mut FileSnapshot, root: &Path, rel_str: String) {
    let Ok(meta) = fs::symlink_metadata(root.join(&rel_str)) else {
        return;
    };
    if !meta.file_type().is_file() {
        return;
    }
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    map.insert(rel_str, (meta.len(), mtime_nanos));
}

fn scan_snapshot(root: &Path, ignore_set: &GlobSet, include_trust_files: bool) -> FileSnapshot {
    let mut map = FileSnapshot::new();
    let mut walker = WalkBuilder::new(root);
    walker.follow_links(false).hidden(false).git_ignore(true);
    for entry_res in walker.build() {
        let Ok(entry) = entry_res else {
            continue;
        };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.starts_with(".git/")
            || rel_str == ".git"
            || rel_str.starts_with(".meerai/studio-data/")
            || rel_str.starts_with(".meerai/artifacts/")
            || rel_str.starts_with(".meerai/checkpoints/")
            || rel_str.starts_with(".meerai/worktrees/")
            || rel_str.starts_with(".meerai/bin/")
            || rel_str.starts_with(".meerai/cache/")
            || rel_str.starts_with(".meerai/tmp/")
            || rel_str == ".meerai/board-runtime.json"
            || is_sensitive_rel_path(&rel_str)
            || ignore_set.is_match(&rel_str)
        {
            continue;
        }
        insert_file_meta(&mut map, root, rel_str);
    }
    if include_trust_files {
        for rel in WATCHED_WORKSPACE_TRUST_FILES {
            insert_file_meta(&mut map, root, (*rel).to_string());
        }
    }
    map
}

fn scan_repo_targets(
    engine: &StudioEngine,
    project_id: &str,
    primary_root: &Path,
    ignore_set: &GlobSet,
) -> HashMap<String, FileSnapshot> {
    let mut snaps = HashMap::new();
    snaps.insert(
        "primary".to_string(),
        scan_snapshot(primary_root, ignore_set, true),
    );
    if let Ok(repos) = engine.list_project_repos(project_id) {
        for repo in repos {
            if !repo.bound
                || !repo.exists_on_disk
                || repo.access_mode == meerai_store::StudioRepoAccessMode::None
            {
                continue;
            }
            let Some(root_str) = repo.root_path.as_deref() else {
                continue;
            };
            let Ok(repo_root) = fs::canonicalize(root_str) else {
                continue;
            };
            if !repo_root.is_dir() {
                continue;
            }
            snaps.insert(repo.alias, scan_snapshot(&repo_root, ignore_set, false));
        }
    }
    snaps
}

fn diff_snapshots(prev: &FileSnapshot, next: &FileSnapshot) -> Vec<String> {
    let mut changed = Vec::new();
    for (path, meta) in next {
        if prev.get(path) != Some(meta) {
            changed.push(path.clone());
        }
    }
    for path in prev.keys() {
        if !next.contains_key(path) {
            changed.push(path.clone());
        }
    }
    changed.sort();
    changed
}

fn diff_repo_snapshots(
    prev: &HashMap<String, FileSnapshot>,
    next: &HashMap<String, FileSnapshot>,
) -> (Vec<String>, Vec<String>) {
    let mut primary_paths = Vec::new();
    let mut all_paths = Vec::new();
    if let Some(next_primary) = next.get("primary") {
        let empty = FileSnapshot::new();
        let prev_primary = prev.get("primary").unwrap_or(&empty);
        primary_paths = diff_snapshots(prev_primary, next_primary);
        all_paths.extend(primary_paths.iter().cloned());
    }
    for (alias, next_snap) in next {
        if alias == "primary" {
            continue;
        }
        let Some(prev_snap) = prev.get(alias) else {
            continue;
        };
        for rel in diff_snapshots(prev_snap, next_snap) {
            all_paths.push(format!("{alias}:{rel}"));
        }
    }
    all_paths.sort();
    (primary_paths, all_paths)
}

impl StudioEngine {
    pub fn start_project_watcher(
        &self,
        project_id: &str,
        poll_interval_ms: Option<u64>,
    ) -> Result<(), StudioError> {
        let project = self.get_project(project_id)?;
        let root = fs::canonicalize(&project.root_path)?;
        let handle = tokio::runtime::Handle::try_current()
            .map_err(|_| StudioError::Internal("no active tokio runtime".to_string()))?;
        let interval_ms = poll_interval_ms.unwrap_or(350).max(25);
        let debounce_ms = (interval_ms / 2).clamp(20, 120);
        let ignore_globs = self
            .read_manifest(project_id)
            .ok()
            .map(|d| d.manifest.ignore_globs)
            .unwrap_or_default();
        let ignore_set = build_ignore_set(&ignore_globs);
        let initial = scan_repo_targets(self, project_id, &root, &ignore_set);
        let engine = self.clone();
        let pid = project_id.to_string();

        self.stop_project_watcher(project_id);
        let join = handle.spawn(async move {
            let _ = engine
                .sync_untrusted_workspace_permissions(&pid, None, None)
                .await;
            let mut prev = initial;
            let mut ticker = tokio::time::interval(Duration::from_millis(interval_ms));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                let eng_scan = engine.clone();
                let pid_scan = pid.clone();
                let root_scan = root.clone();
                let ig = ignore_set.clone();
                let Ok(next) = tokio::task::spawn_blocking(move || {
                    scan_repo_targets(&eng_scan, &pid_scan, &root_scan, &ig)
                })
                .await
                else {
                    continue;
                };
                let (mut primary_check, mut all_check) = diff_repo_snapshots(&prev, &next);
                if primary_check.is_empty() && all_check.is_empty() {
                    prev = next;
                    continue;
                }
                tokio::time::sleep(Duration::from_millis(debounce_ms)).await;
                let eng_scan2 = engine.clone();
                let pid_scan2 = pid.clone();
                let root_scan2 = root.clone();
                let ig2 = ignore_set.clone();
                let settled = tokio::task::spawn_blocking(move || {
                    scan_repo_targets(&eng_scan2, &pid_scan2, &root_scan2, &ig2)
                })
                .await
                .unwrap_or(next);
                let (settled_primary, settled_all) = diff_repo_snapshots(&prev, &settled);
                primary_check = settled_primary;
                all_check = settled_all;
                prev = settled;
                if all_check.is_empty() {
                    continue;
                }
                if !primary_check.is_empty() {
                    let mcp_changed = primary_check.iter().any(|p| {
                        p == meerai_mcp::config::WORKSPACE_MCP_CONFIG_FILE
                            || p == meerai_mcp::MCP_CONFIG_FILE
                    });
                    let trust_file_changed =
                        mcp_changed || primary_check.iter().any(|p| p == ".meerai/hooks.json");
                    let plan_changed = primary_check
                        .iter()
                        .any(|p| p == meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH);
                    let reviews_changed = primary_check
                        .iter()
                        .any(|p| p == meerai_studio_core::kernel::STUDIO_REVIEWS_REL_PATH);
                    let history_changed = primary_check
                        .iter()
                        .any(|p| crate::history::is_history_rel_path(p));
                    let eng = engine.clone();
                    let pid_idx = pid.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = eng.reindex_project(&pid_idx);
                        if history_changed {
                            let _ = eng.sync_history_docs(&pid_idx);
                        }
                    })
                    .await;
                    if mcp_changed {
                        engine.opener().invalidate_mcp(&root).await;
                    }
                    if trust_file_changed {
                        let _ = engine
                            .sync_untrusted_workspace_permissions(&pid, None, None)
                            .await;
                    }
                    if plan_changed {
                        engine.emit(StudioEvent::InitiativeUpdated {
                            project_id: pid.clone(),
                            initiative_id: String::new(),
                            status: "reloaded".to_string(),
                        });
                        engine.emit(StudioEvent::EpicUpdated {
                            project_id: pid.clone(),
                            epic_id: String::new(),
                            status: "reloaded".to_string(),
                        });
                        engine.emit(StudioEvent::ChangeRequestUpdated {
                            project_id: pid.clone(),
                            change_request_id: String::new(),
                            status: "reloaded".to_string(),
                        });
                    }
                    if reviews_changed {
                        engine.emit(StudioEvent::ReviewUpdated {
                            project_id: pid.clone(),
                            review_id: String::new(),
                            status: "reloaded".to_string(),
                        });
                    }
                }
                engine.emit(StudioEvent::WorkspaceChanged {
                    project_id: pid.clone(),
                    paths: all_check,
                });
            }
        });
        self.register_watcher(project_id, join.abort_handle());
        Ok(())
    }
}
