use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use meerai_common::secrets::SecretStore;
use meerai_host::{SessionOpener, SessionRegistry};
use meerai_store::{
    NewStudioProject, Store, StudioKind, StudioModule, StudioProject, StudioProjectPatch,
};
use meerai_studio_core::kernel::{
    STUDIO_MANIFEST_REL_PATH, StudioKindId, StudioManifest, StudioModuleId, StudioTemplate,
    built_in_templates, default_manifest_for_template, find_template, parse_manifest,
    render_manifest_jsonc, sha256_hex,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::error::StudioError;
use crate::scaffold::{
    ensure_scaffold_files, manifest_path, new_project_id, read_manifest_sha256, write_file_atomic,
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

struct StudioEngineInner {
    _config: StudioEngineConfig,
    store: Store,
    opener: Arc<dyn SessionOpener>,
    _registry: Arc<SessionRegistry>,
    _secrets: Arc<dyn SecretStore>,
    events: broadcast::Sender<StudioEvent>,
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
                _config: config,
                store,
                opener,
                _registry: registry,
                _secrets: secrets,
                events,
            }),
        })
    }

    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    pub(crate) fn opener(&self) -> &Arc<dyn SessionOpener> {
        &self.inner.opener
    }

    pub(crate) fn emit(&self, event: StudioEvent) {
        let _ = self.inner.events.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<StudioEvent> {
        self.inner.events.subscribe()
    }

    pub fn list_templates(&self) -> Vec<StudioTemplate> {
        built_in_templates()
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
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(StudioError::InvalidInput(
                "project name must not be empty".to_string(),
            ));
        }
        if input.root_path.as_os_str().is_empty() {
            return Err(StudioError::InvalidInput(
                "root_path must not be empty".to_string(),
            ));
        }
        let template = find_template(&input.template_id).ok_or_else(|| {
            StudioError::InvalidInput(format!("unknown studio template '{}'", input.template_id))
        })?;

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
        if let Some(kind) = input.studio_kind {
            manifest.studio_kind = kind_to_id(kind);
        }
        if let Some(target_runtime) = input.target_runtime {
            let trimmed = target_runtime.trim().to_string();
            manifest.target_runtime = (!trimmed.is_empty()).then_some(trimmed);
        }

        let manifest_sha256 = if input.scaffold {
            ensure_scaffold_files(&canonical_root, &template, &manifest)?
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
        let _ = self.inner.events.send(StudioEvent::ProjectUpdated {
            project_id: project.id.clone(),
        });
        Ok(project)
    }

    pub fn delete_project(&self, id: &str) -> Result<(), StudioError> {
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
        let path = manifest_path(&PathBuf::from(&project.root_path));
        if !path.is_file() {
            return Err(StudioError::NotFound(format!(
                "manifest '{STUDIO_MANIFEST_REL_PATH}' for project '{id}'"
            )));
        }
        let content = fs::read_to_string(&path)?;
        let sha256 = sha256_hex(content.as_bytes());
        let manifest = parse_manifest(&content)?;
        Ok(StudioManifestDocument {
            project_id: project.id,
            rel_path: STUDIO_MANIFEST_REL_PATH.to_string(),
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
        let path = manifest_path(&root);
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
                last_indexed_at_ms: None,
            },
        )?;
        let _ = self.inner.events.send(StudioEvent::ProjectUpdated {
            project_id: id.to_string(),
        });
        Ok(StudioManifestDocument {
            project_id: project.id,
            rel_path: STUDIO_MANIFEST_REL_PATH.to_string(),
            content: raw_jsonc.to_string(),
            sha256,
            manifest,
        })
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
        StudioKind::AiDev => StudioKindId::AiDev,
        StudioKind::Motion => StudioKindId::Motion,
        StudioKind::Spatial3d => StudioKindId::Spatial3d,
        StudioKind::ComicStory => StudioKindId::ComicStory,
        StudioKind::CourseDocs => StudioKindId::CourseDocs,
        StudioKind::Custom => StudioKindId::Custom,
    }
}

fn id_to_kind(id: StudioKindId) -> StudioKind {
    match id {
        StudioKindId::Game => StudioKind::Game,
        StudioKindId::Video => StudioKind::Video,
        StudioKindId::Audio => StudioKind::Audio,
        StudioKindId::Design => StudioKind::Design,
        StudioKindId::AiDev => StudioKind::AiDev,
        StudioKindId::Motion => StudioKind::Motion,
        StudioKindId::Spatial3d => StudioKind::Spatial3d,
        StudioKindId::ComicStory => StudioKind::ComicStory,
        StudioKindId::CourseDocs => StudioKind::CourseDocs,
        StudioKindId::Custom => StudioKind::Custom,
    }
}

pub(crate) fn module_to_id(module: StudioModule) -> StudioModuleId {
    match module {
        StudioModule::Game => StudioModuleId::Game,
        StudioModule::Video => StudioModuleId::Video,
        StudioModule::Audio => StudioModuleId::Audio,
        StudioModule::Design => StudioModuleId::Design,
        StudioModule::AiDev => StudioModuleId::AiDev,
        StudioModule::Motion => StudioModuleId::Motion,
        StudioModule::Spatial3d => StudioModuleId::Spatial3d,
        StudioModule::ComicStory => StudioModuleId::ComicStory,
        StudioModule::CourseDocs => StudioModuleId::CourseDocs,
    }
}

fn id_to_module(id: StudioModuleId) -> StudioModule {
    match id {
        StudioModuleId::Game => StudioModule::Game,
        StudioModuleId::Video => StudioModule::Video,
        StudioModuleId::Audio => StudioModule::Audio,
        StudioModuleId::Design => StudioModule::Design,
        StudioModuleId::AiDev => StudioModule::AiDev,
        StudioModuleId::Motion => StudioModule::Motion,
        StudioModuleId::Spatial3d => StudioModule::Spatial3d,
        StudioModuleId::ComicStory => StudioModule::ComicStory,
        StudioModuleId::CourseDocs => StudioModule::CourseDocs,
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
        let ai_dev = engine
            .create_project(CreateStudioProjectInput {
                name: "Eval Lab".to_string(),
                root_path: tmp.path().join("eval-lab"),
                template_id: "ai_dev".to_string(),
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
                target_runtime: Some("threejs_webgpu".to_string()),
                scaffold: true,
            })
            .unwrap();

        assert_eq!(game.studio_kind, StudioKind::Game);
        assert_eq!(game.modules, vec![StudioModule::Game]);
        assert_eq!(ai_dev.studio_kind, StudioKind::AiDev);
        assert_eq!(ai_dev.modules, vec![StudioModule::AiDev]);
        assert_eq!(
            hybrid.modules,
            vec![StudioModule::Game, StudioModule::Video, StudioModule::Audio]
        );
        assert_eq!(engine.list_projects().unwrap().len(), 3);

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
}
