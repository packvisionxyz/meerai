use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::engine::{StudioEngine, StudioEvent};
use crate::error::StudioError;
use crate::scaffold::write_file_atomic;

pub const STUDIO_PROJECT_BIN_REL_DIR: &str = ".meerai/bin";
pub const STUDIO_PROJECT_TMP_REL_DIR: &str = ".meerai/tmp";
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioBinarySource {
    Project,
    StudioCache,
    System,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArchiveKind {
    Zip,
    TarGz,
    TarXz,
    Raw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StudioBinarySpec {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub replaces: &'static str,
    pub executable: &'static str,
    pub recommended_hosts: &'static [&'static str],
}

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

struct DownloadTarget {
    url: &'static str,
    archive: ArchiveKind,
    entry_name: &'static str,
}

pub fn executable_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

pub fn current_binary_platform() -> &'static str {
    match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => "mac-arm64",
        ("macos", "x86_64") => "mac-x64",
        ("linux", "x86_64") => "linux-x64",
        ("windows", "x86_64") => "win-x64",
        _ => "unsupported",
    }
}

pub fn curated_binary_specs() -> &'static [StudioBinarySpec] {
    &[
        StudioBinarySpec {
            id: "bun",
            label: "Bun",
            description: "Standalone JS/TS runtime, bundler, and package manager.",
            replaces: "npm, npx, node",
            executable: "bun",
            recommended_hosts: &[r"^registry\.npmjs\.org$"],
        },
        StudioBinarySpec {
            id: "uv",
            label: "uv",
            description: "Standalone Python runtime and package manager.",
            replaces: "pip, python, venv",
            executable: "uv",
            recommended_hosts: &[r"^pypi\.org$", r"^files\.pythonhosted\.org$"],
        },
        StudioBinarySpec {
            id: "ffmpeg",
            label: "FFmpeg",
            description: "Video and audio rendering, transcoding, and inspection CLI.",
            replaces: "system ffmpeg",
            executable: "ffmpeg",
            recommended_hosts: &[],
        },
        StudioBinarySpec {
            id: "rg",
            label: "ripgrep",
            description: "Fast standalone recursive code and text search.",
            replaces: "grep",
            executable: "rg",
            recommended_hosts: &[],
        },
        StudioBinarySpec {
            id: "just",
            label: "just",
            description: "Standalone project command runner.",
            replaces: "make",
            executable: "just",
            recommended_hosts: &[],
        },
    ]
}

pub fn find_binary_spec(id: &str) -> Option<&'static StudioBinarySpec> {
    let norm = id.trim().to_ascii_lowercase();
    curated_binary_specs().iter().find(|spec| spec.id == norm)
}

fn download_targets_for(id: &str, platform: &str) -> &'static [DownloadTarget] {
    match (id, platform) {
        ("bun", "mac-arm64") => &[DownloadTarget {
            url: "https://github.com/oven-sh/bun/releases/latest/download/bun-darwin-aarch64.zip",
            archive: ArchiveKind::Zip,
            entry_name: "bun",
        }],
        ("bun", "mac-x64") => &[DownloadTarget {
            url: "https://github.com/oven-sh/bun/releases/latest/download/bun-darwin-x64.zip",
            archive: ArchiveKind::Zip,
            entry_name: "bun",
        }],
        ("bun", "linux-x64") => &[DownloadTarget {
            url: "https://github.com/oven-sh/bun/releases/latest/download/bun-linux-x64.zip",
            archive: ArchiveKind::Zip,
            entry_name: "bun",
        }],
        ("bun", "win-x64") => &[DownloadTarget {
            url: "https://github.com/oven-sh/bun/releases/latest/download/bun-windows-x64.zip",
            archive: ArchiveKind::Zip,
            entry_name: "bun.exe",
        }],
        ("uv", "mac-arm64") => &[DownloadTarget {
            url: "https://github.com/astral-sh/uv/releases/latest/download/uv-aarch64-apple-darwin.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "uv",
        }],
        ("uv", "mac-x64") => &[DownloadTarget {
            url: "https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-apple-darwin.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "uv",
        }],
        ("uv", "linux-x64") => &[DownloadTarget {
            url: "https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-unknown-linux-gnu.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "uv",
        }],
        ("uv", "win-x64") => &[DownloadTarget {
            url: "https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-pc-windows-msvc.zip",
            archive: ArchiveKind::Zip,
            entry_name: "uv.exe",
        }],
        ("ffmpeg", "mac-arm64") => &[
            DownloadTarget {
                url: "https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip",
                archive: ArchiveKind::Zip,
                entry_name: "ffmpeg",
            },
            DownloadTarget {
                url: "https://github.com/eugeneware/ffmpeg-static/releases/latest/download/ffmpeg-darwin-arm64",
                archive: ArchiveKind::Raw,
                entry_name: "ffmpeg",
            },
        ],
        ("ffmpeg", "mac-x64") => &[
            DownloadTarget {
                url: "https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffmpeg.zip",
                archive: ArchiveKind::Zip,
                entry_name: "ffmpeg",
            },
            DownloadTarget {
                url: "https://github.com/eugeneware/ffmpeg-static/releases/latest/download/ffmpeg-darwin-x64",
                archive: ArchiveKind::Raw,
                entry_name: "ffmpeg",
            },
        ],
        ("ffmpeg", "linux-x64") => &[DownloadTarget {
            url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz",
            archive: ArchiveKind::TarXz,
            entry_name: "ffmpeg",
        }],
        ("ffmpeg", "win-x64") => &[DownloadTarget {
            url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
            archive: ArchiveKind::Zip,
            entry_name: "ffmpeg.exe",
        }],
        ("rg", "mac-arm64") => &[DownloadTarget {
            url: "https://github.com/BurntSushi/ripgrep/releases/download/14.1.1/ripgrep-14.1.1-aarch64-apple-darwin.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "rg",
        }],
        ("rg", "mac-x64") => &[DownloadTarget {
            url: "https://github.com/BurntSushi/ripgrep/releases/download/14.1.1/ripgrep-14.1.1-x86_64-apple-darwin.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "rg",
        }],
        ("rg", "linux-x64") => &[DownloadTarget {
            url: "https://github.com/BurntSushi/ripgrep/releases/download/14.1.1/ripgrep-14.1.1-x86_64-unknown-linux-musl.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "rg",
        }],
        ("rg", "win-x64") => &[DownloadTarget {
            url: "https://github.com/BurntSushi/ripgrep/releases/download/14.1.1/ripgrep-14.1.1-x86_64-pc-windows-msvc.zip",
            archive: ArchiveKind::Zip,
            entry_name: "rg.exe",
        }],
        ("just", "mac-arm64") => &[DownloadTarget {
            url: "https://github.com/casey/just/releases/download/1.40.0/just-1.40.0-aarch64-apple-darwin.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "just",
        }],
        ("just", "mac-x64") => &[DownloadTarget {
            url: "https://github.com/casey/just/releases/download/1.40.0/just-1.40.0-x86_64-apple-darwin.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "just",
        }],
        ("just", "linux-x64") => &[DownloadTarget {
            url: "https://github.com/casey/just/releases/download/1.40.0/just-1.40.0-x86_64-unknown-linux-musl.tar.gz",
            archive: ArchiveKind::TarGz,
            entry_name: "just",
        }],
        ("just", "win-x64") => &[DownloadTarget {
            url: "https://github.com/casey/just/releases/download/1.40.0/just-1.40.0-x86_64-pc-windows-msvc.zip",
            archive: ArchiveKind::Zip,
            entry_name: "just.exe",
        }],
        _ => &[],
    }
}

pub fn studio_project_bin_dir(project_root: &Path) -> PathBuf {
    project_root.join(".meerai").join("bin")
}

pub fn studio_project_tmp_dir(project_root: &Path) -> PathBuf {
    project_root.join(".meerai").join("tmp")
}

pub fn studio_cache_bin_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("bin")
}

pub fn studio_project_shell_path_env(
    project_root: &Path,
    data_dir: Option<&Path>,
) -> BTreeMap<String, String> {
    let mut dirs = vec![studio_project_bin_dir(project_root)];
    if let Some(data_dir) = data_dir {
        dirs.push(studio_cache_bin_dir(data_dir));
    }
    if let Some(existing) = env::var_os("PATH") {
        for dir in env::split_paths(&existing) {
            if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    let mut env_map = BTreeMap::new();
    if let Ok(joined) = env::join_paths(dirs) {
        env_map.insert("PATH".to_string(), joined.to_string_lossy().to_string());
    }
    let tmp_dir = studio_project_tmp_dir(project_root)
        .to_string_lossy()
        .to_string();
    env_map.insert("TMPDIR".to_string(), tmp_dir.clone());
    env_map.insert("TEMP".to_string(), tmp_dir.clone());
    env_map.insert("TMP".to_string(), tmp_dir);
    env_map
}

fn find_on_system_path(executable: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(executable);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn resolve_binary_status(
    project_root: &Path,
    data_dir: Option<&Path>,
    spec: &StudioBinarySpec,
) -> StudioBinaryStatus {
    let exe = executable_name(spec.executable);
    let project_path = studio_project_bin_dir(project_root).join(&exe);
    let cache_path = data_dir.map(|d| studio_cache_bin_dir(d).join(&exe));
    let (source, resolved_path) = if project_path.is_file() {
        (
            StudioBinarySource::Project,
            Some(project_path.display().to_string()),
        )
    } else if let Some(cached) = cache_path.as_ref().filter(|p| p.is_file()) {
        (
            StudioBinarySource::StudioCache,
            Some(cached.display().to_string()),
        )
    } else if let Some(system) = find_on_system_path(&exe) {
        (
            StudioBinarySource::System,
            Some(system.display().to_string()),
        )
    } else {
        (StudioBinarySource::None, None)
    };
    let installable = !download_targets_for(spec.id, current_binary_platform()).is_empty();
    StudioBinaryStatus {
        id: spec.id.to_string(),
        label: spec.label.to_string(),
        description: spec.description.to_string(),
        replaces: spec.replaces.to_string(),
        executable: exe.clone(),
        preferred_rel_path: format!("{STUDIO_PROJECT_BIN_REL_DIR}/{exe}"),
        source,
        resolved_path,
        project_bin_path: project_path.display().to_string(),
        cache_bin_path: cache_path.map(|p| p.display().to_string()),
        recommended_hosts: spec
            .recommended_hosts
            .iter()
            .map(|h| (*h).to_string())
            .collect(),
        installable,
    }
}

pub fn ensure_gitignore_has_meerai_bin(project_root: &Path) -> Result<(), StudioError> {
    let gitignore_path = project_root.join(".gitignore");
    let existing = if gitignore_path.is_file() {
        fs::read_to_string(&gitignore_path)?
    } else {
        String::new()
    };
    let has_all = existing
        .lines()
        .map(str::trim)
        .any(|line| line == ".meerai/");
    if has_all {
        return Ok(());
    }
    let has_bin = existing
        .lines()
        .map(str::trim)
        .any(|line| line == ".meerai/bin/" || line == ".meerai/bin");
    let has_tmp = existing
        .lines()
        .map(str::trim)
        .any(|line| line == ".meerai/tmp/" || line == ".meerai/tmp");
    let has_runtime = existing
        .lines()
        .map(str::trim)
        .any(|line| line == ".meerai/board-runtime.json");
    if has_bin && has_tmp && has_runtime {
        return Ok(());
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    if !has_bin {
        updated.push_str(".meerai/bin/\n");
    }
    if !has_tmp {
        updated.push_str(".meerai/tmp/\n");
    }
    if !has_runtime {
        updated.push_str(".meerai/board-runtime.json\n");
    }
    write_file_atomic(&gitignore_path, updated.as_bytes())
}

pub(crate) fn validate_binary_archive_entry_path(entry: &str) -> Result<(), StudioError> {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains(':') {
        return Err(StudioError::InvalidInput(format!(
            "unsafe archive entry path '{trimmed}'"
        )));
    }
    if trimmed
        .split(['/', '\\'])
        .any(|seg| seg == ".." || (seg.is_empty() && trimmed.contains("..")))
    {
        return Err(StudioError::InvalidInput(format!(
            "unsafe archive entry path '{trimmed}'"
        )));
    }
    Ok(())
}

fn find_extracted_binary(dir: &Path, entry_name: &str) -> Option<PathBuf> {
    let direct = dir.join(entry_name);
    if direct.is_file() {
        return Some(direct);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && let Some(found) = find_extracted_binary(&path, entry_name)
        {
            return Some(found);
        }
    }
    None
}

fn set_executable_mode(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o111);
            let _ = fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn copy_binary_to_project(
    src: &Path,
    project_root: &Path,
    exe: &str,
) -> Result<PathBuf, StudioError> {
    let bin_dir = studio_project_bin_dir(project_root);
    fs::create_dir_all(&bin_dir)?;
    let dest = bin_dir.join(exe);
    let tmp = bin_dir.join(format!(".{exe}.tmp"));
    fs::copy(src, &tmp)?;
    set_executable_mode(&tmp);
    fs::rename(&tmp, &dest)?;
    ensure_gitignore_has_meerai_bin(project_root)?;
    Ok(dest)
}

async fn extract_archive(
    archive_path: &Path,
    dest_dir: &Path,
    kind: ArchiveKind,
) -> Result<(), StudioError> {
    if dest_dir.exists() {
        let _ = fs::remove_dir_all(dest_dir);
    }
    fs::create_dir_all(dest_dir)?;

    match kind {
        ArchiveKind::Zip => {
            if cfg!(target_os = "windows") {
                let out = Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!(
                            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                            archive_path.display(),
                            dest_dir.display()
                        ),
                    ])
                    .output()
                    .await
                    .map_err(|e| StudioError::Io(format!("failed to extract zip archive: {e}")))?;
                if !out.status.success() {
                    return Err(StudioError::Internal(format!(
                        "zip archive extract failed: {}",
                        String::from_utf8_lossy(&out.stderr)
                    )));
                }
            } else {
                let list_out = Command::new("unzip")
                    .arg("-Z1")
                    .arg(archive_path)
                    .output()
                    .await
                    .map_err(|e| StudioError::Io(format!("failed to inspect zip archive: {e}")))?;
                if !list_out.status.success() {
                    return Err(StudioError::Internal("invalid zip archive".to_string()));
                }
                for entry in String::from_utf8_lossy(&list_out.stdout).lines() {
                    validate_binary_archive_entry_path(entry)?;
                }
                let out = Command::new("unzip")
                    .args(["-qo"])
                    .arg(archive_path)
                    .arg("-d")
                    .arg(dest_dir)
                    .output()
                    .await
                    .map_err(|e| StudioError::Io(format!("failed to unzip archive: {e}")))?;
                if !out.status.success() {
                    return Err(StudioError::Internal(format!(
                        "unzip failed: {}",
                        String::from_utf8_lossy(&out.stderr)
                    )));
                }
            }
        }
        ArchiveKind::TarGz | ArchiveKind::TarXz => {
            let list_flag = match kind {
                ArchiveKind::TarGz => "-tzf",
                ArchiveKind::TarXz => "-tJf",
                ArchiveKind::Zip | ArchiveKind::Raw => unreachable!(),
            };
            let extract_flag = match kind {
                ArchiveKind::TarGz => "-xzf",
                ArchiveKind::TarXz => "-xJf",
                ArchiveKind::Zip | ArchiveKind::Raw => unreachable!(),
            };
            let list_out = Command::new("tar")
                .arg(list_flag)
                .arg(archive_path)
                .output()
                .await
                .map_err(|e| StudioError::Io(format!("failed to inspect tar archive: {e}")))?;
            if !list_out.status.success() {
                return Err(StudioError::Internal("invalid tar archive".to_string()));
            }
            for entry in String::from_utf8_lossy(&list_out.stdout).lines() {
                validate_binary_archive_entry_path(entry)?;
            }
            let out = Command::new("tar")
                .arg(extract_flag)
                .arg(archive_path)
                .arg("-C")
                .arg(dest_dir)
                .output()
                .await
                .map_err(|e| StudioError::Io(format!("failed to extract tar archive: {e}")))?;
            if !out.status.success() {
                return Err(StudioError::Internal(format!(
                    "tar extract failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                )));
            }
        }
        ArchiveKind::Raw => {
            return Err(StudioError::InvalidInput(
                "raw binary does not require archive extraction".to_string(),
            ));
        }
    }
    Ok(())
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
        let binaries = self.list_project_binaries(project_id)?;
        let mut lines = vec![
            "## Project Runtime & Tools".to_string(),
            format!(
                "- Scratch / temp scripts: write under `{STUDIO_PROJECT_TMP_REL_DIR}/` (`TMPDIR`/`TEMP`/`TMP` point there). Never write to `/tmp`."
            ),
            format!("- Outbound network policy: {network_line}."),
            "- Standalone binaries (`.meerai/bin/` and Studio cache are prepended to `PATH`):"
                .to_string(),
        ];
        for bin in binaries {
            let detail = match (bin.source, bin.resolved_path.as_deref()) {
                (StudioBinarySource::Project, Some(path)) => {
                    format!("available (project): `{path}`")
                }
                (StudioBinarySource::StudioCache, Some(path)) => {
                    format!("available (studio_cache): `{path}`")
                }
                (StudioBinarySource::System, Some(path)) => {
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
        let root = Path::new(&project.root_path);
        let data_dir = self.data_dir();
        Ok(curated_binary_specs()
            .iter()
            .map(|spec| resolve_binary_status(root, data_dir, spec))
            .collect())
    }

    pub async fn install_project_binary(
        &self,
        project_id: &str,
        binary_id: &str,
    ) -> Result<StudioBinaryStatus, StudioError> {
        let project = self.get_project(project_id)?;
        let spec = find_binary_spec(binary_id).ok_or_else(|| {
            StudioError::InvalidInput(format!(
                "unsupported binary '{binary_id}'; choose one of bun, uv, ffmpeg, rg, just"
            ))
        })?;
        let data_dir = self.data_dir().ok_or_else(|| {
            StudioError::InvalidInput("studio data_dir is not configured".to_string())
        })?;
        let exe = executable_name(spec.executable);
        let cache_dir = studio_cache_bin_dir(data_dir);
        fs::create_dir_all(&cache_dir)?;
        let cached_bin = cache_dir.join(&exe);
        let project_root = PathBuf::from(&project.root_path);

        if !cached_bin.is_file() {
            let platform = current_binary_platform();
            let targets = download_targets_for(spec.id, platform);
            if targets.is_empty() {
                return Err(StudioError::InvalidInput(format!(
                    "no download available for '{}' on platform '{platform}'",
                    spec.id
                )));
            }
            let client = reqwest::Client::builder()
                .timeout(DOWNLOAD_TIMEOUT)
                .user_agent(concat!("meerai-studio/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| StudioError::Internal(e.to_string()))?;

            let mut last_err: Option<String> = None;
            let mut installed = false;
            for target in targets {
                if !target.url.starts_with("https://") {
                    last_err = Some("refusing non-HTTPS binary download URL".to_string());
                    continue;
                }
                let resp = match client.get(target.url).send().await {
                    Ok(r) => r,
                    Err(e) => {
                        last_err = Some(format!(
                            "download failed for '{}' from {}: {e}",
                            spec.id, target.url
                        ));
                        continue;
                    }
                };
                let resp = match resp.error_for_status() {
                    Ok(r) => r,
                    Err(e) => {
                        last_err = Some(format!(
                            "download HTTP error for '{}' from {}: {e}",
                            spec.id, target.url
                        ));
                        continue;
                    }
                };
                let bytes = match resp.bytes().await {
                    Ok(b) => b,
                    Err(e) => {
                        last_err = Some(format!(
                            "download read failed for '{}' from {}: {e}",
                            spec.id, target.url
                        ));
                        continue;
                    }
                };

                let tmp_cache = cache_dir.join(format!(".{exe}.tmp"));
                if target.archive == ArchiveKind::Raw {
                    if let Err(err) = write_file_atomic(&tmp_cache, &bytes) {
                        let _ = fs::remove_file(&tmp_cache);
                        last_err = Some(err.to_string());
                        continue;
                    }
                    set_executable_mode(&tmp_cache);
                    if let Err(err) = fs::rename(&tmp_cache, &cached_bin) {
                        let _ = fs::remove_file(&tmp_cache);
                        return Err(StudioError::Io(err.to_string()));
                    }
                    installed = true;
                    break;
                }

                let staging = cache_dir.join(format!(".staging-{}", spec.id));
                let _ = fs::remove_dir_all(&staging);
                fs::create_dir_all(&staging)?;
                let ext = match target.archive {
                    ArchiveKind::Zip => "zip",
                    ArchiveKind::TarGz => "tar.gz",
                    ArchiveKind::TarXz => "tar.xz",
                    ArchiveKind::Raw => unreachable!(),
                };
                let archive_path = staging.join(format!("{}.{ext}", spec.id));
                let extract_dir = staging.join("extract");
                if let Err(err) = write_file_atomic(&archive_path, &bytes) {
                    let _ = fs::remove_dir_all(&staging);
                    last_err = Some(err.to_string());
                    continue;
                }

                let extract_res =
                    extract_archive(&archive_path, &extract_dir, target.archive).await;
                let _ = fs::remove_file(&archive_path);
                if let Err(err) = extract_res {
                    let _ = fs::remove_dir_all(&staging);
                    last_err = Some(format!(
                        "extract failed for '{}' from {}: {err}",
                        spec.id, target.url
                    ));
                    continue;
                }
                let Some(found) = find_extracted_binary(&extract_dir, target.entry_name) else {
                    let _ = fs::remove_dir_all(&staging);
                    last_err = Some(format!(
                        "downloaded archive for '{}' from {} did not contain '{}'",
                        spec.id, target.url, target.entry_name
                    ));
                    continue;
                };
                fs::copy(&found, &tmp_cache)?;
                set_executable_mode(&tmp_cache);
                fs::rename(&tmp_cache, &cached_bin)?;
                let _ = fs::remove_dir_all(&staging);
                installed = true;
                break;
            }
            if !installed {
                return Err(StudioError::Upstream(last_err.unwrap_or_else(|| {
                    format!("all download sources failed for '{}'", spec.id)
                })));
            }
        }

        copy_binary_to_project(&cached_bin, &project_root, &exe)?;
        self.emit(StudioEvent::ProjectUpdated {
            project_id: project.id,
        });
        Ok(resolve_binary_status(&project_root, Some(data_dir), spec))
    }

    pub fn remove_project_binary(
        &self,
        project_id: &str,
        binary_id: &str,
    ) -> Result<StudioBinaryStatus, StudioError> {
        let project = self.get_project(project_id)?;
        let spec = find_binary_spec(binary_id).ok_or_else(|| {
            StudioError::InvalidInput(format!("unsupported binary '{binary_id}'"))
        })?;
        let project_root = Path::new(&project.root_path);
        let exe = executable_name(spec.executable);
        let target = studio_project_bin_dir(project_root).join(&exe);
        if target.is_file() {
            fs::remove_file(&target)?;
            self.emit(StudioEvent::ProjectUpdated {
                project_id: project.id,
            });
        }
        Ok(resolve_binary_status(project_root, self.data_dir(), spec))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn all_curated_binaries_have_https_targets_and_macos_ffmpeg_has_fallback() {
        for spec in curated_binary_specs() {
            for platform in ["mac-arm64", "mac-x64", "linux-x64", "win-x64"] {
                let targets = download_targets_for(spec.id, platform);
                assert!(
                    !targets.is_empty(),
                    "missing download targets for {} on {}",
                    spec.id,
                    platform
                );
                for target in targets {
                    assert!(target.url.starts_with("https://"));
                }
            }
        }
        for platform in ["mac-arm64", "mac-x64"] {
            let targets = download_targets_for("ffmpeg", platform);
            assert!(targets.len() >= 2);
            assert!(targets.iter().all(|t| !t.url.contains("evermeet.cx")));
            assert!(targets[0].url.contains("martin-riedl.de"));
            assert!(targets[1].url.contains("github.com"));
        }
    }
}
