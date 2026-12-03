use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use tokio::sync::Notify;

use crate::config::{AutonomyConfig, AutonomyPaths};
use crate::error::{AutonomyError, Result};
use crate::git_guard::{resolve_session_base_ref, validate_worktree};
use crate::hub_client::{HubClient, daily_spend_usd};
use crate::mcp_server::{
    AutonomyControl, RequestRestartResponse, StartVerifyResponse, UpgradeStatusResponse,
    start_mcp_server,
};
use crate::process::ManagedWebChild;
use crate::staging::{
    ensure_current_binary, read_log_tail, rollback_to_prev, stage_next, swap_for_upgrade,
    write_circuit_breaker_report,
};
use crate::state::{
    AutonomyPhase, BootOutcome, DailySpend, StagedRelease, UpgradeManifest, VerifyJobState,
    now_millis, utc_date_from_millis, utc_day_start_millis,
};
use crate::verify::{
    RealStepRunner, StepRunner, VerifyStep, default_verify_steps, run_verification_pipeline,
};

const BOOT_LOG_TAIL_LINES: usize = 80;
const BOOT_LOG_TAIL_BYTES: usize = 8 * 1024;

struct SupervisorState {
    phase: AutonomyPhase,
    manifest: UpgradeManifest,
    verify_job: VerifyJobState,
    job_seq: u64,
    pending_restart_reason: Option<String>,
    effective_base_ref: Option<String>,
}

pub struct SupervisorHandle {
    config: AutonomyConfig,
    paths: AutonomyPaths,
    verify_steps: Vec<VerifyStep>,
    step_runner: Arc<dyn StepRunner>,
    state: Arc<Mutex<SupervisorState>>,
    restart_notify: Arc<Notify>,
}

impl SupervisorHandle {
    pub fn new(
        config: AutonomyConfig,
        step_runner: Arc<dyn StepRunner>,
        verify_steps: Vec<VerifyStep>,
    ) -> Result<Arc<Self>> {
        config.validate()?;
        let paths = config.paths();
        let manifest = UpgradeManifest::load_or_default(
            &paths.manifest_path(),
            config.orchestrator_id.as_deref(),
        )?;
        let phase = if manifest.circuit_breaker_reason.is_some() {
            AutonomyPhase::Halted
        } else {
            AutonomyPhase::Booting
        };
        let effective_base_ref = config.base_ref.clone();
        Ok(Arc::new(Self {
            config,
            paths,
            verify_steps,
            step_runner,
            state: Arc::new(Mutex::new(SupervisorState {
                phase,
                manifest,
                verify_job: VerifyJobState::Idle,
                job_seq: 0,
                pending_restart_reason: None,
                effective_base_ref,
            })),
            restart_notify: Arc::new(Notify::new()),
        }))
    }

    fn lock_state(&self) -> Result<std::sync::MutexGuard<'_, SupervisorState>> {
        self.state
            .lock()
            .map_err(|_| AutonomyError::Process("supervisor state lock poisoned".to_string()))
    }
}

#[async_trait]
impl AutonomyControl for SupervisorHandle {
    async fn start_verify_and_stage(&self, note: Option<String>) -> Result<StartVerifyResponse> {
        let (job_id, effective_base_ref) = {
            let mut guard = self.lock_state()?;
            if let Some(reason) = &guard.manifest.circuit_breaker_reason {
                return Err(AutonomyError::CircuitBreakerTripped {
                    reason: reason.clone(),
                });
            }
            if matches!(guard.verify_job, VerifyJobState::Running { .. }) {
                return Err(AutonomyError::VerificationInProgress);
            }
            if guard.phase == AutonomyPhase::Halted {
                return Err(AutonomyError::CircuitBreakerTripped {
                    reason: "autonomy supervisor is halted".to_string(),
                });
            }
            guard.job_seq = guard.job_seq.saturating_add(1);
            let job_id = format!("verify-{}", guard.job_seq);
            guard.verify_job = VerifyJobState::Running {
                job_id: job_id.clone(),
                current_step: "git-guard".to_string(),
                started_at_ms: now_millis(),
            };
            (job_id, guard.effective_base_ref.clone())
        };

        let snapshot = validate_worktree(
            &self.config.worktree,
            effective_base_ref.as_deref(),
            &self.config.protected_paths,
        )
        .await;

        let target_sha = match snapshot {
            Ok(snap) => snap.head_sha,
            Err(err) => {
                if let Ok(mut guard) = self.lock_state() {
                    guard.verify_job = VerifyJobState::Failed {
                        job_id: job_id.clone(),
                        failed_step: "git-guard".to_string(),
                        message: err.to_string(),
                        log_tail: String::new(),
                        finished_at_ms: now_millis(),
                    };
                }
                return Err(err);
            }
        };

        let worktree = self.config.worktree.clone();
        let steps = self.verify_steps.clone();
        let runner = Arc::clone(&self.step_runner);
        let paths = self.paths.clone();
        let state_arc = Arc::clone(&self.state);
        let bg_job_id = job_id.clone();

        tokio::spawn(async move {
            let step_state = Arc::clone(&state_arc);
            let step_job = bg_job_id.clone();
            let outcome = run_verification_pipeline(&worktree, &steps, runner.as_ref(), |step| {
                if let Ok(mut guard) = step_state.lock()
                    && let VerifyJobState::Running { current_step, .. } = &mut guard.verify_job
                {
                    *current_step = step.to_string();
                }
                let _ = &step_job;
            })
            .await;

            match outcome {
                Ok(built_bin) => match stage_next(&paths, &built_bin) {
                    Ok(binary_sha256) => {
                        let finished_at_ms = now_millis();
                        if let Ok(mut guard) = state_arc.lock() {
                            guard.manifest.staged = Some(StagedRelease {
                                target_sha: target_sha.clone(),
                                binary_sha256: binary_sha256.clone(),
                                staged_at_ms: finished_at_ms,
                                note,
                            });
                            let _ = guard.manifest.save_atomic(&paths.manifest_path());
                            guard.verify_job = VerifyJobState::Succeeded {
                                job_id: bg_job_id,
                                target_sha,
                                binary_sha256,
                                finished_at_ms,
                            };
                        }
                    }
                    Err(err) => {
                        if let Ok(mut guard) = state_arc.lock() {
                            guard.verify_job = VerifyJobState::Failed {
                                job_id: bg_job_id,
                                failed_step: "stage-next".to_string(),
                                message: err.to_string(),
                                log_tail: String::new(),
                                finished_at_ms: now_millis(),
                            };
                        }
                    }
                },
                Err(AutonomyError::VerificationFailed {
                    step,
                    exit_code,
                    log_tail,
                }) => {
                    if let Ok(mut guard) = state_arc.lock() {
                        guard.verify_job = VerifyJobState::Failed {
                            job_id: bg_job_id,
                            failed_step: step,
                            message: format!("verification failed (exit {exit_code:?})"),
                            log_tail,
                            finished_at_ms: now_millis(),
                        };
                    }
                }
                Err(err) => {
                    if let Ok(mut guard) = state_arc.lock() {
                        guard.verify_job = VerifyJobState::Failed {
                            job_id: bg_job_id,
                            failed_step: "runner".to_string(),
                            message: err.to_string(),
                            log_tail: String::new(),
                            finished_at_ms: now_millis(),
                        };
                    }
                }
            }
        });

        Ok(StartVerifyResponse {
            accepted: true,
            job_id,
            message: "verification started in background; poll upgrade_status".to_string(),
        })
    }

    async fn upgrade_status(&self) -> UpgradeStatusResponse {
        match self.lock_state() {
            Ok(guard) => UpgradeStatusResponse {
                phase: guard.phase,
                active_sha: guard.manifest.active_sha.clone(),
                previous_sha: guard.manifest.previous_sha.clone(),
                staged: guard.manifest.staged.clone(),
                verify_job: guard.verify_job.clone(),
                consecutive_rollbacks: guard.manifest.consecutive_rollbacks,
                circuit_breaker_reason: guard.manifest.circuit_breaker_reason.clone(),
                last_boot: guard.manifest.last_boot.clone(),
                daily_spend: guard.manifest.daily_spend.clone(),
            },
            Err(_) => UpgradeStatusResponse {
                phase: AutonomyPhase::Halted,
                active_sha: None,
                previous_sha: None,
                staged: None,
                verify_job: VerifyJobState::Idle,
                consecutive_rollbacks: 0,
                circuit_breaker_reason: Some("supervisor state lock poisoned".to_string()),
                last_boot: BootOutcome::None,
                daily_spend: None,
            },
        }
    }

    async fn request_restart(&self, reason: Option<String>) -> Result<RequestRestartResponse> {
        let staged_sha = {
            let mut guard = self.lock_state()?;
            if let Some(breaker) = &guard.manifest.circuit_breaker_reason {
                return Err(AutonomyError::CircuitBreakerTripped {
                    reason: breaker.clone(),
                });
            }
            if guard.phase == AutonomyPhase::Halted {
                return Err(AutonomyError::CircuitBreakerTripped {
                    reason: "autonomy supervisor is halted".to_string(),
                });
            }
            if matches!(guard.verify_job, VerifyJobState::Running { .. }) {
                return Err(AutonomyError::VerificationInProgress);
            }
            let Some(staged) = &guard.manifest.staged else {
                return Err(AutonomyError::NoStagedBinary);
            };
            if !self.paths.next_bin().is_file() {
                return Err(AutonomyError::NoStagedBinary);
            }
            let sha = staged.target_sha.clone();
            guard.phase = AutonomyPhase::RestartPending;
            guard.pending_restart_reason = reason;
            sha
        };

        self.restart_notify.notify_one();
        Ok(RequestRestartResponse {
            scheduled: true,
            staged_sha,
            message:
                "restart scheduled; supervisor will drain Hub runs and swap after turn completes"
                    .to_string(),
        })
    }
}

pub struct AutonomySupervisor {
    handle: Arc<SupervisorHandle>,
    hub: HubClient,
}

impl AutonomySupervisor {
    pub fn new(config: AutonomyConfig) -> Result<Self> {
        Self::with_runner(config, Arc::new(RealStepRunner), default_verify_steps())
    }

    pub fn with_runner(
        config: AutonomyConfig,
        step_runner: Arc<dyn StepRunner>,
        verify_steps: Vec<VerifyStep>,
    ) -> Result<Self> {
        let hub = HubClient::from_config(&config)?;
        let handle = SupervisorHandle::new(config, step_runner, verify_steps)?;
        Ok(Self { handle, hub })
    }

    pub fn handle(&self) -> Arc<SupervisorHandle> {
        Arc::clone(&self.handle)
    }

    pub fn hub(&self) -> &HubClient {
        &self.hub
    }

    pub async fn wait_for_health(&self, child: &mut ManagedWebChild) -> Result<()> {
        let started = Instant::now();
        let timeout = self.handle.config.health_timeout;
        let poll = self.handle.config.poll_interval;
        loop {
            if let Some(status) = child.try_wait()? {
                return Err(AutonomyError::Process(format!(
                    "meerai web exited early with {status} before passing health check"
                )));
            }
            if let Ok(health) = self.hub.health().await
                && health.status == "ok"
            {
                return Ok(());
            }
            if started.elapsed() >= timeout {
                return Err(AutonomyError::HealthTimeout {
                    timeout_secs: timeout.as_secs(),
                });
            }
            tokio::time::sleep(poll).await;
        }
    }

    pub async fn drain_active_runs(&self) -> Result<()> {
        let started = Instant::now();
        let timeout = self.handle.config.drain_timeout;
        let poll = self.handle.config.poll_interval;
        let workspace = self
            .handle
            .config
            .workspace_path
            .to_string_lossy()
            .into_owned();
        loop {
            let runs = self.hub.list_runs(Some(&workspace)).await?;
            let active_count = runs.iter().filter(|r| r.is_active()).count();
            if active_count == 0 {
                return Ok(());
            }
            if started.elapsed() >= timeout {
                return Err(AutonomyError::DrainTimeout {
                    active_runs: active_count,
                });
            }
            tokio::time::sleep(poll).await;
        }
    }

    pub async fn check_spend_ceiling(&self) -> Result<Option<String>> {
        let workspace = self
            .handle
            .config
            .workspace_path
            .to_string_lossy()
            .into_owned();
        let runs = self.hub.list_runs(Some(&workspace)).await?;
        let now = now_millis();
        let day_start = utc_day_start_millis(now);
        let spent = daily_spend_usd(&runs, day_start);
        let utc_date = utc_date_from_millis(now);
        {
            let mut guard = self.handle.lock_state()?;
            guard.manifest.daily_spend = Some(DailySpend {
                utc_date,
                spent_usd: spent,
            });
            guard
                .manifest
                .save_atomic(&self.handle.paths.manifest_path())?;
        }
        if let Some(cap) = self.handle.config.max_daily_spend_usd
            && spent >= cap
        {
            return Ok(Some(format!(
                "daily spend cap reached (${spent:.4} >= ${cap:.4})"
            )));
        }
        Ok(None)
    }

    pub async fn resolve_orchestrator_id(&self) -> Result<Option<String>> {
        if let Some(configured) = &self.handle.config.orchestrator_id {
            let mut guard = self.handle.lock_state()?;
            if guard.manifest.orchestrator_id != *configured {
                guard.manifest.orchestrator_id = configured.clone();
                guard
                    .manifest
                    .save_atomic(&self.handle.paths.manifest_path())?;
            }
            return Ok(Some(configured.clone()));
        }

        let cached = {
            let guard = self.handle.lock_state()?;
            let existing = guard.manifest.orchestrator_id.trim();
            (!existing.is_empty()).then(|| existing.to_string())
        };

        let workspace = self
            .handle
            .config
            .workspace_path
            .to_string_lossy()
            .into_owned();
        let agents = self.hub.list_agents(Some(&workspace)).await?;
        if let Some(existing) = cached
            && agents
                .iter()
                .any(|a| a.id == existing && a.role == "orchestrator")
        {
            return Ok(Some(existing));
        }

        let discovered = agents
            .iter()
            .find(|a| a.role == "orchestrator" && a.state == "active")
            .or_else(|| agents.iter().find(|a| a.role == "orchestrator"))
            .map(|a| a.id.clone());

        let next_id = discovered.clone().unwrap_or_default();
        let mut guard = self.handle.lock_state()?;
        if guard.manifest.orchestrator_id != next_id {
            guard.manifest.orchestrator_id = next_id;
            guard
                .manifest
                .save_atomic(&self.handle.paths.manifest_path())?;
        }
        Ok(discovered)
    }

    pub async fn trip_circuit_breaker(&self, reason: &str, boot_tail: &str) -> Result<()> {
        let orch = self.resolve_orchestrator_id().await.ok().flatten();
        let manifest_snapshot = {
            let mut guard = self.handle.lock_state()?;
            guard.phase = AutonomyPhase::Halted;
            guard.manifest.circuit_breaker_reason = Some(reason.to_string());
            guard
                .manifest
                .save_atomic(&self.handle.paths.manifest_path())?;
            guard.manifest.clone()
        };

        let report_path = write_circuit_breaker_report(
            &self.handle.paths,
            reason,
            &manifest_snapshot,
            boot_tail,
        )?;

        if let Some(orch_id) = orch.as_deref() {
            let _ = self.hub.pause_agent(orch_id).await;
        }

        let workspace = self
            .handle
            .config
            .workspace_path
            .to_string_lossy()
            .into_owned();
        let title = "Autonomy supervisor halted by circuit breaker";
        let goal = format!(
            "Review {} and resolve the underlying regression before resuming autonomy.",
            report_path.display()
        );
        let summary = format!("Circuit breaker reason: {reason}");
        let _ = self
            .hub
            .create_task(&workspace, title, &goal, Some(&summary))
            .await;
        Ok(())
    }

    pub async fn latest_broken_orchestrator_run(
        &self,
        orch_id: &str,
    ) -> Result<Option<crate::hub_client::HubRunSummary>> {
        let workspace = self
            .handle
            .config
            .workspace_path
            .to_string_lossy()
            .into_owned();
        let runs = self.hub.list_runs(Some(&workspace)).await?;
        let latest = runs.into_iter().filter(|run| run.agent_id == orch_id).fold(
            None,
            |acc: Option<crate::hub_client::HubRunSummary>, run| match acc {
                Some(prev) if prev.started_at_ms > run.started_at_ms => Some(prev),
                _ => Some(run),
            },
        );
        Ok(latest.filter(crate::hub_client::HubRunSummary::is_broken))
    }

    pub async fn wake_orchestrator(&self, prompt: &str) -> Result<bool> {
        let Some(orch) = self.resolve_orchestrator_id().await? else {
            return Ok(false);
        };
        self.hub.resume_agent(&orch).await?;
        self.hub.run_agent(&orch, prompt, false).await?;
        Ok(true)
    }

    pub async fn perform_staged_restart(&self, child: &mut Option<ManagedWebChild>) -> Result<()> {
        let (staged, restart_reason) = {
            let mut guard = self.handle.lock_state()?;
            guard.phase = AutonomyPhase::Draining;
            (
                guard.manifest.staged.clone(),
                guard.pending_restart_reason.take(),
            )
        };
        let Some(staged) = staged else {
            let mut guard = self.handle.lock_state()?;
            guard.phase = AutonomyPhase::Running;
            return Err(AutonomyError::NoStagedBinary);
        };

        let orch = self.resolve_orchestrator_id().await.ok().flatten();
        if let Some(orch_id) = orch.as_deref() {
            let _ = self.hub.pause_agent(orch_id).await;
        }
        if let Err(err) = self.drain_active_runs().await {
            {
                let mut guard = self.handle.lock_state()?;
                guard.phase = AutonomyPhase::Running;
            }
            if let Some(orch_id) = orch.as_deref() {
                let _ = self.hub.resume_agent(orch_id).await;
            }
            return Err(err);
        }

        if let Some(running) = child.as_mut() {
            let _ = running
                .stop_gracefully(self.handle.config.stop_grace_timeout)
                .await;
        }
        *child = None;

        {
            let mut guard = self.handle.lock_state()?;
            guard.phase = AutonomyPhase::Swapping;
        }
        swap_for_upgrade(&self.handle.paths)?;

        let mut next_child = ManagedWebChild::spawn(
            &self.handle.paths.current_bin(),
            &self.handle.config.worktree,
            &self.handle.config,
            &self.handle.paths,
        )?;

        match self.wait_for_health(&mut next_child).await {
            Ok(()) => {
                *child = Some(next_child);
                let checked_at_ms = now_millis();
                {
                    let mut guard = self.handle.lock_state()?;
                    let old_active = guard.manifest.active_sha.take();
                    guard.manifest.previous_sha = old_active;
                    guard.manifest.active_sha = Some(staged.target_sha.clone());
                    guard.manifest.staged = None;
                    guard.manifest.consecutive_rollbacks = 0;
                    guard.manifest.last_boot = BootOutcome::Healthy {
                        sha: Some(staged.target_sha.clone()),
                        checked_at_ms,
                    };
                    guard.phase = AutonomyPhase::Running;
                    guard
                        .manifest
                        .save_atomic(&self.handle.paths.manifest_path())?;
                }

                if let Ok(Some(cap_reason)) = self.check_spend_ceiling().await {
                    self.trip_circuit_breaker(&cap_reason, "").await?;
                    return Ok(());
                }

                let reason_suffix = restart_reason
                    .as_deref()
                    .map(|r| format!(" ({r})"))
                    .unwrap_or_default();
                let prompt = format!(
                    "Autonomy upgrade succeeded: meerai web restarted cleanly on verified commit {}{}. Inspect current repository state and continue your next task.",
                    staged.target_sha, reason_suffix
                );
                self.wake_orchestrator(&prompt).await?;
                Ok(())
            }
            Err(health_err) => {
                let _ = next_child
                    .stop_gracefully(self.handle.config.stop_grace_timeout)
                    .await;
                let boot_tail = read_log_tail(
                    &self.handle.paths.boot_log_path(),
                    BOOT_LOG_TAIL_LINES,
                    BOOT_LOG_TAIL_BYTES,
                );

                {
                    let mut guard = self.handle.lock_state()?;
                    guard.phase = AutonomyPhase::RollingBack;
                }
                rollback_to_prev(&self.handle.paths)?;

                let mut restored_child = ManagedWebChild::spawn(
                    &self.handle.paths.current_bin(),
                    &self.handle.config.worktree,
                    &self.handle.config,
                    &self.handle.paths,
                )?;
                self.wait_for_health(&mut restored_child).await?;
                *child = Some(restored_child);

                let (rollbacks, max_rollbacks, restored_sha) = {
                    let mut guard = self.handle.lock_state()?;
                    guard.manifest.staged = None;
                    guard.manifest.consecutive_rollbacks =
                        guard.manifest.consecutive_rollbacks.saturating_add(1);
                    let restored_sha = guard.manifest.active_sha.clone();
                    guard.manifest.last_boot = BootOutcome::RolledBack {
                        failed_sha: staged.target_sha.clone(),
                        restored_sha: restored_sha.clone(),
                        at_ms: now_millis(),
                        log_tail: boot_tail.clone(),
                    };
                    guard.phase = AutonomyPhase::Running;
                    guard
                        .manifest
                        .save_atomic(&self.handle.paths.manifest_path())?;
                    (
                        guard.manifest.consecutive_rollbacks,
                        self.handle.config.max_consecutive_rollbacks,
                        restored_sha,
                    )
                };

                if rollbacks >= max_rollbacks {
                    let reason = format!(
                        "reached {rollbacks} consecutive rollback(s) (latest failure on {}: {health_err})",
                        staged.target_sha
                    );
                    self.trip_circuit_breaker(&reason, &boot_tail).await?;
                    return Ok(());
                }

                let restored_label = restored_sha.as_deref().unwrap_or("previous binary");
                let prompt = format!(
                    "Autonomy upgrade to {} failed health check ({}) and rolled back to {} ({}/{} rollbacks).\n\nBoot log tail:\n```text\n{}\n```\n\nDiagnose and fix the boot regression before requesting another restart.",
                    staged.target_sha,
                    health_err,
                    restored_label,
                    rollbacks,
                    max_rollbacks,
                    boot_tail
                );
                self.wake_orchestrator(&prompt).await?;
                Ok(())
            }
        }
    }

    pub async fn run_until_shutdown<F>(&self, shutdown: F) -> Result<()>
    where
        F: Future<Output = ()> + Send,
    {
        self.handle.config.validate()?;
        let initial_snap = validate_worktree(
            &self.handle.config.worktree,
            self.handle.config.base_ref.as_deref(),
            &self.handle.config.protected_paths,
        )
        .await?;
        let session_base =
            resolve_session_base_ref(self.handle.config.base_ref.as_deref(), &initial_snap);

        let current = ensure_current_binary(
            &self.handle.paths,
            self.handle.config.initial_binary.as_deref(),
        )?;

        {
            let mut guard = self.handle.lock_state()?;
            guard.effective_base_ref = Some(session_base);
            if guard.manifest.active_sha.is_none() {
                guard.manifest.active_sha = Some(initial_snap.head_sha.clone());
                guard
                    .manifest
                    .save_atomic(&self.handle.paths.manifest_path())?;
            }
        }

        let mcp_server = start_mcp_server(
            self.handle.config.mcp_bind,
            self.handle.config.mcp_bearer_token.clone(),
            self.handle(),
        )
        .await?;

        let mut child = Some(ManagedWebChild::spawn(
            &current,
            &self.handle.config.worktree,
            &self.handle.config,
            &self.handle.paths,
        )?);

        if let Some(running) = child.as_mut()
            && let Err(err) = self.wait_for_health(running).await
        {
            let _ = running
                .stop_gracefully(self.handle.config.stop_grace_timeout)
                .await;
            mcp_server.shutdown().await;
            return Err(err);
        }

        {
            let mut guard = self.handle.lock_state()?;
            if guard.phase != AutonomyPhase::Halted {
                guard.phase = AutonomyPhase::Running;
            }
            guard.manifest.last_boot = BootOutcome::Healthy {
                sha: guard.manifest.active_sha.clone(),
                checked_at_ms: now_millis(),
            };
            guard
                .manifest
                .save_atomic(&self.handle.paths.manifest_path())?;
        }

        let halted = {
            let guard = self.handle.lock_state()?;
            guard.phase == AutonomyPhase::Halted
        };
        if !halted && self.handle.config.wake_on_initial_boot {
            if let Ok(Some(cap_reason)) = self.check_spend_ceiling().await {
                let _ = self.trip_circuit_breaker(&cap_reason, "").await;
            } else {
                match self.resolve_orchestrator_id().await {
                    Ok(Some(orch_id)) => {
                        match self.latest_broken_orchestrator_run(&orch_id).await {
                            Ok(Some(broken)) => {
                                println!(
                                    "Skipping automatic initial wake: last orchestrator run {} ended as '{}'. Open http://127.0.0.1:{}/hub to continue, compact, or start a new session.",
                                    broken.id, broken.state, self.handle.config.web_port
                                );
                            }
                            _ => {
                                let prompt = format!(
                                    "Autonomy supervisor started on current branch '{}' (commit {}). Work directly on this branch without creating a new branch; commit checkpoints when needed (especially before destructive changes) for later human review. Review repository status and continue.",
                                    initial_snap.branch, initial_snap.head_sha
                                );
                                let _ = self.wake_orchestrator(&prompt).await;
                            }
                        }
                    }
                    Ok(None) => {
                        println!(
                            "No Hub orchestrator found yet for workspace {}. Open http://127.0.0.1:{}/hub, register that workspace, and configure MCP at http://{}/mcp.",
                            self.handle.config.workspace_path.display(),
                            self.handle.config.web_port,
                            self.handle.config.mcp_bind
                        );
                    }
                    Err(_) => {}
                }
            }
        } else if !halted {
            println!(
                "Autonomy supervisor ready on branch '{}' (commit {}). Staying idle; open http://127.0.0.1:{}/hub to resume or start a new session.",
                initial_snap.branch, initial_snap.head_sha, self.handle.config.web_port
            );
        }

        tokio::pin!(shutdown);
        let mut monitor = tokio::time::interval(self.handle.config.poll_interval);
        monitor.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let result: Result<()> = loop {
            tokio::select! {
                _ = &mut shutdown => {
                    break Ok(());
                }
                _ = self.handle.restart_notify.notified() => {
                    if let Err(err) = self.perform_staged_restart(&mut child).await {
                        break Err(err);
                    }
                }
                _ = monitor.tick() => {
                    if let Some(running) = child.as_mut()
                        && let Some(status) = running.try_wait()?
                    {
                        break Err(AutonomyError::Process(format!(
                            "supervised meerai web exited unexpectedly with {status}"
                        )));
                    }
                }
            }
        };

        if let Some(mut running) = child {
            let _ = running
                .stop_gracefully(self.handle.config.stop_grace_timeout)
                .await;
        }
        mcp_server.shutdown().await;
        result
    }
}

pub fn format_worktree_path(path: &Path) -> String {
    path.display().to_string()
}
