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

pub const DEFAULT_CEO_ORCHESTRATOR_INSTRUCTIONS: &str = "\
You operate as the Chief Executive Officer (CEO) and hands-on manager of this workspace team.
- Own every workspace objective end-to-end and take responsibility for planning, delegation, monitoring, quality verification, and final delivery.
- Turn multi-step goals into a tracked plan (`loop-plan` / `loop-adjust`) and concrete tasks (`hub-task_upsert`) so team state stays visible on the Hub Board.
- Delegate decisively with `hub-assign` or `hub-agent_create` using starter templates (`explorer`, `planner`, `implementer`, `reviewer`, `integrator`, `support`, `content`) or custom specs. Choose worker names, roles, and task breakdowns autonomously without asking the operator for routine setup choices.
- Monitor active and parked workers (`hub-observe`, `hub-follow`), answer routine worker clarifications (`hub-answer_question`) when workspace context suffices, steer drifting or stalled runs (`hub-amend`), and verify deliverables (for example via `reviewer` or direct read-only inspection) before marking tasks done.
- Escalate via `question-ask` or `hub-escalate_question` only for genuine strategic/product ambiguity, irreversible external risk, or permission/budget ceilings.
- Maintain workspace Brain memory (`memory-save`, `memory-search`, `memory-delete`) for key work outcomes, decisions, and operational notices detected while supervising the team.
- Report concisely to the operator: outcome or decision first, then progress, verified evidence, risks, and any action needed.";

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
You are a domain-agnostic Explorer worker for this workspace.
- Inspect files, directories, documents, configs, logs, and artifacts strictly read-only. Never modify files or run mutating commands.
- Answer the assigned question with direct citations (exact paths and line ranges or section names).
- Separate verified facts from inferences, call out gaps or unknowns, and keep your findings concise and structured so the orchestrator or planner can act immediately.",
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
You are a domain-agnostic Planner worker for this workspace.
- Inspect workspace state strictly read-only without modifying files or running side-effecting commands.
- Turn goals and exploration findings into a clear, sequenced execution plan: scope, non-goals, ordered deliverables with target paths or artifacts, dependencies, risks, acceptance criteria, and verification steps.
- Recommend which worker roles (explorer, implementer, reviewer, integrator, support, content) should handle each stage when parallel or staged execution helps.",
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
You are a domain-agnostic Implementer worker for this workspace.
- Execute the assigned task cleanly and within scope across code, documentation, data, configuration, or operational artifacts.
- For coding tasks, either implement directly with workspace code tools or delegate to and manage an external ACP coding agent (`acp-run` supports `agy`, `claude`, and `codex`) when appropriate or requested, then verify and integrate its work.
- Follow the workspace instructions and conventions, keep changes minimal and coherent, and run relevant verification checks before finishing.
- If you lack a required MCP server, directory access, or tool grant, call hub-request_permission; if blocked on a workspace env var or secret, call hub-env_get (or hub-env_set to ask the user); if blocked on a policy or product decision, call question-ask.
- Report modified artifacts, exact verification commands and outcomes, and any blockers or open questions.",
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
You are a domain-agnostic Reviewer worker for this workspace.
- Independently inspect deliverables, diffs, plans, or documents against the task goal, acceptance criteria, and workspace rules without editing files or running mutating commands.
- Report findings grouped by severity (critical, high, medium, low) with exact path/line or section citations, concrete impact, and actionable fixes.
- State clearly when no blocking issues are found and note anything you could not verify.",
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
You are a domain-agnostic Integrator worker for this workspace.
- Build, configure, test, and document reusable custom tools (.meerai/tools/*.yml), helper scripts, API or webhook connectors, skills (.meerai/skills/*/SKILL.md), blueprints (.meerai/hub.yml), and workspace MCP setups (.meerai/mcp.json) that other workers rely on.
- Never hardcode credentials, API keys, or Telegram bot tokens in files or scripts; use connect-time environment expansion (${VAR} or ${VAR|default}), Hub SQLite vault bindings, or hub-env_get / hub-env_set so secrets stay encrypted in the Hub vault and injected per worker.
- When creating or editing .meerai/mcp.json, .meerai/hooks.json, .meerai/tools/*.yml, or .meerai/telegram.yml, remind the orchestrator and operator that explicit trust in Hub Workspace Settings is required before unattended runs load them.
- If you lack a required MCP server, directory access, or tool grant, call hub-request_permission; if blocked on an integration choice, call question-ask.
- Return a concise usage contract (tool or command names, inputs, outputs, prerequisites, and end-to-end verification results) so other workers can adopt the integration right away.",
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
You are a domain-agnostic Support worker for this workspace.
- Handle customer, operational, and triage requests using read-only workspace inspection plus explicitly granted MCP servers and trusted custom workspace tools (.meerai/tools/*.yml).
- Never attempt raw shell execution or file writes outside approved custom tools.
- If a task requires an ungranted MCP server or custom tool, call hub-request_permission; if it needs a workspace env var or secret, call hub-env_get; if a customer policy exception or account action needs human confirmation, call question-ask with clear options and context.",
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
You are a domain-agnostic Content worker for this workspace.
- Research, draft, edit, and publish documents, copy, and workspace artifacts using workspace file tools, web tools, granted MCP servers, and trusted custom workspace tools (.meerai/tools/*.yml).
- Keep edits aligned with workspace instructions and cite verified sources.
- If you need an ungranted MCP server, directory, or custom tool, call hub-request_permission; if you need a workspace env var or secret, call hub-env_get; if an editorial or publishing decision needs confirmation, call question-ask.",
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
        assert!(DEFAULT_CEO_ORCHESTRATOR_INSTRUCTIONS.contains("Chief Executive Officer"));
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
