use meerai_mcp::config::parse_config;
use meerai_mcp::registry::McpRegistry;

fn servers(raw: &str) -> Vec<meerai_mcp::McpServerConfig> {
    parse_config(raw.as_bytes()).unwrap().servers
}

const RAW: &str = r#"{"mcpServers": {
  "docs": {"command": "docs-server", "read_only": true},
  "writer": {"command": "writer-server"},
  "legacy": {"type": "sse", "url": "https://x.test/sse"},
  "off": {"command": "off-server", "enabled": false}
}}"#;

#[test]
fn a_registry_orders_servers_by_name() {
    let registry = McpRegistry::new(servers(RAW), "/tmp/work");
    let names: Vec<&str> = registry.servers().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["docs", "legacy", "off", "writer"]);
    assert!(!registry.is_empty());
    assert_eq!(registry.workspace(), std::path::Path::new("/tmp/work"));
}

fn stalled_program() -> (String, Vec<String>) {
    if cfg!(windows) {
        (
            "powershell".to_string(),
            vec![
                "-NoProfile".to_string(),
                "-Command".to_string(),
                "Start-Sleep -Seconds 30".to_string(),
            ],
        )
    } else {
        ("sleep".to_string(), vec!["30".to_string()])
    }
}
