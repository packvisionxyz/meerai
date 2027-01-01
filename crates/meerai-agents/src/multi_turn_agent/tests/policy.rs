use super::fixtures::*;

#[allow(unused_imports)]
use crate::harness::HarnessConfig;
#[allow(unused_imports)]
use crate::intercept::{Interceptor, StepAction, StepPlan, ToolOutcome, TurnStopAction};
#[allow(unused_imports)]
use crate::multi_turn_agent::compaction::*;
#[allow(unused_imports)]
use crate::multi_turn_agent::turn::*;
#[allow(unused_imports)]
use crate::multi_turn_agent::*;
#[allow(unused_imports)]
use futures::stream;
#[allow(unused_imports)]
use genai::chat::{MessageContent, StreamChunk, Usage};
#[allow(unused_imports)]
use meerai_core::{
    FileChangeKind, FileDiff, ObservationStatus, ToolDefinition, ToolError, async_trait,
};
#[allow(unused_imports)]
use meerai_policy::{ActionSelector, ApprovalMode, Effect, PermissionRule, PolicyEngine};
#[allow(unused_imports)]
use meerai_session::{COMPACTED_MARKER, Session, SessionConfig, SessionId};
#[allow(unused_imports)]
use std::collections::VecDeque;
#[allow(unused_imports)]
use std::path::{Path, PathBuf};
#[allow(unused_imports)]
use std::sync::Mutex;
#[allow(unused_imports)]
use std::sync::atomic::{AtomicUsize, Ordering};
#[allow(unused_imports)]
use tokio::sync::{Barrier, Notify};

#[tokio::test]
async fn policy_denies_tool_call_and_turn_continues() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![tool_call("c1", "ok")]))],
        vec![ChatStreamEvent::End(text_end("recovered"))],
    ]));

    let session = memory_session();
    let policy = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![any_rule(Effect::Deny)]);
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, policy, HarnessConfig::default()));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "recovered");

    let mut denied = None;
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::ItemCompleted {
            item: SessionItem::ToolCall { status, output, .. },
        } = event
        {
            denied = Some((status, output));
        }
    }
    let (status, output) = denied.expect("tool item completed");
    assert_eq!(status, ItemStatus::Denied);
    assert!(output.is_some_and(|text| text.contains("denied")));

    let events = session_events(&session);
    let refused = events.iter().any(|event| {
        matches!(
            event,
            SessionEvent::ToolResult { output, .. }
                if output.status == ObservationStatus::Refused
        )
    });
    assert!(refused);
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::TurnEnded {
            reason: TurnEndReason::Completed,
            ..
        }
    )));

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(format!("{:?}", reqs[1].messages).contains("Refused: denied by permission rule"));
    assert!(
        format!("{:?}", reqs[1].messages).contains("no approval can override a deny rule"),
        "the refusal explains that no grant could change it"
    );
}

#[tokio::test]
async fn a_plan_denial_keeps_the_plan_reason() {
    let write_call = ToolCall {
        call_id: "c1".to_string(),
        fn_name: "write-file".to_string(),
        fn_arguments: serde_json::json!({ "text": "ok" }),
        thought_signatures: None,
    };
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![write_call]))],
        vec![ChatStreamEvent::End(text_end("recovered"))],
    ]));
    let session = memory_session();
    // The write effect trips the plan gate, and the wildcard deny rule also
    // matches. The gate runs first, so its reason is the one to report.
    let policy = PolicyEngine::new(ApprovalMode::Plan).with_rules(vec![any_rule(Effect::Deny)]);
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(StaticToolset::new(
            "write",
            "write-file",
            "wrote",
            EffectClass::Write,
        ))],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, policy, HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let reqs = streamer.requests.lock().unwrap();
    let request = format!("{:?}", reqs[1].messages);
    assert!(request.contains("plan mode is read-only"), "{request}");
    assert!(
        !request.contains("no approval can override a deny rule"),
        "a plan denial must not be blamed on a rule: {request}"
    );
}

#[tokio::test]
async fn approval_accept_executes_the_tool() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![tool_call("c1", "ok")]))],
        vec![ChatStreamEvent::End(text_end("approved"))],
    ]));

    let session = memory_session();
    let policy = PolicyEngine::new(ApprovalMode::Ask).with_rules(vec![any_rule(Effect::Ask)]);
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, policy, HarnessConfig::default()));

    let (cmd_tx, mut rx) = spawn_worker(agent);
    cmd_tx
        .send(AgentCommand::SubmitPrompt("go".to_string()))
        .unwrap();

    let mut requested = 0;
    let mut resolved = 0;
    let mut flow: Vec<String> = Vec::new();
    while let Some(event) = rx.recv().await {
        match event {
            AgentEvent::ItemDelta {
                delta: ItemDelta::StatusChanged(status),
                ..
            } => flow.push(format!("{status:?}")),
            AgentEvent::ApprovalRequested { request } => {
                assert_eq!(request.kind, ApprovalKind::ToolCall);
                assert_eq!(request.effect, Some(EffectClass::Read));
                requested += 1;
                flow.push("requested".to_string());
                cmd_tx
                    .send(AgentCommand::Approve {
                        request_id: request.request_id,
                        decision: ApprovalDecision::Accept,
                        scope: None,
                    })
                    .unwrap();
            }
            AgentEvent::ApprovalResolved { .. } => {
                resolved += 1;
                flow.push("resolved".to_string());
            }
            AgentEvent::TurnCompleted { .. } => break,
            _ => {}
        }
    }
    assert_eq!(requested, 1);
    assert_eq!(resolved, 1);
    assert_eq!(
        flow,
        vec![
            format!("{:?}", ItemStatus::Pending),
            "requested".to_string(),
            "resolved".to_string(),
            format!("{:?}", ItemStatus::InProgress),
        ],
        "pending before the request, in-progress only after the accept"
    );

    let events = session_events(&session);
    let decided_without_scope = events.iter().any(|event| {
        matches!(
            event,
            SessionEvent::ApprovalDecided {
                decision: ApprovalDecision::Accept,
                scope: None,
                ..
            }
        )
    });
    assert!(decided_without_scope);

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(format!("{:?}", reqs[1].messages).contains("echoed:ok"));

    let _ = cmd_tx.send(AgentCommand::Quit);
}

struct MultiPathToolset {
    name: &'static str,
    tool: &'static str,
    effect: EffectClass,
    action: meerai_policy::PermissionAction,
}

#[async_trait]
impl Toolset for MultiPathToolset {
    fn name(&self) -> String {
        self.name.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            r#type: "function".to_string(),
            name: self.tool.to_string(),
            description: "multi path test tool".to_string(),
            parameters: serde_json::json!({ "type": "object", "properties": {} }),
        }]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == self.tool
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        self.effect
    }

    fn permission_spec(&self, _fn_name: &str) -> Option<meerai_core::ToolPermissionSpec> {
        Some(meerai_core::ToolPermissionSpec {
            action: self.action,
            resource_arg: Some("path"),
        })
    }

    fn permission_resources(&self, _fn_name: &str, args: &str) -> Vec<String> {
        crate::tool_args::tool_all_paths(args)
    }

    async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        Ok(ToolOutput::Text("executed".to_string()))
    }
}

#[tokio::test]
async fn batch_policy_denies_mixed_resources_and_checkpoint_captures_all_writes() {
    let denied_call = ToolCall {
        call_id: "c1".to_string(),
        fn_name: "code-read_file".to_string(),
        fn_arguments: serde_json::json!({ "files": ["src/ok.rs", ".env"] }),
        thought_signatures: None,
    };
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![denied_call]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));

    let session = memory_session();
    let policy = PolicyEngine::new(ApprovalMode::Auto).with_rules(vec![PermissionRule {
        action: ActionSelector::Action(meerai_policy::PermissionAction::Read),
        resource: ".env".to_string(),
        effect: Effect::Deny,
    }]);
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(MultiPathToolset {
            name: "code",
            tool: "code-read_file",
            effect: EffectClass::Read,
            action: meerai_policy::PermissionAction::Read,
        })],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, policy, HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let events = session_events(&session);
    assert!(events.iter().any(|event| {
        matches!(
            event,
            SessionEvent::ToolResult { output, .. }
                if output.status == ObservationStatus::Refused && output.stderr.contains(".env")
        )
    }));

    let dir = tempfile::tempdir().unwrap();
    let file_a = dir.path().join("a.rs");
    let file_b = dir.path().join("b.rs");
    std::fs::write(&file_a, "fn a() {}\n").unwrap();
    std::fs::write(&file_b, "fn b() {}\n").unwrap();

    let backed = persistent_session(dir.path()).await;
    let store = backed.snapshot_store().expect("snapshot store");
    let args = serde_json::json!({
        "edits": [
            { "path": "a.rs", "old_string": "a", "new_string": "a2" },
            { "path": "b.rs", "old_string": "b", "new_string": "b2" },
        ]
    })
    .to_string();
    let turn_id = TurnId::new();
    let plan = crate::intercept::ToolPlan {
        turn_id: &turn_id,
        step_index: 0,
        tool_name: "code-edit_file",
        call_id: "c2",
        args: &args,
        effect: EffectClass::Write,
    };
    let ctx = crate::intercept::ToolContext {
        workspace: dir.path(),
        snapshots: Some(&store),
    };
    let captured = crate::checkpoint::CheckpointInterceptor
        .before_tool(&plan, &ctx)
        .await;
    assert_eq!(captured.len(), 1);
    match &captured[0] {
        SessionEvent::CheckpointCreated { paths, .. } => {
            assert_eq!(paths.len(), 2);
        }
        other => panic!("expected CheckpointCreated, got {other:?}"),
    }
}
