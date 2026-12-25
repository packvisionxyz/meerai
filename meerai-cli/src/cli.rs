use std::net::IpAddr;
use std::path::PathBuf;
use std::str::FromStr;

use anyhow::{Result, bail};
use meerai_common::profile::RuntimeProfile;
use meerai_common::server_config::{ExposureMode, PublicOrigin};

struct HelpRow {
    usage: &'static str,
    description: &'static str,
}

const COMMANDS: &[HelpRow] = &[
    HelpRow {
        usage: "acp doctor",
        description: "Connect to the agy ACP adapter, print capabilities, exit",
    },
    HelpRow {
        usage: "auth [--hub|--studio] list",
        description: "Show credentials across the encrypted vault, config, and env",
    },
    HelpRow {
        usage: "auth [--hub|--studio] login <provider> [key] [--chatgpt]",
        description: "Save an API key, or sign in with a ChatGPT plan, in {auth_path}",
    },
    HelpRow {
        usage: "auth [--hub|--studio] logout <provider>",
        description: "Remove stored credentials for one provider",
    },
    HelpRow {
        usage: "auth [--hub|--studio] reset-vault [--yes]",
        description: "Delete every saved credential, reinitialize the vault, and require login",
    },
    HelpRow {
        usage: "config [--hub|--studio] export",
        description: "Print stored user settings as YAML without resolving environment references",
    },
    HelpRow {
        usage: "config [--hub|--studio] import <PATH>",
        description: "Replace stored user settings from YAML; API keys must be environment references",
    },
    HelpRow {
        usage: "config [--hub|--studio] import-wireguard <PATH> [--replace]",
        description: "Import a WireGuard .conf into the profile vault and print the client public key",
    },
    HelpRow {
        usage: "config [--hub|--studio] remove-wireguard --yes",
        description: "Delete the WireGuard configuration from the profile vault",
    },
    HelpRow {
        usage: "sessions list",
        description: "List saved sessions: id, updated ms, bytes, title/model",
    },
    HelpRow {
        usage: "sessions rm <ID>",
        description: "Delete one session",
    },
    HelpRow {
        usage: "sessions rm --all",
        description: "Delete every saved session",
    },
    HelpRow {
        usage: "sessions prune [--days N] [--keep N]",
        description: "Delete sessions older than N days (default 30), keeping the newest N (default 0)",
    },
    HelpRow {
        usage: "sessions fork <ID> [--turn <TURN_ID>]",
        description: "Fork a session at a closed turn (default: latest closed turn)",
    },
    HelpRow {
        usage: "sessions export <ID> [--jsonl]",
        description: "Print every stored session event as JSONL",
    },
    HelpRow {
        usage: "memory [list] [query] [--project PATH]",
        description: "List project memories or search them with FTS5",
    },
    HelpRow {
        usage: "memory save <kind> <title> [body] [--pin]",
        description: "Store a project memory (decision, progress, fact, convention)",
    },
    HelpRow {
        usage: "memory delete <id> | memory pin <id> [--off]",
        description: "Delete or pin a project memory",
    },
    HelpRow {
        usage: "memory compact [--project PATH] [--all]",
        description: "Deduplicate and compact stored project memories",
    },
    HelpRow {
        usage: "routes [list] | routes set <task> <provider::model> [max_cost] [max_tokens] [concurrency]",
        description: "List or edit task-type model routes",
    },
    HelpRow {
        usage: "routes clear <task>",
        description: "Remove a task-type model route",
    },
    HelpRow {
        usage: "pack [list] | pack add <path|git-url> [--rev <rev>]",
        description: "List packs or install one from a local path or Git repository",
    },
    HelpRow {
        usage: "pack enable|disable|trust|untrust <id>",
        description: "Change a pack's enabled and trusted state",
    },
    HelpRow {
        usage: "pack pin <id> <rev> | pack remove <id>",
        description: "Pin a pack revision or remove a pack",
    },
    HelpRow {
        usage: "hooks status",
        description: "Show hook settings and project trust state",
    },
    HelpRow {
        usage: "hooks trust",
        description: "Trust project hooks for this repository",
    },
    HelpRow {
        usage: "hooks untrust",
        description: "Revoke project hook trust for this repository",
    },
    HelpRow {
        usage: "hooks verify [--command CMD] [--reset-baseline]",
        description: "Install a Stop hook with a failure baseline",
    },
    HelpRow {
        usage: "tui",
        description: "Launch the terminal UI (the default when no command is given)",
    },
    HelpRow {
        usage: "daemon [start] [--port N] [--exposure MODE] [--public-origin URL] [--workspace DIR]",
        description: "Run the headless Agent + Hub daemon using host server.yml defaults",
    },
    HelpRow {
        usage: "daemon status [--json] | daemon stop | daemon config [--json]",
        description: "Inspect status, stop the running daemon, or print host server.yml",
    },
    HelpRow {
        usage: "daemon secret [status [--json] | generate [--print] | set --stdin | get | clear] [--slot SLOT]",
        description: "Manage daemon and plugin secrets in the OS keychain",
    },
    HelpRow {
        usage: "studio projects [--json]",
        description: "List registered Studio projects",
    },
    HelpRow {
        usage: "studio reindex <PROJECT_ID>",
        description: "Reindex assets and dependency edges for a Studio project",
    },
    HelpRow {
        usage: "studio validate <PROJECT_ID>",
        description: "Reindex and fail if any Studio asset has parse errors",
    },
    HelpRow {
        usage: "studio eval <PROJECT_ID> --suite <PATH> [--fail-below <PCT>]",
        description: "Run an eval suite headlessly and optionally enforce a pass threshold",
    },
];

const TUI_COMMANDS: &[HelpRow] = &[
    HelpRow {
        usage: "/context",
        description: "Inspect the context breakdown and token headroom",
    },
    HelpRow {
        usage: "/memory [query] | /remember <note>",
        description: "List, search, or save project memories",
    },
    HelpRow {
        usage: "/routing [set <task> <provider::model>]",
        description: "List or edit task-type model routes",
    },
    HelpRow {
        usage: "/packs | /pack <verb> <id>",
        description: "Inspect packs or change their enabled and trusted state",
    },
    HelpRow {
        usage: "/subagent <agent> <task> | /subagent cancel <item>",
        description: "Spawn or cancel a manual subagent",
    },
    HelpRow {
        usage: "/definitions",
        description: "Show discovered agents and skills",
    },
    HelpRow {
        usage: "/agent <id>",
        description: "Apply an agent by id (or mention @agent/<id>)",
    },
    HelpRow {
        usage: "/skill <id>",
        description: "Apply a skill by id (or mention @skill/<id>)",
    },
];

const OPTIONS: &[HelpRow] = &[
    HelpRow {
        usage: "-p, --provider <PROVIDER>",
        description: "Provider id (env: MEERAI_PROVIDER)",
    },
    HelpRow {
        usage: "-m, --model <MODEL>",
        description: "Model id (env: MEERAI_MODEL)",
    },
    HelpRow {
        usage: "--system <PROMPT>",
        description: "Additional system instructions",
    },
    HelpRow {
        usage: "--prompt, --print <TEXT>",
        description: "Run one headless turn (no TUI)",
    },
    HelpRow {
        usage: "--continue",
        description: "Resume the most recent session (TUI or headless)",
    },
    HelpRow {
        usage: "--resume <ID>",
        description: "Resume a session by id (TUI or headless)",
    },
    HelpRow {
        usage: "--fork <ID>",
        description: "Fork a session from its latest closed turn and open it",
    },
    HelpRow {
        usage: "--json",
        description: "Print one NDJSON AgentEvent per line (with --prompt)",
    },
    HelpRow {
        usage: "--mode <MODE>",
        description: "Approval mode: plan, ask, auto",
    },
    HelpRow {
        usage: "--service-tier <TIER>",
        description: "Inference service tier: standard, flex (env: MEERAI_SERVICE_TIER)",
    },
    HelpRow {
        usage: "--acp",
        description: "Use the external ACP agent (agy) instead of the built-in harness",
    },
    HelpRow {
        usage: "--agent <ID>",
        description: "Apply a markdown agent by id",
    },
    HelpRow {
        usage: "--skill <ID>",
        description: "Apply a markdown skill by id (repeatable)",
    },
    HelpRow {
        usage: "--add-dir <PATH>",
        description: "Grant read access to an external directory (repeatable)",
    },
    HelpRow {
        usage: "--add-dir-rw <PATH>",
        description: "Grant read/write access to an external directory (repeatable)",
    },
    HelpRow {
        usage: "--env-file <PATH>",
        description: "Load variables from PATH (no implicit .env loading)",
    },
    HelpRow {
        usage: "-h, --help",
        description: "Show this help message",
    },
    HelpRow {
        usage: "-V, --version",
        description: "Print version and exit",
    },
];

fn help_section(title: &str, rows: &[HelpRow], auth_path: &str) -> String {
    let width = rows
        .iter()
        .map(|row| row.usage.chars().count())
        .max()
        .unwrap_or(0);
    let mut out = format!("{title}:\n");
    for row in rows {
        let description = row.description.replace("{auth_path}", auth_path);
        out.push_str(&format!("  {:<width$}  {description}\n", row.usage));
    }
    out
}

pub(crate) fn help_text() -> String {
    let auth_path = meerai_common::settings::default_data_dir()
        .map(|dir| dir.join("meerai.db"))
        .map(|path| meerai_core::env::display_path(&path))
        .unwrap_or_else(|| "meerai.db".to_string());
    let mut text = String::from(
        "Usage:\n  \
    meerai [-p|--provider <PROVIDER>] [-m|--model <MODEL>] [--system <INSTRUCTIONS>]\n          \
    [--mode <plan|ask|auto>] [--continue | --resume <ID> | --fork <ID>] [--env-file <PATH>]\n          \
    [--acp] [--agent <ID>] [--skill <ID>]... [--add-dir <PATH>]... [--add-dir-rw <PATH>]... [-h|--help] [-V|--version]\n  \
    meerai --prompt <TEXT> [--json] [--acp] [--continue | --resume <ID> | --fork <ID>] [--mode <MODE>]\n          \
    [--agent <ID>] [--skill <ID>]...\n  \
    meerai acp doctor\n  \
    meerai auth [--hub] <list|login|logout|reset-vault>\n  \
    meerai config [--hub] export\n  \
    meerai config [--hub] import <PATH>\n  \
    meerai config [--hub] import-wireguard <PATH> [--replace]\n  \
    meerai config [--hub] remove-wireguard --yes\n  \
    meerai sessions <list|rm|prune|fork>\n  \
    meerai hooks <trust|untrust|status|verify>\n  \
    meerai tui\n  \
    meerai daemon [start] [--port <PORT>] [--user <NAME>] [--password <PASS>] [--auth] [--continue | --resume <ID> | --fork <ID>]\n\n",
    );
    text.push_str(&help_section("Commands", COMMANDS, &auth_path));
    text.push('\n');
    text.push_str(&help_section("TUI commands", TUI_COMMANDS, &auth_path));
    text.push('\n');
    text.push_str(&help_section("Options", OPTIONS, &auth_path));
    text.trim_end().to_string()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AuthCommand {
    List,
    Login {
        provider: String,
        key: Option<String>,
        chatgpt: bool,
    },
    Logout {
        provider: String,
    },
    ResetVault {
        yes: bool,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ConfigCommand {
    Export,
    Import(PathBuf),
    ImportWireGuard {
        path: PathBuf,
        mode: WireGuardImport,
    },
    RemoveWireGuard,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WireGuardImport {
    Create,
    Replace,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SessionTarget {
    Id(String),
    All,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SessionsCommand {
    List,
    Remove { target: SessionTarget },
    Prune { days: u64, keep: usize },
    Fork { id: String, turn: Option<String> },
    Export { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MemoryCommand {
    List {
        project: Option<String>,
        query: Option<String>,
    },
    Save {
        project: Option<String>,
        kind: String,
        title: String,
        body: Option<String>,
        pinned: bool,
    },
    Delete {
        project: Option<String>,
        id: String,
    },
    Pin {
        project: Option<String>,
        id: String,
        pinned: bool,
    },
    Compact {
        project: Option<String>,
        include_pinned: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RoutesCommand {
    List,
    Set {
        task: String,
        spec: String,
        effort: Option<String>,
        max_cost_usd: Option<f64>,
        max_tokens_per_turn: Option<u64>,
        max_concurrency: Option<usize>,
    },
    Clear {
        task: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PackCommand {
    List,
    Add { source: String, rev: Option<String> },
    SetEnabled { id: String, enabled: bool },
    SetTrusted { id: String, trusted: bool },
    Pin { id: String, rev: String },
    Remove { id: String },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HooksCommand {
    Trust,
    Untrust,
    Status,
    Verify {
        command: Option<String>,
        reset_baseline: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AcpCommand {
    Doctor,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct DaemonStartCommand {
    pub(crate) port: Option<u16>,
    pub(crate) bind_addr: Option<IpAddr>,
    pub(crate) exposure: Option<ExposureMode>,
    pub(crate) public_origins: Vec<PublicOrigin>,
    pub(crate) cors_allowed_origins: Vec<PublicOrigin>,
    pub(crate) username: Option<String>,
    pub(crate) password: Option<String>,
    pub(crate) auth: bool,
    pub(crate) cf_team_domain: Option<String>,
    pub(crate) cf_audience: Option<String>,
    pub(crate) cf_allowed_emails: Vec<String>,
    pub(crate) workspace: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum DaemonSecretSlot {
    #[default]
    ServeSecret,
    ApiToken,
    RemoteApiToken,
    CloudflaredToken,
}

impl FromStr for DaemonSecretSlot {
    type Err = anyhow::Error;

    fn from_str(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "serve" | "daemon-serve-secret" | "daemon_serve_secret" => Ok(Self::ServeSecret),
            "api_token" | "api-token" | "bearer" | "daemon-api-token" | "daemon_api_token" => {
                Ok(Self::ApiToken)
            }
            "remote_api_token" | "remote-api-token" | "daemon-remote-api-token" => {
                Ok(Self::RemoteApiToken)
            }
            "cloudflared_token" | "cloudflared-token" | "plugin-cloudflared-token" => {
                Ok(Self::CloudflaredToken)
            }
            other => {
                bail!(
                    "invalid secret slot `{other}`; expected `serve`, `api_token`, `remote_api_token`, or `cloudflared_token`"
                )
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DaemonSecretAction {
    Status { json: bool },
    Generate { print: bool },
    SetStdin,
    Get,
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DaemonSecretCommand {
    pub(crate) slot: DaemonSecretSlot,
    pub(crate) action: DaemonSecretAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DaemonCommand {
    Start(Box<DaemonStartCommand>),
    Status { json: bool },
    Stop,
    Config { json: bool },
    Secret(DaemonSecretCommand),
}

#[derive(Debug, PartialEq)]
pub(crate) enum CliSubcommand {
    Acp(AcpCommand),
    Auth {
        profile: RuntimeProfile,
        command: AuthCommand,
    },
    Config {
        profile: RuntimeProfile,
        command: ConfigCommand,
    },
    Daemon(DaemonCommand),
    Hooks(HooksCommand),
    Memory(MemoryCommand),
    Pack(PackCommand),
    Routes(RoutesCommand),
    Sessions(SessionsCommand),
    Studio(StudioCommand),
    Tui,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StudioCommand {
    Projects {
        json: bool,
    },
    Reindex {
        project_id: String,
    },
    Validate {
        project_id: String,
    },
    Eval {
        project_id: String,
        suite: PathBuf,
        fail_below: Option<f64>,
    },
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) enum SessionSelection {
    #[default]
    New,
    Continue,
    Resume(String),
    Fork(String),
}

#[derive(Debug)]
pub(crate) struct CliArgs {
    pub(crate) subcommand: Option<CliSubcommand>,
    pub(crate) provider: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) system: String,
    pub(crate) prompt: Option<String>,
    pub(crate) json: bool,
    pub(crate) acp: bool,
    pub(crate) mode: Option<String>,
    pub(crate) service_tier: Option<String>,
    pub(crate) env_file: Option<String>,
    pub(crate) session: SessionSelection,
    pub(crate) agents: Vec<String>,
    pub(crate) skills: Vec<String>,
    pub(crate) extra_dirs: Vec<meerai_common::settings::ExternalDirSetting>,
    pub(crate) show_help: bool,
    pub(crate) version: bool,
}

pub(crate) fn parse_count(flag: &str, raw: &str) -> Result<u64> {
    raw.trim()
        .parse::<u64>()
        .map_err(|_| anyhow::anyhow!("invalid value for {flag}: {raw} (expected a number)"))
}

fn resolve_cli_profile(hub: bool, studio: bool) -> Result<RuntimeProfile> {
    if hub && studio {
        bail!("--hub and --studio cannot be used together");
    }
    if hub {
        Ok(RuntimeProfile::Hub)
    } else if studio {
        Ok(RuntimeProfile::Studio)
    } else {
        Ok(RuntimeProfile::Agent)
    }
}

pub(crate) fn parse_keep(raw: &str) -> Result<usize> {
    raw.trim()
        .parse::<usize>()
        .map_err(|_| anyhow::anyhow!("invalid value for --keep: {raw} (expected a number)"))
}

pub(crate) fn parse_port(raw: &str) -> Result<u16> {
    raw.trim()
        .parse::<u16>()
        .map_err(|_| anyhow::anyhow!("invalid port `{raw}` (expected 0-65535)"))
}

fn daemon_start_cmd_mut(subcommand: Option<&mut CliSubcommand>) -> Option<&mut DaemonStartCommand> {
    match subcommand {
        Some(CliSubcommand::Daemon(DaemonCommand::Start(cmd))) => Some(cmd),
        _ => None,
    }
}

fn parse_bind_addr(raw: &str) -> Result<IpAddr> {
    raw.trim()
        .parse::<IpAddr>()
        .map_err(|_| anyhow::anyhow!("invalid IP address `{raw}`"))
}

fn split_flag_value<'a>(arg: &'a str, prefix: &str) -> Option<&'a str> {
    arg.strip_prefix(prefix)
}

fn parse_daemon_secret_command<I>(
    iter: &mut std::iter::Peekable<I>,
    show_help: &mut bool,
) -> Result<DaemonSecretCommand>
where
    I: Iterator<Item = String>,
{
    let mut slot = DaemonSecretSlot::ServeSecret;
    while let Some(peek) = iter.peek().map(String::as_str) {
        if peek == "--slot" {
            iter.next();
            let value = iter
                .next()
                .ok_or_else(|| anyhow::anyhow!("missing value for --slot"))?;
            slot = value.parse()?;
        } else if let Some(raw) = split_flag_value(peek, "--slot=") {
            let parsed: DaemonSecretSlot = raw.parse()?;
            iter.next();
            slot = parsed;
        } else {
            break;
        }
    }

    let consume_slot = |arg: &str,
                        iter: &mut std::iter::Peekable<I>,
                        slot: &mut DaemonSecretSlot|
     -> Result<bool> {
        if arg == "--slot" {
            let value = iter
                .next()
                .ok_or_else(|| anyhow::anyhow!("missing value for --slot"))?;
            *slot = value.parse()?;
            return Ok(true);
        }
        if let Some(raw) = split_flag_value(arg, "--slot=") {
            *slot = raw.parse()?;
            return Ok(true);
        }
        Ok(false)
    };

    let verb = iter.next();
    let action = match verb.as_deref() {
        None | Some("status") => {
            let mut sub_json = false;
            while let Some(arg) = iter.next() {
                if consume_slot(&arg, iter, &mut slot)? {
                    continue;
                }
                match arg.as_str() {
                    "--json" => sub_json = true,
                    "-h" | "--help" => *show_help = true,
                    other => {
                        bail!("unexpected argument for daemon secret status: {other}")
                    }
                }
            }
            DaemonSecretAction::Status { json: sub_json }
        }
        Some("generate") => {
            let mut print = false;
            while let Some(arg) = iter.next() {
                if consume_slot(&arg, iter, &mut slot)? {
                    continue;
                }
                match arg.as_str() {
                    "--print" => print = true,
                    "-h" | "--help" => *show_help = true,
                    other => {
                        bail!("unexpected argument for daemon secret generate: {other}")
                    }
                }
            }
            DaemonSecretAction::Generate { print }
        }
        Some("set") => {
            let mut use_stdin = false;
            while let Some(arg) = iter.next() {
                if consume_slot(&arg, iter, &mut slot)? {
                    continue;
                }
                match arg.as_str() {
                    "--stdin" => use_stdin = true,
                    "-h" | "--help" => *show_help = true,
                    other => {
                        bail!("unexpected argument for daemon secret set: {other}")
                    }
                }
            }
            if !*show_help && !use_stdin {
                bail!("daemon secret set requires --stdin");
            }
            DaemonSecretAction::SetStdin
        }
        Some("get") => {
            while let Some(arg) = iter.next() {
                if consume_slot(&arg, iter, &mut slot)? {
                    continue;
                }
                match arg.as_str() {
                    "-h" | "--help" => *show_help = true,
                    other => {
                        bail!("unexpected argument for daemon secret get: {other}")
                    }
                }
            }
            DaemonSecretAction::Get
        }
        Some("clear") => {
            while let Some(arg) = iter.next() {
                if consume_slot(&arg, iter, &mut slot)? {
                    continue;
                }
                match arg.as_str() {
                    "-h" | "--help" => *show_help = true,
                    other => {
                        bail!("unexpected argument for daemon secret clear: {other}")
                    }
                }
            }
            DaemonSecretAction::Clear
        }
        Some("-h" | "--help") => {
            *show_help = true;
            DaemonSecretAction::Status { json: false }
        }
        Some("--json") => {
            while let Some(arg) = iter.next() {
                if consume_slot(&arg, iter, &mut slot)? {
                    continue;
                }
                match arg.as_str() {
                    "-h" | "--help" => *show_help = true,
                    other => {
                        bail!("unexpected argument for daemon secret status: {other}")
                    }
                }
            }
            DaemonSecretAction::Status { json: true }
        }
        Some(other) => {
            bail!(
                "unknown daemon secret subcommand: {other}. Expected: status, generate, set, get, clear"
            );
        }
    };

    if !*show_help
        && slot == DaemonSecretSlot::CloudflaredToken
        && matches!(action, DaemonSecretAction::Generate { .. })
    {
        bail!("daemon secret generate is only supported for the serve and api_token slots");
    }

    Ok(DaemonSecretCommand { slot, action })
}

pub(crate) fn parse_args<I>(args: I) -> Result<CliArgs>
where
    I: IntoIterator<Item = String>,
{
    let mut subcommand = None;
    let mut provider = None;
    let mut model = None;
    let mut system = String::new();
    let mut prompt = None;
    let mut json = false;
    let mut acp = false;
    let mut mode = None;
    let mut service_tier = None;
    let mut env_file = None;
    let mut continue_session = false;
    let mut resume = None;
    let mut fork = None;
    let mut agents = Vec::new();
    let mut skills = Vec::new();
    let mut extra_dirs = Vec::new();
    let mut show_help = false;
    let mut version = false;

    let mut iter = args.into_iter().peekable();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                show_help = true;
            }
            "-V" | "--version" => {
                version = true;
            }
            "tui" if subcommand.is_none() => {
                subcommand = Some(CliSubcommand::Tui);
            }
            "daemon" if subcommand.is_none() => match iter.peek().map(String::as_str) {
                Some("start") => {
                    iter.next();
                    subcommand = Some(CliSubcommand::Daemon(DaemonCommand::Start(Box::default())));
                }
                Some("status") => {
                    iter.next();
                    let mut sub_json = false;
                    for arg in iter.by_ref() {
                        match arg.as_str() {
                            "--json" => sub_json = true,
                            "-h" | "--help" => show_help = true,
                            other => bail!("unexpected argument for daemon status: {other}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Daemon(DaemonCommand::Status {
                        json: sub_json,
                    }));
                }
                Some("stop") => {
                    iter.next();
                    for arg in iter.by_ref() {
                        match arg.as_str() {
                            "-h" | "--help" => show_help = true,
                            other => bail!("unexpected argument for daemon stop: {other}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Daemon(DaemonCommand::Stop));
                }
                Some("config") => {
                    iter.next();
                    let mut sub_json = false;
                    for arg in iter.by_ref() {
                        match arg.as_str() {
                            "--json" => sub_json = true,
                            "-h" | "--help" => show_help = true,
                            other => bail!("unexpected argument for daemon config: {other}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Daemon(DaemonCommand::Config {
                        json: sub_json,
                    }));
                }
                Some("secret") => {
                    iter.next();
                    let secret_cmd = parse_daemon_secret_command(&mut iter, &mut show_help)?;
                    subcommand = Some(CliSubcommand::Daemon(DaemonCommand::Secret(secret_cmd)));
                }
                None => {
                    subcommand = Some(CliSubcommand::Daemon(DaemonCommand::Start(Box::default())));
                }
                Some(flag) if flag.starts_with('-') => {
                    subcommand = Some(CliSubcommand::Daemon(DaemonCommand::Start(Box::default())));
                }
                Some(other) => {
                    bail!(
                        "unknown daemon subcommand: {other}. Expected: start, status, stop, config, secret"
                    );
                }
            },
            "studio" if subcommand.is_none() => match iter.next().as_deref() {
                Some("projects") => {
                    let mut sub_json = false;
                    while let Some(arg) = iter.next() {
                        match arg.as_str() {
                            "--json" => sub_json = true,
                            "-h" | "--help" => show_help = true,
                            other => bail!("unexpected argument for studio projects: {other}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Studio(StudioCommand::Projects {
                        json: sub_json,
                    }));
                }
                Some("reindex") => {
                    let Some(project_id) = iter.next() else {
                        bail!("missing PROJECT_ID for studio reindex");
                    };
                    if let Some(extra) = iter.next() {
                        bail!("unexpected argument for studio reindex: {extra}");
                    }
                    subcommand = Some(CliSubcommand::Studio(StudioCommand::Reindex { project_id }));
                }
                Some("validate") => {
                    let Some(project_id) = iter.next() else {
                        bail!("missing PROJECT_ID for studio validate");
                    };
                    if let Some(extra) = iter.next() {
                        bail!("unexpected argument for studio validate: {extra}");
                    }
                    subcommand = Some(CliSubcommand::Studio(StudioCommand::Validate {
                        project_id,
                    }));
                }
                Some("eval") => {
                    let Some(project_id) = iter.next() else {
                        bail!("missing PROJECT_ID for studio eval");
                    };
                    let mut suite: Option<PathBuf> = None;
                    let mut fail_below: Option<f64> = None;
                    while let Some(arg) = iter.next() {
                        if arg == "--suite" {
                            let val = iter
                                .next()
                                .ok_or_else(|| anyhow::anyhow!("missing value for --suite"))?;
                            suite = Some(PathBuf::from(val));
                        } else if let Some(val) = arg.strip_prefix("--suite=") {
                            suite = Some(PathBuf::from(val));
                        } else if arg == "--fail-below" {
                            let val = iter
                                .next()
                                .ok_or_else(|| anyhow::anyhow!("missing value for --fail-below"))?;
                            let num = val.parse::<f64>().map_err(|_| {
                                anyhow::anyhow!("invalid --fail-below value: {val}")
                            })?;
                            fail_below = Some(num);
                        } else if let Some(val) = arg.strip_prefix("--fail-below=") {
                            let num = val.parse::<f64>().map_err(|_| {
                                anyhow::anyhow!("invalid --fail-below value: {val}")
                            })?;
                            fail_below = Some(num);
                        } else if arg == "-h" || arg == "--help" {
                            show_help = true;
                        } else {
                            bail!("unexpected argument for studio eval: {arg}");
                        }
                    }
                    let suite =
                        suite.ok_or_else(|| anyhow::anyhow!("missing required --suite <PATH>"))?;
                    subcommand = Some(CliSubcommand::Studio(StudioCommand::Eval {
                        project_id,
                        suite,
                        fail_below,
                    }));
                }
                Some("-h" | "--help") => show_help = true,
                Some(other) => {
                    bail!(
                        "unknown studio subcommand: {other}. Expected: projects, reindex, validate, eval"
                    );
                }
                None => {
                    bail!("missing studio subcommand. Expected: projects, reindex, validate, eval")
                }
            },
            "acp" if subcommand.is_none() => match iter.next().as_deref() {
                None | Some("doctor") => {
                    if let Some(extra) = iter.next() {
                        match extra.as_str() {
                            "-h" | "--help" => show_help = true,
                            _ => bail!("unexpected argument for acp doctor: {extra}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Acp(AcpCommand::Doctor));
                }
                Some("-h" | "--help") => {
                    show_help = true;
                }
                Some(other) => {
                    bail!("unknown acp subcommand: {other}. Expected: doctor");
                }
            },
            "auth" if subcommand.is_none() => {
                let mut hub = false;
                let mut studio = false;
                let verb = loop {
                    match iter.peek().map(String::as_str) {
                        Some("--hub") => {
                            iter.next();
                            hub = true;
                        }
                        Some("--studio") => {
                            iter.next();
                            studio = true;
                        }
                        _ => break iter.next(),
                    }
                };
                match verb.as_deref() {
                    None | Some("list") | Some("ls") => {
                        for extra in iter.by_ref() {
                            match extra.as_str() {
                                "--hub" => hub = true,
                                "--studio" => studio = true,
                                "-h" | "--help" => show_help = true,
                                _ => bail!("unexpected argument for auth list: {extra}"),
                            }
                        }
                        subcommand = Some(CliSubcommand::Auth {
                            profile: resolve_cli_profile(hub, studio)?,
                            command: AuthCommand::List,
                        });
                    }
                    Some("-h" | "--help") => {
                        show_help = true;
                    }
                    Some("login") => {
                        let mut target_provider = None;
                        let mut key = None;
                        let mut chatgpt = false;
                        for extra in iter.by_ref() {
                            match extra.as_str() {
                                "--hub" => hub = true,
                                "--studio" => studio = true,
                                "--chatgpt" => chatgpt = true,
                                "-h" | "--help" => show_help = true,
                                other if target_provider.is_none() && !other.starts_with('-') => {
                                    target_provider = Some(other.to_string());
                                }
                                other if key.is_none() && !other.starts_with('-') => {
                                    key = Some(other.to_string());
                                }
                                other => {
                                    bail!("unexpected argument for auth login: {other}");
                                }
                            }
                        }
                        if !show_help {
                            let target_provider = target_provider.ok_or_else(|| {
                                anyhow::anyhow!(
                                    "usage: meerai auth [--hub|--studio] login <provider> [api-key] [--chatgpt]"
                                )
                            })?;
                            if chatgpt && key.is_some() {
                                bail!("auth login takes either an API key or --chatgpt, not both");
                            }
                            subcommand = Some(CliSubcommand::Auth {
                                profile: resolve_cli_profile(hub, studio)?,
                                command: AuthCommand::Login {
                                    provider: target_provider,
                                    key,
                                    chatgpt,
                                },
                            });
                        }
                    }
                    Some("logout") => {
                        let mut target_provider = None;
                        for extra in iter.by_ref() {
                            match extra.as_str() {
                                "--hub" => hub = true,
                                "--studio" => studio = true,
                                "-h" | "--help" => show_help = true,
                                other if target_provider.is_none() && !other.starts_with('-') => {
                                    target_provider = Some(other.to_string());
                                }
                                other => {
                                    bail!("unexpected argument for auth logout: {other}");
                                }
                            }
                        }
                        if !show_help {
                            let target_provider = target_provider.ok_or_else(|| {
                                anyhow::anyhow!(
                                    "usage: meerai auth [--hub|--studio] logout <provider>"
                                )
                            })?;
                            subcommand = Some(CliSubcommand::Auth {
                                profile: resolve_cli_profile(hub, studio)?,
                                command: AuthCommand::Logout {
                                    provider: target_provider,
                                },
                            });
                        }
                    }
                    Some("reset-vault") => {
                        let mut yes = false;
                        for extra in iter.by_ref() {
                            match extra.as_str() {
                                "--hub" => hub = true,
                                "--studio" => studio = true,
                                "--yes" => yes = true,
                                "-h" | "--help" => show_help = true,
                                other => bail!("unexpected argument for auth reset-vault: {other}"),
                            }
                        }
                        subcommand = Some(CliSubcommand::Auth {
                            profile: resolve_cli_profile(hub, studio)?,
                            command: AuthCommand::ResetVault { yes },
                        });
                    }
                    Some(other) => {
                        bail!(
                            "unknown auth subcommand: {other}. Expected: list, login, logout, reset-vault"
                        );
                    }
                }
            }
            "config" if subcommand.is_none() => {
                let mut hub = false;
                let mut studio = false;
                let verb = loop {
                    match iter.peek().map(String::as_str) {
                        Some("--hub") => {
                            iter.next();
                            hub = true;
                        }
                        Some("--studio") => {
                            iter.next();
                            studio = true;
                        }
                        _ => break iter.next(),
                    }
                };
                match verb.as_deref() {
                    Some("-h" | "--help") => show_help = true,
                    Some("export") => {
                        for extra in iter.by_ref() {
                            match extra.as_str() {
                                "--hub" => hub = true,
                                "--studio" => studio = true,
                                "-h" | "--help" => show_help = true,
                                _ => bail!("usage: meerai config [--hub|--studio] export"),
                            }
                        }
                        subcommand = Some(CliSubcommand::Config {
                            profile: resolve_cli_profile(hub, studio)?,
                            command: ConfigCommand::Export,
                        });
                    }
                    Some(verb @ ("import" | "import-wireguard")) => {
                        let wireguard = verb == "import-wireguard";
                        let usage = if wireguard {
                            "usage: meerai config [--hub|--studio] import-wireguard <PATH> [--replace]"
                        } else {
                            "usage: meerai config [--hub|--studio] import <PATH>"
                        };
                        let mut path = None;
                        let mut mode = WireGuardImport::Create;
                        for extra in iter.by_ref() {
                            match extra.as_str() {
                                "--hub" => hub = true,
                                "--studio" => studio = true,
                                "-h" | "--help" => show_help = true,
                                "--replace" if wireguard && mode == WireGuardImport::Create => {
                                    mode = WireGuardImport::Replace;
                                }
                                other if path.is_none() && !other.starts_with('-') => {
                                    path = Some(PathBuf::from(other));
                                }
                                _ => bail!(usage),
                            }
                        }
                        if !show_help {
                            let path = path.ok_or_else(|| anyhow::anyhow!(usage))?;
                            let command = if wireguard {
                                ConfigCommand::ImportWireGuard { path, mode }
                            } else {
                                ConfigCommand::Import(path)
                            };
                            subcommand = Some(CliSubcommand::Config {
                                profile: resolve_cli_profile(hub, studio)?,
                                command,
                            });
                        }
                    }
                    Some("remove-wireguard") => {
                        let mut confirmed = false;
                        for extra in iter.by_ref() {
                            match extra.as_str() {
                                "--hub" => hub = true,
                                "--studio" => studio = true,
                                "-h" | "--help" => show_help = true,
                                "--yes" if !confirmed => confirmed = true,
                                _ => bail!(
                                    "usage: meerai config [--hub|--studio] remove-wireguard --yes"
                                ),
                            }
                        }
                        if !show_help {
                            if !confirmed {
                                bail!(
                                    "usage: meerai config [--hub|--studio] remove-wireguard --yes"
                                );
                            }
                            subcommand = Some(CliSubcommand::Config {
                                profile: resolve_cli_profile(hub, studio)?,
                                command: ConfigCommand::RemoveWireGuard,
                            });
                        }
                    }
                    _ => bail!(
                        "usage: meerai config [--hub|--studio] <export|import|import-wireguard|remove-wireguard>"
                    ),
                }
            }
            "memory" if subcommand.is_none() => {
                match iter.next().as_deref() {
                    Some("-h" | "--help") | None => {
                        if iter.next().is_some() {
                            bail!("usage: meerai memory [list|save|delete|pin] ...");
                        }
                        subcommand = Some(CliSubcommand::Memory(MemoryCommand::List {
                            project: None,
                            query: None,
                        }));
                    }
                    Some("list") | Some("ls") => {
                        let mut project = None;
                        let mut query = None;
                        while let Some(arg) = iter.next() {
                            match arg.as_str() {
                                "--project" => {
                                    project = Some(iter.next().ok_or_else(|| {
                                        anyhow::anyhow!("--project needs a path")
                                    })?);
                                }
                                "-h" | "--help" => show_help = true,
                                other if other.starts_with('-') => {
                                    bail!("unknown option for memory list: {other}")
                                }
                                other => {
                                    query = Some(query.map_or_else(
                                        || other.to_string(),
                                        |q: String| format!("{q} {other}"),
                                    ));
                                }
                            }
                        }
                        subcommand = Some(CliSubcommand::Memory(MemoryCommand::List {
                            project,
                            query,
                        }));
                    }
                    Some("save") => {
                        let mut project = None;
                        let mut pinned = false;
                        let mut positional = Vec::new();
                        while let Some(arg) = iter.next() {
                            match arg.as_str() {
                                "--project" => {
                                    project = Some(iter.next().ok_or_else(|| {
                                        anyhow::anyhow!("--project needs a path")
                                    })?);
                                }
                                "--pin" => pinned = true,
                                "-h" | "--help" => show_help = true,
                                other if other.starts_with('-') => {
                                    bail!("unknown option for memory save: {other}")
                                }
                                other => positional.push(other.to_string()),
                            }
                        }
                        let [kind, title, rest @ ..] = positional.as_slice() else {
                            bail!(
                                "usage: meerai memory save <decision|progress|fact|convention> <title> [body]"
                            );
                        };
                        subcommand = Some(CliSubcommand::Memory(MemoryCommand::Save {
                            project,
                            kind: kind.clone(),
                            title: title.clone(),
                            body: (!rest.is_empty()).then(|| rest.join(" ")),
                            pinned,
                        }));
                    }
                    Some("delete") | Some("rm") => {
                        let mut project = None;
                        let mut id = None;
                        while let Some(arg) = iter.next() {
                            match arg.as_str() {
                                "--project" => {
                                    project = Some(iter.next().ok_or_else(|| {
                                        anyhow::anyhow!("--project needs a path")
                                    })?);
                                }
                                "-h" | "--help" => show_help = true,
                                other if other.starts_with('-') => {
                                    bail!("unknown option for memory delete: {other}")
                                }
                                other => id = Some(other.to_string()),
                            }
                        }
                        let id =
                            id.ok_or_else(|| anyhow::anyhow!("usage: meerai memory delete <id>"))?;
                        subcommand =
                            Some(CliSubcommand::Memory(MemoryCommand::Delete { project, id }));
                    }
                    Some(verb @ ("pin" | "unpin")) => {
                        let mut pinned = verb == "pin";
                        let mut project = None;
                        let mut id = None;
                        while let Some(arg) = iter.next() {
                            match arg.as_str() {
                                "--project" => {
                                    project = Some(iter.next().ok_or_else(|| {
                                        anyhow::anyhow!("--project needs a path")
                                    })?);
                                }
                                "--off" => pinned = false,
                                "-h" | "--help" => show_help = true,
                                other if other.starts_with('-') => {
                                    bail!("unknown option for memory pin: {other}")
                                }
                                other => id = Some(other.to_string()),
                            }
                        }
                        let id = id.ok_or_else(|| {
                            anyhow::anyhow!("usage: meerai memory pin <id> [--off]")
                        })?;
                        subcommand = Some(CliSubcommand::Memory(MemoryCommand::Pin {
                            project,
                            id,
                            pinned,
                        }));
                    }
                    Some("compact") => {
                        let mut project = None;
                        let mut include_pinned = false;
                        while let Some(arg) = iter.next() {
                            match arg.as_str() {
                                "--project" => {
                                    project = Some(iter.next().ok_or_else(|| {
                                        anyhow::anyhow!("--project needs a path")
                                    })?);
                                }
                                "--all" | "all" => include_pinned = true,
                                "-h" | "--help" => show_help = true,
                                other => bail!("unknown option for memory compact: {other}"),
                            }
                        }
                        subcommand = Some(CliSubcommand::Memory(MemoryCommand::Compact {
                            project,
                            include_pinned,
                        }));
                    }
                    Some(other) => bail!("unknown memory subcommand: {other}"),
                }
            }
            "routes" if subcommand.is_none() => match iter.next().as_deref() {
                Some("-h" | "--help") | None => {
                    subcommand = Some(CliSubcommand::Routes(RoutesCommand::List));
                }
                Some("set") => {
                    let task = iter.next().ok_or_else(|| anyhow::anyhow!("usage: meerai routes set <task> <provider::model> [max_cost] [max_tokens] [max_concurrency] [--effort <level>]"))?;
                    let spec = iter.next().ok_or_else(|| anyhow::anyhow!("usage: meerai routes set <task> <provider::model> [max_cost] [max_tokens] [max_concurrency] [--effort <level>]"))?;
                    let mut effort = None;
                    let mut max_cost_usd = None;
                    let mut max_tokens_per_turn = None;
                    let mut max_concurrency = None;
                    while let Some(token) = iter.next() {
                        match token.as_str() {
                            "--effort" => {
                                effort = Some(iter.next().ok_or_else(|| {
                                    anyhow::anyhow!("--effort requires low, medium, high, or xhigh")
                                })?);
                            }
                            other if max_cost_usd.is_none() => {
                                max_cost_usd =
                                    Some(other.parse::<f64>().map_err(|_| {
                                        anyhow::anyhow!("max_cost must be a number")
                                    })?);
                            }
                            other if max_tokens_per_turn.is_none() => {
                                max_tokens_per_turn =
                                    Some(other.parse::<u64>().map_err(|_| {
                                        anyhow::anyhow!("max_tokens must be a number")
                                    })?);
                            }
                            other if max_concurrency.is_none() => {
                                max_concurrency = Some(other.parse::<usize>().map_err(|_| {
                                    anyhow::anyhow!("max_concurrency must be a number")
                                })?);
                            }
                            other => bail!("unexpected argument for routes set: {other}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Routes(RoutesCommand::Set {
                        task,
                        spec,
                        effort,
                        max_cost_usd,
                        max_tokens_per_turn,
                        max_concurrency,
                    }));
                }
                Some("clear") | Some("remove") => {
                    let task = iter
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("usage: meerai routes clear <task>"))?;
                    subcommand = Some(CliSubcommand::Routes(RoutesCommand::Clear { task }));
                }
                Some(other) => bail!("unknown routes subcommand: {other}"),
            },
            "pack" if subcommand.is_none() => match iter.next().as_deref() {
                Some("-h" | "--help") | None => {
                    subcommand = Some(CliSubcommand::Pack(PackCommand::List));
                }
                Some("add" | "install") => {
                    let source = iter.next().ok_or_else(|| {
                        anyhow::anyhow!("usage: meerai pack add <path|git-url> [--rev <rev>]")
                    })?;
                    let rev = match iter.next().as_deref() {
                        None => None,
                        Some("--rev") => Some(iter.next().ok_or_else(|| {
                            anyhow::anyhow!("usage: meerai pack add <path|git-url> [--rev <rev>]")
                        })?),
                        Some(other) => bail!("unknown option for pack add: {other}"),
                    };
                    subcommand = Some(CliSubcommand::Pack(PackCommand::Add { source, rev }));
                }
                Some(verb @ ("enable" | "disable")) => {
                    let enabled = verb == "enable";
                    let id = iter
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("usage: meerai pack enable|disable <id>"))?;
                    subcommand = Some(CliSubcommand::Pack(PackCommand::SetEnabled { id, enabled }));
                }
                Some(verb @ ("trust" | "untrust")) => {
                    let trusted = verb == "trust";
                    let id = iter
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("usage: meerai pack trust|untrust <id>"))?;
                    subcommand = Some(CliSubcommand::Pack(PackCommand::SetTrusted { id, trusted }));
                }
                Some("pin") => {
                    let id = iter
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("usage: meerai pack pin <id> <rev>"))?;
                    let rev = iter
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("usage: meerai pack pin <id> <rev>"))?;
                    subcommand = Some(CliSubcommand::Pack(PackCommand::Pin { id, rev }));
                }
                Some("remove") | Some("rm") => {
                    let id = iter
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("usage: meerai pack remove <id>"))?;
                    subcommand = Some(CliSubcommand::Pack(PackCommand::Remove { id }));
                }
                Some(other) => bail!("unknown pack subcommand: {other}"),
            },
            "sessions" if subcommand.is_none() => match iter.next().as_deref() {
                None | Some("list") | Some("ls") => {
                    if let Some(extra) = iter.next() {
                        match extra.as_str() {
                            "-h" | "--help" => show_help = true,
                            _ => bail!("unexpected argument for sessions list: {extra}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Sessions(SessionsCommand::List));
                }
                Some("-h" | "--help") => {
                    show_help = true;
                }
                Some("rm") => {
                    let mut id = None;
                    let mut all = false;
                    let mut help = false;
                    for arg in iter.by_ref() {
                        match arg.as_str() {
                            "-h" | "--help" => help = true,
                            "--all" => all = true,
                            flag if flag.starts_with('-') => {
                                bail!("unknown option for sessions rm: {flag}")
                            }
                            _ => {
                                if id.is_some() {
                                    bail!("unexpected argument for sessions rm: {arg}");
                                }
                                id = Some(arg);
                            }
                        }
                    }
                    if help {
                        show_help = true;
                        continue;
                    }
                    let target = match (id, all) {
                        (Some(_), true) => {
                            bail!("sessions rm takes a session id or --all, not both")
                        }
                        (None, false) => bail!(
                            "sessions rm needs a session id or --all\n\
                             usage: meerai sessions rm <ID>\n       \
                             meerai sessions rm --all"
                        ),
                        (Some(id), false) => SessionTarget::Id(id),
                        (None, true) => SessionTarget::All,
                    };
                    subcommand = Some(CliSubcommand::Sessions(SessionsCommand::Remove { target }));
                }
                Some("prune") => {
                    let mut days: u64 = 30;
                    let mut keep: usize = 0;
                    let mut help = false;
                    while let Some(arg) = iter.next() {
                        match arg.as_str() {
                            "-h" | "--help" => help = true,
                            "--days" => {
                                let value = iter
                                    .next()
                                    .ok_or_else(|| anyhow::anyhow!("missing value for --days"))?;
                                days = parse_count("--days", &value)?;
                            }
                            "--keep" => {
                                let value = iter
                                    .next()
                                    .ok_or_else(|| anyhow::anyhow!("missing value for --keep"))?;
                                keep = parse_keep(&value)?;
                            }
                            flag if flag.starts_with("--days=") => {
                                days = parse_count("--days", &flag["--days=".len()..])?;
                            }
                            flag if flag.starts_with("--keep=") => {
                                keep = parse_keep(&flag["--keep=".len()..])?;
                            }
                            flag if flag.starts_with('-') => {
                                bail!("unknown option for sessions prune: {flag}")
                            }
                            other => bail!("unexpected argument for sessions prune: {other}"),
                        }
                    }
                    if help {
                        show_help = true;
                        continue;
                    }
                    subcommand = Some(CliSubcommand::Sessions(SessionsCommand::Prune {
                        days,
                        keep,
                    }));
                }
                Some("fork") => {
                    let mut id = None;
                    let mut turn = None;
                    let mut help = false;
                    while let Some(arg) = iter.next() {
                        match arg.as_str() {
                            "-h" | "--help" => help = true,
                            "--turn" => {
                                let value = iter
                                    .next()
                                    .ok_or_else(|| anyhow::anyhow!("missing value for --turn"))?;
                                turn = Some(value);
                            }
                            flag if flag.starts_with("--turn=") => {
                                turn = Some(flag["--turn=".len()..].to_string());
                            }
                            flag if flag.starts_with('-') => {
                                bail!("unknown option for sessions fork: {flag}")
                            }
                            _ => {
                                if id.is_some() {
                                    bail!("unexpected argument for sessions fork: {arg}");
                                }
                                id = Some(arg);
                            }
                        }
                    }
                    if help {
                        show_help = true;
                        continue;
                    }
                    let id = id.ok_or_else(|| {
                        anyhow::anyhow!(
                            "sessions fork needs a session id\n\
                             usage: meerai sessions fork <ID> [--turn <TURN_ID>]"
                        )
                    })?;
                    subcommand = Some(CliSubcommand::Sessions(SessionsCommand::Fork { id, turn }));
                }
                Some("export") => {
                    let mut id = None;
                    let mut help = false;
                    for arg in iter.by_ref() {
                        match arg.as_str() {
                            "-h" | "--help" => help = true,
                            "--jsonl" => {}
                            flag if flag.starts_with('-') => {
                                bail!("unknown option for sessions export: {flag}")
                            }
                            other => id = Some(other.to_string()),
                        }
                    }
                    if help {
                        show_help = true;
                        continue;
                    }
                    let id = id.ok_or_else(|| {
                        anyhow::anyhow!("usage: meerai sessions export <ID> [--jsonl]")
                    })?;
                    subcommand = Some(CliSubcommand::Sessions(SessionsCommand::Export { id }));
                }
                Some(other) => {
                    bail!(
                        "unknown sessions subcommand: {other}. Expected: list, rm, prune, fork, export"
                    );
                }
            },
            "hooks" if subcommand.is_none() => match iter.next().as_deref() {
                None | Some("status") => {
                    if let Some(extra) = iter.next() {
                        match extra.as_str() {
                            "-h" | "--help" => show_help = true,
                            _ => bail!("unexpected argument for hooks status: {extra}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Hooks(HooksCommand::Status));
                }
                Some("-h" | "--help") => {
                    show_help = true;
                }
                Some("trust") => {
                    if let Some(extra) = iter.next() {
                        match extra.as_str() {
                            "-h" | "--help" => show_help = true,
                            _ => bail!("unexpected argument for hooks trust: {extra}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Hooks(HooksCommand::Trust));
                }
                Some("untrust") => {
                    if let Some(extra) = iter.next() {
                        match extra.as_str() {
                            "-h" | "--help" => show_help = true,
                            _ => bail!("unexpected argument for hooks untrust: {extra}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Hooks(HooksCommand::Untrust));
                }
                Some("verify") => {
                    let mut command = None;
                    let mut reset_baseline = false;
                    while let Some(arg) = iter.next() {
                        match arg.as_str() {
                            "--command" => {
                                let value = iter.next().ok_or_else(|| {
                                    anyhow::anyhow!("missing value for --command")
                                })?;
                                command = Some(value);
                            }
                            "--reset-baseline" => reset_baseline = true,
                            "-h" | "--help" => show_help = true,
                            _ => bail!("unexpected argument for hooks verify: {arg}"),
                        }
                    }
                    subcommand = Some(CliSubcommand::Hooks(HooksCommand::Verify {
                        command,
                        reset_baseline,
                    }));
                }
                Some(other) => {
                    bail!(
                        "unknown hooks subcommand: {other}. Expected: trust, untrust, status, verify"
                    );
                }
            },
            "--port" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --port"))?;
                let parsed = parse_port(&value)?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.port = Some(parsed),
                    None => bail!("--port can only be used with `daemon start`"),
                }
            }
            _ if arg.starts_with("--port=") => {
                let parsed = parse_port(&arg["--port=".len()..])?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.port = Some(parsed),
                    None => bail!("--port can only be used with `daemon start`"),
                }
            }
            "--bind" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --bind"))?;
                let parsed = parse_bind_addr(&value)?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.bind_addr = Some(parsed),
                    None => bail!("--bind can only be used with `daemon start`"),
                }
            }
            _ if split_flag_value(&arg, "--bind=").is_some() => {
                let raw = split_flag_value(&arg, "--bind=").unwrap_or_default();
                let parsed = parse_bind_addr(raw)?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.bind_addr = Some(parsed),
                    None => bail!("--bind can only be used with `daemon start`"),
                }
            }
            "--exposure" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --exposure"))?;
                let parsed: ExposureMode = value.parse()?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.exposure = Some(parsed),
                    None => bail!("--exposure can only be used with `daemon start`"),
                }
            }
            _ if split_flag_value(&arg, "--exposure=").is_some() => {
                let raw = split_flag_value(&arg, "--exposure=").unwrap_or_default();
                let parsed: ExposureMode = raw.parse()?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.exposure = Some(parsed),
                    None => bail!("--exposure can only be used with `daemon start`"),
                }
            }
            "--public-origin" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --public-origin"))?;
                let parsed = PublicOrigin::parse(&value)?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.public_origins.push(parsed),
                    None => bail!("--public-origin can only be used with `daemon start`"),
                }
            }
            _ if split_flag_value(&arg, "--public-origin=").is_some() => {
                let raw = split_flag_value(&arg, "--public-origin=").unwrap_or_default();
                let parsed = PublicOrigin::parse(raw)?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.public_origins.push(parsed),
                    None => bail!("--public-origin can only be used with `daemon start`"),
                }
            }
            "--cors-origin" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --cors-origin"))?;
                let parsed = PublicOrigin::parse(&value)?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.cors_allowed_origins.push(parsed),
                    None => bail!("--cors-origin can only be used with `daemon start`"),
                }
            }
            _ if split_flag_value(&arg, "--cors-origin=").is_some() => {
                let raw = split_flag_value(&arg, "--cors-origin=").unwrap_or_default();
                let parsed = PublicOrigin::parse(raw)?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.cors_allowed_origins.push(parsed),
                    None => bail!("--cors-origin can only be used with `daemon start`"),
                }
            }
            "--user" | "--username" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for {arg}"))?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.username = Some(value),
                    None => bail!("{arg} can only be used with `daemon start`"),
                }
            }
            _ if arg.starts_with("--user=") => {
                let value = arg["--user=".len()..].to_string();
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.username = Some(value),
                    None => bail!("--user can only be used with `daemon start`"),
                }
            }
            _ if arg.starts_with("--username=") => {
                let value = arg["--username=".len()..].to_string();
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.username = Some(value),
                    None => bail!("--username can only be used with `daemon start`"),
                }
            }
            "--password" | "--secret" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for {arg}"))?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.password = Some(value),
                    None => bail!("{arg} can only be used with `daemon start`"),
                }
            }
            _ if arg.starts_with("--password=") => {
                let value = arg["--password=".len()..].to_string();
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.password = Some(value),
                    None => bail!("--password can only be used with `daemon start`"),
                }
            }
            _ if arg.starts_with("--secret=") => {
                let value = arg["--secret=".len()..].to_string();
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.password = Some(value),
                    None => bail!("--secret can only be used with `daemon start`"),
                }
            }
            "--auth" => match daemon_start_cmd_mut(subcommand.as_mut()) {
                Some(cmd) => cmd.auth = true,
                None => bail!("--auth can only be used with `daemon start`"),
            },
            "--cf-team-domain" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --cf-team-domain"))?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.cf_team_domain = Some(value),
                    None => {
                        bail!("--cf-team-domain can only be used with `daemon start`")
                    }
                }
            }
            _ if split_flag_value(&arg, "--cf-team-domain=").is_some() => {
                let value = split_flag_value(&arg, "--cf-team-domain=")
                    .unwrap_or_default()
                    .to_string();
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.cf_team_domain = Some(value),
                    None => {
                        bail!("--cf-team-domain can only be used with `daemon start`")
                    }
                }
            }
            "--cf-audience" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --cf-audience"))?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.cf_audience = Some(value),
                    None => bail!("--cf-audience can only be used with `daemon start`"),
                }
            }
            _ if split_flag_value(&arg, "--cf-audience=").is_some() => {
                let value = split_flag_value(&arg, "--cf-audience=")
                    .unwrap_or_default()
                    .to_string();
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.cf_audience = Some(value),
                    None => bail!("--cf-audience can only be used with `daemon start`"),
                }
            }
            "--cf-allowed-email" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --cf-allowed-email"))?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.cf_allowed_emails.push(value),
                    None => {
                        bail!("--cf-allowed-email can only be used with `daemon start`")
                    }
                }
            }
            _ if split_flag_value(&arg, "--cf-allowed-email=").is_some() => {
                let value = split_flag_value(&arg, "--cf-allowed-email=")
                    .unwrap_or_default()
                    .to_string();
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.cf_allowed_emails.push(value),
                    None => {
                        bail!("--cf-allowed-email can only be used with `daemon start`")
                    }
                }
            }
            "--workspace" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --workspace"))?;
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.workspace = Some(PathBuf::from(value)),
                    None => bail!("--workspace can only be used with `daemon start`"),
                }
            }
            _ if split_flag_value(&arg, "--workspace=").is_some() => {
                let value = split_flag_value(&arg, "--workspace=").unwrap_or_default();
                match daemon_start_cmd_mut(subcommand.as_mut()) {
                    Some(cmd) => cmd.workspace = Some(PathBuf::from(value)),
                    None => bail!("--workspace can only be used with `daemon start`"),
                }
            }
            "-p" | "--provider" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for {arg}"))?;
                provider = Some(value);
            }
            "-m" | "--model" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for {arg}"))?;
                model = Some(value);
            }
            "--system" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --system"))?;
                system = value;
            }
            "--prompt" | "--print" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for {arg}"))?;
                prompt = Some(value);
            }
            "--json" => {
                json = true;
            }
            "--acp" => {
                acp = true;
            }
            "--continue" => {
                continue_session = true;
            }
            "--resume" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --resume"))?;
                resume = Some(value);
            }
            "--fork" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --fork"))?;
                fork = Some(value);
            }
            "--mode" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --mode"))?;
                mode = Some(value);
            }
            "--service-tier" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --service-tier"))?;
                service_tier = Some(value);
            }
            "--env-file" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --env-file"))?;
                env_file = Some(value);
            }
            "--agent" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --agent"))?;
                agents.push(value);
            }
            "--skill" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --skill"))?;
                skills.push(value);
            }
            "--add-dir" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --add-dir"))?;
                extra_dirs.push(meerai_common::settings::ExternalDirSetting {
                    path: value,
                    access: meerai_common::settings::ExternalDirAccess::Read,
                });
            }
            "--add-dir-rw" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for --add-dir-rw"))?;
                extra_dirs.push(meerai_common::settings::ExternalDirSetting {
                    path: value,
                    access: meerai_common::settings::ExternalDirAccess::ReadWrite,
                });
            }
            _ if arg.starts_with("--provider=") => {
                provider = Some(arg["--provider=".len()..].to_string());
            }
            _ if arg.starts_with("-p=") => {
                provider = Some(arg["-p=".len()..].to_string());
            }
            _ if arg.starts_with("--model=") => {
                model = Some(arg["--model=".len()..].to_string());
            }
            _ if arg.starts_with("-m=") => {
                model = Some(arg["-m=".len()..].to_string());
            }
            _ if arg.starts_with("--system=") => {
                system = arg["--system=".len()..].to_string();
            }
            _ if arg.starts_with("--prompt=") => {
                prompt = Some(arg["--prompt=".len()..].to_string());
            }
            _ if arg.starts_with("--print=") => {
                prompt = Some(arg["--print=".len()..].to_string());
            }
            _ if arg.starts_with("--resume=") => {
                resume = Some(arg["--resume=".len()..].to_string());
            }
            _ if arg.starts_with("--fork=") => {
                fork = Some(arg["--fork=".len()..].to_string());
            }
            _ if arg.starts_with("--mode=") => {
                mode = Some(arg["--mode=".len()..].to_string());
            }
            _ if arg.starts_with("--service-tier=") => {
                service_tier = Some(arg["--service-tier=".len()..].to_string());
            }
            _ if arg.starts_with("--env-file=") => {
                env_file = Some(arg["--env-file=".len()..].to_string());
            }
            _ if arg.starts_with("--agent=") => {
                agents.push(arg["--agent=".len()..].to_string());
            }
            _ if arg.starts_with("--skill=") => {
                skills.push(arg["--skill=".len()..].to_string());
            }
            _ if arg.starts_with("--add-dir=") => {
                extra_dirs.push(meerai_common::settings::ExternalDirSetting {
                    path: arg["--add-dir=".len()..].to_string(),
                    access: meerai_common::settings::ExternalDirAccess::Read,
                });
            }
            _ if arg.starts_with("--add-dir-rw=") => {
                extra_dirs.push(meerai_common::settings::ExternalDirSetting {
                    path: arg["--add-dir-rw=".len()..].to_string(),
                    access: meerai_common::settings::ExternalDirAccess::ReadWrite,
                });
            }
            other => bail!("unknown argument: {other}"),
        }
    }

    if json {
        match subcommand.as_mut() {
            Some(CliSubcommand::Daemon(
                DaemonCommand::Status { json: flag }
                | DaemonCommand::Config { json: flag }
                | DaemonCommand::Secret(DaemonSecretCommand {
                    action: DaemonSecretAction::Status { json: flag },
                    ..
                }),
            )) => *flag = true,
            _ if prompt.is_none() => bail!("--json requires --prompt or --print"),
            _ => {}
        }
    }
    let session_selectors =
        usize::from(continue_session) + usize::from(resume.is_some()) + usize::from(fork.is_some());
    if session_selectors > 1 {
        bail!("--continue, --resume, and --fork cannot be combined");
    }
    let session = if continue_session {
        SessionSelection::Continue
    } else if let Some(id) = resume {
        SessionSelection::Resume(id)
    } else if let Some(id) = fork {
        SessionSelection::Fork(id)
    } else {
        SessionSelection::New
    };
    if prompt.is_some() && subcommand.is_some() {
        bail!("--prompt/--print cannot be combined with a subcommand");
    }
    if agents.len() > 1 {
        bail!("--agent can be given only once");
    }
    if acp && (!agents.is_empty() || !skills.is_empty()) {
        bail!(
            "--acp cannot be combined with --agent or --skill; the external agent controls its own instructions"
        );
    }
    if acp && mode.is_some() {
        eprintln!(
            "Warning: --mode is ignored with --acp; the external agent controls its own modes"
        );
    }
    #[cfg(not(feature = "tui"))]
    if acp
        && prompt.is_none()
        && !matches!(
            subcommand,
            Some(CliSubcommand::Daemon(DaemonCommand::Start(_)))
        )
    {
        bail!("ACP without --prompt requires a TUI build");
    }

    Ok(CliArgs {
        subcommand,
        provider,
        model,
        system,
        prompt,
        json,
        acp,
        mode,
        service_tier,
        env_file,
        session,
        agents,
        skills,
        extra_dirs,
        show_help,
        version,
    })
}

#[cfg(test)]
mod help_tests {
    use super::*;

    #[test]
    fn help_text_is_generated_from_the_spec() {
        let help = help_text();
        for row in COMMANDS {
            assert!(help.contains(row.usage), "missing command {}", row.usage);
        }
        for row in TUI_COMMANDS {
            assert!(
                help.contains(row.usage),
                "missing TUI command {}",
                row.usage
            );
        }
        for row in OPTIONS {
            assert!(help.contains(row.usage), "missing option {}", row.usage);
        }
    }

    #[test]
    fn spec_usages_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for row in COMMANDS.iter().chain(TUI_COMMANDS).chain(OPTIONS) {
            assert!(seen.insert(row.usage), "duplicate usage {}", row.usage);
        }
    }

    #[test]
    fn parses_add_dir_and_add_dir_rw_flags() {
        let parsed = parse_args([
            "--add-dir".to_string(),
            "/tmp/ro1".to_string(),
            "--add-dir=/tmp/ro2".to_string(),
            "--add-dir-rw".to_string(),
            "/tmp/rw1".to_string(),
            "--add-dir-rw=/tmp/rw2".to_string(),
        ])
        .unwrap();
        assert_eq!(
            parsed.extra_dirs,
            vec![
                meerai_common::settings::ExternalDirSetting {
                    path: "/tmp/ro1".to_string(),
                    access: meerai_common::settings::ExternalDirAccess::Read,
                },
                meerai_common::settings::ExternalDirSetting {
                    path: "/tmp/ro2".to_string(),
                    access: meerai_common::settings::ExternalDirAccess::Read,
                },
                meerai_common::settings::ExternalDirSetting {
                    path: "/tmp/rw1".to_string(),
                    access: meerai_common::settings::ExternalDirAccess::ReadWrite,
                },
                meerai_common::settings::ExternalDirSetting {
                    path: "/tmp/rw2".to_string(),
                    access: meerai_common::settings::ExternalDirAccess::ReadWrite,
                },
            ]
        );
    }
}
