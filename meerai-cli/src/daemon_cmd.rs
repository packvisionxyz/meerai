use std::io::{self, IsTerminal, Read as _, Write as _};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::server_config::{
    CloudflareAccessConfig, ExposureMode, PublicOrigin, ServerAuthConfig, ServerAuthMode,
    ServerConfig, load_server_config, server_config_path,
};
use meerai_common::settings::{default_config_dir, default_data_dir};
use meerai_daemon::{
    BASIC_USERNAME, BearerToken, DEFAULT_SERVE_SECRET, DaemonRuntimeInfo, HubMountConfig,
    ServeAuth, ServeConfig, ServeSecret, StudioMountConfig, read_lock_status, start_server,
};
use meerai_engine::{
    HubBootConfig, SessionHost, StudioBootConfig, boot_hub_runtime, boot_studio_runtime,
};
use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
use meerai_hub::HubRuntimeConfig;
use meerai_providers::secrets::{
    KeychainBackend, NativeKeychainBackend, VaultMode, VaultSecretStore,
};

use crate::cli::{DaemonSecretAction, DaemonSecretCommand, DaemonSecretSlot, DaemonStartCommand};

const DAEMON_KEYCHAIN_SERVICE: &str = "meerai";
const DAEMON_KEYCHAIN_ACCOUNT: &str = "daemon-serve-secret";
const API_TOKEN_KEYCHAIN_ACCOUNT: &str = "daemon-api-token";
const REMOTE_API_TOKEN_KEYCHAIN_ACCOUNT: &str = "remote-api-token";
const CLOUDFLARED_TOKEN_KEYCHAIN_ACCOUNT: &str = "plugin-cloudflared-token";

#[derive(Debug, Default)]
pub(crate) struct ServerEnvOverrides {
    pub(crate) port: Option<u16>,
    pub(crate) bind_addr: Option<IpAddr>,
    pub(crate) exposure: Option<ExposureMode>,
    pub(crate) public_origins: Vec<PublicOrigin>,
    pub(crate) cors_allowed_origins: Vec<PublicOrigin>,
    pub(crate) username: Option<String>,
    pub(crate) secret: Option<String>,
    pub(crate) api_token: Option<String>,
    pub(crate) cf_team_domain: Option<String>,
    pub(crate) cf_audience: Option<String>,
    pub(crate) cf_allowed_emails: Vec<String>,
}

impl ServerEnvOverrides {
    fn from_process_env() -> Result<Self> {
        let port = match non_empty_env("MEERAI_SERVE_PORT") {
            Some(raw) => Some(
                raw.parse::<u16>()
                    .with_context(|| format!("invalid MEERAI_SERVE_PORT `{raw}`"))?,
            ),
            None => None,
        };
        let bind_addr = match non_empty_env("MEERAI_SERVE_BIND") {
            Some(raw) => Some(
                raw.parse::<IpAddr>()
                    .with_context(|| format!("invalid MEERAI_SERVE_BIND `{raw}`"))?,
            ),
            None => None,
        };
        let exposure = match non_empty_env("MEERAI_SERVE_EXPOSURE") {
            Some(raw) => Some(raw.parse::<ExposureMode>()?),
            None => None,
        };
        let public_origins = match non_empty_env("MEERAI_PUBLIC_ORIGINS") {
            Some(raw) => parse_comma_list(&raw)
                .into_iter()
                .map(|entry| PublicOrigin::parse(&entry))
                .collect::<Result<Vec<_>>>()?,
            None => Vec::new(),
        };
        let cors_allowed_origins = match non_empty_env("MEERAI_CORS_ALLOWED_ORIGINS") {
            Some(raw) => parse_comma_list(&raw)
                .into_iter()
                .map(|entry| PublicOrigin::parse(&entry))
                .collect::<Result<Vec<_>>>()?,
            None => Vec::new(),
        };
        let cf_allowed_emails = match non_empty_env("MEERAI_CF_ALLOWED_EMAILS") {
            Some(raw) => parse_comma_list(&raw),
            None => Vec::new(),
        };
        Ok(Self {
            port,
            bind_addr,
            exposure,
            public_origins,
            cors_allowed_origins,
            username: non_empty_env("MEERAI_SERVE_USER"),
            secret: non_empty_env("MEERAI_SERVE_SECRET"),
            api_token: non_empty_env("MEERAI_API_TOKEN"),
            cf_team_domain: non_empty_env("MEERAI_CF_TEAM_DOMAIN"),
            cf_audience: non_empty_env("MEERAI_CF_AUDIENCE"),
            cf_allowed_emails,
        })
    }
}

pub(crate) async fn run_daemon_start(
    daemon_cmd: DaemonStartCommand,
    agent_host: Arc<SessionHost>,
    opened_agent: Option<OpenedSession>,
    agent_paths: &RuntimePaths,
    cli_provider: Option<String>,
    cli_model: Option<String>,
) -> Result<()> {
    let config_dir = agent_paths.config_dir.clone().or_else(default_config_dir);
    let base_config = match config_dir.as_deref() {
        Some(dir) => load_server_config(dir)?.unwrap_or_default(),
        None => ServerConfig::default(),
    };
    let env = ServerEnvOverrides::from_process_env()?;
    let effective = resolve_effective_server_config(&daemon_cmd, base_config, &env)?;

    let keychain_secret =
        if daemon_cmd.password.is_none() && env.secret.is_none() && !daemon_cmd.auth {
            read_keychain_daemon_secret()
        } else {
            None
        };
    let bearer_token = match env
        .api_token
        .or_else(|| read_keychain_secret(API_TOKEN_KEYCHAIN_ACCOUNT))
    {
        Some(raw) => Some(BearerToken::from_raw(&raw).context("invalid API bearer token")?),
        None => None,
    };

    let resolved = resolve_serve_auth_for_exposure(
        &effective,
        daemon_cmd.username,
        daemon_cmd.password,
        env.username,
        env.secret,
        keychain_secret,
        bearer_token.is_some(),
        daemon_cmd.auth && io::stdin().is_terminal(),
        prompt_serve_secret,
    )?;

    let auth_mode = derive_auth_mode(&effective, &resolved.auth);
    let hub = boot_hub_runtime(HubBootConfig {
        paths: None,
        cli_provider: cli_provider.clone(),
        cli_model: cli_model.clone(),
        runtime: HubRuntimeConfig::default(),
    })
    .await?;
    let studio = boot_studio_runtime(StudioBootConfig {
        paths: None,
        cli_provider,
        cli_model,
    })
    .await?;

    let agent_vault_mode = Some(inspect_vault_mode(agent_paths));
    let hub_vault_mode = Some(inspect_vault_mode(&hub.profile.paths));
    let studio_vault_mode = Some(inspect_vault_mode(&studio.profile.paths));
    let runtime_info = Some(DaemonRuntimeInfo {
        config_dir: config_dir.as_ref().map(|p| p.display().to_string()),
        agent_data_dir: agent_paths
            .data_dir
            .clone()
            .or_else(default_data_dir)
            .map(|p| p.display().to_string()),
        hub_data_dir: hub
            .profile
            .paths
            .data_dir
            .as_ref()
            .map(|p| p.display().to_string()),
        studio_data_dir: studio
            .profile
            .paths
            .data_dir
            .as_ref()
            .map(|p| p.display().to_string()),
        agent_vault_mode,
        hub_vault_mode,
        studio_vault_mode,
    });

    let agent_registry = SessionRegistry::new();
    if let Some(opened_agent) = opened_agent {
        agent_registry.register_opened(opened_agent);
    }

    let bind_addr = effective.effective_bind_addr();
    let lock_dir = agent_paths.data_dir.clone().or_else(default_data_dir);

    let server = match start_server(
        ServeConfig {
            bind_addr,
            exposure: effective.exposure,
            public_origins: effective.public_origins.clone(),
            cors_allowed_origins: effective.cors_allowed_origins.clone(),
            auth: resolved.auth.clone(),
            bearer_token,
            auth_mode,
            cloudflare_access: effective.auth.cloudflare_access.clone(),
            cloudflare_certs_url_override: None,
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
            studio: Some(StudioMountConfig {
                engine: studio.engine.clone(),
                opener: Arc::clone(&studio.profile.host) as Arc<dyn SessionOpener>,
                registry: Arc::clone(&studio.registry),
            }),
            runtime_info,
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
            hub.engine.shutdown_wait().await;
            studio.registry.shutdown_all().await;
            studio.engine.shutdown_wait().await;
            return Err(err);
        }
    };

    println!("URL:      http://{}", server.addr);
    println!("Hub UI:   http://{}/hub", server.addr);
    println!("Exposure: {}", effective.exposure.as_str());
    if !effective.public_origins.is_empty() {
        let joined = effective
            .public_origins
            .iter()
            .map(PublicOrigin::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        println!("Origins:  {joined}");
    }
    match (&resolved.auth, &effective.auth.cloudflare_access) {
        (ServeAuth::None, Some(cf)) => {
            println!("Auth:     Cloudflare Access ({})", cf.team_domain);
        }
        (ServeAuth::None, None) => println!("Auth:     none (loopback only)"),
        (ServeAuth::Basic { username, .. }, Some(cf)) => {
            let user_label = username.as_deref().unwrap_or(BASIC_USERNAME);
            println!(
                "Auth:     Cloudflare Access ({}) or Basic/Cookie (username: {user_label})",
                cf.team_domain
            );
        }
        (ServeAuth::Basic { username, .. }, None) => {
            let user_label = username.as_deref().unwrap_or(BASIC_USERNAME);
            println!("Auth:     Basic/Cookie (username: {user_label})");
        }
    }
    if let Some(secret) = resolved.default_secret {
        println!("Password: {secret} (default)");
    }
    io::stdout().flush()?;

    wait_for_shutdown_signal().await?;

    agent_registry.shutdown_all().await;
    hub.registry.shutdown_all().await;
    hub.engine.shutdown_wait().await;
    studio.registry.shutdown_all().await;
    studio.engine.shutdown_wait().await;
    server.shutdown().await?;
    Ok(())
}

pub(crate) fn run_daemon_status(json: bool) -> Result<()> {
    let paths = RuntimePaths::resolve(RuntimeProfile::Agent);
    let lock_dir = paths.data_dir.or_else(default_data_dir);
    let config_dir = paths.config_dir.or_else(default_config_dir);
    let cfg_path = config_dir.as_deref().map(server_config_path);
    let status = lock_dir.as_deref().and_then(read_lock_status);

    let running = status.as_ref().is_some_and(|s| s.alive);
    if json {
        let payload = serde_json::json!({
            "running": running,
            "pid": status.as_ref().filter(|s| s.alive).map(|s| s.info.pid),
            "port": status.as_ref().filter(|s| s.alive).map(|s| s.info.port),
            "startedAtMs": status.as_ref().filter(|s| s.alive).map(|s| s.info.started_at_ms),
            "lockPath": status.as_ref().map(|s| s.path.display().to_string()),
            "configPath": cfg_path.as_ref().map(|p| p.display().to_string()),
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    match status {
        Some(s) if s.alive => {
            println!("Status: running");
            println!("PID:    {}", s.info.pid);
            println!("Port:   {}", s.info.port);
            println!("URL:    http://127.0.0.1:{}", s.info.port);
            println!("Lock:   {}", s.path.display());
        }
        Some(s) => {
            println!("Status: stopped (stale lock at {})", s.path.display());
        }
        None => {
            println!("Status: stopped");
        }
    }
    if let Some(path) = cfg_path {
        println!("Config: {}", path.display());
    }
    Ok(())
}

pub(crate) async fn run_daemon_stop() -> Result<()> {
    let paths = RuntimePaths::resolve(RuntimeProfile::Agent);
    let Some(lock_dir) = paths.data_dir.or_else(default_data_dir) else {
        println!("meerai daemon is not running");
        return Ok(());
    };
    let Some(status) = read_lock_status(&lock_dir) else {
        println!("meerai daemon is not running");
        return Ok(());
    };
    if !status.alive {
        println!("meerai daemon is not running");
        return Ok(());
    }

    #[cfg(unix)]
    {
        let pid_str = status.info.pid.to_string();
        let out = std::process::Command::new("kill")
            .args(["-TERM", &pid_str])
            .output()
            .context("failed to invoke kill -TERM")?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            bail!(
                "failed to signal meerai daemon (pid {pid_str}): {}",
                stderr.trim()
            );
        }

        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let still_alive = read_lock_status(&lock_dir).is_some_and(|s| s.alive);
            if !still_alive {
                println!("stopped meerai daemon (pid {pid_str})");
                return Ok(());
            }
        }
        bail!("timed out waiting for meerai daemon (pid {pid_str}) to exit");
    }

    #[cfg(not(unix))]
    {
        #[cfg(windows)]
        {
            let pid_str = status.info.pid.to_string();
            let out = std::process::Command::new("taskkill")
                .args(["/PID", &pid_str])
                .output()
                .context("failed to invoke taskkill")?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                bail!(
                    "failed to terminate meerai daemon (pid {pid_str}): {}",
                    stderr.trim()
                );
            }

            for _ in 0..50 {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let still_alive = read_lock_status(&lock_dir).is_some_and(|s| s.alive);
                if !still_alive {
                    println!("stopped meerai daemon (pid {pid_str})");
                    return Ok(());
                }
            }
            bail!("timed out waiting for meerai daemon (pid {pid_str}) to exit");
        }
        #[cfg(not(windows))]
        {
            bail!(
                "stopping a running daemon (pid {}) from CLI is not supported on this platform",
                status.info.pid
            );
        }
    }
}

fn inspect_vault_mode(paths: &RuntimePaths) -> String {
    let Ok(store) = paths.open_store() else {
        return "unavailable".to_string();
    };
    match VaultSecretStore::stored_mode(&store) {
        Ok(VaultMode::Uninitialized) => "uninitialized".to_string(),
        Ok(VaultMode::Keychain) => "keychain".to_string(),
        Ok(VaultMode::Passphrase) => "passphrase".to_string(),
        Err(_) => "unavailable".to_string(),
    }
}

fn read_keychain_daemon_secret() -> Option<String> {
    read_keychain_secret(DAEMON_KEYCHAIN_ACCOUNT)
}

fn read_keychain_secret(account: &str) -> Option<String> {
    let backend = NativeKeychainBackend::new();
    if !backend.is_available() {
        return None;
    }
    backend
        .get_secret(DAEMON_KEYCHAIN_SERVICE, account)
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
}

fn keychain_account_for_slot(slot: DaemonSecretSlot) -> &'static str {
    match slot {
        DaemonSecretSlot::ServeSecret => DAEMON_KEYCHAIN_ACCOUNT,
        DaemonSecretSlot::ApiToken => API_TOKEN_KEYCHAIN_ACCOUNT,
        DaemonSecretSlot::RemoteApiToken => REMOTE_API_TOKEN_KEYCHAIN_ACCOUNT,
        DaemonSecretSlot::CloudflaredToken => CLOUDFLARED_TOKEN_KEYCHAIN_ACCOUNT,
    }
}

fn validate_cloudflared_token(raw: &str) -> Result<String> {
    if raw.is_empty() {
        bail!("cloudflared tunnel token must not be empty");
    }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("cloudflared tunnel token must not contain whitespace or control characters");
    }
    Ok(raw.to_string())
}

pub(crate) fn run_daemon_secret(command: DaemonSecretCommand) -> Result<()> {
    let backend = NativeKeychainBackend::new();
    let account = keychain_account_for_slot(command.slot);
    match command.action {
        DaemonSecretAction::Status { json } => {
            let available = backend.is_available();
            let configured = if available {
                backend
                    .get_secret(DAEMON_KEYCHAIN_SERVICE, account)
                    .ok()
                    .flatten()
                    .is_some_and(|s| !s.is_empty())
            } else {
                false
            };
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "keychainAvailable": available,
                        "configured": configured,
                    }))?
                );
            } else {
                println!(
                    "Keychain:   {}",
                    if available {
                        "available"
                    } else {
                        "unavailable"
                    }
                );
                println!(
                    "Secret:     {}",
                    if configured {
                        "configured"
                    } else {
                        "not configured"
                    }
                );
            }
            Ok(())
        }
        DaemonSecretAction::Generate { print } => {
            if command.slot == DaemonSecretSlot::CloudflaredToken {
                bail!("daemon secret generate is only supported for the serve and api_token slots");
            }
            if !backend.is_available() {
                bail!("native OS keychain is not available");
            }
            let secret = ServeSecret::generate()?;
            backend.set_secret(DAEMON_KEYCHAIN_SERVICE, account, secret.expose())?;
            if print {
                println!("{}", secret.expose());
            } else {
                println!("stored generated secret in OS keychain for slot `{account}`");
            }
            Ok(())
        }
        DaemonSecretAction::SetStdin => {
            if !backend.is_available() {
                bail!("native OS keychain is not available");
            }
            let mut raw = String::new();
            io::stdin()
                .read_to_string(&mut raw)
                .context("failed to read secret from stdin")?;
            let line = raw
                .lines()
                .next()
                .unwrap_or("")
                .trim_end_matches(&['\r', '\n'][..]);
            match command.slot {
                DaemonSecretSlot::ServeSecret => {
                    let secret = ServeSecret::validate(line)?;
                    backend.set_secret(DAEMON_KEYCHAIN_SERVICE, account, secret.expose())?;
                    println!("stored daemon secret in OS keychain");
                }
                DaemonSecretSlot::ApiToken => {
                    let _ = BearerToken::from_raw(line)?;
                    backend.set_secret(DAEMON_KEYCHAIN_SERVICE, account, line)?;
                    println!("stored daemon API bearer token in OS keychain");
                }
                DaemonSecretSlot::RemoteApiToken => {
                    let _ = BearerToken::from_raw(line)?;
                    backend.set_secret(DAEMON_KEYCHAIN_SERVICE, account, line)?;
                    println!("stored remote API bearer token in OS keychain");
                }
                DaemonSecretSlot::CloudflaredToken => {
                    let token = validate_cloudflared_token(line)?;
                    backend.set_secret(DAEMON_KEYCHAIN_SERVICE, account, &token)?;
                    println!("stored cloudflared tunnel token in OS keychain");
                }
            }
            Ok(())
        }
        DaemonSecretAction::Get => {
            if !backend.is_available() {
                bail!("native OS keychain is not available");
            }
            let Some(secret) = backend
                .get_secret(DAEMON_KEYCHAIN_SERVICE, account)?
                .filter(|s| !s.is_empty())
            else {
                bail!("no secret stored in OS keychain for slot `{account}`");
            };
            println!("{secret}");
            Ok(())
        }
        DaemonSecretAction::Clear => {
            if !backend.is_available() {
                bail!("native OS keychain is not available");
            }
            backend.delete_secret(DAEMON_KEYCHAIN_SERVICE, account)?;
            println!("cleared secret from OS keychain");
            Ok(())
        }
    }
}

async fn wait_for_shutdown_signal() -> Result<()> {
    #[cfg(unix)]
    {
        let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .context("failed to listen for SIGTERM")?;
        tokio::select! {
            res = tokio::signal::ctrl_c() => {
                res.context("failed to listen for Ctrl-C")?;
            }
            _ = sigterm.recv() => {}
        }
        Ok(())
    }

    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c()
            .await
            .context("failed to listen for Ctrl-C")
    }
}

pub(crate) fn resolve_effective_server_config(
    daemon_cmd: &DaemonStartCommand,
    base: ServerConfig,
    env: &ServerEnvOverrides,
) -> Result<ServerConfig> {
    let port = daemon_cmd.port.or(env.port).unwrap_or(base.port);
    let exposure = daemon_cmd
        .exposure
        .or(env.exposure)
        .unwrap_or(base.exposure);
    let bind_addr = daemon_cmd
        .bind_addr
        .or(env.bind_addr)
        .or(base.bind_addr)
        .or(Some(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    let public_origins = if !daemon_cmd.public_origins.is_empty() {
        daemon_cmd.public_origins.clone()
    } else if !env.public_origins.is_empty() {
        env.public_origins.clone()
    } else {
        base.public_origins
    };
    let cors_allowed_origins = if !daemon_cmd.cors_allowed_origins.is_empty() {
        daemon_cmd.cors_allowed_origins.clone()
    } else if !env.cors_allowed_origins.is_empty() {
        env.cors_allowed_origins.clone()
    } else {
        base.cors_allowed_origins
    };

    let username = daemon_cmd
        .username
        .clone()
        .or_else(|| env.username.clone())
        .or(base.auth.username);

    let team_domain = daemon_cmd
        .cf_team_domain
        .clone()
        .or_else(|| env.cf_team_domain.clone())
        .or_else(|| {
            base.auth
                .cloudflare_access
                .as_ref()
                .map(|c| c.team_domain.clone())
        });
    let audience = daemon_cmd
        .cf_audience
        .clone()
        .or_else(|| env.cf_audience.clone())
        .or_else(|| {
            base.auth
                .cloudflare_access
                .as_ref()
                .map(|c| c.audience.clone())
        });
    let allowed_emails = if !daemon_cmd.cf_allowed_emails.is_empty() {
        daemon_cmd.cf_allowed_emails.clone()
    } else if !env.cf_allowed_emails.is_empty() {
        env.cf_allowed_emails.clone()
    } else {
        base.auth
            .cloudflare_access
            .as_ref()
            .map(|c| c.allowed_emails.clone())
            .unwrap_or_default()
    };

    let cloudflare_access = match (team_domain, audience) {
        (Some(team_domain), Some(audience)) => Some(CloudflareAccessConfig {
            team_domain,
            audience,
            allowed_emails,
        }),
        (None, None) => None,
        _ => {
            bail!("Cloudflare Access requires both team_domain and audience to be configured");
        }
    };

    let merged = ServerConfig {
        port,
        exposure,
        bind_addr,
        public_origins,
        cors_allowed_origins,
        auth: ServerAuthConfig {
            mode: base.auth.mode,
            username,
            cloudflare_access,
        },
        default_workspace: daemon_cmd.workspace.clone().or(base.default_workspace),
        autostart_server: base.autostart_server,
        launch_at_login: base.launch_at_login,
        quit_behavior: base.quit_behavior,
    };
    merged.validate()?;
    Ok(merged)
}

fn derive_auth_mode(config: &ServerConfig, auth: &ServeAuth) -> ServerAuthMode {
    match (config.auth.cloudflare_access.is_some(), auth.is_enabled()) {
        (true, true) => ServerAuthMode::CloudflareAccessOrSecret,
        (true, false) => ServerAuthMode::CloudflareAccess,
        (false, _) if config.auth.mode == ServerAuthMode::SessionCookie => {
            ServerAuthMode::SessionCookie
        }
        (false, _) => ServerAuthMode::Basic,
    }
}

#[derive(Debug)]
pub(crate) struct ResolvedServeAuth {
    pub(crate) auth: ServeAuth,
    pub(crate) default_secret: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn resolve_serve_auth_for_exposure<F>(
    config: &ServerConfig,
    cli_username: Option<String>,
    cli_secret: Option<String>,
    env_username: Option<String>,
    env_secret: Option<String>,
    keychain_secret: Option<String>,
    has_bearer_token: bool,
    should_prompt: bool,
    prompt_fn: F,
) -> Result<ResolvedServeAuth>
where
    F: FnOnce() -> Result<String>,
{
    let explicit_username = cli_username
        .or(env_username)
        .or_else(|| config.auth.username.clone());

    if config.exposure == ExposureMode::LocalOnly {
        return resolve_serve_auth_with(
            explicit_username,
            cli_secret,
            None,
            env_secret.or(keychain_secret),
            should_prompt,
            prompt_fn,
        );
    }

    let username = explicit_username
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| BASIC_USERNAME.to_string());

    let raw_secret = if let Some(raw) = cli_secret.filter(|s| !s.is_empty()) {
        Some((raw, "--password"))
    } else if let Some(raw) = env_secret.filter(|s| !s.is_empty()) {
        Some((raw, "MEERAI_SERVE_SECRET"))
    } else if let Some(raw) = keychain_secret.filter(|s| !s.is_empty()) {
        Some((raw, "OS keychain"))
    } else if should_prompt {
        let raw = prompt_fn()?;
        (!raw.is_empty()).then_some((raw, "prompt"))
    } else {
        None
    };

    if let Some((raw, source)) = raw_secret {
        let secret = ServeSecret::validate(raw).with_context(|| format!("invalid {source}"))?;
        if secret.expose() == DEFAULT_SERVE_SECRET {
            bail!(
                "refusing to use default secret `{DEFAULT_SERVE_SECRET}` under {} exposure",
                config.exposure.as_str()
            );
        }
        return Ok(ResolvedServeAuth {
            auth: ServeAuth::from_parts(Some(username), Some(secret)),
            default_secret: None,
        });
    }

    if has_bearer_token {
        return Ok(ResolvedServeAuth {
            auth: ServeAuth::None,
            default_secret: None,
        });
    }

    if config.auth.cloudflare_access.is_some()
        && matches!(
            config.auth.mode,
            ServerAuthMode::CloudflareAccess
                | ServerAuthMode::CloudflareAccessOrSecret
                | ServerAuthMode::Basic
        )
    {
        return Ok(ResolvedServeAuth {
            auth: ServeAuth::None,
            default_secret: None,
        });
    }

    bail!(
        "{} exposure requires --password, MEERAI_SERVE_SECRET, MEERAI_API_TOKEN / api_token slot, or Cloudflare Access configuration",
        config.exposure.as_str()
    );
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

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn parse_comma_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn prompt_serve_secret() -> Result<String> {
    eprint!("Enter daemon password (min 8 chars, leave empty for default): ");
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
        .context("failed to read daemon secret from terminal")?;
    eprintln!();
    Ok(line.trim_end_matches(&['\r', '\n'][..]).to_string())
}

#[cfg(not(unix))]
fn read_masked_line() -> Result<String> {
    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .context("failed to read daemon secret from terminal")?;
    Ok(line.trim_end_matches(&['\r', '\n'][..]).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_overrides_env_overrides_server_config() {
        let base = ServerConfig {
            port: 28861,
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://base.example.com").unwrap()],
            auth: ServerAuthConfig {
                mode: ServerAuthMode::Basic,
                username: Some("base-user".to_string()),
                cloudflare_access: None,
            },
            ..ServerConfig::default()
        };
        let env = ServerEnvOverrides {
            port: Some(28862),
            public_origins: vec![PublicOrigin::parse("https://env.example.com").unwrap()],
            cors_allowed_origins: vec![PublicOrigin::parse("https://remote.example.com").unwrap()],
            username: Some("env-user".to_string()),
            ..ServerEnvOverrides::default()
        };
        let cli = DaemonStartCommand {
            port: Some(28863),
            ..DaemonStartCommand::default()
        };

        let merged = resolve_effective_server_config(&cli, base, &env).unwrap();
        assert_eq!(merged.port, 28863);
        assert_eq!(merged.exposure, ExposureMode::LocalTunnel);
        assert_eq!(
            merged.public_origins,
            vec![PublicOrigin::parse("https://env.example.com").unwrap()]
        );
        assert_eq!(
            merged.cors_allowed_origins,
            vec![PublicOrigin::parse("https://remote.example.com").unwrap()]
        );
        assert_eq!(merged.auth.username.as_deref(), Some("env-user"));
    }

    #[test]
    fn remote_exposure_rejects_missing_or_default_secret_unless_cloudflare_configured() {
        let tunnel_cfg = ServerConfig {
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            ..ServerConfig::default()
        };

        assert!(
            resolve_serve_auth_for_exposure(
                &tunnel_cfg,
                None,
                None,
                None,
                None,
                None,
                false,
                false,
                || unreachable!(),
            )
            .is_err()
        );

        let with_bearer_only = resolve_serve_auth_for_exposure(
            &tunnel_cfg,
            None,
            None,
            None,
            None,
            None,
            true,
            false,
            || unreachable!(),
        )
        .unwrap();
        assert!(!with_bearer_only.auth.is_enabled());

        assert!(
            resolve_serve_auth_for_exposure(
                &tunnel_cfg,
                None,
                Some(DEFAULT_SERVE_SECRET.to_string()),
                None,
                None,
                None,
                false,
                false,
                || unreachable!(),
            )
            .is_err()
        );

        assert!(
            resolve_serve_auth_for_exposure(
                &tunnel_cfg,
                None,
                None,
                None,
                None,
                Some(DEFAULT_SERVE_SECRET.to_string()),
                false,
                false,
                || unreachable!(),
            )
            .is_err()
        );

        let with_keychain = resolve_serve_auth_for_exposure(
            &tunnel_cfg,
            None,
            None,
            None,
            None,
            Some("keychain-strong-secret".to_string()),
            false,
            false,
            || unreachable!(),
        )
        .unwrap();
        assert!(with_keychain.auth.is_enabled());
        assert_eq!(with_keychain.default_secret, None);

        let with_strong = resolve_serve_auth_for_exposure(
            &tunnel_cfg,
            None,
            Some("strong-secret-value".to_string()),
            None,
            None,
            None,
            false,
            false,
            || unreachable!(),
        )
        .unwrap();
        assert!(with_strong.auth.is_enabled());
        assert_eq!(with_strong.default_secret, None);

        let cf_cfg = ServerConfig {
            auth: ServerAuthConfig {
                mode: ServerAuthMode::CloudflareAccess,
                username: None,
                cloudflare_access: Some(CloudflareAccessConfig {
                    team_domain: "team.cloudflareaccess.com".to_string(),
                    audience: "aud-1".to_string(),
                    allowed_emails: Vec::new(),
                }),
            },
            ..tunnel_cfg
        };
        let cf_only = resolve_serve_auth_for_exposure(
            &cf_cfg,
            None,
            None,
            None,
            None,
            None,
            false,
            false,
            || unreachable!(),
        )
        .unwrap();
        assert!(!cf_only.auth.is_enabled());
    }

    #[test]
    fn api_token_slot_parses_and_maps_to_keychain_account() {
        let slot: DaemonSecretSlot = "api_token".parse().unwrap();
        assert_eq!(slot, DaemonSecretSlot::ApiToken);
        assert_eq!(keychain_account_for_slot(slot), API_TOKEN_KEYCHAIN_ACCOUNT);
    }
}
