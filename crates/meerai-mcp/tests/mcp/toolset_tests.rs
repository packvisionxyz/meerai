use std::sync::Arc;
use std::time::Duration;

use meerai_core::{
    EffectClass, PermissionAction, ToolObservation, ToolOutput, Toolset, async_trait,
};
use meerai_mcp::tool::{McpTool, screen_description};
use meerai_mcp::toolset::{McpToolset, ToolCaller};

struct FakeCaller {
    name: String,
    delay: Duration,
}

impl FakeCaller {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            delay: Duration::from_millis(0),
        }
    }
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
        if tool.name == "explode" {
            return Err("server exploded".to_string());
        }
        Ok(ToolObservation::success(format!(
            "{} called with {args}",
            tool.runtime_name()
        )))
    }
}

fn tool(server: &str, name: &str, read_only: bool) -> McpTool {
    McpTool {
        server: server.to_string(),
        name: name.to_string(),
        description: screen_description("Search issues"),
        schema: serde_json::json!({
            "type": "object",
            "properties": { "q": { "type": "string" } }
        }),
        read_only,
    }
}

fn toolset(tools: Vec<McpTool>) -> McpToolset {
    McpToolset::new(Arc::new(FakeCaller::new("github")), tools, 1_000)
}

#[test]
fn definitions_use_the_double_underscore_scheme_with_the_server_schema() {
    let set = toolset(vec![
        tool("github", "search_issues", true),
        tool("github", "create_issue", false),
    ]);
    let definitions = set.definition();
    assert_eq!(definitions.len(), 2);
    assert_eq!(definitions[0].name, "mcp__github__search_issues");
    assert_eq!(definitions[1].name, "mcp__github__create_issue");
    assert_eq!(definitions[0].r#type, "function");
    assert_eq!(
        definitions[0].parameters["properties"]["q"]["type"],
        "string"
    );
    assert_eq!(set.name(), "mcp-github");
    assert!(set.contain("mcp__github__search_issues"));
    assert!(!set.contain("code-read_file"));
    assert!(!set.contain("mcp__github__missing"));
}
