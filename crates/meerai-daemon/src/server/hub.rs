use meerai_agents::RewindScope;
use meerai_hub::{
    AmendRunRequest, AnswerQuestionRequest, CleanupWorkspaceRequest, ClearWorkspaceMcpAuthRequest,
    CompleteWorkspaceMcpAuthRequest, ConnectorActionRequest, ContinueRunRequest,
    CreateAgentRequest, CreateThreadRequest, CreateTriggerRequest, DecideApprovalRequest,
    DecideHubEnvRequest, DecidePermissionRequest, DeleteWorkspaceConnectorRequest,
    DeleteWorkspaceEnvRequest, DeleteWorkspaceLinkRequest, DeleteWorkspaceMcpRequest,
    DeleteWorkspaceSubagentRequest, DeleteWorkspaceToolRequest, EditQueuedRunRequest,
    ExportBlueprintOutcome, HubError, HubRunner, HubSseEvent, ImportBlueprintRequest,
    InstallWorkspaceConnectorPackRequest, PinHubMemoryRequest, ProvideHubEnvRequest,
    ReconnectWorkspaceMcpRequest, RegisterWorkspaceRequest, RunNowRequest, RunStartedResponse,
    SaveHubMemoryRequest, SaveWorkerTypePromptRequest, SaveWorkspaceConnectorRequest,
    SaveWorkspaceMcpCredentialsRequest, SetWorkspaceEnvRequest, SpawnWorkerTypeRequest,
    StartWorkspaceMcpAuthRequest, SubmitPromptRequest, TestWorkspaceConnectorRequest,
    ToggleTriggerRequest, ToggleWorkspaceMcpRequest, ToggleWorkspaceSubagentRequest,
    ToggleWorkspaceToolRequest, TrustWorkspaceConnectorRequest, TrustWorkspaceRequest,
    UpdateAgentRequest, UpdateTriggerRequest, UpdateWorkspaceBudgetRequest,
    UpdateWorkspaceDirsRequest, UpdateWorkspaceHoldRequest, UpdateWorkspaceModelsRequest,
    UpdateWorkspaceNetworkRequest, UpsertTaskRequest, UpsertWorkspaceMcpRequest,
    UpsertWorkspaceSubagentRequest, UpsertWorkspaceToolRequest, WEBHOOK_INGEST_PREFIX,
    WorkspaceLinkRequest,
};
use meerai_protocol::hub as proto;
use meerai_session::{ApprovalDecision, GrantScope, QuestionAnswer};
use meerai_store::{HubAgentRole, HubEnvRequestStatus, HubPermissionRequestStatus};
use tokio::sync::{broadcast, mpsc, watch};

use super::*;

pub const HUB_SESSION_HEADER: &str = "x-meerai-session-id";

pub(super) async fn handle_webhook_ingest(
    mount: &HubMount,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    let Some(trigger_id) = path
        .strip_prefix(WEBHOOK_INGEST_PREFIX)
        .filter(|id| !id.is_empty() && !id.contains('/'))
    else {
        return json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "unknown webhook endpoint",
        );
    };
    let trigger_id = trigger_id.to_string();

    let authorization = match extract_single_header(req.headers(), http::header::AUTHORIZATION) {
        Ok(val) => val,
        Err(()) => {
            return json_error(
                StatusCode::UNAUTHORIZED,
                ApiErrorCode::Unauthorized,
                "invalid authorization header",
            );
        }
    };
    let signature = match extract_signature_header(req.headers()) {
        Ok(val) => val,
        Err(()) => {
            return json_error(
                StatusCode::UNAUTHORIZED,
                ApiErrorCode::Unauthorized,
                "invalid webhook signature header",
            );
        }
    };

    let body = match read_json_body(req).await {
        Ok(bytes) => bytes,
        Err(msg) => return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, msg),
    };

    match mount
        .engine
        .ingest_webhook(
            &trigger_id,
            authorization.as_deref(),
            signature.as_deref(),
            &body,
        )
        .await
    {
        Ok(started) => json_response(StatusCode::ACCEPTED, &started),
        Err(err) => hub_err_response(err),
    }
}

pub(super) async fn handle_mcp_request(
    mount: &HubMount,
    req: Request<Incoming>,
) -> Response<RespBody> {
    let server = meerai_hub::mcp_server::McpServer::new(Arc::clone(mount.engine.runner()));
    if !server.enabled() {
        return json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "mcp endpoint is disabled; set mcp_server_enabled in the hub runtime config",
        );
    }
    if !accepts_json(req.headers()) {
        return json_error(
            StatusCode::NOT_ACCEPTABLE,
            ApiErrorCode::BadRequest,
            "Accept header must allow application/json",
        );
    }
    let mcp_headers = meerai_hub::mcp_server::McpHttpHeaders {
        protocol_version: header_string(req.headers(), "mcp-protocol-version"),
        method: header_string(req.headers(), "mcp-method"),
        name: header_string(req.headers(), "mcp-name"),
    };
    let body = match read_json_body(req).await {
        Ok(bytes) => bytes,
        Err(msg) => return json_error(StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest, msg),
    };
    match server.handle_http(&mcp_headers, &body).await {
        meerai_hub::mcp_server::McpHttpResponse::Accepted => Response::builder()
            .status(StatusCode::ACCEPTED)
            .body(Full::new(Bytes::new()).boxed())
            .unwrap_or_else(|_| internal_error("failed to build mcp response")),
        meerai_hub::mcp_server::McpHttpResponse::Json { status, body } => json_response(
            StatusCode::from_u16(status).unwrap_or(StatusCode::OK),
            &body,
        ),
    }
}

fn header_string(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn accepts_json(headers: &HeaderMap) -> bool {
    let mut values = headers.get_all(http::header::ACCEPT).iter().peekable();
    if values.peek().is_none() {
        return true;
    }
    for value in values {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        for item in raw.split(',') {
            let mut parts = item.split(';');
            let Some(range) = parts.next() else {
                continue;
            };
            let media = range.trim().to_ascii_lowercase();
            if !matches!(media.as_str(), "application/json" | "application/*" | "*/*") {
                continue;
            }
            let mut allowed = true;
            for param in parts {
                let Some((k, v)) = param.split_once('=') else {
                    continue;
                };
                if k.trim().eq_ignore_ascii_case("q") {
                    match v.trim().parse::<f64>() {
                        Ok(q) if q > 0.0 => {}
                        _ => allowed = false,
                    }
                }
            }
            if allowed {
                return true;
            }
        }
    }
    false
}

pub(super) async fn dispatch_hub_api(
    state: &Arc<AppState>,
    mount: &Arc<HubMount>,
    req: Request<Incoming>,
    method: &Method,
    path: &str,
) -> Response<RespBody> {
    let runner = mount.engine.runner();

    if let Some(resp) = check_worker_session_guard(&req, runner, method, path) {
        return resp;
    }

    match *method {
        Method::GET => dispatch_hub_get(state, mount, runner, &req, path).await,
        Method::POST => dispatch_hub_post(state, mount, runner, req, path).await,
        Method::PUT => dispatch_hub_put(mount, req, path).await,
        Method::DELETE => dispatch_hub_delete(mount, &req, path).await,
        _ => method_not_allowed(),
    }
}

async fn dispatch_hub_put(
    mount: &Arc<HubMount>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    match path {
        "/api/hub/defaults/model" => {
            providers::handle_set_default_model_with(&mount.opener, &mount.registry, req).await
        }
        _ => json_error(
            StatusCode::NOT_FOUND,
            ApiErrorCode::NotFound,
            "unknown hub endpoint",
        ),
    }
}

async fn dispatch_hub_get(
    state: &Arc<AppState>,
    mount: &Arc<HubMount>,
    runner: &Arc<HubRunner>,
    req: &Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    let params = parse_query_params(req.uri().query());

    match path {
        "/api/hub/health" => return hub_health_response(runner, &mount.registry),
        "/api/hub/status" => return hub_status_response(runner, &mount.registry),
        "/api/hub/events" => return handle_hub_events(state, mount),
        "/api/hub/git/defaults" => {
            let defaults = meerai_host::detect_default_git_author();
            return json_response(
                StatusCode::OK,
                &proto::HubGitDefaultsResponse {
                    user_name: defaults.name,
                    user_email: defaults.email,
                },
            );
        }
        "/api/hub/workspaces" => {
            return match runner.list_workspaces() {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/checkpoints" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            let limit = params
                .get("limit")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(50);
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.list_workspace_checkpoints(&ws_owned, limit)
            })
            .await
            {
                Ok(Ok(list)) => json_response(
                    StatusCode::OK,
                    &meerai_protocol::WorkspaceCheckpointsResponse {
                        checkpoints: list
                            .into_iter()
                            .map(checkpoints::map_checkpoint_summary)
                            .collect(),
                    },
                ),
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/checkpoints/diff" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            let Some(from_ref) = params
                .get("from")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'from'".to_string(),
                ));
            };
            let to_ref = params
                .get("to")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let include_patch =
                matches!(params.get("patch").map(String::as_str), Some("true" | "1"));
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            let from_owned = from_ref.to_string();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.diff_workspace_checkpoint(
                    &ws_owned,
                    &from_owned,
                    to_ref.as_deref(),
                    include_patch,
                )
            })
            .await
            {
                Ok(Ok(diff)) => {
                    json_response(StatusCode::OK, &checkpoints::map_checkpoint_diff(diff))
                }
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/worktrees" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.list_workspace_worktrees(&ws_owned)
            })
            .await
            {
                Ok(Ok(items)) => json_response(
                    StatusCode::OK,
                    &meerai_protocol::WorkspaceWorktreesResponse {
                        worktrees: items
                            .into_iter()
                            .map(
                                |(agent, status)| meerai_protocol::WorkspaceWorktreeItemDto {
                                    id: agent.id,
                                    label: agent.name,
                                    role: agent
                                        .worker_type
                                        .unwrap_or_else(|| agent.role.as_str().to_string()),
                                    path: status.path,
                                    exists: status.exists,
                                    dirty: status.dirty,
                                    changed_files: status.changed_files,
                                },
                            )
                            .collect(),
                    },
                ),
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/changes" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.list_workspace_git_changes(&ws_owned)
            })
            .await
            {
                Ok(Ok(report)) => json_response(
                    StatusCode::OK,
                    &meerai_protocol::WorkspaceGitChangesResponse {
                        workspace: report.workspace_root,
                        is_git_repo: report.is_git_repo,
                        entries: report
                            .entries
                            .into_iter()
                            .map(checkpoints::map_git_change_entry)
                            .collect(),
                    },
                ),
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/changes/diff" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            let rel_path = params.get("path").map(String::as_str).unwrap_or("");
            let status = params.get("status").map(String::as_str);
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            let path_owned = rel_path.to_string();
            let status_owned = status.map(str::to_string);
            return match tokio::task::spawn_blocking(move || {
                runner_clone.diff_workspace_git_file(
                    &ws_owned,
                    &path_owned,
                    status_owned.as_deref(),
                )
            })
            .await
            {
                Ok(Ok(view)) => {
                    json_response(StatusCode::OK, &checkpoints::map_git_file_diff(view))
                }
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/catalog" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            return match runner.workspace_catalog(ws).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/files" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            return handle_hub_workspace_files(runner, ws).await;
        }
        "/api/hub/workspaces/skills" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            return match runner.list_workspace_skills(ws) {
                Ok(skills) => json_response(
                    StatusCode::OK,
                    &meerai_hub::HubWorkspaceSkillsResponse { skills },
                ),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/env" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            return match runner.list_workspace_env(ws) {
                Ok(entries) => json_response(StatusCode::OK, &entries),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/binaries" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            return match runner.list_workspace_binaries(ws) {
                Ok(resp) => json_response(StatusCode::OK, &resp),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/memories" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            let query = params.get("query").map(String::as_str);
            let scope = params.get("scope").map(String::as_str);
            return match runner.list_workspace_memories_in_scope(ws, scope, query) {
                Ok(memories) => json_response(
                    StatusCode::OK,
                    &proto::HubMemoriesResponse {
                        memories: memories.into_iter().map(map_hub_memory).collect(),
                    },
                ),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/blueprint" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            return match runner.preview_workspace_blueprint(ws) {
                Ok(bp) => json_response(StatusCode::OK, &bp),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/worker-types" => {
            let Some(ws) = params
                .get("workspace")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required query parameter 'workspace'".to_string(),
                ));
            };
            return match runner.list_worker_types(ws) {
                Ok(worker_types) => json_response(
                    StatusCode::OK,
                    &serde_json::json!({ "worker_types": worker_types }),
                ),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/agents" => {
            let ws = params.get("workspace").map(String::as_str);
            let include_terminated = params
                .get("include_terminated")
                .is_some_and(|v| matches!(v.trim(), "true" | "1" | "yes"));
            let result = if include_terminated {
                runner.store().hub().list_agents_including_terminated(ws)
            } else {
                runner.store().hub().list_agents(ws)
            };
            return match result {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(HubError::Internal(err)),
            };
        }
        "/api/hub/runs" => {
            let query = match parse_run_query(&params) {
                Ok(query) => query,
                Err(err) => return hub_err_response(err),
            };
            let query = meerai_store::HubRunQuery {
                limit: query.limit.or(Some(200)),
                ..query
            };
            return match runner.search_runs(query) {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/runs/summary" => {
            let query = match parse_run_query(&params) {
                Ok(query) => query,
                Err(err) => return hub_err_response(err),
            };
            return match runner.summarize_runs(&query) {
                Ok(summary) => json_response(StatusCode::OK, &summary),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/audit" => {
            let query = match parse_audit_query(&params) {
                Ok(query) => query,
                Err(err) => return hub_err_response(err),
            };
            return match runner.list_audit(query) {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/tasks" => {
            if let Some(ws) = params.get("workspace") {
                return match runner.list_tasks(ws) {
                    Ok(list) => json_response(StatusCode::OK, &list),
                    Err(err) => hub_err_response(err),
                };
            }
            return match list_all_tasks(runner) {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/triggers" => {
            let ws = params.get("workspace").map(String::as_str);
            let agent = params.get("agent_id").map(String::as_str);
            return match runner.list_triggers(ws, agent) {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/inbox" => {
            let ws = params.get("workspace").map(String::as_str);
            return match runner.list_inbox(ws).await {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/permission-requests" => {
            let ws = params.get("workspace").map(String::as_str);
            let status = match params.get("status").map(String::as_str) {
                Some(raw) if !raw.trim().is_empty() => {
                    match HubPermissionRequestStatus::parse(raw.trim()) {
                        Ok(parsed) => Some(parsed),
                        Err(err) => return hub_err_response(HubError::BadRequest(err.to_string())),
                    }
                }
                _ => None,
            };
            return match runner.list_permission_requests(ws, status) {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/env-requests" => {
            let ws = params.get("workspace").map(String::as_str);
            let status = match params.get("status").map(String::as_str) {
                Some(raw) if !raw.trim().is_empty() => match HubEnvRequestStatus::parse(raw.trim())
                {
                    Ok(parsed) => Some(parsed),
                    Err(err) => return hub_err_response(HubError::BadRequest(err.to_string())),
                },
                _ => None,
            };
            return match runner.list_env_requests(ws, status) {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspace-links" => {
            return match runner.list_workspace_links() {
                Ok(list) => json_response(StatusCode::OK, &list),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/notifications" => {
            return json_response(StatusCode::OK, &runner.list_notifications());
        }
        "/api/hub/providers" => {
            return providers::handle_get_providers_with(&mount.opener).await;
        }
        "/api/hub/providers/llama-cpp/server" => {
            return providers::handle_get_llama_server_status_with(&mount.opener).await;
        }
        "/api/hub/providers/llama-cpp/config" => {
            return providers::handle_get_llama_server_config_with(&mount.opener).await;
        }
        "/api/hub/providers/llama-cpp/hf-download" | "/api/hub/hf/download" => {
            return providers::handle_get_hf_download_status_with(&mount.opener).await;
        }
        "/api/hub/hf/models" => {
            return providers::handle_get_hf_models_with(&mount.opener).await;
        }
        "/api/hub/worker-templates" => {
            return json_response(StatusCode::OK, &runner.worker_templates());
        }
        "/api/hub/activity" => {
            let ws = params.get("workspace").map(String::as_str);
            return match runner.list_activity(ws) {
                Ok(items) => json_response(StatusCode::OK, &items),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/fs/dirs" => {
            let requested = params.get("path").map(String::as_str);
            return match browse_directories(requested) {
                Ok(listing) => json_response(StatusCode::OK, &listing),
                Err(err) => hub_err_response(err),
            };
        }
        _ => {}
    }

    if let Some(agent_id) = extract_hub_segment(path, "/api/hub/agents/", "/worktree/diff") {
        let include_patch = matches!(params.get("patch").map(String::as_str), Some("true" | "1"));
        let runner_clone = Arc::clone(runner);
        let aid = agent_id.to_string();
        return match tokio::task::spawn_blocking(move || {
            runner_clone.diff_agent_worktree(&aid, include_patch)
        })
        .await
        {
            Ok(Ok(diff)) => json_response(StatusCode::OK, &checkpoints::map_worktree_diff(diff)),
            Ok(Err(err)) => hub_err_response(err),
            Err(err) => hub_err_response(HubError::Internal(err.into())),
        };
    }

    if let Some(agent_id) = extract_hub_segment(path, "/api/hub/agents/", "/threads") {
        return match runner.store().hub().list_agent_threads(agent_id) {
            Ok(threads) => json_response(
                StatusCode::OK,
                &meerai_hub::AgentThreadsResponse {
                    agent_id: agent_id.to_string(),
                    threads,
                },
            ),
            Err(err) => hub_err_response(HubError::Internal(err)),
        };
    }

    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/events") {
        let before = params.get("before").and_then(|v| v.parse::<usize>().ok());
        let limit = params.get("limit").and_then(|v| v.parse::<usize>().ok());
        return match runner.session_events(session_id, before, limit).await {
            Ok(resp) => {
                let mapped = proto::HubSessionEventsResponse {
                    session_id: resp.session_id,
                    live: resp.live,
                    status: mapper::map_status(resp.status),
                    provider: resp.provider,
                    model: resp.model,
                    approval_mode: resp.approval_mode,
                    effort: resp.effort,
                    temperature: resp.temperature,
                    entries: resp.entries.into_iter().map(mapper::map_entry).collect(),
                    streaming_text: resp.streaming_text,
                    streaming_reasoning: resp.streaming_reasoning,
                    total_entries: resp.total_entries,
                    has_more: resp.has_more,
                    next_before: resp.next_before,
                    active_tool: resp.active_tool,
                    loop_state: resp.loop_state.map(mapper::map_loop),
                    usage: mapper::map_usage(resp.usage),
                    metrics: mapper::map_metrics(resp.metrics),
                    context: resp.context.map(mapper::map_context_breakdown),
                };
                json_response(StatusCode::OK, &mapped)
            }
            Err(err) => hub_err_response(err),
        };
    }

    not_found()
}

async fn dispatch_hub_post(
    state: &Arc<AppState>,
    mount: &Arc<HubMount>,
    runner: &Arc<HubRunner>,
    req: Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    match path {
        "/api/hub/workspaces" => {
            let body: RegisterWorkspaceRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.register_workspace(body) {
                Ok(overview) => json_response(StatusCode::CREATED, &overview),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/remove" => {
            let body: meerai_protocol::hub::RemoveWorkspaceRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.remove_workspace(&body.workspace) {
                Ok(deleted) => {
                    json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
                }
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/create" => {
            let body: proto::CreateWorkspaceRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let mapped = meerai_hub::HubCreateWorkspaceRequest {
                name: body.name,
                path: body.path,
                provider: body.provider,
                model: body.model,
                dirs: body
                    .dirs
                    .into_iter()
                    .map(|dir| meerai_hub::HubWorkspaceDirDto {
                        path: dir.path,
                        permission: match dir.permission {
                            proto::HubDirPermissionDto::Read => {
                                meerai_hub::HubDirPermissionDto::Read
                            }
                            proto::HubDirPermissionDto::Edit => {
                                meerai_hub::HubDirPermissionDto::Edit
                            }
                        },
                    })
                    .collect(),
                orchestrator_instructions: body.orchestrator_instructions,
                git_user_name: body.git_user_name,
                git_user_email: body.git_user_email,
            };
            return match runner.create_workspace(mapped) {
                Ok(created) => json_response(StatusCode::CREATED, &created),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/start" => {
            let body: proto::WorkspaceLifecycleRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.start_workspace(&body.workspace) {
                Ok(ws) => json_response(StatusCode::OK, &ws),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/stop" => {
            let body: proto::WorkspaceLifecycleRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.stop_workspace(&body.workspace) {
                Ok(ws) => json_response(StatusCode::OK, &ws),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/reset" => {
            let body: proto::WorkspaceLifecycleRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.reset_workspace(&body.workspace) {
                Ok(resp) => json_response(StatusCode::OK, &resp),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/cleanup" => {
            let body: CleanupWorkspaceRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.cleanup_workspace(body).await {
                Ok(resp) => json_response(StatusCode::OK, &resp),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/memories" => {
            let body: SaveHubMemoryRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.save_workspace_memory(body) {
                Ok(memory) => json_response(StatusCode::OK, &map_hub_memory(memory)),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/memories/compact" => {
            let body: proto::CompactHubMemoriesRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return compact_hub_workspace_memories(mount, runner, body).await;
        }
        "/api/hub/workspaces/delete" => {
            let body: proto::WorkspaceLifecycleRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.delete_workspace(&body.workspace) {
                Ok(deleted) => {
                    json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
                }
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/instructions" => {
            let body: proto::GenerateInstructionsRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match generate_orchestrator_instructions(mount, body).await {
                Ok(instructions) => json_response(
                    StatusCode::OK,
                    &proto::GenerateInstructionsResponse { instructions },
                ),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/trust" => {
            let body: TrustWorkspaceRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let is_mcp = matches!(body.kind, meerai_hub::TrustTargetKind::Mcp);
            return match runner.trust_workspace(&body.workspace, body.kind) {
                Ok(overview) => {
                    if is_mcp {
                        mount
                            .opener
                            .invalidate_mcp(std::path::Path::new(&overview.workspace))
                            .await;
                    }
                    json_response(StatusCode::OK, &overview)
                }
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/untrust" => {
            let body: TrustWorkspaceRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let is_mcp = matches!(body.kind, meerai_hub::TrustTargetKind::Mcp);
            return match runner.untrust_workspace(&body.workspace, body.kind) {
                Ok(overview) => {
                    if is_mcp {
                        mount
                            .opener
                            .invalidate_mcp(std::path::Path::new(&overview.workspace))
                            .await;
                    }
                    json_response(StatusCode::OK, &overview)
                }
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/import-blueprint" => {
            let body: ImportBlueprintRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.import_blueprint(&body.workspace) {
                Ok(res) => json_response(StatusCode::OK, &res),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/blueprint/export" => {
            let body: proto::ExportBlueprintRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner
                .export_workspace_blueprint(&body.workspace, body.base_sha256.as_deref())
            {
                Ok(ExportBlueprintOutcome::Saved { sha256, yaml }) => json_response(
                    StatusCode::OK,
                    &proto::ExportBlueprintResponse { sha256, yaml },
                ),
                Ok(ExportBlueprintOutcome::Conflict {
                    existing_sha256,
                    yaml,
                }) => json_response(
                    StatusCode::CONFLICT,
                    &serde_json::json!({
                        "error": "blueprint changed concurrently",
                        "existing_sha256": existing_sha256,
                        "yaml": yaml,
                    }),
                ),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/changes/stage" => {
            let body: meerai_protocol::WorkspaceGitStageRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let Some(ws) = body.workspace.as_deref().filter(|s| !s.trim().is_empty()) else {
                return hub_err_response(HubError::BadRequest(
                    "missing required field 'workspace'".to_string(),
                ));
            };
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.stage_workspace_git_file(&ws_owned, &body.path, body.staged)
            })
            .await
            {
                Ok(Ok(())) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/changes/commit" => {
            let body: meerai_protocol::WorkspaceGitCommitRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let Some(ws) = body.workspace.as_deref().filter(|s| !s.trim().is_empty()) else {
                return hub_err_response(HubError::BadRequest(
                    "missing required field 'workspace'".to_string(),
                ));
            };
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            let message_owned = body.message;
            let paths_owned = body.paths;
            return match tokio::task::spawn_blocking(move || {
                runner_clone.commit_workspace_git_changes(
                    &ws_owned,
                    &message_owned,
                    paths_owned.as_deref(),
                )
            })
            .await
            {
                Ok(Ok(Some(report))) => json_response(
                    StatusCode::OK,
                    &meerai_protocol::WorkspaceGitCommitResponse {
                        committed: true,
                        commit_oid: Some(report.commit_oid),
                        short_oid: Some(report.short_oid),
                        files_committed: report.files_committed,
                        subject: Some(report.message),
                    },
                ),
                Ok(Ok(None)) => json_response(
                    StatusCode::OK,
                    &meerai_protocol::WorkspaceGitCommitResponse::default(),
                ),
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/instructions/propose" => {
            let body: meerai_protocol::WorkspaceDocProposalRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let Some(ws) = body.workspace.as_deref().filter(|s| !s.trim().is_empty()) else {
                return hub_err_response(HubError::BadRequest(
                    "missing required field 'workspace'".to_string(),
                ));
            };
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            let agent_owned = body.agent_id.clone();
            let prompt_owned = body.prompt.clone();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.propose_workspace_instructions_update(
                    &ws_owned,
                    agent_owned.as_deref(),
                    &prompt_owned,
                    None,
                )
            })
            .await
            {
                Ok(Ok(prop)) => json_response(StatusCode::OK, &checkpoints::map_doc_proposal(prop)),
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/instructions/apply" => {
            let body: meerai_protocol::ApplyWorkspaceDocRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let Some(ws) = body.workspace.as_deref().filter(|s| !s.trim().is_empty()) else {
                return hub_err_response(HubError::BadRequest(
                    "missing required field 'workspace'".to_string(),
                ));
            };
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.apply_workspace_instructions_update(
                    &ws_owned,
                    body.agent_id.as_deref(),
                    &body.content,
                    body.base_sha256.as_deref(),
                )
            })
            .await
            {
                Ok(Ok(report)) => json_response(
                    StatusCode::OK,
                    &meerai_protocol::ApplyWorkspaceDocResponse {
                        rel_path: report.rel_path,
                        content: report.content,
                        sha256: report.sha256,
                        checkpoint_id: report.checkpoint.map(|cp| cp.id),
                    },
                ),
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/mcp/upsert" => {
            let body: UpsertWorkspaceMcpRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.upsert_workspace_mcp(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/mcp/toggle" => {
            let body: ToggleWorkspaceMcpRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.toggle_workspace_mcp(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/mcp/delete" => {
            let body: DeleteWorkspaceMcpRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.delete_workspace_mcp(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/mcp/auth/start" => {
            let body: StartWorkspaceMcpAuthRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.start_workspace_mcp_oauth(body).await {
                Ok(res) => json_response(StatusCode::OK, &res),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/mcp/auth/complete" => {
            let body: CompleteWorkspaceMcpAuthRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.complete_workspace_mcp_oauth(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/mcp/auth/credentials" => {
            let body: SaveWorkspaceMcpCredentialsRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.save_workspace_mcp_credentials(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/mcp/auth/clear" => {
            let body: ClearWorkspaceMcpAuthRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.clear_workspace_mcp_credentials(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/mcp/reconnect" => {
            let body: ReconnectWorkspaceMcpRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.reconnect_workspace_mcp(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/subagents/upsert" => {
            let body: UpsertWorkspaceSubagentRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.upsert_workspace_subagent(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/subagents/toggle" => {
            let body: ToggleWorkspaceSubagentRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.toggle_workspace_subagent(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/subagents/delete" => {
            let body: DeleteWorkspaceSubagentRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.delete_workspace_subagent(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/tools/upsert" => {
            let body: UpsertWorkspaceToolRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.upsert_workspace_tool(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/tools/toggle" => {
            let body: ToggleWorkspaceToolRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.toggle_workspace_tool(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/env/set" => {
            let body: SetWorkspaceEnvRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.set_workspace_env(body) {
                Ok(entry) => json_response(StatusCode::OK, &entry),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/env/delete" => {
            let body: DeleteWorkspaceEnvRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.delete_workspace_env(body) {
                Ok(deleted) => {
                    json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
                }
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/tools/delete" => {
            let body: DeleteWorkspaceToolRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.delete_workspace_tool(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/dirs" => {
            let body: UpdateWorkspaceDirsRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.update_workspace_dirs(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/models" => {
            let body: UpdateWorkspaceModelsRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.update_workspace_models(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/budget" => {
            let body: UpdateWorkspaceBudgetRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.update_workspace_budget(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/network" => {
            let body: UpdateWorkspaceNetworkRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.update_workspace_network(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/binaries/install" => {
            let body: meerai_hub::HubWorkspaceBinaryRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner
                .install_workspace_binary(&body.workspace, &body.binary_id)
                .await
            {
                Ok(status) => json_response(StatusCode::OK, &status),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/binaries/remove" => {
            let body: meerai_hub::HubWorkspaceBinaryRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.remove_workspace_binary(&body.workspace, &body.binary_id) {
                Ok(status) => json_response(StatusCode::OK, &status),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/hold" => {
            let body: UpdateWorkspaceHoldRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.update_workspace_hold(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/auto-commit" => {
            let body: meerai_hub::UpdateWorkspaceAutoCommitRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.update_workspace_auto_commit(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/connectors/save" => {
            let body: SaveWorkspaceConnectorRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.save_workspace_connector(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/connectors/test" => {
            let body: TestWorkspaceConnectorRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.test_workspace_connector(body).await {
                Ok(res) => json_response(StatusCode::OK, &res),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/connectors/delete" => {
            let body: DeleteWorkspaceConnectorRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.delete_workspace_connector(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/connectors/trust" => {
            let body: TrustWorkspaceConnectorRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.trust_workspace_connector(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/connectors/action" => {
            let body: ConnectorActionRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.run_workspace_connector_action(body).await {
                Ok(res) => json_response(StatusCode::OK, &res),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/connectors/install-pack" => {
            let body: InstallWorkspaceConnectorPackRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.install_workspace_connector_pack(body).await {
                Ok(catalog) => json_response(StatusCode::OK, &catalog),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/agents" => {
            let body: CreateAgentRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.create_agent(body) {
                Ok(agent) => json_response(StatusCode::CREATED, &agent),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/tasks" => {
            let body: UpsertTaskRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.upsert_task(body) {
                Ok(task) => json_response(StatusCode::OK, &task),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/triggers" => {
            let body: CreateTriggerRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.create_trigger(body) {
                Ok(mut created) => {
                    if created.webhook_token.is_some() && created.webhook_url.is_none() {
                        created.webhook_url =
                            Some(format!("{WEBHOOK_INGEST_PREFIX}{}", created.trigger.id));
                    }
                    json_response(StatusCode::CREATED, &created)
                }
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspaces/checkpoints" => {
            let body: meerai_protocol::CreateWorkspaceCheckpointRequest =
                match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
            let Some(ws) = body
                .workspace
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required field 'workspace'".to_string(),
                ));
            };
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.create_workspace_checkpoint(
                    &ws_owned,
                    body.label,
                    body.reason,
                    body.snapshot_id,
                    body.tags,
                )
            })
            .await
            {
                Ok(Ok(cp)) => json_response(
                    StatusCode::CREATED,
                    &checkpoints::map_checkpoint_summary(cp),
                ),
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspaces/checkpoints/restore" => {
            let body: meerai_protocol::RestoreWorkspaceCheckpointRequest =
                match parse_json(req).await {
                    Ok(v) => v,
                    Err(resp) => return resp,
                };
            let Some(ws) = body
                .workspace
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return hub_err_response(HubError::BadRequest(
                    "missing required field 'workspace'".to_string(),
                ));
            };
            let runner_clone = Arc::clone(runner);
            let ws_owned = ws.to_string();
            return match tokio::task::spawn_blocking(move || {
                runner_clone.restore_workspace_checkpoint(
                    &ws_owned,
                    &body.checkpoint_id,
                    body.paths,
                    body.reason,
                    body.force,
                )
            })
            .await
            {
                Ok(Ok(report)) => {
                    json_response(StatusCode::OK, &checkpoints::map_checkpoint_restore(report))
                }
                Ok(Err(err)) => hub_err_response(err),
                Err(err) => hub_err_response(HubError::Internal(err.into())),
            };
        }
        "/api/hub/workspace-links" => {
            let body: WorkspaceLinkRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.set_workspace_link(body) {
                Ok(link) => json_response(StatusCode::OK, &link),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workspace-links/delete" => {
            let body: DeleteWorkspaceLinkRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.delete_workspace_link(body) {
                Ok(deleted) => {
                    json_response(StatusCode::OK, &serde_json::json!({ "deleted": deleted }))
                }
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/providers/custom" => {
            return providers::handle_save_custom_provider_with(
                &mount.opener,
                &mount.registry,
                req,
            )
            .await;
        }
        "/api/hub/providers/llama-cpp/config/model" => {
            return providers::handle_upsert_llama_server_model_with(
                &mount.opener,
                &mount.registry,
                req,
            )
            .await;
        }
        "/api/hub/providers/llama-cpp/config/model/remove" => {
            return providers::handle_remove_llama_server_model_with(
                &mount.opener,
                &mount.registry,
                req,
            )
            .await;
        }
        "/api/hub/providers/llama-cpp/config" => {
            return providers::handle_save_llama_server_config_with(
                &mount.opener,
                &mount.registry,
                req,
            )
            .await;
        }
        "/api/hub/providers/llama-cpp/server/start" => {
            super::drain_body(req.into_body()).await;
            return providers::handle_start_llama_server_with(&mount.opener, &mount.registry).await;
        }
        "/api/hub/providers/llama-cpp/server/stop" => {
            super::drain_body(req.into_body()).await;
            return providers::handle_stop_llama_server_with(&mount.opener, &mount.registry).await;
        }
        "/api/hub/providers/llama-cpp/cache" => {
            return providers::handle_set_llama_server_cache_dir_with(
                &mount.opener,
                &mount.registry,
                req,
            )
            .await;
        }
        "/api/hub/providers/llama-cpp/cache/clean" => {
            super::drain_body(req.into_body()).await;
            return providers::handle_clean_llama_server_cache_with(&mount.opener, &mount.registry)
                .await;
        }
        "/api/hub/providers/llama-cpp/hf-download" | "/api/hub/hf/download" => {
            return providers::handle_start_hf_download_with(&mount.opener, &mount.registry, req)
                .await;
        }
        "/api/hub/providers/llama-cpp/hf-download/cancel" | "/api/hub/hf/download/cancel" => {
            super::drain_body(req.into_body()).await;
            return providers::handle_cancel_hf_download_with(&mount.opener, &mount.registry).await;
        }
        "/api/hub/hf/config" => {
            return providers::handle_set_hf_download_dir_with(&mount.opener, &mount.registry, req)
                .await;
        }
        "/api/hub/hf/models/delete" => {
            return providers::handle_delete_hf_model_with(&mount.opener, &mount.registry, req)
                .await;
        }
        "/api/hub/providers/copy-from-agent" => {
            super::drain_body(req.into_body()).await;
            let entries = match state.opener.list_vault_provider_credentials().await {
                Ok(entries) => entries,
                Err(err) => return hub_err_response(HubError::Internal(err)),
            };
            return match mount.opener.import_provider_credentials(entries).await {
                Ok((copied, skipped)) => {
                    mount.registry.emit_providers_updated();
                    json_response(
                        StatusCode::OK,
                        &proto::CopyProvidersFromAgentResponse { copied, skipped },
                    )
                }
                Err(err) => hub_err_response(HubError::Internal(err)),
            };
        }
        "/api/hub/workspaces/orchestrator/ensure" => {
            let body: proto::WorkspaceLifecycleRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.ensure_workspace_orchestrator(&body.workspace) {
                Ok(agent) => json_response(StatusCode::OK, &agent),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/workers/spawn" => {
            let body: SpawnWorkerTypeRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.spawn_ephemeral_worker(
                &body.workspace,
                &body.worker_type,
                body.idle_ttl_secs,
                body.instructions_extra,
                body.provider,
                body.model,
                None,
                body.workspace_isolation,
            ) {
                Ok(agent) => json_response(StatusCode::CREATED, &agent),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/worker-types/prompt" => {
            let body: SaveWorkerTypePromptRequest = match parse_json(req).await {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            return match runner.save_worker_type_prompt(body) {
                Ok(worker_types) => json_response(
                    StatusCode::OK,
                    &serde_json::json!({ "worker_types": worker_types }),
                ),
                Err(err) => hub_err_response(err),
            };
        }
        "/api/hub/vault/reset" => {
            super::drain_body(req.into_body()).await;
            return providers::handle_reset_vault_with(&mount.opener, &mount.registry).await;
        }
        _ => {}
    }

    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/worktree/apply") {
        let body: meerai_protocol::ApplyWorktreeRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let runner_clone = Arc::clone(runner);
        let aid = id.to_string();
        return match tokio::task::spawn_blocking(move || {
            runner_clone.apply_agent_worktree(&aid, body.remove_after)
        })
        .await
        {
            Ok(Ok(report)) => {
                json_response(StatusCode::OK, &checkpoints::map_worktree_apply(report))
            }
            Ok(Err(err)) => hub_err_response(err),
            Err(err) => hub_err_response(HubError::Internal(err.into())),
        };
    }

    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/worktree/discard") {
        super::drain_body(req.into_body()).await;
        let runner_clone = Arc::clone(runner);
        let aid = id.to_string();
        return match tokio::task::spawn_blocking(move || runner_clone.discard_agent_worktree(&aid))
            .await
        {
            Ok(Ok(())) => json_response(StatusCode::OK, &serde_json::json!({ "ok": true })),
            Ok(Err(err)) => hub_err_response(err),
            Err(err) => hub_err_response(HubError::Internal(err.into())),
        };
    }

    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/threads") {
        let body: CreateThreadRequest = match parse_optional_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.create_thread(id, body.title.as_deref()).await {
            Ok(thread) => json_response(StatusCode::CREATED, &thread),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/update") {
        let body: UpdateAgentRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.update_agent(id, body) {
            Ok(agent) => json_response(StatusCode::OK, &agent),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/pause") {
        super::drain_body(req.into_body()).await;
        return match runner.set_agent_state(id, meerai_store::HubAgentState::Paused) {
            Ok(agent) => json_response(StatusCode::OK, &agent),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/resume") {
        super::drain_body(req.into_body()).await;
        return match runner.set_agent_state(id, meerai_store::HubAgentState::Active) {
            Ok(agent) => json_response(StatusCode::OK, &agent),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/terminate") {
        super::drain_body(req.into_body()).await;
        return match runner.terminate_worker(id, "operator_terminated").await {
            Ok(agent) => json_response(StatusCode::OK, &agent),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/delete") {
        super::drain_body(req.into_body()).await;
        return match runner.delete_agent(id).await {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(id) = extract_hub_segment(path, "/api/hub/agents/", "/run") {
        let body: RunNowRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let run_result = if body.new_thread {
            runner
                .run_new_thread_with_attachments(id, body.prompt, body.attachments)
                .await
        } else {
            runner
                .run_manual_with_attachments(id, body.prompt, body.attachments)
                .await
        };
        return match run_result {
            Ok(run) => {
                let session_id = run.session_id.clone();
                json_response(
                    StatusCode::ACCEPTED,
                    &RunStartedResponse { run, session_id },
                )
            }
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(run_id) = extract_hub_segment(path, "/api/hub/runs/", "/stop") {
        super::drain_body(req.into_body()).await;
        return match runner.stop_run(run_id) {
            Ok(run) => json_response(StatusCode::OK, &run),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(run_id) = extract_hub_segment(path, "/api/hub/runs/", "/dismiss") {
        super::drain_body(req.into_body()).await;
        return match runner.dismiss_run(run_id) {
            Ok(run) => json_response(StatusCode::OK, &run),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(run_id) = extract_hub_segment(path, "/api/hub/runs/", "/queued-prompt") {
        let body: EditQueuedRunRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.edit_queued_run(run_id, &body.prompt) {
            Ok(run) => json_response(StatusCode::OK, &run),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(run_id) = extract_hub_segment(path, "/api/hub/runs/", "/steer-queued") {
        super::drain_body(req.into_body()).await;
        return match runner.steer_queued_run(run_id) {
            Ok(run) => json_response(StatusCode::OK, &run),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(run_id) = extract_hub_segment(path, "/api/hub/runs/", "/amend") {
        let body: AmendRunRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.amend_run(run_id, body, None).await {
            Ok(run) => json_response(StatusCode::OK, &run),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(run_id) = extract_hub_segment(path, "/api/hub/runs/", "/continue") {
        let body: ContinueRunRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.continue_run(run_id, body).await {
            Ok(run) => {
                let session_id = run.session_id.clone();
                json_response(
                    StatusCode::ACCEPTED,
                    &RunStartedResponse { run, session_id },
                )
            }
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/prompt") {
        let body: SubmitPromptRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner
            .submit_session_prompt_with_attachments(
                session_id,
                body.prompt,
                body.display,
                body.attachments,
            )
            .await
        {
            Ok(run) => {
                let sid = run.session_id.clone();
                json_response(
                    StatusCode::ACCEPTED,
                    &RunStartedResponse {
                        run,
                        session_id: sid,
                    },
                )
            }
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/apply-skill") {
        let body: ApplyDefinitionRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner
            .apply_session_skill(session_id, body.name.trim())
            .await
        {
            Ok(skill) => json_response(
                StatusCode::OK,
                &serde_json::json!({ "ok": true, "skill": skill }),
            ),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/compact") {
        let body: proto::CompactSessionRequest = match parse_optional_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.compact_session(session_id, body.focus).await {
            Ok(()) => json_response(
                StatusCode::ACCEPTED,
                &serde_json::json!({ "accepted": true }),
            ),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(memory_id) = extract_hub_segment(path, "/api/hub/workspaces/memories/", "/pin") {
        let body: PinHubMemoryRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.set_workspace_memory_pinned_in_scope(
            &body.workspace,
            body.scope.as_deref(),
            memory_id,
            body.pinned,
        ) {
            Ok(memory) => json_response(StatusCode::OK, &map_hub_memory(memory)),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/summarize-delete") {
        let body: proto::SummarizeAndDeleteSessionRequest = match parse_optional_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return summarize_and_delete_hub_session(
            mount,
            runner,
            session_id,
            body.focus.as_deref(),
            body.scope.as_deref(),
        )
        .await;
    }
    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/rewind") {
        let body: proto::RewindSessionRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let scope = match body.scope {
            proto::HubRewindScope::Both => RewindScope::Both,
            proto::HubRewindScope::Code => RewindScope::Code,
            proto::HubRewindScope::Conversation => RewindScope::Conversation,
        };
        return match runner
            .rewind_session(session_id, &body.turn_id, scope)
            .await
        {
            Ok(prompt) => json_response(
                StatusCode::OK,
                &serde_json::json!({ "restored_prompt": prompt }),
            ),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/cancel") {
        super::drain_body(req.into_body()).await;
        return match runner.cancel_thread(session_id) {
            Ok(()) => json_response(
                StatusCode::ACCEPTED,
                &serde_json::json!({ "accepted": true }),
            ),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/model") {
        let body: proto::SetHubSessionModelRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner
            .set_session_model(
                session_id,
                &body.provider,
                &body.model,
                meerai_host::registry::ModelSampling {
                    effort: body.effort.map(effort_dto_to_level),
                    effort_levels: None,
                    temperature: body
                        .temperature
                        .map(meerai_common::settings::Temperature::new),
                },
            )
            .await
        {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "accepted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/sampling") {
        let body: SetSamplingRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner
            .set_session_sampling_with_clear(
                session_id,
                body.effort.map(mapper::unmap_effort),
                body.temperature
                    .filter(|value| value.is_finite())
                    .map(meerai_common::settings::Temperature::new),
                body.clear_temperature,
            )
            .await
        {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "accepted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "/mode") {
        let body: proto::SetHubSessionModeRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let mode = mapper::unmap_approval_mode(body.mode).label();
        return match runner.set_session_mode(session_id, mode).await {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "accepted": true })),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(trigger_id) = extract_hub_segment(path, "/api/hub/triggers/", "/toggle") {
        let body: ToggleTriggerRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.set_trigger_enabled(trigger_id, body.enabled) {
            Ok(trigger) => json_response(StatusCode::OK, &trigger),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(trigger_id) = extract_hub_segment(path, "/api/hub/triggers/", "/update") {
        let body: UpdateTriggerRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.update_trigger(trigger_id, body) {
            Ok(trigger) => json_response(StatusCode::OK, &trigger),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(trigger_id) = extract_hub_segment(path, "/api/hub/triggers/", "/delete") {
        super::drain_body(req.into_body()).await;
        return match runner.delete_trigger(trigger_id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(trigger_id) = extract_hub_segment(path, "/api/hub/triggers/", "/rotate-token") {
        super::drain_body(req.into_body()).await;
        return match runner.rotate_webhook_token(trigger_id) {
            Ok(mut res) => {
                res.webhook_url = format!("{WEBHOOK_INGEST_PREFIX}{trigger_id}");
                json_response(StatusCode::OK, &res)
            }
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(trigger_id) = extract_hub_segment(path, "/api/hub/triggers/", "/revoke-token") {
        super::drain_body(req.into_body()).await;
        return match runner.revoke_webhook_token(trigger_id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "revoked": true })),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some((session_id, request_id)) = extract_hub_inbox_action(path, "approvals") {
        let body: proto::DecideApprovalRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let decision = match body.decision {
            proto::HubApprovalDecision::Accept => ApprovalDecision::Accept,
            proto::HubApprovalDecision::AcceptForSession => ApprovalDecision::AcceptForSession,
            proto::HubApprovalDecision::Decline => ApprovalDecision::Decline,
            proto::HubApprovalDecision::DeclineWithReason { reason } => {
                ApprovalDecision::DeclineWithReason(reason)
            }
            proto::HubApprovalDecision::Cancel => ApprovalDecision::Cancel,
        };
        let scope = body.scope.map(|s| match s {
            proto::HubGrantScope::Turn => GrantScope::Turn,
            proto::HubGrantScope::Session => GrantScope::Session,
        });
        let converted = DecideApprovalRequest {
            decision,
            scope,
            rerun: body.rerun,
            prompt: body.prompt,
        };
        return match runner
            .decide_inbox_approval(session_id, request_id, converted)
            .await
        {
            Ok(res) => json_response(StatusCode::OK, &res),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some((session_id, request_id)) = extract_hub_inbox_action(path, "questions") {
        let body: proto::AnswerQuestionRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let answers = body.answers.map(|list| {
            list.into_iter()
                .map(|a| QuestionAnswer {
                    header: a.header,
                    selected: a.selected,
                })
                .collect()
        });
        let converted = AnswerQuestionRequest {
            answers,
            rerun: body.rerun,
            prompt: body.prompt,
        };
        return match runner
            .answer_inbox_question(session_id, request_id, converted)
            .await
        {
            Ok(res) => json_response(StatusCode::OK, &res),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(req_id) = extract_hub_segment(path, "/api/hub/permission-requests/", "/decide") {
        let body: DecidePermissionRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner
            .decide_permission_request_as_operator(req_id, body)
            .await
        {
            Ok(updated) => json_response(StatusCode::OK, &updated),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(req_id) = extract_hub_segment(path, "/api/hub/env-requests/", "/provide") {
        let body: ProvideHubEnvRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.provide_env_request(req_id, body) {
            Ok(updated) => json_response(StatusCode::OK, &updated),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(req_id) = extract_hub_segment(path, "/api/hub/env-requests/", "/decide") {
        let body: DecideHubEnvRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        return match runner.decide_env_request_as_operator(req_id, body) {
            Ok(updated) => json_response(StatusCode::OK, &updated),
            Err(err) => hub_err_response(err),
        };
    }

    if path == "/api/hub/notifications/clear" {
        let body: proto::ClearNotificationsRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let removed = runner.clear_notifications(body.workspace.as_deref(), body.only_acknowledged);
        return json_response(StatusCode::OK, &serde_json::json!({ "cleared": removed }));
    }

    if path == "/api/hub/notifications/ack-all" {
        let body: proto::AckAllNotificationsRequest = match parse_json(req).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let acked = runner.ack_all_notifications(body.workspace.as_deref());
        return json_response(
            StatusCode::OK,
            &serde_json::json!({ "acknowledged": acked }),
        );
    }

    if let Some(notif_id) = extract_hub_segment(path, "/api/hub/notifications/", "/ack") {
        super::drain_body(req.into_body()).await;
        return match runner.ack_notification(notif_id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "acknowledged": true })),
            Err(err) => hub_err_response(err),
        };
    }

    if let Some(pid) = extract_hub_provider_action(path, "api-key") {
        return providers::handle_set_api_key_with(&mount.opener, &mount.registry, pid, req).await;
    }
    if let Some(pid) = extract_hub_provider_action(path, "base-url") {
        return providers::handle_set_base_url_with(&mount.opener, &mount.registry, pid, req).await;
    }
    if let Some(pid) = extract_hub_provider_action(path, "context-window") {
        return providers::handle_set_model_context_window_with(
            &mount.opener,
            &mount.registry,
            pid,
            req,
        )
        .await;
    }
    if let Some(pid) = extract_hub_provider_action(path, "probe") {
        super::drain_body(req.into_body()).await;
        return providers::handle_probe_provider_models_with(&mount.opener, &mount.registry, pid)
            .await;
    }
    if let Some(pid) = extract_hub_provider_action(path, "chatgpt/start") {
        super::drain_body(req.into_body()).await;
        return providers::handle_chatgpt_start_with(state, &mount.opener, &mount.registry, pid)
            .await;
    }
    if let Some((pid, attempt)) = extract_hub_chatgpt_action(path, "paste") {
        return providers::handle_chatgpt_paste(state, pid, attempt, req).await;
    }
    if let Some((pid, attempt)) = extract_hub_chatgpt_action(path, "cancel") {
        super::drain_body(req.into_body()).await;
        return providers::handle_chatgpt_cancel(state, pid, attempt);
    }

    not_found()
}

async fn generate_orchestrator_instructions(
    mount: &Arc<HubMount>,
    body: proto::GenerateInstructionsRequest,
) -> Result<String, HubError> {
    let prompt = body.prompt.trim();
    if prompt.is_empty() {
        return Err(HubError::BadRequest("prompt must not be empty".to_string()));
    }
    let writer = &mount.instructions;
    writer
        .write_instructions(crate::server::hub_instructions::InstructionPrompt {
            prompt,
            provider: body.provider.as_deref(),
            model: body.model.as_deref(),
            workspace: body.workspace.as_deref(),
        })
        .await
        .map_err(|err| HubError::Internal(anyhow::anyhow!(err)))
}

async fn dispatch_hub_delete(
    mount: &Arc<HubMount>,
    req: &Request<Incoming>,
    path: &str,
) -> Response<RespBody> {
    let runner = mount.engine.runner();
    if let Some(memory_id) = extract_hub_segment(path, "/api/hub/workspaces/memories/", "") {
        let params = parse_query_params(req.uri().query());
        let Some(ws) = params
            .get("workspace")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        else {
            return hub_err_response(HubError::BadRequest(
                "missing required query parameter 'workspace'".to_string(),
            ));
        };
        let scope = params.get("scope").map(String::as_str);
        return match runner.delete_workspace_memory_in_scope(ws, scope, memory_id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(notif_id) = extract_hub_segment(path, "/api/hub/notifications/", "") {
        return match runner.dismiss_notification(notif_id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(session_id) = extract_hub_segment(path, "/api/hub/sessions/", "") {
        return match runner.delete_thread(session_id).await {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(run_id) = extract_hub_segment(path, "/api/hub/runs/", "") {
        return match runner.delete_run(run_id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(task_id) = extract_hub_segment(path, "/api/hub/tasks/", "") {
        return match runner.delete_task(task_id) {
            Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "deleted": true })),
            Err(err) => hub_err_response(err),
        };
    }
    if let Some(pid) = extract_hub_provider_action(path, "credential") {
        return providers::handle_remove_credential_with(&mount.opener, &mount.registry, pid).await;
    }
    if let Some(pid) = extract_hub_single_provider_id(path) {
        return providers::handle_delete_custom_provider_with(&mount.opener, &mount.registry, pid)
            .await;
    }
    not_found()
}

fn check_worker_session_guard(
    req: &Request<Incoming>,
    runner: &HubRunner,
    method: &Method,
    path: &str,
) -> Option<Response<RespBody>> {
    let is_restricted = if *method == Method::GET {
        path == "/api/hub/fs/dirs"
            || path == "/api/hub/workspaces/files"
            || path.starts_with("/api/hub/providers/llama-cpp/")
            || path.starts_with("/api/hub/hf/")
    } else if *method == Method::POST || *method == Method::DELETE {
        path == "/api/hub/workspaces"
            || path.starts_with("/api/hub/workspaces/")
            || path == "/api/hub/agents"
            || path.starts_with("/api/hub/agents/")
            || path.starts_with("/api/hub/workers/")
            || path.starts_with("/api/hub/worker-types/")
            || path == "/api/hub/triggers"
            || path.starts_with("/api/hub/triggers/")
            || path == "/api/hub/workspace-links"
            || path == "/api/hub/workspace-links/delete"
            || path.starts_with("/api/hub/permission-requests/")
            || path.starts_with("/api/hub/env-requests/")
            || path.starts_with("/api/hub/inbox/")
            || path.starts_with("/api/hub/sessions/")
            || path.starts_with("/api/hub/runs/")
            || path == "/api/hub/tasks"
            || path.starts_with("/api/hub/notifications/")
            || path.starts_with("/api/hub/providers")
            || path.starts_with("/api/hub/hf/")
            || path == "/api/hub/vault/reset"
            || (*method == Method::DELETE && path.starts_with("/api/hub/tasks/"))
    } else {
        false
    };
    if !is_restricted {
        return None;
    }
    let sid = req
        .headers()
        .get(HUB_SESSION_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;

    let Ok(Some(owner)) = runner.store().hub().session_owner(sid) else {
        return None;
    };
    let Ok(Some(agent)) = runner.store().hub().get_agent(&owner) else {
        return None;
    };
    if agent.role == HubAgentRole::Worker {
        return Some(json_error(
            StatusCode::FORBIDDEN,
            ApiErrorCode::Forbidden,
            "worker sessions cannot browse host directories or mutate hub configuration",
        ));
    }
    None
}

fn hub_health_response(runner: &HubRunner, registry: &SessionRegistry) -> Response<RespBody> {
    let hub = runner.store().hub();
    let workspaces = hub.list_workspaces().map(|w| w.len()).unwrap_or(0);
    let agents = hub.list_agents(None).map(|a| a.len()).unwrap_or(0);
    let active_sessions = registry.snapshot().sessions.len();
    json_response(
        StatusCode::OK,
        &meerai_hub::HealthResponse {
            status: "ok",
            workspaces,
            agents,
            active_sessions,
        },
    )
}

fn hub_status_response(runner: &HubRunner, registry: &SessionRegistry) -> Response<RespBody> {
    let hub = runner.store().hub();
    let workspaces = hub.list_workspaces().map(|w| w.len()).unwrap_or(0);
    let agents = hub.list_agents(None).map(|a| a.len()).unwrap_or(0);
    let active_sessions = registry.snapshot().sessions.len();
    json_response(
        StatusCode::OK,
        &proto::HubStatusDto {
            enabled: true,
            workspaces,
            agents,
            active_sessions,
        },
    )
}

fn list_all_tasks(runner: &HubRunner) -> Result<Vec<meerai_store::HubTask>, HubError> {
    let hub = runner.store().hub();
    let workspaces = hub.list_workspaces()?;
    let mut out = Vec::new();
    for ws in workspaces {
        out.extend(hub.list_tasks(&ws)?);
    }
    Ok(out)
}

fn parse_run_query(
    params: &std::collections::HashMap<String, String>,
) -> Result<meerai_store::HubRunQuery, HubError> {
    let state = match params.get("state").map(|v| v.trim()) {
        Some(raw) if !raw.is_empty() => Some(
            meerai_store::HubRunState::parse(raw)
                .map_err(|err| HubError::BadRequest(err.to_string()))?,
        ),
        _ => None,
    };
    let origin = match params.get("origin").map(|v| v.trim()) {
        Some(raw) if !raw.is_empty() => Some(
            meerai_store::HubRunOrigin::parse(raw)
                .map_err(|err| HubError::BadRequest(err.to_string()))?,
        ),
        _ => None,
    };
    Ok(meerai_store::HubRunQuery {
        workspace: params.get("workspace").cloned(),
        agent_id: params.get("agent_id").cloned(),
        state,
        origin,
        since_ms: parse_u64_param(params, "since_ms")?,
        until_ms: parse_u64_param(params, "until_ms")?,
        include_dismissed: params
            .get("include_dismissed")
            .is_none_or(|v| v == "1" || v.eq_ignore_ascii_case("true")),
        limit: parse_usize_param(params, "limit")?,
        offset: parse_usize_param(params, "offset")?,
    })
}

fn parse_audit_query(
    params: &std::collections::HashMap<String, String>,
) -> Result<meerai_store::HubAuditQuery, HubError> {
    let actor_kind = match params.get("actor_kind").map(|v| v.trim()) {
        Some(raw) if !raw.is_empty() => Some(
            meerai_store::HubAuditActorKind::parse(raw)
                .map_err(|err| HubError::BadRequest(err.to_string()))?,
        ),
        _ => None,
    };
    let outcome = match params.get("outcome").map(|v| v.trim()) {
        Some(raw) if !raw.is_empty() => Some(
            meerai_store::HubAuditOutcome::parse(raw)
                .map_err(|err| HubError::BadRequest(err.to_string()))?,
        ),
        _ => None,
    };
    Ok(meerai_store::HubAuditQuery {
        workspace: params.get("workspace").cloned(),
        action: params.get("action").cloned(),
        actor_kind,
        outcome,
        since_ms: parse_u64_param(params, "since_ms")?,
        until_ms: parse_u64_param(params, "until_ms")?,
        limit: parse_usize_param(params, "limit")?,
    })
}

fn parse_u64_param(
    params: &std::collections::HashMap<String, String>,
    key: &str,
) -> Result<Option<u64>, HubError> {
    match params.get(key).map(|v| v.trim()) {
        Some(raw) if !raw.is_empty() => raw
            .parse::<u64>()
            .map(Some)
            .map_err(|_| HubError::BadRequest(format!("invalid {key}"))),
        _ => Ok(None),
    }
}

fn parse_usize_param(
    params: &std::collections::HashMap<String, String>,
    key: &str,
) -> Result<Option<usize>, HubError> {
    match params.get(key).map(|v| v.trim()) {
        Some(raw) if !raw.is_empty() => raw
            .parse::<usize>()
            .map(Some)
            .map_err(|_| HubError::BadRequest(format!("invalid {key}"))),
        _ => Ok(None),
    }
}

fn handle_hub_events(state: &AppState, mount: &HubMount) -> Response<RespBody> {
    let hub_rx = mount.engine.subscribe_events();
    let reg_rx = mount.registry.subscribe(None);
    let shutdown_rx = state.shutdown_rx.clone();
    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, Infallible>>(SSE_CHANNEL_CAPACITY);

    tokio::spawn(async move {
        pump_hub_sse(tx, hub_rx, reg_rx, shutdown_rx).await;
    });

    let stream = ReceiverStream::new(rx);
    let body = StreamBody::new(stream).boxed();
    match Response::builder()
        .status(StatusCode::OK)
        .header(http::header::CONTENT_TYPE, "text/event-stream")
        .body(body)
    {
        Ok(resp) => resp,
        Err(_) => internal_error("failed to build hub event stream response"),
    }
}

async fn pump_hub_sse(
    tx: mpsc::Sender<Result<Frame<Bytes>, Infallible>>,
    mut hub_rx: broadcast::Receiver<HubSseEvent>,
    reg_sub: SubscribeResult,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut reg_rx = match reg_sub {
        SubscribeResult::Replay { rx, .. } => Some(rx),
        SubscribeResult::ResyncRequired { .. } => None,
    };

    let mut keepalive = tokio::time::interval(SSE_KEEPALIVE_INTERVAL);
    keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    keepalive.tick().await;
    let mut seq: u64 = 0;

    loop {
        tokio::select! {
            biased;
            _ = tx.closed() => break,
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    break;
                }
            }
            _ = keepalive.tick() => {
                if tx.send(Ok(Frame::data(Bytes::from_static(b": keepalive\n\n")))).await.is_err() {
                    break;
                }
            }
            ev = hub_rx.recv() => {
                match ev {
                    Ok(event) => {
                        if let Ok(json) = serde_json::to_string(&event) {
                            seq = seq.saturating_add(1);
                            let frame = format!("id: {seq}\ndata: {json}\n\n");
                            if tx.send(Ok(Frame::data(Bytes::from(frame)))).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        if let Ok(json) = serde_json::to_string(&HubSseEvent::ResyncRequired) {
                            seq = seq.saturating_add(1);
                            let frame = format!("id: {seq}\ndata: {json}\n\n");
                            if tx.send(Ok(Frame::data(Bytes::from(frame)))).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            reg = recv_optional_registry(&mut reg_rx) => {
                if let Some(ev) = reg
                    && matches!(ev.kind, RegistryEventKind::ProvidersUpdated)
                    && let Ok(json) = serde_json::to_string(&HubSseEvent::ProvidersUpdated)
                {
                    seq = seq.saturating_add(1);
                    let frame = format!("id: {seq}\ndata: {json}\n\n");
                    if tx.send(Ok(Frame::data(Bytes::from(frame)))).await.is_err() {
                        break;
                    }
                }
            }
        }
    }
}

async fn recv_optional_registry(
    rx: &mut Option<broadcast::Receiver<meerai_host::RegistryEvent>>,
) -> Option<meerai_host::RegistryEvent> {
    let Some(receiver) = rx.as_mut() else {
        return std::future::pending().await;
    };
    match receiver.recv().await {
        Ok(ev) => Some(ev),
        Err(broadcast::error::RecvError::Lagged(_)) => None,
        Err(broadcast::error::RecvError::Closed) => {
            *rx = None;
            std::future::pending().await
        }
    }
}

fn effort_dto_to_level(effort: meerai_protocol::EffortDto) -> meerai_common::settings::EffortLevel {
    use meerai_common::settings::EffortLevel;
    use meerai_protocol::EffortDto;
    match effort {
        EffortDto::Low => EffortLevel::Low,
        EffortDto::Medium => EffortLevel::Medium,
        EffortDto::High => EffortLevel::High,
        EffortDto::ExtraHigh => EffortLevel::ExtraHigh,
        EffortDto::Max => EffortLevel::Max,
    }
}

pub(super) fn hub_err_response(err: HubError) -> Response<RespBody> {
    let (status, code) = match &err {
        HubError::NotFound(_) => (StatusCode::NOT_FOUND, ApiErrorCode::NotFound),
        HubError::BadRequest(_) => (StatusCode::BAD_REQUEST, ApiErrorCode::BadRequest),
        HubError::Conflict(_) => (StatusCode::CONFLICT, ApiErrorCode::ConflictStale),
        HubError::Forbidden(_) => (StatusCode::FORBIDDEN, ApiErrorCode::Forbidden),
        HubError::Unauthorized(_) => (StatusCode::UNAUTHORIZED, ApiErrorCode::Unauthorized),
        HubError::BudgetExceeded(_) => (StatusCode::PAYMENT_REQUIRED, ApiErrorCode::BadRequest),
        HubError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, ApiErrorCode::Internal),
    };
    json_error(status, code, &err.to_string())
}

fn extract_hub_segment<'a>(path: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(prefix)?;
    let id = rest.strip_suffix(suffix)?;
    if id.is_empty() || id.contains('/') {
        None
    } else {
        Some(id)
    }
}

fn extract_hub_inbox_action<'a>(path: &'a str, section: &str) -> Option<(&'a str, &'a str)> {
    let rest = path.strip_prefix("/api/hub/inbox/")?;
    let (session_id, tail) = rest.split_once('/')?;
    let request_id = tail.strip_prefix(&format!("{section}/"))?;
    if session_id.is_empty() || request_id.is_empty() || request_id.contains('/') {
        None
    } else {
        Some((session_id, request_id))
    }
}

fn extract_hub_provider_action<'a>(path: &'a str, suffix: &str) -> Option<&'a str> {
    let rest = path.strip_prefix("/api/hub/providers/")?;
    let id = rest.strip_suffix(&format!("/{suffix}"))?;
    if id.is_empty() || id.contains('/') {
        None
    } else {
        Some(id)
    }
}

fn extract_hub_single_provider_id(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/api/hub/providers/")?;
    if rest.is_empty() || rest == "custom" || rest == "copy-from-agent" || rest.contains('/') {
        None
    } else {
        Some(rest)
    }
}

fn extract_hub_chatgpt_action<'a>(path: &'a str, action: &str) -> Option<(&'a str, &'a str)> {
    let rest = path.strip_prefix("/api/hub/providers/")?;
    let (id, tail) = rest.split_once("/chatgpt/")?;
    let attempt = tail.strip_suffix(&format!("/{action}"))?;
    if id.is_empty() || id.contains('/') || attempt.is_empty() || attempt.contains('/') {
        None
    } else {
        Some((id, attempt))
    }
}

fn extract_single_header(
    headers: &http::HeaderMap,
    name: http::header::HeaderName,
) -> Result<Option<String>, ()> {
    let mut values = headers.get_all(name).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(());
    }
    first.to_str().map(|s| Some(s.to_string())).map_err(|_| ())
}

fn extract_signature_header(headers: &http::HeaderMap) -> Result<Option<String>, ()> {
    let hub_sig = extract_single_header(
        headers,
        http::header::HeaderName::from_static("x-hub-signature-256"),
    )?;
    let meerai_sig = extract_single_header(
        headers,
        http::header::HeaderName::from_static("x-meerai-signature-256"),
    )?;
    match (hub_sig, meerai_sig) {
        (Some(_), Some(_)) => Err(()),
        (Some(v), None) | (None, Some(v)) => Ok(Some(v)),
        (None, None) => Ok(None),
    }
}

fn browse_directories(
    requested: Option<&str>,
) -> Result<proto::BrowseDirectoriesResponse, HubError> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir());

    let candidate = match requested.map(str::trim).filter(|s| !s.is_empty()) {
        Some("~") => home.clone(),
        Some(raw) => {
            if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
                home.as_ref().map(|h| h.join(rest))
            } else {
                Some(std::path::PathBuf::from(raw))
            }
        }
        None => home.clone(),
    };

    let raw_target = match candidate {
        Some(path) => path,
        None => std::env::current_dir()
            .map_err(|err| HubError::Internal(anyhow::anyhow!("current_dir failed: {err}")))?,
    };

    let resolved = if raw_target.is_dir() {
        raw_target
    } else {
        let ancestor = raw_target
            .ancestors()
            .find(|p| p.is_dir())
            .map(std::path::Path::to_path_buf);
        match ancestor.or_else(|| home.clone()) {
            Some(dir) => dir,
            None => std::env::current_dir().map_err(|_| {
                HubError::BadRequest("requested directory does not exist".to_string())
            })?,
        }
    };

    let current = std::fs::canonicalize(&resolved).unwrap_or(resolved);
    let parent_path = current
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned());
    let home_path = home
        .map(|h| std::fs::canonicalize(&h).unwrap_or(h))
        .map(|h| h.to_string_lossy().into_owned());

    let read_dir = std::fs::read_dir(&current)
        .map_err(|err| HubError::BadRequest(format!("cannot read directory: {err}")))?;

    let mut entries = Vec::new();
    for entry_res in read_dir {
        let Ok(entry) = entry_res else {
            continue;
        };
        let is_dir = match entry.file_type() {
            Ok(ft) if ft.is_dir() => true,
            Ok(ft) if ft.is_symlink() => entry.path().is_dir(),
            _ => false,
        };
        if !is_dir {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.is_empty() {
            continue;
        }
        let path = entry.path().to_string_lossy().into_owned();
        entries.push(proto::DirectoryEntryDto { name, path });
    }

    entries.sort_by(|a, b| {
        a.name
            .starts_with('.')
            .cmp(&b.name.starts_with('.'))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
    entries.truncate(500);

    Ok(proto::BrowseDirectoriesResponse {
        current_path: current.to_string_lossy().into_owned(),
        parent_path,
        home_path,
        entries,
    })
}

async fn handle_hub_workspace_files(runner: &HubRunner, workspace: &str) -> Response<RespBody> {
    let registered = match runner.store().hub().list_workspaces() {
        Ok(list) => list,
        Err(err) => return hub_err_response(HubError::Internal(err)),
    };
    let req_canon = std::fs::canonicalize(workspace).ok();
    let matched = registered.into_iter().find(|item| {
        item == workspace
            || req_canon
                .as_ref()
                .is_some_and(|canon| std::fs::canonicalize(item).ok().as_ref() == Some(canon))
    });
    let Some(ws_path) = matched else {
        return hub_err_response(HubError::NotFound(format!(
            "hub workspace not registered: {workspace}"
        )));
    };
    let (files, dirs) = tokio::task::spawn_blocking(move || {
        let ws = LocalWorkspace::new(&ws_path);
        (discover_workspace_files(&ws), discover_workspace_dirs(&ws))
    })
    .await
    .unwrap_or_default();
    json_response(StatusCode::OK, &WorkspaceFilesResponse { files, dirs })
}

fn map_hub_memory(memory: meerai_store::ProjectMemory) -> proto::HubMemoryDto {
    proto::HubMemoryDto {
        id: memory.id,
        project_root: memory.project_root,
        scope: memory.scope.as_db_key(),
        kind: memory.kind.as_str().to_string(),
        title: memory.title,
        body: memory.body,
        source_session_id: memory.source_session_id,
        pinned: memory.pinned,
        created_at_ms: memory.created_at_ms,
        updated_at_ms: memory.updated_at_ms,
    }
}

async fn summarize_and_delete_hub_session(
    mount: &Arc<HubMount>,
    runner: &HubRunner,
    session_id: &str,
    focus: Option<&str>,
    scope: Option<&str>,
) -> Response<RespBody> {
    let input = match runner
        .prepare_session_summary_input(session_id, focus)
        .await
    {
        Ok(input) => input,
        Err(err) => return hub_err_response(err),
    };
    let (llm_summary, used_model) = if input.has_content && !input.transcript.trim().is_empty() {
        let prompt = crate::server::hub_instructions::SessionSummaryPrompt {
            transcript: &input.transcript,
            focus: input.focus.as_deref(),
            agent_name: &input.agent_name,
            workspace: &input.workspace,
            provider: input.provider.as_deref(),
            model: input.model.as_deref(),
        };
        match tokio::time::timeout(
            std::time::Duration::from_secs(30),
            mount.instructions.summarize_session(prompt),
        )
        .await
        {
            Ok(Ok(text)) => (Some(text), true),
            _ => (None, false),
        }
    } else {
        (None, false)
    };
    match runner
        .commit_session_summary_and_delete_in_scope(&input, llm_summary, used_model, scope)
        .await
    {
        Ok(outcome) => json_response(
            StatusCode::OK,
            &proto::SummarizeAndDeleteSessionResponse {
                deleted: outcome.deleted,
                memory: outcome.memory.map(map_hub_memory),
                summary: outcome.summary,
                used_model: outcome.used_model,
            },
        ),
        Err(err) => hub_err_response(err),
    }
}

async fn compact_hub_workspace_memories(
    mount: &Arc<HubMount>,
    runner: &HubRunner,
    body: proto::CompactHubMemoriesRequest,
) -> Response<RespBody> {
    let input = match runner.prepare_brain_compaction_in_scope(
        &body.workspace,
        body.scope.as_deref(),
        body.include_pinned,
        body.focus.as_deref(),
    ) {
        Ok(input) => input,
        Err(err) => return hub_err_response(err),
    };
    let llm_output = if input.candidate_ids.len() > 1 && !input.rendered_memories.trim().is_empty()
    {
        let prompt = crate::server::hub_instructions::BrainCompactPrompt {
            memories: &input.rendered_memories,
            focus: input.focus.as_deref(),
            workspace: &input.workspace,
            provider: input.provider.as_deref(),
            model: input.model.as_deref(),
        };
        tokio::time::timeout(
            std::time::Duration::from_secs(30),
            mount.instructions.compact_brain(prompt),
        )
        .await
        .ok()
        .and_then(Result::ok)
    } else {
        None
    };
    match runner.commit_brain_compaction(&input, llm_output.as_deref()) {
        Ok(outcome) => json_response(
            StatusCode::OK,
            &proto::CompactHubMemoriesResponse {
                before_count: outcome.before_count,
                after_count: outcome.after_count,
                removed_count: outcome.removed_count,
                merged_count: outcome.merged_count,
                used_model: outcome.used_model,
                memories: outcome.memories.into_iter().map(map_hub_memory).collect(),
            },
        ),
        Err(err) => hub_err_response(err),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_hub::{HubEngine, HubEngineConfig, RegisterWorkspaceRequest};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::Store;

    use crate::server::hub_instructions::StaticInstructionWriter;
    use crate::{HubMountConfig, ServeAuth, ServeConfig, start_server};

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    #[tokio::test]
    async fn hub_checkpoints_and_worktrees_http_round_trip() {
        let ws = tempfile::tempdir().unwrap();
        let data_dir = tempfile::tempdir().unwrap();
        std::fs::write(ws.path().join("notes.txt"), "v1\n").unwrap();

        let store = Store::open(":memory:").unwrap();
        let hub_registry = SessionRegistry::new();
        let hub_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
        let hub_engine = HubEngine::new(
            HubEngineConfig {
                data_dir: Some(data_dir.path().to_path_buf()),
                ..HubEngineConfig::default()
            },
            store,
            Arc::clone(&hub_opener),
            Arc::clone(&hub_registry),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        hub_engine
            .runner()
            .register_workspace(RegisterWorkspaceRequest {
                path: ws.path().to_string_lossy().to_string(),
                create_orchestrator: false,
                orchestrator_name: None,
                provider: None,
                model: None,
            })
            .unwrap();

        let agent_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.hub = Some(HubMountConfig {
            engine: hub_engine,
            opener: hub_opener,
            registry: hub_registry,
            instructions: Arc::new(StaticInstructionWriter),
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();
        let ws_str = std::fs::canonicalize(ws.path())
            .unwrap()
            .to_string_lossy()
            .to_string();

        let cp: meerai_protocol::WorkspaceCheckpointSummaryDto = client
            .post(format!("{base}/api/hub/workspaces/checkpoints"))
            .header("Origin", &origin)
            .json(&meerai_protocol::CreateWorkspaceCheckpointRequest {
                workspace: Some(ws_str.clone()),
                label: "hub-base".to_string(),
                reason: Some("test".to_string()),
                snapshot_id: None,
                tags: vec!["hub".to_string()],
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(cp.label, "hub-base");

        std::fs::write(ws.path().join("notes.txt"), "v2\n").unwrap();
        let ws_enc = url::form_urlencoded::byte_serialize(ws_str.as_bytes()).collect::<String>();
        let cp_enc = url::form_urlencoded::byte_serialize(cp.id.as_bytes()).collect::<String>();
        let diff: meerai_protocol::WorkspaceCheckpointDiffDto = client
            .get(format!(
                "{base}/api/hub/workspaces/checkpoints/diff?workspace={ws_enc}&from={cp_enc}&patch=true"
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(diff.files_changed, 1);
        assert!(diff.patch.unwrap_or_default().contains("+v2"));

        let restore: meerai_protocol::WorkspaceCheckpointRestoreReportDto = client
            .post(format!("{base}/api/hub/workspaces/checkpoints/restore"))
            .header("Origin", &origin)
            .json(&meerai_protocol::RestoreWorkspaceCheckpointRequest {
                workspace: Some(ws_str.clone()),
                checkpoint_id: cp.id.clone(),
                paths: None,
                reason: Some("revert".to_string()),
                force: false,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(restore.restored_to.id, cp.id);
        assert_eq!(
            std::fs::read_to_string(ws.path().join("notes.txt")).unwrap(),
            "v1\n"
        );

        let wts: meerai_protocol::WorkspaceWorktreesResponse = client
            .get(format!(
                "{base}/api/hub/workspaces/worktrees?workspace={ws_enc}"
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(wts.worktrees.is_empty());

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn hub_git_changes_and_instruction_proposals_round_trip() {
        let ws = tempfile::tempdir().unwrap();
        let data_dir = tempfile::tempdir().unwrap();
        let run_git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(ws.path())
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success());
        };
        run_git(&["init"]);
        run_git(&["config", "user.email", "test@meerai.dev"]);
        run_git(&["config", "user.name", "Test"]);
        std::fs::write(ws.path().join("README.md"), "# hub\n").unwrap();
        run_git(&["add", "."]);
        run_git(&["commit", "-m", "init"]);

        let agent_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
        let hub_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
        let hub_registry = SessionRegistry::new();
        let store = Store::open(":memory:").unwrap();
        let ws_str = std::fs::canonicalize(ws.path())
            .unwrap()
            .to_string_lossy()
            .to_string();
        let engine = HubEngine::new(
            HubEngineConfig {
                data_dir: Some(data_dir.path().to_path_buf()),
                ..HubEngineConfig::default()
            },
            store,
            Arc::clone(&hub_opener),
            Arc::clone(&hub_registry),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        engine
            .runner()
            .register_workspace(RegisterWorkspaceRequest {
                path: ws_str.clone(),
                create_orchestrator: false,
                orchestrator_name: None,
                provider: None,
                model: None,
            })
            .unwrap();
        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.hub = Some(HubMountConfig {
            engine,
            opener: hub_opener,
            registry: hub_registry,
            instructions: Arc::new(StaticInstructionWriter),
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();
        let ws_enc = url::form_urlencoded::byte_serialize(ws_str.as_bytes()).collect::<String>();

        std::fs::write(ws.path().join("README.md"), "# hub updated\n").unwrap();
        let changes: meerai_protocol::WorkspaceGitChangesResponse = client
            .get(format!(
                "{base}/api/hub/workspaces/changes?workspace={ws_enc}"
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(changes.is_git_repo);
        assert!(changes.entries.iter().any(|e| e.path == "README.md"));

        let diff: meerai_protocol::WorkspaceGitFileDiffResponse = client
            .get(format!(
                "{base}/api/hub/workspaces/changes/diff?workspace={ws_enc}&path=README.md&status=M"
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(diff.additions, 1);

        let stage_res = client
            .post(format!("{base}/api/hub/workspaces/changes/stage"))
            .header("Origin", &origin)
            .json(&meerai_protocol::WorkspaceGitStageRequest {
                workspace: Some(ws_str.clone()),
                path: "README.md".to_string(),
                staged: true,
            })
            .send()
            .await
            .unwrap();
        assert_eq!(stage_res.status(), reqwest::StatusCode::OK);

        let commit_res: meerai_protocol::WorkspaceGitCommitResponse = client
            .post(format!("{base}/api/hub/workspaces/changes/commit"))
            .header("Origin", &origin)
            .json(&meerai_protocol::WorkspaceGitCommitRequest {
                workspace: Some(ws_str.clone()),
                message: "chore(hub): update README".to_string(),
                paths: Some(vec!["README.md".to_string()]),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(commit_res.committed);
        assert_eq!(commit_res.files_committed, 1);

        let auto_off: meerai_hub::WorkspaceCatalogDto = client
            .post(format!("{base}/api/hub/workspaces/auto-commit"))
            .header("Origin", &origin)
            .json(&meerai_hub::UpdateWorkspaceAutoCommitRequest {
                workspace: ws_str.clone(),
                enabled: false,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(!auto_off.auto_commit);

        let auto_on: meerai_hub::WorkspaceCatalogDto = client
            .post(format!("{base}/api/hub/workspaces/auto-commit"))
            .header("Origin", &origin)
            .json(&meerai_hub::UpdateWorkspaceAutoCommitRequest {
                workspace: ws_str.clone(),
                enabled: true,
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(auto_on.auto_commit);

        let prop: meerai_protocol::WorkspaceDocProposalResponse = client
            .post(format!("{base}/api/hub/workspaces/instructions/propose"))
            .header("Origin", &origin)
            .json(&meerai_protocol::WorkspaceDocProposalRequest {
                workspace: Some(ws_str.clone()),
                agent_id: None,
                prompt: "Always summarize before acting".to_string(),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(
            prop.proposed_content
                .contains("Always summarize before acting")
        );
        assert!(!prop.diff_lines.is_empty());

        let applied: meerai_protocol::ApplyWorkspaceDocResponse = client
            .post(format!("{base}/api/hub/workspaces/instructions/apply"))
            .header("Origin", &origin)
            .json(&meerai_protocol::ApplyWorkspaceDocRequest {
                workspace: Some(ws_str.clone()),
                agent_id: None,
                content: prop.proposed_content.clone(),
                base_sha256: Some(prop.base_sha256.clone()),
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(applied.checkpoint_id.is_some());

        let stale = client
            .post(format!("{base}/api/hub/workspaces/instructions/apply"))
            .header("Origin", &origin)
            .json(&meerai_protocol::ApplyWorkspaceDocRequest {
                workspace: Some(ws_str.clone()),
                agent_id: None,
                content: "# stale\n".to_string(),
                base_sha256: Some(prop.base_sha256),
            })
            .send()
            .await
            .unwrap();
        assert_eq!(stale.status(), reqwest::StatusCode::CONFLICT);

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn hub_workspace_skills_and_apply_skill_http_round_trip() {
        let ws = tempfile::tempdir().unwrap();
        let data_dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(ws.path().join(".meerai/skills/review")).unwrap();
        std::fs::create_dir_all(ws.path().join(".agents/skills/review")).unwrap();
        std::fs::create_dir_all(ws.path().join(".agents/skills/notes")).unwrap();
        std::fs::create_dir_all(ws.path().join(".claude/skills/plan")).unwrap();
        std::fs::write(
            ws.path().join(".meerai/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Review changes\n---\nCheck bugs.\n",
        )
        .unwrap();
        std::fs::write(
            ws.path().join(".agents/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Shadowed\n---\nShadow.\n",
        )
        .unwrap();
        std::fs::write(
            ws.path().join(".agents/skills/notes/SKILL.md"),
            "---\nname: notes\ndescription: Write notes\ndisable-model-invocation: true\n---\nNotes.\n",
        )
        .unwrap();
        std::fs::write(
            ws.path().join(".claude/skills/plan/SKILL.md"),
            "---\nname: plan\ndescription: Plan work\n---\nPlan.\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            std::fs::write(
                outside.path().join("SKILL.md"),
                "---\nname: escape\ndescription: Escape\n---\nBad.\n",
            )
            .unwrap();
            std::os::unix::fs::symlink(outside.path(), ws.path().join(".meerai/skills/escape"))
                .unwrap();
        }

        let store = Store::open(":memory:").unwrap();
        let hub_registry = SessionRegistry::new();
        let hub_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
        let hub_engine = HubEngine::new(
            HubEngineConfig {
                data_dir: Some(data_dir.path().to_path_buf()),
                ..HubEngineConfig::default()
            },
            store,
            Arc::clone(&hub_opener),
            Arc::clone(&hub_registry),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let ws_str = std::fs::canonicalize(ws.path())
            .unwrap()
            .to_string_lossy()
            .to_string();
        hub_engine
            .runner()
            .register_workspace(RegisterWorkspaceRequest {
                path: ws_str.clone(),
                create_orchestrator: false,
                orchestrator_name: None,
                provider: None,
                model: None,
            })
            .unwrap();
        let worker = hub_engine
            .runner()
            .create_agent(meerai_hub::CreateAgentRequest {
                name: "helper".to_string(),
                workspace: ws_str.clone(),
                role: meerai_store::HubAgentRole::Worker,
                agent_definition: None,
                instructions: None,
                provider: None,
                model: None,
                approval_mode: "ask".to_string(),
                tool_profile: meerai_store::HubToolProfile::Readonly,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: meerai_store::HubWorkspaceIsolation::SharedLock,
                notify_manager: meerai_store::HubNotifyMode::Always,
                run_deadline_secs: 300,
                max_cost_usd: None,
                cost_window: None,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .unwrap();
        let worker_sid = "s-worker-skills-test".to_string();
        let insert_sql = format!(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms) VALUES ('{worker_sid}', '{ws_esc}', '{ws_esc}', 0, 0)",
            ws_esc = ws_str.replace('\'', "''"),
        );
        hub_engine
            .runner()
            .store()
            .immediate(move |tx| {
                tx.execute(&insert_sql, [])?;
                Ok(())
            })
            .unwrap();
        hub_engine
            .runner()
            .store()
            .hub()
            .attach_session_to_agent(&worker_sid, &worker.id, None)
            .unwrap();

        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        let (_event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
        let worker_session_id = SessionId::from(worker_sid.as_str());
        hub_registry.register_opened(OpenedSession {
            session_id: worker_session_id.clone(),
            title: None,
            backend: meerai_host::Backend::Native,
            provider: "openai".to_string(),
            model: "gpt-4o".to_string(),
            approval_mode: meerai_policy::ApprovalMode::Ask,
            transient: false,
            effort: None,
            temperature: None,
            cwd: std::path::PathBuf::from(&ws_str),
            events: Vec::new(),
            cmd_tx,
            event_rx,
        });

        let agent_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.hub = Some(HubMountConfig {
            engine: hub_engine,
            opener: hub_opener,
            registry: hub_registry.clone(),
            instructions: Arc::new(StaticInstructionWriter),
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let origin = base.clone();
        let client = reqwest::Client::new();

        let ws_enc = url::form_urlencoded::byte_serialize(ws_str.as_bytes()).collect::<String>();
        let resp: meerai_protocol::hub::HubWorkspaceSkillsResponse = client
            .get(format!(
                "{base}/api/hub/workspaces/skills?workspace={ws_enc}"
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let ids: Vec<&str> = resp.skills.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["notes", "plan", "review"]);
        assert_eq!(resp.skills[0].source, ".agents");
        assert!(!resp.skills[0].model_invocable);
        assert_eq!(resp.skills[1].source, ".claude");
        assert_eq!(resp.skills[2].source, ".meerai");
        assert_eq!(resp.skills[2].description, "Review changes");

        let forbidden = client
            .post(format!("{base}/api/hub/sessions/{worker_sid}/apply-skill"))
            .header("Origin", &origin)
            .header(super::HUB_SESSION_HEADER, &worker_sid)
            .json(&serde_json::json!({ "name": "review" }))
            .send()
            .await
            .unwrap();
        assert_eq!(forbidden.status(), reqwest::StatusCode::FORBIDDEN);

        let missing = client
            .post(format!("{base}/api/hub/sessions/{worker_sid}/apply-skill"))
            .header("Origin", &origin)
            .json(&serde_json::json!({ "name": "does-not-exist" }))
            .send()
            .await
            .unwrap();
        assert_eq!(missing.status(), reqwest::StatusCode::NOT_FOUND);

        let applied = client
            .post(format!("{base}/api/hub/sessions/{worker_sid}/apply-skill"))
            .header("Origin", &origin)
            .json(&serde_json::json!({ "name": "review" }))
            .send()
            .await
            .unwrap();
        let applied_status = applied.status();
        let applied_body = applied.text().await.unwrap();
        assert_eq!(
            applied_status,
            reqwest::StatusCode::OK,
            "body={applied_body}"
        );
        let mut saw_apply = false;
        while let Ok(cmd) = cmd_rx.try_recv() {
            if matches!(
                cmd,
                meerai_agents::AgentCommand::ApplySkill { name, .. } if name == "review"
            ) {
                saw_apply = true;
            }
        }
        assert!(saw_apply, "expected ApplySkill command for 'review'");
        let detail = hub_registry.session_detail(&worker_session_id).unwrap();
        assert!(detail.entries.iter().any(|e| matches!(
            e,
            meerai_host::LiveEntry::System { text, .. } if text == "Loaded skill @review"
        )));

        server.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn workspace_binaries_routes_and_worker_guard() {
        let ws = tempfile::TempDir::new().unwrap();
        let data_dir = tempfile::TempDir::new().unwrap();
        let store = meerai_store::Store::open(data_dir.path().join("store.db")).unwrap();
        let hub_registry = SessionRegistry::new();
        let hub_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
        let hub_engine = meerai_hub::HubEngine::new(
            HubEngineConfig {
                data_dir: Some(data_dir.path().to_path_buf()),
                ..HubEngineConfig::default()
            },
            store,
            Arc::clone(&hub_opener),
            Arc::clone(&hub_registry),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        let ws_str = std::fs::canonicalize(ws.path())
            .unwrap()
            .to_string_lossy()
            .to_string();
        hub_engine
            .runner()
            .register_workspace(RegisterWorkspaceRequest {
                path: ws_str.clone(),
                create_orchestrator: false,
                orchestrator_name: None,
                provider: None,
                model: None,
            })
            .unwrap();
        let worker = hub_engine
            .runner()
            .create_agent(meerai_hub::CreateAgentRequest {
                name: "helper".to_string(),
                workspace: ws_str.clone(),
                role: meerai_store::HubAgentRole::Worker,
                agent_definition: None,
                instructions: None,
                provider: None,
                model: None,
                approval_mode: "ask".to_string(),
                tool_profile: meerai_store::HubToolProfile::Readonly,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: meerai_store::HubWorkspaceIsolation::SharedLock,
                notify_manager: meerai_store::HubNotifyMode::Always,
                run_deadline_secs: 300,
                max_cost_usd: None,
                cost_window: None,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .unwrap();
        let worker_sid = "s-worker-binaries-test".to_string();
        let insert_sql = format!(
            "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms) VALUES ('{worker_sid}', '{ws_esc}', '{ws_esc}', 0, 0)",
            ws_esc = ws_str.replace('\'', "''"),
        );
        hub_engine
            .runner()
            .store()
            .immediate(move |tx| {
                tx.execute(&insert_sql, [])?;
                Ok(())
            })
            .unwrap();
        hub_engine
            .runner()
            .store()
            .hub()
            .attach_session_to_agent(&worker_sid, &worker.id, None)
            .unwrap();

        let exe = meerai_host::binaries::executable_name("uv");
        let cache_bin = meerai_host::binaries::profile_cache_bin_dir(data_dir.path()).join(&exe);
        std::fs::create_dir_all(cache_bin.parent().unwrap()).unwrap();
        std::fs::write(&cache_bin, b"fake-uv").unwrap();

        let agent_opener: Arc<dyn SessionOpener> = Arc::new(DummyOpener);
        let mut cfg = ServeConfig::local_loopback("127.0.0.1:0".parse().unwrap(), ServeAuth::None);
        cfg.hub = Some(HubMountConfig {
            engine: hub_engine,
            opener: hub_opener,
            registry: hub_registry,
            instructions: Arc::new(StaticInstructionWriter),
        });
        let server = start_server(cfg, agent_opener, SessionRegistry::new())
            .await
            .unwrap();
        let base = format!("http://{}", server.addr);
        let client = reqwest::Client::new();
        let ws_enc = url::form_urlencoded::byte_serialize(ws_str.as_bytes()).collect::<String>();

        let list: meerai_protocol::hub::HubWorkspaceBinariesResponse = client
            .get(format!(
                "{base}/api/hub/workspaces/binaries?workspace={ws_enc}"
            ))
            .header(super::HUB_SESSION_HEADER, &worker_sid)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let ids: Vec<&str> = list.binaries.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, vec!["bun", "uv", "rg", "just"]);
        assert_eq!(
            list.binaries[1].source,
            meerai_protocol::hub::HubBinarySource::HubCache
        );

        let forbidden_install = client
            .post(format!("{base}/api/hub/workspaces/binaries/install"))
            .header("Origin", &base)
            .header(super::HUB_SESSION_HEADER, &worker_sid)
            .json(&serde_json::json!({ "workspace": ws_str, "binary_id": "uv" }))
            .send()
            .await
            .unwrap();
        assert_eq!(forbidden_install.status(), reqwest::StatusCode::FORBIDDEN);

        let forbidden_remove = client
            .post(format!("{base}/api/hub/workspaces/binaries/remove"))
            .header("Origin", &base)
            .header(super::HUB_SESSION_HEADER, &worker_sid)
            .json(&serde_json::json!({ "workspace": ws_str, "binary_id": "uv" }))
            .send()
            .await
            .unwrap();
        assert_eq!(forbidden_remove.status(), reqwest::StatusCode::FORBIDDEN);

        let installed: meerai_protocol::hub::HubBinaryStatusDto = client
            .post(format!("{base}/api/hub/workspaces/binaries/install"))
            .header("Origin", &base)
            .json(&serde_json::json!({ "workspace": ws_str, "binary_id": "uv" }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            installed.source,
            meerai_protocol::hub::HubBinarySource::Workspace
        );

        let bad_ffmpeg = client
            .post(format!("{base}/api/hub/workspaces/binaries/install"))
            .header("Origin", &base)
            .json(&serde_json::json!({ "workspace": ws_str, "binary_id": "ffmpeg" }))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_ffmpeg.status(), reqwest::StatusCode::BAD_REQUEST);

        let removed: meerai_protocol::hub::HubBinaryStatusDto = client
            .post(format!("{base}/api/hub/workspaces/binaries/remove"))
            .header("Origin", &base)
            .json(&serde_json::json!({ "workspace": ws_str, "binary_id": "uv" }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            removed.source,
            meerai_protocol::hub::HubBinarySource::HubCache
        );

        server.shutdown().await.unwrap();
    }
}
