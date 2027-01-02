macro_rules! string_enum {
    ($(#[$enum_meta:meta])* $name:ident { $($(#[$var_meta:meta])* $variant:ident => $text:literal $(| $alias:literal)*),+ $(,)? }) => {
        $(#[$enum_meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($(#[$var_meta])* $variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(raw: &str) -> anyhow::Result<Self> {
                match raw.trim().to_ascii_lowercase().as_str() {
                    $($text $(| $alias)* => Ok(Self::$variant),)+
                    other => anyhow::bail!("invalid {}: {other}", stringify!($name)),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl std::str::FromStr for $name {
            type Err = anyhow::Error;

            fn from_str(s: &str) -> anyhow::Result<Self> {
                Self::parse(s)
            }
        }

        impl rusqlite::types::FromSql for $name {
            fn column_result(
                value: rusqlite::types::ValueRef<'_>,
            ) -> rusqlite::types::FromSqlResult<Self> {
                let text = value.as_str()?;
                Self::parse(text)
                    .map_err(|err| rusqlite::types::FromSqlError::Other(err.into_boxed_dyn_error()))
            }
        }

        impl rusqlite::ToSql for $name {
            fn to_sql(&self, a: rusqlite::types::Assign<'_>) -> rusqlite::Result<()> {
                self.as_str().to_sql(a)
            }
        }
    };
}

mod config;
mod db;
mod files;
mod hub;
mod hub_audit;
mod hub_connector;
mod hub_env;
mod hub_permissions;
mod hub_signals;
mod mcp_cache;
mod memory;
mod packs;
mod routes;
mod schema;
mod studio;
mod usage;
mod workspace;

pub use config::ConfigRepo;
pub use db::Store;
pub use hub::{
    HubAgent, HubAgentLifecycle, HubAgentPatch, HubAgentRole, HubAgentState, HubCostWindow,
    HubIngressKind, HubIngressState, HubNotifyMode, HubParkedReason, HubRepo, HubRun,
    HubRunAgentSummary, HubRunCount, HubRunOrigin, HubRunQuery, HubRunState, HubRunSummary,
    HubTask, HubTaskPatch, HubTaskStatus, HubThreadSummary, HubToolProfile, HubTrigger,
    HubTriggerKind, HubTriggerPatch, HubWebhookAuthMode, HubWorkspaceIsolation, HubWorkspaceLink,
    IngressAcceptance, IngressOutcome, NewHubAgent, NewHubIngress, NewHubRun, NewHubTask,
    NewHubTrigger, new_hub_thread_key,
};
pub use hub_audit::{
    HubAuditActorKind, HubAuditEntry, HubAuditOutcome, HubAuditQuery, HubAuditRepo,
    NewHubAuditEntry,
};
pub use hub_connector::{
    HubConnectorItem, HubConnectorItemKind, HubConnectorItemStatus, HubConnectorResolution,
    HubConnectorState, NewHubConnectorItem,
};
pub use hub_env::{
    HubEnvEntry, HubEnvRequest, HubEnvRequestKind, HubEnvRequestStatus, NewHubEnvEntry,
    NewHubEnvRequest,
};
pub use hub_permissions::{
    HubAgentCapabilities, HubDirAccess, HubDirGrant, HubEnvGrant, HubMcpGrant, HubNetworkPolicy,
    HubPermissionLevel, HubPermissionRequest, HubPermissionRequestKind, HubPermissionRequestStatus,
    HubSubagentGrant, HubToolGrant, NewHubPermissionRequest,
};
pub use hub_signals::{HubSignal, HubSignalKind, HubSignalRepo, NewHubSignal};
pub use mcp_cache::{CachedMcpTool, McpCacheEntry, McpCacheRepo};
pub use meerai_core::network::NetworkAccessMode;
pub use memory::{
    DEFAULT_MEMORY_PROMPT_BYTES, MemoryCompactionDraft, MemoryCompactionOutcome, MemoryRepo,
    MemoryScope, NewProjectMemory, ProjectMemory, ProjectMemoryKind, parse_compacted_memories_json,
    render_memories_for_compaction,
};
pub use packs::{InstalledPack, PackRepo, PackSourceKind};
pub use routes::{ModelRoute, RoutesRepo, RoutingSettings, TaskType};
pub use studio::{
    CreateStudioEvalRun, NewStudioCrLogRecord, NewStudioGenerationJob, NewStudioPermissionRequest,
    NewStudioPlaytestRun, NewStudioProject, NewStudioProjectLink, NewStudioSnapshot,
    NewStudioThread, StudioApprovalMode, StudioAssetEdge, StudioAssetKind, StudioAssetRecord,
    StudioAutomationPolicy, StudioCrLogCursor, StudioCrLogLevel, StudioCrLogPage,
    StudioCrLogRecord, StudioCrLogSearchRow, StudioEdgeRelation, StudioEvalRun, StudioEvalStatus,
    StudioGenerationJob, StudioGenerationJobPatch, StudioHistoryDoc, StudioHistoryDocSearchRow,
    StudioJobKind, StudioJobStatus, StudioKind, StudioModule, StudioNetworkPolicy,
    StudioParseState, StudioPermissionKind, StudioPermissionRequest, StudioPermissionStatus,
    StudioPlaytestRun, StudioPlaytestState, StudioProject, StudioProjectLink, StudioProjectPatch,
    StudioProjectRepoMount, StudioRepo, StudioRepoAccessMode, StudioReviewAutomationMode,
    StudioSnapshotRecord, StudioSnapshotSource, StudioThread, StudioThreadKind, StudioThreadPatch,
    StudioThreadStatus, StudioToolProfile, StudioWorkerConfig, UpdateStudioEvalRun,
    UpsertStudioAsset, UpsertStudioHistoryDoc, UpsertStudioProjectRepoMount,
    UpsertStudioWorkerConfig,
};
pub use usage::{UsageEntry, UsageRepo};
pub use workspace::{
    HubDirPermission, HubWorkspace, HubWorkspaceDir, HubWorkspacePatch, HubWorkspaceState,
    NewHubWorkspace,
};
