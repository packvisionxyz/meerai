use std::path::{Path, PathBuf};
use std::process::Stdio;

use async_trait::async_trait;
use tokio::process::Command;

use crate::error::{AutonomyError, Result};
use crate::staging::tail_from_str;

const MAX_FAILURE_LOG_LINES: usize = 80;
const MAX_FAILURE_LOG_BYTES: usize = 8 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyStep {
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
}

impl VerifyStep {
    pub fn new(name: impl Into<String>, program: impl Into<String>, args: &[&str]) -> Self {
        Self {
            name: name.into(),
            program: program.into(),
            args: args.iter().map(|s| (*s).to_string()).collect(),
        }
    }
}

pub fn default_verify_steps() -> Vec<VerifyStep> {
    vec![
        VerifyStep::new("build-web", "python3", &["scripts/build-web.py", "--dev"]),
        VerifyStep::new(
            "check-wasm",
            "cargo",
            &[
                "check",
                "-p",
                "meerai-web-client",
                "--target",
                "wasm32-unknown-unknown",
            ],
        ),
        VerifyStep::new(
            "check-cli-headless",
            "cargo",
            &["check", "-p", "meerai-cli", "--no-default-features"],
        ),
        VerifyStep::new(
            "check-tui-minimal",
            "cargo",
            &["check", "-p", "meerai-tui", "--no-default-features"],
        ),
        VerifyStep::new("make-verify", "make", &["verify"]),
        VerifyStep::new(
            "build-cli-web",
            "cargo",
            &["build", "-p", "meerai-cli", "--features", "web"],
        ),
    ]
}

pub fn built_binary_path(worktree: &Path) -> PathBuf {
    let bin = if cfg!(windows) {
        "meerai.exe"
    } else {
        "meerai"
    };
    worktree.join("target").join("debug").join(bin)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOutput {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub combined_output: String,
}

#[async_trait]
pub trait StepRunner: Send + Sync {
    async fn run_step(&self, worktree: &Path, step: &VerifyStep) -> Result<StepOutput>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RealStepRunner;

#[async_trait]
impl StepRunner for RealStepRunner {
    async fn run_step(&self, worktree: &Path, step: &VerifyStep) -> Result<StepOutput> {
        let output = Command::new(&step.program)
            .args(&step.args)
            .current_dir(worktree)
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|source| AutonomyError::Io {
                path: worktree.to_path_buf(),
                source,
            })?;

        let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.is_empty() {
            if !combined.is_empty() && !combined.ends_with('\n') {
                combined.push('\n');
            }
            combined.push_str(&stderr);
        }

        Ok(StepOutput {
            success: output.status.success(),
            exit_code: output.status.code(),
            combined_output: combined,
        })
    }
}

pub async fn run_verification_pipeline<F>(
    worktree: &Path,
    steps: &[VerifyStep],
    runner: &dyn StepRunner,
    mut on_step_start: F,
) -> Result<PathBuf>
where
    F: FnMut(&str) + Send,
{
    for step in steps {
        on_step_start(&step.name);
        let outcome = runner.run_step(worktree, step).await?;
        if !outcome.success {
            let log_tail = tail_from_str(
                &outcome.combined_output,
                MAX_FAILURE_LOG_LINES,
                MAX_FAILURE_LOG_BYTES,
            );
            return Err(AutonomyError::VerificationFailed {
                step: step.name.clone(),
                exit_code: outcome.exit_code,
                log_tail,
            });
        }
    }
    Ok(built_binary_path(worktree))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    struct FakeRunner {
        fail_on: Option<String>,
        calls: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl StepRunner for FakeRunner {
        async fn run_step(&self, _worktree: &Path, step: &VerifyStep) -> Result<StepOutput> {
            self.calls.lock().unwrap().push(step.name.clone());
            if self.fail_on.as_deref() == Some(step.name.as_str()) {
                return Ok(StepOutput {
                    success: false,
                    exit_code: Some(101),
                    combined_output: "error[E0425]: broken\nfailed test".to_string(),
                });
            }
            Ok(StepOutput {
                success: true,
                exit_code: Some(0),
                combined_output: "ok".to_string(),
            })
        }
    }

    #[tokio::test]
    async fn pipeline_stops_on_first_failure_and_preserves_tail() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner {
            fail_on: Some("make-verify".to_string()),
            calls: Mutex::new(Vec::new()),
        };
        let mut started = Vec::new();
        let err = run_verification_pipeline(dir.path(), &default_verify_steps(), &runner, |s| {
            started.push(s.to_string());
        })
        .await
        .unwrap_err();

        assert_eq!(
            started,
            vec![
                "build-web",
                "check-wasm",
                "check-cli-headless",
                "check-tui-minimal",
                "make-verify",
            ]
        );
        assert!(matches!(
            err,
            AutonomyError::VerificationFailed {
                ref step,
                exit_code: Some(101),
                ref log_tail,
            } if step == "make-verify" && log_tail.contains("broken")
        ));
    }
}
