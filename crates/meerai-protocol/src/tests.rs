use crate::*;

fn sample_summary() -> SessionSummaryDto {
    SessionSummaryDto {
        id: "sess-1".to_owned(),
        title: Some("Fix protocol".to_owned()),
        backend: BackendKind::Native,
        provider: "anthropic".to_owned(),
        model: "claude-sonnet".to_owned(),
        approval_mode: ApprovalModeDto::Ask,
        status: SessionStatus::Running,
        active_turn_id: Some("turn-1".to_owned()),
        active_tool: None,
        turn_started_at_ms: None,
        user_shell_running: false,
        effort: Some(EffortDto::High),
        temperature: Some(0.5),
        transient: false,
        shell_runs: Vec::new(),
        cwd: None,
    }
}

#[test]
fn api_error_round_trip() {
    let codes = [
        (ApiErrorCode::Unauthorized, "unauthorized"),
        (ApiErrorCode::Forbidden, "forbidden"),
        (ApiErrorCode::BadRequest, "badRequest"),
        (ApiErrorCode::NotFound, "notFound"),
        (ApiErrorCode::ConflictBusy, "conflictBusy"),
        (ApiErrorCode::ConflictStale, "conflictStale"),
        (ApiErrorCode::UnsupportedBackend, "unsupportedBackend"),
        (ApiErrorCode::Internal, "internal"),
    ];

    for (code, expected) in codes {
        let err = ApiError {
            code,
            message: "rejected".to_owned(),
        };
        let value = serde_json::to_value(&err).unwrap();
        assert_eq!(value["code"], expected);
        assert_eq!(value["message"], "rejected");
        let decoded: ApiError = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, err);
    }
}

#[test]
fn transcript_entry_round_trip() {
    let entries = [
        TranscriptEntryDto::User {
            id: "u1".to_owned(),
            turn_id: Some("turn-1".to_owned()),
            text: "hello".to_owned(),
            at_ms: 1_700_000_000_000,
            source: None,
        },
        TranscriptEntryDto::Assistant {
            id: "a1".to_owned(),
            text: "world".to_owned(),
            reasoning: "thought".to_owned(),
            at_ms: 1_700_000_001_000,
        },
        TranscriptEntryDto::System {
            id: "s1".to_owned(),
            text: "note".to_owned(),
        },
        TranscriptEntryDto::Error {
            id: "e1".to_owned(),
            message: "boom".to_owned(),
        },
        TranscriptEntryDto::ToolCall {
            id: "t1".to_owned(),
            name: "code-read_file".to_owned(),
            args: "{}".to_owned(),
            status: "succeeded".to_owned(),
            output: Some("ok".to_owned()),
            edit_diff: Some(vec![UnifiedLineDto {
                kind: UnifiedLineKindDto::Added,
                text: "let x = 1;".to_owned(),
            }]),
        },
        TranscriptEntryDto::Subagent {
            id: "sa-1".to_owned(),
            name: Some("scan".to_owned()),
            agent: "research".to_owned(),
            status: "running".to_owned(),
            report: None,
            child_session_id: Some("ses-child".to_owned()),
            model: None,
            approval_mode: "ask".to_owned(),
            steps_used: 0,
            max_steps: 0,
            usage: UsageDto::default(),
            est_cost_usd: None,
            active_tool: None,
        },
        TranscriptEntryDto::Question {
            id: "q-1".to_owned(),
            questions: vec![QuestionPromptDto {
                header: "Choice".to_owned(),
                question: "Pick one".to_owned(),
                options: vec![QuestionOptionDto {
                    label: "A".to_owned(),
                    description: None,
                }],
                multiple: false,
            }],
            answers: Some(vec![QuestionAnswerDto {
                header: "Choice".to_owned(),
                selected: vec!["A".to_owned()],
            }]),
            resolved: true,
        },
    ];

    for entry in entries {
        let json = serde_json::to_string(&entry).unwrap();
        let decoded: TranscriptEntryDto = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, entry);
    }

    let tool_value = serde_json::to_value(&TranscriptEntryDto::ToolCall {
        id: "t1".to_owned(),
        name: "code-read_file".to_owned(),
        args: String::new(),
        status: "succeeded".to_owned(),
        output: None,
        edit_diff: None,
    })
    .unwrap();
    assert_eq!(tool_value["type"], "toolCall");
    assert_eq!(tool_value["data"]["name"], "code-read_file");
}

#[test]
fn snapshot_response_round_trip() {
    let mut acp_summary = sample_summary();
    acp_summary.id = "sess-2".to_owned();
    acp_summary.title = None;
    acp_summary.backend = BackendKind::Acp {
        preset: "agy".to_owned(),
        remote_session_id: Some("remote-9".to_owned()),
    };
    acp_summary.status = SessionStatus::WaitingApproval;
    acp_summary.active_turn_id = None;

    let snapshot = SnapshotResponse {
        event_id: 42,
        active_session_id: Some("sess-1".to_owned()),
        sessions: vec![sample_summary(), acp_summary],
        active_session: Some(SessionDetailDto {
            summary: sample_summary(),
            entries: vec![TranscriptEntryDto::User {
                id: "u1".to_owned(),
                turn_id: None,
                text: "ping".to_owned(),
                at_ms: 0,
                source: None,
            }],
            streaming_item_id: Some("item-2".to_owned()),
            streaming_text: "pong".to_owned(),
            streaming_reasoning: String::new(),
            pending_approvals: Vec::new(),
            pending_questions: Vec::new(),
            usage: UsageDto::default(),
            metrics: TurnMetricsDto::default(),
            context: None,
            loop_state: None,
            turn_activity: None,
        }),
        file_changes: vec![FileChangeDto {
            status: "M".to_owned(),
            path: "src/lib.rs".to_owned(),
            staged: false,
            unstaged: true,
        }],
        host_info: Some(HostInfoDto::default()),
    };

    let value = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(value["eventId"], 42);
    assert_eq!(value["activeSessionId"], "sess-1");
    assert_eq!(value["sessions"][1]["backend"]["type"], "acp");
    assert_eq!(
        value["sessions"][1]["backend"]["data"]["remoteSessionId"],
        "remote-9"
    );
    let decoded: SnapshotResponse = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, snapshot);
}

#[test]
fn view_event_round_trip() {
    let events = [
        ViewEvent::SessionOpened {
            session: sample_summary(),
        },
        ViewEvent::SessionUpdated {
            session: sample_summary(),
        },
        ViewEvent::SessionActivated {
            session_id: "sess-1".to_owned(),
        },
        ViewEvent::SessionClosed {
            session_id: "sess-1".to_owned(),
            next_active_session_id: None,
        },
        ViewEvent::TurnStarted {
            session_id: "sess-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            model: "claude-sonnet".to_owned(),
        },
        ViewEvent::UserPromptSubmitted {
            session_id: "sess-1".to_owned(),
            entry_id: "u1".to_owned(),
            text: "hi".to_owned(),
            source: None,
        },
        ViewEvent::TextDelta {
            session_id: "sess-1".to_owned(),
            item_id: "a1".to_owned(),
            delta: "hel".to_owned(),
        },
        ViewEvent::ReasoningDelta {
            session_id: "sess-1".to_owned(),
            item_id: "a1".to_owned(),
            delta: "think".to_owned(),
        },
        ViewEvent::StreamDiscarded {
            session_id: "sess-1".to_owned(),
        },
        ViewEvent::EntryCompleted {
            session_id: "sess-1".to_owned(),
            entry: TranscriptEntryDto::Assistant {
                id: "a1".to_owned(),
                text: "hello".to_owned(),
                reasoning: "think".to_owned(),
                at_ms: 0,
            },
        },
        ViewEvent::ApprovalRequested {
            session_id: "sess-1".to_owned(),
            request: ApprovalRequestDto {
                request_id: "apr-1".to_owned(),
                turn_id: "turn-1".to_owned(),
                kind: ApprovalKindDto::ToolCall,
                title: "Edit file".to_owned(),
                detail: "src/main.rs".to_owned(),
                effect: Some(EffectClassDto::Write),
            },
        },
        ViewEvent::TurnCompleted {
            session_id: "sess-1".to_owned(),
            turn_id: "turn-1".to_owned(),
            reason: "completed".to_owned(),
        },
        ViewEvent::TurnActivityUpdated {
            session_id: "sess-1".to_owned(),
            activity: TurnActivityDto {
                turn_id: "turn-1".to_owned(),
                step: 2,
                phase: TurnPhaseDto::LlmWaiting,
                detail: Some("openai".to_owned()),
                phase_started_at_ms: 1_700_000_000_000,
                llm_ms: 12_000,
                tool_ms: 350,
                llm_requests: 2,
                llm_retries: 1,
                tool_calls: 1,
                last_provider_event_at_ms: Some(1_700_000_005_000),
                last_retry_error: Some("503 Service Unavailable".to_owned()),
                stream: Some(StreamProbeDto {
                    raw_frames: 4,
                    first_frame_ms: Some(1_200),
                    first_token_ms: Some(18_000),
                    first_frame_event: Some("message_start".to_owned()),
                    last_frame_event: Some("content_block_delta".to_owned()),
                }),
            },
        },
        ViewEvent::ChatGptLoginUpdated {
            attempt_id: "att-1".to_owned(),
            provider_id: "openai-codex".to_owned(),
            state: ChatGptLoginStateDto::Started,
            url: Some("https://auth.example.com".to_owned()),
            account: None,
            message: None,
        },
        ViewEvent::Error {
            session_id: "sess-1".to_owned(),
            code: "providerError".to_owned(),
            message: "timeout".to_owned(),
        },
        ViewEvent::ProvidersUpdated,
        ViewEvent::ResyncRequired,
        ViewEvent::HostDisconnected,
    ];

    for event in events {
        let json = serde_json::to_string(&event).unwrap();
        let decoded: ViewEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, event);
    }

    let resync = serde_json::to_value(&ViewEvent::ResyncRequired).unwrap();
    assert_eq!(resync["type"], "resyncRequired");
    assert!(resync.get("data").is_none());

    let disconnected = serde_json::to_value(&ViewEvent::HostDisconnected).unwrap();
    assert_eq!(disconnected["type"], "hostDisconnected");
    assert!(disconnected.get("data").is_none());

    let turn_started = serde_json::to_value(&ViewEvent::TurnStarted {
        session_id: "sess-1".to_owned(),
        turn_id: "turn-1".to_owned(),
        model: "claude-sonnet".to_owned(),
    })
    .unwrap();
    assert_eq!(turn_started["type"], "turnStarted");
    assert_eq!(turn_started["data"]["sessionId"], "sess-1");
    assert_eq!(turn_started["data"]["turnId"], "turn-1");
    assert_eq!(turn_started["data"]["model"], "claude-sonnet");
}

#[test]
fn question_answer_request_supports_cancel() {
    let answered: QuestionAnswerRequest =
        serde_json::from_str(r#"{"answers":[{"header":"Choice","selected":["A"]}]}"#).unwrap();
    assert!(!answered.cancel);
    assert_eq!(answered.answers.len(), 1);

    let cancelled: QuestionAnswerRequest =
        serde_json::from_str(r#"{"answers":[],"cancel":true}"#).unwrap();
    assert!(cancelled.cancel);
    assert!(cancelled.answers.is_empty());
}

#[test]
fn request_and_response_round_trip() {
    let req = SubmitPromptRequest {
        prompt: "explain this".to_owned(),
        display: Some("@skill/verify explain this".to_owned()),
        attachments: vec![
            PromptAttachmentDto {
                path: "src/lib.rs".to_owned(),
                kind: PromptAttachmentKindDto::File,
                image_base64: None,
                mime_type: None,
            },
            PromptAttachmentDto {
                path: "src/api".to_owned(),
                kind: PromptAttachmentKindDto::Dir,
                image_base64: None,
                mime_type: None,
            },
        ],
    };
    let req_json = serde_json::to_string(&req).unwrap();
    let decoded_req: SubmitPromptRequest = serde_json::from_str(&req_json).unwrap();
    assert_eq!(decoded_req, req);

    let legacy: SubmitPromptRequest = serde_json::from_str(r#"{"prompt":"hi"}"#).unwrap();
    assert_eq!(legacy.prompt, "hi");
    assert!(legacy.display.is_none());
    assert!(legacy.attachments.is_empty());

    let wf: WorkspaceFilesResponse = serde_json::from_str(r#"{"files":["a.rs"]}"#).unwrap();
    assert_eq!(wf.files, vec!["a.rs"]);
    assert!(wf.dirs.is_empty());

    let resp = SubmitPromptResponse {
        accepted: true,
        session_id: "sess-1".to_owned(),
        attachment_notices: Vec::new(),
    };
    let resp_value = serde_json::to_value(&resp).unwrap();
    assert_eq!(resp_value["sessionId"], "sess-1");
    assert!(
        resp_value.get("attachmentNotices").is_none(),
        "an empty notice list must stay off the wire"
    );
    let decoded_resp: SubmitPromptResponse = serde_json::from_value(resp_value).unwrap();
    assert_eq!(decoded_resp, resp);

    let legacy: SubmitPromptResponse =
        serde_json::from_str(r#"{"accepted":true,"sessionId":"sess-1"}"#).unwrap();
    assert!(legacy.attachment_notices.is_empty());

    let with_notice = SubmitPromptResponse {
        accepted: true,
        session_id: "sess-1".to_owned(),
        attachment_notices: vec!["shot.png was not sent".to_owned()],
    };
    let value = serde_json::to_value(&with_notice).unwrap();
    assert_eq!(value["attachmentNotices"][0], "shot.png was not sent");

    let created = CreateSessionResponse {
        session: sample_summary(),
    };
    let created_json = serde_json::to_string(&created).unwrap();
    let decoded_created: CreateSessionResponse = serde_json::from_str(&created_json).unwrap();
    assert_eq!(decoded_created, created);
}

#[test]
fn hub_session_events_serialize_provider_and_model() {
    use crate::hub::HubSessionEventsResponse;
    let full = HubSessionEventsResponse {
        session_id: "sess-1".to_owned(),
        live: true,
        status: SessionStatus::Idle,
        provider: Some("qwen-cloud".to_owned()),
        model: Some("deepseek-v4.1-flash-1017".to_owned()),
        approval_mode: Some("ask".to_owned()),
        effort: Some("medium".to_owned()),
        temperature: Some(0.2),
        entries: Vec::new(),
        streaming_text: String::new(),
        streaming_reasoning: String::new(),
        total_entries: 0,
        has_more: false,
        next_before: None,
        active_tool: Some("code-read_file".to_owned()),
        loop_state: None,
        usage: crate::UsageDto {
            prompt_tokens: Some(120),
            completion_tokens: Some(30),
            total_tokens: Some(150),
            cached_tokens: Some(40),
            cache_creation_tokens: None,
            est_cost_usd: Some(0.0042),
        },
        metrics: crate::TurnMetricsDto {
            session_prompt_tokens: 120,
            ..crate::TurnMetricsDto::default()
        },
        context: None,
    };
    let value = serde_json::to_value(&full).unwrap();
    assert_eq!(value["provider"], "qwen-cloud");
    assert_eq!(value["model"], "deepseek-v4.1-flash-1017");
    assert_eq!(value["active_tool"], "code-read_file");
    assert_eq!(value["usage"]["estCostUsd"], 0.0042);
    assert_eq!(value["metrics"]["sessionPromptTokens"], 120);
    let decoded: HubSessionEventsResponse = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, full);

    let mut absent = full.clone();
    absent.provider = None;
    absent.model = None;
    absent.active_tool = None;
    absent.loop_state = None;
    let absent_value = serde_json::to_value(&absent).unwrap();
    assert!(absent_value.get("provider").is_none());
    assert!(absent_value.get("model").is_none());
    assert!(absent_value.get("active_tool").is_none());
    assert!(absent_value.get("loop_state").is_none());

    let legacy: HubSessionEventsResponse = serde_json::from_str(
        r#"{"session_id":"s","live":false,"status":"idle","entries":[],
            "streaming_text":"","streaming_reasoning":""}"#,
    )
    .unwrap();
    assert!(legacy.provider.is_none());
    assert!(legacy.model.is_none());
    assert!(legacy.active_tool.is_none());
    assert!(legacy.loop_state.is_none());
}

#[test]
fn hub_sse_agent_activity_round_trip() {
    use crate::hub::{HubActivityKind, HubAgentActivityDto, HubMessageDirection, HubSseEvent};
    let ev = HubSseEvent::AgentActivity {
        activity: HubAgentActivityDto {
            agent_id: "worker-1".into(),
            workspace: "/repo/demo".into(),
            session_id: "ses-1".into(),
            kind: HubActivityKind::Working,
            summary: "Running tests".into(),
            active_tool: Some("code-shell".into()),
            active_subagent: None,
            peer_agent_id: Some("orch-1".into()),
            direction: Some(HubMessageDirection::ToWorker),
            updated_at_ms: 42,
        },
    };
    let json = serde_json::to_string(&ev).unwrap();
    let decoded: HubSseEvent = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, ev);
}

#[test]
fn sampling_request_keeps_effort_and_temperature_independent() {
    let effort_only: SetSamplingRequest = serde_json::from_str(r#"{"effort":"high"}"#).unwrap();
    assert_eq!(effort_only.effort, Some(EffortDto::High));
    assert!(
        effort_only.temperature.is_none(),
        "omitted temperature stays unset"
    );
    let value = serde_json::to_value(&effort_only).unwrap();
    assert!(
        value.get("temperature").is_none(),
        "effort-only never resends a temperature"
    );

    let temperature_only: SetSamplingRequest =
        serde_json::from_str(r#"{"temperature":0.9}"#).unwrap();
    assert!(
        temperature_only.effort.is_none(),
        "omitted effort stays unset"
    );
    assert_eq!(temperature_only.temperature, Some(0.9));
    let value = serde_json::to_value(&temperature_only).unwrap();
    assert!(
        value.get("effort").is_none(),
        "temperature-only never resends an effort"
    );
}

#[test]
fn session_summary_carries_sampling_and_tolerates_older_payloads() {
    let summary = sample_summary();
    let value = serde_json::to_value(&summary).unwrap();
    assert_eq!(value["effort"], "high");
    assert_eq!(value["temperature"], 0.5);
    assert_eq!(
        serde_json::from_value::<SessionSummaryDto>(value).unwrap(),
        summary
    );

    let mut older = sample_summary();
    older.effort = None;
    older.temperature = None;
    let older_value = serde_json::to_value(&older).unwrap();
    assert!(older_value.get("effort").is_none());
    assert!(older_value.get("temperature").is_none());

    let decoded: SessionSummaryDto = serde_json::from_str(
        r#"{"id":"s","backend":{"type":"native","data":null},"provider":"p","model":"m",
            "status":"idle","userShellRunning":false}"#,
    )
    .unwrap();
    assert!(decoded.effort.is_none());
    assert!(decoded.temperature.is_none());
}

#[test]
fn daemon_and_auth_dtos_round_trip() {
    let health = HealthResponse {
        status: "ok".to_string(),
        exposure: "local_only".to_string(),
        port: 28860,
        hub_enabled: true,
        studio_enabled: true,
    };
    let health_json = serde_json::to_value(&health).unwrap();
    assert_eq!(health_json["hubEnabled"], true);
    assert_eq!(health_json["studioEnabled"], true);
    assert_eq!(
        serde_json::from_value::<HealthResponse>(health_json).unwrap(),
        health
    );

    let daemon = DaemonStatusResponse {
        pid: 4242,
        version: "0.4.1".to_string(),
        exposure: "local_tunnel".to_string(),
        bind_addr: "127.0.0.1:28860".to_string(),
        port: 28860,
        public_origins: vec!["https://hub.example.com".to_string()],
        auth_mode: "cloudflare_access_or_secret".to_string(),
        cloudflare_access_enabled: true,
        hub_enabled: true,
        studio_enabled: true,
        workspace_root: Some("/tmp/ws".to_string()),
        started_at_ms: 1_700_000_000_000,
        config_dir: Some("/tmp/cfg".to_string()),
        agent_data_dir: Some("/tmp/data".to_string()),
        hub_data_dir: Some("/tmp/data/hub".to_string()),
        studio_data_dir: Some("/tmp/data/studio".to_string()),
        agent_vault_mode: Some("keychain".to_string()),
        hub_vault_mode: Some("passphrase".to_string()),
        studio_vault_mode: Some("passphrase".to_string()),
    };
    let daemon_json = serde_json::to_value(&daemon).unwrap();
    assert_eq!(daemon_json["cloudflareAccessEnabled"], true);
    assert_eq!(daemon_json["agentVaultMode"], "keychain");
    assert_eq!(
        serde_json::from_value::<DaemonStatusResponse>(daemon_json).unwrap(),
        daemon
    );

    let bootstrap = BootstrapTokenResponse {
        token: "tok-123".to_string(),
    };
    let bootstrap_json = serde_json::to_value(&bootstrap).unwrap();
    assert_eq!(bootstrap_json["token"], "tok-123");
    assert_eq!(
        serde_json::from_value::<BootstrapTokenResponse>(bootstrap_json).unwrap(),
        bootstrap
    );

    let ev = crate::studio::StudioSseEvent::ProjectUpdated {
        project_id: "stu_1".to_string(),
    };
    let ev_json = serde_json::to_value(&ev).unwrap();
    assert_eq!(ev_json["type"], "project_updated");
    assert_eq!(ev_json["data"]["project_id"], "stu_1");
    assert_eq!(
        serde_json::from_value::<crate::studio::StudioSseEvent>(ev_json).unwrap(),
        ev
    );

    let job_ev = crate::studio::StudioSseEvent::JobUpdated {
        project_id: "stu_1".to_string(),
        job_id: "sjob_1".to_string(),
        status: "queued".to_string(),
    };
    let job_json = serde_json::to_value(&job_ev).unwrap();
    assert_eq!(job_json["type"], "job_updated");
    assert_eq!(
        serde_json::from_value::<crate::studio::StudioSseEvent>(job_json).unwrap(),
        job_ev
    );

    let login = AuthLoginRequest {
        username: None,
        password: "secret-password".to_string(),
    };
    let login_json = serde_json::to_value(&login).unwrap();
    assert!(login_json.get("username").is_none());
    assert_eq!(
        serde_json::from_value::<AuthLoginRequest>(login_json).unwrap(),
        login
    );

    let auth_status = AuthStatusResponse {
        authenticated: true,
        exposure: "local_tunnel".to_string(),
        auth_mode: "session_cookie".to_string(),
        cloudflare_access_enabled: false,
        public_origins: vec!["https://hub.example.com".to_string()],
    };
    let status_json = serde_json::to_value(&auth_status).unwrap();
    assert_eq!(
        serde_json::from_value::<AuthStatusResponse>(status_json).unwrap(),
        auth_status
    );
}

#[test]
fn workspace_checkpoint_and_worktree_dtos_round_trip() {
    let summary = WorkspaceCheckpointSummaryDto {
        id: "chk-100-0001".to_string(),
        label: "before edit".to_string(),
        commit_oid: "aaa".to_string(),
        tree_oid: "bbb".to_string(),
        parent_id: None,
        created_at_ms: 1_700_000_000_000,
        created_by: "operator".to_string(),
        reason: Some("safety".to_string()),
        snapshot_id: Some("ssnap_1234".to_string()),
        tags: vec!["milestone".to_string()],
        files_tracked: 12,
        files_changed: 3,
    };
    let val = serde_json::to_value(&summary).unwrap();
    assert_eq!(val["snapshotId"], "ssnap_1234");
    assert_eq!(val["filesTracked"], 12);
    assert_eq!(
        serde_json::from_value::<WorkspaceCheckpointSummaryDto>(val).unwrap(),
        summary
    );

    let wt = WorkspaceWorktreeItemDto {
        id: "worker-1".to_string(),
        label: "Dev Worker".to_string(),
        role: "worker".to_string(),
        path: "/tmp/wt/worker-1".to_string(),
        exists: true,
        dirty: true,
        changed_files: vec!["src/lib.rs".to_string()],
    };
    let wt_val = serde_json::to_value(&wt).unwrap();
    assert_eq!(wt_val["changedFiles"][0], "src/lib.rs");
    assert_eq!(
        serde_json::from_value::<WorkspaceWorktreeItemDto>(wt_val).unwrap(),
        wt
    );
}
