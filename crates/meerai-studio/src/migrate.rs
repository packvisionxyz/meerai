use std::fs;
use std::path::{Path, PathBuf};

use meerai_studio_core::kernel::{
    CURRENT_STUDIO_SCHEMA_VERSION, STUDIO_MANIFEST_REL_PATH, STUDIO_PROMPTS_DIR,
    STUDIO_RENDERS_DIR, STUDIO_ROLES_DIR, render_manifest_jsonc,
};
use serde::{Deserialize, Serialize};

use crate::commit::StudioCommitType;
use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::scaffold::{
    PROJECT_STRUCTURE_DOC, THREEJS_MAIN_TS, THREEJS_TSCONFIG_JSON, THREEJS_VITE_CONFIG_TS,
    render_workers_guide, safe_package_name, write_file_atomic,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioMigrationAction {
    AutoApply,
    LlmMergeRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioMigrationItemKind {
    ManifestVersion,
    IssueKeyPrefix,
    MissingDirs,
    WorkersGuide,
    ProjectStructureDoc,
    PackageName,
    TsConfig,
    ViteConfig,
    ThreeJsStarter,
    VfxSchemaUpgrade,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioMigrationItem {
    pub kind: StudioMigrationItemKind,
    pub action: StudioMigrationAction,
    pub rel_path: String,
    pub summary: String,
    pub guidance: Option<String>,
    pub applied: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioMigrationReport {
    pub project_id: String,
    pub from_version: u32,
    pub to_version: u32,
    pub up_to_date: bool,
    pub dry_run: bool,
    pub checkpoint_id: Option<String>,
    pub items: Vec<StudioMigrationItem>,
    pub active_builtin_skills: Vec<String>,
}

fn is_untouched_legacy_threejs_main(source: &str) -> bool {
    source.contains("new THREE.IcosahedronGeometry(0.75, 1)")
        && source.contains("new THREE.WebGLRenderer({ antialias: true })")
        && source.contains("const clock = new THREE.Clock()")
        && source.lines().count() <= 65
}

fn is_customized_project_structure(doc: &str) -> bool {
    doc.lines()
        .any(|line| line.trim_start().starts_with("## "))
        || doc.lines().filter(|line| !line.trim().is_empty()).count() > 25
}

fn has_current_studio_structure_entries(doc: &str) -> bool {
    [
        "studio.jsonc",
        "CONSTITUTION.md",
        "studio/plan.json",
        "studio/reviews.json",
        "docs/WORKERS_GUIDE.md",
    ]
    .iter()
    .all(|entry| doc.contains(entry))
}

fn missing_project_dirs(root: &Path, asset_roots: &[String]) -> Vec<String> {
    let mut missing = Vec::new();
    for dir in [
        "docs",
        STUDIO_ROLES_DIR,
        STUDIO_PROMPTS_DIR,
        STUDIO_RENDERS_DIR,
    ] {
        if !root.join(dir).is_dir() {
            missing.push(dir.to_string());
        }
    }
    for asset_root in asset_roots {
        let trimmed = asset_root.trim();
        if !trimmed.is_empty()
            && !trimmed.contains("..")
            && !root.join(trimmed).is_dir()
            && !missing.iter().any(|existing| existing == trimmed)
        {
            missing.push(trimmed.to_string());
        }
    }
    missing
}

const MAX_NOTICE_ITEMS: usize = 12;

pub(crate) fn format_director_migration_notice(report: &StudioMigrationReport) -> Option<String> {
    if report.up_to_date || report.items.is_empty() {
        return None;
    }
    let pending: Vec<&StudioMigrationItem> =
        report.items.iter().filter(|item| !item.applied).collect();
    if pending.is_empty() {
        return None;
    }
    let mut lines = Vec::with_capacity(pending.len().min(MAX_NOTICE_ITEMS) + 3);
    lines.push(format!(
        "[Studio Migration Check: v{} -> v{}]",
        report.from_version, report.to_version
    ));
    lines.push(meerai_core::prompt::STUDIO_DIRECTOR_MIGRATION_NOTICE.to_string());
    for item in pending.iter().take(MAX_NOTICE_ITEMS) {
        let tag = match item.action {
            StudioMigrationAction::AutoApply => "auto_apply",
            StudioMigrationAction::LlmMergeRequired => "llm_merge_required",
        };
        if let Some(guidance) = item.guidance.as_deref() {
            lines.push(format!(
                "- [{tag}] {}: {} ({guidance})",
                item.rel_path, item.summary
            ));
        } else {
            lines.push(format!("- [{tag}] {}: {}", item.rel_path, item.summary));
        }
    }
    if pending.len() > MAX_NOTICE_ITEMS {
        lines.push(format!(
            "- ...and {} more pending item(s).",
            pending.len() - MAX_NOTICE_ITEMS
        ));
    }
    Some(lines.join("\n"))
}

impl StudioEngine {
    pub fn check_project_migration(
        &self,
        project_id: &str,
    ) -> Result<StudioMigrationReport, StudioError> {
        self.migrate_project(project_id, false)
    }

    pub fn migrate_project(
        &self,
        project_id: &str,
        apply: bool,
    ) -> Result<StudioMigrationReport, StudioError> {
        let project = self.get_project(project_id)?;
        let root = PathBuf::from(&project.root_path);
        let manifest_doc = self.read_manifest(project_id)?;
        let mut manifest = manifest_doc.manifest;
        let from_version = manifest.studio_schema_version;
        let to_version = CURRENT_STUDIO_SCHEMA_VERSION;
        let expected_guide = render_workers_guide(&manifest.modules);
        let expected_pkg_name = safe_package_name(&manifest.project_name);

        let mut items = Vec::new();
        let mut update_manifest = false;
        let mut create_dirs: Vec<String> = Vec::new();
        let mut write_structure_doc = false;
        let mut write_workers_guide = false;
        let mut write_tsconfig = false;
        let mut write_vite_config = false;
        let mut updated_pkg_json: Option<String> = None;
        let mut replace_main_ts = false;

        if from_version < to_version {
            update_manifest = true;
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::ManifestVersion,
                action: StudioMigrationAction::AutoApply,
                rel_path: STUDIO_MANIFEST_REL_PATH.to_string(),
                summary: format!(
                    "Upgrade studio_schema_version from {from_version} to {to_version}."
                ),
                guidance: None,
                applied: false,
            });
        }

        if !manifest_doc.content.contains("\"issue_key_prefix\"") {
            update_manifest = true;
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::IssueKeyPrefix,
                action: StudioMigrationAction::AutoApply,
                rel_path: STUDIO_MANIFEST_REL_PATH.to_string(),
                summary: format!(
                    "Persist issue_key_prefix '{}' in studio.jsonc.",
                    manifest.issue_key_prefix
                ),
                guidance: None,
                applied: false,
            });
        }

        let missing_dirs = missing_project_dirs(&root, &manifest.asset_roots);
        if !missing_dirs.is_empty() {
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::MissingDirs,
                action: StudioMigrationAction::AutoApply,
                rel_path: missing_dirs.join(", "),
                summary: format!(
                    "Create {} missing project directory(s).",
                    missing_dirs.len()
                ),
                guidance: None,
                applied: false,
            });
            create_dirs = missing_dirs;
        }

        let structure_path = root.join("docs/PROJECT_STRUCTURE.md");
        let current_structure = fs::read_to_string(&structure_path).unwrap_or_default();
        if !structure_path.is_file() || current_structure.trim().is_empty() {
            write_structure_doc = true;
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::ProjectStructureDoc,
                action: StudioMigrationAction::AutoApply,
                rel_path: "docs/PROJECT_STRUCTURE.md".to_string(),
                summary: "Create docs/PROJECT_STRUCTURE.md.".to_string(),
                guidance: None,
                applied: false,
            });
        } else if current_structure != PROJECT_STRUCTURE_DOC {
            if is_customized_project_structure(&current_structure) {
                if !has_current_studio_structure_entries(&current_structure) {
                    items.push(StudioMigrationItem {
                        kind: StudioMigrationItemKind::ProjectStructureDoc,
                        action: StudioMigrationAction::LlmMergeRequired,
                        rel_path: "docs/PROJECT_STRUCTURE.md".to_string(),
                        summary:
                            "Merge current Studio layout entries into customized docs/PROJECT_STRUCTURE.md."
                                .to_string(),
                        guidance: Some(
                            "Preserve custom project documentation while adding any missing Studio paths (studio.jsonc, CONSTITUTION.md, studio/plan.json, studio/reviews.json, docs/WORKERS_GUIDE.md)."
                                .to_string(),
                        ),
                        applied: false,
                    });
                }
            } else {
                write_structure_doc = true;
                items.push(StudioMigrationItem {
                    kind: StudioMigrationItemKind::ProjectStructureDoc,
                    action: StudioMigrationAction::AutoApply,
                    rel_path: "docs/PROJECT_STRUCTURE.md".to_string(),
                    summary: "Refresh docs/PROJECT_STRUCTURE.md.".to_string(),
                    guidance: None,
                    applied: false,
                });
            }
        }

        let guide_path = root.join("docs/WORKERS_GUIDE.md");
        let current_guide = fs::read_to_string(&guide_path).unwrap_or_default();
        if current_guide != expected_guide {
            write_workers_guide = true;
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::WorkersGuide,
                action: StudioMigrationAction::AutoApply,
                rel_path: "docs/WORKERS_GUIDE.md".to_string(),
                summary: "Refresh docs/WORKERS_GUIDE.md with current roles, skills, and tools."
                    .to_string(),
                guidance: None,
                applied: false,
            });
        }

        let pkg_path = root.join("package.json");
        if pkg_path.is_file()
            && !expected_pkg_name.is_empty()
            && expected_pkg_name != "untitled-studio-project"
            && let Ok(raw_pkg) = fs::read_to_string(&pkg_path)
            && let Ok(mut pkg_val) = serde_json::from_str::<serde_json::Value>(&raw_pkg)
            && pkg_val.get("name").and_then(serde_json::Value::as_str)
                == Some("untitled-studio-project")
        {
            pkg_val["name"] = serde_json::Value::String(expected_pkg_name.clone());
            if let Ok(rendered) = serde_json::to_string_pretty(&pkg_val) {
                updated_pkg_json = Some(format!("{rendered}\n"));
                items.push(StudioMigrationItem {
                    kind: StudioMigrationItemKind::PackageName,
                    action: StudioMigrationAction::AutoApply,
                    rel_path: "package.json".to_string(),
                    summary: format!(
                        "Rename package.json from 'untitled-studio-project' to '{expected_pkg_name}'."
                    ),
                    guidance: None,
                    applied: false,
                });
            }
        }

        let tsconfig_path = root.join("tsconfig.json");
        if manifest.target_runtime.as_deref() == Some("threejs_webgpu") && !tsconfig_path.is_file()
        {
            write_tsconfig = true;
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::TsConfig,
                action: StudioMigrationAction::AutoApply,
                rel_path: "tsconfig.json".to_string(),
                summary: "Create tsconfig.json for strict TypeScript checking.".to_string(),
                guidance: None,
                applied: false,
            });
        }

        let vite_config_path = root.join("vite.config.ts");
        if manifest.target_runtime.as_deref() == Some("threejs_webgpu")
            && !vite_config_path.is_file()
        {
            write_vite_config = true;
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::ViteConfig,
                action: StudioMigrationAction::AutoApply,
                rel_path: "vite.config.ts".to_string(),
                summary: "Create vite.config.ts with relative base './'.".to_string(),
                guidance: None,
                applied: false,
            });
        }

        let main_path = root.join("src/main.ts");
        if manifest.target_runtime.as_deref() == Some("threejs_webgpu")
            && main_path.is_file()
            && let Ok(main_src) = fs::read_to_string(&main_path)
            && !main_src.contains("__MEERAI_STUDIO__")
        {
            if is_untouched_legacy_threejs_main(&main_src) {
                replace_main_ts = true;
                items.push(StudioMigrationItem {
                    kind: StudioMigrationItemKind::ThreeJsStarter,
                    action: StudioMigrationAction::AutoApply,
                    rel_path: "src/main.ts".to_string(),
                    summary:
                        "Upgrade untouched legacy Three.js starter with QA hooks and tone mapping."
                            .to_string(),
                    guidance: None,
                    applied: false,
                });
            } else {
                items.push(StudioMigrationItem {
                    kind: StudioMigrationItemKind::ThreeJsStarter,
                    action: StudioMigrationAction::LlmMergeRequired,
                    rel_path: "src/main.ts".to_string(),
                    summary: "Customized src/main.ts lacks __MEERAI_STUDIO__ QA hooks.".to_string(),
                    guidance: Some(
                        "Preserve existing gameplay and CONSTITUTION.md rules; merge ACESFilmicToneMapping, SRGBColorSpace, ?cam=hero|wide|closeup|overhead, ?quality=low|med|high, ?seed=<n>, and window.__MEERAI_STUDIO__."
                            .to_string(),
                    ),
                    applied: false,
                });
            }
        }

        if let Ok(assets) = self.store().studio().list_assets(project_id, None) {
            let legacy_vfx: Vec<String> = assets
                .into_iter()
                .filter(|a| a.rel_path.to_ascii_lowercase().ends_with(".vfx.json"))
                .filter(|a| {
                    fs::read_to_string(root.join(&a.rel_path))
                        .map(|raw| !raw.contains("\"gpu_tier\""))
                        .unwrap_or(false)
                })
                .map(|a| a.rel_path)
                .collect();
            if !legacy_vfx.is_empty() {
                items.push(StudioMigrationItem {
                    kind: StudioMigrationItemKind::VfxSchemaUpgrade,
                    action: StudioMigrationAction::LlmMergeRequired,
                    rel_path: legacy_vfx.join(", "),
                    summary: format!(
                        "{} .vfx.json file(s) lack gpu_tier metadata.",
                        legacy_vfx.len()
                    ),
                    guidance: Some(
                        "Add gpu_tier ('low'|'medium'|'high'), optional parts timeline, audio_cue_ms, and flipbook metadata, then run studio_validate_shader."
                            .to_string(),
                    ),
                    applied: false,
                });
            }
        }

        let has_auto = items
            .iter()
            .any(|item| item.action == StudioMigrationAction::AutoApply);
        let mut checkpoint_id = None;

        if apply && has_auto {
            checkpoint_id = self
                .create_checkpoint(
                    project_id,
                    format!("Pre-migration v{from_version} -> v{to_version}"),
                    Some("studio_migrate_project".to_string()),
                    None,
                    vec!["migration".to_string()],
                )
                .ok()
                .map(|cp| cp.id);

            let mut migrated_paths = Vec::new();
            for dir in &create_dirs {
                let full_dir = root.join(dir);
                fs::create_dir_all(&full_dir)?;
                meerai_host::ensure_gitkeep_if_empty(&full_dir);
                let gitkeep_rel = format!("{dir}/.gitkeep");
                if root.join(&gitkeep_rel).is_file() {
                    migrated_paths.push(gitkeep_rel);
                }
            }
            if write_structure_doc {
                write_file_atomic(
                    &root.join("docs/PROJECT_STRUCTURE.md"),
                    PROJECT_STRUCTURE_DOC.as_bytes(),
                )?;
                migrated_paths.push("docs/PROJECT_STRUCTURE.md".to_string());
            }
            if write_workers_guide {
                write_file_atomic(
                    &root.join("docs/WORKERS_GUIDE.md"),
                    expected_guide.as_bytes(),
                )?;
                migrated_paths.push("docs/WORKERS_GUIDE.md".to_string());
            }
            if write_tsconfig {
                write_file_atomic(
                    &root.join("tsconfig.json"),
                    THREEJS_TSCONFIG_JSON.as_bytes(),
                )?;
                migrated_paths.push("tsconfig.json".to_string());
            }
            if write_vite_config {
                write_file_atomic(
                    &root.join("vite.config.ts"),
                    THREEJS_VITE_CONFIG_TS.as_bytes(),
                )?;
                migrated_paths.push("vite.config.ts".to_string());
            }
            if let Some(pkg_json) = &updated_pkg_json {
                write_file_atomic(&root.join("package.json"), pkg_json.as_bytes())?;
                migrated_paths.push("package.json".to_string());
            }
            if replace_main_ts {
                write_file_atomic(&root.join("src/main.ts"), THREEJS_MAIN_TS.as_bytes())?;
                migrated_paths.push("src/main.ts".to_string());
            }
            if update_manifest {
                manifest.studio_schema_version = to_version;
                let rendered = render_manifest_jsonc(&manifest)?;
                write_file_atomic(&root.join(STUDIO_MANIFEST_REL_PATH), rendered.as_bytes())?;
                migrated_paths.push(STUDIO_MANIFEST_REL_PATH.to_string());
            }
            for item in &mut items {
                if item.action == StudioMigrationAction::AutoApply {
                    item.applied = true;
                }
            }
            let _ = self.reindex_project(project_id);
            let _ = self.auto_commit_studio_files(
                project_id,
                StudioCommitType::Chore,
                "studio",
                &format!("migrate project to schema v{to_version}"),
                &migrated_paths,
            );
            self.emit(StudioEvent::ProjectUpdated {
                project_id: project.id.clone(),
            });
        }

        let active_builtin_skills =
            crate::skills::builtin_studio_skills_for_modules(&project.modules)
                .into_iter()
                .map(|s| s.id)
                .collect();
        let up_to_date = items.is_empty() || (apply && items.iter().all(|item| item.applied));

        Ok(StudioMigrationReport {
            project_id: project.id,
            from_version,
            to_version,
            up_to_date,
            dry_run: !apply,
            checkpoint_id,
            items,
            active_builtin_skills,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use meerai_common::secrets::MemorySecretStore;
    use meerai_host::{OpenedSession, SessionOpener, SessionRegistry};
    use meerai_session::{SessionId, SessionSummary, TurnId};
    use meerai_store::{Store, StudioModule};

    use super::*;
    use crate::{CreateStudioProjectInput, StudioEngineConfig};

    struct DummyOpener;

    #[meerai_core::async_trait]
    impl SessionOpener for DummyOpener {
        async fn list_sessions(&self) -> anyhow::Result<Vec<SessionSummary>> {
            Ok(Vec::new())
        }
        async fn open_session(&self, _id: &SessionId) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn create_session(&self) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn fork_session(
            &self,
            _id: &SessionId,
            _turn: &TurnId,
        ) -> anyhow::Result<OpenedSession> {
            Err(anyhow::anyhow!("not implemented"))
        }
        async fn delete_session(&self, _id: &SessionId) -> anyhow::Result<bool> {
            Ok(false)
        }
    }

    const LEGACY_MAIN_TS: &str = r#"import * as THREE from 'three';
const scene = new THREE.Scene();
const renderer = new THREE.WebGLRenderer({ antialias: true });
const hero = new THREE.Mesh(
  new THREE.IcosahedronGeometry(0.75, 1),
  new THREE.MeshStandardMaterial({ color: 0x6ea8fe }),
);
scene.add(hero);
const clock = new THREE.Clock();
void clock;
void renderer;
"#;

    fn make_engine(data_dir: &Path) -> StudioEngine {
        StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(data_dir.to_path_buf()),
            },
            Store::open(":memory:").unwrap(),
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap()
    }

    #[test]
    fn migrates_legacy_project_with_checkpoint_and_becomes_up_to_date() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let engine = make_engine(data.path());
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "DefenceInDepth".to_string(),
                root_path: tmp.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        fs::write(
            tmp.path().join("studio.jsonc"),
            r#"{"project_name":"DefenceInDepth","studio_kind":"game","modules":["game"],"target_runtime":"threejs_webgpu"}"#,
        )
        .unwrap();
        fs::write(
            tmp.path().join("package.json"),
            r#"{"name":"untitled-studio-project","private":true,"version":"0.1.0"}"#,
        )
        .unwrap();
        fs::write(tmp.path().join("src/main.ts"), LEGACY_MAIN_TS).unwrap();
        fs::write(tmp.path().join("docs/WORKERS_GUIDE.md"), "# Old Guide\n").unwrap();
        fs::write(
            tmp.path().join("docs/PROJECT_STRUCTURE.md"),
            "# Old Structure\n",
        )
        .unwrap();
        fs::remove_file(tmp.path().join("tsconfig.json")).unwrap();
        fs::remove_file(tmp.path().join("vite.config.ts")).unwrap();
        fs::write(tmp.path().join("unrelated.txt"), "keep uncommitted\n").unwrap();

        let dry = engine.migrate_project(&proj.id, false).unwrap();
        assert!(dry.dry_run);
        assert!(!dry.up_to_date);
        assert_eq!(dry.from_version, 1);
        assert_eq!(dry.to_version, CURRENT_STUDIO_SCHEMA_VERSION);
        assert!(dry.checkpoint_id.is_none());
        assert!(
            dry.items
                .iter()
                .all(|i| i.action == StudioMigrationAction::AutoApply && !i.applied)
        );
        assert!(
            dry.items
                .iter()
                .any(|i| i.kind == StudioMigrationItemKind::TsConfig)
        );
        assert!(
            dry.items
                .iter()
                .any(|i| i.kind == StudioMigrationItemKind::ViteConfig)
        );
        assert!(
            fs::read_to_string(tmp.path().join("src/main.ts"))
                .unwrap()
                .contains("Clock")
        );

        let applied = engine.migrate_project(&proj.id, true).unwrap();
        assert!(!applied.dry_run);
        assert!(applied.up_to_date);
        assert!(applied.checkpoint_id.is_some());
        assert!(
            fs::read_to_string(tmp.path().join("tsconfig.json"))
                .unwrap()
                .contains("\"strict\": true")
        );
        assert!(
            fs::read_to_string(tmp.path().join("vite.config.ts"))
                .unwrap()
                .contains("base: './'")
        );
        assert_eq!(
            fs::read_to_string(tmp.path().join("docs/PROJECT_STRUCTURE.md")).unwrap(),
            PROJECT_STRUCTURE_DOC
        );
        let head_msg = std::process::Command::new("git")
            .arg("-C")
            .arg(tmp.path())
            .args(["log", "-1", "--format=%s"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&head_msg.stdout).trim(),
            format!("chore(studio): migrate project to schema v{CURRENT_STUDIO_SCHEMA_VERSION}")
        );
        let changes = engine.list_project_git_changes(&proj.id).unwrap();
        assert!(changes.entries.iter().any(|e| e.path == "unrelated.txt"));
        assert!(!changes.entries.iter().any(|e| e.path == "tsconfig.json"));
        assert!(!changes.entries.iter().any(|e| e.path == "vite.config.ts"));
        assert!(
            fs::read_to_string(tmp.path().join("src/main.ts"))
                .unwrap()
                .contains("__MEERAI_STUDIO__")
        );
        assert!(
            fs::read_to_string(tmp.path().join("package.json"))
                .unwrap()
                .contains("defenceindepth")
        );
        assert!(
            fs::read_to_string(tmp.path().join("docs/WORKERS_GUIDE.md"))
                .unwrap()
                .contains("product-manager")
        );
        assert_eq!(
            engine
                .read_manifest(&proj.id)
                .unwrap()
                .manifest
                .studio_schema_version,
            CURRENT_STUDIO_SCHEMA_VERSION
        );

        let after = engine.migrate_project(&proj.id, false).unwrap();
        assert!(after.up_to_date);
        assert!(after.items.is_empty());
    }

    #[test]
    fn preserves_custom_main_ts_and_emits_llm_merge_guidance() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let engine = make_engine(data.path());
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "CustomGame".to_string(),
                root_path: tmp.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let custom_src = "export const RULES_ENGINE = 'pure-int';\nconsole.log('custom');\n";
        fs::write(tmp.path().join("src/main.ts"), custom_src).unwrap();
        fs::write(
            tmp.path().join("studio.jsonc"),
            r#"{"project_name":"CustomGame","studio_kind":"game","modules":["game"],"target_runtime":"threejs_webgpu"}"#,
        )
        .unwrap();

        let report = engine.migrate_project(&proj.id, true).unwrap();
        assert!(!report.up_to_date);
        assert_eq!(
            fs::read_to_string(tmp.path().join("src/main.ts")).unwrap(),
            custom_src
        );
        let main_item = report
            .items
            .iter()
            .find(|i| i.kind == StudioMigrationItemKind::ThreeJsStarter)
            .unwrap();
        assert_eq!(main_item.action, StudioMigrationAction::LlmMergeRequired);
        assert!(
            main_item
                .guidance
                .as_deref()
                .unwrap()
                .contains("__MEERAI_STUDIO__")
        );
        assert!(!main_item.applied);
    }

    #[test]
    fn director_preliminary_migration_check_injects_once_and_preserves_display() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let engine = make_engine(data.path());
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "DefenceInDepth".to_string(),
                root_path: tmp.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let custom_src = "export const RULES_ENGINE = 'pure-int';\nconsole.log('custom');\n";
        fs::write(tmp.path().join("src/main.ts"), custom_src).unwrap();
        fs::write(
            tmp.path().join("studio.jsonc"),
            r#"{"project_name":"DefenceInDepth","studio_kind":"game","modules":["game"],"target_runtime":"threejs_webgpu"}"#,
        )
        .unwrap();
        fs::write(
            tmp.path().join("package.json"),
            r#"{"name":"untitled-studio-project","private":true,"version":"0.1.0"}"#,
        )
        .unwrap();

        let sid = SessionId::from_raw("sess_director_1");
        let (prompt, display, mark_version) = engine.prepare_director_turn_prompt(
            &proj.id,
            &sid,
            "director",
            "Add a mortar tower",
            None,
        );
        assert!(prompt.contains(&format!(
            "[Studio Migration Check: v1 -> v{CURRENT_STUDIO_SCHEMA_VERSION}]"
        )));
        assert!(prompt.contains("studio_migrate_project"));
        assert!(prompt.contains("llm_merge_required"));
        assert!(prompt.ends_with("\n\nAdd a mortar tower"));
        assert_eq!(display.as_deref(), Some("Add a mortar tower"));
        assert_eq!(mark_version, Some(CURRENT_STUDIO_SCHEMA_VERSION));

        let (specialist_prompt, specialist_display, specialist_mark) = engine
            .prepare_director_turn_prompt(&proj.id, &sid, "artist-3d", "Add a mortar tower", None);
        assert_eq!(specialist_prompt, "Add a mortar tower");
        assert_eq!(specialist_display, None);
        assert_eq!(specialist_mark, None);

        let (empty_prompt, empty_display, empty_mark) =
            engine.prepare_director_turn_prompt(&proj.id, &sid, "director", "", None);
        assert!(empty_prompt.contains("[Studio Migration Check:"));
        assert_eq!(empty_display.as_deref(), Some("Attached context"));
        assert_eq!(empty_mark, Some(CURRENT_STUDIO_SCHEMA_VERSION));

        engine.mark_migration_notified(sid.as_str(), CURRENT_STUDIO_SCHEMA_VERSION);
        let (repeat_prompt, repeat_display, repeat_mark) =
            engine.prepare_director_turn_prompt(&proj.id, &sid, "director", "Continue work", None);
        assert_eq!(repeat_prompt, "Continue work");
        assert_eq!(repeat_display, None);
        assert_eq!(repeat_mark, None);

        let _ = engine.migrate_project(&proj.id, true).unwrap();
        fs::write(
            tmp.path().join("src/main.ts"),
            format!("{custom_src}// __MEERAI_STUDIO__\n"),
        )
        .unwrap();
        let fresh_sid = SessionId::from_raw("sess_director_2");
        let (clean_prompt, clean_display, clean_mark) = engine.prepare_director_turn_prompt(
            &proj.id,
            &fresh_sid,
            "director",
            "Playtest the scene",
            None,
        );
        assert_eq!(clean_prompt, "Playtest the scene");
        assert_eq!(clean_display, None);
        assert_eq!(clean_mark, None);
    }

    #[test]
    fn preserves_customized_project_structure_doc_without_overwriting() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let engine = make_engine(data.path());
        let proj = engine
            .create_project(CreateStudioProjectInput {
                name: "Custom Docs".to_string(),
                root_path: tmp.path().to_path_buf(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Game]),
                target_runtime: None,
                scaffold: true,
            })
            .unwrap();

        let complete_custom = format!("{PROJECT_STRUCTURE_DOC}\n## Custom MCP Server\n\nDetails about tools/mcp/rules.\n");
        let doc_path = tmp.path().join("docs/PROJECT_STRUCTURE.md");
        fs::write(&doc_path, &complete_custom).unwrap();
        let report_complete = engine.migrate_project(&proj.id, true).unwrap();
        assert!(report_complete.up_to_date);
        assert!(
            !report_complete
                .items
                .iter()
                .any(|item| item.kind == StudioMigrationItemKind::ProjectStructureDoc)
        );
        assert_eq!(fs::read_to_string(&doc_path).unwrap(), complete_custom);

        let partial_custom = "# Project Structure\n\n- `studio.jsonc`\n\n## Custom Rules\n\nDo not overwrite.\n";
        fs::write(&doc_path, partial_custom).unwrap();
        let report_partial = engine.migrate_project(&proj.id, true).unwrap();
        assert!(!report_partial.up_to_date);
        let doc_item = report_partial
            .items
            .iter()
            .find(|item| item.kind == StudioMigrationItemKind::ProjectStructureDoc)
            .expect("expected ProjectStructureDoc merge item");
        assert_eq!(doc_item.action, StudioMigrationAction::LlmMergeRequired);
        assert!(!doc_item.applied);
        assert_eq!(fs::read_to_string(&doc_path).unwrap(), partial_custom);
    }
}
