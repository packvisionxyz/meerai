use std::path::Path;

use meerai_core::prompt::{
    CONTENT_INSTRUCTIONS, EXPLORER_INSTRUCTIONS, IMPLEMENTER_INSTRUCTIONS, INTEGRATOR_INSTRUCTIONS,
    ORCHESTRATOR_INSTRUCTIONS, PLANNER_INSTRUCTIONS, REVIEWER_INSTRUCTIONS, SUPPORT_INSTRUCTIONS,
};
use meerai_store::{HubNotifyMode, HubToolProfile, HubWorkspaceIsolation};

use crate::dto::WorkerTemplateDto;

pub const ORCHESTRATOR_PROMPT_FILE: &str = ".meerai/prompts/orchestrator.md";
pub const WORKER_PROMPTS_DIR: &str = ".meerai/prompts/workers";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkerTemplate {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub tool_profile: HubToolProfile,
    pub approval_mode: &'static str,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    pub instructions: &'static str,
}

impl WorkerTemplate {
    pub fn to_dto(self) -> WorkerTemplateDto {
        WorkerTemplateDto {
            id: self.id.to_string(),
            title: self.title.to_string(),
            summary: self.summary.to_string(),
            tool_profile: self.tool_profile,
            approval_mode: self.approval_mode.to_string(),
            workspace_isolation: self.workspace_isolation,
            notify_manager: self.notify_manager,
            instructions: self.instructions.to_string(),
        }
    }
}

pub const DEFAULT_ORCHESTRATOR_INSTRUCTIONS: &str = ORCHESTRATOR_INSTRUCTIONS;

pub const DEFAULT_WORKER_TEMPLATES: [WorkerTemplate; 7] = [
    WorkerTemplate {
        id: "explorer",
        title: "Explorer",
        summary: "Read-only workspace investigation, search, and evidence gathering",
        tool_profile: HubToolProfile::Readonly,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        instructions: EXPLORER_INSTRUCTIONS,
    },
    WorkerTemplate {
        id: "planner",
        title: "Planner",
        summary: "Read-only scoping, architecture, task breakdown, and verification planning",
        tool_profile: HubToolProfile::Readonly,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        instructions: PLANNER_INSTRUCTIONS,
    },
    WorkerTemplate {
        id: "implementer",
        title: "Implementer",
        summary: "Executes approved tasks, edits artifacts, runs verification, or delegates/manages ACP coding agents",
        tool_profile: HubToolProfile::Full,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        instructions: IMPLEMENTER_INSTRUCTIONS,
    },
    WorkerTemplate {
        id: "reviewer",
        title: "Reviewer",
        summary: "Read-only quality, correctness, security, and contract review",
        tool_profile: HubToolProfile::Readonly,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        instructions: REVIEWER_INSTRUCTIONS,
    },
    WorkerTemplate {
        id: "integrator",
        title: "Integrator",
        summary: "Builds tools, connectors, workflows, and MCP integrations for other workers",
        tool_profile: HubToolProfile::Full,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        instructions: INTEGRATOR_INSTRUCTIONS,
    },
    WorkerTemplate {
        id: "support",
        title: "Support",
        summary: "Read-only workspace with approved MCPs and custom tools (no shell or file edits)",
        tool_profile: HubToolProfile::Support,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        instructions: SUPPORT_INSTRUCTIONS,
    },
    WorkerTemplate {
        id: "content",
        title: "Content",
        summary: "Workspace file editing, web research, MCPs, and trusted custom tools (no raw shell)",
        tool_profile: HubToolProfile::Content,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        instructions: CONTENT_INSTRUCTIONS,
    },
];

pub fn default_worker_templates() -> &'static [WorkerTemplate] {
    &DEFAULT_WORKER_TEMPLATES
}

pub const CUSTOM_AGENTS_DIR: &str = ".meerai/agents";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerTypeSpec {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub tool_profile: HubToolProfile,
    pub approval_mode: String,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    pub instructions: String,
    pub builtin: bool,
}

pub fn normalize_worker_type(raw: &str) -> Option<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    let valid = trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !valid || trimmed.starts_with('-') || trimmed.starts_with('_') {
        return None;
    }
    Some(trimmed)
}

pub fn resolve_worker_type_spec(workspace: &Path, raw: &str) -> Option<WorkerTypeSpec> {
    let id = normalize_worker_type(raw)?;
    if let Some(tpl) = find_worker_template(&id) {
        return Some(WorkerTypeSpec {
            id: tpl.id.to_string(),
            title: tpl.title.to_string(),
            summary: tpl.summary.to_string(),
            tool_profile: tpl.tool_profile,
            approval_mode: tpl.approval_mode.to_string(),
            workspace_isolation: tpl.workspace_isolation,
            notify_manager: tpl.notify_manager,
            instructions: compose_worker_instructions(workspace, tpl, None),
            builtin: true,
        });
    }
    let agent_file = workspace.join(CUSTOM_AGENTS_DIR).join(format!("{id}.md"));
    let text = std::fs::read_to_string(&agent_file).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let body = if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end_idx) = rest.find("\n---") {
            let after = &rest[end_idx + 4..];
            after.trim_start_matches(['\r', '\n']).trim()
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    let fm_desc = trimmed.strip_prefix("---").and_then(|rest| {
        let end_idx = rest.find("\n---")?;
        rest[..end_idx].lines().find_map(|line| {
            let value = line.trim().strip_prefix("description:")?.trim();
            let cleaned = value.trim_matches(['"', '\'']).trim();
            (!cleaned.is_empty()).then(|| cleaned.to_string())
        })
    });
    let summary = fm_desc
        .or_else(|| {
            body.lines()
                .find(|line| !line.trim().is_empty())
                .map(|line| line.trim().trim_start_matches('#').trim().to_string())
                .filter(|line| !line.is_empty())
        })
        .unwrap_or_else(|| "Custom workspace worker".to_string());
    Some(WorkerTypeSpec {
        id: id.clone(),
        title: id,
        summary,
        tool_profile: HubToolProfile::Full,
        approval_mode: "ask".to_string(),
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        instructions: if body.is_empty() {
            trimmed.to_string()
        } else {
            body.to_string()
        },
        builtin: false,
    })
}

pub fn list_worker_type_specs(workspace: &Path) -> Vec<WorkerTypeSpec> {
    let mut specs: Vec<WorkerTypeSpec> = DEFAULT_WORKER_TEMPLATES
        .iter()
        .map(|tpl| WorkerTypeSpec {
            id: tpl.id.to_string(),
            title: tpl.title.to_string(),
            summary: tpl.summary.to_string(),
            tool_profile: tpl.tool_profile,
            approval_mode: tpl.approval_mode.to_string(),
            workspace_isolation: tpl.workspace_isolation,
            notify_manager: tpl.notify_manager,
            instructions: compose_worker_instructions(workspace, tpl, None),
            builtin: true,
        })
        .collect();
    let dir = workspace.join(CUSTOM_AGENTS_DIR);
    if let Ok(entries) = std::fs::read_dir(dir) {
        let mut custom_ids = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && let Some(id) = normalize_worker_type(stem)
                && !specs.iter().any(|s| s.id == id)
            {
                custom_ids.push(id);
            }
        }
        custom_ids.sort();
        for id in custom_ids {
            if let Some(spec) = resolve_worker_type_spec(workspace, &id) {
                specs.push(spec);
            }
        }
    }
    specs
}

pub fn find_worker_template(id: &str) -> Option<&'static WorkerTemplate> {
    let needle = id.trim().to_ascii_lowercase();
    DEFAULT_WORKER_TEMPLATES
        .iter()
        .find(|template| template.id == needle)
}

pub fn default_worker_name(workspace: &Path, template_id: &str) -> String {
    let base = workspace
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("workspace");
    format!("{base}-{template_id}")
}

fn read_prompt_file(workspace: &Path, relative: &str) -> Option<String> {
    let text = std::fs::read_to_string(workspace.join(relative)).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn orchestrator_instructions(workspace: &Path) -> String {
    read_prompt_file(workspace, ORCHESTRATOR_PROMPT_FILE)
        .unwrap_or_else(|| DEFAULT_ORCHESTRATOR_INSTRUCTIONS.to_string())
}

pub fn worker_instructions(workspace: &Path, template_id: &str) -> Option<String> {
    let relative = format!("{WORKER_PROMPTS_DIR}/{template_id}.md");
    read_prompt_file(workspace, &relative)
}

pub fn compose_template_instructions(template: &WorkerTemplate, extra: Option<&str>) -> String {
    compose_instructions(template.instructions, extra)
}

pub fn compose_worker_instructions(
    workspace: &Path,
    template: &WorkerTemplate,
    extra: Option<&str>,
) -> String {
    let base = worker_instructions(workspace, template.id)
        .unwrap_or_else(|| template.instructions.to_string());
    compose_instructions(&base, extra)
}

fn compose_instructions(base: &str, extra: Option<&str>) -> String {
    match extra.map(str::trim).filter(|s| !s.is_empty()) {
        Some(extra) => format!("{base}\n\n{extra}"),
        None => base.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_templates_cover_expected_roles_and_safe_defaults() {
        let ids: Vec<&str> = default_worker_templates().iter().map(|t| t.id).collect();
        assert_eq!(
            ids,
            vec![
                "explorer",
                "planner",
                "implementer",
                "reviewer",
                "integrator",
                "support",
                "content",
            ]
        );
        for template in default_worker_templates() {
            assert!(!template.instructions.trim().is_empty());
            assert_ne!(template.approval_mode, "auto");
            if template.tool_profile == HubToolProfile::Readonly {
                assert_eq!(template.approval_mode, "ask");
            }
            if matches!(
                template.id,
                "explorer" | "planner" | "implementer" | "reviewer" | "integrator"
            ) {
                assert_eq!(template.notify_manager, HubNotifyMode::Always);
            } else {
                assert_eq!(template.notify_manager, HubNotifyMode::OnException);
            }
            let caps =
                crate::permissions::default_capabilities_for_template(template.id, "/tmp/tpl-ws");
            assert!(
                !caps.tools.is_empty(),
                "template {} missing default tool capabilities",
                template.id
            );
        }
        assert!(find_worker_template("INTEGRATOR").is_some());
        assert!(find_worker_template("support").is_some());
        assert!(find_worker_template("content").is_some());
        assert!(find_worker_template("unknown").is_none());
    }

    #[test]
    fn orchestrator_default_mentions_delegation_and_escalation() {
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("workspace orchestrator"));
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("specialist workers"));
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("escalate"));
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("workspace brain"));
    }

    #[test]
    fn orchestrator_instructions_prefer_the_workspace_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            orchestrator_instructions(dir.path()),
            DEFAULT_ORCHESTRATOR_INSTRUCTIONS
        );

        std::fs::create_dir_all(dir.path().join(".meerai/prompts")).unwrap();
        std::fs::write(
            dir.path().join(ORCHESTRATOR_PROMPT_FILE),
            "  Custom orchestrator.  \n",
        )
        .unwrap();
        assert_eq!(
            orchestrator_instructions(dir.path()),
            "Custom orchestrator."
        );
    }

    #[test]
    fn blank_workspace_prompt_falls_back_to_the_default() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".meerai/prompts")).unwrap();
        std::fs::write(dir.path().join(ORCHESTRATOR_PROMPT_FILE), "   \n\n").unwrap();
        assert_eq!(
            orchestrator_instructions(dir.path()),
            DEFAULT_ORCHESTRATOR_INSTRUCTIONS
        );
    }

    #[test]
    fn worker_instructions_prefer_the_workspace_file() {
        let dir = tempfile::tempdir().unwrap();
        let template = find_worker_template("reviewer").unwrap();
        assert_eq!(
            compose_worker_instructions(dir.path(), template, None),
            template.instructions
        );

        std::fs::create_dir_all(dir.path().join(WORKER_PROMPTS_DIR)).unwrap();
        std::fs::write(
            dir.path().join(WORKER_PROMPTS_DIR).join("reviewer.md"),
            "Custom reviewer.",
        )
        .unwrap();
        assert_eq!(
            compose_worker_instructions(dir.path(), template, None),
            "Custom reviewer."
        );
        assert_eq!(
            compose_worker_instructions(dir.path(), template, Some("Extra.")),
            "Custom reviewer.\n\nExtra."
        );
    }

    #[test]
    fn compose_template_instructions_preserves_or_appends_extra() {
        let tpl = find_worker_template("integrator").unwrap();
        assert_eq!(compose_template_instructions(tpl, None), tpl.instructions);
        assert_eq!(
            compose_template_instructions(tpl, Some("   ")),
            tpl.instructions
        );
        let merged = compose_template_instructions(tpl, Some("Wire GitHub MCP server."));
        assert!(merged.starts_with(tpl.instructions));
        assert!(merged.ends_with("Wire GitHub MCP server."));
    }
}
