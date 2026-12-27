use meerai_store::{
    HubAuditActorKind, HubAuditEntry, HubAuditOutcome, HubAuditQuery, NewHubAuditEntry,
};

use crate::error::HubError;
use crate::runner::HubRunner;

pub const ACTION_RUN_START: &str = "run.start";
pub const ACTION_RUN_STOP: &str = "run.stop";
pub const ACTION_RUN_CONTINUE: &str = "run.continue";
pub const ACTION_RUN_AMEND: &str = "run.amend";
pub const ACTION_RUN_DELETE: &str = "run.delete";
pub const ACTION_RUN_DISMISS: &str = "run.dismiss";
pub const ACTION_APPROVAL_DECIDE: &str = "approval.decide";
pub const ACTION_QUESTION_ANSWER: &str = "question.answer";
pub const ACTION_PERMISSION_DECIDE: &str = "permission.decide";
pub const ACTION_AGENT_CREATE: &str = "agent.create";
pub const ACTION_AGENT_UPDATE: &str = "agent.update";
pub const ACTION_AGENT_DELETE: &str = "agent.delete";
pub const ACTION_AGENT_STATE: &str = "agent.state";
pub const ACTION_WORKER_SPAWN: &str = "worker.spawn";
pub const ACTION_WORKER_TERMINATE: &str = "worker.terminate";
pub const ACTION_TRIGGER_CREATE: &str = "trigger.create";
pub const ACTION_TRIGGER_UPDATE: &str = "trigger.update";
pub const ACTION_TRIGGER_DELETE: &str = "trigger.delete";
pub const ACTION_TRIGGER_TOKEN: &str = "trigger.token";
pub const ACTION_WEBHOOK_INGEST: &str = "webhook.ingest";
pub const ACTION_WORKSPACE_REGISTER: &str = "workspace.register";
pub const ACTION_WORKSPACE_REMOVE: &str = "workspace.remove";
pub const ACTION_WORKSPACE_TRUST: &str = "workspace.trust";
pub const ACTION_WORKSPACE_UNTRUST: &str = "workspace.untrust";
pub const ACTION_WORKSPACE_LINK: &str = "workspace.link";
pub const ACTION_WORKSPACE_HOLD: &str = "workspace.hold";
pub const ACTION_WORKSPACE_AUTO_COMMIT: &str = "workspace.auto_commit";
pub const ACTION_WORKSPACE_GIT_COMMIT: &str = "workspace.git_commit";
pub const ACTION_WORKSPACE_BINARY: &str = "workspace.binary";
pub const ACTION_MCP_TOOL_CALL: &str = "mcp.tool_call";
pub const ACTION_MCP_DENIED: &str = "mcp.denied";
pub const ACTION_CONNECTOR_SAVE: &str = "connector.save";
pub const ACTION_CONNECTOR_DELETE: &str = "connector.delete";
pub const ACTION_CONNECTOR_CREATE: &str = "connector.create";
pub const ACTION_CONNECTOR_TEST: &str = "connector.test";
pub const ACTION_CONNECTOR_SEND: &str = "connector.send";
pub const ACTION_CONNECTOR_TRUST: &str = "connector.trust";
pub const ACTION_CONNECTOR_INSTALL: &str = "connector.install";
pub const ACTION_CONNECTOR_INBOUND: &str = "connector.inbound";
pub const ACTION_CONNECTOR_ACTION: &str = "connector.action";
pub const ACTION_TOOL_UPSERT: &str = "tool.upsert";
pub const ACTION_BRAIN_COMPACT: &str = "brain.compact";

pub const TARGET_RUN: &str = "run";
pub const TARGET_AGENT: &str = "agent";
pub const TARGET_TRIGGER: &str = "trigger";
pub const TARGET_WORKSPACE: &str = "workspace";
pub const TARGET_CONNECTOR: &str = "connector";
pub const TARGET_SESSION: &str = "session";
pub const TARGET_TOOL: &str = "tool";
pub const TARGET_BRAIN: &str = "brain";

#[derive(Clone, Debug)]
pub struct AuditEvent {
    pub workspace: Option<String>,
    pub actor_kind: HubAuditActorKind,
    pub actor_id: Option<String>,
    pub action: &'static str,
    pub target_kind: Option<&'static str>,
    pub target_id: Option<String>,
    pub outcome: HubAuditOutcome,
    pub detail: Option<String>,
    pub source_ip: Option<String>,
}

impl AuditEvent {
    pub fn operator(action: &'static str) -> Self {
        Self {
            workspace: None,
            actor_kind: HubAuditActorKind::Operator,
            actor_id: None,
            action,
            target_kind: None,
            target_id: None,
            outcome: HubAuditOutcome::Allowed,
            detail: None,
            source_ip: None,
        }
    }

    pub fn system(action: &'static str) -> Self {
        Self {
            actor_kind: HubAuditActorKind::System,
            ..Self::operator(action)
        }
    }

    pub fn scheduler(action: &'static str) -> Self {
        Self {
            actor_kind: HubAuditActorKind::Scheduler,
            ..Self::operator(action)
        }
    }

    pub fn webhook(action: &'static str) -> Self {
        Self {
            actor_kind: HubAuditActorKind::Webhook,
            ..Self::operator(action)
        }
    }

    pub fn orchestrator(action: &'static str, orchestrator_id: impl Into<String>) -> Self {
        Self {
            actor_kind: HubAuditActorKind::Orchestrator,
            actor_id: Some(orchestrator_id.into()),
            ..Self::operator(action)
        }
    }

    pub fn workspace(mut self, workspace: impl Into<String>) -> Self {
        self.workspace = Some(workspace.into());
        self
    }

    pub fn actor(mut self, kind: HubAuditActorKind, id: impl Into<String>) -> Self {
        self.actor_kind = kind;
        self.actor_id = Some(id.into());
        self
    }

    pub fn target(mut self, kind: &'static str, id: impl Into<String>) -> Self {
        self.target_kind = Some(kind);
        self.target_id = Some(id.into());
        self
    }

    pub fn outcome(mut self, outcome: HubAuditOutcome) -> Self {
        self.outcome = outcome;
        self
    }

    pub fn denied(mut self) -> Self {
        self.outcome = HubAuditOutcome::Denied;
        self
    }

    pub fn failed(mut self) -> Self {
        self.outcome = HubAuditOutcome::Failed;
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn source_ip(mut self, source_ip: Option<String>) -> Self {
        self.source_ip = source_ip;
        self
    }
}

impl HubRunner {
    pub fn record_audit(&self, event: AuditEvent) {
        let entry = NewHubAuditEntry {
            workspace: event.workspace,
            actor_kind: event.actor_kind,
            actor_id: event.actor_id,
            action: event.action.to_string(),
            target_kind: event.target_kind.map(str::to_string),
            target_id: event.target_id,
            outcome: event.outcome,
            detail: event.detail,
            source_ip: event.source_ip,
        };
        if let Err(err) = self.store.hub_audit().append(entry) {
            eprintln!(
                "meerai-hub: failed to append audit entry for {}: {err}",
                event.action
            );
        }
    }

    pub fn list_audit(&self, query: HubAuditQuery) -> Result<Vec<HubAuditEntry>, HubError> {
        Ok(self.store.hub_audit().list(&query)?)
    }

    pub fn count_audit(&self, query: &HubAuditQuery) -> Result<usize, HubError> {
        Ok(self.store.hub_audit().count(query)?)
    }
}
