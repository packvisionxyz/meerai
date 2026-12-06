use std::io::{self, IsTerminal, Write as _};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use meerai_common::profile::RuntimePaths;
use meerai_engine::{HubBootConfig, SessionHost, boot_hub_runtime};
use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::HubRuntimeConfig;
use meerai_web::{
    BASIC_USERNAME, DEFAULT_SERVE_PORT, DEFAULT_SERVE_SECRET, HubMountConfig, ServeAuth,
    ServeConfig, ServeSecret, start_server,
};

use crate::cli::WebStartCommand;

pub(crate) async fn run_web(
    web_cmd: WebStartCommand,
    agent_host: Arc<SessionHost>,
    opened_agent: Option<OpenedSession>,
    agent_paths: &RuntimePaths,
    workspace_root: PathBuf,
    cli_provider: Option<String>,
    cli_model: Option<String>,
) -> Result<()> {
    let hub = boot_hub_runtime(HubBootConfig {
        paths: None,
        launch_workspace: Some(workspace_root),
        cli_provider,
        cli_model,
        runtime: HubRuntimeConfig {
            telegram_enabled: true,
            ..HubRuntimeConfig::default()
        },
    })
    .await?;

    let resolved = resolve_serve_auth(web_cmd.username, web_cmd.password, web_cmd.auth)?;
    let agent_registry = SessionRegistry::new();
    if let Some(opened_agent) = opened_agent {
        agent_registry.register_opened(opened_agent);
    }

    let bind_addr = SocketAddr::from(([127, 0, 0, 1], web_cmd.port.unwrap_or(DEFAULT_SERVE_PORT)));
    let lock_dir = agent_paths
        .data_dir
        .clone()
        .or_else(meerai_common::settings::default_data_dir);

    let server = match start_server(
        ServeConfig {
            bind_addr,
            auth: resolved.auth.clone(),
            lock_dir,
            hub: Some(HubMountConfig {
                engine: hub.engine.clone(),
                opener: Arc::clone(&hub.profile.host) as Arc<dyn SessionOpener>,
                registry: Arc::clone(&hub.registry),
                instructions: Arc::new(crate::instruction_writer::ProviderInstructionWriter::new(
                    Arc::clone(&hub.profile.runtime),
                    Arc::clone(&hub.profile.secrets),
                    hub.profile.active_provider.clone(),
                    hub.profile.active_model.clone(),
                )),
            }),
        },
        agent_host,
        agent_registry.clone(),
    )
    .await
    {
        Ok(server) => server,
        Err(err) => {
            agent_registry.shutdown_all().await;
            hub.registry.shutdown_all().await;
            hub.engine.shutdown();
            return Err(err);
        }
    };

    println!("URL:      http://{}", server.addr);
    println!("Hub UI:   http://{}/hub", server.addr);
    match &resolved.auth {
        ServeAuth::None => println!("Auth:     none (loopback only)"),
        ServeAuth::Basic { username, .. } => {
            let user_label = username.as_deref().unwrap_or(BASIC_USERNAME);
            println!("Auth:     Basic (username: {user_label})");
        }
    }
    if let Some(secret) = resolved.default_secret {
        println!("Password: {secret} (default)");
    }
    io::stdout().flush()?;

    tokio::signal::ctrl_c()
        .await
        .context("failed to listen for Ctrl-C")?;

    agent_registry.shutdown_all().await;
    hub.registry.shutdown_all().await;
    hub.engine.shutdown();
    server.shutdown().await?;
    Ok(())
}

#[derive(Debug)]
pub(crate) struct ResolvedServeAuth {
    pub(crate) auth: ServeAuth,
    pub(crate) default_secret: Option<String>,
}

fn resolve_serve_auth(
    cli_username: Option<String>,
    cli_secret: Option<String>,
    prompt_secret: bool,
) -> Result<ResolvedServeAuth> {
    resolve_serve_auth_with(
        cli_username,
        cli_secret,
        std::env::var("MEERAI_SERVE_USER").ok(),
        std::env::var("MEERAI_SERVE_SECRET").ok(),
        prompt_secret && io::stdin().is_terminal(),
        prompt_serve_secret,
    )
}

pub(crate) fn resolve_serve_auth_with<F>(
    cli_username: Option<String>,
    cli_secret: Option<String>,
    env_username: Option<String>,
    env_secret: Option<String>,
    should_prompt: bool,
    prompt_fn: F,
) -> Result<ResolvedServeAuth>
where
    F: FnOnce() -> Result<String>,
{
    let username = cli_username
        .or(env_username)
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| BASIC_USERNAME.to_string());

    let (secret, default_secret) = if let Some(raw) = cli_secret.filter(|s| !s.is_empty()) {
        (
            ServeSecret::validate(raw).context("invalid --password")?,
            None,
        )
    } else if let Some(raw) = env_secret.filter(|s| !s.is_empty()) {
        (
            ServeSecret::validate(raw).context("invalid MEERAI_SERVE_SECRET")?,
            None,
        )
    } else if should_prompt {
        let raw = prompt_fn()?;
        if raw.is_empty() {
            (
                ServeSecret::validate(DEFAULT_SERVE_SECRET)?,
                Some(DEFAULT_SERVE_SECRET.to_string()),
            )
        } else {
            (ServeSecret::validate(raw)?, None)
        }
    } else {
        (
            ServeSecret::validate(DEFAULT_SERVE_SECRET)?,
            Some(DEFAULT_SERVE_SECRET.to_string()),
        )
    };

    Ok(ResolvedServeAuth {
        auth: ServeAuth::from_parts(Some(username), Some(secret)),
        default_secret,
    })
}

fn prompt_serve_secret() -> Result<String> {
    eprint!("Enter web password (min 8 chars, leave empty for default): ");
    io::stderr().flush()?;
    read_masked_line()
}

#[cfg(unix)]
fn read_masked_line() -> Result<String> {
    use std::process::{Command, Stdio};

    struct EchoGuard {
        saved: Option<String>,
    }

    impl Drop for EchoGuard {
        fn drop(&mut self) {
            let arg = self.saved.as_deref().unwrap_or("echo");
            let _ = Command::new("stty")
                .arg(arg)
                .stdin(Stdio::inherit())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    let saved = Command::new("stty")
        .arg("-g")
        .stdin(Stdio::inherit())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let status = Command::new("stty")
        .arg("-echo")
        .stdin(Stdio::inherit())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("failed to disable terminal echo with stty")?;
    if !status.success() {
        bail!("failed to disable terminal echo with stty");
    }
    let _guard = EchoGuard { saved };

    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .context("failed to read web secret from terminal")?;
    eprintln!();
    Ok(line.trim_end_matches(&['\r', '\n'][..]).to_string())
}

#[cfg(not(unix))]
fn read_masked_line() -> Result<String> {
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .context("failed to read web secret from terminal")?;
    Ok(line.trim_end_matches(&['\r', '\n'][..]).to_string())
}
