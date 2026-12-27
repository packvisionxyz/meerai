use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use meerai_common::secrets::SecretStore;
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_session::SessionId;
use meerai_store::{
    NewStudioProject, Store, StudioKind, StudioModule, StudioProject, StudioProjectPatch,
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
    write_file_atomic,
};

const EVENT_CHANNEL_CAPACITY: usize = 128;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioEngineConfig {
    pub config_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    ConstitutionUpdated {
        project_id: String,
        version: i64,
    },
    ChangeRequestUpdated {
        project_id: String,
        change_request_id: String,
        status: String,
    },
    MilestoneUpdated {
        project_id: String,
        milestone_id: String,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioMediaProvider {
    pub id: String,
    pub name: String,
    pub modality: String,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioCrLogEntry {
    pub timestamp_ms: i64,
    pub level: String,
    pub source: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtask_id: Option<String>,
}

pub(crate) struct ActivePlaytestProcess {
    pub(crate) project_id: String,
    pub(crate) child: Arc<Mutex<Option<std::process::Child>>>,
    pub(crate) logs: Arc<Mutex<Vec<String>>>,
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
    notified_migration_sessions: Mutex<HashMap<String, u32>>,
    watchers: Mutex<HashMap<String, tokio::task::AbortHandle>>,
    playtest_procs: Mutex<HashMap<String, ActivePlaytestProcess>>,
    cr_logs: Mutex<HashMap<String, Vec<StudioCrLogEntry>>>,
    active_jobs: Mutex<HashSet<String>>,
    orchestrating_projects: Mutex<HashSet<String>>,
    subtask_rate_limit_retries: Mutex<HashMap<String, u32>>,
    board_io_lock: Mutex<()>,
}

impl Drop for StudioEngineInner {
    fn drop(&mut self) {
        if let Ok(mut map) = self.watchers.lock() {
            for (_, handle) in map.drain() {
                handle.abort();
            }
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
    }
}

#[derive(Clone)]
pub struct StudioEngine {
    inner: Arc<StudioEngineInner>,
}

impl StudioEngine {
    pub fn new(
        config: StudioEngineConfig,
        store: Store,
        opener: Arc<dyn SessionOpener>,
        registry: Arc<SessionRegistry>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, StudioError> {
        let _ = store.studio().recover_interrupted_jobs()?;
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
                playtest_procs: Mutex::new(HashMap::new()),
                cr_logs: Mutex::new(HashMap::new()),
                active_jobs: Mutex::new(HashSet::new()),
                orchestrating_projects: Mutex::new(HashSet::new()),
                subtask_rate_limit_retries: Mutex::new(HashMap::new()),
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

    pub(crate) fn append_cr_log(
        &self,
        cr_id: &str,
        level: &str,
        source: &str,
        message: impl Into<String>,
    ) {
        self.append_cr_log_for_task(cr_id, level, source, message, None, None);
    }

    pub(crate) fn append_cr_log_for_task(
        &self,
        cr_id: &str,
        level: &str,
        source: &str,
        message: impl Into<String>,
        job_id: Option<String>,
        subtask_id: Option<String>,
    ) {
        let entry = StudioCrLogEntry {
            timestamp_ms: meerai_core::env::now_millis() as i64,
            level: level.to_string(),
            source: source.to_string(),
            message: message.into(),
            job_id,
            subtask_id,
        };
        if let Ok(mut map) = self.inner.cr_logs.lock() {
            let list = map.entry(cr_id.to_string()).or_default();
            list.push(entry);
            if list.len() > 400 {
                let drop_count = list.len() - 400;
                list.drain(0..drop_count);
            }
        }
    }

    pub fn list_cr_logs(
        &self,
        project_id: &str,
        cr_id: &str,
    ) -> Result<Vec<StudioCrLogEntry>, StudioError> {
        let (_, _) = self.get_change_request_detail(project_id, cr_id)?;
        let mut out: Vec<StudioCrLogEntry> = Vec::new();
        if let Ok(jobs) = self.list_cr_jobs(project_id, cr_id) {
            for job in jobs {
                if let Ok(params) = serde_json::from_str::<serde_json::Value>(&job.params_json)
                    && let Some(arr) = params.get("logs").and_then(|v| v.as_array())
                {
                    let job_subtask_id = params
                        .get("subtaskId")
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    for item in arr {
                        if let Ok(mut entry) =
                            serde_json::from_value::<StudioCrLogEntry>(item.clone())
                        {
                            if entry.job_id.is_none() {
                                entry.job_id = Some(job.id.clone());
                            }
                            if entry.subtask_id.is_none() {
                                entry.subtask_id = job_subtask_id.clone();
                            }
                            out.push(entry);
                        }
                    }
                }
            }
        }
        if let Ok(map) = self.inner.cr_logs.lock()
            && let Some(live) = map.get(cr_id)
        {
            out.extend(live.iter().cloned());
        }
        out.sort_by(|a, b| {
            a.timestamp_ms
                .cmp(&b.timestamp_ms)
                .then_with(|| a.source.cmp(&b.source))
                .then_with(|| a.message.cmp(&b.message))
                .then_with(|| b.job_id.is_some().cmp(&a.job_id.is_some()))
                .then_with(|| b.subtask_id.is_some().cmp(&a.subtask_id.is_some()))
        });
        out.dedup_by(|a, b| {
            a.timestamp_ms == b.timestamp_ms
                && a.level == b.level
                && a.source == b.source
                && a.message == b.message
        });
        if out.len() > 400 {
            let drop_count = out.len() - 400;
            out.drain(0..drop_count);
        }
        Ok(out)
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

    pub(crate) fn has_notified_migration_version(&self, session_id: &str, to_version: u32) -> bool {
        self.inner
            .notified_migration_sessions
            .lock()
            .ok()
            .and_then(|map| map.get(session_id).copied())
            .is_some_and(|version| version >= to_version)
    }

    pub(crate) fn mark_migration_notified(&self, session_id: &str, to_version: u32) {
        if let Ok(mut map) = self.inner.notified_migration_sessions.lock() {
            map.insert(session_id.to_string(), to_version);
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
        let modality = input.modality.trim().to_ascii_lowercase();
        if !matches!(
            modality.as_str(),
            "image" | "video" | "audio" | "tts" | "3d" | "stt"
        ) {
            return Err(StudioError::InvalidInput(format!(
                "unsupported media modality '{modality}'"
            )));
        }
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
        let pack = crate::packs::find_pack(
            self.inner.config.config_dir.as_deref(),
            &input.template_id,
        )
        .ok_or_else(|| {
            StudioError::InvalidInput(format!("unknown studio template '{}'", input.template_id))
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

    pub async fn shutdown_wait(&self) {}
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

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use async_trait::async_trait;
    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::OpenedSession;
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_studio_core::kernel::STUDIO_CONSTITUTION_REL_PATH;

    struct DummyOpener;

    #[async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(&self, _id: &SessionId, _turn: &TurnId) -> Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> Result<bool> {
            Ok(false)
        }
    }

    fn test_engine() -> StudioEngine {
        let store = Store::open(":memory:").unwrap();
        StudioEngine::new(
            StudioEngineConfig::default(),
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap()
    }

    #[test]
    fn creates_distinct_projects_preserves_files_on_delete_and_locks_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let engine = test_engine();

        let game = engine
            .create_project(CreateStudioProjectInput {
                name: "Nebula".to_string(),
                root_path: tmp.path().join("nebula"),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let dev = engine
            .create_project(CreateStudioProjectInput {
                name: "Eval Lab".to_string(),
                root_path: tmp.path().join("eval-lab"),
                template_id: "dev".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let hybrid = engine
            .create_project(CreateStudioProjectInput {
                name: "Launch Kit".to_string(),
                root_path: tmp.path().join("launch-kit"),
                template_id: "custom".to_string(),
                studio_kind: Some(StudioKind::Game),
                modules: Some(vec![
                    StudioModule::Game,
                    StudioModule::Video,
                    StudioModule::Audio,
                ]),
                target_runtime: Some("ts_threejs".to_string()),
                scaffold: true,
            })
            .unwrap();

        assert_eq!(game.studio_kind, StudioKind::Game);
        assert_eq!(
            game.modules,
            vec![
                StudioModule::Game,
                StudioModule::Dev,
                StudioModule::Audio,
                StudioModule::Design,
                StudioModule::Video,
            ]
        );
        assert_eq!(dev.studio_kind, StudioKind::Dev);
        assert_eq!(dev.modules, vec![StudioModule::Dev, StudioModule::Design]);
        assert_eq!(dev.target_runtime, None);

        let none_game = engine
            .create_project(CreateStudioProjectInput {
                name: "Blank Game".to_string(),
                root_path: tmp.path().join("blank-game"),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: Some("none".to_string()),
                scaffold: true,
            })
            .unwrap();
        assert_eq!(none_game.target_runtime, None);
        assert!(!PathBuf::from(&none_game.root_path).join("package.json").exists());
        assert_eq!(
            hybrid.modules,
            vec![StudioModule::Game, StudioModule::Video, StudioModule::Audio]
        );
        assert_eq!(engine.list_projects().unwrap().len(), 4);

        let manifest_doc = engine.read_manifest(&game.id).unwrap();
        assert!(matches!(
            engine.update_manifest(&game.id, &manifest_doc.content, Some("wrong")),
            Err(StudioError::Conflict(_))
        ));
        let updated_manifest = engine
            .update_manifest(
                &game.id,
                r#"{"project_name": "Nebula 2", "studio_kind": "game", "modules": ["game", "audio"]}"#,
                Some(&manifest_doc.sha256),
            )
            .unwrap();
        assert_eq!(updated_manifest.manifest.project_name, "Nebula 2");
        assert!(matches!(
            engine.create_project(CreateStudioProjectInput {
                name: "A1".to_string(),
                root_path: tmp.path().join("short-name"),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            }),
            Err(StudioError::InvalidInput(_))
        ));
        assert!(matches!(
            engine.rename_project(&game.id, "123"),
            Err(StudioError::InvalidInput(_))
        ));
        assert_eq!(
            engine.get_project(&game.id).unwrap().modules,
            vec![StudioModule::Game, StudioModule::Audio]
        );

        let game_manifest_path = PathBuf::from(&game.root_path).join(STUDIO_MANIFEST_REL_PATH);
        let game_const_path = PathBuf::from(&game.root_path).join(STUDIO_CONSTITUTION_REL_PATH);
        assert!(game_manifest_path.is_file());
        assert!(game_const_path.is_file());

        engine.delete_project(&game.id).unwrap();
        assert!(engine.get_project(&game.id).is_err());
        assert!(game_manifest_path.is_file());
        assert!(game_const_path.is_file());
    }

    #[test]
    fn project_defaults_and_worker_llm_inheritance_resolve_in_order() {
        let tmp = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Inherit Demo".to_string(),
                root_path: tmp.path().join("inherit"),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let renamed = engine.rename_project(&proj.id, "  Renamed Demo  ").unwrap();
        assert_eq!(renamed.name, "Renamed Demo");
        assert_eq!(engine.get_project(&proj.id).unwrap().name, "Renamed Demo");
        assert_eq!(
            engine
                .read_manifest(&proj.id)
                .unwrap()
                .manifest
                .project_name,
            "Renamed Demo"
        );
        assert!(engine.rename_project(&proj.id, "   ").is_err());

        let (p0, m0, e0) = engine
            .resolve_effective_worker_llm(&proj.id, "dev")
            .unwrap();
        assert_eq!((p0, m0, e0), (None, None, None));

        let updated = engine
            .update_project_defaults(
                &proj.id,
                Some("openai".to_string()),
                Some("gpt-5".to_string()),
                Some("medium".to_string()),
            )
            .unwrap();
        assert_eq!(updated.manifest.default_provider.as_deref(), Some("openai"));
        assert_eq!(updated.manifest.default_model.as_deref(), Some("gpt-5"));
        assert_eq!(updated.manifest.default_effort.as_deref(), Some("medium"));

        let (p1, m1, e1) = engine
            .resolve_effective_worker_llm(&proj.id, "dev")
            .unwrap();
        assert_eq!(p1.as_deref(), Some("openai"));
        assert_eq!(m1.as_deref(), Some("gpt-5"));
        assert_eq!(e1.as_deref(), Some("medium"));

        engine
            .upsert_worker_config(
                &proj.id,
                "dev",
                crate::workers::UpdateStudioWorkerInput {
                    provider: Some("anthropic".to_string()),
                    model: Some("claude-sonnet-4-5".to_string()),
                    effort: Some("high".to_string()),
                    acp_preset: None,
                    mcp_servers: vec!["context7".to_string()],
                    tool_profile: meerai_store::StudioToolProfile::Full,
                    approval_mode: meerai_store::StudioApprovalMode::Ask,
                    max_cost_usd: Some(5.0),
                },
            )
            .unwrap();
        let (p2, m2, e2) = engine
            .resolve_effective_worker_llm(&proj.id, "dev")
            .unwrap();
        assert_eq!(p2.as_deref(), Some("anthropic"));
        assert_eq!(m2.as_deref(), Some("claude-sonnet-4-5"));
        assert_eq!(e2.as_deref(), Some("high"));

        let (p3, m3, e3) = engine
            .resolve_effective_worker_llm(&proj.id, "critic-qa")
            .unwrap();
        assert_eq!(p3.as_deref(), Some("openai"));
        assert_eq!(m3.as_deref(), Some("gpt-5"));
        assert_eq!(e3.as_deref(), Some("medium"));
    }

    #[test]
    fn open_project_distinguishes_needs_setup_opened_and_already_registered() {
        let tmp = tempfile::tempdir().unwrap();
        let engine = test_engine();

        let plain_dir = tmp.path().join("plain-folder");
        fs::create_dir_all(&plain_dir).unwrap();
        let first = engine.open_project(&plain_dir).unwrap();
        assert!(matches!(
            first,
            OpenStudioProjectOutcome::NeedsSetup { ref suggested_name, .. }
                if suggested_name == "plain-folder"
        ));

        let configured_dir = tmp.path().join("configured-folder");
        let created = engine
            .create_project(CreateStudioProjectInput {
                name: "Saved Studio".to_string(),
                root_path: configured_dir.clone(),
                template_id: "design".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let again = engine.open_project(&configured_dir).unwrap();
        assert!(matches!(
            again,
            OpenStudioProjectOutcome::AlreadyRegistered(p) if p.id == created.id
        ));

        engine.delete_project(&created.id).unwrap();
        let reopened = engine.open_project(&configured_dir).unwrap();
        match reopened {
            OpenStudioProjectOutcome::Opened(p) => {
                assert_eq!(p.name, "Saved Studio");
                assert_eq!(p.studio_kind, StudioKind::Design);
                assert_eq!(p.modules, vec![StudioModule::Design, StudioModule::Motion]);
            }
            other => panic!("expected Opened, got {other:?}"),
        }
    }

    #[test]
    fn list_cr_logs_attributes_legacy_job_logs_and_keeps_ticket_logs() {
        let tmp = tempfile::tempdir().unwrap();
        let engine = test_engine();
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Log Attribution".to_string(),
                root_path: tmp.path().join("proj"),
                template_id: "design".to_string(),
                studio_kind: None,
                modules: None,
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();
        let cr = engine
            .create_change_request(
                &proj.id,
                None,
                "Split logs",
                "Verify task log attribution",
                Vec::new(),
                None,
            )
            .unwrap();
        let (_, st) = engine
            .add_cr_subtask(&proj.id, &cr.id, "Build feature", Some("coder"), None, None)
            .unwrap();

        let job = engine
            .store()
            .studio()
            .create_job(meerai_store::NewStudioGenerationJob {
                id: "job_legacy_log".to_string(),
                project_id: proj.id.clone(),
                job_kind: meerai_store::StudioJobKind::Generate,
                worker_role: "coder".to_string(),
                mcp_server: None,
                mcp_tool: None,
                status: meerai_store::StudioJobStatus::Completed,
                prompt_text: "Build feature".to_string(),
                params_json: serde_json::json!({
                    "changeRequestId": cr.id,
                    "subtaskId": st.id,
                    "logs": [{
                        "timestampMs": 1700000000100_i64,
                        "level": "info",
                        "source": "coder",
                        "message": "Legacy subtask log"
                    }]
                })
                .to_string(),
                seed: None,
                source_asset_id: None,
                output_asset_id: None,
                cost_usd: None,
            })
            .unwrap();

        engine.append_cr_log(&cr.id, "decision", "scheduler", "Queued ticket");
        engine.append_cr_log_for_task(&cr.id, "info", "coder", "Legacy subtask log", None, None);

        let logs = engine.list_cr_logs(&proj.id, &cr.id).unwrap();
        let subtask_log = logs
            .iter()
            .find(|e| e.message == "Legacy subtask log")
            .unwrap();
        assert_eq!(subtask_log.job_id.as_deref(), Some(job.id.as_str()));
        assert_eq!(subtask_log.subtask_id.as_deref(), Some(st.id.as_str()));

        let ticket_log = logs.iter().find(|e| e.message == "Queued ticket").unwrap();
        assert_eq!(ticket_log.job_id, None);
        assert_eq!(ticket_log.subtask_id, None);
    }
}
