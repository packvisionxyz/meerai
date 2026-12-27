use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use meerai_agents::{
    AgentEvent, ErrorCode, ItemDelta, ItemStatus, SessionItem, TurnEndReason, Usage,
};
use meerai_common::providers::ProviderCatalog;
use meerai_common::secrets::MemorySecretStore;
use meerai_core::EffectClass;

use super::*;

fn without_timestamps(entries: &[TranscriptEntry]) -> Vec<TranscriptEntry> {
    entries
        .iter()
        .map(|entry| match entry.clone() {
            TranscriptEntry::User { text, .. } => TranscriptEntry::User { text, at_ms: 0 },
            TranscriptEntry::Assistant {
                text,
                reasoning,
                streaming,
                reasoning_expanded,
                ..
            } => TranscriptEntry::Assistant {
                text,
                reasoning,
                streaming,
                reasoning_expanded,
                at_ms: 0,
            },
            other => other,
        })
        .collect()
}

fn test_app() -> (
    AppState,
    mpsc::UnboundedReceiver<AgentCommand>,
    Arc<MemorySecretStore>,
) {
    let (tx, rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    secrets.set_key("gemini", "test-gemini-key").unwrap();
    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let app = AppState::new(AppDeps {
        active_provider: "gemini".to_string(),
        model: "gemini-3.8-flash".to_string(),
        workspace_root: PathBuf::from("."),
        cmd_tx: tx,
        runtime,
        secrets: secrets.clone(),
        settings,
        config_dir: None,
    });
    (app, rx, secrets)
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn key_mod(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, modifiers)
}

fn type_text(app: &mut AppState, text: &str) {
    for ch in text.chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
}

mod commands;
mod events;
