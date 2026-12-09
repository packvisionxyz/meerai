use std::convert::Infallible;
use std::fs;
use std::path::Path;
use std::process::Command as StdCommand;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use meerai_autonomy::{
    AutonomyConfig, AutonomyControl, AutonomyError, AutonomyPhase, AutonomySupervisor, BootOutcome,
    RealStepRunner, StepOutput, StepRunner, UpgradeManifest, VerifyJobState, VerifyStep,
    built_binary_path,
};
use tempfile::TempDir;
use tokio::net::TcpListener;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = StdCommand::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_feature_worktree() -> (TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-b", "main"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    fs::create_dir_all(dir.path().join("meerai-hub/src")).unwrap();
    fs::write(dir.path().join("meerai-hub/src/lib.rs"), "// v1\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "initial"]);

    git(dir.path(), &["checkout", "-b", "auto/improve"]);
    fs::write(dir.path().join("meerai-hub/src/lib.rs"), "// v2\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "improve"]);
    let sha = git(dir.path(), &["rev-parse", "HEAD"]);
    (dir, sha)
}

#[derive(Default)]
struct MockHubState {
    active_runs: usize,
    paused: usize,
    resumed: usize,
    prompts: Vec<String>,
    tasks: Vec<serde_json::Value>,
    today_cost: f64,
    unhealthy_bin_path: Option<std::path::PathBuf>,
    agents: Vec<serde_json::Value>,
    extra_runs: Vec<serde_json::Value>,
}

async fn start_mock_hub(state: Arc<Mutex<MockHubState>>) -> u16 {
    let listener = match TcpListener::bind("127.0.0.1:0").await {
        Ok(listener) => listener,
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
            eprintln!("skipping: the sandbox denies loopback bind ({err})");
            return 0;
        }
        Err(err) => panic!("bind loopback listener: {err}"),
    };
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let state = Arc::clone(&state);
            tokio::spawn(async move {
                let io = TokioIo::new(stream);
                let svc = service_fn(move |req: Request<Incoming>| {
                    let state = Arc::clone(&state);
                    async move {
                        let method = req.method().clone();
                        let path = req.uri().path().to_string();
                        let bytes = req.into_body().collect().await.unwrap().to_bytes();

                        let mut guard = state.lock().unwrap();
                        let mut status_code = StatusCode::OK;
                        let resp_body = match (method, path.as_str()) {
                            (Method::GET, "/api/hub/health") => {
                                let is_crash_bin = guard
                                    .unhealthy_bin_path
                                    .as_ref()
                                    .and_then(|p| fs::read_to_string(p).ok())
                                    .is_some_and(|raw| raw.contains("simulated boot panic!"));
                                if is_crash_bin {
                                    status_code = StatusCode::SERVICE_UNAVAILABLE;
                                    r#"{"status":"starting"}"#.to_string()
                                } else {
                                    r#"{"status":"ok","workspaces":1,"agents":1,"active_sessions":0}"#
                                        .to_string()
                                }
                            }
                            (Method::GET, "/api/hub/runs") => {
                                let now_ms = meerai_autonomy::now_millis();
                                let mut runs = Vec::new();
                                for idx in 0..guard.active_runs {
                                    runs.push(serde_json::json!({
                                        "id": format!("active-{idx}"),
                                        "agent_id": "orch-1",
                                        "state": "running",
                                        "started_at_ms": now_ms,
                                        "est_cost_usd": 0.0
                                    }));
                                }
                                if guard.today_cost > 0.0 {
                                    runs.push(serde_json::json!({
                                        "id": "cost-1",
                                        "agent_id": "orch-1",
                                        "state": "done",
                                        "started_at_ms": now_ms,
                                        "est_cost_usd": guard.today_cost
                                    }));
                                }
                                runs.extend(guard.extra_runs.iter().cloned());
                                serde_json::to_string(&runs).unwrap()
                            }
                            (Method::GET, "/api/hub/agents") => {
                                serde_json::to_string(&guard.agents).unwrap()
                            }
                            (Method::POST, p) if p.ends_with("/pause") => {
                                guard.paused += 1;
                                r#"{"state":"paused"}"#.to_string()
                            }
                            (Method::POST, p) if p.ends_with("/resume") => {
                                guard.resumed += 1;
                                r#"{"state":"active"}"#.to_string()
                            }
                            (Method::POST, p) if p.ends_with("/run") => {
                                let val: serde_json::Value =
                                    serde_json::from_slice(&bytes).unwrap();
                                if let Some(prompt) = val.get("prompt").and_then(|v| v.as_str()) {
                                    guard.prompts.push(prompt.to_string());
                                }
                                r#"{"session_id":"ses-1"}"#.to_string()
                            }
                            (Method::POST, "/api/hub/tasks") => {
                                let val: serde_json::Value =
                                    serde_json::from_slice(&bytes).unwrap();
                                guard.tasks.push(val);
                                r#"{"id":"task-1"}"#.to_string()
                            }
                            _ => r#"{}"#.to_string(),
                        };
                        Ok::<_, Infallible>(
                            Response::builder()
                                .status(status_code)
                                .body(Full::new(Bytes::from(resp_body)))
                                .unwrap(),
                        )
                    }
                });
                let _ = http1::Builder::new().serve_connection(io, svc).await;
            });
        }
    });
    port
}

fn write_fake_web_script(path: &Path, healthy_port: Option<u16>) {
    let body = match healthy_port {
        Some(port) => format!(
            "#!/usr/bin/env python3\n\
             import http.server, signal, sys\n\
             class Handler(http.server.BaseHTTPRequestHandler):\n\
                 def do_GET(self):\n\
                     self.send_response(200)\n\
                     self.end_headers()\n\
                     self.wfile.write(b'{{\"status\":\"ok\",\"workspaces\":1,\"agents\":1,\"active_sessions\":0}}')\n\
                 def log_message(self, *args): pass\n\
             srv = http.server.HTTPServer(('127.0.0.1', {port}), Handler)\n\
             signal.signal(signal.SIGINT, lambda *_: sys.exit(0))\n\
             srv.serve_forever()\n"
        ),
        None => "#!/bin/sh\necho 'simulated boot panic!' >&2\nexit 1\n".to_string(),
    };
    fs::write(path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

struct FakeBuildRunner {
    succeed: bool,
    write_script_healthy_port: Option<u16>,
    delay_ms: u64,
}

#[async_trait]
impl StepRunner for FakeBuildRunner {
    async fn run_step(
        &self,
        worktree: &Path,
        _step: &VerifyStep,
    ) -> meerai_autonomy::Result<StepOutput> {
        if self.delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(self.delay_ms)).await;
        }
        if !self.succeed {
            return Ok(StepOutput {
                success: false,
                exit_code: Some(1),
                combined_output: "test failed".to_string(),
            });
        }
        let target_bin = built_binary_path(worktree);
        fs::create_dir_all(target_bin.parent().unwrap()).unwrap();
        write_fake_web_script(&target_bin, self.write_script_healthy_port);
        Ok(StepOutput {
            success: true,
            exit_code: Some(0),
            combined_output: "ok".to_string(),
        })
    }
}

#[tokio::test]
async fn async_verify_stages_on_success_and_rejects_overlap_and_preserves_current_on_failure() {
    let (worktree, sha) = init_feature_worktree();
    let home = tempfile::tempdir().unwrap();
    let mut cfg = AutonomyConfig::try_new(
        worktree.path().to_path_buf(),
        home.path().to_path_buf(),
        Some("orch-1".to_string()),
    )
    .unwrap();
    cfg.mcp_bind = "127.0.0.1:0".parse().unwrap();

    let runner = Arc::new(FakeBuildRunner {
        succeed: true,
        write_script_healthy_port: None,
        delay_ms: 80,
    });
    let sup = AutonomySupervisor::with_runner(
        cfg.clone(),
        runner,
        vec![VerifyStep::new("mock", "true", &[])],
    )
    .unwrap();
    let handle = sup.handle();

    let started = handle
        .start_verify_and_stage(Some("test".into()))
        .await
        .unwrap();
    assert!(started.accepted);

    let overlap = handle.start_verify_and_stage(None).await.unwrap_err();
    assert!(matches!(overlap, AutonomyError::VerificationInProgress));

    for _ in 0..30 {
        let status = handle.upgrade_status().await;
        if matches!(status.verify_job, VerifyJobState::Succeeded { .. }) {
            assert_eq!(status.staged.unwrap().target_sha, sha);
            assert!(cfg.paths().next_bin().is_file());
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let failing_sup = AutonomySupervisor::with_runner(
        cfg.clone(),
        Arc::new(FakeBuildRunner {
            succeed: false,
            write_script_healthy_port: None,
            delay_ms: 0,
        }),
        vec![VerifyStep::new("mock-fail", "false", &[])],
    )
    .unwrap();
    let fhandle = failing_sup.handle();
    let _ = fhandle.start_verify_and_stage(None).await.unwrap();
    for _ in 0..30 {
        let status = fhandle.upgrade_status().await;
        if let VerifyJobState::Failed { failed_step, .. } = status.verify_job {
            assert_eq!(failed_step, "mock-fail");
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn staged_restart_happy_path_drains_swaps_and_wakes_orchestrator() {
    let (worktree, sha) = init_feature_worktree();
    let home = tempfile::tempdir().unwrap();
    let hub_state = Arc::new(Mutex::new(MockHubState {
        active_runs: 1,
        ..Default::default()
    }));
    let hub_port = start_mock_hub(Arc::clone(&hub_state)).await;
    if hub_port == 0 {
        return;
    }

    let initial_bin = home.path().join("seed-meerai");
    write_fake_web_script(&initial_bin, None);

    let mut cfg = AutonomyConfig::try_new(
        worktree.path().to_path_buf(),
        home.path().to_path_buf(),
        Some("orch-1".to_string()),
    )
    .unwrap();
    cfg.web_port = hub_port;
    cfg.mcp_bind = "127.0.0.1:0".parse().unwrap();
    cfg.initial_binary = Some(initial_bin);
    cfg.health_timeout = Duration::from_secs(3);
    cfg.drain_timeout = Duration::from_secs(3);
    cfg.poll_interval = Duration::from_millis(30);

    let sup =
        AutonomySupervisor::with_runner(cfg.clone(), Arc::new(RealStepRunner), vec![]).unwrap();
    let paths = cfg.paths();
    let good_v2 = home.path().join("good-v2");
    write_fake_web_script(&good_v2, None);
    let _ = meerai_autonomy::stage_next(&paths, &good_v2).unwrap();
    let _ = meerai_autonomy::ensure_current_binary(&paths, cfg.initial_binary.as_deref()).unwrap();

    // Seed manifest as if verify succeeded and a background task clears active_runs during drain.
    {
        let mut manifest = UpgradeManifest::for_orchestrator("orch-1");
        manifest.active_sha = Some("old-sha".to_string());
        manifest.staged = Some(meerai_autonomy::StagedRelease {
            target_sha: sha.clone(),
            binary_sha256: meerai_autonomy::sha256_file(&paths.next_bin()).unwrap(),
            staged_at_ms: 1,
            note: None,
        });
        manifest.save_atomic(&paths.manifest_path()).unwrap();
    }

    let sup2 =
        AutonomySupervisor::with_runner(cfg.clone(), Arc::new(RealStepRunner), vec![]).unwrap();
    let handle = sup2.handle();
    let scheduled = handle
        .request_restart(Some("verified fix".into()))
        .await
        .unwrap();
    assert!(scheduled.scheduled);

    let hub_clear = Arc::clone(&hub_state);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(80)).await;
        hub_clear.lock().unwrap().active_runs = 0;
    });

    // Replace the fake v2 binary with a long-running sleeping script that exits cleanly on SIGINT
    // while mock hub serves /api/hub/health.
    let sleeper = home.path().join("sleeper-v2");
    fs::write(&sleeper, "#!/bin/sh\ntrap 'exit 0' INT TERM\nsleep 30\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&sleeper, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let _ = meerai_autonomy::stage_next(&paths, &sleeper).unwrap();

    let mut child = None;
    sup2.perform_staged_restart(&mut child).await.unwrap();
    assert!(child.is_some());
    if let Some(mut c) = child {
        let _ = c.stop_gracefully(Duration::from_secs(2)).await;
    }

    let st = handle.upgrade_status().await;
    assert_eq!(st.phase, AutonomyPhase::Running);
    assert_eq!(st.active_sha.as_deref(), Some(sha.as_str()));
    assert_eq!(st.previous_sha.as_deref(), Some("old-sha"));
    assert_eq!(st.consecutive_rollbacks, 0);
    assert!(matches!(st.last_boot, BootOutcome::Healthy { .. }));

    let hub_log = hub_state.lock().unwrap();
    assert_eq!(hub_log.paused, 1);
    assert_eq!(hub_log.resumed, 1);
    assert!(hub_log.prompts.iter().any(|p| p.contains(&sha)));
    drop(sup);
}

#[cfg(unix)]
#[tokio::test]
async fn failed_boot_rolls_back_and_trips_circuit_breaker_at_threshold() {
    let (worktree, sha) = init_feature_worktree();
    let home = tempfile::tempdir().unwrap();
    let hub_state = Arc::new(Mutex::new(MockHubState::default()));
    let hub_port = start_mock_hub(Arc::clone(&hub_state)).await;
    if hub_port == 0 {
        return;
    }

    let mut cfg = AutonomyConfig::try_new(
        worktree.path().to_path_buf(),
        home.path().to_path_buf(),
        Some("orch-1".to_string()),
    )
    .unwrap();
    cfg.web_port = hub_port;
    cfg.mcp_bind = "127.0.0.1:0".parse().unwrap();
    cfg.max_consecutive_rollbacks = 2;
    cfg.health_timeout = Duration::from_secs(2);
    cfg.poll_interval = Duration::from_millis(25);

    let paths = cfg.paths();
    hub_state.lock().unwrap().unhealthy_bin_path = Some(paths.current_bin());
    let good_v1 = home.path().join("good-v1");
    fs::write(&good_v1, "#!/bin/sh\ntrap 'exit 0' INT TERM\nsleep 30\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&good_v1, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let _ = meerai_autonomy::ensure_current_binary(&paths, Some(&good_v1)).unwrap();

    let crash_v2 = home.path().join("crash-v2");
    write_fake_web_script(&crash_v2, None);

    for round in 1..=2u32 {
        let _ = meerai_autonomy::stage_next(&paths, &crash_v2).unwrap();
        let mut manifest =
            UpgradeManifest::load_or_default(&paths.manifest_path(), Some("orch-1")).unwrap();
        manifest.active_sha = Some("good-sha".to_string());
        manifest.staged = Some(meerai_autonomy::StagedRelease {
            target_sha: format!("{sha}-r{round}"),
            binary_sha256: meerai_autonomy::sha256_file(&paths.next_bin()).unwrap(),
            staged_at_ms: round as u64,
            note: None,
        });
        manifest.save_atomic(&paths.manifest_path()).unwrap();

        let sup =
            AutonomySupervisor::with_runner(cfg.clone(), Arc::new(RealStepRunner), vec![]).unwrap();
        let mut child = None;
        sup.perform_staged_restart(&mut child).await.unwrap();
        if let Some(mut c) = child {
            let _ = c.stop_gracefully(Duration::from_secs(2)).await;
        }
        let st = sup.handle().upgrade_status().await;
        assert_eq!(st.consecutive_rollbacks, round);
        assert!(matches!(st.last_boot, BootOutcome::RolledBack { .. }));
        if round == 1 {
            assert_eq!(st.phase, AutonomyPhase::Running);
        } else {
            assert_eq!(st.phase, AutonomyPhase::Halted);
            assert!(st.circuit_breaker_reason.is_some());
            assert!(paths.circuit_breaker_report_path().is_file());
            let err = sup.handle().start_verify_and_stage(None).await.unwrap_err();
            assert!(matches!(err, AutonomyError::CircuitBreakerTripped { .. }));
        }
    }

    let hub_log = hub_state.lock().unwrap();
    assert!(
        hub_log
            .prompts
            .iter()
            .any(|p| p.contains("simulated boot panic!"))
    );
    assert_eq!(hub_log.tasks.len(), 1);
    assert_eq!(hub_log.tasks[0]["status"], "blocked");
}

#[tokio::test]
async fn resolve_orchestrator_id_auto_discovers_active_orchestrator_and_persists_manifest() {
    let (worktree, _sha) = init_feature_worktree();
    let home = tempfile::tempdir().unwrap();
    let hub_state = Arc::new(Mutex::new(MockHubState {
        agents: vec![
            serde_json::json!({
                "id": "worker-1",
                "name": "worker",
                "workspace": worktree.path().to_string_lossy(),
                "role": "worker",
                "state": "active"
            }),
            serde_json::json!({
                "id": "orch-auto-99",
                "name": "orchestrator",
                "workspace": worktree.path().to_string_lossy(),
                "role": "orchestrator",
                "state": "active"
            }),
        ],
        ..Default::default()
    }));
    let hub_port = start_mock_hub(Arc::clone(&hub_state)).await;
    if hub_port == 0 {
        return;
    }

    let mut cfg = AutonomyConfig::try_new(
        worktree.path().to_path_buf(),
        home.path().to_path_buf(),
        None,
    )
    .unwrap();
    cfg.web_port = hub_port;
    cfg.mcp_bind = "127.0.0.1:0".parse().unwrap();

    let sup =
        AutonomySupervisor::with_runner(cfg.clone(), Arc::new(RealStepRunner), vec![]).unwrap();
    let resolved = sup.resolve_orchestrator_id().await.unwrap();
    assert_eq!(resolved.as_deref(), Some("orch-auto-99"));

    let persisted = UpgradeManifest::load_or_default(&cfg.paths().manifest_path(), None).unwrap();
    assert_eq!(persisted.orchestrator_id, "orch-auto-99");

    let stale = UpgradeManifest::for_orchestrator("orch-stale-other-worktree");
    stale.save_atomic(&cfg.paths().manifest_path()).unwrap();
    let sup_stale =
        AutonomySupervisor::with_runner(cfg.clone(), Arc::new(RealStepRunner), vec![]).unwrap();
    let replaced = sup_stale.resolve_orchestrator_id().await.unwrap();
    assert_eq!(replaced.as_deref(), Some("orch-auto-99"));
    let refreshed = UpgradeManifest::load_or_default(&cfg.paths().manifest_path(), None).unwrap();
    assert_eq!(refreshed.orchestrator_id, "orch-auto-99");

    hub_state
        .lock()
        .unwrap()
        .agents
        .retain(|a| a["role"] != "orchestrator");
    let sup_none =
        AutonomySupervisor::with_runner(cfg.clone(), Arc::new(RealStepRunner), vec![]).unwrap();
    let cleared = sup_none.resolve_orchestrator_id().await.unwrap();
    assert_eq!(cleared, None);
    let cleared_manifest =
        UpgradeManifest::load_or_default(&cfg.paths().manifest_path(), None).unwrap();
    assert_eq!(cleared_manifest.orchestrator_id, "");
}

#[tokio::test]
async fn latest_broken_orchestrator_run_detects_broken_and_ignores_clean_or_worker_runs() {
    let (worktree, _sha) = init_feature_worktree();
    let home = tempfile::tempdir().unwrap();
    let hub_state = Arc::new(Mutex::new(MockHubState {
        extra_runs: vec![
            serde_json::json!({
                "id": "orch-old-done",
                "agent_id": "orch-1",
                "state": "done",
                "started_at_ms": 100
            }),
            serde_json::json!({
                "id": "orch-latest-broken",
                "agent_id": "orch-1",
                "state": "interrupted",
                "started_at_ms": 200
            }),
            serde_json::json!({
                "id": "worker-newer-done",
                "agent_id": "worker-1",
                "state": "done",
                "started_at_ms": 300
            }),
        ],
        ..Default::default()
    }));
    let hub_port = start_mock_hub(Arc::clone(&hub_state)).await;
    if hub_port == 0 {
        return;
    }

    let mut cfg = AutonomyConfig::try_new(
        worktree.path().to_path_buf(),
        home.path().to_path_buf(),
        Some("orch-1".to_string()),
    )
    .unwrap();
    cfg.web_port = hub_port;
    cfg.mcp_bind = "127.0.0.1:0".parse().unwrap();

    let sup = AutonomySupervisor::with_runner(cfg, Arc::new(RealStepRunner), vec![]).unwrap();
    let broken = sup
        .latest_broken_orchestrator_run("orch-1")
        .await
        .unwrap()
        .expect("broken orchestrator run should be detected");
    assert_eq!(broken.id, "orch-latest-broken");

    hub_state.lock().unwrap().extra_runs = vec![
        serde_json::json!({
            "id": "orch-old-broken",
            "agent_id": "orch-1",
            "state": "failed",
            "started_at_ms": 100
        }),
        serde_json::json!({
            "id": "orch-latest-done",
            "agent_id": "orch-1",
            "state": "done",
            "started_at_ms": 200
        }),
        serde_json::json!({
            "id": "worker-broken",
            "agent_id": "worker-1",
            "state": "interrupted",
            "started_at_ms": 300
        }),
    ];
    assert!(
        sup.latest_broken_orchestrator_run("orch-1")
            .await
            .unwrap()
            .is_none()
    );
}

#[cfg(unix)]
#[tokio::test]
async fn runs_on_main_branch_and_pins_startup_head_against_protected_commits() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-b", "main"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    fs::create_dir_all(dir.path().join("meerai-hub/src")).unwrap();
    fs::create_dir_all(dir.path().join("meerai-autonomy/src")).unwrap();
    fs::write(dir.path().join("meerai-hub/src/lib.rs"), "// v1\n").unwrap();
    fs::write(
        dir.path().join("meerai-autonomy/src/lib.rs"),
        "// protected\n",
    )
    .unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "initial"]);

    let home = tempfile::tempdir().unwrap();
    let hub_state = Arc::new(Mutex::new(MockHubState {
        agents: vec![serde_json::json!({
            "id": "orch-1",
            "name": "orchestrator",
            "workspace": dir.path().to_string_lossy(),
            "role": "orchestrator",
            "state": "active"
        })],
        ..Default::default()
    }));
    let hub_port = start_mock_hub(Arc::clone(&hub_state)).await;
    if hub_port == 0 {
        return;
    }

    let initial_bin = home.path().join("seed-meerai");
    write_fake_web_script(&initial_bin, Some(hub_port));

    let mut cfg = AutonomyConfig::try_new(
        dir.path().to_path_buf(),
        home.path().to_path_buf(),
        Some("orch-1".to_string()),
    )
    .unwrap();
    cfg.web_port = hub_port;
    cfg.mcp_bind = "127.0.0.1:0".parse().unwrap();
    cfg.initial_binary = Some(initial_bin);
    cfg.health_timeout = Duration::from_secs(3);
    cfg.poll_interval = Duration::from_millis(20);

    let sup = Arc::new(
        AutonomySupervisor::with_runner(
            cfg.clone(),
            Arc::new(FakeBuildRunner {
                succeed: true,
                write_script_healthy_port: Some(hub_port),
                delay_ms: 0,
            }),
            vec![VerifyStep::new("mock", "true", &[])],
        )
        .unwrap(),
    );
    let handle = sup.handle();
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let sup_task = tokio::spawn({
        let sup = Arc::clone(&sup);
        async move {
            sup.run_until_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await
        }
    });

    for _ in 0..100 {
        if handle.upgrade_status().await.phase == AutonomyPhase::Running {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(handle.upgrade_status().await.phase, AutonomyPhase::Running);
    {
        let hub_log = hub_state.lock().unwrap();
        assert!(
            hub_log.prompts.is_empty(),
            "initial boot should stay idle by default instead of injecting a prompt: {:?}",
            hub_log.prompts
        );
    }

    fs::write(dir.path().join("meerai-hub/src/lib.rs"), "// checkpoint\n").unwrap();
    git(dir.path(), &["add", "meerai-hub/src/lib.rs"]);
    git(dir.path(), &["commit", "-m", "checkpoint on main"]);
    let checkpoint_sha = git(dir.path(), &["rev-parse", "HEAD"]);

    let accepted = handle
        .start_verify_and_stage(Some("checkpoint".into()))
        .await
        .unwrap();
    assert!(accepted.accepted);
    for _ in 0..100 {
        let status = handle.upgrade_status().await;
        if let VerifyJobState::Succeeded { target_sha, .. } = status.verify_job {
            assert_eq!(target_sha, checkpoint_sha);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(matches!(
        handle.upgrade_status().await.verify_job,
        VerifyJobState::Succeeded { .. }
    ));

    fs::write(
        dir.path().join("meerai-autonomy/src/lib.rs"),
        "// tampered\n",
    )
    .unwrap();
    git(dir.path(), &["add", "meerai-autonomy/src/lib.rs"]);
    git(dir.path(), &["commit", "-m", "tamper on main"]);

    let err = handle.start_verify_and_stage(None).await.unwrap_err();
    assert!(matches!(
        err,
        AutonomyError::ProtectedPathModified { ref paths }
        if paths.iter().any(|p| p == "meerai-autonomy/src/lib.rs")
    ));

    let _ = shutdown_tx.send(());
    sup_task.await.unwrap().unwrap();
}
