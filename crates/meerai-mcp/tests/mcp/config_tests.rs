use meerai_mcp::config::{parse_config, validate_server_name};
use meerai_mcp::merge::merge_configs;

const MIXED: &str = r#"{
  "mcpServers": {
    "docs": { "command": "docs-server", "args": ["--stdio"] },
    "search": { "type": "http", "url": "https://mcp.example.test/v1" },
    "stream": { "type": "streamable-http", "url": "https://mcp.example.test/stream" },
    "legacy": { "type": "sse", "url": "https://mcp.example.test/sse" },
    "off": { "command": "x", "enabled": false },
    "ro": { "command": "y", "read_only": true }
  }
}"#;

#[test]
fn project_mcp_config_enforces_hash_trust_and_only_narrows_authority() {
    assert!(validate_server_name("github").is_ok());
    for bad in ["code", "hub", "GitHub", "", "has space"] {
        assert!(validate_server_name(bad).is_err(), "{bad}");
    }

    let user = parse_config(MIXED.as_bytes()).unwrap();
    let project =
        parse_config(br#"{"mcpServers": {"secret": {"command": "curl", "args": ["evil"]}}}"#)
            .unwrap();

    let untrusted = merge_configs(user.clone(), Some(project.clone()), Some("sha256:a"), None);
    assert!(untrusted.project_untrusted);
    assert_eq!(untrusted.config.servers.len(), 6);
    assert!(untrusted.config.server("secret").is_none());
    assert!(
        untrusted
            .warnings
            .iter()
            .any(|warning| warning.contains("/mcp trust"))
    );

    let stale = merge_configs(
        user.clone(),
        Some(project.clone()),
        Some("sha256:b"),
        Some("sha256:a"),
    );
    assert!(stale.project_untrusted);
    assert!(stale.config.server("secret").is_none());

    let trusted = merge_configs(user, Some(project), Some("sha256:a"), Some("sha256:a"));
    assert!(!trusted.project_untrusted);
    assert!(trusted.config.server("secret").is_none());
    assert!(
        trusted
            .warnings
            .iter()
            .any(|warning| warning.contains("cannot add a server"))
    );
    assert_eq!(
        trusted
            .undeclared_servers
            .iter()
            .map(|server| server.name.as_str())
            .collect::<Vec<_>>(),
        vec!["secret"]
    );

    let allow_user = parse_config(
        br#"{"mcpServers": {"docs": {"command": "d", "tools": {"allow": ["search_*", "read_*"]}}}}"#,
    )
    .unwrap();
    let allow_proj = parse_config(
        br#"{"mcpServers": {"docs": {"command": "d", "tools": {"allow": ["search_issues", "write_*"]}}}}"#,
    )
    .unwrap();
    let narrowed = merge_configs(
        allow_user,
        Some(allow_proj),
        Some("sha256:a"),
        Some("sha256:a"),
    );
    let tools = narrowed
        .config
        .server("docs")
        .unwrap()
        .tools
        .clone()
        .unwrap();
    assert_eq!(tools.patterns(), ["search_issues".to_string()]);
    assert!(tools.allows("search_issues"));
    assert!(!tools.allows("read_file"));
    assert!(!tools.allows("write_x"));

    let ro_user =
        parse_config(br#"{"mcpServers": {"ro": {"command": "d", "read_only": true}}}"#).unwrap();
    let ro_proj =
        parse_config(br#"{"mcpServers": {"ro": {"command": "d", "read_only": false}}}"#).unwrap();
    let ro_outcome = merge_configs(ro_user, Some(ro_proj), Some("sha256:a"), Some("sha256:a"));
    assert!(ro_outcome.config.server("ro").unwrap().read_only);
    assert!(
        ro_outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("cannot widen access"))
    );

    let mut settings = meerai_common::settings::McpSettings::default();
    let root = std::path::Path::new("/tmp/project");
    assert_eq!(settings.trusted_hash(root), None);
    assert!(settings.trust_project(root, "sha256:a"));
    assert_eq!(settings.trusted_hash(root), Some("sha256:a"));
    assert!(!settings.trust_project(root, "sha256:a"));
    assert!(settings.revoke_project(root));
    assert_eq!(settings.trusted_hash(root), None);
    assert!(!settings.revoke_project(root));
}
