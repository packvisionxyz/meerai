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

fn scan_snapshot(root: &Path, ignore_set: &GlobSet) -> FileSnapshot {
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
            || rel_str.starts_with(".meerai/bin/")
            || rel_str.starts_with(".meerai/tmp/")
            || rel_str == ".meerai/board-runtime.json"
            || is_sensitive_rel_path(&rel_str)
            || ignore_set.is_match(&rel_str)
        {
            continue;
        }
        insert_file_meta(&mut map, root, rel_str);
    }
    for rel in WATCHED_WORKSPACE_TRUST_FILES {
        insert_file_meta(&mut map, root, (*rel).to_string());
    }
    map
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
        let initial = scan_snapshot(&root, &ignore_set);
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
                let root_scan = root.clone();
                let ig = ignore_set.clone();
                let Ok(next) =
                    tokio::task::spawn_blocking(move || scan_snapshot(&root_scan, &ig)).await
                else {
                    continue;
                };
                if diff_snapshots(&prev, &next).is_empty() {
                    continue;
                }
                tokio::time::sleep(Duration::from_millis(debounce_ms)).await;
                let root_scan2 = root.clone();
                let ig2 = ignore_set.clone();
                let settled = tokio::task::spawn_blocking(move || scan_snapshot(&root_scan2, &ig2))
                    .await
                    .unwrap_or(next);
                let paths = diff_snapshots(&prev, &settled);
                prev = settled;
                if paths.is_empty() {
                    continue;
                }
                let mcp_changed = paths.iter().any(|p| {
                    p == meerai_mcp::config::WORKSPACE_MCP_CONFIG_FILE
                        || p == meerai_mcp::MCP_CONFIG_FILE
                });
                let trust_file_changed =
                    mcp_changed || paths.iter().any(|p| p == ".meerai/hooks.json");
                let plan_changed = paths
                    .iter()
                    .any(|p| p == meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH);
                let reviews_changed = paths
                    .iter()
                    .any(|p| p == meerai_studio_core::kernel::STUDIO_REVIEWS_REL_PATH);
                let eng = engine.clone();
                let pid_idx = pid.clone();
                let _ = tokio::task::spawn_blocking(move || eng.reindex_project(&pid_idx)).await;
                if mcp_changed {
                    engine.opener().invalidate_mcp(&root).await;
                }
                if trust_file_changed {
                    let _ = engine
                        .sync_untrusted_workspace_permissions(&pid, None, None)
                        .await;
                }
                if plan_changed {
                    engine.emit(StudioEvent::MilestoneUpdated {
                        project_id: pid.clone(),
                        milestone_id: String::new(),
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
                engine.emit(StudioEvent::WorkspaceChanged {
                    project_id: pid.clone(),
                    paths,
                });
            }
        });
        self.register_watcher(project_id, join.abort_handle());
        Ok(())
    }
}
