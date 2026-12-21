pub mod actions;
pub mod diff;
pub mod registry;
pub mod search;
pub mod session;
pub mod syntax;
pub mod theme;
pub mod update;
pub mod workspace;

pub use actions::{
    HostAction, HostActionContext, execute_host_action, parse_host_action, render_context,
    render_definitions, render_memories, render_packs, render_routes,
};
pub use diff::{
    DiffCell, DiffRow, DiffRowKind, FileChangeEntry, FileDiffView, UnifiedLine, UnifiedLineKind,
    build_edit_diff, build_file_diff, current_branch, diff_counts, diff_texts, list_git_changes,
    parse_unified_diff, stage_file, tool_edit_diff, unstage_file,
};
pub use meerai_agents::{StreamProbe, TurnActivity, TurnPhase};
pub use meerai_store::{
    InstalledPack, MemoryCompactionOutcome, ModelRoute, NewProjectMemory, PackSourceKind,
    ProjectMemory, ProjectMemoryKind, RoutingSettings, TaskType,
};
pub use registry::{
    ChatGptLoginStatus, HostError, LiveEntry, LiveSessionDetail, LiveSessionSummary, LiveShellRun,
    ModelSampling, PromptAttachment, PromptAttachmentKind, PromptSourceKind, RegistryEvent,
    RegistryEventKind, RegistrySnapshot, SessionLifecycleEvent, SessionRegistry, SessionStatus,
    SubscribeResult, TurnMetricsSnapshot, UsageStatsSnapshot, attachment_images,
    format_display_with_attachments, format_prompt_with_attachments, normalize_prompt_attachments,
    replay_entry_to_live,
};
pub use search::{
    MatchRank, SearchMatch, SearchMode, SearchPreview, build_search_preview,
    discover_workspace_dirs, discover_workspace_files, local_workspace_dirs, local_workspace_files,
    resolve_attached_image_path, resolve_attachment_path, resolve_preview_path, score_candidate,
    search_content, search_files,
};
pub use session::{
    AcpPresetInfo, Backend, ChatGptLogin, ChatGptLoginOutcome, ForgetModel, HostAgentInfo,
    HostAuthKind, HostCustomProviderOutcome, HostCustomProviderRequest, HostDefinitionInfo,
    HostDefinitionsDiagnostics, HostInfoSnapshot, HostLlamaServerConfig, HostMcpAuthEvent,
    HostMcpAuthKind, HostMcpAuthStatus, HostMcpOAuthStart, HostMcpServerInfo, HostMcpStatus,
    HostModelItem, HostProviderItem, HostProviderProbe, HostProvidersSnapshot, HostReloadOutcome,
    HostReloadPayload, HostSettingsUpdate, HostSettingsView, HostShadowedDefinition, HostSkillInfo,
    OpenedSession, ResolvedAgentApplication, ResolvedModelSelection, ResolvedSkillApplication,
    SessionOpener, definition_token_estimate,
};
pub use theme::{HostColor, HostPalette, NamedColor, ResolvedThemeHex};
pub use workspace::{
    LocalWorkspace, WorkspaceMatch, WorkspaceQuery, local_workspace, open_external_url,
    open_local_directory, reveal_in_file_manager,
};
