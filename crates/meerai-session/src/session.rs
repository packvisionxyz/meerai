use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use anyhow::{Context, Result};
use genai::chat::ChatMessage;
use meerai_core::ToolObservation;
use meerai_core::env::now_millis;
use meerai_store::Store;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tokio::fs;

use crate::blob::BlobStore;
use crate::compaction::{COMPACTION_INTERRUPTED, open_compactions, open_turns, turn_start};
use crate::event::{
    AbortCause, CompactionResult, LoggedEvent, RewindScope, Seq, SeqRange, SessionEvent,
    TurnEndReason, Usage,
};
use crate::ids::{CallId, SessionId, TurnId};
use crate::projection::{ProjectionPolicy, shadowed_ranges};
use crate::{perms, storage};

mod append;
mod fork;
mod open;
mod query;
mod rewind;
mod update;

pub use query::{
    HistoryHit, history_event_text, history_event_text_in, search_project_history,
    search_project_history_in,
};

const LOCK_FILE: &str = "session.lock";
const TOOL_INTERRUPTED: &str = "tool execution interrupted before completion";

pub fn default_sessions_root() -> PathBuf {
    storage::default_root()
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionConfig {
    pub root: PathBuf,
    pub workspace: PathBuf,
}

impl SessionConfig {
    pub fn new(workspace: impl Into<PathBuf>) -> Self {
        Self {
            root: default_sessions_root(),
            workspace: workspace.into(),
        }
    }

    pub fn with_root(root: impl Into<PathBuf>, workspace: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            workspace: workspace.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionMeta {
    pub id: SessionId,
    pub cwd: PathBuf,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forked_from: Option<SessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherited_event_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<SessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
}

impl SessionMeta {
    fn new(id: SessionId, cwd: PathBuf) -> Self {
        let now = now_millis();
        Self {
            id,
            cwd,
            created_at_ms: now,
            updated_at_ms: now,
            title: None,
            provider: None,
            model: None,
            approval_mode: None,
            git_branch: None,
            git_sha: None,
            forked_from: None,
            inherited_event_count: None,
            parent_session_id: None,
            harness: None,
            remote_session_id: None,
            effort: None,
            temperature: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: SessionId,
    pub dir: PathBuf,
    pub cwd: PathBuf,
    pub title: Option<String>,
    pub model: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub bytes: u64,
    pub parent_session_id: Option<SessionId>,
}

#[derive(Debug, Default)]
struct GitState {
    branch: Option<String>,
    sha: Option<String>,
}

impl GitState {
    async fn detect(workspace: &Path) -> Self {
        let Some(git) = resolve_git_dir(workspace).await else {
            return Self::default();
        };
        let Some(head) = read_text_file(&git.join("HEAD")).await else {
            return Self::default();
        };
        let head = head.trim();
        if let Some(reference) = head.strip_prefix("ref: ") {
            let branch = reference
                .strip_prefix("refs/heads/")
                .unwrap_or(reference)
                .to_string();
            let sha = resolve_git_ref(&git, reference.trim()).await;
            Self {
                branch: Some(branch),
                sha,
            }
        } else if is_git_sha(head) {
            Self {
                branch: None,
                sha: Some(head.to_string()),
            }
        } else {
            Self::default()
        }
    }
}

async fn resolve_git_dir(workspace: &Path) -> Option<PathBuf> {
    let dot_git = workspace.join(".git");
    let meta = fs::metadata(&dot_git).await.ok()?;
    if meta.is_dir() {
        return Some(dot_git);
    }
    if meta.is_file()
        && let Some(raw) = read_text_file(&dot_git).await
        && let Some(gitdir) = raw.trim().strip_prefix("gitdir:")
    {
        let target = PathBuf::from(gitdir.trim());
        return Some(if target.is_absolute() {
            target
        } else {
            workspace.join(target)
        });
    }
    None
}

async fn resolve_git_ref(git: &Path, reference: &str) -> Option<String> {
    if let Some(raw) = read_text_file(&git.join(reference)).await {
        let value = raw.trim();
        if is_git_sha(value) {
            return Some(value.to_string());
        }
    }
    let packed = read_text_file(&git.join("packed-refs")).await?;
    for line in packed.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.starts_with('^') {
            continue;
        }
        let Some((sha, name)) = line.split_once(' ') else {
            continue;
        };
        if name.trim() == reference && is_git_sha(sha) {
            return Some(sha.to_string());
        }
    }
    None
}

async fn read_text_file(path: &Path) -> Option<String> {
    fs::read_to_string(path).await.ok()
}

fn is_git_sha(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[derive(Clone)]
pub struct Session {
    inner: Arc<SessionInner>,
}

struct SessionInner {
    id: SessionId,
    dir: Option<PathBuf>,
    config: Option<SessionConfig>,
    store: Store,
    image_cache: RwLock<HashMap<String, Arc<str>>>,
    events: RwLock<Vec<LoggedEvent>>,
    meta: RwLock<SessionMeta>,
    next_seq: AtomicU64,
    write_guard: Arc<tokio::sync::Mutex<()>>,
    _lock: Option<SessionLock>,
}

struct SessionLock {
    _file: std::fs::File,
}

impl SessionLock {
    fn acquire(dir: &Path, id: &SessionId) -> Result<Self> {
        let lock_path = dir.join(LOCK_FILE);
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .with_context(|| format!("failed to open lock file {}", lock_path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                &lock_path,
                std::fs::Permissions::from_mode(meerai_core::fs_perms::FILE_MODE),
            );
        }
        match file.try_lock() {
            Ok(()) => {
                let _ = file.set_len(0);
                let _ = file.seek(SeekFrom::Start(0));
                let _ = writeln!(file, "pid={}", std::process::id());
                let _ = file.flush();
                Ok(Self { _file: file })
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                let holder = read_lock_holder(&lock_path);
                anyhow::bail!("session {id} is already open ({holder})")
            }
            Err(std::fs::TryLockError::Error(err)) => {
                Err(anyhow::Error::from(err)
                    .context(format!("failed to lock {}", lock_path.display())))
            }
        }
    }
}

fn read_lock_holder(lock_path: &Path) -> String {
    match std::fs::read_to_string(lock_path) {
        Ok(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                "held by another session owner".to_string()
            } else {
                format!("held by {trimmed}")
            }
        }
        Err(_) => "held by another session owner".to_string(),
    }
}

// A half-built fork or child must not survive in the session list. Removal is best effort: the
// original error is always the one reported.
async fn discard_session(session: &Session) {
    if let Some(config) = session.config() {
        let root = config.root.clone();
        let id = session.id().clone();
        let _ = storage::blocking(move || delete_session(&root, &id)).await;
    }
}

fn session_dir(root: &Path, id: &SessionId) -> Result<PathBuf> {
    storage::validate_id(id)?;
    Ok(root.join(id.as_str()))
}

async fn read_sqlite_session(
    config: &SessionConfig,
    id: &SessionId,
) -> Result<(SessionMeta, Vec<LoggedEvent>)> {
    let root = config.root.clone();
    let id = id.clone();
    storage::blocking(move || {
        let store =
            storage::read_only(&root)?.with_context(|| format!("session not found: {id}"))?;
        store.read(|conn| {
            let tx = conn.unchecked_transaction()?;
            let meta =
                storage::meta(&tx, &id)?.with_context(|| format!("session not found: {id}"))?;
            let events = storage::events(&tx, &id)?;
            tx.commit()?;
            Ok((meta, events))
        })
    })
    .await
}

async fn tighten_existing_files(dir: &Path) {
    let _ = perms::tighten_file(&dir.join(LOCK_FILE)).await;
}

pub fn session_lock_holder(root: &Path, id: &SessionId) -> Option<String> {
    let dir = session_dir(root, id).ok()?;
    let lock_path = dir.join(LOCK_FILE);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock_path)
        .ok()?;
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            None
        }
        Err(std::fs::TryLockError::WouldBlock) => Some(read_lock_holder(&lock_path)),
        Err(std::fs::TryLockError::Error(_)) => None,
    }
}

pub fn list_sessions(root: &Path) -> Result<Vec<SessionSummary>> {
    let Some(store) = storage::read_only(root)? else {
        return Ok(Vec::new());
    };
    let mut summaries = store.read(|conn| storage::list(conn, root))?;
    summaries.sort_by(|left, right| {
        right
            .updated_at_ms
            .cmp(&left.updated_at_ms)
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(summaries)
}

pub fn latest_session(root: &Path) -> Result<Option<SessionSummary>> {
    let sessions = list_sessions(root)?;
    Ok(sessions
        .iter()
        .find(|summary| summary.parent_session_id.is_none())
        .cloned()
        .or_else(|| sessions.into_iter().next()))
}

pub async fn read_session_blob(
    config: &SessionConfig,
    id: &SessionId,
    key: &str,
) -> Result<Option<String>> {
    if key.contains('/') || key.contains('\\') || key.contains("..") {
        anyhow::bail!("invalid blob key");
    }
    let root = config.root.clone();
    let id = id.clone();
    let key = key.to_string();
    storage::blocking(move || {
        let Some(store) = storage::read_only(&root)? else {
            return Ok(None);
        };
        BlobStore::new(store, id).get(&key)
    })
    .await
}

pub async fn session_has_user_input(dir: &Path) -> Result<bool> {
    let root = dir.parent().context("missing sessions root")?.to_owned();
    let name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .context("invalid session directory")?;
    let id = SessionId::from(name);
    storage::validate_id(&id)?;
    storage::blocking(move || {
        let store =
            storage::read_only(&root)?.with_context(|| format!("session not found: {id}"))?;
        store.read(|conn| storage::has_user_input(conn, &id))
    })
    .await
}

pub fn delete_session(root: &Path, id: &SessionId) -> Result<bool> {
    let dir = session_dir(root, id)?;
    let Some(store) = storage::read_only(root)? else {
        return Ok(false);
    };
    if store.read(|conn| storage::meta(conn, id))?.is_none() {
        return Ok(false);
    }
    storage::validate_dir(&dir)?;
    perms::create_private_dir_blocking(&dir)?;
    let lock = SessionLock::acquire(&dir, id)?;
    #[cfg(windows)]
    drop(lock);
    // Remove the directory before the row: a failure must not report a deleted session that still
    // has files. The reverse order destroys the row and then fails to remove the files.
    let removed_dir = match std::fs::remove_dir_all(&dir) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => {
            Err(anyhow::Error::from(err).context(format!("failed to delete {}", dir.display())))
        }
    };
    #[cfg(not(windows))]
    let removed_dir = {
        drop(lock);
        removed_dir
    };
    let removed_dir = removed_dir?;
    let store = storage::open(root)?;
    let deleted = store.immediate(|tx| storage::delete(tx, id))?;
    Ok(deleted || removed_dir)
}

fn read_lock<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_lock<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compaction::has_open_compaction;
    use crate::event::{
        CompactionTrigger, ContentBlock, InputSource, StreamDigest, TurnTrigger, Usage,
    };
    use crate::ids::CompactionId;
    use crate::replay::session_usage_from_events;
    use meerai_core::ObservationStatus;
    use std::time::Duration;

    const GIT_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn temp_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("meerai-session-{label}-{}", SessionId::new()))
    }

    fn config(root: &Path) -> SessionConfig {
        SessionConfig {
            root: root.to_path_buf(),
            workspace: root.to_path_buf(),
        }
    }

    fn persisted_meta(root: &Path, id: &SessionId) -> SessionMeta {
        let store = storage::read_only(root).unwrap().unwrap();
        store.read(|conn| storage::meta(conn, id)).unwrap().unwrap()
    }

    fn user(text: &str) -> SessionEvent {
        SessionEvent::UserMessage {
            source: InputSource::User,
            content: vec![ContentBlock::Text(text.to_string())],
        }
    }

    fn started(turn_id: &TurnId) -> SessionEvent {
        SessionEvent::TurnStarted {
            turn_id: turn_id.clone(),
            trigger: TurnTrigger::UserPrompt,
        }
    }

    fn ended(turn_id: &TurnId) -> SessionEvent {
        SessionEvent::TurnEnded {
            turn_id: turn_id.clone(),
            reason: TurnEndReason::Completed,
        }
    }

    #[tokio::test]
    async fn memory_session_appends_in_memory() {
        let session = Session::memory(SessionId::new(), PathBuf::from("/tmp/workspace"));

        let first = session.append(user("hello")).await.unwrap();
        let second = session.append(user("again")).await.unwrap();

        assert_eq!(first, Seq(1));
        assert_eq!(second, Seq(2));
        assert_eq!(session.events().len(), 2);
        assert!(session.dir().is_none());
        assert_eq!(session.meta().cwd, PathBuf::from("/tmp/workspace"));
        session.set_model("gpt-5-mini").await.unwrap();
        assert_eq!(session.meta().model.as_deref(), Some("gpt-5-mini"));
    }

    #[tokio::test]
    async fn project_history_search_is_scoped_and_ranked() {
        let root = temp_root("history");
        let config = config(&root);
        let project = PathBuf::from("/work/repo");
        let nested = PathBuf::from("/work/repo/sub");
        let other = PathBuf::from("/work/other");

        let first = Session::open_or_create(&config, SessionId::new(), project.clone())
            .await
            .unwrap();
        first
            .append(user("fix the sqlite vector search bug"))
            .await
            .unwrap();
        first
            .append(user("unrelated note about lunch"))
            .await
            .unwrap();
        let first_id = first.id().clone();
        first.flush().await.unwrap();
        drop(first);

        let second = Session::open_or_create(&config, SessionId::new(), nested.clone())
            .await
            .unwrap();
        second
            .append(user("sqlite vector search in a subdirectory"))
            .await
            .unwrap();
        let second_id = second.id().clone();
        second.flush().await.unwrap();
        drop(second);

        let third = Session::open_or_create(&config, SessionId::new(), other.clone())
            .await
            .unwrap();
        third
            .append(user("sqlite vector search in another project"))
            .await
            .unwrap();
        third.flush().await.unwrap();
        drop(third);

        let hits = search_project_history(&root, "/work/repo", "sqlite vector", 10).unwrap();
        assert_eq!(hits.len(), 2, "got {hits:?}");
        assert!(
            hits.iter()
                .all(|hit| hit.session_id != SessionId::from_raw(""))
        );
        let ids: Vec<&str> = hits.iter().map(|hit| hit.session_id.as_str()).collect();
        assert!(ids.contains(&first_id.as_str()), "got {ids:?}");
        assert!(ids.contains(&second_id.as_str()), "got {ids:?}");
        assert!(
            hits.iter().all(|hit| hit.snippet.contains("sqlite")),
            "got {hits:?}"
        );

        let exact = search_project_history(&root, "/work/repo", "lunch", 10).unwrap();
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].session_id, first_id);

        let none = search_project_history(&root, "/work/repo", "   ", 10).unwrap();
        assert!(none.is_empty());

        let text = history_event_text(&root, "/work/repo", first_id.as_str(), 1)
            .unwrap()
            .expect("event text");
        assert!(text.contains("sqlite vector search bug"), "got {text}");

        let cross = history_event_text(&root, "/work/repo", first_id.as_str(), 2)
            .unwrap()
            .expect("event text");
        assert!(cross.contains("lunch"), "got {cross}");

        let wrong_project = history_event_text(&root, "/work/other", first_id.as_str(), 1).unwrap();
        assert!(wrong_project.is_none());

        fs::remove_dir_all(&root).await.unwrap();
    }

    #[tokio::test]
    async fn project_history_scope_escapes_like_wildcards() {
        let root = temp_root("history-like");
        let config = config(&root);
        let literal = PathBuf::from("/work/a_b%c");
        let sibling = PathBuf::from("/work/axbZZc");

        let first = Session::open_or_create(&config, SessionId::new(), literal.clone())
            .await
            .unwrap();
        first.append(user("needle in literal path")).await.unwrap();
        let first_id = first.id().clone();
        first.flush().await.unwrap();
        drop(first);

        let second = Session::open_or_create(&config, SessionId::new(), sibling.clone())
            .await
            .unwrap();
        second.append(user("needle in sibling path")).await.unwrap();
        second.flush().await.unwrap();
        drop(second);

        let hits = search_project_history(&root, "/work/a_b%c", "needle", 10).unwrap();
        assert_eq!(hits.len(), 1, "got {hits:?}");
        assert_eq!(hits[0].session_id, first_id);

        fs::remove_dir_all(&root).await.unwrap();
    }

    fn assistant_with_call(call_id: &str) -> SessionEvent {
        SessionEvent::AssistantMessage {
            provider: "gemini".to_string(),
            model: "gemini-2.5-pro".to_string(),
            content: Vec::new(),
            tool_calls: vec![meerai_core::ToolCall {
                id: call_id.to_string(),
                name: "code-read_file".to_string(),
                args: "{}".to_string(),
            }],
            call_signatures: vec![Some(vec!["sig-1".to_string()])],
            usage: Usage::default(),
            stream_digest: StreamDigest::default(),
        }
    }

    const SHOT_BASE64: &str = "iVBORw0KGgo=";

    async fn append_image_turn(session: &Session, turn: &TurnId) {
        let blob_key = session
            .put_image(SHOT_BASE64.to_string(), crate::event::ImageMime::Png)
            .await
            .unwrap();
        session.append(started(turn)).await.unwrap();
        session
            .append(SessionEvent::UserMessage {
                source: InputSource::User,
                content: vec![
                    ContentBlock::Text("look".to_string()),
                    ContentBlock::Image(crate::event::ImageRef {
                        blob_key,
                        mime_type: crate::event::ImageMime::Png,
                        name: Some("shot.png".to_string()),
                    }),
                ],
            })
            .await
            .unwrap();
        session.append(ended(turn)).await.unwrap();
    }

    fn sent_image(session: &Session) -> Option<String> {
        session
            .derive_messages(&ProjectionPolicy::default())
            .iter()
            .flat_map(|message| message.content.binaries())
            .find_map(|binary| match &binary.source {
                genai::chat::BinarySource::Base64(data) => Some(data.to_string()),
                genai::chat::BinarySource::Url(_) => None,
            })
    }

    #[cfg(unix)]
    fn mode_of(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;

        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }
}
