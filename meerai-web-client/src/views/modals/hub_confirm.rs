use super::*;
use meerai_web_protocol::hub::{
    CleanupWorkspaceRequest, DeleteWorkspaceEnvRequest, HubAgentRole, HubCleanupScope,
};

use crate::state::{HubConfirmAction, close_hub_confirm};

#[component]
pub(super) fn HubConfirmModal(store: StoreHandle) -> impl IntoView {
    let action_memo = Memo::new(move |_| {
        store.with(|s| match &s.modal {
            Some(ActiveModal::HubConfirm(action)) => Some(action.clone()),
            _ => None,
        })
    });

    let title = move || match action_memo.get() {
        Some(HubConfirmAction::DeleteAgent {
            role: HubAgentRole::Orchestrator,
            name,
            ..
        }) => format!("Delete orchestrator “{name}”?"),
        Some(HubConfirmAction::DeleteAgent { name, .. }) => format!("Delete worker “{name}”?"),
        Some(HubConfirmAction::DeleteTrigger { label, .. }) => {
            format!("Delete trigger “{label}”?")
        }
        Some(HubConfirmAction::DeleteThread { label, .. }) => {
            format!("Delete session “{label}”?")
        }
        Some(HubConfirmAction::CleanupWorkspace {
            scope: HubCleanupScope::IdleSessions,
            ..
        }) => "Clean up idle sessions?".to_owned(),
        Some(HubConfirmAction::CleanupWorkspace {
            scope: HubCleanupScope::FinishedRuns,
            ..
        }) => "Clear finished runs?".to_owned(),
        Some(HubConfirmAction::ResetWorkspace { .. }) => "Reset workspace runtime?".to_owned(),
        Some(HubConfirmAction::RemoveWorkspace { .. }) => "Delete workspace from Hub?".to_owned(),
        Some(HubConfirmAction::DeleteWorkspaceEnv { key, .. }) => {
            format!("Delete env variable “{key}”?")
        }
        None => "Confirm action".to_owned(),
    };

    let body = view! {
        {move || {
            let Some(action) = action_memo.get() else {
                return view! { <span></span> }.into_any();
            };
            let (summary, detail, target) = match action {
                HubConfirmAction::DeleteAgent { name, role, .. } => {
                    let kind = match role {
                        HubAgentRole::Orchestrator => "orchestrator",
                        HubAgentRole::Worker => "worker",
                    };
                    (
                        format!("Permanently remove the {kind} “{name}” from this workspace."),
                        "Its Hub triggers, run records, and agent threads will be deleted. Repository files on disk are not modified.".to_owned(),
                        None,
                    )
                }
                HubConfirmAction::DeleteTrigger { label, .. } => (
                    format!("Remove trigger “{label}” permanently."),
                    "Scheduled runs and inbound webhook calls for this trigger will stop immediately.".to_owned(),
                    None,
                ),
                HubConfirmAction::DeleteThread { label, .. } => (
                    format!("Delete chat session “{label}” and its run records."),
                    "If this session is currently active, it will be stopped before removal. Repository files stay intact.".to_owned(),
                    None,
                ),
                HubConfirmAction::CleanupWorkspace {
                    workspace,
                    scope: HubCleanupScope::IdleSessions,
                    agent_name,
                    ..
                } => (
                    match agent_name {
                        Some(name) => format!("Delete all idle chat sessions for “{name}”."),
                        None => "Delete all idle chat sessions across this workspace.".to_owned(),
                    },
                    "Sessions with active queued, running, or parked runs are preserved automatically.".to_owned(),
                    Some(workspace),
                ),
                HubConfirmAction::CleanupWorkspace {
                    workspace,
                    scope: HubCleanupScope::FinishedRuns,
                    ..
                } => (
                    "Clear all done, failed, cancelled, and interrupted runs in this workspace.".to_owned(),
                    "Active runs stay untouched and chat transcripts remain intact.".to_owned(),
                    Some(workspace),
                ),
                HubConfirmAction::ResetWorkspace { path } => (
                    "Stop live Hub sessions, clear stored threads and run history, and reset agents to Active.".to_owned(),
                    "Your agents and source files remain intact, while past Hub run and session history is cleared.".to_owned(),
                    Some(path),
                ),
                HubConfirmAction::RemoveWorkspace { path } => (
                    "Unregister this workspace from Hub and delete all Hub agents, triggers, tasks, and run history for it.".to_owned(),
                    "Project files and git history on disk are never touched.".to_owned(),
                    Some(path),
                ),
                HubConfirmAction::DeleteWorkspaceEnv { workspace, key } => (
                    format!("Remove “{key}” from this workspace's encrypted Hub vault."),
                    "Granted workers will no longer receive this variable in their shell or custom tools.".to_owned(),
                    Some(workspace),
                ),
            };
            view! {
                <div class="hub-confirm-body">
                    <p>{summary}</p>
                    <p class="hub-muted">{detail}</p>
                    {target.map(|p| view! {
                        <div class="hub-kv-item">
                            <span class="hub-kv-label">"Workspace"</span>
                            <span class="hub-kv-value mono">{p}</span>
                        </div>
                    })}
                </div>
            }
            .into_any()
        }}
    }
    .into_any();

    let actions = view! {
        {move || {
            let Some(action) = action_memo.get() else {
                return view! { <span></span> }.into_any();
            };
            let cta = match &action {
                HubConfirmAction::DeleteAgent {
                    role: HubAgentRole::Orchestrator,
                    ..
                } => "Delete orchestrator",
                HubConfirmAction::DeleteAgent { .. } => "Delete worker",
                HubConfirmAction::DeleteTrigger { .. } => "Delete trigger",
                HubConfirmAction::DeleteThread { .. } => "Delete session",
                HubConfirmAction::CleanupWorkspace {
                    scope: HubCleanupScope::IdleSessions,
                    ..
                } => "Clean up sessions",
                HubConfirmAction::CleanupWorkspace {
                    scope: HubCleanupScope::FinishedRuns,
                    ..
                } => "Clear finished runs",
                HubConfirmAction::ResetWorkspace { .. } => "Reset workspace",
                HubConfirmAction::RemoveWorkspace { .. } => "Delete workspace",
                HubConfirmAction::DeleteWorkspaceEnv { .. } => "Delete env var",
            };
            view! {
                <>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| store.update(close_hub_confirm)
                    >
                        "Cancel"
                    </button>
                    <button
                        type="button"
                        class="btn danger"
                        on:click=move |_| {
                            let act = action.clone();
                            store.update(close_hub_confirm);
                            if let Some(t) = crate::transport::current() {
                                match act {
                                    HubConfirmAction::DeleteAgent { id, .. } => {
                                        t.hub_agent_action(id, "delete");
                                    }
                                    HubConfirmAction::DeleteTrigger { id, .. } => {
                                        t.hub_delete_trigger(id);
                                    }
                                    HubConfirmAction::DeleteThread { id, .. } => {
                                        t.hub_delete_thread(id);
                                    }
                                    HubConfirmAction::CleanupWorkspace {
                                        workspace,
                                        scope,
                                        agent_id,
                                        ..
                                    } => {
                                        t.hub_cleanup_workspace(CleanupWorkspaceRequest {
                                            workspace,
                                            scope,
                                            agent_id,
                                        });
                                    }
                                    HubConfirmAction::ResetWorkspace { path } => {
                                        t.hub_reset_workspace(path);
                                    }
                                    HubConfirmAction::RemoveWorkspace { path } => {
                                        t.hub_delete_workspace(path);
                                    }
                                    HubConfirmAction::DeleteWorkspaceEnv { workspace, key } => {
                                        t.hub_delete_workspace_env(DeleteWorkspaceEnvRequest {
                                            workspace,
                                            key,
                                        });
                                    }
                                }
                            }
                        }
                    >
                        {cta}
                    </button>
                </>
            }
            .into_any()
        }}
    }
    .into_any();

    shell_reactive(title, store, body, actions)
}
