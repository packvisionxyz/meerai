pub mod actions;
pub mod binaries;
pub mod checkpoints;
pub mod diff;
pub mod git_init;
pub mod handoff;
pub mod registry;
pub mod search;
pub mod session;
pub mod syntax;
pub mod text_proposal;
pub mod theme;
pub mod update;
pub mod workspace;
pub mod worktree;

pub use actions::{
    HostAction, HostActionContext, execute_host_action, parse_host_action, render_context,
    render_definitions, render_memories, render_packs, render_routes,
};
pub use checkpoints::{
    CheckpointCreateRequest, CheckpointDiff, CheckpointDiffEntry, CheckpointDiffKind,
    CheckpointRestoreReport, CheckpointSummary, VcsResult, WorkspaceVcsError, checkpoint_repo_dir,
    create_checkpoint, diff_checkpoint, list_checkpoints, prune_checkpoints, restore_checkpoint,
};
pub use diff::{
    DiffCell, DiffRow, DiffRowKind, FileChangeEntry, FileDiffView, UnifiedLine, UnifiedLineKind,
    WorkspaceCommitLookup, WorkspaceGitChangesReport, WorkspaceGitCommitReport,
    WorkspaceTicketCommit, build_edit_diff, build_file_diff, commit_workspace_changes,
    current_branch, diff_counts, diff_texts, diff_workspace_git_file,
    extract_ticket_keys_from_message, is_git_repo, list_git_changes, list_workspace_git_changes,
    parse_unified_diff, scan_workspace_ticket_commits, stage_file, stage_workspace_git_file,
    tool_edit_diff, unstage_file, validate_safe_git_rel_path,
};
pub use git_init::{
    WorkspaceGitAuthor, detect_default_git_author, ensure_git_local_excludes,
    ensure_gitkeep_if_empty, init_workspace_git_repo,
};
pub use handoff::{
    compact_session_and_extract_memory, extract_compaction_memory, persist_handoff_memory,
    seed_session_with_compaction_memory,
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
    AcpPresetInfo, BUILTIN_ACP_PRESET_IDS, Backend, ChatGptLogin, ChatGptLoginOutcome, ForgetModel,
    HostAgentInfo, HostAuthKind, HostCustomProviderOutcome, HostCustomProviderRequest,
    HostDefaultSamplingUpdate, HostDefinitionInfo, HostDefinitionsDiagnostics, HostInfoSnapshot,
    HostLlamaServerConfig, HostMcpAuthEvent, HostMcpAuthKind, HostMcpAuthStatus, HostMcpOAuthStart,
    HostMcpServerInfo, HostMcpStatus, HostModelItem, HostPromptCompletion, HostProviderItem,
    HostProviderProbe, HostProvidersSnapshot, HostReloadOutcome, HostReloadPayload,
    HostSettingsUpdate, HostSettingsView, HostShadowedDefinition, HostSkillInfo, OpenedSession,
    ResolvedAgentApplication, ResolvedModelSelection, ResolvedSkillApplication, SamplingFieldPatch,
    SessionOpener, StudioSessionPolicy, StudioSessionToolProfile, definition_token_estimate,
    normalize_acp_preset,
};
pub use text_proposal::{
    WorkspaceDocApplyReport, WorkspaceDocProposal, apply_document_update_with_checkpoint,
    propose_document_update, sha256_hex,
};
pub use theme::{HostColor, HostPalette, NamedColor, ResolvedThemeHex};
pub use workspace::{
    LocalWorkspace, WorkspaceMatch, WorkspaceQuery, local_workspace, open_external_url,
    open_local_directory, reveal_in_file_manager,
};
pub use worktree::{
    WorkspaceWorktreeEligibility, WorktreeApplyReport, WorktreeDiff, WorktreeStatus,
    apply_worktree_to_workspace, apply_worktree_to_workspace_with_checkpoint_dir, diff_worktree,
    ensure_agent_worktree, inspect_worktree, is_worktree_dirty, probe_worktree_eligibility,
    remove_agent_worktree, worktree_path,
};
