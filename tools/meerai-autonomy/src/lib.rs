pub mod config;
pub mod error;
pub mod git_guard;
pub mod hub_client;
pub mod mcp_server;
pub mod process;
pub mod staging;
pub mod state;
pub mod supervisor;
pub mod verify;

pub use config::{
    AutonomyConfig, AutonomyPaths, DEFAULT_MAX_CONSECUTIVE_ROLLBACKS, DEFAULT_MCP_PORT,
    DEFAULT_PROTECTED_PATHS, DEFAULT_SERVE_USER, DEFAULT_WEB_PORT, SecretToken,
};
pub use error::{AutonomyError, Result};
pub use git_guard::{
    WorktreeSnapshot, changed_paths, check_protected_paths, current_branch, head_sha,
    resolve_session_base_ref, validate_worktree,
};
pub use hub_client::{
    HubAgentSummary, HubClient, HubHealth, HubRunSummary, RunStarted, daily_spend_usd,
};
pub use mcp_server::{
    AutonomyControl, RequestRestartResponse, RunningMcpServer, StartVerifyResponse,
    UpgradeStatusResponse, start_mcp_server,
};
pub use process::{IsolatedEnv, ManagedWebChild};
pub use staging::{
    ensure_current_binary, read_log_tail, rollback_to_prev, sha256_file, stage_next,
    swap_for_upgrade, tail_from_str, write_circuit_breaker_report,
};
pub use state::{
    AutonomyPhase, BootOutcome, DailySpend, StagedRelease, UpgradeManifest, VerifyJobState,
    current_utc_date, now_millis, utc_date_from_millis, utc_day_start_millis,
};
pub use supervisor::{AutonomySupervisor, SupervisorHandle};
pub use verify::{
    RealStepRunner, StepOutput, StepRunner, VerifyStep, built_binary_path, default_verify_steps,
    run_verification_pipeline,
};
