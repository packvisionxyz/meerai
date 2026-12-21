use super::*;

#[test]
fn opens_provider_select_on_startup_when_key_missing() {
    let (tx, _rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    let settings = AppSettings::default();
    let catalog = ProviderCatalog::from_yaml("providers:\n  - id: custom-test-provider\n").unwrap();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings, catalog,
    )));
    let app = AppState::new(AppDeps {
        active_provider: "custom-test-provider".to_string(),
        model: "test-model".to_string(),
        workspace_root: PathBuf::from("."),
        cmd_tx: tx,
        runtime,
        secrets,
        settings,
        config_dir: None,
    });
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderSelect { .. })
    ));
}

#[test]
fn opens_provider_select_on_startup_when_plan_credential_needs_relogin() {
    let (tx, _rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set_credential("openai", oauth_credential(true))
        .unwrap();
    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let app = AppState::new(AppDeps {
        active_provider: "openai".to_string(),
        model: "gpt-5".to_string(),
        workspace_root: PathBuf::from("."),
        cmd_tx: tx,
        runtime,
        secrets,
        settings,
        config_dir: None,
    });
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderSelect { .. })
    ));

    let (tx, _rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set_credential("openai", oauth_credential(false))
        .unwrap();
    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let app = AppState::new(AppDeps {
        active_provider: "openai".to_string(),
        model: "gpt-5".to_string(),
        workspace_root: PathBuf::from("."),
        cmd_tx: tx,
        runtime,
        secrets,
        settings,
        config_dir: None,
    });
    assert!(app.modal.is_none());
    assert!(app.active_key_status().is_configured());
}

#[test]
fn model_context_window_tracks_the_catalog_unless_pinned() {
    let (mut app, _rx, _secrets) = test_app();

    assert_eq!(
        app.model_context_window("gemini", "gemini-2.5-pro"),
        Some(1_048_576)
    );
    assert_eq!(
        app.model_context_window("gemini", "gemini::gemini-2.5-pro"),
        Some(1_048_576)
    );
    assert_eq!(app.model_context_window("gemini", "unknown-model"), None);

    app.explicit_context_window = Some(200_000);
    assert_eq!(app.model_context_window("gemini", "gemini-2.5-pro"), None);
}

#[test]
fn model_input_sets_a_custom_max_context_for_a_local_model() {
    let (mut app, mut rx, _secrets) = test_app();

    app.tab_mut().active_provider = "llama-cpp".to_string();
    submit(&mut app, "/model");
    type_text(&mut app, "org/model:Q4_K_M");
    app.handle_key_event(key(KeyCode::BackTab));
    type_text(&mut app, "32768");
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    assert_eq!(app.tab().model, "org/model:Q4_K_M");
    assert_eq!(
        app.settings
            .model_context_window("llama-cpp", "org/model:Q4_K_M"),
        Some(32_768)
    );
    assert_eq!(
        app.model_context_window("llama-cpp", "org/model:Q4_K_M"),
        Some(32_768)
    );
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetModel {
            model: "openai::org/model:Q4_K_M".to_string(),
            provider: Some("llama-cpp".to_string()),
            context_window_tokens: Some(32_768),
            effort_levels: None,
        }
    );
}

#[test]
fn model_input_expands_a_k_suffix_for_max_context() {
    let (mut app, _rx, _secrets) = test_app();

    app.tab_mut().active_provider = "llama-cpp".to_string();
    submit(&mut app, "/model");
    type_text(&mut app, "org/model:Q4_K_M");
    app.handle_key_event(key(KeyCode::BackTab));
    type_text(&mut app, "256K");
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    assert_eq!(
        app.settings
            .model_context_window("llama-cpp", "org/model:Q4_K_M"),
        Some(262_144)
    );
}

#[test]
fn opening_model_input_on_llama_cpp_queues_probe_and_status() {
    let (mut app, _rx, _secrets) = test_app();
    app.tab_mut().active_provider = "llama-cpp".to_string();
    submit(&mut app, "/model");

    let actions = app.take_pending_session_actions();
    assert!(
        actions.contains(&PendingSessionAction::ProbeProviderModels {
            provider_id: "llama-cpp".to_string(),
        })
    );
    assert!(actions.contains(&PendingSessionAction::LoadLlamaServerStatus));
    assert_eq!(app.model_probe, crate::app::ModelProbeState::Probing);
}

#[test]
fn ctrl_s_starts_stopped_server_and_confirms_stop_when_running_managed() {
    let (mut app, _rx, _secrets) = test_app();
    app.tab_mut().active_provider = "llama-cpp".to_string();
    submit(&mut app, "/model");
    let _ = app.take_pending_session_actions();

    app.llama_server_status = Some(meerai_common::llama_cpp::LlamaServerStatus {
        state: meerai_common::llama_cpp::LlamaServerRunState::Stopped,
        base_url: "http://127.0.0.1:9931/v1/".to_string(),
        binary_found: true,
        ..Default::default()
    });
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(
        app.take_pending_session_actions()
            .contains(&PendingSessionAction::StartLlamaServer)
    );

    app.llama_server_busy = false;
    app.llama_server_status = Some(meerai_common::llama_cpp::LlamaServerStatus {
        state: meerai_common::llama_cpp::LlamaServerRunState::RunningManaged,
        base_url: "http://127.0.0.1:9931/v1/".to_string(),
        binary_found: true,
        pid: Some(4242),
        ..Default::default()
    });
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert_eq!(app.modal, Some(ActiveModal::LlamaServerStopConfirm));

    app.handle_key_event(key(KeyCode::Char('y')));
    assert!(
        app.take_pending_session_actions()
            .contains(&PendingSessionAction::StopLlamaServer)
    );
}

#[test]
fn ctrl_l_opens_llama_server_logs_modal_and_refreshes() {
    let (mut app, _rx, _secrets) = test_app();
    app.tab_mut().active_provider = "llama-cpp".to_string();
    submit(&mut app, "/model");
    let _ = app.take_pending_session_actions();

    app.llama_server_status = Some(meerai_common::llama_cpp::LlamaServerStatus {
        state: meerai_common::llama_cpp::LlamaServerRunState::RunningManaged,
        base_url: "http://127.0.0.1:9931/v1/".to_string(),
        binary_found: true,
        pid: Some(4242),
        recent_logs: vec!["line 1".to_string(), "line 2".to_string()],
        ..Default::default()
    });
    app.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL));
    assert_eq!(
        app.modal,
        Some(ActiveModal::LlamaServerLogs { scroll: usize::MAX })
    );
    assert!(
        app.take_pending_session_actions()
            .contains(&PendingSessionAction::LoadLlamaServerStatus)
    );

    app.handle_key_event(key(KeyCode::Char('r')));
    assert!(
        app.take_pending_session_actions()
            .contains(&PendingSessionAction::LoadLlamaServerStatus)
    );

    app.handle_key_event(key(KeyCode::Char('c')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::LlamaServerCacheInput { .. })
    ));
    for ch in "/tmp/custom-llama-cache".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.take_pending_session_actions().contains(
        &PendingSessionAction::SetLlamaServerCacheDir {
            cache_dir: Some("/tmp/custom-llama-cache".to_string()),
        }
    ));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::LlamaServerLogs { .. })
    ));

    app.handle_key_event(key(KeyCode::Char('x')));
    assert_eq!(app.modal, Some(ActiveModal::LlamaServerCacheCleanConfirm));
    app.handle_key_event(key(KeyCode::Char('y')));
    assert!(
        app.take_pending_session_actions()
            .contains(&PendingSessionAction::CleanLlamaServerCache)
    );
    assert!(matches!(
        app.modal,
        Some(ActiveModal::LlamaServerLogs { .. })
    ));

    app.handle_key_event(key(KeyCode::Char('d')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::HfModels {
            tab: HfModalTab::Library,
            return_to: HfModalReturn::LlamaServerLogs,
            ..
        })
    ));
    let actions = app.take_pending_session_actions();
    assert!(actions.contains(&PendingSessionAction::LoadHfDownloadStatus));
    assert!(actions.contains(&PendingSessionAction::LoadHfModels));

    app.handle_key_event(key(KeyCode::Char('d')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::HfModels {
            tab: HfModalTab::Download,
            ..
        })
    ));
    for ch in "org/Sample-GGUF".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Tab));
    for ch in "*Q4_K_M*.gguf, ngram/*BF16*".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Enter));
    assert!(
        app.take_pending_session_actions()
            .contains(&PendingSessionAction::StartHfDownload {
                request: meerai_common::hf::HfDownloadRequest {
                    repo_id: "org/Sample-GGUF".to_string(),
                    include: vec!["*Q4_K_M*.gguf".to_string(), "ngram/*BF16*".to_string()],
                    revision: None,
                    target_dir: None,
                },
            })
    );

    app.hf_download_status = Some(meerai_common::hf::HfDownloadStatus {
        state: meerai_common::hf::HfDownloadState::Running,
        binary_found: true,
        binary_name: Some("hf".to_string()),
        ..Default::default()
    });
    app.handle_key_event(key(KeyCode::Char('x')));
    assert!(
        app.take_pending_session_actions()
            .contains(&PendingSessionAction::CancelHfDownload)
    );
    app.handle_key_event(key(KeyCode::Esc));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::LlamaServerLogs { .. })
    ));

    app.handle_key_event(key(KeyCode::Esc));
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));
}

#[test]
fn selecting_probed_llama_cpp_model_with_blank_context_preserves_probed_window() {
    let (mut app, mut rx, _secrets) = test_app();
    app.tab_mut().active_provider = "llama-cpp".to_string();
    app.settings
        .record_provider_model("llama-cpp", "muse-30b:IQ3_S");
    app.probed_models.insert(
        "llama-cpp".to_string(),
        vec![meerai_common::providers::ProbedModelInfo {
            id: "muse-30b:IQ3_S".to_string(),
            load_state: meerai_common::providers::ModelLoadState::Loaded,
            context_window: Some(131_072),
            n_ctx_train: Some(262_144),
            effort_levels: Some(vec![EffortLevel::Low, EffortLevel::High]),
            supports_vision: Some(true),
            supports_tools: Some(true),
            ..Default::default()
        }],
    );
    {
        let mut rt = app.runtime.write().unwrap();
        let probed = app.probed_models.get("llama-cpp").unwrap().clone();
        rt.catalog
            .apply_probed_models("llama-cpp", &probed, &app.settings);
    }

    submit(&mut app, "/model");
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    assert_eq!(
        app.settings
            .model_context_window("llama-cpp", "muse-30b:IQ3_S"),
        None
    );
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetModel {
            model: "openai::muse-30b:IQ3_S".to_string(),
            provider: Some("llama-cpp".to_string()),
            context_window_tokens: Some(131_072),
            effort_levels: Some(vec![EffortLevel::Low, EffortLevel::High]),
        }
    );
}

#[test]
fn model_input_rejects_a_zero_max_context() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/model");
    type_text(&mut app, "gemini-2.5-pro");
    app.handle_key_event(key(KeyCode::BackTab));
    type_text(&mut app, "0");
    app.handle_key_event(key(KeyCode::Enter));

    assert!(matches!(
        app.modal,
        Some(ActiveModal::ModelInput { ref error, .. })
            if error.as_deref() == Some("Max context must be greater than 0.")
    ));
    assert_eq!(
        app.settings
            .model_context_window("gemini", "gemini-2.5-pro"),
        None
    );
}

#[test]
fn model_input_clearing_max_context_restores_the_catalog_default() {
    let (mut app, _rx, _secrets) = test_app();

    app.settings
        .set_model_context_window("gemini", "gemini-2.5-pro", Some(64_000));
    {
        let mut rt = app.runtime.write().unwrap();
        rt.set_model_context_window("gemini", "gemini-2.5-pro", Some(64_000));
    }
    assert_eq!(
        app.model_context_window("gemini", "gemini-2.5-pro"),
        Some(64_000)
    );

    submit(&mut app, "/model");
    type_text(&mut app, "gemini-2.5-pro");
    app.handle_key_event(key(KeyCode::BackTab));
    for _ in 0..6 {
        app.handle_key_event(key(KeyCode::Backspace));
    }
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    assert_eq!(
        app.model_context_window("gemini", "gemini-2.5-pro"),
        Some(1_048_576)
    );
}

#[test]
fn connect_flow_offers_auth_methods_for_openai() {
    let (mut app, _rx, _secrets) = test_app();

    type_text(&mut app, "/connect");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "openai");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::AuthMethodSelect {
            ref provider_id,
            selected: 0,
            ..
        }) if provider_id == "openai"
    ));

    type_text(&mut app, "x");
    assert!(matches!(
        app.modal,
        Some(ActiveModal::AuthMethodSelect { selected: 0, .. })
    ));

    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ChatGptLogin {
            ref provider_id,
            url: None,
            ..
        }) if provider_id == "openai"
    ));
    assert_eq!(app.pending_login_request.as_deref(), Some("openai"));

    app.handle_key_event(key(KeyCode::Esc));
    assert!(app.modal.is_none());
    assert!(app.pending_login_request.is_none());

    type_text(&mut app, "/connect");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "openai");
    app.handle_key_event(key(KeyCode::Enter));
    app.handle_key_event(key(KeyCode::Down));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::AuthMethodSelect { selected: 1, .. })
    ));
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ApiKeyInput { ref provider_id, .. }) if provider_id == "openai"
    ));
}

#[test]
fn connect_flow_with_a_stored_plan_skips_auth_methods() {
    let (mut app, _rx, secrets) = test_app();
    secrets
        .set_credential("openai", oauth_credential(false))
        .unwrap();
    app.invalidate_key_status();

    type_text(&mut app, "/connect");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "openai");
    app.handle_key_event(key(KeyCode::Enter));

    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderConnection {
            ref provider_id,
            selected: 0,
            ..
        }) if provider_id == "openai"
    ));

    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));
    assert_eq!(app.tab().active_provider, "openai");
}

#[test]
fn connection_screen_updates_and_removes_a_plan_credential() {
    let (mut app, _rx, secrets) = test_app();
    secrets
        .set_credential("openai", oauth_credential(false))
        .unwrap();
    app.invalidate_key_status();

    type_text(&mut app, "/connect");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "openai");
    app.handle_key_event(key(KeyCode::Enter));

    app.handle_key_event(key(KeyCode::Down));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderConnection { selected: 1, .. })
    ));
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::AuthMethodSelect { .. })
    ));

    app.handle_key_event(key(KeyCode::Esc));
    app.handle_key_event(key(KeyCode::Enter));
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Down));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderConnection { selected: 2, .. })
    ));
    app.handle_key_event(key(KeyCode::Enter));

    assert!(secrets.read_credential("openai").unwrap().is_none());
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderSelect { .. })
    ));
}

#[test]
fn connection_screen_offers_next_and_update_for_an_api_key() {
    let (mut app, _rx, secrets) = test_app();
    secrets.set_key("opencode-go", "oc-secret-key").unwrap();
    app.invalidate_key_status();

    type_text(&mut app, "/connect");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "opencode-go");
    app.handle_key_event(key(KeyCode::Enter));

    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderConnection { selected: 0, .. })
    ));

    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ApiKeyInput { ref provider_id, .. }) if provider_id == "opencode-go"
    ));
}

#[test]
fn chatgpt_login_retry_requests_a_fresh_flow() {
    let (mut app, _rx, _secrets) = test_app();
    app.modal = Some(ActiveModal::ChatGptLogin {
        provider_id: "openai".to_string(),
        provider_name: "OpenAI".to_string(),
        url: Some("https://auth.openai.com/example".to_string()),
        input: TextInput::default(),
        error: Some("state mismatch".to_string()),
        busy: false,
    });

    app.handle_key_event(key(KeyCode::Enter));

    assert_eq!(app.pending_login_request.as_deref(), Some("openai"));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ChatGptLogin {
            url: None,
            busy: true,
            error: None,
            ..
        })
    ));
}

#[test]
fn model_selection_on_a_plan_credential_sends_plan_usage() {
    let (mut app, mut rx, secrets) = test_app();
    secrets
        .set_credential("gemini", oauth_credential(false))
        .unwrap();
    app.invalidate_key_status();

    app.select_provider_and_model("gemini", "gemini-2.5-pro");

    let mut saw_plan = false;
    while let Ok(command) = rx.try_recv() {
        if matches!(
            command,
            meerai_agents::AgentCommand::SetPlanUsage { plan_usage: true }
        ) {
            saw_plan = true;
        }
    }
    assert!(saw_plan);
}

#[test]
fn auth_method_select_esc_returns_to_provider_select() {
    let (mut app, _rx, _secrets) = test_app();

    type_text(&mut app, "/connect");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "openai");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::AuthMethodSelect { .. })
    ));

    app.handle_key_event(key(KeyCode::Esc));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderSelect { .. })
    ));
}

#[test]
fn connect_flow_saves_key_deletes_and_selects_model() {
    let (mut app, mut rx, secrets) = test_app();

    type_text(&mut app, "/connect");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderSelect { .. })
    ));

    type_text(&mut app, "opencode-go");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ApiKeyInput { ref provider_id, .. }) if provider_id == "opencode-go"
    ));

    app.handle_terminal_event(Event::Paste("oc-secret-key\n".to_string()));
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        secrets.get_key("opencode-go").unwrap().as_deref(),
        Some("oc-secret-key")
    );
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));

    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert_eq!(app.tab().model, "qwen4-max");
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetModel {
            model: "opencode_go::qwen4-max".to_string(),
            provider: Some("opencode-go".to_string()),
            context_window_tokens: Some(1_000_000),
            effort_levels: Some(vec![
                meerai_common::settings::EffortLevel::Low,
                meerai_common::settings::EffortLevel::High,
                meerai_common::settings::EffortLevel::ExtraHigh,
            ]),
        }
    );

    while rx.try_recv().is_ok() {}
    submit(&mut app, "/model");
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));
    type_text(&mut app, "glm-5.3");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert_eq!(app.tab().active_provider, "opencode-go");
    assert_eq!(app.tab().model, "glm-5.3");
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetModel {
            model: "opencode_go::glm-5.3".to_string(),
            provider: Some("opencode-go".to_string()),
            context_window_tokens: Some(1_000_000),
            effort_levels: Some(vec![
                meerai_common::settings::EffortLevel::Low,
                meerai_common::settings::EffortLevel::High,
                meerai_common::settings::EffortLevel::Max,
            ]),
        }
    );
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::SetPlanUsage { .. }
    ));

    type_text(&mut app, "/provider");
    app.handle_key_event(key(KeyCode::Enter));
    type_text(&mut app, "opencode-go");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderConnection { selected: 0, .. })
    ));
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Enter));
    app.handle_key_event(key_mod(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert_eq!(secrets.get_key("opencode-go").unwrap(), None);
}

#[test]
fn model_input_accepts_manual_and_recent_models() {
    let (mut app, mut rx, _secrets) = test_app();

    submit(&mut app, "/model");
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));

    type_text(&mut app, "custom-gemini-model");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert_eq!(app.tab().model, "custom-gemini-model");
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SetModel {
            model: "gemini::custom-gemini-model".to_string(),
            provider: Some("gemini".to_string()),
            context_window_tokens: None,
            effort_levels: None,
        }
    );

    submit(&mut app, "/model");
    app.handle_key_event(key(KeyCode::Down));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ModelInput {
            ref input,
            selected: Some(0),
            ..
        }) if input.is_empty()
    ));
    app.handle_key_event(key(KeyCode::Tab));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ModelInput { ref input, .. }) if input == "custom-gemini-model"
    ));
}

#[test]
fn model_input_filters_the_catalog_as_you_type() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/model");
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));

    type_text(&mut app, "gemini-3.8");
    let matches = app.model_candidates("gemini-3.8");
    assert!(!matches.is_empty(), "the catalog has gemini-3.8 models");
    assert!(matches.iter().all(|model| model.contains("gemini-3.8")));

    app.handle_key_event(key(KeyCode::Tab));
    let completed = match &app.modal {
        Some(ActiveModal::ModelInput { input, .. }) => input.text.clone(),
        _ => panic!("model dialog closed"),
    };
    assert!(completed.starts_with("gemini-3.8"), "got {completed}");
    assert!(
        app.model_candidates("gemini-3.8").contains(&completed),
        "Tab completes a catalog model"
    );

    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert_eq!(app.tab().model, completed);
}

#[test]
fn model_input_arrows_pick_a_match_without_losing_the_filter() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/model");
    type_text(&mut app, "gemini-3.8");

    app.handle_key_event(key(KeyCode::Down));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ModelInput {
            ref input,
            selected: Some(0),
            ..
        }) if input == "gemini-3.8"
    ));

    let first = app.model_candidates("gemini-3.8")[0].clone();
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert_eq!(app.tab().model, first);
}

#[test]
fn model_input_reports_when_a_query_matches_nothing() {
    let (mut app, _rx, _secrets) = test_app();

    submit(&mut app, "/model");
    type_text(&mut app, "zzz-not-a-model");

    assert!(app.model_candidates("zzz-not-a-model").is_empty());
    app.handle_key_event(key(KeyCode::Tab));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ModelInput { ref input, .. }) if input == "zzz-not-a-model"
    ));

    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(app.tab().model, "zzz-not-a-model");
}

#[test]
fn opens_model_input_on_startup_when_model_empty_and_blocks_empty_submit() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    secrets.set_key("openai", "test-openai-key").unwrap();
    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let mut app = AppState::new(AppDeps {
        active_provider: "openai".to_string(),
        model: "".to_string(),
        workspace_root: PathBuf::from("."),
        cmd_tx: tx,
        runtime,
        secrets,
        settings,
        config_dir: None,
    });
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));

    app.handle_key_event(key(KeyCode::Esc));
    assert!(app.modal.is_none());

    type_text(&mut app, "hello");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(!app.tab().is_running);
    assert!(rx.try_recv().is_err());
    assert!(matches!(app.modal, Some(ActiveModal::ModelInput { .. })));
}

#[test]
fn modal_switching_and_editing() {
    let (mut app, mut rx, _secrets) = test_app();
    assert_eq!(app.mode, InputMode::Insert);

    type_text(&mut app, "hello");
    app.handle_key_event(key_mod(KeyCode::Enter, KeyModifiers::SHIFT));
    type_text(&mut app, "world");
    assert_eq!(app.tab().input, "hello\nworld");

    app.handle_key_event(key(KeyCode::Esc));
    assert_eq!(app.mode, InputMode::Normal);

    app.handle_key_event(key(KeyCode::Char('i')));
    assert_eq!(app.mode, InputMode::Insert);

    app.handle_key_event(key(KeyCode::Esc));
    assert_eq!(app.mode, InputMode::Normal);
    app.handle_key_event(key(KeyCode::Char('a')));
    assert_eq!(app.mode, InputMode::Insert);

    app.handle_terminal_event(Event::Paste("!\r\nmore".to_string()));
    assert_eq!(app.tab().input, "hello\nworld!\nmore");

    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.tab().input.is_empty());
    assert!(app.tab().is_running);
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::SubmitPrompt("hello\nworld!\nmore".to_string())
    );
}

#[test]
fn approval_request_opens_overlay_and_accept_resolves() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::ApprovalRequested {
        request: approval_request("req-1", "src/main.rs"),
    });
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Approval { ref queue, .. }) if queue.len() == 1
    ));

    app.handle_key_event(key(KeyCode::Char('y')));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Approve {
            request_id: RequestId::from_raw("req-1"),
            decision: ApprovalDecision::Accept,
            scope: None,
        }
    );

    app.handle_agent_event(AgentEvent::ApprovalResolved {
        request_id: RequestId::from_raw("req-1"),
    });
    assert!(app.modal.is_none());
}

#[test]
fn approval_turn_scope_key_sends_turn_grant() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::ApprovalRequested {
        request: approval_request("req-turn", "src/main.rs"),
    });

    app.handle_key_event(key(KeyCode::Char('t')));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Approve {
            request_id: RequestId::from_raw("req-turn"),
            decision: ApprovalDecision::Accept,
            scope: Some(GrantScope::Turn),
        }
    );
}

#[test]
fn approval_queue_keeps_order_and_closes_after_all_resolved() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::ApprovalRequested {
        request: approval_request("req-1", "src/a.rs"),
    });
    app.handle_agent_event(AgentEvent::ApprovalRequested {
        request: approval_request("req-2", "src/b.rs"),
    });
    let Some(ActiveModal::Approval { queue, .. }) = &app.modal else {
        panic!("expected approval overlay");
    };
    assert_eq!(queue.len(), 2);
    assert_eq!(queue[0].request_id, RequestId::from_raw("req-1"));
    assert_eq!(queue[0].preview.title, "edit: src/a.rs");

    app.handle_key_event(key(KeyCode::Char('a')));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Approve {
            request_id: RequestId::from_raw("req-1"),
            decision: ApprovalDecision::AcceptForSession,
            scope: None,
        }
    );

    app.handle_agent_event(AgentEvent::ApprovalResolved {
        request_id: RequestId::from_raw("req-1"),
    });
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Approval { ref queue, .. }) if queue.len() == 1
    ));

    app.handle_agent_event(AgentEvent::ApprovalResolved {
        request_id: RequestId::from_raw("req-2"),
    });
    assert!(app.modal.is_none());
}

#[test]
fn approval_decline_with_reason_and_cancel_keys() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::ApprovalRequested {
        request: approval_request("req-1", "src/main.rs"),
    });

    app.handle_key_event(key(KeyCode::Char('r')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Approval {
            editing_reason: true,
            ..
        })
    ));
    type_text(&mut app, "risky change");
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Approve {
            request_id: RequestId::from_raw("req-1"),
            decision: ApprovalDecision::DeclineWithReason("risky change".to_string()),
            scope: None,
        }
    );

    app.handle_agent_event(AgentEvent::ApprovalResolved {
        request_id: RequestId::from_raw("req-1"),
    });
    app.handle_agent_event(AgentEvent::ApprovalRequested {
        request: approval_request("req-2", "src/lib.rs"),
    });
    app.handle_key_event(key(KeyCode::Esc));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Approve {
            request_id: RequestId::from_raw("req-2"),
            decision: ApprovalDecision::Cancel,
            scope: None,
        }
    );
}

#[test]
fn approval_reason_accepts_multiline_text_and_cursor_moves() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::ApprovalRequested {
        request: approval_request("req-multiline", "src/main.rs"),
    });

    app.handle_key_event(key(KeyCode::Char('r')));
    type_text(&mut app, "first");
    app.handle_key_event(key_mod(KeyCode::Enter, KeyModifiers::SHIFT));
    type_text(&mut app, "second");
    app.handle_key_event(key(KeyCode::Up));
    type_text(&mut app, "!");
    app.handle_key_event(key(KeyCode::Enter));

    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Approve {
            request_id: RequestId::from_raw("req-multiline"),
            decision: ApprovalDecision::DeclineWithReason("first!\nsecond".to_string()),
            scope: None,
        }
    );
}

#[test]
fn question_custom_answer_accepts_multiline_text_and_cursor_moves() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: question_request("q-multiline", false),
    });
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Down));

    type_text(&mut app, "alpha");
    app.handle_key_event(key_mod(KeyCode::Enter, KeyModifiers::SHIFT));
    type_text(&mut app, "beta");
    app.handle_key_event(key(KeyCode::Up));
    app.handle_key_event(key(KeyCode::Home));
    app.handle_key_event(key(KeyCode::End));
    type_text(&mut app, "!");
    app.handle_key_event(key(KeyCode::Enter));

    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::AnswerQuestion {
            request_id: RequestId::from_raw("q-multiline"),
            answers: Some(vec![QuestionAnswer {
                header: "DB".to_string(),
                selected: vec!["alpha!\nbeta".to_string()],
            }]),
        }
    );
}

#[test]
fn diff_panel_stages_and_unstages_the_current_file() {
    let dir = tempfile::tempdir().unwrap();
    let repo = git2::Repository::init(dir.path()).unwrap();
    let signature = git2::Signature::now("Test", "test@example.com").unwrap();
    std::fs::write(dir.path().join("a.txt"), "one\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(std::path::Path::new("a.txt")).unwrap();
    index.write().unwrap();
    let tree_id = index.write_tree().unwrap();
    let tree = repo.find_tree(tree_id).unwrap();
    repo.commit(Some("HEAD"), &signature, &signature, "init", &tree, &[])
        .unwrap();
    drop(tree);
    std::fs::write(dir.path().join("a.txt"), "one\ntwo\n").unwrap();

    let (mut app, _rx, _secrets) = test_app();
    app.workspace_root = dir.path().to_path_buf();
    app.file_changes = crate::diff::list_git_changes(dir.path());
    app.open_diff_modal(0);
    assert!(matches!(app.modal, Some(ActiveModal::DiffView { .. })));

    app.handle_key_event(key(KeyCode::Char('s')));
    let entry = app
        .file_changes
        .iter()
        .find(|entry| entry.path == "a.txt")
        .unwrap();
    assert!(entry.can_unstage());
    assert!(!entry.can_stage());

    app.handle_key_event(key(KeyCode::Char('u')));
    let entry = app
        .file_changes
        .iter()
        .find(|entry| entry.path == "a.txt")
        .unwrap();
    assert!(entry.can_stage());
    assert!(!entry.can_unstage());
}

#[test]
fn clicking_a_user_message_opens_actions_and_copies_or_forks() {
    let (mut app, _rx, _secrets) = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "hello world".to_string(),
        at_ms: 0,
    });
    app.transcript_inner_area = Rect::new(1, 1, 60, 10);
    app.thinking_hit_zones = vec![ThinkingHitZone {
        entry_idx: 0,
        start_line: 0,
        end_line: 2,
    }];
    let press = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 5,
        row: 1,
        modifiers: KeyModifiers::NONE,
    };
    let release = MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        column: 5,
        row: 1,
        modifiers: KeyModifiers::NONE,
    };
    assert!(app.handle_mouse_event(press));
    assert!(app.handle_mouse_event(release));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::UserMessageActions { entry_idx: 0, .. })
    ));

    app.handle_key_event(key(KeyCode::Char('c')));
    assert!(app.modal.is_none());
    assert_eq!(app.last_copied_text.as_deref(), Some("hello world"));

    app.session_opener = Some(std::sync::Arc::new(DummySessionOpener));
    assert!(app.handle_mouse_event(press));
    assert!(app.handle_mouse_event(release));
    app.handle_key_event(key(KeyCode::Char('f')));
    assert!(matches!(
        app.pending_session_actions.last(),
        Some(PendingSessionAction::ForkSession { draft, turn: None, .. })
            if draft == "hello world"
    ));
}

#[test]
fn user_message_rewind_restores_the_message_to_the_composer() {
    let (mut app, mut rx, _secrets) = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "first".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "answer".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    app.tab_mut()
        .user_turns
        .insert(0, TurnId::from_raw("turn-1"));
    app.tab_mut().turn_activity.insert(0, true);
    app.tab_mut().input = "draft text".to_string();
    app.tab_mut().cursor = "draft text".len();
    app.mode = InputMode::Normal;
    app.transcript_inner_area = Rect::new(1, 1, 60, 10);
    app.thinking_hit_zones = vec![ThinkingHitZone {
        entry_idx: 0,
        start_line: 0,
        end_line: 2,
    }];
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        app.handle_mouse_event(MouseEvent {
            kind,
            column: 5,
            row: 1,
            modifiers: KeyModifiers::NONE,
        });
    }
    app.handle_key_event(key(KeyCode::Char('w')));
    assert!(app.tab().transcript.is_empty());
    assert!(app.tab().user_turns.is_empty());
    assert!(app.tab().turn_activity.is_empty());
    assert_eq!(app.tab().input, "first");
    assert_eq!(app.tab().cursor, "first".len());
    assert_eq!(app.mode, InputMode::Insert);
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Rewind {
            turn_id: TurnId::from_raw("turn-1"),
            scope: meerai_agents::RewindScope::Both,
        }
    );
}

#[test]
fn user_message_rewind_restores_an_empty_message_verbatim() {
    let (mut app, _rx, _secrets) = test_app();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: String::new(),
        at_ms: 0,
    });
    app.tab_mut().user_turns.insert(0, TurnId::new());
    app.tab_mut().input = "draft".to_string();
    app.tab_mut().cursor = "draft".len();

    assert!(app.run_user_action(0, UserAction::Rewind));
    assert!(app.tab().transcript.is_empty());
    assert_eq!(app.tab().input, "");
    assert_eq!(app.tab().cursor, 0);
    assert_eq!(app.mode, InputMode::Insert);
}

#[test]
fn clicking_file_change_opens_diff_modal_and_search_attaches_file() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "meerai_app_diff_search_{}_{}",
        std::process::id(),
        nanos
    ));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/demo.rs"),
        "fn demo() {\n    let target = 1;\n}\n",
    )
    .unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    secrets.set_key("gemini", "test-key").unwrap();
    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let mut app = AppState::new(AppDeps {
        active_provider: "gemini".to_string(),
        model: "gemini-3.8-flash".to_string(),
        workspace_root: root.clone(),
        cmd_tx: tx,
        runtime,
        secrets,
        settings,
        config_dir: None,
    });

    app.handle_terminal_event(Event::Resize(90, 30));
    assert!(!app.is_sidebar_visible());
    app.handle_key_event(key_mod(KeyCode::Char('b'), KeyModifiers::CONTROL));
    app.handle_key_event(key_mod(KeyCode::Char('b'), KeyModifiers::CONTROL));
    assert!(app.status_notice.is_some());

    app.handle_terminal_event(Event::Resize(120, 30));
    assert!(app.is_sidebar_visible());

    app.file_changes.push(FileChangeEntry {
        status: "??".to_string(),
        path: "src/demo.rs".to_string(),
        staged: false,
        unstaged: true,
    });
    app.sidebar_changes_inner_area = Rect::new(85, 16, 32, 10);
    app.visible_file_change_rows = 1;

    let file_click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 90,
        row: 16,
        modifiers: KeyModifiers::NONE,
    };
    assert!(app.handle_mouse_event(file_click));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 0,
            ref diff,
            ..
        }) if diff.path == "src/demo.rs" && diff.additions == 3
    ));

    app.handle_key_event(key(KeyCode::Esc));
    assert!(app.modal.is_none());

    app.handle_key_event(key_mod(KeyCode::Char('f'), KeyModifiers::CONTROL));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Search {
            mode: SearchMode::Files,
            ..
        })
    ));

    app.handle_key_event(key(KeyCode::Tab));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Search {
            mode: SearchMode::Content,
            ..
        })
    ));
    type_text(&mut app, "target");
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Search { ref results, .. }) if results.len() == 1 && results[0].line == Some(2)
    ));

    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert_eq!(app.tab().input, "@src/demo.rs#L2 ");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn detached_search_opens_immediately_from_slash_space_and_normal_mode() {
    let (mut app, _rx, _secrets) = test_app();

    type_text(&mut app, "/sea");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Search {
            mode: SearchMode::Files,
            ..
        })
    ));
    assert!(app.tab().input.is_empty());

    app.handle_key_event(key(KeyCode::Esc));
    assert!(app.modal.is_none());

    type_text(&mut app, "/grep ");
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Search {
            mode: SearchMode::Content,
            ..
        })
    ));
    assert!(app.tab().input.is_empty());

    app.handle_key_event(key(KeyCode::Esc));
    type_text(&mut app, "draft prompt");
    app.handle_key_event(key(KeyCode::Esc));
    assert_eq!(app.mode, InputMode::Normal);

    app.handle_key_event(key(KeyCode::Char('/')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Search {
            mode: SearchMode::Files,
            ..
        })
    ));
    assert_eq!(app.tab().input, "draft prompt");
}

#[test]
fn question_overlay_submits_a_selected_label() {
    use meerai_agents::{QuestionAnswer, QuestionOption, QuestionPrompt};

    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: QuestionRequest {
            request_id: RequestId::from_raw("q-1"),
            turn_id: TurnId::new(),
            questions: vec![QuestionPrompt {
                header: "DB".to_string(),
                question: "Which database?".to_string(),
                options: vec![
                    QuestionOption {
                        label: "Postgres".to_string(),
                        description: None,
                    },
                    QuestionOption {
                        label: "SQLite".to_string(),
                        description: Some("local only".to_string()),
                    },
                ],
                multiple: false,
            }],
        },
    });
    assert!(matches!(app.modal, Some(ActiveModal::Question { .. })));

    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Char(' ')));
    app.handle_key_event(key(KeyCode::Enter));

    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::AnswerQuestion {
            request_id: RequestId::from_raw("q-1"),
            answers: Some(vec![QuestionAnswer {
                header: "DB".to_string(),
                selected: vec!["SQLite".to_string()],
            }]),
        }
    );
    assert!(app.modal.is_none());
}

#[test]
fn question_overlay_esc_cancels_and_multiple_questions_advance() {
    use meerai_agents::{QuestionAnswer, QuestionOption, QuestionPrompt};

    let prompt = |header: &str| QuestionPrompt {
        header: header.to_string(),
        question: "Which?".to_string(),
        options: vec![
            QuestionOption {
                label: "a".to_string(),
                description: None,
            },
            QuestionOption {
                label: "b".to_string(),
                description: None,
            },
        ],
        multiple: false,
    };

    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: QuestionRequest {
            request_id: RequestId::from_raw("q-2"),
            turn_id: TurnId::new(),
            questions: vec![prompt("One"), prompt("Two")],
        },
    });
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Question { current: 1, .. })
    ));
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::AnswerQuestion {
            request_id: RequestId::from_raw("q-2"),
            answers: Some(vec![
                QuestionAnswer {
                    header: "One".to_string(),
                    selected: vec!["a".to_string()],
                },
                QuestionAnswer {
                    header: "Two".to_string(),
                    selected: vec!["b".to_string()],
                },
            ]),
        }
    );

    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: QuestionRequest {
            request_id: RequestId::from_raw("q-3"),
            turn_id: TurnId::new(),
            questions: vec![prompt("Three")],
        },
    });
    app.handle_key_event(key(KeyCode::Esc));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::AnswerQuestion {
            request_id: RequestId::from_raw("q-3"),
            answers: None,
        }
    );
    assert!(app.modal.is_none());
}

#[test]
fn rewind_menu_code_choice_keeps_the_transcript_and_composer() {
    use meerai_agents::RewindScope;

    let (mut app, mut rx, _secrets) = test_app();
    let turn_id = TurnId::new();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "hello".to_string(),
        at_ms: 0,
    });
    app.tab_mut().user_turns.insert(0, turn_id.clone());
    app.tab_mut().turn_activity.insert(0, true);

    type_text(&mut app, "/rewind");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(app.modal, Some(ActiveModal::RewindMenu { .. })));
    app.tab_mut().input = "draft".to_string();
    app.tab_mut().cursor = "draft".len();

    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Rewind {
            turn_id,
            scope: RewindScope::Code,
        }
    );
    assert!(matches!(
        app.tab().transcript.as_slice(),
        [TranscriptEntry::User { text, .. }] if text == "hello"
    ));
    assert_eq!(app.tab().user_turns.len(), 1);
    assert_eq!(app.tab().turn_activity.get(&0), Some(&true));
    assert_eq!(app.tab().input, "draft");
    assert_eq!(app.tab().cursor, "draft".len());
}

#[test]
fn rewind_menu_both_choice_restores_the_message_to_the_composer() {
    use meerai_agents::RewindScope;

    let (mut app, mut rx, _secrets) = test_app();
    let turn_id = TurnId::new();
    app.tab_mut().transcript.push(TranscriptEntry::User {
        text: "hello".to_string(),
        at_ms: 0,
    });
    app.tab_mut().transcript.push(TranscriptEntry::Assistant {
        text: "answer".to_string(),
        reasoning: String::new(),
        streaming: false,
        reasoning_expanded: false,
        at_ms: 0,
    });
    app.tab_mut().user_turns.insert(0, turn_id.clone());
    app.tab_mut().turn_activity.insert(0, true);

    type_text(&mut app, "/rewind");
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(app.modal, Some(ActiveModal::RewindMenu { .. })));
    app.tab_mut().input = "draft".to_string();
    app.tab_mut().cursor = "draft".len();
    app.mode = InputMode::Normal;

    app.handle_key_event(key(KeyCode::Enter));
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Rewind {
            turn_id,
            scope: RewindScope::Both,
        }
    );
    assert!(app.tab().transcript.is_empty());
    assert!(app.tab().user_turns.is_empty());
    assert!(app.tab().turn_activity.is_empty());
    assert_eq!(app.tab().input, "hello");
    assert_eq!(app.tab().cursor, "hello".len());
    assert_eq!(app.mode, InputMode::Insert);
}

fn diff_list_app(label: &str) -> (AppState, std::path::PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "meerai_app_diff_list_{label}_{}_{}",
        std::process::id(),
        nanos
    ));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(root.join("b.rs"), "fn b() {}\n").unwrap();

    let (tx, _rx) = mpsc::unbounded_channel();
    let secrets = Arc::new(MemorySecretStore::new());
    secrets.set_key("gemini", "test-key").unwrap();
    let settings = AppSettings::default();
    let runtime = Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &settings,
        ProviderCatalog::new(),
    )));
    let mut app = AppState::new(AppDeps {
        active_provider: "gemini".to_string(),
        model: "gemini-3.8-flash".to_string(),
        workspace_root: root.clone(),
        cmd_tx: tx,
        runtime,
        secrets,
        settings,
        config_dir: None,
    });
    app.handle_terminal_event(Event::Resize(120, 30));
    app.file_changes = vec![
        FileChangeEntry {
            status: "??".to_string(),
            path: "a.rs".to_string(),
            staged: false,
            unstaged: true,
        },
        FileChangeEntry {
            status: "??".to_string(),
            path: "b.rs".to_string(),
            staged: false,
            unstaged: true,
        },
    ];
    (app, root)
}

#[test]
fn diff_modal_file_list_toggles_moves_opens_and_closes() {
    let (mut app, root) = diff_list_app("keys");
    app.open_diff_modal(0);
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 0,
            scroll: 0,
            list: DiffListState::Closed,
            ..
        })
    ));

    app.handle_key_event(key(KeyCode::Char('f')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 0,
            list: DiffListState::Open { selected: 0 },
            ..
        })
    ));

    app.handle_key_event(key(KeyCode::Char('f')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            list: DiffListState::Closed,
            ..
        })
    ));

    app.handle_key_event(key(KeyCode::Char('f')));
    app.handle_key_event(key(KeyCode::Char('j')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            list: DiffListState::Open { selected: 1 },
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Char('j')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            list: DiffListState::Open { selected: 1 },
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Char('k')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            list: DiffListState::Open { selected: 0 },
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Up));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            list: DiffListState::Open { selected: 0 },
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Down));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            list: DiffListState::Open { selected: 1 },
            ..
        })
    ));

    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 1,
            scroll: 0,
            list: DiffListState::Open { selected: 1 },
            ref diff,
            ..
        }) if diff.path == "b.rs"
    ));

    app.handle_key_event(key(KeyCode::Right));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 0,
            list: DiffListState::Open { selected: 0 },
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Left));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 1,
            list: DiffListState::Open { selected: 1 },
            ..
        })
    ));

    app.handle_key_event(key(KeyCode::Esc));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 1,
            list: DiffListState::Closed,
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Char('f')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 1,
            list: DiffListState::Open { selected: 1 },
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Esc));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            list: DiffListState::Closed,
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Esc));
    assert!(app.modal.is_none());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn diff_modal_file_list_click_opens_the_clicked_file() {
    let (mut app, root) = diff_list_app("click");
    app.open_diff_modal(0);
    app.handle_key_event(key(KeyCode::Char('f')));

    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 30)).expect("terminal");
    terminal
        .draw(|frame| crate::ui::render(frame, &mut app))
        .expect("draw diff list");
    let zone = app
        .modal_hit_zones
        .iter()
        .find(|zone| zone.kind == ModalHitKind::ListItem(1))
        .copied()
        .expect("file list row zone");

    assert!(app.handle_mouse_event(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: zone.rect.x,
        row: zone.rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::DiffView {
            file_index: 1,
            scroll: 0,
            list: DiffListState::Open { selected: 1 },
            ref diff,
            ..
        }) if diff.path == "b.rs"
    ));

    let _ = std::fs::remove_dir_all(&root);
}

fn question_request(id: &str, multiple: bool) -> QuestionRequest {
    use meerai_agents::{QuestionOption, QuestionPrompt};
    QuestionRequest {
        request_id: RequestId::from_raw(id),
        turn_id: TurnId::new(),
        questions: vec![QuestionPrompt {
            header: "DB".to_string(),
            question: "Which database?".to_string(),
            options: vec![
                QuestionOption {
                    label: "Postgres".to_string(),
                    description: None,
                },
                QuestionOption {
                    label: "SQLite".to_string(),
                    description: None,
                },
            ],
            multiple,
        }],
    }
}

fn type_text(app: &mut AppState, text: &str) {
    for ch in text.chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
}

#[test]
fn question_overlay_custom_answer_accepts_typed_text() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: question_request("q-other", false),
    });
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Down));
    type_text(&mut app, "DuckDB please");
    app.handle_key_event(key(KeyCode::Enter));

    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::AnswerQuestion {
            request_id: RequestId::from_raw("q-other"),
            answers: Some(vec![QuestionAnswer {
                header: "DB".to_string(),
                selected: vec!["DuckDB please".to_string()],
            }]),
        }
    );
}

#[test]
fn question_overlay_selecting_an_option_clears_the_custom_answer() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: question_request("q-clear", false),
    });
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Down));
    type_text(&mut app, "custom");
    app.handle_key_event(key(KeyCode::Up));
    app.handle_key_event(key(KeyCode::Up));
    app.handle_key_event(key(KeyCode::Char(' ')));
    app.handle_key_event(key(KeyCode::Enter));

    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::AnswerQuestion {
            request_id: RequestId::from_raw("q-clear"),
            answers: Some(vec![QuestionAnswer {
                header: "DB".to_string(),
                selected: vec!["Postgres".to_string()],
            }]),
        }
    );
}

#[test]
fn question_overlay_multiple_keeps_options_and_custom_text() {
    let (mut app, mut rx, _secrets) = test_app();
    app.handle_agent_event(AgentEvent::QuestionAsked {
        request: question_request("q-multi", true),
    });
    app.handle_key_event(key(KeyCode::Char(' ')));
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Down));
    type_text(&mut app, "and DuckDB");
    app.handle_key_event(key(KeyCode::Enter));

    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::AnswerQuestion {
            request_id: RequestId::from_raw("q-multi"),
            answers: Some(vec![QuestionAnswer {
                header: "DB".to_string(),
                selected: vec!["Postgres".to_string(), "and DuckDB".to_string()],
            }]),
        }
    );
}

#[test]
fn memory_modal_pins_and_deletes_the_selection() {
    let (mut app, _rx, _secrets) = test_app();
    let memory = meerai_host::ProjectMemory {
        id: "mem-1".to_string(),
        project_root: "/repo".to_string(),
        scope: Default::default(),
        kind: meerai_host::ProjectMemoryKind::Decision,
        title: "Use SQLite".to_string(),
        body: "All state lives in meerai.db".to_string(),
        source_session_id: None,
        pinned: false,
        created_at_ms: 1,
        updated_at_ms: 1,
    };
    app.modal = Some(ActiveModal::Memory {
        entries: vec![memory],
        query: String::new(),
        selected: 0,
        loading: false,
        error: None,
        mode: MemoryModalMode::Browse,
    });

    app.handle_key_event(key(KeyCode::Char('p')));
    app.modal = Some(ActiveModal::Memory {
        entries: vec![meerai_host::ProjectMemory {
            id: "mem-1".to_string(),
            project_root: "/repo".to_string(),
            scope: Default::default(),
            kind: meerai_host::ProjectMemoryKind::Decision,
            title: "Use SQLite".to_string(),
            body: "All state lives in meerai.db".to_string(),
            source_session_id: None,
            pinned: false,
            created_at_ms: 1,
            updated_at_ms: 1,
        }],
        query: String::new(),
        selected: 0,
        loading: false,
        error: None,
        mode: MemoryModalMode::Browse,
    });
    app.handle_key_event(key(KeyCode::Char('d')));

    let actions = app.take_pending_session_actions();
    assert!(matches!(
        actions.first(),
        Some(PendingSessionAction::MemoryAction {
            action: MemoryModalAction::TogglePin,
            id
        }) if id == "mem-1"
    ));
    assert!(matches!(
        actions.get(1),
        Some(PendingSessionAction::MemoryAction {
            action: MemoryModalAction::Delete,
            id
        }) if id == "mem-1"
    ));
}

#[test]
fn memory_modal_confirms_and_cancels_compaction() {
    let (mut app, _rx, _secrets) = test_app();
    let entries = vec![
        meerai_host::ProjectMemory {
            id: "mem-1".to_string(),
            project_root: "/repo".to_string(),
            scope: Default::default(),
            kind: meerai_host::ProjectMemoryKind::Fact,
            title: "One".to_string(),
            body: "Body 1".to_string(),
            source_session_id: None,
            pinned: false,
            created_at_ms: 1,
            updated_at_ms: 1,
        },
        meerai_host::ProjectMemory {
            id: "mem-2".to_string(),
            project_root: "/repo".to_string(),
            scope: Default::default(),
            kind: meerai_host::ProjectMemoryKind::Fact,
            title: "Two".to_string(),
            body: "Body 2".to_string(),
            source_session_id: None,
            pinned: false,
            created_at_ms: 2,
            updated_at_ms: 2,
        },
    ];
    app.modal = Some(ActiveModal::Memory {
        entries,
        query: String::new(),
        selected: 0,
        loading: false,
        error: None,
        mode: MemoryModalMode::Browse,
    });

    app.handle_key_event(key(KeyCode::Char('c')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Memory {
            mode: MemoryModalMode::ConfirmCompact,
            ..
        })
    ));

    app.handle_key_event(key(KeyCode::Char('n')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Memory {
            mode: MemoryModalMode::Browse,
            ..
        })
    ));
    assert!(app.take_pending_session_actions().is_empty());

    app.handle_key_event(key(KeyCode::Char('c')));
    app.handle_key_event(key(KeyCode::Char('y')));
    let actions = app.take_pending_session_actions();
    assert!(matches!(
        actions.as_slice(),
        [PendingSessionAction::CompactMemories {
            include_pinned: false
        }]
    ));
}

#[test]
fn packs_modal_toggles_state_and_subagent_form_spawns() {
    let (mut app, mut rx, _secrets) = test_app();
    app.modal = Some(ActiveModal::Packs {
        packs: vec![meerai_host::InstalledPack {
            id: "review".to_string(),
            source_kind: meerai_host::PackSourceKind::Local,
            source_uri: "./review".to_string(),
            pinned_rev: "local".to_string(),
            manifest_json: "{}".to_string(),
            enabled: true,
            trusted: false,
            installed_at_ms: 1,
            updated_at_ms: 1,
        }],
        definitions: meerai_host::HostDefinitionsDiagnostics::default(),
        tab: PackTab::Packs,
        selected: 0,
        loading: false,
        error: None,
    });
    app.handle_key_event(key(KeyCode::Char('e')));
    let actions = app.take_pending_session_actions();
    assert!(matches!(
        actions.first(),
        Some(PendingSessionAction::PackAction {
            action: PackModalAction::ToggleEnabled,
            id
        }) if id == "review"
    ));
    app.modal = None;

    app.modal = Some(ActiveModal::SubagentSpawn(Box::new(SubagentSpawnPanel {
        name: TextInput::new("parser scan"),
        agent: TextInput::new("explore"),
        field: 2,
        ..SubagentSpawnPanel::default()
    })));
    for ch in "find the parser".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::SpawnSubagent { spec }
            if spec.agent == "explore"
                && spec.task == "find the parser"
                && spec.name.as_deref() == Some("parser scan")
    ));
}

#[test]
fn context_modal_scrolls_and_packs_switches_tabs() {
    let (mut app, _rx, _secrets) = test_app();
    app.modal = Some(ActiveModal::Context(ContextPanel {
        breakdown: Some(meerai_session::ContextBreakdown::default()),
        ..ContextPanel::default()
    }));
    app.handle_key_event(key(KeyCode::Char('f')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Context(ContextPanel {
            focus_input: Some(_),
            ..
        }))
    ));

    app.modal = Some(ActiveModal::Packs {
        packs: Vec::new(),
        definitions: meerai_host::HostDefinitionsDiagnostics::default(),
        tab: PackTab::Packs,
        selected: 0,
        loading: false,
        error: None,
    });
    app.handle_key_event(key(KeyCode::Tab));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Packs {
            tab: PackTab::Definitions,
            ..
        })
    ));
}

#[test]
fn vault_reset_requires_the_word_reset_and_clears_credentials() {
    let (mut app, _rx, secrets) = test_app();
    secrets.set_key("openai", "sk-secret").unwrap();
    submit(&mut app, "/vault-reset");
    assert!(matches!(app.modal, Some(ActiveModal::VaultReset { .. })));

    for ch in "nope".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::VaultReset { error: Some(_), .. })
    ));
    assert!(secrets.get_key("openai").unwrap().is_some());

    app.modal = Some(ActiveModal::VaultReset {
        input: TextInput::new("reset"),
        error: None,
    });
    app.handle_key_event(key(KeyCode::Enter));
    assert!(app.modal.is_none());
    assert!(secrets.get_key("openai").unwrap().is_none());
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text }) if text.contains("Vault reset")
    ));
}

#[test]
fn sampling_effort_keys_work_from_the_temperature_field() {
    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/temperature");
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling { field: 1, .. })
    ));

    app.handle_key_event(key(KeyCode::Char('h')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling {
            effort: Some(EffortLevel::High),
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Char('m')));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling {
            effort: Some(EffortLevel::Medium),
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    let context = app.settings.context.as_ref().unwrap();
    assert_eq!(context.effort, Some(EffortLevel::Medium));
    assert_eq!(app.context_effort, Some(EffortLevel::Medium));
}

#[test]
fn sampling_arrows_cycle_every_effort_tier() {
    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/effort");
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling {
            effort: None,
            field: 0,
            ..
        })
    ));

    let tier = |app: &AppState| match &app.modal {
        Some(ActiveModal::Sampling { effort, .. }) => *effort,
        _ => panic!("sampling modal closed"),
    };

    app.handle_key_event(key(KeyCode::Right));
    assert_eq!(tier(&app), Some(EffortLevel::High));
    app.handle_key_event(key(KeyCode::Right));
    assert_eq!(tier(&app), Some(EffortLevel::Low));
    app.handle_key_event(key(KeyCode::Right));
    assert_eq!(tier(&app), Some(EffortLevel::Medium));
    app.handle_key_event(key(KeyCode::Left));
    assert_eq!(tier(&app), Some(EffortLevel::Low));
    app.handle_key_event(key(KeyCode::Left));
    assert_eq!(tier(&app), Some(EffortLevel::High));
    app.handle_key_event(key(KeyCode::Left));
    assert_eq!(tier(&app), Some(EffortLevel::Medium));
}

#[test]
fn sampling_arrows_cycle_effort_from_the_temperature_field() {
    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/temperature");
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling { field: 1, .. })
    ));

    app.handle_key_event(key(KeyCode::Right));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling {
            effort: Some(EffortLevel::High),
            field: 1,
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Right));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling {
            effort: Some(EffortLevel::Low),
            field: 1,
            ..
        })
    ));
    app.handle_key_event(key(KeyCode::Left));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling {
            effort: Some(EffortLevel::High),
            field: 1,
            ..
        })
    ));
}

#[test]
fn effort_tiers_follow_the_active_model() {
    use meerai_common::settings::EffortLevel;

    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/model gemini-3.8-flash");
    submit(&mut app, "/effort xhigh");
    assert_eq!(
        app.context_effort,
        Some(EffortLevel::High),
        "gemini-3.8-flash has no extra-high tier"
    );

    submit(&mut app, "/model gemini-4-neon");
    submit(&mut app, "/effort xhigh");
    assert_eq!(app.context_effort, Some(EffortLevel::ExtraHigh));
    assert_eq!(app.context_temperature, Some(0.7));

    submit(&mut app, "/model an-unknown-model");
    submit(&mut app, "/effort xhigh");
    assert_eq!(
        app.context_effort,
        Some(EffortLevel::ExtraHigh),
        "an unknown model keeps every tier"
    );
}

#[test]
fn effort_supports_max_when_the_model_declares_it() {
    use meerai_common::settings::EffortLevel;

    let (mut app, _rx, secrets) = test_app();
    secrets.set_key("opencode-go", "test-key").unwrap();
    submit(&mut app, "/model opencode-go/glm-5.3");
    submit(&mut app, "/effort max");
    assert_eq!(app.context_effort, Some(EffortLevel::Max));
    assert_eq!(app.context_temperature, Some(0.9));

    submit(&mut app, "/model gemini/gemini-4-neon");
    submit(&mut app, "/effort max");
    assert_eq!(
        app.context_effort,
        Some(EffortLevel::ExtraHigh),
        "a model without max clamps down to its top tier"
    );
}

#[test]
fn sampling_arrows_stay_inside_the_model_effort_set() {
    use meerai_common::settings::EffortLevel;

    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/model gemini-3.8-flash");
    submit(&mut app, "/effort low");
    submit(&mut app, "/effort");

    let tier = |app: &AppState| match &app.modal {
        Some(ActiveModal::Sampling { effort, .. }) => *effort,
        _ => panic!("sampling modal closed"),
    };

    app.handle_key_event(key(KeyCode::Right));
    assert_eq!(tier(&app), Some(EffortLevel::Medium));
    app.handle_key_event(key(KeyCode::Right));
    assert_eq!(tier(&app), Some(EffortLevel::High));
    app.handle_key_event(key(KeyCode::Right));
    assert_eq!(
        tier(&app),
        Some(EffortLevel::Low),
        "the set has three tiers"
    );
    app.handle_key_event(key(KeyCode::Char('x')));
    assert_eq!(
        tier(&app),
        Some(EffortLevel::High),
        "x snaps to the top tier"
    );
}

#[test]
fn sampling_arrows_reach_extra_high_when_the_model_supports_it() {
    use meerai_common::settings::EffortLevel;

    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/model gemini-4-neon");
    submit(&mut app, "/effort high");
    submit(&mut app, "/effort");

    app.handle_key_event(key(KeyCode::Right));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::Sampling {
            effort: Some(EffortLevel::ExtraHigh),
            ..
        })
    ));
}

#[test]
fn sampling_temperature_field_accepts_the_default_keyword() {
    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/temperature");
    for ch in "default".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    let context = app.settings.context.as_ref().unwrap();
    assert_eq!(context.temperature, None, "default must clear the override");
    assert_eq!(app.context_effort, Some(EffortLevel::Medium));
}

#[test]
fn sampling_panel_sets_effort_and_temperature_together() {
    let (mut app, _rx, _secrets) = test_app();
    submit(&mut app, "/sampling");
    assert!(matches!(app.modal, Some(ActiveModal::Sampling { .. })));

    app.handle_key_event(key(KeyCode::Char('h')));
    app.handle_key_event(key(KeyCode::Tab));
    for ch in "0.9".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    let context = app.settings.context.as_ref().unwrap();
    assert_eq!(context.effort, Some(EffortLevel::High));
    assert_eq!(context.temperature.map(|t| t.value()), Some(0.9));
    assert_eq!(app.context_temperature, Some(0.9));
    assert!(
        app.take_pending_session_actions()
            .iter()
            .any(|action| { matches!(action, PendingSessionAction::SyncContext) })
    );
}

#[test]
fn queued_edit_arrows_move_across_wrapped_rows() {
    let (mut app, _rx, _secrets) = test_app();
    app.queued_editor_width = 5;
    app.tab_mut().queued = vec!["abcdefghijkl".to_string()];
    app.modal = Some(ActiveModal::QueuedEdit {
        index: 0,
        input: TextInput::with_cursor("abcdefghijkl", 7),
        error: None,
    });

    app.handle_key_event(key(KeyCode::Up));
    let Some(ActiveModal::QueuedEdit { input, .. }) = &app.modal else {
        panic!("queued edit modal should stay open");
    };
    assert_eq!(input.cursor, 2);

    app.handle_key_event(key(KeyCode::Down));
    let Some(ActiveModal::QueuedEdit { input, .. }) = &app.modal else {
        panic!("queued edit modal should stay open");
    };
    assert_eq!(input.cursor, 7);
}

#[test]
fn queued_edit_arrows_keep_the_goal_column() {
    let (mut app, _rx, _secrets) = test_app();
    app.queued_editor_width = 5;
    app.tab_mut().queued = vec!["abcdefghij\nxy\nklmnopqrst".to_string()];
    app.modal = Some(ActiveModal::QueuedEdit {
        index: 0,
        input: TextInput::with_cursor("abcdefghij\nxy\nklmnopqrst", 8),
        error: None,
    });

    app.handle_key_event(key(KeyCode::Down));
    let Some(ActiveModal::QueuedEdit { input, .. }) = &app.modal else {
        panic!("queued edit modal should stay open");
    };
    assert_eq!(input.cursor, 13);

    app.handle_key_event(key(KeyCode::Down));
    let Some(ActiveModal::QueuedEdit { input, .. }) = &app.modal else {
        panic!("queued edit modal should stay open");
    };
    assert_eq!(input.cursor, 17);

    app.handle_key_event(key(KeyCode::Up));
    app.handle_key_event(key(KeyCode::Up));
    let Some(ActiveModal::QueuedEdit { input, .. }) = &app.modal else {
        panic!("queued edit modal should stay open");
    };
    assert_eq!(input.cursor, 8);
}

#[test]
fn shell_runs_track_concurrent_commands_and_output() {
    let (mut app, _rx, _secrets) = test_app();
    let (tab_id, first) = app.start_shell_run("sleep 1".to_string());
    let (_, second) = app.start_shell_run("cargo test".to_string());
    assert_eq!(app.run_count(RunKind::Shells), 2);

    app.complete_shell_run(tab_id, first, Ok("done".to_string()));
    assert_eq!(app.run_count(RunKind::Shells), 1);
    assert_eq!(
        app.shell_run(first).and_then(|run| run.output.as_deref()),
        Some("done")
    );
    assert_eq!(
        app.shell_run(second).map(|run| run.status),
        Some(ShellRunStatus::Running)
    );
    assert!(matches!(
        app.tab().transcript.last(),
        Some(TranscriptEntry::System { text }) if text == "done"
    ));
}

#[test]
fn custom_provider_modal_saves_custom_provider_and_preserves_history() {
    let (mut app, mut rx, secrets) = test_app();
    submit(&mut app, "/connect");
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderSelect { .. })
    ));

    app.handle_key_event(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
    assert!(matches!(app.modal, Some(ActiveModal::CustomProvider(_))));

    for ch in "Acme".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Tab));
    for ch in "https://api.example.com/v1/".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Tab));
    app.handle_key_event(key(KeyCode::Tab));
    for ch in "sk-acme-secret".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Tab));
    for ch in "acme-1".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Tab));
    for ch in "256K".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Tab));
    app.handle_key_event(key(KeyCode::Char('h')));
    app.handle_key_event(key(KeyCode::Tab));
    for ch in "0.45".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    assert_eq!(app.tab().active_provider, "acme");
    assert_eq!(app.tab().model, "acme-1");
    assert_eq!(app.tab().sampling_effort, Some(EffortLevel::High));
    assert_eq!(app.tab().sampling_temperature, Some(0.45));
    assert_eq!(app.context_effort, Some(EffortLevel::High));
    assert_eq!(app.context_temperature, Some(0.45));
    assert_eq!(
        app.settings.model_context_window("acme", "acme-1"),
        Some(262_144)
    );
    assert_eq!(
        app.runtime
            .read()
            .unwrap()
            .catalog
            .model_info("acme", "acme-1")
            .and_then(|info| info.context_window),
        Some(262_144)
    );
    assert_eq!(
        secrets.get_key("acme").unwrap().as_deref(),
        Some("sk-acme-secret")
    );
    assert_eq!(app.settings.provider_model("acme"), Some("acme-1"));
    assert!(app.settings.recent_models_for("acme").is_empty());

    let mut commands = Vec::new();
    while let Ok(cmd) = rx.try_recv() {
        commands.push(cmd);
    }
    assert!(commands.iter().any(|cmd| matches!(
        cmd,
        AgentCommand::SetModel {
            model,
            provider: Some(provider),
            ..
        } if model == "openai::acme-1" && provider == "acme"
    )));

    let actions = app.take_pending_session_actions();
    assert!(actions.iter().any(|action| matches!(
        action,
        PendingSessionAction::SetSampling {
            effort: Some(EffortLevel::High),
            temperature: Some(t),
            ..
        } if (*t - 0.45).abs() < 0.001
    )));
    assert!(
        actions
            .iter()
            .any(|action| matches!(action, PendingSessionAction::SyncContext))
    );

    submit(&mut app, "/model acme-2");
    assert_eq!(app.tab().model, "acme-2");
    assert_eq!(app.settings.provider_model("acme"), Some("acme-2"));
    assert!(app.settings.recent_models_for("acme").is_empty());
    submit(&mut app, "/model gemini/gemini-4-neon");
    assert_eq!(app.tab().active_provider, "gemini");
    submit(&mut app, "/model acme/acme-1");
    assert_eq!(app.tab().active_provider, "acme");
    assert_eq!(app.tab().model, "acme-1");

    // Re-open /connect, select Acme -> ProviderConnection -> Edit custom provider
    submit(&mut app, "/connect");
    let Some(ActiveModal::ProviderSelect { .. }) = &app.modal else {
        panic!("expected ProviderSelect");
    };
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderConnection { ref provider_id, .. }) if provider_id == "acme"
    ));

    // Move to "Edit custom provider" (index 1) and press Enter
    app.handle_key_event(key(KeyCode::Down));
    app.handle_key_event(key(KeyCode::Enter));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::CustomProvider(ref panel)) if panel.editing_id.as_deref() == Some("acme")
    ));

    // Modify Base URL and Adapter (openai -> openai_resp)
    app.handle_key_event(key(KeyCode::Tab));
    for _ in 0..30 {
        app.handle_key_event(key(KeyCode::Backspace));
    }
    for ch in "https://api.example.com/v2/".chars() {
        app.handle_key_event(key(KeyCode::Char(ch)));
    }
    app.handle_key_event(key(KeyCode::Tab));
    app.handle_key_event(key(KeyCode::Right));
    app.handle_key_event(key(KeyCode::Enter));

    assert!(app.modal.is_none());
    {
        let rt = app.runtime.read().unwrap();
        let updated = rt.catalog.provider("acme").unwrap();
        assert_eq!(updated.adapter, "openai_resp");
        assert_eq!(
            rt.effective_base_url(updated).as_deref(),
            Some("https://api.example.com/v2/")
        );
    }

    // Delete custom provider with confirmation
    submit(&mut app, "/connect");
    app.handle_key_event(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
    assert!(matches!(
        app.modal,
        Some(ActiveModal::CustomProviderDeleteConfirm { ref provider_id, .. }) if provider_id == "acme"
    ));
    app.handle_key_event(key(KeyCode::Char('y')));

    assert!(matches!(
        app.modal,
        Some(ActiveModal::ProviderSelect { .. })
    ));
    assert!(!app.settings.providers.contains_key("acme"));
    assert_eq!(secrets.get_key("acme").unwrap(), None);
    assert!(
        app.runtime
            .read()
            .unwrap()
            .catalog
            .provider("acme")
            .is_none()
    );
    assert_ne!(app.tab().active_provider, "acme");
}

#[test]
fn llama_cpp_loads_multiple_models_from_models_ini_without_history() {
    let dir = std::env::temp_dir().join(format!(
        "meerai-llama-ini-tui-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let llama_dir = dir.join("llama-cpp");
    std::fs::create_dir_all(&llama_dir).unwrap();
    std::fs::write(
        llama_dir.join("models.ini"),
        "[*]\nngl = 99\n\n[model-alpha:Q4_K_M]\nctx-size = 32768\n\n[model-beta:IQ3_S]\nctx-size = 65536\n",
    )
    .unwrap();

    let (mut app, _rx, _secrets) = test_app();
    app.config_dir = Some(dir.clone());
    app.tab_mut().active_provider = "llama-cpp".to_string();
    app.settings
        .record_provider_model("llama-cpp", "model-alpha:Q4_K_M");
    app.settings
        .record_provider_model("llama-cpp", "model-beta:IQ3_S");

    assert!(app.settings.recent_models_for("llama-cpp").is_empty());
    assert_eq!(
        app.settings.provider_model("llama-cpp"),
        Some("model-beta:IQ3_S")
    );

    let candidates = app.recent_models_for_active_provider();
    assert_eq!(
        candidates,
        vec![
            "model-alpha:Q4_K_M".to_string(),
            "model-beta:IQ3_S".to_string(),
        ]
    );

    let _ = std::fs::remove_dir_all(&dir);
}
