use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::process::{Child, Command};

use crate::config::{AutonomyConfig, AutonomyPaths};
use crate::error::{AutonomyError, Result};
use crate::state::now_millis;

#[derive(Clone, Debug)]
pub struct IsolatedEnv {
    pub xdg_config_home: PathBuf,
    pub xdg_data_home: PathBuf,
    pub serve_user: String,
    pub serve_secret: String,
    pub mcp_bearer_token: String,
    pub agent_vault_passphrase: Option<String>,
    pub hub_vault_passphrase: Option<String>,
}

impl IsolatedEnv {
    pub fn from_config(config: &AutonomyConfig, paths: &AutonomyPaths) -> Result<Self> {
        let xdg_config_home = paths.xdg_config_dir();
        let xdg_data_home = paths.xdg_data_dir();
        fs::create_dir_all(&xdg_config_home).map_err(|source| AutonomyError::Io {
            path: xdg_config_home.clone(),
            source,
        })?;
        fs::create_dir_all(&xdg_data_home).map_err(|source| AutonomyError::Io {
            path: xdg_data_home.clone(),
            source,
        })?;
        Ok(Self {
            xdg_config_home,
            xdg_data_home,
            serve_user: config.serve_user.clone(),
            serve_secret: config.serve_secret.expose().to_string(),
            mcp_bearer_token: config.mcp_bearer_token.expose().to_string(),
            agent_vault_passphrase: config
                .agent_vault_passphrase
                .as_ref()
                .map(|s| s.expose().to_string()),
            hub_vault_passphrase: config
                .hub_vault_passphrase
                .as_ref()
                .map(|s| s.expose().to_string()),
        })
    }

    pub fn apply(&self, cmd: &mut Command) {
        cmd.env("XDG_CONFIG_HOME", &self.xdg_config_home)
            .env("XDG_DATA_HOME", &self.xdg_data_home)
            .env("MEERAI_SERVE_USER", &self.serve_user)
            .env("MEERAI_SERVE_SECRET", &self.serve_secret)
            .env("MEERAI_AUTONOMY_BEARER_TOKEN", &self.mcp_bearer_token)
            .env_remove("MEERAI_DB_PATH")
            .env_remove("MEERAI_HUB_DB_PATH")
            .env_remove("MEERAI_SESSION_DIR");

        if let Some(pass) = &self.agent_vault_passphrase {
            cmd.env("MEERAI_VAULT_PASSPHRASE", pass);
        }
        if let Some(pass) = &self.hub_vault_passphrase {
            cmd.env("MEERAI_HUB_VAULT_PASSPHRASE", pass);
        }
    }
}

pub struct ManagedWebChild {
    child: Child,
}

impl ManagedWebChild {
    pub fn spawn(
        binary: &Path,
        worktree: &Path,
        config: &AutonomyConfig,
        paths: &AutonomyPaths,
    ) -> Result<Self> {
        let env = IsolatedEnv::from_config(config, paths)?;
        let boot_log = paths.boot_log_path();
        if let Some(parent) = boot_log.parent() {
            fs::create_dir_all(parent).map_err(|source| AutonomyError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let mut log_file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&boot_log)
            .map_err(|source| AutonomyError::Io {
                path: boot_log.clone(),
                source,
            })?;
        writeln!(
            log_file,
            "\n=== meerai-autonomy boot ts={} bin={} port={} ===",
            now_millis(),
            binary.display(),
            config.web_port
        )
        .map_err(|source| AutonomyError::Io {
            path: boot_log.clone(),
            source,
        })?;
        let stderr_file = log_file.try_clone().map_err(|source| AutonomyError::Io {
            path: boot_log,
            source,
        })?;

        let mut cmd = Command::new(binary);
        cmd.args(["web", "--port", &config.web_port.to_string()])
            .current_dir(worktree)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_file))
            .stderr(Stdio::from(stderr_file))
            .kill_on_drop(true);
        env.apply(&mut cmd);

        let child = cmd.spawn().map_err(|err| {
            AutonomyError::Process(format!("failed to spawn {}: {err}", binary.display()))
        })?;
        Ok(Self { child })
    }

    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        self.child
            .try_wait()
            .map_err(|err| AutonomyError::Process(format!("try_wait failed: {err}")))
    }

    pub async fn stop_gracefully(&mut self, grace: Duration) -> Result<Option<ExitStatus>> {
        if let Some(status) = self.try_wait()? {
            return Ok(Some(status));
        }

        #[cfg(unix)]
        if let Some(pid) = self.child.id() {
            let _ = Command::new("kill")
                .args(["-INT", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;

            if let Ok(waited) = tokio::time::timeout(grace, self.child.wait()).await {
                return waited
                    .map(Some)
                    .map_err(|err| AutonomyError::Process(format!("wait after SIGINT: {err}")));
            }

            let _ = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;

            if let Ok(waited) =
                tokio::time::timeout(Duration::from_secs(5), self.child.wait()).await
            {
                return waited
                    .map(Some)
                    .map_err(|err| AutonomyError::Process(format!("wait after SIGTERM: {err}")));
            }
        }

        let _ = grace;
        let _ = self.child.kill().await;
        self.child
            .wait()
            .await
            .map(Some)
            .map_err(|err| AutonomyError::Process(format!("wait after kill: {err}")))
    }
}
