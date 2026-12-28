use std::fs;
use std::path::{Path, PathBuf};

use meerai_studio_core::kernel::{
    CURRENT_STUDIO_SCHEMA_VERSION, STUDIO_AGENTS_MD_REL_PATH, STUDIO_MANIFEST_REL_PATH,
    STUDIO_PROMPTS_DIR, STUDIO_RENDERS_DIR, STUDIO_ROLES_DIR, render_manifest_jsonc,
};
use serde::{Deserialize, Serialize};

use crate::commit::StudioCommitType;
use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::scaffold::{
    PROJECT_STRUCTURE_DOC, THREEJS_MAIN_TS, THREEJS_TSCONFIG_JSON, THREEJS_VITE_CONFIG_TS,
    find_starter_template, render_workers_guide, render_workspace_agents_md, safe_package_name,
    write_file_atomic,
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
    AgentsDoc,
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
    doc.lines().any(|line| line.trim_start().starts_with("## "))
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
        let mut write_agents_doc = false;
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

        let agents_path = root.join(STUDIO_AGENTS_MD_REL_PATH);
        let current_agents = fs::read_to_string(&agents_path).unwrap_or_default();
        if !agents_path.is_file() || current_agents.trim().is_empty() {
            write_agents_doc = true;
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::AgentsDoc,
                action: StudioMigrationAction::AutoApply,
                rel_path: STUDIO_AGENTS_MD_REL_PATH.to_string(),
                summary: "Create AGENTS.md for standalone Agent mode and Studio workers."
                    .to_string(),
                guidance: None,
                applied: false,
            });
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
        if manifest.target_runtime.as_deref() == Some("ts_threejs") && !tsconfig_path.is_file() {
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
        if manifest.target_runtime.as_deref() == Some("ts_threejs") && !vite_config_path.is_file() {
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
        if manifest.target_runtime.as_deref() == Some("ts_threejs")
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
            if write_agents_doc {
                let starter = manifest
                    .target_runtime
                    .as_deref()
                    .and_then(find_starter_template);
                let agents_md = render_workspace_agents_md(&manifest, starter);
                write_file_atomic(&root.join(STUDIO_AGENTS_MD_REL_PATH), agents_md.as_bytes())?;
                migrated_paths.push(STUDIO_AGENTS_MD_REL_PATH.to_string());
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
