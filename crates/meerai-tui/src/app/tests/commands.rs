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
