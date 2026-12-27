use serde::{Deserialize, Serialize};

use crate::config::tool_name;

pub use meerai_core::redact::detect_injection_signals;

pub const MAX_TOOL_DESCRIPTION_CHARS: usize = 1_024;
pub const WITHHELD: &str = "(description withheld: untrusted content flagged)";

pub fn screen_description(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if !detect_injection_signals(trimmed).is_empty() {
        return WITHHELD.to_string();
    }
    cap_chars(trimmed, MAX_TOOL_DESCRIPTION_CHARS)
}

fn cap_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct McpTool {
    pub server: String,
    pub name: String,
    pub description: String,
    pub schema: serde_json::Value,
    pub read_only: bool,
}

impl McpTool {
    pub fn runtime_name(&self) -> String {
        tool_name(&self.server, &self.name)
    }
}
