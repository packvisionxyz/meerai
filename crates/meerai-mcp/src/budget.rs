use crate::tool::McpTool;

pub const DEFAULT_FULL_BUDGET_TOKENS: usize = 2_000;
pub const INDEX_ENTRY_CHARS: usize = 120;
pub const DEFAULT_MAX_LOADED_TOOLS: usize = 12;
pub const DEFAULT_MAX_LOADED_TOKENS: usize = 4_000;

pub const CHARS_PER_TOKEN: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmissionMode {
    Full,
    Index,
}

impl AdmissionMode {
    pub fn is_indexed(self) -> bool {
        matches!(self, Self::Index)
    }
}

pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(CHARS_PER_TOKEN)
}

pub fn value_tokens(value: &serde_json::Value) -> usize {
    estimate_tokens(&value.to_string())
}

pub fn tool_tokens(tool: &McpTool) -> usize {
    estimate_tokens(&tool.runtime_name())
        + estimate_tokens(&tool.description)
        + value_tokens(&tool.schema)
}

pub fn total_tokens(tools: &[McpTool]) -> usize {
    tools.iter().map(tool_tokens).sum()
}

pub fn select_mode(tokens: usize, budget: usize) -> AdmissionMode {
    if tokens <= budget {
        AdmissionMode::Full
    } else {
        AdmissionMode::Index
    }
}

pub fn index_entry(tool: &McpTool) -> String {
    let summary = summary_of(&tool.description);
    let name = tool.runtime_name();
    if summary.is_empty() {
        return truncate(&name, INDEX_ENTRY_CHARS);
    }
    truncate(&format!("{name}: {summary}"), INDEX_ENTRY_CHARS)
}

fn summary_of(description: &str) -> String {
    let first_line = description
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let sentence_end = first_line.find(". ").map(|index| index + 1);
    match sentence_end {
        Some(end) => first_line[..end].to_string(),
        None => first_line.to_string(),
    }
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub const TRUNCATION_MARKER: &str = "\n…more tools available";

pub fn render_index(tools: &[McpTool], limit_chars: usize) -> String {
    let entries: Vec<String> = tools.iter().map(index_entry).collect();
    let full_len: usize = entries
        .iter()
        .map(|entry| entry.chars().count())
        .sum::<usize>()
        + entries.len().saturating_sub(1);
    let fits = full_len <= limit_chars;

    let budget = if fits {
        limit_chars
    } else {
        limit_chars.saturating_sub(TRUNCATION_MARKER.chars().count())
    };

    let mut out = String::new();
    for entry in &entries {
        let entry_len = entry.chars().count();
        let addition = if out.is_empty() {
            entry_len
        } else {
            entry_len + 1
        };
        if out.chars().count() + addition > budget {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(entry);
    }

    if !fits {
        out.push_str(TRUNCATION_MARKER);
    }
    out
}
