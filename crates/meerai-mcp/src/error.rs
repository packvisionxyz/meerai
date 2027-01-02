use thiserror::Error;

#[derive(Debug, Error)]
pub enum McpError {
    #[error("mcp configuration error: {0}")]
    Config(String),

    #[error("mcp transport error: {0}")]
    Transport(String),

    #[error("mcp protocol error: {0}")]
    Protocol(String),

    #[error("mcp authentication required: {0}")]
    AuthRequired(String),

    #[error("mcp server '{server}' has no tool '{tool}'")]
    UnknownTool { server: String, tool: String },
}

pub type McpResult<T> = Result<T, McpError>;

pub fn is_http_unauthorized(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("invalid_token")
        || lower.contains("invalid_grant")
}

pub fn is_http_auth_error(detail: &str) -> bool {
    is_http_unauthorized(detail) || detail.contains("403")
}
