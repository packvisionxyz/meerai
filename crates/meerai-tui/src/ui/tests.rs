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

#[test]
fn composer_drag_selects_text_and_delete_removes_it() {
    let mut app = test_app();
    app.tab_mut().input = "hello world".to_string();
    app.tab_mut().cursor = 0;
    render_to_string(&mut app);

    let input_area = app.composer_input_area;
    assert!(input_area.width > 0);
    assert!(app.composer_block_area.height > 0);

    assert!(app.handle_mouse_event(mouse(
        crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        input_area.x,
        input_area.y,
    )));
    assert!(app.handle_mouse_event(mouse(
        crossterm::event::MouseEventKind::Moved,
        input_area.x + 6,
        input_area.y,
    )));
    assert!(app.handle_mouse_event(mouse(
        crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left),
        input_area.x + 6,
        input_area.y,
    )));
    assert_eq!(app.composer_selection, Some((0, 6)));

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let cell = terminal
        .backend()
        .buffer()
        .cell((input_area.x, input_area.y))
        .unwrap();
    assert_eq!(cell.bg, ratatui::style::Color::White);
    assert_eq!(cell.fg, ratatui::style::Color::Black);

    assert!(app.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)));
    assert_eq!(app.tab().input, "world");
    assert_eq!(app.tab().cursor, 0);
    assert_eq!(app.composer_selection, None);
}

#[test]
fn sidebar_shows_the_workspace_without_duplicated_metrics() {
    let mut app = test_app();
    app.sidebar_diagnose_open = false;
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("dir"));
    assert!(!rendered.contains("tokens "));
    assert!(!rendered.contains("speed "));
    assert!(!rendered.contains("state "));
}

#[test]
fn clicking_a_sampling_tier_sets_the_effort() {
    use meerai_common::settings::EffortLevel;

    let mut app = test_app();
    app.modal = Some(ActiveModal::Sampling {
        effort: None,
        temperature: TextInput::default(),
        field: 1,
        error: None,
    });
    render_to_string(&mut app);
    let zone = app
        .modal_hit_zones
        .iter()
        .find(|zone| zone.kind == ModalHitKind::EffortTier(EffortLevel::Medium))
        .copied()
        .expect("medium tier hit zone");
    assert!(app.handle_mouse_event(mouse(
        crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        zone.rect.x,
        zone.rect.y,
    )));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling {
            effort: Some(EffortLevel::Medium),
            ..
        })
    ));
}

#[test]
fn opening_diagnose_keeps_the_session_block_visible() {
    let mut app = test_app();
    app.sidebar_diagnose_open = true;
    let rendered = render_to_string_with_size(&mut app, 120, 40);
    assert!(rendered.contains("DIAGNOSE [hide]"));
    assert!(rendered.contains("SESSION"));
    assert!(rendered.contains("AGENTS"));
    assert!(rendered.contains("TOOLS"));
}

#[test]
fn diagnose_block_reports_cache_hit_and_context_use() {
    use crate::app::UsageStats;

    let mut app = test_app();
    app.tab_mut().usage = UsageStats {
        prompt_tokens: Some(200),
        ..UsageStats::default()
    };
    app.sidebar_diagnose_open = true;
    let unreported = render_to_string(&mut app);
    assert!(
        unreported.contains("hit       n/a"),
        "a provider that reports no cache must not read as a 0% hit"
    );
    assert!(unreported.contains("write     n/a"));
    assert!(
        unreported.contains("cost      n/a"),
        "a model without catalog pricing must not read as a $0.0000 cost"
    );
    assert!(
        unreported.contains("speed     n/a"),
        "a session with no measured turn must not read as a 0.0 tok/s speed"
    );

    app.tab_mut().usage = UsageStats {
        prompt_tokens: Some(200),
        cached_tokens: Some(150),
        cache_creation_tokens: Some(20),
        est_cost_usd: Some(0.0042),
        ..UsageStats::default()
    };
    app.tab_mut().metrics.session_prompt_tokens = 400;
    app.tab_mut().metrics.session_cached_tokens = 100;
    app.tab_mut().metrics.last_tokens_per_sec = Some(42.53);
    app.tab_mut().metrics.last_turn_ms = Some(12_400);
    app.tab_mut().context = Some(meerai_session::ContextBreakdown {
        estimated_total_tokens: 500,
        context_window_tokens: 1000,
        memory_tokens: 120,
        tool_schemas_tokens: 340,
        ..meerai_session::ContextBreakdown::default()
    });

    app.sidebar_diagnose_open = false;
    let collapsed = render_to_string(&mut app);
    assert!(collapsed.contains("DIAGNOSE [show]"));
    assert!(!collapsed.contains("75.0%"));

    app.sidebar_diagnose_open = true;
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("DIAGNOSE [hide]"));
    assert!(rendered.contains("75.0% 150/200"));
    assert!(rendered.contains("cost      $0.0042"));
    assert!(
        rendered.contains("speed     42.5 tok/s"),
        "the diagnose block must report the measured output speed"
    );
    assert!(
        rendered.contains("12.4s"),
        "the diagnose block must report the last turn duration"
    );
    assert!(rendered.contains("20"));
    assert!(
        !rendered.contains("25.0% 100/400"),
        "the cache percentage must come from the last request, not the session total"
    );
    assert!(rendered.contains("50.0% 500/1k"));
    assert!(rendered.contains("120 tokens"));
    assert!(rendered.contains("340 tokens"));
}

#[test]
fn statusline_and_diagnose_show_live_turn_phase_stall_and_retry_error() {
    use meerai_agents::{StreamProbe, TurnActivity, TurnPhase};

    let now = meerai_core::env::now_millis();
    let mut app = test_app();
    app.sidebar_diagnose_open = true;
    app.tab_mut().is_running = true;
    app.tab_mut().metrics.turn_started_at = Some(std::time::Instant::now());
    app.tab_mut().live_turn_activity = Some(TurnActivity {
        turn_id: TurnId::from_raw("t-stall"),
        step: 3,
        phase: TurnPhase::LlmWaiting,
        detail: Some("openai".to_string()),
        phase_started_at_ms: now.saturating_sub(12_000),
        llm_ms: 45_000,
        tool_ms: 1_500,
        llm_requests: 3,
        llm_retries: 2,
        tool_calls: 2,
        last_provider_event_at_ms: Some(now.saturating_sub(8_000)),
        last_retry_error: Some("503 Service Unavailable".to_string()),
        stream: Some(StreamProbe {
            raw_frames: 1,
            first_frame_ms: Some(1_200),
            first_token_ms: None,
            first_frame_event: Some("message_start".to_string()),
            last_frame_event: Some("message_start".to_string()),
        }),
    });

    let rendered = render_to_string_with_size(&mut app, 120, 40);
    assert!(
        rendered.contains("llm: waiting"),
        "statusline must show current LLM waiting phase:\n{rendered}"
    );
    assert!(
        rendered.contains("1st 1.2s · 1f · idle "),
        "statusline must show wire first-frame timing and stream stall:\n{rendered}"
    );
    assert!(rendered.contains("phase     stall "));
    assert!(rendered.contains("llm       57.0s · 3q/2r"));
    assert!(rendered.contains("wire      1st 1.2s · 1f"));
    assert!(rendered.contains("tool run  1.5s · 2c · s3"));
    assert!(rendered.contains("last err  503 Service U"));

    app.tab_mut().live_turn_activity = Some(TurnActivity {
        turn_id: TurnId::from_raw("t-tool"),
        step: 3,
        phase: TurnPhase::RunningTools,
        detail: Some("code-shell".to_string()),
        phase_started_at_ms: now.saturating_sub(2_000),
        llm_ms: 57_000,
        tool_ms: 1_500,
        llm_requests: 3,
        llm_retries: 0,
        tool_calls: 3,
        last_provider_event_at_ms: Some(now.saturating_sub(2_000)),
        last_retry_error: None,
        stream: Some(StreamProbe {
            raw_frames: 12,
            first_frame_ms: Some(1_200),
            first_token_ms: Some(18_000),
            first_frame_event: Some("message_start".to_string()),
            last_frame_event: Some("message_stop".to_string()),
        }),
    });
    let tool_rendered = render_to_string_with_size(&mut app, 120, 40);
    assert!(tool_rendered.contains("tool: code-shell"));
    assert!(tool_rendered.contains("wire      1.2s/18.0s · 12f"));

    app.tab_mut().is_running = false;
    let settled = render_to_string_with_size(&mut app, 120, 40);
    assert!(settled.contains("idle · step 3"));
    assert!(settled.contains("57.0s · 3 req"));
}

#[test]
fn diagnose_phase_keeps_colon_across_compact_threshold() {
    use meerai_agents::{TurnActivity, TurnPhase};

    let now = meerai_core::env::now_millis();
    let mut app = test_app();
    app.sidebar_diagnose_open = true;
    app.tab_mut().is_running = true;

    app.tab_mut().live_turn_activity = Some(TurnActivity {
        turn_id: TurnId::from_raw("t-stream-short"),
        step: 1,
        phase: TurnPhase::LlmStreaming,
        detail: None,
        phase_started_at_ms: now.saturating_sub(3_000),
        llm_ms: 3_000,
        tool_ms: 0,
        llm_requests: 1,
        llm_retries: 0,
        tool_calls: 0,
        last_provider_event_at_ms: Some(now),
        last_retry_error: None,
        stream: None,
    });
    let short_rendered = render_to_string_with_size(&mut app, 132, 40);
    assert!(
        short_rendered.contains("phase     llm: streaming 3.0s"),
        "{short_rendered}"
    );

    app.tab_mut().live_turn_activity = Some(TurnActivity {
        turn_id: TurnId::from_raw("t-stream-long"),
        step: 1,
        phase: TurnPhase::LlmStreaming,
        detail: None,
        phase_started_at_ms: now.saturating_sub(10_900),
        llm_ms: 10_900,
        tool_ms: 0,
        llm_requests: 1,
        llm_retries: 0,
        tool_calls: 0,
        last_provider_event_at_ms: Some(now),
        last_retry_error: None,
        stream: None,
    });
    let long_rendered = render_to_string_with_size(&mut app, 132, 40);
    assert!(
        long_rendered.contains("phase     llm: stream 10.9s"),
        "{long_rendered}"
    );

    app.tab_mut().live_turn_activity = Some(TurnActivity {
        turn_id: TurnId::from_raw("t-stream-stall"),
        step: 1,
        phase: TurnPhase::LlmStreaming,
        detail: None,
        phase_started_at_ms: now.saturating_sub(12_000),
        llm_ms: 12_000,
        tool_ms: 0,
        llm_requests: 1,
        llm_retries: 0,
        tool_calls: 0,
        last_provider_event_at_ms: Some(now.saturating_sub(8_000)),
        last_retry_error: None,
        stream: None,
    });
    let stall_rendered = render_to_string_with_size(&mut app, 148, 40);
    assert!(
        stall_rendered.contains("phase     llm: stream idle "),
        "{stall_rendered}"
    );
    assert!(!stall_rendered.contains("phase     wait "));
}

#[test]
fn clicking_the_diagnose_header_toggles_the_block() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let mut app = test_app();
    let mut terminal = Terminal::new(TestBackend::new(120, 28)).expect("terminal");
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw sidebar");

    let head = app.sidebar_diagnose_head_area;
    assert!(head.width > 0 && head.height == 1);
    assert!(app.sidebar_diagnose_open);

    assert!(app.handle_mouse_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        head.x,
        head.y
    )));
    assert!(!app.sidebar_diagnose_open);

    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("redraw collapsed sidebar");
    let head = app.sidebar_diagnose_head_area;
    assert!(app.handle_mouse_event(mouse(MouseEventKind::Up(MouseButton::Left), head.x, head.y)));
    assert!(!app.sidebar_diagnose_open, "release must not toggle again");
}

#[test]
fn clicking_the_file_changes_header_toggles_the_block() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let mut app = test_app();
    app.file_changes.push(crate::app::FileChangeEntry {
        status: "M".to_string(),
        path: "src/lib.rs".to_string(),
        staged: false,
        unstaged: true,
    });
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("terminal");
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw sidebar");

    let head = app.sidebar_changes_head_area;
    assert!(head.width > 0 && head.height == 1);
    assert!(app.sidebar_changes_open);

    assert!(app.handle_mouse_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        head.x,
        head.y
    )));
    assert!(!app.sidebar_changes_open);
    let collapsed = render_to_string_with_size(&mut app, 120, 40);
    assert!(collapsed.contains("File Changes (1) [show]"));
    assert!(!collapsed.contains("src/lib.rs"));

    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("redraw collapsed sidebar");
    let head = app.sidebar_changes_head_area;
    assert!(app.handle_mouse_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        head.x,
        head.y
    )));
    assert!(app.sidebar_changes_open);
    let expanded = render_to_string_with_size(&mut app, 120, 40);
    assert!(expanded.contains("File Changes (1) [hide]"));
    assert!(expanded.contains("src/lib.rs"));
}

#[test]
fn user_bubble_renders_known_mentions_as_chips_and_keeps_unknown_tokens() {
    let mut app = test_app();
    app.skills = vec![skill_definition("orchestrate")];
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "@skill/orchestrate plan the work".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "@skill/missing keep this".to_string(),
        at_ms: 0,
    });

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("orchestrate plan the work"));
    assert!(!rendered.contains("@skill/orchestrate"));
    assert!(rendered.contains("@skill/missing keep this"));
}

#[test]
fn running_tools_expand_to_show_full_arguments() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "call-1".to_string(),
            name: "code-grep".to_string(),
            args: format!(
                "{{\"query\":\"{}\",\"target\":\"TARGET-VALUE\"}}",
                "x".repeat(80)
            ),
            status: ToolCallStatus::Running,
            output: None,
            expanded: false,
        }));
    app.tab_mut().turn_activity.insert(1, true);

    let collapsed = render_to_string(&mut app);
    assert!(collapsed.contains("Searching"));
    assert!(!collapsed.contains("TARGET-VALUE"));

    let row = (0..28)
        .find(|y| {
            app.screen_lines
                .get(*y as usize)
                .is_some_and(|line| line.join("").contains("Searching"))
        })
        .expect("tool row");
    let col = app.transcript_inner_area.x + 2;
    assert!(app.toggle_entry_at(col, row));

    let expanded = render_to_string(&mut app);
    assert!(expanded.contains("TARGET-VALUE"));
}

#[test]
fn session_picker_shows_delete_and_confirmation_hints() {
    let mut app = test_app();
    app.modal = Some(ActiveModal::SessionSelect {
        filter: TextInput::default(),
        selected: 0,
        sessions: vec![meerai_session::SessionSummary {
            id: meerai_session::SessionId::from_raw("ses-old"),
            dir: std::path::PathBuf::from("/tmp/ses-old"),
            cwd: std::path::PathBuf::from("/tmp/ses-old"),
            title: Some("Old".to_string()),
            model: None,
            created_at_ms: 1,
            updated_at_ms: 2,
            bytes: 0,
            parent_session_id: None,
        }],
        loading: false,
        error: None,
    });
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("ctrl+d delete"));

    app.session_delete_confirm = Some(meerai_session::SessionId::from_raw("ses-old"));
    let confirming = render_to_string(&mut app);
    assert!(confirming.contains("Press ctrl+d again to delete"));
}

#[test]
fn renders_command_palette_with_shortcuts() {
    let mut app = test_app();
    app.modal = Some(ActiveModal::CommandPalette {
        filter: TextInput::default(),
        selected: 0,
    });
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("Commands (ctrl+p)"));
    assert!(rendered.contains(" SESSION "));
    assert!(rendered.contains("New session tab"));
    assert!(rendered.contains("ctrl+n"));
    assert!(rendered.contains("filter commands"));
    assert!(rendered.contains("Enter run"));
}

#[test]
fn hover_highlights_the_row_under_the_pointer() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "inspect the file".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "call-1".to_string(),
            name: "code-read_file".to_string(),
            args: "{}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: None,
            expanded: false,
        }));
    app.tab_mut().turn_activity.insert(1, true);

    let _ = render_to_string(&mut app);
    let tool_row = (0..28)
        .find(|y| {
            app.screen_lines
                .get(*y as usize)
                .is_some_and(|line| line.join("").contains("Read"))
        })
        .expect("tool row");

    let pos = crate::app::ScreenPos {
        col: 10,
        row: tool_row,
    };
    assert_eq!(app.hovered_entry_at(pos), Some(1));

    let moved = app.handle_mouse_event(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Moved,
        column: pos.col,
        row: pos.row,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert!(moved);
    assert_eq!(app.hovered_entry, Some(1));

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    assert_eq!(
        buffer[(80, tool_row)].bg,
        crate::theme::Palette::default().surface_high,
        "hovered row uses the raised hover background"
    );

    let left = app.handle_mouse_event(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Moved,
        column: 10,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert!(left);
    assert_eq!(app.hovered_entry, None);
}

#[test]
fn clicking_a_tool_row_expands_and_collapses_its_output() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "read it".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "call-1".to_string(),
            name: "code-read_file".to_string(),
            args: "{}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: Some(
                (0..12)
                    .map(|index| format!("line-{index}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            expanded: false,
        }));
    app.tab_mut().turn_activity.insert(1, true);

    let collapsed = render_to_string(&mut app);
    assert!(collapsed.contains("+ Read"));
    assert!(collapsed.contains("line-11"));
    assert!(!collapsed.contains("line-0"));

    let row = (0..28)
        .find(|y| {
            app.screen_lines
                .get(*y as usize)
                .is_some_and(|line| line.join("").contains("Read"))
        })
        .expect("tool row");
    let col = app.transcript_inner_area.x + 2;
    assert!(app.toggle_entry_at(col, row));

    let expanded = render_to_string(&mut app);
    assert!(expanded.contains("- Read"));
    assert!(expanded.contains("line-11"));
    assert!(expanded.contains("line-0"));

    assert!(app.toggle_entry_at(col, row));
    let collapsed_again = render_to_string(&mut app);
    assert!(collapsed_again.contains("+ Read"));
    assert!(!collapsed_again.contains("line-0"));
}

#[test]
fn tool_runs_have_a_band_and_shaded_text_when_finished() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "run things".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "running".to_string(),
            name: "code-shell".to_string(),
            args: "{}".to_string(),
            status: ToolCallStatus::Running,
            output: None,
            expanded: false,
        }));
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "done".to_string(),
            name: "code-edit_file".to_string(),
            args: "{}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: None,
            expanded: false,
        }));
    app.tab_mut().turn_activity.insert(1, true);

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let palette = crate::theme::Palette::default();

    let locate = |needle: &str| -> (u16, u16) {
        for y in 0..28 {
            let text: String = (0..120).map(|x| buffer[(x, y)].symbol()).collect();
            if let Some(col) = text.find(needle) {
                return (col as u16, y);
            }
        }
        panic!("row for {needle}")
    };

    let (run_col, run_row) = locate("[running]");
    let (done_col, done_row) = locate("Edited");
    assert_eq!(
        buffer[(run_col, run_row)].bg,
        palette.surface,
        "running tool row keeps the raised band"
    );
    assert_eq!(
        buffer[(done_col, done_row)].bg,
        palette.surface,
        "finished tool row keeps the band"
    );
    assert_ne!(
        buffer[(run_col, run_row)].fg,
        buffer[(done_col, done_row)].fg,
        "finished tool rows use muted text"
    );
}

#[test]
fn renders_turn_digest_grouping_tools_and_thoughts() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "do the work".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: String::new(),
        reasoning: "plan the edit".to_string(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    for (name, status) in [
        ("code-shell", ToolCallStatus::Succeeded),
        ("code-read_file", ToolCallStatus::Succeeded),
        ("code-edit_file", ToolCallStatus::Succeeded),
    ] {
        app.tab_mut()
            .transcript
            .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
                call_id: format!("call-{name}"),
                name: name.to_string(),
                args: "{}".to_string(),
                status,
                output: None,
                expanded: false,
            }));
    }

    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "All done.".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Error {
        text: "boom".to_string(),
        expanded: false,
    });

    let collapsed = render_to_string(&mut app);
    assert!(
        collapsed.contains("+ 1 command · 1 read · 1 edit · 1 thought"),
        "{collapsed}"
    );
    assert!(!collapsed.contains("Thought (1 line)"));
    assert!(!collapsed.contains("Ran"));
    assert!(collapsed.contains("All done."));
    assert!(collapsed.contains("[error]"));

    app.tab_mut().turn_activity.insert(1, true);
    let expanded = render_to_string(&mut app);
    assert!(expanded.contains("- 1 command · 1 read · 1 edit · 1 thought"));
    assert!(expanded.contains("+ Thought (1 line)"));
    assert!(expanded.contains("Ran {}"));
}

#[test]
fn clicking_the_digest_expands_and_collapses_turn_activity() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "call-1".to_string(),
            name: "code-grep".to_string(),
            args: "{}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: None,
            expanded: false,
        }));

    let collapsed = render_to_string(&mut app);
    assert!(collapsed.contains("+ 1 tool"));
    assert!(!collapsed.contains("Searched"));

    let zone = app
        .digest_hit_zones
        .iter()
        .find(|zone| zone.entry_idx == 1)
        .copied()
        .expect("digest hit zone");
    let col = app.transcript_inner_area.x + 2;
    let row = app.transcript_inner_area.y + zone.start_line as u16;
    assert!(app.handle_mouse_event(mouse(MouseEventKind::Down(MouseButton::Left), col, row)));
    assert!(app.handle_mouse_event(mouse(MouseEventKind::Up(MouseButton::Left), col, row)));
    assert_eq!(app.tab().turn_activity.get(&1), Some(&true));

    let expanded = render_to_string(&mut app);
    assert!(expanded.contains("Searched"));

    let zone = app.digest_hit_zones[0];
    let row = app.transcript_inner_area.y + zone.start_line as u16;
    assert!(app.handle_mouse_event(mouse(MouseEventKind::Down(MouseButton::Left), col, row)));
    assert!(app.handle_mouse_event(mouse(MouseEventKind::Up(MouseButton::Left), col, row)));
    assert_eq!(app.tab().turn_activity.get(&1), Some(&false));
    let recollapsed = render_to_string(&mut app);
    assert!(!recollapsed.contains("Searched"));
}

#[test]
fn subagent_opens_a_full_child_conversation_view() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::Subagent(Box::new(
            crate::app::SubagentEntry {
                id: "sub-1".to_string(),
                name: None,
                agent: "explore".to_string(),
                status: ToolCallStatus::Succeeded,
                report: Some("final report".to_string()),
                child_session_id: Some("ses-child".to_string()),
                model: None,
                approval_mode: "ask".to_string(),
                steps_used: 0,
                max_steps: 0,
                usage: Default::default(),
                est_cost_usd: None,
                active_tool: None,
                expanded: false,
                nested: None,
                nested_refreshed_at: None,
                nested_loading: false,
            },
        )));
    app.tab_mut().turn_activity.insert(1, true);

    let collapsed = render_to_string(&mut app);
    assert!(collapsed.contains("+ [subagent] explore [ok]"));
    assert!(collapsed.contains("final report"));

    let zone = app
        .thinking_hit_zones
        .iter()
        .find(|zone| zone.entry_idx == 1)
        .copied()
        .expect("subagent hit zone");
    let col = app.transcript_inner_area.x + 2;
    let row = app.transcript_inner_area.y + zone.start_line as u16;
    assert!(app.toggle_entry_at(col, row));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::RunDetail {
            run: RunTarget::Subagent(1),
            ..
        })
    ));
    let Some(TranscriptEntry::Subagent(entry)) = app.tab().transcript.get(1) else {
        panic!("subagent entry");
    };
    assert!(
        !entry.expanded,
        "the child view must not expand the transcript row"
    );

    let loading = render_to_string(&mut app);
    assert!(loading.contains("loading conversation…"));

    if let Some(TranscriptEntry::Subagent(entry)) = app.tab_mut().transcript.get_mut(1) {
        entry.nested_loading = false;
        entry.nested = Some(vec![
            TranscriptEntry::User {
                text: "find the bug".to_string(),
                at_ms: 0,
            },
            TranscriptEntry::Assistant {
                text: "Found it.".to_string(),
                reasoning: "checking".to_string(),
                streaming: false,
                reasoning_expanded: false,
                at_ms: 0,
            },
            TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
                call_id: "c1".to_string(),
                name: "code-grep".to_string(),
                args: "{}".to_string(),
                status: ToolCallStatus::Succeeded,
                output: Some("src/lib.rs:10".to_string()),
                expanded: false,
            }),
        ]);
    }
    app.tab_mut().transcript_version = app.tab().transcript_version.wrapping_add(1);
    let expanded = render_to_string(&mut app);
    assert!(expanded.contains("find the bug"));
    assert!(expanded.contains("Thought (1 line)"));
    assert!(expanded.contains("checking"));
    assert!(expanded.contains("Found it."));
    assert!(expanded.contains("Searched"));
    assert!(!expanded.contains("final report"));

    app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(app.modal.is_none());
    let recollapsed = render_to_string(&mut app);
    assert!(recollapsed.contains("final report"));
    assert!(!recollapsed.contains("find the bug"));
}

#[test]
fn subagent_overlay_drag_copies_selected_text() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let mut app = test_app();
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::Subagent(Box::new(
            crate::app::SubagentEntry {
                id: "sub-copy".to_string(),
                name: None,
                agent: "explore".to_string(),
                status: ToolCallStatus::Succeeded,
                report: None,
                child_session_id: Some("ses-child".to_string()),
                model: None,
                approval_mode: "ask".to_string(),
                steps_used: 1,
                max_steps: 4,
                usage: Default::default(),
                est_cost_usd: None,
                active_tool: None,
                expanded: false,
                nested: Some(vec![
                    TranscriptEntry::User {
                        text: "find the bug".to_string(),
                        at_ms: 0,
                    },
                    TranscriptEntry::Assistant {
                        text: "Found it.".to_string(),
                        reasoning: "checking".to_string(),
                        streaming: false,
                        reasoning_expanded: false,
                        at_ms: 0,
                    },
                ]),
                nested_refreshed_at: None,
                nested_loading: false,
            },
        )));
    app.modal = Some(ActiveModal::RunDetail {
        run: RunTarget::Subagent(0),
        selected: 0,
        scroll: 0,
    });

    let _ = render_to_string(&mut app);
    let (body, scroll, start_line, end_line) = {
        let cache = &app.subagent_view_cache;
        let start = cache
            .doc_lines
            .iter()
            .position(|line| line.text.contains("find the bug"))
            .expect("user line");
        let end = cache
            .doc_lines
            .iter()
            .position(|line| line.text.contains("Found it."))
            .expect("assistant line");
        (cache.body, cache.scroll, start, end)
    };
    assert!(start_line >= scroll && end_line >= scroll);
    let start_row = body.y + (start_line - scroll) as u16;
    let end_row = body.y + (end_line - scroll) as u16;
    assert!(start_row < body.y + body.height);
    assert!(end_row < body.y + body.height);

    app.handle_mouse_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        body.x + 2,
        start_row,
    ));
    app.handle_mouse_event(mouse(
        MouseEventKind::Drag(MouseButton::Left),
        body.x + body.width - 2,
        end_row,
    ));
    app.handle_mouse_event(mouse(
        MouseEventKind::Up(MouseButton::Left),
        body.x + body.width - 2,
        end_row,
    ));

    let copied = app.last_copied_text.clone().unwrap_or_default();
    assert!(copied.contains("find the bug"), "{copied:?}");
    assert!(copied.contains("Found it."), "{copied:?}");
}

#[test]
fn sidebar_lists_subagents_without_click_actions() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::Subagent(Box::new(
            crate::app::SubagentEntry {
                id: "sub-sidebar".to_string(),
                name: None,
                agent: "explore".to_string(),
                status: ToolCallStatus::Running,
                report: None,
                child_session_id: Some("ses-child".to_string()),
                model: None,
                approval_mode: "ask".to_string(),
                steps_used: 2,
                max_steps: 16,
                usage: Default::default(),
                est_cost_usd: None,
                active_tool: Some("code-grep".to_string()),
                expanded: false,
                nested: None,
                nested_refreshed_at: None,
                nested_loading: false,
            },
        )));
    app.tab_mut().turn_activity.insert(1, true);

    let rendered = render_to_string_with_size(&mut app, 120, 40);
    assert!(rendered.contains("AGENTS"));
    assert!(rendered.contains("explore"));
    assert!(rendered.contains("[running]"));
    assert!(rendered.contains("2/16"));
}

#[test]
fn digest_counts_acp_run_as_agent() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "acp-1".to_string(),
            name: "acp-run".to_string(),
            args: "{\"agent\":\"agy\",\"task\":\"fix it\"}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: None,
            expanded: false,
        }));
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("+ 1 agent"), "{rendered}");
    assert!(!rendered.contains("1 tool"), "{rendered}");
}

#[test]
fn digest_uses_gerunds_for_active_work() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "c1".to_string(),
            name: "code-read_file".to_string(),
            args: "{\"path\":\"src/lib.rs\"}".to_string(),
            status: ToolCallStatus::Running,
            output: None,
            expanded: false,
        }));
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("+ Reading 1"), "{rendered}");
}

#[test]
fn digest_hover_marks_summary_for_text_highlight() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "c1".to_string(),
            name: "code-grep".to_string(),
            args: "{}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: None,
            expanded: false,
        }));
    let _ = render_to_string(&mut app);
    let zone = app.digest_hit_zones[0];
    let col = app.transcript_inner_area.x + 4;
    let row = app.transcript_inner_area.y + zone.start_line as u16;
    let _ = app.handle_mouse_event(mouse(crossterm::event::MouseEventKind::Moved, col, row));
    let _ = render_to_string(&mut app);
    assert_eq!(app.hovered_digest, Some(1));
}

#[test]
fn expanded_edit_renders_colored_diff_with_counts() {
    let mut app = test_app();
    let diff = "Edited src/lib.rs\n\n--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1,2 +1,2 @@\n fn main() {\n-    old();\n+    new();\n }\n";
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "e1".to_string(),
            name: "code-edit_file".to_string(),
            args: "{\"path\":\"src/lib.rs\",\"old_string\":\"old\",\"new_string\":\"new\"}"
                .to_string(),
            status: ToolCallStatus::Succeeded,
            output: Some(diff.to_string()),
            expanded: false,
        }));
    app.tab_mut().turn_activity.insert(0, true);

    let collapsed = render_to_string(&mut app);
    assert!(collapsed.contains("+ Edited src/lib.rs [ok] +1 -1"));
    assert!(!collapsed.contains("new();"));

    let row = (0..28)
        .find(|y| {
            app.screen_lines
                .get(*y as usize)
                .is_some_and(|line| line.join("").contains("Edited"))
        })
        .expect("edit row");
    let col = app.transcript_inner_area.x + 2;
    assert!(app.toggle_entry_at(col, row));

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let palette = crate::theme::Palette::default();
    let find = |needle: &str| -> u16 {
        for y in 0..28 {
            let text: String = (0..120).map(|x| buffer[(x, y)].symbol()).collect();
            if text.contains(needle) {
                return y;
            }
        }
        panic!("row for {needle}");
    };
    let row_has_fg =
        |row: u16, color: ratatui::style::Color| (0..120).any(|x| buffer[(x, row)].fg == color);
    assert!(row_has_fg(find("old();"), palette.diff_removed));
    assert!(row_has_fg(find("new();"), palette.diff_added));

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("- Edited src/lib.rs [ok] +1 -1"));
    assert!(rendered.contains("@@ -1,2 +1,2 @@"));
}

#[test]
fn statusline_shows_the_running_agent_count() {
    let mut app = test_app();
    app.tab_mut().is_running = true;
    app.tab_mut().active_tool = Some("subagent-run".to_string());
    for (id, agent) in [("s1", "explore"), ("s2", "build")] {
        app.tab_mut()
            .transcript
            .push(TranscriptEntry::Subagent(Box::new(
                crate::app::SubagentEntry {
                    id: id.to_string(),
                    name: None,
                    agent: agent.to_string(),
                    status: ToolCallStatus::Running,
                    report: None,
                    child_session_id: None,
                    model: None,
                    approval_mode: "ask".to_string(),
                    steps_used: 0,
                    max_steps: 0,
                    usage: Default::default(),
                    est_cost_usd: None,
                    active_tool: None,
                    expanded: false,
                    nested: None,
                    nested_refreshed_at: None,
                    nested_loading: false,
                },
            )));
    }
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("2 agents"));
    assert!(rendered.contains("subagent-run"));
}

#[test]
fn paints_sidebar_panel_and_user_band_without_main_borders() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "highlight me".to_string(),
        at_ms: 0,
    });
    app.file_changes.push(crate::app::FileChangeEntry {
        status: "M".to_string(),
        path: "src/main.rs".to_string(),
        staged: false,
        unstaged: true,
    });

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer().clone();

    let surface = crate::theme::Palette::default().surface;
    assert_eq!(buffer[(110, 4)].bg, surface, "sidebar panel background");

    let band_row = (0..28)
        .find(|y| {
            (0..100).any(|x| {
                let mut symbol = String::new();
                symbol.push_str(buffer[(x, *y)].symbol());
                symbol == "▌"
            })
        })
        .expect("user band row");
    assert_eq!(buffer[(80, band_row)].bg, surface, "user band background");

    let rendered: String = (0..28)
        .flat_map(|y| (0..120).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(!rendered.contains('┌'), "no box border in the main layout");
}

#[test]
fn renders_transcript_completion_and_statusline() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "Explain Cargo.toml".to_string(),
        at_ms: 0,
    });
    let turn_id = TurnId::from_raw("turn-ui-render");
    app.handle_agent_event(AgentEvent::TurnStarted {
        turn_id: turn_id.clone(),
        model: "gemini::gemini-3.8-flash".to_string(),
    });
    let message_id = ItemId::from_raw("item-ui-render");
    app.handle_agent_event(AgentEvent::ItemStarted {
        item: SessionItem::AgentMessage {
            id: message_id.clone(),
            text: String::new(),
        },
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: message_id.clone(),
        delta: ItemDelta::AgentText("Sure thing.".to_string()),
    });
    app.handle_agent_event(AgentEvent::UsageUpdated {
        usage: Usage {
            prompt_tokens: Some(100),
            completion_tokens: Some(25),
            total_tokens: Some(125),
            cached_tokens: Some(40),
            cache_creation_tokens: None,
        },
        cumulative: Usage {
            prompt_tokens: Some(200),
            completion_tokens: Some(25),
            total_tokens: Some(225),
            cached_tokens: Some(80),
            cache_creation_tokens: None,
        },
        est_cost_usd: None,
        tokens_per_sec: None,
    });
    app.handle_agent_event(AgentEvent::ItemCompleted {
        item: SessionItem::AgentMessage {
            id: message_id,
            text: "Sure thing.".to_string(),
        },
    });
    app.handle_agent_event(AgentEvent::TurnCompleted {
        turn_id,
        reason: TurnEndReason::Completed,
    });

    app.tab_mut().metrics.last_tokens_per_sec = Some(42.5);
    app.tab_mut().metrics.last_ttft_ms = Some(310);
    app.tab_mut().metrics.last_turn_ms = Some(1400);

    app.handle_key_event(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
    assert!(app.completion.is_active());
    app.sidebar_diagnose_open = true;

    let rendered = render_to_string_with_size(&mut app, 120, 40);
    assert!(rendered.contains("INS"));
    assert!(rendered.contains("gemini / gemini-3.8-flash"));
    assert!(rendered.contains("[saved]"));
    assert!(rendered.contains("42.5 tok/s"));
    assert!(rendered.contains("1.4s"));
    assert!(rendered.contains("meerai"));
    assert!(!rendered.contains("> You"));
    assert!(!rendered.contains("◆ Assistant"));
    assert!(rendered.contains("SESSION"));
    assert!(rendered.contains("MCP"));
    assert!(rendered.contains("AGENTS"));
    assert!(rendered.contains("TOOLS"));
    assert!(rendered.contains("File Changes"));
    assert!(rendered.contains("DIAGNOSE [hide]"));
    assert!(rendered.contains("↑100 ↓25"));
    assert!(rendered.contains("40.0% 40/100"));
    assert!(
        !rendered.contains("40.0% 80/200"),
        "the diagnose block must show the last request, not the cumulative cache ratio"
    );
    assert!(
        !rendered.contains("session ↑"),
        "token totals belong to the diagnose block only"
    );
    assert!(!rendered.contains("Σ125"));
}

#[test]
fn renders_agent_and_skill_mention_badges() {
    use meerai_common::definitions::{AgentDefinition, DefinitionSource, SkillDefinition};

    let mut app = test_app();
    app.agents = vec![AgentDefinition {
        id: "reviewer".to_string(),
        source: DefinitionSource::Agents,
        description: Some(
            "Reviews changes and reports the highest-risk findings first.".to_string(),
        ),
        model: None,
        steps: None,
        mode: meerai_common::definitions::AgentMode::All,
        enabled: true,
        permissions: Vec::new(),
        prompt: String::new(),
        path: PathBuf::from(".agents/agents/reviewer.md"),
        token_estimate: 0,
        warnings: Vec::new(),
        supporting_files: Vec::new(),
    }];
    app.skills = vec![SkillDefinition {
        id: "reviewer".to_string(),
        source: DefinitionSource::Claude,
        description: Some("Plans a change and verifies the final result.".to_string()),
        model_invocable: true,
        body: String::new(),
        path: PathBuf::from(".claude/skills/reviewer/SKILL.md"),
        directory: PathBuf::from(".claude/skills/reviewer"),
        token_estimate: 0,
        warnings: Vec::new(),
        supporting_files: Vec::new(),
        embedded_files: std::collections::BTreeMap::new(),
    }];

    for ch in "@reviewer".chars() {
        app.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    assert!(app.completion.is_active());

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("Mentions"));
    assert!(rendered.contains("reviewer"));
    assert!(rendered.contains("agent reviewer"));
    assert!(rendered.contains("skill reviewer"));
    assert!(rendered.contains(".agents — Reviews changes"));
    assert!(rendered.contains(".claude — Plans a change"));
    assert!(!rendered.contains("@agent/reviewer"));
    assert!(!rendered.contains("@skill/reviewer"));
}

#[test]
fn composer_renders_prompt_without_a_marker() {
    let mut app = test_app();
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("Ask meerai anything"));
    assert!(!rendered.contains("❯"));
}

#[test]
fn composer_renders_known_mention_chips() {
    let agents = vec![agent_definition("reviewer")];
    let skills = vec![skill_definition("deliver")];

    let (spans, cursor) = render_composer_line("@skill/deliver", Some(14), &agents, &skills);
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].content, "deliver");
    assert_eq!(spans[0].style.fg, Some(theme::p().warning));
    assert!(spans[0].style.add_modifier.contains(Modifier::BOLD));
    assert_eq!(cursor, 7);

    let (spans, cursor) = render_composer_line("@agent/reviewer", Some(15), &agents, &skills);
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].content, "reviewer");
    assert_eq!(spans[0].style.fg, Some(theme::p().accent));
    assert!(spans[0].style.add_modifier.contains(Modifier::BOLD));
    assert_eq!(cursor, 8);
}

#[test]
fn composer_keeps_unknown_and_partial_mentions_raw() {
    let agents = vec![agent_definition("reviewer")];
    let skills = vec![skill_definition("deliver")];

    let (spans, cursor) = render_composer_line("@skill/doesnotexist", Some(19), &agents, &skills);
    assert_eq!(span_text(&spans), "@skill/doesnotexist");
    assert_eq!(cursor, 19);

    let (spans, cursor) = render_composer_line("@skill/del", Some(10), &agents, &skills);
    assert_eq!(span_text(&spans), "@skill/del");
    assert_eq!(cursor, 10);

    let (spans, _) = render_composer_line("@agent/nope @skill/deliver", None, &agents, &skills);
    assert_eq!(span_text(&spans), "@agent/nope deliver");
}

#[test]
fn composer_renders_multiple_chips_and_surrounding_text() {
    let agents = vec![agent_definition("reviewer")];
    let skills = vec![skill_definition("deliver")];

    let line = "run @skill/deliver then @agent/reviewer now";
    let (spans, _) = render_composer_line(line, None, &agents, &skills);
    let texts: Vec<String> = spans.iter().map(|span| span.content.to_string()).collect();
    assert_eq!(texts, vec!["run ", "deliver", " then ", "reviewer", " now"]);
    assert_eq!(span_text(&spans), "run deliver then reviewer now");
    assert_eq!(spans[1].style.fg, Some(theme::p().warning));
    assert_eq!(spans[3].style.fg, Some(theme::p().accent));
}

#[test]
fn composer_cursor_column_uses_chip_display_width() {
    let agents = vec![agent_definition("reviewer")];
    let skills = vec![skill_definition("deliver")];
    let line = "x @skill/deliver";

    let (_, before) = render_composer_line(line, Some(2), &agents, &skills);
    assert_eq!(before, 2);

    let (_, inside) = render_composer_line(line, Some(6), &agents, &skills);
    assert_eq!(inside, 9);

    let (_, after) = render_composer_line(line, Some(line.chars().count()), &agents, &skills);
    assert_eq!(after, 9);

    let (_, middle) = render_composer_line(line, Some(4), &agents, &skills);
    assert_eq!(middle, 9);
}

#[test]
fn composer_cursor_keeps_multiline_row_and_chip_columns() {
    let mut app = test_app();
    app.skills = vec![skill_definition("deliver")];
    let input = "first line\nrun @skill/deliver";
    app.tab_mut().input = input.to_string();
    app.tab_mut().cursor = input.len();

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();

    let area = app.composer_input_area;
    let cursor = terminal.backend().cursor_position();
    assert_eq!(cursor.x, area.x + "run deliver".len() as u16);
    assert_eq!(cursor.y, area.y + 1);
}

#[test]
fn composer_cursor_sits_right_after_a_selected_skill_chip() {
    let mut app = test_app();
    app.skills = vec![skill_definition("deliver")];
    let input = "@skill/deliver ";
    app.tab_mut().input = input.to_string();
    app.tab_mut().cursor = input.len();

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();

    let area = app.composer_input_area;
    let cursor = terminal.backend().cursor_position();
    assert_eq!(cursor.x, area.x + "deliver ".len() as u16);
    assert_eq!(cursor.y, area.y);
}

#[test]
fn composer_rows_counts_wrapped_and_explicit_rows() {
    let agents: Vec<meerai_common::definitions::AgentDefinition> = Vec::new();
    let skills: Vec<meerai_common::definitions::SkillDefinition> = Vec::new();
    let rows = |input, width| super::composer::composer_rows(input, width, &agents, &skills);
    assert_eq!(rows("", 10), 1);
    assert_eq!(rows("short", 10), 1);
    assert_eq!(rows("abcdefghijklmno", 10), 2);
    assert_eq!(rows("a\nbbbbbbbbbbbb", 10), 3);
    assert_eq!(rows("a\nb\nc", 10), 3);
    assert_eq!(rows("aa bb cc", 5), 2);
    assert_eq!(rows("a bbbbbbbbbbbbbbbb", 10), 3);
}

#[test]
fn composer_word_wraps_at_spaces_and_maps_rows() {
    let agents: Vec<meerai_common::definitions::AgentDefinition> = Vec::new();
    let skills: Vec<meerai_common::definitions::SkillDefinition> = Vec::new();
    let input = "alpha beta gamma delta";
    let row = |index| super::composer::composer_row(input, 0, 10, index, &agents, &skills);
    let bounds = |index| {
        let row = row(index);
        (row.logical_line, row.start)
    };
    assert_eq!(bounds(0), (0, 0));
    assert_eq!(bounds(1), (0, 11));
    assert_eq!(bounds(2), (0, 17));
    assert_eq!(bounds(3), (0, 17));
}

#[test]
fn composer_wraps_a_long_prompt_across_rows() {
    let mut app = test_app();
    app.mode = InputMode::Insert;
    let prompt = "wrap ".repeat(40);
    app.tab_mut().input = prompt.clone();
    app.tab_mut().cursor = prompt.len();

    let rendered = render_to_string_with_size(&mut app, 60, 24);
    assert!(app.composer_input_area.height >= 2);
    assert!(rendered.contains("wrap wrap wrap"));
}

#[test]
fn markdown_keeps_single_newlines_as_line_breaks() {
    let lines = crate::markdown::render("first line\nsecond line\nthird line", 80);
    let rows: Vec<String> = lines.iter().map(|line| span_text(&line.spans)).collect();
    assert_eq!(rows, vec!["first line", "second line", "third line"]);
}

#[test]
fn question_entry_renders_prompt_and_selected_answer() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::Question {
        request_id: "req-1".to_string(),
        questions: vec![QuestionPrompt {
            header: "Update scope".to_string(),
            question: "Code or docs?".to_string(),
            options: Vec::new(),
            multiple: false,
        }],
        answers: Some(vec![QuestionAnswer {
            header: "Update scope".to_string(),
            selected: vec!["Code + docs".to_string()],
        }]),
        resolved: true,
    });
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("? Update scope"));
    assert!(rendered.contains("Code or docs?"));
    assert!(rendered.contains("✓ Code + docs"));
}

#[test]
fn transcript_screen_has_blank_rows_between_messages_and_paragraphs() {
    let mut app = test_app();
    app.tab_mut().transcript = vec![
        TranscriptEntry::User {
            text: "first message".to_string(),
            at_ms: 0,
        },
        TranscriptEntry::Assistant {
            text: "para one\n\npara two".to_string(),
            reasoning: String::new(),
            streaming: false,
            reasoning_expanded: false,
            at_ms: 0,
        },
    ];
    let rows = render_rows_with_size(&mut app, 70, 30);
    let find = |needle: &str| rows.iter().position(|row| row.contains(needle)).unwrap();
    let user = find("▌ first message");
    let para_one = find("para one");
    let para_two = find("para two");
    assert_eq!(para_one, user + 3, "rows: {rows:#?}");
    assert!(para_two > para_one + 1, "rows: {rows:#?}");
}

#[test]
fn statusline_renders_approval_mode_badge() {
    let mut app = test_app();
    app.tab_mut().approval_mode = ApprovalMode::Ask;
    let ask = render_to_string(&mut app);
    assert!(ask.contains("ASK"));
    assert!(ask.contains("INS"));

    app.tab_mut().approval_mode = ApprovalMode::Auto;
    assert!(render_to_string(&mut app).contains("AUTO"));

    app.tab_mut().approval_mode = ApprovalMode::Plan;
    assert!(render_to_string(&mut app).contains("PLAN"));
}

#[test]
fn acp_tab_renders_backend_badge_and_external_agent_header() {
    let mut app = test_app();
    assert!(render_to_string(&mut app).contains("gemini / gemini-3.8-flash"));

    app.tab_mut().backend = crate::Backend::Acp {
        preset: "agy".to_string(),
        remote_session_id: None,
    };
    app.tab_mut().model.clear();
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("ACP:agy"));
    assert!(rendered.contains("agy (acp)"));
    assert!(rendered.contains("policy not applied"));
    assert!(rendered.contains("ASK"));
    assert!(!rendered.contains("gemini / gemini-3.8-flash"));
}

#[test]
fn initial_acp_backend_renders_badge_and_header() {
    let mut app = test_app();
    app.set_initial_session(
        meerai_session::SessionId::from_raw("sess-acp-launch"),
        Some("ACP launch".to_string()),
        crate::Backend::Acp {
            preset: "agy".to_string(),
            remote_session_id: None,
        },
        Vec::new(),
        &[],
        ApprovalMode::Ask,
    );

    assert!(app.tab().is_acp());
    assert_eq!(app.tab().acp_preset(), Some("agy"));

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("ACP:agy"));
    assert!(rendered.contains("agy (acp)"));
    assert!(rendered.contains("policy not applied"));
}

#[test]
fn acp_tab_renders_reported_model_in_header_and_composer() {
    let mut app = test_app();
    app.tab_mut().backend = crate::Backend::Acp {
        preset: "claude".to_string(),
        remote_session_id: None,
    };
    app.tab_mut().model = "Claude Sonnet 4.6".to_string();
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("claude (acp · Claude Sonnet 4.6)"));
}

#[test]
fn renders_approval_overlay_with_preview_and_key_hints() {
    use meerai_agents::events::{ApprovalKind, ApprovalPreview, ApprovalRequest, RequestId};
    use meerai_core::EffectClass;

    let mut app = test_app();
    let request = ApprovalRequest {
        request_id: RequestId::from_raw("req-ui"),
        turn_id: TurnId::from_raw("turn-ui-approval"),
        kind: ApprovalKind::ToolCall,
        preview: ApprovalPreview {
            title: "edit: src/main.rs".to_string(),
            detail: "tool: code-write_file\neffect: write\nresource: src/main.rs".to_string(),
        },
        effect: Some(EffectClass::Write),
    };
    app.handle_agent_event(AgentEvent::ApprovalRequested { request });

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("Approval required"));
    assert!(rendered.contains("edit: src/main.rs"));
    assert!(rendered.contains("kind: tool call · effect: write"));
    assert!(rendered.contains("resource: src/main.rs"));
    assert!(rendered.contains("y accept"));
    assert!(rendered.contains("t turn"));
    assert!(rendered.contains("a session"));
    assert!(rendered.contains("c cancel"));

    app.handle_key_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE));
    let editing = render_to_string(&mut app);
    assert!(editing.contains("Reason"));
    assert!(editing.contains("Enter:send decline reason"));

    app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    let second = ApprovalRequest {
        request_id: RequestId::from_raw("req-ui-2"),
        turn_id: TurnId::from_raw("turn-ui-approval"),
        kind: ApprovalKind::ToolCall,
        preview: ApprovalPreview {
            title: "shell: cargo test".to_string(),
            detail: "tool: code-shell\neffect: execute".to_string(),
        },
        effect: Some(EffectClass::Execute),
    };
    app.handle_agent_event(AgentEvent::ApprovalRequested { request: second });
    let queued = render_to_string(&mut app);
    assert!(queued.contains("Approval required (2)"));
    assert!(queued.contains("edit: src/main.rs"));
    assert!(!queued.contains("shell: cargo test"));
}

#[test]
fn formats_compact_tokens_and_ms() {
    assert_eq!(format_compact_tokens(0), "0");
    assert_eq!(format_compact_tokens(999), "999");
    assert_eq!(format_compact_tokens(1_000), "1k");
    assert_eq!(format_compact_tokens(1_100), "1.1k");
    assert_eq!(format_compact_tokens(1_000_000), "1M");
    assert_eq!(format_compact_tokens(2_500_000), "2.5M");

    assert_eq!(format_compact_ms(45), "45ms");
    assert_eq!(format_compact_ms(1_420), "1.4s");
    assert_eq!(format_compact_ms(65_000), "1m5s");
}

#[test]
fn renders_collapsible_thinking_and_records_click_hit_zone() {
    let mut app = test_app();
    app.file_changes.push(crate::app::FileChangeEntry {
        status: "M".to_string(),
        path: "meerai-tui/src/ui.rs".to_string(),
        staged: false,
        unstaged: true,
    });
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "hi".to_string(),
        at_ms: 0,
    });
    app.handle_agent_event(AgentEvent::TurnStarted {
        turn_id: TurnId::from_raw("turn-ui-thinking"),
        model: "gemini::gemini-4-hydrogen".to_string(),
    });
    let reasoning_id = ItemId::from_raw("item-ui-thinking");
    app.handle_agent_event(AgentEvent::ItemStarted {
        item: SessionItem::Reasoning {
            id: reasoning_id.clone(),
            summary: String::new(),
        },
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: reasoning_id,
        delta: ItemDelta::ReasoningSummary("secret thought step 1\nstep 2".to_string()),
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: ItemId::from_raw("item-ui-thinking-text"),
        delta: ItemDelta::AgentText("Hello!".to_string()),
    });

    app.tab_mut().turn_activity.insert(1, true);
    let collapsed = render_to_string_with_size(&mut app, 120, 30);
    assert!(collapsed.contains("+ Thinking (2 lines)"));
    assert!(!collapsed.contains("secret thought step 1"));
    assert!(collapsed.contains("File Changes (1)"));
    assert!(collapsed.contains("meerai-tui/src/ui.rs"));
    assert!(!app.thinking_hit_zones.is_empty());

    let zone = app
        .thinking_hit_zones
        .iter()
        .find(|zone| zone.entry_idx == 1)
        .copied()
        .expect("thinking hit zone");
    let click_row = app.transcript_inner_area.y + zone.start_line as u16;
    let click_col = app.transcript_inner_area.x + 2;
    assert!(app.toggle_entry_at(click_col, click_row));

    let expanded = render_to_string(&mut app);
    assert!(expanded.contains("- Thinking (2 lines)"));
    assert!(expanded.contains("secret thought step 1"));
}

#[test]
fn renders_provider_apikey_masked_and_model_modals() {
    let mut app = test_app();

    app.modal = Some(ActiveModal::ProviderSelect {
        filter: TextInput::default(),
        selected: 0,
    });
    let provider_screen = render_to_string(&mut app);
    assert!(provider_screen.contains("Connect provider (/connect)"));

    app.modal = Some(ActiveModal::ApiKeyInput {
        provider_id: "opencode-go".to_string(),
        provider_name: "OpenCode Go".to_string(),
        api_key: TextInput::new("sk-super-secret"),
        base_url: TextInput::default(),
        editing_base_url: false,
        existing_key_status: KeyStatus::Missing,
        error: None,
    });
    let key_screen = render_to_string(&mut app);
    assert!(key_screen.contains("Connect OpenCode Go (opencode-go)"));
    assert!(key_screen.contains("•••••••••••••••"));
    assert!(!key_screen.contains("sk-super-secret"));

    app.modal = Some(ActiveModal::ModelInput {
        input: TextInput::default(),
        selected: None,
        error: None,
        context_window: TextInput::default(),
        editing_context: false,
    });
    let model_screen = render_to_string(&mut app);
    assert!(model_screen.contains("Set model [gemini] (/model)"));

    app.modal = Some(ActiveModal::CustomProvider(Box::new(
        crate::app::CustomProviderPanel {
            editing_id: None,
            name: TextInput::new("Acme"),
            base_url: TextInput::new("https://api.example.com/v1/"),
            adapter_idx: 0,
            api_key: TextInput::new("sk-acme-secret"),
            model: TextInput::new("acme-1"),
            context_window: TextInput::new("128000"),
            effort: meerai_common::settings::EffortLevel::High,
            temperature: TextInput::new("0.45"),
            field: 3,
            error: None,
        },
    )));
    let custom_screen = render_to_string(&mut app);
    assert!(custom_screen.contains("Add custom provider (/connect custom)"));
    assert!(custom_screen.contains("Acme"));
    assert!(custom_screen.contains("https://api.example.com/v1/"));
    assert!(custom_screen.contains("••••••••••••••"));
    assert!(!custom_screen.contains("sk-acme-secret"));

    app.modal = Some(ActiveModal::DiffView {
        file_index: 0,
        diff: crate::diff::FileDiffView {
            path: "src/lib.rs".to_string(),
            status: "M".to_string(),
            additions: 1,
            deletions: 1,
            rows: vec![crate::diff::DiffRow {
                kind: DiffRowKind::Modified,
                left: Some(DiffCell {
                    line_no: Some(10),
                    text: "old_val".to_string(),
                }),
                right: Some(DiffCell {
                    line_no: Some(10),
                    text: "new_val".to_string(),
                }),
            }],
        },
        scroll: 0,
        list: crate::app::DiffListState::Closed,
    });
    let diff_screen = render_to_string(&mut app);
    assert!(diff_screen.contains("Original (a/src/lib.rs)"));
    assert!(diff_screen.contains("Working Tree (b/src/lib.rs)"));
    assert!(diff_screen.contains("old_val"));
    assert!(diff_screen.contains("new_val"));

    app.modal = Some(ActiveModal::Search {
        query: TextInput::new("lib"),
        mode: SearchMode::Files,
        workspace_files: vec!["src/lib.rs".to_string()],
        results: vec![crate::search::SearchMatch {
            path: "src/lib.rs".to_string(),
            line: Some(10),
            column: Some(1),
            snippet: "pub fn lib()".to_string(),
        }],
        selected: 0,
        preview: Some(crate::search::SearchPreview {
            title: "src/lib.rs:10".to_string(),
            lines: vec![(10, "pub fn lib() {}".to_string(), true)],
            scroll: 0,
        }),
    });
    let search_screen = render_to_string(&mut app);
    assert!(search_screen.contains("Search [Files] (1 matches) (/search)"));
    assert!(search_screen.contains("Preview: src/lib.rs:10"));
}

#[test]
fn renders_the_local_server_hint_for_a_keyless_provider() {
    let mut app = test_app();
    app.tab_mut().active_provider = "llama-cpp".to_string();
    app.modal = Some(ActiveModal::ModelInput {
        input: TextInput::default(),
        selected: None,
        error: None,
        context_window: TextInput::default(),
        editing_context: false,
    });
    let empty_screen = render_to_string(&mut app);
    assert!(empty_screen.contains("Hugging Face repo"));
    assert!(empty_screen.contains("Start llama-server"));
    assert!(empty_screen.contains("(type a model first)"));

    app.modal = Some(ActiveModal::ModelInput {
        input: TextInput::new("ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M"),
        selected: None,
        error: None,
        context_window: TextInput::default(),
        editing_context: false,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("llama-server -hf ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M --port"));
    assert!(screen.contains("9931"));
}

#[test]
fn renders_the_max_context_field_and_its_launch_flag() {
    let mut app = test_app();
    app.tab_mut().active_provider = "llama-cpp".to_string();
    app.modal = Some(ActiveModal::ModelInput {
        input: TextInput::new("ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M"),
        selected: None,
        error: None,
        context_window: TextInput::new("32768"),
        editing_context: true,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("Max context"));
    assert!(screen.contains("32768"));
    assert!(screen.contains("--ctx-size 32768"));
    assert!(screen.contains("shift+Tab"));
}

#[test]
fn renders_the_resolved_max_context_hint_for_a_suffix() {
    let mut app = test_app();
    app.tab_mut().active_provider = "llama-cpp".to_string();
    app.modal = Some(ActiveModal::ModelInput {
        input: TextInput::new("ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M"),
        selected: None,
        error: None,
        context_window: TextInput::new("256K"),
        editing_context: true,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("256K = 262144 tokens"));
    assert!(screen.contains("--ctx-size 262144"));
}

#[test]
fn renders_the_ollama_context_environment_hint() {
    let mut app = test_app();
    app.tab_mut().active_provider = "ollama".to_string();
    app.modal = Some(ActiveModal::ModelInput {
        input: TextInput::new("qwen3:8b"),
        selected: None,
        error: None,
        context_window: TextInput::new("16384"),
        editing_context: false,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("OLLAMA_CONTEXT_LENGTH=16384 ollama serve"));
    assert!(screen.contains("ollama run qwen3:8b"));
}

#[test]
fn renders_probed_capabilities_and_managed_llama_server_status() {
    let mut app = test_app();
    app.tab_mut().active_provider = "llama-cpp".to_string();
    app.settings
        .record_provider_model("llama-cpp", "muse-30b:IQ3_S");
    app.model_probe = crate::app::ModelProbeState::Ready {
        reachable: true,
        probed_count: 1,
        error: None,
    };
    app.probed_models.insert(
        "llama-cpp".to_string(),
        vec![meerai_common::providers::ProbedModelInfo {
            id: "muse-30b:IQ3_S".to_string(),
            load_state: meerai_common::providers::ModelLoadState::Loaded,
            context_window: Some(131_072),
            supports_vision: Some(true),
            supports_tools: Some(true),
            effort_levels: Some(vec![
                meerai_common::settings::EffortLevel::Low,
                meerai_common::settings::EffortLevel::High,
            ]),
            ..Default::default()
        }],
    );
    app.llama_server_status = Some(meerai_common::llama_cpp::LlamaServerStatus {
        state: meerai_common::llama_cpp::LlamaServerRunState::RunningManaged,
        base_url: "http://127.0.0.1:9931/v1/".to_string(),
        config_path: Some("/tmp/meerai/llama-cpp/models.ini".to_string()),
        config_exists: true,
        binary_found: true,
        pid: Some(1234),
        last_error: None,
        recent_logs: vec!["[meerai] model cache: /tmp/llama-cache (LLAMA_CACHE)".to_string()],
        cache_dir: Some("/tmp/llama-cache".to_string()),
        cache_source: Some(meerai_common::llama_cpp::LlamaCacheSource::LlamaCache),
        cache_dir_override: None,
    });
    app.modal = Some(ActiveModal::ModelInput {
        input: TextInput::default(),
        selected: Some(0),
        error: None,
        context_window: TextInput::default(),
        editing_context: false,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("131k"));
    assert!(screen.contains("vision"));
    assert!(screen.contains("tools"));
    assert!(screen.contains("effort"));
    assert!(screen.contains("loaded"));
    assert!(screen.contains("probed: 131072"));
    assert!(screen.contains("running (managed, pid 1234)"));
    assert!(screen.contains("models.ini"));
    assert!(screen.contains("/tmp/llama-cache (LLAMA_CACHE)"));
    assert!(screen.contains("ctrl+r"));
    assert!(screen.contains("ctrl+s"));
    assert!(screen.contains("ctrl+l"));

    app.modal = Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX });
    let log_screen = render_to_string(&mut app);
    assert!(log_screen.contains("llama-server logs"));
    assert!(log_screen.contains("/tmp/llama-cache (LLAMA_CACHE)"));
    assert!(log_screen.contains("[meerai] model cache:"));
    assert!(log_screen.contains("open cache"));
    assert!(log_screen.contains("override"));
    assert!(log_screen.contains("clean"));

    app.modal = Some(ActiveModal::LlamaServerCacheInput {
        input: TextInput::new("/tmp/llama-cache".to_string()),
        error: None,
    });
    let cache_screen = render_to_string(&mut app);
    assert!(cache_screen.contains("Override LLAMA_CACHE"));
    assert!(cache_screen.contains("/tmp/llama-cache"));

    app.modal = Some(ActiveModal::LlamaServerCacheCleanConfirm);
    let clean_screen = render_to_string(&mut app);
    assert!(clean_screen.contains("Clean cached llama.cpp models?"));

    app.hf_download_status = Some(meerai_common::hf::HfDownloadStatus {
        state: meerai_common::hf::HfDownloadState::Idle,
        binary_found: true,
        binary_name: Some("hf".to_string()),
        download_root: Some("/tmp/hf-cache".to_string()),
        download_root_source: Some(meerai_common::hf::HfDownloadDirSource::HfHome),
        ..Default::default()
    });
    app.hf_library = Some(meerai_common::hf::HfLibrarySnapshot {
        download_root: Some("/tmp/hf-cache".to_string()),
        download_root_source: Some(meerai_common::hf::HfDownloadDirSource::HfHome),
        download_dir_override: None,
        models: vec![meerai_common::hf::HfLocalModel {
            id: "org/Sample-GGUF:Q4_K_M".to_string(),
            repo_id: "org/Sample-GGUF".to_string(),
            quant: Some("Q4_K_M".to_string()),
            ollama_ref: "hf.co/org/Sample-GGUF:Q4_K_M".to_string(),
            source: meerai_common::hf::HfModelSource::LocalDir,
            local_dir: "/tmp/hf-cache/local-models/org--Sample-GGUF".to_string(),
            model_path: "/tmp/hf-cache/local-models/org--Sample-GGUF/model-Q4_K_M.gguf".to_string(),
            shards: Vec::new(),
            mmproj_path: None,
            size_bytes: 2048,
        }],
    });
    app.modal = Some(ActiveModal::HfModels {
        tab: HfModalTab::Library,
        selected: 0,
        repo: TextInput::default(),
        include: TextInput::default(),
        target_dir: TextInput::default(),
        field: 0,
        error: None,
        scroll: usize::MAX,
        return_to: HfModalReturn::None,
    });
    let hf_lib_screen = render_to_string(&mut app);
    assert!(hf_lib_screen.contains("Hugging Face Models (/hf)"));
    assert!(hf_lib_screen.contains("/tmp/hf-cache (HF_HOME)"));
    assert!(hf_lib_screen.contains("hf.co/org/Sample-GGUF:Q4_K_M"));

    app.hf_download_status = Some(meerai_common::hf::HfDownloadStatus {
        state: meerai_common::hf::HfDownloadState::Running,
        binary_found: true,
        binary_name: Some("hf".to_string()),
        repo_id: Some("org/Sample-GGUF".to_string()),
        progress: Some(meerai_common::hf::HfDownloadProgress {
            percent: Some(42),
            transferred: Some("5.12G".to_string()),
            total: Some("12.2G".to_string()),
            speed: Some("164MB/s".to_string()),
            eta: Some("00:43".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    });
    app.modal = Some(ActiveModal::HfModels {
        tab: HfModalTab::Download,
        selected: 0,
        repo: TextInput::default(),
        include: TextInput::default(),
        target_dir: TextInput::default(),
        field: 0,
        error: None,
        scroll: usize::MAX,
        return_to: HfModalReturn::None,
    });
    let hf_running_screen = render_to_string(&mut app);
    assert!(hf_running_screen.contains("42%"));
    assert!(hf_running_screen.contains("5.12G/12.2G"));
    assert!(hf_running_screen.contains("164MB/s"));
    assert!(hf_running_screen.contains("background"));

    app.modal = None;
    let status_screen = render_to_string(&mut app);
    assert!(status_screen.contains("↓ hf 42% (164MB/s)"));
}

#[test]
fn a_remote_provider_has_no_local_server_hint() {
    let mut app = test_app();
    app.tab_mut().active_provider = "gemini".to_string();
    app.modal = Some(ActiveModal::ModelInput {
        input: TextInput::default(),
        selected: None,
        error: None,
        context_window: TextInput::default(),
        editing_context: false,
    });
    let screen = render_to_string(&mut app);
    assert!(!screen.contains("Start llama-server"));
    assert!(!screen.contains("Hugging Face repo"));
}

#[test]
fn renders_auth_method_modal() {
    let mut app = test_app();
    app.modal = Some(ActiveModal::AuthMethodSelect {
        provider_id: "openai".to_string(),
        provider_name: "OpenAI".to_string(),
        selected: 0,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("Connect OpenAI (openai)"));
    assert!(screen.contains("ChatGPT Plus/Pro plan usage"));
    assert!(screen.contains("▸ Continue with ChatGPT"));
    assert!(screen.contains("Use an API key"));
    assert!(screen.contains("Enter select"));
    assert!(screen.contains("Esc back"));
}

#[test]
fn renders_provider_connection_modal() {
    let mut app = test_app();
    app.modal = Some(ActiveModal::ProviderConnection {
        provider_id: "openai".to_string(),
        provider_name: "OpenAI".to_string(),
        status: meerai_common::providers::KeyStatus::OAuth {
            expires_at_ms: u64::MAX,
            needs_relogin: false,
        },
        selected: 0,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("Connect OpenAI (openai)"));
    assert!(screen.contains("Status  plan"));
    assert!(screen.contains("▸ Continue to model select"));
    assert!(screen.contains("Update credential"));
    assert!(screen.contains("Remove saved credential"));
    assert!(screen.contains("Enter select"));
    assert!(screen.contains("Esc back"));
}

#[test]
fn renders_chatgpt_login_modal_with_url_and_paste_field() {
    let mut app = test_app();
    app.modal = Some(ActiveModal::ChatGptLogin {
        provider_id: "openai".to_string(),
        provider_name: "OpenAI".to_string(),
        url: Some(
            "https://auth.openai.com/api/accounts/authorize?client_id=dynamic_agent_client"
                .to_string(),
        ),
        input: TextInput::default(),
        error: None,
        busy: false,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("Sign in with ChatGPT (openai)"));
    assert!(screen.contains("Waiting for the browser callback"));
    assert!(screen.contains("auth.openai.com"));
    assert!(screen.contains("Paste the final redirect URL"));
    assert!(screen.contains("ctrl+y"));
    assert!(screen.contains("Esc cancel"));
}

#[test]
fn plan_badge_and_colors_for_oauth_credentials() {
    let (tx, _rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set_credential(
            "openai",
            Credential::OAuth(OAuthCredential {
                access: "plan-access".to_string(),
                refresh: "plan-refresh".to_string(),
                expires: u64::MAX,
                client_id: "plan-client".to_string(),
                scopes: vec!["chatgpt.tokens.use.direct".to_string()],
                account: None,
                needs_relogin: false,
            }),
        )
        .unwrap();
    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let mut app = AppState::new(AppDeps {
        active_provider: "openai".to_string(),
        model: "gpt-5".to_string(),
        workspace_root: PathBuf::from("."),
        cmd_tx: tx,
        runtime,
        secrets,
        settings,
        config_dir: None,
    });
    let sidebar = render_to_string(&mut app);
    assert!(sidebar.contains("auth"));
    assert!(sidebar.contains("[plan]"));

    app.modal = Some(ActiveModal::ProviderSelect {
        filter: TextInput::default(),
        selected: 0,
    });
    let providers = render_to_string(&mut app);
    assert!(providers.contains("[plan]"));

    let (badge, color) = key_status_style(&KeyStatus::OAuth {
        expires_at_ms: u64::MAX,
        needs_relogin: false,
    });
    assert_eq!(badge, "plan");
    assert_eq!(color, theme::p().success);
    let (badge, color) = key_status_style(&KeyStatus::OAuth {
        expires_at_ms: 0,
        needs_relogin: true,
    });
    assert_eq!(badge, "plan");
    assert_eq!(color, theme::p().error);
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

#[test]
fn diff_modal_highlights_syntax_and_lists_files() {
    let mut app = test_app();
    app.file_changes = vec![
        crate::app::FileChangeEntry {
            status: "M".to_string(),
            path: "src/first.rs".to_string(),
            staged: false,
            unstaged: true,
        },
        crate::app::FileChangeEntry {
            status: "A".to_string(),
            path: "src/second.rs".to_string(),
            staged: true,
            unstaged: false,
        },
    ];
    app.modal = Some(rust_diff_modal(crate::app::DiffListState::Closed));

    let mut terminal = Terminal::new(TestBackend::new(120, 28)).expect("terminal");
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw diff");
    let palette = crate::theme::p();
    let buf = terminal.backend().buffer();
    let keyword = (0..28u16).any(|y| {
        (0..117u16).any(|x| {
            let text: String = (0..3).map(|d| buf[(x + d, y)].symbol()).collect();
            text == "let"
                && buf[(x, y)].fg == palette.success
                && buf[(x, y)].modifier.contains(Modifier::BOLD)
        })
    });
    assert!(
        keyword,
        "expected a keyword-colored `let` in the diff panes"
    );

    let screen = render_to_string(&mut app);
    assert!(!screen.contains("Files (2)"));

    app.modal = Some(rust_diff_modal(crate::app::DiffListState::Open {
        selected: 1,
    }));
    let list_screen = render_to_string(&mut app);
    assert!(list_screen.contains("Files (2)"));
    assert!(list_screen.contains("src/second.rs"));
    assert!(list_screen.contains("Working Tree (b/src/first.rs)"));
    assert!(list_screen.contains("stage"));
    assert!(list_screen.contains("unstage"));

    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw diff list");
    let buf = terminal.backend().buffer();
    let needle: Vec<char> = "src/second.rs".chars().collect();
    let (x, y) = (0..28u16)
        .find_map(|y| {
            row_symbols(buf, 120, y)
                .windows(needle.len())
                .position(|window| window == needle.as_slice())
                .map(|x| (x as u16, y))
        })
        .expect("file list row for the selected file");
    assert_eq!(buf[(x, y)].bg, palette.surface_high);
    assert_eq!(buf[(x, y)].fg, palette.accent);
}
#[test]
fn renders_collapsible_single_line_error_and_expands_on_click() {
    let mut app = test_app();
    app.handle_agent_event(AgentEvent::Error {
        code: ErrorCode::Provider,
        message: "LLM stream request failed: WebModelCall { body: \"{\\\"error\\\":{\\\"code\\\":\\\"MissingSessionID\\\",\\\"message\\\":\\\"Request is missing x-opencode-session\\\"}}\", headers: { foo: bar }\nline 2 details }".to_string(),
    });

    let collapsed = render_to_string(&mut app);
    assert!(
        collapsed.contains("+ [error] MissingSessionID: Request is missing x-opencode-session")
    );
    assert!(!collapsed.contains("line 2 details"));
    assert!(!collapsed.contains("- [error]"));
    assert_eq!(app.thinking_hit_zones.len(), 1);

    let zone = app.thinking_hit_zones[0];
    let click_row = app.transcript_inner_area.y + zone.start_line as u16;
    let click_col = app.transcript_inner_area.x + 2;
    assert!(app.toggle_entry_at(click_col, click_row));

    let expanded = render_to_string(&mut app);
    assert!(expanded.contains("- [error] (2 lines)"));
    assert!(expanded.contains("line 2 details"));

    let zone2 = app.thinking_hit_zones[0];
    let click_row2 = app.transcript_inner_area.y + zone2.start_line as u16;
    assert!(app.toggle_entry_at(click_col, click_row2));
    let recollapsed = render_to_string(&mut app);
    assert!(recollapsed.contains("+ [error]"));
    assert!(!recollapsed.contains("line 2 details"));
}

#[test]
fn renders_session_tabs_badges_and_session_select_modal() {
    let mut app = test_app();
    app.tab_mut().title = Some("First Tab".to_string());
    app.tab_mut().session_id = meerai_session::SessionId::from_raw("sess-first");

    let (tx2, _rx2) = mpsc::unbounded_channel();
    let (_etx2, erx2) = mpsc::unbounded_channel();
    app.apply_opened_session(
        crate::OpenedSession {
            session_id: meerai_session::SessionId::from_raw("sess-second"),
            title: Some("Second Tab".to_string()),
            backend: crate::Backend::Native,
            provider: "gemini".to_string(),
            model: "gemini-3.8-flash".to_string(),
            approval_mode: ApprovalMode::Ask,
            transient: false,
            effort: None,
            temperature: None,
            cwd: PathBuf::from("."),
            events: Vec::new(),
            cmd_tx: tx2,
            event_rx: erx2,
        },
        crate::app::SessionOpenMode::NewTab,
    );
    app.switch_to_tab(0);
    app.tabs[1].has_unread = true;

    let tab_bar_screen = render_to_string(&mut app);
    assert!(tab_bar_screen.contains("1: First Tab"));
    assert!(tab_bar_screen.contains("2: Second Tab"));
    assert!(tab_bar_screen.contains(" + "));
    assert!(app.tab_hit_zones.len() >= 3);

    app.modal = Some(ActiveModal::SessionSelect {
        filter: TextInput::default(),
        selected: 0,
        sessions: vec![
            meerai_session::SessionSummary {
                id: meerai_session::SessionId::from_raw("sess-first"),
                dir: PathBuf::from("/tmp/sess-first"),
                cwd: PathBuf::from("/tmp/sess-first"),
                title: Some("First Tab".to_string()),
                model: Some("gemini-3.8-flash".to_string()),
                created_at_ms: 100,
                updated_at_ms: 200,
                bytes: 64,
                parent_session_id: None,
            },
            meerai_session::SessionSummary {
                id: meerai_session::SessionId::from_raw("sess-second"),
                dir: PathBuf::from("/tmp/sess-second"),
                cwd: PathBuf::from("/tmp/sess-second"),
                title: Some("Second Tab".to_string()),
                model: Some("gemini-3.8-flash".to_string()),
                created_at_ms: 80,
                updated_at_ms: 150,
                bytes: 64,
                parent_session_id: None,
            },
            meerai_session::SessionSummary {
                id: meerai_session::SessionId::from_raw("sess-other"),
                dir: PathBuf::from("/tmp/sess-other"),
                cwd: PathBuf::from("/tmp/sess-other"),
                title: Some("Other Task".to_string()),
                model: Some("gemini-3.8-flash".to_string()),
                created_at_ms: 50,
                updated_at_ms: 100,
                bytes: 64,
                parent_session_id: None,
            },
        ],
        loading: false,
        error: None,
    });

    let modal_screen = render_to_string(&mut app);
    assert!(modal_screen.contains("Switch session (/sessions)"));
    assert!(modal_screen.contains("[tab 1*]"));
    assert!(modal_screen.contains("[tab 2]"));
    assert!(modal_screen.contains("Other Task"));
}

#[test]
fn renders_distinct_user_thinking_tool_and_response_roles() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "Inspect Cargo.toml".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::ToolCallEntry {
            call_id: "tc-1".to_string(),
            name: "code-read_file".to_string(),
            args: "{\"path\":\"Cargo.toml\"}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: Some("[workspace]\nmembers = []".to_string()),
            expanded: false,
        }));
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "# Summary\n```toml\nname = \"meerai\"\n```".to_string(),
        reasoning: "Check workspace layout.".to_string(),
        streaming: false,
        reasoning_expanded: true,
        at_ms: 0,
    });
    app.tab_mut().turn_activity.insert(1, true);

    let rendered = render_to_string(&mut app);
    assert!(!rendered.contains("▌ you"));
    assert!(rendered.contains("▌ Inspect Cargo.toml"));
    assert!(rendered.contains("+ Read Cargo.toml [ok]"));
    assert!(rendered.contains("↳ [workspace]"));
    assert!(rendered.contains("members = []"));
    assert!(rendered.contains("- Thought (1 line)"));
    assert!(!rendered.contains("● Response"));
    assert!(rendered.contains("Summary"));
    assert!(rendered.contains("name = \"meerai\""));
    assert!(!rendered.contains("```toml"));
}

#[test]
fn sidebar_padding_hover_and_click_alignment() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let mut app = test_app();
    app.file_changes = vec![
        crate::FileChangeEntry {
            status: "M".to_string(),
            path: "src/lib.rs".to_string(),
            staged: false,
            unstaged: true,
        },
        crate::FileChangeEntry {
            status: "A".to_string(),
            path: "src/new.rs".to_string(),
            staged: true,
            unstaged: false,
        },
    ];

    let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("terminal");
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw sidebar");

    let changes = app.sidebar_changes_inner_area;
    assert!(changes.width > 0 && changes.height >= 2);
    let header_row = {
        let head = app.sidebar_changes_head_area;
        let buf = terminal.backend().buffer();
        (0..120)
            .map(|x| buf[(x, head.y)].symbol())
            .collect::<String>()
    };
    assert!(
        header_row.contains("File Changes (2)"),
        "expected File Changes header above row area, got {header_row:?}"
    );

    assert!(app.handle_mouse_event(mouse(MouseEventKind::Moved, changes.x, changes.y)));
    assert_eq!(app.hovered_file_change, Some(0));

    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("redraw hovered row");
    let buf = terminal.backend().buffer();
    assert_eq!(
        buf[(changes.x, changes.y)].bg,
        crate::theme::Palette::default().surface_high
    );

    assert!(app.handle_mouse_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        changes.x,
        changes.y
    )));
    assert!(matches!(app.modal, Some(ActiveModal::DiffView { .. })));
}

#[test]
fn renders_floating_toast_with_semantic_severity_colors() {
    let mut app = test_app();
    app.status_notice = Some("Copied 5 chars to clipboard".to_string());

    let mut terminal = Terminal::new(TestBackend::new(120, 28)).expect("terminal");
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw success toast");

    let palette = crate::theme::Palette::default();
    let buf = terminal.backend().buffer();
    let search_area = app.transcript_inner_area;
    let mut found_toast_cell = None;
    for y in search_area.y.saturating_sub(2)..search_area.y + search_area.height {
        let row_text: String = (0..120).map(|x| buf[(x, y)].symbol()).collect();
        if row_text.contains("Copied 5 chars to clipboard") {
            let x = (search_area.x.saturating_sub(2)..search_area.x + search_area.width + 2)
                .find(|&cx| buf[(cx, y)].symbol() == "▌")
                .expect("toast left stripe");
            found_toast_cell = Some((x, y));
            break;
        }
    }
    let (tx, ty) = found_toast_cell.expect("toast should appear in transcript area");
    assert_eq!(buf[(tx, ty)].bg, palette.surface_high);
    assert_eq!(buf[(tx, ty)].fg, palette.success);
    let full: String = (0..28)
        .flat_map(|y| (0..120).map(move |x| buf[(x, y)].symbol()))
        .collect();
    assert!(!full.contains('┌') && !full.contains('┐'));

    app.status_notice = Some("Failed to load workspace".to_string());
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw error toast");
    let buf = terminal.backend().buffer();
    let (ex, ey) = (search_area.x.saturating_sub(2)..search_area.x + search_area.width + 2)
        .find(|&cx| buf[(cx, ty)].symbol() == "▌")
        .map(|cx| (cx, ty))
        .expect("error toast left stripe");
    assert_eq!(buf[(ex, ey)].bg, palette.surface_high);
    assert_eq!(buf[(ex, ey)].fg, palette.error);
}

#[test]
fn modal_and_completion_hover_and_click_interactions() {
    use crossterm::event::{MouseButton, MouseEventKind};

    let mut app = test_app();
    assert!(app.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL)));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::CommandPalette { .. })
    ));

    let _ = render_to_string(&mut app);
    let item_zone = app
        .modal_hit_zones
        .iter()
        .find(|z| matches!(z.kind, ModalHitKind::ListItem(_)))
        .copied()
        .expect("command palette list hit zone");
    let close_zone = app
        .modal_hit_zones
        .iter()
        .find(|z| z.kind == ModalHitKind::Close)
        .copied()
        .expect("modal close hit zone");

    assert!(app.handle_mouse_event(mouse(
        MouseEventKind::Moved,
        item_zone.rect.x,
        item_zone.rect.y
    )));
    assert!(app.hovered_modal_hit.is_some());

    assert!(app.handle_mouse_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        close_zone.rect.x,
        close_zone.rect.y
    )));
    assert!(app.modal.is_none());

    assert!(app.handle_key_event(KeyEvent::from(KeyCode::Char('/'))));
    let _ = render_to_string(&mut app);
    assert!(!app.completion_hit_zones.is_empty());
    let first = app.completion_hit_zones[0];
    assert!(app.handle_mouse_event(mouse(MouseEventKind::Moved, first.rect.x, first.rect.y)));
    assert_eq!(app.hovered_completion, Some(first.index));

    assert!(app.handle_mouse_event(mouse(
        MouseEventKind::Down(MouseButton::Left),
        first.rect.x,
        first.rect.y
    )));
    assert!(app.tab().input.starts_with('/'));
    assert!(app.tab().input.len() > 1);
}

#[test]
fn empty_transcript_renders_without_quickstart_and_padded_code_blocks() {
    let mut app = test_app();
    let empty_rendered = render_to_string(&mut app);
    assert!(!empty_rendered.contains("Quick start"));
    assert!(!empty_rendered.contains('┌'));

    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "Show example".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "Here is code:\n\n```rust\nlet x = 1;\n```\n".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });

    let mut terminal = Terminal::new(TestBackend::new(120, 28)).expect("terminal");
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw padded code block");
    let buf = terminal.backend().buffer();
    let area = app.transcript_inner_area;
    let palette = crate::theme::Palette::default();

    let code_row = (area.y..area.y + area.height)
        .find(|&y| {
            let text: String = (area.x..area.x + area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect();
            text.contains("    let x = 1;")
        })
        .expect("indented code line");
    assert_eq!(buf[(area.x + 2, code_row - 1)].bg, palette.surface_high);
    assert_eq!(buf[(area.x + 2, code_row)].bg, palette.surface_high);
    assert_eq!(buf[(area.x + 2, code_row + 1)].bg, palette.surface_high);
}

#[test]
fn renders_logo_header_and_composer_outer_margins() {
    let mut app = test_app();
    let mut terminal = Terminal::new(TestBackend::new(120, 28)).expect("terminal");
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("draw logo and composer margin");

    let buf = terminal.backend().buffer();
    let palette = crate::theme::Palette::default();
    let full: String = (0..28)
        .flat_map(|y| (0..120).map(move |x| buf[(x, y)].symbol()))
        .collect();
    assert!(full.contains("██      ██"));
    assert!(full.contains("████  ████"));
    assert!(full.contains("██  ██  ██"));
    assert!(full.contains("Workspace:"));

    let area = app.transcript_inner_area;
    assert_eq!(buf[(area.x, area.y)].fg, palette.info);
    assert_eq!(buf[(area.x + 9, area.y + 3)].fg, palette.interactive);
    let middle = buf[(area.x + 5, area.y + 2)].fg;
    assert!(matches!(middle, Color::Rgb(..)));
    assert_ne!(middle, palette.info);
    assert_ne!(middle, palette.interactive);

    let block = app.composer_block_area;
    assert_eq!(block.x, 2);
    assert_eq!(buf[(0, block.y)].bg, palette.background);
    assert_eq!(buf[(1, block.y)].bg, palette.background);
    assert_eq!(buf[(block.x, block.y)].bg, palette.surface);
    assert_eq!(buf[(block.x + block.width, block.y)].bg, palette.background);
    assert_eq!(
        buf[(block.x, block.y + block.height)].bg,
        palette.background
    );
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

#[test]
fn transcript_document_is_reused_between_unchanged_frames() {
    let mut app = test_app();
    transcript_sample(&mut app);

    let first = render_to_string(&mut app);
    let builds = app.transcript_builds();
    assert!(builds >= 1);
    assert!(first.contains("Thought (1 line)"));

    let second = render_to_string(&mut app);
    assert_eq!(
        app.transcript_builds(),
        builds,
        "an unchanged frame must reuse the built document"
    );
    assert_eq!(first, second);
}

#[test]
fn transcript_document_rebuilds_when_streaming_text_grows() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "first".to_string(),
        reasoning: String::new(),
        streaming: true,
        reasoning_expanded: false,
        at_ms: 0,
    });

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("first"));
    let builds = app.transcript_builds();

    if let Some(TranscriptEntry::Assistant { text, .. }) = app.tab_mut().transcript.get_mut(1) {
        text.push_str(" second");
    }
    let grown = render_to_string(&mut app);
    assert!(app.transcript_builds() > builds);
    assert!(grown.contains("first second"));
}

#[test]
fn transcript_document_rebuilds_when_a_row_expands() {
    let mut app = test_app();
    transcript_sample(&mut app);

    let collapsed = render_to_string(&mut app);
    assert!(collapsed.contains("+ Ran cargo test [ok]"));
    let builds = app.transcript_builds();

    let row = screen_row(&app, "Ran cargo test");
    let col = app.transcript_inner_area.x + 2;
    assert!(app.toggle_entry_at(col, row));

    let expanded = render_to_string(&mut app);
    assert!(app.transcript_builds() > builds);
    assert!(expanded.contains("- Ran cargo test [ok]"));
    assert!(expanded.contains("│ ok"));
}

#[test]
fn transcript_document_rebuilds_when_the_width_changes() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "y".repeat(200),
        at_ms: 0,
    });

    let wide = render_to_string_with_size(&mut app, 120, 28);
    let wide_lines = app.tab().total_lines;
    let builds = app.transcript_builds();

    let narrow = render_to_string_with_size(&mut app, 70, 28);
    assert!(app.transcript_builds() > builds);
    assert!(app.tab().total_lines > wide_lines);
    assert!(wide.contains("yyyy"));
    assert!(narrow.contains("yyyy"));
}

#[test]
fn transcript_document_rebuilds_when_nested_subagent_content_arrives() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::Subagent(Box::new(
            crate::app::SubagentEntry {
                id: "sub-cache".to_string(),
                name: None,
                agent: "explore".to_string(),
                status: ToolCallStatus::Running,
                report: None,
                child_session_id: Some("ses-child-cache".to_string()),
                model: None,
                approval_mode: "ask".to_string(),
                steps_used: 0,
                max_steps: 0,
                usage: Default::default(),
                est_cost_usd: None,
                active_tool: None,
                expanded: true,
                nested: None,
                nested_refreshed_at: None,
                nested_loading: true,
            },
        )));
    app.tab_mut().turn_activity.insert(1, true);

    let loading = render_to_string(&mut app);
    assert!(loading.contains("loading conversation…"));
    let builds = app.transcript_builds();

    if let Some(TranscriptEntry::Subagent(entry)) = app.tab_mut().transcript.get_mut(1) {
        entry.nested_loading = false;
        entry.nested = Some(vec![TranscriptEntry::User {
            text: "child request".to_string(),
            at_ms: 0,
        }]);
    };
    let loaded = render_to_string(&mut app);
    assert!(app.transcript_builds() > builds);
    assert!(loaded.contains("you: child request"));
    assert!(!loaded.contains("loading conversation…"));
}

#[test]
fn transcript_document_ignores_the_spinner_without_an_active_tool() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });

    let _ = render_to_string(&mut app);
    let builds = app.transcript_builds();
    app.spinner_tick += 1;
    let _ = render_to_string(&mut app);
    assert_eq!(
        app.transcript_builds(),
        builds,
        "an idle transcript does not depend on the spinner frame"
    );

    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "call-spinner".to_string(),
            name: "code-grep".to_string(),
            args: "{}".to_string(),
            status: ToolCallStatus::Running,
            output: None,
            expanded: false,
        }));
    app.tab_mut().turn_activity.insert(1, true);
    let _ = render_to_string(&mut app);
    let builds = app.transcript_builds();

    app.spinner_tick += 1;
    let _ = render_to_string(&mut app);
    assert!(
        app.transcript_builds() > builds,
        "a running tool paints the spinner frame from the document"
    );
}

#[test]
fn transcript_document_rebuilds_when_an_item_completes_with_same_size_text() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "go".to_string(),
        at_ms: 0,
    });
    app.tab_mut().turn_activity.insert(1, true);
    let reasoning_id = ItemId::from_raw("item-cache-reasoning");
    app.handle_agent_event(AgentEvent::TurnStarted {
        turn_id: TurnId::from_raw("turn-cache-reasoning"),
        model: "gemini::gemini-3.8-flash".to_string(),
    });
    app.handle_agent_event(AgentEvent::ItemStarted {
        item: SessionItem::Reasoning {
            id: reasoning_id.clone(),
            summary: String::new(),
        },
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: reasoning_id.clone(),
        delta: ItemDelta::ReasoningSummary("abcd".to_string()),
    });
    if let Some(TranscriptEntry::Assistant {
        reasoning_expanded, ..
    }) = app.tab_mut().transcript.get_mut(1)
    {
        *reasoning_expanded = true;
    }

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("abcd"));
    let builds = app.transcript_builds();

    app.handle_agent_event(AgentEvent::ItemCompleted {
        item: SessionItem::Reasoning {
            id: reasoning_id,
            summary: "wxyz".to_string(),
        },
    });
    let replaced = render_to_string(&mut app);
    assert!(
        app.transcript_builds() > builds,
        "the mutation version guards equal-size replacements"
    );
    assert!(replaced.contains("wxyz"));
    assert!(!replaced.contains("abcd"));
}

#[test]
fn hover_repaints_without_rebuilding_the_transcript_document() {
    let mut app = test_app();
    transcript_sample(&mut app);

    let mut terminal = Terminal::new(TestBackend::new(120, 28)).expect("terminal");
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("initial draw");
    let builds = app.transcript_builds();
    let palette = crate::theme::Palette::default();
    let area = app.transcript_inner_area;

    let thought_row = screen_row(&app, "Thought (1 line)");
    let digest_row = screen_row(&app, "- 1 command");
    assert_eq!(
        terminal.backend().buffer()[(area.x, thought_row)].fg,
        palette.muted
    );
    assert_eq!(
        terminal.backend().buffer()[(area.x + 2, digest_row)].fg,
        palette.faint
    );

    assert!(app.handle_mouse_event(mouse(
        crossterm::event::MouseEventKind::Moved,
        area.x + 2,
        thought_row
    )));
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("hover thought");
    assert_eq!(app.transcript_builds(), builds, "hover must not rebuild");
    assert_eq!(app.hovered_entry, Some(2));
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(area.x, thought_row)].fg, palette.text);
    assert_eq!(buffer[(area.x, digest_row)].fg, palette.faint);

    assert!(app.handle_mouse_event(mouse(
        crossterm::event::MouseEventKind::Moved,
        area.x + 4,
        digest_row
    )));
    terminal
        .draw(|frame| render(frame, &mut app))
        .expect("hover digest");
    assert_eq!(app.transcript_builds(), builds, "hover must not rebuild");
    assert_eq!(app.hovered_digest, Some(1));
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(area.x, digest_row)].fg, palette.faint);
    assert_eq!(buffer[(area.x + 2, digest_row)].fg, palette.text);
    assert_eq!(buffer[(area.x, thought_row)].fg, palette.muted);
}

#[test]
fn question_overlay_shows_mode_and_an_other_row() {
    use meerai_agents::{QuestionOption, QuestionPrompt, QuestionRequest};

    let request = |multiple: bool, id: &str| QuestionRequest {
        request_id: RequestId::from_raw(id),
        turn_id: TurnId::from_raw("turn-q"),
        questions: vec![QuestionPrompt {
            header: "DB".to_string(),
            question: "Which database?".to_string(),
            options: vec![QuestionOption {
                label: "Postgres".to_string(),
                description: None,
            }],
            multiple,
        }],
    };

    let mut app = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: request(false, "q-single"),
    });
    let single = render_to_string(&mut app);
    assert!(single.contains("Select one"));
    assert!(single.contains("( )"));
    assert!(single.contains("Other (type your own)"));

    let mut app = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: request(true, "q-multi"),
    });
    let multi = render_to_string(&mut app);
    assert!(multi.contains("Select all that apply"));
    assert!(multi.contains("[ ]"));
}

#[test]
fn question_overlay_wraps_long_question_and_option_text() {
    use meerai_agents::{QuestionOption, QuestionPrompt, QuestionRequest};

    let long_question = "Which deployment target should the pipeline use for this service before the release window closes?";
    let long_label =
        "Keep the existing container image and patch the vulnerable dependency inside it";
    let long_description =
        "Safest option: no infrastructure change, but the upgrade work repeats next month.";
    let mut app = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: QuestionRequest {
            request_id: RequestId::from_raw("q-long"),
            turn_id: TurnId::from_raw("turn-q"),
            questions: vec![QuestionPrompt {
                header: "Deploy".to_string(),
                question: long_question.to_string(),
                options: vec![
                    QuestionOption {
                        label: long_label.to_string(),
                        description: Some(long_description.to_string()),
                    },
                    QuestionOption {
                        label: "Rebuild from scratch".to_string(),
                        description: None,
                    },
                ],
                multiple: false,
            }],
        },
    });
    let rows = render_rows_with_size(&mut app, 200, 40);
    let has = |needle: &str| rows.iter().any(|row| row.contains(needle));
    assert!(
        has("Which deployment target should the pipeline use for this service"),
        "rows: {rows:#?}"
    );
    assert!(has("window closes?"), "rows: {rows:#?}");
    assert!(
        has("Keep the existing container image and patch the vulnerable"),
        "rows: {rows:#?}"
    );
    assert!(has("inside it"), "rows: {rows:#?}");
    assert!(
        has("Safest option: no infrastructure change"),
        "rows: {rows:#?}"
    );
    assert!(has("month."), "rows: {rows:#?}");
    assert!(has("Rebuild from scratch"), "rows: {rows:#?}");
}

#[test]
fn statusline_agents_counter_opens_runs_and_detail() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

    let mut app = test_app();
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::Subagent(Box::new(
            crate::app::SubagentEntry {
                id: "sub-1".to_string(),
                name: None,
                agent: "explore".to_string(),
                status: ToolCallStatus::Running,
                report: None,
                child_session_id: Some("ses-child".to_string()),
                model: None,
                approval_mode: "ask".to_string(),
                steps_used: 0,
                max_steps: 0,
                usage: Default::default(),
                est_cost_usd: None,
                active_tool: None,
                expanded: false,
                nested: None,
                nested_refreshed_at: None,
                nested_loading: false,
            },
        )));
    app.tab_mut().is_running = true;
    app.tab_mut().active_tool = Some("subagent-run".to_string());
    let _ = render_to_string(&mut app);

    let (hit, _) = app
        .runs_hits
        .iter()
        .find(|(_, kind)| *kind == RunKind::Agents)
        .copied()
        .expect("statusline agents counter");
    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: hit.x,
        row: hit.y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Runs {
            kind: RunKind::Agents,
            ..
        })
    ));

    let _ = render_to_string(&mut app);
    let row = app
        .modal_hit_zones
        .iter()
        .find(|zone| matches!(zone.kind, ModalHitKind::ListItem(0)))
        .map(|zone| zone.rect)
        .expect("runs list row");
    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: row.x + 1,
        row: row.y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(
        app.modal,
        Some(ActiveModal::RunDetail {
            run: RunTarget::Subagent(0),
            ..
        })
    ));
    let Some(TranscriptEntry::Subagent(entry)) = app.tab().transcript.first() else {
        panic!("subagent entry");
    };
    assert!(!entry.expanded, "run detail must not expand the transcript");
    assert!(matches!(
        app.pending_session_actions.last(),
        Some(crate::app::PendingSessionAction::ReadChildSession { item_id, .. })
            if item_id == "sub-1"
    ));

    app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(app.modal.is_none());
}

#[test]
fn named_subagent_shows_its_name_in_transcript_runs_and_detail() {
    let mut app = test_app();
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::Subagent(Box::new(
            crate::app::SubagentEntry {
                id: "sub-1".to_string(),
                name: Some("parser scan".to_string()),
                agent: "explore".to_string(),
                status: ToolCallStatus::Running,
                report: None,
                child_session_id: None,
                model: None,
                approval_mode: "ask".to_string(),
                steps_used: 0,
                max_steps: 4,
                usage: Default::default(),
                est_cost_usd: None,
                active_tool: None,
                expanded: false,
                nested: None,
                nested_refreshed_at: None,
                nested_loading: false,
            },
        )));
    app.tab_mut().turn_activity.insert(0, true);

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("parser scan (explore)"));

    app.open_runs(RunKind::Agents);
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("parser scan"));
    assert!(rendered.contains("explore"));

    app.open_run_detail(RunKind::Agents, 0);
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("Agent — parser scan (explore)"));
}

#[test]
fn statusline_counter_highlights_on_hover() {
    use crossterm::event::{MouseEvent, MouseEventKind};

    let mut app = test_app();
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::Subagent(Box::new(
            crate::app::SubagentEntry {
                id: "sub-1".to_string(),
                name: None,
                agent: "explore".to_string(),
                status: ToolCallStatus::Running,
                report: None,
                child_session_id: None,
                model: None,
                approval_mode: "ask".to_string(),
                steps_used: 0,
                max_steps: 0,
                usage: Default::default(),
                est_cost_usd: None,
                active_tool: None,
                expanded: false,
                nested: None,
                nested_refreshed_at: None,
                nested_loading: false,
            },
        )));
    let _ = render_to_string(&mut app);
    let (hit, kind) = app
        .runs_hits
        .iter()
        .find(|(_, kind)| *kind == RunKind::Agents)
        .copied()
        .expect("statusline agents counter");

    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Moved,
        column: hit.x + 1,
        row: hit.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.hovered_status, Some(StatusHitKind::Run(kind)));

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let hover_bg = crate::theme::p().surface_high;
    assert!(
        (hit.x..hit.x + hit.width).all(|x| buffer[(x, hit.y)].bg == hover_bg),
        "hovered counter uses the hover background"
    );

    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Moved,
        column: 0,
        row: 0,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.hovered_status, None);
}

#[test]
fn sidebar_more_row_makes_the_file_list_scrollable() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

    let mut app = test_app();
    for index in 0..14 {
        app.file_changes.push(crate::app::FileChangeEntry {
            status: "M".to_string(),
            path: format!("src/file{index}.rs"),
            staged: false,
            unstaged: true,
        });
    }
    let _ = render_to_string_with_size(&mut app, 120, 40);
    assert!(app.is_sidebar_visible());
    let more = app.file_change_more_hit.expect("more row");

    let click = |column, row| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    app.handle_mouse_event(click(more.x, more.y));
    assert!(app.file_change_scroll > 0);

    let area = app.sidebar_changes_inner_area;
    let before = app.file_change_scroll;
    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: area.x,
        row: area.y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(app.file_change_scroll >= before);
}

#[test]
fn composer_shows_mode_provider_model_and_temperature() {
    let mut app = test_app();
    app.context_temperature = Some(0.7);
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("ASK"));
    assert!(rendered.contains("gemini-3.8-flash"));
    assert!(rendered.contains("temp 0.70"));
}

#[test]
fn composer_falls_back_to_medium_tier_for_out_of_range_settings() {
    use meerai_common::settings::Temperature;

    let mut app = test_app();
    app.context_temperature = Some(Temperature::new(5.0)).and_then(Temperature::effective);
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("effort medium"));
    assert!(rendered.contains("temp 0.20"));
    assert!(!rendered.contains("5.00"));
    assert!(!rendered.contains("temp default"));
}

#[test]
fn statusline_warns_when_the_os_sandbox_is_unavailable() {
    let mut app = test_app();
    app.sandbox_active = false;
    app.sandbox_kind = "host".to_string();
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("host sandbox"));
}

#[test]
fn statusline_shows_workspace_path_and_git_branch() {
    let mut app = test_app();
    app.git_branch = Some("feature/ui".to_string());
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("feature/ui"));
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

#[test]
fn anchor_rail_numbers_user_turns_and_jumps_on_click() {
    let mut app = test_app();
    for idx in 0..8 {
        push_anchor_turn(&mut app, &format!("question {idx}"));
    }

    render_rows_with_size(&mut app, 120, 24);
    let rows = render_rows_with_size(&mut app, 120, 24);
    let rail = app.anchor_rail_area;
    assert!(rail.width >= 1);
    assert!(rail.x > app.transcript_inner_area.right());
    assert!(rail.x < 120 - 30, "rail sits left of the sidebar");

    let layout = app.anchor_rail_layout(rail);
    assert_eq!(layout.marks.len(), 8);
    assert!(!layout.top_gap && !layout.bottom_gap);
    let numbers: Vec<usize> = layout.marks.iter().map(|mark| mark.number).collect();
    assert_eq!(numbers, (1..=8).collect::<Vec<_>>());
    for (idx, mark) in layout.marks.iter().enumerate() {
        assert_eq!(mark.row, rail.y + idx as u16);
        assert_eq!(
            rail_text(&rows[mark.row as usize], rail),
            mark.number.to_string()
        );
    }

    let last = *layout.marks.last().unwrap();
    assert!(app.handle_mouse_event(mouse_event(
        crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        rail.x,
        last.row,
    )));
    assert_eq!(
        app.tab().scroll_offset,
        last.line.min(app.tab().max_scroll())
    );
    assert!(app.tab().scroll_offset > 0);
}

#[test]
fn anchor_rail_hover_targets_the_turn_band() {
    let mut app = test_app();
    for idx in 0..8 {
        push_anchor_turn(&mut app, &format!("question {idx}"));
    }
    render_rows_with_size(&mut app, 120, 24);
    render_rows_with_size(&mut app, 120, 24);

    let rail = app.anchor_rail_area;
    eprintln!("rail={rail:?} anchors={:?}", app.transcript_anchors);
    let mark = app.anchor_rail_layout(rail).marks[3];
    eprintln!("mark={mark:?}");
    app.handle_mouse_event(mouse_event(
        crossterm::event::MouseEventKind::Moved,
        rail.x,
        mark.row,
    ));
    assert_eq!(app.anchor_rail_hover, Some(mark.row));
    let zone = app
        .thinking_hit_zones
        .iter()
        .find(|zone| zone.entry_idx == mark.entry_idx)
        .copied()
        .expect("turn band");
    assert!(zone.start_line < zone.end_line);
}

#[test]
fn anchor_rail_elides_turns_that_do_not_fit_and_the_gap_jumps_to_the_end() {
    let mut app = test_app();
    for idx in 0..30 {
        push_anchor_turn(&mut app, &format!("question {idx}"));
    }

    render_rows_with_size(&mut app, 120, 24);
    render_rows_with_size(&mut app, 120, 24);
    let rail = app.anchor_rail_area;
    assert_eq!(rail.width, 2, "two digits for turn 30");

    let layout = app.anchor_rail_layout(rail);
    let used = layout.marks.len() + usize::from(layout.top_gap) + usize::from(layout.bottom_gap);
    assert!(used <= rail.height as usize);
    assert!(layout.top_gap, "earlier turns are hidden above");
    let numbers: Vec<usize> = layout.marks.iter().map(|mark| mark.number).collect();
    assert!(numbers.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(numbers.last(), Some(&30), "the followed turn stays visible");

    let first_line = app.transcript_anchors[0].line;
    assert!(app.handle_mouse_event(mouse_event(
        crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        rail.x,
        rail.y,
    )));
    assert_eq!(
        app.tab().scroll_offset,
        first_line.min(app.tab().max_scroll())
    );
    assert!(!app.tab().auto_follow);
}

#[test]
fn anchor_rail_hides_when_the_transcript_fits_the_viewport() {
    let mut app = test_app();
    push_anchor_turn(&mut app, "short");

    render_rows_with_size(&mut app, 120, 24);
    render_rows_with_size(&mut app, 120, 24);
    assert_eq!(app.anchor_rail_area, Rect::default());
    assert!(!app.anchor_rail_visible());
}

#[test]
fn turn_digest_renders_after_the_turn_content() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "first".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "I will check the TUI mouse handling code.".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    app.tab_mut()
        .transcript
        .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
            call_id: "c1".to_string(),
            name: "code-shell".to_string(),
            args: "{}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: None,
            expanded: false,
        }));
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "second".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "Done second.".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });

    let out = render_to_string(&mut app);
    let message = out
        .find("I will check the TUI mouse handling code.")
        .unwrap();
    let digest = out.find("+ 1 command").unwrap();
    let next_user = out.find("second").unwrap();
    assert!(message < digest, "digest follows the turn content");
    assert!(digest < next_user, "digest precedes the next turn");
}

#[test]
fn groups_contiguous_activity_around_visible_assistant_messages() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "fix it".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "I do ...".to_string(),
        reasoning: "initial thought".to_string(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    for i in 0..2 {
        app.tab_mut()
            .transcript
            .push(TranscriptEntry::ToolCall(crate::app::ToolCallEntry {
                call_id: format!("c-{i}"),
                name: "code-grep".to_string(),
                args: "{}".to_string(),
                status: ToolCallStatus::Succeeded,
                output: None,
                expanded: false,
            }));
    }
    for i in 0..4 {
        app.tab_mut().transcript.push(TranscriptEntry::Assistant {
            text: String::new(),
            reasoning: format!("step thought {i}"),
            streaming: false,
            reasoning_expanded: false,
            at_ms: 0,
        });
    }
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "....".to_string(),
        reasoning: "final thought".to_string(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });

    let collapsed = render_to_string(&mut app);
    let d1 = collapsed.find("+ 1 thought").expect("first digest");
    let m1 = collapsed.find("I do ...").expect("first message");
    let d2 = collapsed
        .find("+ 2 tools · 5 thoughts")
        .expect("second digest");
    let m2 = collapsed.find("....").expect("final message");
    assert!(d1 < m1 && m1 < d2 && d2 < m2, "{collapsed}");

    app.tab_mut().turn_activity.insert(1, true);
    let expanded_first = render_to_string(&mut app);
    assert!(expanded_first.contains("- 1 thought"));
    assert!(expanded_first.contains("+ 2 tools · 5 thoughts"));
    assert!(expanded_first.contains("+ Thought (1 line)"));
    assert!(!expanded_first.contains("Searched"));
}

#[test]
fn double_click_in_utf8_gutter_does_not_panic_and_selects_first_word() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "hello world".to_string(),
        at_ms: 0,
    });
    app.tab_mut().turn_activity.insert(1, true);
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "answer two".to_string(),
        reasoning: "thinking deeply".to_string(),
        streaming: false,
        reasoning_expanded: true,
        at_ms: 0,
    });
    let _ = render_to_string(&mut app);

    let user_row_idx = app
        .transcript_wrapped_lines
        .iter()
        .position(|line| line.text.contains("hello world"))
        .expect("user row");
    let reasoning_row_idx = app
        .transcript_wrapped_lines
        .iter()
        .position(|line| line.text.contains("thinking deeply"))
        .expect("reasoning row");
    let assistant_row_idx = app
        .transcript_wrapped_lines
        .iter()
        .position(|line| line.text.contains("answer two"))
        .expect("assistant row");

    assert_eq!(app.word_bounds_at(user_row_idx, 0), Some((2, 6)));
    assert_eq!(app.word_bounds_at(reasoning_row_idx, 1), Some((4, 11)));

    let inner = app.transcript_inner_area;
    let vis_start = app.tab().scroll_offset;
    let y = inner.y + (assistant_row_idx - vis_start) as u16;
    let x = inner.x;
    for _ in 0..2 {
        app.handle_mouse_event(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: x,
            row: y,
            modifiers: crossterm::event::KeyModifiers::NONE,
        });
        app.handle_mouse_event(crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left),
            column: x,
            row: y,
            modifiers: crossterm::event::KeyModifiers::NONE,
        });
    }
    assert_eq!(app.last_copied_text.as_deref(), Some("answer"));
}

#[test]
fn queued_panel_tracks_hover_and_edits_or_removes_items() {
    let mut app = test_app();
    app.tab_mut().is_running = true;
    app.tab_mut().queued = vec!["first task".to_string(), "second task".to_string()];

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("first task"));
    assert!(rendered.contains("second task"));
    let edit_zone = app
        .queued_hit_zones
        .iter()
        .find(|z| z.kind == crate::app::QueuedHitKind::Edit(0))
        .copied()
        .expect("edit hit zone");
    let remove_zone = app
        .queued_hit_zones
        .iter()
        .find(|z| z.kind == crate::app::QueuedHitKind::Remove(1))
        .copied()
        .expect("remove hit zone");

    assert!(app.handle_mouse_event(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Moved,
        column: edit_zone.rect.x,
        row: edit_zone.rect.y,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }));
    assert_eq!(app.hovered_queued, Some(edit_zone.kind));

    assert!(app.handle_mouse_event(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: remove_zone.rect.x,
        row: remove_zone.rect.y,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }));
    assert_eq!(app.tab().queued, vec!["first task".to_string()]);

    assert!(app.handle_mouse_event(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: edit_zone.rect.x,
        row: edit_zone.rect.y,
        modifiers: crossterm::event::KeyModifiers::NONE,
    }));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::QueuedEdit { index: 0, .. })
    ));
    app.handle_key_event(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('!'),
        crossterm::event::KeyModifiers::NONE,
    ));
    app.handle_key_event(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert!(app.modal.is_none());
    assert_eq!(app.tab().queued, vec!["first task!".to_string()]);
}

#[test]
fn queued_band_anchors_above_composer_and_wraps_text() {
    let mut app = test_app();
    app.tab_mut().is_running = true;
    app.tab_mut().queued = vec![
        "a long queued message that wraps over several narrow rows in the band".to_string(),
        "second task".to_string(),
    ];

    render_to_string(&mut app);

    let band = app.queued_band_area;
    let composer = app.composer_block_area;
    assert_eq!(band.x, composer.x);
    assert_eq!(band.width, composer.width);
    assert_eq!(band.y + band.height, composer.y);
    assert_eq!(band.height, 2, "one row per queued message");

    let rows = render_rows_with_size(&mut app, 60, 28);
    let band = app.queued_band_area;
    let composer = app.composer_block_area;
    assert_eq!(band.y + band.height, composer.y);
    assert!(
        band.height > 2,
        "long queued text should wrap at 60 columns"
    );
    let band_text = rows[band.y as usize..(band.y + band.height) as usize].concat();
    assert!(band_text.contains("second task"));

    let backend = TestBackend::new(60, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let buf = terminal.backend().buffer();
    assert_eq!(
        buf[(band.x + 1, band.y)].bg,
        crate::theme::Palette::default().surface_high
    );
    assert_eq!(
        buf[(band.x + 1, band.y + band.height - 1)].bg,
        crate::theme::Palette::default().surface_high,
        "the whole band shares one background"
    );
}

#[test]
fn queued_edit_dialog_wraps_and_keeps_the_cursor_visible() {
    let mut app = test_app();
    app.tab_mut().queued = vec!["first".to_string()];
    let long = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega";
    app.modal = Some(crate::app::ActiveModal::QueuedEdit {
        index: 0,
        input: TextInput::with_cursor(long, long.len()),
        error: None,
    });

    let rendered = render_to_string(&mut app);
    assert!(rendered.matches('›').count() > 1, "text should wrap");
    assert!(rendered.contains("omega"), "cursor tail should be visible");
}

#[test]
fn statusline_shells_counter_opens_the_shell_detail() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

    let mut app = test_app();
    let (_, run_id) = app.start_shell_run("sleep 5".to_string());
    let _ = render_to_string(&mut app);

    let (hit, _) = app
        .runs_hits
        .iter()
        .find(|(_, kind)| *kind == RunKind::Shells)
        .copied()
        .expect("statusline shells counter");
    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: hit.x,
        row: hit.y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Runs {
            kind: RunKind::Shells,
            ..
        })
    ));

    let _ = render_to_string(&mut app);
    let row = app
        .modal_hit_zones
        .iter()
        .find(|zone| matches!(zone.kind, ModalHitKind::ListItem(0)))
        .map(|zone| zone.rect)
        .expect("shells list row");
    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: row.x + 1,
        row: row.y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(
        app.modal,
        Some(ActiveModal::RunDetail {
            run: RunTarget::Shell(id),
            ..
        }) if id == run_id
    ));

    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("sleep 5"));
    assert!(rendered.contains("waiting for output"));
}

#[test]
fn transcript_selection_uses_black_text_on_white() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "select me".to_string(),
        at_ms: 0,
    });
    let _ = render_to_string(&mut app);
    let inner = app.transcript_inner_area;
    app.doc_selection = Some(crate::app::DocSelection {
        anchor: crate::app::DocPos { line: 0, col: 0 },
        head: crate::app::DocPos { line: 0, col: 5 },
        active: true,
    });

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let cell = terminal
        .backend()
        .buffer()
        .cell((inner.x + 1, inner.y))
        .unwrap();
    assert_eq!(cell.bg, ratatui::style::Color::White);
    assert_eq!(cell.fg, ratatui::style::Color::Black);
}

#[test]
fn wrapped_rows_break_at_word_boundaries_and_repeat_the_hang() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "- alpha beta gamma delta epsilon zeta eta theta iota kappa lambda\n".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    let _ = render_to_string_with_size(&mut app, 36, 24);

    let start = app
        .transcript_wrapped_lines
        .iter()
        .position(|row| row.text.contains("• alpha"))
        .expect("bullet row");
    let first = &app.transcript_wrapped_lines[start];
    assert!(first.soft_wrapped_next, "{:?}", first.text);
    assert!(first.text.ends_with(' '), "{:?}", first.text);

    let next = &app.transcript_wrapped_lines[start + 1];
    assert_eq!(next.hang_len, 4);
    assert!(next.text.starts_with("    "), "{:?}", next.text);
}

#[test]
fn wrapped_selection_joins_rows_without_the_hang_prefix() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "- alpha beta gamma delta epsilon zeta eta theta iota kappa lambda\n".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    let _ = render_to_string_with_size(&mut app, 36, 24);

    let start = app
        .transcript_wrapped_lines
        .iter()
        .position(|row| row.text.contains("• alpha"))
        .expect("bullet row");
    let copied = app.extract_doc_selected_text(crate::app::DocSelection {
        anchor: crate::app::DocPos {
            line: start,
            col: 0,
        },
        head: crate::app::DocPos {
            line: start + 1,
            col: 200,
        },
        active: false,
    });
    assert!(copied.starts_with("• alpha"), "{copied:?}");
    assert!(!copied.contains("    "), "{copied:?}");
    assert_eq!(copied.matches("alpha").count(), 1);
}

#[test]
fn wrapped_error_selection_preserves_continuation_text_without_clipping() {
    let mut app = test_app();
    let error_text = "provider error: LLM stream error: Web stream error for model 'anthropic::deepseek-v4.1-flash-1214 (adapter: Anthropic)'.\nCause: error sending request for url (https://api.example.com/messages): client error (SendRequest): http2 error: keep-alive timed out".to_string();
    app.tab_mut().transcript.push(TranscriptEntry::Error {
        text: error_text.clone(),
        expanded: true,
    });
    let _ = render_to_string_with_size(&mut app, 60, 24);

    let start = app
        .transcript_wrapped_lines
        .iter()
        .position(|row| row.text.contains("provider error:"))
        .expect("error start row");
    let end = app
        .transcript_wrapped_lines
        .iter()
        .rposition(|row| row.text.contains("keep-alive timed out"))
        .expect("error end row");
    assert!(end > start + 1, "expected wrapped rows");
    assert_eq!(app.transcript_wrapped_lines[start].gutter_len, 4);
    assert_eq!(app.transcript_wrapped_lines[start + 1].gutter_len, 0);

    let copied = app.extract_doc_selected_text(crate::app::DocSelection {
        anchor: crate::app::DocPos {
            line: start,
            col: 0,
        },
        head: crate::app::DocPos {
            line: end,
            col: 200,
        },
        active: false,
    });
    assert_eq!(copied, error_text);
}

#[test]
fn wide_characters_wrap_by_display_width() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "名前".repeat(40),
        at_ms: 0,
    });
    let _ = render_to_string_with_size(&mut app, 40, 24);
    let inner = app.transcript_inner_area.width as usize;
    let rows: Vec<_> = app
        .transcript_wrapped_lines
        .iter()
        .filter(|row| row.text.contains('名'))
        .collect();
    assert!(rows.len() > 1);
    for row in rows {
        assert!(
            crate::app::display_width(&row.text) <= inner,
            "{:?}",
            row.text
        );
    }
}

#[test]
fn word_bounds_map_wide_characters_to_display_columns() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "名前 test".to_string(),
        at_ms: 0,
    });
    let _ = render_to_string_with_size(&mut app, 80, 24);
    let row = app
        .transcript_wrapped_lines
        .iter()
        .position(|line| line.text.contains("test"))
        .expect("row");
    assert_eq!(app.word_bounds_at(row, 7), Some((5, 8)));
}

#[test]
fn typing_loop_arguments_places_the_cursor_after_the_last_digit() {
    use ratatui::layout::Position;

    let mut app = test_app();
    app.skills = meerai_skills::builtin_skills();
    for ch in "/loop 1234".chars() {
        app.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    assert_eq!(app.tab().input, "/loop 1234");
    assert_eq!(app.tab().cursor, 10);

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|frame| render(frame, &mut app)).unwrap();
    let position = terminal.backend().cursor_position();
    assert!(terminal.backend().cursor_visible());

    let content = app.composer_input_area;
    assert_eq!(
        position,
        Position {
            x: content.x + 10,
            y: content.y
        }
    );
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

#[test]
fn statusline_mcp_counter_shows_connected_and_failed() {
    let mut app = test_app();
    app.mcp_servers = vec![
        mcp_view("docs", "connected", None),
        mcp_view("search", "connected", None),
        mcp_view("broken", "failed", Some("connection refused")),
    ];
    let rendered = render_to_string(&mut app);

    assert!(rendered.contains("mcp 2/3"), "{rendered}");
    assert!(rendered.contains("1 failed"), "{rendered}");
    assert!(app.mcp_hit.is_some(), "the counter must be clickable");
}

#[test]
fn statusline_hides_the_mcp_counter_when_no_servers_exist() {
    let mut app = test_app();
    app.mcp_servers.clear();
    let rendered = render_to_string(&mut app);
    assert!(!rendered.contains("mcp "), "{rendered}");
    assert!(app.mcp_hit.is_none());
}

#[test]
fn clicking_the_mcp_counter_opens_the_servers_modal() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

    let mut app = test_app();
    app.mcp_servers = vec![
        mcp_view("docs", "connected", None),
        mcp_view("broken", "failed", Some("connection refused")),
    ];
    let _ = render_to_string(&mut app);
    let hit = app.mcp_hit.expect("mcp counter");

    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: hit.x,
        row: hit.y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(matches!(app.modal, Some(ActiveModal::McpServers { .. })));
}

#[test]
fn hovering_the_mcp_counter_sets_the_status_hit() {
    use crossterm::event::{MouseEvent, MouseEventKind};

    let mut app = test_app();
    app.mcp_servers = vec![mcp_view("docs", "connected", None)];
    let _ = render_to_string(&mut app);
    let hit = app.mcp_hit.expect("mcp counter");

    app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Moved,
        column: hit.x,
        row: hit.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(app.hovered_status, Some(StatusHitKind::McpServers));
}

#[test]
fn the_mcp_modal_lists_connected_and_failed_servers_with_errors() {
    let mut app = test_app();
    app.mcp_servers = vec![
        mcp_view("docs", "connected", None),
        mcp_view("broken", "failed", Some("connection refused")),
        mcp_view("idle", "configured", None),
    ];
    app.modal = Some(ActiveModal::McpServers { selected: 0 });
    let rendered = render_to_string(&mut app);

    assert!(rendered.contains("MCP servers"), "{rendered}");
    assert!(rendered.contains("1 connected"), "{rendered}");
    assert!(rendered.contains("1 failed"), "{rendered}");
    assert!(rendered.contains("docs"), "{rendered}");
    assert!(rendered.contains("broken"), "{rendered}");
    assert!(rendered.contains("connection refused"), "{rendered}");
    assert!(rendered.contains("idle"), "{rendered}");
}

#[test]
fn the_mcp_modal_sorts_failures_first() {
    let mut app = test_app();
    app.mcp_servers = vec![
        mcp_view("aaa_connected", "connected", None),
        mcp_view("zzz_broken", "failed", Some("boom")),
    ];
    app.modal = Some(ActiveModal::McpServers { selected: 0 });
    let rendered = render_to_string(&mut app);
    let broken = rendered.find("zzz_broken").expect("failed server");
    let connected = rendered.find("aaa_connected").expect("connected server");
    assert!(broken < connected, "failures must render before successes");
}

#[test]
fn an_untrusted_project_server_is_visible_and_explains_the_fix() {
    let mut app = test_app();
    app.mcp_servers = vec![mcp_view("dbx", "needs trust", Some("run /mcp trust"))];
    let rendered = render_to_string(&mut app);

    assert!(rendered.contains("mcp 0/1"), "{rendered}");
    assert!(rendered.contains("1 needs trust"), "{rendered}");
    assert!(app.mcp_hit.is_some(), "the counter must stay clickable");
}

#[test]
fn an_untrusted_server_is_never_silent_in_the_modal() {
    let mut app = test_app();
    app.mcp_servers = vec![mcp_view("dbx", "needs trust", Some("run /mcp trust"))];
    app.modal = Some(ActiveModal::McpServers { selected: 0 });
    let rendered = render_to_string(&mut app);

    assert!(rendered.contains("dbx"), "{rendered}");
    assert!(rendered.contains("needs trust"), "{rendered}");
    assert!(
        rendered.contains("1 need trust"),
        "the title must count them: {rendered}"
    );
    assert!(
        !rendered.contains("No MCP servers configured"),
        "the file exists; the empty state would be a lie: {rendered}"
    );
    assert!(
        rendered.contains("t trust"),
        "the t hint must be discoverable: {rendered}"
    );
}

#[test]
fn the_sidebar_marks_untrusted_servers_before_connected_ones() {
    let mut app = test_app();
    app.mcp_servers = vec![
        mcp_view("live", "connected", None),
        mcp_view("dbx", "needs trust", Some("run /mcp trust")),
    ];
    let rendered = render_to_string(&mut app);

    assert!(rendered.contains("1 need trust"), "{rendered}");
    assert!(
        rendered.contains("dbx"),
        "the sidebar clips; an untrusted server must win the visible row: {rendered}"
    );
}

#[test]
fn the_mcp_modal_closes_on_escape() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut app = test_app();
    app.mcp_servers = vec![mcp_view("docs", "connected", None)];
    app.modal = Some(ActiveModal::McpServers { selected: 0 });
    app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(app.modal.is_none());
}

#[test]
fn the_mcp_modal_renders_an_empty_hint() {
    let mut app = test_app();
    app.mcp_servers.clear();
    app.modal = Some(ActiveModal::McpServers { selected: 0 });
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains(".mcp.json"), "{rendered}");
}

#[test]
fn sidebar_lists_mcp_servers_with_their_status() {
    let mut app = test_app();
    app.mcp_servers = vec![
        mcp_view("docs", "connected", None),
        mcp_view("broken", "failed", Some("boom")),
    ];
    let rendered = render_to_string(&mut app);
    assert!(rendered.contains("MCP (2)"), "{rendered}");
    assert!(rendered.contains("1 failed"), "{rendered}");
    assert!(
        rendered.contains("[failed]"),
        "a failed server must be visible in the sidebar: {rendered}"
    );
    assert!(
        rendered.contains("mcp 1/2"),
        "the statusline must show the totals"
    );
}

#[test]
fn sidebar_reports_mcp_failures_first_when_rows_are_clipped() {
    let mut app = test_app();
    app.mcp_servers = vec![
        mcp_view("aaa_connected", "connected", None),
        mcp_view("zzz_broken", "failed", Some("boom")),
    ];
    let rendered = render_to_string(&mut app);
    assert!(
        rendered.contains("zzz_broken"),
        "the failing server must survive clipping: {rendered}"
    );
}

#[test]
fn apply_host_info_fills_servers_and_context_from_the_snapshot() {
    let mut app = test_app();
    app.mcp_servers.clear();
    let info = meerai_host::HostInfoSnapshot {
        mcp_servers: vec![meerai_host::HostMcpServerInfo {
            name: "dbx".to_string(),
            kind: "http".to_string(),
            enabled: true,
            status: meerai_host::HostMcpStatus::Configured,
            tools: Vec::new(),
            detail: None,
        }],
        ..Default::default()
    };
    app.apply_host_info(&info);

    assert_eq!(app.mcp_servers.len(), 1);
    assert_eq!(app.mcp_servers[0].status, "configured");
    let rendered = render_to_string(&mut app);
    assert!(
        !rendered.contains("MCP       none"),
        "the sidebar must not say none after the snapshot: {rendered}"
    );
    assert!(rendered.contains("dbx"), "{rendered}");
}

#[test]
fn user_and_turn_final_agent_render_clock_times() {
    let mut app = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "first question".to_string(),
        at_ms: 1_700_000_000_000,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "first answer".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 1_700_000_060_000,
    });
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "second question".to_string(),
        at_ms: 1_700_000_120_000,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "second answer".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 1_700_000_180_000,
    });

    let rows = render_rows_with_size(&mut app, 120, 40);
    let first = clock_label(1_700_000_000_000);
    let first_answer = clock_label(1_700_000_060_000);
    let second = clock_label(1_700_000_120_000);
    let second_answer = clock_label(1_700_000_180_000);
    assert!(!first.is_empty());
    let row_of = |needle: &str| rows.iter().position(|row| row.contains(needle));
    let area = app.transcript_inner_area;
    let trimmed = |row: usize| {
        rows[row]
            .chars()
            .skip(area.x as usize)
            .take(area.width as usize)
            .collect::<String>()
            .trim()
            .to_string()
    };

    let user_row = row_of("▌ first question").expect("first user row");
    assert!(
        !rows[user_row].contains(&first),
        "the user clock must not share the message row: {rows:#?}"
    );
    assert_eq!(trimmed(user_row - 1), first, "rows: {rows:#?}");

    let answer_row = row_of("first answer").expect("first answer row");
    assert!(
        !rows[answer_row].contains(&first_answer),
        "the agent clock must not share the reply row: {rows:#?}"
    );
    assert_eq!(trimmed(answer_row - 1), first_answer, "rows: {rows:#?}");

    let second_user_row = row_of("▌ second question").expect("second user row");
    assert_eq!(trimmed(second_user_row - 1), second, "rows: {rows:#?}");

    let second_answer_row = row_of("second answer").expect("second answer row");
    assert_eq!(
        trimmed(second_answer_row - 1),
        second_answer,
        "rows: {rows:#?}"
    );
}

#[test]
fn renders_mcp_oauth_modal_with_open_browser_hint_url_and_paste_field() {
    let mut app = test_app();
    app.modal = Some(ActiveModal::McpOAuth {
        server: "packvision".to_string(),
        url: "https://api.packvision.vn/authorize?client_id=abc&state=st-1".to_string(),
        callback_url: "http://127.0.0.1:43210/oauth/callback".to_string(),
        input: TextInput::default(),
        error: None,
        busy: false,
    });
    let screen = render_to_string(&mut app);
    assert!(screen.contains("Authorize MCP (packvision)"));
    assert!(screen.contains("Press [o] to open browser or [ctrl+y] to copy URL."));
    assert!(screen.contains("open browser"));
    assert!(screen.contains("ctrl+y"));
}
