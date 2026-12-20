use super::*;

pub(super) fn make_opened_session(
    id: &str,
    title: Option<&str>,
    transcript: Vec<TranscriptEntry>,
) -> (OpenedSession, mpsc::UnboundedReceiver<AgentCommand>) {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (_ev_tx, event_rx) = mpsc::unbounded_channel();
    let events = transcript
        .into_iter()
        .enumerate()
        .filter_map(|(idx, entry)| match entry {
            TranscriptEntry::User { text, .. } => Some(meerai_session::LoggedEvent {
                seq: meerai_session::Seq((idx + 1) as u64),
                ts_ms: 0,
                event: meerai_session::SessionEvent::UserMessage {
                    source: meerai_session::InputSource::User,
                    content: vec![meerai_session::ContentBlock::Text(text)],
                },
            }),
            _ => None,
        })
        .collect();
    let opened = OpenedSession {
        session_id: SessionId::from_raw(id),
        title: title.map(str::to_string),
        backend: Backend::Native,
        provider: "gemini".to_string(),
        model: "gemini-3.8-flash".to_string(),
        approval_mode: ApprovalMode::Ask,
        transient: false,
        effort: None,
        temperature: None,
        cwd: PathBuf::from("."),
        events,
        cmd_tx,
        event_rx,
    };
    (opened, cmd_rx)
}

fn make_opened_acp_session(
    id: &str,
    preset: &str,
) -> (OpenedSession, mpsc::UnboundedReceiver<AgentCommand>) {
    let (mut opened, rx) = make_opened_session(id, Some("ACP session"), Vec::new());
    opened.provider = String::new();
    opened.model = String::new();
    opened.backend = Backend::Acp {
        preset: preset.to_string(),
        remote_session_id: None,
    };
    (opened, rx)
}

fn make_session_summary(
    id: &str,
    title: Option<&str>,
    updated_at_ms: u64,
    parent: Option<&str>,
) -> meerai_session::SessionSummary {
    meerai_session::SessionSummary {
        id: SessionId::from_raw(id),
        dir: PathBuf::from(format!("/tmp/{id}")),
        cwd: PathBuf::from(format!("/tmp/{id}")),
        title: title.map(str::to_string),
        model: Some("gemini-3.8-flash".to_string()),
        created_at_ms: updated_at_ms.saturating_sub(1_000),
        updated_at_ms,
        bytes: 128,
        parent_session_id: parent.map(SessionId::from_raw),
    }
}

#[test]
fn session_tabs_open_replace_empty_dedup_switch_and_close() {
    let (mut app, mut initial_rx, _secrets) = test_app();
    assert_eq!(app.tabs().len(), 1);
    assert!(app.should_replace_active_tab());

    let (opened_first, _rx_first) = make_opened_session(
        "sess-1",
        Some("Refactor parser"),
        vec![TranscriptEntry::User {
            text: "Hello".to_string(),
            at_ms: 0,
        }],
    );
    assert!(
        app.apply_opened_session(opened_first, SessionOpenMode::ReplaceEmpty)
            .is_some()
    );
    assert_eq!(initial_rx.try_recv().unwrap(), AgentCommand::Quit);
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.active_tab_index(), 0);
    assert_eq!(app.tab().session_id, SessionId::from_raw("sess-1"));
    assert_eq!(app.tab().title.as_deref(), Some("Refactor parser"));

    let (opened_second, _rx_second) = make_opened_session("sess-2", Some("Fix tests"), Vec::new());
    assert!(
        app.apply_opened_session(opened_second, SessionOpenMode::ReplaceEmpty)
            .is_some()
    );
    assert_eq!(app.tabs().len(), 2);
    assert_eq!(app.active_tab_index(), 1);
    assert_eq!(app.tab().session_id, SessionId::from_raw("sess-2"));

    let (dup_first, mut dup_rx) =
        make_opened_session("sess-1", Some("Refactor parser"), Vec::new());
    assert!(
        app.apply_opened_session(dup_first, SessionOpenMode::NewTab)
            .is_none()
    );
    assert_eq!(dup_rx.try_recv().unwrap(), AgentCommand::Quit);
    assert_eq!(app.tabs().len(), 2);
    assert_eq!(app.active_tab_index(), 0);

    assert!(app.next_tab());
    assert_eq!(app.active_tab_index(), 1);
    assert!(app.prev_tab());
    assert_eq!(app.active_tab_index(), 0);

    app.handle_key_event(key_mod(KeyCode::Char('2'), KeyModifiers::ALT));
    assert_eq!(app.active_tab_index(), 1);

    app.handle_key_event(key(KeyCode::Esc));
    assert_eq!(app.mode, InputMode::Normal);
    app.handle_key_event(key(KeyCode::Char('g')));
    app.handle_key_event(key(KeyCode::Char('T')));
    assert_eq!(app.active_tab_index(), 0);
    app.handle_key_event(key(KeyCode::Char(']')));
    assert_eq!(app.active_tab_index(), 1);
    app.handle_key_event(key(KeyCode::Char('[')));
    assert_eq!(app.active_tab_index(), 0);

    app.handle_key_event(key_mod(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.tab().session_id, SessionId::from_raw("sess-2"));

    app.handle_key_event(key(KeyCode::Char('i')));
    assert_eq!(app.mode, InputMode::Insert);
    type_text(&mut app, "/close");
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(
        app.status_notice.as_deref(),
        Some("Cannot close the last tab (use /quit to exit)")
    );
}

#[test]
fn background_tab_events_track_unread_and_restore_pending_approvals() {
    let (mut app, _rx1, _secrets) = test_app();
    let tab1_id = app.tab().tab_id;

    let (opened_second, mut rx2) = make_opened_session("sess-bg", Some("Background"), Vec::new());
    let (tab2_id, _) = app
        .apply_opened_session(opened_second, SessionOpenMode::NewTab)
        .unwrap();
    assert_eq!(app.active_tab_index(), 1);

    assert!(app.switch_to_tab(0));
    assert_eq!(app.tab().tab_id, tab1_id);
    assert!(!app.tabs()[1].has_unread);

    app.handle_tab_agent_event(
        tab2_id,
        AgentEvent::TurnStarted {
            turn_id: TurnId::from_raw("t-bg"),
            model: "gemini::gemini-3.8-flash".to_string(),
        },
    );
    app.handle_tab_agent_event(
        tab2_id,
        AgentEvent::ItemDelta {
            item_id: ItemId::from_raw("item-bg"),
            delta: ItemDelta::AgentText("Done in background".to_string()),
        },
    );
    app.handle_tab_agent_event(
        tab2_id,
        AgentEvent::ItemCompleted {
            item: SessionItem::AgentMessage {
                id: ItemId::from_raw("item-bg"),
                text: "Done in background".to_string(),
            },
        },
    );
    app.handle_tab_agent_event(
        tab2_id,
        AgentEvent::ApprovalRequested {
            request: approval_request("req-bg-1", "src/lib.rs"),
        },
    );

    assert!(app.tabs()[1].has_unread);
    assert!(app.tabs()[1].is_running);
    assert_eq!(app.tabs()[1].pending_approvals.len(), 1);
    assert!(app.modal.is_none());

    assert!(app.switch_to_tab(1));
    assert!(!app.tabs()[1].has_unread);
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Approval { ref queue, .. })
            if queue.len() == 1 && queue[0].request_id == RequestId::from_raw("req-bg-1")
    ));

    app.handle_key_event(key(KeyCode::Char('y')));
    assert_eq!(
        rx2.try_recv().unwrap(),
        AgentCommand::Approve {
            request_id: RequestId::from_raw("req-bg-1"),
            decision: ApprovalDecision::Accept,
            scope: None,
        }
    );
}

#[test]
fn sessions_command_and_modal_filter_select_and_new() {
    let (mut app, _rx, _secrets) = test_app();
    app.session_opener = Some(Arc::new(DummySessionOpener));

    type_text(&mut app, "/sessions");
    app.handle_key_event(key(KeyCode::Enter));

    assert!(matches!(
        app.modal,
        Some(ActiveModal::SessionSelect { loading: true, .. })
    ));
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::RefreshSessions]
    );

    app.apply_listed_sessions(Ok(vec![
        make_session_summary("sess-alpha", Some("Alpha task"), 300, None),
        make_session_summary("sess-child", Some("Subagent"), 250, Some("sess-alpha")),
        make_session_summary("sess-beta", Some("Beta bugfix"), 200, None),
    ]));

    let filtered_len = match &app.modal {
        Some(ActiveModal::SessionSelect {
            filter, sessions, ..
        }) => {
            assert_eq!(sessions.len(), 3);
            app.filtered_sessions(sessions, filter).len()
        }
        other => panic!("expected SessionSelect modal, got {other:?}"),
    };
    assert_eq!(filtered_len, 2);

    type_text(&mut app, "beta");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::OpenSessionId(SessionId::from_raw(
            "sess-beta"
        ))]
    );

    type_text(&mut app, "/sessions alpha");
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::OpenSessionQuery("alpha".to_string())]
    );

    type_text(&mut app, "/new");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.take_pending_session_actions().is_empty());

    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "start".to_string(),
        at_ms: 0,
    });
    type_text(&mut app, "/new");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspacePicker {
            purpose: WorkspacePickerPurpose::NewSession,
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::CreateTabAt {
            path: app.tab().cwd.canonicalize().unwrap()
        }]
    );
}

#[test]
fn new_tab_switches_to_the_open_empty_tab_instead_of_opening_another() {
    let (mut app, _rx, _secrets) = test_app();
    app.session_opener = Some(Arc::new(DummySessionOpener));
    let empty = app.tab().session_id.clone();
    let (opened, _rx2) = make_opened_session(
        "sess-active",
        Some("Active"),
        vec![TranscriptEntry::User {
            text: "work".to_string(),
            at_ms: 0,
        }],
    );
    let _ = app.apply_opened_session(opened, SessionOpenMode::NewTab);
    assert_eq!(app.active_tab_index(), 1);

    app.request_new_tab();
    assert_eq!(app.active_tab_index(), 0);
    assert_eq!(app.tab().session_id, empty);
    assert!(app.take_pending_session_actions().is_empty());
}

#[test]
fn closing_the_empty_tab_remembers_it_for_the_next_launch() {
    let (mut app, _rx, _secrets) = test_app();
    let empty = app.tab().session_id.clone();
    let (opened, _rx2) = make_opened_session(
        "sess-active",
        Some("Active"),
        vec![TranscriptEntry::User {
            text: "work".to_string(),
            at_ms: 0,
        }],
    );
    let _ = app.apply_opened_session(opened, SessionOpenMode::NewTab);
    assert_eq!(app.active_tab_index(), 1);

    assert!(app.close_tab(0));
    assert_eq!(app.persistable_empty_session(), Some(empty));
}

#[test]
fn restored_tabs_open_in_the_background() {
    let (mut app, _rx, _secrets) = test_app();
    let initial = app.tab().session_id.clone();
    let (opened, _rx2) = make_opened_session(
        "sess-old",
        Some("Old"),
        vec![TranscriptEntry::User {
            text: "old".to_string(),
            at_ms: 0,
        }],
    );

    let _ = app.apply_opened_session(opened, SessionOpenMode::Background);
    assert_eq!(app.tabs().len(), 2);
    assert_eq!(app.active_tab_index(), 0);
    assert_eq!(app.tab().session_id, initial);
}

#[test]
fn tab_bar_mouse_clicks_switch_tabs_and_request_new_tab() {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let (mut app, _rx, _secrets) = test_app();
    app.session_opener = Some(Arc::new(DummySessionOpener));
    let (opened_second, _rx2) = make_opened_session(
        "sess-2",
        Some("Second"),
        vec![TranscriptEntry::User {
            text: "second".to_string(),
            at_ms: 0,
        }],
    );
    app.tabs[0].transcript.push(TranscriptEntry::User {
        text: "first".to_string(),
        at_ms: 0,
    });
    app.apply_opened_session(opened_second, SessionOpenMode::NewTab);

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| crate::ui::render(frame, &mut app))
        .unwrap();

    let tab1_zone = app
        .tab_hit_zones
        .iter()
        .find(|zone| zone.kind == TabHitKind::Tab(0))
        .copied()
        .expect("tab 1 hit zone");
    assert_eq!(app.active_tab_index(), 1);
    assert!(app.click_tab_at(tab1_zone.rect.x, tab1_zone.rect.y));
    assert_eq!(app.active_tab_index(), 0);

    let new_zone = app
        .tab_hit_zones
        .iter()
        .find(|zone| zone.kind == TabHitKind::NewTab)
        .copied()
        .expect("new tab hit zone");
    assert!(app.click_tab_at(new_zone.rect.x, new_zone.rect.y));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::WorkspacePicker {
            purpose: WorkspacePickerPurpose::NewSession,
            ..
        })
    ));
    assert!(app.take_pending_session_actions().is_empty());
}

#[test]
fn clicking_the_tab_close_button_closes_without_deleting_the_session() {
    let (mut app, _rx, _secrets) = test_app();
    let first = app.tab().session_id.clone();
    let (opened, _event_rx) = make_opened_session("ses-close-two", Some("two"), Vec::new());
    let _ = app.apply_opened_session(opened, SessionOpenMode::NewTab);
    assert_eq!(app.tabs().len(), 2);

    app.tab_hit_zones = vec![TabHitZone {
        rect: Rect::new(10, 0, 1, 1),
        kind: TabHitKind::CloseTab(1),
    }];
    assert!(app.click_tab_at(10, 0));
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.tab().session_id, first);

    app.pending_session_actions.clear();
}

#[test]
fn transient_opened_session_is_marked_read_only_and_does_not_replace_the_empty_tab() {
    let (mut app, _rx, _secrets) = test_app();
    let parent = app.tab().session_id.clone();
    let (mut opened, _event_rx) = make_opened_session("ses-btw", Some("btw"), Vec::new());
    opened.transient = true;

    app.apply_opened_session(opened, SessionOpenMode::NewTab);

    assert_eq!(app.tabs().len(), 2);
    assert!(app.tab().ephemeral);
    assert_eq!(app.tab().display_title(), "btw");
    assert_eq!(app.tabs[0].session_id, parent);

    app.cycle_approval_mode();
    assert_eq!(app.tab().approval_mode, ApprovalMode::Ask);
    assert_eq!(app.status_notice.as_deref(), Some("btw is read-only"));
}

#[test]
fn btw_tab_keeps_the_question_it_was_opened_with() {
    let (mut app, _rx, _secrets) = test_app();
    let (mut opened, _event_rx) = make_opened_session("ses-btw", Some("btw"), Vec::new());
    opened.transient = true;

    let (tab_id, _) = app
        .apply_opened_session(opened, SessionOpenMode::NewTab)
        .unwrap();
    let idx = app.tab_index_by_id(tab_id).unwrap();
    app.tabs[idx].seed_user_prompt("what changed?".to_string());

    assert_eq!(
        without_timestamps(&app.tabs[idx].transcript),
        vec![TranscriptEntry::User {
            text: "what changed?".to_string(),
            at_ms: 0,
        }]
    );
    assert!(app.tabs[idx].is_running);
}

#[test]
fn session_picker_deletes_after_a_second_ctrl_d() {
    let (mut app, _rx, _secrets) = test_app();
    let summary = make_session_summary("ses-delete", Some("Old task"), 10, None);
    app.modal = Some(ActiveModal::SessionSelect {
        filter: TextInput::default(),
        selected: 0,
        sessions: vec![summary.clone()],
        loading: false,
        error: None,
    });

    app.handle_key_event(key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert_eq!(app.session_delete_confirm.as_ref(), Some(&summary.id));
    assert!(app.pending_session_actions.is_empty());

    app.handle_key_event(key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert!(app.session_delete_confirm.is_none());
    assert!(matches!(
        app.pending_session_actions.last(),
        Some(PendingSessionAction::DeleteSession { session_id }) if session_id == &summary.id
    ));
}

#[test]
fn session_picker_deletes_an_open_session_without_asking_to_close_the_tab() {
    let (mut app, _rx, _secrets) = test_app();
    let (opened, _event_rx) = make_opened_session("ses-open", Some("Open"), Vec::new());
    let _ = app.apply_opened_session(opened, SessionOpenMode::NewTab);
    let summary = make_session_summary("ses-open", Some("Open"), 10, None);
    app.modal = Some(ActiveModal::SessionSelect {
        filter: TextInput::default(),
        selected: 0,
        sessions: vec![summary.clone()],
        loading: false,
        error: None,
    });

    app.handle_key_event(key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert_eq!(app.session_delete_confirm.as_ref(), Some(&summary.id));

    app.handle_key_event(key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert!(app.session_delete_confirm.is_none());
    assert!(matches!(
        app.pending_session_actions.last(),
        Some(PendingSessionAction::DeleteSession { session_id }) if session_id == &summary.id
    ));
    assert!(matches!(
        &app.modal,
        Some(ActiveModal::SessionSelect { error: None, .. })
    ));
}

#[test]
fn acp_tabs_keep_the_provider_runtime_untouched_on_switch() {
    let (mut app, _rx, _secrets) = test_app();
    let (opened, _event_rx) = make_opened_acp_session("ses-acp", "agy");
    assert!(
        app.apply_opened_session(opened, SessionOpenMode::NewTab)
            .is_some()
    );

    assert_eq!(app.active_tab_index(), 1);
    assert!(app.tab().is_acp());
    assert_eq!(app.tab().acp_preset(), Some("agy"));
    assert_eq!(
        app.tab().backend,
        Backend::Acp {
            preset: "agy".to_string(),
            remote_session_id: None,
        }
    );

    assert!(app.switch_to_tab(0));
    app.runtime.write().unwrap().active_provider = "openrouter".to_string();
    assert!(app.switch_to_tab(1));
    assert_eq!(app.runtime.read().unwrap().active_provider, "openrouter");
}

#[tokio::test]
async fn default_acp_session_creation_reports_unsupported() {
    let opener = DummySessionOpener;
    let err = match opener.create_acp_session("agy").await {
        Ok(_) => panic!("default create_acp_session must fail"),
        Err(err) => err,
    };
    assert!(err.to_string().contains("not supported"));
}

fn tab_ids(app: &AppState) -> Vec<String> {
    app.tabs()
        .iter()
        .map(|tab| tab.session_id.as_str().to_string())
        .collect()
}

fn app_with_two_more_tabs() -> (AppState, String) {
    let (mut app, _rx, _secrets) = test_app();
    let first = app.tab().session_id.as_str().to_string();
    for id in ["sess-b", "sess-c"] {
        let (opened, _cmd_rx) = make_opened_session(id, Some(id), Vec::new());
        let _ = app.apply_opened_session(opened, SessionOpenMode::NewTab);
    }
    (app, first)
}

fn draw_tab_bar(app: &mut AppState) {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let backend = TestBackend::new(120, 28);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| crate::ui::render(frame, app))
        .unwrap();
}

fn tab_zone(app: &AppState, index: usize) -> TabHitZone {
    *app.tab_hit_zones
        .iter()
        .find(|zone| zone.kind == TabHitKind::Tab(index))
        .expect("tab hit zone")
}

fn tab_mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn move_tab_reorders_and_keeps_the_dragged_tab_active() {
    let (mut app, first) = app_with_two_more_tabs();
    assert_eq!(tab_ids(&app), [first.as_str(), "sess-b", "sess-c"]);
    assert_eq!(app.active_tab_index(), 2);

    assert!(app.move_tab(2, 0));
    assert_eq!(tab_ids(&app), ["sess-c", first.as_str(), "sess-b"]);
    assert_eq!(app.active_tab_index(), 0);
    assert_eq!(app.tab().session_id.as_str(), "sess-c");

    assert!(!app.move_tab(0, 0));
    assert!(!app.move_tab(0, 3));
}

#[test]
fn moving_a_non_active_tab_across_the_active_one_shifts_the_active_index() {
    let (mut app, first) = app_with_two_more_tabs();
    assert!(app.switch_to_tab(0));
    assert_eq!(app.tab().session_id.as_str(), first);

    assert!(app.move_tab(2, 0));
    assert_eq!(tab_ids(&app), ["sess-c", first.as_str(), "sess-b"]);
    assert_eq!(app.active_tab_index(), 1);
    assert_eq!(app.tab().session_id.as_str(), first);
}

#[test]
fn dragging_a_tab_onto_another_reorders_on_mouse_up() {
    let (mut app, first) = app_with_two_more_tabs();
    draw_tab_bar(&mut app);
    let from = tab_zone(&app, 0);
    let to = tab_zone(&app, 2);

    assert!(app.handle_mouse_event(tab_mouse(
        MouseEventKind::Down(MouseButton::Left),
        from.rect.x,
        from.rect.y
    )));
    assert_eq!(app.active_tab_index(), 0);
    assert_eq!(
        app.tab_drag,
        Some(TabDrag {
            from: 0,
            start_x: from.rect.x,
            current_x: from.rect.x,
            moved: false,
        })
    );

    assert!(app.handle_mouse_event(tab_mouse(
        MouseEventKind::Drag(MouseButton::Left),
        to.rect.x,
        to.rect.y
    )));
    assert_eq!(app.active_tab_index(), 0);
    assert_eq!(tab_ids(&app), [first.as_str(), "sess-b", "sess-c"]);
    assert_eq!(
        app.tab_drag,
        Some(TabDrag {
            from: 0,
            start_x: from.rect.x,
            current_x: to.rect.x,
            moved: true,
        })
    );

    draw_tab_bar(&mut app);
    assert_eq!(tab_zone(&app, 0), from);
    assert_eq!(tab_zone(&app, 2), to);

    assert!(app.handle_mouse_event(tab_mouse(
        MouseEventKind::Up(MouseButton::Left),
        to.rect.x,
        to.rect.y
    )));
    assert!(app.tab_drag.is_none());
    assert_eq!(tab_ids(&app), ["sess-b", "sess-c", first.as_str()]);
    assert_eq!(app.active_tab_index(), 2);
}

#[test]
fn clicking_a_tab_without_dragging_switches_without_reordering() {
    let (mut app, first) = app_with_two_more_tabs();
    draw_tab_bar(&mut app);
    let target = tab_zone(&app, 0);

    assert!(app.handle_mouse_event(tab_mouse(
        MouseEventKind::Down(MouseButton::Left),
        target.rect.x,
        target.rect.y
    )));
    assert!(app.handle_mouse_event(tab_mouse(
        MouseEventKind::Up(MouseButton::Left),
        target.rect.x,
        target.rect.y
    )));

    assert!(app.tab_drag.is_none());
    assert_eq!(app.active_tab_index(), 0);
    assert_eq!(tab_ids(&app), [first.as_str(), "sess-b", "sess-c"]);
}

#[test]
fn pressing_the_tab_close_zone_does_not_arm_a_drag() {
    let (mut app, _first) = app_with_two_more_tabs();
    draw_tab_bar(&mut app);
    let close = *app
        .tab_hit_zones
        .iter()
        .find(|zone| zone.kind == TabHitKind::CloseTab(0))
        .expect("close zone");

    assert!(app.handle_mouse_event(tab_mouse(
        MouseEventKind::Down(MouseButton::Left),
        close.rect.x,
        close.rect.y
    )));
    assert!(app.tab_drag.is_none());
    assert_eq!(tab_ids(&app), ["sess-b", "sess-c"]);
}

#[test]
fn dragging_a_tab_does_not_start_a_transcript_or_composer_selection() {
    let (mut app, _first) = app_with_two_more_tabs();
    draw_tab_bar(&mut app);
    app.transcript_inner_area = Rect::new(1, 1, 60, 10);
    app.transcript_wrapped_lines = (0..12)
        .map(|idx| TranscriptWrappedLine {
            text: format!("line {idx}"),
            gutter_len: 0,
            hang_len: 0,
            soft_wrapped_next: false,
        })
        .collect();
    app.composer_block_area = Rect::new(0, 18, 60, 5);
    app.composer_input_area = Rect::new(2, 19, 50, 2);
    let source = tab_zone(&app, 2);

    assert!(app.handle_mouse_event(tab_mouse(
        MouseEventKind::Down(MouseButton::Left),
        source.rect.x,
        source.rect.y
    )));
    assert_eq!(app.active_tab_index(), 2);
    assert!(app.tab_drag.is_some_and(|drag| !drag.moved));

    assert!(app.handle_mouse_event(tab_mouse(MouseEventKind::Drag(MouseButton::Left), 5, 3)));
    assert!(app.handle_mouse_event(tab_mouse(MouseEventKind::Drag(MouseButton::Left), 8, 20)));
    assert!(app.doc_selection.is_none());
    assert!(app.selection.is_none());
    assert!(app.composer_selection.is_none());
    assert!(app.composer_drag_anchor.is_none());

    assert!(app.handle_mouse_event(tab_mouse(MouseEventKind::Up(MouseButton::Left), 8, 20)));
    assert!(app.tab_drag.is_none());
    assert!(app.doc_selection.is_none());
    assert!(app.selection.is_none());
    assert!(app.composer_selection.is_none());
    assert!(app.last_copied_text.is_none());
}

#[test]
fn a_modal_opening_mid_drag_cancels_the_drag() {
    let (mut app, _first) = app_with_two_more_tabs();
    draw_tab_bar(&mut app);
    let source = tab_zone(&app, 0);

    assert!(app.handle_mouse_event(tab_mouse(
        MouseEventKind::Down(MouseButton::Left),
        source.rect.x,
        source.rect.y
    )));
    assert!(app.tab_drag.is_some());

    app.modal = Some(ActiveModal::RewindMenu {
        turn_id: TurnId::from_raw("turn-1"),
        selected: 0,
    });
    app.handle_mouse_event(tab_mouse(
        MouseEventKind::Drag(MouseButton::Left),
        source.rect.x + 20,
        source.rect.y,
    ));
    assert!(app.tab_drag.is_none());
}

#[test]
fn switching_tabs_restores_each_sessions_working_directory() {
    let (mut app, _rx, _secrets) = test_app();
    let first_dir = tempfile::tempdir().unwrap();
    let second_dir = tempfile::tempdir().unwrap();
    app.workspace_root = first_dir.path().to_path_buf();
    app.tab_mut().cwd = first_dir.path().to_path_buf();

    let (mut opened, _rx2) = make_opened_session(
        "sess-other-dir",
        Some("Other dir"),
        vec![TranscriptEntry::User {
            text: "work".to_string(),
            at_ms: 0,
        }],
    );
    opened.cwd = second_dir.path().to_path_buf();
    let _ = app.apply_opened_session(opened, SessionOpenMode::NewTab);
    assert_eq!(app.active_tab_index(), 1);
    assert_eq!(app.workspace_root, second_dir.path());

    assert!(app.switch_to_tab(0));
    assert_eq!(app.workspace_root, first_dir.path());

    assert!(app.switch_to_tab(1));
    assert_eq!(app.workspace_root, second_dir.path());
}

#[test]
fn workspace_picker_prefills_the_current_directory_and_switches_the_session() {
    let (mut app, _rx, _secrets) = test_app();
    let dir = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    app.workspace_root = dir.path().to_path_buf();
    app.tab_mut().cwd = dir.path().to_path_buf();

    type_text(&mut app, "/cd");
    app.handle_key_event(key(KeyCode::Enter));
    let Some(ActiveModal::WorkspacePicker { input, purpose, .. }) = &app.modal else {
        panic!("expected the workspace picker, got {:?}", app.modal);
    };
    assert_eq!(purpose, &WorkspacePickerPurpose::SwitchSession);
    assert_eq!(input.text(), dir.path().display().to_string());

    app.modal = Some(ActiveModal::WorkspacePicker {
        input: TextInput::new(target.path().display().to_string()),
        purpose: WorkspacePickerPurpose::SwitchSession,
        error: None,
    });
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert_eq!(
        app.take_pending_session_actions(),
        vec![PendingSessionAction::SwitchWorkspace {
            session_id: app.tab().session_id.clone(),
            path: target.path().canonicalize().unwrap(),
        }]
    );
}

#[test]
fn workspace_picker_rejects_a_missing_directory_and_keeps_the_modal_open() {
    let (mut app, _rx, _secrets) = test_app();
    app.modal = Some(ActiveModal::WorkspacePicker {
        input: TextInput::new("/definitely/not/a/directory"),
        purpose: WorkspacePickerPurpose::NewSession,
        error: None,
    });

    app.handle_key_event(key(KeyCode::Enter));

    let Some(ActiveModal::WorkspacePicker { error, .. }) = &app.modal else {
        panic!("expected the workspace picker to stay open");
    };
    assert!(
        error
            .as_deref()
            .unwrap_or_default()
            .contains("Not a directory")
    );
    assert!(app.take_pending_session_actions().is_empty());
}

#[test]
fn switching_workspace_updates_the_existing_tab_instead_of_creating_a_new_one() {
    let (mut app, _rx, _secrets) = test_app();
    let old_dir = tempfile::tempdir().unwrap();
    let new_dir = tempfile::tempdir().unwrap();
    app.workspace_root = old_dir.path().to_path_buf();
    app.tab_mut().cwd = old_dir.path().to_path_buf();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "existing work".to_string(),
        at_ms: 0,
    });
    let session_id = app.tab().session_id.clone();

    let (mut opened, _rx2) = make_opened_session("ignored", Some("Same session"), Vec::new());
    opened.session_id = session_id.clone();
    opened.cwd = new_dir.path().to_path_buf();
    let _ = app.apply_opened_session(opened, SessionOpenMode::ReplaceEmpty);

    assert_eq!(app.tabs().len(), 1, "workspace switch must not add a tab");
    assert_eq!(app.tab().session_id, session_id);
    assert_eq!(
        app.tab().cwd,
        new_dir.path(),
        "the tab must adopt the new working directory"
    );
    assert_eq!(app.workspace_root, new_dir.path());
}
