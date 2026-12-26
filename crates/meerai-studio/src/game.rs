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
    evaluate_spine_pose, generate_tier2_adapter_manifest, parse_narrative_graph,
    parse_spine_skeleton,
};
use meerai_studio_core::kernel::sha256_hex;
use meerai_studio_physics::{
    ColliderShape, PhysicsStepResult, auto_fit_collider, parse_physics_world,
    simulate_physics_ticks,
};
use meerai_studio_render::{
    Scene3dSpec, extract_glb_geometry, extract_obj_geometry, render_6_angle_turntable_pngs,
    render_mesh_6_angle_turntable_pngs,
};

use crate::engine::StudioEngine;
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

const MAX_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;
pub const PLAYTEST_NON_SANDBOXED_DISCLOSURE: &str = "External preview/playtest runs as a supervised host process or local PTY inheriting user OS policy. It is NOT a sandbox.";

impl StudioEngine {
    pub fn validate_shader_asset(
        &self,
        project_id: &str,
        asset_id: &str,
        stage_override: Option<&str>,
    ) -> Result<serde_json::Value, StudioError> {
        let doc = self.read_asset_document(project_id, asset_id)?;
        let lower = doc.rel_path.to_ascii_lowercase();
        let explicit_stage = stage_override.and_then(meerai_studio_render::ShaderStageKind::parse);
        let inferred_stage = if lower.ends_with(".vert") {
            Some(meerai_studio_render::ShaderStageKind::Vertex)
        } else if lower.ends_with(".comp") {
            Some(meerai_studio_render::ShaderStageKind::Compute)
        } else if lower.ends_with(".frag") {
            Some(meerai_studio_render::ShaderStageKind::Fragment)
        } else {
            None
        };
        let stage = explicit_stage.or(inferred_stage);
        let mut value = if lower.ends_with(".wgsl") {
            serde_json::to_value(meerai_studio_render::validate_shader(
                meerai_studio_render::ShaderLanguage::Wgsl,
                stage,
                &doc.content,
            ))
            .map_err(|e| StudioError::Internal(e.to_string()))?
        } else if lower.ends_with(".glsl")
            || lower.ends_with(".vert")
            || lower.ends_with(".frag")
            || lower.ends_with(".comp")
        {
            serde_json::to_value(meerai_studio_render::validate_shader(
                meerai_studio_render::ShaderLanguage::Glsl,
                stage,
                &doc.content,
            ))
            .map_err(|e| StudioError::Internal(e.to_string()))?
        } else if lower.ends_with(".vfx.json") {
            serde_json::to_value(meerai_studio_core::game::validate_vfx_and_shader(
                &doc.content,
                "vfx",
            ))
            .map_err(|e| StudioError::Internal(e.to_string()))?
        } else if lower.ends_with(".tsl.ts") {
            serde_json::json!({
                "valid": true,
                "kind": "tsl",
                "diagnostics": [],
                "note": "TSL shaders are type-checked by TypeScript (npm run build)."
            })
        } else {
            return Err(StudioError::InvalidInput(format!(
                "unsupported shader or VFX asset '{}'",
                doc.rel_path
            )));
        };
        if let Some(obj) = value.as_object_mut() {
            obj.insert("relPath".to_string(), serde_json::json!(doc.rel_path));
        }
        Ok(value)
    }

    pub fn capture_turntable_snapshots(
        &self,
        project_id: &str,
        asset_id: Option<&str>,
        scene_spec: &Scene3dSpec,
        width: u32,
        height: u32,
    ) -> Result<Vec<StudioSnapshotRecord>, StudioError> {
        let project = self.get_project(project_id)?;
        let w = width.clamp(16, 1024);
        let h = height.clamp(16, 1024);
        let mesh_frames = asset_id
            .and_then(|aid| {
                let asset = self.get_asset(project_id, aid).ok()?;
                let safe = self.resolve_safe_asset_file(project_id, aid).ok()?;
                let lower = asset.rel_path.to_ascii_lowercase();
                if lower.ends_with(".glb") {
                    let bytes = fs::read(&safe.path).ok()?;
                    extract_glb_geometry(&bytes).ok()
                } else if lower.ends_with(".obj") {
                    let raw = fs::read_to_string(&safe.path).ok()?;
                    extract_obj_geometry(&raw).ok()
                } else {
                    None
                }
            })
            .and_then(|geom| {
                render_mesh_6_angle_turntable_pngs(
                    &geom,
                    scene_spec.background,
                    &scene_spec.colorway,
                    w,
                    h,
                )
                .ok()
            });
        let frames = match mesh_frames {
            Some(f) => f,
            None => render_6_angle_turntable_pngs(scene_spec, w, h)
                .map_err(|e| StudioError::InvalidInput(e.to_string()))?,
        };
        let snap_dir =
            Path::new(&project.root_path).join(meerai_studio_core::kernel::STUDIO_RENDERS_DIR);
        fs::create_dir_all(&snap_dir)?;
        let mut records = Vec::with_capacity(frames.len());
        for (yaw_deg, png) in frames {
            let sha = sha256_hex(&png);
            let rel = format!(
                "{}/{}_yaw{}.png",
                meerai_studio_core::kernel::STUDIO_RENDERS_DIR,
                &sha[..12],
                yaw_deg.round() as i32
            );
            let full = Path::new(&project.root_path).join(&rel);
            write_file_atomic(&full, &png)?;
            let id = format!("ssnap_y{}_{}", yaw_deg.round() as i32, &sha[..12]);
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
        let _ = self.reindex_project(project_id);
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
        let rel = format!(
            "{}/{}.png",
            meerai_studio_core::kernel::STUDIO_RENDERS_DIR,
            &sha[..16]
        );
        let full = Path::new(&project.root_path).join(&rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        write_file_atomic(&full, png_bytes)?;
        let id = format!("ssnap_{}", &sha[..16]);
        let rec = self.store().studio().create_snapshot(NewStudioSnapshot {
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
        })?;
        let _ = self.reindex_project(project_id);
        Ok(rec)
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
        let assets = self
            .store()
            .studio()
            .list_assets(project_id, None)
            .unwrap_or_default()
            .into_iter()
            .map(|a| meerai_studio_core::game::StudioAssetManifestEntry {
                rel_path: a.rel_path,
                kind: a.kind.as_str().to_string(),
                sha256: a.content_sha256,
            })
            .collect::<Vec<_>>();
        let mut files =
            meerai_studio_core::game::generate_threejs_modules_from_assets(&project.name, &assets);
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
        let project = self.get_project(project_id)?;
        if !operator_confirmed {
            return Err(StudioError::ApprovalRequired(
                PLAYTEST_NON_SANDBOXED_DISCLOSURE.to_string(),
            ));
        }
        let command = command_display.trim();
        if command.is_empty() {
            return Err(StudioError::InvalidInput(
                "playtest command_display must not be empty".to_string(),
            ));
        }
        let now = now_millis() as i64;
        let id = format!(
            "splay_{}",
            &sha256_hex(format!("{project_id}:{now}:{command}").as_bytes())[..16]
        );
        let run = self
            .store()
            .studio()
            .create_playtest_run(NewStudioPlaytestRun {
                id: id.clone(),
                project_id: project_id.to_string(),
                command_display: command.to_string(),
                state: StudioPlaytestState::Running,
            })?;

        let mut cmd = if cfg!(windows) {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", command]);
            c
        } else {
            let mut c = std::process::Command::new("sh");
            c.args(["-c", command]);
            c
        };
        cmd.current_dir(&project.root_path)
            .envs(self.project_shell_env(project_id))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|err| StudioError::Internal(format!("failed to spawn playtest: {err}")))?;
        let logs = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));

        let spawn_reader = |stream: Box<dyn std::io::Read + Send>,
                            buf: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
                            prefix: &'static str| {
            std::thread::spawn(move || {
                use std::io::BufRead;
                let reader = std::io::BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut guard) = buf.lock() {
                        if guard.len() >= 500 {
                            let drop_n = guard.len() - 499;
                            guard.drain(0..drop_n);
                        }
                        if prefix.is_empty() {
                            guard.push(line);
                        } else {
                            guard.push(format!("{prefix}{line}"));
                        }
                    }
                }
            });
        };
        if let Some(stdout) = child.stdout.take() {
            spawn_reader(Box::new(stdout), std::sync::Arc::clone(&logs), "");
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_reader(Box::new(stderr), std::sync::Arc::clone(&logs), "[stderr] ");
        }

        if let Ok(mut procs) = self.playtest_procs().lock() {
            procs.insert(
                id,
                crate::engine::ActivePlaytestProcess {
                    project_id: project_id.to_string(),
                    child: std::sync::Arc::new(std::sync::Mutex::new(Some(child))),
                    logs,
                },
            );
        }
        Ok(run)
    }

    pub fn get_playtest_logs(
        &self,
        project_id: &str,
        run_id: &str,
    ) -> Result<Vec<String>, StudioError> {
        let _ = self.get_project(project_id)?;
        let procs = self
            .playtest_procs()
            .lock()
            .map_err(|_| StudioError::Internal("playtest process table poisoned".to_string()))?;
        let Some(proc) = procs.get(run_id) else {
            return Ok(Vec::new());
        };
        if proc.project_id != project_id {
            return Err(StudioError::Forbidden(
                "playtest run does not belong to project".to_string(),
            ));
        }
        let lines = proc.logs.lock().map(|g| g.clone()).unwrap_or_default();
        Ok(lines)
    }

    pub fn stop_playtest_run(
        &self,
        project_id: &str,
        run_id: &str,
    ) -> Result<StudioPlaytestRun, StudioError> {
        let _ = self.get_project(project_id)?;
        let mut exit_code = Some(0);
        if let Ok(procs) = self.playtest_procs().lock()
            && let Some(proc) = procs.get(run_id)
            && proc.project_id == project_id
            && let Ok(mut guard) = proc.child.lock()
            && let Some(mut child) = guard.take()
        {
            match child.try_wait() {
                Ok(Some(status)) => exit_code = status.code(),
                _ => {
                    let _ = child.kill();
                    exit_code = child.wait().ok().and_then(|s| s.code()).or(Some(-1));
                }
            }
        }
        self.store()
            .studio()
            .finish_playtest_run(
                run_id,
                StudioPlaytestState::Exited,
                exit_code.map(i64::from),
            )?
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
            engine.start_playtest_run(&project.id, "echo hello-playtest", false),
            Err(StudioError::ApprovalRequired(_))
        ));
        let run = engine
            .start_playtest_run(&project.id, "echo hello-playtest", true)
            .unwrap();
        let mut saw_output = false;
        for _ in 0..40 {
            let lines = engine.get_playtest_logs(&project.id, &run.id).unwrap();
            if lines.iter().any(|l| l.contains("hello-playtest")) {
                saw_output = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(saw_output, "expected playtest stdout to be captured");
        let stopped = engine.stop_playtest_run(&project.id, &run.id).unwrap();
        assert_eq!(stopped.state, StudioPlaytestState::Exited);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let bin_dir = crate::binaries::studio_project_bin_dir(&proj_dir);
            fs::create_dir_all(&bin_dir).unwrap();
            let probe = bin_dir.join("meerai-test-bin");
            fs::write(&probe, "#!/bin/sh\necho from-project-bin\n").unwrap();
            let mut perms = fs::metadata(&probe).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&probe, perms).unwrap();

            let bin_run = engine
                .start_playtest_run(&project.id, "meerai-test-bin", true)
                .unwrap();
            let mut saw_bin_output = false;
            for _ in 0..40 {
                let lines = engine.get_playtest_logs(&project.id, &bin_run.id).unwrap();
                if lines.iter().any(|l| l.contains("from-project-bin")) {
                    saw_bin_output = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            assert!(saw_bin_output, "expected bare .meerai/bin command to run");
            let _ = engine.stop_playtest_run(&project.id, &bin_run.id);
        }
    }
}
