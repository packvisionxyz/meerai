use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use meerai_common::providers::{ProviderCatalog, RuntimeProviderState};
use meerai_common::secrets::{MemorySecretStore, SecretStore};
use meerai_common::settings::AppSettings;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use tokio::sync::mpsc;

use super::*;
use crate::app::AppDeps;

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

#[test]
fn sidebar_adapts_to_width_and_handles_update_hit_zone() {
    let mut app = test_app();
    app.file_changes.push(crate::app::FileChangeEntry {
        status: "M".to_string(),
        path: "meerai-tui/src/ui.rs".to_string(),
        staged: false,
        unstaged: true,
    });
    app.update_available = Some("9.9.9".to_string());

    let wide = render_to_string_with_size(&mut app, 120, 30);
    assert!(wide.contains("SESSION"));
    assert!(wide.contains("File Changes (1)"));
    assert!(wide.contains("UPDATE  v9.9.9"));
    assert_eq!(app.visible_file_change_rows, 1);
    assert!(app.sidebar_changes_inner_area.width > 0);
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

    let narrow = render_to_string_with_size(&mut app, 90, 28);
    assert!(!narrow.contains("File Changes (1)"));
    assert_eq!(app.visible_file_change_rows, 0);
    assert_eq!(app.sidebar_changes_inner_area, Rect::default());
}
