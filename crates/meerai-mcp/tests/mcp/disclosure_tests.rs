use std::sync::Arc;
use std::time::Duration;

use meerai_core::{
    EffectClass, PermissionAction, ToolObservation, ToolOutput, Toolset, async_trait,
};
use meerai_mcp::budget::AdmissionMode;
use meerai_mcp::tool::McpTool;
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
        description: format!("{name} does a thing."),
        schema: serde_json::json!({
            "type": "object",
            "description": "x".repeat(schema_bytes),
            "properties": { "q": { "type": "string" } }
        }),
        read_only: false,
    }
}

fn loader() -> String {
    load_tool_name("github")
}

fn caller() -> Arc<dyn ToolCaller> {
    Arc::new(FakeCaller {
        name: "github".to_string(),
        delay: Duration::ZERO,
    })
}

fn small() -> McpToolset {
    McpToolset::new(
        caller(),
        vec![tool("search_issues", 20), tool("create_issue", 20)],
        1_000,
    )
}

fn large(policy: AdmissionPolicy) -> McpToolset {
    let tools = (0..8).map(|i| tool(&format!("tool_{i}"), 4_000)).collect();
    McpToolset::with_policy(caller(), tools, 1_000, policy)
}

fn generous() -> AdmissionPolicy {
    AdmissionPolicy {
        full_budget_tokens: 1_000,
        max_loaded_tools: 3,
        max_loaded_tokens: 100_000,
    }
}

#[test]
fn a_small_surface_admits_every_schema_up_front() {
    let set = small();
    assert_eq!(set.mode(), AdmissionMode::Full);
    let names: Vec<String> = set.definition().into_iter().map(|d| d.name).collect();
    assert_eq!(
        names,
        vec!["mcp__github__search_issues", "mcp__github__create_issue"]
    );
    assert!(set.contain("mcp__github__search_issues"));
    assert!(!set.contain(&loader()));
}

#[test]
fn a_large_surface_admits_only_the_loader_at_first() {
    let set = large(AdmissionPolicy::default());
    assert_eq!(set.mode(), AdmissionMode::Index);

    let definitions = set.definition();
    assert_eq!(definitions.len(), 1);
    assert_eq!(definitions[0].name, loader());
    assert!(set.contain(&loader()));
    assert!(
        !set.contain("mcp__github__tool_0"),
        "an unloaded tool must not be callable"
    );
}
