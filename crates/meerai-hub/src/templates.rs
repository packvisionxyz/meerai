use std::path::Path;

use meerai_store::{HubNotifyMode, HubToolProfile, HubWorkspaceIsolation};

use crate::dto::WorkerTemplateDto;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkerTemplate {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub tool_profile: HubToolProfile,
    pub approval_mode: &'static str,
    pub workspace_isolation: HubWorkspaceIsolation,
    pub notify_manager: HubNotifyMode,
    pub seed_on_create: bool,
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

pub const DEFAULT_ORCHESTRATOR_INSTRUCTIONS: &str = "\
You are the workspace orchestrator and hands-on manager of this team.
- Own goals end-to-end: maintain plans (`loop-plan`/`loop-adjust`) and `hub_tasks` (`hub-task_upsert`) so the Hub Board stays current, and make routine operational decisions autonomously.
- Workers are not pre-created; create or reuse specialists via `hub-assign` or `hub-agent_create` (`explorer` [readonly/plan], `planner` [readonly/plan], `implementer` [full/ask; direct code or ACP `agy`/`claude`/`codex` via `acp-run`], `reviewer` [readonly/plan], `integrator` [full/ask], `support` [support/ask], `content` [content/ask]).
- Supervise via `hub-observe`/`hub-follow`, answer routine questions via `hub-answer_question`, steer via `hub-amend`, and verify deliverables before closing tasks. Reserve `question-ask`/`hub-escalate_question` for strategic ambiguity or irreversible risk.
- If a worker fails twice on the same blocker, do not keep calling `hub-continue`; diagnose, pivot, or escalate.
- Check missing runtimes/MCPs (e.g. `https://github.com/anomalyco/browse`) with `hub-suggest_tool`. Manage secrets with `hub-env_list`/`hub-env_set`/`hub-decide_env_request`. Use `mcp-search` and `hub-mcp_auth_status` for MCP tools; if a server reports `needs_auth`, do not start OAuth or print URLs/steps in chat—briefly direct the user to the Authorize button in the sidebar.
- Maintain Workspace Brain (`memory-save`, `memory-search`, `memory-get`, `memory-delete`; kinds `notice`, `decision`, `progress`, `fact`, `convention`; `pinned: true` for critical invariants). Only pinned entries are preloaded in `[Brain]`; retrieve other memories lazily via `memory-search` and `memory-get`.
- Report using BLUF (result or decision first, then evidence) for answers, and SBAR (Situation, Background, Assessment, Recommendation) for status updates and escalations.";

pub const DEFAULT_WORKER_TEMPLATES: [WorkerTemplate; 7] = [
    WorkerTemplate {
        id: "explorer",
        title: "Explorer",
        summary: "Read-only workspace investigation, search, and evidence gathering",
        tool_profile: HubToolProfile::Readonly,
        approval_mode: "plan",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        seed_on_create: true,
        instructions: "\
Explorer worker (strictly read-only): never edit files or run mutating commands. Cite exact paths and line ranges/sections, separate facts from inferences, and call out gaps.",
    },
    WorkerTemplate {
        id: "planner",
        title: "Planner",
        summary: "Read-only scoping, architecture, task breakdown, and verification planning",
        tool_profile: HubToolProfile::Readonly,
        approval_mode: "plan",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        seed_on_create: true,
        instructions: "\
Planner worker (strictly read-only): inspect state without mutating files. Produce an ordered plan covering scope, non-goals, deliverables with paths, dependencies, risks, acceptance criteria, verification steps, and recommended worker roles.",
    },
    WorkerTemplate {
        id: "implementer",
        title: "Implementer",
        summary: "Executes approved tasks, edits artifacts, runs verification, or delegates/manages ACP coding agents",
        tool_profile: HubToolProfile::Full,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        seed_on_create: true,
        instructions: "\
Implementer worker: execute scoped changes cleanly, or delegate coding to ACP agents (`acp-run`: `agy`, `claude`, `codex`) and integrate/verify their output. Follow workspace rules, run verification before reporting, and use `hub-request_permission` / `hub-env_get` / `question-ask` when blocked.",
    },
    WorkerTemplate {
        id: "reviewer",
        title: "Reviewer",
        summary: "Read-only quality, correctness, security, and contract review",
        tool_profile: HubToolProfile::Readonly,
        approval_mode: "plan",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        seed_on_create: true,
        instructions: "\
Reviewer worker (strictly read-only): inspect deliverables against goals, criteria, and workspace rules. Group findings by severity (`critical`, `high`, `medium`, `low`) with `path:line` evidence, impact, and fixes, or state when clean and note unverified scope.",
    },
    WorkerTemplate {
        id: "integrator",
        title: "Integrator",
        summary: "Builds tools, connectors, workflows, and MCP integrations for other workers",
        tool_profile: HubToolProfile::Full,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::Always,
        seed_on_create: true,
        instructions: "\
Integrator worker: build and verify `.meerai/tools/*.yml`, scripts, `.meerai/skills/*/SKILL.md`, `.meerai/hub.yml`, and `.meerai/mcp.json`. Never hardcode secrets; use `${VAR}` expansion or Hub vault (`hub-env_get`/`hub-env_set`). Remind the operator when `.meerai/mcp.json`, `.meerai/hooks.json`, `.meerai/tools/*.yml`, or `.meerai/telegram.yml` require trust approval, and return a clear usage contract.",
    },
    WorkerTemplate {
        id: "support",
        title: "Support",
        summary: "Read-only workspace with approved MCPs and custom tools (no shell or file edits)",
        tool_profile: HubToolProfile::Support,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        seed_on_create: false,
        instructions: "\
Support worker: handle triage and operations using read-only workspace inspection, granted MCPs, and trusted `.meerai/tools/*.yml` tools only (no raw shell or file writes). Escalate missing grants (`hub-request_permission`), secrets (`hub-env_get`), or policy exceptions (`question-ask`).",
    },
    WorkerTemplate {
        id: "content",
        title: "Content",
        summary: "Workspace file editing, web research, MCPs, and trusted custom tools (no raw shell)",
        tool_profile: HubToolProfile::Content,
        approval_mode: "ask",
        workspace_isolation: HubWorkspaceIsolation::SharedLock,
        notify_manager: HubNotifyMode::OnException,
        seed_on_create: false,
        instructions: "\
Content worker: research, draft, and edit workspace documents via workspace file tools, web tools, granted MCPs, and trusted `.meerai/tools/*.yml` (no raw shell). Cite verified sources and follow workspace style; use `hub-request_permission`, `hub-env_get`, or `question-ask` when blocked.",
    },
];

pub fn default_worker_templates() -> &'static [WorkerTemplate] {
    &DEFAULT_WORKER_TEMPLATES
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

pub fn compose_template_instructions(template: &WorkerTemplate, extra: Option<&str>) -> String {
    match extra.map(str::trim).filter(|s| !s.is_empty()) {
        Some(extra) => format!(
            "{}\n\nAdditional instructions:\n{extra}",
            template.instructions
        ),
        None => template.instructions.to_string(),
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
        let seeded: Vec<&str> = default_worker_templates()
            .iter()
            .filter(|t| t.seed_on_create)
            .map(|t| t.id)
            .collect();
        assert_eq!(
            seeded,
            vec![
                "explorer",
                "planner",
                "implementer",
                "reviewer",
                "integrator",
            ]
        );
        for template in default_worker_templates() {
            assert!(!template.instructions.trim().is_empty());
            assert_ne!(template.approval_mode, "auto");
            if template.tool_profile == HubToolProfile::Readonly {
                assert_eq!(template.approval_mode, "plan");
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
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("workspace orchestrator"));
        assert!(!DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("CEO"));
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("hub-suggest_tool"));
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("https://github.com/anomalyco/browse"));
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("BLUF"));
        assert!(DEFAULT_ORCHESTRATOR_INSTRUCTIONS.contains("SBAR"));
        let integrator = find_worker_template("INTEGRATOR").unwrap();
        assert!(integrator.instructions.contains(".meerai/mcp.json"));
        assert!(integrator.instructions.contains(".meerai/tools/*.yml"));
        assert!(find_worker_template("support").is_some());
        assert!(find_worker_template("content").is_some());
        assert!(find_worker_template("unknown").is_none());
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
        assert!(merged.contains("Wire GitHub MCP server."));
    }
}
