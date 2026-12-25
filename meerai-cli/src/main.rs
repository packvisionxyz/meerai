#![cfg_attr(
    not(feature = "tui"),
    allow(dead_code, unused_imports, unused_variables)
)]

mod acp_cmd;
mod auth_cmd;
mod cli;
mod config_cmd;
#[cfg(feature = "daemon")]
mod daemon_cmd;
mod headless;
mod hooks_cmd;
#[cfg(feature = "daemon")]
mod instruction_writer;
mod sessions_cmd;
mod store_cmd;
#[cfg(feature = "daemon")]
mod studio_cmd;
#[cfg(test)]
mod tests;

use std::io::{self, IsTerminal};
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use anyhow::{Result, bail};
use meerai_acp::{AGY, AcpStart, AcpWorkerConfig, preset_for_harness, spawn_acp_worker};
use meerai_agents::HookEngine;
use meerai_agents::spawn_worker;
#[cfg(test)]
use meerai_agents::{AcpChild, AcpSpawner};
use meerai_common::definitions::{AgentDefinition, SkillDefinition};
use meerai_common::hooks::{add_trusted_project, load_hooks_for_run, project_is_trusted};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::providers::{
    ProviderCatalog, RuntimeProviderState, canonical_provider_id, first_configured_provider,
    resolve_credential,
};
use meerai_common::secrets::Credential;
use meerai_common::server_config::{ServerConfig, load_server_config, server_config_path};
#[cfg(feature = "tui")]
use meerai_common::settings::Temperature;
use meerai_common::settings::{
    AppSettings, HooksSettings, default_config_dir, default_data_dir, find_project_root,
    load_project_settings, load_settings_from, merge_project_settings, save_settings_to,
};
use meerai_engine::{
    FALLBACK_PROVIDER, ProviderStreamer, SessionHost, build_policy, load_definitions_for_paths,
    non_empty_env, pick_model, resolve_approval_mode,
};
#[cfg(test)]
use meerai_engine::{
    build_workspace_toolsets, build_workspace_toolsets_for_profile, resolve_session_model,
    split_session_model,
};
#[cfg(any(feature = "tui", feature = "daemon"))]
use meerai_host::{Backend, OpenedSession, SessionRegistry};
use meerai_policy::{ApprovalMode, parse_approval_mode};
use meerai_providers::secrets::default_secret_store;
use meerai_session::{Session, SessionConfig, SessionId, default_sessions_root};
use meerai_tools::detect_execution_world;
use meerai_tools::search_as_code::ScriptRuntime;
#[cfg(feature = "tui")]
use meerai_tui::{TuiLaunchConfig, transcript_from_events};

use auth_cmd::run_auth;
use cli::{CliSubcommand, DaemonCommand, DaemonStartCommand, help_text, parse_args};
use headless::{run_headless, run_headless_channels};
use hooks_cmd::run_hooks;
#[cfg(feature = "tui")]
use sessions_cmd::empty_session_ids;
use sessions_cmd::{
    auto_prune_sessions, continue_session_id, fork_session, prune_empty_sessions, run_sessions,
};

fn agent_model_candidate(agent_model: Option<&str>) -> (Option<String>, Option<String>) {
    match meerai_common::definitions::validate_agent_model(agent_model) {
        Ok(valid) => (valid.map(str::to_string), None),
        Err(raw) => (
            None,
            Some(format!(
                "agent model '{raw}' implies a provider change; ignoring it"
            )),
        ),
    }
}

fn select_definition<'a, T>(
    flag: &str,
    kind: &str,
    id: &str,
    available: &'a [T],
    id_of: impl Fn(&T) -> &str,
) -> Result<&'a T> {
    if let Some(found) = available.iter().find(|item| id_of(item) == id) {
        return Ok(found);
    }
    let ids: Vec<&str> = available.iter().map(id_of).collect();
    let list = if ids.is_empty() {
        "(none)".to_string()
    } else {
        ids.join(", ")
    };
    bail!("unknown {flag} id '{id}'; available {kind}: {list}")
}

fn select_agent_definition<'a>(
    agents: &'a [AgentDefinition],
    id: &str,
) -> Result<&'a AgentDefinition> {
    let id = id.trim();
    if let Some(agent) = agents
        .iter()
        .find(|agent| agent.id == id && agent.mode.selectable_primary())
    {
        return Ok(agent);
    }
    if agents.iter().any(|agent| agent.id == id) {
        bail!("agent '{id}' is mode: subagent; run it through subagent-run, not --agent");
    }
    let ids: Vec<&str> = agents
        .iter()
        .filter(|agent| agent.mode.selectable_primary())
        .map(|agent| agent.id.as_str())
        .collect();
    let list = if ids.is_empty() {
        "(none)".to_string()
    } else {
        ids.join(", ")
    };
    bail!("unknown --agent id '{id}'; available agents: {list}")
}

const MAX_DEFINITION_BYTES: usize = 16 * 1024;
const MAX_DEFINITION_BLOCK_BYTES: usize = 32 * 1024;

fn capped_definition(body: &str) -> (String, bool) {
    if body.len() <= MAX_DEFINITION_BYTES {
        return (body.to_string(), false);
    }
    let end = meerai_core::text::floor_char_boundary(body, MAX_DEFINITION_BYTES);
    (
        format!("{}\n... [definition truncated]", &body[..end]),
        true,
    )
}

fn compose_definition_prompt(
    mut system: String,
    skills: &[&SkillDefinition],
    agent: Option<&AgentDefinition>,
    catalog: &[SkillDefinition],
) -> String {
    let mut block = String::new();
    if let Some(index) = meerai_agents::prompt::skill_index(catalog) {
        block.push_str("\n\n");
        block.push_str(&index);
    }
    let mut truncated = false;
    for skill in skills {
        let (body, cut) = capped_definition(&skill.body);
        truncated |= cut;
        block.push_str(&format!(
            "\n\n## Skill instructions ({})\n\n{}",
            skill.id, body
        ));
    }
    if let Some(agent) = agent {
        let (body, cut) = capped_definition(&agent.prompt);
        truncated |= cut;
        block.push_str(&format!(
            "\n\n## Agent instructions ({})\n\n{}",
            agent.id, body
        ));
    }
    if block.len() > MAX_DEFINITION_BLOCK_BYTES {
        let end = meerai_core::text::floor_char_boundary(&block, MAX_DEFINITION_BLOCK_BYTES);
        block.truncate(end);
        block.push_str("\n... [definition block truncated]");
        truncated = true;
    }
    if truncated {
        eprintln!(
            "warning: agent and skill instructions exceed the definition cap (16 KiB per definition, 32 KiB total) and were truncated"
        );
    }
    system.push_str(&block);
    system
}

fn dotenv_flag_enabled(value: Option<&str>) -> bool {
    match value.map(str::trim).map(str::to_ascii_lowercase) {
        Some(flag) => matches!(flag.as_str(), "1" | "true" | "yes"),
        None => false,
    }
}

fn env_flag(key: &str) -> bool {
    dotenv_flag_enabled(std::env::var(key).ok().as_deref())
}

fn prompt_project_hook_trust(
    hooks_path: &Path,
    project_root: &Path,
    config_dir: Option<&Path>,
    user_settings: &mut AppSettings,
) -> bool {
    eprintln!("Project hooks found at {}", hooks_path.display());
    eprintln!("Hooks run arbitrary commands as you. Trust this project? [y/N]");
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    let answer = answer.trim().to_ascii_lowercase();
    if answer != "y" && answer != "yes" {
        return false;
    }
    let Some(dir) = config_dir else {
        let hooks = user_settings
            .hooks
            .get_or_insert_with(HooksSettings::default);
        add_trusted_project(&mut hooks.trusted_projects, project_root);
        return true;
    };

    let mut disk_settings = match load_settings_from(dir) {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("Warning: failed to save project hook trust: {err:#}");
            return false;
        }
    };
    let trusted = {
        let hooks = disk_settings
            .hooks
            .get_or_insert_with(HooksSettings::default);
        add_trusted_project(&mut hooks.trusted_projects, project_root);
        hooks.trusted_projects.clone()
    };
    if let Err(err) = save_settings_to(dir, &disk_settings) {
        eprintln!("Warning: failed to save project hook trust: {err:#}");
        return false;
    }
    let hooks = user_settings
        .hooks
        .get_or_insert_with(HooksSettings::default);
    hooks.trusted_projects = trusted;
    true
}

fn prompt_project_mcp_trust(
    project_root: &Path,
    config_dir: Option<&Path>,
    user_settings: &mut AppSettings,
) -> bool {
    let (project, hash, _) = meerai_mcp::load_project_config(project_root);
    let Some(config) = project else {
        return false;
    };
    let Some(hash) = hash else {
        return false;
    };
    let names: Vec<&str> = config
        .servers
        .iter()
        .map(|server| server.name.as_str())
        .collect();
    eprintln!(
        "Project {} declares MCP server(s): {}",
        meerai_mcp::MCP_CONFIG_FILE,
        names.join(", ")
    );
    eprintln!("MCP servers can run commands and reach the network as you.");
    eprintln!(
        "Trusting the file lets it tighten a server you declare yourself. A project file cannot add a server, so list any new server in your own {} first.",
        meerai_mcp::MCP_CONFIG_FILE
    );
    eprintln!("Trust this project's MCP servers? [y/N]");
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    let answer = answer.trim().to_ascii_lowercase();
    if answer != "y" && answer != "yes" {
        return false;
    }
    let Some(dir) = config_dir else {
        let mcp = user_settings.mcp.get_or_insert_with(Default::default);
        return mcp.trust_project(project_root, &hash);
    };

    let mut disk_settings = match load_settings_from(dir) {
        Ok(settings) => settings,
        Err(err) => {
            eprintln!("Warning: failed to save project mcp trust: {err:#}");
            return false;
        }
    };
    disk_settings
        .mcp
        .get_or_insert_with(Default::default)
        .trust_project(project_root, &hash);
    if let Err(err) = save_settings_to(dir, &disk_settings) {
        eprintln!("Warning: failed to save project mcp trust: {err:#}");
        return false;
    }
    let mcp = user_settings.mcp.get_or_insert_with(Default::default);
    mcp.trust_project(project_root, &hash);
    true
}

fn load_dotenv(explicit: Option<&Path>) -> Result<()> {
    if let Some(path) = explicit {
        if !path.is_file() {
            bail!("env file not found: {}", path.display());
        }
        dotenvy::from_path(path)
            .map_err(|err| anyhow::anyhow!("failed to load env file {}: {err}", path.display()))?;
        return Ok(());
    }
    let value = std::env::var("MEERAI_LOAD_DOTENV").ok();
    if dotenv_flag_enabled(value.as_deref()) {
        dotenvy::dotenv().ok();
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = parse_args(std::env::args().skip(1))?;
    load_dotenv(cli.env_file.as_deref().map(Path::new))?;

    if cli.show_help {
        println!("{}", help_text());
        return Ok(());
    }

    if cli.version {
        println!("meerai {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    if let Some(CliSubcommand::Config {
        profile,
        ref command,
    }) = cli.subcommand
    {
        return config_cmd::run(profile, command);
    }

    if let Some(CliSubcommand::Auth { profile, command }) = cli.subcommand {
        return run_auth(profile, command).await;
    }

    match cli.subcommand.as_ref() {
        Some(CliSubcommand::Memory(command)) => return store_cmd::run_memory(command.clone()),
        Some(CliSubcommand::Routes(command)) => return store_cmd::run_routes(command.clone()),
        Some(CliSubcommand::Pack(command)) => return store_cmd::run_pack(command.clone()),
        Some(CliSubcommand::Daemon(DaemonCommand::Config { json })) => {
            return run_daemon_config(*json);
        }
        #[cfg(feature = "daemon")]
        Some(CliSubcommand::Daemon(DaemonCommand::Status { json })) => {
            return daemon_cmd::run_daemon_status(*json);
        }
        #[cfg(feature = "daemon")]
        Some(CliSubcommand::Daemon(DaemonCommand::Stop)) => {
            return daemon_cmd::run_daemon_stop().await;
        }
        #[cfg(feature = "daemon")]
        Some(CliSubcommand::Daemon(DaemonCommand::Secret(secret_cmd))) => {
            return daemon_cmd::run_daemon_secret(secret_cmd.clone());
        }
        #[cfg(not(feature = "daemon"))]
        Some(CliSubcommand::Daemon(
            DaemonCommand::Status { .. } | DaemonCommand::Stop | DaemonCommand::Secret(_),
        )) => {
            bail!("meerai daemon requires a build with the `daemon` feature enabled");
        }
        #[cfg(feature = "daemon")]
        Some(CliSubcommand::Studio(studio_cmd)) => {
            return studio_cmd::run_studio(studio_cmd.clone()).await;
        }
        #[cfg(not(feature = "daemon"))]
        Some(CliSubcommand::Studio(_)) => {
            bail!("meerai studio requires a build with the `daemon` feature enabled");
        }
        _ => {}
    }

    let daemon_cmd_ref = match cli.subcommand.as_ref() {
        Some(CliSubcommand::Daemon(DaemonCommand::Start(cmd))) => Some(cmd.as_ref()),
        _ => None,
    };
    let is_daemon = daemon_cmd_ref.is_some();
    #[cfg(not(feature = "daemon"))]
    if is_daemon {
        bail!("meerai daemon requires a build with the `daemon` feature enabled");
    }

    if let Some(CliSubcommand::Sessions(command)) = cli.subcommand.as_ref() {
        return run_sessions(command).await;
    }

    let paths = RuntimePaths::resolve(RuntimeProfile::Agent);
    let config_dir = paths.config_dir.clone().or_else(default_config_dir);
    let data_dir = paths.data_dir.clone().or_else(default_data_dir);
    let workspace_root = resolve_launch_workspace(daemon_cmd_ref, config_dir.as_deref())?;
    let project_root = find_project_root(&workspace_root);

    if let Some(CliSubcommand::Acp(command)) = cli.subcommand.as_ref() {
        return acp_cmd::run(*command, &workspace_root).await;
    }

    let definitions = load_definitions_for_paths(&paths, &project_root);
    for warning in &definitions.warnings {
        eprintln!("Warning: {warning}");
    }
    let project_settings_path = project_root.join(".meerai").join("settings.yml");
    let mut user_settings = config_dir
        .as_deref()
        .and_then(|dir| load_settings_from(dir).ok())
        .unwrap_or_default();
    if let Some(CliSubcommand::Hooks(command)) = cli.subcommand {
        return run_hooks(
            command,
            config_dir.as_deref(),
            &project_root,
            &mut user_settings,
        );
    }

    let mut settings = user_settings.clone();
    match load_project_settings(&project_root) {
        Ok(Some(project)) => {
            let (merged, warnings) = merge_project_settings(user_settings.clone(), project);
            for warning in warnings {
                eprintln!("Warning: {warning}");
            }
            settings = merged;
        }
        Ok(None) => {}
        Err(err) => {
            eprintln!(
                "Warning: ignoring project settings ({}): {err:#}",
                project_settings_path.display()
            );
        }
    }

    let (mut catalog, warnings) = ProviderCatalog::load_for_profile_checked(&paths);
    for warning in warnings {
        eprintln!("Warning: {warning}");
    }
    catalog.apply_settings(&settings);

    #[cfg(feature = "tui")]
    {
        let (palette, theme_warnings) =
            meerai_tui::theme::Palette::from_settings(&settings.theme.clone().unwrap_or_default());
        for warning in theme_warnings {
            eprintln!("Warning: {warning}");
        }
        meerai_tui::theme::install(palette);
    }

    let secrets = default_secret_store(data_dir.as_deref())?;

    let mut selected_agents = Vec::new();
    for id in &cli.agents {
        selected_agents.push(select_agent_definition(&definitions.agents, id)?);
    }
    let mut selected_skills = Vec::new();
    for id in &cli.skills {
        selected_skills.push(select_definition(
            "--skill",
            "skills",
            id,
            &definitions.skills,
            |skill| skill.id.as_str(),
        )?);
    }
    let selected_agent = selected_agents.first().copied();
    if let Some(agent) = selected_agent
        && agent.steps.is_some()
    {
        eprintln!(
            "Note: agent '{}' sets steps; that field is not applied yet",
            agent.id
        );
    }

    if cli.prompt.is_none()
        && !is_daemon
        && (!io::stdin().is_terminal() || !io::stdout().is_terminal())
    {
        bail!("no terminal detected; use --prompt \"...\" for headless mode (see --help)");
    }
    #[cfg(not(feature = "tui"))]
    if cli.prompt.is_none() && !is_daemon {
        bail!("this build has no TUI support; use --prompt \"...\" for headless mode");
    }

    let env_provider = non_empty_env("MEERAI_PROVIDER");
    let explicit_provider = cli.provider.is_some() || env_provider.is_some();
    let mut active_provider = cli
        .provider
        .clone()
        .or(env_provider)
        .or_else(|| settings.active_provider.clone())
        .or_else(|| first_configured_provider(&catalog, secrets.as_ref()))
        .map(|p| canonical_provider_id(&p))
        .unwrap_or_else(|| FALLBACK_PROVIDER.to_string());

    let (agent_model, agent_model_warning) =
        agent_model_candidate(selected_agent.and_then(|agent| agent.model.as_deref()));
    if let Some(warning) = agent_model_warning {
        eprintln!("Warning: {warning}");
    }
    let env_model = non_empty_env("MEERAI_MODEL");
    let explicit_model =
        cli.model.is_some() || env_model.is_some() || agent_model.as_deref().is_some();

    let mut active_model = pick_model(
        cli.model.as_deref(),
        env_model.as_deref(),
        agent_model.as_deref(),
        settings.active_model.as_deref(),
    )
    .or_else(|| {
        settings
            .provider_model(&active_provider)
            .map(str::to_string)
    })
    .or_else(|| catalog.default_model_for_provider(&active_provider))
    .unwrap_or_default();

    settings.active_provider = Some(active_provider.clone());
    settings.active_model = (!active_model.trim().is_empty()).then(|| active_model.clone());
    user_settings.active_provider = Some(active_provider.clone());
    user_settings.active_model = (!active_model.trim().is_empty()).then(|| active_model.clone());

    let env_service_tier = non_empty_env("MEERAI_SERVICE_TIER");
    if let Some(raw) = cli.service_tier.as_deref().or(env_service_tier.as_deref()) {
        let tier = meerai_common::settings::ServiceTier::parse(raw).ok_or_else(|| {
            anyhow::anyhow!("unknown service tier '{raw}' (use standard or flex)")
        })?;
        settings
            .context
            .get_or_insert_with(Default::default)
            .service_tier = Some(tier);
    }

    let sensitive_env_vars = catalog.sensitive_env_vars();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings, catalog,
    )));
    if let Ok(mut rt) = runtime.write() {
        let plan_usage = {
            let provider = rt.active_provider_info();
            matches!(
                resolve_credential(&provider, secrets.as_ref())
                    .ok()
                    .flatten(),
                Some(Credential::OAuth(_))
            )
        };
        rt.plan_usage = plan_usage;
    }
    if let Err(err) =
        meerai_providers::oauth::ensure_fresh_credential(secrets.as_ref(), &active_provider).await
    {
        eprintln!("Warning: ChatGPT plan credential: {err:#}");
    }
    let approval_mode =
        resolve_approval_mode(cli.mode.as_deref(), settings.approval_mode.as_deref())?;
    let policy = build_policy(
        approval_mode,
        settings.permissions.as_ref(),
        &workspace_root,
    )?;
    for warning in policy.warnings() {
        eprintln!("Warning: {warning}");
    }

    let session_config = SessionConfig::new(workspace_root.clone());
    #[cfg(feature = "tui")]
    let (reuse_empty, restore_ids) = if cli.prompt.is_none()
        && !is_daemon
        && matches!(cli.session, cli::SessionSelection::New)
    {
        let restored = meerai_common::settings::open_store_for_config_dir(config_dir.as_deref())
            .map(|store| meerai_tui::tabs::restored_tabs_for(&store, &workspace_root))
            .unwrap_or_default();
        let mut candidates = Vec::with_capacity(restored.sessions.len() + 1);
        if let Some(hint) = restored.empty_session.clone() {
            candidates.push(hint);
        }
        for id in &restored.sessions {
            if !candidates.contains(id) {
                candidates.push(id.clone());
            }
        }
        let empty = empty_session_ids(&default_sessions_root(), &candidates).await;
        let reuse = empty.first().cloned();
        let restore = restored
            .sessions
            .into_iter()
            .filter(|id| !empty.contains(id))
            .collect();
        (reuse, restore)
    } else {
        (None, Vec::new())
    };
    #[cfg(not(feature = "tui"))]
    let (reuse_empty, restore_ids): (Option<SessionId>, Vec<SessionId>) = (None, Vec::new());

    let daemon_without_session =
        is_daemon && cli.prompt.is_none() && matches!(cli.session, cli::SessionSelection::New);

    let session = match &cli.session {
        cli::SessionSelection::Continue => {
            let root = default_sessions_root();
            let id = continue_session_id(&root).await?;
            Session::open(&session_config, id, workspace_root.clone()).await?
        }
        cli::SessionSelection::Resume(raw) => {
            let id = SessionId::parse(raw)?;
            Session::open(&session_config, id, workspace_root.clone()).await?
        }
        cli::SessionSelection::Fork(raw) => {
            let root = default_sessions_root();
            fork_session(&root, &workspace_root, raw, None).await?
        }
        cli::SessionSelection::New if daemon_without_session => {
            Session::memory(SessionId::new(), workspace_root.clone())
        }
        cli::SessionSelection::New => {
            if let Some(id) = reuse_empty {
                match Session::open(&session_config, id, workspace_root.clone()).await {
                    Ok(session) => session,
                    Err(_) => {
                        Session::open_or_create(
                            &session_config,
                            SessionId::new(),
                            workspace_root.clone(),
                        )
                        .await?
                    }
                }
            } else {
                Session::open_or_create(&session_config, SessionId::new(), workspace_root.clone())
                    .await?
            }
        }
    };

    let stored = session.meta();
    let stored_acp_preset = stored.harness.as_deref().and_then(preset_for_harness);
    let session_is_acp = stored_acp_preset.is_some();
    if !session_is_acp {
        if !explicit_provider
            && let Some(provider) = stored
                .provider
                .as_deref()
                .map(str::trim)
                .filter(|provider| !provider.is_empty())
        {
            active_provider = canonical_provider_id(provider);
        }
        if !explicit_model
            && let Some(model) = stored
                .model
                .as_deref()
                .map(str::trim)
                .filter(|model| !model.is_empty())
        {
            active_model = model.to_string();
        }
        if !explicit_model
            && explicit_provider
            && let Ok(rt) = runtime.read()
        {
            active_model = settings
                .provider_model(&active_provider)
                .map(str::to_string)
                .or_else(|| rt.catalog.default_model_for_provider(&active_provider))
                .unwrap_or(active_model);
        }
        session.set_provider(&active_provider).await?;
        if !active_model.trim().is_empty() {
            session.set_model(&active_model).await?;
        }
        if let Ok(mut rt) = runtime.write() {
            rt.active_provider = active_provider.clone();
        }
        settings.active_provider = Some(active_provider.clone());
        settings.active_model = (!active_model.trim().is_empty()).then(|| active_model.clone());
    }
    let approval_mode = if cli.mode.is_some() {
        approval_mode
    } else {
        session
            .meta()
            .approval_mode
            .as_deref()
            .and_then(parse_approval_mode)
            .unwrap_or(approval_mode)
    };
    let _ = session.set_approval_mode(approval_mode.label()).await;
    if !daemon_without_session {
        prune_empty_sessions(session.id(), &restore_ids).await;
        auto_prune_sessions(&settings, session.id(), &restore_ids).await;
    }

    let use_acp = cli.acp || session_is_acp;
    if use_acp && matches!(approval_mode, ApprovalMode::Plan) {
        bail!("ACP cannot run in plan mode; the external agent cannot be made read-only");
    }
    if use_acp
        && matches!(
            cli.session,
            cli::SessionSelection::Continue | cli::SessionSelection::Resume(_)
        )
        && !session_is_acp
    {
        bail!("selected session is not an ACP session; remove --acp to resume it natively");
    }
    let acp_start = if matches!(cli.session, cli::SessionSelection::Fork(_)) {
        AcpStart::New
    } else {
        session
            .meta()
            .remote_session_id
            .clone()
            .map(|id| AcpStart::Load { session_id: id })
            .unwrap_or(AcpStart::New)
    };

    let execution_world = detect_execution_world(true).await;
    if let Some(warning) = execution_world.warning() {
        eprintln!("Warning: {warning}");
    }

    let script_runtime = ScriptRuntime::detect();
    let memory_bytes = settings
        .context
        .as_ref()
        .and_then(|context| context.memory_prompt_bytes)
        .unwrap_or(meerai_store::DEFAULT_MEMORY_PROMPT_BYTES as u64)
        as usize;
    let memory_block = meerai_common::settings::open_store_for_config_dir(config_dir.as_deref())
        .ok()
        .and_then(|store| meerai_agents::load_memory_prompt(&store, &project_root, memory_bytes));
    let base_system = meerai_agents::prompt::compose_system_prompt_with_memory(
        &cli.system,
        &workspace_root,
        memory_block.as_deref(),
    )
    .await;
    let base_system = meerai_agents::prompt::append_script_guidance(
        base_system,
        script_runtime.map(ScriptRuntime::program),
    );
    let initial_system = compose_definition_prompt(
        base_system.clone(),
        &selected_skills,
        selected_agent,
        &definitions.skills,
    );
    let launch_definitions = initial_system
        .strip_prefix(base_system.as_str())
        .unwrap_or_default()
        .to_string();

    let hooks_enabled = settings
        .hooks
        .as_ref()
        .and_then(|hooks| hooks.enabled)
        .unwrap_or(true);
    let mut trust_project = env_flag("MEERAI_TRUST_PROJECT_HOOKS")
        || settings
            .hooks
            .as_ref()
            .and_then(|hooks| hooks.trust_project)
            .unwrap_or(false)
        || settings
            .hooks
            .as_ref()
            .is_some_and(|hooks| project_is_trusted(&hooks.trusted_projects, &project_root));
    let project_hooks_path = project_root.join(".meerai").join("hooks.json");
    if hooks_enabled
        && !trust_project
        && project_hooks_path.exists()
        && cli.prompt.is_none()
        && io::stdin().is_terminal()
        && prompt_project_hook_trust(
            &project_hooks_path,
            &project_root,
            config_dir.as_deref(),
            &mut user_settings,
        )
    {
        trust_project = true;
        let hooks = settings.hooks.get_or_insert_with(HooksSettings::default);
        add_trusted_project(&mut hooks.trusted_projects, &project_root);
    }
    if hooks_enabled && project_hooks_path.exists() && !trust_project {
        eprintln!(
            "Warning: ignoring project hooks: run `meerai hooks trust`, set MEERAI_TRUST_PROJECT_HOOKS=1, or set hooks.trust_project: true"
        );
    }
    let mcp_project_present = project_root.join(meerai_mcp::MCP_CONFIG_FILE).is_file();
    let (_, current_mcp_hash, _) = meerai_mcp::load_project_config(&project_root);
    let mcp_already_trusted = current_mcp_hash.as_deref().is_some_and(|hash| {
        settings
            .mcp
            .as_ref()
            .and_then(|mcp| mcp.trusted_hash(&project_root))
            == Some(hash)
    });
    if mcp_project_present
        && !mcp_already_trusted
        && cli.prompt.is_none()
        && io::stdin().is_terminal()
        && prompt_project_mcp_trust(&project_root, config_dir.as_deref(), &mut user_settings)
        && let Some(mcp) = user_settings.mcp.as_ref()
    {
        settings.mcp = Some(mcp.clone());
    }
    let mcp_trusted = settings
        .mcp
        .as_ref()
        .and_then(|mcp| mcp.trusted_hash(&project_root));
    let mcp_report = meerai_mcp::build_setup(config_dir.as_deref(), &project_root, mcp_trusted);
    for warning in &mcp_report.warnings {
        eprintln!("Warning: {warning}");
    }
    let hooks = if hooks_enabled {
        let (entries, hook_warnings) = load_hooks_for_run(
            config_dir.as_deref(),
            &project_root,
            settings.hooks.as_ref(),
        );
        for warning in &hook_warnings {
            eprintln!("Warning: {warning}");
        }
        Arc::new(HookEngine::new(entries))
    } else {
        Arc::new(HookEngine::default())
    };

    let sandbox_active = execution_world.is_sandboxed();
    let sandbox_kind = execution_world.kind().to_string();
    let sandbox_warning = execution_world.warning().map(str::to_string);

    let extra_external_dirs: Vec<meerai_common::settings::ExternalDirSetting> = cli
        .extra_dirs
        .iter()
        .filter_map(|entry| {
            let raw = entry.path.trim();
            if raw.is_empty() {
                return None;
            }
            let expanded = if raw == "~" {
                meerai_core::env::home_dir()?
            } else if let Some(rest) = raw.strip_prefix("~/") {
                meerai_core::env::home_dir()?.join(rest)
            } else {
                let path = Path::new(raw);
                if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    workspace_root.join(path)
                }
            };
            Some(meerai_common::settings::ExternalDirSetting {
                path: expanded.display().to_string(),
                access: entry.access,
            })
        })
        .collect();

    let mut host_settings = settings.clone();
    host_settings.external_dirs = extra_external_dirs;
    let host = Arc::new(SessionHost {
        paths: paths.clone(),
        workspace_root: workspace_root.clone(),
        session_config,
        runtime: runtime.clone(),
        secrets: secrets.clone(),
        settings: host_settings,
        user_settings: std::sync::Mutex::new(user_settings.clone()),
        streamer: Arc::new(ProviderStreamer::new(
            runtime.clone(),
            secrets.clone(),
            active_provider.clone(),
        )),
        approval_mode,
        execution_world,
        sensitive_env_vars,
        hooks,
        custom_agents: definitions.agents.clone(),
        skill_catalog: Arc::new(definitions.skills.clone()),
        base_system,
        launch_system: cli.system.clone(),
        launch_definitions: launch_definitions.clone(),
        script_runtime,
        default_provider: active_provider.clone(),
        default_model: active_model.clone(),
        mcp: Arc::new(tokio::sync::Mutex::new(std::collections::BTreeMap::new())),
        mcp_runtime: Default::default(),
        shared_routing: None,
        hub_toolset_factory: None,
        studio_toolset_slot: None,
        studio_env_resolver_slot: None,
        studio_network_resolver_slot: None,
        hub_env_resolver_factory: None,
        hub_network_resolver_factory: None,
        hub_secret_values_factory: None,
        llama_server: Arc::new(meerai_providers::llama_server::LlamaServerManager::default()),
        hf_download: Arc::new(meerai_providers::hf_download::HfDownloadManager::default()),
        probed_load_states: std::sync::Mutex::new(std::collections::HashMap::new()),
    });

    let explicit_system_override =
        !cli.system.trim().is_empty() || !cli.agents.is_empty() || !cli.skills.is_empty();

    if let Some(prompt) = cli.prompt {
        if use_acp {
            let (cmd_tx, event_rx) = spawn_acp_worker(AcpWorkerConfig {
                session,
                preset: stored_acp_preset.unwrap_or(AGY),
                cwd: workspace_root.clone(),
                start: acp_start,
            });
            let exit_code = run_headless_channels(cmd_tx, event_rx, prompt, cli.json).await?;
            std::process::exit(exit_code);
        }
        let mut agent = host
            .build_agent(
                session,
                &active_provider,
                &active_model,
                initial_system.clone(),
                approval_mode,
            )
            .await?;
        if explicit_system_override {
            agent.set_system_prompt(initial_system);
        }
        agent.set_loop_auto_continue(false);
        if let Err(err) =
            meerai_providers::oauth::ensure_fresh_credential(secrets.as_ref(), &active_provider)
                .await
        {
            eprintln!("Warning: ChatGPT plan credential: {err:#}");
        }
        let exit_code = run_headless(agent, prompt, cli.json).await?;
        std::process::exit(exit_code);
    }

    #[cfg(any(feature = "tui", feature = "daemon"))]
    let opened = if use_acp {
        host.build_acp_opened_session(session, stored_acp_preset.unwrap_or(AGY), acp_start)?
    } else {
        let meta = session.meta();
        let events = session.events();
        let mut agent = host
            .build_agent(
                session,
                &active_provider,
                &active_model,
                initial_system.clone(),
                approval_mode,
            )
            .await?;
        if explicit_system_override {
            agent.set_system_prompt(initial_system);
        }
        let session_effort = agent
            .harness()
            .and_then(|harness| harness.config.effort)
            .or_else(|| {
                user_settings
                    .context
                    .as_ref()
                    .and_then(|context| context.effort)
            });
        let session_temperature = agent
            .harness()
            .and_then(|harness| harness.config.temperature)
            .and_then(|value| meerai_common::settings::Temperature::new(value).effective())
            .map(meerai_common::settings::Temperature::new)
            .or_else(|| {
                user_settings
                    .context
                    .as_ref()
                    .and_then(|context| context.temperature)
            });
        let (cmd_tx, event_rx) = spawn_worker(agent);
        OpenedSession {
            session_id: meta.id,
            title: meta.title,
            backend: Backend::Native,
            provider: active_provider.clone(),
            model: active_model.clone(),
            approval_mode,
            transient: false,
            effort: session_effort,
            temperature: session_temperature,
            cwd: meta.cwd,
            events,
            cmd_tx,
            event_rx,
        }
    };

    #[cfg(feature = "daemon")]
    if let Some(daemon_cmd) = match cli.subcommand {
        Some(CliSubcommand::Daemon(DaemonCommand::Start(cmd))) => Some(*cmd),
        _ => None,
    } {
        let opened = (!daemon_without_session).then_some(opened);
        return daemon_cmd::run_daemon_start(
            daemon_cmd,
            host,
            opened,
            &paths,
            cli.provider,
            cli.model,
        )
        .await;
    }

    #[cfg(feature = "tui")]
    let update_available = meerai_tui::update::check_latest().await;

    #[cfg(feature = "tui")]
    {
        let registry = SessionRegistry::new();
        let exit = meerai_tui::run_tui(
            opened.cmd_tx,
            opened.event_rx,
            TuiLaunchConfig {
                initial_session_id: opened.session_id,
                initial_session_title: opened.title,
                initial_backend: opened.backend,
                initial_provider: opened.provider,
                initial_model: opened.model,
                workspace_root,
                runtime,
                secrets,
                settings: user_settings,
                context_temperature: settings
                    .context
                    .as_ref()
                    .and_then(|context| context.temperature)
                    .and_then(Temperature::effective),
                context_effort: settings.context.as_ref().and_then(|context| context.effort),
                explicit_context_window: settings
                    .context
                    .as_ref()
                    .and_then(|context| context.context_window_tokens),
                config_dir,
                approval_mode: opened.approval_mode,
                initial_transcript: transcript_from_events(&opened.events),
                initial_events: opened.events,
                agents: definitions
                    .agents
                    .into_iter()
                    .filter(|agent| agent.mode.selectable_primary())
                    .collect(),
                skills: definitions.skills,
                session_opener: Some(host),
                update_available,
                restore_sessions: restore_ids,
                launch_system: cli.system,
                launch_definitions,
                sandbox_active,
                sandbox_kind,
                sandbox_warning,
                workspace_query: None,
                registry: Some(registry),
            },
        )
        .await?;
        print!(
            "{}",
            exit_summary(exit.session_id.as_str(), exit.title.as_deref())
        );
        return Ok(());
    }

    #[cfg(not(any(feature = "tui", feature = "daemon")))]
    {
        let _ = session;
        let _ = initial_system;
        Ok(())
    }
    #[cfg(all(not(feature = "tui"), feature = "daemon"))]
    {
        let _ = opened;
        let _ = restore_ids;
        let _ = launch_definitions;
        let _ = sandbox_active;
        let _ = sandbox_kind;
        let _ = sandbox_warning;
        Ok(())
    }
}

fn resolve_launch_workspace(
    daemon_cmd: Option<&DaemonStartCommand>,
    config_dir: Option<&Path>,
) -> Result<std::path::PathBuf> {
    if let Some(cmd) = daemon_cmd {
        if let Some(explicit) = &cmd.workspace {
            if !explicit.is_dir() {
                bail!("workspace directory does not exist: {}", explicit.display());
            }
            return Ok(explicit.clone());
        }
        if let Some(dir) = config_dir
            && let Some(cfg) = load_server_config(dir)?
            && let Some(default_ws) = cfg.default_workspace
        {
            if !default_ws.is_dir() {
                bail!(
                    "configured default_workspace does not exist: {}",
                    default_ws.display()
                );
            }
            return Ok(default_ws);
        }
    }
    Ok(std::env::current_dir()?)
}

fn run_daemon_config(json: bool) -> Result<()> {
    let paths = RuntimePaths::resolve(RuntimeProfile::Agent);
    let config_dir = paths.config_dir.or_else(default_config_dir);
    let (path_display, cfg, exists) = match config_dir.as_deref() {
        Some(dir) => {
            let path = server_config_path(dir);
            let loaded = load_server_config(dir)?;
            (
                Some(path.display().to_string()),
                loaded.clone().unwrap_or_default(),
                loaded.is_some(),
            )
        }
        None => (None, ServerConfig::default(), false),
    };
    if json {
        let payload = serde_json::json!({
            "path": path_display,
            "exists": exists,
            "config": cfg,
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else {
        if let Some(path) = path_display {
            println!("# path: {path} (exists: {exists})");
        }
        print!("{}", serde_yaml::to_string(&cfg)?);
    }
    Ok(())
}

#[cfg(feature = "tui")]
fn exit_summary(session_id: &str, title: Option<&str>) -> String {
    let session = title.filter(|t| !t.trim().is_empty()).unwrap_or(session_id);
    let logo = meerai_tui::logo::ansi()
        .lines()
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("\n{logo}\n\n  Session   {session}\n  Continue  meerai --resume {session_id}\n")
}

#[cfg(test)]
struct CliAcpSpawner;

#[cfg(test)]
impl AcpSpawner for CliAcpSpawner {
    fn spawn(&self, _agent: &str, session: Session, cwd: PathBuf) -> AcpChild {
        let (cmd_tx, event_rx) = spawn_acp_worker(AcpWorkerConfig {
            session,
            preset: AGY,
            cwd,
            start: AcpStart::New,
        });
        AcpChild { cmd_tx, event_rx }
    }
}
