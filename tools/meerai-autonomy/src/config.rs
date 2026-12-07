use std::fmt;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use subtle::ConstantTimeEq;

use crate::error::{AutonomyError, Result};

pub const DEFAULT_WEB_PORT: u16 = 28960;
pub const DEFAULT_MCP_PORT: u16 = 28961;
pub const DEFAULT_SERVE_USER: &str = "meerai";
pub const DEFAULT_MAX_CONSECUTIVE_ROLLBACKS: u32 = 3;
pub const MIN_SECRET_CHARS: usize = 8;

pub const DEFAULT_PROTECTED_PATHS: &[&str] = &[
    "meerai-autonomy",
    "meerai-autonomy/**",
    ".meerai",
    ".meerai/**",
    ".mcp.json",
    "scripts/build-web.py",
    "Makefile",
];

#[derive(Clone, PartialEq, Eq)]
pub struct SecretToken(String);

impl SecretToken {
    pub fn generate() -> Result<Self> {
        let mut bytes = [0u8; 24];
        getrandom::fill(&mut bytes).map_err(|_| AutonomyError::SecretGen)?;
        Ok(Self(URL_SAFE_NO_PAD.encode(bytes)))
    }

    pub fn validate(raw: impl Into<String>) -> Result<Self> {
        let value = raw.into();
        if value.chars().count() < MIN_SECRET_CHARS {
            return Err(AutonomyError::Config(format!(
                "secret token must be at least {MIN_SECRET_CHARS} characters"
            )));
        }
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(AutonomyError::Config(
                "secret token must not be empty or contain control characters".to_string(),
            ));
        }
        Ok(Self(value))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn ct_eq(&self, candidate: &str) -> bool {
        bool::from(self.0.as_bytes().ct_eq(candidate.as_bytes()))
    }
}

impl fmt::Debug for SecretToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretToken([REDACTED])")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutonomyPaths {
    pub home: PathBuf,
}

impl AutonomyPaths {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.home.join("bin")
    }

    pub fn state_dir(&self) -> PathBuf {
        self.home.join("state")
    }

    pub fn xdg_config_dir(&self) -> PathBuf {
        self.home.join("xdg").join("config")
    }

    pub fn xdg_data_dir(&self) -> PathBuf {
        self.home.join("xdg").join("data")
    }

    pub fn current_bin(&self) -> PathBuf {
        self.bin_dir().join(bin_file_name("meerai.current"))
    }

    pub fn next_bin(&self) -> PathBuf {
        self.bin_dir().join(bin_file_name("meerai.next"))
    }

    pub fn prev_bin(&self) -> PathBuf {
        self.bin_dir().join(bin_file_name("meerai.prev"))
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.state_dir().join("upgrade.json")
    }

    pub fn boot_log_path(&self) -> PathBuf {
        self.state_dir().join("boot.log")
    }

    pub fn circuit_breaker_report_path(&self) -> PathBuf {
        self.state_dir().join("circuit-breaker.md")
    }
}

fn bin_file_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

#[derive(Clone, Debug)]
pub struct AutonomyConfig {
    pub worktree: PathBuf,
    pub base_ref: Option<String>,
    pub autonomy_home: PathBuf,
    pub workspace_path: PathBuf,
    pub orchestrator_id: Option<String>,
    pub web_port: u16,
    pub mcp_bind: SocketAddr,
    pub serve_user: String,
    pub serve_secret: SecretToken,
    pub mcp_bearer_token: SecretToken,
    pub initial_binary: Option<PathBuf>,
    pub agent_vault_passphrase: Option<SecretToken>,
    pub hub_vault_passphrase: Option<SecretToken>,
    pub protected_paths: Vec<String>,
    pub max_consecutive_rollbacks: u32,
    pub max_daily_spend_usd: Option<f64>,
    pub health_timeout: Duration,
    pub drain_timeout: Duration,
    pub stop_grace_timeout: Duration,
    pub poll_interval: Duration,
    pub wake_on_initial_boot: bool,
}

impl AutonomyConfig {
    pub fn try_new(
        worktree: PathBuf,
        autonomy_home: PathBuf,
        orchestrator_id: Option<String>,
    ) -> Result<Self> {
        let clean_orch = match orchestrator_id {
            Some(raw) => {
                let trimmed = raw.trim().to_string();
                if trimmed.is_empty() {
                    return Err(AutonomyError::Config(
                        "orchestrator_id must not be empty when provided".to_string(),
                    ));
                }
                Some(trimmed)
            }
            None => None,
        };
        let workspace_path = std::fs::canonicalize(&worktree).unwrap_or_else(|_| worktree.clone());
        Ok(Self {
            worktree,
            base_ref: None,
            autonomy_home,
            workspace_path,
            orchestrator_id: clean_orch,
            web_port: DEFAULT_WEB_PORT,
            mcp_bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DEFAULT_MCP_PORT),
            serve_user: DEFAULT_SERVE_USER.to_string(),
            serve_secret: SecretToken::generate()?,
            mcp_bearer_token: SecretToken::generate()?,
            initial_binary: None,
            agent_vault_passphrase: None,
            hub_vault_passphrase: None,
            protected_paths: DEFAULT_PROTECTED_PATHS
                .iter()
                .map(|p| (*p).to_string())
                .collect(),
            max_consecutive_rollbacks: DEFAULT_MAX_CONSECUTIVE_ROLLBACKS,
            max_daily_spend_usd: None,
            health_timeout: Duration::from_secs(30),
            drain_timeout: Duration::from_secs(90),
            stop_grace_timeout: Duration::from_secs(15),
            poll_interval: Duration::from_millis(500),
            wake_on_initial_boot: false,
        })
    }

    pub fn paths(&self) -> AutonomyPaths {
        AutonomyPaths::new(&self.autonomy_home)
    }

    pub fn validate(&self) -> Result<()> {
        if !self.mcp_bind.ip().is_loopback() {
            return Err(AutonomyError::NonLoopbackBind(self.mcp_bind));
        }
        if let Some(id) = &self.orchestrator_id
            && id.trim().is_empty()
        {
            return Err(AutonomyError::Config(
                "orchestrator_id must not be empty when provided".to_string(),
            ));
        }
        if self.serve_user.trim().is_empty() {
            return Err(AutonomyError::Config(
                "serve_user must not be empty".to_string(),
            ));
        }
        if self.web_port == 0 {
            return Err(AutonomyError::Config(
                "web_port must be non-zero".to_string(),
            ));
        }
        if let Some(cap) = self.max_daily_spend_usd
            && (!cap.is_finite() || cap <= 0.0)
        {
            return Err(AutonomyError::Config(
                "max_daily_spend_usd must be a positive finite number".to_string(),
            ));
        }
        Ok(())
    }
}
