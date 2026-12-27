use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::kernel::{KernelError, parse_jsonc};

const MAX_TOOL_DESC_BYTES: usize = 160;
const MAX_MCP_APP_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolSpec {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub schema_json: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpSpec {
    pub server: String,
    #[serde(default = "default_token_budget")]
    pub token_budget: usize,
    #[serde(default)]
    pub tools: Vec<McpToolSpec>,
}

fn default_token_budget() -> usize {
    4000
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolBudgetEntry {
    pub name: String,
    pub description_bytes: usize,
    pub estimated_tokens: usize,
    pub description_too_long: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpBudgetAudit {
    pub server: String,
    pub total_estimated_tokens: usize,
    pub token_budget: usize,
    pub within_budget: bool,
    pub flagged_tools: Vec<String>,
    pub tools: Vec<McpToolBudgetEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpAppSanitizedPayload {
    pub sanitized: String,
    pub stripped_items: usize,
    pub truncated: bool,
}

pub fn parse_mcp_spec(raw: &str) -> Result<McpSpec, KernelError> {
    let spec: McpSpec = parse_jsonc(raw)?;
    if spec.server.trim().is_empty() {
        return Err(KernelError::Validation(
            "mcp spec server must not be empty".to_string(),
        ));
    }
    Ok(spec)
}

pub fn audit_mcp_tool_budgets(spec: &McpSpec) -> McpBudgetAudit {
    let mut entries = Vec::with_capacity(spec.tools.len());
    let mut flagged = Vec::new();
    let mut total_tokens = 0usize;
    for tool in &spec.tools {
        let desc_bytes = tool.description.len();
        let estimated_tokens = (tool.name.len() + desc_bytes + tool.schema_json.len()) / 4 + 16;
        let too_long = desc_bytes > MAX_TOOL_DESC_BYTES;
        if too_long {
            flagged.push(tool.name.clone());
        }
        total_tokens += estimated_tokens;
        entries.push(McpToolBudgetEntry {
            name: tool.name.clone(),
            description_bytes: desc_bytes,
            estimated_tokens,
            description_too_long: too_long,
        });
    }
    McpBudgetAudit {
        server: spec.server.clone(),
        total_estimated_tokens: total_tokens,
        token_budget: spec.token_budget,
        within_budget: total_tokens <= spec.token_budget && flagged.is_empty(),
        flagged_tools: flagged,
        tools: entries,
    }
}

pub fn sanitize_mcp_app_payload(raw: &str) -> McpAppSanitizedPayload {
    let mut stripped = 0usize;
    let script_re = Regex::new(r"(?is)<script[^>]*>.*?</script>").unwrap();
    let handler_re = Regex::new(r#"(?i)\son[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).unwrap();
    let js_url_re = Regex::new(r"(?i)javascript\s*:").unwrap();

    let after_script = script_re.replace_all(raw, |_caps: &regex::Captures<'_>| {
        stripped += 1;
        ""
    });
    let after_handler = handler_re.replace_all(&after_script, |_caps: &regex::Captures<'_>| {
        stripped += 1;
        ""
    });
    let after_js = js_url_re.replace_all(&after_handler, |_caps: &regex::Captures<'_>| {
        stripped += 1;
        ""
    });
    let mut truncated = false;
    let mut sanitized = after_js.into_owned();
    if sanitized.len() > MAX_MCP_APP_BYTES {
        sanitized.truncate(MAX_MCP_APP_BYTES);
        truncated = true;
    }
    McpAppSanitizedPayload {
        sanitized,
        stripped_items: stripped,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audits_tool_budgets_and_sanitizes_mcp_app_payload() {
        let spec = McpSpec {
            server: "demo".to_string(),
            token_budget: 200,
            tools: vec![
                McpToolSpec {
                    name: "ok_tool".to_string(),
                    description: "Short tool description.".to_string(),
                    schema_json: "{}".to_string(),
                },
                McpToolSpec {
                    name: "long_tool".to_string(),
                    description: "x".repeat(180),
                    schema_json: "{}".to_string(),
                },
            ],
        };
        let audit = audit_mcp_tool_budgets(&spec);
        assert!(!audit.within_budget);
        assert_eq!(audit.flagged_tools, vec!["long_tool"]);

        let dirty = r#"<div onclick="alert(1)"><script>evil()</script><a href="javascript:void(0)">hi</a></div>"#;
        let clean = sanitize_mcp_app_payload(dirty);
        assert!(!clean.sanitized.contains("<script"));
        assert!(!clean.sanitized.contains("onclick"));
        assert!(!clean.sanitized.contains("javascript:"));
        assert!(clean.stripped_items >= 3);
    }
}
