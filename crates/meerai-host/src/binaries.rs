use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(feature = "update")]
use std::time::Duration;

use serde::{Deserialize, Serialize};
#[cfg(feature = "update")]
use tokio::process::Command;

pub const WORKSPACE_BIN_REL_DIR: &str = ".meerai/bin";
pub const WORKSPACE_TMP_REL_DIR: &str = ".meerai/tmp";
pub const HUB_BINARY_IDS: &[&str] = &["bun", "uv", "rg", "just"];
pub const STUDIO_BINARY_IDS: &[&str] = &["bun", "uv", "ffmpeg", "rg", "just"];

#[cfg(feature = "update")]
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceBinarySource {
    Workspace,
    ProfileCache,
    System,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellTmpMode {
    Disabled,
    WorkspaceTmp,
    WorkspaceTmpAndCaches,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArchiveKind {
    Zip,
    TarGz,
    TarXz,
    Raw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CuratedBinarySpec {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub replaces: &'static str,
    pub executable: &'static str,
    pub recommended_hosts: &'static [&'static str],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceBinaryStatus {
    pub id: String,
    pub label: String,
    pub description: String,
    pub replaces: String,
    pub executable: String,
    pub preferred_rel_path: String,
    pub source: WorkspaceBinarySource,
    pub resolved_path: Option<String>,
    pub workspace_bin_path: String,
    pub cache_bin_path: Option<String>,
    pub recommended_hosts: Vec<String>,
    pub installable: bool,
}

#[derive(Debug)]
pub enum BinaryError {
    InvalidInput(String),
    NotFound(String),
    Io(std::io::Error),
    External(String),
}

impl fmt::Display for BinaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(msg) | Self::NotFound(msg) | Self::External(msg) => {
                f.write_str(msg)
            }
            Self::Io(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for BinaryError {}

impl From<std::io::Error> for BinaryError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

#[cfg_attr(not(feature = "update"), allow(dead_code))]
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

pub fn curated_binary_specs() -> &'static [CuratedBinarySpec] {
    &[
        CuratedBinarySpec {
            id: "bun",
            label: "Bun",
            description: "Standalone JS/TS runtime, bundler, and package manager.",
            replaces: "npm, npx, node",
            executable: "bun",
            recommended_hosts: &[r"^registry\.npmjs\.org$"],
        },
        CuratedBinarySpec {
            id: "uv",
            label: "uv",
            description: "Standalone Python runtime and package manager.",
            replaces: "pip, python, venv",
            executable: "uv",
            recommended_hosts: &[r"^pypi\.org$", r"^files\.pythonhosted\.org$"],
        },
        CuratedBinarySpec {
            id: "ffmpeg",
            label: "FFmpeg",
            description: "Video and audio rendering, transcoding, and inspection CLI.",
            replaces: "system ffmpeg",
            executable: "ffmpeg",
            recommended_hosts: &[],
        },
        CuratedBinarySpec {
            id: "rg",
            label: "ripgrep",
            description: "Fast standalone recursive code and text search.",
            replaces: "grep",
            executable: "rg",
            recommended_hosts: &[],
        },
        CuratedBinarySpec {
            id: "just",
            label: "just",
            description: "Standalone project command runner.",
            replaces: "make",
            executable: "just",
            recommended_hosts: &[],
        },
    ]
}

pub fn curated_binary_specs_for(allowed_ids: &[&str]) -> Vec<&'static CuratedBinarySpec> {
    curated_binary_specs()
        .iter()
        .filter(|spec| allowed_ids.iter().any(|id| id.eq_ignore_ascii_case(spec.id)))
        .collect()
}

pub fn find_binary_spec(id: &str) -> Option<&'static CuratedBinarySpec> {
    let norm = id.trim().to_ascii_lowercase();
    curated_binary_specs().iter().find(|spec| spec.id == norm)
}

pub fn find_binary_spec_in(id: &str, allowed_ids: &[&str]) -> Option<&'static CuratedBinarySpec> {
    let spec = find_binary_spec(id)?;
    allowed_ids
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(spec.id))
        .then_some(spec)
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

pub fn workspace_bin_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".meerai").join("bin")
}

pub fn workspace_tmp_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".meerai").join("tmp")
}

pub fn profile_cache_bin_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("bin")
}

pub fn build_workspace_path_env(
    workspace_root: &Path,
    data_dir: Option<&Path>,
    base_path: Option<&OsStr>,
) -> Option<String> {
    let mut dirs = vec![workspace_bin_dir(workspace_root)];
    if let Some(data_dir) = data_dir {
        let cache = profile_cache_bin_dir(data_dir);
        if !dirs.contains(&cache) {
            dirs.push(cache);
        }
    }
    if let Some(existing) = base_path {
        for dir in env::split_paths(existing) {
            if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    env::join_paths(dirs)
        .ok()
        .map(|joined| joined.to_string_lossy().to_string())
}

pub fn resolve_command_in_path(command: &str, path_env: Option<&str>) -> Option<PathBuf> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        let path = PathBuf::from(trimmed);
        return path.is_file().then_some(path);
    }
    let path_str = path_env?;
    let exe = executable_name(trimmed);
    for dir in env::split_paths(path_str) {
        let candidate = dir.join(&exe);
        if candidate.is_file() {
            return Some(candidate);
        }
        if exe != trimmed {
            let raw = dir.join(trimmed);
            if raw.is_file() {
                return Some(raw);
            }
        }
    }
    None
}

pub fn workspace_shell_env(
    workspace_root: &Path,
    data_dir: Option<&Path>,
    tmp_mode: ShellTmpMode,
) -> BTreeMap<String, String> {
    let mut env_map = BTreeMap::new();
    let current_path = env::var_os("PATH");
    if let Some(joined) =
        build_workspace_path_env(workspace_root, data_dir, current_path.as_deref())
    {
        env_map.insert("PATH".to_string(), joined);
    }
    match tmp_mode {
        ShellTmpMode::Disabled => {}
        ShellTmpMode::WorkspaceTmp => {
            let tmp_dir = workspace_tmp_dir(workspace_root);
            let tmp_str = tmp_dir.to_string_lossy().to_string();
            env_map.insert("TMPDIR".to_string(), tmp_str.clone());
            env_map.insert("TEMP".to_string(), tmp_str.clone());
            env_map.insert("TMP".to_string(), tmp_str);
        }
        ShellTmpMode::WorkspaceTmpAndCaches => {
            let tmp_dir = workspace_tmp_dir(workspace_root);
            let tmp_str = tmp_dir.to_string_lossy().to_string();
            env_map.insert("TMPDIR".to_string(), tmp_str.clone());
            env_map.insert("TEMP".to_string(), tmp_str.clone());
            env_map.insert("TMP".to_string(), tmp_str);
            env_map.insert(
                "UV_CACHE_DIR".to_string(),
                tmp_dir.join("uv-cache").to_string_lossy().to_string(),
            );
            env_map.insert(
                "BUN_INSTALL_CACHE_DIR".to_string(),
                tmp_dir.join("bun-cache").to_string_lossy().to_string(),
            );
        }
    }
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
    workspace_root: &Path,
    data_dir: Option<&Path>,
    spec: &CuratedBinarySpec,
) -> WorkspaceBinaryStatus {
    let exe = executable_name(spec.executable);
    let workspace_path = workspace_bin_dir(workspace_root).join(&exe);
    let cache_path = data_dir.map(|d| profile_cache_bin_dir(d).join(&exe));
    let (source, resolved_path) = if workspace_path.is_file() {
        (
            WorkspaceBinarySource::Workspace,
            Some(workspace_path.display().to_string()),
        )
    } else if let Some(cached) = cache_path.as_ref().filter(|p| p.is_file()) {
        (
            WorkspaceBinarySource::ProfileCache,
            Some(cached.display().to_string()),
        )
    } else if let Some(system) = find_on_system_path(&exe) {
        (
            WorkspaceBinarySource::System,
            Some(system.display().to_string()),
        )
    } else {
        (WorkspaceBinarySource::None, None)
    };
    let installable = !download_targets_for(spec.id, current_binary_platform()).is_empty();
    WorkspaceBinaryStatus {
        id: spec.id.to_string(),
        label: spec.label.to_string(),
        description: spec.description.to_string(),
        replaces: spec.replaces.to_string(),
        executable: exe.clone(),
        preferred_rel_path: format!("{WORKSPACE_BIN_REL_DIR}/{exe}"),
        source,
        resolved_path,
        workspace_bin_path: workspace_path.display().to_string(),
        cache_bin_path: cache_path.map(|p| p.display().to_string()),
        recommended_hosts: spec
            .recommended_hosts
            .iter()
            .map(|h| (*h).to_string())
            .collect(),
        installable,
    }
}

pub fn list_workspace_binaries(
    workspace_root: &Path,
    data_dir: Option<&Path>,
    allowed_ids: &[&str],
) -> Vec<WorkspaceBinaryStatus> {
    curated_binary_specs_for(allowed_ids)
        .into_iter()
        .map(|spec| resolve_binary_status(workspace_root, data_dir, spec))
        .collect()
}

pub fn format_workspace_environment_section(
    workspace_root: &Path,
    data_dir: Option<&Path>,
    allowed_ids: &[&str],
    include_tmp: bool,
    cache_source_label: &str,
    request_hint: &str,
) -> String {
    let binaries = list_workspace_binaries(workspace_root, data_dir, allowed_ids);
    let mut lines = Vec::new();
    if include_tmp {
        lines.push(format!(
            "- Scratch / temp scripts: write under `{WORKSPACE_TMP_REL_DIR}/` (`TMPDIR`/`TEMP`/`TMP` point there; `UV_CACHE_DIR` and `BUN_INSTALL_CACHE_DIR` live under it). Never write to `/tmp`."
        ));
    }
    lines.push(
        "- Standalone binaries (`.meerai/bin/` and profile cache are already prepended to `PATH` on every shell command — run them directly by name; never `export PATH` or prefix `./.meerai/bin/`):"
            .to_string(),
    );
    for bin in binaries {
        let detail = match (bin.source, bin.resolved_path.as_deref()) {
            (WorkspaceBinarySource::Workspace, Some(path)) => {
                format!("available (workspace): `{path}`")
            }
            (WorkspaceBinarySource::ProfileCache, Some(path)) => {
                format!("available ({cache_source_label}): `{path}`")
            }
            (WorkspaceBinarySource::System, Some(path)) => {
                format!("available (system): `{path}`")
            }
            _ => format!("not installed — {}", request_hint.replace("{id}", &bin.id)),
        };
        lines.push(format!(
            "  - `{}` (replaces {}): {detail}",
            bin.id, bin.replaces
        ));
    }
    lines.join("\n")
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), BinaryError> {
    let parent = path
        .parent()
        .ok_or_else(|| BinaryError::InvalidInput("target path has no parent".to_string()))?;
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp = parent.join(format!(".{name}.tmp.{}", std::process::id()));
    fs::write(&tmp, bytes)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(BinaryError::Io(err));
    }
    Ok(())
}

pub fn ensure_gitignore_entries(
    workspace_root: &Path,
    entries: &[&str],
) -> Result<(), BinaryError> {
    let gitignore_path = workspace_root.join(".gitignore");
    let existing = if gitignore_path.is_file() {
        fs::read_to_string(&gitignore_path)?
    } else {
        String::new()
    };
    let existing_lines: Vec<&str> = existing.lines().map(str::trim).collect();
    if existing_lines.contains(&".meerai/") {
        return Ok(());
    }
    let mut missing = Vec::new();
    for entry in entries {
        let trimmed = entry.trim();
        let no_slash = trimmed.trim_end_matches('/');
        let present = existing_lines
            .iter()
            .any(|line| *line == trimmed || *line == no_slash);
        if !present && !trimmed.is_empty() {
            missing.push(trimmed);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    for entry in missing {
        updated.push_str(entry);
        updated.push('\n');
    }
    write_file_atomic(&gitignore_path, updated.as_bytes())
}

pub fn ensure_workspace_tmp_dir(
    workspace_root: &Path,
    gitignore_entries: &[&str],
) -> Result<PathBuf, BinaryError> {
    let tmp_dir = workspace_tmp_dir(workspace_root);
    let existed = tmp_dir.is_dir();
    fs::create_dir_all(&tmp_dir)?;
    if !existed && !gitignore_entries.is_empty() {
        ensure_gitignore_entries(workspace_root, gitignore_entries)?;
    }
    Ok(tmp_dir)
}

pub fn validate_binary_archive_entry_path(entry: &str) -> Result<(), BinaryError> {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains(':') {
        return Err(BinaryError::InvalidInput(format!(
            "unsafe archive entry path '{trimmed}'"
        )));
    }
    if trimmed
        .split(['/', '\\'])
        .any(|seg| seg == ".." || (seg.is_empty() && trimmed.contains("..")))
    {
        return Err(BinaryError::InvalidInput(format!(
            "unsafe archive entry path '{trimmed}'"
        )));
    }
    Ok(())
}

#[cfg(feature = "update")]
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

#[cfg(feature = "update")]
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

#[cfg(feature = "update")]
fn copy_binary_to_workspace(
    src: &Path,
    workspace_root: &Path,
    exe: &str,
    gitignore_entries: &[&str],
) -> Result<PathBuf, BinaryError> {
    let bin_dir = workspace_bin_dir(workspace_root);
    fs::create_dir_all(&bin_dir)?;
    let dest = bin_dir.join(exe);
    let tmp = bin_dir.join(format!(".{exe}.tmp"));
    fs::copy(src, &tmp)?;
    set_executable_mode(&tmp);
    fs::rename(&tmp, &dest)?;
    if !gitignore_entries.is_empty() {
        ensure_gitignore_entries(workspace_root, gitignore_entries)?;
    }
    Ok(dest)
}

#[cfg(feature = "update")]
async fn extract_archive(
    archive_path: &Path,
    dest_dir: &Path,
    kind: ArchiveKind,
) -> Result<(), BinaryError> {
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
                    .map_err(|e| BinaryError::Io(e))?;
                if !out.status.success() {
                    return Err(BinaryError::External(format!(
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
                    .map_err(|e| BinaryError::Io(e))?;
                if !list_out.status.success() {
                    return Err(BinaryError::External("invalid zip archive".to_string()));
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
                    .map_err(|e| BinaryError::Io(e))?;
                if !out.status.success() {
                    return Err(BinaryError::External(format!(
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
                .map_err(|e| BinaryError::Io(e))?;
            if !list_out.status.success() {
                return Err(BinaryError::External("invalid tar archive".to_string()));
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
                .map_err(|e| BinaryError::Io(e))?;
            if !out.status.success() {
                return Err(BinaryError::External(format!(
                    "tar extract failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                )));
            }
        }
        ArchiveKind::Raw => {
            return Err(BinaryError::InvalidInput(
                "raw binary does not require archive extraction".to_string(),
            ));
        }
    }
    Ok(())
}

#[cfg(feature = "update")]
pub async fn install_workspace_binary(
    workspace_root: &Path,
    data_dir: Option<&Path>,
    allowed_ids: &[&str],
    gitignore_entries: &[&str],
    binary_id: &str,
) -> Result<WorkspaceBinaryStatus, BinaryError> {
    let spec = find_binary_spec_in(binary_id, allowed_ids).ok_or_else(|| {
        BinaryError::InvalidInput(format!(
            "unsupported binary '{binary_id}'; choose one of {}",
            allowed_ids.join(", ")
        ))
    })?;
    let data_dir = data_dir.ok_or_else(|| {
        BinaryError::InvalidInput("profile data_dir is not configured".to_string())
    })?;
    let exe = executable_name(spec.executable);
    let cache_dir = profile_cache_bin_dir(data_dir);
    fs::create_dir_all(&cache_dir)?;
    let cached_bin = cache_dir.join(&exe);

    if !cached_bin.is_file() {
        let platform = current_binary_platform();
        let targets = download_targets_for(spec.id, platform);
        if targets.is_empty() {
            return Err(BinaryError::InvalidInput(format!(
                "no download available for '{}' on platform '{platform}'",
                spec.id
            )));
        }
        let client = reqwest::Client::builder()
            .timeout(DOWNLOAD_TIMEOUT)
            .user_agent(concat!("meerai-host/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| BinaryError::External(e.to_string()))?;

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
                    return Err(BinaryError::Io(err));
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

            let extract_res = extract_archive(&archive_path, &extract_dir, target.archive).await;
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
            return Err(BinaryError::External(last_err.unwrap_or_else(|| {
                format!("all download sources failed for '{}'", spec.id)
            })));
        }
    }

    copy_binary_to_workspace(&cached_bin, workspace_root, &exe, gitignore_entries)?;
    Ok(resolve_binary_status(workspace_root, Some(data_dir), spec))
}

pub fn remove_workspace_binary(
    workspace_root: &Path,
    data_dir: Option<&Path>,
    allowed_ids: &[&str],
    binary_id: &str,
) -> Result<(WorkspaceBinaryStatus, bool), BinaryError> {
    let spec = find_binary_spec_in(binary_id, allowed_ids)
        .ok_or_else(|| BinaryError::InvalidInput(format!("unsupported binary '{binary_id}'")))?;
    let exe = executable_name(spec.executable);
    let target = workspace_bin_dir(workspace_root).join(&exe);
    let removed = if target.is_file() {
        fs::remove_file(&target)?;
        true
    } else {
        false
    };
    Ok((
        resolve_binary_status(workspace_root, data_dir, spec),
        removed,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_lists_separate_ffmpeg() {
        assert!(!HUB_BINARY_IDS.contains(&"ffmpeg"));
        assert!(STUDIO_BINARY_IDS.contains(&"ffmpeg"));
        assert!(find_binary_spec_in("ffmpeg", HUB_BINARY_IDS).is_none());
        assert!(find_binary_spec_in("ffmpeg", STUDIO_BINARY_IDS).is_some());
        assert!(find_binary_spec_in("bun", HUB_BINARY_IDS).is_some());
        assert!(find_binary_spec_in("uv", HUB_BINARY_IDS).is_some());
        assert!(find_binary_spec_in("rg", HUB_BINARY_IDS).is_some());
        assert!(find_binary_spec_in("just", HUB_BINARY_IDS).is_some());
    }

    #[test]
    fn workspace_shell_env_respects_tmp_modes() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        let data = tmp.path().join("data");
        fs::create_dir_all(&ws).unwrap();
        fs::create_dir_all(&data).unwrap();

        let disabled = workspace_shell_env(&ws, Some(&data), ShellTmpMode::Disabled);
        let parts: Vec<PathBuf> = env::split_paths(disabled.get("PATH").unwrap()).collect();
        assert_eq!(parts[0], workspace_bin_dir(&ws));
        assert_eq!(parts[1], profile_cache_bin_dir(&data));
        assert!(!disabled.contains_key("TMPDIR"));
        assert!(!disabled.contains_key("TEMP"));
        assert!(!disabled.contains_key("TMP"));
        assert!(!disabled.contains_key("UV_CACHE_DIR"));
        assert!(!disabled.contains_key("BUN_INSTALL_CACHE_DIR"));

        let tmp_only = workspace_shell_env(&ws, Some(&data), ShellTmpMode::WorkspaceTmp);
        let expected_tmp = workspace_tmp_dir(&ws).to_string_lossy().to_string();
        assert_eq!(tmp_only.get("TMPDIR"), Some(&expected_tmp));
        assert_eq!(tmp_only.get("TEMP"), Some(&expected_tmp));
        assert_eq!(tmp_only.get("TMP"), Some(&expected_tmp));
        assert!(!tmp_only.contains_key("UV_CACHE_DIR"));
        assert!(!tmp_only.contains_key("BUN_INSTALL_CACHE_DIR"));

        let full = workspace_shell_env(&ws, Some(&data), ShellTmpMode::WorkspaceTmpAndCaches);
        assert_eq!(full.get("TMPDIR"), Some(&expected_tmp));
        assert_eq!(
            full.get("UV_CACHE_DIR"),
            Some(
                &workspace_tmp_dir(&ws)
                    .join("uv-cache")
                    .to_string_lossy()
                    .to_string()
            )
        );
        assert_eq!(
            full.get("BUN_INSTALL_CACHE_DIR"),
            Some(
                &workspace_tmp_dir(&ws)
                    .join("bun-cache")
                    .to_string_lossy()
                    .to_string()
            )
        );
    }

    #[test]
    fn ensure_workspace_tmp_dir_creates_dir_and_updates_gitignore_once() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        fs::create_dir_all(&ws).unwrap();
        fs::write(ws.join(".gitignore"), "node_modules/\n").unwrap();

        let created = ensure_workspace_tmp_dir(&ws, &[".meerai/bin/", ".meerai/tmp/"]).unwrap();
        assert!(created.is_dir());
        let first = fs::read_to_string(ws.join(".gitignore")).unwrap();
        assert_eq!(first.matches(".meerai/bin/").count(), 1);
        assert_eq!(first.matches(".meerai/tmp/").count(), 1);

        ensure_gitignore_entries(&ws, &[".meerai/bin/", ".meerai/tmp/"]).unwrap();
        let second = fs::read_to_string(ws.join(".gitignore")).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn resolve_and_remove_binary_precedence() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        let data = tmp.path().join("data");
        fs::create_dir_all(&ws).unwrap();
        fs::create_dir_all(&data).unwrap();
        let spec = find_binary_spec("uv").unwrap();
        let exe = executable_name("uv");

        let cache_bin = profile_cache_bin_dir(&data).join(&exe);
        fs::create_dir_all(cache_bin.parent().unwrap()).unwrap();
        fs::write(&cache_bin, b"cache").unwrap();
        assert_eq!(
            resolve_binary_status(&ws, Some(&data), spec).source,
            WorkspaceBinarySource::ProfileCache
        );

        let ws_bin = workspace_bin_dir(&ws).join(&exe);
        fs::create_dir_all(ws_bin.parent().unwrap()).unwrap();
        fs::write(&ws_bin, b"ws").unwrap();
        assert_eq!(
            resolve_binary_status(&ws, Some(&data), spec).source,
            WorkspaceBinarySource::Workspace
        );

        let (after, removed) = remove_workspace_binary(&ws, Some(&data), HUB_BINARY_IDS, "uv")
            .unwrap();
        assert!(removed);
        assert_eq!(after.source, WorkspaceBinarySource::ProfileCache);
    }

    #[test]
    fn archive_entry_validation_rejects_traversal() {
        assert!(validate_binary_archive_entry_path("bun-darwin-aarch64/bun").is_ok());
        assert!(validate_binary_archive_entry_path("../evil").is_err());
        assert!(validate_binary_archive_entry_path("/etc/passwd").is_err());
        assert!(validate_binary_archive_entry_path("C:\\evil.exe").is_err());
        assert!(validate_binary_archive_entry_path("a/../../b").is_err());
    }

    #[test]
    fn resolve_command_in_path_prefers_workspace_bin() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        let data = tmp.path().join("data");
        let exe = executable_name("uv");
        let ws_bin = workspace_bin_dir(&ws).join(&exe);
        let cache_bin = profile_cache_bin_dir(&data).join(&exe);
        fs::create_dir_all(ws_bin.parent().unwrap()).unwrap();
        fs::create_dir_all(cache_bin.parent().unwrap()).unwrap();
        fs::write(&cache_bin, b"cache").unwrap();
        fs::write(&ws_bin, b"ws").unwrap();

        let path_env = build_workspace_path_env(&ws, Some(&data), None);
        assert_eq!(
            resolve_command_in_path("uv", path_env.as_deref()),
            Some(ws_bin)
        );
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
