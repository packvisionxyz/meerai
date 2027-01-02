use super::cli::*;
use super::*;

#[test]
fn parses_cli_flags_and_studio_subcommands() {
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

    let prompt = parse_args(vec!["--prompt".to_string(), "hi".to_string()]).unwrap();
    assert_eq!(prompt.prompt.as_deref(), Some("hi"));
    assert!(!prompt.json);
    assert!(!prompt.version);
    assert_eq!(prompt.provider, None);
    assert_eq!(
        parse_args(vec!["--print=hello".to_string()])
            .unwrap()
            .prompt
            .as_deref(),
        Some("hello")
    );
    assert!(
        parse_args(vec![
            "--prompt".to_string(),
            "hi".to_string(),
            "--json".to_string()
        ])
        .unwrap()
        .json
    );
    assert!(parse_args(vec!["--json".to_string()]).is_err());
    assert_eq!(
        parse_args(vec![
            "--prompt".to_string(),
            "hi".to_string(),
            "--mode=auto".to_string()
        ])
        .unwrap()
        .mode
        .as_deref(),
        Some("auto")
    );
    assert_eq!(
        parse_args(vec!["--service-tier".to_string(), "flex".to_string()])
            .unwrap()
            .service_tier
            .as_deref(),
        Some("flex")
    );
    assert_eq!(
        parse_args(vec!["--service-tier=standard".to_string()])
            .unwrap()
            .service_tier
            .as_deref(),
        Some("standard")
    );
    assert_eq!(
        parse_args(vec!["-p".to_string(), "gemini".to_string()])
            .unwrap()
            .provider
            .as_deref(),
        Some("gemini")
    );
    assert!(
        parse_args(vec![
            "auth".to_string(),
            "list".to_string(),
            "--prompt".to_string(),
            "hi".to_string()
        ])
        .is_err()
    );
    assert!(parse_args(vec!["--mode".to_string()]).is_err());
    assert!(parse_args(vec!["--prompt".to_string()]).is_err());

    let long = parse_args(vec!["--version".to_string()]).unwrap();
    assert!(long.version);
    assert!(!long.show_help);
    assert_eq!(long.prompt, None);
    assert!(parse_args(vec!["-V".to_string()]).unwrap().version);
}
