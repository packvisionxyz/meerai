use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use meerai_host::binaries as host_bin;
use serde::{Deserialize, Serialize};

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;

pub const STUDIO_PROJECT_BIN_REL_DIR: &str = host_bin::WORKSPACE_BIN_REL_DIR;
pub const STUDIO_PROJECT_TMP_REL_DIR: &str = host_bin::WORKSPACE_TMP_REL_DIR;
const STUDIO_GITIGNORE_ENTRIES: &[&str] = &[
    ".meerai/artifacts/",
    ".meerai/bin/",
    ".meerai/cache/",
    ".meerai/tmp/",
    ".meerai/board-runtime.json",
    ".meerai/worktrees/",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioBinarySource {
    Project,
    StudioCache,
    System,
    None,
}

impl StudioBinarySource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::StudioCache => "studio_cache",
            Self::System => "system",
            Self::None => "none",
        }
    }
}

impl From<host_bin::WorkspaceBinarySource> for StudioBinarySource {
    fn from(value: host_bin::WorkspaceBinarySource) -> Self {
        match value {
            host_bin::WorkspaceBinarySource::Workspace => Self::Project,
            host_bin::WorkspaceBinarySource::ProfileCache => Self::StudioCache,
            host_bin::WorkspaceBinarySource::System => Self::System,
            host_bin::WorkspaceBinarySource::None => Self::None,
        }
    }
}

pub type StudioBinarySpec = host_bin::CuratedBinarySpec;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioBinaryStatus {
    pub id: String,
    pub label: String,
    pub description: String,
    pub replaces: String,
    pub executable: String,
    pub preferred_rel_path: String,
    pub source: StudioBinarySource,
    pub resolved_path: Option<String>,
    pub project_bin_path: String,
    pub cache_bin_path: Option<String>,
    pub recommended_hosts: Vec<String>,
    pub installable: bool,
}

impl From<host_bin::WorkspaceBinaryStatus> for StudioBinaryStatus {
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
            project_bin_path: value.workspace_bin_path,
            cache_bin_path: value.cache_bin_path,
            recommended_hosts: value.recommended_hosts,
            installable: value.installable,
        }
    }
}

fn map_binary_err(err: host_bin::BinaryError) -> StudioError {
    match err {
        host_bin::BinaryError::InvalidInput(msg) | host_bin::BinaryError::NotFound(msg) => {
            StudioError::InvalidInput(msg)
        }
        host_bin::BinaryError::Io(err) => StudioError::Io(err.to_string()),
        host_bin::BinaryError::External(msg) => StudioError::Upstream(msg),
    }
}

pub fn executable_name(base: &str) -> String {
    host_bin::executable_name(base)
}

pub fn current_binary_platform() -> &'static str {
    host_bin::current_binary_platform()
}

pub fn curated_binary_specs() -> &'static [StudioBinarySpec] {
    host_bin::curated_binary_specs()
}

pub fn find_binary_spec(id: &str) -> Option<&'static StudioBinarySpec> {
    host_bin::find_binary_spec_in(id, host_bin::STUDIO_BINARY_IDS)
}

pub fn studio_project_bin_dir(project_root: &Path) -> PathBuf {
    host_bin::workspace_bin_dir(project_root)
}

pub fn studio_project_tmp_dir(project_root: &Path) -> PathBuf {
    host_bin::workspace_tmp_dir(project_root)
}

pub fn studio_cache_bin_dir(data_dir: &Path) -> PathBuf {
    host_bin::profile_cache_bin_dir(data_dir)
}

pub fn studio_project_shell_path_env(
    project_root: &Path,
    data_dir: Option<&Path>,
) -> BTreeMap<String, String> {
    host_bin::workspace_shell_env(project_root, data_dir, host_bin::ShellTmpMode::WorkspaceTmp)
}

pub fn resolve_binary_status(
    project_root: &Path,
    data_dir: Option<&Path>,
    spec: &StudioBinarySpec,
) -> StudioBinaryStatus {
    host_bin::resolve_binary_status(project_root, data_dir, spec).into()
}

pub fn ensure_gitignore_has_meerai_bin(project_root: &Path) -> Result<(), StudioError> {
    host_bin::ensure_gitignore_entries(project_root, STUDIO_GITIGNORE_ENTRIES)
        .map_err(map_binary_err)
}

#[cfg(test)]
pub(crate) fn validate_binary_archive_entry_path(entry: &str) -> Result<(), StudioError> {
    host_bin::validate_binary_archive_entry_path(entry).map_err(map_binary_err)
}

impl StudioEngine {
    pub fn project_shell_env(&self, project_id: &str) -> BTreeMap<String, String> {
        let Ok(project) = self.get_project(project_id) else {
            return BTreeMap::new();
        };
        let root = Path::new(&project.root_path);
        if root.is_dir() {
            let _ = fs::create_dir_all(studio_project_tmp_dir(root));
        }
        studio_project_shell_path_env(root, self.data_dir())
    }

    pub fn format_project_environment_prompt(
        &self,
        project_id: &str,
    ) -> Result<String, StudioError> {
        let project = self.get_project(project_id)?;
        let policy = self.get_project_network_policy(project_id)?;
        let network_line = match policy.mode {
            meerai_core::network::NetworkAccessMode::Deny => "deny (offline)".to_string(),
            meerai_core::network::NetworkAccessMode::AllowAll => "allow_all".to_string(),
            meerai_core::network::NetworkAccessMode::Allowlist => {
                if policy.allowlist.is_empty() {
                    "allowlist (empty — effectively offline)".to_string()
                } else {
                    format!("allowlist ({})", policy.allowlist.join(", "))
                }
            }
        };
        let binaries = host_bin::list_workspace_binaries(
            Path::new(&project.root_path),
            self.data_dir(),
            host_bin::STUDIO_BINARY_IDS,
        );
        let mut available = Vec::new();
        let mut missing = Vec::new();
        for bin in binaries {
            if bin.resolved_path.is_some() {
                available.push(format!("`{}` (replaces {})", bin.id, bin.replaces));
            } else {
                missing.push(format!("`{}`", bin.id));
            }
        }
        let mut lines = vec![
            "## Project Runtime & Tools".to_string(),
            format!("- Scratch: `{STUDIO_PROJECT_TMP_REL_DIR}/` (`TMPDIR`); never `/tmp`."),
            format!("- Network: {network_line}."),
            format!(
                "- `PATH` (run by name; no `export PATH`): {}.",
                if available.is_empty() {
                    "none".to_string()
                } else {
                    available.join(", ")
                }
            ),
        ];
        if matches!(
            policy.mode,
            meerai_core::network::NetworkAccessMode::Deny
                | meerai_core::network::NetworkAccessMode::Allowlist
        ) {
            lines.push(
                "- Loopback servers in `code-shell`: sandbox-blocked; use `studio_browser_probe(static_dir: \"dist\")`."
                    .to_string(),
            );
        }
        if !missing.is_empty() {
            lines.push(format!(
                "- Missing: {}. Call `studio_request_permission(kind: \"binary\", target: \"<id>\")`.",
                missing.join(", ")
            ));
        }
        Ok(lines.join("\n"))
    }

    pub fn list_project_binaries(
        &self,
        project_id: &str,
    ) -> Result<Vec<StudioBinaryStatus>, StudioError> {
        let project = self.get_project(project_id)?;
        Ok(host_bin::list_workspace_binaries(
            Path::new(&project.root_path),
            self.data_dir(),
            host_bin::STUDIO_BINARY_IDS,
        )
        .into_iter()
        .map(StudioBinaryStatus::from)
        .collect())
    }

    pub async fn install_project_binary(
        &self,
        project_id: &str,
        binary_id: &str,
    ) -> Result<StudioBinaryStatus, StudioError> {
        self.install_project_binary_with_options(project_id, binary_id, false)
            .await
    }

    pub async fn install_project_binary_with_options(
        &self,
        project_id: &str,
        binary_id: &str,
        force_update: bool,
    ) -> Result<StudioBinaryStatus, StudioError> {
        let project = self.get_project(project_id)?;
        let data_dir = self.data_dir().ok_or_else(|| {
            StudioError::InvalidInput("studio data_dir is not configured".to_string())
        })?;
        let status = host_bin::install_workspace_binary_with_options(
            Path::new(&project.root_path),
            Some(data_dir),
            host_bin::STUDIO_BINARY_IDS,
            STUDIO_GITIGNORE_ENTRIES,
            binary_id,
            force_update,
        )
        .await
        .map_err(map_binary_err)?;
        self.emit(StudioEvent::ProjectUpdated {
            project_id: project.id,
        });
        Ok(status.into())
    }

    pub fn remove_project_binary(
        &self,
        project_id: &str,
        binary_id: &str,
    ) -> Result<StudioBinaryStatus, StudioError> {
        let project = self.get_project(project_id)?;
        let (status, removed) = host_bin::remove_workspace_binary(
            Path::new(&project.root_path),
            self.data_dir(),
            host_bin::STUDIO_BINARY_IDS,
            binary_id,
        )
        .map_err(map_binary_err)?;
        if removed {
            self.emit(StudioEvent::ProjectUpdated {
                project_id: project.id,
            });
        }
        Ok(status.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_entry_validation_rejects_traversal() {
        assert!(validate_binary_archive_entry_path("bun-darwin-aarch64/bun").is_ok());
        assert!(validate_binary_archive_entry_path("../evil").is_err());
        assert!(validate_binary_archive_entry_path("/etc/passwd").is_err());
        assert!(validate_binary_archive_entry_path("a/../../b").is_err());
    }
}
