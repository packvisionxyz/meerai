use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use meerai_agents::{AgentEvent, SessionItem};
use meerai_session::{
    COMPACTED_MARKER, CompactionId, ContentBlock, InputSource, LoggedEvent, Seq, SeqRange,
    SessionEvent, SessionId, has_live_conversation,
};
use meerai_store::{MemoryScope, NewProjectMemory, ProjectMemoryKind};
use serde_json::Value;

use crate::registry::{SessionRegistry, SessionStatus};
use crate::session::SessionOpener;

const COMPACT_WAIT_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_REQUESTS: usize = 6;
const MAX_ASSISTANT_NOTES: usize = 4;
const MAX_SNIPPET_CHARS: usize = 360;
const MAX_NOTE_CHARS: usize = 600;
const MAX_SUMMARY_CHARS: usize = 8000;

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let end = trimmed
        .char_indices()
        .nth(max_chars)
        .map_or(trimmed.len(), |(idx, _)| idx);
    format!("{}…", trimmed[..end].trim_end())
}

fn join_text_blocks(blocks: &[ContentBlock]) -> String {
    let mut parts = Vec::new();
    for block in blocks {
        if let ContentBlock::Text(text) = block {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
        }
    }
    parts.join("\n")
}

fn extract_path_from_args(raw_args: &str) -> Option<String> {
    let value: Value = serde_json::from_str(raw_args).ok()?;
    for key in ["path", "file_path", "filePath", "target", "rel_path"] {
        if let Some(s) = value.get(key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn looks_mutating_tool(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("edit")
        || lower.contains("write")
        || lower.contains("patch")
        || lower.contains("create")
        || lower.contains("replace")
        || lower.contains("delete")
}

pub fn extract_compaction_memory(
    events: &[LoggedEvent],
    session_title: Option<&str>,
) -> Option<String> {
    let latest_summary = events.iter().rev().find_map(|logged| match &logged.event {
        SessionEvent::CompactionSummary { summary, .. } if !summary.trim().is_empty() => {
            Some((logged.seq.0, summary.trim()))
        }
        _ => None,
    });

    if let Some((summary_seq, base_summary)) = latest_summary {
        let mut trailing_users = Vec::new();
        let mut trailing_assistant = Vec::new();
        for logged in events.iter().filter(|e| e.seq.0 > summary_seq) {
            match &logged.event {
                SessionEvent::UserMessage {
                    source: InputSource::User,
                    content,
                } => {
                    let text = join_text_blocks(content);
                    if !text.is_empty() {
                        trailing_users.push(truncate_chars(&text, MAX_SNIPPET_CHARS));
                    }
                }
                SessionEvent::AssistantMessage { content, .. } => {
                    let text = join_text_blocks(content);
                    if !text.is_empty() {
                        trailing_assistant.push(truncate_chars(&text, MAX_NOTE_CHARS));
                    }
                }
                _ => {}
            }
        }

        let mut out = String::new();
        if !base_summary.starts_with(COMPACTED_MARKER) {
            out.push_str(COMPACTED_MARKER);
            out.push('\n');
        }
        out.push_str(base_summary);
        if !trailing_users.is_empty() || !trailing_assistant.is_empty() {
            out.push_str("\n\n## Recent turns after compaction\n");
            let start = trailing_users.len().saturating_sub(3);
            for item in &trailing_users[start..] {
                out.push_str("- User: ");
                out.push_str(item);
                out.push('\n');
            }
            let a_start = trailing_assistant.len().saturating_sub(2);
            for item in &trailing_assistant[a_start..] {
                out.push_str("- Assistant: ");
                out.push_str(item);
                out.push('\n');
            }
        }
        return Some(truncate_chars(&out, MAX_SUMMARY_CHARS));
    }

    let mut user_requests = Vec::new();
    let mut assistant_notes = Vec::new();
    let mut modified_files = BTreeSet::new();

    for logged in events {
        match &logged.event {
            SessionEvent::UserMessage {
                source: InputSource::User,
                content,
            } => {
                let text = join_text_blocks(content);
                if !text.is_empty() {
                    user_requests.push(truncate_chars(&text, MAX_SNIPPET_CHARS));
                }
            }
            SessionEvent::AssistantMessage {
                content,
                tool_calls,
                ..
            } => {
                let text = join_text_blocks(content);
                if !text.is_empty() {
                    assistant_notes.push(truncate_chars(&text, MAX_NOTE_CHARS));
                }
                for call in tool_calls {
                    if looks_mutating_tool(&call.name)
                        && let Some(path) = extract_path_from_args(&call.args)
                    {
                        modified_files.insert(path);
                    }
                }
            }
            SessionEvent::ToolCall { name, args, .. } => {
                if looks_mutating_tool(name)
                    && let Some(path) = extract_path_from_args(args)
                {
                    modified_files.insert(path);
                }
            }
            _ => {}
        }
    }

    if user_requests.is_empty() && assistant_notes.is_empty() {
        return None;
    }

    let mut out = String::new();
    out.push_str(COMPACTED_MARKER);
    out.push('\n');
    match session_title.map(str::trim).filter(|s| !s.is_empty()) {
        Some(title) => out.push_str(&format!(
            "Compacted memory from previous session: {title}\n"
        )),
        None => out.push_str("Compacted memory from previous session\n"),
    }

    if !user_requests.is_empty() {
        out.push_str("\n## Goal & user requests\n");
        let start = user_requests.len().saturating_sub(MAX_REQUESTS);
        for req in &user_requests[start..] {
            out.push_str("- ");
            out.push_str(req);
            out.push('\n');
        }
    }
    if !modified_files.is_empty() {
        out.push_str("\n## Modified files\n");
        for path in modified_files.iter().take(20) {
            out.push_str("- ");
            out.push_str(path);
            out.push('\n');
        }
    }
    if !assistant_notes.is_empty() {
        out.push_str("\n## Recent progress & decisions\n");
        let start = assistant_notes.len().saturating_sub(MAX_ASSISTANT_NOTES);
        for note in &assistant_notes[start..] {
            out.push_str("- ");
            out.push_str(note);
            out.push('\n');
        }
    }
    Some(truncate_chars(&out, MAX_SUMMARY_CHARS))
}

pub async fn compact_session_and_extract_memory(
    registry: &SessionRegistry,
    opener: &Arc<dyn SessionOpener>,
    session_id: &SessionId,
    focus: Option<String>,
    session_title: Option<&str>,
) -> anyhow::Result<Option<String>> {
    let initial_events = opener
        .read_session_events(session_id)
        .await
        .unwrap_or_default();

    let is_idle = registry
        .session_summary(session_id)
        .is_some_and(|summary| summary.status == SessionStatus::Idle);

    if is_idle && has_live_conversation(&initial_events) {
        let mut rx = registry.subscribe_agent_events();
        if registry.compact_with_focus(session_id, focus).is_ok() {
            let wait = async {
                loop {
                    match rx.recv().await {
                        Ok((ev_sid, event)) if ev_sid == *session_id => match event {
                            AgentEvent::ItemCompleted {
                                item: SessionItem::Compaction { .. },
                            }
                            | AgentEvent::Error { .. } => break,
                            _ => {}
                        },
                        Ok(_) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            };
            let _ = tokio::time::timeout(COMPACT_WAIT_TIMEOUT, wait).await;
        }
    }

    let events = opener
        .read_session_events(session_id)
        .await
        .unwrap_or(initial_events);
    Ok(extract_compaction_memory(&events, session_title))
}

pub async fn seed_session_with_compaction_memory(
    opener: &Arc<dyn SessionOpener>,
    new_session_id: &SessionId,
    summary: &str,
) -> anyhow::Result<()> {
    // Must run while no OpenedSession/SessionLock is held on new_session_id.
    let trimmed = summary.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    opener
        .append_session_event(
            new_session_id,
            SessionEvent::CompactionSummary {
                compaction_id: CompactionId::new(),
                replaced: SeqRange {
                    start: Seq(0),
                    end_inclusive: Seq(0),
                },
                summary: trimmed.to_string(),
            },
        )
        .await
}

pub async fn persist_handoff_memory(
    opener: &Arc<dyn SessionOpener>,
    project_root: &str,
    source_session_id: &SessionId,
    label: &str,
    summary: &str,
) -> bool {
    let trimmed = summary.trim();
    if trimmed.is_empty() {
        return false;
    }
    let clean_label = label.trim();
    let title = if clean_label.is_empty() {
        "Session handoff".to_string()
    } else {
        format!("Session handoff: {}", truncate_chars(clean_label, 80))
    };
    opener
        .save_memory(
            NewProjectMemory {
                project_root: project_root.to_string(),
                scope: MemoryScope::Workspace,
                kind: ProjectMemoryKind::Progress,
                title,
                body: trimmed.to_string(),
                source_session_id: Some(source_session_id.to_string()),
                pinned: false,
            },
            None,
        )
        .await
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use meerai_core::ToolCall;
    use meerai_session::{CallId, StreamDigest, Usage};

    fn logged(seq: u64, event: SessionEvent) -> LoggedEvent {
        LoggedEvent {
            seq: Seq(seq),
            ts_ms: seq,
            event,
        }
    }

    #[test]
    fn extract_returns_none_for_empty_session() {
        assert_eq!(extract_compaction_memory(&[], Some("Empty")), None);
    }

    #[test]
    fn extract_prefers_existing_compaction_summary_and_keeps_trailing_turns() {
        let events = vec![
            logged(
                1,
                SessionEvent::UserMessage {
                    source: InputSource::User,
                    content: vec![ContentBlock::Text("Old prompt".to_string())],
                },
            ),
            logged(
                2,
                SessionEvent::CompactionSummary {
                    compaction_id: CompactionId::new(),
                    replaced: SeqRange {
                        start: Seq(1),
                        end_inclusive: Seq(1),
                    },
                    summary: "Earlier goal: build tower defense path.".to_string(),
                },
            ),
            logged(
                3,
                SessionEvent::UserMessage {
                    source: InputSource::User,
                    content: vec![ContentBlock::Text("Add slow tower".to_string())],
                },
            ),
            logged(
                4,
                SessionEvent::AssistantMessage {
                    provider: "test".to_string(),
                    model: "m".to_string(),
                    content: vec![ContentBlock::Text("Added slow tower spec.".to_string())],
                    tool_calls: Vec::new(),
                    call_signatures: Vec::new(),
                    usage: Usage::default(),
                    stream_digest: StreamDigest::default(),
                },
            ),
        ];

        let summary = extract_compaction_memory(&events, Some("Tower Defense")).unwrap();
        assert!(summary.starts_with(COMPACTED_MARKER));
        assert!(summary.contains("Earlier goal: build tower defense path."));
        assert!(summary.contains("Add slow tower"));
        assert!(summary.contains("Added slow tower spec."));
        assert!(!summary.contains("Old prompt"));
    }

    #[test]
    fn extract_synthesizes_memory_without_compaction_summary() {
        let events = vec![
            logged(
                1,
                SessionEvent::UserMessage {
                    source: InputSource::User,
                    content: vec![ContentBlock::Text("Create map editor".to_string())],
                },
            ),
            logged(
                2,
                SessionEvent::ToolCall {
                    call_id: CallId::from_raw("c1"),
                    name: "write_file".to_string(),
                    args: r#"{"path":"src/map.ts"}"#.to_string(),
                },
            ),
            logged(
                3,
                SessionEvent::AssistantMessage {
                    provider: "test".to_string(),
                    model: "m".to_string(),
                    content: vec![ContentBlock::Text("Built initial grid editor.".to_string())],
                    tool_calls: vec![ToolCall {
                        id: "c1".to_string(),
                        name: "edit_file".to_string(),
                        args: r#"{"path":"src/path.ts"}"#.to_string(),
                    }],
                    call_signatures: Vec::new(),
                    usage: Usage::default(),
                    stream_digest: StreamDigest::default(),
                },
            ),
        ];

        let summary = extract_compaction_memory(&events, Some("Map Setup")).unwrap();
        assert!(summary.starts_with(COMPACTED_MARKER));
        assert!(summary.contains("Map Setup"));
        assert!(summary.contains("Create map editor"));
        assert!(summary.contains("src/map.ts"));
        assert!(summary.contains("src/path.ts"));
        assert!(summary.contains("Built initial grid editor."));
    }
}
