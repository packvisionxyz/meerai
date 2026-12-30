pub mod auth;
pub mod cloudflare_access;
pub mod lock;
pub mod mapper;
pub mod server;

pub use auth::{
    BASIC_USERNAME, BearerToken, DEFAULT_SERVE_PORT, DEFAULT_SERVE_SECRET, MIN_SECRET_CHARS,
    OriginPolicy, SESSION_COOKIE_NAME, SecretError, ServeAuth, ServeSecret, ValidatedOrigin,
    has_bearer_auth, validate_mcp_request_for_policy, validate_optional_origin_for_policy,
    validate_state_changing_for_policy, verify_bearer_auth,
};
pub use cloudflare_access::{CF_ACCESS_JWT_HEADER, CloudflareAccessVerifier, CloudflareIdentity};
pub use lock::{DaemonLock, DaemonLockError, DaemonLockInfo, DaemonLockStatus, read_lock_status};
pub use server::HUB_SESSION_HEADER;
pub use server::{
    DaemonRuntimeInfo, HubMountConfig, RunningServer, ServeConfig, StudioMountConfig, is_hub_path,
    is_studio_path, start_server, start_server_with_lock,
};
