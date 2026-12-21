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
async fn streams_text_and_persists_history() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![
            ChatStreamEvent::Start,
            ChatStreamEvent::Chunk(StreamChunk {
                content: "Hello ".to_string(),
            }),
            ChatStreamEvent::Chunk(StreamChunk {
                content: "world!".to_string(),
            }),
            ChatStreamEvent::End(text_end("Hello world!")),
        ],
        vec![
            ChatStreamEvent::Chunk(StreamChunk {
                content: "Second reply".to_string(),
            }),
            ChatStreamEvent::End(text_end("Second reply")),
        ],
    ]));

    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gemini-3.8-flash",
        vec![],
        "Be concise.",
        MultiTurnAgentConfig::default(),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    let reply1 = agent
        .prompt_streaming("Hi", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(reply1, "Hello world!");

    let reply2 = agent
        .prompt_streaming("Follow up", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(reply2, "Second reply");
    assert_eq!(agent.history().len(), 4);

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs[1].messages.len(), 3);

    let initial_session = agent.session_id().to_string();
    assert!(initial_session.starts_with("ses_"));
    let opts = streamer.options.lock().unwrap();
    assert_eq!(opts.len(), 2);
    for opt in opts.iter() {
        let headers = opt.extra_headers.as_ref().expect("extra_headers");
        let session_hdr = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("x-opencode-session"))
            .map(|(_, v)| v.as_str());
        assert_eq!(session_hdr, None);
        let x_session_hdr = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("x-session-id"))
            .map(|(_, v)| v.as_str());
        assert_eq!(x_session_hdr, Some(initial_session.as_str()));
        let ua_hdr = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
            .map(|(_, v)| v.as_str());
        assert!(ua_hdr.is_some_and(|v| v.starts_with("meerai/")));
    }

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }

    let mut deltas = Vec::new();
    let mut started_messages = 0;
    let mut completed_messages = 0;
    let mut turn_starts = 0;
    let mut turn_completions = 0;
    let mut usage_updates = Vec::new();
    for ev in &events {
        match ev {
            AgentEvent::ItemDelta {
                delta: ItemDelta::AgentText(d),
                ..
            } => deltas.push(d.clone()),
            AgentEvent::ItemStarted {
                item: SessionItem::AgentMessage { text, .. },
            } => {
                assert!(text.is_empty());
                started_messages += 1;
            }
            AgentEvent::ItemCompleted {
                item: SessionItem::AgentMessage { .. },
            } => completed_messages += 1,
            AgentEvent::TurnStarted { .. } => turn_starts += 1,
            AgentEvent::TurnCompleted {
                reason: TurnEndReason::Completed,
                ..
            } => turn_completions += 1,
            AgentEvent::UsageUpdated {
                usage, cumulative, ..
            } => usage_updates.push((*usage, *cumulative)),
            _ => {}
        }
    }
    assert_eq!(deltas, vec!["Hello ", "world!", "Second reply"]);
    assert_eq!(started_messages, 2);
    assert_eq!(completed_messages, 2);
    assert_eq!(turn_starts, 2);
    assert_eq!(turn_completions, 2);
    assert_eq!(usage_updates.len(), 2);
    assert_eq!(usage_updates[0].0.total_tokens, Some(15));
    assert_eq!(usage_updates[0].1.total_tokens, Some(15));
    assert_eq!(usage_updates[1].0.total_tokens, Some(15));
    assert_eq!(usage_updates[1].1.total_tokens, Some(30));
    assert_eq!(usage_updates[1].1.prompt_tokens, Some(20));
    assert_eq!(usage_updates[1].1.completion_tokens, Some(10));

    agent.reset();
    assert!(agent.history().is_empty());
    assert_ne!(agent.session_id(), initial_session);
}

#[tokio::test]
async fn reports_budget_errors_as_failed_turns() {
    let calls = vec![ToolCall {
        call_id: "c1".to_string(),
        fn_name: "echo-say".to_string(),
        fn_arguments: serde_json::json!({"text": "ok"}),
        thought_signatures: None,
    }];

    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(calls.clone()))],
        vec![ChatStreamEvent::End(tool_end(calls))],
    ]));

    let agent = MultiTurnAgent::with_streamer(
        streamer,
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig {
            max_cycles: 2,
            max_retries: 1,
        },
    );

    let (cmd_tx, mut rx) = spawn_worker(agent);
    cmd_tx
        .send(AgentCommand::SubmitPrompt("first".to_string()))
        .unwrap();

    let mut saw_error = None;
    let mut saw_failed_turn = None;
    while let Some(ev) = rx.recv().await {
        match ev {
            AgentEvent::Error { code, message } => saw_error = Some((code, message)),
            AgentEvent::TurnCompleted {
                reason: TurnEndReason::Failed { error },
                ..
            } => {
                saw_failed_turn = Some(error);
                break;
            }
            _ => {}
        }
    }
    assert_eq!(saw_error.map(|(code, _)| code), Some(ErrorCode::Budget));
    assert!(
        saw_failed_turn
            .as_deref()
            .is_some_and(|msg| msg.contains("Exceeded maximum number of cycles"))
    );

    let _ = cmd_tx.send(AgentCommand::Quit);
}

#[tokio::test(start_paused = true)]
async fn worker_recovers_once_after_a_provider_failure() {
    let streamer = Arc::new(FakeStreamer::with_script(vec![
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Events(vec![ChatStreamEvent::End(text_end("recovered"))]),
    ]));
    let session = memory_session();
    let agent = harness_agent(
        streamer,
        Vec::new(),
        "system",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (cmd_tx, mut rx) = spawn_worker(agent);
    cmd_tx
        .send(AgentCommand::SubmitPrompt("go".to_string()))
        .unwrap();

    let mut completions = Vec::new();
    while let Some(event) = rx.recv().await {
        if let AgentEvent::TurnCompleted { reason, .. } = event {
            completions.push(reason);
            if completions.len() == 2 {
                break;
            }
        }
    }
    assert!(matches!(completions[0], TurnEndReason::Failed { .. }));
    assert!(matches!(completions[1], TurnEndReason::Completed));

    let recovered = session_events(&session).iter().any(|event| {
        match event {
        SessionEvent::UserMessage { content, .. } => content.iter().any(|block| {
            matches!(block, ContentBlock::Text(text) if text.contains("previous turn failed"))
        }),
        _ => false,
    }
    });
    assert!(recovered, "recovery prompt must be logged");

    let _ = cmd_tx.send(AgentCommand::Quit);
}

#[tokio::test(start_paused = true)]
async fn worker_uses_the_recovery_model_for_the_recovery_turn() {
    let streamer = Arc::new(FakeStreamer::with_script(vec![
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Error("temporary provider failure".to_string()),
        ScriptedStream::Events(vec![ChatStreamEvent::End(text_end("recovered"))]),
    ]));
    let session = memory_session();
    let agent = harness_agent(
        streamer.clone(),
        Vec::new(),
        "system",
        &session,
        auto_mode(),
        HarnessConfig {
            recovery_model: Some("fallback-model".to_string()),
            ..HarnessConfig::default()
        },
    );
    let (cmd_tx, mut rx) = spawn_worker(agent);
    cmd_tx
        .send(AgentCommand::SubmitPrompt("go".to_string()))
        .unwrap();

    while let Some(event) = rx.recv().await {
        if matches!(
            event,
            AgentEvent::TurnCompleted {
                reason: TurnEndReason::Completed,
                ..
            }
        ) {
            break;
        }
    }

    let models = streamer.models.lock().unwrap();
    assert_eq!(models[0], "gpt-4o-mini");
    assert_eq!(models[1], "gpt-4o-mini");
    assert_eq!(models[2], "gpt-4o-mini");
    assert_eq!(models[3], "fallback-model");

    let _ = cmd_tx.send(AgentCommand::Quit);
}

#[tokio::test]
async fn harness_dual_writes_session_events() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        tool_end(vec![tool_call("c1", "stop")]),
    )]]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gemini::gemini-3.8-flash",
        vec![Box::new(EchoToolset)],
        "Be precise.",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("do it", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done now");

    let cached = streamer.options.lock().unwrap();
    assert_eq!(
        cached[0].cache_control,
        Some(genai::chat::CacheControl::Ephemeral)
    );
    drop(cached);

    let events = session_events(&session);
    let kinds: Vec<&str> = events.iter().map(event_kind).collect();
    assert_eq!(
        kinds,
        vec![
            "turn_started",
            "system_message",
            "user_message",
            "step_started",
            "assistant_message",
            "tool_call",
            "tool_result",
            "usage_updated",
            "step_ended",
            "turn_ended",
        ]
    );

    match &events[1] {
        SessionEvent::SystemMessage {
            sections,
            generation,
        } => {
            assert_eq!(*generation, 0);
            assert_eq!(sections.len(), 1);
            assert_eq!(sections[0].label, "instructions");
            assert_eq!(
                sections[0].content,
                crate::prompt::append_model_identity(
                    "Be precise.".to_string(),
                    "gemini::gemini-3.8-flash"
                )
            );
        }
        other => panic!("expected SystemMessage, got {other:?}"),
    }

    match &events[4] {
        SessionEvent::AssistantMessage {
            provider,
            model,
            tool_calls,
            ..
        } => {
            assert_eq!(provider, "gemini");
            assert_eq!(model, "gemini::gemini-3.8-flash");
            assert_eq!(tool_calls.len(), 1);
            assert_eq!(tool_calls[0].id, "c1");
            assert_eq!(tool_calls[0].name, "echo-say");
        }
        other => panic!("expected AssistantMessage, got {other:?}"),
    }

    match &events[6] {
        SessionEvent::ToolResult { call_id, output } => {
            assert_eq!(call_id.as_str(), "c1");
            assert_eq!(output.status, ObservationStatus::Stopped);
            assert_eq!(output.stdout, "done now");
        }
        other => panic!("expected ToolResult, got {other:?}"),
    }

    match &events[9] {
        SessionEvent::TurnEnded { reason, .. } => {
            assert_eq!(reason, &TurnEndReason::Completed);
        }
        other => panic!("expected TurnEnded, got {other:?}"),
    }

    assert_eq!(agent.history().len(), 3);
}

#[tokio::test]
async fn stream_options_carry_inactivity_timeouts() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("done"),
    )]]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer.clone(),
        vec![],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("hi", &tx, CancellationToken::new())
        .await
        .unwrap();

    let options = streamer.options.lock().unwrap();
    assert_eq!(
        options[0].stream_header_timeout,
        Some(STREAM_HEADER_TIMEOUT)
    );
    assert_eq!(options[0].stream_read_timeout, Some(STREAM_READ_TIMEOUT));
}

#[tokio::test]
async fn harness_builds_requests_from_projection() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![
            ChatStreamEvent::ReasoningChunk(StreamChunk {
                content: "secret thoughts".to_string(),
            }),
            ChatStreamEvent::End(tool_end(vec![tool_call("c1", "ok")])),
        ],
        vec![
            ChatStreamEvent::ReasoningChunk(StreamChunk {
                content: "more thoughts".to_string(),
            }),
            ChatStreamEvent::Chunk(StreamChunk {
                content: "final".to_string(),
            }),
            ChatStreamEvent::End(text_end("final")),
        ],
    ]));

    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "Be precise.",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("read it", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "final");

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[1].messages.len(), 3);
    assert_eq!(
        reqs[1].system,
        Some(crate::prompt::append_model_identity(
            "Be precise.".to_string(),
            "gpt-4o-mini"
        ))
    );
    let rendered = format!("{:?}", reqs[1].messages);
    assert!(!rendered.contains("secret thoughts"));
    assert!(!rendered.contains("more thoughts"));
    assert!(rendered.contains("echoed:ok"));

    let reasoning_logged = session_events(&session).iter().any(|event| {
        matches!(
            event,
            SessionEvent::AssistantMessage { content, .. }
                if content.contains(&ContentBlock::Reasoning("secret thoughts".to_string()))
        )
    });
    assert!(reasoning_logged);
}

#[tokio::test]
async fn reasoning_completes_before_the_agent_message() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![
        ChatStreamEvent::ReasoningChunk(StreamChunk {
            content: "thinking first".to_string(),
        }),
        ChatStreamEvent::Chunk(StreamChunk {
            content: "answer".to_string(),
        }),
        ChatStreamEvent::End(text_end("answer")),
    ]]));

    let mut agent = MultiTurnAgent::with_streamer(
        streamer,
        "gpt-4o-mini",
        vec![],
        "Be precise.",
        MultiTurnAgentConfig::default(),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("hi", &tx, CancellationToken::new())
        .await
        .unwrap();

    let mut completed = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::ItemCompleted { item } = event {
            match item {
                SessionItem::Reasoning { .. } => completed.push("reasoning"),
                SessionItem::AgentMessage { .. } => completed.push("message"),
                _ => {}
            }
        }
    }
    assert_eq!(completed, vec!["reasoning", "message"]);
}

#[tokio::test]
async fn projection_cache_reflects_new_events() {
    let streamer = Arc::new(FakeStreamer::new(Vec::new()));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        Vec::new(),
        "system",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );

    let first = agent.request_messages();
    let second = agent.request_messages();
    assert_eq!(format!("{first:?}"), format!("{second:?}"));

    session
        .append(SessionEvent::UserMessage {
            source: InputSource::User,
            content: vec![ContentBlock::Text("next".to_string())],
        })
        .await
        .unwrap();
    let third = agent.request_messages();
    assert!(third.iter().any(|message| {
        message
            .content
            .first_text()
            .is_some_and(|text| text == "next")
    }));
}

#[tokio::test]
async fn file_changes_emit_items() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![ToolCall {
            call_id: "c1".to_string(),
            fn_name: "diff-write".to_string(),
            fn_arguments: serde_json::json!({}),
            thought_signatures: None,
        }]))],
        vec![ChatStreamEvent::End(text_end("wrote"))],
    ]));

    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer,
        "gpt-4o-mini",
        vec![Box::new(DiffToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("write", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "wrote");

    let mut started_changes = 0;
    let mut completed_changes = Vec::new();
    while let Ok(event) = rx.try_recv() {
        match event {
            AgentEvent::ItemStarted {
                item: SessionItem::FileChange { status, .. },
            } => {
                assert_eq!(status, ItemStatus::InProgress);
                started_changes += 1;
            }
            AgentEvent::ItemCompleted {
                item:
                    SessionItem::FileChange {
                        changes, status, ..
                    },
            } => completed_changes.push((changes, status)),
            _ => {}
        }
    }
    assert_eq!(started_changes, 1);
    assert_eq!(completed_changes.len(), 1);
    assert_eq!(completed_changes[0].0.len(), 1);
    assert_eq!(completed_changes[0].0[0].path, "a.rs");
    assert_eq!(completed_changes[0].1, ItemStatus::Succeeded);
}

#[test]
fn estimates_context_tokens_from_message_text() {
    assert_eq!(estimate_context_tokens(&[]), 0);
    assert_eq!(estimate_context_tokens(&[ChatMessage::user("abcdefgh")]), 2);
    assert_eq!(
        estimate_context_tokens(&[
            ChatMessage::user("abcdefgh"),
            ChatMessage::assistant("ijkl")
        ]),
        3
    );

    let with_system =
        estimate_context_tokens(&[ChatMessage::user("abcd")]) + estimate_tokens("efgh");
    assert_eq!(with_system, 2);

    assert_eq!(truncate_tokens("abcdefgh", 1), "abcd\n... [truncated]");
    assert_eq!(truncate_tokens("abc", 1), "abc");
}

#[tokio::test]
async fn token_cap_accept_raises_the_limit() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end_counting(
            vec![tool_call("c1", "ok")],
            15,
        ))],
        vec![ChatStreamEvent::End(text_end("budget raised"))],
    ]));

    let session = memory_session();
    let config = HarnessConfig {
        max_session_tokens: Some(15),
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(EchoToolset)],
        "",
        &session,
        auto_mode(),
        config,
    );

    let (commands_tx, mut commands_rx) = mpsc::unbounded_channel();
    let (event_tx, mut event_rx) = mpsc::unbounded_channel();
    let driver = tokio::spawn(async move {
        let mut spend_requests = 0;
        while let Some(event) = event_rx.recv().await {
            match event {
                AgentEvent::ApprovalRequested { request } => {
                    if request.kind == ApprovalKind::Spend {
                        assert_eq!(request.preview.title, "Session token budget reached");
                        spend_requests += 1;
                    }
                    let _ = commands_tx.send(AgentCommand::Approve {
                        request_id: request.request_id,
                        decision: ApprovalDecision::Accept,
                        scope: None,
                    });
                }
                AgentEvent::TurnCompleted { .. } => break,
                _ => {}
            }
        }
        spend_requests
    });

    let out = agent
        .prompt_streaming_with_commands("go", &event_tx, CancellationToken::new(), &mut commands_rx)
        .await
        .unwrap();
    assert_eq!(out, "budget raised");
    assert_eq!(driver.await.unwrap(), 1);
    assert_eq!(
        agent.harness().unwrap().config.max_session_tokens,
        Some(15 + 128_000)
    );
    assert_eq!(streamer.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn zero_token_cap_means_unlimited() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("no cap"),
    )]]));

    let session = memory_session();
    let config = HarnessConfig {
        max_session_tokens: Some(0),
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(streamer.clone(), vec![], "", &session, auto_mode(), config);

    let (event_tx, mut event_rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &event_tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "no cap");

    let mut spend_requests = 0;
    while let Ok(event) = event_rx.try_recv() {
        if let AgentEvent::ApprovalRequested { request } = event
            && request.kind == ApprovalKind::Spend
        {
            spend_requests += 1;
        }
    }
    assert_eq!(spend_requests, 0);
}

#[tokio::test]
async fn token_cap_decline_fails_the_turn() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end_counting(
            vec![tool_call("c1", "ok")],
            15,
        ))],
        vec![ChatStreamEvent::End(text_end("unreachable"))],
    ]));

    let session = memory_session();
    let config = HarnessConfig {
        max_session_tokens: Some(15),
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(EchoToolset)],
        "",
        &session,
        auto_mode(),
        config,
    );

    let (commands_tx, mut commands_rx) = mpsc::unbounded_channel();
    let (event_tx, mut event_rx) = mpsc::unbounded_channel();
    let driver = tokio::spawn(async move {
        let mut errors = Vec::new();
        let mut outcome = None;
        while let Some(event) = event_rx.recv().await {
            match event {
                AgentEvent::ApprovalRequested { request } => {
                    let _ = commands_tx.send(AgentCommand::Approve {
                        request_id: request.request_id,
                        decision: ApprovalDecision::Decline,
                        scope: None,
                    });
                }
                AgentEvent::Error { code, .. } => errors.push(code),
                AgentEvent::TurnCompleted { reason, .. } => {
                    outcome = Some(reason);
                    break;
                }
                _ => {}
            }
        }
        (errors, outcome)
    });

    let _ = agent
        .prompt_streaming_with_commands("go", &event_tx, CancellationToken::new(), &mut commands_rx)
        .await;

    let (errors, outcome) = driver.await.unwrap();
    assert_eq!(errors, vec![ErrorCode::Budget]);
    assert_eq!(
        outcome,
        Some(TurnEndReason::Failed {
            error: TOKEN_BUDGET_DECLINED.to_string()
        })
    );
    assert_eq!(streamer.requests.lock().unwrap().len(), 1);

    let events = session_events(&session);
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::Error {
            code: ErrorCode::Budget,
            retryable: false,
            ..
        }
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::TurnEnded {
            reason: TurnEndReason::Failed { error },
            ..
        } if error == TOKEN_BUDGET_DECLINED
    )));
}

#[async_trait]
impl Toolset for BarrierToolset {
    fn name(&self) -> String {
        "barrier".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        ["barrier-a", "barrier-b"]
            .into_iter()
            .map(|name| ToolDefinition {
                r#type: "function".to_string(),
                name: name.to_string(),
                description: "Waits for its sibling to run".to_string(),
                parameters: serde_json::json!({ "type": "object", "properties": {} }),
            })
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "barrier-a" || fn_name == "barrier-b"
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    async fn invoke(&self, fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        tokio::time::timeout(Duration::from_secs(2), self.barrier.wait())
            .await
            .map_err(|_| anyhow!("barrier timed out; calls did not overlap"))?;
        Ok(ToolOutput::Text(format!("ran:{fn_name}")))
    }
}

#[async_trait]
impl Toolset for StopBatchToolset {
    fn name(&self) -> String {
        "batch".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        ["batch-stop", "batch-after"]
            .into_iter()
            .map(|name| ToolDefinition {
                r#type: "function".to_string(),
                name: name.to_string(),
                description: "Stops the batch or records a later call".to_string(),
                parameters: serde_json::json!({ "type": "object", "properties": {} }),
            })
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "batch-stop" || fn_name == "batch-after"
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        self.effect
    }

    async fn invoke(&self, fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        if fn_name == "batch-stop" {
            return Ok(ToolOutput::Stop("stopped the batch".to_string()));
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(ToolOutput::Text("should not run".to_string()))
    }
}

#[async_trait]
impl Toolset for OrderToolset {
    fn name(&self) -> String {
        "order".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        ["order-read", "order-write"]
            .into_iter()
            .map(|name| ToolDefinition {
                r#type: "function".to_string(),
                name: name.to_string(),
                description: "Records its execution position".to_string(),
                parameters: serde_json::json!({ "type": "object", "properties": {} }),
            })
            .collect()
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "order-read" || fn_name == "order-write"
    }

    fn effect_of(&self, fn_name: &str) -> EffectClass {
        if fn_name == "order-read" {
            EffectClass::Read
        } else {
            EffectClass::Write
        }
    }

    async fn invoke(&self, fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        let label = fn_name.strip_prefix("order-").unwrap_or(fn_name);
        self.order.lock().unwrap().push(label.to_string());
        Ok(ToolOutput::Text(format!("did:{label}")))
    }
}

#[tokio::test(start_paused = true)]
async fn a_paused_turn_clock_does_not_charge_human_wait_time() {
    let started = Instant::now();
    let mut clock = TurnClock::new(started, 30);
    assert_eq!(clock.remaining(), Some(Duration::from_secs(30)));

    clock.pause(Duration::from_secs(120));
    assert_eq!(
        clock.remaining(),
        Some(Duration::from_secs(30)),
        "an approval wait must not consume the turn budget"
    );

    let ten_seconds_in = TurnClock::new(started - Duration::from_secs(10), 30);
    assert_eq!(ten_seconds_in.remaining(), Some(Duration::from_secs(20)));

    let mut paused_after_ten = TurnClock::new(started - Duration::from_secs(10), 30);
    paused_after_ten.pause(Duration::from_secs(5));
    assert_eq!(
        paused_after_ten.remaining(),
        Some(Duration::from_secs(25)),
        "a pause returns the waited time to the budget"
    );
}

#[tokio::test(start_paused = true)]
async fn a_paused_turn_clock_never_reports_a_negative_budget() {
    let started = Instant::now();
    let mut clock = TurnClock::new(started - Duration::from_secs(30), 30);
    clock.pause(Duration::from_secs(600));
    assert_eq!(
        clock.remaining(),
        Some(Duration::from_secs(30)),
        "a pause larger than the budget returns the full budget, never a negative one"
    );

    let overrun = TurnClock::new(started - Duration::from_secs(3_600), 30);
    assert_eq!(overrun.remaining(), Some(Duration::ZERO));
}

#[tokio::test(start_paused = true)]
async fn a_disabled_turn_clock_stays_unbounded_while_paused() {
    let started = Instant::now();
    let mut clock = TurnClock::new(started, 0);
    clock.pause(Duration::from_secs(3_600));
    assert_eq!(clock.remaining(), None);
}

#[tokio::test(start_paused = true)]
async fn turn_deadline_comparison_uses_elapsed_seconds() {
    let started = Instant::now();
    assert!(!turn_deadline_exceeded(started, 30, started));
    assert!(!turn_deadline_exceeded(
        started,
        30,
        started + Duration::from_secs(29)
    ));
    assert!(turn_deadline_exceeded(
        started,
        30,
        started + Duration::from_secs(30)
    ));
    assert!(!turn_deadline_exceeded(
        started,
        0,
        started + Duration::from_secs(3_600)
    ));
    assert_eq!(remaining_turn_budget(started, 0), None);

    assert_eq!(provider_backoff_after(1), Duration::from_millis(250));
    assert_eq!(provider_backoff_after(2), Duration::from_millis(500));
    assert_eq!(provider_backoff_after(3), Duration::from_millis(1_000));
    for _ in 0..16 {
        let delay = provider_backoff_with_jitter(1);
        assert!(delay >= Duration::from_millis(250));
        assert!(delay < Duration::from_millis(375));
    }
    assert!(status_is_transient(429));
    assert!(status_is_transient(503));
    assert!(!status_is_transient(400));
    assert!(!status_is_transient(401));
    assert_eq!(provider_error_status(&anyhow::Error::msg("plain")), None);
}

#[test]
fn rate_limit_retry_delay_respects_429_backoff_and_retry_hints() {
    assert_eq!(
        parse_retry_delay_hint(r#"{"retryDelay": "44s"}"#),
        Some(Duration::from_secs(44))
    );
    assert_eq!(
        parse_retry_delay_hint("Please retry in 44.067691922s."),
        Some(Duration::from_secs_f64(44.067691922))
    );
    assert_eq!(
        parse_retry_delay_hint(r#"{"retryDelay": "500ms"}"#),
        Some(Duration::from_millis(500))
    );
    assert_eq!(
        parse_retry_delay_hint("retry-after: 12"),
        Some(Duration::from_secs(12))
    );
    assert_eq!(parse_retry_delay_hint("upstream 503"), None);

    let plain_429 = provider_retry_delay(Some(429), "Too Many Requests", 1);
    assert!(plain_429 >= Duration::from_secs(2));
    assert!(plain_429 < Duration::from_secs(3));

    let hinted_429 = provider_retry_delay(
        Some(429),
        r#"Status: 429 Too Many Requests {"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"44s"}"#,
        1,
    );
    assert!(hinted_429 >= Duration::from_millis(44_250));
    assert!(hinted_429 <= Duration::from_secs(60));

    let capped_429 = provider_retry_delay(Some(429), "retry after 300s", 1);
    assert_eq!(capped_429, Duration::from_secs(60));

    let non_rate_limit = provider_retry_delay(Some(503), "service unavailable", 1);
    assert!(non_rate_limit >= Duration::from_millis(250));
    assert!(non_rate_limit < Duration::from_millis(375));
}

#[test]
fn plan_usage_codes_are_terminal_over_the_status_rule() {
    for code in PLAN_USAGE_TERMINAL_CODES {
        assert!(is_terminal_plan_usage_error(code));
        assert!(!is_transient_provider_error_with_status(Some(429), code));
        assert!(!is_transient_provider_error_with_status(Some(503), code));
    }

    assert!(!is_terminal_plan_usage_error(
        "subscription_sharing_usage_unavailable"
    ));
    assert!(is_transient_provider_error_with_status(
        Some(503),
        "subscription_sharing_usage_unavailable"
    ));
    assert!(is_transient_provider_error_with_status(
        None,
        "subscription_sharing_user_unavailable"
    ));

    assert!(is_transient_provider_error_with_status(
        Some(429),
        "rate limited"
    ));
    assert!(is_transient_provider_error_with_status(
        Some(500),
        "upstream"
    ));
    assert!(!is_transient_provider_error_with_status(
        Some(400),
        "bad body"
    ));
    assert!(!is_transient_provider_error_with_status(
        None,
        "invalid model"
    ));
}

#[tokio::test(start_paused = true)]
async fn remaining_turn_budget_handles_disabled_exhausted_and_remaining() {
    let started = Instant::now();
    assert_eq!(remaining_turn_budget(started, 0), None);

    let left = remaining_turn_budget(started, 30).expect("budget remaining");
    assert!(left > Duration::from_secs(29));
    assert!(left <= Duration::from_secs(30));

    tokio::time::advance(Duration::from_secs(120)).await;
    assert_eq!(remaining_turn_budget(started, 30), None);
}

#[tokio::test]
async fn executed_reads_keep_their_result_when_a_sibling_stops() {
    let calls = Arc::new(AtomicUsize::new(0));
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        tool_end(vec![
            bare_call("c1", "batch-stop"),
            bare_call("c2", "batch-after"),
        ]),
    )]]));

    let session = memory_session();
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(StopBatchToolset {
            effect: EffectClass::Read,
            calls: calls.clone(),
        })],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("stop it", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "stopped the batch");
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let mut completed = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::ItemCompleted {
            item: SessionItem::ToolCall {
                call_id, status, ..
            },
        } = event
        {
            completed.push((call_id, status));
        }
    }
    assert_eq!(
        completed,
        vec![
            (CallId::from_raw("c1"), ItemStatus::Stopped),
            (CallId::from_raw("c2"), ItemStatus::Succeeded),
        ]
    );

    let results: Vec<(String, ObservationStatus, String)> = session_events(&session)
        .into_iter()
        .filter_map(|event| match event {
            SessionEvent::ToolResult { call_id, output } => {
                Some((call_id.as_str().to_string(), output.status, output.stdout))
            }
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].0, "c1");
    assert_eq!(results[0].1, ObservationStatus::Stopped);
    assert_eq!(results[1].0, "c2");
    assert_eq!(results[1].1, ObservationStatus::Success);
    assert_eq!(results[1].2, "should not run");
}

#[tokio::test(start_paused = true)]
async fn an_approval_wait_does_not_consume_the_turn_budget() {
    let root = std::env::temp_dir().join(format!("meerai-approval-budget-{}", SessionId::new()));
    std::fs::create_dir_all(&root).unwrap();
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(StreamEnd {
            captured_content: Some(MessageContent::from_tool_calls(vec![ToolCall {
                call_id: "c1".to_string(),
                fn_name: "note-write".to_string(),
                fn_arguments: serde_json::json!({ "path": "note.txt" }),
                thought_signatures: None,
            }])),
            captured_usage: Some(Usage {
                prompt_tokens: Some(10),
                total_tokens: Some(10),
                ..Default::default()
            }),
            ..Default::default()
        })],
        vec![ChatStreamEvent::End(text_end("after approval"))],
    ]));

    let session = memory_session();
    let config = HarnessConfig {
        max_turn_secs: 5,
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(NoteWriteToolset { root: root.clone() })],
        "",
        &session,
        PolicyEngine::new(ApprovalMode::Ask).with_workspace_root(&root),
        config,
    );

    let (commands_tx, mut commands_rx) = mpsc::unbounded_channel();
    let (event_tx, mut event_rx) = mpsc::unbounded_channel();
    let driver = tokio::spawn(async move {
        let mut approvals = 0;
        while let Some(event) = event_rx.recv().await {
            match event {
                AgentEvent::ApprovalRequested { request } => {
                    approvals += 1;
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    let _ = commands_tx.send(AgentCommand::Approve {
                        request_id: request.request_id,
                        decision: ApprovalDecision::Accept,
                        scope: None,
                    });
                }
                AgentEvent::TurnCompleted { .. } => break,
                _ => {}
            }
        }
        approvals
    });

    let out = agent
        .prompt_streaming_with_commands("go", &event_tx, CancellationToken::new(), &mut commands_rx)
        .await
        .expect("a 60s approval wait must not exhaust a 5s turn budget");
    assert_eq!(out, "after approval");
    assert_eq!(
        driver.await.unwrap(),
        1,
        "the write tool must have asked for approval, or this test proves nothing"
    );
}

#[tokio::test(start_paused = true)]
async fn stalled_stream_ends_the_turn_at_the_wall_clock_budget() {
    let streamer = Arc::new(FakeStreamer::with_script(vec![ScriptedStream::Stall]));

    let session = memory_session();
    let config = HarnessConfig {
        max_turn_secs: 1,
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(streamer.clone(), vec![], "", &session, auto_mode(), config);

    let (tx, _rx) = mpsc::unbounded_channel();
    let started = Instant::now();
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        agent.prompt_streaming("go", &tx, CancellationToken::new()),
    )
    .await
    .expect("stalled turn did not end within 5s");
    assert!(result.is_err());
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the wall clock must end the stalled stream near 1s"
    );

    let events = session_events(&session);
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::Error {
            code: ErrorCode::Budget,
            message,
            retryable: false,
        } if message == "turn exceeded 1s"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::TurnEnded {
            reason: TurnEndReason::Failed { .. },
            ..
        }
    )));
    assert_eq!(streamer.requests.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_active_stream_outlives_the_turn_budget() {
    use futures::StreamExt;

    struct TrickleStreamer {
        gap: Duration,
        chunks: usize,
    }

    #[async_trait]
    impl ChatStreamer for TrickleStreamer {
        async fn stream_chat(
            &self,
            _provider: Option<&str>,
            _model: &str,
            _request: ChatRequest,
            _options: &ChatOptions,
        ) -> Result<BoxedChatStream> {
            let gap = self.gap;
            let chunks = self.chunks;
            let events = stream::iter(0..chunks).then(move |index| async move {
                tokio::time::sleep(gap).await;
                let event = if index + 1 == chunks {
                    ChatStreamEvent::End(text_end("done"))
                } else {
                    ChatStreamEvent::Chunk(StreamChunk {
                        content: "x".to_string(),
                    })
                };
                Ok(event)
            });
            Ok(Box::pin(events))
        }
    }

    let streamer = Arc::new(TrickleStreamer {
        gap: Duration::from_millis(400),
        chunks: 5,
    });

    let session = memory_session();
    let config = HarnessConfig {
        max_turn_secs: 1,
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(streamer, vec![], "", &session, auto_mode(), config);

    let (tx, _rx) = mpsc::unbounded_channel();
    let started = Instant::now();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .expect("a stream that keeps producing output must not hit the idle deadline");
    assert_eq!(out, "xxxx");
    assert!(
        started.elapsed() > Duration::from_secs(1),
        "the turn must have run past the 1s budget, or this test proves nothing"
    );
    assert!(
        session_events(&session)
            .iter()
            .all(|event| !matches!(event, SessionEvent::Error { .. }))
    );
}

#[tokio::test]
async fn provider_stream_with_usage_but_no_content_is_not_retried() {
    let end_with_usage = StreamEnd {
        captured_usage: Some(Usage {
            prompt_tokens: Some(10),
            completion_tokens: Some(5),
            total_tokens: Some(15),
            ..Default::default()
        }),
        ..Default::default()
    };
    let streamer = Arc::new(FakeStreamer::with_script(vec![ScriptedStream::Events(
        vec![ChatStreamEvent::End(end_with_usage)],
    )]));

    let session = memory_session();
    let mut agent = harness_agent(
        streamer.clone(),
        vec![],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "");
    assert_eq!(streamer.requests.lock().unwrap().len(), 1);

    assert!(
        session_events(&session)
            .into_iter()
            .all(|event| !matches!(event, SessionEvent::AssistantAttempt { .. }))
    );
}

async fn scoped_workspace(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("meerai-{tag}-{}", SessionId::new()));
    tokio::fs::create_dir_all(root.join("src")).await.unwrap();
    tokio::fs::write(root.join("src/AGENTS.md"), "SCOPED RULE: keep tests green")
        .await
        .unwrap();
    root
}

#[tokio::test]
async fn scoped_agents_md_reaches_the_next_request_once() {
    let root = scoped_workspace("scoped").await;
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![path_call(
            "c1",
            "src/lib.rs",
        )]))],
        vec![ChatStreamEvent::End(tool_end(vec![path_call(
            "c2",
            "src/main.rs",
        )]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));

    let session = Session::memory(SessionId::new(), root.clone());
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("look around", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done");

    let events = session_events(&session);
    let injections = runtime_injections(&events);
    assert_eq!(injections.len(), 1);
    assert!(
        injections[0]
            .1
            .starts_with("Project instructions from src/AGENTS.md:")
    );
    assert!(injections[0].1.contains("SCOPED RULE: keep tests green"));
    let result_index = events
        .iter()
        .position(|event| matches!(event, SessionEvent::ToolResult { .. }))
        .unwrap();
    assert!(injections[0].0 > result_index);

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs.len(), 3);
    assert!(!format!("{:?}", reqs[0].messages).contains("SCOPED RULE"));
    assert!(format!("{:?}", reqs[1].messages).contains("SCOPED RULE"));
    assert!(format!("{:?}", reqs[2].messages).contains("SCOPED RULE"));
    drop(reqs);

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn directory_path_injects_its_own_agents_md() {
    let root = scoped_workspace("scoped-dir").await;
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![path_call("c1", "src")]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));

    let session = Session::memory(SessionId::new(), root.clone());
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("list src", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done");

    let injections = runtime_injections(&session_events(&session));
    assert_eq!(injections.len(), 1);
    assert!(
        injections[0]
            .1
            .starts_with("Project instructions from src/AGENTS.md:")
    );

    let reqs = streamer.requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(format!("{:?}", reqs[1].messages).contains("SCOPED RULE"));
    drop(reqs);

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn path_outside_workspace_injects_nothing() {
    let root = scoped_workspace("outside").await;
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![path_call(
            "c1",
            "../outside/src/lib.rs",
        )]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));

    let session = Session::memory(SessionId::new(), root.clone());
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("escape", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done");

    assert!(runtime_injections(&session_events(&session)).is_empty());
    let reqs = streamer.requests.lock().unwrap();
    assert!(!format!("{:?}", reqs[1].messages).contains("SCOPED RULE"));
    drop(reqs);

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn scoped_instructions_are_cleared_between_turns() {
    let root = scoped_workspace("scoped-turns").await;
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![path_call(
            "c1",
            "src/lib.rs",
        )]))],
        vec![ChatStreamEvent::End(text_end("first"))],
        vec![ChatStreamEvent::End(tool_end(vec![path_call(
            "c2",
            "src/lib.rs",
        )]))],
        vec![ChatStreamEvent::End(text_end("second"))],
    ]));

    let session = Session::memory(SessionId::new(), root.clone());
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gpt-4o-mini",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    let first = agent
        .prompt_streaming("one", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(first, "first");
    let second = agent
        .prompt_streaming("two", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(second, "second");

    assert_eq!(runtime_injections(&session_events(&session)).len(), 2);

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn first_prompt_sets_a_single_line_session_title() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(text_end("first reply"))],
        vec![ChatStreamEvent::End(text_end("second reply"))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let prompt = format!("  {}   tail\nsecond line is ignored", "a".repeat(200));

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming(&prompt, &tx, CancellationToken::new())
        .await
        .unwrap();

    let title = session.meta().title.expect("first prompt sets a title");
    assert_eq!(title, "a".repeat(80));
    assert!(!title.contains('\n'));
    assert!(!title.contains("second line"));

    agent
        .prompt_streaming("a later prompt", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(session.meta().title.as_deref(), Some(title.as_str()));
}

#[test]
fn sanitize_llm_title_cleans_quotes_prefixes_and_punctuation() {
    assert_eq!(
        instructions::sanitize_llm_title("  \"Title: Fix Auth Token Refresh.\"  \nextra line"),
        Some("Fix Auth Token Refresh".to_string())
    );
    assert_eq!(
        instructions::sanitize_llm_title("# Session title: Deploy CI pipeline!"),
        Some("Deploy CI pipeline".to_string())
    );
    assert_eq!(
        instructions::sanitize_llm_title("  - `Debug flaky test suite;`"),
        Some("Debug flaky test suite".to_string())
    );
    assert_eq!(instructions::sanitize_llm_title("   "), None);
}

#[test]
fn is_provisional_prompt_title_matches_agent_and_hub_truncation() {
    let long_prompt = "one two three four five six seven eight nine ten eleven";
    assert!(instructions::is_provisional_prompt_title(
        "one two three four five six seven eight…",
        long_prompt
    ));
    assert!(instructions::is_provisional_prompt_title(
        long_prompt,
        long_prompt
    ));
    assert!(!instructions::is_provisional_prompt_title(
        "Custom Team Name",
        long_prompt
    ));
}

#[tokio::test]
async fn auto_title_generates_summary_and_emits_title_updated() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(text_end("first reply"))],
        vec![ChatStreamEvent::End(text_end(
            "\"Fix Auth Token Refresh.\"",
        ))],
        vec![ChatStreamEvent::End(text_end("second reply"))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        vec![],
        "",
        &session,
        auto_mode(),
        HarnessConfig {
            auto_title: true,
            ..HarnessConfig::default()
        },
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming(
            "Please help me investigate why the OAuth refresh token flow keeps failing on desktop startup",
            &tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    let mut emitted_title = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(event)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await
            && let AgentEvent::TitleUpdated { title } = event
        {
            emitted_title = Some(title);
            break;
        }
    }

    assert_eq!(emitted_title.as_deref(), Some("Fix Auth Token Refresh"));
    assert_eq!(
        session.meta().title.as_deref(),
        Some("Fix Auth Token Refresh")
    );

    agent
        .prompt_streaming("follow up question", &tx, CancellationToken::new())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        session.meta().title.as_deref(),
        Some("Fix Auth Token Refresh")
    );
}

#[tokio::test]
async fn auto_title_upgrades_hub_provisional_title_but_preserves_custom_title() {
    let prompt = "one two three four five six seven eight nine ten eleven";
    let hub_streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(text_end("reply"))],
        vec![ChatStreamEvent::End(text_end("Refined Hub Summary"))],
    ]));
    let hub_session = memory_session();
    hub_session
        .set_title("one two three four five six seven eight…")
        .await
        .unwrap();
    let mut hub_agent = harness_agent(
        hub_streamer,
        vec![],
        "",
        &hub_session,
        auto_mode(),
        HarnessConfig {
            auto_title: true,
            ..HarnessConfig::default()
        },
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    hub_agent
        .prompt_streaming(prompt, &tx, CancellationToken::new())
        .await
        .unwrap();
    let mut got_hub_title = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(event)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await
            && let AgentEvent::TitleUpdated { title } = event
        {
            got_hub_title = Some(title);
            break;
        }
    }
    assert_eq!(got_hub_title.as_deref(), Some("Refined Hub Summary"));
    assert_eq!(
        hub_session.meta().title.as_deref(),
        Some("Refined Hub Summary")
    );

    let custom_streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("reply"),
    )]]));
    let custom_session = memory_session();
    custom_session
        .set_title("Custom Sprint Thread")
        .await
        .unwrap();
    let mut custom_agent = harness_agent(
        custom_streamer,
        vec![],
        "",
        &custom_session,
        auto_mode(),
        HarnessConfig {
            auto_title: true,
            ..HarnessConfig::default()
        },
    );
    let (tx2, mut rx2) = mpsc::unbounded_channel();
    custom_agent
        .prompt_streaming(prompt, &tx2, CancellationToken::new())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(
        custom_session.meta().title.as_deref(),
        Some("Custom Sprint Thread")
    );
    while let Ok(ev) = rx2.try_recv() {
        assert!(!matches!(ev, AgentEvent::TitleUpdated { .. }));
    }
}

#[tokio::test]
async fn attaching_a_harness_seeds_cumulative_usage() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("resumed reply"),
    )]]));
    let session = memory_session();
    let seeded: meerai_session::Usage = meerai_session::Usage {
        prompt_tokens: Some(100),
        completion_tokens: Some(40),
        total_tokens: Some(140),
        ..Default::default()
    };
    session
        .append(SessionEvent::UsageUpdated {
            usage: seeded,
            cumulative: seeded,
            tokens_per_sec: None,
        })
        .await
        .unwrap();

    let mut agent = harness_agent(
        streamer,
        vec![],
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );

    let (tx, mut rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("continue", &tx, CancellationToken::new())
        .await
        .unwrap();

    let mut latest = None;
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::UsageUpdated { cumulative, .. } = event {
            latest = Some(cumulative);
        }
    }
    assert_eq!(latest.unwrap().prompt_tokens, Some(110));
    assert_eq!(latest.unwrap().completion_tokens, Some(45));
    assert_eq!(latest.unwrap().total_tokens, Some(155));

    let logged = session_events(&session)
        .into_iter()
        .filter_map(|event| match event {
            SessionEvent::UsageUpdated { cumulative, .. } => Some(cumulative),
            _ => None,
        })
        .next_back()
        .expect("usage logged");
    assert_eq!(logged.prompt_tokens, Some(110));
    assert_eq!(logged.completion_tokens, Some(45));
    assert_eq!(logged.total_tokens, Some(155));
}

#[test]
fn step_output_speed_uses_generation_time_not_turn_time() {
    assert_eq!(step_output_speed(Some(100), Some(2_000)), Some(50.0));
    assert_eq!(step_output_speed(Some(100), None), None);
    assert_eq!(step_output_speed(None, Some(2_000)), None);
    assert_eq!(step_output_speed(Some(0), Some(2_000)), None);
    assert_eq!(step_output_speed(Some(100), Some(0)), None);
}

#[tokio::test]
async fn usage_reports_estimated_cost_when_pricing_is_configured() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("done"),
    )]]));
    let session = memory_session();
    let config = HarnessConfig {
        token_pricing: Some(crate::harness::TokenPricing {
            input_per_mtok: 3.0,
            output_per_mtok: 15.0,
            cache_read_per_mtok: None,
            cache_write_per_mtok: None,
        }),
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(streamer, Vec::new(), "", &session, auto_mode(), config);

    let (tx, mut rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let mut cost = None;
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::UsageUpdated { est_cost_usd, .. } = event {
            cost = est_cost_usd;
        }
    }
    let cost = cost.expect("cost reported");
    assert!((cost - 0.000105).abs() < 1e-12, "unexpected cost {cost}");
}

#[tokio::test]
async fn multi_step_cost_accounting_is_linear_across_routing_and_ledger() {
    let root = std::env::temp_dir().join(format!(
        "meerai-linear-cost-{}-{}",
        std::process::id(),
        SessionId::new().as_str()
    ));
    let session = persistent_session(&root).await;
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end_counting(
            vec![ToolCall {
                call_id: "c1".to_string(),
                fn_name: "echo-say".to_string(),
                fn_arguments: serde_json::json!({ "text": "one" }),
                thought_signatures: None,
            }],
            30,
        ))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));
    let routing = Arc::new(crate::routing::RoutingCoordinator::new(2));
    let config = HarnessConfig {
        token_pricing: Some(crate::harness::TokenPricing {
            input_per_mtok: 3.0,
            output_per_mtok: 15.0,
            cache_read_per_mtok: None,
            cache_write_per_mtok: None,
        }),
        ..HarnessConfig::default()
    };
    let mut agent = harness_agent(
        streamer,
        vec![Box::new(EchoToolset)],
        "",
        &session,
        auto_mode(),
        config,
    );
    agent.harness_mut().unwrap().routing = Some(Arc::clone(&routing));

    let (tx, mut rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let mut costs = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::UsageUpdated { est_cost_usd, .. } = event {
            costs.push(est_cost_usd.expect("cost reported"));
        }
    }
    let expected_step1 = 30.0 / 1_000_000.0 * 3.0;
    let expected_step2 = 10.0 / 1_000_000.0 * 3.0 + 5.0 / 1_000_000.0 * 15.0;
    let expected_total = expected_step1 + expected_step2;
    assert_eq!(costs.len(), 2);
    assert!((costs[0] - expected_step1).abs() < 1e-12);
    assert!((costs[1] - expected_total).abs() < 1e-12);
    assert!(
        (routing.spent_usd() - expected_total).abs() < 1e-12,
        "routing spend must equal linear total {expected_total}, got {}",
        routing.spent_usd()
    );
    let db = meerai_store::Store::open(root.join("meerai.db")).unwrap();
    let ledger_total = db
        .usage()
        .total_cost(session.id().as_str())
        .unwrap()
        .expect("usage ledger rows");
    assert!(
        (ledger_total - expected_total).abs() < 1e-12,
        "usage ledger sum must equal linear total {expected_total}, got {ledger_total}"
    );
    std::fs::remove_dir_all(&root).ok();
}

#[cfg(unix)]
#[tokio::test]
async fn user_prompt_submit_block_fails_the_turn_without_logging_user_message() {
    let streamer = Arc::new(FakeStreamer::new(Vec::new()));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        Vec::new(),
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.set_hooks(Arc::new(crate::hooks::HookEngine::new(vec![hook_entry(
        HookEvent::UserPromptSubmit,
        "printf 'blocked prompt' >&2; exit 2",
    )])));

    let (tx, _rx) = mpsc::unbounded_channel();
    let error = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("blocked prompt"));

    let events = session_events(&session);
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::Error { code: ErrorCode::Config, message, .. }
            if message == "blocked prompt"
    )));
    assert!(!events.iter().any(|event| matches!(
        event,
        SessionEvent::UserMessage {
            source: InputSource::User,
            ..
        }
    )));
    assert!(session.meta().title.is_none());
    assert!(events.iter().any(|event| matches!(
        event,
        SessionEvent::TurnEnded { reason: TurnEndReason::Failed { error }, .. }
            if error == "blocked prompt"
    )));
}

#[cfg(unix)]
#[tokio::test]
async fn session_start_and_end_fire_once_through_the_worker() {
    let streamer = Arc::new(FakeStreamer::new(Vec::new()));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer,
        Vec::new(),
        "",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    agent.set_hooks(Arc::new(crate::hooks::HookEngine::new(vec![
        hook_entry(HookEvent::SessionStart, "exit 0"),
        hook_entry(HookEvent::SessionEnd, "exit 0"),
    ])));

    let (cmd_tx, mut rx) = spawn_worker(agent);
    cmd_tx.send(AgentCommand::Quit).unwrap();
    while rx.recv().await.is_some() {}

    let events = session_events(&session);
    let count = |name: &str| {
        events
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    SessionEvent::HookFired { event, .. } if event == name
                )
            })
            .count()
    };
    assert_eq!(count("SessionStart"), 1);
    assert_eq!(count("SessionEnd"), 1);
}

#[tokio::test]
async fn prompt_caching_disabled_sends_no_cache_control() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("done"),
    )]]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gemini::gemini-3.8-flash",
        Vec::new(),
        "",
        MultiTurnAgentConfig::default(),
    );
    let config = HarnessConfig {
        prompt_caching: false,
        ..HarnessConfig::default()
    };
    agent.set_harness(harness(&session, auto_mode(), config));

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let cached = streamer.options.lock().unwrap();
    assert_eq!(cached[0].cache_control, None);
}

#[tokio::test]
async fn plan_usage_omits_cache_control_and_temperature() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("done"),
    )]]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "openai_resp::gpt-5",
        Vec::new(),
        "",
        MultiTurnAgentConfig::default(),
    );
    let config = HarnessConfig {
        plan_usage: true,
        prompt_caching: true,
        temperature: Some(0.7),
        ..HarnessConfig::default()
    };
    agent.set_harness(harness(&session, auto_mode(), config));

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let cached = streamer.options.lock().unwrap();
    assert_eq!(cached[0].cache_control, None);
    assert_eq!(cached[0].temperature, None);
}

#[tokio::test]
async fn api_key_profile_keeps_cache_control_and_temperature() {
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("done"),
    )]]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "openai_resp::gpt-5",
        Vec::new(),
        "",
        MultiTurnAgentConfig::default(),
    );
    let config = HarnessConfig {
        plan_usage: false,
        prompt_caching: true,
        temperature: Some(0.7),
        ..HarnessConfig::default()
    };
    agent.set_harness(harness(&session, auto_mode(), config));

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let cached = streamer.options.lock().unwrap();
    assert_eq!(
        cached[0].cache_control,
        Some(genai::chat::CacheControl::Ephemeral)
    );
    assert_eq!(cached[0].temperature, Some(f64::from(0.7f32)));
}

#[tokio::test]
async fn rolling_message_cache_breakpoints_follow_steps_and_respect_plan_usage() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![tool_call("c1", "hi")]))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(EchoToolset)],
        "Be brief.",
        &session,
        auto_mode(),
        HarnessConfig {
            plan_usage: false,
            prompt_caching: true,
            ..HarnessConfig::default()
        },
    );

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    {
        let reqs = streamer.requests.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        assert_eq!(
            reqs[0].messages[0]
                .options
                .as_ref()
                .and_then(|opt| opt.cache_control.clone()),
            Some(genai::chat::CacheControl::Ephemeral)
        );
        assert_eq!(reqs[1].messages.len(), 3);
        assert_eq!(
            reqs[1].messages[0]
                .options
                .as_ref()
                .and_then(|opt| opt.cache_control.clone()),
            Some(genai::chat::CacheControl::Ephemeral)
        );
        assert_eq!(
            reqs[1].messages[2]
                .options
                .as_ref()
                .and_then(|opt| opt.cache_control.clone()),
            Some(genai::chat::CacheControl::Ephemeral)
        );
        assert!(reqs[1].messages[1].options.is_none());
    }

    let plan_streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("done"),
    )]]));
    let plan_session = memory_session();
    let mut plan_agent = harness_agent(
        plan_streamer.clone(),
        vec![],
        "Be brief.",
        &plan_session,
        auto_mode(),
        HarnessConfig {
            plan_usage: true,
            prompt_caching: true,
            ..HarnessConfig::default()
        },
    );
    plan_agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    let plan_reqs = plan_streamer.requests.lock().unwrap();
    assert!(plan_reqs[0].messages[0].options.is_none());
}

#[test]
fn usage_copies_cache_token_details() {
    let usage = Usage {
        prompt_tokens: Some(100),
        completion_tokens: Some(5),
        total_tokens: Some(105),
        prompt_tokens_details: Some(genai::chat::PromptTokensDetails {
            cache_creation_tokens: Some(40),
            cached_tokens: Some(60),
            ..Default::default()
        }),
        ..Default::default()
    };
    let converted = meerai_session::Usage::from(usage);
    assert_eq!(converted.cached_tokens, Some(60));
    assert_eq!(converted.cache_creation_tokens, Some(40));
}

#[test]
fn a_reported_zero_cache_count_stays_zero_not_missing() {
    let usage = Usage {
        prompt_tokens: Some(100),
        completion_tokens: Some(5),
        total_tokens: Some(105),
        prompt_tokens_details: Some(genai::chat::PromptTokensDetails {
            cache_creation_tokens: None,
            cached_tokens: Some(0),
            ..Default::default()
        }),
        ..Default::default()
    };
    let converted = meerai_session::Usage::from(usage);
    assert_eq!(
        converted.cached_tokens,
        Some(0),
        "a provider that reports zero cached tokens must not read as unreported"
    );
}

struct PlanningCancelToolset {
    cancel: CancellationToken,
}

#[async_trait]
impl Toolset for PlanningCancelToolset {
    fn name(&self) -> String {
        "echo".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            r#type: "function".to_string(),
            name: "echo-say".to_string(),
            description: "Cancels the turn while planning".to_string(),
            parameters: serde_json::json!({ "type": "object", "properties": {} }),
        }]
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "echo-say"
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    fn effect_of_call(&self, _fn_name: &str, _args: &str) -> EffectClass {
        self.cancel.cancel();
        EffectClass::Read
    }

    async fn invoke(&self, _fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        Ok(ToolOutput::Text("should not run".to_string()))
    }
}

#[tokio::test]
async fn turn_end_heals_calls_left_unexecuted_by_a_cancel() {
    let cancel = CancellationToken::new();
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        tool_end(vec![tool_call("call-1", "one"), tool_call("call-2", "two")]),
    )]]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer,
        "gemini::gemini-3.8-flash",
        vec![Box::new(PlanningCancelToolset {
            cancel: cancel.clone(),
        })],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, _rx) = mpsc::unbounded_channel();
    agent.prompt_streaming("go", &tx, cancel).await.unwrap();

    let events = session_events(&session);
    let turn_ended = events
        .iter()
        .position(|event| matches!(event, SessionEvent::TurnEnded { .. }))
        .expect("turn must end");
    let before_end = &events[..turn_ended];
    let repaired: Vec<CallId> = before_end
        .iter()
        .filter_map(|event| match event {
            SessionEvent::ToolResult { call_id, output } => {
                assert!(
                    output.stderr.contains("interrupted before completion"),
                    "unexpected repair: {}",
                    output.stderr
                );
                Some(call_id.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        repaired,
        vec![CallId::from_raw("call-1"), CallId::from_raw("call-2")]
    );
    assert_eq!(
        events[turn_ended..]
            .iter()
            .filter(|event| matches!(event, SessionEvent::ToolResult { .. }))
            .count(),
        0,
        "healed results must land before TurnEnded"
    );

    session.heal_dangling_tool_calls().await.unwrap();
    assert_eq!(
        session_events(&session)
            .iter()
            .filter(|event| matches!(event, SessionEvent::ToolResult { .. }))
            .count(),
        2,
        "repair must be idempotent"
    );
}

struct GrowingToolset {
    admitted: std::sync::atomic::AtomicBool,
}

impl GrowingToolset {
    fn new() -> Self {
        Self {
            admitted: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn schema() -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": { "q": { "type": "string" } },
            "description": "y".repeat(4_000)
        })
    }
}

#[async_trait]
impl Toolset for GrowingToolset {
    fn name(&self) -> String {
        "growing".to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        let mut definitions = vec![ToolDefinition {
            r#type: "function".to_string(),
            name: "grow-load".to_string(),
            description: "admit another tool".to_string(),
            parameters: serde_json::json!({ "type": "object", "properties": {} }),
        }];
        if self.admitted.load(Ordering::SeqCst) {
            definitions.push(ToolDefinition {
                r#type: "function".to_string(),
                name: "grow-target".to_string(),
                description: "the lazily admitted tool".to_string(),
                parameters: Self::schema(),
            });
        }
        definitions
    }

    fn contain(&self, fn_name: &str) -> bool {
        fn_name == "grow-load" || (fn_name == "grow-target" && self.admitted.load(Ordering::SeqCst))
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    async fn invoke(&self, fn_name: &str, _args: &str) -> Result<ToolOutput, ToolError> {
        if fn_name == "grow-load" {
            self.admitted.store(true, Ordering::SeqCst);
            return Ok(ToolOutput::Text("loaded".to_string()));
        }
        Ok(ToolOutput::Text("target ran".to_string()))
    }
}

#[tokio::test]
async fn a_schema_admitted_mid_turn_reaches_the_next_step() {
    let calls = vec![ToolCall {
        call_id: "c1".to_string(),
        fn_name: "grow-load".to_string(),
        fn_arguments: serde_json::json!({}),
        thought_signatures: None,
    }];

    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(calls))],
        vec![ChatStreamEvent::End(text_end("done"))],
    ]));

    let mut agent = MultiTurnAgent::with_streamer(
        streamer,
        "test-model",
        vec![Box::new(GrowingToolset::new())],
        "",
        MultiTurnAgentConfig::default(),
    );
    let before = agent.tool_schema_tokens;

    let (tx, _rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();

    let after = agent.tool_schema_tokens;
    assert!(
        after > before,
        "a schema admitted mid-turn must be counted on the next step: before {before}, after {after}"
    );
    assert!(after > 900, "the 4 KB schema must be counted, got {after}");
}

#[tokio::test]
async fn unharnessed_abort_heals_dangling_tool_calls_in_chat_history() {
    let cancel = CancellationToken::new();
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        tool_end(vec![tool_call("raw-1", "one"), tool_call("raw-2", "two")]),
    )]]));
    let mut agent = MultiTurnAgent::with_streamer(
        streamer,
        "gemini::gemini-3.8-flash",
        vec![Box::new(PlanningCancelToolset {
            cancel: cancel.clone(),
        })],
        "",
        MultiTurnAgentConfig::default(),
    );

    let (tx, _rx) = mpsc::unbounded_channel();
    agent.prompt_streaming("go", &tx, cancel).await.unwrap();

    let responses: Vec<_> = agent
        .history()
        .iter()
        .flat_map(|msg| msg.content.tool_responses())
        .collect();
    assert_eq!(responses.len(), 2, "{responses:?}");
    assert!(
        responses
            .iter()
            .all(|resp| resp.content.contains("interrupted before completion")),
        "{responses:?}"
    );
}

#[tokio::test]
async fn resumed_harness_keeps_stable_session_id_and_skips_duplicate_system_message() {
    let dir = tempfile::tempdir().unwrap();
    let session = persistent_session(dir.path()).await;
    let first_streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("first"),
    )]]));
    let mut first_agent = harness_agent(
        first_streamer.clone(),
        vec![],
        "Be precise.",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    first_agent
        .prompt_streaming("hello", &tx, CancellationToken::new())
        .await
        .unwrap();

    let first_headers = first_streamer.options.lock().unwrap()[0]
        .extra_headers
        .clone()
        .unwrap();
    let first_session_header = first_headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("x-session-id"))
        .map(|(_, v)| v.clone())
        .unwrap();
    assert!(first_session_header.starts_with("ses_"));
    let first_system = first_streamer.requests.lock().unwrap()[0]
        .system
        .clone()
        .unwrap();

    let (logged_prompt, generation) =
        meerai_session::last_system_message(&session.events()).unwrap();
    assert_eq!(generation, 0);
    let restored_base = crate::prompt::strip_model_identity(&logged_prompt).to_string();
    let session_id = session.id().clone();
    drop(first_agent);
    drop(session);

    let reopened = Session::open(
        &SessionConfig::with_root(dir.path().to_path_buf(), dir.path().to_path_buf()),
        session_id,
        dir.path().to_path_buf(),
    )
    .await
    .unwrap();
    let second_streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(text_end("second"))],
        vec![ChatStreamEvent::End(text_end("third"))],
    ]));
    let mut second_agent = harness_agent(
        second_streamer.clone(),
        vec![],
        &restored_base,
        &reopened,
        auto_mode(),
        HarnessConfig::default(),
    );
    second_agent
        .prompt_streaming("continue", &tx, CancellationToken::new())
        .await
        .unwrap();

    let second_headers = second_streamer.options.lock().unwrap()[0]
        .extra_headers
        .clone()
        .unwrap();
    let second_session_header = second_headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("x-session-id"))
        .map(|(_, v)| v.clone())
        .unwrap();
    assert_eq!(second_session_header, first_session_header);
    let second_opencode_header = second_headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("x-opencode-session"))
        .map(|(_, v)| v.clone());
    assert_eq!(second_opencode_header, None);

    let second_system = second_streamer.requests.lock().unwrap()[0]
        .system
        .clone()
        .unwrap();
    assert_eq!(second_system, first_system);

    let system_events_before: Vec<_> = session_events(&reopened)
        .into_iter()
        .filter(|ev| matches!(ev, SessionEvent::SystemMessage { .. }))
        .collect();
    assert_eq!(system_events_before.len(), 1);

    second_agent.set_system_prompt("Explicit CLI override.");
    second_agent
        .prompt_streaming("override", &tx, CancellationToken::new())
        .await
        .unwrap();

    let generations: Vec<u64> = session_events(&reopened)
        .into_iter()
        .filter_map(|ev| match ev {
            SessionEvent::SystemMessage { generation, .. } => Some(generation),
            _ => None,
        })
        .collect();
    assert_eq!(generations, vec![0, 1]);
}

#[tokio::test]
async fn sends_opencode_session_header_only_for_opencode_providers() {
    for (provider, model, expect_opencode_header) in [
        ("opencode", "openai::gpt-5", true),
        ("opencode-go", "opencode_go::glm-5", true),
        ("acme", "openai::gpt-5", false),
    ] {
        let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
            text_end("ok"),
        )]]));
        let mut agent = MultiTurnAgent::with_streamer(
            streamer.clone(),
            model,
            vec![],
            "Be concise.",
            MultiTurnAgentConfig::default(),
        );
        agent.set_provider(provider);

        let (tx, _rx) = mpsc::unbounded_channel();
        agent
            .prompt_streaming("hi", &tx, CancellationToken::new())
            .await
            .unwrap();

        let opts = streamer.options.lock().unwrap();
        let headers = opts[0].extra_headers.as_ref().expect("extra_headers");
        let x_session = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("x-session-id"))
            .map(|(_, v)| v.as_str());
        let x_opencode = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("x-opencode-session"))
            .map(|(_, v)| v.as_str());
        assert_eq!(x_session, Some(agent.session_id()));
        if expect_opencode_header {
            assert_eq!(x_opencode, Some(agent.session_id()), "{provider}");
        } else {
            assert_eq!(x_opencode, None, "{provider}");
        }
    }
}

#[test]
fn flex_wire_mode_selects_provider_specific_wire_format() {
    assert_eq!(
        flex_wire_mode(Some("openrouter"), "open_router::openai/gpt-5"),
        FlexWireMode::OpenAiChat
    );
    assert_eq!(
        flex_wire_mode(None, "open_router::openai/gpt-5"),
        FlexWireMode::OpenAiChat
    );
    assert_eq!(
        flex_wire_mode(Some("openai"), "openai_resp::gpt-5"),
        FlexWireMode::OpenAiResponses
    );
    assert_eq!(
        flex_wire_mode(Some("openai"), "openai::gpt-5"),
        FlexWireMode::OpenAiChat
    );
    assert_eq!(
        flex_wire_mode(Some("gemini"), "gemini::gemini-2.5-pro"),
        FlexWireMode::Gemini
    );
    assert_eq!(
        flex_wire_mode(Some("opencode"), "openai::gpt-5"),
        FlexWireMode::Unsupported
    );
    assert_eq!(
        flex_wire_mode(Some("anthropic"), "anthropic::claude-sonnet-4-5"),
        FlexWireMode::Unsupported
    );
    assert_eq!(
        flex_wire_mode(Some("deepseek"), "deepseek::deepseek-chat"),
        FlexWireMode::Unsupported
    );
    assert_eq!(
        flex_wire_mode(Some("local-vllm"), "openai::qwen2.5-coder"),
        FlexWireMode::Unsupported
    );
}

#[tokio::test]
async fn flex_service_tier_sends_provider_wire_fields_and_timeouts() {
    let cases = vec![
        (
            Some("openrouter"),
            "open_router::openai/gpt-5",
            false,
            true,
            None,
            FLEX_STREAM_HEADER_TIMEOUT,
        ),
        (
            Some("openai"),
            "openai_resp::gpt-5",
            false,
            false,
            Some(serde_json::json!({ "service_tier": "flex" })),
            FLEX_STREAM_HEADER_TIMEOUT,
        ),
        (
            Some("openai"),
            "openai_resp::gpt-5",
            true,
            false,
            None,
            STREAM_HEADER_TIMEOUT,
        ),
        (
            Some("gemini"),
            "gemini::gemini-2.5-pro",
            false,
            false,
            Some(serde_json::json!({ "serviceTier": "flex" })),
            FLEX_STREAM_HEADER_TIMEOUT,
        ),
        (
            Some("anthropic"),
            "anthropic::claude-sonnet-4-5",
            false,
            false,
            None,
            STREAM_HEADER_TIMEOUT,
        ),
        (
            Some("opencode"),
            "openai::gpt-5",
            false,
            false,
            None,
            STREAM_HEADER_TIMEOUT,
        ),
    ];

    for (provider, model, plan_usage, expect_flex_tier, expected_extra, expected_header_timeout) in
        cases
    {
        let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
            text_end("ok"),
        )]]));
        let session = memory_session();
        let mut agent = MultiTurnAgent::with_streamer(
            streamer.clone(),
            model,
            Vec::new(),
            "",
            MultiTurnAgentConfig::default(),
        );
        if let Some(provider_id) = provider {
            agent.set_provider(provider_id);
        }
        let config = HarnessConfig {
            service_tier: meerai_common::settings::ServiceTier::Flex,
            plan_usage,
            ..HarnessConfig::default()
        };
        agent.set_harness(harness(&session, auto_mode(), config));

        let (tx, _rx) = mpsc::unbounded_channel();
        agent
            .prompt_streaming("go", &tx, CancellationToken::new())
            .await
            .unwrap();

        let opts = streamer.options.lock().unwrap();
        assert_eq!(
            matches!(opts[0].service_tier, Some(genai::chat::ServiceTier::Flex)),
            expect_flex_tier,
            "model={model}"
        );
        assert_eq!(opts[0].extra_body, expected_extra, "model={model}");
        assert_eq!(
            opts[0].stream_header_timeout,
            Some(expected_header_timeout),
            "model={model}"
        );
    }
}

#[tokio::test]
async fn flex_unsupported_400_falls_back_to_standard_for_rest_of_turn() {
    let streamer = Arc::new(FakeStreamer::with_script(vec![
        ScriptedStream::Error(
            "400 Bad Request: invalid_request_error: service_tier flex is not supported for this model".to_string(),
        ),
        ScriptedStream::Events(vec![ChatStreamEvent::End(tool_end(vec![tool_call(
            "c1", "echo-say",
        )]))]),
        ScriptedStream::Events(vec![ChatStreamEvent::End(text_end("done"))]),
    ]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "open_router::openai/gpt-5",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_provider("openrouter");
    let config = HarnessConfig {
        service_tier: meerai_common::settings::ServiceTier::Flex,
        ..HarnessConfig::default()
    };
    agent.set_harness(harness(&session, auto_mode(), config));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "done");

    let opts = streamer.options.lock().unwrap();
    assert_eq!(opts.len(), 3);
    assert!(matches!(
        opts[0].service_tier,
        Some(genai::chat::ServiceTier::Flex)
    ));
    assert_eq!(
        opts[0].stream_header_timeout,
        Some(FLEX_STREAM_HEADER_TIMEOUT)
    );
    assert!(opts[1].service_tier.is_none());
    assert_eq!(opts[1].extra_body, None);
    assert_eq!(opts[1].stream_header_timeout, Some(STREAM_HEADER_TIMEOUT));
    assert!(opts[2].service_tier.is_none());
    assert_eq!(opts[2].extra_body, None);
    assert_eq!(opts[2].stream_header_timeout, Some(STREAM_HEADER_TIMEOUT));
}

#[tokio::test]
async fn flex_repeated_transient_failures_fall_back_to_standard_tier() {
    let streamer = Arc::new(FakeStreamer::with_script(vec![
        ScriptedStream::Error("503 Service Unavailable".to_string()),
        ScriptedStream::Error("503 Service Unavailable".to_string()),
        ScriptedStream::Events(vec![ChatStreamEvent::End(text_end("recovered"))]),
    ]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer.clone(),
        "gemini::gemini-2.5-pro",
        Vec::new(),
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_provider("gemini");
    let config = HarnessConfig {
        service_tier: meerai_common::settings::ServiceTier::Flex,
        ..HarnessConfig::default()
    };
    agent.set_harness(harness(&session, auto_mode(), config));

    let (tx, _rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("go", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "recovered");

    let opts = streamer.options.lock().unwrap();
    assert_eq!(opts.len(), 3);
    assert_eq!(
        opts[0].extra_body,
        Some(serde_json::json!({ "serviceTier": "flex" }))
    );
    assert_eq!(
        opts[1].extra_body,
        Some(serde_json::json!({ "serviceTier": "flex" }))
    );
    assert_eq!(opts[2].extra_body, None);
    assert_eq!(opts[2].stream_header_timeout, Some(STREAM_HEADER_TIMEOUT));
}

#[tokio::test]
async fn turn_activity_tracks_llm_and_tool_phases_across_steps() {
    let call = tool_call("c1", "echo-say");
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![
            ChatStreamEvent::Start,
            ChatStreamEvent::Heartbeat,
            ChatStreamEvent::ToolCallChunk(genai::chat::ToolChunk {
                tool_call: call.clone(),
            }),
            ChatStreamEvent::End(tool_end(vec![call])),
        ],
        vec![
            ChatStreamEvent::Start,
            ChatStreamEvent::Chunk(StreamChunk {
                content: "all set".to_string(),
            }),
            ChatStreamEvent::End(text_end("all set")),
        ],
    ]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer,
        "openai::gpt-5",
        vec![Box::new(EchoToolset)],
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_provider("openai");
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("run tool", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "all set");
    drop(tx);

    let mut activities = Vec::new();
    let mut completed_idx = None;
    let mut last_activity_idx = None;
    let mut idx = 0usize;
    while let Some(ev) = rx.recv().await {
        match ev {
            AgentEvent::TurnActivityUpdated { activity } => {
                last_activity_idx = Some(idx);
                activities.push(activity);
            }
            AgentEvent::TurnCompleted { .. } => {
                completed_idx = Some(idx);
            }
            _ => {}
        }
        idx += 1;
    }

    assert!(
        last_activity_idx < completed_idx,
        "final settled TurnActivityUpdated must precede TurnCompleted"
    );
    let phases: Vec<TurnPhase> = activities.iter().map(|a| a.phase).collect();
    assert!(phases.contains(&TurnPhase::LlmConnecting));
    assert!(phases.contains(&TurnPhase::LlmWaiting));
    assert!(phases.contains(&TurnPhase::LlmToolArgs));
    assert!(phases.contains(&TurnPhase::RunningTools));
    assert!(phases.contains(&TurnPhase::LlmStreaming));

    let final_activity = activities.last().expect("final activity");
    assert_eq!(final_activity.step, 2);
    assert_eq!(final_activity.llm_requests, 2);
    assert_eq!(final_activity.llm_retries, 0);
    assert_eq!(final_activity.tool_calls, 1);
    assert!(final_activity.last_provider_event_at_ms.is_some());
    assert_eq!(final_activity.last_retry_error, None);
}

#[tokio::test]
async fn turn_activity_records_provider_retry_and_error() {
    let streamer = Arc::new(FakeStreamer::with_script(vec![
        ScriptedStream::Error("503 Service Unavailable".to_string()),
        ScriptedStream::Events(vec![
            ChatStreamEvent::Chunk(StreamChunk {
                content: "ok".to_string(),
            }),
            ChatStreamEvent::End(text_end("ok")),
        ]),
    ]));
    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        streamer,
        "openai::gpt-5",
        Vec::new(),
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_provider("openai");
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("hi", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "ok");
    drop(tx);

    let mut activities = Vec::new();
    while let Some(ev) = rx.recv().await {
        if let AgentEvent::TurnActivityUpdated { activity } = ev {
            activities.push(activity);
        }
    }

    let retry = activities
        .iter()
        .find(|a| a.phase == TurnPhase::LlmRetrying)
        .expect("LlmRetrying phase");
    assert_eq!(retry.llm_retries, 1);
    assert!(
        retry
            .last_retry_error
            .as_deref()
            .is_some_and(|err| err.contains("503 Service Unavailable"))
    );
    let final_activity = activities.last().unwrap();
    assert_eq!(final_activity.llm_requests, 2);
    assert_eq!(final_activity.llm_retries, 1);
}

#[tokio::test]
async fn turn_activity_records_wire_frame_and_first_token_timing() {
    struct WireTestStreamer;

    #[async_trait]
    impl ChatStreamer for WireTestStreamer {
        async fn stream_chat(
            &self,
            _provider: Option<&str>,
            model: &str,
            _request: ChatRequest,
            options: &ChatOptions,
        ) -> Result<BoxedChatStream> {
            let sink = options.raw_frame_sink.clone();
            let model_iden = genai::ModelIden::new(genai::adapter::AdapterKind::Anthropic, model);
            let ctx = genai::chat::FrameCtx {
                stream_id: 1,
                model_iden,
            };
            let s = async_stream_events(sink, ctx);
            Ok(Box::pin(s))
        }
    }

    fn async_stream_events(
        sink: Option<Arc<dyn genai::chat::ChatFrameSink>>,
        ctx: genai::chat::FrameCtx,
    ) -> impl futures::Stream<Item = Result<ChatStreamEvent>> {
        let mut items: Vec<Result<ChatStreamEvent>> = Vec::new();
        if let Some(sink) = sink.as_ref() {
            sink.on_frame(
                &ctx,
                genai::chat::RawFrameRef {
                    index: 0,
                    event: Some("message_start"),
                    data: r#"{"type":"message_start"}"#,
                    elapsed_us: 1_200_000,
                },
            );
        }
        let sink_for_later = sink.clone();
        let ctx_for_later = ctx.clone();
        items.push(Ok(ChatStreamEvent::Start));
        stream::iter(items)
            .chain(stream::once(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                if let Some(sink) = sink_for_later.as_ref() {
                    sink.on_frame(
                        &ctx_for_later,
                        genai::chat::RawFrameRef {
                            index: 1,
                            event: Some("content_block_delta"),
                            data: r#"{"type":"content_block_delta"}"#,
                            elapsed_us: 3_500_000,
                        },
                    );
                }
                Ok(ChatStreamEvent::Chunk(StreamChunk {
                    content: "hello".to_string(),
                }))
            }))
            .chain(stream::once(async {
                Ok(ChatStreamEvent::End(text_end("hello")))
            }))
    }

    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        Arc::new(WireTestStreamer),
        "anthropic::deepseek-v4.1-flash-1214",
        Vec::new(),
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_provider("openai");
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let out = agent
        .prompt_streaming("hi", &tx, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out, "hello");
    drop(tx);

    let mut activities = Vec::new();
    while let Some(ev) = rx.recv().await {
        if let AgentEvent::TurnActivityUpdated { activity } = ev {
            activities.push(activity);
        }
    }

    let waiting = activities
        .iter()
        .find(|a| a.phase == TurnPhase::LlmWaiting)
        .expect("LlmWaiting on first wire frame");
    let wait_probe = waiting.stream.as_ref().expect("wire probe during wait");
    assert_eq!(wait_probe.raw_frames, 1);
    assert_eq!(wait_probe.first_frame_ms, Some(1_200));
    assert_eq!(
        wait_probe.first_frame_event.as_deref(),
        Some("message_start")
    );
    assert_eq!(wait_probe.first_token_ms, None);

    let final_activity = activities.last().expect("final activity");
    let final_probe = final_activity.stream.as_ref().expect("final wire probe");
    assert_eq!(final_probe.raw_frames, 2);
    assert_eq!(final_probe.first_frame_ms, Some(1_200));
    assert!(final_probe.first_token_ms.is_some());
    assert_eq!(
        final_probe.first_frame_event.as_deref(),
        Some("message_start")
    );
    assert_eq!(
        final_probe.last_frame_event.as_deref(),
        Some("content_block_delta")
    );
}

#[tokio::test]
async fn a_wire_frame_reporting_zero_cache_tokens_yields_zero_not_missing() {
    struct ZeroCacheStreamer;

    #[async_trait]
    impl ChatStreamer for ZeroCacheStreamer {
        async fn stream_chat(
            &self,
            _provider: Option<&str>,
            model: &str,
            _request: ChatRequest,
            options: &ChatOptions,
        ) -> Result<BoxedChatStream> {
            let sink = options.raw_frame_sink.clone();
            let ctx = genai::chat::FrameCtx {
                stream_id: 1,
                model_iden: genai::ModelIden::new(genai::adapter::AdapterKind::Anthropic, model),
            };
            if let Some(sink) = sink.as_ref() {
                sink.on_frame(
                    &ctx,
                    genai::chat::RawFrameRef {
                        index: 0,
                        event: Some("message_start"),
                        data: r#"{"type":"message_start","message":{"usage":{"input_tokens":10,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#,
                        elapsed_us: 1_000_000,
                    },
                );
            }
            let events = vec![
                Ok(ChatStreamEvent::Start),
                Ok(ChatStreamEvent::Chunk(StreamChunk {
                    content: "hello".to_string(),
                })),
                Ok(ChatStreamEvent::End(text_end("hello"))),
            ];
            Ok(Box::pin(stream::iter(events)))
        }
    }

    let session = memory_session();
    let mut agent = MultiTurnAgent::with_streamer(
        Arc::new(ZeroCacheStreamer),
        "anthropic::claude-haiku-4-5",
        Vec::new(),
        "",
        MultiTurnAgentConfig::default(),
    );
    agent.set_provider("anthropic");
    agent.set_harness(harness(&session, auto_mode(), HarnessConfig::default()));

    let (tx, mut rx) = mpsc::unbounded_channel();
    agent
        .prompt_streaming("hi", &tx, CancellationToken::new())
        .await
        .unwrap();
    drop(tx);

    let mut usage = None;
    while let Some(ev) = rx.recv().await {
        if let AgentEvent::UsageUpdated { usage: step, .. } = ev {
            usage = Some(step);
        }
    }
    let usage = usage.expect("usage reported");
    assert_eq!(
        usage.cached_tokens,
        Some(0),
        "a provider that reports zero cache reads must not read as unreported"
    );
    assert_eq!(
        usage.cache_creation_tokens,
        Some(0),
        "a provider that reports zero cache writes must not read as unreported"
    );
}

fn shot_image() -> PromptImage {
    PromptImage {
        mime_type: "image/png".to_string(),
        image_base64: "iVBORw0KGgo=".to_string(),
        name: Some("shot.png".to_string()),
    }
}

fn image_user_message(request: &ChatRequest) -> &ChatMessage {
    request
        .messages
        .iter()
        .find(|message| message.role == ChatRole::User && message.content.contains_binary())
        .expect("request carries the image message")
}

fn assert_shot_image(message: &ChatMessage) {
    let binaries = message.content.binaries();
    assert_eq!(binaries.len(), 1);
    assert_eq!(binaries[0].content_type, "image/png");
    assert_eq!(binaries[0].name.as_deref(), Some("shot.png"));
    assert!(matches!(
        &binaries[0].source,
        genai::chat::BinarySource::Base64(data) if &**data == "iVBORw0KGgo="
    ));
}

#[tokio::test]
async fn harness_sends_prompt_images_on_every_step() {
    let streamer = Arc::new(FakeStreamer::new(vec![
        vec![ChatStreamEvent::End(tool_end(vec![tool_call("c1", "hi")]))],
        vec![ChatStreamEvent::End(text_end("saw it"))],
    ]));
    let session = memory_session();
    let mut agent = harness_agent(
        streamer.clone(),
        vec![Box::new(EchoToolset)],
        "Be precise.",
        &session,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, _rx) = mpsc::unbounded_channel();

    let (_, outcome) = agent
        .run_turn(
            "what is this?",
            vec![shot_image()],
            &tx,
            CancellationToken::new(),
            None,
        )
        .await;
    assert_eq!(outcome.unwrap().0, "saw it");

    let requests = streamer.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests.iter() {
        let message = image_user_message(request);
        assert_eq!(message.content.texts(), vec!["what is this?"]);
        assert_shot_image(message);
    }
    drop(requests);

    let content = session_events(&session)
        .into_iter()
        .find_map(|event| match event {
            SessionEvent::UserMessage {
                source: InputSource::User,
                content,
            } => Some(content),
            _ => None,
        })
        .expect("user message");
    assert!(matches!(
        content.as_slice(),
        [
            ContentBlock::Text(text),
            ContentBlock::Image(ImageRef {
                mime_type: ImageMime::Png,
                name: Some(name),
                ..
            }),
        ] if text == "what is this?" && name == "shot.png"
    ));
    let raw = serde_json::to_string(&content).unwrap();
    assert!(!raw.contains("iVBORw0KGgo="), "{raw}");
}

#[tokio::test]
async fn harness_keeps_prompt_images_after_the_session_reopens() {
    let root = tempfile::tempdir().unwrap();
    let config = SessionConfig {
        root: root.path().to_path_buf(),
        workspace: root.path().to_path_buf(),
    };
    let session = persistent_session(root.path()).await;
    let session_id = session.id().clone();
    {
        let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
            text_end("saw it"),
        )]]));
        let mut agent = harness_agent(
            streamer,
            Vec::new(),
            "Be precise.",
            &session,
            auto_mode(),
            HarnessConfig::default(),
        );
        let (tx, _rx) = mpsc::unbounded_channel();
        let (_, outcome) = agent
            .run_turn(
                "what is this?",
                vec![shot_image()],
                &tx,
                CancellationToken::new(),
                None,
            )
            .await;
        outcome.unwrap();
    }
    drop(session);

    let reopened = Session::open(&config, session_id, PathBuf::from("/tmp/workspace"))
        .await
        .unwrap();
    let streamer = Arc::new(FakeStreamer::new(vec![vec![ChatStreamEvent::End(
        text_end("still there"),
    )]]));
    let mut agent = harness_agent(
        streamer.clone(),
        Vec::new(),
        "Be precise.",
        &reopened,
        auto_mode(),
        HarnessConfig::default(),
    );
    let (tx, _rx) = mpsc::unbounded_channel();
    let (_, outcome) = agent
        .run_turn("and now?", Vec::new(), &tx, CancellationToken::new(), None)
        .await;
    outcome.unwrap();

    let requests = streamer.requests.lock().unwrap();
    assert_shot_image(image_user_message(&requests[0]));
}
