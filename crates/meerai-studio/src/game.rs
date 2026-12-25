use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use meerai_core::env::now_millis;
use meerai_store::{
    NewStudioPlaytestRun, NewStudioSnapshot, StudioPlaytestRun, StudioPlaytestState,
    StudioSnapshotRecord, StudioSnapshotSource,
};
use meerai_studio_core::game::{
    GeneratedModuleFile, NarrativeAuditReport, SpinePoseResult, audit_narrative_locales,
    evaluate_spine_pose, generate_threejs_modules, generate_tier2_adapter_manifest,
    parse_narrative_graph, parse_spine_skeleton,
};
use meerai_studio_core::kernel::sha256_hex;
use meerai_studio_physics::{
    ColliderShape, PhysicsStepResult, auto_fit_collider, parse_physics_world,
    simulate_physics_ticks,
};
use meerai_studio_render::{Scene3dSpec, render_6_angle_turntable_pngs};

use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

const MAX_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;
pub const PLAYTEST_NON_SANDBOXED_DISCLOSURE: &str = "External preview/playtest runs as a supervised host process or local PTY inheriting user OS policy. It is NOT a sandbox.";

impl StudioEngine {
    pub fn capture_turntable_snapshots(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        scene_spec: &Scene3dSpec,
        width: u32,
        height: u32,
    ) -> Result<Vec<StudioSnapshotRecord>, StudioError> {
        let project = self.get_project(project_id)?;
        let frames = render_6_angle_turntable_pngs(
            scene_spec,
            width.clamp(16, 1024),
            height.clamp(16, 1024),
        )
        .map_err(|e| StudioError::InvalidInput(e.to_string()))?;
        let snap_dir = Path::new(&project.root_path).join(".meerai/studio/snapshots");
        fs::create_dir_all(&snap_dir)?;
        let mut records = Vec::with_capacity(frames.len());
        for (yaw_deg, png) in frames {
            let sha = sha256_hex(&png);
            let rel = format!(
                ".meerai/studio/snapshots/{}_yaw{}.png",
                &sha[..12],
                yaw_deg.round() as i32
            );
            let full = Path::new(&project.root_path).join(&rel);
            write_file_atomic(&full, &png)?;
            let id = format!("ssnap_{}", &sha[..16]);
            let rec = self.store().studio().create_snapshot(NewStudioSnapshot {
                id,
                project_id: project_id.to_string(),
                asset_id: asset_id.map(ToOwned::to_owned),
                source_kind: StudioSnapshotSource::Capture,
                source_ref: Some(format!("turntable:{yaw_deg:.0}")),
                image_rel_path: rel,
                width_px: width.clamp(16, 1024) as i64,
                height_px: height.clamp(16, 1024) as i64,
                camera_json: Some(
                    serde_json::json!({ "yawDeg": yaw_deg, "pitchDeg": 18.0 }).to_string(),
                ),
                anim_state_json: None,
                content_sha256: sha,
            })?;
            records.push(rec);
        }
        Ok(records)
    }

    pub fn upload_desktop_snapshot(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        source_kind: StudioSnapshotSource,
        width_px: u32,
        height_px: u32,
        png_bytes: &[u8],
    ) -> Result<StudioSnapshotRecord, StudioError> {
        let project = self.get_project(project_id)?;
        if png_bytes.is_empty() || png_bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(StudioError::InvalidInput(format!(
                "snapshot size must be between 1 and {MAX_SNAPSHOT_BYTES} bytes"
            )));
        }
        let sha = sha256_hex(png_bytes);
        let rel = format!(".meerai/studio/snapshots/{}.png", &sha[..16]);
        let full = Path::new(&project.root_path).join(&rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        write_file_atomic(&full, png_bytes)?;
        let id = format!("ssnap_{}", &sha[..16]);
        Ok(self.store().studio().create_snapshot(NewStudioSnapshot {
            id,
            project_id: project_id.to_string(),
            asset_id: asset_id.map(ToOwned::to_owned),
            source_kind,
            source_ref: Some("desktop_upload".to_string()),
            image_rel_path: rel,
            width_px: width_px as i64,
            height_px: height_px as i64,
            camera_json: None,
            anim_state_json: None,
            content_sha256: sha,
        })?)
    }

    pub fn simulate_project_physics(
        &self,
        project_id: &str,
        raw_physics: &str,
        ticks: u32,
        dt: f32,
    ) -> Result<PhysicsStepResult, StudioError> {
        let _ = self.get_project(project_id)?;
        let spec = parse_physics_world(raw_physics)
            .map_err(|e| StudioError::InvalidInput(e.to_string()))?;
        Ok(simulate_physics_ticks(&spec, ticks.clamp(1, 600), dt))
    }

    pub fn auto_fit_project_collider(
        &self,
        project_id: &str,
        min: [f32; 3],
        max: [f32; 3],
        shape_hint: &str,
    ) -> Result<ColliderShape, StudioError> {
        let _ = self.get_project(project_id)?;
        Ok(auto_fit_collider(min, max, shape_hint))
    }

    pub fn evaluate_project_spine(
        &self,
        project_id: &str,
        raw_spine: &str,
        anim_name: Option<&str>,
        time_s: f64,
    ) -> Result<SpinePoseResult, StudioError> {
        let _ = self.get_project(project_id)?;
        let skel = parse_spine_skeleton(raw_spine)?;
        Ok(evaluate_spine_pose(&skel, anim_name, time_s))
    }

    pub fn audit_project_narrative(
        &self,
        project_id: &str,
        raw_dialogue: &str,
        locales: &BTreeMap<String, BTreeMap<String, String>>,
    ) -> Result<NarrativeAuditReport, StudioError> {
        let _ = self.get_project(project_id)?;
        let graph = parse_narrative_graph(raw_dialogue)?;
        Ok(audit_narrative_locales(&graph, locales))
    }

    pub fn preview_game_codegen(
        &self,
        project_id: &str,
        target_runtime: Option<&str>,
    ) -> Result<Vec<GeneratedModuleFile>, StudioError> {
        let project = self.get_project(project_id)?;
        let runtime = target_runtime
            .or(project.target_runtime.as_deref())
            .unwrap_or("threejs_webgpu");
        let mut files = generate_threejs_modules(&project.name);
        if runtime != "threejs_webgpu" {
            files.push(generate_tier2_adapter_manifest(&project.name, runtime));
        }
        Ok(files)
    }

    pub fn apply_game_codegen(
        &self,
        project_id: &str,
        target_runtime: Option<&str>,
    ) -> Result<Vec<GeneratedModuleFile>, StudioError> {
        let project = self.get_project(project_id)?;
        let files = self.preview_game_codegen(project_id, target_runtime)?;
        let root = Path::new(&project.root_path);
        for file in &files {
            let full = root.join(&file.rel_path);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent)?;
            }
            write_file_atomic(&full, file.content.as_bytes())?;
        }
        Ok(files)
    }

    pub fn start_playtest_run(
        &self,
        project_id: &str,
        command_display: &str,
        operator_confirmed: bool,
    ) -> Result<StudioPlaytestRun, StudioError> {
        let _ = self.get_project(project_id)?;
        if !operator_confirmed {
            return Err(StudioError::ApprovalRequired(
                PLAYTEST_NON_SANDBOXED_DISCLOSURE.to_string(),
            ));
        }
        if command_display.trim().is_empty() {
            return Err(StudioError::InvalidInput(
                "playtest command_display must not be empty".to_string(),
            ));
        }
        let now = now_millis() as i64;
        let id = format!(
            "splay_{}",
            &sha256_hex(format!("{project_id}:{now}:{command_display}").as_bytes())[..16]
        );
        Ok(self
            .store()
            .studio()
            .create_playtest_run(NewStudioPlaytestRun {
                id,
                project_id: project_id.to_string(),
                command_display: command_display.trim().to_string(),
                state: StudioPlaytestState::Running,
            })?)
    }

    pub fn stop_playtest_run(
        &self,
        project_id: &str,
        run_id: &str,
    ) -> Result<StudioPlaytestRun, StudioError> {
        let _ = self.get_project(project_id)?;
        self.store()
            .studio()
            .finish_playtest_run(run_id, StudioPlaytestState::Exited, Some(0))?
            .ok_or_else(|| StudioError::NotFound(format!("studio playtest run '{run_id}'")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};
    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;
    use meerai_studio_render::Scene3dNode;
    use std::sync::Arc;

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

    #[test]
    fn phase8_turntable_physics_spine_codegen_and_playtest_work() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_dir = tmp.path().join("game_p8");
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let project = engine
            .create_project(CreateStudioProjectInput {
                name: "Nebula".to_string(),
                root_path: proj_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: Some("threejs_webgpu".to_string()),
                scaffold: true,
            })
            .unwrap();

        let snaps = engine
            .capture_turntable_snapshots(
                &project.id,
                None,
                &Scene3dSpec {
                    id: "hero".to_string(),
                    background: [10, 12, 18],
                    colorway: "default".to_string(),
                    nodes: vec![Scene3dNode {
                        id: "core".to_string(),
                        center: [0.0, 0.0, 0.0],
                        radius: 1.0,
                        color: [100, 160, 255],
                    }],
                },
                32,
                32,
            )
            .unwrap();
        assert_eq!(snaps.len(), 6);

        let files = engine.apply_game_codegen(&project.id, None).unwrap();
        assert_eq!(files.len(), 9);
        assert!(proj_dir.join("src/generated/world-bootstrap.ts").is_file());

        assert!(matches!(
            engine.start_playtest_run(&project.id, "pnpm dev", false),
            Err(StudioError::ApprovalRequired(_))
        ));
        let run = engine
            .start_playtest_run(&project.id, "pnpm dev", true)
            .unwrap();
        let stopped = engine.stop_playtest_run(&project.id, &run.id).unwrap();
        assert_eq!(stopped.state, StudioPlaytestState::Exited);
    }
}
