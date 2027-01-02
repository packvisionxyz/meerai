use std::sync::Arc;
use std::time::Duration;

use meerai_core::{ToolObservation, Toolset, async_trait};
use meerai_mcp::budget::AdmissionMode;
use meerai_mcp::config::parse_config;
use meerai_mcp::registry::McpRegistry;
use meerai_mcp::tool::{McpTool, screen_description};
use meerai_mcp::toolset::{AdmissionPolicy, McpToolset, ToolCaller, load_tool_name};

struct FakeCaller {
    name: String,
    delay: Duration,
}

#[async_trait]
impl ToolCaller for FakeCaller {
    fn server_name(&self) -> &str {
        &self.name
    }

    async fn call(&self, tool: &McpTool, args: &str) -> Result<ToolObservation, String> {
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        Ok(ToolObservation::success(format!(
            "{} {args}",
            tool.runtime_name()
        )))
    }
}

fn tool(name: &str, schema_bytes: usize) -> McpTool {
    McpTool {
        server: "github".to_string(),
        name: name.to_string(),
        description: screen_description(&format!("{name} does a thing.")),
        schema: serde_json::json!({
            "type": "object",
            "description": "x".repeat(schema_bytes),
            "properties": { "q": { "type": "string" } }
        }),
        read_only: false,
    }
}

fn caller() -> Arc<dyn ToolCaller> {
    Arc::new(FakeCaller {
        name: "github".to_string(),
        delay: Duration::ZERO,
    })
}

#[test]
fn mcp_registry_ordering_toolset_definitions_and_lazy_admission() {
    let raw = r#"{"mcpServers": {
      "docs": {"command": "docs-server", "read_only": true},
      "writer": {"command": "writer-server"},
      "legacy": {"type": "sse", "url": "https://x.test/sse"},
      "off": {"command": "off-server", "enabled": false}
    }}"#;
    let servers = parse_config(raw.as_bytes()).unwrap().servers;
    let registry = McpRegistry::new(servers, "/tmp/work");
    let ordered: Vec<&str> = registry.servers().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(ordered, vec!["docs", "legacy", "off", "writer"]);
    assert!(!registry.is_empty());
    assert_eq!(registry.workspace(), std::path::Path::new("/tmp/work"));

    let small = McpToolset::new(
        caller(),
        vec![tool("search_issues", 20), tool("create_issue", 20)],
        1_000,
    );
    assert_eq!(small.mode(), AdmissionMode::Full);
    assert_eq!(small.name(), "mcp-github");
    let defs = small.definition();
    let names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["mcp__github__search_issues", "mcp__github__create_issue"]
    );
    assert_eq!(defs[0].r#type, "function");
    assert_eq!(defs[0].parameters["properties"]["q"]["type"], "string");
    assert!(small.contain("mcp__github__search_issues"));
    assert!(!small.contain("code-read_file"));
    assert!(!small.contain("mcp__github__missing"));
    let loader = load_tool_name("github");
    assert!(!small.contain(&loader));

    let large_tools = (0..8).map(|i| tool(&format!("tool_{i}"), 4_000)).collect();
    let large = McpToolset::with_policy(caller(), large_tools, 1_000, AdmissionPolicy::default());
    assert_eq!(large.mode(), AdmissionMode::Index);
    let large_defs = large.definition();
    assert_eq!(large_defs.len(), 1);
    assert_eq!(large_defs[0].name, loader);
    assert!(large.contain(&loader));
    assert!(!large.contain("mcp__github__tool_0"));
}
