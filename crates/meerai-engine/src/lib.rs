pub mod custom_tools;
pub mod host;
#[cfg(feature = "hub")]
pub mod hub;
pub mod local_models_tool;
pub mod mcp_auth;
pub mod runtime;
pub mod streamer;
#[cfg(feature = "studio")]
pub mod studio;
pub mod toolsets;

pub use custom_tools::CustomWorkspaceToolset;
pub use mcp_auth::{
    EngineMcpAuthKind, EngineMcpAuthStatus, EngineMcpOAuthStart, EngineMcpSearchResponse,
    EngineMcpSearchServer, EngineMcpToolMatch, LiveMcpToolset, McpAuthNotice, McpAuthRuntime,
    McpAuthService, McpAuthToolset, McpSearchToolset, TOOL_MCP_AUTH_CLEAR, TOOL_MCP_AUTH_COMPLETE,
    TOOL_MCP_AUTH_START, TOOL_MCP_AUTH_STATUS, TOOL_MCP_AUTH_STORE, TOOL_MCP_SEARCH,
};

pub use host::{
    EngineStudioPolicy, EngineStudioToolProfile, FALLBACK_PROVIDER, HubEnvResolverFactory,
    HubNetworkResolverFactory, HubSecretValuesFactory, HubToolsetFactory, SessionHost,
    StudioToolsetFactory, StudioToolsetSlot, non_empty_env, open_browser, pick_model,
    resolve_approval_mode, resolve_session_model, split_session_model,
};
#[cfg(feature = "hub")]
pub use hub::{HubBootConfig, HubRuntime, boot_hub_runtime};
pub use runtime::{
    ProfileBootConfig, ProfileRuntime, SharedLocalModels, boot_profile_runtime,
    open_profile_store_and_secrets,
};
pub use streamer::ProviderStreamer;
#[cfg(feature = "studio")]
pub use studio::{StudioBootConfig, StudioRuntime, boot_studio_runtime};
pub use toolsets::{
    AllowlistToolset, EngineAcpSpawner, build_policy, build_workspace_toolsets,
    build_workspace_toolsets_for_profile, last_loop_state, load_definitions_for_paths,
    parse_allowed_tools, tighten_only_rules, validate_agent_model_for_primary,
};
