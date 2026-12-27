use super::*;

#[test]
fn agent_event_streaming_updates_transcript_and_status() {
    let (mut app, _rx, _secrets) = test_app();

    let turn_id = TurnId::from_raw("turn-1");
    app.handle_agent_event(AgentEvent::TurnStarted {
        turn_id: turn_id.clone(),
        model: "openai::gpt-4o-mini".to_string(),
    });
    assert!(app.tab().is_running);
    assert_eq!(app.tab().model, "gpt-4o-mini");
    assert_eq!(app.tab().turn_id, Some(turn_id));

    let reasoning_id = ItemId::from_raw("item-reasoning");
    app.handle_agent_event(AgentEvent::ItemStarted {
        item: SessionItem::Reasoning {
            id: reasoning_id.clone(),
            summary: String::new(),
        },
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: reasoning_id,
        delta: ItemDelta::ReasoningSummary("thinking...".to_string()),
    });

    let message_id = ItemId::from_raw("item-message");
    app.handle_agent_event(AgentEvent::ItemStarted {
        item: SessionItem::AgentMessage {
            id: message_id.clone(),
            text: String::new(),
        },
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: message_id.clone(),
        delta: ItemDelta::AgentText("Hello ".to_string()),
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: message_id.clone(),
        delta: ItemDelta::AgentText("world!".to_string()),
    });

    assert_eq!(
        without_timestamps(&app.tab().transcript),
        vec![TranscriptEntry::Assistant {
            text: "Hello world!".to_string(),
            reasoning: "thinking...".to_string(),
            streaming: true,
            at_ms: 0,
            reasoning_expanded: false,
        }]
    );

    let tool_item_id = ItemId::from_raw("item-tool");
    let call_id = meerai_agents::CallId::from_raw("c1");
    app.handle_agent_event(AgentEvent::ItemStarted {
        item: SessionItem::ToolCall {
            id: tool_item_id.clone(),
            call_id: call_id.clone(),
            name: "read_file".to_string(),
            args: "{\"path\":\"Cargo.toml\"}".to_string(),
            effect: EffectClass::Read,
            status: ItemStatus::Proposed,
            output: None,
        },
    });
    assert_eq!(app.tab().active_tool.as_deref(), Some("read_file"));

    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: tool_item_id.clone(),
        delta: ItemDelta::StatusChanged(ItemStatus::InProgress),
    });
    assert_eq!(
        app.tab().transcript.last(),
        Some(&TranscriptEntry::ToolCall(ToolCallEntry {
            call_id: "c1".to_string(),
            name: "read_file".to_string(),
            args: "{\"path\":\"Cargo.toml\"}".to_string(),
            status: ToolCallStatus::Running,
            output: None,
            expanded: false,
        }))
    );

    app.handle_agent_event(AgentEvent::ItemCompleted {
        item: SessionItem::ToolCall {
            id: tool_item_id,
            call_id,
            name: "read_file".to_string(),
            args: "{\"path\":\"Cargo.toml\"}".to_string(),
            effect: EffectClass::Read,
            status: ItemStatus::Succeeded,
            output: Some("ok".to_string()),
        },
    });
    assert!(app.tab().active_tool.is_none());
    assert_eq!(
        app.tab().transcript.last(),
        Some(&TranscriptEntry::ToolCall(ToolCallEntry {
            call_id: "c1".to_string(),
            name: "read_file".to_string(),
            args: "{\"path\":\"Cargo.toml\"}".to_string(),
            status: ToolCallStatus::Succeeded,
            output: Some("ok".to_string()),
            expanded: false,
        }))
    );

    app.handle_agent_event(AgentEvent::UsageUpdated {
        usage: Usage {
            prompt_tokens: Some(120),
            completion_tokens: Some(30),
            total_tokens: Some(150),
            cached_tokens: None,
            cache_creation_tokens: None,
        },
        cumulative: Usage {
            prompt_tokens: Some(120),
            completion_tokens: Some(30),
            total_tokens: Some(150),
            cached_tokens: None,
            cache_creation_tokens: None,
        },
        est_cost_usd: None,
        tokens_per_sec: None,
    });
    assert_eq!(app.tab().usage.total_tokens, Some(150));
    assert_eq!(app.tab().metrics.session_total_tokens, 150);

    app.handle_agent_event(AgentEvent::ItemCompleted {
        item: SessionItem::AgentMessage {
            id: ItemId::from_raw("item-done"),
            text: "Done".to_string(),
        },
    });
    app.handle_agent_event(AgentEvent::TurnCompleted {
        turn_id: TurnId::from_raw("turn-1"),
        reason: TurnEndReason::Completed,
    });
    assert!(!app.tab().is_running);
    assert_eq!(app.tab().metrics.turn_count, 1);
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::Assistant { text, .. }) if text == "Done"
    ));

    app.handle_agent_event(AgentEvent::Error {
        code: ErrorCode::Provider,
        message: "boom".to_string(),
    });
    assert_eq!(
        app.tab().transcript.last(),
        Some(&TranscriptEntry::Error {
            text: "provider error: boom".to_string(),
            expanded: false,
        })
    );
}

#[test]
fn authoritative_agent_message_replaces_streamed_text() {
    let (mut app, _rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::TurnStarted {
        turn_id: TurnId::from_raw("turn-authoritative"),
        model: "openai::gpt-4o-mini".to_string(),
    });

    let id = ItemId::from_raw("item-message-authoritative");
    app.handle_agent_event(AgentEvent::ItemStarted {
        item: SessionItem::AgentMessage {
            id: id.clone(),
            text: String::new(),
        },
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: id.clone(),
        delta: ItemDelta::AgentText("streamed draft".to_string()),
    });
    app.handle_agent_event(AgentEvent::ItemCompleted {
        item: SessionItem::AgentMessage {
            id: id.clone(),
            text: "final answer".to_string(),
        },
    });
    assert_eq!(
        without_timestamps(&app.tab().transcript),
        vec![TranscriptEntry::Assistant {
            text: "final answer".to_string(),
            reasoning: String::new(),
            streaming: false,
            at_ms: 0,
            reasoning_expanded: false,
        }]
    );

    let empty_id = ItemId::from_raw("item-message-empty");
    app.handle_agent_event(AgentEvent::ItemStarted {
        item: SessionItem::AgentMessage {
            id: empty_id.clone(),
            text: String::new(),
        },
    });
    app.handle_agent_event(AgentEvent::ItemDelta {
        item_id: empty_id.clone(),
        delta: ItemDelta::AgentText("kept stream".to_string()),
    });
    app.handle_agent_event(AgentEvent::ItemCompleted {
        item: SessionItem::AgentMessage {
            id: empty_id,
            text: String::new(),
        },
    });
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::Assistant { text, .. }) if text == "kept stream"
    ));
}
