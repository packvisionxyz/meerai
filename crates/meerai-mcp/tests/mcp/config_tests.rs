use meerai_mcp::config::{
    MCP_CONFIG_FILE, McpTransport, content_hash, expand_env, parse_config, parse_tool_name,
    read_config_file, tool_name, validate_server_name,
};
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
fn reserved_and_uppercase_names_are_refused_directly() {
    assert!(validate_server_name("github").is_ok());
    assert!(validate_server_name("code").is_err());
    assert!(validate_server_name("hub").is_err());
    assert!(validate_server_name("GitHub").is_err());
    assert!(validate_server_name("").is_err());
    assert!(validate_server_name("has space").is_err());
}

#[test]
fn unknown_project_servers_are_dropped_until_the_file_is_trusted() {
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
    assert!(stale.project_untrusted, "a changed file drops trust");
    assert!(stale.config.server("secret").is_none());

    let trusted = merge_configs(user, Some(project), Some("sha256:a"), Some("sha256:a"));
    assert!(!trusted.project_untrusted);
    assert!(
        trusted.config.server("secret").is_none(),
        "trust lets a project tighten only; it never adds a server"
    );
    assert!(
        trusted
            .warnings
            .iter()
            .any(|warning| warning.contains("cannot add a server")),
        "the dropped server is explained: {:?}",
        trusted.warnings
    );
    assert_eq!(
        trusted
            .undeclared_servers
            .iter()
            .map(|server| server.name.as_str())
            .collect::<Vec<_>>(),
        vec!["secret"],
        "a dropped server is still reported instead of vanishing"
    );
}

#[test]
fn a_trusted_project_file_can_only_narrow_the_tool_allowlist() {
    let user = parse_config(
        br#"{"mcpServers": {"docs": {"command": "d", "tools": {"allow": ["search_*", "read_*"]}}}}"#,
    )
    .unwrap();
    let project = parse_config(
        br#"{"mcpServers": {"docs": {"command": "d", "tools": {"allow": ["search_issues", "write_*"]}}}}"#,
    )
    .unwrap();

    let outcome = merge_configs(user, Some(project), Some("sha256:a"), Some("sha256:a"));
    let tools = outcome
        .config
        .server("docs")
        .unwrap()
        .tools
        .clone()
        .unwrap();
    assert_eq!(tools.patterns(), ["search_issues".to_string()]);

    let allows = |tool: &str| tools.allows(tool);
    assert!(allows("search_issues"));
    assert!(!allows("read_file"), "user grant is narrowed away");
    assert!(!allows("write_x"), "project cannot widen past the user");
}

#[test]
fn a_project_file_cannot_widen_read_only() {
    let user =
        parse_config(br#"{"mcpServers": {"ro": {"command": "d", "read_only": true}}}"#).unwrap();
    let project =
        parse_config(br#"{"mcpServers": {"ro": {"command": "d", "read_only": false}}}"#).unwrap();

    let outcome = merge_configs(user, Some(project), Some("sha256:a"), Some("sha256:a"));
    assert!(outcome.config.server("ro").unwrap().read_only);
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("cannot widen access"))
    );
}

#[test]
fn trust_store_is_hash_bound() {
    let mut settings = meerai_common::settings::McpSettings::default();
    let root = std::path::Path::new("/tmp/project");

    assert_eq!(settings.trusted_hash(root), None);
    assert!(settings.trust_project(root, "sha256:a"));
    assert_eq!(settings.trusted_hash(root), Some("sha256:a"));

    assert!(
        !settings.trust_project(root, "sha256:a"),
        "repeat is a no-op"
    );

    assert!(settings.revoke_project(root));
    assert_eq!(settings.trusted_hash(root), None);
    assert!(!settings.revoke_project(root));
}

fn write(dir: &std::path::Path, contents: &str) -> std::path::PathBuf {
    let path = dir.join(MCP_CONFIG_FILE);
    std::fs::write(&path, contents).unwrap();
    path
}
