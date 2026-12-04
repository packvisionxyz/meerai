use crate::state::{ProviderModalReturn, SessionPanelAction};

#[cfg(target_arch = "wasm32")]
mod hub_wasm;
#[cfg(target_arch = "wasm32")]
mod wasm;

#[cfg(target_arch = "wasm32")]
use crate::store::StoreHandle;
use meerai_web_protocol::hub::{
    AmendRunRequest, AnswerQuestionRequest, CleanupWorkspaceRequest, ClearWorkspaceMcpAuthRequest,
    ClearWorkspaceTelegramTokenRequest, CompleteWorkspaceMcpAuthRequest, ContinueRunRequest,
    CreateAgentRequest, CreateTriggerRequest, CreateWorkspaceRequest, DecideApprovalRequest,
    DecidePermissionRequest, DeleteWorkspaceLinkRequest, DeleteWorkspaceMcpRequest,
    DeleteWorkspaceSubagentRequest, DeleteWorkspaceToolRequest, GenerateInstructionsRequest,
    RewindSessionRequest, SaveWorkspaceMcpCredentialsRequest, SaveWorkspaceTelegramRequest,
    StartWorkspaceMcpAuthRequest, TestWorkspaceTelegramRequest, ToggleWorkspaceMcpRequest,
    ToggleWorkspaceSubagentRequest, ToggleWorkspaceToolRequest, TrustWorkspaceRequest,
    UpdateAgentRequest, UpdateWorkspaceBudgetRequest, UpdateWorkspaceDirsRequest,
    UpdateWorkspaceModelsRequest, UpdateWorkspaceNetworkRequest, UpsertTaskRequest,
    UpsertWorkspaceMcpRequest, UpsertWorkspaceSubagentRequest, UpsertWorkspaceToolRequest,
    WorkspaceLinkRequest,
};
use meerai_web_protocol::{
    ApprovalDecisionDto, ApprovalModeDto, BackendKind, EffortDto, GrantScopeDto, RewindScopeDto,
    SearchModeDto, UpdateSettingsRequest,
};

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn request_body<'a>(method: &str, payload: Option<&'a str>) -> Option<&'a str> {
    match payload {
        Some(body) => Some(body),
        None if matches!(method, "POST" | "PUT" | "PATCH") => Some("{}"),
        None => None,
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn child_session_events_path(is_hub: bool, session_id: &str) -> String {
    if is_hub {
        format!("/api/hub/sessions/{session_id}/events")
    } else {
        format!("/api/sessions/{session_id}/events")
    }
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn parse_child_session_events(
    is_hub: bool,
    body: &str,
) -> Result<
    (
        Vec<meerai_web_protocol::TranscriptEntryDto>,
        Option<meerai_web_protocol::UsageDto>,
    ),
    String,
> {
    if is_hub {
        let resp = serde_json::from_str::<meerai_web_protocol::hub::HubSessionEventsResponse>(body)
            .map_err(|err| format!("Invalid events response: {err}"))?;
        Ok((resp.entries, None))
    } else {
        let resp = serde_json::from_str::<meerai_web_protocol::SessionEventsResponse>(body)
            .map_err(|err| format!("Invalid events response: {err}"))?;
        Ok((resp.entries, Some(resp.usage)))
    }
}

#[derive(Clone)]
pub struct TransportClient {
    #[cfg(target_arch = "wasm32")]
    inner: wasm::WasmTransport,
    #[cfg(not(target_arch = "wasm32"))]
    _phantom: (),
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static CURRENT: std::cell::RefCell<Option<TransportClient>> = const { std::cell::RefCell::new(None) };
}

pub fn current() -> Option<TransportClient> {
    #[cfg(target_arch = "wasm32")]
    {
        CURRENT.with(|current| current.borrow().clone())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

pub fn set_current(client: Option<TransportClient>) {
    #[cfg(target_arch = "wasm32")]
    CURRENT.with(|current| {
        *current.borrow_mut() = client;
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = client;
}

impl TransportClient {
    #[cfg(target_arch = "wasm32")]
    pub fn connect(store: StoreHandle) -> Self {
        Self {
            inner: wasm::WasmTransport::connect(store),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn connect() -> Self {
        Self { _phantom: () }
    }

    pub fn run_host_action(&self, command: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.run_host_action(command);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = command;
    }

    pub fn fetch_memories(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_memories();
    }

    pub fn fetch_routes(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_routes();
    }

    pub fn fetch_packs(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_packs();
    }

    pub fn fetch_definitions(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_definitions();
    }

    pub fn fetch_blob(&self, session_id: String, key: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_blob(session_id, key);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, key);
    }

    pub fn resync(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.resync();
    }

    pub fn submit_prompt(&self, session_id: String, prompt: String, display: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        self.inner.submit_prompt(session_id, prompt, display);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, prompt, display);
    }

    pub fn steer_prompt(&self, session_id: String, prompt: String, display: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        self.inner.steer_prompt(session_id, prompt, display);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, prompt, display);
    }

    pub fn cancel_turn(&self, session_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .post_empty(format!("/api/sessions/{session_id}/cancel"));
        #[cfg(not(target_arch = "wasm32"))]
        let _ = session_id;
    }

    pub fn compact_session(&self, session_id: String, focus: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        self.inner.compact_session(session_id, focus);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, focus);
    }

    pub fn reset_session(&self, session_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .post_empty(format!("/api/sessions/{session_id}/reset"));
        #[cfg(not(target_arch = "wasm32"))]
        let _ = session_id;
    }

    pub fn create_session(&self, backend: Option<BackendKind>) {
        #[cfg(not(target_arch = "wasm32"))]
        let _ = backend;
        #[cfg(target_arch = "wasm32")]
        self.inner.create_session(backend, None);
    }

    pub fn create_session_at(&self, path: String) {
        #[cfg(not(target_arch = "wasm32"))]
        let _ = path;
        #[cfg(target_arch = "wasm32")]
        self.inner.create_session(None, Some(path));
    }

    pub fn fetch_session_detail(&self, session_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_session_detail(session_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = session_id;
    }

    pub fn activate_session(&self, session_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .post_empty(format!("/api/sessions/{session_id}/activate"));
        #[cfg(not(target_arch = "wasm32"))]
        let _ = session_id;
    }

    pub fn close_session(&self, session_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .post_empty(format!("/api/sessions/{session_id}/close"));
        #[cfg(not(target_arch = "wasm32"))]
        let _ = session_id;
    }

    pub fn session_panel_action(&self, action: SessionPanelAction, session_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.session_panel_action(action, session_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (action, session_id);
    }

    pub fn fork_session(&self, session_id: String, turn_id: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fork_session(session_id, turn_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, turn_id);
    }

    pub fn btw_session(&self, session_id: String, text: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.btw_session(session_id, text);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, text);
    }

    pub fn fetch_history(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_history();
    }

    pub fn fetch_session_events(&self, session_id: String, for_overlay: bool) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_session_events(session_id, for_overlay);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, for_overlay);
    }

    pub fn switch_workspace(&self, session_id: String, path: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.switch_workspace(session_id, path);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, path);
    }

    pub fn rewind_session(&self, session_id: String, turn_id: String, scope: RewindScopeDto) {
        #[cfg(target_arch = "wasm32")]
        self.inner.rewind_session(session_id, turn_id, scope);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, turn_id, scope);
    }

    pub fn set_model(&self, session_id: String, provider: String, model: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.set_model(session_id, provider, model);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, provider, model);
    }

    pub fn set_mode(&self, session_id: String, mode: ApprovalModeDto) {
        #[cfg(target_arch = "wasm32")]
        self.inner.set_mode(session_id, mode);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, mode);
    }

    pub fn set_sampling(
        &self,
        session_id: String,
        effort: Option<EffortDto>,
        temperature: Option<f32>,
    ) {
        #[cfg(target_arch = "wasm32")]
        self.inner.set_sampling(session_id, effort, temperature);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, effort, temperature);
    }

    pub fn apply_agent(&self, session_id: String, name: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.apply_agent(session_id, name);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, name);
    }

    pub fn apply_skill(&self, session_id: String, name: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.apply_skill(session_id, name);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, name);
    }

    pub fn decide_approval(
        &self,
        session_id: String,
        request_id: String,
        decision: ApprovalDecisionDto,
        scope: Option<GrantScopeDto>,
    ) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .decide_approval(session_id, request_id, decision, scope);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, request_id, decision, scope);
    }

    pub fn answer_question(
        &self,
        session_id: String,
        request_id: String,
        answers: Vec<meerai_web_protocol::QuestionAnswerDto>,
    ) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .answer_question(session_id, request_id, answers, false);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, request_id, answers);
    }

    pub fn cancel_question(&self, session_id: String, request_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .answer_question(session_id, request_id, Vec::new(), true);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, request_id);
    }

    pub fn run_shell(&self, session_id: String, command: String, run_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.run_shell(session_id, command, run_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, command, run_id);
    }

    pub fn fetch_workspace_files(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_workspace_files();
    }

    pub fn search_workspace(&self, mode: SearchModeDto, query: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.search_workspace(mode, query);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (mode, query);
    }

    pub fn preview_workspace(&self, path: String, line: Option<usize>) {
        #[cfg(target_arch = "wasm32")]
        self.inner.preview_workspace(path, line);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (path, line);
    }

    pub fn fetch_workspace_changes(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_workspace_changes();
    }

    pub fn fetch_workspace_diff(&self, path: String, status: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_workspace_diff(path, status);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (path, status);
    }

    pub fn stage_workspace_file(&self, path: String, stage: bool) {
        #[cfg(target_arch = "wasm32")]
        self.inner.stage_workspace_file(path, stage);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (path, stage);
    }

    pub fn fetch_providers(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.fetch_providers();
    }

    pub fn set_api_key(
        &self,
        provider_id: String,
        api_key: String,
        base_url: Option<String>,
        return_to: ProviderModalReturn,
    ) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .set_api_key(provider_id, api_key, base_url, return_to);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, api_key, base_url, return_to);
    }

    pub fn set_provider_base_url(&self, provider_id: String, base_url: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        self.inner.set_provider_base_url(provider_id, base_url);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, base_url);
    }

    pub fn remove_credential(&self, provider_id: String, return_to: ProviderModalReturn) {
        #[cfg(target_arch = "wasm32")]
        self.inner.remove_credential(provider_id, return_to);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, return_to);
    }

    pub fn start_chatgpt_login(&self, provider_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.start_chatgpt_login(provider_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = provider_id;
    }

    pub fn paste_chatgpt_login(&self, provider_id: String, attempt_id: String, input: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner
            .paste_chatgpt_login(provider_id, attempt_id, input);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, attempt_id, input);
    }

    pub fn cancel_chatgpt_login(&self, provider_id: String, attempt_id: String) {
        #[cfg(target_arch = "wasm32")]
        self.inner.cancel_chatgpt_login(provider_id, attempt_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, attempt_id);
    }

    pub fn update_settings(&self, req: UpdateSettingsRequest) {
        #[cfg(target_arch = "wasm32")]
        self.inner.update_settings(req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn reload_config(&self) {
        #[cfg(target_arch = "wasm32")]
        self.inner.reload_config();
    }

    pub fn hub_refresh_all(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::refresh_all(self.inner.handle);
    }

    pub fn hub_refresh_workspace_scoped(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::refresh_workspace_scoped(self.inner.handle);
    }

    pub fn hub_fetch_workspaces(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_workspaces(self.inner.handle);
    }

    pub fn hub_create_workspace(&self, req: CreateWorkspaceRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::create_workspace(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_generate_instructions(&self, req: GenerateInstructionsRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::generate_instructions(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_start_workspace(&self, workspace: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::workspace_lifecycle(self.inner.handle, "start", workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_stop_workspace(&self, workspace: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::workspace_lifecycle(self.inner.handle, "stop", workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_reset_workspace(&self, workspace: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::workspace_lifecycle(self.inner.handle, "reset", workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_delete_workspace(&self, workspace: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_workspace(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_trust_workspace(&self, req: TrustWorkspaceRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::trust_workspace(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_import_blueprint(&self, workspace: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::import_blueprint(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_fetch_worker_templates(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_worker_templates(self.inner.handle);
    }

    pub fn hub_seed_starter_workers(&self, workspace: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::seed_starter_workers(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_fetch_agents(&self, workspace: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_agents(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_create_agent(&self, req: CreateAgentRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::create_agent(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_update_agent(&self, agent_id: String, req: UpdateAgentRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::update_agent(self.inner.handle, agent_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (agent_id, req);
    }

    pub fn hub_agent_action(&self, agent_id: String, action: &'static str) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::agent_action(self.inner.handle, agent_id, action);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (agent_id, action);
    }

    pub fn hub_run_agent(&self, agent_id: String, prompt: String, switch_to_chat: bool) {
        self.hub_run_agent_in_thread(agent_id, prompt, switch_to_chat, false);
    }

    pub fn hub_run_agent_new_thread(&self, agent_id: String, prompt: String) {
        self.hub_run_agent_in_thread(agent_id, prompt, true, true);
    }

    fn hub_run_agent_in_thread(
        &self,
        agent_id: String,
        prompt: String,
        switch_to_chat: bool,
        new_thread: bool,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::run_agent(
            self.inner.handle,
            agent_id,
            prompt,
            switch_to_chat,
            new_thread,
        );
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (agent_id, prompt, switch_to_chat, new_thread);
    }

    pub fn hub_fetch_agent_threads(&self, agent_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_agent_threads(self.inner.handle, agent_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = agent_id;
    }

    pub fn hub_fetch_tasks(&self, workspace: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_tasks(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_upsert_task(&self, req: UpsertTaskRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::upsert_task(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_fetch_runs(&self, workspace: Option<String>, agent_id: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_runs(self.inner.handle, workspace, agent_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (workspace, agent_id);
    }

    pub fn hub_stop_run(&self, run_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::stop_run(self.inner.handle, run_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = run_id;
    }

    pub fn hub_amend_run(&self, run_id: String, req: AmendRunRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::amend_run(self.inner.handle, run_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (run_id, req);
    }

    pub fn hub_edit_queued_run(&self, run_id: String, prompt: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::edit_queued_run(self.inner.handle, run_id, prompt);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (run_id, prompt);
    }

    pub fn hub_steer_queued_run(&self, run_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::steer_queued_run(self.inner.handle, run_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = run_id;
    }

    pub fn hub_continue_run(&self, run_id: String, req: ContinueRunRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::continue_run(self.inner.handle, run_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (run_id, req);
    }

    pub fn hub_fetch_session_events(&self, session_id: String, before: Option<usize>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_session_events(self.inner.handle, session_id, before);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, before);
    }

    pub fn hub_submit_prompt(&self, session_id: String, prompt: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::submit_prompt(self.inner.handle, session_id, prompt);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, prompt);
    }

    pub fn hub_cancel_thread(&self, session_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::cancel_thread(self.inner.handle, session_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = session_id;
    }

    pub fn hub_set_session_model(
        &self,
        session_id: String,
        provider: String,
        model: String,
        effort: Option<meerai_web_protocol::EffortDto>,
        temperature: Option<f32>,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::set_session_model(
            self.inner.handle,
            session_id,
            provider,
            model,
            effort,
            temperature,
        );
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, provider, model, effort, temperature);
    }

    pub fn hub_set_session_sampling(
        &self,
        session_id: String,
        effort: Option<meerai_web_protocol::EffortDto>,
        temperature: Option<f32>,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::set_session_sampling(self.inner.handle, session_id, effort, temperature);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, effort, temperature);
    }

    pub fn hub_set_session_mode(
        &self,
        session_id: String,
        mode: meerai_web_protocol::ApprovalModeDto,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::set_session_mode(self.inner.handle, session_id, mode);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, mode);
    }

    pub fn hub_compact_session(&self, session_id: String, focus: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::compact_session(self.inner.handle, session_id, focus);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, focus);
    }

    pub fn hub_rewind_session(&self, session_id: String, req: RewindSessionRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::rewind_session(self.inner.handle, session_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, req);
    }

    pub fn hub_delete_thread(&self, session_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_thread(self.inner.handle, session_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = session_id;
    }

    pub fn hub_delete_run(&self, run_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_run(self.inner.handle, run_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = run_id;
    }

    pub fn hub_delete_task(&self, task_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_task(self.inner.handle, task_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = task_id;
    }

    pub fn hub_fetch_triggers(&self, workspace: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_triggers(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_create_trigger(&self, req: CreateTriggerRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::create_trigger(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_toggle_trigger(&self, trigger_id: String, enabled: bool) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::toggle_trigger(self.inner.handle, trigger_id, enabled);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (trigger_id, enabled);
    }

    pub fn hub_delete_trigger(&self, trigger_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_trigger(self.inner.handle, trigger_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = trigger_id;
    }

    pub fn hub_rotate_trigger_token(&self, trigger_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::rotate_trigger_token(self.inner.handle, trigger_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = trigger_id;
    }

    pub fn hub_revoke_trigger_token(&self, trigger_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::revoke_trigger_token(self.inner.handle, trigger_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = trigger_id;
    }

    pub fn hub_fetch_inbox(&self, workspace: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_inbox(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_fetch_permission_requests(&self, workspace: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_permission_requests(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_decide_permission_request(&self, request_id: String, req: DecidePermissionRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::decide_permission_request(self.inner.handle, request_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (request_id, req);
    }

    pub fn hub_fetch_env_requests(&self, workspace: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_env_requests(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_set_workspace_env(&self, req: meerai_web_protocol::hub::SetWorkspaceEnvRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::set_workspace_env(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_delete_workspace_env(
        &self,
        req: meerai_web_protocol::hub::DeleteWorkspaceEnvRequest,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_workspace_env(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_provide_env_request(
        &self,
        request_id: String,
        req: meerai_web_protocol::hub::ProvideHubEnvRequest,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::provide_env_request(self.inner.handle, request_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (request_id, req);
    }

    pub fn hub_decide_env_request(
        &self,
        request_id: String,
        req: meerai_web_protocol::hub::DecideHubEnvRequest,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::decide_env_request(self.inner.handle, request_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (request_id, req);
    }

    pub fn hub_decide_approval(
        &self,
        session_id: String,
        request_id: String,
        req: DecideApprovalRequest,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::decide_approval(self.inner.handle, session_id, request_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, request_id, req);
    }

    pub fn hub_answer_question(
        &self,
        session_id: String,
        request_id: String,
        req: AnswerQuestionRequest,
    ) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::answer_question(self.inner.handle, session_id, request_id, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (session_id, request_id, req);
    }

    pub fn hub_fetch_links(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_links(self.inner.handle);
    }

    pub fn hub_upsert_link(&self, req: WorkspaceLinkRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::upsert_link(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_delete_link(&self, req: DeleteWorkspaceLinkRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_link(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_fetch_notifications(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_notifications(self.inner.handle);
    }

    pub fn hub_ack_notification(&self, notif_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::ack_notification(self.inner.handle, notif_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = notif_id;
    }

    pub fn hub_ack_all_notifications(&self, workspace: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::ack_all_notifications(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_dismiss_notification(&self, notif_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::dismiss_notification(self.inner.handle, notif_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = notif_id;
    }

    pub fn hub_clear_notifications(&self, workspace: Option<String>, only_acknowledged: bool) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::clear_notifications(self.inner.handle, workspace, only_acknowledged);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (workspace, only_acknowledged);
    }

    pub fn hub_fetch_providers(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_providers(self.inner.handle);
    }

    pub fn hub_set_api_key(&self, provider_id: String, api_key: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::set_api_key(self.inner.handle, provider_id, api_key);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, api_key);
    }

    pub fn hub_delete_credential(&self, provider_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_credential(self.inner.handle, provider_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = provider_id;
    }

    pub fn hub_set_base_url(&self, provider_id: String, base_url: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::set_base_url(self.inner.handle, provider_id, base_url);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, base_url);
    }

    pub fn hub_start_chatgpt_login(&self, provider_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::start_chatgpt_login(self.inner.handle, provider_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = provider_id;
    }

    pub fn hub_paste_chatgpt_login(&self, provider_id: String, attempt_id: String, input: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::paste_chatgpt_login(self.inner.handle, provider_id, attempt_id, input);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, attempt_id, input);
    }

    pub fn hub_cancel_chatgpt_login(&self, provider_id: String, attempt_id: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::cancel_chatgpt_login(self.inner.handle, provider_id, attempt_id);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (provider_id, attempt_id);
    }

    pub fn hub_reset_vault(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::reset_vault(self.inner.handle);
    }

    pub fn hub_copy_providers_from_agent(&self) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::copy_providers_from_agent(self.inner.handle);
    }

    pub fn hub_fetch_workspace_catalog(&self, workspace: String) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::fetch_workspace_catalog(self.inner.handle, workspace);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = workspace;
    }

    pub fn hub_upsert_workspace_mcp(&self, req: UpsertWorkspaceMcpRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::upsert_workspace_mcp(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_toggle_workspace_mcp(&self, req: ToggleWorkspaceMcpRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::toggle_workspace_mcp(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_delete_workspace_mcp(&self, req: DeleteWorkspaceMcpRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_workspace_mcp(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_start_workspace_mcp_oauth(&self, req: StartWorkspaceMcpAuthRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::start_workspace_mcp_oauth(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_complete_workspace_mcp_oauth(&self, req: CompleteWorkspaceMcpAuthRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::complete_workspace_mcp_oauth(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_save_workspace_mcp_credentials(&self, req: SaveWorkspaceMcpCredentialsRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::save_workspace_mcp_credentials(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_clear_workspace_mcp_credentials(&self, req: ClearWorkspaceMcpAuthRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::clear_workspace_mcp_credentials(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_upsert_workspace_subagent(&self, req: UpsertWorkspaceSubagentRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::upsert_workspace_subagent(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_toggle_workspace_subagent(&self, req: ToggleWorkspaceSubagentRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::toggle_workspace_subagent(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_delete_workspace_subagent(&self, req: DeleteWorkspaceSubagentRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_workspace_subagent(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_upsert_workspace_tool(&self, req: UpsertWorkspaceToolRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::upsert_workspace_tool(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_toggle_workspace_tool(&self, req: ToggleWorkspaceToolRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::toggle_workspace_tool(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_delete_workspace_tool(&self, req: DeleteWorkspaceToolRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::delete_workspace_tool(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_update_workspace_dirs(&self, req: UpdateWorkspaceDirsRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::update_workspace_dirs(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_update_workspace_models(&self, req: UpdateWorkspaceModelsRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::update_workspace_models(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_update_workspace_budget(&self, req: UpdateWorkspaceBudgetRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::update_workspace_budget(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_update_workspace_network(&self, req: UpdateWorkspaceNetworkRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::update_workspace_network(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_save_workspace_telegram(&self, req: SaveWorkspaceTelegramRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::save_workspace_telegram(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_test_workspace_telegram(&self, req: TestWorkspaceTelegramRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::test_workspace_telegram(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_clear_workspace_telegram_token(&self, req: ClearWorkspaceTelegramTokenRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::clear_workspace_telegram_token(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_cleanup_workspace(&self, req: CleanupWorkspaceRequest) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::cleanup_workspace(self.inner.handle, req);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = req;
    }

    pub fn hub_browse_dirs(&self, path: Option<String>) {
        #[cfg(target_arch = "wasm32")]
        hub_wasm::browse_dirs(self.inner.handle, path);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = path;
    }
}

#[cfg(test)]
mod tests {
    use super::{child_session_events_path, parse_child_session_events, request_body};

    #[test]
    fn bodyless_state_changing_requests_send_json_body() {
        assert_eq!(request_body("POST", None), Some("{}"));
        assert_eq!(request_body("PUT", None), Some("{}"));
        assert_eq!(request_body("PATCH", None), Some("{}"));
        assert_eq!(request_body("GET", None), None);
        assert_eq!(request_body("DELETE", None), None);
        assert_eq!(request_body("POST", Some("{\"a\":1}")), Some("{\"a\":1}"));
    }

    #[test]
    fn child_session_events_route_and_parse_match_app_mode() {
        assert_eq!(
            child_session_events_path(false, "ses-1"),
            "/api/sessions/ses-1/events"
        );
        assert_eq!(
            child_session_events_path(true, "ses-1"),
            "/api/hub/sessions/ses-1/events"
        );

        let entry = serde_json::to_value(meerai_web_protocol::TranscriptEntryDto::User {
            id: "u-1".to_owned(),
            turn_id: None,
            text: "fix it".to_owned(),
            at_ms: 0,
            source: None,
        })
        .unwrap();

        let hub_body = serde_json::json!({
            "session_id": "ses-1",
            "live": true,
            "status": "running",
            "provider": null,
            "model": null,
            "entries": [entry],
            "streaming_text": "",
            "streaming_reasoning": "",
            "total_entries": 1,
            "has_more": false,
            "next_before": null
        })
        .to_string();
        let (entries, usage) = parse_child_session_events(true, &hub_body).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(usage.is_none());

        let agent_body = serde_json::to_string(&meerai_web_protocol::SessionEventsResponse {
            session_id: "ses-1".to_owned(),
            entries: vec![meerai_web_protocol::TranscriptEntryDto::User {
                id: "u-1".to_owned(),
                turn_id: None,
                text: "fix it".to_owned(),
                at_ms: 0,
                source: None,
            }],
            usage: meerai_web_protocol::UsageDto::default(),
        })
        .unwrap();
        let (entries, usage) = parse_child_session_events(false, &agent_body).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(usage.is_some());
    }
}
