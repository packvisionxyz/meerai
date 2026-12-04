use std::cell::RefCell;
use std::rc::Rc;

use leptos::prelude::WithUntracked;
use meerai_web_protocol::hub::{
    AckAllNotificationsRequest, AmendRunRequest, AnswerQuestionRequest, BrowseDirectoriesResponse,
    CleanupWorkspaceRequest, CleanupWorkspaceResponse, ClearNotificationsRequest,
    ClearWorkspaceMcpAuthRequest, ClearWorkspaceTelegramTokenRequest, CompactSessionRequest,
    CompleteWorkspaceMcpAuthRequest, ContinueRunRequest, CopyProvidersFromAgentResponse,
    CreateAgentRequest, CreateTriggerRequest, CreateWorkspaceRequest, DecideApprovalRequest,
    DecideHubEnvRequest, DecidePermissionRequest, DeleteWorkspaceEnvRequest,
    DeleteWorkspaceLinkRequest, DeleteWorkspaceMcpRequest, DeleteWorkspaceSubagentRequest,
    DeleteWorkspaceToolRequest, EditQueuedRunRequest, GenerateInstructionsRequest,
    GenerateInstructionsResponse, HubAgentDto, HubAgentThreadsResponse, HubCleanupScope,
    HubEnvRequestDto, HubNotificationDto, HubPermissionRequestDto, HubRunDto, HubRunState,
    HubSessionEventsResponse, HubSseEvent, HubStatusDto, HubTaskDto, HubTriggerDto,
    HubWorkspaceDto, HubWorkspaceLinkDto, ImportBlueprintRequest, InboxItemDto,
    ProvideHubEnvRequest, RewindSessionRequest, RunNowRequest, RunStartedResponse,
    SaveWorkspaceMcpCredentialsRequest, SaveWorkspaceTelegramRequest, SeedStarterWorkersRequest,
    SeedStarterWorkersResponse, SetHubSessionModeRequest, SetHubSessionModelRequest,
    SetWorkspaceEnvRequest, StartWorkspaceMcpAuthRequest, StartWorkspaceMcpAuthResponse,
    SubmitPromptRequest, TestWorkspaceTelegramRequest, TestWorkspaceTelegramResponse,
    ToggleTriggerRequest, ToggleWorkspaceMcpRequest, ToggleWorkspaceSubagentRequest,
    ToggleWorkspaceToolRequest, TriggerCreatedResponse, TrustWorkspaceRequest, UpdateAgentRequest,
    UpdateWorkspaceBudgetRequest, UpdateWorkspaceDirsRequest, UpdateWorkspaceModelsRequest,
    UpdateWorkspaceNetworkRequest, UpsertTaskRequest, UpsertWorkspaceMcpRequest,
    UpsertWorkspaceSubagentRequest, UpsertWorkspaceToolRequest, WebhookTokenResponse,
    WorkerTemplateDto, WorkspaceCatalogDto, WorkspaceEnvEntryDto, WorkspaceLifecycleRequest,
    WorkspaceLinkRequest, WorkspaceOverviewDto,
};
use meerai_web_protocol::{
    ApprovalModeDto, ChatGptLoginPasteRequest, ChatGptLoginStartResponse, ProvidersResponse,
    SetApiKeyRequest, SetProviderBaseUrlRequest, SetSamplingRequest,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{ErrorEvent, EventSource, MessageEvent};

use crate::state::{
    ActiveModal, HubSseAction, apply_dir_browser_error, apply_dir_listing, apply_hub_agent_threads,
    apply_hub_agents, apply_hub_env_requests, apply_hub_inbox, apply_hub_links,
    apply_hub_notification_acked, apply_hub_notification_dismissed, apply_hub_notifications,
    apply_hub_notifications_acked, apply_hub_notifications_cleared, apply_hub_permission_requests,
    apply_hub_providers, apply_hub_runs, apply_hub_session_events, apply_hub_sse_event,
    apply_hub_status, apply_hub_tasks, apply_hub_trigger_created, apply_hub_triggers,
    apply_hub_webhook_token, apply_hub_worker_templates, apply_hub_workspaces,
    apply_mcp_oauth_started, apply_workspace_catalog, close_hub_agent_form,
    selected_orchestrator_id,
};
use crate::store::StoreHandle;

use super::wasm::{encode_query_component, session_request};

pub(super) struct HubEventSlot {
    source: Option<EventSource>,
    _on_open: Option<Closure<dyn FnMut(web_sys::Event)>>,
    _on_message: Option<Closure<dyn FnMut(MessageEvent)>>,
    _on_error: Option<Closure<dyn FnMut(ErrorEvent)>>,
}

impl HubEventSlot {
    pub(super) fn new() -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            source: None,
            _on_open: None,
            _on_message: None,
            _on_error: None,
        }))
    }
}

pub(super) fn connect_hub(handle: StoreHandle, slot: Rc<RefCell<HubEventSlot>>) {
    attach_hub_event_source(handle, slot);
    bootstrap_badge(handle);
    spawn_local(async move {
        if handle.state.with_untracked(|s| s.app_mode.is_hub()) {
            refresh_all(handle);
        }
    });
}

fn attach_hub_event_source(handle: StoreHandle, slot: Rc<RefCell<HubEventSlot>>) {
    if let Some(prev) = slot.borrow_mut().source.take() {
        prev.close();
    }
    let Ok(source) = EventSource::new("/api/hub/events") else {
        return;
    };

    let open_handle = handle;
    let on_open = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        open_handle.update(|state| state.hub.connected = true);
    });

    let msg_handle = handle;
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
        let Some(raw) = ev.data().as_string() else {
            return;
        };
        let Ok(event) = serde_json::from_str::<HubSseEvent>(&raw) else {
            return;
        };
        let mut action = HubSseAction::None;
        msg_handle.update(|state| {
            action = apply_hub_sse_event(state, event);
        });
        match action {
            HubSseAction::None => {}
            HubSseAction::RefreshWorkspaces => {
                let ws = selected_workspace(msg_handle);
                fetch_workspaces(msg_handle);
                fetch_agents(msg_handle, ws.clone());
                if let Some(ws) = ws {
                    fetch_workspace_catalog(msg_handle, ws);
                }
            }
            HubSseAction::RefreshWorkspace(updated_ws) => {
                let ws = selected_workspace(msg_handle);
                fetch_workspaces(msg_handle);
                fetch_agents(msg_handle, ws.clone());
                if ws.as_deref() == Some(updated_ws.as_str()) {
                    fetch_workspace_catalog(msg_handle, updated_ws);
                }
            }
            HubSseAction::RefreshInbox => {
                let ws = selected_workspace(msg_handle);
                fetch_inbox(msg_handle, ws.clone());
                fetch_permission_requests(msg_handle, ws.clone());
                fetch_env_requests(msg_handle, ws);
            }
            HubSseAction::RefreshLinks => {
                fetch_links(msg_handle);
            }
            HubSseAction::RefreshSession(session_id) => {
                fetch_session_events(msg_handle, session_id, None);
            }
        }
    });

    let err_handle = handle;
    let err_slot = slot.clone();
    let on_error = Closure::<dyn FnMut(ErrorEvent)>::new(move |_: ErrorEvent| {
        let closed = err_slot
            .borrow()
            .source
            .as_ref()
            .is_some_and(|es| es.ready_state() == EventSource::CLOSED);
        err_handle.update(|state| {
            state.hub.connected = false;
            if closed {
                state.hub.error = Some("Hub event stream disconnected".to_owned());
            }
        });
    });

    source.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    source.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    source.set_onerror(Some(on_error.as_ref().unchecked_ref()));

    let mut guard = slot.borrow_mut();
    guard.source = Some(source);
    guard._on_open = Some(on_open);
    guard._on_message = Some(on_message);
    guard._on_error = Some(on_error);
}

fn selected_workspace(handle: StoreHandle) -> Option<String> {
    handle
        .state
        .with_untracked(|s| s.hub.selected_workspace.clone())
}

fn set_hub_error(handle: StoreHandle, msg: String) {
    handle.update(|state| {
        state.hub.loading = false;
        state.hub.chat_form_reset_sending();
        state.hub.error = Some(msg);
    });
}

trait HubStateExt {
    fn chat_form_reset_sending(&mut self);
}

impl HubStateExt for crate::state::HubState {
    fn chat_form_reset_sending(&mut self) {
        self.session.sending = false;
    }
}

pub(super) fn bootstrap_badge(handle: StoreHandle) {
    fetch_status(handle);
    fetch_inbox(handle, None);
    fetch_permission_requests(handle, None);
    fetch_env_requests(handle, None);
    fetch_notifications(handle);
}

pub(super) fn refresh_all(handle: StoreHandle) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        fetch_status(handle);
        fetch_workspaces(handle);
        fetch_agents(handle, ws.clone());
        if let Some(path) = ws.clone() {
            fetch_workspace_catalog(handle, path);
        }
        fetch_tasks(handle, ws.clone());
        fetch_runs(handle, ws.clone(), None);
        fetch_triggers(handle, ws.clone());
        fetch_inbox(handle, ws.clone());
        fetch_permission_requests(handle, ws.clone());
        fetch_env_requests(handle, ws);
        fetch_links(handle);
        fetch_notifications(handle);
        fetch_providers(handle);
        fetch_worker_templates(handle);
    });
}

pub(super) fn refresh_workspace_scoped(handle: StoreHandle) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        fetch_agents(handle, ws.clone());
        if let Some(path) = ws.clone() {
            fetch_workspace_catalog(handle, path);
        }
        fetch_tasks(handle, ws.clone());
        fetch_runs(handle, ws.clone(), None);
        fetch_triggers(handle, ws.clone());
        fetch_inbox(handle, ws.clone());
        fetch_permission_requests(handle, ws.clone());
        fetch_env_requests(handle, ws);
        fetch_orchestrator_session(handle);
    });
}

pub(super) fn fetch_status(handle: StoreHandle) {
    spawn_local(async move {
        if let Ok(body) = session_request("GET", "/api/hub/status", None).await
            && let Ok(status) = serde_json::from_str::<HubStatusDto>(&body)
        {
            handle.update(|state| apply_hub_status(state, status));
        }
    });
}

pub(super) fn fetch_workspaces(handle: StoreHandle) {
    spawn_local(async move {
        match session_request("GET", "/api/hub/workspaces", None).await {
            Ok(body) => match serde_json::from_str::<Vec<WorkspaceOverviewDto>>(&body) {
                Ok(list) => {
                    let prev_ws = selected_workspace(handle);
                    handle.update(|state| apply_hub_workspaces(state, list));
                    let next_ws = selected_workspace(handle);
                    if prev_ws != next_ws {
                        refresh_workspace_scoped(handle);
                    } else {
                        fetch_orchestrator_session(handle);
                    }
                }
                Err(err) => set_hub_error(handle, format!("Invalid workspaces payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

fn fetch_orchestrator_session(handle: StoreHandle) {
    spawn_local(async move {
        let orch_id = handle.state.with_untracked(|state| {
            if state.hub.session.session_id.is_some() {
                return None;
            }
            selected_orchestrator_id(&state.hub)
        });
        let Some(agent_id) = orch_id else {
            return;
        };
        fetch_agent_threads(handle, agent_id);
    });
}

pub(super) fn fetch_agent_threads(handle: StoreHandle, agent_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/agents/{agent_id}/threads");
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<HubAgentThreadsResponse>(&body) {
                Ok(resp) => {
                    let mut chosen = None;
                    handle.update(|state| {
                        chosen = apply_hub_agent_threads(state, resp.threads);
                    });
                    if let Some(session_id) = chosen {
                        fetch_session_events(handle, session_id, None);
                    }
                }
                Err(err) => set_hub_error(handle, format!("Invalid threads payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn create_workspace(handle: StoreHandle, req: CreateWorkspaceRequest) {
    spawn_local(async move {
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspaces/create", Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<HubWorkspaceDto>(&body) {
                Ok(ws) => {
                    let path = ws.workspace.clone();
                    handle.update(|state| {
                        state.hub.workspace_form.reset();
                        state.hub.workspace_form.open = false;
                        if matches!(state.modal, Some(ActiveModal::HubWorkspaceCreate)) {
                            state.modal = None;
                        }
                        state.hub.selected_workspace = Some(path.clone());
                        state.hub.session.session_id = None;
                        state.hub.session.threads.clear();
                        state.hub.session.events = None;
                        state.hub.session.provider.clear();
                        state.hub.session.model.clear();
                        state.hub.notice = Some(format!("Created workspace {path}"));
                    });
                    fetch_workspaces(handle);
                    refresh_workspace_scoped(handle);
                }
                Err(err) => set_hub_error(handle, format!("Invalid workspace response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn generate_instructions(handle: StoreHandle, req: GenerateInstructionsRequest) {
    handle.update(|state| {
        state.hub.workspace_form.generating = true;
        state.hub.workspace_form.generation_error = None;
    });
    spawn_local(async move {
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspaces/instructions", Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<GenerateInstructionsResponse>(&body) {
                Ok(resp) => {
                    handle.update(|state| {
                        state.hub.workspace_form.generating = false;
                        state
                            .hub
                            .workspace_form
                            .orchestrator_instructions
                            .replace_text(resp.instructions);
                    });
                }
                Err(err) => handle.update(|state| {
                    state.hub.workspace_form.generating = false;
                    state.hub.workspace_form.generation_error =
                        Some(format!("Invalid instructions response: {err}"));
                }),
            },
            Err(err) => handle.update(|state| {
                state.hub.workspace_form.generating = false;
                state.hub.workspace_form.generation_error = Some(err);
            }),
        }
    });
}

pub(super) fn workspace_lifecycle(handle: StoreHandle, action: &'static str, workspace: String) {
    spawn_local(async move {
        let path = format!("/api/hub/workspaces/{action}");
        let payload = serde_json::to_string(&WorkspaceLifecycleRequest {
            workspace: workspace.clone(),
        })
        .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some(format!("{action} {workspace}"));
                });
                fetch_workspaces(handle);
                refresh_workspace_scoped(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn delete_workspace(handle: StoreHandle, workspace: String) {
    spawn_local(async move {
        let payload = serde_json::to_string(&WorkspaceLifecycleRequest {
            workspace: workspace.clone(),
        })
        .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspaces/delete", Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    if state.hub.selected_workspace.as_deref() == Some(workspace.as_str()) {
                        state.hub.selected_workspace = None;
                        state.hub.session.session_id = None;
                        state.hub.session.threads.clear();
                        state.hub.session.events = None;
                    }
                    state.hub.notice = Some(format!("Deleted workspace {workspace}"));
                });
                fetch_workspaces(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn trust_workspace(handle: StoreHandle, req: TrustWorkspaceRequest) {
    spawn_local(async move {
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspaces/trust", Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some("Updated workspace trust".to_owned());
                });
                fetch_workspaces(handle);
                if let Some(ws) = selected_workspace(handle) {
                    fetch_workspace_catalog(handle, ws);
                }
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn import_blueprint(handle: StoreHandle, workspace: String) {
    spawn_local(async move {
        let payload = serde_json::to_string(&ImportBlueprintRequest { workspace })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request(
            "POST",
            "/api/hub/workspaces/import-blueprint",
            Some(&payload),
        )
        .await
        {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some("Imported .meerai/hub.yml blueprint".to_owned());
                });
                fetch_workspaces(handle);
                refresh_workspace_scoped(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_agents(handle: StoreHandle, workspace: Option<String>) {
    spawn_local(async move {
        let path = match workspace {
            Some(ws) => format!("/api/hub/agents?workspace={}", encode_query_component(&ws)),
            None => "/api/hub/agents".to_owned(),
        };
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<Vec<HubAgentDto>>(&body) {
                Ok(list) => handle.update(|state| apply_hub_agents(state, list)),
                Err(err) => set_hub_error(handle, format!("Invalid agents payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_worker_templates(handle: StoreHandle) {
    spawn_local(async move {
        if let Ok(body) = session_request("GET", "/api/hub/worker-templates", None).await
            && let Ok(list) = serde_json::from_str::<Vec<WorkerTemplateDto>>(&body)
        {
            handle.update(|state| apply_hub_worker_templates(state, list));
        }
    });
}

pub(super) fn seed_starter_workers(handle: StoreHandle, workspace: String) {
    spawn_local(async move {
        let ws = Some(workspace.clone());
        let payload = serde_json::to_string(&SeedStarterWorkersRequest { workspace })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspaces/seed-workers", Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<SeedStarterWorkersResponse>(&body) {
                Ok(resp) => {
                    let count = resp.created.len();
                    handle.update(|state| {
                        state.hub.notice = Some(if count == 0 {
                            "All starter workers already exist in this workspace".to_owned()
                        } else if count == 1 {
                            "Added 1 starter worker".to_owned()
                        } else {
                            format!("Added {count} starter workers")
                        });
                    });
                    fetch_agents(handle, ws);
                    fetch_workspaces(handle);
                }
                Err(err) => set_hub_error(handle, format!("Invalid seed response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn create_agent(handle: StoreHandle, req: CreateAgentRequest) {
    spawn_local(async move {
        let ws = Some(req.workspace.clone());
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/agents", Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    close_hub_agent_form(state);
                    state.hub.notice = Some("Saved Hub agent".to_owned());
                });
                fetch_agents(handle, ws);
                fetch_workspaces(handle);
            }
            Err(err) => handle.update(|state| {
                state.hub.agent_form.error = Some(err.clone());
                state.hub.error = Some(err);
            }),
        }
    });
}

pub(super) fn update_agent(handle: StoreHandle, agent_id: String, req: UpdateAgentRequest) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/agents/{agent_id}/update");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    close_hub_agent_form(state);
                    state.hub.notice = Some("Updated Hub agent".to_owned());
                });
                fetch_agents(handle, ws);
                fetch_workspaces(handle);
            }
            Err(err) => handle.update(|state| {
                state.hub.agent_form.error = Some(err.clone());
                state.hub.error = Some(err);
            }),
        }
    });
}

pub(super) fn agent_action(handle: StoreHandle, agent_id: String, action: &'static str) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/agents/{agent_id}/{action}");
        match session_request("POST", &path, None).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.confirm = None;
                    state.hub.notice = Some(format!("Agent {action} succeeded"));
                });
                fetch_agents(handle, ws);
                fetch_workspaces(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn run_agent(
    handle: StoreHandle,
    agent_id: String,
    prompt: String,
    switch_to_chat: bool,
    new_thread: bool,
) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/agents/{agent_id}/run");
        let payload = serde_json::to_string(&RunNowRequest { prompt, new_thread })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<RunStartedResponse>(&body) {
                Ok(resp) => {
                    let sid = resp.session_id.clone();
                    handle.update(|state| {
                        state.hub.run_prompt_form = None;
                        state.hub.session.sending = false;
                        if switch_to_chat {
                            state.hub.session.session_id = Some(sid.clone());
                        }
                    });
                    fetch_runs(handle, ws, None);
                    fetch_session_events(handle, sid, None);
                }
                Err(err) => set_hub_error(handle, format!("Invalid run response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_tasks(handle: StoreHandle, workspace: Option<String>) {
    spawn_local(async move {
        let path = match workspace {
            Some(ws) => format!("/api/hub/tasks?workspace={}", encode_query_component(&ws)),
            None => "/api/hub/tasks".to_owned(),
        };
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<Vec<HubTaskDto>>(&body) {
                Ok(list) => handle.update(|state| apply_hub_tasks(state, list)),
                Err(err) => set_hub_error(handle, format!("Invalid tasks payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn upsert_task(handle: StoreHandle, req: UpsertTaskRequest) {
    spawn_local(async move {
        let ws = Some(req.workspace.clone());
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/tasks", Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.task_form.open = false;
                    state.hub.notice = Some("Saved Hub task".to_owned());
                });
                fetch_tasks(handle, ws);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_runs(handle: StoreHandle, workspace: Option<String>, agent_id: Option<String>) {
    spawn_local(async move {
        let mut query = Vec::new();
        if let Some(ws) = workspace {
            query.push(format!("workspace={}", encode_query_component(&ws)));
        }
        if let Some(id) = agent_id {
            query.push(format!("agent_id={}", encode_query_component(&id)));
        }
        let path = if query.is_empty() {
            "/api/hub/runs".to_owned()
        } else {
            format!("/api/hub/runs?{}", query.join("&"))
        };
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<Vec<HubRunDto>>(&body) {
                Ok(list) => handle.update(|state| apply_hub_runs(state, list)),
                Err(err) => set_hub_error(handle, format!("Invalid runs payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn stop_run(handle: StoreHandle, run_id: String) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/runs/{run_id}/stop");
        match session_request("POST", &path, None).await {
            Ok(_) => fetch_runs(handle, ws, None),
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn amend_run(handle: StoreHandle, run_id: String, req: AmendRunRequest) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/runs/{run_id}/amend");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.run_prompt_form = None;
                    state.hub.notice = Some("Amended running job".to_owned());
                });
                fetch_runs(handle, ws, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn edit_queued_run(handle: StoreHandle, run_id: String, prompt: String) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/runs/{run_id}/queued-prompt");
        let payload = serde_json::to_string(&EditQueuedRunRequest { prompt })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.run_prompt_form = None;
                    state.hub.notice = Some("Queued message updated".to_owned());
                });
                fetch_runs(handle, ws, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn steer_queued_run(handle: StoreHandle, run_id: String) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/runs/{run_id}/steer-queued");
        match session_request("POST", &path, None).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice =
                        Some("Steered queued message into the running turn".to_owned());
                });
                fetch_runs(handle, ws, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn continue_run(handle: StoreHandle, run_id: String, req: ContinueRunRequest) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/runs/{run_id}/continue");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<RunStartedResponse>(&body) {
                Ok(resp) => {
                    let sid = resp.session_id;
                    handle.update(|state| {
                        state.hub.run_prompt_form = None;
                        state.hub.notice = Some("Started follow-up run".to_owned());
                    });
                    fetch_runs(handle, ws, None);
                    fetch_session_events(handle, sid, None);
                }
                Err(err) => set_hub_error(handle, format!("Invalid continue response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_session_events(handle: StoreHandle, session_id: String, before: Option<usize>) {
    spawn_local(async move {
        let path = match before {
            Some(pos) => format!("/api/hub/sessions/{session_id}/events?before={pos}"),
            None => format!("/api/hub/sessions/{session_id}/events"),
        };
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<HubSessionEventsResponse>(&body) {
                Ok(resp) => {
                    let near_bottom_before =
                        before.is_none() && crate::store::is_scroll_near_bottom("hub-messages", 80);
                    let mut was_empty = false;
                    handle.update(|state| {
                        was_empty = state.hub.session.events.is_none();
                        apply_hub_session_events(state, resp);
                    });
                    if before.is_none() {
                        if was_empty || near_bottom_before {
                            handle.effect(crate::text::UiEffect::ScrollToBottom(
                                "hub-messages".to_owned(),
                            ));
                        } else {
                            handle.effect(crate::text::UiEffect::SyncJumpLatest(
                                "hub-messages".to_owned(),
                            ));
                        }
                    }
                }
                Err(err) => set_hub_error(handle, format!("Invalid session events: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn submit_prompt(handle: StoreHandle, session_id: String, prompt: String) {
    spawn_local(async move {
        let path = format!("/api/hub/sessions/{session_id}/prompt");
        let payload = serde_json::to_string(&SubmitPromptRequest { prompt })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| state.hub.session.sending = false);
                fetch_session_events(handle, session_id, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn cancel_thread(handle: StoreHandle, session_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/sessions/{session_id}/cancel");
        match session_request("POST", &path, None).await {
            Ok(_) => {
                fetch_session_events(handle, session_id, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn set_session_model(
    handle: StoreHandle,
    session_id: String,
    provider: String,
    model: String,
    effort: Option<meerai_web_protocol::EffortDto>,
    temperature: Option<f32>,
) {
    spawn_local(async move {
        let path = format!("/api/hub/sessions/{session_id}/model");
        let payload = serde_json::to_string(&SetHubSessionModelRequest {
            provider,
            model,
            effort,
            temperature,
        })
        .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some("Switched Hub thread model".to_owned());
                });
                fetch_session_events(handle, session_id, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn set_session_sampling(
    handle: StoreHandle,
    session_id: String,
    effort: Option<meerai_web_protocol::EffortDto>,
    temperature: Option<f32>,
) {
    spawn_local(async move {
        let path = format!("/api/hub/sessions/{session_id}/sampling");
        let payload = serde_json::to_string(&SetSamplingRequest {
            effort,
            temperature,
        })
        .unwrap_or_else(|_| "{}".to_owned());
        if let Err(err) = session_request("POST", &path, Some(&payload)).await {
            let agent_id = handle.with(|state| {
                state
                    .hub
                    .session
                    .threads
                    .iter()
                    .find(|thread| thread.session_id == session_id)
                    .map(|thread| thread.agent_id.clone())
            });
            set_hub_error(handle, err);
            if let Some(agent_id) = agent_id {
                fetch_agent_threads(handle, agent_id);
            }
        }
    });
}

pub(super) fn set_session_mode(handle: StoreHandle, session_id: String, mode: ApprovalModeDto) {
    spawn_local(async move {
        let path = format!("/api/hub/sessions/{session_id}/mode");
        let payload = serde_json::to_string(&SetHubSessionModeRequest { mode })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some("Updated Hub thread approval mode".to_owned());
                });
                fetch_session_events(handle, session_id, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn compact_session(handle: StoreHandle, session_id: String, focus: Option<String>) {
    spawn_local(async move {
        let path = format!("/api/hub/sessions/{session_id}/compact");
        let payload = serde_json::to_string(&CompactSessionRequest { focus })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some("Compacted Hub session".to_owned());
                });
                fetch_session_events(handle, session_id, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn rewind_session(handle: StoreHandle, session_id: String, req: RewindSessionRequest) {
    spawn_local(async move {
        let path = format!("/api/hub/sessions/{session_id}/rewind");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| state.hub.notice = Some("Rewound Hub session".to_owned()));
                fetch_session_events(handle, session_id, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_triggers(handle: StoreHandle, workspace: Option<String>) {
    spawn_local(async move {
        let path = match workspace {
            Some(ws) => format!(
                "/api/hub/triggers?workspace={}",
                encode_query_component(&ws)
            ),
            None => "/api/hub/triggers".to_owned(),
        };
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<Vec<HubTriggerDto>>(&body) {
                Ok(list) => handle.update(|state| apply_hub_triggers(state, list)),
                Err(err) => set_hub_error(handle, format!("Invalid triggers payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn create_trigger(handle: StoreHandle, req: CreateTriggerRequest) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/triggers", Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<TriggerCreatedResponse>(&body) {
                Ok(created) => {
                    handle.update(|state| apply_hub_trigger_created(state, created));
                    fetch_triggers(handle, ws);
                }
                Err(err) => set_hub_error(handle, format!("Invalid trigger response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn toggle_trigger(handle: StoreHandle, trigger_id: String, enabled: bool) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/triggers/{trigger_id}/toggle");
        let payload = serde_json::to_string(&ToggleTriggerRequest { enabled })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => fetch_triggers(handle, ws),
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn delete_thread(handle: StoreHandle, session_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/sessions/{session_id}");
        match session_request("DELETE", &path, None).await {
            Ok(_) => {
                handle.update(|state| {
                    if state.hub.session.session_id.as_deref() == Some(session_id.as_str()) {
                        state.hub.session.session_id = None;
                        state.hub.session.events = None;
                        state.hub.session.version = state.hub.session.version.wrapping_add(1);
                    }
                    state
                        .hub
                        .session
                        .threads
                        .retain(|t| t.session_id != session_id);
                    state.hub.notice = Some("Deleted Hub thread".to_owned());
                });
                refresh_workspace_scoped(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn delete_run(handle: StoreHandle, run_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/runs/{run_id}");
        match session_request("DELETE", &path, None).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.runs.retain(|r| r.id != run_id);
                    state.hub.notice = Some("Cleared run".to_owned());
                });
                fetch_workspaces(handle);
                refresh_workspace_scoped(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn delete_task(handle: StoreHandle, task_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/tasks/{task_id}");
        match session_request("DELETE", &path, None).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.tasks.retain(|t| t.id != task_id);
                    state.hub.notice = Some("Deleted task".to_owned());
                });
                refresh_workspace_scoped(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn delete_trigger(handle: StoreHandle, trigger_id: String) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/triggers/{trigger_id}/delete");
        match session_request("POST", &path, None).await {
            Ok(_) => {
                handle.update(|state| state.hub.confirm = None);
                fetch_triggers(handle, ws);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn rotate_trigger_token(handle: StoreHandle, trigger_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/triggers/{trigger_id}/rotate-token");
        match session_request("POST", &path, None).await {
            Ok(body) => match serde_json::from_str::<WebhookTokenResponse>(&body) {
                Ok(resp) => handle.update(|state| apply_hub_webhook_token(state, resp)),
                Err(err) => set_hub_error(handle, format!("Invalid token response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn revoke_trigger_token(handle: StoreHandle, trigger_id: String) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/triggers/{trigger_id}/revoke-token");
        match session_request("POST", &path, None).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.latest_webhook_secret = None;
                    state.hub.notice = Some("Revoked webhook token".to_owned());
                });
                fetch_triggers(handle, ws);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_inbox(handle: StoreHandle, workspace: Option<String>) {
    spawn_local(async move {
        let path = match workspace {
            Some(ws) => format!("/api/hub/inbox?workspace={}", encode_query_component(&ws)),
            None => "/api/hub/inbox".to_owned(),
        };
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<Vec<InboxItemDto>>(&body) {
                Ok(list) => handle.update(|state| apply_hub_inbox(state, list)),
                Err(err) => set_hub_error(handle, format!("Invalid inbox payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_permission_requests(handle: StoreHandle, workspace: Option<String>) {
    spawn_local(async move {
        let path = match workspace {
            Some(ws) => format!(
                "/api/hub/permission-requests?workspace={}",
                encode_query_component(&ws)
            ),
            None => "/api/hub/permission-requests".to_owned(),
        };
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<Vec<HubPermissionRequestDto>>(&body) {
                Ok(list) => handle.update(|state| apply_hub_permission_requests(state, list)),
                Err(err) => set_hub_error(
                    handle,
                    format!("Invalid permission requests payload: {err}"),
                ),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn decide_permission_request(
    handle: StoreHandle,
    request_id: String,
    req: DecidePermissionRequest,
) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/permission-requests/{request_id}/decide");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.perm_decision_notes.remove(&request_id);
                    state.hub.notice = Some(if req.approve {
                        "Approved permission request".to_owned()
                    } else {
                        "Denied permission request".to_owned()
                    });
                });
                fetch_permission_requests(handle, ws.clone());
                fetch_agents(handle, ws.clone());
                fetch_runs(handle, ws, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_env_requests(handle: StoreHandle, workspace: Option<String>) {
    spawn_local(async move {
        let path = match workspace {
            Some(ws) => format!(
                "/api/hub/env-requests?workspace={}",
                encode_query_component(&ws)
            ),
            None => "/api/hub/env-requests".to_owned(),
        };
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<Vec<HubEnvRequestDto>>(&body) {
                Ok(list) => handle.update(|state| apply_hub_env_requests(state, list)),
                Err(err) => set_hub_error(handle, format!("Invalid env requests payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn set_workspace_env(handle: StoreHandle, req: SetWorkspaceEnvRequest) {
    spawn_local(async move {
        handle.update(|state| {
            state.hub.settings.env_form.busy = true;
            state.hub.settings.env_form.error = None;
        });
        let ws = req.workspace.clone();
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspaces/env/set", Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<WorkspaceEnvEntryDto>(&body) {
                Ok(entry) => {
                    handle.update(|state| {
                        state.hub.settings.env_form = Default::default();
                        state.hub.notice = Some(format!("Saved env {}", entry.key));
                    });
                    fetch_workspace_catalog(handle, ws.clone());
                    fetch_env_requests(handle, Some(ws.clone()));
                    fetch_agents(handle, Some(ws));
                }
                Err(err) => handle.update(|state| {
                    state.hub.settings.env_form.busy = false;
                    state.hub.settings.env_form.error =
                        Some(format!("Invalid env response: {err}"));
                }),
            },
            Err(err) => handle.update(|state| {
                state.hub.settings.env_form.busy = false;
                state.hub.settings.env_form.error = Some(err);
            }),
        }
    });
}

pub(super) fn delete_workspace_env(handle: StoreHandle, req: DeleteWorkspaceEnvRequest) {
    spawn_local(async move {
        let ws = req.workspace.clone();
        let key = req.key.clone();
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspaces/env/delete", Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some(format!("Deleted env {key}"));
                });
                fetch_workspace_catalog(handle, ws);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn provide_env_request(
    handle: StoreHandle,
    request_id: String,
    req: ProvideHubEnvRequest,
) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/env-requests/{request_id}/provide");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.env_prompt_values.remove(&request_id);
                    state.hub.env_prompt_secrets.remove(&request_id);
                    state.hub.env_prompt_notes.remove(&request_id);
                    state.hub.notice = Some("Saved and approved env request".to_owned());
                });
                fetch_env_requests(handle, ws.clone());
                if let Some(w) = ws.clone() {
                    fetch_workspace_catalog(handle, w);
                }
                fetch_agents(handle, ws.clone());
                fetch_runs(handle, ws, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn decide_env_request(
    handle: StoreHandle,
    request_id: String,
    req: DecideHubEnvRequest,
) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/env-requests/{request_id}/decide");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.env_prompt_values.remove(&request_id);
                    state.hub.env_prompt_secrets.remove(&request_id);
                    state.hub.env_prompt_notes.remove(&request_id);
                    state.hub.notice = Some(if req.approve {
                        "Approved env access request".to_owned()
                    } else {
                        "Denied env request".to_owned()
                    });
                });
                fetch_env_requests(handle, ws.clone());
                fetch_agents(handle, ws.clone());
                fetch_runs(handle, ws, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn decide_approval(
    handle: StoreHandle,
    session_id: String,
    request_id: String,
    req: DecideApprovalRequest,
) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/inbox/{session_id}/approvals/{request_id}");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.inbox_decline_reasons.remove(&request_id);
                });
                fetch_inbox(handle, ws.clone());
                fetch_runs(handle, ws, None);
                fetch_session_events(handle, session_id, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn answer_question(
    handle: StoreHandle,
    session_id: String,
    request_id: String,
    req: AnswerQuestionRequest,
) {
    spawn_local(async move {
        let ws = selected_workspace(handle);
        let path = format!("/api/hub/inbox/{session_id}/questions/{request_id}");
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.inbox_question_selected.remove(&request_id);
                    state.hub.inbox_question_custom.remove(&request_id);
                });
                fetch_inbox(handle, ws.clone());
                fetch_runs(handle, ws, None);
                fetch_session_events(handle, session_id, None);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_links(handle: StoreHandle) {
    spawn_local(async move {
        match session_request("GET", "/api/hub/workspace-links", None).await {
            Ok(body) => match serde_json::from_str::<Vec<HubWorkspaceLinkDto>>(&body) {
                Ok(list) => handle.update(|state| apply_hub_links(state, list)),
                Err(err) => set_hub_error(handle, format!("Invalid links payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn upsert_link(handle: StoreHandle, req: WorkspaceLinkRequest) {
    spawn_local(async move {
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspace-links", Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.link_form.open = false;
                    state.hub.link_form.to_workspace.replace_text(String::new());
                });
                fetch_links(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn delete_link(handle: StoreHandle, req: DeleteWorkspaceLinkRequest) {
    spawn_local(async move {
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspace-links/delete", Some(&payload)).await {
            Ok(_) => fetch_links(handle),
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_notifications(handle: StoreHandle) {
    spawn_local(async move {
        if let Ok(body) = session_request("GET", "/api/hub/notifications", None).await
            && let Ok(list) = serde_json::from_str::<Vec<HubNotificationDto>>(&body)
        {
            handle.update(|state| apply_hub_notifications(state, list));
        }
    });
}

pub(super) fn ack_notification(handle: StoreHandle, notif_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/notifications/{notif_id}/ack");
        match session_request("POST", &path, None).await {
            Ok(_) => handle.update(|state| apply_hub_notification_acked(state, &notif_id)),
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn ack_all_notifications(handle: StoreHandle, workspace: Option<String>) {
    spawn_local(async move {
        let payload = serde_json::to_string(&AckAllNotificationsRequest {
            workspace: workspace.clone(),
        })
        .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/notifications/ack-all", Some(&payload)).await {
            Ok(_) => handle.update(|state| {
                apply_hub_notifications_acked(state, workspace.as_deref());
            }),
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn dismiss_notification(handle: StoreHandle, notif_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/notifications/{notif_id}");
        match session_request("DELETE", &path, None).await {
            Ok(_) => handle.update(|state| apply_hub_notification_dismissed(state, &notif_id)),
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn clear_notifications(
    handle: StoreHandle,
    workspace: Option<String>,
    only_acknowledged: bool,
) {
    spawn_local(async move {
        let payload = serde_json::to_string(&ClearNotificationsRequest {
            workspace: workspace.clone(),
            only_acknowledged,
        })
        .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/notifications/clear", Some(&payload)).await {
            Ok(_) => handle.update(|state| {
                apply_hub_notifications_cleared(state, workspace.as_deref(), only_acknowledged);
            }),
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_providers(handle: StoreHandle) {
    spawn_local(async move {
        match session_request("GET", "/api/hub/providers", None).await {
            Ok(body) => match serde_json::from_str::<ProvidersResponse>(&body) {
                Ok(providers) => handle.update(|state| apply_hub_providers(state, providers)),
                Err(err) => set_hub_error(handle, format!("Invalid Hub providers payload: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn set_api_key(handle: StoreHandle, provider_id: String, api_key: String) {
    spawn_local(async move {
        let path = format!("/api/hub/providers/{provider_id}/api-key");
        let payload = serde_json::to_string(&SetApiKeyRequest { api_key })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.provider_form.api_key.replace_text(String::new());
                    state.hub.notice = Some(format!("Saved Hub credential for {provider_id}"));
                });
                fetch_providers(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn delete_credential(handle: StoreHandle, provider_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/providers/{provider_id}/credential");
        match session_request("DELETE", &path, None).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some(format!("Removed Hub credential for {provider_id}"));
                });
                fetch_providers(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn set_base_url(handle: StoreHandle, provider_id: String, base_url: Option<String>) {
    spawn_local(async move {
        let path = format!("/api/hub/providers/{provider_id}/base-url");
        let payload = serde_json::to_string(&SetProviderBaseUrlRequest { base_url })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.notice = Some(format!("Saved Hub base URL for {provider_id}"));
                });
                fetch_providers(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn start_chatgpt_login(handle: StoreHandle, provider_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/providers/{provider_id}/chatgpt/start");
        match session_request("POST", &path, None).await {
            Ok(body) => match serde_json::from_str::<ChatGptLoginStartResponse>(&body) {
                Ok(started) => {
                    let url = started.url.clone();
                    handle.update_with_effects(|state, tx| {
                        state.hub.provider_form.chatgpt_attempt = Some(started);
                        state
                            .hub
                            .provider_form
                            .chatgpt_paste
                            .replace_text(String::new());
                        tx.open_url(&url);
                    });
                }
                Err(err) => set_hub_error(handle, format!("Invalid OAuth start response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn paste_chatgpt_login(
    handle: StoreHandle,
    provider_id: String,
    attempt_id: String,
    input: String,
) {
    spawn_local(async move {
        let path = format!("/api/hub/providers/{provider_id}/chatgpt/{attempt_id}/paste");
        let payload = serde_json::to_string(&ChatGptLoginPasteRequest { input })
            .unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", &path, Some(&payload)).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.provider_form.chatgpt_attempt = None;
                    state
                        .hub
                        .provider_form
                        .chatgpt_paste
                        .replace_text(String::new());
                    state.hub.notice =
                        Some(format!("Submitted Hub OAuth callback for {provider_id}"));
                });
                fetch_providers(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn cancel_chatgpt_login(handle: StoreHandle, provider_id: String, attempt_id: String) {
    spawn_local(async move {
        let path = format!("/api/hub/providers/{provider_id}/chatgpt/{attempt_id}/cancel");
        match session_request("POST", &path, None).await {
            Ok(_) => handle.update(|state| {
                state.hub.provider_form.chatgpt_attempt = None;
                state
                    .hub
                    .provider_form
                    .chatgpt_paste
                    .replace_text(String::new());
            }),
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn reset_vault(handle: StoreHandle) {
    spawn_local(async move {
        match session_request("POST", "/api/hub/vault/reset", None).await {
            Ok(_) => {
                handle.update(|state| {
                    state.hub.provider_form.vault_reset_open = false;
                    state
                        .hub
                        .provider_form
                        .vault_reset_confirm
                        .replace_text(String::new());
                    state.hub.notice = Some("Reset Hub credential vault".to_owned());
                });
                fetch_providers(handle);
            }
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn copy_providers_from_agent(handle: StoreHandle) {
    spawn_local(async move {
        match session_request("POST", "/api/hub/providers/copy-from-agent", None).await {
            Ok(body) => match serde_json::from_str::<CopyProvidersFromAgentResponse>(&body) {
                Ok(resp) => {
                    handle.update(|state| {
                        state.hub.notice = Some(if resp.copied == 0 {
                            format!(
                                "No new provider keys to copy ({} already set in Hub vault)",
                                resp.skipped
                            )
                        } else {
                            format!(
                                "Copied {} provider credential(s) from Agent vault ({} skipped)",
                                resp.copied, resp.skipped
                            )
                        });
                    });
                    fetch_providers(handle);
                }
                Err(err) => set_hub_error(handle, format!("Invalid copy response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn fetch_workspace_catalog(handle: StoreHandle, workspace: String) {
    handle.update(|state| state.hub.workspace_catalog_loading = true);
    spawn_local(async move {
        let path = format!(
            "/api/hub/workspaces/catalog?workspace={}",
            encode_query_component(&workspace)
        );
        match session_request("GET", &path, None).await {
            Ok(body) => match serde_json::from_str::<WorkspaceCatalogDto>(&body) {
                Ok(catalog) => {
                    handle.update(|state| apply_workspace_catalog(state, catalog));
                    fetch_workspaces(handle);
                }
                Err(err) => {
                    handle.update(|state| state.hub.workspace_catalog_loading = false);
                    set_hub_error(handle, format!("Invalid workspace catalog: {err}"));
                }
            },
            Err(err) => {
                handle.update(|state| state.hub.workspace_catalog_loading = false);
                set_hub_error(handle, err);
            }
        }
    });
}

enum CatalogPostTarget {
    None,
    CloseMcpForm,
    CloseMcpAuth,
    CloseSubagentForm,
    CloseToolForm,
    ClearDirInput,
    ModelsSaved,
    BudgetSaved,
    NetworkSaved,
    TelegramSaved,
}

fn reset_catalog_post_error(
    state: &mut crate::state::AppState,
    workspace: &str,
    target: CatalogPostTarget,
    err: &str,
) {
    if state
        .hub
        .selected_workspace
        .as_deref()
        .is_some_and(|sel| sel != workspace)
    {
        return;
    }
    match target {
        CatalogPostTarget::CloseMcpForm => {
            state.hub.settings.mcp_form.busy = false;
            state.hub.settings.mcp_form.error = Some(err.to_owned());
        }
        CatalogPostTarget::CloseMcpAuth => {
            if let Some(panel) = state.hub.settings.mcp_auth.as_mut() {
                panel.busy = false;
                panel.error = Some(err.to_owned());
            }
        }
        CatalogPostTarget::CloseSubagentForm => {
            state.hub.settings.subagent_form.busy = false;
            state.hub.settings.subagent_form.error = Some(err.to_owned());
        }
        CatalogPostTarget::CloseToolForm => {
            state.hub.settings.tool_form.busy = false;
            state.hub.settings.tool_form.error = Some(err.to_owned());
        }
        CatalogPostTarget::ModelsSaved => {
            state.hub.settings.models_form.busy = false;
            state.hub.settings.models_form.error = Some(err.to_owned());
        }
        CatalogPostTarget::BudgetSaved => {
            state.hub.settings.budget_form.busy = false;
            state.hub.settings.budget_form.error = Some(err.to_owned());
        }
        CatalogPostTarget::NetworkSaved => {
            state.hub.settings.network_form.busy = false;
            state.hub.settings.network_form.error = Some(err.to_owned());
        }
        CatalogPostTarget::TelegramSaved => {
            state.hub.settings.telegram_form.busy = false;
            state.hub.settings.telegram_form.error = Some(err.to_owned());
        }
        CatalogPostTarget::None | CatalogPostTarget::ClearDirInput => {}
    }
}

fn post_workspace_catalog(
    handle: StoreHandle,
    workspace: String,
    path: &'static str,
    payload: String,
    notice: &'static str,
    target: CatalogPostTarget,
) {
    spawn_local(async move {
        match session_request("POST", path, Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<WorkspaceCatalogDto>(&body) {
                Ok(catalog) => {
                    let catalog_ws = catalog.workspace.clone();
                    handle.update(|state| {
                        apply_workspace_catalog(state, catalog);
                        if state
                            .hub
                            .selected_workspace
                            .as_deref()
                            .is_none_or(|sel| sel == catalog_ws.as_str())
                        {
                            match target {
                                CatalogPostTarget::None => {}
                                CatalogPostTarget::CloseMcpForm => {
                                    state.hub.settings.mcp_form = Default::default();
                                }
                                CatalogPostTarget::CloseMcpAuth => {
                                    state.hub.settings.mcp_auth = None;
                                }
                                CatalogPostTarget::CloseSubagentForm => {
                                    state.hub.settings.subagent_form = Default::default();
                                }
                                CatalogPostTarget::CloseToolForm => {
                                    state.hub.settings.tool_form = Default::default();
                                }
                                CatalogPostTarget::ClearDirInput => {
                                    state.hub.settings.dir_path_input.replace_text("");
                                }
                                CatalogPostTarget::ModelsSaved => {
                                    state.hub.settings.models_form.busy = false;
                                    state.hub.settings.models_form.error = None;
                                }
                                CatalogPostTarget::BudgetSaved => {
                                    state.hub.settings.budget_form.busy = false;
                                    state.hub.settings.budget_form.error = None;
                                }
                                CatalogPostTarget::NetworkSaved => {
                                    state.hub.settings.network_form.busy = false;
                                    state.hub.settings.network_form.error = None;
                                }
                                CatalogPostTarget::TelegramSaved => {
                                    state.hub.settings.telegram_form.busy = false;
                                    state.hub.settings.telegram_form.error = None;
                                    state.hub.settings.telegram_form.bot_token.replace_text("");
                                    state.hub.settings.telegram_form.test_result = None;
                                }
                            }
                        }
                        state.hub.notice = Some(notice.to_owned());
                    });
                }
                Err(err) => {
                    let msg = format!("Invalid workspace catalog: {err}");
                    handle.update(|state| {
                        reset_catalog_post_error(state, &workspace, target, &msg);
                    });
                    set_hub_error(handle, msg);
                }
            },
            Err(err) => {
                handle.update(|state| {
                    reset_catalog_post_error(state, &workspace, target, &err);
                });
                set_hub_error(handle, err);
            }
        }
    });
}

pub(super) fn upsert_workspace_mcp(handle: StoreHandle, req: UpsertWorkspaceMcpRequest) {
    handle.update(|state| {
        state.hub.settings.mcp_form.busy = true;
        state.hub.settings.mcp_form.error = None;
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/mcp/upsert",
        payload,
        "Saved workspace MCP server",
        CatalogPostTarget::CloseMcpForm,
    );
}

pub(super) fn toggle_workspace_mcp(handle: StoreHandle, req: ToggleWorkspaceMcpRequest) {
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/mcp/toggle",
        payload,
        "Updated MCP server status",
        CatalogPostTarget::None,
    );
}

pub(super) fn delete_workspace_mcp(handle: StoreHandle, req: DeleteWorkspaceMcpRequest) {
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/mcp/delete",
        payload,
        "Removed MCP server",
        CatalogPostTarget::None,
    );
}

pub(super) fn start_workspace_mcp_oauth(handle: StoreHandle, req: StartWorkspaceMcpAuthRequest) {
    handle.update(|state| {
        if let Some(panel) = state.hub.settings.mcp_auth.as_mut() {
            panel.busy = true;
            panel.error = None;
        }
    });
    spawn_local(async move {
        let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
        match session_request("POST", "/api/hub/workspaces/mcp/auth/start", Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<StartWorkspaceMcpAuthResponse>(&body) {
                Ok(started) => {
                    let url = started.authorize_url.clone();
                    handle.update_with_effects(|state, tx| {
                        apply_mcp_oauth_started(state, started);
                        tx.open_url(&url);
                    });
                }
                Err(err) => {
                    set_hub_error(handle, format!("Invalid MCP OAuth start payload: {err}"))
                }
            },
            Err(err) => {
                handle.update(|state| {
                    if let Some(panel) = state.hub.settings.mcp_auth.as_mut() {
                        panel.busy = false;
                        panel.error = Some(err.clone());
                    }
                });
                set_hub_error(handle, err);
            }
        }
    });
}

pub(super) fn complete_workspace_mcp_oauth(
    handle: StoreHandle,
    req: CompleteWorkspaceMcpAuthRequest,
) {
    handle.update(|state| {
        if let Some(panel) = state.hub.settings.mcp_auth.as_mut() {
            panel.busy = true;
            panel.error = None;
        }
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/mcp/auth/complete",
        payload,
        "Completed MCP sign-in and stored token in SQLite vault",
        CatalogPostTarget::CloseMcpAuth,
    );
}

pub(super) fn save_workspace_mcp_credentials(
    handle: StoreHandle,
    req: SaveWorkspaceMcpCredentialsRequest,
) {
    handle.update(|state| {
        if let Some(panel) = state.hub.settings.mcp_auth.as_mut() {
            panel.busy = true;
            panel.error = None;
        }
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/mcp/auth/credentials",
        payload,
        "Saved MCP credentials in SQLite vault",
        CatalogPostTarget::CloseMcpAuth,
    );
}

pub(super) fn clear_workspace_mcp_credentials(
    handle: StoreHandle,
    req: ClearWorkspaceMcpAuthRequest,
) {
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/mcp/auth/clear",
        payload,
        "Cleared stored MCP credentials",
        CatalogPostTarget::CloseMcpAuth,
    );
}

pub(super) fn upsert_workspace_subagent(handle: StoreHandle, req: UpsertWorkspaceSubagentRequest) {
    handle.update(|state| {
        state.hub.settings.subagent_form.busy = true;
        state.hub.settings.subagent_form.error = None;
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/subagents/upsert",
        payload,
        "Saved workspace subagent",
        CatalogPostTarget::CloseSubagentForm,
    );
}

pub(super) fn toggle_workspace_subagent(handle: StoreHandle, req: ToggleWorkspaceSubagentRequest) {
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/subagents/toggle",
        payload,
        "Updated subagent status",
        CatalogPostTarget::None,
    );
}

pub(super) fn delete_workspace_subagent(handle: StoreHandle, req: DeleteWorkspaceSubagentRequest) {
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/subagents/delete",
        payload,
        "Deleted workspace subagent",
        CatalogPostTarget::None,
    );
}

pub(super) fn upsert_workspace_tool(handle: StoreHandle, req: UpsertWorkspaceToolRequest) {
    handle.update(|state| {
        state.hub.settings.tool_form.busy = true;
        state.hub.settings.tool_form.error = None;
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/tools/upsert",
        payload,
        "Saved workspace tool",
        CatalogPostTarget::CloseToolForm,
    );
}

pub(super) fn toggle_workspace_tool(handle: StoreHandle, req: ToggleWorkspaceToolRequest) {
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/tools/toggle",
        payload,
        "Updated tool status",
        CatalogPostTarget::None,
    );
}

pub(super) fn delete_workspace_tool(handle: StoreHandle, req: DeleteWorkspaceToolRequest) {
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/tools/delete",
        payload,
        "Deleted workspace tool",
        CatalogPostTarget::None,
    );
}

pub(super) fn update_workspace_dirs(handle: StoreHandle, req: UpdateWorkspaceDirsRequest) {
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/dirs",
        payload,
        "Updated external working directories",
        CatalogPostTarget::ClearDirInput,
    );
}

pub(super) fn update_workspace_models(handle: StoreHandle, req: UpdateWorkspaceModelsRequest) {
    handle.update(|state| {
        state.hub.settings.models_form.busy = true;
        state.hub.settings.models_form.error = None;
    });
    let workspace = req.workspace.clone();
    let apply_to_agents = req.apply_to_agents;
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/models",
        payload,
        if apply_to_agents {
            "Saved workspace default and applied to all agents"
        } else {
            "Saved workspace default provider and model"
        },
        CatalogPostTarget::ModelsSaved,
    );
}

pub(super) fn update_workspace_budget(handle: StoreHandle, req: UpdateWorkspaceBudgetRequest) {
    handle.update(|state| {
        state.hub.settings.budget_form.busy = true;
        state.hub.settings.budget_form.error = None;
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/budget",
        payload,
        "Saved workspace spend budget",
        CatalogPostTarget::BudgetSaved,
    );
}

pub(super) fn update_workspace_network(handle: StoreHandle, req: UpdateWorkspaceNetworkRequest) {
    handle.update(|state| {
        state.hub.settings.network_form.busy = true;
        state.hub.settings.network_form.error = None;
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/network",
        payload,
        "Saved workspace network sandbox policy",
        CatalogPostTarget::NetworkSaved,
    );
}

pub(super) fn save_workspace_telegram(handle: StoreHandle, req: SaveWorkspaceTelegramRequest) {
    handle.update(|state| {
        state.hub.settings.telegram_form.busy = true;
        state.hub.settings.telegram_form.error = None;
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/telegram/save",
        payload,
        "Saved Telegram bot configuration",
        CatalogPostTarget::TelegramSaved,
    );
}

pub(super) fn clear_workspace_telegram_token(
    handle: StoreHandle,
    req: ClearWorkspaceTelegramTokenRequest,
) {
    handle.update(|state| {
        state.hub.settings.telegram_form.busy = true;
        state.hub.settings.telegram_form.error = None;
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    post_workspace_catalog(
        handle,
        workspace,
        "/api/hub/workspaces/telegram/clear-token",
        payload,
        "Cleared stored Telegram bot token",
        CatalogPostTarget::TelegramSaved,
    );
}

pub(super) fn test_workspace_telegram(handle: StoreHandle, req: TestWorkspaceTelegramRequest) {
    handle.update(|state| {
        state.hub.settings.telegram_form.testing = true;
        state.hub.settings.telegram_form.test_result = None;
        state.hub.settings.telegram_form.error = None;
    });
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    spawn_local(async move {
        match session_request("POST", "/api/hub/workspaces/telegram/test", Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<TestWorkspaceTelegramResponse>(&body) {
                Ok(resp) => handle.update(|state| {
                    if state
                        .hub
                        .selected_workspace
                        .as_deref()
                        .is_some_and(|sel| sel != workspace.as_str())
                    {
                        return;
                    }
                    state.hub.settings.telegram_form.testing = false;
                    if resp.ok {
                        let name = resp
                            .bot_username
                            .as_deref()
                            .map(|u| format!("@{u}"))
                            .unwrap_or_else(|| "bot".to_owned());
                        state.hub.settings.telegram_form.test_result =
                            Some(format!("Connected to {name}"));
                    } else {
                        state.hub.settings.telegram_form.error = Some(
                            resp.error
                                .unwrap_or_else(|| "Telegram connection test failed".to_owned()),
                        );
                    }
                }),
                Err(err) => handle.update(|state| {
                    if state
                        .hub
                        .selected_workspace
                        .as_deref()
                        .is_some_and(|sel| sel != workspace.as_str())
                    {
                        return;
                    }
                    state.hub.settings.telegram_form.testing = false;
                    state.hub.settings.telegram_form.error =
                        Some(format!("Invalid Telegram test response: {err}"));
                }),
            },
            Err(err) => handle.update(|state| {
                if state
                    .hub
                    .selected_workspace
                    .as_deref()
                    .is_some_and(|sel| sel != workspace.as_str())
                {
                    return;
                }
                state.hub.settings.telegram_form.testing = false;
                state.hub.settings.telegram_form.error = Some(err);
            }),
        }
    });
}

pub(super) fn cleanup_workspace(handle: StoreHandle, req: CleanupWorkspaceRequest) {
    let scope = req.scope;
    let workspace = req.workspace.clone();
    let payload = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_owned());
    spawn_local(async move {
        match session_request("POST", "/api/hub/workspaces/cleanup", Some(&payload)).await {
            Ok(body) => match serde_json::from_str::<CleanupWorkspaceResponse>(&body) {
                Ok(resp) => {
                    handle.update(|state| {
                        let notice = match scope {
                            HubCleanupScope::IdleSessions => {
                                let n = resp.deleted_sessions;
                                let unit = if n == 1 { "session" } else { "sessions" };
                                format!("Deleted {n} idle {unit}.")
                            }
                            HubCleanupScope::FinishedRuns => {
                                let n = resp.deleted_runs;
                                let unit = if n == 1 { "run" } else { "runs" };
                                format!("Cleared {n} finished {unit}.")
                            }
                        };
                        state.hub.notice = Some(notice);
                        if scope == HubCleanupScope::IdleSessions
                            && state.hub.selected_workspace.as_deref() == Some(workspace.as_str())
                        {
                            let keep_open =
                                state.hub.session.session_id.as_deref().is_some_and(|sid| {
                                    state.hub.runs.iter().any(|r| {
                                        r.session_id == sid
                                            && matches!(
                                                r.state,
                                                HubRunState::Queued
                                                    | HubRunState::Running
                                                    | HubRunState::Parked
                                            )
                                    })
                                });
                            if !keep_open {
                                state.hub.session.session_id = None;
                                state.hub.session.events = None;
                            }
                            state.hub.session.threads.retain(|t| {
                                state.hub.runs.iter().any(|r| {
                                    r.session_id == t.session_id
                                        && matches!(
                                            r.state,
                                            HubRunState::Queued
                                                | HubRunState::Running
                                                | HubRunState::Parked
                                        )
                                })
                            });
                            state.hub.session.version = state.hub.session.version.wrapping_add(1);
                        }
                    });
                    refresh_workspace_scoped(handle);
                }
                Err(err) => set_hub_error(handle, format!("Invalid cleanup response: {err}")),
            },
            Err(err) => set_hub_error(handle, err),
        }
    });
}

pub(super) fn browse_dirs(handle: StoreHandle, path: Option<String>) {
    handle.update(|state| {
        if let Some(browser) = state.hub.dir_browser.as_mut() {
            browser.loading = true;
            browser.error = None;
        }
    });
    spawn_local(async move {
        let url = match path.map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()) {
            Some(p) => format!("/api/hub/fs/dirs?path={}", encode_query_component(&p)),
            None => "/api/hub/fs/dirs".to_owned(),
        };
        match session_request("GET", &url, None).await {
            Ok(body) => match serde_json::from_str::<BrowseDirectoriesResponse>(&body) {
                Ok(listing) => handle.update(|state| apply_dir_listing(state, listing)),
                Err(err) => handle.update(|state| {
                    apply_dir_browser_error(state, format!("Invalid directory listing: {err}"))
                }),
            },
            Err(err) => handle.update(|state| apply_dir_browser_error(state, err)),
        }
    });
}
