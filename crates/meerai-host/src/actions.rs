use std::path::Path;

use anyhow::{Context, Result, bail};
use meerai_agents::{AgentCommand, SubagentSpec};
use meerai_policy::ApprovalMode;
use meerai_store::{ModelRoute, NewProjectMemory, ProjectMemory, ProjectMemoryKind, TaskType};
use tokio::sync::mpsc;

use crate::session::{HostDefinitionsDiagnostics, HostMcpServerInfo, SessionOpener};

#[derive(Clone, Debug, PartialEq)]
pub enum HostAction {
    InspectContext,
    ResumeLoop,
    PinTurn {
        turn_id: String,
        pinned: bool,
    },
    SetContextPolicy {
        verbatim_window_turns: Option<usize>,
        reasoning_pruning: Option<bool>,
        clear_old_tool_results: Option<bool>,
    },
    Summarize {
        focus: Option<String>,
        from_turn_id: Option<String>,
    },
    ReadBlob {
        blob_key: String,
    },
    ListMemories {
        query: Option<String>,
    },
    Remember {
        note: String,
    },
    ForgetMemory {
        id: String,
    },
    PinMemory {
        id: String,
        pinned: bool,
    },
    CompactMemories {
        include_pinned: bool,
    },
    ListRoutes,
    SetRoute {
        task_type: String,
        provider: String,
        model: String,
        effort: Option<String>,
        max_cost_usd: Option<f64>,
        max_tokens_per_turn: Option<u64>,
        max_concurrency: Option<usize>,
    },
    ClearRoute {
        task_type: String,
    },
    ListPacks,
    ListMcpServers,
    McpTrustProject,
    McpRevokeProject,
    McpReload,
    McpAuthStatus {
        server: Option<String>,
    },
    McpAuthStart {
        server: String,
    },
    McpAuthComplete {
        server: String,
        callback_input: String,
    },
    McpAuthStoreBearer {
        server: String,
        token: String,
    },
    McpAuthClear {
        server: String,
    },
    InstallPack {
        source: String,
        rev: Option<String>,
    },
    SetPackEnabled {
        id: String,
        enabled: bool,
    },
    SetPackTrusted {
        id: String,
        trusted: bool,
    },
    PinPack {
        id: String,
        rev: String,
    },
    RemovePack {
        id: String,
    },
    Definitions,
    SpawnSubagent {
        spec: SubagentSpec,
    },
    CancelSubagent {
        item_id: String,
    },
    OpenInEditor {
        path: String,
        line: Option<u32>,
    },
    ResetVault,
}

pub struct HostActionContext<'a> {
    pub opener: &'a dyn SessionOpener,
    pub project_root: &'a Path,
    /// Scope for MCP configuration, trust, and registry lookup. It follows the
    /// session's own workspace, not the launcher directory.
    pub mcp_project_root: &'a Path,
    pub session_id: Option<&'a meerai_session::SessionId>,
    pub cmd_tx: Option<&'a mpsc::UnboundedSender<AgentCommand>>,
}

impl HostAction {
    pub fn touches_mcp(&self) -> bool {
        matches!(
            self,
            Self::ListMcpServers
                | Self::McpTrustProject
                | Self::McpRevokeProject
                | Self::McpReload
                | Self::McpAuthStatus { .. }
                | Self::McpAuthStart { .. }
                | Self::McpAuthComplete { .. }
                | Self::McpAuthStoreBearer { .. }
                | Self::McpAuthClear { .. }
        )
    }
}

pub fn parse_host_action(raw: &str) -> Option<HostAction> {
    let trimmed = raw.trim();
    let (command, rest) = trimmed
        .split_once(char::is_whitespace)
        .map_or((trimmed, ""), |(command, rest)| (command, rest.trim()));
    match command {
        "/context" => Some(HostAction::InspectContext),
        "/loop" => (rest == "resume").then_some(HostAction::ResumeLoop),
        "/pin-turn" => parse_pin_turn(rest),
        "/context-policy" => parse_context_policy(rest),
        "/summarize" => parse_summarize(rest),
        "/blob" => parse_id(rest).map(|blob_key| HostAction::ReadBlob { blob_key }),
        "/memory" => Some(HostAction::ListMemories {
            query: (!rest.is_empty()).then(|| rest.to_string()),
        }),
        "/remember" => (!rest.is_empty()).then(|| HostAction::Remember {
            note: rest.to_string(),
        }),
        "/forget" => parse_id(rest).map(|id| HostAction::ForgetMemory { id }),
        "/pin" => {
            let mut parts = rest.split_whitespace();
            let id = parts.next()?.to_string();
            let pinned = !matches!(parts.next(), Some("off" | "false" | "unpin"));
            Some(HostAction::PinMemory { id, pinned })
        }
        "/compact-memory" => {
            let include_pinned = matches!(rest.trim(), "all" | "--all");
            Some(HostAction::CompactMemories { include_pinned })
        }
        "/routing" | "/routes" => parse_routing(rest),
        "/packs" => Some(HostAction::ListPacks),
        "/pack" => parse_pack(rest),
        "/mcp" => parse_mcp(rest),
        "/definitions" | "/skills" => Some(HostAction::Definitions),
        "/subagent" | "/subagents" => parse_subagent(rest),
        "/open" => parse_open(rest),
        "/vault-reset" if rest.trim() == "reset" => Some(HostAction::ResetVault),
        _ => None,
    }
}

fn parse_open(rest: &str) -> Option<HostAction> {
    let token = rest.split_whitespace().next()?;
    let reference = meerai_syntax::detect_path_reference(token)?;
    Some(HostAction::OpenInEditor {
        path: reference.path,
        line: reference.line,
    })
}

fn parse_mcp(rest: &str) -> Option<HostAction> {
    let trimmed = rest.trim();
    match trimmed {
        "" | "list" => return Some(HostAction::ListMcpServers),
        "trust" => return Some(HostAction::McpTrustProject),
        "untrust" | "revoke" => return Some(HostAction::McpRevokeProject),
        "reload" => return Some(HostAction::McpReload),
        "status" => return Some(HostAction::McpAuthStatus { server: None }),
        _ => {}
    }
    let (sub, arg) = trimmed.split_once(char::is_whitespace)?;
    let arg = arg.trim();
    if arg.is_empty() {
        return None;
    }
    match sub {
        "status" => Some(HostAction::McpAuthStatus {
            server: Some(arg.to_string()),
        }),
        "auth" => match arg.split_once(char::is_whitespace) {
            Some((server, callback)) => {
                let server = server.trim();
                let callback = callback.trim();
                (!server.is_empty() && !callback.is_empty()).then(|| HostAction::McpAuthComplete {
                    server: server.to_string(),
                    callback_input: callback.to_string(),
                })
            }
            None => Some(HostAction::McpAuthStart {
                server: arg.to_string(),
            }),
        },
        "token" => {
            let (server, token) = arg.split_once(char::is_whitespace)?;
            let server = server.trim();
            let token = token.trim();
            (!server.is_empty() && !token.is_empty()).then(|| HostAction::McpAuthStoreBearer {
                server: server.to_string(),
                token: token.to_string(),
            })
        }
        "clear" | "logout" => Some(HostAction::McpAuthClear {
            server: arg.to_string(),
        }),
        _ => None,
    }
}

fn parse_id(rest: &str) -> Option<String> {
    let id = rest.split_whitespace().next()?.trim();
    (!id.is_empty()).then(|| id.to_string())
}

fn parse_toggle(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_pin_turn(rest: &str) -> Option<HostAction> {
    let mut parts = rest.split_whitespace();
    let turn_id = parts.next()?.to_string();
    let pinned = !matches!(parts.next(), Some("off" | "false" | "unpin"));
    Some(HostAction::PinTurn { turn_id, pinned })
}

fn parse_context_policy(rest: &str) -> Option<HostAction> {
    let mut parts = rest.split_whitespace();
    let key = parts.next()?;
    let value = parts.next()?;
    let mut action = HostAction::SetContextPolicy {
        verbatim_window_turns: None,
        reasoning_pruning: None,
        clear_old_tool_results: None,
    };
    match key {
        "verbatim" | "window" => {
            if let HostAction::SetContextPolicy {
                verbatim_window_turns,
                ..
            } = &mut action
            {
                *verbatim_window_turns = Some(value.parse().ok()?);
            }
        }
        "reasoning" => {
            if let HostAction::SetContextPolicy {
                reasoning_pruning, ..
            } = &mut action
            {
                *reasoning_pruning = Some(parse_toggle(value)?);
            }
        }
        "clear" => {
            if let HostAction::SetContextPolicy {
                clear_old_tool_results,
                ..
            } = &mut action
            {
                *clear_old_tool_results = Some(parse_toggle(value)?);
            }
        }
        _ => return None,
    }
    Some(action)
}

fn parse_summarize(rest: &str) -> Option<HostAction> {
    let mut tokens = rest.split_whitespace();
    let mut from_turn_id = None;
    let mut focus = Vec::new();
    while let Some(token) = tokens.next() {
        if token == "--from" {
            from_turn_id = Some(tokens.next()?.to_string());
        } else {
            focus.push(token);
        }
    }
    Some(HostAction::Summarize {
        focus: (!focus.is_empty()).then(|| focus.join(" ")),
        from_turn_id,
    })
}

fn parse_routing(rest: &str) -> Option<HostAction> {
    if rest.is_empty() {
        return Some(HostAction::ListRoutes);
    }
    let mut parts = rest.split_whitespace();
    match parts.next()? {
        "clear" | "remove" | "delete" => Some(HostAction::ClearRoute {
            task_type: parts.next()?.to_string(),
        }),
        "set" | "add" => {
            let task_type = parts.next()?.to_string();
            let spec = parts.next()?.to_string();
            let (provider, model) = spec.split_once("::").or_else(|| spec.split_once(':'))?;
            if provider.is_empty() || model.is_empty() {
                return None;
            }
            let mut effort = None;
            let mut max_cost_usd = None;
            let mut max_tokens_per_turn = None;
            let mut max_concurrency = None;
            while let Some(token) = parts.next() {
                match token {
                    "--effort" => effort = Some(parts.next()?.to_string()),
                    other if max_cost_usd.is_none() => {
                        max_cost_usd = Some(other.parse().ok()?);
                    }
                    other if max_tokens_per_turn.is_none() => {
                        max_tokens_per_turn = Some(other.parse().ok()?);
                    }
                    other if max_concurrency.is_none() => {
                        max_concurrency = Some(other.parse().ok()?);
                    }
                    _ => return None,
                }
            }
            Some(HostAction::SetRoute {
                task_type,
                provider: provider.to_string(),
                model: model.to_string(),
                effort,
                max_cost_usd,
                max_tokens_per_turn,
                max_concurrency,
            })
        }
        _ => None,
    }
}

fn parse_pack(rest: &str) -> Option<HostAction> {
    let mut parts = rest.split_whitespace();
    let verb = parts.next()?;
    let id = parts.next().map(str::to_string);
    match verb {
        "add" | "install" => Some(HostAction::InstallPack {
            source: id?,
            rev: parts.next().map(str::to_string),
        }),
        "enable" | "disable" => Some(HostAction::SetPackEnabled {
            id: id?,
            enabled: verb == "enable",
        }),
        "trust" | "untrust" => Some(HostAction::SetPackTrusted {
            id: id?,
            trusted: verb == "trust",
        }),
        "pin" => Some(HostAction::PinPack {
            id: id?,
            rev: parts.next()?.to_string(),
        }),
        "remove" | "rm" => Some(HostAction::RemovePack { id: id? }),
        _ => None,
    }
}

fn parse_subagent(rest: &str) -> Option<HostAction> {
    let mut tokens = rest.split_whitespace();
    let first = tokens.next()?;
    if first == "cancel" {
        let item_id = tokens.next()?.to_string();
        return Some(HostAction::CancelSubagent { item_id });
    }
    let mut spec = SubagentSpec {
        agent: first.to_string(),
        ..SubagentSpec::default()
    };
    let mut task_parts: Vec<&str> = Vec::new();
    while let Some(token) = tokens.next() {
        match token {
            "--name" => spec.name = Some(tokens.next()?.to_string()),
            "--model" => spec.model = Some(tokens.next()?.to_string()),
            "--mode" => {
                spec.approval_mode = Some(ApprovalMode::parse(tokens.next()?)?);
            }
            "--steps" => spec.max_steps = tokens.next()?.parse().ok(),
            "--tokens" => spec.max_tokens = tokens.next()?.parse().ok(),
            "--cost" => spec.max_cost_usd = tokens.next()?.parse().ok(),
            "--tools" => {
                spec.allowed_tools = Some(
                    tokens
                        .next()?
                        .split(',')
                        .map(str::trim)
                        .filter(|tool| !tool.is_empty())
                        .map(str::to_string)
                        .collect(),
                );
            }
            other => task_parts.push(other),
        }
    }
    if spec.agent.is_empty() || task_parts.is_empty() {
        return None;
    }
    spec.task = task_parts.join(" ");
    Some(HostAction::SpawnSubagent { spec })
}

fn resolve_editor_target(project_root: &Path, raw: &str) -> Result<std::path::PathBuf> {
    use anyhow::bail;
    let token = raw.trim();
    if token.contains('\\') || Path::new(token).is_absolute() || token.starts_with('/') {
        bail!("open only accepts workspace-relative paths");
    }
    if token.split(['/', '\\']).any(|part| part == "..") {
        bail!("open rejects paths that leave the workspace");
    }
    let reference = meerai_syntax::detect_path_reference(token)
        .context("that is not a file path the editor can open")?;
    if reference.path.split('/').any(|part| part == "..") {
        bail!("open rejects paths that leave the workspace");
    }
    let target = project_root.join(&reference.path);
    if !target.is_file() {
        bail!("no such file in the workspace: {}", reference.path);
    }
    Ok(target)
}

pub async fn execute_host_action(ctx: HostActionContext<'_>, action: HostAction) -> Result<String> {
    match action {
        HostAction::InspectContext => {
            let cmd_tx = ctx.cmd_tx.context("no active session for /context")?;
            let _ = cmd_tx.send(AgentCommand::InspectContext);
            Ok("Context inspection requested.".to_string())
        }
        HostAction::ResumeLoop => {
            let cmd_tx = ctx.cmd_tx.context("no active session for /loop resume")?;
            cmd_tx
                .send(AgentCommand::ResumeLoop)
                .map_err(|_| anyhow::anyhow!("the session is closed"))?;
            Ok("Loop resume requested.".to_string())
        }
        HostAction::PinTurn { turn_id, pinned } => {
            let cmd_tx = ctx.cmd_tx.context("no active session for /pin-turn")?;
            let _ = cmd_tx.send(AgentCommand::SetTurnPinned {
                turn_id: meerai_session::TurnId::from_raw(turn_id.clone()),
                pinned,
            });
            Ok(format!(
                "Turn {turn_id} is {}.",
                if pinned { "pinned" } else { "unpinned" }
            ))
        }
        HostAction::SetContextPolicy {
            verbatim_window_turns,
            reasoning_pruning,
            clear_old_tool_results,
        } => {
            let cmd_tx = ctx
                .cmd_tx
                .context("no active session for /context-policy")?;
            let _ = cmd_tx.send(AgentCommand::SetProjectionOverrides {
                verbatim_window_turns,
                reasoning_pruning,
                clear_old_tool_results,
                pin_turns: None,
            });
            Ok("Context policy updated.".to_string())
        }
        HostAction::Summarize {
            focus,
            from_turn_id,
        } => {
            let cmd_tx = ctx.cmd_tx.context("no active session for /summarize")?;
            let _ = cmd_tx.send(AgentCommand::Compact {
                focus: focus.clone(),
                from_turn_id: from_turn_id.clone().map(meerai_session::TurnId::from_raw),
            });
            Ok(match from_turn_id {
                Some(turn) => format!("Summarizing from turn {turn}."),
                None => "Compaction requested.".to_string(),
            })
        }
        HostAction::ReadBlob { blob_key } => {
            let id = ctx.session_id.context("no active session for /blob")?;
            ctx.opener.read_session_blob(id, &blob_key).await
        }
        HostAction::ListMemories { query } => {
            let project = ctx.project_root.display().to_string();
            let memories = match query {
                Some(query) => ctx.opener.search_memories(&project, &query).await?,
                None => ctx.opener.list_memories(&project).await?,
            };
            Ok(render_memories(&memories))
        }
        HostAction::Remember { note } => {
            let title = note.lines().next().unwrap_or("memory").trim();
            let title = if title.is_empty() { "memory" } else { title };
            let memory = ctx
                .opener
                .save_memory(
                    NewProjectMemory {
                        project_root: ctx.project_root.display().to_string(),
                        scope: meerai_store::MemoryScope::Workspace,
                        kind: ProjectMemoryKind::Fact,
                        title: title.to_string(),
                        body: note.clone(),
                        source_session_id: None,
                        pinned: false,
                    },
                    None,
                )
                .await?;
            Ok(format!("Saved memory {} ({})", memory.id, memory.title))
        }
        HostAction::ForgetMemory { id } => {
            let removed = ctx
                .opener
                .delete_memory(&ctx.project_root.display().to_string(), &id)
                .await?;
            Ok(if removed {
                format!("Removed memory {id}")
            } else {
                format!("No memory {id}")
            })
        }
        HostAction::PinMemory { id, pinned } => {
            let memory = ctx
                .opener
                .set_memory_pinned(&ctx.project_root.display().to_string(), &id, pinned)
                .await?
                .with_context(|| format!("no memory {id}"))?;
            Ok(format!(
                "Memory {} is {}",
                memory.id,
                if memory.pinned { "pinned" } else { "unpinned" }
            ))
        }
        HostAction::CompactMemories { include_pinned } => {
            let outcome = ctx
                .opener
                .compact_memories(&ctx.project_root.display().to_string(), include_pinned)
                .await?;
            let mode = if outcome.used_model { "model" } else { "dedup" };
            Ok(format!(
                "Compacted memories ({mode}): {} -> {} ({} removed, {} merged)",
                outcome.before_count,
                outcome.after_count,
                outcome.removed_count,
                outcome.merged_count
            ))
        }
        HostAction::ListRoutes => {
            let routes = ctx.opener.routes().await?;
            Ok(render_routes(&routes.routes))
        }
        HostAction::SetRoute {
            task_type,
            provider,
            model,
            effort,
            max_cost_usd,
            max_tokens_per_turn,
            max_concurrency,
        } => {
            let task = TaskType::parse(&task_type)?;
            ctx.opener
                .upsert_route(ModelRoute {
                    task_type: task,
                    provider,
                    model,
                    effort,
                    max_tokens_per_turn,
                    max_cost_usd,
                    max_concurrency,
                })
                .await?;
            Ok(format!("Saved route {task_type}"))
        }
        HostAction::ClearRoute { task_type } => {
            let removed = ctx.opener.delete_route(&task_type).await?;
            Ok(if removed {
                format!("Removed route {task_type}")
            } else {
                format!("No route {task_type}")
            })
        }
        HostAction::ListPacks => {
            let packs = ctx.opener.list_packs().await?;
            Ok(render_packs(&packs))
        }
        HostAction::ListMcpServers => {
            let servers = ctx.opener.mcp_servers(ctx.mcp_project_root).await?;
            Ok(render_mcp_servers(&servers))
        }
        HostAction::McpTrustProject => {
            let outcome = ctx.opener.mcp_trust_project(ctx.mcp_project_root).await?;
            Ok(outcome)
        }
        HostAction::McpRevokeProject => {
            let outcome = ctx.opener.mcp_revoke_project(ctx.mcp_project_root).await?;
            Ok(outcome)
        }
        HostAction::McpReload => {
            let servers = ctx.opener.mcp_reload(ctx.mcp_project_root).await?;
            Ok(render_mcp_servers(&servers))
        }
        HostAction::McpAuthStatus { server } => {
            let statuses = ctx
                .opener
                .mcp_auth_status(ctx.mcp_project_root, server.as_deref(), true)
                .await?;
            if statuses.is_empty() {
                return Ok("No matching MCP servers configured.".to_string());
            }
            let lines: Vec<String> = statuses
                .into_iter()
                .map(|s| {
                    let token_note = if s.has_token {
                        format!(
                            "token stored ({}{})",
                            match s.stored_auth {
                                crate::session::HostMcpAuthKind::Oauth => "oauth",
                                crate::session::HostMcpAuthKind::Bearer => "bearer",
                                crate::session::HostMcpAuthKind::Env => "env",
                                crate::session::HostMcpAuthKind::None => "none",
                            },
                            if s.refreshed { ", refreshed" } else { "" }
                        )
                    } else {
                        "no stored token".to_string()
                    };
                    format!(
                        "- {} [{}] [{}] ({})",
                        s.server,
                        s.kind,
                        s.status.label(),
                        token_note
                    )
                })
                .collect();
            Ok(lines.join("\n"))
        }
        HostAction::McpAuthStart { server } => {
            let started = ctx
                .opener
                .mcp_auth_start(ctx.mcp_project_root, &server)
                .await?;
            Ok(format!(
                "MCP OAuth started for '{}'. Click to open in browser or copy this URL into another browser:\n{}\n\nCallback listener: {}",
                started.server, started.authorize_url, started.callback_url
            ))
        }
        HostAction::McpAuthComplete {
            server,
            callback_input,
        } => {
            let status = ctx
                .opener
                .mcp_auth_complete(ctx.mcp_project_root, &server, &callback_input)
                .await?;
            Ok(format!(
                "Authenticated MCP server '{}' (status: {}, {} tools).",
                status.server,
                status.status.label(),
                status.tools.len()
            ))
        }
        HostAction::McpAuthStoreBearer { server, token } => {
            let status = ctx
                .opener
                .mcp_auth_store_bearer(ctx.mcp_project_root, &server, &token)
                .await?;
            Ok(format!(
                "Stored bearer credential for MCP server '{}' (status: {}, {} tools).",
                status.server,
                status.status.label(),
                status.tools.len()
            ))
        }
        HostAction::McpAuthClear { server } => {
            let status = ctx
                .opener
                .mcp_auth_clear(ctx.mcp_project_root, &server)
                .await?;
            Ok(format!(
                "Cleared stored credentials for MCP server '{}' (status: {}).",
                status.server,
                status.status.label()
            ))
        }
        HostAction::InstallPack { source, rev } => {
            let pack = ctx.opener.install_pack(&source, rev.as_deref()).await?;
            Ok(format!("Installed pack {} at {}", pack.id, pack.pinned_rev))
        }
        HostAction::SetPackEnabled { id, enabled } => {
            let changed = ctx.opener.set_pack_enabled(&id, enabled).await?;
            Ok(if changed {
                format!(
                    "Pack {id} is {}",
                    if enabled { "enabled" } else { "disabled" }
                )
            } else {
                format!("No pack {id}")
            })
        }
        HostAction::SetPackTrusted { id, trusted } => {
            let changed = ctx.opener.set_pack_trusted(&id, trusted).await?;
            Ok(if changed {
                format!(
                    "Pack {id} is {}",
                    if trusted { "trusted" } else { "untrusted" }
                )
            } else {
                format!("No pack {id}")
            })
        }
        HostAction::PinPack { id, rev } => {
            let changed = ctx.opener.pin_pack(&id, &rev).await?;
            Ok(if changed {
                format!("Pinned pack {id} at {rev}")
            } else {
                format!("No pack {id}")
            })
        }
        HostAction::RemovePack { id } => {
            let removed = ctx.opener.remove_pack(&id).await?;
            Ok(if removed {
                format!("Removed pack {id}")
            } else {
                format!("No pack {id}")
            })
        }
        HostAction::Definitions => {
            let diagnostics = ctx.opener.definitions_diagnostics().await?;
            Ok(render_definitions(&diagnostics))
        }
        HostAction::SpawnSubagent { spec } => {
            let cmd_tx = ctx.cmd_tx.context("no active session for /subagent")?;
            let agent = spec.agent.clone();
            let _ = cmd_tx.send(AgentCommand::SpawnSubagent { spec });
            Ok(format!("Subagent {agent} started."))
        }
        HostAction::OpenInEditor { path, line } => {
            let target = resolve_editor_target(ctx.project_root, &path)?;
            ctx.opener.open_in_editor(&target, line).await?;
            Ok(match line {
                Some(line) => format!("Opened {}:{line}", path),
                None => format!("Opened {path}"),
            })
        }
        HostAction::ResetVault => {
            let removed = ctx.opener.reset_vault().await?;
            Ok(format!(
                "Vault reset: removed {removed} saved credentials. Log in again."
            ))
        }
        HostAction::CancelSubagent { item_id } => {
            let cmd_tx = ctx.cmd_tx.context("no active session for /subagent")?;
            let _ = cmd_tx.send(AgentCommand::CancelSubagent {
                item_id: item_id.as_str().into(),
            });
            Ok(format!("Cancel requested for {item_id}"))
        }
    }
}

pub fn render_context(breakdown: Option<&meerai_session::ContextBreakdown>) -> String {
    let Some(breakdown) = breakdown else {
        return "No context report yet. Run /context again after the next step.".to_string();
    };
    format!(
        "Context: {used}/{window} tokens ({pct:.1}%), watermark {watermark}\n         system {system} · tools {tools} · memory {memory} · user {user} · assistant {assistant}\n         tool results {results} · reasoning {reasoning} · summaries {summaries}\n         pinned {pinned} · verbatim turns {verbatim} · cleared results {cleared} · spilled {spilled}\n         cached {cached}",
        used = breakdown.estimated_total_tokens,
        window = breakdown.context_window_tokens,
        pct = if breakdown.context_window_tokens == 0 {
            0.0
        } else {
            breakdown.estimated_total_tokens as f64 * 100.0 / breakdown.context_window_tokens as f64
        },
        watermark = breakdown.high_watermark_tokens,
        system = breakdown.system_prompt_tokens,
        tools = breakdown.tool_schemas_tokens,
        memory = breakdown.memory_tokens,
        user = breakdown.user_messages_tokens,
        assistant = breakdown.assistant_tokens,
        results = breakdown.tool_results_tokens,
        reasoning = breakdown.reasoning_tokens,
        summaries = breakdown.compaction_summary_tokens,
        pinned = breakdown.pinned_turn_ids.len(),
        verbatim = breakdown.turns_in_verbatim_window,
        cleared = breakdown.cleared_tool_results_count,
        spilled = breakdown.spilled_blob_count,
        cached = breakdown
            .last_prompt_cached_tokens
            .map_or_else(|| "n/a".to_string(), |tokens| tokens.to_string()),
    )
}

pub fn render_memories(memories: &[ProjectMemory]) -> String {
    if memories.is_empty() {
        return "No project memories.".to_string();
    }
    let mut out = format!("Memories ({}):", memories.len());
    for memory in memories {
        out.push_str(&format!(
            "\n- {} [{}] {}{}\n  {}",
            memory.id,
            kind_label(memory.kind),
            memory.title,
            if memory.pinned { " (pinned)" } else { "" },
            memory.body.replace('\n', " ")
        ));
    }
    out
}

pub fn render_routes(routes: &[ModelRoute]) -> String {
    if routes.is_empty() {
        return "No model routes.".to_string();
    }
    let mut out = format!("Routes ({}):", routes.len());
    for route in routes {
        let mut line = format!(
            "\n- {} -> {}::{}",
            route.task_type.as_key(),
            route.provider,
            route.model
        );
        if let Some(effort) = &route.effort {
            line.push_str(&format!(" effort={effort}"));
        }
        if let Some(cost) = route.max_cost_usd {
            line.push_str(&format!(" max_cost=${cost:.4}"));
        }
        if let Some(tokens) = route.max_tokens_per_turn {
            line.push_str(&format!(" max_tokens={tokens}"));
        }
        if let Some(concurrency) = route.max_concurrency {
            line.push_str(&format!(" concurrency={concurrency}"));
        }
        out.push_str(&line);
    }
    out
}

pub fn render_packs(packs: &[meerai_store::InstalledPack]) -> String {
    if packs.is_empty() {
        return "No installed packs.".to_string();
    }
    let mut out = format!("Packs ({}):", packs.len());
    for pack in packs {
        out.push_str(&format!(
            "\n- {} [{}] [{}] rev {} from {}",
            pack.id,
            if pack.enabled { "enabled" } else { "disabled" },
            if pack.trusted { "trusted" } else { "untrusted" },
            pack.pinned_rev,
            pack.source_uri
        ));
    }
    out
}

pub fn render_mcp_servers(servers: &[HostMcpServerInfo]) -> String {
    if servers.is_empty() {
        return "No MCP servers configured. Add .mcp.json to the project root or the user config directory."
            .to_string();
    }
    let mut out = format!("MCP servers ({}):", servers.len());
    for server in servers {
        out.push_str(&format!(
            "\n- {} [{}] [{}] {} tool(s)",
            server.name,
            server.kind,
            server.status.label(),
            server.tools.len()
        ));
        if let Some(detail) = &server.detail {
            out.push_str(&format!("\n  {detail}"));
        }
    }
    out
}

pub fn render_definitions(diagnostics: &HostDefinitionsDiagnostics) -> String {
    let mut out = format!(
        "Definitions: {} agents, {} skills",
        diagnostics.agents.len(),
        diagnostics.skills.len()
    );
    for agent in &diagnostics.agents {
        out.push_str(&format!(
            "\n- agent/{} ({}) ~{} tokens{}",
            agent.id,
            agent.source,
            agent.token_estimate,
            agent
                .mode
                .as_deref()
                .map(|mode| format!(" [{mode}]"))
                .unwrap_or_default()
        ));
    }
    for skill in &diagnostics.skills {
        out.push_str(&format!(
            "\n- skill/{} ({}) ~{} tokens",
            skill.id, skill.source, skill.token_estimate
        ));
    }
    if !diagnostics.warnings.is_empty() {
        out.push_str("\nWarnings:");
        for warning in &diagnostics.warnings {
            out.push_str(&format!("\n- {warning}"));
        }
    }
    out
}

fn kind_label(kind: ProjectMemoryKind) -> &'static str {
    match kind {
        ProjectMemoryKind::Decision => "decision",
        ProjectMemoryKind::Progress => "progress",
        ProjectMemoryKind::Fact => "fact",
        ProjectMemoryKind::Convention => "convention",
        ProjectMemoryKind::Notice => "notice",
    }
}

pub fn route_task_type(route: &ModelRoute) -> String {
    route.task_type.as_key()
}

pub fn validate_action(action: &HostAction) -> Result<()> {
    if let HostAction::SetRoute {
        provider, model, ..
    } = action
    {
        if provider.trim().is_empty() {
            bail!("route provider must not be empty");
        }
        if model.trim().is_empty() {
            bail!("route model must not be empty");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_mcp_servers_with_status_and_detail() {
        let servers = vec![
            HostMcpServerInfo {
                name: "docs".to_string(),
                kind: "stdio".to_string(),
                enabled: true,
                status: crate::session::HostMcpStatus::Connected,
                tools: vec!["mcp__docs__get_page".to_string()],
                detail: None,
            },
            HostMcpServerInfo {
                name: "search".to_string(),
                kind: "http".to_string(),
                enabled: true,
                status: crate::session::HostMcpStatus::Failed,
                tools: Vec::new(),
                detail: Some("connection refused".to_string()),
            },
        ];
        let rendered = render_mcp_servers(&servers);
        assert!(rendered.contains("MCP servers (2):"), "{rendered}");
        assert!(
            rendered.contains("docs [stdio] [connected] 1 tool(s)"),
            "{rendered}"
        );
        assert!(
            rendered.contains("search [http] [failed] 0 tool(s)"),
            "{rendered}"
        );
        assert!(rendered.contains("connection refused"), "{rendered}");
    }

    #[test]
    fn renders_an_empty_mcp_list_with_a_hint() {
        let rendered = render_mcp_servers(&[]);
        assert!(rendered.contains(".mcp.json"), "{rendered}");
    }

    #[test]
    fn mcp_status_labels_are_stable() {
        use crate::session::HostMcpStatus;
        assert_eq!(HostMcpStatus::Disabled.label(), "disabled");
        assert_eq!(HostMcpStatus::Unsupported.label(), "unsupported");
        assert_eq!(HostMcpStatus::Untrusted.label(), "needs trust");
        assert_eq!(HostMcpStatus::Configured.label(), "configured");
        assert_eq!(HostMcpStatus::Connected.label(), "connected");
        assert_eq!(HostMcpStatus::Failed.label(), "failed");
        assert!(HostMcpStatus::Configured.is_usable());
        assert!(HostMcpStatus::Connected.is_usable());
        assert!(!HostMcpStatus::Untrusted.is_usable());
        assert!(!HostMcpStatus::Failed.is_usable());
    }

    #[test]
    fn parses_each_host_command() {
        assert_eq!(
            parse_host_action("/context"),
            Some(HostAction::InspectContext)
        );
        assert_eq!(parse_host_action("/mcp"), Some(HostAction::ListMcpServers));
        assert_eq!(
            parse_host_action("/mcp list"),
            Some(HostAction::ListMcpServers)
        );
        assert_eq!(
            parse_host_action("/mcp trust"),
            Some(HostAction::McpTrustProject)
        );
        assert_eq!(
            parse_host_action("/mcp untrust"),
            Some(HostAction::McpRevokeProject)
        );
        assert_eq!(
            parse_host_action("/mcp revoke"),
            Some(HostAction::McpRevokeProject)
        );
        assert_eq!(
            parse_host_action("/mcp reload"),
            Some(HostAction::McpReload)
        );
        assert_eq!(
            parse_host_action("/mcp auth packvision"),
            Some(HostAction::McpAuthStart {
                server: "packvision".to_string()
            })
        );
        assert_eq!(
            parse_host_action("/mcp auth packvision http://127.0.0.1:9/cb?code=1"),
            Some(HostAction::McpAuthComplete {
                server: "packvision".to_string(),
                callback_input: "http://127.0.0.1:9/cb?code=1".to_string()
            })
        );
        assert_eq!(
            parse_host_action("/mcp clear packvision"),
            Some(HostAction::McpAuthClear {
                server: "packvision".to_string()
            })
        );
        assert_eq!(parse_host_action("/mcp bogus"), None);
        assert_eq!(
            parse_host_action("/memory parser"),
            Some(HostAction::ListMemories {
                query: Some("parser".to_string())
            })
        );
        assert_eq!(
            parse_host_action("/remember use the store"),
            Some(HostAction::Remember {
                note: "use the store".to_string()
            })
        );
        assert_eq!(
            parse_host_action("/pin mem-1 off"),
            Some(HostAction::PinMemory {
                id: "mem-1".to_string(),
                pinned: false
            })
        );
        assert_eq!(
            parse_host_action("/compact-memory"),
            Some(HostAction::CompactMemories {
                include_pinned: false
            })
        );
        assert_eq!(
            parse_host_action("/compact-memory all"),
            Some(HostAction::CompactMemories {
                include_pinned: true
            })
        );
        assert_eq!(
            parse_host_action("/compact-memory --all"),
            Some(HostAction::CompactMemories {
                include_pinned: true
            })
        );
        assert_eq!(
            parse_host_action("/routing set build openai::o3 1.5 20000 2"),
            Some(HostAction::SetRoute {
                task_type: "build".to_string(),
                provider: "openai".to_string(),
                model: "o3".to_string(),
                effort: None,
                max_cost_usd: Some(1.5),
                max_tokens_per_turn: Some(20_000),
                max_concurrency: Some(2),
            })
        );
        assert_eq!(
            parse_host_action("/pack add ./packs/review"),
            Some(HostAction::InstallPack {
                source: "./packs/review".to_string(),
                rev: None
            })
        );
        assert_eq!(
            parse_host_action("/pack trust review"),
            Some(HostAction::SetPackTrusted {
                id: "review".to_string(),
                trusted: true
            })
        );
        assert_eq!(
            parse_host_action("/subagent explore find the parser"),
            Some(HostAction::SpawnSubagent {
                spec: SubagentSpec {
                    agent: "explore".to_string(),
                    task: "find the parser".to_string(),
                    ..SubagentSpec::default()
                }
            })
        );
        assert_eq!(
            parse_host_action("/subagent build --model o3 --mode ask --steps 6 fix it"),
            Some(HostAction::SpawnSubagent {
                spec: SubagentSpec {
                    agent: "build".to_string(),
                    task: "fix it".to_string(),
                    model: Some("o3".to_string()),
                    approval_mode: Some(ApprovalMode::Ask),
                    max_steps: Some(6),
                    ..SubagentSpec::default()
                }
            })
        );
        assert_eq!(
            parse_host_action("/subagent cancel item-1"),
            Some(HostAction::CancelSubagent {
                item_id: "item-1".to_string()
            })
        );
        assert_eq!(
            parse_host_action("/vault-reset reset"),
            Some(HostAction::ResetVault)
        );
        assert_eq!(parse_host_action("/vault-reset"), None);
        assert_eq!(parse_host_action("/bogus"), None);
        assert_eq!(parse_host_action("/routing set build o3"), None);
    }

    #[test]
    fn renders_empty_and_populated_collections() {
        assert_eq!(render_memories(&[]), "No project memories.");
        assert_eq!(render_routes(&[]), "No model routes.");
        assert_eq!(render_packs(&[]), "No installed packs.");
        assert_eq!(
            render_definitions(&HostDefinitionsDiagnostics::default()),
            "Definitions: 0 agents, 0 skills"
        );
    }

    fn workspace() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp workspace");
        std::fs::create_dir_all(dir.path().join("src")).expect("src dir");
        std::fs::write(dir.path().join("src/main.rs"), "fn main() {}").expect("file");
        std::fs::write(dir.path().join("secret.txt"), "hidden").expect("file");
        dir
    }

    #[test]
    fn parses_open_with_and_without_a_line() {
        assert_eq!(
            parse_host_action("/open src/main.rs:12"),
            Some(HostAction::OpenInEditor {
                path: "src/main.rs".to_string(),
                line: Some(12),
            })
        );
        assert_eq!(
            parse_host_action("/open src/main.rs"),
            Some(HostAction::OpenInEditor {
                path: "src/main.rs".to_string(),
                line: None,
            })
        );
        assert_eq!(parse_host_action("/open"), None);
        assert_eq!(parse_host_action("/open not a path"), None);
    }

    #[test]
    fn resolves_a_workspace_file() {
        let dir = workspace();
        let target = resolve_editor_target(dir.path(), "src/main.rs:3").expect("resolved");
        assert_eq!(target, dir.path().join("src/main.rs"));
    }

    #[test]
    fn rejects_absolute_and_parent_paths() {
        let dir = workspace();
        let absolute = resolve_editor_target(dir.path(), "/etc/passwd").unwrap_err();
        assert!(
            absolute.to_string().contains("workspace-relative"),
            "{absolute}"
        );
        let parent = resolve_editor_target(dir.path(), "../src/main.rs").unwrap_err();
        assert!(
            parent.to_string().contains("leave the workspace"),
            "{parent}"
        );
        let nested = resolve_editor_target(dir.path(), "src/../../src/main.rs").unwrap_err();
        assert!(
            nested.to_string().contains("leave the workspace"),
            "{nested}"
        );
    }

    #[test]
    fn rejects_missing_files_and_non_paths() {
        let dir = workspace();
        let missing = resolve_editor_target(dir.path(), "src/absent.rs").unwrap_err();
        assert!(missing.to_string().contains("no such file"), "{missing}");
        assert!(resolve_editor_target(dir.path(), "cargo").is_err());
        assert!(resolve_editor_target(dir.path(), "https://example.com/a.rs").is_err());
    }
}
