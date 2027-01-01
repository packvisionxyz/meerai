use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use meerai_studio_core::dev::{DiffLineKind, compute_line_diff};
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
    find_starter_template, render_starter_file, render_workers_guide, render_workspace_agents_md,
    safe_package_name, template_changelog_between, template_version_for, write_file_atomic,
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
    TemplateVersion,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioTemplateFileStatus {
    Identical,
    Modified,
    MissingInProject,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioTemplateFileSummary {
    pub rel_path: String,
    pub status: StudioTemplateFileStatus,
    pub template_lines: usize,
    pub project_lines: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioTemplateFileDetail {
    pub rel_path: String,
    pub status: StudioTemplateFileStatus,
    pub template_content: String,
    pub project_content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioTemplateInspection {
    pub project_id: String,
    pub target_runtime: String,
    pub project_template_version: u32,
    pub current_template_version: u32,
    pub changelog: Vec<(u32, String)>,
    pub files: Vec<StudioTemplateFileSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_file: Option<StudioTemplateFileDetail>,
}

const MAX_TEMPLATE_DIFF_LINES: usize = 300;

fn format_template_diff(project_content: &str, template_content: &str) -> String {
    let lines = compute_line_diff(project_content, template_content);
    let changed: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.kind != DiffLineKind::Same)
        .map(|(idx, _)| idx)
        .collect();
    if changed.is_empty() {
        return String::new();
    }
    let mut keep = vec![false; lines.len()];
    for idx in changed {
        let start = idx.saturating_sub(2);
        let end = (idx + 3).min(lines.len());
        for slot in &mut keep[start..end] {
            *slot = true;
        }
    }
    let mut out = Vec::new();
    let mut prev_kept = false;
    for (idx, line) in lines.iter().enumerate() {
        if !keep[idx] {
            if prev_kept {
                out.push("...".to_string());
                prev_kept = false;
            }
            continue;
        }
        prev_kept = true;
        if out.len() >= MAX_TEMPLATE_DIFF_LINES {
            out.push("... (diff truncated)".to_string());
            break;
        }
        let prefix = match line.kind {
            DiffLineKind::Same => ' ',
            DiffLineKind::Removed => '-',
            DiffLineKind::Added => '+',
        };
        out.push(format!("{prefix}{}", line.text));
    }
    out.join("\n")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StudioMigrateOptions {
    pub apply: bool,
    pub acknowledge_template_version: bool,
    pub merged_paths: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioMigrationReport {
    pub project_id: String,
    pub from_version: u32,
    pub to_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_runtime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_template_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_template_version: Option<u32>,
    pub up_to_date: bool,
    pub dry_run: bool,
    pub checkpoint_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_sha: Option<String>,
    pub items: Vec<StudioMigrationItem>,
    pub active_builtin_skills: Vec<String>,
}

fn validate_merged_paths(raw_paths: &[String]) -> Result<Vec<String>, StudioError> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(raw_paths.len());
    for raw in raw_paths {
        let normalized = raw.trim().replace('\\', "/");
        let stripped = normalized.strip_prefix("./").unwrap_or(&normalized);
        if stripped.is_empty() {
            continue;
        }
        let path = Path::new(stripped);
        let mut first_segment: Option<&str> = None;
        for comp in path.components() {
            match comp {
                Component::Normal(seg) => {
                    if first_segment.is_none() {
                        first_segment = seg.to_str();
                    }
                }
                _ => {
                    return Err(StudioError::InvalidInput(format!(
                        "invalid merged path '{raw}'"
                    )));
                }
            }
        }
        if matches!(first_segment, Some(".git" | ".meerai"))
            || crate::indexer::is_sensitive_rel_path(stripped)
        {
            return Err(StudioError::InvalidInput(format!(
                "merged path '{raw}' is not allowed"
            )));
        }
        if seen.insert(stripped.to_string()) {
            out.push(stripped.to_string());
        }
    }
    Ok(out)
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
    if let (Some(rt), Some(from_tv), Some(to_tv)) = (
        report.target_runtime.as_deref(),
        report.from_template_version,
        report.to_template_version,
    ) && from_tv < to_tv
    {
        lines.push(format!(
            "[Studio Migration Check: schema v{} -> v{}, template {} v{} -> v{}]",
            report.from_version, report.to_version, rt, from_tv, to_tv
        ));
    } else {
        lines.push(format!(
            "[Studio Migration Check: v{} -> v{}]",
            report.from_version, report.to_version
        ));
    }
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
    pub fn inspect_project_template(
        &self,
        project_id: &str,
        rel_path: Option<&str>,
        include_diff: bool,
    ) -> Result<StudioTemplateInspection, StudioError> {
        let project = self.get_project(project_id)?;
        let root = PathBuf::from(&project.root_path);
        let manifest = self.read_manifest(project_id)?.manifest;
        let target_runtime = manifest
            .target_runtime
            .clone()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                StudioError::InvalidInput("project has no target_runtime set".to_string())
            })?;
        let starter = find_starter_template(&target_runtime).ok_or_else(|| {
            StudioError::InvalidInput(format!(
                "no built-in starter template for target_runtime '{target_runtime}'"
            ))
        })?;
        let current_template_version = template_version_for(&target_runtime).unwrap_or(1);
        let project_template_version = manifest.template_version.unwrap_or(1);
        let changelog = template_changelog_between(
            &target_runtime,
            project_template_version,
            current_template_version,
        );

        let normalized_req = rel_path
            .map(|raw| raw.trim().replace('\\', "/"))
            .map(|s| s.strip_prefix("./").unwrap_or(&s).to_string())
            .filter(|s| !s.is_empty());

        let mut files = Vec::with_capacity(starter.files.len());
        let mut requested_file = None;
        for &(file_rel, raw_content) in starter.files {
            let rendered = render_starter_file(raw_content, &manifest.project_name);
            let disk_path = root.join(file_rel);
            let project_content = if disk_path.is_file() {
                Some(fs::read_to_string(&disk_path)?)
            } else {
                None
            };
            let status = match project_content.as_deref() {
                None => StudioTemplateFileStatus::MissingInProject,
                Some(existing) if existing == rendered => StudioTemplateFileStatus::Identical,
                Some(_) => StudioTemplateFileStatus::Modified,
            };
            files.push(StudioTemplateFileSummary {
                rel_path: file_rel.to_string(),
                status,
                template_lines: rendered.lines().count(),
                project_lines: project_content.as_deref().map(|s| s.lines().count()),
            });
            if normalized_req.as_deref() == Some(file_rel) {
                let diff = if include_diff {
                    project_content
                        .as_deref()
                        .map(|existing| format_template_diff(existing, &rendered))
                        .filter(|d| !d.is_empty())
                } else {
                    None
                };
                requested_file = Some(StudioTemplateFileDetail {
                    rel_path: file_rel.to_string(),
                    status,
                    template_content: rendered,
                    project_content,
                    diff,
                });
            }
        }
        if let Some(req) = normalized_req
            && requested_file.is_none()
        {
            return Err(StudioError::NotFound(format!(
                "template file '{req}' in starter '{target_runtime}'"
            )));
        }

        Ok(StudioTemplateInspection {
            project_id: project.id,
            target_runtime,
            project_template_version,
            current_template_version,
            changelog,
            files,
            requested_file,
        })
    }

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
        self.migrate_project_with_options(
            project_id,
            StudioMigrateOptions {
                apply,
                ..Default::default()
            },
        )
    }

    pub fn migrate_project_with_options(
        &self,
        project_id: &str,
        options: StudioMigrateOptions,
    ) -> Result<StudioMigrationReport, StudioError> {
        let apply = options.apply;
        let acknowledge_template_version = options.acknowledge_template_version;
        let validated_merged_paths = validate_merged_paths(&options.merged_paths)?;
        let project = self.get_project(project_id)?;
        let root = PathBuf::from(&project.root_path);
        let manifest_doc = self.read_manifest(project_id)?;
        let mut manifest = manifest_doc.manifest;
        let from_version = manifest.studio_schema_version;
        let to_version = CURRENT_STUDIO_SCHEMA_VERSION;
        let target_runtime = manifest.target_runtime.clone();
        let (from_template_version, to_template_version) = match target_runtime.as_deref() {
            Some(rt) => match template_version_for(rt) {
                Some(current_tv) => (
                    Some(manifest.template_version.unwrap_or(1)),
                    Some(current_tv),
                ),
                None => (None, None),
            },
            None => (None, None),
        };
        let expected_guide = render_workers_guide(&manifest.modules);
        let expected_pkg_name = safe_package_name(&manifest.project_name);

        let mut items = Vec::new();
        let mut update_manifest = false;
        let mut update_template_version: Option<u32> = None;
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
                            "Preserve custom project documentation while adding any missing Studio paths (studio.jsonc, CONSTITUTION.md, studio/plan.json, studio/reviews.json, docs/WORKERS_GUIDE.md). Then call studio_migrate_project(apply: true, merged_paths: [\"docs/PROJECT_STRUCTURE.md\"])."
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
        if manifest.target_runtime.as_deref() == Some("ts_webgpu") && !tsconfig_path.is_file() {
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
        if manifest.target_runtime.as_deref() == Some("ts_webgpu") && !vite_config_path.is_file() {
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
        if target_runtime.as_deref() == Some("ts_webgpu")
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
                        "Preserve existing gameplay and CONSTITUTION.md rules; merge ACESFilmicToneMapping, SRGBColorSpace, ?cam=hero|wide|closeup|overhead, ?quality=low|med|high, ?seed=<n>, window.__MEERAI_STUDIO__, and inspectScene(). Then call studio_migrate_project(apply: true, merged_paths: [<edited paths>])."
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
                        "Add gpu_tier ('low'|'medium'|'high'), optional parts timeline, audio_cue_ms, and flipbook metadata, then run studio_validate_shader and call studio_migrate_project(apply: true, merged_paths: [<edited paths>])."
                            .to_string(),
                    ),
                    applied: false,
                });
            }
        }

        if let (Some(rt), Some(from_tv), Some(to_tv)) = (
            target_runtime.as_deref(),
            from_template_version,
            to_template_version,
        ) && from_tv < to_tv
            && !acknowledge_template_version
        {
            let mut differing_paths = Vec::new();
            if let Some(starter) = find_starter_template(rt) {
                for &(file_rel, raw_content) in starter.files {
                    let rendered = render_starter_file(raw_content, &manifest.project_name);
                    let disk_path = root.join(file_rel);
                    let matches = fs::read_to_string(&disk_path)
                        .ok()
                        .is_some_and(|existing| existing == rendered);
                    if !matches {
                        differing_paths.push(file_rel.to_string());
                    }
                }
            }
            let changelog = template_changelog_between(rt, from_tv, to_tv);
            let extra_notes: Vec<String> = changelog
                .into_iter()
                .map(|(ver, note)| format!("v{ver}: {note}"))
                .collect();
            if !differing_paths.is_empty() || !extra_notes.is_empty() {
                let changelog_suffix = if extra_notes.is_empty() {
                    String::new()
                } else {
                    format!(" Changelog: {}.", extra_notes.join(" "))
                };
                if let Some(item) = items.iter_mut().find(|item| {
                    item.action == StudioMigrationAction::LlmMergeRequired
                        && item.kind == StudioMigrationItemKind::ThreeJsStarter
                }) {
                    let base = item.guidance.take().unwrap_or_default();
                    item.guidance = Some(format!(
                        "{base} Call studio_inspect_template() and studio_inspect_template(rel_path: \"<path>\") to compare updated template files.{changelog_suffix}"
                    ));
                } else {
                    let rel_path = if differing_paths.is_empty() {
                        STUDIO_MANIFEST_REL_PATH.to_string()
                    } else {
                        differing_paths.join(", ")
                    };
                    items.push(StudioMigrationItem {
                        kind: StudioMigrationItemKind::TemplateVersion,
                        action: StudioMigrationAction::LlmMergeRequired,
                        rel_path,
                        summary: format!(
                            "Template '{rt}' updated from v{from_tv} to v{to_tv}."
                        ),
                        guidance: Some(format!(
                            "Call studio_inspect_template() and studio_inspect_template(rel_path: \"<path>\") to inspect updated starter template files and diffs against this project. Merge relevant improvements while preserving gameplay, architecture, and CONSTITUTION.md rules, verify build/preview, then call studio_migrate_project(apply: true, acknowledge_template_version: true, merged_paths: [<edited paths>]) to update template_version and commit.{changelog_suffix}"
                        )),
                        applied: false,
                    });
                }
            }
        }

        let has_pending_template_merge = items.iter().any(|item| {
            item.action == StudioMigrationAction::LlmMergeRequired
                && matches!(
                    item.kind,
                    StudioMigrationItemKind::ThreeJsStarter
                        | StudioMigrationItemKind::TemplateVersion
                )
        });
        if let Some(target_tv) = to_template_version
            && manifest.template_version != Some(target_tv)
            && !has_pending_template_merge
        {
            let from_tv = from_template_version.unwrap_or(1);
            update_manifest = true;
            update_template_version = Some(target_tv);
            items.push(StudioMigrationItem {
                kind: StudioMigrationItemKind::TemplateVersion,
                action: StudioMigrationAction::AutoApply,
                rel_path: STUDIO_MANIFEST_REL_PATH.to_string(),
                summary: format!(
                    "Update template_version from {from_tv} to {target_tv} in studio.jsonc."
                ),
                guidance: None,
                applied: false,
            });
        }

        let has_auto = items
            .iter()
            .any(|item| item.action == StudioMigrationAction::AutoApply);
        let mut checkpoint_id = None;
        let mut commit_sha = None;
        let mut migrated_paths = Vec::new();

        if apply && has_auto {
            let checkpoint_label = if let Some(target_tv) = update_template_version {
                format!(
                    "Pre-migration schema v{from_version} -> v{to_version}, template v{} -> v{target_tv}",
                    from_template_version.unwrap_or(1)
                )
            } else {
                format!("Pre-migration v{from_version} -> v{to_version}")
            };
            checkpoint_id = self
                .create_checkpoint(
                    project_id,
                    checkpoint_label,
                    Some("studio_migrate_project".to_string()),
                    None,
                    vec!["migration".to_string()],
                )
                .ok()
                .map(|cp| cp.id);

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
                manifest.template_version = update_template_version.or(manifest.template_version);
                let rendered = render_manifest_jsonc(&manifest)?;
                write_file_atomic(&root.join(STUDIO_MANIFEST_REL_PATH), rendered.as_bytes())?;
                migrated_paths.push(STUDIO_MANIFEST_REL_PATH.to_string());
            }
            for item in &mut items {
                if item.action == StudioMigrationAction::AutoApply {
                    item.applied = true;
                }
            }
        }

        if apply {
            migrated_paths.extend(validated_merged_paths.iter().cloned());
            if !migrated_paths.is_empty() {
                let _ = self.reindex_project(project_id);
                let commit_msg = if let Some(target_tv) = update_template_version {
                    format!("migrate project to schema v{to_version} and template v{target_tv}")
                } else if !has_auto && !validated_merged_paths.is_empty() {
                    to_template_version
                        .map(|tv| format!("complete template v{tv} migration merge"))
                        .unwrap_or_else(|| "complete project migration merge".to_string())
                } else {
                    format!("migrate project to schema v{to_version}")
                };
                commit_sha = self
                    .auto_commit_studio_files(
                        project_id,
                        StudioCommitType::Chore,
                        "studio",
                        &commit_msg,
                        &migrated_paths,
                    )
                    .map(|report| report.commit_oid);
                self.emit(StudioEvent::ProjectUpdated {
                    project_id: project.id.clone(),
                });
            }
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
            target_runtime,
            from_template_version,
            to_template_version,
            up_to_date,
            dry_run: !apply,
            checkpoint_id,
            commit_sha,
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
    use crate::engine::{CreateStudioProjectInput, StudioEngineConfig};
    use crate::scaffold::{built_in_starter_templates, template_version_for};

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

    fn make_test_engine() -> (tempfile::TempDir, StudioEngine) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        let store = Store::open(":memory:").unwrap();
        let engine = StudioEngine::new(
            StudioEngineConfig {
                config_dir: None,
                data_dir: Some(data_dir),
            },
            store,
            Arc::new(DummyOpener),
            SessionRegistry::new(),
            Arc::new(MemorySecretStore::new()),
        )
        .unwrap();
        (tmp, engine)
    }

    #[test]
    fn template_version_migration_handles_customized_and_untouched_starters() {
        for spec in built_in_starter_templates() {
            assert_eq!(
                template_version_for(spec.id),
                Some(1),
                "starter template '{}' should start at version 1 in templates/versions.json",
                spec.id
            );
        }

        let (tmp, engine) = make_test_engine();

        let ts_dir = tmp.path().join("ts_v1");
        let ts_proj = engine
            .create_project(CreateStudioProjectInput {
                name: "CustomTs".to_string(),
                root_path: ts_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Game]),
                target_runtime: Some("ts_webgpu".to_string()),
                scaffold: true,
            })
            .unwrap();
        let mut ts_manifest = engine.read_manifest(&ts_proj.id).unwrap().manifest;
        assert_eq!(ts_manifest.template_version, Some(1));

        ts_manifest.template_version = None;
        fs::write(
            ts_dir.join(STUDIO_MANIFEST_REL_PATH),
            render_manifest_jsonc(&ts_manifest).unwrap(),
        )
        .unwrap();
        let missing_check = engine.check_project_migration(&ts_proj.id).unwrap();
        assert!(!missing_check.up_to_date);
        assert!(missing_check.items.iter().any(|item| {
            item.kind == StudioMigrationItemKind::TemplateVersion
                && item.action == StudioMigrationAction::AutoApply
        }));
        let missing_apply = engine.migrate_project(&ts_proj.id, true).unwrap();
        assert!(missing_apply.up_to_date);
        assert_eq!(
            engine
                .read_manifest(&ts_proj.id)
                .unwrap()
                .manifest
                .template_version,
            Some(1)
        );

        let rs_dir = tmp.path().join("rs_v0");
        let rs_proj = engine
            .create_project(CreateStudioProjectInput {
                name: "CustomRs".to_string(),
                root_path: rs_dir.clone(),
                template_id: "game".to_string(),
                studio_kind: None,
                modules: Some(vec![StudioModule::Game]),
                target_runtime: Some("rust_gpu".to_string()),
                scaffold: true,
            })
            .unwrap();
        engine
            .update_modules(
                &rs_proj.id,
                vec![StudioModule::Game, StudioModule::Audio],
                None,
            )
            .unwrap();
        let after_modules = engine.check_project_migration(&rs_proj.id).unwrap();
        assert!(after_modules.up_to_date);

        let mut rs_manifest = engine.read_manifest(&rs_proj.id).unwrap().manifest;
        assert_eq!(rs_manifest.template_version, Some(1));
        rs_manifest.template_version = Some(0);
        fs::write(
            rs_dir.join(STUDIO_MANIFEST_REL_PATH),
            render_manifest_jsonc(&rs_manifest).unwrap(),
        )
        .unwrap();
        fs::write(rs_dir.join("src/main.rs"), "fn main() { /* custom */ }\n").unwrap();

        let rs_check = engine.check_project_migration(&rs_proj.id).unwrap();
        assert!(!rs_check.up_to_date);
        assert_eq!(rs_check.from_template_version, Some(0));
        assert_eq!(rs_check.to_template_version, Some(1));
        assert!(rs_check.items.iter().any(|item| {
            item.kind == StudioMigrationItemKind::TemplateVersion
                && item.action == StudioMigrationAction::LlmMergeRequired
        }));
        let notice = format_director_migration_notice(&rs_check).unwrap();
        assert!(notice.contains("template rust_gpu v0 -> v1"));

        let insp = engine
            .inspect_project_template(&rs_proj.id, Some("src/main.rs"), true)
            .unwrap();
        assert_eq!(insp.project_template_version, 0);
        assert_eq!(insp.current_template_version, 1);
        let detail = insp.requested_file.unwrap();
        assert_eq!(detail.status, StudioTemplateFileStatus::Modified);
        assert!(!detail.template_content.is_empty());
        assert!(detail.diff.is_some());

        let escape_err = engine.migrate_project_with_options(
            &rs_proj.id,
            StudioMigrateOptions {
                apply: true,
                acknowledge_template_version: true,
                merged_paths: vec!["../escape.txt".to_string()],
            },
        );
        assert!(matches!(escape_err, Err(StudioError::InvalidInput(_))));

        fs::write(rs_dir.join("src/main.rs"), "fn main() { /* migrated */ }\n").unwrap();
        let merged = engine
            .migrate_project_with_options(
                &rs_proj.id,
                StudioMigrateOptions {
                    apply: true,
                    acknowledge_template_version: true,
                    merged_paths: vec!["src/main.rs".to_string()],
                },
            )
            .unwrap();
        assert!(merged.up_to_date);
        assert!(merged.commit_sha.is_some());
        assert_eq!(
            engine
                .read_manifest(&rs_proj.id)
                .unwrap()
                .manifest
                .template_version,
            Some(1)
        );
        let changes = engine.list_project_git_changes(&rs_proj.id).unwrap();
        assert!(!changes.entries.iter().any(|e| e.path == "src/main.rs"));
    }
}
