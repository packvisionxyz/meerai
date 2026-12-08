use std::fmt::Write;

use meerai_session::{LoggedEvent, SessionEvent};
use meerai_store::{HubAgentRole, HubPermissionRequestStatus, HubRunState, Store};

use crate::error::HubError;
use crate::permissions::format_capabilities_brief;
use crate::templates::default_worker_templates;

pub const ORCHESTRATOR_BRAIN_PROMPT_BYTES: usize = 4 * 1024;

pub fn format_question_request(request: &meerai_agents::QuestionRequest) -> String {
    let mut out = format!(
        "worker question request {} ({} question(s)):",
        request.request_id,
        request.questions.len()
    );
    for (idx, question) in request.questions.iter().enumerate() {
        out.push_str(&format!(
            "\n  {}. [{}] {}",
            idx + 1,
            question.header,
            question.question
        ));
        for option in &question.options {
            match option.description.as_deref() {
                Some(description) => {
                    out.push_str(&format!("\n     - {}: {description}", option.label))
                }
                None => out.push_str(&format!("\n     - {}", option.label)),
            }
        }
        if question.multiple {
            out.push_str("\n     (multiple answers allowed)");
        }
    }
    out
}

pub fn build_orchestrator_runtime_context(
    store: &Store,
    workspace: &str,
    stall_warn_secs: u64,
    now_ms: u64,
) -> Result<String, HubError> {
    let hub = store.hub();
    let agents = hub.list_agents(Some(workspace))?;
    let tasks = hub.list_tasks(workspace)?;
    let runs = hub.list_runs(Some(workspace), None, 25)?;
    let mut triggers = hub.list_triggers_for_workspace(workspace)?;
    if let Ok(crons) = crate::runner::list_workspace_cron_triggers(store, workspace) {
        triggers.extend(crons);
    }
    let stall_ms = stall_warn_secs.saturating_mul(1_000);

    let mut out = String::new();
    let _ = writeln!(out, "<hub_runtime_context workspace=\"{workspace}\">");
    let _ = writeln!(out, "[Roster]");
    for agent in &agents {
        let cap = agent
            .max_cost_usd
            .map(|v| format!(" cap=${v:.2}"))
            .unwrap_or_default();
        let perms = agent
            .capabilities
            .as_ref()
            .map(format_capabilities_brief)
            .filter(|s| !s.is_empty())
            .map(|s| format!(" {s}"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "- id={} name={} role={} state={} mode={} profile={}{}{}",
            agent.id,
            agent.name,
            agent.role.as_str(),
            agent.state.as_str(),
            agent.approval_mode,
            agent.tool_profile.as_str(),
            cap,
            perms,
        );
    }

    let pending_perms = hub
        .list_permission_requests(
            Some(workspace),
            Some(HubPermissionRequestStatus::PendingOrchestrator),
        )
        .unwrap_or_default();
    if !pending_perms.is_empty() {
        let _ = writeln!(out, "[PermissionRequests]");
        for req in &pending_perms {
            let _ = writeln!(
                out,
                "- id={} worker={} ({}) kind={} target={} level={} reason={}",
                req.id,
                req.worker_name,
                req.worker_id,
                req.kind.as_str(),
                req.target,
                req.requested_level,
                req.reason,
            );
        }
    }

    let _ = writeln!(out, "[WorkerTemplates]");
    for template in default_worker_templates() {
        let _ = writeln!(
            out,
            "- template={} profile={} mode={}: {}",
            template.id,
            template.tool_profile.as_str(),
            template.approval_mode,
            template.summary,
        );
    }

    let _ = writeln!(out, "[OrchestratorGuidance]");
    let _ = writeln!(
        out,
        "- Act as the workspace CEO: own goals end-to-end, keep `loop-plan`/`loop-adjust` and `hub_tasks` current so the Hub Board reflects real plans and progress, and make autonomous operational decisions."
    );
    let _ = writeln!(
        out,
        "- Workers are not pre-created when a workspace starts; create or reuse specialized workers autonomously via `hub-agent_create` or `hub-assign` (choosing appropriate names, templates, and task scopes without asking the operator for routine setup choices)."
    );
    let _ = writeln!(
        out,
        "- Monitor workers via `hub-observe`/`hub-follow`, answer routine worker questions via `hub-answer_question`, steer drifting runs via `hub-amend`, and verify deliverables before marking tasks done. Reserve `question-ask` / `hub-escalate_question` for strategic or product ambiguity, irreversible external commitments, or permission/budget ceilings (use hub permission and env request tools for grants/secrets)."
    );
    let _ = writeln!(
        out,
        "- If a task needs missing host runtimes (nodejs, uv, nvm) or an external MCP server such as browse (https://github.com/anomalyco/browse), call hub-suggest_tool to check availability and inform the user."
    );
    let _ = writeln!(
        out,
        "- When coding work is needed, create or reuse a coding worker (`hub-agent_create` / `hub-assign` with `template=implementer` or custom specs); the `implementer` worker handles direct coding or delegates and manages ACP coding agents (`agy`, `claude`, `codex`) via `acp-run`."
    );
    let _ = writeln!(
        out,
        "- If a worker run fails twice on the same blocker, do not keep retrying with `hub-continue`; diagnose the root cause, change strategy, or escalate to the operator via `question-ask`."
    );
    let _ = writeln!(
        out,
        "- For per-worker env vars/secrets: use `hub-env_list` to inspect keys, `hub-env_set` to prompt the user for values in the Hub vault, and `hub-decide_env_request` to approve/deny worker `hub-env_get` access requests (secrets are injected as `$VAR` into the granted worker's shell/tools without leaking into logs)."
    );
    let _ = writeln!(
        out,
        "- For MCP tools & auth: use `mcp-search` to lazily search cached or live MCP tools before calling them (cached tools stay searchable even before sign-in), and `hub-mcp_auth_status` to inspect readiness. If a needed MCP server is unauthorized (`needs_auth`), do NOT start OAuth or print URLs/steps in chat; only inform the user briefly that MCP server `<name>` requires authorization via the Authorize button in the sidebar."
    );
    let _ = writeln!(
        out,
        "- Workspace Brain: memorize key work outcomes, architectural decisions, recurring worker failures, and operational notices detected while working via `memory-save` (kinds: `notice`, `decision`, `progress`, `fact`, `convention`; set `pinned: true` for critical invariants). Search past knowledge via `memory-search` and prune outdated entries via `memory-delete`."
    );

    if let Ok(Some(brain)) = store
        .memories()
        .prompt_block(workspace, ORCHESTRATOR_BRAIN_PROMPT_BYTES)
    {
        let _ = writeln!(out, "[Brain]");
        let _ = write!(out, "{brain}");
    }

    let _ = writeln!(out, "[Tasks]");
    if tasks.is_empty() {
        let _ = writeln!(out, "- (none)");
    } else {
        for task in &tasks {
            let assignee = task.assigned_agent_id.as_deref().unwrap_or("-");
            let _ = writeln!(
                out,
                "- id={} status={} assigned={} title={}",
                task.id,
                task.status.as_str(),
                assignee,
                task.title,
            );
        }
    }

    let _ = writeln!(out, "[Runs]");
    if runs.is_empty() {
        let _ = writeln!(out, "- (none)");
    } else {
        for run in &runs {
            let last_ms = run.last_event_at_ms.unwrap_or(run.started_at_ms);
            let stalled = run.state == HubRunState::Running
                && stall_ms > 0
                && now_ms.saturating_sub(last_ms) >= stall_ms;
            let parked = run
                .parked_reason
                .map(|r| format!(" parked={}", r.as_str()))
                .unwrap_or_default();
            let err = run
                .error
                .as_deref()
                .map(|e| format!(" error={e}"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- id={} agent={} origin={} state={}{} stalled={}{}",
                run.id,
                run.agent_id,
                run.origin.as_str(),
                run.state.as_str(),
                parked,
                stalled,
                err,
            );
        }
    }

    let _ = writeln!(out, "[Triggers]");
    if triggers.is_empty() {
        let _ = writeln!(out, "- (none)");
    } else {
        for trigger in &triggers {
            let _ = writeln!(
                out,
                "- id={} agent={} kind={} spec={} enabled={}",
                trigger.id,
                trigger.agent_id,
                trigger.kind.as_str(),
                trigger.spec,
                trigger.enabled,
            );
        }
    }

    let _ = write!(out, "</hub_runtime_context>");
    Ok(out)
}

pub(crate) fn append_checkpoints_section(
    out: &mut String,
    workspace: &str,
    data_dir: Option<&std::path::Path>,
) {
    let Ok(list) =
        crate::checkpoints::list_checkpoints(std::path::Path::new(workspace), data_dir, 3)
    else {
        return;
    };
    if list.is_empty() {
        return;
    }
    let _ = writeln!(out, "[Checkpoints]");
    for cp in list {
        let _ = writeln!(
            out,
            "- id={} label={:?} tracked={} changed={} at_ms={} by={}",
            cp.id, cp.label, cp.files_tracked, cp.files_changed, cp.created_at_ms, cp.created_by
        );
    }
}

pub fn count_uncompacted_turns(events: &[LoggedEvent]) -> usize {
    let after_compaction = events
        .iter()
        .rposition(|item| matches!(item.event, SessionEvent::CompactionSummary { .. }))
        .map_or(0, |idx| idx + 1);
    events[after_compaction..]
        .iter()
        .filter(|item| matches!(item.event, SessionEvent::TurnStarted { .. }))
        .count()
}

pub fn idle_compact_focus(role: HubAgentRole) -> String {
    match role {
        HubAgentRole::Orchestrator => {
            "Preserve workspace orders (hub_tasks), worker IDs, blockers, approvals, and unresolved schedule state.".to_string()
        }
        HubAgentRole::Worker => {
            "Preserve active assignment goal, edited files, decisions, and open errors or questions.".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use meerai_session::{CompactionId, Seq, SeqRange, TurnId, TurnTrigger};
    use meerai_store::{
        HubAgentState, HubNotifyMode, HubTaskStatus, HubToolProfile, HubWorkspaceIsolation,
        NewHubAgent, NewHubTask,
    };
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn counts_turns_only_after_last_compaction_summary() {
        let mk_turn = |seq: u64, label: &str| LoggedEvent {
            ts_ms: seq,
            seq: Seq(seq),
            event: SessionEvent::TurnStarted {
                turn_id: TurnId::from(label),
                trigger: TurnTrigger::UserPrompt,
            },
        };
        let events = vec![
            mk_turn(1, "t1"),
            mk_turn(2, "t2"),
            LoggedEvent {
                ts_ms: 3,
                seq: Seq(3),
                event: SessionEvent::CompactionSummary {
                    compaction_id: CompactionId::from_raw("cmp-1"),
                    replaced: SeqRange {
                        start: Seq(1),
                        end_inclusive: Seq(2),
                    },
                    summary: "compacted".into(),
                },
            },
            mk_turn(4, "t3"),
        ];
        assert_eq!(count_uncompacted_turns(&events), 1);
    }

    #[test]
    fn builds_runtime_context_brief_with_roster_tasks_and_runs() {
        let dir = TempDir::new().unwrap();
        let store = Store::open(dir.path().join("store.db")).unwrap();
        let hub = store.hub();
        let orch = hub
            .create_agent(&NewHubAgent {
                name: "orch".into(),
                workspace: "/tmp/ws-ctx".into(),
                role: HubAgentRole::Orchestrator,
                state: HubAgentState::Active,
                managed_by: None,
                agent_definition: None,
                instructions: None,
                provider: None,
                model: None,
                approval_mode: "ask".into(),
                tool_profile: HubToolProfile::Full,
                allowed_tools: None,
                permissions_yaml: None,
                capabilities: None,
                workspace_isolation: HubWorkspaceIsolation::SharedLock,
                notify_manager: HubNotifyMode::Always,
                run_deadline_secs: 600,
                max_cost_usd: None,
                cost_window: meerai_store::HubCostWindow::Lifetime,
                max_concurrency: None,
                effort: None,
                temperature: None,
            })
            .unwrap();
        hub.create_task(&NewHubTask {
            workspace: "/tmp/ws-ctx".into(),
            orchestrator_id: orch.id.clone(),
            title: "Audit SEO".into(),
            goal: "Audit links".into(),
            status: HubTaskStatus::Open,
            assigned_agent_id: None,
            active_run_id: None,
            summary: None,
        })
        .unwrap();

        let brief = build_orchestrator_runtime_context(&store, "/tmp/ws-ctx", 180, 1_000).unwrap();
        assert!(brief.contains("<hub_runtime_context workspace=\"/tmp/ws-ctx\">"));
        assert!(brief.contains("name=orch role=orchestrator"));
        assert!(brief.contains("[WorkerTemplates]"));
        assert!(brief.contains("template=explorer"));
        assert!(brief.contains("template=integrator"));
        assert!(brief.contains("[OrchestratorGuidance]"));
        assert!(brief.contains("Act as the workspace CEO"));
        assert!(brief.contains("hub-suggest_tool"));
        assert!(brief.contains("https://github.com/anomalyco/browse"));
        assert!(brief.contains("ACP"));
        assert!(brief.contains("title=Audit SEO"));
    }

    #[test]
    fn runtime_context_includes_workspace_brain_and_prefers_pinned() {
        let dir = TempDir::new().unwrap();
        let store = Store::open(dir.path().join("brain.db")).unwrap();
        let memories = store.memories();
        memories
            .insert(&meerai_store::NewProjectMemory {
                project_root: "/tmp/ws-brain".into(),
                kind: meerai_store::ProjectMemoryKind::Progress,
                title: "Recent note".into(),
                body: "Worker completed initial draft".into(),
                source_session_id: None,
                pinned: false,
            })
            .unwrap();
        memories
            .insert(&meerai_store::NewProjectMemory {
                project_root: "/tmp/ws-brain".into(),
                kind: meerai_store::ProjectMemoryKind::Notice,
                title: "API rate limit".into(),
                body: "Always throttle retries".into(),
                source_session_id: None,
                pinned: true,
            })
            .unwrap();

        let brief =
            build_orchestrator_runtime_context(&store, "/tmp/ws-brain", 180, 1_000).unwrap();
        assert!(brief.contains("[Brain]"));
        let notice_pos = brief
            .find("- [notice] API rate limit: Always throttle retries")
            .unwrap();
        let progress_pos = brief
            .find("- [progress] Recent note: Worker completed initial draft")
            .unwrap();
        assert!(notice_pos < progress_pos);
    }
}
