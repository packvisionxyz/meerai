use super::*;

#[test]
fn ctrl_shortcuts_open_menus_and_reports_missing_diff() {
    let (mut app, _rx, _secrets) = test_app();

    app.handle_key_event(key_mod(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(matches!(app.modal, Some(ActiveModal::SessionSelect { .. })));
    app.modal = None;

    app.handle_key_event(key_mod(KeyCode::Char('o'), KeyModifiers::CONTROL));
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));
    app.modal = None;

    app.handle_key_event(key_mod(KeyCode::Char('a'), KeyModifiers::CONTROL));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderSelect { .. })
    ));
    app.modal = None;

    app.handle_key_event(key_mod(KeyCode::Char('e'), KeyModifiers::CONTROL));
    assert_eq!(
        app.status_notice.as_deref(),
        Some("No file changes to review")
    );

    app.file_changes.push(crate::FileChangeEntry {
        status: "M".to_string(),
        path: "src/lib.rs".to_string(),
        staged: false,
        unstaged: true,
    });
    app.handle_key_event(key_mod(KeyCode::Char('e'), KeyModifiers::CONTROL));
    assert!(matches!(app.modal, Some(ActiveModal::DiffView { .. })));
}

#[test]
fn slash_command_handling() {
    let (mut app, mut rx, _secrets) = test_app();

    type_text(&mut app, "/help");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text }) if text.contains("/connect")
    ));

    type_text(&mut app, "/model gemini-3.1-pro-preview");
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(app.tab().model, "gemini-3.1-pro-preview");
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetModel {
            model: "gemini::gemini-3.1-pro-preview".to_string(),
            provider: Some("gemini".to_string()),
            context_window_tokens: Some(1_048_576),
            effort_levels: Some(vec![
                meerai_common::settings::EffortLevel::Low,
                meerai_common::settings::EffortLevel::Medium,
                meerai_common::settings::EffortLevel::High,
            ]),
        }
    );
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::SetPlanUsage { .. }
    ));

    type_text(&mut app, "/clear");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.tab().transcript.is_empty());

    app.tab_mut().is_running = true;
    type_text(&mut app, "/cancel");
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(rx.try_recv().unwrap(), AgentCommand::Cancel);

    type_text(&mut app, "/reset");
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(rx.try_recv().unwrap(), AgentCommand::Reset);
    assert!(!app.tab().is_running);

    type_text(&mut app, "/quit");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.should_quit);
    assert_eq!(rx.try_recv().unwrap(), AgentCommand::Quit);
}

#[test]
fn help_lists_the_agents_and_skills_pickers() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/help");
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text })
            if text.contains("/agent <id>")
                && text.contains("@agent/<id>")
                && text.contains("/agents")
                && text.contains("/skills")
    ));
}

#[test]
fn agent_command_sends_instructions_and_syncs_model() {
    let (mut app, mut rx, _secrets) = test_app();
    app.agents = vec![sample_agent(
        "reviewer",
        DefinitionSource::Agents,
        Some("Reviews changes"),
        Some("gemini-3.1-pro-preview"),
        "Review the diff.",
    )];

    submit(&mut app, "/agent reviewer");
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::ApplyAgent {
            name: "reviewer".to_string(),
            instructions: "Review the diff.".to_string(),
            model: Some("gemini::gemini-3.1-pro-preview".to_string()),
            context_window_tokens: Some(1_048_576),
            effort_levels: Some(vec![
                meerai_common::settings::EffortLevel::Low,
                meerai_common::settings::EffortLevel::Medium,
                meerai_common::settings::EffortLevel::High,
            ]),
        }
    );
    assert_eq!(app.tab().model, "gemini-3.1-pro-preview");
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text })
            if text == "Applied agent reviewer (.agents)."
    ));
}

#[test]
fn skill_command_sends_body() {
    let (mut app, mut rx, _secrets) = test_app();
    app.skills = vec![sample_skill(
        "explore",
        DefinitionSource::Claude,
        Some("Search"),
        "Read-only exploration.",
    )];

    submit(&mut app, "/skill explore");
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::ApplySkill {
            name: "explore".to_string(),
            instructions: "Read-only exploration.".to_string(),
        }
    );
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text })
            if text == "Applied skill explore (.claude)."
    ));
}

#[test]
fn unknown_definition_ids_error_and_send_nothing() {
    let (mut app, mut rx, _secrets) = test_app();
    app.agents = vec![sample_agent(
        "reviewer",
        DefinitionSource::Agents,
        None,
        None,
        "Review.",
    )];
    app.skills = vec![sample_skill(
        "explore",
        DefinitionSource::Agents,
        None,
        "Explore.",
    )];

    submit(&mut app, "/agent missing");
    assert!(rx.try_recv().is_err());
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text })
            if text.contains("Unknown agent: missing") && text.contains("reviewer")
    ));

    submit(&mut app, "/agent");
    assert!(rx.try_recv().is_err());
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text })
            if text.contains("Usage: /agent <id>") && text.contains("reviewer")
    ));

    submit(&mut app, "/skill missing");
    assert!(rx.try_recv().is_err());
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text })
            if text.contains("Unknown skill: missing") && text.contains("explore")
    ));

    submit(&mut app, "/skill");
    assert!(rx.try_recv().is_err());
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text })
            if text.contains("Usage: /skill <id>") && text.contains("explore")
    ));
}

#[test]
fn skills_and_agents_commands_open_filtered_mentions() {
    let (mut app, _rx, _secrets) = test_app();
    app.agents = vec![sample_agent(
        "reviewer",
        DefinitionSource::Agents,
        Some("Reviews changes"),
        None,
        "Review.",
    )];
    app.skills = vec![sample_skill(
        "orchestrate",
        DefinitionSource::Agents,
        Some("Plan a change"),
        "Plan.",
    )];

    submit(&mut app, "/skills");
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Packs {
            tab: PackTab::Definitions,
            ..
        })
    ));

    app.modal = None;
    app.tab_mut().input.clear();
    app.tab_mut().cursor = 0;
    app.completion.reset();

    submit(&mut app, "/agents");
    assert_eq!(app.tab().input, "@agent/");
    assert!(app.completion.is_active());
    assert!(
        app.completion
            .items()
            .iter()
            .all(|item| item.item_kind == CompletionItemKind::Agent)
    );
    assert_eq!(app.completion.items()[0].label, "reviewer");
}

#[test]
fn agent_model_with_provider_prefix_is_not_applied() {
    let (mut app, mut rx, _secrets) = test_app();
    app.agents = vec![sample_agent(
        "reviewer",
        DefinitionSource::Claude,
        None,
        Some("openrouter:deepseek-v4.1"),
        "Review.",
    )];

    submit(&mut app, "/agent reviewer");
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::ApplyAgent {
            name: "reviewer".to_string(),
            instructions: "Review.".to_string(),
            model: None,
            context_window_tokens: None,
            effort_levels: None,
        }
    );
    assert_eq!(app.tab().model, "gemini-3.8-flash");
    assert!(app.tab().transcript.iter().any(|entry| matches!(
        entry,
        TranscriptEntry::System { text } if text.contains("implies a provider change")
    )));
}

#[test]
fn compact_and_mode_commands_emit_agent_commands() {
    let (mut app, mut rx, _secrets) = test_app();

    type_text(&mut app, "/compact");
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Compact {
            focus: None,
            from_turn_id: None,
        }
    );
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text }) if text.contains("Compaction requested")
    ));

    type_text(&mut app, "/mode ");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(rx.try_recv().is_err());
    assert_eq!(app.tab().approval_mode, ApprovalMode::Ask);
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text }) if text == "Approval mode: ask"
    ));

    type_text(&mut app, "/mode auto");
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetPermissionMode(ApprovalMode::Auto)
    );
    assert_eq!(app.tab().approval_mode, ApprovalMode::Auto);

    type_text(&mut app, "/mode nonsense");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(rx.try_recv().is_err());
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::Error { text, .. }) if text.contains("Invalid mode")
    ));
}

#[test]
fn shift_tab_cycles_approval_modes() {
    let (mut app, mut rx, _secrets) = test_app();
    assert_eq!(app.tab().approval_mode, ApprovalMode::Ask);

    app.handle_key_event(key(KeyCode::BackTab));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetPermissionMode(ApprovalMode::Auto)
    );
    assert_eq!(app.tab().approval_mode, ApprovalMode::Auto);
    assert_eq!(app.status_notice.as_deref(), Some("Approval mode: auto"));

    app.handle_key_event(key(KeyCode::BackTab));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetPermissionMode(ApprovalMode::Plan)
    );
    assert_eq!(app.tab().approval_mode, ApprovalMode::Plan);

    app.handle_key_event(key(KeyCode::BackTab));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetPermissionMode(ApprovalMode::Ask)
    );
    assert_eq!(app.tab().approval_mode, ApprovalMode::Ask);
}

#[test]
fn acp_command_requests_an_acp_tab() {
    let (mut app, _rx, _secrets) = test_app();
    app.session_opener = Some(Arc::new(DummySessionOpener));

    submit(&mut app, "/acp");

    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::CreateAcpTab {
            preset: "agy".to_string()
        }]
    );
    assert_eq!(
        app.status_notice.as_deref(),
        Some("Opening ACP session (agy)...")
    );
}

#[test]
fn acp_command_accepts_a_preset_argument() {
    let (mut app, _rx, _secrets) = test_app();
    app.session_opener = Some(Arc::new(DummySessionOpener));

    submit(&mut app, "/acp claude");

    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::CreateAcpTab {
            preset: "claude".to_string()
        }]
    );
    assert_eq!(
        app.status_notice.as_deref(),
        Some("Opening ACP session (claude)...")
    );
}

#[test]
fn connect_and_provider_reject_unknown_arguments() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/connect bogus");
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::Error { text, .. }) if text == "Usage: /connect [custom]"
    ));

    submit(&mut app, "/provider bogus");
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::Error { text, .. }) if text == "Usage: /provider [custom]"
    ));
}

#[test]
fn temp_command_sets_a_value_and_rejects_out_of_range() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/temp 0.7");
    assert_eq!(app.context_temperature, Some(0.7));
    let actions = app.take_pending_session_actions();
    assert_eq!(
        actions,
        vec![PendingSessionAction::SetSampling {
            tab_id: app.tab().tab_id,
            effort: None,
            temperature: Some(0.7),
        }]
    );

    submit(&mut app, "/temp 5");
    assert_eq!(app.context_temperature, Some(0.7));
    assert_eq!(
        app.status_notice.as_deref(),
        Some("Temperature must be between 0.0 and 2.0.")
    );
    assert!(app.take_pending_session_actions().is_empty());
}

#[test]
fn acp_command_requires_a_session_opener() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/acp");

    assert!(app.take_pending_session_actions().is_empty());
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::Error { text, .. }) if text.contains("not available")
    ));
}

#[test]
fn fork_command_requests_a_fork_at_the_latest_turn() {
    let (mut app, _rx, _secrets) = test_app();
    app.session_opener = Some(Arc::new(DummySessionOpener));
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "hello".to_string(),
        at_ms: 0,
    });
    let turn = TurnId::new();
    app.tab_mut().user_turns.insert(0, turn.clone());
    let session_id = app.tab().session_id.clone();

    submit(&mut app, "/fork");

    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::ForkSession {
            session_id,
            turn: Some(turn),
            draft: String::new(),
        }]
    );
    assert_eq!(app.status_notice.as_deref(), Some("Forking session..."));
}

#[test]
fn btw_command_requests_a_transient_read_only_session() {
    let (mut app, _rx, _secrets) = test_app();
    app.session_opener = Some(Arc::new(DummySessionOpener));
    let session_id = app.tab().session_id.clone();

    submit(&mut app, "/btw what changed?");

    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::BtwSession {
            session_id,
            text: "what changed?".to_string(),
        }]
    );
    assert_eq!(app.status_notice.as_deref(), Some("Opening btw..."));
}

#[test]
fn ctrl_p_opens_the_command_palette_and_esc_closes_it() {
    let (mut app, _rx, _secrets) = test_app();
    app.handle_key_event(key_mod(KeyCode::Char('p'), KeyModifiers::CONTROL));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::CommandPalette { .. })
    ));

    app.handle_key_event(key(KeyCode::Esc));
    assert!(app.modal.is_none());
}

#[test]
fn command_palette_filters_and_runs_the_selected_command() {
    let (mut app, _rx, _secrets) = test_app();
    app.handle_key_event(key_mod(KeyCode::Char('p'), KeyModifiers::CONTROL));
    assert!(!app.tab().is_running);

    type_text(&mut app, "sidebar");
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    assert!(!app.show_sidebar);
}

#[test]
fn ctrl_p_moves_the_mention_popup_instead_of_opening_the_palette() {
    let (mut app, _rx, _secrets) = test_app();
    app.agents = vec![
        test_agent_definition("reviewer"),
        test_agent_definition("planner"),
    ];
    type_text(&mut app, "@");
    assert!(app.completion.is_active());
    let before = app.completion.selected();

    app.handle_key_event(key_mod(KeyCode::Char('p'), KeyModifiers::CONTROL));

    assert!(app.modal.is_none());
    assert!(app.completion.is_active());
    assert_ne!(app.completion.selected(), before);
}

fn test_agent_definition(id: &str) -> AgentDefinition {
    AgentDefinition {
        id: id.to_string(),
        source: DefinitionSource::Agents,
        description: None,
        model: None,
        steps: None,
        mode: meerai_common::definitions::AgentMode::All,
        enabled: true,
        permissions: Vec::new(),
        prompt: String::new(),
        path: PathBuf::from(format!(".agents/agents/{id}.md")),
        token_estimate: 0,
        warnings: Vec::new(),
        supporting_files: Vec::new(),
    }
}

#[test]
fn update_command_reports_the_available_version() {
    let (mut app, _rx, _secrets) = test_app();
    app.update_available = Some("9.9.9".to_string());
    app.tab_mut().input = "/update".to_string();
    app.handle_key_event(key(KeyCode::Enter));

    let text = app
        .tab()
        .transcript
        .iter()
        .find_map(|entry| match entry {
            TranscriptEntry::System { text } => Some(text.clone()),
            _ => None,
        })
        .expect("system message");
    assert!(text.contains("9.9.9"), "{text}");
    assert!(text.contains("install.sh"), "{text}");
}

#[test]
fn effort_command_updates_state_queues_sync_and_appears_in_help() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/effort");
    assert!(matches!(app.modal, Some(ActiveModal::Sampling { .. })));
    app.modal = None;

    submit(&mut app, "/effort high");
    assert_eq!(
        app.context_effort,
        Some(meerai_common::settings::EffortLevel::High)
    );
    assert_eq!(app.context_temperature, Some(0.5));
    assert_eq!(
        app.settings.context.as_ref().and_then(|c| c.effort),
        Some(meerai_common::settings::EffortLevel::High)
    );
    assert_eq!(
        app.settings.context.as_ref().and_then(|c| c.temperature),
        None
    );
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::SetSampling {
            tab_id: app.tab().tab_id,
            effort: Some(meerai_common::settings::EffortLevel::High),
            temperature: None,
        }]
    );

    submit(&mut app, "/effort low");
    assert_eq!(
        app.context_effort,
        Some(meerai_common::settings::EffortLevel::Low)
    );
    assert_eq!(app.context_temperature, Some(0.0));
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::SetSampling {
            tab_id: app.tab().tab_id,
            effort: Some(meerai_common::settings::EffortLevel::Low),
            temperature: None,
        }]
    );

    submit(&mut app, "/effort bogus");
    assert_eq!(
        app.context_effort,
        Some(meerai_common::settings::EffortLevel::Low)
    );
    assert!(
        app.status_notice
            .as_deref()
            .is_some_and(|n| n.contains("Unknown effort 'bogus'"))
    );
    assert!(app.take_pending_session_actions().is_empty());

    submit(&mut app, "/help");
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text }) if text.contains("/effort [low|medium|high|xhigh|max]")
    ));
}

#[test]
fn tier_command_shows_updates_and_rejects_unknown_tiers() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/tier");
    assert_eq!(
        app.status_notice.as_deref(),
        Some("Service tier: Standard · use /tier standard|flex")
    );
    assert!(app.take_pending_session_actions().is_empty());

    submit(&mut app, "/tier flex");
    assert_eq!(
        app.settings.context.as_ref().and_then(|c| c.service_tier),
        Some(meerai_common::settings::ServiceTier::Flex)
    );
    assert_eq!(app.status_notice.as_deref(), Some("Service tier: Flex"));
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::SyncContext]
    );

    submit(&mut app, "/tier standard");
    assert_eq!(
        app.settings.context.as_ref().and_then(|c| c.service_tier),
        Some(meerai_common::settings::ServiceTier::Standard)
    );
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::SyncContext]
    );

    submit(&mut app, "/tier bogus");
    assert_eq!(
        app.settings.context.as_ref().and_then(|c| c.service_tier),
        Some(meerai_common::settings::ServiceTier::Standard)
    );
    assert!(
        app.status_notice
            .as_deref()
            .is_some_and(|n| n.contains("Unknown service tier 'bogus'"))
    );
    assert!(app.take_pending_session_actions().is_empty());
}

#[test]
fn loop_command_opens_the_read_only_panel() {
    let (mut app, _rx, _secrets) = test_app();
    app.tab_mut().loop_state = Some(meerai_session::LoopState {
        objective: Some("Ship the change".to_string()),
        items: vec![meerai_session::LoopItem {
            id: 1,
            text: "Fix it".to_string(),
            status: meerai_session::LoopItemStatus::Open,
            ..meerai_session::LoopItem::default()
        }],
        ..meerai_session::LoopState::default()
    });

    type_text(&mut app, "/loop");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(app.modal, Some(ActiveModal::Loop { .. })));

    app.handle_key_event(key(KeyCode::Esc));
    assert!(app.modal.is_none());
}

#[test]
fn loop_resume_sends_the_command_without_opening_the_panel() {
    let (mut app, mut rx, _secrets) = test_app();

    type_text(&mut app, "/loop resume");
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    assert!(matches!(rx.try_recv().unwrap(), AgentCommand::ResumeLoop));
}

#[test]
fn host_action_commands_queue_and_context_is_local() {
    let (mut app, mut rx, _secrets) = test_app();

    type_text(&mut app, "/context");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::InspectContext
    ));
    assert!(matches!(app.modal, Some(ActiveModal::Context(_))));
    app.modal = None;

    type_text(&mut app, "/memory parser");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(app.modal, Some(ActiveModal::Memory { .. })));
    app.modal = None;

    type_text(&mut app, "/routing set build openai::o3 1.5 20000 2");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "/subagent explore find the parser");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "/packs");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(app.modal, Some(ActiveModal::Packs { .. })));
    app.modal = None;

    let actions = app.take_pending_session_actions();
    assert!(matches!(
        actions.first(),
        Some(PendingSessionAction::LoadMemories {
            query: Some(query)
        }) if query == "parser"
    ));
    assert!(matches!(
        actions.get(1),
        Some(PendingSessionAction::HostAction {
            action: meerai_host::HostAction::SetRoute { task_type, provider, model, .. },
            ..
        }) if task_type == "build" && provider == "openai" && model == "o3"
    ));
    assert!(matches!(
        actions.get(2),
        Some(PendingSessionAction::HostAction {
            action: meerai_host::HostAction::SpawnSubagent { spec },
            ..
        }) if spec.agent == "explore" && spec.task == "find the parser"
    ));
    assert!(matches!(
        actions.get(3),
        Some(PendingSessionAction::LoadPacks)
    ));
}

#[test]
fn mcp_command_opens_the_panel_and_the_panel_keys_dispatch_host_actions() {
    let (mut app, _rx, _secrets) = test_app();

    type_text(&mut app, "/mcp");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(
        matches!(app.modal, Some(ActiveModal::McpServers { .. })),
        "bare /mcp must open the servers panel"
    );

    app.handle_key_event(key(KeyCode::Char('r')));
    let actions = app.take_pending_session_actions();
    assert!(
        matches!(
            actions.first(),
            Some(PendingSessionAction::HostAction {
                action: meerai_host::HostAction::McpReload,
                ..
            })
        ),
        "r in the panel must queue a reload, not an unknown-command error"
    );
    assert!(!app.tab().transcript.iter().any(|entry| matches!(
        entry,
        TranscriptEntry::Error { text, .. } if text.contains("Unknown command")
    )));

    app.mcp_servers = vec![crate::app::McpServerView {
        name: "dbx".to_string(),
        kind: "stdio".to_string(),
        status: "needs trust".to_string(),
        tools: Vec::new(),
        error: Some("run /mcp trust".to_string()),
    }];
    app.modal = Some(ActiveModal::McpServers { selected: 0 });
    app.handle_key_event(key(KeyCode::Char('t')));
    let actions = app.take_pending_session_actions();
    assert!(
        matches!(
            actions.first(),
            Some(PendingSessionAction::HostAction {
                action: meerai_host::HostAction::McpTrustProject,
                ..
            })
        ),
        "t in the panel must queue a trust action"
    );
}

#[test]
fn t_in_normal_mode_toggles_the_visible_thought_block() {
    let (mut app, _rx, _secrets) = test_app();
    app.mode = InputMode::Normal;
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "answer".to_string(),
        reasoning: "thinking".to_string(),
        reasoning_expanded: false,
        streaming: false,
        at_ms: 0,
    });
    let index = app.tab().transcript.len() - 1;

    app.handle_key_event(key(KeyCode::Char('t')));
    assert!(matches!(
        app.tab().transcript.get(index),
        Some(TranscriptEntry::Assistant {
            reasoning_expanded: true,
            ..
        })
    ));

    app.handle_key_event(key(KeyCode::Char('t')));
    assert!(matches!(
        app.tab().transcript.get(index),
        Some(TranscriptEntry::Assistant {
            reasoning_expanded: false,
            ..
        })
    ));
}

#[test]
fn effort_and_temperature_change_independently() {
    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/effort high");
    let _ = app.take_pending_session_actions();
    assert_eq!(app.context_effort, Some(EffortLevel::High));
    assert_eq!(app.context_temperature, Some(0.5));

    for _ in 0..3 {
        submit(&mut app, "/temp");
    }
    assert_eq!(
        app.context_temperature,
        Some(1.2),
        "temp cycles without moving the effort"
    );
    assert_eq!(
        app.context_effort,
        Some(EffortLevel::High),
        "a temperature change must not touch the effort"
    );
    let actions = app.take_pending_session_actions();
    assert!(
        actions.iter().all(|action| matches!(
            action,
            PendingSessionAction::SetSampling {
                effort: None,
                temperature: Some(_),
                ..
            }
        )),
        "each temp step sends only a temperature: {actions:?}"
    );

    submit(&mut app, "/effort low");
    assert_eq!(
        app.context_temperature,
        Some(1.2),
        "an explicit temperature survives an effort change"
    );
    assert_eq!(app.context_effort, Some(EffortLevel::Low));
    let actions = app.take_pending_session_actions();
    assert_eq!(
        actions,
        vec![PendingSessionAction::SetSampling {
            tab_id: app.tab().tab_id,
            effort: Some(EffortLevel::Low),
            temperature: None,
        }],
        "an effort change sends only an effort"
    );

    submit(&mut app, "/temp");
    assert_eq!(app.context_temperature, Some(0.0), "1.2 wraps to 0.0");
    assert_eq!(app.context_effort, Some(EffortLevel::Low));
}
