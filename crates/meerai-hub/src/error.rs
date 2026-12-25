use thiserror::Error;

#[derive(Debug, Error)]
pub enum HubError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("budget exceeded: {0}")]
    BudgetExceeded(String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl From<meerai_host::WorkspaceVcsError> for HubError {
    fn from(err: meerai_host::WorkspaceVcsError) -> Self {
        match err {
            meerai_host::WorkspaceVcsError::BadRequest(msg) => Self::BadRequest(msg),
            meerai_host::WorkspaceVcsError::NotFound(msg) => Self::NotFound(msg),
            meerai_host::WorkspaceVcsError::Conflict(msg) => Self::Conflict(msg),
            meerai_host::WorkspaceVcsError::Internal(inner) => Self::Internal(inner),
        }
    }
}
