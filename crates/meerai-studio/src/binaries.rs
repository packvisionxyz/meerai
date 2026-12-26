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
    ".meerai/bin/",
    ".meerai/tmp/",
    ".meerai/board-runtime.json",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioBinarySource {
    Project,
    StudioCache,
    System,
    None,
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
    host_bin::workspace_shell_env(
        project_root,
        data_dir,
        host_bin::ShellTmpMode::WorkspaceTmp,
    )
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
        let mut lines = vec![
            "## Project Runtime & Tools".to_string(),
            format!(
                "- Scratch / temp scripts: write under `{STUDIO_PROJECT_TMP_REL_DIR}/` (`TMPDIR`/`TEMP`/`TMP` point there). Never write to `/tmp`."
            ),
            format!("- Outbound network policy: {network_line}."),
            "- Standalone binaries (`.meerai/bin/` and Studio cache are already prepended to `PATH` on every shell command — run them directly by name, e.g. `bun`, `uv`, `rg`, `just`, `ffmpeg`; never `export PATH` or prefix `./.meerai/bin/`):"
                .to_string(),
        ];
        for bin in binaries {
            let detail = match (bin.source, bin.resolved_path.as_deref()) {
                (host_bin::WorkspaceBinarySource::Workspace, Some(path)) => {
                    format!("available (project): `{path}`")
                }
                (host_bin::WorkspaceBinarySource::ProfileCache, Some(path)) => {
                    format!("available (studio_cache): `{path}`")
                }
                (host_bin::WorkspaceBinarySource::System, Some(path)) => {
                    format!("available (system): `{path}`")
                }
                _ => format!(
                    "not installed — call `studio_request_permission(kind: \"binary\", target: \"{}\", reason: \"...\")`",
                    bin.id
                ),
            };
            lines.push(format!(
                "  - `{}` (replaces {}): {detail}",
                bin.id, bin.replaces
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
        let project = self.get_project(project_id)?;
        let data_dir = self.data_dir().ok_or_else(|| {
            StudioError::InvalidInput("studio data_dir is not configured".to_string())
        })?;
        let status = host_bin::install_workspace_binary(
            Path::new(&project.root_path),
            Some(data_dir),
            host_bin::STUDIO_BINARY_IDS,
            STUDIO_GITIGNORE_ENTRIES,
            binary_id,
        )
        .await
        .map_err(map_binary_err)?;
        let _ = self.auto_commit_studio_files(
            &project.id,
            crate::commit::StudioCommitType::Chore,
            "studio",
            &format!("ignore runtime binaries for {binary_id}"),
            &[".gitignore".to_string()],
        );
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
    use std::env;

    #[test]
    fn binary_resolution_prefers_project_then_cache_then_system_then_none() {
        let tmp = tempfile::tempdir().unwrap();
        let project_root = tmp.path().join("proj");
        let data_dir = tmp.path().join("data");
        fs::create_dir_all(&project_root).unwrap();
        fs::create_dir_all(&data_dir).unwrap();
        let spec = find_binary_spec("bun").unwrap();
        let exe = executable_name("bun");

        let cache_bin = studio_cache_bin_dir(&data_dir).join(&exe);
        fs::create_dir_all(cache_bin.parent().unwrap()).unwrap();
        fs::write(&cache_bin, b"cache").unwrap();
        let status = resolve_binary_status(&project_root, Some(&data_dir), spec);
        assert_eq!(status.source, StudioBinarySource::StudioCache);

        let proj_bin = studio_project_bin_dir(&project_root).join(&exe);
        fs::create_dir_all(proj_bin.parent().unwrap()).unwrap();
        fs::write(&proj_bin, b"project").unwrap();
        let status = resolve_binary_status(&project_root, Some(&data_dir), spec);
        assert_eq!(status.source, StudioBinarySource::Project);
    }

    #[test]
    fn gitignore_helper_is_idempotent_and_path_env_prepends_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let project_root = tmp.path().join("proj");
        let data_dir = tmp.path().join("data");
        fs::create_dir_all(&project_root).unwrap();
        fs::write(project_root.join(".gitignore"), "node_modules/\n").unwrap();

        ensure_gitignore_has_meerai_bin(&project_root).unwrap();
        ensure_gitignore_has_meerai_bin(&project_root).unwrap();
        let content = fs::read_to_string(project_root.join(".gitignore")).unwrap();
        assert_eq!(content.matches(".meerai/bin/").count(), 1);
        assert_eq!(content.matches(".meerai/tmp/").count(), 1);

        let env_map = studio_project_shell_path_env(&project_root, Some(&data_dir));
        let path_val = env_map.get("PATH").unwrap();
        let parts: Vec<PathBuf> = env::split_paths(path_val).collect();
        assert_eq!(parts[0], studio_project_bin_dir(&project_root));
        assert_eq!(parts[1], studio_cache_bin_dir(&data_dir));
        let expected_tmp = studio_project_tmp_dir(&project_root)
            .to_string_lossy()
            .to_string();
        assert_eq!(env_map.get("TMPDIR"), Some(&expected_tmp));
        assert_eq!(env_map.get("TEMP"), Some(&expected_tmp));
        assert_eq!(env_map.get("TMP"), Some(&expected_tmp));
    }

    #[test]
    fn archive_entry_validation_rejects_traversal() {
        assert!(validate_binary_archive_entry_path("bun-darwin-aarch64/bun").is_ok());
        assert!(validate_binary_archive_entry_path("../evil").is_err());
        assert!(validate_binary_archive_entry_path("/etc/passwd").is_err());
        assert!(validate_binary_archive_entry_path("a/../../b").is_err());
    }
}
