use std::fmt::Write;

use meerai_agents::screen::screen_untrusted_text;
use meerai_session::{LoggedEvent, SessionEvent};
use meerai_store::{HubAgentRole, HubPermissionRequestStatus, HubRunState, Store};

use crate::error::HubError;
use crate::permissions::format_capabilities_brief;

pub const ORCHESTRATOR_BRAIN_PROMPT_BYTES: usize = 2 * 1024;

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
    let worker_types = crate::templates::list_worker_type_specs(std::path::Path::new(workspace));
    if !worker_types.is_empty() {
        let mem_counts = store
            .memories()
            .count_by_scope(workspace)
            .unwrap_or_default();
        let entries: Vec<String> = worker_types
            .iter()
            .map(|spec| {
                let active = agents
                    .iter()
                    .filter(|a| {
                        a.role == HubAgentRole::Worker
                            && a.worker_type.as_deref() == Some(spec.id.as_str())
                    })
                    .count();
                let scope_key = meerai_store::MemoryScope::WorkerType(spec.id.clone()).as_db_key();
                let mems = mem_counts.get(&scope_key).copied().unwrap_or(0);
                format!("{}(active={active},mem={mems})", spec.id)
            })
            .collect();
        let _ = writeln!(out, "[WorkerTypes]");
        let _ = writeln!(out, "- {}", entries.join(" "));
    }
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
        let wt = agent
            .worker_type
            .as_deref()
            .map(|v| format!(" type={v}"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "- id={} name={} role={} lifecycle={}{} state={} mode={} profile={}{}{}",
            agent.id,
            agent.name,
            agent.role.as_str(),
            agent.lifecycle.as_str(),
            wt,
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

    let pending_signals = store
        .hub_signals()
        .list_pending(workspace)
        .unwrap_or_default();
    if !pending_signals.is_empty() {
        let _ = writeln!(out, "[PendingSignals]");
        for signal in &pending_signals {
            let _ = writeln!(
                out,
                "- id={} kind={} run={} payload={}",
                signal.id,
                signal.kind.as_str(),
                signal.run_id.as_deref().unwrap_or("-"),
                collapse_signal_payload(&signal.payload),
            );
        }
    }

    if let Ok(Some(brain)) = store
        .memories()
        .prompt_block(workspace, ORCHESTRATOR_BRAIN_PROMPT_BYTES)
    {
        let _ = writeln!(out, "[Brain]");
        let screened = screen_untrusted_text("workspace brain", &brain);
        let _ = write!(out, "{screened}");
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
    let mut done_kept = 0usize;
    let visible_runs: Vec<_> = runs
        .iter()
        .filter(|run| match run.state {
            HubRunState::Queued | HubRunState::Running | HubRunState::Parked => true,
            HubRunState::Failed | HubRunState::Cancelled | HubRunState::Interrupted => {
                run.dismissed_at_ms.is_none()
            }
            HubRunState::Done => {
                if done_kept < 5 {
                    done_kept += 1;
                    true
                } else {
                    false
                }
            }
        })
        .collect();
    if visible_runs.is_empty() {
        let _ = writeln!(out, "- (none)");
    } else {
        for run in visible_runs {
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
            let target = trigger
                .target_worker_type
                .as_deref()
                .map(|wt| format!(" target_worker_type={wt}"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- id={} agent={}{} kind={} spec={} enabled={}",
                trigger.id,
                trigger.agent_id,
                target,
                trigger.kind.as_str(),
                trigger.spec,
                trigger.enabled,
            );
        }
    }

    let _ = write!(out, "</hub_runtime_context>");
    Ok(out)
}

fn collapse_signal_payload(payload: &str) -> String {
    let collapsed = payload.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= 200 {
        collapsed
    } else {
        let mut out: String = collapsed.chars().take(200).collect();
        out.push('…');
        out
    }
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
