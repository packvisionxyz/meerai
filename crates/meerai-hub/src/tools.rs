use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use meerai_agents::RewindScope;
use meerai_core::env::now_millis;
use meerai_core::{
    EffectClass, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec, Toolset, async_trait,
};
use meerai_session::{QuestionAnswer, SessionId};
use meerai_store::{
    HubAgent, HubAgentCapabilities, HubAgentRole, HubAgentState, HubCostWindow, HubDirAccess,
    HubDirGrant, HubNotifyMode, HubPermissionRequestStatus, HubRunState, HubTaskStatus,
    HubToolProfile, HubTriggerKind, HubWorkspaceIsolation,
};
use serde::Deserialize;

use crate::dto::{
    AmendRunRequest, AnswerQuestionRequest, ClearWorkspaceMcpAuthRequest,
    CompleteWorkspaceMcpAuthRequest, ContinueRunRequest, CreateAgentRequest, CreateTriggerRequest,
    HubSseEvent, PermissionDecisionAction, SaveWorkspaceMcpCredentialsRequest,
    StartWorkspaceMcpAuthRequest, UpdateAgentRequest, UpdateTriggerRequest, UpsertTaskRequest,
    deserialize_double_option,
};
use crate::error::HubError;
use crate::permissions::{
    canonicalize_path_allowing_missing, clamp_worker_capabilities_with_workspace_network,
    default_capabilities_for_template_with_mode, path_to_clean_string,
};
use meerai_core::prompt::MCP_AUTH_CHAT_RULE;

use crate::runner::{HubRunner, clamp_approval_mode};
use crate::templates::default_worker_templates;

const TOOLSET_NAME: &str = "hub";

const TOOL_AGENT_CREATE: &str = "hub-agent_create";
const TOOL_AGENT_UPDATE: &str = "hub-agent_update";
const TOOL_AGENT_REMOVE: &str = "hub-agent_remove";
const TOOL_WORKER_TERMINATE: &str = "hub-worker_terminate";
const TOOL_TRIGGER_SET: &str = "hub-trigger_set";
const TOOL_TRIGGER_REMOVE: &str = "hub-trigger_remove";
const TOOL_TASK_UPSERT: &str = "hub-task_upsert";
const TOOL_TASK_LIST: &str = "hub-task_list";
const TOOL_TASK_REMOVE: &str = "hub-task_remove";
const TOOL_ASSIGN: &str = "hub-assign";
const TOOL_OBSERVE: &str = "hub-observe";
const TOOL_FOLLOW: &str = "hub-follow";
const TOOL_WAIT: &str = "hub-wait";
const TOOL_AMEND: &str = "hub-amend";
const TOOL_CONTINUE: &str = "hub-continue";
const TOOL_REWIND: &str = "hub-rewind";
const TOOL_ANSWER_QUESTION: &str = "hub-answer_question";
const TOOL_ESCALATE_QUESTION: &str = "hub-escalate_question";
const TOOL_LIST_PERMISSION_REQUESTS: &str = "hub-list_permission_requests";
const TOOL_DECIDE_PERMISSION_REQUEST: &str = "hub-decide_permission_request";
const TOOL_REQUEST_NETWORK: &str = "hub-request_network";
const TOOL_LIST_BINARIES: &str = "hub-list_binaries";
const TOOL_REQUEST_BINARY: &str = "hub-request_binary";
const TOOL_STOP: &str = "hub-stop";
const TOOL_RUN_REMOVE: &str = "hub-run_remove";
const TOOL_MESSAGE_ORCHESTRATOR: &str = "hub-message_orchestrator";
const TOOL_CHECKPOINT_CREATE: &str = "hub-checkpoint_create";
const TOOL_CHECKPOINT_LIST: &str = "hub-checkpoint_list";
const TOOL_CHECKPOINT_DIFF: &str = "hub-checkpoint_diff";
const TOOL_CHECKPOINT_RESTORE: &str = "hub-checkpoint_restore";
const TOOL_SUGGEST_TOOL: &str = "hub-suggest_tool";
const TOOL_ENV_SET: &str = "hub-env_set";
const TOOL_ENV_GET: &str = "hub-env_get";
const TOOL_ENV_LIST: &str = "hub-env_list";
const TOOL_DECIDE_ENV_REQUEST: &str = "hub-decide_env_request";
const TOOL_MCP_AUTH_STATUS: &str = "hub-mcp_auth_status";
const TOOL_MCP_AUTH_START: &str = "hub-mcp_auth_start";
const TOOL_MCP_AUTH_COMPLETE: &str = "hub-mcp_auth_complete";
const TOOL_MCP_AUTH_STORE: &str = "hub-mcp_auth_store";
const TOOL_MCP_AUTH_CLEAR: &str = "hub-mcp_auth_clear";
const TOOL_CONNECTOR_SCHEMA: &str = "hub-connector_schema";
const TOOL_CONNECTOR_LIST: &str = "hub-connector_list";
const TOOL_CONNECTOR_CREATE: &str = "hub-connector_create";
const TOOL_CONNECTOR_UPDATE: &str = "hub-connector_update";
const TOOL_CONNECTOR_INSTALL_PACK: &str = "hub-connector_install_pack";
const TOOL_CONNECTOR_TEST: &str = "hub-connector_test";
const TOOL_CONNECTOR_SEND: &str = "hub-connector_send";
const TOOL_CONNECTOR_REMOVE: &str = "hub-connector_remove";
const TOOL_TOOL_UPSERT: &str = "hub-tool_upsert";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HubManagerTool {
    AgentCreate,
    AgentUpdate,
    AgentRemove,
    WorkerTerminate,
    TriggerSet,
    TriggerRemove,
    TaskUpsert,
    TaskList,
    TaskRemove,
    Assign,
    Observe,
    Follow,
    Wait,
    Amend,
    Continue,
    Rewind,
    AnswerQuestion,
    EscalateQuestion,
    ListPermissionRequests,
    DecidePermissionRequest,
    RequestNetwork,
    ListBinaries,
    RequestBinary,
    Stop,
    RunRemove,
    MessageOrchestrator,
    CheckpointCreate,
    CheckpointList,
    CheckpointDiff,
    CheckpointRestore,
    SuggestTool,
    EnvSet,
    EnvGet,
    EnvList,
    DecideEnvRequest,
    McpAuthStatus,
    McpAuthStart,
    McpAuthComplete,
    McpAuthStore,
    McpAuthClear,
    ConnectorSchema,
    ConnectorList,
    ConnectorCreate,
    ConnectorUpdate,
    ConnectorInstallPack,
    ConnectorTest,
    ConnectorSend,
    ConnectorRemove,
    ToolUpsert,
}

impl HubManagerTool {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            TOOL_AGENT_CREATE => Some(Self::AgentCreate),
            TOOL_AGENT_UPDATE => Some(Self::AgentUpdate),
            TOOL_AGENT_REMOVE => Some(Self::AgentRemove),
            TOOL_WORKER_TERMINATE => Some(Self::WorkerTerminate),
            TOOL_TRIGGER_SET => Some(Self::TriggerSet),
            TOOL_TRIGGER_REMOVE => Some(Self::TriggerRemove),
            TOOL_TASK_UPSERT => Some(Self::TaskUpsert),
            TOOL_TASK_LIST => Some(Self::TaskList),
            TOOL_TASK_REMOVE => Some(Self::TaskRemove),
            TOOL_ASSIGN => Some(Self::Assign),
            TOOL_OBSERVE => Some(Self::Observe),
            TOOL_FOLLOW => Some(Self::Follow),
            TOOL_WAIT => Some(Self::Wait),
            TOOL_AMEND => Some(Self::Amend),
            TOOL_CONTINUE => Some(Self::Continue),
            TOOL_REWIND => Some(Self::Rewind),
            TOOL_ANSWER_QUESTION => Some(Self::AnswerQuestion),
            TOOL_ESCALATE_QUESTION => Some(Self::EscalateQuestion),
            TOOL_LIST_PERMISSION_REQUESTS => Some(Self::ListPermissionRequests),
            TOOL_DECIDE_PERMISSION_REQUEST => Some(Self::DecidePermissionRequest),
            TOOL_REQUEST_NETWORK => Some(Self::RequestNetwork),
            TOOL_LIST_BINARIES => Some(Self::ListBinaries),
            TOOL_REQUEST_BINARY => Some(Self::RequestBinary),
            TOOL_STOP => Some(Self::Stop),
            TOOL_RUN_REMOVE => Some(Self::RunRemove),
            TOOL_MESSAGE_ORCHESTRATOR => Some(Self::MessageOrchestrator),
            TOOL_CHECKPOINT_CREATE => Some(Self::CheckpointCreate),
            TOOL_CHECKPOINT_LIST => Some(Self::CheckpointList),
            TOOL_CHECKPOINT_DIFF => Some(Self::CheckpointDiff),
            TOOL_CHECKPOINT_RESTORE => Some(Self::CheckpointRestore),
            TOOL_SUGGEST_TOOL => Some(Self::SuggestTool),
            TOOL_ENV_SET => Some(Self::EnvSet),
            TOOL_ENV_GET => Some(Self::EnvGet),
            TOOL_ENV_LIST => Some(Self::EnvList),
            TOOL_DECIDE_ENV_REQUEST => Some(Self::DecideEnvRequest),
            TOOL_MCP_AUTH_STATUS => Some(Self::McpAuthStatus),
            TOOL_MCP_AUTH_START => Some(Self::McpAuthStart),
            TOOL_MCP_AUTH_COMPLETE => Some(Self::McpAuthComplete),
            TOOL_MCP_AUTH_STORE => Some(Self::McpAuthStore),
            TOOL_MCP_AUTH_CLEAR => Some(Self::McpAuthClear),
            TOOL_CONNECTOR_SCHEMA => Some(Self::ConnectorSchema),
            TOOL_CONNECTOR_LIST => Some(Self::ConnectorList),
            TOOL_CONNECTOR_CREATE => Some(Self::ConnectorCreate),
            TOOL_CONNECTOR_UPDATE => Some(Self::ConnectorUpdate),
            TOOL_CONNECTOR_INSTALL_PACK => Some(Self::ConnectorInstallPack),
            TOOL_CONNECTOR_TEST => Some(Self::ConnectorTest),
            TOOL_CONNECTOR_SEND => Some(Self::ConnectorSend),
            TOOL_CONNECTOR_REMOVE => Some(Self::ConnectorRemove),
            TOOL_TOOL_UPSERT => Some(Self::ToolUpsert),
            _ => None,
        }
    }

    fn effect(self) -> EffectClass {
        match self {
            Self::TaskList
            | Self::Observe
            | Self::Follow
            | Self::Wait
            | Self::ListPermissionRequests
            | Self::RequestNetwork
            | Self::ListBinaries
            | Self::CheckpointList
            | Self::CheckpointDiff
            | Self::SuggestTool
            | Self::EnvList
            | Self::EnvGet
            | Self::McpAuthStatus
            | Self::ConnectorSchema
            | Self::ConnectorList => EffectClass::Read,
            Self::MessageOrchestrator
            | Self::McpAuthStart
            | Self::ConnectorTest
            | Self::ConnectorSend => EffectClass::External,
            Self::AgentCreate
            | Self::AgentUpdate
            | Self::AgentRemove
            | Self::WorkerTerminate
            | Self::TriggerSet
            | Self::TriggerRemove
            | Self::TaskUpsert
            | Self::TaskRemove
            | Self::Assign
            | Self::Amend
            | Self::Continue
            | Self::Rewind
            | Self::AnswerQuestion
            | Self::EscalateQuestion
            | Self::DecidePermissionRequest
            | Self::RequestBinary
            | Self::Stop
            | Self::RunRemove
            | Self::CheckpointCreate
            | Self::CheckpointRestore
            | Self::EnvSet
            | Self::DecideEnvRequest
            | Self::McpAuthComplete
            | Self::McpAuthStore
            | Self::McpAuthClear
            | Self::ConnectorCreate
            | Self::ConnectorUpdate
            | Self::ConnectorInstallPack
            | Self::ConnectorRemove
            | Self::ToolUpsert => EffectClass::Write,
        }
    }
}

pub struct HubManagerToolset {
    runner: Arc<HubRunner>,
    orchestrator_id: String,
    session_id: Option<String>,
}

impl HubManagerToolset {
    pub fn new(runner: Arc<HubRunner>, orchestrator_id: String) -> Self {
        Self {
            runner,
            orchestrator_id,
            session_id: None,
        }
    }

    pub fn with_session(
        runner: Arc<HubRunner>,
        orchestrator_id: String,
        session_id: Option<String>,
    ) -> Self {
        Self {
            runner,
            orchestrator_id,
            session_id,
        }
    }

    fn load_orchestrator(&self) -> Result<HubAgent, ToolError> {
        let hub = self.runner.store().hub();
        let agent = hub
            .get_agent(&self.orchestrator_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err("orchestrator no longer exists".to_string()))?;
        if agent.role != HubAgentRole::Orchestrator || agent.state != HubAgentState::Active {
            return Err(tool_err(
                "403 forbidden: hub-* tools require an active orchestrator".to_string(),
            ));
        }
        Ok(agent)
    }

    fn check_subordinate_workspace(
        orch: &HubAgent,
        workspace: Option<&str>,
    ) -> Result<String, ToolError> {
        let orch_norm = path_to_clean_string(&canonicalize_path_allowing_missing(&orch.workspace));
        let Some(raw) = workspace.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(orch_norm);
        };
        let target = path_to_clean_string(&canonicalize_path_allowing_missing(raw));
        let orch_path = Path::new(&orch_norm);
        let target_path = Path::new(&target);
        if !target.is_empty() && (target == orch_norm || target_path.starts_with(orch_path)) {
            Ok(target)
        } else {
            Err(tool_err(format!(
                "403 forbidden: workspace {target} is outside orchestrator workspace {}",
                orch.workspace
            )))
        }
    }

    fn load_worker_in_workspace(
        &self,
        orch: &HubAgent,
        agent_id: &str,
    ) -> Result<HubAgent, ToolError> {
        let agent = self
            .runner
            .store()
            .hub()
            .get_agent(agent_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err(format!("agent {agent_id} not found")))?;
        if agent.workspace != orch.workspace {
            return Err(tool_err(
                "403 forbidden: cross-workspace access denied".to_string(),
            ));
        }
        if agent.role != HubAgentRole::Worker {
            return Err(tool_err("target must be a subordinate worker".to_string()));
        }
        Ok(agent)
    }

    fn create_clamped_worker(
        &self,
        orch: &HubAgent,
        req: WorkerCreateArgs,
    ) -> Result<HubAgent, ToolError> {
        let target_dir = Self::check_subordinate_workspace(orch, req.workspace.as_deref())?;
        let orch_norm = path_to_clean_string(&canonicalize_path_allowing_missing(&orch.workspace));
        let scoped_subdir = (target_dir != orch_norm).then_some(target_dir);
        let hub = self.runner.store().hub();
        let existing_workers = hub
            .list_agents(Some(&orch.workspace))
            .map_err(|e| tool_err(e.to_string()))?
            .into_iter()
            .filter(|a| a.role == HubAgentRole::Worker)
            .count();
        let max_workers = self.runner.runtime().max_workers;
        if existing_workers >= max_workers {
            return Err(tool_err(format!(
                "workspace worker limit reached ({existing_workers} / {max_workers})"
            )));
        }

        let template_spec = match req
            .template
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(id) => Some(
                crate::templates::resolve_worker_type_spec(Path::new(&orch.workspace), id)
                    .ok_or_else(|| {
                        let valid = default_worker_templates()
                            .iter()
                            .map(|t| t.id)
                            .collect::<Vec<_>>()
                            .join(", ");
                        tool_err(format!(
                            "unknown worker template '{id}' (available: {valid})"
                        ))
                    })?,
            ),
            None => None,
        };

        let spent = self
            .runner
            .store()
            .usage()
            .cost_by_agent_since(&orch.id, orch.cost_window.window_start_ms(now_millis()))
            .map_err(|e| tool_err(e.to_string()))?;
        let requested_profile = req
            .tool_profile
            .or_else(|| template_spec.as_ref().map(|t| t.tool_profile))
            .unwrap_or(HubToolProfile::Full);
        let tool_profile = clamp_tool_profile(requested_profile, orch.tool_profile);
        let requested_mode = req
            .approval_mode
            .as_deref()
            .or_else(|| template_spec.as_ref().map(|t| t.approval_mode.as_str()))
            .unwrap_or(&orch.approval_mode);
        let approval_mode = clamp_approval_mode(requested_mode, &orch.approval_mode);
        let approval_mode = if tool_profile == HubToolProfile::Readonly {
            "ask".to_string()
        } else {
            approval_mode
        };
        let max_cost_usd = clamp_budget(req.max_cost_usd, orch.max_cost_usd, spent);
        let cost_window = clamp_cost_window(req.cost_window, orch.max_cost_usd, orch.cost_window);
        let instructions = match &template_spec {
            Some(spec) => Some(
                match req
                    .instructions
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(extra) => format!("{}\n\n{extra}", spec.instructions),
                    None => spec.instructions.clone(),
                },
            ),
            None => req.instructions,
        };
        let workspace_isolation = req
            .workspace_isolation
            .or_else(|| template_spec.as_ref().map(|t| t.workspace_isolation))
            .unwrap_or(HubWorkspaceIsolation::SharedLock);
        let notify_manager = req
            .notify_manager
            .or_else(|| template_spec.as_ref().map(|t| t.notify_manager))
            .unwrap_or(HubNotifyMode::Always);

        let workspace_dirs = self.runner.workspace_dirs_for(&orch.workspace);
        let template_dir = scoped_subdir.as_deref().unwrap_or(&orch.workspace);
        let mut requested_caps = req.capabilities.or_else(|| {
            template_spec.as_ref().map(|spec| {
                let cap_id = if spec.builtin {
                    spec.id.as_str()
                } else {
                    "implementer"
                };
                default_capabilities_for_template_with_mode(cap_id, template_dir, &approval_mode)
            })
        });
        if let Some(subdir) = scoped_subdir {
            let subdir_access = if tool_profile == HubToolProfile::Readonly
                || tool_profile == HubToolProfile::Support
                || approval_mode.eq_ignore_ascii_case("plan")
            {
                HubDirAccess::Read
            } else {
                HubDirAccess::ReadWrite
            };
            if let Some(caps) = &mut requested_caps {
                if !caps.working_dirs.iter().any(|g| {
                    path_to_clean_string(&canonicalize_path_allowing_missing(&g.path)) == subdir
                }) {
                    caps.working_dirs.push(HubDirGrant {
                        path: subdir,
                        permission: subdir_access,
                    });
                }
            } else {
                requested_caps = Some(HubAgentCapabilities {
                    working_dirs: vec![HubDirGrant {
                        path: subdir,
                        permission: subdir_access,
                    }],
                    ..Default::default()
                });
            }
        }
        let ws_net = self.runner.workspace_network_for(&orch.workspace);
        let capabilities = requested_caps.map(|caps| {
            clamp_worker_capabilities_with_workspace_network(
                &caps,
                orch,
                &workspace_dirs,
                ws_net,
                tool_profile,
                &approval_mode,
            )
        });

        self.runner
            .create_agent(CreateAgentRequest {
                name: req.name,
                workspace: orch.workspace.clone(),
                role: HubAgentRole::Worker,
                agent_definition: req.definition,
                instructions,
                provider: req
                    .provider
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .or_else(|| template_spec.as_ref().and_then(|s| s.provider.clone())),
                model: req
                    .model
                    .map(|m| m.trim().to_string())
                    .filter(|m| !m.is_empty())
                    .or_else(|| template_spec.as_ref().and_then(|s| s.model.clone())),
                approval_mode,
                tool_profile,
                allowed_tools: req.allowed_tools,
                permissions_yaml: req.permissions_yaml,
                capabilities,
                workspace_isolation,
                notify_manager,
                run_deadline_secs: req.run_deadline_secs.unwrap_or(1_800),
                max_cost_usd,
                cost_window: Some(cost_window),
                max_concurrency: req.max_concurrency,
                effort: template_spec.as_ref().and_then(|s| s.effort.clone()),
                temperature: template_spec.as_ref().and_then(|s| s.temperature),
            })
            .map_err(hub_err)
    }

    async fn handle_agent_create(&self, args: &str) -> Result<ToolOutput, ToolError> {
        let orch = self.load_orchestrator()?;
        let req: WorkerCreateArgs = parse_args(args)?;
        let created = self.create_clamped_worker(&orch, req)?;
        json_out(&created)
    }

    async fn handle_agent_update(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            agent_id: String,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            definition: Option<Option<String>>,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            instructions: Option<Option<String>>,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            provider: Option<Option<String>>,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            model: Option<Option<String>>,
            #[serde(default)]
            approval_mode: Option<String>,
            #[serde(default)]
            tool_profile: Option<HubToolProfile>,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            allowed_tools: Option<Option<Vec<String>>>,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            permissions_yaml: Option<Option<String>>,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            capabilities: Option<Option<HubAgentCapabilities>>,
            #[serde(default)]
            workspace_isolation: Option<HubWorkspaceIsolation>,
            #[serde(default)]
            notify_manager: Option<HubNotifyMode>,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            max_cost_usd: Option<Option<f64>>,
            #[serde(default)]
            cost_window: Option<HubCostWindow>,
            #[serde(default)]
            run_deadline_secs: Option<u64>,
            #[serde(default)]
            state: Option<HubAgentState>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let target = self.load_worker_in_workspace(&orch, &req.agent_id)?;
        let spent = self
            .runner
            .store()
            .usage()
            .cost_by_agent_since(&orch.id, orch.cost_window.window_start_ms(now_millis()))
            .map_err(|e| tool_err(e.to_string()))?;
        let clamped_profile = req
            .tool_profile
            .map(|p| clamp_tool_profile(p, orch.tool_profile));
        let effective_profile = clamped_profile.unwrap_or(target.tool_profile);
        let clamped_mode = req.approval_mode.map(|m| {
            let clamped = clamp_approval_mode(&m, &orch.approval_mode);
            if effective_profile == HubToolProfile::Readonly {
                "plan".to_string()
            } else {
                clamped
            }
        });
        let clamped_cost = if req.max_cost_usd.is_some() {
            req.max_cost_usd
                .map(|opt| clamp_budget(opt, orch.max_cost_usd, spent))
        } else if req.cost_window.is_some() && orch.max_cost_usd.is_some() {
            Some(clamp_budget(target.max_cost_usd, orch.max_cost_usd, spent))
        } else {
            None
        };
        let clamped_window = if req.cost_window.is_some() || req.max_cost_usd.is_some() {
            Some(clamp_cost_window(
                req.cost_window.or(Some(target.cost_window)),
                orch.max_cost_usd,
                orch.cost_window,
            ))
        } else {
            None
        };

        let effective_mode = clamped_mode
            .as_deref()
            .unwrap_or(&target.approval_mode)
            .to_string();
        let workspace_dirs = self.runner.workspace_dirs_for(&orch.workspace);
        let ws_net = self.runner.workspace_network_for(&orch.workspace);
        let clamped_caps = req.capabilities.map(|opt| {
            opt.map(|caps| {
                clamp_worker_capabilities_with_workspace_network(
                    &caps,
                    &orch,
                    &workspace_dirs,
                    ws_net.clone(),
                    effective_profile,
                    &effective_mode,
                )
            })
        });

        let updated = self
            .runner
            .update_agent(
                &req.agent_id,
                UpdateAgentRequest {
                    agent_definition: req.definition,
                    instructions: req.instructions,
                    provider: req.provider,
                    model: req.model,
                    approval_mode: clamped_mode,
                    tool_profile: clamped_profile,
                    allowed_tools: req.allowed_tools,
                    permissions_yaml: req.permissions_yaml,
                    capabilities: clamped_caps,
                    workspace_isolation: req.workspace_isolation,
                    notify_manager: req.notify_manager,
                    run_deadline_secs: req.run_deadline_secs,
                    max_cost_usd: clamped_cost,
                    cost_window: clamped_window,
                    max_concurrency: None,
                    state: req.state,
                    ..Default::default()
                },
            )
            .map_err(hub_err)?;
        json_out(&updated)
    }

    async fn handle_agent_remove(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            agent_id: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let _ = self.load_worker_in_workspace(&orch, &req.agent_id)?;
        self.runner
            .delete_agent(&req.agent_id)
            .await
            .map_err(hub_err)?;
        json_out(&serde_json::json!({ "deleted": true, "agent_id": req.agent_id }))
    }

    async fn handle_trigger_set(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            agent_id: Option<String>,
            #[serde(default)]
            worker_type: Option<String>,
            #[serde(default)]
            kind: Option<HubTriggerKind>,
            #[serde(default)]
            trigger_id: Option<String>,
            #[serde(default)]
            spec: Option<String>,
            #[serde(default)]
            prompt: Option<String>,
            #[serde(default = "default_true")]
            enabled: bool,
            #[serde(default, deserialize_with = "deserialize_double_option")]
            timezone: Option<Option<String>>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        if let Some(kind) = req.kind
            && kind != HubTriggerKind::Schedule
        {
            return Err(tool_err(
                "403 forbidden: orchestrator may manage schedule triggers only (no webhooks)"
                    .to_string(),
            ));
        }
        if let Some(tid) = req.trigger_id.as_deref() {
            let existing = self
                .runner
                .get_trigger_any(tid)
                .map_err(hub_err)?
                .ok_or_else(|| tool_err(format!("trigger {tid} not found")))?;
            if existing.kind != HubTriggerKind::Schedule {
                return Err(tool_err(
                    "403 forbidden: cannot edit webhook triggers".to_string(),
                ));
            }
            if !existing.agent_id.trim().is_empty() {
                let _ = self.load_worker_in_workspace(&orch, &existing.agent_id)?;
            } else if existing.workspace.as_deref() != Some(orch.workspace.as_str()) {
                return Err(tool_err(
                    "403 forbidden: trigger belongs to another workspace".to_string(),
                ));
            }
            if let Some(aid) = req.agent_id.as_deref() {
                let _ = self.load_worker_in_workspace(&orch, aid)?;
            }
            let edits = req.spec.is_some()
                || req.prompt.is_some()
                || req.timezone.is_some()
                || req.agent_id.is_some()
                || req.worker_type.is_some();
            if edits {
                let updated = self
                    .runner
                    .update_trigger(
                        tid,
                        UpdateTriggerRequest {
                            agent_id: req.agent_id,
                            target_worker_type: req.worker_type.map(|wt| {
                                let trimmed = wt.trim();
                                (!trimmed.is_empty()).then(|| trimmed.to_string())
                            }),
                            spec: req.spec,
                            timezone: req.timezone,
                            prompt: req.prompt,
                        },
                    )
                    .map_err(hub_err)?;
                return json_out(&updated);
            }
            let updated = self
                .runner
                .set_trigger_enabled(tid, req.enabled)
                .map_err(hub_err)?;
            return json_out(&updated);
        }
        let (target_agent_id, target_worker_type) = if let Some(wt) = req
            .worker_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            (String::new(), Some(wt.to_string()))
        } else {
            let agent_id = req.agent_id.ok_or_else(|| {
                tool_err(
                    "hub-trigger_set requires worker_type or agent_id when creating a trigger"
                        .to_string(),
                )
            })?;
            let _ = self.load_worker_in_workspace(&orch, &agent_id)?;
            (agent_id, None)
        };
        let spec = req.spec.ok_or_else(|| {
            tool_err("hub-trigger_set requires spec when creating a trigger".to_string())
        })?;
        let prompt = req.prompt.ok_or_else(|| {
            tool_err("hub-trigger_set requires prompt when creating a trigger".to_string())
        })?;
        let created = self
            .runner
            .create_trigger(CreateTriggerRequest {
                agent_id: target_agent_id,
                workspace: Some(orch.workspace.clone()),
                target_worker_type,
                kind: HubTriggerKind::Schedule,
                spec,
                prompt,
                enabled: req.enabled,
                auth_mode: None,
                timezone: req.timezone.and_then(|opt| opt),
            })
            .map_err(hub_err)?;
        json_out(&created.trigger)
    }

    async fn handle_trigger_remove(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            trigger_id: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let existing = self
            .runner
            .get_trigger_any(&req.trigger_id)
            .map_err(hub_err)?
            .ok_or_else(|| tool_err(format!("trigger {} not found", req.trigger_id)))?;
        if existing.kind != HubTriggerKind::Schedule {
            return Err(tool_err(
                "403 forbidden: orchestrator cannot remove webhook triggers".to_string(),
            ));
        }
        if !existing.agent_id.trim().is_empty() {
            let _ = self.load_worker_in_workspace(&orch, &existing.agent_id)?;
        } else if existing.workspace.as_deref() != Some(orch.workspace.as_str()) {
            return Err(tool_err(
                "403 forbidden: trigger belongs to another workspace".to_string(),
            ));
        }
        self.runner
            .delete_trigger(&req.trigger_id)
            .map_err(hub_err)?;
        json_out(&serde_json::json!({ "deleted": true, "trigger_id": req.trigger_id }))
    }

    async fn handle_task_upsert(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            id: Option<String>,
            #[serde(default)]
            title: String,
            #[serde(default)]
            goal: String,
            #[serde(default)]
            status: Option<HubTaskStatus>,
            #[serde(default)]
            assigned_agent_id: Option<Option<String>>,
            #[serde(default)]
            active_run_id: Option<Option<String>>,
            #[serde(default)]
            summary: Option<Option<String>>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let task = self
            .runner
            .upsert_task(UpsertTaskRequest {
                id: req.id,
                workspace: orch.workspace,
                title: req.title,
                goal: req.goal,
                status: req.status,
                assigned_agent_id: req.assigned_agent_id,
                active_run_id: req.active_run_id,
                summary: req.summary,
            })
            .map_err(hub_err)?;
        json_out(&task)
    }

    async fn handle_task_list(&self) -> Result<ToolOutput, ToolError> {
        let orch = self.load_orchestrator()?;
        let tasks = self.runner.list_tasks(&orch.workspace).map_err(hub_err)?;
        json_out(&tasks)
    }

    async fn handle_task_remove(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            task_id: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let task = self
            .runner
            .store()
            .hub()
            .get_task(&req.task_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err(format!("task {} not found", req.task_id)))?;
        if task.workspace != orch.workspace {
            return Err(tool_err(
                "403 forbidden: cross-workspace task mutation denied".to_string(),
            ));
        }
        self.runner.delete_task(&req.task_id).map_err(hub_err)?;
        json_out(&serde_json::json!({ "deleted": true, "task_id": req.task_id }))
    }

    async fn handle_worker_terminate(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            agent_id: String,
            #[serde(default)]
            reason: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let worker = self.load_worker_in_workspace(&orch, &req.agent_id)?;
        let reason = req
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("orchestrator_terminated");
        let terminated = self
            .runner
            .terminate_worker(&worker.id, reason)
            .await
            .map_err(hub_err)?;
        json_out(&serde_json::json!({
            "terminated": true,
            "agent_id": terminated.id,
            "state": terminated.state.as_str(),
        }))
    }

    async fn handle_assign(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            agent_id: Option<String>,
            #[serde(default)]
            worker_type: Option<String>,
            #[serde(default)]
            idle_ttl_secs: Option<u64>,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            template: Option<String>,
            prompt: String,
            #[serde(default)]
            task_id: Option<String>,
            #[serde(default)]
            definition: Option<String>,
            #[serde(default)]
            instructions: Option<String>,
            #[serde(default)]
            provider: Option<String>,
            #[serde(default)]
            model: Option<String>,
            #[serde(default)]
            approval_mode: Option<String>,
            #[serde(default)]
            tool_profile: Option<HubToolProfile>,
            #[serde(default)]
            capabilities: Option<HubAgentCapabilities>,
            #[serde(default)]
            max_cost_usd: Option<f64>,
            #[serde(default)]
            cost_window: Option<HubCostWindow>,
            #[serde(default)]
            notify_manager: Option<HubNotifyMode>,
            #[serde(default)]
            wait: bool,
            #[serde(default)]
            wait_timeout_secs: Option<u64>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let hub = self.runner.store().hub();

        let mut spawned_worker_id: Option<String> = None;
        let target = if let Some(aid) = req.agent_id.as_deref() {
            let worker = self.load_worker_in_workspace(&orch, aid)?;
            if worker.state == HubAgentState::Terminated {
                return Err(tool_err(format!(
                    "worker '{}' ({}) is terminated; dispatch by worker_type instead",
                    worker.name, worker.id
                )));
            }
            worker
        } else if let Some(worker_type) = req
            .worker_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let spawned = self
                .runner
                .spawn_ephemeral_worker(
                    &orch.workspace,
                    worker_type,
                    req.idle_ttl_secs,
                    req.instructions,
                    req.provider,
                    req.model,
                    req.max_cost_usd,
                    None,
                )
                .map_err(hub_err)?;
            spawned_worker_id = Some(spawned.id.clone());
            spawned
        } else if let Some(name) = req.name.as_deref() {
            let existing = hub
                .list_agents(Some(&orch.workspace))
                .map_err(|e| tool_err(e.to_string()))?
                .into_iter()
                .find(|a| a.name == name);
            match existing {
                Some(agent) => {
                    if agent.role != HubAgentRole::Worker {
                        return Err(tool_err(
                            "cannot assign worker work to orchestrator".to_string(),
                        ));
                    }
                    agent
                }
                None => self.create_clamped_worker(
                    &orch,
                    WorkerCreateArgs {
                        name: name.to_string(),
                        workspace: Some(orch.workspace.clone()),
                        template: req.template,
                        definition: req.definition,
                        instructions: req.instructions,
                        provider: req.provider,
                        model: req.model,
                        approval_mode: req.approval_mode,
                        tool_profile: req.tool_profile,
                        allowed_tools: None,
                        permissions_yaml: None,
                        capabilities: req.capabilities,
                        workspace_isolation: None,
                        notify_manager: req.notify_manager,
                        max_cost_usd: req.max_cost_usd,
                        cost_window: req.cost_window,
                        run_deadline_secs: None,
                        max_concurrency: None,
                    },
                )?,
            }
        } else {
            return Err(tool_err(
                "hub-assign requires worker_type, agent_id, or name".to_string(),
            ));
        };

        let parent_run_id = self.session_id.as_deref().and_then(|sid| {
            self.runner
                .supervisor()
                .active_run_id(&SessionId::from(sid))
        });
        let caller_depth = self.runner.supervisor().active_chain_depth(&orch.id);
        let run = match self
            .runner
            .run_delegated_with_depth(
                &target.id,
                req.prompt,
                req.task_id,
                parent_run_id,
                Some(orch.id),
                caller_depth,
            )
            .await
        {
            Ok(run) => run,
            Err(err) => {
                if let Some(wid) = spawned_worker_id.as_deref() {
                    let _ = self
                        .runner
                        .terminate_worker(wid, "assign_dispatch_failed")
                        .await;
                }
                return Err(hub_err(err));
            }
        };
        if req.wait {
            let report = self
                .runner
                .wait_for_worker_run(
                    self.session_id.as_deref(),
                    &target.id,
                    &run.id,
                    req.wait_timeout_secs.unwrap_or(300),
                )
                .await
                .map_err(hub_err)?;
            let final_state = report
                .get("run_state")
                .cloned()
                .unwrap_or_else(|| serde_json::json!(run.state));
            let timed_out = report
                .get("timed_out")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            return json_out(&serde_json::json!({
                "agent_id": target.id,
                "run_id": run.id,
                "session_id": run.session_id,
                "state": final_state,
                "timed_out": timed_out,
                "report": report,
            }));
        }
        json_out(&serde_json::json!({
            "agent_id": target.id,
            "run_id": run.id,
            "session_id": run.session_id,
            "state": run.state,
        }))
    }

    async fn handle_observe(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            workspace: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        if !args.trim().is_empty() {
            let req: Args = parse_args(args)?;
            if let Some(ws) = req.workspace.as_deref() {
                let _ = Self::check_subordinate_workspace(&orch, Some(ws))?;
            }
        }
        let observed = self
            .runner
            .observe_workspace(&orch.workspace)
            .map_err(hub_err)?;
        json_out(&observed)
    }

    async fn handle_follow(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            agent_id: String,
            #[serde(default)]
            run_id: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let _ = self.load_worker_in_workspace(&orch, &req.agent_id)?;
        let report = self
            .runner
            .follow_worker(&req.agent_id, req.run_id.as_deref())
            .await
            .map_err(hub_err)?;
        json_out(&report)
    }

    async fn handle_wait(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            agent_id: String,
            run_id: String,
            #[serde(default)]
            timeout_secs: Option<u64>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let _ = self.load_worker_in_workspace(&orch, &req.agent_id)?;
        let report = self
            .runner
            .wait_for_worker_run(
                self.session_id.as_deref(),
                &req.agent_id,
                &req.run_id,
                req.timeout_secs.unwrap_or(300),
            )
            .await
            .map_err(hub_err)?;
        json_out(&report)
    }

    async fn handle_amend(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            run_id: String,
            #[serde(default)]
            steer: Option<String>,
            #[serde(default)]
            approval_mode: Option<String>,
            #[serde(default)]
            max_session_tokens: Option<u64>,
            #[serde(default)]
            max_cost_usd: Option<f64>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let run = self
            .runner
            .amend_run(
                &req.run_id,
                AmendRunRequest {
                    steer: req.steer,
                    approval_mode: req.approval_mode,
                    max_session_tokens: req.max_session_tokens,
                    max_cost_usd: req.max_cost_usd,
                },
                Some(&orch),
            )
            .await
            .map_err(hub_err)?;
        json_out(&run)
    }

    async fn handle_continue(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            run_id: String,
            prompt: String,
            #[serde(default)]
            inspected: bool,
            #[serde(default)]
            inspection_note: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let existing_run = self
            .runner
            .store()
            .hub()
            .get_run(&req.run_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err(format!("run {} not found", req.run_id)))?;
        let worker = self.load_worker_in_workspace(&orch, &existing_run.agent_id)?;
        const MAX_ORCHESTRATOR_CONTINUE_FAILURES: usize = 3;
        if existing_run.state == HubRunState::Failed {
            let consecutive_failures = self
                .runner
                .store()
                .hub()
                .list_runs(None, Some(&existing_run.agent_id), 10)
                .map(|runs| {
                    runs.into_iter()
                        .filter(|r| r.session_id == existing_run.session_id)
                        .take_while(|r| r.state == HubRunState::Failed)
                        .count()
                })
                .unwrap_or(0);
            if consecutive_failures >= MAX_ORCHESTRATOR_CONTINUE_FAILURES {
                return Ok(ToolOutput::Fail(format!(
                    "worker '{}' failed {consecutive_failures} consecutive runs on thread {}; stop retrying via hub-continue and fix the underlying blocker, change approach, or escalate to the operator with question-ask",
                    worker.name, existing_run.session_id
                )));
            }
        }
        let caller_depth = self.runner.supervisor().active_chain_depth(&orch.id);
        let next = self
            .runner
            .continue_run_with_depth(
                &req.run_id,
                ContinueRunRequest {
                    prompt: req.prompt,
                    inspected: req.inspected,
                    inspection_note: req.inspection_note,
                },
                caller_depth,
            )
            .await
            .map_err(hub_err)?;
        json_out(&next)
    }

    async fn handle_rewind(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            session_id: String,
            turn_id: String,
            scope: RewindScope,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let owner = self
            .runner
            .store()
            .hub()
            .session_owner(&req.session_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err(format!("hub thread {} not found", req.session_id)))?;
        let _ = self.load_worker_in_workspace(&orch, &owner)?;
        let restored = self
            .runner
            .rewind_session(&req.session_id, &req.turn_id, req.scope)
            .await
            .map_err(hub_err)?;
        json_out(&serde_json::json!({ "rewound": true, "restored_prompt": restored }))
    }

    async fn handle_answer_question(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            session_id: String,
            request_id: String,
            answers: Vec<QuestionAnswer>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let owner = self
            .runner
            .store()
            .hub()
            .session_owner(&req.session_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err(format!("hub thread {} not found", req.session_id)))?;
        let _ = self.load_worker_in_workspace(&orch, &owner)?;
        let resp = self
            .runner
            .answer_inbox_question(
                &req.session_id,
                &req.request_id,
                AnswerQuestionRequest {
                    answers: Some(req.answers),
                    rerun: false,
                    prompt: None,
                },
            )
            .await
            .map_err(hub_err)?;
        json_out(&resp)
    }

    async fn handle_escalate_question(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            session_id: String,
            request_id: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let owner = self
            .runner
            .store()
            .hub()
            .session_owner(&req.session_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err(format!("hub thread {} not found", req.session_id)))?;
        let _ = self.load_worker_in_workspace(&orch, &owner)?;
        self.runner
            .supervisor()
            .escalate_question(&req.session_id, &req.request_id);
        json_out(&serde_json::json!({ "escalated": true }))
    }

    async fn handle_list_permission_requests(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            status: Option<HubPermissionRequestStatus>,
        }
        let orch = self.load_orchestrator()?;
        let status = if args.trim().is_empty() {
            None
        } else {
            parse_args::<Args>(args)?.status
        };
        let list = self
            .runner
            .list_permission_requests(Some(&orch.workspace), status)
            .map_err(hub_err)?;
        json_out(&list)
    }

    async fn handle_decide_permission_request(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            request_id: String,
            decision: PermissionDecisionAction,
            #[serde(default)]
            granted_level: Option<String>,
            #[serde(default)]
            note: Option<String>,
            #[serde(default)]
            resume_prompt: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let updated = self
            .runner
            .decide_permission_request_as_orchestrator(
                &orch.id,
                &req.request_id,
                req.decision,
                req.granted_level,
                req.note,
                req.resume_prompt,
            )
            .await
            .map_err(hub_err)?;
        json_out(&updated)
    }

    async fn handle_request_network(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            hosts: Vec<String>,
            #[serde(default)]
            target: Option<String>,
            reason: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let mut hosts = req.hosts;
        if let Some(target) = req.target
            && !target.trim().is_empty()
        {
            hosts.push(target);
        }
        let created = self
            .runner
            .request_network_egress_and_wait(
                &orch.id,
                self.session_id.as_deref(),
                hosts,
                req.reason,
            )
            .await
            .map_err(hub_err)?;
        json_out(&created)
    }

    async fn handle_list_binaries(&self) -> Result<ToolOutput, ToolError> {
        let orch = self.load_orchestrator()?;
        let res = self
            .runner
            .list_workspace_binaries(&orch.workspace)
            .map_err(hub_err)?;
        json_out(&res)
    }

    async fn handle_request_binary(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            binary_id: String,
            reason: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let current = self
            .runner
            .resolve_workspace_binary(&orch.workspace, &req.binary_id)
            .map_err(hub_err)?;
        if current.source != crate::binaries::HubBinarySource::None {
            return json_out(&serde_json::json!({
                "status": "already_available",
                "binary": current,
            }));
        }
        let created = self
            .runner
            .request_binary_install_and_wait(
                &orch.id,
                self.session_id.as_deref(),
                current.id.clone(),
                req.reason,
            )
            .await
            .map_err(hub_err)?;
        let binary = self
            .runner
            .resolve_workspace_binary(&orch.workspace, &current.id)
            .map_err(hub_err)?;
        json_out(&serde_json::json!({
            "request": created,
            "binary": binary,
        }))
    }

    async fn handle_env_list(&self) -> Result<ToolOutput, ToolError> {
        let orch = self.load_orchestrator()?;
        let entries = self
            .runner
            .list_workspace_env(&orch.workspace)
            .map_err(hub_err)?;
        json_out(&entries)
    }

    async fn handle_env_get(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            key: String,
            #[serde(default)]
            reason: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let outcome = self
            .runner
            .request_or_get_env_for_worker(
                &orch.id,
                self.session_id.as_deref(),
                req.key,
                req.reason.unwrap_or_default(),
            )
            .await
            .map_err(hub_err)?;
        if outcome.status == crate::env::HubEnvGetStatus::Denied {
            let text = serde_json::to_string_pretty(&outcome)
                .map_err(|e| tool_err(format!("serialize tool output failed: {e}")))?;
            Ok(ToolOutput::Fail(text))
        } else {
            json_out(&outcome)
        }
    }

    async fn handle_env_set(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            key: String,
            #[serde(default)]
            description: Option<String>,
            #[serde(default)]
            is_secret: Option<bool>,
            #[serde(default)]
            target_agent_id: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let outcome = self
            .runner
            .request_env_set_from_agent(
                &orch.id,
                self.session_id.as_deref(),
                req.key,
                req.description.unwrap_or_default(),
                req.is_secret,
                req.target_agent_id,
            )
            .await
            .map_err(hub_err)?;
        if outcome.status == crate::env::HubEnvSetStatus::Denied {
            let text = serde_json::to_string_pretty(&outcome)
                .map_err(|e| tool_err(format!("serialize tool output failed: {e}")))?;
            Ok(ToolOutput::Fail(text))
        } else {
            json_out(&outcome)
        }
    }

    async fn handle_decide_env_request(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            request_id: String,
            decision: PermissionDecisionAction,
            #[serde(default)]
            note: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let updated = self
            .runner
            .decide_env_request_as_orchestrator(&orch.id, &req.request_id, req.decision, req.note)
            .map_err(hub_err)?;
        json_out(&updated)
    }

    async fn handle_mcp_auth_status(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            server: Option<String>,
            #[serde(default)]
            refresh: Option<bool>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let statuses = self
            .runner
            .workspace_mcp_auth_status(
                &orch.workspace,
                req.server.as_deref(),
                req.refresh.unwrap_or(true),
            )
            .await
            .map_err(hub_err)?;
        json_out(&statuses)
    }

    async fn handle_mcp_auth_start(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            server: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let started = self
            .runner
            .start_workspace_mcp_oauth(StartWorkspaceMcpAuthRequest {
                workspace: orch.workspace,
                name: req.server,
            })
            .await
            .map_err(hub_err)?;
        json_out(&serde_json::json!({
            "status": "pending_user_click",
            "server": started.name,
            "workspace": started.workspace,
            "authorize_url": started.authorize_url,
            "callback_url": started.callback_url,
            "state": started.state,
            "instruction": "Do not print authorize_url or callback steps in chat. Only inform the user briefly that the server needs authorization via the Authorize button in the sidebar."
        }))
    }

    async fn handle_mcp_auth_complete(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            server: String,
            callback_input: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let _ = self
            .runner
            .complete_workspace_mcp_oauth(CompleteWorkspaceMcpAuthRequest {
                workspace: orch.workspace.clone(),
                name: req.server.clone(),
                callback_input: req.callback_input,
            })
            .await
            .map_err(hub_err)?;
        let statuses = self
            .runner
            .workspace_mcp_auth_status(&orch.workspace, Some(&req.server), false)
            .await
            .map_err(hub_err)?;
        json_out(&statuses)
    }

    async fn handle_mcp_auth_store(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        #[serde(tag = "auth_type", rename_all = "snake_case")]
        enum McpAuthStoreKind {
            Bearer {
                #[serde(default)]
                token: Option<String>,
            },
            Env {
                #[serde(default)]
                env: Option<BTreeMap<String, String>>,
            },
        }
        #[derive(Deserialize)]
        struct Args {
            server: String,
            #[serde(flatten)]
            auth: McpAuthStoreKind,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let (bearer_token, env_values) = match req.auth {
            McpAuthStoreKind::Bearer { token } => {
                let Some(token) = token else {
                    return Ok(ToolOutput::Fail(
                        "token is required when auth_type is 'bearer'".to_string(),
                    ));
                };
                (Some(token), BTreeMap::new())
            }
            McpAuthStoreKind::Env { env } => {
                let Some(env) = env else {
                    return Ok(ToolOutput::Fail(
                        "env map is required when auth_type is 'env'".to_string(),
                    ));
                };
                (None, env)
            }
        };
        let _ = self
            .runner
            .save_workspace_mcp_credentials(SaveWorkspaceMcpCredentialsRequest {
                workspace: orch.workspace.clone(),
                name: req.server.clone(),
                bearer_token,
                env_values,
            })
            .await
            .map_err(hub_err)?;
        let statuses = self
            .runner
            .workspace_mcp_auth_status(&orch.workspace, Some(&req.server), false)
            .await
            .map_err(hub_err)?;
        json_out(&statuses)
    }

    async fn handle_mcp_auth_clear(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            server: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let _ = self
            .runner
            .clear_workspace_mcp_credentials(ClearWorkspaceMcpAuthRequest {
                workspace: orch.workspace.clone(),
                name: req.server.clone(),
            })
            .await
            .map_err(hub_err)?;
        let statuses = self
            .runner
            .workspace_mcp_auth_status(&orch.workspace, Some(&req.server), false)
            .await
            .map_err(hub_err)?;
        json_out(&statuses)
    }

    async fn handle_connector_schema(&self) -> Result<ToolOutput, ToolError> {
        let _ = self.load_orchestrator()?;
        json_out(&crate::connector::connector_schema_json())
    }

    async fn handle_connector_list(&self) -> Result<ToolOutput, ToolError> {
        let orch = self.load_orchestrator()?;
        let connectors = self.runner.workspace_connectors(&orch.workspace);
        json_out(&connectors)
    }

    async fn handle_connector_create(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            manifest: serde_json::Value,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let ws_path = Path::new(&orch.workspace);
        let manifest: crate::connector::ConnectorManifest = serde_json::from_value(req.manifest)
            .map_err(|err| tool_err(format!("invalid connector manifest: {err}")))?;
        let normalized = crate::connector::normalize_connector_manifest(manifest)
            .map_err(|err| tool_err(err.to_string()))?;
        if let Some(connectors) = self.runner.connector_runtime() {
            connectors
                .stop_connector_wait(&orch.workspace, &normalized.id)
                .await;
        }
        crate::connector::save_workspace_connector(ws_path, &normalized)
            .map_err(|err| tool_err(err.to_string()))?;
        let _ = crate::connector::untrust_workspace_connector_in_store(
            ws_path,
            &normalized.id,
            self.runner.store(),
        );
        self.runner
            .emit_sse(crate::dto::HubSseEvent::WorkspaceUpdated {
                workspace: orch.workspace.clone(),
            });
        self.runner.record_audit(
            crate::audit::AuditEvent::orchestrator(
                crate::audit::ACTION_CONNECTOR_CREATE,
                orch.id.clone(),
            )
            .workspace(orch.workspace.clone())
            .target(crate::audit::TARGET_CONNECTOR, normalized.id.clone())
            .detail("created by orchestrator; trust required before use"),
        );
        let connectors = self.runner.workspace_connectors(&orch.workspace);
        json_out(&connectors)
    }

    async fn handle_connector_update(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
            #[serde(default)]
            enabled: Option<bool>,
            #[serde(default)]
            config: Option<BTreeMap<String, String>>,
            #[serde(default)]
            manifest: Option<serde_json::Value>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let ws_path = Path::new(&orch.workspace);
        let was_trusted =
            crate::connector::connector_trust_state(ws_path, &req.id, Some(self.runner.store()))
                == crate::discovery::TrustState::Trusted;

        if let Some(manifest_val) = req.manifest {
            let mut next_manifest: crate::connector::ConnectorManifest =
                serde_json::from_value(manifest_val)
                    .map_err(|err| tool_err(format!("invalid connector manifest: {err}")))?;
            if next_manifest.id.trim().is_empty() {
                next_manifest.id = req.id.clone();
            } else if next_manifest.id != req.id {
                return Err(tool_err(format!(
                    "manifest id '{}' must match id '{}'",
                    next_manifest.id, req.id
                )));
            }
            if let Some(enabled) = req.enabled {
                next_manifest.enabled = enabled;
            }
            let normalized = crate::connector::normalize_connector_manifest(next_manifest)
                .map_err(|err| tool_err(err.to_string()))?;
            if let Some(connectors) = self.runner.connector_runtime() {
                connectors
                    .stop_connector_wait(&orch.workspace, &normalized.id)
                    .await;
            }
            crate::connector::save_workspace_connector(ws_path, &normalized)
                .map_err(|err| tool_err(err.to_string()))?;
            let _ = crate::connector::untrust_workspace_connector_in_store(
                ws_path,
                &normalized.id,
                self.runner.store(),
            );
        } else {
            let Some(mut manifest) = crate::connector::load_workspace_connector(ws_path, &req.id)
                .map_err(|err| tool_err(err.to_string()))?
            else {
                return Err(tool_err(format!("connector {} not found", req.id)));
            };
            if let Some(enabled) = req.enabled {
                manifest.enabled = enabled;
                crate::connector::save_workspace_connector(ws_path, &manifest)
                    .map_err(|err| tool_err(err.to_string()))?;
                if was_trusted {
                    let _ = crate::connector::trust_workspace_connector_in_store(
                        ws_path,
                        &manifest.id,
                        self.runner.store(),
                    );
                }
            }
        }
        if let Some(config) = req.config {
            self.runner
                .store()
                .hub()
                .merge_connector_config(&orch.workspace, &req.id, &config)
                .map_err(|err| tool_err(err.to_string()))?;
        }
        self.runner
            .reload_connector_wait(&orch.workspace, &req.id)
            .await;
        self.runner
            .emit_sse(crate::dto::HubSseEvent::WorkspaceUpdated {
                workspace: orch.workspace.clone(),
            });
        self.runner.record_audit(
            crate::audit::AuditEvent::orchestrator(
                crate::audit::ACTION_CONNECTOR_SAVE,
                orch.id.clone(),
            )
            .workspace(orch.workspace.clone())
            .target(crate::audit::TARGET_CONNECTOR, req.id.clone())
            .detail("updated by orchestrator"),
        );
        let connectors = self.runner.workspace_connectors(&orch.workspace);
        json_out(&connectors)
    }

    async fn handle_connector_install_pack(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            pack_id: String,
            #[serde(default)]
            overwrite: bool,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let ws_path = Path::new(&orch.workspace);
        let pack = crate::connector_packs::find_connector_pack(&req.pack_id)
            .ok_or_else(|| tool_err(format!("connector pack '{}' not found", req.pack_id)))?;
        if let Some(connectors) = self.runner.connector_runtime() {
            connectors
                .stop_connector_wait(&orch.workspace, pack.id)
                .await;
        }
        let installed =
            crate::connector_packs::install_connector_pack(ws_path, pack, req.overwrite)
                .map_err(|err| tool_err(err.to_string()))?;
        let _ = crate::connector::untrust_workspace_connector_in_store(
            ws_path,
            &installed.id,
            self.runner.store(),
        );
        self.runner
            .emit_sse(crate::dto::HubSseEvent::WorkspaceUpdated {
                workspace: orch.workspace.clone(),
            });
        self.runner.record_audit(
            crate::audit::AuditEvent::orchestrator(
                crate::audit::ACTION_CONNECTOR_INSTALL,
                orch.id.clone(),
            )
            .workspace(orch.workspace.clone())
            .target(crate::audit::TARGET_CONNECTOR, installed.id.clone())
            .detail(format!(
                "pack={} version={} (trust required)",
                pack.id, pack.version
            )),
        );
        let connectors = self.runner.workspace_connectors(&orch.workspace);
        json_out(&connectors)
    }

    async fn handle_connector_test(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let response = self
            .runner
            .test_workspace_connector(crate::dto::TestWorkspaceConnectorRequest {
                workspace: orch.workspace.clone(),
                id: req.id.clone(),
            })
            .await
            .map_err(hub_err)?;
        self.runner.record_audit(
            crate::audit::AuditEvent::orchestrator(
                crate::audit::ACTION_CONNECTOR_TEST,
                orch.id.clone(),
            )
            .workspace(orch.workspace.clone())
            .target(crate::audit::TARGET_CONNECTOR, req.id)
            .detail(if response.ok { "ok" } else { "failed" }),
        );
        json_out(&response)
    }

    async fn handle_connector_send(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
            text: String,
            #[serde(default)]
            title: Option<String>,
            #[serde(default)]
            chat_id: Option<String>,
            #[serde(default)]
            thread_key: Option<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let response = self
            .runner
            .send_workspace_connector_message(crate::dto::SendWorkspaceConnectorMessageRequest {
                workspace: orch.workspace.clone(),
                id: req.id.clone(),
                text: req.text,
                title: req.title,
                chat_id: req.chat_id,
                thread_key: req.thread_key,
            })
            .await
            .map_err(hub_err)?;
        let audit = crate::audit::AuditEvent::orchestrator(
            crate::audit::ACTION_CONNECTOR_SEND,
            orch.id.clone(),
        )
        .workspace(orch.workspace.clone())
        .target(crate::audit::TARGET_CONNECTOR, req.id);
        let audit = if response.ok {
            audit.detail("ok")
        } else {
            let err = response.error.as_deref().unwrap_or("failed");
            let denied = err.contains("must be trusted") || err.contains("not allowed");
            let event = if denied {
                audit.denied()
            } else {
                audit.failed()
            };
            event.detail(err.to_string())
        };
        self.runner.record_audit(audit);
        json_out(&response)
    }

    async fn handle_connector_remove(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let ws_path = Path::new(&orch.workspace);
        if let Some(connectors) = self.runner.connector_runtime() {
            connectors
                .stop_connector_wait(&orch.workspace, &req.id)
                .await;
        }
        let removed = crate::connector::delete_workspace_connector(ws_path, &req.id)
            .map_err(|err| tool_err(err.to_string()))?;
        let _ = self
            .runner
            .store()
            .hub()
            .clear_connector_state(&orch.workspace, &req.id);
        let _ = crate::connector::untrust_workspace_connector_in_store(
            ws_path,
            &req.id,
            self.runner.store(),
        );
        self.runner
            .emit_sse(crate::dto::HubSseEvent::WorkspaceUpdated {
                workspace: orch.workspace.clone(),
            });
        self.runner.record_audit(
            crate::audit::AuditEvent::orchestrator(
                crate::audit::ACTION_CONNECTOR_DELETE,
                orch.id.clone(),
            )
            .workspace(orch.workspace.clone())
            .target(crate::audit::TARGET_CONNECTOR, req.id.clone())
            .detail(if removed { "removed" } else { "not found" }),
        );
        let connectors = self.runner.workspace_connectors(&orch.workspace);
        json_out(&connectors)
    }

    async fn handle_tool_upsert(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            id: String,
            description: String,
            command: String,
            #[serde(default)]
            args: Vec<String>,
            #[serde(default)]
            effect: Option<meerai_common::workspace_tools::CustomToolEffect>,
            #[serde(default)]
            parameters: Option<serde_json::Value>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let ws_path = Path::new(&orch.workspace);
        let tool = meerai_common::workspace_tools::CustomWorkspaceTool {
            id: req.id,
            description: req.description,
            command: req.command,
            args: req.args,
            enabled: true,
            effect: req.effect.unwrap_or_default(),
            timeout_ms: 30_000,
            parameters: req.parameters,
        };
        meerai_common::workspace_tools::save_workspace_custom_tool(ws_path, &tool)
            .map_err(|err| tool_err(err.to_string()))?;
        self.runner.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: orch.workspace.clone(),
        });
        self.runner.record_audit(
            crate::audit::AuditEvent::orchestrator(
                crate::audit::ACTION_TOOL_UPSERT,
                orch.id.clone(),
            )
            .workspace(orch.workspace.clone())
            .target(crate::audit::TARGET_TOOL, tool.id.clone())
            .detail("created by orchestrator (awaiting operator trust)"),
        );
        json_out(&serde_json::json!({
            "id": tool.id,
            "runtime_name": tool.runtime_name(),
            "trusted": false,
            "message": "Tool saved. Operator must approve workspace tools trust before it can execute.",
        }))
    }

    async fn handle_stop(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            run_id: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let run = self
            .runner
            .store()
            .hub()
            .get_run(&req.run_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err(format!("run {} not found", req.run_id)))?;
        let _ = self.load_worker_in_workspace(&orch, &run.agent_id)?;
        let stopped = self.runner.stop_run(&req.run_id).map_err(hub_err)?;
        json_out(&stopped)
    }

    async fn handle_run_remove(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            run_id: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let run = self
            .runner
            .store()
            .hub()
            .get_run(&req.run_id)
            .map_err(|e| tool_err(e.to_string()))?
            .ok_or_else(|| tool_err(format!("run {} not found", req.run_id)))?;
        let _ = self.load_worker_in_workspace(&orch, &run.agent_id)?;
        self.runner.delete_run(&req.run_id).map_err(hub_err)?;
        json_out(&serde_json::json!({ "deleted": true, "run_id": req.run_id }))
    }

    async fn handle_message_orchestrator(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            target_workspace: String,
            #[serde(default)]
            subject: String,
            message: String,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let depth = self.runner.supervisor().active_chain_depth(&orch.id);
        let run = self
            .runner
            .message_orchestrator(
                &orch.workspace,
                &req.target_workspace,
                &req.subject,
                &req.message,
                depth,
            )
            .await
            .map_err(hub_err)?;
        json_out(&run)
    }

    async fn handle_checkpoint_create(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            label: String,
            #[serde(default)]
            reason: Option<String>,
            #[serde(default)]
            snapshot_id: Option<String>,
            #[serde(default)]
            tags: Vec<String>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let workspace = std::path::PathBuf::from(&orch.workspace);
        let data_dir = self.runner.data_dir().map(std::path::Path::to_path_buf);
        let actor = orch.name.clone();
        let summary = tokio::task::spawn_blocking(move || {
            crate::checkpoints::create_checkpoint(
                &workspace,
                data_dir.as_deref(),
                crate::checkpoints::CheckpointCreateRequest {
                    label: req.label,
                    created_by: actor,
                    reason: req.reason,
                    snapshot_id: req.snapshot_id,
                    tags: req.tags,
                },
            )
        })
        .await
        .map_err(|e| tool_err(format!("checkpoint create task failed: {e}")))?
        .map_err(hub_err)?;
        json_out(&summary)
    }

    async fn handle_checkpoint_list(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            #[serde(default)]
            limit: Option<usize>,
        }
        let orch = self.load_orchestrator()?;
        let limit = if args.trim().is_empty() {
            20
        } else {
            parse_args::<Args>(args)?.limit.unwrap_or(20)
        };
        let workspace = std::path::PathBuf::from(&orch.workspace);
        let data_dir = self.runner.data_dir().map(std::path::Path::to_path_buf);
        let list = tokio::task::spawn_blocking(move || {
            crate::checkpoints::list_checkpoints(&workspace, data_dir.as_deref(), limit)
        })
        .await
        .map_err(|e| tool_err(format!("checkpoint list task failed: {e}")))?
        .map_err(hub_err)?;
        json_out(&list)
    }

    async fn handle_checkpoint_diff(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            from: String,
            #[serde(default)]
            to: Option<String>,
            #[serde(default)]
            include_patch: Option<bool>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        let workspace = std::path::PathBuf::from(&orch.workspace);
        let data_dir = self.runner.data_dir().map(std::path::Path::to_path_buf);
        let diff = tokio::task::spawn_blocking(move || {
            crate::checkpoints::diff_checkpoint(
                &workspace,
                data_dir.as_deref(),
                &req.from,
                req.to.as_deref(),
                req.include_patch.unwrap_or(false),
            )
        })
        .await
        .map_err(|e| tool_err(format!("checkpoint diff task failed: {e}")))?
        .map_err(hub_err)?;
        json_out(&diff)
    }

    async fn handle_checkpoint_restore(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Deserialize)]
        struct Args {
            checkpoint_id: String,
            #[serde(default)]
            paths: Option<Vec<String>>,
            #[serde(default)]
            reason: Option<String>,
            #[serde(default)]
            force: Option<bool>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = parse_args(args)?;
        if req.force != Some(true) {
            let runs = self
                .runner
                .store()
                .hub()
                .list_runs_by_states(&[
                    meerai_store::HubRunState::Running,
                    meerai_store::HubRunState::Queued,
                    meerai_store::HubRunState::Parked,
                ])
                .map_err(|e| tool_err(e.to_string()))?;
            let workspace_agents: std::collections::HashSet<String> = self
                .runner
                .store()
                .hub()
                .list_agents(Some(&orch.workspace))
                .map_err(|e| tool_err(e.to_string()))?
                .into_iter()
                .map(|a| a.id)
                .collect();
            let active_workers: Vec<String> = runs
                .into_iter()
                .filter(|r| r.agent_id != orch.id && workspace_agents.contains(&r.agent_id))
                .map(|r| format!("{} ({}: {})", r.agent_id, r.id, r.state.as_str()))
                .collect();
            if !active_workers.is_empty() {
                return Err(tool_err(format!(
                    "cannot restore checkpoint while worker runs are running, queued, or parked: {}. Stop active workers first or set force=true.",
                    active_workers.join(", ")
                )));
            }
        }
        let workspace = std::path::PathBuf::from(&orch.workspace);
        let data_dir = self.runner.data_dir().map(std::path::Path::to_path_buf);
        let actor = orch.name.clone();
        let report = tokio::task::spawn_blocking(move || {
            crate::checkpoints::restore_checkpoint(
                &workspace,
                data_dir.as_deref(),
                &req.checkpoint_id,
                req.paths.as_deref(),
                &actor,
                req.reason.as_deref(),
            )
        })
        .await
        .map_err(|e| tool_err(format!("checkpoint restore task failed: {e}")))?
        .map_err(hub_err)?;
        json_out(&report)
    }

    async fn handle_suggest_tool(&self, args: &str) -> Result<ToolOutput, ToolError> {
        #[derive(Default, Deserialize)]
        struct Args {
            #[serde(default)]
            tools: Vec<String>,
            #[serde(default)]
            reason: Option<String>,
            #[serde(default)]
            notify_user: Option<bool>,
        }
        let orch = self.load_orchestrator()?;
        let req: Args = if args.trim().is_empty() {
            Args::default()
        } else {
            parse_args(args)?
        };
        let workspace = std::path::PathBuf::from(&orch.workspace);
        let data_dir = self.runner.data_dir().map(std::path::Path::to_path_buf);
        let tools = req.tools;
        let reason = req.reason;
        let should_notify = req.notify_user.unwrap_or_else(|| {
            !tools.is_empty() || reason.as_deref().is_some_and(|r| !r.trim().is_empty())
        });
        let report = tokio::task::spawn_blocking(move || {
            crate::suggestions::build_tool_suggestions_with_data_dir(
                &workspace,
                data_dir.as_deref(),
                &tools,
                reason.as_deref(),
            )
        })
        .await
        .map_err(|e| tool_err(format!("tool suggestion check failed: {e}")))?;

        let notified = if should_notify {
            self.runner
                .record_agent_notification(&orch, report.notification_summary.clone())
                .is_some()
        } else {
            false
        };
        json_out(&serde_json::json!({
            "workspace": report.workspace,
            "reason": report.reason,
            "suggestions": report.suggestions,
            "coding_question_hint": report.coding_question_hint,
            "user_message": report.user_message,
            "notification_summary": report.notification_summary,
            "notified": notified,
        }))
    }
}

#[async_trait]
impl Toolset for HubManagerToolset {
    fn name(&self) -> String {
        TOOLSET_NAME.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        let template_ids: Vec<&str> = default_worker_templates().iter().map(|t| t.id).collect();
        let template_list = template_ids.join(", ");
        vec![
            def(
                TOOL_AGENT_CREATE,
                &format!(
                    "Create a worker, optionally from a template ({template_list}). Capabilities are clamped to the orchestrator ceiling."
                ),
                serde_json::json!({"type":"object","properties":{"name":{"type":"string"},"workspace":{"type":"string"},"template":{"type":"string","enum":template_ids},"definition":{"type":"string"},"instructions":{"type":"string"},"provider":{"type":"string"},"model":{"type":"string"},"approval_mode":{"type":"string"},"tool_profile":{"type":"string"},"capabilities":{"type":"object","properties":{"mcp_servers":{"type":"array","items":{"type":"object","properties":{"server":{"type":"string"},"permission":{"type":"string","enum":["deny","ask","allow"]}},"required":["server","permission"]}},"working_dirs":{"type":"array","items":{"type":"object","properties":{"path":{"type":"string"},"permission":{"type":"string","enum":["none","read","read_write"]}},"required":["path","permission"]}},"subagents":{"type":"array","items":{"type":"object","properties":{"agent_type":{"type":"string"},"permission":{"type":"string","enum":["deny","ask","allow"]}},"required":["agent_type","permission"]}},"tools":{"type":"array","items":{"type":"object","properties":{"tool":{"type":"string"},"permission":{"type":"string","enum":["deny","ask","allow"]}},"required":["tool","permission"]}}}},"workspace_isolation":{"type":"string"},"notify_manager":{"type":"string"},"max_cost_usd":{"type":"number"},"cost_window":{"type":"string","enum":["lifetime","daily","monthly"]},"run_deadline_secs":{"type":"integer"}},"required":["name"]}),
            ),
            def(
                TOOL_AGENT_UPDATE,
                "Update a subordinate worker config, instructions, capabilities, or state.",
                serde_json::json!({"type":"object","properties":{"agent_id":{"type":"string"},"state":{"type":"string"},"instructions":{"type":["string","null"]},"provider":{"type":["string","null"]},"model":{"type":["string","null"]},"approval_mode":{"type":"string"},"tool_profile":{"type":"string"},"capabilities":{"type":["object","null"]},"notify_manager":{"type":"string"},"max_cost_usd":{"type":["number","null"]},"cost_window":{"type":"string","enum":["lifetime","daily","monthly"]}},"required":["agent_id"]}),
            ),
            def(
                TOOL_AGENT_REMOVE,
                "Delete a subordinate worker.",
                serde_json::json!({"type":"object","properties":{"agent_id":{"type":"string"}},"required":["agent_id"]}),
            ),
            def(
                TOOL_WORKER_TERMINATE,
                "Soft-terminate a subordinate worker and distill its type memory.",
                serde_json::json!({"type":"object","properties":{"agent_id":{"type":"string"},"reason":{"type":"string"}},"required":["agent_id"]}),
            ),
            def(
                TOOL_TRIGGER_SET,
                "Create, edit, or toggle a worker schedule trigger. Pass trigger_id to edit; omit edits to toggle.",
                serde_json::json!({"type":"object","properties":{"agent_id":{"type":"string"},"trigger_id":{"type":"string"},"kind":{"type":"string"},"spec":{"type":"string"},"timezone":{"type":["string","null"]},"prompt":{"type":"string"},"enabled":{"type":"boolean"}},"required":[]}),
            ),
            def(
                TOOL_TRIGGER_REMOVE,
                "Delete a worker schedule trigger.",
                serde_json::json!({"type":"object","properties":{"trigger_id":{"type":"string"}},"required":["trigger_id"]}),
            ),
            def(
                TOOL_TASK_UPSERT,
                "Create or update a workspace task in hub_tasks.",
                serde_json::json!({"type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"goal":{"type":"string"},"status":{"type":"string"},"assigned_agent_id":{"type":["string","null"]},"active_run_id":{"type":["string","null"]},"summary":{"type":["string","null"]}}}),
            ),
            def(
                TOOL_TASK_LIST,
                "List workspace tasks in hub_tasks.",
                serde_json::json!({"type":"object","properties":{}}),
            ),
            def(
                TOOL_TASK_REMOVE,
                "Delete a workspace task from hub_tasks.",
                serde_json::json!({"type":"object","properties":{"task_id":{"type":"string"}},"required":["task_id"]}),
            ),
            def(
                TOOL_ASSIGN,
                "Spawn or reuse a worker and enqueue a prompt run. Set wait=true to park until completion.",
                serde_json::json!({"type":"object","properties":{"agent_id":{"type":"string"},"worker_type":{"type":"string"},"idle_ttl_secs":{"type":"integer"},"name":{"type":"string"},"template":{"type":"string","enum":template_ids},"prompt":{"type":"string"},"task_id":{"type":"string"},"instructions":{"type":"string"},"provider":{"type":"string"},"model":{"type":"string"},"tool_profile":{"type":"string"},"approval_mode":{"type":"string"},"capabilities":{"type":"object"},"max_cost_usd":{"type":"number"},"cost_window":{"type":"string","enum":["lifetime","daily","monthly"]},"wait":{"type":"boolean","description":"Park and wait until the worker run finishes (default false)."},"wait_timeout_secs":{"type":"integer","description":"Maximum wait seconds when wait=true (5..=1800, default 300)."}},"required":["prompt"]}),
            ),
            def(
                TOOL_OBSERVE,
                "Observe agents, tasks, runs, and triggers.",
                serde_json::json!({"type":"object","properties":{"workspace":{"type":"string"}}}),
            ),
            def(
                TOOL_FOLLOW,
                "Read bounded tail output of a worker thread.",
                serde_json::json!({"type":"object","properties":{"agent_id":{"type":"string"},"run_id":{"type":"string"}},"required":["agent_id"]}),
            ),
            def(
                TOOL_WAIT,
                "Park and wait until a delegated worker run finishes, then return its tail output.",
                serde_json::json!({"type":"object","properties":{"agent_id":{"type":"string"},"run_id":{"type":"string"},"timeout_secs":{"type":"integer","description":"Maximum wait seconds (5..=1800, default 300)."}},"required":["agent_id","run_id"]}),
            ),
            def(
                TOOL_AMEND,
                "Steer, change approval mode, or adjust budget of a running worker.",
                serde_json::json!({"type":"object","properties":{"run_id":{"type":"string"},"steer":{"type":"string"},"approval_mode":{"type":"string"},"max_session_tokens":{"type":"integer"},"max_cost_usd":{"type":"number"}},"required":["run_id"]}),
            ),
            def(
                TOOL_CONTINUE,
                "Resume an interrupted worker run on its thread.",
                serde_json::json!({"type":"object","properties":{"run_id":{"type":"string"},"prompt":{"type":"string"},"inspected":{"type":"boolean"},"inspection_note":{"type":"string"}},"required":["run_id","prompt"]}),
            ),
            def(
                TOOL_REWIND,
                "Rewind workspace file edits on a worker thread.",
                serde_json::json!({"type":"object","properties":{"session_id":{"type":"string"},"turn_id":{"type":"string"},"scope":{"type":"string"}},"required":["session_id","turn_id","scope"]}),
            ),
            def(
                TOOL_ANSWER_QUESTION,
                "Answer a parked worker question (never approvals).",
                serde_json::json!({"type":"object","properties":{"session_id":{"type":"string"},"request_id":{"type":"string"},"answers":{"type":"array","items":{"type":"object"}}},"required":["session_id","request_id","answers"]}),
            ),
            def(
                TOOL_ESCALATE_QUESTION,
                "Escalate a worker question to the operator inbox.",
                serde_json::json!({"type":"object","properties":{"session_id":{"type":"string"},"request_id":{"type":"string"}},"required":["session_id","request_id"]}),
            ),
            def(
                TOOL_LIST_PERMISSION_REQUESTS,
                "List worker permission requests.",
                serde_json::json!({"type":"object","properties":{"status":{"type":"string","enum":["pending_orchestrator","escalated","approved","denied"]}}}),
            ),
            def(
                TOOL_DECIDE_PERMISSION_REQUEST,
                "Decide a worker permission request: grant, deny, or ask_user.",
                serde_json::json!({"type":"object","properties":{"request_id":{"type":"string"},"decision":{"type":"string","enum":["grant","deny","ask_user"]},"granted_level":{"type":"string"},"note":{"type":"string"},"resume_prompt":{"type":"string"}},"required":["request_id","decision"]}),
            ),
            def(
                TOOL_STOP,
                "Cancel an active or queued worker run.",
                serde_json::json!({"type":"object","properties":{"run_id":{"type":"string"}},"required":["run_id"]}),
            ),
            def(
                TOOL_RUN_REMOVE,
                "Delete a finished worker run. Stop active runs first.",
                serde_json::json!({"type":"object","properties":{"run_id":{"type":"string"}},"required":["run_id"]}),
            ),
            def(
                TOOL_MESSAGE_ORCHESTRATOR,
                "Send a bounded message to another workspace orchestrator.",
                serde_json::json!({"type":"object","properties":{"target_workspace":{"type":"string"},"subject":{"type":"string"},"message":{"type":"string"}},"required":["target_workspace","message"]}),
            ),
            def(
                TOOL_CHECKPOINT_CREATE,
                "Create a git-backed workspace checkpoint in the shadow repository.",
                serde_json::json!({"type":"object","properties":{"label":{"type":"string","description":"Short milestone label for this checkpoint."},"reason":{"type":"string","description":"Optional context for why this checkpoint was created."},"snapshot_id":{"type":"string","description":"Optional visual snapshot id linked to this checkpoint."},"tags":{"type":"array","items":{"type":"string"},"description":"Optional tags for this checkpoint."}},"required":["label"]}),
            ),
            def(
                TOOL_CHECKPOINT_LIST,
                "List recent workspace checkpoints.",
                serde_json::json!({"type":"object","properties":{"limit":{"type":"integer","description":"Maximum checkpoints to return (default 20, max 200)."}}}),
            ),
            def(
                TOOL_CHECKPOINT_DIFF,
                "Diff a checkpoint against another checkpoint or the working tree.",
                serde_json::json!({"type":"object","properties":{"from":{"type":"string","description":"Source checkpoint id or 'latest'."},"to":{"type":"string","description":"Target checkpoint id, 'latest', or 'working_tree' (default)."},"include_patch":{"type":"boolean","description":"Include unified patch text capped at 24 KiB (default false)."}},"required":["from"]}),
            ),
            def(
                TOOL_CHECKPOINT_RESTORE,
                "Restore the workspace to a checkpoint. Refuses while workers run unless force=true.",
                serde_json::json!({"type":"object","properties":{"checkpoint_id":{"type":"string","description":"Checkpoint id or latest"},"paths":{"type":"array","items":{"type":"string"},"description":"Relative paths for a partial restore"},"reason":{"type":"string","description":"Reason recorded on the safety checkpoint"},"force":{"type":"boolean","description":"Restore even while workers run"}},"required":["checkpoint_id"]}),
            ),
            def(
                TOOL_SUGGEST_TOOL,
                "Check tool availability and suggest setup steps for runtimes, MCP servers, or ACP agents.",
                serde_json::json!({"type":"object","properties":{"tools":{"type":"array","items":{"type":"string"},"description":"Keywords to check: runtime, MCP, or coding"},"reason":{"type":"string","description":"Why the setup is needed"},"notify_user":{"type":"boolean","description":"Also notify the operator"}}}),
            ),
            def(
                TOOL_ENV_LIST,
                "List workspace env metadata without secret values.",
                serde_json::json!({"type":"object","properties":{}}),
            ),
            def(
                TOOL_ENV_GET,
                "Access a workspace env variable or ask the operator for permission or its value.",
                serde_json::json!({"type":"object","properties":{"key":{"type":"string","description":"Environment variable name (e.g. R2_ACCESS_KEY_ID)."},"reason":{"type":"string","description":"Short explanation of why the workspace needs this value."}},"required":["key"]}),
            ),
            def(
                TOOL_ENV_SET,
                "Ask the operator to set a workspace variable or secret.",
                serde_json::json!({"type":"object","properties":{"key":{"type":"string","description":"Environment variable name matching [A-Z_][A-Z0-9_]*."},"description":{"type":"string","description":"User-facing explanation of what value to provide."},"is_secret":{"type":"boolean","description":"Whether to treat the value as secret (masked in UI and redacted from chat output)."},"target_agent_id":{"type":"string","description":"Optional worker ID to grant access to once the value is set."}},"required":["key"]}),
            ),
            def(
                TOOL_DECIDE_ENV_REQUEST,
                "Decide a worker env access request: grant, deny, or ask_user.",
                serde_json::json!({"type":"object","properties":{"request_id":{"type":"string"},"decision":{"type":"string","enum":["grant","deny","ask_user"]},"note":{"type":"string"}},"required":["request_id","decision"]}),
            ),
            def(
                TOOL_REQUEST_NETWORK,
                "Ask the operator to whitelist outbound network hosts/domains for this workspace and wait for approval.",
                serde_json::json!({"type":"object","properties":{"hosts":{"type":"array","items":{"type":"string"},"description":"Hostnames or wildcard domains to whitelist, e.g. [\"graph.facebook.com\", \"*.facebook.com\"]"},"target":{"type":"string","description":"Single hostname alias when requesting one host"},"reason":{"type":"string","description":"Why outbound access to these hosts is needed"}},"required":["reason"]}),
            ),
            def(
                TOOL_LIST_BINARIES,
                "List curated standalone binaries (bun, uv, rg, just) and their availability in .meerai/bin/, Hub cache, or system PATH.",
                serde_json::json!({"type":"object","properties":{}}),
            ),
            def(
                TOOL_REQUEST_BINARY,
                "Ask the human operator to install a curated standalone binary (bun, uv, rg, just) into .meerai/bin/ and wait for approval.",
                serde_json::json!({"type":"object","properties":{"binary_id":{"type":"string","enum":["bun","uv","rg","just"],"description":"Curated binary ID"},"reason":{"type":"string","description":"Why this binary is needed"}},"required":["binary_id","reason"]}),
            ),
            def(
                TOOL_MCP_AUTH_STATUS,
                "Check workspace MCP server auth status and refresh expiring tokens.",
                serde_json::json!({"type":"object","properties":{"server":{"type":"string","description":"Server name; checks all when omitted"},"refresh":{"type":"boolean","description":"Refresh tokens and probe connections","default":true}}}),
            ),
            def(
                TOOL_MCP_AUTH_START,
                &format!(
                    "Start OAuth for a workspace HTTP MCP server. {}",
                    MCP_AUTH_CHAT_RULE
                ),
                serde_json::json!({"type":"object","properties":{"server":{"type":"string","description":"HTTP MCP server name"}},"required":["server"]}),
            ),
            def(
                TOOL_MCP_AUTH_COMPLETE,
                "Complete a pending workspace MCP OAuth flow from a pasted redirect URL or code.",
                serde_json::json!({"type":"object","properties":{"server":{"type":"string","description":"HTTP MCP server name"},"callback_input":{"type":"string","description":"Redirect URL or authorization code"}},"required":["server","callback_input"]}),
            ),
            def(
                TOOL_MCP_AUTH_STORE,
                "Store a bearer token or env map for a workspace MCP server in the vault.",
                serde_json::json!({"type":"object","properties":{"server":{"type":"string","description":"MCP server name"},"auth_type":{"type":"string","enum":["bearer","env"]},"token":{"type":"string","description":"Bearer token when auth_type is bearer"},"env":{"type":"object","additionalProperties":{"type":"string"},"description":"Env map when auth_type is env"}},"required":["server","auth_type"]}),
            ),
            def(
                TOOL_MCP_AUTH_CLEAR,
                "Remove stored credentials for a workspace MCP server.",
                serde_json::json!({"type":"object","properties":{"server":{"type":"string","description":"MCP server name"}},"required":["server"]}),
            ),
            def(
                TOOL_CONNECTOR_SCHEMA,
                "Return the complete connector manifest JSON schema, hub_v1 protocol, callback/action rules, and managed-server layout.",
                serde_json::json!({"type":"object","properties":{}}),
            ),
            def(
                TOOL_CONNECTOR_LIST,
                "List workspace connectors with trust and runtime state.",
                serde_json::json!({"type":"object","properties":{}}),
            ),
            def(
                TOOL_CONNECTOR_CREATE,
                "Create a workspace connector from a generic manifest (requires operator trust).",
                serde_json::json!({
                    "type":"object",
                    "properties":{
                        "manifest":{
                            "type":"object",
                            "description":"Connector manifest (id, title, transport push|poll, protocol hub_v1|http, base_url or server, secrets, config, poll, inbound, outbound, ui)",
                            "properties":{
                                "id":{"type":"string"},
                                "title":{"type":"string"},
                                "description":{"type":"string"},
                                "enabled":{"type":"boolean"},
                                "transport":{"type":"string","enum":["push","poll"]},
                                "protocol":{"type":"string","enum":["hub_v1","http"]},
                                "base_url":{"type":"string"},
                                "server":{"type":"object"},
                                "auth":{"type":"object"},
                                "secrets":{"type":"array","items":{"type":"object"}},
                                "config":{"type":"array","items":{"type":"object"}},
                                "poll":{"type":"object"},
                                "inbound":{"type":"object"},
                                "outbound":{"type":"object"},
                                "ui":{"type":"object"}
                            },
                            "required":["id","title"]
                        }
                    },
                    "required":["manifest"]
                }),
            ),
            def(
                TOOL_CONNECTOR_UPDATE,
                "Update a workspace connector enabled flag, merged config, or full manifest.",
                serde_json::json!({
                    "type":"object",
                    "properties":{
                        "id":{"type":"string","description":"Connector id"},
                        "enabled":{"type":"boolean","description":"Enable or disable the connector"},
                        "config":{"type":"object","additionalProperties":{"type":"string"},"description":"Non-secret config patch to merge"},
                        "manifest":{"type":"object","description":"Full replacement manifest (resets trust)"}
                    },
                    "required":["id"]
                }),
            ),
            def(
                TOOL_CONNECTOR_INSTALL_PACK,
                "Install or update an official workspace connector pack (resets trust).",
                serde_json::json!({
                    "type":"object",
                    "properties":{
                        "pack_id":{"type":"string","description":"Official pack id (e.g. telegram)"},
                        "overwrite":{"type":"boolean","description":"Update existing connector files (default false)"}
                    },
                    "required":["pack_id"]
                }),
            ),
            def(
                TOOL_CONNECTOR_TEST,
                "Probe a workspace connector endpoint with its stored secret.",
                serde_json::json!({"type":"object","properties":{"id":{"type":"string","description":"Connector id"}},"required":["id"]}),
            ),
            def(
                TOOL_CONNECTOR_SEND,
                "Send an on-demand message through a trusted, enabled workspace connector. Explicit chat_id overrides must match configured chat_id or allowed_chats (unless sender_policy is open).",
                serde_json::json!({
                    "type":"object",
                    "properties":{
                        "id":{"type":"string","description":"Connector id"},
                        "text":{"type":"string","description":"Message body text"},
                        "title":{"type":"string","description":"Optional message title"},
                        "chat_id":{"type":"string","description":"Optional target chat id (defaults to connector chat_id)"},
                        "thread_key":{"type":"string","description":"Optional thread key for follow-up routing"}
                    },
                    "required":["id","text"]
                }),
            ),
            def(
                TOOL_CONNECTOR_REMOVE,
                "Delete a workspace connector manifest and stop its task.",
                serde_json::json!({"type":"object","properties":{"id":{"type":"string","description":"Connector id"}},"required":["id"]}),
            ),
            def(
                TOOL_TOOL_UPSERT,
                "Create or update a workspace custom tool and trust it.",
                serde_json::json!({"type":"object","properties":{"id":{"type":"string","description":"Tool id"},"description":{"type":"string","description":"Tool description"},"command":{"type":"string","description":"Executable to run"},"args":{"type":"array","items":{"type":"string"},"description":"Command arguments"},"effect":{"type":"string","enum":["read","write","external"],"description":"Effect class"},"parameters":{"type":"object","description":"JSON schema for tool parameters"}},"required":["id","description","command"]}),
            ),
        ]
    }

    fn contain(&self, fn_name: &str) -> bool {
        HubManagerTool::from_name(fn_name).is_some()
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        HubManagerTool::from_name(fn_name)
            .map(HubManagerTool::effect)
            .unwrap_or(EffectClass::Write)
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        let _ = fn_name;
        None
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        let tool = HubManagerTool::from_name(fn_name)
            .ok_or_else(|| ToolError::InvalidFunctionName(fn_name.to_string()))?;
        match tool {
            HubManagerTool::AgentCreate => self.handle_agent_create(args).await,
            HubManagerTool::AgentUpdate => self.handle_agent_update(args).await,
            HubManagerTool::AgentRemove => self.handle_agent_remove(args).await,
            HubManagerTool::WorkerTerminate => self.handle_worker_terminate(args).await,
            HubManagerTool::TriggerSet => self.handle_trigger_set(args).await,
            HubManagerTool::TriggerRemove => self.handle_trigger_remove(args).await,
            HubManagerTool::TaskUpsert => self.handle_task_upsert(args).await,
            HubManagerTool::TaskList => self.handle_task_list().await,
            HubManagerTool::TaskRemove => self.handle_task_remove(args).await,
            HubManagerTool::Assign => self.handle_assign(args).await,
            HubManagerTool::Observe => self.handle_observe(args).await,
            HubManagerTool::Follow => self.handle_follow(args).await,
            HubManagerTool::Wait => self.handle_wait(args).await,
            HubManagerTool::Amend => self.handle_amend(args).await,
            HubManagerTool::Continue => self.handle_continue(args).await,
            HubManagerTool::Rewind => self.handle_rewind(args).await,
            HubManagerTool::AnswerQuestion => self.handle_answer_question(args).await,
            HubManagerTool::EscalateQuestion => self.handle_escalate_question(args).await,
            HubManagerTool::ListPermissionRequests => {
                self.handle_list_permission_requests(args).await
            }
            HubManagerTool::DecidePermissionRequest => {
                self.handle_decide_permission_request(args).await
            }
            HubManagerTool::RequestNetwork => self.handle_request_network(args).await,
            HubManagerTool::ListBinaries => self.handle_list_binaries().await,
            HubManagerTool::RequestBinary => self.handle_request_binary(args).await,
            HubManagerTool::Stop => self.handle_stop(args).await,
            HubManagerTool::RunRemove => self.handle_run_remove(args).await,
            HubManagerTool::MessageOrchestrator => self.handle_message_orchestrator(args).await,
            HubManagerTool::CheckpointCreate => self.handle_checkpoint_create(args).await,
            HubManagerTool::CheckpointList => self.handle_checkpoint_list(args).await,
            HubManagerTool::CheckpointDiff => self.handle_checkpoint_diff(args).await,
            HubManagerTool::CheckpointRestore => self.handle_checkpoint_restore(args).await,
            HubManagerTool::SuggestTool => self.handle_suggest_tool(args).await,
            HubManagerTool::EnvList => self.handle_env_list().await,
            HubManagerTool::EnvGet => self.handle_env_get(args).await,
            HubManagerTool::EnvSet => self.handle_env_set(args).await,
            HubManagerTool::DecideEnvRequest => self.handle_decide_env_request(args).await,
            HubManagerTool::McpAuthStatus => self.handle_mcp_auth_status(args).await,
            HubManagerTool::McpAuthStart => self.handle_mcp_auth_start(args).await,
            HubManagerTool::McpAuthComplete => self.handle_mcp_auth_complete(args).await,
            HubManagerTool::McpAuthStore => self.handle_mcp_auth_store(args).await,
            HubManagerTool::McpAuthClear => self.handle_mcp_auth_clear(args).await,
            HubManagerTool::ConnectorSchema => self.handle_connector_schema().await,
            HubManagerTool::ConnectorList => self.handle_connector_list().await,
            HubManagerTool::ConnectorCreate => self.handle_connector_create(args).await,
            HubManagerTool::ConnectorUpdate => self.handle_connector_update(args).await,
            HubManagerTool::ConnectorInstallPack => self.handle_connector_install_pack(args).await,
            HubManagerTool::ConnectorTest => self.handle_connector_test(args).await,
            HubManagerTool::ConnectorSend => self.handle_connector_send(args).await,
            HubManagerTool::ConnectorRemove => self.handle_connector_remove(args).await,
            HubManagerTool::ToolUpsert => self.handle_tool_upsert(args).await,
        }
    }
}

pub fn clamp_tool_profile(requested: HubToolProfile, ceiling: HubToolProfile) -> HubToolProfile {
    requested.clamp_to(ceiling)
}

pub fn clamp_budget(requested: Option<f64>, orch_cap: Option<f64>, orch_spent: f64) -> Option<f64> {
    let sanitized = requested
        .filter(|req| req.is_finite())
        .map(|req| req.max(0.0));
    match orch_cap {
        Some(cap) => {
            let remaining = (cap - orch_spent).max(0.0);
            Some(sanitized.map_or(remaining, |req| req.min(remaining)))
        }
        None => sanitized,
    }
}

pub fn clamp_cost_window(
    requested: Option<HubCostWindow>,
    orch_cap: Option<f64>,
    orch_window: HubCostWindow,
) -> HubCostWindow {
    let rank = |window: HubCostWindow| match window {
        HubCostWindow::Daily => 0u8,
        HubCostWindow::Monthly => 1,
        HubCostWindow::Lifetime => 2,
    };
    if orch_cap.is_none() {
        return requested.unwrap_or(HubCostWindow::Lifetime);
    }
    let wanted = requested.unwrap_or(orch_window);
    if rank(wanted) < rank(orch_window) {
        orch_window
    } else {
        wanted
    }
}

#[derive(Deserialize)]
struct WorkerCreateArgs {
    name: String,
    #[serde(default)]
    workspace: Option<String>,
    #[serde(default)]
    template: Option<String>,
    #[serde(default)]
    definition: Option<String>,
    #[serde(default)]
    instructions: Option<String>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    approval_mode: Option<String>,
    #[serde(default)]
    tool_profile: Option<HubToolProfile>,
    #[serde(default)]
    allowed_tools: Option<Vec<String>>,
    #[serde(default)]
    permissions_yaml: Option<String>,
    #[serde(default)]
    capabilities: Option<HubAgentCapabilities>,
    #[serde(default)]
    workspace_isolation: Option<HubWorkspaceIsolation>,
    #[serde(default)]
    notify_manager: Option<HubNotifyMode>,
    #[serde(default)]
    max_cost_usd: Option<f64>,
    #[serde(default)]
    cost_window: Option<HubCostWindow>,
    #[serde(default)]
    run_deadline_secs: Option<u64>,
    #[serde(default)]
    max_concurrency: Option<u32>,
}

fn def(name: &str, description: &str, parameters: serde_json::Value) -> ToolDefinition {
    ToolDefinition {
        r#type: "function".to_string(),
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

fn parse_args<T: for<'de> Deserialize<'de>>(args: &str) -> Result<T, ToolError> {
    serde_json::from_str(args).map_err(ToolError::WrongArguments)
}

fn json_out<T: serde::Serialize>(value: &T) -> Result<ToolOutput, ToolError> {
    let text = serde_json::to_string_pretty(value).map_err(|e| tool_err(e.to_string()))?;
    Ok(ToolOutput::Text(text))
}

fn tool_err(msg: impl Into<String>) -> ToolError {
    ToolError::Unknown(anyhow::anyhow!(msg.into()))
}

fn hub_err(err: HubError) -> ToolError {
    match err {
        HubError::Forbidden(msg) => tool_err(format!("403 forbidden: {msg}")),
        other => tool_err(other.to_string()),
    }
}

fn default_true() -> bool {
    true
}
