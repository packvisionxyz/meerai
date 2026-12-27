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

fn mode_probe_tools() -> Vec<Box<dyn Toolset>> {
    vec![
        Box::new(StaticToolset::new(
            "code",
            "code-read_file",
            "content",
            EffectClass::Read,
        )),
        Box::new(StaticToolset::new(
            "code",
            "code-write_file",
            "written",
            EffectClass::Write,
        )),
        Box::new(StaticToolset::new(
            "code",
            "code-edit_file",
            "edited",
            EffectClass::Write,
        )),
        Box::new(StaticToolset::new(
            "code",
            "code-shell",
            "ran",
            EffectClass::Execute,
        )),
        Box::new(StaticToolset::new(
            "sac",
            "sac-run_script",
            "ran",
            EffectClass::Execute,
        )),
        Box::new(StaticToolset::new(
            "subagent",
            "subagent-run",
            "report",
            EffectClass::External,
        )),
        Box::new(StaticToolset::new(
            "acp",
            "acp-run",
            "report",
            EffectClass::External,
        )),
    ]
}

fn sent_tool_names(streamer: &FakeStreamer, index: usize) -> Vec<String> {
    let requests = streamer.requests.lock().unwrap();
    requests[index]
        .tools
        .as_ref()
        .map(|tools| {
            tools
                .iter()
                .map(|tool| tool.name.as_str().to_string())
                .collect()
        })
        .unwrap_or_default()
}
