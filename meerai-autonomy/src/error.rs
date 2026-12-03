use std::net::SocketAddr;
use std::path::PathBuf;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, AutonomyError>;

#[derive(Debug, Error)]
pub enum AutonomyError {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("I/O error at {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("git command error: {0}")]
    Git(String),
    #[error("protected path modified in worktree: {}", paths.join(", "))]
    ProtectedPathModified { paths: Vec<String> },
    #[error("verification job is already running")]
    VerificationInProgress,
    #[error("verification failed at step '{step}' (exit {exit_code:?}): {log_tail}")]
    VerificationFailed {
        step: String,
        exit_code: Option<i32>,
        log_tail: String,
    },
    #[error("no staged binary found at meerai.next")]
    NoStagedBinary,
    #[error("no rollback binary found at meerai.prev")]
    NoRollbackBinary,
    #[error("circuit breaker tripped: {reason}")]
    CircuitBreakerTripped { reason: String },
    #[error("refusing to bind non-loopback address {0}")]
    NonLoopbackBind(SocketAddr),
    #[error("Hub HTTP error (status {status:?}): {message}")]
    HubHttp {
        status: Option<u16>,
        message: String,
    },
    #[error("health check timed out after {timeout_secs}s")]
    HealthTimeout { timeout_secs: u64 },
    #[error("timed out waiting for {active_runs} active Hub run(s) to drain")]
    DrainTimeout { active_runs: usize },
    #[error("child process error: {0}")]
    Process(String),
    #[error("failed to generate secure random token")]
    SecretGen,
}
