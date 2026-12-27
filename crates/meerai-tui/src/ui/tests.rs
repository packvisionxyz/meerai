use super::composer::render_composer_line;
use super::statusline::{format_compact_ms, format_compact_tokens, key_status_style};
use crate::input::TextInput;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use meerai_agents::events::RequestId;
use meerai_agents::{
    AgentEvent, ErrorCode, ItemDelta, ItemId, QuestionAnswer, QuestionPrompt, SessionItem,
    TurnEndReason, TurnId, Usage,
};
use meerai_common::providers::{ProviderCatalog, RuntimeProviderState};
use meerai_common::secrets::{Credential, MemorySecretStore, OAuthCredential, SecretStore};
use meerai_common::settings::AppSettings;
use meerai_policy::ApprovalMode;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use tokio::sync::mpsc;

use super::*;
use crate::app::AppDeps;
use crate::app::{HfModalReturn, HfModalTab};

fn test_app() -> AppState {
    let (tx, _rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    secrets.set_key("gemini", "test-key").unwrap();
    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    AppState::new(AppDeps {
        active_provider: "gemini".to_string(),
        model: "gemini-3.8-flash".to_string(),
        workspace_root: PathBuf::from("."),
        cmd_tx: tx,
        runtime,
        secrets,
        settings,
        config_dir: None,
    })
}

fn render_to_string_with_size(app: &mut AppState, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, app)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

fn render_rows_with_size(app: &mut AppState, width: u16, height: u16) -> Vec<String> {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, app)).unwrap();
    let cells: Vec<String> = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol().to_string())
        .collect();
    cells
        .chunks(width as usize)
        .map(|row| row.concat())
        .collect()
}

fn render_to_string(app: &mut AppState) -> String {
    render_to_string_with_size(app, 120, 28)
}

fn agent_definition(id: &str) -> AgentDefinition {
    AgentDefinition {
        id: id.to_string(),
        source: meerai_common::definitions::DefinitionSource::Agents,
        description: Some("Reviews changes".to_string()),
        model: None,
        steps: None,
        mode: meerai_common::definitions::AgentMode::All,
        enabled: true,
        permissions: Vec::new(),
        prompt: String::new(),
        path: PathBuf::from(format!(".agents/agents/{id}.md")),
        token_estimate: 0,
        warnings: Vec::new(),
        supporting_files: Vec::new(),
    }
}

fn skill_definition(id: &str) -> SkillDefinition {
    SkillDefinition {
        id: id.to_string(),
        source: meerai_common::definitions::DefinitionSource::Claude,
        description: Some("Delivers work".to_string()),
        model_invocable: true,
        body: String::new(),
        path: PathBuf::from(format!(".claude/skills/{id}/SKILL.md")),
        directory: PathBuf::from(format!(".claude/skills/{id}")),
        token_estimate: 0,
        warnings: Vec::new(),
        supporting_files: Vec::new(),
        embedded_files: std::collections::BTreeMap::new(),
    }
}

fn span_text(spans: &[Span<'_>]) -> String {
    spans.iter().map(|span| span.content.to_string()).collect()
}

#[test]
fn hides_sidebar_when_terminal_narrow_and_clears_hit_area() {
    let mut app = test_app();
    app.file_changes.push(crate::app::FileChangeEntry {
        status: "M".to_string(),
        path: "meerai-tui/src/ui.rs".to_string(),
        staged: false,
        unstaged: true,
    });

    let wide = render_to_string_with_size(&mut app, 120, 30);
    assert!(wide.contains("SESSION"));
    assert!(wide.contains("File Changes (1)"));
    assert!(app.visible_file_change_rows == 1);
    assert!(app.sidebar_changes_inner_area.width > 0);

    let narrow = render_to_string_with_size(&mut app, 90, 28);
    assert!(!narrow.contains("File Changes (1)"));
    assert_eq!(app.visible_file_change_rows, 0);
    assert_eq!(app.sidebar_changes_inner_area, Rect::default());
}

#[test]
fn sidebar_shows_update_and_the_hit_zone_runs_it() {
    let mut app = test_app();
    app.update_available = Some("9.9.9".to_string());
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("UPDATE  v9.9.9"));
    let hit = app.update_hit.expect("update hit zone");

    assert!(app.handle_mouse_event(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: hit.x + 1,
        row: hit.y,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }));
    assert!(app.tab().transcript.iter().any(|entry| matches!(
        entry,
        TranscriptEntry::System { text } if text.contains("9.9.9")
    )));
}

fn mouse(
    kind: crossterm::event::MouseEventKind,
    column: u16,
    row: u16,
) -> crossterm::event::MouseEvent {
    crossterm::event::MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn rust_diff_modal(list: crate::app::DiffListState) -> ActiveModal {
    ActiveModal::DiffView {
        file_index: 0,
        diff: crate::diff::FileDiffView {
            path: "src/first.rs".to_string(),
            status: "M".to_string(),
            additions: 1,
            deletions: 1,
            rows: vec![crate::diff::DiffRow {
                kind: DiffRowKind::Modified,
                left: Some(DiffCell {
                    line_no: Some(7),
                    text: "let count = 1;".to_string(),
                }),
                right: Some(DiffCell {
                    line_no: Some(7),
                    text: "let count = 2;".to_string(),
                }),
            }],
        },
        scroll: 0,
        list,
    }
}

fn row_symbols(buf: &ratatui::buffer::Buffer, width: u16, y: u16) -> Vec<char> {
    (0..width)
        .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
        .collect()
}

fn transcript_sample(app: &mut AppState) {
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "call-cache".to_string(),
            name: "code-shell".to_string(),
            args: "{\"command\":\"cargo test\"}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: Some("ok".to_string()),
            expanded: false,
        }));
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "done".to_string(),
        reasoning: "plan".to_string(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    app.tab_mut().turn_activity.insert(1, true);
}

fn screen_row(app: &AppState, needle: &str) -> u16 {
    (0..28)
        .find(|row| {
            app.screen_lines
                .get(*row as usize)
                .is_some_and(|line| line.join("").contains(needle))
        })
        .unwrap_or_else(|| panic!("row for {needle}"))
}

fn push_anchor_turn(app: &mut AppState, text: &str) {
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: text.to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: format!("{text} answer\n{}", "detail line\n".repeat(4)),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
}

fn mouse_event(
    kind: crossterm::event::MouseEventKind,
    column: u16,
    row: u16,
) -> crossterm::event::MouseEvent {
    crossterm::event::MouseEvent {
        kind,
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }
}

fn rail_text(row: &str, rail: Rect) -> String {
    row.chars()
        .skip(rail.x as usize)
        .take(rail.width as usize)
        .collect::<String>()
        .trim()
        .to_string()
}

fn mcp_view(name: &str, status: &str, error: Option<&str>) -> crate::app::McpServerView {
    crate::app::McpServerView {
        name: name.to_string(),
        kind: "stdio".to_string(),
        status: status.to_string(),
        tools: vec![format!("mcp__{name}__ping")],
        error: error.map(str::to_string),
    }
}
