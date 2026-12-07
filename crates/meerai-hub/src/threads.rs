use std::path::{Path, PathBuf};
use std::sync::Arc;

use meerai_host::{SessionOpener, SessionRegistry};
use meerai_session::SessionId;
use meerai_store::{HubAgent, HubWorkspaceIsolation, Store};

use crate::error::HubError;
use crate::worktree::ensure_agent_worktree;

pub(crate) fn thread_base_dir(data_dir: Option<&Path>, workspace: &str) -> PathBuf {
    data_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(workspace).join(".meerai"))
}

pub(crate) fn thread_cwd(data_dir: Option<&Path>, agent: &HubAgent) -> Result<PathBuf, HubError> {
    let cwd = if agent.workspace_isolation == HubWorkspaceIsolation::GitWorktree {
        let base = thread_base_dir(data_dir, &agent.workspace);
        ensure_agent_worktree(&base, Path::new(&agent.workspace), &agent.id)?
    } else {
        PathBuf::from(&agent.workspace)
    };
    Ok(cwd.canonicalize().unwrap_or(cwd))
}

pub(crate) async fn open_or_create_latest_thread(
    store: &Store,
    registry: &Arc<SessionRegistry>,
    opener: &Arc<dyn SessionOpener>,
    data_dir: Option<&Path>,
    agent: &HubAgent,
    max_turn_secs: u64,
) -> Result<SessionId, HubError> {
    let cwd = thread_cwd(data_dir, agent)?;
    let hub = store.hub();
    match hub.latest_thread_for_agent(&agent.id)? {
        Some(session_id) => {
            let sid = SessionId::from(session_id.as_str());
            if !registry.has_session(&sid) {
                let opened = opener
                    .open_hub_session(&sid, &agent.id, max_turn_secs)
                    .await?;
                registry.register_opened(opened);
            }
            Ok(sid)
        }
        None => {
            let opened = opener
                .create_hub_session(&cwd, &agent.id, max_turn_secs)
                .await?;
            let sid = opened.session_id.clone();
            hub.attach_session_to_agent(sid.as_str(), &agent.id, None)?;
            registry.register_opened(opened);
            Ok(sid)
        }
    }
}

pub(crate) async fn open_or_create_thread(
    store: &Store,
    registry: &Arc<SessionRegistry>,
    opener: &Arc<dyn SessionOpener>,
    data_dir: Option<&Path>,
    agent: &HubAgent,
    thread_key: Option<&str>,
    max_turn_secs: u64,
) -> Result<SessionId, HubError> {
    let cwd = thread_cwd(data_dir, agent)?;
    let hub = store.hub();
    let existing = match thread_key {
        Some(key) => hub.find_thread_by_key(&agent.id, key)?,
        None => match hub.default_thread_for_agent_in(&agent.id, Some(&cwd.to_string_lossy()))? {
            Some(session_id) => Some(session_id),
            None if agent.workspace_isolation != HubWorkspaceIsolation::GitWorktree => {
                hub.default_thread_for_agent(&agent.id)?
            }
            None => None,
        },
    };
    match existing {
        Some(session_id) => {
            let sid = SessionId::from(session_id.as_str());
            if !registry.has_session(&sid) {
                let opened = opener
                    .open_hub_session(&sid, &agent.id, max_turn_secs)
                    .await?;
                registry.register_opened(opened);
            }
            Ok(sid)
        }
        None => {
            let opened = opener
                .create_hub_session(&cwd, &agent.id, max_turn_secs)
                .await?;
            let sid = opened.session_id.clone();
            hub.attach_session_to_agent(sid.as_str(), &agent.id, thread_key)?;
            registry.register_opened(opened);
            Ok(sid)
        }
    }
}
