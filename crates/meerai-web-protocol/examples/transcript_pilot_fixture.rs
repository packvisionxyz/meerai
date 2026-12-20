use meerai_web_protocol::{
    ApprovalModeDto, BackendKind, SessionDetailDto, SessionStatus, SessionSummaryDto,
    SnapshotResponse, TranscriptEntryDto, ViewEvent,
};
use serde_json::json;

const SESSION: &str = "pilot-session";
const ITEM: &str = "live-reply";
const PARTIAL: &str = "## Progress\n\n- Read the sample";
const SUFFIX: &str = " notes.\n\n```text\nready\n```";

fn snapshot(event_id: u64, detail: SessionDetailDto) -> SnapshotResponse {
    SnapshotResponse {
        event_id,
        active_session_id: Some(detail.summary.id.clone()),
        sessions: vec![detail.summary.clone()],
        active_session: Some(detail),
        file_changes: Vec::new(),
        host_info: None,
    }
}

fn main() -> Result<(), serde_json::Error> {
    let initial = SessionDetailDto {
        summary: SessionSummaryDto {
            id: SESSION.into(),
            title: Some("Synthetic transcript".into()),
            backend: BackendKind::Native,
            provider: "fixture".into(),
            model: "fixture".into(),
            approval_mode: ApprovalModeDto::Ask,
            status: SessionStatus::Running,
            active_turn_id: Some("pilot-turn".into()),
            active_tool: None,
            turn_started_at_ms: None,
            user_shell_running: false,
            effort: None,
            temperature: None,
            transient: false,
            shell_runs: Vec::new(),
            cwd: None,
        },
        entries: vec![
            TranscriptEntryDto::User {
                id: "prompt".into(),
                turn_id: Some("pilot-turn".into()),
                text: "Summarize the sample notes.".into(),
                at_ms: 1_700_000_000_000,
                source: None,
            },
            TranscriptEntryDto::ToolCall {
                id: "sample-tool".into(),
                name: "code-read_file".into(),
                args: r#"{"path":"sample.txt"}"#.into(),
                status: "succeeded".into(),
                output: Some("These are synthetic notes.\nReady for review.".into()),
                edit_diff: None,
            },
        ],
        streaming_item_id: Some(ITEM.into()),
        streaming_text: PARTIAL.into(),
        streaming_reasoning: String::new(),
        pending_approvals: Vec::new(),
        pending_questions: Vec::new(),
        usage: Default::default(),
        metrics: Default::default(),
        context: None,
        loop_state: None,
        turn_activity: None,
    };
    let reply = TranscriptEntryDto::Assistant {
        id: ITEM.into(),
        text: format!("{PARTIAL}{SUFFIX}"),
        reasoning: String::new(),
        at_ms: 1_700_000_001_000,
    };
    let mut settled = initial.clone();
    settled.summary.status = SessionStatus::Idle;
    settled.summary.active_turn_id = None;
    settled.entries.push(reply.clone());
    settled.streaming_item_id = None;
    settled.streaming_text.clear();

    let fixture = json!({
        "initialSnapshot": snapshot(40, initial),
        "frames": [
            { "id": 41, "event": ViewEvent::TextDelta {
                session_id: SESSION.into(), item_id: ITEM.into(), delta: SUFFIX.into(),
            } },
            { "id": 42, "event": ViewEvent::TextDelta {
                session_id: "other-session".into(), item_id: "other-reply".into(),
                delta: "Do not show this in the selected transcript.".into(),
            } },
            { "id": 43, "event": ViewEvent::EntryCompleted {
                session_id: SESSION.into(), entry: reply,
            } },
            { "id": 44, "event": ViewEvent::TurnCompleted {
                session_id: SESSION.into(), turn_id: "pilot-turn".into(), reason: "completed".into(),
            } },
        ],
        "resyncEvent": ViewEvent::ResyncRequired,
        "resyncSnapshot": snapshot(100, settled),
    });
    println!("{}", serde_json::to_string_pretty(&fixture)?);
    Ok(())
}
