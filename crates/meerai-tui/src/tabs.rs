use std::path::Path;

use meerai_session::SessionId;
use meerai_store::Store;
use serde::{Deserialize, Serialize};

const TABS_KEY: &str = "ui_tabs";

#[derive(Debug, Default, Serialize, Deserialize)]
struct SavedTabs {
    #[serde(default)]
    sessions: Vec<String>,
    #[serde(default)]
    active: usize,
    #[serde(default)]
    workspace: Option<String>,
    #[serde(default)]
    empty_session: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RestoredTabs {
    pub sessions: Vec<SessionId>,
    pub empty_session: Option<SessionId>,
}

pub fn restored_tabs_for(store: &Store, workspace: &Path) -> RestoredTabs {
    let saved = store
        .config()
        .get::<SavedTabs>(TABS_KEY)
        .ok()
        .flatten()
        .unwrap_or_default();
    restored_from(saved, workspace)
}

fn restored_from(saved: SavedTabs, workspace: &Path) -> RestoredTabs {
    if saved.workspace.as_deref() != Some(workspace.to_string_lossy().as_ref()) {
        return RestoredTabs::default();
    }
    RestoredTabs {
        sessions: saved
            .sessions
            .iter()
            .filter_map(|raw| SessionId::parse(raw).ok())
            .collect(),
        empty_session: saved
            .empty_session
            .as_deref()
            .and_then(|raw| SessionId::parse(raw).ok()),
    }
}

pub fn save(
    store: &Store,
    tabs: &[SessionId],
    active: usize,
    workspace: &Path,
    empty_session: Option<&SessionId>,
) {
    let saved = SavedTabs {
        sessions: tabs.iter().map(|id| id.to_string()).collect(),
        active,
        workspace: Some(workspace.to_string_lossy().to_string()),
        empty_session: empty_session.map(|id| id.to_string()),
    };
    let _ = store.config().set(TABS_KEY, &saved);
}
