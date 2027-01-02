use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use meerai_common::secrets::SecretStore;
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_session::SessionId;
use meerai_store::{
    NewStudioCrLogRecord, NewStudioProject, Store, StudioCrLogCursor, StudioCrLogLevel, StudioKind,
    StudioModule, StudioProject, StudioProjectPatch,
};
use meerai_studio_core::kernel::{
    RejectedStudioPack, STUDIO_MANIFEST_REL_PATH, STUDIO_PROMPTS_DIR, STUDIO_ROLES_DIR,
    StudioKindId, StudioManifest, StudioModuleId, StudioPackSpec, StudioTemplate,
    default_manifest_for_template, parse_manifest, render_manifest_jsonc, sha256_hex,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::error::StudioError;
use crate::scaffold::{
    StudioGitAuthor, ensure_scaffold_files, manifest_path, new_project_id, read_manifest_sha256,
    render_workers_guide, template_version_for, write_file_atomic,
};

const EVENT_CHANNEL_CAPACITY: usize = 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioEngineConfig {
    pub config_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum StudioEvent {
    ProjectUpdated {
        project_id: String,
    },
    ProjectRemoved {
        project_id: String,
    },
    WorkerConfigUpdated {
        project_id: String,
        role_id: String,
    },
    McpConfigUpdated {
        server: String,
    },
    JobUpdated {
        project_id: String,
        job_id: String,
        status: String,
    },
    JobActivityUpdated {
        project_id: String,
        job_id: String,
        status: String,
    },
    AssetIndexed {
        project_id: String,
        asset_id: String,
    },
    AssetRemoved {
        project_id: String,
        asset_id: String,
    },
    EvalRunUpdated {
        project_id: String,
        run_id: String,
        status: String,
    },
    ProjectLinkUpdated {
        project_id: String,
        alias: String,
    },
    ReviewCreated {
        project_id: String,
        review_id: String,
    },
    ReviewUpdated {
        project_id: String,
        review_id: String,
        status: String,
    },
    CheckpointCreated {
        project_id: String,
        checkpoint_id: String,
    },
    ThreadUpdated {
        project_id: String,
        thread_id: String,
        status: String,
        title: Option<String>,
    },
    ChatDelta {
        project_id: String,
        thread_id: String,
        session_id: String,
        kind: String,
        text: String,
    },
    ChatToolCall {
        project_id: String,
        thread_id: String,
        session_id: String,
        tool_name: String,
        status: String,
    },
    ChatSubagentUpdated {
        project_id: String,
        thread_id: String,
        session_id: String,
        item_id: String,
        agent: String,
        name: Option<String>,
        status: String,
        steps_used: usize,
        max_steps: usize,
        active_tool: Option<String>,
        est_cost_usd: Option<f64>,
    },
    ApprovalRequested {
        project_id: String,
        thread_id: Option<String>,
        job_id: Option<String>,
        session_id: String,
        request_id: String,
        tool_name: String,
        summary: String,
        effect: Option<String>,
    },
    QuestionRequested {
        project_id: String,
        thread_id: Option<String>,
        job_id: Option<String>,
        session_id: String,
        request_id: String,
    },
    ApprovalResolved {
        project_id: String,
        thread_id: Option<String>,
        session_id: String,
        request_id: String,
    },
    QuestionResolved {
        project_id: String,
        thread_id: Option<String>,
        session_id: String,
        request_id: String,
    },
    ConstitutionUpdated {
        project_id: String,
        version: i64,
    },
    ChangeRequestUpdated {
        project_id: String,
        change_request_id: String,
        status: String,
    },
    InitiativeUpdated {
        project_id: String,
        initiative_id: String,
        status: String,
    },
    EpicUpdated {
        project_id: String,
        epic_id: String,
        status: String,
    },
    WorkspaceChanged {
        project_id: String,
        paths: Vec<String>,
    },
    PermissionRequested {
        project_id: String,
        request_id: String,
        role_id: String,
        kind: String,
        target: String,
        reason: String,
    },
    PermissionUpdated {
        project_id: String,
        request_id: String,
        status: String,
    },
    ProvidersUpdated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioMediaModality {
    Image,
    Video,
    Audio,
    Tts,
    #[serde(rename = "3d")]
    Model3d,
    Stt,
}

impl StudioMediaModality {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Tts => "tts",
            Self::Model3d => "3d",
            Self::Stt => "stt",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, StudioError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "image" => Ok(Self::Image),
            "video" => Ok(Self::Video),
            "audio" => Ok(Self::Audio),
            "tts" => Ok(Self::Tts),
            "3d" => Ok(Self::Model3d),
            "stt" => Ok(Self::Stt),
            other => Err(StudioError::InvalidInput(format!(
                "unsupported media modality '{other}'"
            ))),
        }
    }
}

impl std::fmt::Display for StudioMediaModality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioMediaProvider {
    pub id: String,
    pub name: String,
    pub modality: StudioMediaModality,
    pub base_url: Option<String>,
    pub default_model: Option<String>,
    pub has_api_key: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveStudioMediaProviderInput {
    pub id: String,
    pub name: String,
    pub modality: String,
    pub base_url: Option<String>,
    pub default_model: Option<String>,
    pub api_key: Option<String>,
}

const MEDIA_PROVIDERS_CONFIG_KEY: &str = "studio_media_providers";
const MEDIA_PROVIDER_SECRET_PREFIX: &str = "studio:media:";

#[derive(Clone, Debug, PartialEq)]
pub enum OpenStudioProjectOutcome {
    AlreadyRegistered(StudioProject),
    Opened(StudioProject),
    NeedsSetup {
        root_path: String,
        suggested_name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateStudioProjectInput {
    pub name: String,
    pub root_path: PathBuf,
    pub template_id: String,
    pub studio_kind: Option<StudioKind>,
    pub modules: Option<Vec<StudioModule>>,
    pub target_runtime: Option<String>,
    pub scaffold: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioManifestDocument {
    pub project_id: String,
    pub rel_path: String,
    pub content: String,
    pub sha256: String,
    pub manifest: StudioManifest,
}

fn deserialize_log_level_lossy<'de, D>(deserializer: D) -> Result<StudioCrLogLevel, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    Ok(StudioCrLogLevel::parse_lossy(&raw))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCrLogEntry {
    #[serde(default)]
    pub id: i64,
    pub timestamp_ms: i64,
    #[serde(deserialize_with = "deserialize_log_level_lossy")]
    pub level: StudioCrLogLevel,
    pub source: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtask_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioCrLogPageView {
    pub entries: Vec<StudioCrLogEntry>,
    pub has_more: bool,
    pub total_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioJobActivity {
    pub phase: String,
    pub label: String,
    pub detail: Option<String>,
    pub step: usize,
    pub phase_started_at_ms: u64,
    pub last_provider_event_at_ms: Option<u64>,
    pub llm_retries: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioLivePreviewStatus {
    pub running: bool,
    pub url: Option<String>,
    pub dir: Option<String>,
    pub available_dirs: Vec<String>,
    pub build_command: Option<String>,
    pub started_at_ms: Option<i64>,
}

pub(crate) struct ActivePreviewServer {
    pub(crate) dir_rel: String,
    pub(crate) port: u16,
    pub(crate) started_at_ms: i64,
    pub(crate) _server: crate::browser::LoopbackStaticServer,
}

pub(crate) struct ActivePlaytestProcess {
    pub(crate) project_id: String,
    pub(crate) child: Arc<Mutex<Option<std::process::Child>>>,
    pub(crate) logs: Arc<Mutex<Vec<String>>>,
}

#[derive(Clone, Debug)]
pub(crate) struct TrackedServiceRun {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) run_id: String,
    pub(crate) command: String,
    pub(crate) cwd_rel: String,
    pub(crate) started_at_ms: i64,
}

struct StudioEngineInner {
    config: StudioEngineConfig,
    store: Store,
    opener: Arc<dyn SessionOpener>,
    registry: Arc<SessionRegistry>,
    secrets: Arc<dyn SecretStore>,
    events: broadcast::Sender<StudioEvent>,
    chat_sessions: Mutex<HashMap<String, (SessionId, String)>>,
    forwarded_sessions: Mutex<HashSet<String>>,
    notified_migration_sessions: Mutex<HashMap<String, (u32, u32)>>,
    watchers: Mutex<HashMap<String, tokio::task::AbortHandle>>,
    retention_task: Mutex<Option<tokio::task::AbortHandle>>,
    playtest_procs: Mutex<HashMap<String, ActivePlaytestProcess>>,
    service_runs: Mutex<HashMap<String, Vec<TrackedServiceRun>>>,
    preview_servers: Mutex<HashMap<String, ActivePreviewServer>>,
    active_jobs: Mutex<HashSet<String>>,
    job_activities: Mutex<HashMap<String, StudioJobActivity>>,
    orchestrating_projects: Mutex<HashSet<String>>,
    subtask_rate_limit_retries: Mutex<HashMap<String, u32>>,
    shutting_down: std::sync::atomic::AtomicBool,
    board_io_lock: Mutex<()>,
}

impl StudioEngineInner {
    fn stop_background_tasks(&self) {
        if let Ok(mut map) = self.watchers.lock() {
            for (_, handle) in map.drain() {
                handle.abort();
            }
        }
        if let Ok(mut task) = self.retention_task.lock()
            && let Some(handle) = task.take()
        {
            handle.abort();
        }
        if let Ok(mut procs) = self.playtest_procs.lock() {
            for (_, proc) in procs.drain() {
                if let Ok(mut guard) = proc.child.lock()
                    && let Some(mut child) = guard.take()
                {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
        if let Ok(mut servers) = self.preview_servers.lock() {
            servers.clear();
        }
        if let Ok(mut runs) = self.service_runs.lock() {
            runs.clear();
        }
    }
}

impl Drop for StudioEngineInner {
    fn drop(&mut self) {
        self.stop_background_tasks();
    }
}

#[derive(Clone)]
pub struct WeakStudioEngine(Weak<StudioEngineInner>);

impl WeakStudioEngine {
    pub fn upgrade(&self) -> Option<StudioEngine> {
        self.0.upgrade().map(|inner| StudioEngine { inner })
    }
}

#[derive(Clone)]
pub struct StudioEngine {
    inner: Arc<StudioEngineInner>,
}

impl StudioEngine {
    pub fn downgrade(&self) -> WeakStudioEngine {
        WeakStudioEngine(Arc::downgrade(&self.inner))
    }
    pub fn new(
        config: StudioEngineConfig,
        store: Store,
        opener: Arc<dyn SessionOpener>,
        registry: Arc<SessionRegistry>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, StudioError> {
        let _ = store.studio().recover_interrupted_jobs()?;
        let _ = store.studio().recover_interrupted_threads()?;
        let (events, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        Ok(Self {
            inner: Arc::new(StudioEngineInner {
                config,
                store,
                opener,
                registry,
                secrets,
                events,
                chat_sessions: Mutex::new(HashMap::new()),
                forwarded_sessions: Mutex::new(HashSet::new()),
                notified_migration_sessions: Mutex::new(HashMap::new()),
                watchers: Mutex::new(HashMap::new()),
                retention_task: Mutex::new(None),
                playtest_procs: Mutex::new(HashMap::new()),
                service_runs: Mutex::new(HashMap::new()),
                preview_servers: Mutex::new(HashMap::new()),
                active_jobs: Mutex::new(HashSet::new()),
                job_activities: Mutex::new(HashMap::new()),
                orchestrating_projects: Mutex::new(HashSet::new()),
                subtask_rate_limit_retries: Mutex::new(HashMap::new()),
                shutting_down: std::sync::atomic::AtomicBool::new(false),
                board_io_lock: Mutex::new(()),
            }),
        })
    }

    pub(crate) fn with_board_lock<T>(&self, f: impl FnOnce() -> T) -> T {
        let _guard = self
            .inner
            .board_io_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        f()
    }

    pub(crate) fn is_job_live(&self, job_id: &str) -> bool {
        self.inner
            .active_jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(job_id)
    }

    pub(crate) fn next_subtask_rate_limit_attempt(&self, subtask_id: &str) -> u32 {
        let mut map = self
            .inner
            .subtask_rate_limit_retries
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let entry = map.entry(subtask_id.to_string()).or_insert(0);
        *entry += 1;
        *entry
    }

    pub(crate) fn clear_subtask_rate_limit_attempts(&self, subtask_id: &str) {
        self.inner
            .subtask_rate_limit_retries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(subtask_id);
    }

    pub(crate) fn mark_job_live(&self, job_id: &str) {
        self.inner
            .active_jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(job_id.to_string());
    }

    pub(crate) fn unmark_job_live(&self, job_id: &str) {
        self.inner
            .active_jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(job_id);
        self.clear_job_activity(job_id);
    }

    pub fn job_activity(&self, job_id: &str) -> Option<StudioJobActivity> {
        self.inner
            .job_activities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(job_id)
            .cloned()
    }

    pub(crate) fn set_job_activity(&self, job_id: &str, activity: StudioJobActivity) {
        self.inner
            .job_activities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(job_id.to_string(), activity);
    }

    pub(crate) fn clear_job_activity(&self, job_id: &str) {
        self.inner
            .job_activities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(job_id);
    }

    fn preview_build_command(&self, root: &Path) -> Option<String> {
        crate::environment::detect_preview_build_command(root)
            .filter(|cmd| crate::environment::classify_service_command(cmd).is_none())
    }

    async fn run_preview_build(
        &self,
        project_id: &str,
        root: &Path,
        command: &str,
    ) -> Result<(), StudioError> {
        let cwd = std::fs::canonicalize(root)?;
        let cmd_str = command.to_string();
        let env_map = self.project_shell_env(project_id);
        let mut proc = if cfg!(windows) {
            let mut c = tokio::process::Command::new("cmd");
            c.args(["/C", &cmd_str]);
            c
        } else {
            let mut c = tokio::process::Command::new("sh");
            c.args(["-c", &cmd_str]);
            c
        };
        proc.current_dir(&cwd)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        for (k, v) in env_map {
            proc.env(k, v);
        }
        let child = proc.spawn().map_err(|e| {
            StudioError::Io(format!("failed to start preview build '{cmd_str}': {e}"))
        })?;
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(300),
            child.wait_with_output(),
        )
        .await
        .map_err(|_| StudioError::Io(format!("preview build '{cmd_str}' timed out after 300s")))?
        .map_err(|e| StudioError::Io(format!("failed to read preview build output: {e}")))?;
        if output.status.success() {
            return Ok(());
        }
        let mut combined = String::new();
        combined.push_str(&String::from_utf8_lossy(&output.stdout));
        if !output.stderr.is_empty() {
            if !combined.is_empty() && !combined.ends_with('\n') {
                combined.push('\n');
            }
            combined.push_str(&String::from_utf8_lossy(&output.stderr));
        }
        let tail = {
            let trimmed = combined.trim();
            let count = trimmed.chars().count();
            if count > 2000 {
                let start = trimmed
                    .char_indices()
                    .nth(count - 2000)
                    .map_or(0, |(i, _)| i);
                format!("…{}", &trimmed[start..])
            } else {
                trimmed.to_string()
            }
        };
        let code = output
            .status
            .code()
            .map_or_else(|| "signal".to_string(), |c| c.to_string());
        Err(StudioError::Io(if tail.is_empty() {
            format!("preview build '{command}' failed (exit {code})")
        } else {
            format!("preview build '{command}' failed (exit {code}): {tail}")
        }))
    }

    pub fn get_live_preview_status(
        &self,
        project_id: &str,
    ) -> Result<StudioLivePreviewStatus, StudioError> {
        let project = self.get_project(project_id)?;
        let root = Path::new(&project.root_path);
        let available_dirs = crate::browser::available_preview_dirs(root);
        let build_command = self.preview_build_command(root);
        let servers = self
            .inner
            .preview_servers
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = servers.get(project_id) {
            return Ok(StudioLivePreviewStatus {
                running: true,
                url: Some(format!("http://127.0.0.1:{}/", entry.port)),
                dir: Some(entry.dir_rel.clone()),
                available_dirs,
                build_command,
                started_at_ms: Some(entry.started_at_ms),
            });
        }
        Ok(StudioLivePreviewStatus {
            running: false,
            url: None,
            dir: None,
            available_dirs,
            build_command,
            started_at_ms: None,
        })
    }

    pub async fn start_live_preview(
        &self,
        project_id: &str,
        requested_dir: Option<&str>,
        build: bool,
        operator_confirmed: bool,
    ) -> Result<StudioLivePreviewStatus, StudioError> {
        let project = self.get_project(project_id)?;
        let root = Path::new(&project.root_path);
        let build_command = self.preview_build_command(root);
        if build {
            if !operator_confirmed {
                return Err(StudioError::ApprovalRequired(
                    crate::game::PLAYTEST_NON_SANDBOXED_DISCLOSURE.to_string(),
                ));
            }
            let Some(cmd) = build_command.as_deref() else {
                return Err(StudioError::InvalidInput(
                    "No preview build command detected (expected just web/build, make web/build, or package.json build script).".to_string(),
                ));
            };
            self.run_preview_build(project_id, root, cmd).await?;
        }
        let (serve_root, dir_rel) = crate::browser::resolve_preview_dir(root, requested_dir)?;
        let available_dirs = crate::browser::available_preview_dirs(root);
        {
            let servers = self
                .inner
                .preview_servers
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = servers.get(project_id)
                && existing.dir_rel == dir_rel
            {
                return Ok(StudioLivePreviewStatus {
                    running: true,
                    url: Some(format!("http://127.0.0.1:{}/", existing.port)),
                    dir: Some(existing.dir_rel.clone()),
                    available_dirs,
                    build_command,
                    started_at_ms: Some(existing.started_at_ms),
                });
            }
        }
        let server = crate::browser::LoopbackStaticServer::start(serve_root).await?;
        let port = server.port;
        let started_at_ms = meerai_core::env::now_millis() as i64;
        let mut servers = self
            .inner
            .preview_servers
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = servers.get(project_id)
            && existing.dir_rel == dir_rel
        {
            return Ok(StudioLivePreviewStatus {
                running: true,
                url: Some(format!("http://127.0.0.1:{}/", existing.port)),
                dir: Some(existing.dir_rel.clone()),
                available_dirs,
                build_command,
                started_at_ms: Some(existing.started_at_ms),
            });
        }
        servers.insert(
            project_id.to_string(),
            ActivePreviewServer {
                dir_rel: dir_rel.clone(),
                port,
                started_at_ms,
                _server: server,
            },
        );
        drop(servers);
        Ok(StudioLivePreviewStatus {
            running: true,
            url: Some(format!("http://127.0.0.1:{port}/")),
            dir: Some(dir_rel),
            available_dirs,
            build_command,
            started_at_ms: Some(started_at_ms),
        })
    }

    pub fn stop_live_preview(
        &self,
        project_id: &str,
    ) -> Result<StudioLivePreviewStatus, StudioError> {
        let project = self.get_project(project_id)?;
        let root = Path::new(&project.root_path);
        self.inner
            .preview_servers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(project_id);
        let available_dirs = crate::browser::available_preview_dirs(root);
        let build_command = self.preview_build_command(root);
        Ok(StudioLivePreviewStatus {
            running: false,
            url: None,
            dir: None,
            available_dirs,
            build_command,
            started_at_ms: None,
        })
    }

    pub(crate) fn try_mark_project_orchestrating(&self, project_id: &str) -> bool {
        self.inner
            .orchestrating_projects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(project_id.to_string())
    }

    pub(crate) fn unmark_project_orchestrating(&self, project_id: &str) {
        self.inner
            .orchestrating_projects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(project_id);
    }

    pub(crate) fn playtest_procs(&self) -> &Mutex<HashMap<String, ActivePlaytestProcess>> {
        &self.inner.playtest_procs
    }

    pub(crate) fn service_runs(&self) -> &Mutex<HashMap<String, Vec<TrackedServiceRun>>> {
        &self.inner.service_runs
    }

    pub(crate) fn append_cr_log(
        &self,
        project_id: &str,
        cr_id: &str,
        level: &str,
        source: &str,
        message: impl Into<String>,
    ) {
        self.append_cr_log_for_task(project_id, cr_id, level, source, message, None, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn append_cr_log_for_task(
        &self,
        project_id: &str,
        cr_id: &str,
        level: &str,
        source: &str,
        message: impl Into<String>,
        job_id: Option<String>,
        subtask_id: Option<String>,
    ) {
        let _ = self.store().studio().insert_cr_log(&NewStudioCrLogRecord {
            project_id: project_id.to_string(),
            cr_id: cr_id.to_string(),
            job_id,
            subtask_id,
            level: StudioCrLogLevel::parse_lossy(level),
            source: source.to_string(),
            message: message.into(),
            timestamp_ms: meerai_core::env::now_millis() as i64,
        });
    }

    pub fn list_cr_logs(
        &self,
        project_id: &str,
        cr_id: &str,
        limit: Option<usize>,
        before: Option<StudioCrLogCursor>,
    ) -> Result<StudioCrLogPageView, StudioError> {
        let (_, _) = self.get_change_request_detail(project_id, cr_id)?;
        let page =
            self.store()
                .studio()
                .list_cr_logs(project_id, cr_id, limit.unwrap_or(400), before)?;
        Ok(StudioCrLogPageView {
            entries: page
                .entries
                .into_iter()
                .map(|r| StudioCrLogEntry {
                    id: r.id,
                    timestamp_ms: r.timestamp_ms,
                    level: r.level,
                    source: r.source,
                    message: r.message,
                    job_id: r.job_id,
                    subtask_id: r.subtask_id,
                })
                .collect(),
            has_more: page.has_more,
            total_count: page.total_count,
        })
    }

    pub fn get_project_log_retention(&self, project_id: &str) -> Result<Option<u32>, StudioError> {
        Ok(self.get_project(project_id)?.log_retention_days_info)
    }

    pub fn update_project_log_retention(
        &self,
        project_id: &str,
        days: Option<u32>,
    ) -> Result<Option<u32>, StudioError> {
        let project = self
            .store()
            .studio()
            .set_project_log_retention(project_id, days)?
            .ok_or_else(|| StudioError::NotFound(format!("project '{project_id}'")))?;
        self.emit(StudioEvent::ProjectUpdated {
            project_id: project.id.clone(),
        });
        Ok(project.log_retention_days_info)
    }

    pub(crate) fn register_retention_task(&self, handle: tokio::task::AbortHandle) {
        if let Ok(mut task) = self.inner.retention_task.lock()
            && let Some(prev) = task.replace(handle)
        {
            prev.abort();
        }
    }

    pub(crate) fn register_watcher(&self, project_id: &str, handle: tokio::task::AbortHandle) {
        if let Ok(mut map) = self.inner.watchers.lock()
            && let Some(prev) = map.insert(project_id.to_string(), handle)
        {
            prev.abort();
        }
    }

    pub fn stop_project_watcher(&self, project_id: &str) {
        if let Ok(mut map) = self.inner.watchers.lock()
            && let Some(handle) = map.remove(project_id)
        {
            handle.abort();
        }
    }

    pub(crate) fn mark_session_forwarded(&self, session_id: &str) -> bool {
        self.inner
            .forwarded_sessions
            .lock()
            .ok()
            .is_some_and(|mut set| set.insert(session_id.to_string()))
    }

    pub(crate) fn unmark_session_forwarded(&self, session_id: &str) {
        if let Ok(mut set) = self.inner.forwarded_sessions.lock() {
            set.remove(session_id);
        }
    }

    pub(crate) fn has_notified_migration_version(
        &self,
        session_id: &str,
        to_schema_version: u32,
        to_template_version: u32,
    ) -> bool {
        self.inner
            .notified_migration_sessions
            .lock()
            .ok()
            .and_then(|map| map.get(session_id).copied())
            .is_some_and(|version| version >= (to_schema_version, to_template_version))
    }

    pub(crate) fn mark_migration_notified(
        &self,
        session_id: &str,
        to_schema_version: u32,
        to_template_version: u32,
    ) {
        if let Ok(mut map) = self.inner.notified_migration_sessions.lock() {
            map.insert(
                session_id.to_string(),
                (to_schema_version, to_template_version),
            );
        }
    }

    pub(crate) fn clear_migration_notice_session(&self, session_id: &str) {
        if let Ok(mut map) = self.inner.notified_migration_sessions.lock() {
            map.remove(session_id);
        }
    }

    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    pub fn config_dir(&self) -> Option<&Path> {
        self.inner.config.config_dir.as_deref()
    }

    pub fn data_dir(&self) -> Option<&Path> {
        self.inner.config.data_dir.as_deref()
    }

    pub fn secrets(&self) -> &Arc<dyn SecretStore> {
        &self.inner.secrets
    }

    pub fn list_media_providers(&self) -> Result<Vec<StudioMediaProvider>, StudioError> {
        let mut items: Vec<StudioMediaProvider> = self
            .store()
            .config()
            .get(MEDIA_PROVIDERS_CONFIG_KEY)?
            .unwrap_or_default();
        for item in &mut items {
            let secret_key = format!("{MEDIA_PROVIDER_SECRET_PREFIX}{}", item.id);
            item.has_api_key = self
                .secrets()
                .get_key(&secret_key)
                .ok()
                .flatten()
                .is_some_and(|k| !k.trim().is_empty());
        }
        Ok(items)
    }

    pub fn save_media_provider(
        &self,
        input: SaveStudioMediaProviderInput,
    ) -> Result<StudioMediaProvider, StudioError> {
        let id = input.id.trim().to_ascii_lowercase();
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(StudioError::InvalidInput(
                "media provider id must use alphanumeric, '-', or '_'".to_string(),
            ));
        }
        let modality = StudioMediaModality::parse(&input.modality)?;
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(StudioError::InvalidInput(
                "media provider name must not be empty".to_string(),
            ));
        }
        let secret_key = format!("{MEDIA_PROVIDER_SECRET_PREFIX}{id}");
        if let Some(key) = input.api_key.as_deref() {
            let trimmed = key.trim();
            if trimmed.is_empty() {
                let _ = self.secrets().delete_key(&secret_key);
            } else {
                self.secrets()
                    .set_key(&secret_key, trimmed)
                    .map_err(|err| StudioError::Internal(err.to_string()))?;
            }
        }
        let has_api_key = self
            .secrets()
            .get_key(&secret_key)
            .ok()
            .flatten()
            .is_some_and(|k| !k.trim().is_empty());
        let record = StudioMediaProvider {
            id: id.clone(),
            name,
            modality,
            base_url: input
                .base_url
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            default_model: input
                .default_model
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            has_api_key,
        };
        let mut items: Vec<StudioMediaProvider> = self
            .store()
            .config()
            .get(MEDIA_PROVIDERS_CONFIG_KEY)?
            .unwrap_or_default();
        if let Some(existing) = items.iter_mut().find(|item| item.id == id) {
            *existing = record.clone();
        } else {
            items.push(record.clone());
        }
        self.store()
            .config()
            .set(MEDIA_PROVIDERS_CONFIG_KEY, &items)?;
        self.emit(StudioEvent::ProvidersUpdated);
        Ok(record)
    }

    pub fn delete_media_provider(&self, id: &str) -> Result<bool, StudioError> {
        let trimmed = id.trim().to_ascii_lowercase();
        let mut items: Vec<StudioMediaProvider> = self
            .store()
            .config()
            .get(MEDIA_PROVIDERS_CONFIG_KEY)?
            .unwrap_or_default();
        let before = items.len();
        items.retain(|item| item.id != trimmed);
        let removed = items.len() != before;
        if removed {
            self.store()
                .config()
                .set(MEDIA_PROVIDERS_CONFIG_KEY, &items)?;
        }
        let secret_key = format!("{MEDIA_PROVIDER_SECRET_PREFIX}{trimmed}");
        let _ = self.secrets().delete_key(&secret_key);
        if removed {
            self.emit(StudioEvent::ProvidersUpdated);
        }
        Ok(removed)
    }

    pub(crate) fn opener(&self) -> &Arc<dyn SessionOpener> {
        &self.inner.opener
    }

    pub fn registry(&self) -> &Arc<SessionRegistry> {
        &self.inner.registry
    }

    pub(crate) fn get_chat_session(&self, project_id: &str) -> Option<(SessionId, String)> {
        self.inner
            .chat_sessions
            .lock()
            .ok()
            .and_then(|map| map.get(project_id).cloned())
    }

    pub(crate) fn set_chat_session(
        &self,
        project_id: &str,
        session_id: SessionId,
        role_id: String,
    ) {
        if let Ok(mut map) = self.inner.chat_sessions.lock() {
            map.insert(project_id.to_string(), (session_id, role_id));
        }
    }

    pub(crate) fn clear_chat_session(&self, project_id: &str) -> Option<(SessionId, String)> {
        self.inner
            .chat_sessions
            .lock()
            .ok()
            .and_then(|mut map| map.remove(project_id))
    }

    pub(crate) fn emit(&self, event: StudioEvent) {
        let _ = self.inner.events.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<StudioEvent> {
        self.inner.events.subscribe()
    }

    pub fn list_packs(&self) -> (Vec<StudioPackSpec>, Vec<RejectedStudioPack>) {
        crate::packs::list_all_packs(self.inner.config.config_dir.as_deref())
    }

    pub fn list_templates(&self) -> Vec<StudioTemplate> {
        let (packs, _) = self.list_packs();
        packs.into_iter().map(|p| p.to_template()).collect()
    }

    pub fn list_projects(&self) -> Result<Vec<StudioProject>, StudioError> {
        Ok(self.inner.store.studio().list_projects()?)
    }

    pub fn get_project(&self, id: &str) -> Result<StudioProject, StudioError> {
        self.inner
            .store
            .studio()
            .get_project(id)?
            .ok_or_else(|| StudioError::NotFound(format!("studio project '{id}'")))
    }

    pub fn create_project(
        &self,
        input: CreateStudioProjectInput,
    ) -> Result<StudioProject, StudioError> {
        self.create_project_with_git_author(input, None)
    }

    pub fn create_project_with_git_author(
        &self,
        input: CreateStudioProjectInput,
        git_author: Option<&StudioGitAuthor>,
    ) -> Result<StudioProject, StudioError> {
        let name = meerai_studio_core::kernel::validate_project_name(&input.name)
            .map_err(|err| StudioError::InvalidInput(err.to_string()))?;
        if input.root_path.as_os_str().is_empty() {
            return Err(StudioError::InvalidInput(
                "root_path must not be empty".to_string(),
            ));
        }
        let pack =
            crate::packs::find_pack(self.inner.config.config_dir.as_deref(), &input.template_id)
                .ok_or_else(|| {
                    StudioError::InvalidInput(format!(
                        "unknown studio template '{}'",
                        input.template_id
                    ))
                })?;
        let template = pack.to_template();

        if input.scaffold {
            fs::create_dir_all(&input.root_path)?;
        }
        let canonical_root = fs::canonicalize(&input.root_path).map_err(|err| {
            StudioError::InvalidInput(format!(
                "invalid root_path '{}': {err}",
                input.root_path.display()
            ))
        })?;
        if !canonical_root.is_dir() {
            return Err(StudioError::InvalidInput(format!(
                "root_path '{}' is not a directory",
                canonical_root.display()
            )));
        }
        let root_str = canonical_root.to_string_lossy().to_string();
        if self
            .inner
            .store
            .studio()
            .get_project_by_root(&root_str)?
            .is_some()
        {
            return Err(StudioError::AlreadyExists(format!(
                "studio project already registered at '{root_str}'"
            )));
        }

        let modules_override = input
            .modules
            .map(|items| items.into_iter().map(module_to_id).collect::<Vec<_>>());
        let mut manifest = default_manifest_for_template(&template, &name, modules_override);
        manifest.pack_id = Some(pack.id.clone());
        if let Some(kind) = input.studio_kind {
            manifest.studio_kind = kind_to_id(kind);
        }
        if let Some(target_runtime) = input.target_runtime {
            let trimmed = target_runtime.trim().to_string();
            manifest.target_runtime =
                (!trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("none")).then_some(trimmed);
        }
        manifest.template_version = manifest
            .target_runtime
            .as_deref()
            .and_then(template_version_for);

        let manifest_sha256 = if input.scaffold {
            let sha = ensure_scaffold_files(&canonical_root, &template, &manifest, git_author)?;
            for role in &pack.roles {
                let role_yml = canonical_root
                    .join(STUDIO_ROLES_DIR)
                    .join(format!("{}.yml", role.role_id));
                if !role_yml.exists() {
                    let yml = format!(
                        "id: {}\nlabel: \"{}\"\nsummary: \"{}\"\ntool_profile: {}\nmax_cost_usd: {}\n",
                        role.role_id,
                        role.label.replace('"', "\\\""),
                        role.summary.replace('"', "\\\""),
                        role.default_tool_profile,
                        role.default_max_cost_usd
                    );
                    let _ = write_file_atomic(&role_yml, yml.as_bytes());
                }
                let prompt_md = canonical_root
                    .join(STUDIO_PROMPTS_DIR)
                    .join(format!("{}.md", role.role_id));
                if !prompt_md.exists() && !role.instructions.trim().is_empty() {
                    let _ = write_file_atomic(&prompt_md, role.instructions.as_bytes());
                }
            }
            sha
        } else {
            read_manifest_sha256(&canonical_root)?
        };

        let effective_modules = manifest
            .modules
            .iter()
            .copied()
            .map(id_to_module)
            .collect::<Vec<_>>();
        let project = self.inner.store.studio().create_project(NewStudioProject {
            id: new_project_id()?,
            root_path: root_str,
            name: manifest.project_name,
            studio_kind: id_to_kind(manifest.studio_kind),
            modules: effective_modules,
            target_runtime: manifest.target_runtime,
            manifest_sha256,
        })?;
        let _ = meerai_host::ensure_git_local_excludes(
            Path::new(&project.root_path),
            crate::scaffold::STUDIO_LOCAL_RUNTIME_IGNORES,
        );
        let _ = self.reindex_project(&project.id);
        let _ = self.inner.events.send(StudioEvent::ProjectUpdated {
            project_id: project.id.clone(),
        });
        Ok(project)
    }

    pub fn open_project(&self, root_path: &Path) -> Result<OpenStudioProjectOutcome, StudioError> {
        if root_path.as_os_str().is_empty() {
            return Err(StudioError::InvalidInput(
                "root_path must not be empty".to_string(),
            ));
        }
        let canonical_root = fs::canonicalize(root_path).map_err(|err| {
            StudioError::InvalidInput(format!(
                "invalid root_path '{}': {err}",
                root_path.display()
            ))
        })?;
        if !canonical_root.is_dir() {
            return Err(StudioError::InvalidInput(format!(
                "root_path '{}' is not a directory",
                canonical_root.display()
            )));
        }
        let root_str = canonical_root.to_string_lossy().to_string();
        if let Some(existing) = self.inner.store.studio().get_project_by_root(&root_str)? {
            let _ = meerai_host::ensure_git_local_excludes(
                &canonical_root,
                crate::scaffold::STUDIO_LOCAL_RUNTIME_IGNORES,
            );
            return Ok(OpenStudioProjectOutcome::AlreadyRegistered(existing));
        }
        let suggested_name = canonical_root
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or("Studio Project")
            .to_string();
        let mf_path = manifest_path(&canonical_root);
        if !mf_path.is_file() {
            return Ok(OpenStudioProjectOutcome::NeedsSetup {
                root_path: root_str,
                suggested_name,
            });
        }
        let bytes = fs::read(&mf_path)?;
        let content = String::from_utf8(bytes.clone())
            .map_err(|err| StudioError::InvalidInput(format!("invalid UTF-8 manifest: {err}")))?;
        let manifest = parse_manifest(&content)?;
        let manifest_sha256 = Some(sha256_hex(&bytes));
        let effective_modules = manifest
            .modules
            .iter()
            .copied()
            .map(id_to_module)
            .collect::<Vec<_>>();
        let project = self.inner.store.studio().create_project(NewStudioProject {
            id: new_project_id()?,
            root_path: root_str,
            name: manifest.project_name,
            studio_kind: id_to_kind(manifest.studio_kind),
            modules: effective_modules,
            target_runtime: manifest.target_runtime,
            manifest_sha256,
        })?;
        let _ = meerai_host::ensure_git_local_excludes(
            Path::new(&project.root_path),
            crate::scaffold::STUDIO_LOCAL_RUNTIME_IGNORES,
        );
        let _ = self.reindex_project(&project.id);
        let _ = self.inner.events.send(StudioEvent::ProjectUpdated {
            project_id: project.id.clone(),
        });
        Ok(OpenStudioProjectOutcome::Opened(project))
    }

    pub fn delete_project(&self, id: &str) -> Result<(), StudioError> {
        self.stop_project_watcher(id);
        if let Ok(mut procs) = self.inner.playtest_procs.lock() {
            let ids: Vec<String> = procs
                .iter()
                .filter(|(_, p)| p.project_id == id)
                .map(|(k, _)| k.clone())
                .collect();
            for run_id in ids {
                if let Some(proc) = procs.remove(&run_id)
                    && let Ok(mut guard) = proc.child.lock()
                    && let Some(mut child) = guard.take()
                {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
        let deleted = self.inner.store.studio().delete_project(id)?;
        if !deleted {
            return Err(StudioError::NotFound(format!("studio project '{id}'")));
        }
        let _ = self.inner.events.send(StudioEvent::ProjectRemoved {
            project_id: id.to_string(),
        });
        Ok(())
    }

    pub fn read_manifest(&self, id: &str) -> Result<StudioManifestDocument, StudioError> {
        let project = self.get_project(id)?;
        let root = PathBuf::from(&project.root_path);
        let rel_path = STUDIO_MANIFEST_REL_PATH;
        let path = root.join(rel_path);
        if !path.is_file() {
            return Err(StudioError::NotFound(format!(
                "manifest '{rel_path}' for project '{id}'"
            )));
        }
        let content = fs::read_to_string(&path)?;
        let sha256 = sha256_hex(content.as_bytes());
        let manifest = parse_manifest(&content)?;
        Ok(StudioManifestDocument {
            project_id: project.id,
            rel_path: rel_path.to_string(),
            content,
            sha256,
            manifest,
        })
    }

    pub fn update_manifest(
        &self,
        id: &str,
        raw_jsonc: &str,
        base_sha256: Option<&str>,
    ) -> Result<StudioManifestDocument, StudioError> {
        let project = self.get_project(id)?;
        let root = PathBuf::from(&project.root_path);
        let rel_path = STUDIO_MANIFEST_REL_PATH;
        let path = root.join(rel_path);
        let current_sha = read_manifest_sha256(&root)?;
        if let Some(expected) = base_sha256
            && current_sha.as_deref() != Some(expected)
        {
            return Err(StudioError::Conflict(
                "manifest changed on disk (base_sha256 mismatch)".to_string(),
            ));
        }
        let manifest = parse_manifest(raw_jsonc)?;
        write_file_atomic(&path, raw_jsonc.as_bytes())?;
        sync_workers_guide_if_present(&root, &manifest.modules);
        let sha256 = sha256_hex(raw_jsonc.as_bytes());
        let modules = manifest
            .modules
            .iter()
            .copied()
            .map(id_to_module)
            .collect::<Vec<_>>();
        self.inner.store.studio().update_project(
            id,
            StudioProjectPatch {
                name: Some(manifest.project_name.clone()),
                studio_kind: Some(id_to_kind(manifest.studio_kind)),
                modules: Some(modules),
                target_runtime: Some(manifest.target_runtime.clone()),
                manifest_sha256: Some(Some(sha256.clone())),
                network_policy: None,
                automation_policy: None,
                log_retention_days_info: None,
                last_indexed_at_ms: None,
            },
        )?;
        let _ = self.inner.events.send(StudioEvent::ProjectUpdated {
            project_id: id.to_string(),
        });
        Ok(StudioManifestDocument {
            project_id: project.id,
            rel_path: rel_path.to_string(),
            content: raw_jsonc.to_string(),
            sha256,
            manifest,
        })
    }

    pub fn rename_project(&self, id: &str, name: &str) -> Result<StudioProject, StudioError> {
        let trimmed = meerai_studio_core::kernel::validate_project_name(name)
            .map_err(|err| StudioError::InvalidInput(err.to_string()))?;
        let trimmed = trimmed.as_str();
        let _ = self.get_project(id)?;
        let mut new_sha: Option<String> = None;
        if let Ok(doc) = self.read_manifest(id) {
            let mut manifest = doc.manifest;
            manifest.project_name = trimmed.to_string();
            let rendered = render_manifest_jsonc(&manifest)?;
            let root = PathBuf::from(&self.get_project(id)?.root_path);
            let path = root.join(STUDIO_MANIFEST_REL_PATH);
            write_file_atomic(&path, rendered.as_bytes())?;
            new_sha = Some(sha256_hex(rendered.as_bytes()));
        }
        let updated = self
            .inner
            .store
            .studio()
            .update_project(
                id,
                StudioProjectPatch {
                    name: Some(trimmed.to_string()),
                    studio_kind: None,
                    modules: None,
                    target_runtime: None,
                    manifest_sha256: new_sha.map(Some),
                    network_policy: None,
                    automation_policy: None,
                    log_retention_days_info: None,
                    last_indexed_at_ms: None,
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("studio project '{id}'")))?;
        let _ = self.inner.events.send(StudioEvent::ProjectUpdated {
            project_id: id.to_string(),
        });
        Ok(updated)
    }

    pub fn update_project_defaults(
        &self,
        project_id: &str,
        default_provider: Option<String>,
        default_model: Option<String>,
        default_effort: Option<String>,
    ) -> Result<StudioManifestDocument, StudioError> {
        let doc = self.read_manifest(project_id)?;
        let mut manifest = doc.manifest;
        manifest.default_provider = default_provider
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        manifest.default_model = default_model
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        manifest.default_effort = default_effort
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let rendered = render_manifest_jsonc(&manifest)
            .map_err(|err| StudioError::InvalidInput(err.to_string()))?;
        self.update_manifest(project_id, &rendered, Some(&doc.sha256))
    }

    pub fn update_modules(
        &self,
        id: &str,
        modules: Vec<StudioModule>,
        base_sha256: Option<&str>,
    ) -> Result<StudioProject, StudioError> {
        let project = self.get_project(id)?;
        let mut deduped = Vec::with_capacity(modules.len());
        for module in modules {
            if !deduped.contains(&module) {
                deduped.push(module);
            }
        }
        let root = PathBuf::from(&project.root_path);
        let path = manifest_path(&root);
        let mut next_sha = project.manifest_sha256.clone();
        if path.is_file() {
            let current = fs::read_to_string(&path)?;
            let current_sha = sha256_hex(current.as_bytes());
            if let Some(expected) = base_sha256
                && current_sha != expected
            {
                return Err(StudioError::Conflict(
                    "manifest changed on disk (base_sha256 mismatch)".to_string(),
                ));
            }
            let mut manifest = parse_manifest(&current)?;
            manifest.modules = deduped.iter().copied().map(module_to_id).collect();
            let rendered = render_manifest_jsonc(&manifest)?;
            write_file_atomic(&path, rendered.as_bytes())?;
            sync_workers_guide_if_present(&root, &manifest.modules);
            next_sha = Some(sha256_hex(rendered.as_bytes()));
        } else if base_sha256.is_some() {
            return Err(StudioError::Conflict(
                "manifest does not exist on disk (base_sha256 mismatch)".to_string(),
            ));
        }
        let updated = self
            .inner
            .store
            .studio()
            .update_project(
                id,
                StudioProjectPatch {
                    modules: Some(deduped),
                    manifest_sha256: Some(next_sha),
                    ..Default::default()
                },
            )?
            .ok_or_else(|| StudioError::NotFound(format!("studio project '{id}'")))?;
        let _ = self.inner.events.send(StudioEvent::ProjectUpdated {
            project_id: updated.id.clone(),
        });
        Ok(updated)
    }

    pub fn begin_shutdown(&self) {
        self.inner
            .shutting_down
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_shutting_down(&self) -> bool {
        self.inner
            .shutting_down
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    pub async fn shutdown_wait(&self) {
        self.begin_shutdown();
        self.inner.stop_background_tasks();
    }
}

fn sync_workers_guide_if_present(root: &Path, modules: &[StudioModuleId]) {
    let guide_path = root.join("docs/WORKERS_GUIDE.md");
    if !guide_path.is_file() && !root.join("docs").is_dir() {
        return;
    }
    let expected = render_workers_guide(modules);
    if fs::read_to_string(&guide_path).ok().as_deref() == Some(expected.as_str()) {
        return;
    }
    let _ = write_file_atomic(&guide_path, expected.as_bytes());
}

fn kind_to_id(kind: StudioKind) -> StudioKindId {
    match kind {
        StudioKind::Game => StudioKindId::Game,
        StudioKind::Video => StudioKindId::Video,
        StudioKind::Audio => StudioKindId::Audio,
        StudioKind::Design => StudioKindId::Design,
        StudioKind::Dev => StudioKindId::Dev,
        StudioKind::Motion => StudioKindId::Motion,
        StudioKind::Spatial3d => StudioKindId::Spatial3d,
        StudioKind::ComicStory => StudioKindId::ComicStory,
        StudioKind::CourseDocs => StudioKindId::CourseDocs,
        StudioKind::Architecture => StudioKindId::Architecture,
        StudioKind::Civil => StudioKindId::Civil,
        StudioKind::Eda => StudioKindId::Eda,
        StudioKind::Hdl => StudioKindId::Hdl,
        StudioKind::Custom => StudioKindId::Custom,
    }
}

fn id_to_kind(id: StudioKindId) -> StudioKind {
    match id {
        StudioKindId::Game => StudioKind::Game,
        StudioKindId::Video => StudioKind::Video,
        StudioKindId::Audio => StudioKind::Audio,
        StudioKindId::Design => StudioKind::Design,
        StudioKindId::Dev => StudioKind::Dev,
        StudioKindId::Motion => StudioKind::Motion,
        StudioKindId::Spatial3d => StudioKind::Spatial3d,
        StudioKindId::ComicStory => StudioKind::ComicStory,
        StudioKindId::CourseDocs => StudioKind::CourseDocs,
        StudioKindId::Architecture => StudioKind::Architecture,
        StudioKindId::Civil => StudioKind::Civil,
        StudioKindId::Eda => StudioKind::Eda,
        StudioKindId::Hdl => StudioKind::Hdl,
        StudioKindId::Custom => StudioKind::Custom,
    }
}

pub(crate) fn module_to_id(module: StudioModule) -> StudioModuleId {
    match module {
        StudioModule::Game => StudioModuleId::Game,
        StudioModule::Video => StudioModuleId::Video,
        StudioModule::Audio => StudioModuleId::Audio,
        StudioModule::Design => StudioModuleId::Design,
        StudioModule::Dev => StudioModuleId::Dev,
        StudioModule::Motion => StudioModuleId::Motion,
        StudioModule::Spatial3d => StudioModuleId::Spatial3d,
        StudioModule::ComicStory => StudioModuleId::ComicStory,
        StudioModule::CourseDocs => StudioModuleId::CourseDocs,
        StudioModule::Architecture => StudioModuleId::Architecture,
        StudioModule::Civil => StudioModuleId::Civil,
        StudioModule::Eda => StudioModuleId::Eda,
        StudioModule::Hdl => StudioModuleId::Hdl,
    }
}

fn id_to_module(id: StudioModuleId) -> StudioModule {
    match id {
        StudioModuleId::Game => StudioModule::Game,
        StudioModuleId::Video => StudioModule::Video,
        StudioModuleId::Audio => StudioModule::Audio,
        StudioModuleId::Design => StudioModule::Design,
        StudioModuleId::Dev => StudioModule::Dev,
        StudioModuleId::Motion => StudioModule::Motion,
        StudioModuleId::Spatial3d => StudioModule::Spatial3d,
        StudioModuleId::ComicStory => StudioModule::ComicStory,
        StudioModuleId::CourseDocs => StudioModule::CourseDocs,
        StudioModuleId::Architecture => StudioModule::Architecture,
        StudioModuleId::Civil => StudioModule::Civil,
        StudioModuleId::Eda => StudioModule::Eda,
        StudioModuleId::Hdl => StudioModule::Hdl,
    }
}
