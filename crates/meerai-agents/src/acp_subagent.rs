use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use meerai_common::hooks::HookEvent;
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    ToolRun, Toolset,
};
use meerai_policy::{ApprovalMode, Decision, PermissionCheck, PolicyEngine};
use meerai_session::{Session, Usage};
use serde::Deserialize;
use tokio::sync::{mpsc, oneshot};

use crate::events::{
    AgentCommand, AgentEvent, ApprovalDecision, ApprovalKind, ApprovalPreview, ApprovalRequest,
    ItemDelta, ItemId, ItemStatus, RequestId, SessionItem, TurnEndReason, TurnId,
};
use crate::hooks::{HookContext, HookDecision, HookEngine};
use crate::subagent::{ForwardedApproval, SUBAGENT_BRIDGE, SubagentBridge};

const TOOLSET_NAME: &str = "acp";
const TOOL_RUN: &str = "acp-run";
const DEFAULT_SUPPORTED_AGENTS: &[&str] = &["agy", "claude", "codex"];
const DEFAULT_TIMEOUT_SECS: u64 = 600;
const MIN_TIMEOUT_SECS: u64 = 30;
const MAX_TIMEOUT_SECS: u64 = 3600;
const CANCEL_GRACE: Duration = Duration::from_secs(2);

pub struct AcpChild {
    pub cmd_tx: mpsc::UnboundedSender<AgentCommand>,
    pub event_rx: mpsc::UnboundedReceiver<AgentEvent>,
}

pub trait AcpSpawner: Send + Sync {
    fn spawn(&self, agent: &str, session: Session, cwd: PathBuf) -> AcpChild;

    fn supported_agents(&self) -> Vec<&'static str> {
        DEFAULT_SUPPORTED_AGENTS.to_vec()
    }
}

pub struct AcpRunToolset {
    spawner: Arc<dyn AcpSpawner>,
    hooks: Option<Arc<HookEngine>>,
}

impl AcpRunToolset {
    pub fn new(spawner: Arc<dyn AcpSpawner>) -> Self {
        Self {
            spawner,
            hooks: None,
        }
    }

    pub fn with_hooks(mut self, hooks: Arc<HookEngine>) -> Self {
        self.hooks = Some(hooks);
        self
    }
}

#[derive(Debug, Deserialize)]
struct AcpRunArgs {
    agent: String,
    task: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, alias = "cwd")]
    dir: Option<String>,
    #[serde(default)]
    timeout_secs: Option<u64>,
}

fn normalize_path_against(base: &Path, raw: &Path) -> PathBuf {
    use std::path::Component;
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        base.join(raw)
    };
    let mut lexical = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                lexical.pop();
            }
            Component::CurDir => {}
            other => lexical.push(other.as_os_str()),
        }
    }
    if let Ok(canon) = std::fs::canonicalize(&lexical) {
        return canon;
    }
    let mut cur = lexical.as_path();
    let mut suffix = Vec::new();
    while let Some(parent) = cur.parent() {
        if let Some(name) = cur.file_name() {
            suffix.push(name.to_os_string());
        }
        if let Ok(canon_parent) = std::fs::canonicalize(parent) {
            let mut out = canon_parent;
            for part in suffix.into_iter().rev() {
                out.push(part);
            }
            return out;
        }
        cur = parent;
    }
    lexical
}

fn push_root_variants(roots: &mut Vec<PathBuf>, base: &Path, raw: &Path) {
    let lex = normalize_path_against(base, raw);
    for candidate in [raw.to_path_buf(), lex] {
        if !candidate.as_os_str().is_empty() && !roots.contains(&candidate) {
            roots.push(candidate);
        }
    }
}

fn initial_granted_dirs(bridge: &SubagentBridge) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    push_root_variants(
        &mut roots,
        &bridge.policy.workspace_root,
        &bridge.policy.workspace_root,
    );
    for entry in &bridge.policy.extra_roots {
        if entry.level != meerai_policy::DirAccessLevel::None {
            push_root_variants(&mut roots, &bridge.policy.workspace_root, &entry.path);
        }
    }
    roots
}

fn extract_preview_paths(detail: &str) -> Vec<&str> {
    detail
        .lines()
        .filter_map(|line| line.strip_prefix("path: "))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect()
}

fn all_paths_within_granted(detail: &str, spawn_cwd: &Path, granted_dirs: &[PathBuf]) -> bool {
    let paths = extract_preview_paths(detail);
    if paths.is_empty() {
        return true;
    }
    paths.iter().all(|raw| {
        let resolved = normalize_path_against(spawn_cwd, Path::new(raw));
        granted_dirs.iter().any(|root| resolved.starts_with(root))
    })
}

async fn fire_hooks(
    hooks: &HookEngine,
    parent: &Session,
    workspace_root: &Path,
    args: &str,
    task: &str,
    output: Option<&str>,
    event: HookEvent,
) -> Option<String> {
    let context = HookContext {
        session_id: parent.id().as_str(),
        turn_id: None,
        tool_name: Some(TOOL_RUN),
        tool_input: Some(args),
        tool_output: output,
        prompt: Some(task),
        error: None,
        cwd: workspace_root,
    };
    let report = hooks.run(event, &context).await;
    for firing in &report.firings {
        let _ = parent.append(firing.clone().into_session_event()).await;
    }
    if matches!(report.decision, HookDecision::Deny | HookDecision::Block) {
        return Some(report.reason().unwrap_or("blocked by hook").to_string());
    }
    None
}

fn failure_text(report: &str, error: Option<String>, fallback: &str) -> String {
    if !report.trim().is_empty() {
        report.to_string()
    } else if let Some(error) = error {
        error
    } else {
        fallback.to_string()
    }
}

#[async_trait]
impl Toolset for AcpRunToolset {
    fn name(&self) -> String {
        TOOLSET_NAME.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        let supported = self.spawner.supported_agents().join(", ");
        vec![ToolDefinition {
            r#type: "function".to_string(),
            name: TOOL_RUN.to_string(),
            description: format!(
                "Delegate one task to an external ACP agent ({supported}) in a child session. Pass optional `dir` to run in a workspace or granted external directory. The external agent has its own tools, permissions, and policy: meerai path guards, redaction, and sandbox do not apply to it. In Auto mode, permissions inside granted directories are auto-approved; otherwise permission requests are forwarded to the user for approval."
            ),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "agent": {
                        "type": "string",
                        "description": format!("External ACP agent id ({supported})")
                    },
                    "task": {
                        "type": "string",
                        "description": "Task instructions for the external agent"
                    },
                    "name": {
                        "type": "string",
                        "description": "Optional short display name for this run, shown in the agents list and transcript"
                    },
                    "dir": {
                        "type": "string",
                        "description": "Optional working directory for the external ACP agent (absolute path or relative to workspace root). Defaults to workspace root. Must be within the workspace or a granted external working directory."
                    },
                    "timeout_secs": {
                        "type": "integer",
                        "description": "Wall-clock timeout in seconds (default 600, clamped to 30..=3600)"
                    }
                },
                "required": ["agent", "task"]
            }),
        }]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == TOOL_RUN
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::External
    }

    fn effect_of_call(&self, _fn_name: &str, _args: &str) -> EffectClass {
        EffectClass::External
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        (fn_name == TOOL_RUN).then_some(ToolPermissionSpec {
            action: PermissionAction::Subagent,
            resource_arg: Some("agent"),
        })
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        true
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        Ok(self.invoke_structured(fn_name, args).await?.output)
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        if fn_name != TOOL_RUN {
            return Err(ToolError::InvalidFunctionName(fn_name.to_string()));
        }

        let parsed: AcpRunArgs = serde_json::from_str(args).map_err(ToolError::WrongArguments)?;
        let requested_agent = parsed.agent.trim().to_ascii_lowercase();
        let supported = self.spawner.supported_agents();
        let Some(&agent_id) = supported
            .iter()
            .find(|id| id.eq_ignore_ascii_case(&requested_agent))
        else {
            return Ok(ToolRun::from_output(ToolOutput::Fail(format!(
                "unknown ACP agent '{}'; supported: {}",
                parsed.agent.trim(),
                supported.join(", ")
            ))));
        };
        let task = parsed.task;
        if task.trim().is_empty() {
            return Ok(ToolRun::from_output(ToolOutput::Fail(
                "acp task must not be empty".to_string(),
            )));
        }
        let name = parsed
            .name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty());
        let requested_dir = parsed
            .dir
            .map(|dir| dir.trim().to_string())
            .filter(|dir| !dir.is_empty());

        let Some(bridge) = SUBAGENT_BRIDGE.try_with(Clone::clone).ok() else {
            return Ok(ToolRun::from_output(ToolOutput::Fail(
                "acp-run requires a harness".to_string(),
            )));
        };
        let Some(parent) = bridge.parent_session.clone() else {
            return Ok(ToolRun::from_output(ToolOutput::Fail(
                "acp-run requires a parent session".to_string(),
            )));
        };

        let mut granted_dirs = initial_granted_dirs(&bridge);
        let spawn_cwd = match requested_dir {
            Some(raw_dir) => {
                let resolved =
                    normalize_path_against(&bridge.policy.workspace_root, Path::new(&raw_dir));
                match tokio::fs::metadata(&resolved).await {
                    Ok(meta) if meta.is_dir() => {}
                    _ => {
                        return Ok(ToolRun::from_output(ToolOutput::Fail(format!(
                            "acp-run dir is not a directory: {}",
                            resolved.display()
                        ))));
                    }
                }
                if !bridge.policy.dir_rules.is_empty() {
                    let dir_policy = PolicyEngine::new(bridge.policy.mode)
                        .with_workspace_root(bridge.policy.workspace_root.clone())
                        .with_dir_rules(bridge.policy.dir_rules.clone());
                    let check = PermissionCheck {
                        action: PermissionAction::Edit,
                        resource: resolved.to_string_lossy().to_string(),
                        effect: EffectClass::Write,
                        tool_name: TOOL_RUN.to_string(),
                    };
                    if let Decision::Deny { .. } = dir_policy.decide(&check) {
                        return Ok(ToolRun::from_output(ToolOutput::Fail(format!(
                            "acp-run dir '{}' is not writable under working directory capabilities; grant read_write access or call hub-request_permission",
                            resolved.display()
                        ))));
                    }
                    push_root_variants(&mut granted_dirs, &bridge.policy.workspace_root, &resolved);
                } else if !granted_dirs.iter().any(|root| resolved.starts_with(root)) {
                    let (reply_tx, reply_rx) = oneshot::channel();
                    let request = ApprovalRequest {
                        request_id: RequestId::new(),
                        turn_id: TurnId::new(),
                        kind: ApprovalKind::ToolCall,
                        preview: ApprovalPreview {
                            title: format!(
                                "Allow ACP agent ({agent_id}) in outside directory: {}",
                                resolved.display()
                            ),
                            detail: format!(
                                "tool: {TOOL_RUN}\neffect: external\noutside workspace: {}",
                                resolved.display()
                            ),
                        },
                        effect: Some(EffectClass::External),
                    };
                    if bridge
                        .approval_tx
                        .send(ForwardedApproval {
                            request,
                            reply: reply_tx,
                        })
                        .is_err()
                    {
                        return Ok(ToolRun::from_output(ToolOutput::Fail(format!(
                            "acp-run dir '{}' is outside the workspace and no approval channel is available",
                            resolved.display()
                        ))));
                    }
                    match reply_rx.await.unwrap_or((ApprovalDecision::Cancel, None)).0 {
                        ApprovalDecision::Accept | ApprovalDecision::AcceptForSession => {
                            push_root_variants(
                                &mut granted_dirs,
                                &bridge.policy.workspace_root,
                                &resolved,
                            );
                        }
                        ApprovalDecision::Decline => {
                            return Ok(ToolRun::from_output(ToolOutput::Fail(format!(
                                "user declined acp-run in directory '{}'",
                                resolved.display()
                            ))));
                        }
                        ApprovalDecision::DeclineWithReason(reason) => {
                            return Ok(ToolRun::from_output(ToolOutput::Fail(reason)));
                        }
                        ApprovalDecision::Cancel => {
                            bridge.cancel.cancel();
                            return Ok(ToolRun::from_output(ToolOutput::Fail(
                                "acp agent cancelled".to_string(),
                            )));
                        }
                    }
                }
                resolved
            }
            None => bridge.policy.workspace_root.clone(),
        };

        if let Some(hooks) = &self.hooks
            && let Some(reason) = fire_hooks(
                hooks,
                &parent,
                &bridge.policy.workspace_root,
                args,
                &task,
                None,
                HookEvent::SubagentStart,
            )
            .await
        {
            return Ok(ToolRun::from_output(ToolOutput::Fail(reason)));
        }

        let title: String = name
            .clone()
            .or_else(|| {
                task.lines()
                    .next()
                    .map(|line| line.chars().take(60).collect())
            })
            .unwrap_or_else(|| "acp task".to_string());
        let harness_tag = format!("acp:{agent_id}");
        let child_session = parent
            .create_child(Some(harness_tag.clone()), Some(title))
            .await
            .map_err(ToolError::Unknown)?;
        let child_session_id = child_session.id().to_string();

        let item_id = ItemId::new();
        let _ = bridge.event_tx.send(AgentEvent::ItemStarted {
            item: SessionItem::SubagentRun {
                id: item_id.clone(),
                name: name.clone(),
                agent: agent_id.to_string(),
                status: ItemStatus::InProgress,
                report: None,
                child_session_id: Some(child_session_id.clone()),
                model: Some(harness_tag.clone()),
                approval_mode: bridge.policy.mode,
                steps_used: 0,
                max_steps: 0,
                usage: Usage::default(),
                est_cost_usd: None,
                active_tool: None,
            },
        });

        let AcpChild {
            cmd_tx,
            mut event_rx,
        } = self
            .spawner
            .spawn(agent_id, child_session, spawn_cwd.clone());
        let _ = cmd_tx.send(AgentCommand::SubmitPrompt(task.clone()));

        let timeout_secs = parsed
            .timeout_secs
            .unwrap_or(DEFAULT_TIMEOUT_SECS)
            .clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS);

        let mut report = String::new();
        let mut reported_model: Option<String> = None;
        let mut error: Option<String> = None;
        let mut end_reason: Option<TurnEndReason> = None;
        let mut cancelled = false;
        let mut session_auto_approve_in_dirs = false;

        let outcome = tokio::time::timeout(Duration::from_secs(timeout_secs), async {
            loop {
                tokio::select! {
                    _ = bridge.cancel.cancelled() => {
                        let _ = cmd_tx.send(AgentCommand::Cancel);
                        cancelled = true;
                        break;
                    }
                    event = event_rx.recv() => {
                        let Some(event) = event else {
                            break;
                        };
                        match event {
                            AgentEvent::TurnStarted { model, .. } => {
                                let trimmed = model.trim();
                                if !trimmed.is_empty()
                                    && trimmed != agent_id
                                    && trimmed != harness_tag
                                {
                                    reported_model = Some(trimmed.to_string());
                                }
                            }
                            AgentEvent::ItemDelta {
                                delta: ItemDelta::AgentText(chunk),
                                ..
                            } => report.push_str(&chunk),
                            AgentEvent::ApprovalRequested { request } => {
                                let request_id = request.request_id.clone();
                                let detail = request.preview.detail.clone();
                                let in_granted = all_paths_within_granted(
                                    &detail,
                                    &spawn_cwd,
                                    &granted_dirs,
                                );
                                if in_granted
                                    && (bridge.policy.mode == ApprovalMode::Auto
                                        || session_auto_approve_in_dirs)
                                {
                                    let _ = cmd_tx.send(AgentCommand::Approve {
                                        request_id,
                                        decision: ApprovalDecision::AcceptForSession,
                                        scope: None,
                                    });
                                    continue;
                                }
                                let (reply_tx, reply_rx) = oneshot::channel();
                                let forwarded = ForwardedApproval {
                                    request,
                                    reply: reply_tx,
                                };
                                if bridge.approval_tx.send(forwarded).is_ok() {
                                    let (decision, scope) = reply_rx
                                        .await
                                        .unwrap_or((ApprovalDecision::Cancel, None));
                                    if decision == ApprovalDecision::AcceptForSession {
                                        session_auto_approve_in_dirs = true;
                                        for raw in extract_preview_paths(&detail) {
                                            let resolved = normalize_path_against(
                                                &spawn_cwd,
                                                Path::new(raw),
                                            );
                                            let grant_root = if resolved.is_dir() {
                                                resolved
                                            } else {
                                                resolved
                                                    .parent()
                                                    .unwrap_or(&resolved)
                                                    .to_path_buf()
                                            };
                                            push_root_variants(
                                                &mut granted_dirs,
                                                &spawn_cwd,
                                                &grant_root,
                                            );
                                        }
                                    }
                                    let _ = cmd_tx.send(AgentCommand::Approve {
                                        request_id,
                                        decision,
                                        scope,
                                    });
                                } else {
                                    let _ = cmd_tx.send(AgentCommand::Cancel);
                                }
                            }
                            AgentEvent::TurnCompleted { reason, .. } => {
                                end_reason = Some(reason);
                                break;
                            }
                            AgentEvent::Error { message, .. } => error = Some(message),
                            _ => {}
                        }
                    }
                }
            }
        })
        .await;
        let timed_out = outcome.is_err();

        if timed_out || cancelled {
            let _ = cmd_tx.send(AgentCommand::Cancel);
            let drain = async {
                loop {
                    match event_rx.recv().await {
                        Some(AgentEvent::ItemDelta {
                            delta: ItemDelta::AgentText(chunk),
                            ..
                        }) => report.push_str(&chunk),
                        Some(AgentEvent::TurnCompleted { reason, .. }) => {
                            end_reason = Some(reason);
                            break;
                        }
                        Some(AgentEvent::Error { message, .. }) => error = Some(message),
                        Some(_) => {}
                        None => break,
                    }
                }
            };
            let _ = tokio::time::timeout(CANCEL_GRACE, drain).await;
        }
        let _ = cmd_tx.send(AgentCommand::Quit);

        let (status, text) = if cancelled {
            (ItemStatus::Cancelled, "acp agent cancelled".to_string())
        } else {
            match end_reason {
                Some(TurnEndReason::Completed) => {
                    let text = if report.trim().is_empty() {
                        "acp agent completed with no text".to_string()
                    } else {
                        report
                    };
                    (ItemStatus::Succeeded, text)
                }
                Some(TurnEndReason::Aborted { .. }) => {
                    (ItemStatus::Cancelled, "acp agent cancelled".to_string())
                }
                Some(TurnEndReason::Failed { error }) => (ItemStatus::Failed, error),
                Some(TurnEndReason::MaxTokens) => (
                    ItemStatus::Failed,
                    failure_text(&report, error, "acp agent stopped at max tokens"),
                ),
                Some(_) => (
                    ItemStatus::Failed,
                    failure_text(&report, error, "acp agent did not complete"),
                ),
                None => (
                    ItemStatus::Failed,
                    failure_text(
                        &report,
                        error,
                        &format!("acp agent timed out after {timeout_secs}s"),
                    ),
                ),
            }
        };
        let output = if status == ItemStatus::Succeeded {
            ToolOutput::Text(text.clone())
        } else {
            ToolOutput::Fail(text.clone())
        };

        let _ = bridge.event_tx.send(AgentEvent::ItemCompleted {
            item: SessionItem::SubagentRun {
                id: item_id,
                name,
                agent: agent_id.to_string(),
                status,
                report: Some(text.clone()),
                child_session_id: Some(child_session_id.clone()),
                model: Some(match reported_model {
                    Some(model) => format!("{harness_tag} ({model})"),
                    None => harness_tag,
                }),
                approval_mode: bridge.policy.mode,
                steps_used: 0,
                max_steps: 0,
                usage: Usage::default(),
                est_cost_usd: None,
                active_tool: None,
            },
        });

        if let Some(hooks) = &self.hooks {
            let _ = fire_hooks(
                hooks,
                &parent,
                &bridge.policy.workspace_root,
                args,
                &task,
                Some(&text),
                HookEvent::SubagentStop,
            )
            .await;
        }

        let mut run = ToolRun::from_output(output);
        run.observation.hint = Some(format!("child_session_id: {child_session_id}"));
        Ok(run)
    }
}
