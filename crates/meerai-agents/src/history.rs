use std::path::{Path, PathBuf};

use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    Toolset, async_trait,
};
use meerai_session::{HistoryHit, search_project_history};
use serde::Deserialize;

pub const HISTORY_TOOLSET: &str = "history";
pub const HISTORY_SEARCH: &str = "history-search";
pub const HISTORY_GET: &str = "history-get";

const DEFAULT_SEARCH_LIMIT: usize = 10;
const MAX_SNIPPET_CHARS: usize = 400;

#[derive(Clone, Debug)]
pub struct HistoryToolset {
    session_root: PathBuf,
    project_root: String,
}

impl HistoryToolset {
    pub fn new(session_root: impl AsRef<Path>, project_root: impl AsRef<Path>) -> Self {
        Self {
            session_root: session_root.as_ref().to_path_buf(),
            project_root: project_root.as_ref().display().to_string(),
        }
    }

    fn search(&self, args: HistorySearchArgs) -> Result<ToolOutput, ToolError> {
        let query = args.query.trim();
        if query.is_empty() {
            return Ok(ToolOutput::Fail(
                "history query must not be empty".to_string(),
            ));
        }
        let limit = args.limit.unwrap_or(DEFAULT_SEARCH_LIMIT).clamp(1, 50);
        let hits = search_project_history(&self.session_root, &self.project_root, query, limit)
            .map_err(ToolError::Unknown)?;
        let rendered = render_hits(&hits);
        Ok(ToolOutput::Text(crate::screen::screen_untrusted_text(
            "session history",
            &rendered,
        )))
    }

    fn get(&self, args: HistoryGetArgs) -> Result<ToolOutput, ToolError> {
        let session_id = args.session_id.trim();
        if session_id.is_empty() {
            return Ok(ToolOutput::Fail("session_id must not be empty".to_string()));
        }
        let text = meerai_session::history_event_text(
            &self.session_root,
            &self.project_root,
            session_id,
            args.seq,
        )
        .map_err(ToolError::Unknown)?;
        let Some(text) = text else {
            return Ok(ToolOutput::Fail(format!(
                "history event not found: {session_id}#{}",
                args.seq
            )));
        };
        Ok(ToolOutput::Text(crate::screen::screen_untrusted_text(
            "session history",
            &text,
        )))
    }
}

fn render_hits(hits: &[HistoryHit]) -> String {
    if hits.is_empty() {
        return "No matching session history.".to_string();
    }
    let mut out = format!("History ({}):", hits.len());
    for hit in hits {
        out.push_str(&format!(
            "\n- {}#{} [{}] ts={}\n  {}",
            hit.session_id.as_str(),
            hit.seq.0,
            hit.event_type,
            hit.ts_ms,
            truncate_chars(hit.snippet.trim(), MAX_SNIPPET_CHARS).replace('\n', " ")
        ));
    }
    out.push_str("\nUse history-get with session_id and seq to fetch the full event text.");
    out
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    text.chars().take(limit).collect()
}

#[async_trait]
impl Toolset for HistoryToolset {
    fn name(&self) -> String {
        HISTORY_TOOLSET.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        vec![
            ToolDefinition {
                r#type: "function".to_string(),
                name: HISTORY_SEARCH.to_string(),
                description: "Search past session history in this project.".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": {"type": "string", "description": "Full-text query"},
                        "limit": {"type": "integer", "minimum": 1, "maximum": 50, "description": "Maximum results", "default": 10}
                    },
                    "required": ["query"],
                    "additionalProperties": false
                }),
            },
            ToolDefinition {
                r#type: "function".to_string(),
                name: HISTORY_GET.to_string(),
                description: "Fetch the full text of one session history event.".to_string(),
                parameters: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "session_id": {"type": "string", "description": "Session id from history-search"},
                        "seq": {"type": "integer", "minimum": 1, "description": "Event sequence number"}
                    },
                    "required": ["session_id", "seq"],
                    "additionalProperties": false
                }),
            },
        ]
    }

    fn contain(&self, fn_name: &str) -> bool {
        matches!(fn_name, HISTORY_SEARCH | HISTORY_GET)
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::Read
    }

    fn permission_spec(&self, _fn_name: &str) -> Option<ToolPermissionSpec> {
        Some(ToolPermissionSpec {
            action: PermissionAction::Read,
            resource_arg: None,
        })
    }

    fn should_spill_output(&self, _fn_name: &str) -> bool {
        false
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        match fn_name {
            HISTORY_SEARCH => {
                let args: HistorySearchArgs = serde_json::from_str(args)?;
                self.search(args)
            }
            HISTORY_GET => {
                let args: HistoryGetArgs = serde_json::from_str(args)?;
                self.get(args)
            }
            _ => Err(ToolError::InvalidFunctionName(fn_name.to_string())),
        }
    }
}

#[derive(Debug, Deserialize)]
struct HistorySearchArgs {
    query: String,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct HistoryGetArgs {
    session_id: String,
    seq: u64,
}
