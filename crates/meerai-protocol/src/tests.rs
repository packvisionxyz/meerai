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
