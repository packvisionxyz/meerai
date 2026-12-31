use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use meerai_common::jsonc::parse_jsonc;
use meerai_store::HubRunState;
use serde::{Deserialize, Serialize};

use crate::dto::HubNotificationDto;
use crate::workspace_config::atomic_write;

pub const WORKSPACE_NOTIFICATIONS_FILE: &str = ".meerai/notifications.jsonc";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceNotificationState {
    Queued,
    Running,
    Parked,
    Done,
    Failed,
    Cancelled,
    Interrupted,
}

impl From<HubRunState> for WorkspaceNotificationState {
    fn from(value: HubRunState) -> Self {
        match value {
            HubRunState::Queued => Self::Queued,
            HubRunState::Running => Self::Running,
            HubRunState::Parked => Self::Parked,
            HubRunState::Done => Self::Done,
            HubRunState::Failed => Self::Failed,
            HubRunState::Cancelled => Self::Cancelled,
            HubRunState::Interrupted => Self::Interrupted,
        }
    }
}

impl From<WorkspaceNotificationState> for HubRunState {
    fn from(value: WorkspaceNotificationState) -> Self {
        match value {
            WorkspaceNotificationState::Queued => Self::Queued,
            WorkspaceNotificationState::Running => Self::Running,
            WorkspaceNotificationState::Parked => Self::Parked,
            WorkspaceNotificationState::Done => Self::Done,
            WorkspaceNotificationState::Failed => Self::Failed,
            WorkspaceNotificationState::Cancelled => Self::Cancelled,
            WorkspaceNotificationState::Interrupted => Self::Interrupted,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceNotificationEntry {
    pub id: String,
    pub agent_id: String,
    pub agent_name: String,
    pub run_id: String,
    pub state: WorkspaceNotificationState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub est_cost_usd: Option<f64>,
    pub summary: String,
    pub created_at_ms: u64,
    #[serde(default)]
    pub acknowledged: bool,
}

impl WorkspaceNotificationEntry {
    pub fn is_uninformative(&self) -> bool {
        let trimmed = self.summary.trim();
        if trimmed.is_empty() {
            return true;
        }
        if self.state == WorkspaceNotificationState::Done {
            return trimmed == "finished (done)"
                || trimmed == format!("{} finished (done)", self.agent_name)
                || trimmed.ends_with(" finished (done)");
        }
        false
    }

    pub fn into_dto(self, workspace: &str) -> HubNotificationDto {
        HubNotificationDto {
            id: self.id,
            workspace: workspace.to_string(),
            agent_id: self.agent_id,
            agent_name: self.agent_name,
            run_id: self.run_id,
            state: self.state.into(),
            est_cost_usd: self.est_cost_usd,
            summary: self.summary,
            created_at_ms: self.created_at_ms,
            acknowledged: self.acknowledged,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceNotificationsFile {
    #[serde(default)]
    pub notifications: Vec<WorkspaceNotificationEntry>,
}

pub fn workspace_notifications_path(workspace: &Path) -> PathBuf {
    workspace.join(WORKSPACE_NOTIFICATIONS_FILE)
}

pub fn render_starter_workspace_notifications() -> Result<String> {
    render_workspace_notifications_jsonc(&WorkspaceNotificationsFile::default())
}

pub fn render_workspace_notifications_jsonc(file: &WorkspaceNotificationsFile) -> Result<String> {
    let body = serde_json::to_string_pretty(file)?;
    Ok(format!(
        "// Hub workspace run notifications (managed by Meerai Hub)\n{body}\n"
    ))
}

pub fn load_workspace_notifications(workspace: &Path) -> Result<WorkspaceNotificationsFile> {
    let path = workspace_notifications_path(workspace);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(WorkspaceNotificationsFile::default());
        }
        Err(err) => return Err(err).with_context(|| format!("read {}", path.display())),
    };
    let parsed: WorkspaceNotificationsFile =
        parse_jsonc(&raw).with_context(|| format!("parse {}", path.display()))?;
    Ok(parsed)
}

pub fn save_workspace_notifications(
    workspace: &Path,
    file: &WorkspaceNotificationsFile,
) -> Result<()> {
    let path = workspace_notifications_path(workspace);
    let dir = path
        .parent()
        .context("workspace notifications path missing parent directory")?;
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    let rendered = render_workspace_notifications_jsonc(file)?;
    atomic_write(&path, rendered.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(state: WorkspaceNotificationState, summary: &str) -> WorkspaceNotificationEntry {
        WorkspaceNotificationEntry {
            id: "notif-test".to_string(),
            agent_id: "agent-1".to_string(),
            agent_name: "PackVision-secretary".to_string(),
            run_id: "run-1".to_string(),
            state,
            est_cost_usd: None,
            summary: summary.to_string(),
            created_at_ms: 1,
            acknowledged: false,
        }
    }

    #[test]
    fn filters_uninformative_done_notifications_only() {
        assert!(
            entry(
                WorkspaceNotificationState::Done,
                "PackVision-secretary finished (done)",
            )
            .is_uninformative()
        );
        assert!(entry(WorkspaceNotificationState::Done, "finished (done)").is_uninformative());
        assert!(entry(WorkspaceNotificationState::Done, "   ").is_uninformative());
        assert!(
            !entry(
                WorkspaceNotificationState::Done,
                "Daily digest posted to Slack",
            )
            .is_uninformative()
        );
        assert!(
            !entry(WorkspaceNotificationState::Failed, "Provider returned 502",).is_uninformative()
        );
        assert!(
            !entry(
                WorkspaceNotificationState::Parked,
                "Setup suggestions: browse (install/setup suggested)",
            )
            .is_uninformative()
        );
    }
}
