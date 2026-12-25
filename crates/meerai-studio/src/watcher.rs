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
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let mtime_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        map.insert(rel_str, (meta.len(), mtime_nanos));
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
                let plan_changed = paths
                    .iter()
                    .any(|p| p == meerai_studio_core::kernel::STUDIO_PLAN_REL_PATH);
                let reviews_changed = paths
                    .iter()
                    .any(|p| p == meerai_studio_core::kernel::STUDIO_REVIEWS_REL_PATH);
                let eng = engine.clone();
                let pid_idx = pid.clone();
                let _ = tokio::task::spawn_blocking(move || eng.reindex_project(&pid_idx)).await;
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::{Store, StudioParseState};

    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    #[tokio::test]
    async fn ac15_watcher_reindexes_and_records_budget_diagnostic() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("proj");
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(tmp.path().join("data")),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Watcher Demo".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let manifest = engine.read_manifest(&proj.id).unwrap();
        let mut next_manifest = manifest.manifest.clone();
        next_manifest.budgets.max_asset_bytes = 512;
        let updated_manifest =
            meerai_studio_core::kernel::render_manifest_jsonc(&next_manifest).unwrap();
        engine
            .update_manifest(&proj.id, &updated_manifest, Some(&manifest.sha256))
            .unwrap();

        let mut rx = engine.subscribe();
        engine.start_project_watcher(&proj.id, Some(40)).unwrap();

        let assets_dir = proj_dir.join("assets");
        fs::create_dir_all(&assets_dir).unwrap();
        let total_len: u32 = 2048;
        let json_body = br#"{"asset":{"version":"2.0"}}"#;
        let chunk_len = total_len - 20;
        let mut glb = Vec::with_capacity(total_len as usize);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&total_len.to_le_bytes());
        glb.extend_from_slice(&chunk_len.to_le_bytes());
        glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
        glb.extend_from_slice(json_body);
        glb.resize(total_len as usize, 0x20);
        fs::write(assets_dir.join("hero.glb"), glb).unwrap();

        let changed = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match rx.recv().await {
                    Ok(StudioEvent::WorkspaceChanged { project_id, paths })
                        if project_id == proj.id
                            && paths.iter().any(|p| p == "assets/hero.glb") =>
                    {
                        break paths;
                    }
                    Ok(_) => continue,
                    Err(err) => panic!("event channel error: {err}"),
                }
            }
        })
        .await
        .expect("timed out waiting for WorkspaceChanged");
        assert!(changed.iter().any(|p| p == "assets/hero.glb"));

        let assets = engine.list_assets(&proj.id, None).unwrap();
        let hero = assets
            .iter()
            .find(|a| a.rel_path == "assets/hero.glb")
            .expect("hero.glb should be indexed");
        assert_eq!(hero.parse_state, StudioParseState::Warning);
        assert!(
            hero.diagnostics_json.contains("budget_max_asset_bytes"),
            "diagnostics={}",
            hero.diagnostics_json
        );

        engine.stop_project_watcher(&proj.id);
    }
}
