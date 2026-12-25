use thiserror::Error;

#[derive(Debug, Error)]
pub enum StudioError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("already exists: {0}")]
    AlreadyExists(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("budget exceeded: {0}")]
    BudgetExceeded(String),
    #[error("approval required: {0}")]
    ApprovalRequired(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("upstream error: {0}")]
    Upstream(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("internal error: {0}")]
    Internal(String),
}

impl From<anyhow::Error> for StudioError {
    fn from(err: anyhow::Error) -> Self {
        Self::Internal(err.to_string())
    }
}

impl From<std::io::Error> for StudioError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

impl From<meerai_studio_core::kernel::KernelError> for StudioError {
    fn from(err: meerai_studio_core::kernel::KernelError) -> Self {
        Self::InvalidInput(err.to_string())
    }
}

impl From<meerai_host::WorkspaceVcsError> for StudioError {
    fn from(err: meerai_host::WorkspaceVcsError) -> Self {
        match err {
            meerai_host::WorkspaceVcsError::BadRequest(msg) => Self::InvalidInput(msg),
            meerai_host::WorkspaceVcsError::NotFound(msg) => Self::NotFound(msg),
            meerai_host::WorkspaceVcsError::Conflict(msg) => Self::Conflict(msg),
            meerai_host::WorkspaceVcsError::Internal(inner) => Self::Internal(inner.to_string()),
        }
    }
}
