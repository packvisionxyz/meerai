use std::path::Path;

use meerai_host::binaries as host_bin;
use serde::{Deserialize, Serialize};

use crate::audit::{ACTION_WORKSPACE_BINARY, AuditEvent, TARGET_WORKSPACE};
use crate::discovery::canonicalize_workspace;
use crate::dto::HubSseEvent;
use crate::error::HubError;
use crate::runner::HubRunner;

pub const HUB_BINARY_IDS: &[&str] = host_bin::HUB_BINARY_IDS;
pub const HUB_GITIGNORE_ENTRIES: &[&str] = &[
    ".meerai/artifacts/",
    ".meerai/bin/",
    ".meerai/cache/",
    ".meerai/tmp/",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubBinarySource {
    Workspace,
    HubCache,
    System,
    None,
}

impl From<host_bin::WorkspaceBinarySource> for HubBinarySource {
    fn from(value: host_bin::WorkspaceBinarySource) -> Self {
        match value {
            host_bin::WorkspaceBinarySource::Workspace => Self::Workspace,
            host_bin::WorkspaceBinarySource::ProfileCache => Self::HubCache,
            host_bin::WorkspaceBinarySource::System => Self::System,
            host_bin::WorkspaceBinarySource::None => Self::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubBinaryStatusDto {
    pub id: String,
    pub label: String,
    pub description: String,
    pub replaces: String,
    pub executable: String,
    pub preferred_rel_path: String,
    pub source: HubBinarySource,
    pub resolved_path: Option<String>,
    pub workspace_bin_path: String,
    pub cache_bin_path: Option<String>,
    pub recommended_hosts: Vec<String>,
    pub installable: bool,
}

impl From<host_bin::WorkspaceBinaryStatus> for HubBinaryStatusDto {
    fn from(value: host_bin::WorkspaceBinaryStatus) -> Self {
        Self {
            id: value.id,
            label: value.label,
            description: value.description,
            replaces: value.replaces,
            executable: value.executable,
            preferred_rel_path: value.preferred_rel_path,
            source: value.source.into(),
            resolved_path: value.resolved_path,
            workspace_bin_path: value.workspace_bin_path,
            cache_bin_path: value.cache_bin_path,
            recommended_hosts: value.recommended_hosts,
            installable: value.installable,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubWorkspaceBinariesResponse {
    pub workspace: String,
    pub binaries: Vec<HubBinaryStatusDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubWorkspaceBinaryRequest {
    pub workspace: String,
    pub binary_id: String,
}

pub fn validate_hub_binary_id(raw: &str) -> Result<&'static str, HubError> {
    host_bin::find_binary_spec_in(raw, HUB_BINARY_IDS)
        .map(|spec| spec.id)
        .ok_or_else(|| {
            HubError::BadRequest(format!(
                "unsupported binary '{}'; choose one of {}",
                raw.trim(),
                HUB_BINARY_IDS.join(", ")
            ))
        })
}

fn map_binary_err(err: host_bin::BinaryError) -> HubError {
    match err {
        host_bin::BinaryError::InvalidInput(msg) => HubError::BadRequest(msg),
        host_bin::BinaryError::NotFound(msg) => HubError::NotFound(msg),
        host_bin::BinaryError::Io(err) => HubError::Internal(err.into()),
        host_bin::BinaryError::External(msg) => HubError::Conflict(msg),
    }
}

impl HubRunner {
    pub fn list_workspace_binaries(
        &self,
        workspace: &str,
    ) -> Result<HubWorkspaceBinariesResponse, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let binaries = host_bin::list_workspace_binaries(
            Path::new(&canonical),
            self.data_dir(),
            HUB_BINARY_IDS,
        )
        .into_iter()
        .map(HubBinaryStatusDto::from)
        .collect();
        Ok(HubWorkspaceBinariesResponse {
            workspace: canonical,
            binaries,
        })
    }

    pub fn resolve_workspace_binary(
        &self,
        workspace: &str,
        binary_id: &str,
    ) -> Result<HubBinaryStatusDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let id = validate_hub_binary_id(binary_id)?;
        let spec = host_bin::find_binary_spec_in(id, HUB_BINARY_IDS)
            .ok_or_else(|| HubError::BadRequest(format!("unsupported binary '{binary_id}'")))?;
        Ok(host_bin::resolve_binary_status(Path::new(&canonical), self.data_dir(), spec).into())
    }

    pub async fn install_workspace_binary(
        &self,
        workspace: &str,
        binary_id: &str,
    ) -> Result<HubBinaryStatusDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let id = validate_hub_binary_id(binary_id)?;
        let data_dir = self
            .data_dir()
            .ok_or_else(|| HubError::Conflict("hub data_dir is not configured".to_string()))?;
        let status = host_bin::install_workspace_binary(
            Path::new(&canonical),
            Some(data_dir),
            HUB_BINARY_IDS,
            HUB_GITIGNORE_ENTRIES,
            id,
        )
        .await
        .map_err(map_binary_err)?;
        self.emit_sse(HubSseEvent::WorkspaceUpdated {
            workspace: canonical.clone(),
        });
        self.record_audit(
            AuditEvent::operator(ACTION_WORKSPACE_BINARY)
                .workspace(canonical.clone())
                .target(TARGET_WORKSPACE, canonical)
                .detail(format!("install {id}")),
        );
        Ok(status.into())
    }

    pub fn remove_workspace_binary(
        &self,
        workspace: &str,
        binary_id: &str,
    ) -> Result<HubBinaryStatusDto, HubError> {
        let canonical = canonicalize_workspace(Path::new(workspace))
            .map_err(|err| HubError::BadRequest(err.to_string()))?;
        let id = validate_hub_binary_id(binary_id)?;
        let (status, removed) = host_bin::remove_workspace_binary(
            Path::new(&canonical),
            self.data_dir(),
            HUB_BINARY_IDS,
            id,
        )
        .map_err(map_binary_err)?;
        if removed {
            self.emit_sse(HubSseEvent::WorkspaceUpdated {
                workspace: canonical.clone(),
            });
            self.record_audit(
                AuditEvent::operator(ACTION_WORKSPACE_BINARY)
                    .workspace(canonical.clone())
                    .target(TARGET_WORKSPACE, canonical)
                    .detail(format!("remove {id}")),
            );
        }
        Ok(status.into())
    }
}
