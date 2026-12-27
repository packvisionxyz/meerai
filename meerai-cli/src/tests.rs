use std::path::PathBuf;

use meerai_agents::events::{ApprovalDecision, ApprovalKind, ApprovalRequest, RequestId};
use meerai_agents::{AcpRunToolset, AgentCommand, AgentEvent, HarnessConfig};
use meerai_common::definitions::AgentMode;
use meerai_common::settings::{AppSettings, ContextSettings};
use meerai_core::env::now_millis;
use meerai_core::{EffectClass, Toolset};
use meerai_host::SessionOpener;
use meerai_session::{SessionSummary, TurnId, latest_session, list_sessions};
use meerai_tools::{CodeTools, LspToolset, RepoMapToolset, SearchAsCodeToolset};
use tokio::sync::mpsc;

use super::cli::*;
use super::headless::*;
use super::sessions_cmd::*;
use super::*;

#[test]
fn parses_studio_subcommands() {
    let projects = parse_args(vec![
        "studio".to_string(),
        "projects".to_string(),
        "--json".to_string(),
    ])
    .unwrap();
    assert_eq!(
        projects.subcommand,
        Some(CliSubcommand::Studio(StudioCommand::Projects {
            json: true
        }))
    );

    let reindex = parse_args(vec![
        "studio".to_string(),
        "reindex".to_string(),
        "stu_1".to_string(),
    ])
    .unwrap();
    assert_eq!(
        reindex.subcommand,
        Some(CliSubcommand::Studio(StudioCommand::Reindex {
            project_id: "stu_1".to_string()
        }))
    );

    let validate = parse_args(vec![
        "studio".to_string(),
        "validate".to_string(),
        "stu_1".to_string(),
    ])
    .unwrap();
    assert_eq!(
        validate.subcommand,
        Some(CliSubcommand::Studio(StudioCommand::Validate {
            project_id: "stu_1".to_string()
        }))
    );

    let eval = parse_args(vec![
        "studio".to_string(),
        "eval".to_string(),
        "stu_1".to_string(),
        "--suite".to_string(),
        "evals/core.json".to_string(),
        "--fail-below=85.5".to_string(),
    ])
    .unwrap();
    assert_eq!(
        eval.subcommand,
        Some(CliSubcommand::Studio(StudioCommand::Eval {
            project_id: "stu_1".to_string(),
            suite: PathBuf::from("evals/core.json"),
            fail_below: Some(85.5),
        }))
    );

    assert!(
        parse_args(vec![
            "studio".to_string(),
            "eval".to_string(),
            "stu_1".to_string()
        ])
        .is_err()
    );
}

#[test]
fn parses_provider_model_and_system_flags() {
    let parsed = parse_args(vec![
        "-p".to_string(),
        "opencode-go".to_string(),
        "-m".to_string(),
        "glm-5.3".to_string(),
        "--system".to_string(),
        "Be concise.".to_string(),
    ])
    .unwrap();
    assert_eq!(parsed.provider.as_deref(), Some("opencode-go"));
    assert_eq!(parsed.model.as_deref(), Some("glm-5.3"));
    assert_eq!(parsed.system, "Be concise.");
    assert!(!parsed.show_help);

    let equals_parsed = parse_args(vec![
        "--provider=openrouter".to_string(),
        "--model=claude-sonnet-4-5".to_string(),
        "--system=Test".to_string(),
    ])
    .unwrap();
    assert_eq!(equals_parsed.provider.as_deref(), Some("openrouter"));
    assert_eq!(equals_parsed.model.as_deref(), Some("claude-sonnet-4-5"));
    assert_eq!(equals_parsed.system, "Test");

    assert!(parse_args(vec!["--unknown".to_string()]).is_err());
}

#[test]
fn parses_headless_and_mode_flags() {
    let prompt = parse_args(vec!["--prompt".to_string(), "hi".to_string()]).unwrap();
    assert_eq!(prompt.prompt.as_deref(), Some("hi"));
    assert!(!prompt.json);
    assert_eq!(prompt.provider, None);

    let print_alias = parse_args(vec!["--print=hello".to_string()]).unwrap();
    assert_eq!(print_alias.prompt.as_deref(), Some("hello"));

    let json = parse_args(vec![
        "--prompt".to_string(),
        "hi".to_string(),
        "--json".to_string(),
    ])
    .unwrap();
    assert!(json.json);

    assert!(parse_args(vec!["--json".to_string()]).is_err());

    let mode = parse_args(vec![
        "--prompt".to_string(),
        "hi".to_string(),
        "--mode=auto".to_string(),
    ])
    .unwrap();
    assert_eq!(mode.mode.as_deref(), Some("auto"));

    let flex = parse_args(vec!["--service-tier".to_string(), "flex".to_string()]).unwrap();
    assert_eq!(flex.service_tier.as_deref(), Some("flex"));

    let standard = parse_args(vec!["--service-tier=standard".to_string()]).unwrap();
    assert_eq!(standard.service_tier.as_deref(), Some("standard"));

    let provider = parse_args(vec!["-p".to_string(), "gemini".to_string()]).unwrap();
    assert_eq!(provider.provider.as_deref(), Some("gemini"));

    assert!(
        parse_args(vec![
            "auth".to_string(),
            "list".to_string(),
            "--prompt".to_string(),
            "hi".to_string(),
        ])
        .is_err()
    );
    assert!(parse_args(vec!["--mode".to_string()]).is_err());
    assert!(parse_args(vec!["--prompt".to_string()]).is_err());
}

#[test]
fn parses_version_flag() {
    let long = parse_args(vec!["--version".to_string()]).unwrap();
    assert!(long.version);
    assert!(!long.show_help);
    assert_eq!(long.prompt, None);

    let short = parse_args(vec!["-V".to_string()]).unwrap();
    assert!(short.version);

    let prompt = parse_args(vec!["--prompt".to_string(), "hi".to_string()]).unwrap();
    assert!(!prompt.version);
}

fn test_agent(id: &str, model: Option<&str>, steps: Option<usize>) -> AgentDefinition {
    AgentDefinition {
        id: id.to_string(),
        source: meerai_common::definitions::DefinitionSource::Agents,
        description: None,
        model: model.map(str::to_string),
        steps,
        mode: AgentMode::All,
        enabled: true,
        permissions: Vec::new(),
        prompt: format!("Prompt for {id}."),
        path: std::path::PathBuf::from(format!(".agents/agents/{id}.md")),
        token_estimate: 0,
        warnings: Vec::new(),
        supporting_files: Vec::new(),
    }
}

fn test_skill(id: &str) -> SkillDefinition {
    SkillDefinition {
        id: id.to_string(),
        source: meerai_common::definitions::DefinitionSource::Claude,
        description: Some(format!("Skill {id}")),
        model_invocable: true,
        body: format!("Body for {id}."),
        path: std::path::PathBuf::from(format!(".claude/skills/{id}/SKILL.md")),
        directory: std::path::PathBuf::from(format!(".claude/skills/{id}")),
        token_estimate: 0,
        warnings: Vec::new(),
        supporting_files: Vec::new(),
        embedded_files: std::collections::BTreeMap::new(),
    }
}

fn sample_approval_event() -> AgentEvent {
    use meerai_agents::TurnId;
    use meerai_agents::events::ApprovalPreview;
    use meerai_core::EffectClass;

    AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: RequestId::from_raw("req-headless"),
            turn_id: TurnId::from_raw("turn-headless"),
            kind: ApprovalKind::ToolCall,
            preview: ApprovalPreview {
                title: "edit: src/main.rs".to_string(),
                detail: "tool: code-edit_file\neffect: write".to_string(),
            },
            effect: Some(EffectClass::Write),
        },
    }
}

fn sample_spend_approval_event() -> AgentEvent {
    use meerai_agents::TurnId;
    use meerai_agents::events::ApprovalPreview;

    AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: RequestId::from_raw("req-spend"),
            turn_id: TurnId::from_raw("turn-headless"),
            kind: ApprovalKind::Spend,
            preview: ApprovalPreview {
                title: "Session token budget reached".to_string(),
                detail: "session used 1200 of 1000 tokens".to_string(),
            },
            effect: None,
        },
    }
}

fn approval_request(event: &AgentEvent) -> &ApprovalRequest {
    match event {
        AgentEvent::ApprovalRequested { request } => request,
        other => panic!("expected approval request, got {other:?}"),
    }
}

fn session_summary(id: &str, updated_at_ms: u64) -> SessionSummary {
    SessionSummary {
        id: SessionId::from_raw(id),
        dir: std::path::PathBuf::from(format!("/tmp/{id}")),
        cwd: std::path::PathBuf::from(format!("/tmp/{id}")),
        title: None,
        model: None,
        created_at_ms: updated_at_ms,
        updated_at_ms,
        bytes: 0,
        parent_session_id: None,
    }
}

fn write_fake_session(root: &Path, id: &str, updated_at_ms: u64) {
    let store = meerai_store::Store::open(root.join("meerai.db")).unwrap();
    store
        .immediate(|tx| {
            tx.execute(
                "INSERT INTO sessions (id, project_root, cwd, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    id,
                    root.to_string_lossy(),
                    root.to_string_lossy(),
                    updated_at_ms as i64,
                    updated_at_ms as i64
                ],
            )?;
            Ok(())
        })
        .unwrap();
    std::fs::create_dir_all(root.join(id)).unwrap();
}

fn age_session(root: &std::path::Path, id: &SessionId, age_ms: u64) {
    let store = meerai_store::Store::open(root.join("meerai.db")).unwrap();
    store
        .immediate(|tx| {
            tx.execute(
                "UPDATE sessions SET updated_at_ms = ?2 WHERE id = ?1",
                (id.as_str(), now_millis().saturating_sub(age_ms)),
            )?;
            Ok(())
        })
        .unwrap();
}

fn sample_external_agent_approval_event() -> AgentEvent {
    use meerai_agents::events::ApprovalPreview;

    AgentEvent::ApprovalRequested {
        request: ApprovalRequest {
            request_id: RequestId::from_raw("req-external"),
            turn_id: meerai_agents::TurnId::from_raw("turn-headless"),
            kind: ApprovalKind::ExternalAgent,
            preview: ApprovalPreview {
                title: "External agent permission: Edit src/lib.rs".to_string(),
                detail: "external agent".to_string(),
            },
            effect: None,
        },
    }
}
