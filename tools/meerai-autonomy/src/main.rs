use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;

use meerai_autonomy::{
    AutonomyConfig, AutonomyError, AutonomyPaths, AutonomySupervisor, DEFAULT_MCP_PORT,
    DEFAULT_PROTECTED_PATHS, DEFAULT_WEB_PORT, Result, SecretToken, UpgradeManifest,
    validate_worktree,
};

enum CliCommand {
    Help,
    Version,
    Run(Box<RunArgs>),
    CheckPaths {
        worktree: PathBuf,
        base_ref: Option<String>,
    },
    Status {
        home: PathBuf,
    },
}

struct RunArgs {
    worktree: PathBuf,
    home: PathBuf,
    orchestrator: Option<String>,
    base_ref: Option<String>,
    web_port: u16,
    mcp_port: u16,
    initial_bin: Option<PathBuf>,
    max_rollbacks: Option<u32>,
    max_daily_spend: Option<f64>,
    initial_wake: bool,
}

fn help_text() -> &'static str {
    "meerai-autonomy - development-only external supervisor for Hub mode

Usage:
  meerai-autonomy run --worktree <PATH> --home <PATH> [OPTIONS]
  meerai-autonomy check-paths --worktree <PATH> [--base-ref <REF>]
  meerai-autonomy status --home <PATH>
  meerai-autonomy -h | --help
  meerai-autonomy -V | --version

Run options:
  --orchestrator <ID>      Hub orchestrator agent ID (auto-discovered if omitted)
  --base-ref <REF>         Optional git base ref for protected-path diff (defaults to startup HEAD)
  --port <PORT>            Loopback port for meerai web (default: 28960)
  --mcp-port <PORT>        Loopback port for MCP control HTTP server (default: 28961)
  --initial-bin <PATH>     Seed or auto-refresh meerai.current when missing or newer
  --max-rollbacks <N>      Consecutive rollbacks before circuit breaker trips (default: 3)
  --max-daily-spend <USD>  UTC daily spend cap in USD before circuit breaker trips
  --initial-wake           Trigger the Orchestrator automatically after initial boot health check
  --no-initial-wake        Stay idle on initial boot (default)

Environment:
  MEERAI_AUTONOMY_SERVE_USER    Basic auth username (default: meerai)
  MEERAI_AUTONOMY_SERVE_SECRET  Basic auth password (generated if unset)
  MEERAI_AUTONOMY_BEARER_TOKEN  MCP HTTP Bearer token (generated if unset)
  MEERAI_VAULT_PASSPHRASE       Optional Agent vault passphrase forwarded to child
  MEERAI_HUB_VAULT_PASSPHRASE   Optional Hub vault passphrase forwarded to child"
}

fn take_value(flag: &str, iter: &mut impl Iterator<Item = String>) -> Result<String> {
    iter.next()
        .ok_or_else(|| AutonomyError::Config(format!("missing value for {flag}")))
}

fn parse_u16_flag(flag: &str, raw: &str) -> Result<u16> {
    raw.trim()
        .parse::<u16>()
        .map_err(|_| AutonomyError::Config(format!("invalid port for {flag}: {raw}")))
}

fn parse_optional_ref(raw: String) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn parse_args<I>(args: I) -> Result<CliCommand>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let Some(first) = iter.next() else {
        return Ok(CliCommand::Help);
    };
    match first.as_str() {
        "-h" | "--help" => Ok(CliCommand::Help),
        "-V" | "--version" => Ok(CliCommand::Version),
        "check-paths" => {
            let mut worktree: Option<PathBuf> = None;
            let mut base_ref: Option<String> = None;
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--worktree" => {
                        worktree = Some(PathBuf::from(take_value("--worktree", &mut iter)?))
                    }
                    "--base-ref" => {
                        base_ref = parse_optional_ref(take_value("--base-ref", &mut iter)?)
                    }
                    other => {
                        return Err(AutonomyError::Config(format!(
                            "unknown argument for check-paths: {other}"
                        )));
                    }
                }
            }
            let worktree = worktree.ok_or_else(|| {
                AutonomyError::Config("check-paths requires --worktree <PATH>".to_string())
            })?;
            Ok(CliCommand::CheckPaths { worktree, base_ref })
        }
        "status" => {
            let mut home: Option<PathBuf> = None;
            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--home" => home = Some(PathBuf::from(take_value("--home", &mut iter)?)),
                    other => {
                        return Err(AutonomyError::Config(format!(
                            "unknown argument for status: {other}"
                        )));
                    }
                }
            }
            let home = home.ok_or_else(|| {
                AutonomyError::Config("status requires --home <PATH>".to_string())
            })?;
            Ok(CliCommand::Status { home })
        }
        "run" => {
            let mut worktree: Option<PathBuf> = None;
            let mut home: Option<PathBuf> = None;
            let mut orchestrator: Option<String> = None;
            let mut base_ref: Option<String> = None;
            let mut web_port = DEFAULT_WEB_PORT;
            let mut mcp_port = DEFAULT_MCP_PORT;
            let mut initial_bin: Option<PathBuf> = None;
            let mut max_rollbacks: Option<u32> = None;
            let mut max_daily_spend: Option<f64> = None;
            let mut initial_wake = false;

            while let Some(arg) = iter.next() {
                match arg.as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--worktree" => {
                        worktree = Some(PathBuf::from(take_value("--worktree", &mut iter)?))
                    }
                    "--home" => home = Some(PathBuf::from(take_value("--home", &mut iter)?)),
                    "--orchestrator" => {
                        orchestrator = Some(take_value("--orchestrator", &mut iter)?)
                    }
                    "--base-ref" => {
                        base_ref = parse_optional_ref(take_value("--base-ref", &mut iter)?)
                    }
                    "--port" => {
                        let raw = take_value("--port", &mut iter)?;
                        web_port = parse_u16_flag("--port", &raw)?;
                    }
                    "--mcp-port" => {
                        let raw = take_value("--mcp-port", &mut iter)?;
                        mcp_port = parse_u16_flag("--mcp-port", &raw)?;
                    }
                    "--initial-bin" => {
                        initial_bin = Some(PathBuf::from(take_value("--initial-bin", &mut iter)?));
                    }
                    "--max-rollbacks" => {
                        let raw = take_value("--max-rollbacks", &mut iter)?;
                        let parsed = raw.trim().parse::<u32>().map_err(|_| {
                            AutonomyError::Config(format!("invalid --max-rollbacks: {raw}"))
                        })?;
                        max_rollbacks = Some(parsed);
                    }
                    "--max-daily-spend" => {
                        let raw = take_value("--max-daily-spend", &mut iter)?;
                        let parsed = raw.trim().parse::<f64>().map_err(|_| {
                            AutonomyError::Config(format!("invalid --max-daily-spend: {raw}"))
                        })?;
                        max_daily_spend = Some(parsed);
                    }
                    "--initial-wake" => initial_wake = true,
                    "--no-initial-wake" => initial_wake = false,
                    other => {
                        return Err(AutonomyError::Config(format!(
                            "unknown argument for run: {other}"
                        )));
                    }
                }
            }

            let worktree = worktree.ok_or_else(|| {
                AutonomyError::Config("run requires --worktree <PATH>".to_string())
            })?;
            let home = home
                .ok_or_else(|| AutonomyError::Config("run requires --home <PATH>".to_string()))?;

            Ok(CliCommand::Run(Box::new(RunArgs {
                worktree,
                home,
                orchestrator,
                base_ref,
                web_port,
                mcp_port,
                initial_bin,
                max_rollbacks,
                max_daily_spend,
                initial_wake,
            })))
        }
        other => Err(AutonomyError::Config(format!(
            "unknown subcommand '{other}'; run with --help"
        ))),
    }
}

fn env_secret(name: &str) -> Result<Option<SecretToken>> {
    match std::env::var(name) {
        Ok(val) if !val.trim().is_empty() => Ok(Some(SecretToken::validate(val)?)),
        _ => Ok(None),
    }
}

async fn run_cli(cmd: CliCommand) -> Result<()> {
    match cmd {
        CliCommand::Help => {
            println!("{}", help_text());
            Ok(())
        }
        CliCommand::Version => {
            println!("meerai-autonomy {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliCommand::CheckPaths { worktree, base_ref } => {
            let patterns: Vec<String> = DEFAULT_PROTECTED_PATHS
                .iter()
                .map(|p| (*p).to_string())
                .collect();
            let snap = validate_worktree(&worktree, base_ref.as_deref(), &patterns).await?;
            println!("worktree OK: branch={} sha={}", snap.branch, snap.head_sha);
            Ok(())
        }
        CliCommand::Status { home } => {
            let paths = AutonomyPaths::new(home);
            let manifest = UpgradeManifest::load_or_default(&paths.manifest_path(), None)?;
            let json = serde_json::to_string_pretty(&manifest)?;
            println!("{json}");
            Ok(())
        }
        CliCommand::Run(args) => {
            let mut config = AutonomyConfig::try_new(args.worktree, args.home, args.orchestrator)?;
            config.base_ref = args.base_ref;
            config.web_port = args.web_port;
            config.mcp_bind = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), args.mcp_port);
            config.initial_binary = args.initial_bin;
            if let Some(rollbacks) = args.max_rollbacks {
                config.max_consecutive_rollbacks = rollbacks;
            }
            config.max_daily_spend_usd = args.max_daily_spend;
            config.wake_on_initial_boot = args.initial_wake;

            if let Ok(user) = std::env::var("MEERAI_AUTONOMY_SERVE_USER")
                && !user.trim().is_empty()
            {
                config.serve_user = user.trim().to_string();
            }
            if let Some(secret) = env_secret("MEERAI_AUTONOMY_SERVE_SECRET")? {
                config.serve_secret = secret;
            }
            if let Some(token) = env_secret("MEERAI_AUTONOMY_BEARER_TOKEN")? {
                config.mcp_bearer_token = token;
            }
            config.agent_vault_passphrase = env_secret("MEERAI_VAULT_PASSPHRASE")?;
            config.hub_vault_passphrase = env_secret("MEERAI_HUB_VAULT_PASSPHRASE")?;

            let supervisor = AutonomySupervisor::new(config.clone())?;
            let orch_label = config.orchestrator_id.as_deref().unwrap_or("auto-discover");
            println!("Autonomy Home: {}", config.autonomy_home.display());
            println!("Worktree:      {}", config.worktree.display());
            println!("Orchestrator:  {orch_label}");
            println!("Hub URL:       http://127.0.0.1:{}/hub", config.web_port);
            println!("MCP URL:       http://{}/mcp", config.mcp_bind);
            println!("Auth user:     {}", config.serve_user);
            println!("Auth password: {}", config.serve_secret.expose());

            supervisor
                .run_until_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cmd = match parse_args(std::env::args().skip(1)) {
        Ok(cmd) => cmd,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::FAILURE;
        }
    };
    match run_cli(cmd).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_run_check_paths_and_status_commands() {
        let parsed = parse_args(vec![
            "run".into(),
            "--worktree".into(),
            "/tmp/wt".into(),
            "--home".into(),
            "/tmp/home".into(),
            "--orchestrator".into(),
            "orch-1".into(),
            "--port".into(),
            "29000".into(),
            "--mcp-port".into(),
            "29001".into(),
            "--max-rollbacks".into(),
            "5".into(),
            "--max-daily-spend".into(),
            "12.5".into(),
            "--initial-wake".into(),
        ])
        .unwrap();

        match parsed {
            CliCommand::Run(run) => {
                assert_eq!(run.worktree, PathBuf::from("/tmp/wt"));
                assert_eq!(run.home, PathBuf::from("/tmp/home"));
                assert_eq!(run.orchestrator.as_deref(), Some("orch-1"));
                assert_eq!(run.base_ref, None);
                assert_eq!(run.web_port, 29000);
                assert_eq!(run.mcp_port, 29001);
                assert_eq!(run.max_rollbacks, Some(5));
                assert_eq!(run.max_daily_spend, Some(12.5));
                assert!(run.initial_wake);
            }
            _ => panic!("expected Run command"),
        }

        let no_orch = parse_args(vec![
            "run".into(),
            "--worktree".into(),
            "/tmp/wt".into(),
            "--home".into(),
            "/tmp/home".into(),
            "--base-ref".into(),
            "main".into(),
        ])
        .unwrap();
        match no_orch {
            CliCommand::Run(run) => {
                assert_eq!(run.orchestrator, None);
                assert_eq!(run.base_ref.as_deref(), Some("main"));
                assert!(!run.initial_wake);
            }
            _ => panic!("expected Run command"),
        }

        match parse_args(vec![
            "check-paths".into(),
            "--worktree".into(),
            "/tmp/wt".into(),
        ])
        .unwrap()
        {
            CliCommand::CheckPaths { base_ref, .. } => assert_eq!(base_ref, None),
            _ => panic!("expected CheckPaths command"),
        }
        match parse_args(vec![
            "check-paths".into(),
            "--worktree".into(),
            "/tmp/wt".into(),
            "--base-ref".into(),
            "origin/main".into(),
        ])
        .unwrap()
        {
            CliCommand::CheckPaths { base_ref, .. } => {
                assert_eq!(base_ref.as_deref(), Some("origin/main"));
            }
            _ => panic!("expected CheckPaths command"),
        }
        assert!(matches!(
            parse_args(vec!["status".into(), "--home".into(), "/tmp/home".into()]).unwrap(),
            CliCommand::Status { .. }
        ));
    }
}
