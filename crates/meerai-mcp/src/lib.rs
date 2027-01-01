pub mod auth;
pub mod budget;
pub mod client;
pub mod config;
pub mod error;
pub mod merge;
mod protocol;
pub mod registry;
pub mod setup;
pub mod stderr;
pub mod tool;
pub mod toolset;
mod transport;
pub mod workspace_config;

pub use auth::{
    HttpAuthProbe, MCP_PROTOCOL_VERSION, McpAuthResolver, OAUTH_CLIENT_METADATA_URL_ENV,
    OAuthCallbackListener, OAuthCallbackQuery, OAuthMetadata, OAuthTokenResult, PendingMcpOAuth,
    ResolvedMcpAuth, callback_input_is_bare_code, check_http_auth_requirement,
    discover_oauth_metadata, exchange_oauth_code, exchange_oauth_code_with_resource,
    extract_resource_metadata_url, extract_www_auth_param, parse_oauth_callback_input,
    pkce_challenge, refresh_oauth_token, refresh_oauth_token_with_resource,
    register_dynamic_client, start_oauth_flow, start_oauth_flow_with_probe_scopes,
    validate_cimd_client_id_url, validate_oauth_callback, wait_for_oauth_callback,
    wait_for_oauth_callback_verified,
};
pub use budget::{
    AdmissionMode, DEFAULT_FULL_BUDGET_TOKENS, DEFAULT_MAX_LOADED_TOKENS, DEFAULT_MAX_LOADED_TOOLS,
    index_entry, select_mode, total_tokens,
};
pub use client::{
    CallToolResult, ContentBlock, EnvResolver, McpConnection, McpPeer, SpawnPlan, call_tool,
    connect, connect_with, connect_with_auth, default_resolver, render_result, spawn_plan,
};
pub use config::{
    MCP_CONFIG_FILE, McpAuthConfig, McpConfig, McpServerConfig, McpTransport, ToolFilter,
    WORKSPACE_MCP_CONFIG_FILE, content_hash, parse_config, parse_tool_name, read_config_file,
    tool_name, validate_server_name,
};
pub use error::{McpError, McpResult, is_http_unauthorized};
pub use merge::{MergeOutcome, merge_configs};
pub use registry::McpRegistry;
pub use setup::{
    McpSetupReport, ServerReport, ServerStatus, apply_connection, build_hub_workspace_setup,
    build_setup, load_project_config, load_user_config, mark_failed, mark_needs_auth,
    read_only_servers, ready_servers,
};
pub use tool::{McpTool, WITHHELD, screen_description};
pub use toolset::{AdmissionPolicy, LOAD_TOOL_SCHEMA, McpToolset, ToolCaller};
pub use workspace_config::{
    delete_workspace_server, load_workspace_only_config, mcp_vault_key,
    set_workspace_server_enabled, upsert_workspace_server, workspace_mcp_path,
};
