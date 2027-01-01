use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use meerai_core::env::now_millis;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::{StudioEngine, TrackedServiceRun};
use crate::error::StudioError;
use crate::game::PLAYTEST_NON_SANDBOXED_DISCLOSURE;

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_DETECTED_SERVICES: usize = 64;
const MAX_LOG_TAIL_LINES: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolchainCategory {
    Runtime,
    Build,
    Container,
    Infra,
    Codegen,
}

impl ToolchainCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Build => "build",
            Self::Container => "container",
            Self::Infra => "infra",
            Self::Codegen => "codegen",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolchainStatus {
    pub id: String,
    pub label: String,
    pub executable: String,
    pub category: ToolchainCategory,
    pub installed: bool,
    pub version: Option<String>,
    pub resolved_path: Option<String>,
    pub install_hint: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerDaemonStatus {
    pub cli_installed: bool,
    pub daemon_running: bool,
    pub server_version: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceKind {
    Compose,
    PackageScript,
    RustBinary,
    FlutterApp,
    MakeTarget,
    JustRecipe,
}

impl ServiceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compose => "compose",
            Self::PackageScript => "package_script",
            Self::RustBinary => "rust_binary",
            Self::FlutterApp => "flutter_app",
            Self::MakeTarget => "make_target",
            Self::JustRecipe => "just_recipe",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedService {
    pub id: String,
    pub label: String,
    pub kind: ServiceKind,
    pub command: String,
    pub cwd_rel: String,
    pub requires: Vec<String>,
    pub destructive: bool,
    pub blocked_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentPrereq {
    pub label: String,
    pub satisfied: bool,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioEnvironmentReport {
    pub project_id: String,
    pub root_path: String,
    pub toolchains: Vec<ToolchainStatus>,
    pub docker: DockerDaemonStatus,
    pub services: Vec<DetectedService>,
    pub prerequisites: Vec<EnvironmentPrereq>,
    pub disclosure: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioServiceLaunchSpec {
    pub id: String,
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub cwd_rel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioServiceRunStatus {
    pub id: String,
    pub label: String,
    pub run_id: String,
    pub command: String,
    pub cwd_rel: String,
    pub running: bool,
    pub exit_code: Option<i64>,
    pub started_at_ms: i64,
    pub logs: Vec<String>,
}

struct ToolchainSpec {
    id: &'static str,
    label: &'static str,
    executable: &'static str,
    version_args: &'static [&'static str],
    category: ToolchainCategory,
    install_hint: &'static str,
}

const TOOLCHAIN_SPECS: &[ToolchainSpec] = &[
    ToolchainSpec {
        id: "rustc",
        label: "Rust compiler",
        executable: "rustc",
        version_args: &["--version"],
        category: ToolchainCategory::Runtime,
        install_hint: "Install via rustup (https://rustup.rs).",
    },
    ToolchainSpec {
        id: "cargo",
        label: "Cargo",
        executable: "cargo",
        version_args: &["--version"],
        category: ToolchainCategory::Build,
        install_hint: "Install via rustup (https://rustup.rs).",
    },
    ToolchainSpec {
        id: "flutter",
        label: "Flutter SDK",
        executable: "flutter",
        version_args: &["--version"],
        category: ToolchainCategory::Runtime,
        install_hint: "Install Flutter SDK (https://docs.flutter.dev/get-started/install).",
    },
    ToolchainSpec {
        id: "dart",
        label: "Dart SDK",
        executable: "dart",
        version_args: &["--version"],
        category: ToolchainCategory::Runtime,
        install_hint: "Bundled with Flutter SDK or install Dart directly.",
    },
    ToolchainSpec {
        id: "node",
        label: "Node.js",
        executable: "node",
        version_args: &["--version"],
        category: ToolchainCategory::Runtime,
        install_hint: "Install Node.js LTS (https://nodejs.org).",
    },
    ToolchainSpec {
        id: "pnpm",
        label: "pnpm",
        executable: "pnpm",
        version_args: &["--version"],
        category: ToolchainCategory::Build,
        install_hint: "Enable via corepack enable pnpm or install pnpm globally.",
    },
    ToolchainSpec {
        id: "bun",
        label: "Bun",
        executable: "bun",
        version_args: &["--version"],
        category: ToolchainCategory::Runtime,
        install_hint: "Install via Studio curated binaries or https://bun.sh.",
    },
    ToolchainSpec {
        id: "go",
        label: "Go",
        executable: "go",
        version_args: &["version"],
        category: ToolchainCategory::Runtime,
        install_hint: "Install Go (https://go.dev/dl/).",
    },
    ToolchainSpec {
        id: "python3",
        label: "Python 3",
        executable: "python3",
        version_args: &["--version"],
        category: ToolchainCategory::Runtime,
        install_hint: "Install Python 3 or uv.",
    },
    ToolchainSpec {
        id: "uv",
        label: "uv",
        executable: "uv",
        version_args: &["--version"],
        category: ToolchainCategory::Build,
        install_hint: "Install via Studio curated binaries or https://docs.astral.sh/uv/.",
    },
    ToolchainSpec {
        id: "docker",
        label: "Docker CLI",
        executable: "docker",
        version_args: &["--version"],
        category: ToolchainCategory::Container,
        install_hint: "Install Docker Desktop, Colima, or Docker Engine.",
    },
    ToolchainSpec {
        id: "docker_compose",
        label: "Docker Compose",
        executable: "docker",
        version_args: &["compose", "version"],
        category: ToolchainCategory::Container,
        install_hint: "Install Docker Compose v2 plugin or Docker Desktop.",
    },
    ToolchainSpec {
        id: "terraform",
        label: "Terraform",
        executable: "terraform",
        version_args: &["version"],
        category: ToolchainCategory::Infra,
        install_hint: "Install Terraform (https://developer.hashicorp.com/terraform/install).",
    },
    ToolchainSpec {
        id: "buf",
        label: "Buf",
        executable: "buf",
        version_args: &["--version"],
        category: ToolchainCategory::Codegen,
        install_hint: "Install Buf CLI (https://buf.build/docs/installation).",
    },
    ToolchainSpec {
        id: "sqlc",
        label: "sqlc",
        executable: "sqlc",
        version_args: &["version"],
        category: ToolchainCategory::Codegen,
        install_hint: "Install sqlc (https://docs.sqlc.dev/en/latest/overview/install.html).",
    },
    ToolchainSpec {
        id: "cc",
        label: "C99 compiler (cc)",
        executable: "cc",
        version_args: &["--version"],
        category: ToolchainCategory::Build,
        install_hint: "macOS: xcode-select --install; Linux: install clang or build-essential; Windows: install MinGW or LLVM.",
    },
    ToolchainSpec {
        id: "emcc",
        label: "Emscripten (emcc)",
        executable: "emcc",
        version_args: &["--version"],
        category: ToolchainCategory::Build,
        install_hint: "Install Emscripten SDK (https://emscripten.org/docs/getting_started/downloads.html) or brew install emscripten.",
    },
    ToolchainSpec {
        id: "wasm_bindgen",
        label: "wasm-bindgen CLI",
        executable: "wasm-bindgen",
        version_args: &["--version"],
        category: ToolchainCategory::Codegen,
        install_hint: "Run: cargo install wasm-bindgen-cli",
    },
    ToolchainSpec {
        id: "just",
        label: "just",
        executable: "just",
        version_args: &["--version"],
        category: ToolchainCategory::Build,
        install_hint: "Install via Studio curated binaries or https://github.com/casey/just.",
    },
    ToolchainSpec {
        id: "make",
        label: "make",
        executable: "make",
        version_args: &["--version"],
        category: ToolchainCategory::Build,
        install_hint: "Install Xcode Command Line Tools or GNU make.",
    },
];

const BLOCKED_SERVICE_PATTERNS: &[(&str, &str)] = &[
    ("terraform apply", "modifies live infrastructure state"),
    ("terraform destroy", "destroys live infrastructure state"),
    ("terraform import", "mutates terraform state"),
    ("terraform state rm", "mutates terraform state"),
    ("terraform taint", "mutates terraform state"),
    ("docker compose down -v", "removes docker volumes"),
    ("docker-compose down -v", "removes docker volumes"),
    ("docker system prune", "removes docker images and volumes"),
    ("docker volume rm", "removes docker volumes"),
    ("rm -rf", "destructive recursive delete"),
    ("sudo ", "elevates host privileges"),
    ("git push", "pushes to remote git repository"),
    ("git reset --hard", "discards uncommitted git changes"),
    ("drop database", "drops database"),
    ("drop table", "drops database table"),
];

pub fn classify_service_command(command: &str) -> Option<&'static str> {
    let lower = format!(" {} ", command.to_ascii_lowercase());
    let normalized = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    for &(pattern, reason) in BLOCKED_SERVICE_PATTERNS {
        if normalized.contains(pattern.trim()) {
            return Some(reason);
        }
    }
    None
}

fn find_executable(name: &str, path_env: &str) -> Option<PathBuf> {
    for dir in std::env::split_paths(path_env) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let win = dir.join(format!("{name}.{ext}"));
                if win.is_file() {
                    return Some(win);
                }
            }
        }
    }
    None
}

fn run_probe_command_raw(
    executable: &Path,
    args: &[&str],
    path_env: &str,
) -> Result<String, String> {
    let mut cmd = Command::new(executable);
    cmd.args(args)
        .env("PATH", path_env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|err| err.to_string())?;
    let stdout_handle = child.stdout.take().map(|mut out| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = out.read_to_string(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|mut err| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = err.read_to_string(&mut buf);
            buf
        })
    });
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stdout_handle {
                    let _ = h.join();
                }
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                return Err("command timed out after 3s".to_string());
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(h) = stdout_handle {
                    let _ = h.join();
                }
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                return Err(err.to_string());
            }
        }
    };
    let stdout = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    if status.success() {
        let text = if stdout.trim().is_empty() {
            stderr.trim()
        } else {
            stdout.trim()
        };
        Ok(text.to_string())
    } else {
        let msg = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        Err(msg
            .lines()
            .next()
            .unwrap_or("command failed")
            .trim()
            .to_string())
    }
}

fn run_probe_command(executable: &Path, args: &[&str], path_env: &str) -> Result<String, String> {
    run_probe_command_raw(executable, args, path_env)
        .map(|text| text.lines().next().unwrap_or("").trim().to_string())
}

fn probe_rust_wasm32_target(path_env: &str) -> ToolchainStatus {
    let resolved = find_executable("rustup", path_env);
    let (installed, version) = match resolved.as_deref() {
        Some(bin) => {
            match run_probe_command_raw(bin, &["target", "list", "--installed"], path_env) {
                Ok(out) => {
                    let found = out
                        .lines()
                        .any(|line| line.trim() == "wasm32-unknown-unknown");
                    if found {
                        (true, Some("wasm32-unknown-unknown".to_string()))
                    } else {
                        (false, None)
                    }
                }
                Err(_) => (false, None),
            }
        }
        None => (false, None),
    };
    ToolchainStatus {
        id: "rust_wasm32".to_string(),
        label: "Rust wasm32 target".to_string(),
        executable: "rustup".to_string(),
        category: ToolchainCategory::Build,
        installed,
        version,
        resolved_path: resolved.map(|p| p.to_string_lossy().to_string()),
        install_hint: "Run: rustup target add wasm32-unknown-unknown".to_string(),
    }
}

fn probe_toolchains(path_env: &str) -> Vec<ToolchainStatus> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = TOOLCHAIN_SPECS
            .iter()
            .map(|spec| {
                scope.spawn(move || {
                    let resolved = find_executable(spec.executable, path_env);
                    let (installed, version) = match resolved.as_deref() {
                        Some(bin) => match run_probe_command(bin, spec.version_args, path_env) {
                            Ok(ver) => (
                                true,
                                if ver.is_empty() {
                                    None
                                } else {
                                    Some(truncate_chars(&ver, 120))
                                },
                            ),
                            Err(_) if spec.id == "docker_compose" => (false, None),
                            Err(_) => (true, None),
                        },
                        None => (false, None),
                    };
                    ToolchainStatus {
                        id: spec.id.to_string(),
                        label: spec.label.to_string(),
                        executable: spec.executable.to_string(),
                        category: spec.category,
                        installed,
                        version,
                        resolved_path: resolved.map(|p| p.to_string_lossy().to_string()),
                        install_hint: spec.install_hint.to_string(),
                    }
                })
            })
            .collect();
        let wasm_handle = scope.spawn(move || probe_rust_wasm32_target(path_env));
        let mut out: Vec<ToolchainStatus> =
            handles.into_iter().filter_map(|h| h.join().ok()).collect();
        if let Ok(wasm) = wasm_handle.join() {
            out.push(wasm);
        }
        out
    })
}

fn probe_docker_daemon(path_env: &str) -> DockerDaemonStatus {
    let Some(bin) = find_executable("docker", path_env) else {
        return DockerDaemonStatus {
            cli_installed: false,
            daemon_running: false,
            server_version: None,
            error: Some("docker CLI not found on PATH".to_string()),
        };
    };
    match run_probe_command(&bin, &["info", "--format", "{{.ServerVersion}}"], path_env) {
        Ok(ver) => DockerDaemonStatus {
            cli_installed: true,
            daemon_running: true,
            server_version: if ver.is_empty() {
                None
            } else {
                Some(truncate_chars(&ver, 64))
            },
            error: None,
        },
        Err(err) => DockerDaemonStatus {
            cli_installed: true,
            daemon_running: false,
            server_version: None,
            error: Some(truncate_chars(&err, 200)),
        },
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn push_service(out: &mut Vec<DetectedService>, mut svc: DetectedService) {
    if out.len() >= MAX_DETECTED_SERVICES {
        return;
    }
    if let Some(reason) = classify_service_command(&svc.command) {
        svc.destructive = true;
        svc.blocked_reason = Some(reason.to_string());
    }
    out.push(svc);
}

fn detect_compose_files(root: &Path, out: &mut Vec<DetectedService>) -> bool {
    let candidates = [
        "docker-compose.yml",
        "docker-compose.yaml",
        "compose.yml",
        "compose.yaml",
    ];
    let mut found = false;
    for name in candidates {
        if root.join(name).is_file() {
            found = true;
            push_service(
                out,
                DetectedService {
                    id: format!("compose_up_{}", sanitize_id(name)),
                    label: format!("Docker Compose up ({name})"),
                    kind: ServiceKind::Compose,
                    command: format!("docker compose -f {name} up -d"),
                    cwd_rel: ".".to_string(),
                    requires: vec!["docker".to_string(), "docker_compose".to_string()],
                    destructive: false,
                    blocked_reason: None,
                },
            );
            push_service(
                out,
                DetectedService {
                    id: format!("compose_down_{}", sanitize_id(name)),
                    label: format!("Docker Compose down ({name})"),
                    kind: ServiceKind::Compose,
                    command: format!("docker compose -f {name} down"),
                    cwd_rel: ".".to_string(),
                    requires: vec!["docker".to_string(), "docker_compose".to_string()],
                    destructive: false,
                    blocked_reason: None,
                },
            );
        }
    }
    found
}

fn package_runner(root: &Path) -> (&'static str, &'static str) {
    if root.join("pnpm-lock.yaml").is_file() {
        ("pnpm", "pnpm run")
    } else if root.join("bun.lock").is_file() || root.join("bun.lockb").is_file() {
        ("bun", "bun run")
    } else if root.join("yarn.lock").is_file() {
        ("yarn", "yarn run")
    } else {
        ("node", "npm run")
    }
}

fn detect_package_services(root: &Path, out: &mut Vec<DetectedService>) {
    let Ok(raw) = fs::read_to_string(root.join("package.json")) else {
        return;
    };
    let Ok(doc) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(scripts) = doc.get("scripts").and_then(Value::as_object) else {
        return;
    };
    let (tool, runner) = package_runner(root);
    for name in [
        "dev",
        "start",
        "preview",
        "build",
        "typecheck",
        "lint",
        "test",
    ] {
        if scripts.get(name).and_then(Value::as_str).is_some() {
            push_service(
                out,
                DetectedService {
                    id: format!("pkg_{name}"),
                    label: format!("Package script: {name}"),
                    kind: ServiceKind::PackageScript,
                    command: format!("{runner} {name}"),
                    cwd_rel: ".".to_string(),
                    requires: vec![tool.to_string()],
                    destructive: false,
                    blocked_reason: None,
                },
            );
        }
    }
}

fn parse_cargo_toml_bins(raw: &str) -> (bool, bool, Vec<String>) {
    let mut is_workspace = false;
    let mut has_default_run = false;
    let mut bins = Vec::new();
    let mut section = "";
    for raw_line in raw.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line;
            if line == "[workspace]" {
                is_workspace = true;
            }
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim().trim_matches('"').trim_matches('\'');
        if section == "[package]" && key == "default-run" && !val.is_empty() {
            has_default_run = true;
        } else if section == "[[bin]]" && key == "name" && !val.is_empty() {
            bins.push(val.to_string());
        }
    }
    (is_workspace, has_default_run, bins)
}

fn detect_rust_services(root: &Path, out: &mut Vec<DetectedService>) {
    let cargo_path = root.join("Cargo.toml");
    let Ok(raw) = fs::read_to_string(&cargo_path) else {
        return;
    };
    let (is_workspace, has_default_run, bins) = parse_cargo_toml_bins(&raw);
    if is_workspace {
        push_service(
            out,
            DetectedService {
                id: "cargo_check_ws".to_string(),
                label: "Cargo check workspace".to_string(),
                kind: ServiceKind::RustBinary,
                command: "cargo check --workspace".to_string(),
                cwd_rel: ".".to_string(),
                requires: vec!["cargo".to_string()],
                destructive: false,
                blocked_reason: None,
            },
        );
    } else if bins.len() > 1 && !has_default_run {
        for bin in bins {
            push_service(
                out,
                DetectedService {
                    id: format!("cargo_run_{}", sanitize_id(&bin)),
                    label: format!("Cargo run ({bin})"),
                    kind: ServiceKind::RustBinary,
                    command: format!("cargo run --bin {bin}"),
                    cwd_rel: ".".to_string(),
                    requires: vec!["cargo".to_string()],
                    destructive: false,
                    blocked_reason: None,
                },
            );
        }
    } else {
        push_service(
            out,
            DetectedService {
                id: "cargo_run".to_string(),
                label: "Cargo run".to_string(),
                kind: ServiceKind::RustBinary,
                command: "cargo run".to_string(),
                cwd_rel: ".".to_string(),
                requires: vec!["cargo".to_string()],
                destructive: false,
                blocked_reason: None,
            },
        );
    }
}

fn detect_flutter_services(root: &Path, out: &mut Vec<DetectedService>) {
    if root.join("pubspec.yaml").is_file() {
        push_service(
            out,
            DetectedService {
                id: "flutter_run".to_string(),
                label: "Flutter run".to_string(),
                kind: ServiceKind::FlutterApp,
                command: "flutter run".to_string(),
                cwd_rel: ".".to_string(),
                requires: vec!["flutter".to_string()],
                destructive: false,
                blocked_reason: None,
            },
        );
    }
    for sub in ["apps", "mobile", "desktop", "client"] {
        let dir = root.join(sub);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let child = entry.path();
            if child.is_dir() && child.join("pubspec.yaml").is_file() {
                let rel = format!("{sub}/{}", entry.file_name().to_string_lossy());
                push_service(
                    out,
                    DetectedService {
                        id: format!("flutter_{}", sanitize_id(&rel)),
                        label: format!("Flutter run ({rel})"),
                        kind: ServiceKind::FlutterApp,
                        command: "flutter run".to_string(),
                        cwd_rel: rel,
                        requires: vec!["flutter".to_string()],
                        destructive: false,
                        blocked_reason: None,
                    },
                );
            }
        }
    }
}

fn parse_make_target_names(raw: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.starts_with('\t') || line.starts_with(' ') || line.starts_with('#') {
            continue;
        }
        let Some((target, rest)) = line.split_once(':') else {
            continue;
        };
        if rest.starts_with('=') {
            continue;
        }
        let name = target.trim();
        if !name.is_empty() && seen.insert(name.to_string()) {
            out.push(name.to_string());
        }
    }
    out
}

fn parse_just_recipe_names(raw: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.starts_with(' ') || line.starts_with('\t') || line.starts_with('#') {
            continue;
        }
        let Some((head, _)) = line.split_once(':') else {
            continue;
        };
        let name = head.split_whitespace().next().unwrap_or("");
        if !name.is_empty() && seen.insert(name.to_string()) {
            out.push(name.to_string());
        }
    }
    out
}

fn detect_make_targets(root: &Path, out: &mut Vec<DetectedService>) {
    let Ok(raw) = fs::read_to_string(root.join("Makefile")) else {
        return;
    };
    for name in parse_make_target_names(&raw) {
        if matches!(
            name.as_str(),
            "dev"
                | "up"
                | "down"
                | "start"
                | "serve"
                | "run"
                | "preview"
                | "web"
                | "build"
                | "check"
                | "test"
        ) {
            push_service(
                out,
                DetectedService {
                    id: format!("make_{name}"),
                    label: format!("Makefile target: {name}"),
                    kind: ServiceKind::MakeTarget,
                    command: format!("make {name}"),
                    cwd_rel: ".".to_string(),
                    requires: vec!["make".to_string()],
                    destructive: false,
                    blocked_reason: None,
                },
            );
        }
    }
}

fn detect_just_recipes(root: &Path, out: &mut Vec<DetectedService>) {
    let Ok(raw) = fs::read_to_string(root.join("justfile")) else {
        return;
    };
    for name in parse_just_recipe_names(&raw) {
        if matches!(
            name.as_str(),
            "dev"
                | "up"
                | "down"
                | "start"
                | "serve"
                | "run"
                | "preview"
                | "web"
                | "build"
                | "check"
                | "test"
        ) {
            push_service(
                out,
                DetectedService {
                    id: format!("just_{name}"),
                    label: format!("just recipe: {name}"),
                    kind: ServiceKind::JustRecipe,
                    command: format!("just {name}"),
                    cwd_rel: ".".to_string(),
                    requires: vec!["just".to_string()],
                    destructive: false,
                    blocked_reason: None,
                },
            );
        }
    }
}

pub(crate) fn detect_preview_build_command(root: &Path) -> Option<String> {
    let just_recipes = fs::read_to_string(root.join("justfile"))
        .map(|raw| parse_just_recipe_names(&raw))
        .unwrap_or_default();
    if just_recipes.iter().any(|r| r == "web") {
        return Some("just web".to_string());
    }
    let make_targets = fs::read_to_string(root.join("Makefile"))
        .map(|raw| parse_make_target_names(&raw))
        .unwrap_or_default();
    if make_targets.iter().any(|t| t == "web") {
        return Some("make web".to_string());
    }
    if let Ok(raw) = fs::read_to_string(root.join("package.json"))
        && let Ok(doc) = serde_json::from_str::<Value>(&raw)
        && doc
            .get("scripts")
            .and_then(Value::as_object)
            .and_then(|s| s.get("build"))
            .and_then(Value::as_str)
            .is_some()
    {
        let (_, runner) = package_runner(root);
        return Some(format!("{runner} build"));
    }
    if just_recipes.iter().any(|r| r == "build") {
        return Some("just build".to_string());
    }
    if make_targets.iter().any(|t| t == "build") {
        return Some("make build".to_string());
    }
    None
}

fn detect_prerequisites(
    root: &Path,
    has_compose: bool,
    docker: &DockerDaemonStatus,
) -> Vec<EnvironmentPrereq> {
    let mut prereqs = Vec::new();
    if root.join(".env.example").is_file() {
        let has_env = root.join(".env").is_file();
        prereqs.push(EnvironmentPrereq {
            label: "Environment file (.env)".to_string(),
            satisfied: has_env,
            detail: if has_env {
                ".env exists (contents are not read by Studio).".to_string()
            } else {
                ".env.example exists, but .env is missing.".to_string()
            },
        });
    }
    if root.join("package.json").is_file() {
        let has_nm = root.join("node_modules").is_dir();
        prereqs.push(EnvironmentPrereq {
            label: "JS dependencies (node_modules)".to_string(),
            satisfied: has_nm,
            detail: if has_nm {
                "node_modules directory found.".to_string()
            } else {
                "node_modules missing; run pnpm/bun/npm install first.".to_string()
            },
        });
    }
    if has_compose {
        prereqs.push(EnvironmentPrereq {
            label: "Docker daemon".to_string(),
            satisfied: docker.daemon_running,
            detail: if docker.daemon_running {
                format!(
                    "Running{}",
                    docker
                        .server_version
                        .as_deref()
                        .map(|v| format!(" (v{v})"))
                        .unwrap_or_default()
                )
            } else {
                docker
                    .error
                    .clone()
                    .unwrap_or_else(|| "Docker daemon is not running.".to_string())
            },
        });
    }
    if root.join("terraform").is_dir() {
        prereqs.push(EnvironmentPrereq {
            label: "Terraform directory".to_string(),
            satisfied: true,
            detail:
                "terraform/ detected. Destructive commands (apply/destroy/import) stay manual-only."
                    .to_string(),
        });
    }
    prereqs
}

fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn resolve_safe_service_cwd(
    root: &Path,
    cwd_rel: Option<&str>,
) -> Result<(String, PathBuf), StudioError> {
    let canonical_root = fs::canonicalize(root)?;
    let trimmed = cwd_rel
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(".");
    if trimmed == "." {
        return Ok((".".to_string(), canonical_root));
    }
    let rel_path = Path::new(trimmed);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(StudioError::InvalidInput(format!(
            "invalid service cwd '{trimmed}'"
        )));
    }
    let target = fs::canonicalize(canonical_root.join(rel_path)).map_err(|err| {
        StudioError::InvalidInput(format!("service cwd '{trimmed}' does not exist: {err}"))
    })?;
    if !target.starts_with(&canonical_root) || !target.is_dir() {
        return Err(StudioError::InvalidInput(format!(
            "service cwd '{trimmed}' escapes workspace root or is not a directory"
        )));
    }
    Ok((trimmed.to_string(), target))
}

impl StudioEngine {
    pub fn probe_host_toolchains(&self) -> Vec<ToolchainStatus> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(data_dir) = self.data_dir() {
            let cache_dir = crate::binaries::studio_cache_bin_dir(data_dir);
            if cache_dir.is_dir() {
                dirs.push(cache_dir);
            }
        }
        if let Ok(existing) = std::env::var("PATH") {
            dirs.extend(std::env::split_paths(&existing));
        }
        let path_env = std::env::join_paths(dirs)
            .ok()
            .map(|p| p.to_string_lossy().to_string())
            .or_else(|| std::env::var("PATH").ok())
            .unwrap_or_default();
        probe_toolchains(&path_env)
    }

    pub fn inspect_environment(
        &self,
        project_id: &str,
    ) -> Result<StudioEnvironmentReport, StudioError> {
        let project = self.get_project(project_id)?;
        let root = fs::canonicalize(&project.root_path)?;
        let env_map = self.project_shell_env(project_id);
        let path_env = env_map
            .get("PATH")
            .cloned()
            .or_else(|| std::env::var("PATH").ok())
            .unwrap_or_default();

        let toolchains = probe_toolchains(&path_env);
        let docker = probe_docker_daemon(&path_env);
        let mut services = Vec::new();
        let has_compose = detect_compose_files(&root, &mut services);
        detect_package_services(&root, &mut services);
        detect_rust_services(&root, &mut services);
        detect_flutter_services(&root, &mut services);
        detect_make_targets(&root, &mut services);
        detect_just_recipes(&root, &mut services);
        let prerequisites = detect_prerequisites(&root, has_compose, &docker);

        Ok(StudioEnvironmentReport {
            project_id: project.id,
            root_path: root.to_string_lossy().to_string(),
            toolchains,
            docker,
            services,
            prerequisites,
            disclosure: PLAYTEST_NON_SANDBOXED_DISCLOSURE.to_string(),
        })
    }

    pub fn start_service_stack(
        &self,
        project_id: &str,
        specs: &[StudioServiceLaunchSpec],
        operator_confirmed: bool,
    ) -> Result<Vec<StudioServiceRunStatus>, StudioError> {
        let project = self.get_project(project_id)?;
        if !operator_confirmed {
            return Err(StudioError::ApprovalRequired(
                PLAYTEST_NON_SANDBOXED_DISCLOSURE.to_string(),
            ));
        }
        if specs.is_empty() {
            return Err(StudioError::InvalidInput(
                "at least one service must be selected".to_string(),
            ));
        }
        let root = Path::new(&project.root_path);
        let mut validated = Vec::with_capacity(specs.len());
        for spec in specs {
            let cmd = spec.command.trim();
            if cmd.is_empty() {
                return Err(StudioError::InvalidInput(format!(
                    "service '{}' command must not be empty",
                    spec.label
                )));
            }
            if let Some(reason) = classify_service_command(cmd) {
                return Err(StudioError::Forbidden(format!(
                    "blocked command '{}' ({reason}); run it manually in the Terminal after review",
                    spec.label
                )));
            }
            let (cwd_rel, cwd_abs) = resolve_safe_service_cwd(root, spec.cwd_rel.as_deref())?;
            validated.push((spec, cwd_rel, cwd_abs));
        }

        let mut new_entries = Vec::with_capacity(validated.len());
        for (spec, cwd_rel, cwd_abs) in validated {
            let run =
                self.spawn_playtest_in_dir(project_id, spec.command.trim(), &cwd_abs, true)?;
            new_entries.push(TrackedServiceRun {
                id: spec.id.clone(),
                label: spec.label.clone(),
                run_id: run.id,
                command: spec.command.trim().to_string(),
                cwd_rel,
                started_at_ms: now_millis() as i64,
            });
        }
        if let Ok(mut map) = self.service_runs().lock() {
            let list = map.entry(project_id.to_string()).or_default();
            for entry in new_entries {
                list.retain(|existing| existing.id != entry.id);
                list.push(entry);
            }
        }
        self.list_service_runs(project_id)
    }

    pub fn list_service_runs(
        &self,
        project_id: &str,
    ) -> Result<Vec<StudioServiceRunStatus>, StudioError> {
        let _ = self.get_project(project_id)?;
        let entries = self
            .service_runs()
            .lock()
            .map(|map| map.get(project_id).cloned().unwrap_or_default())
            .unwrap_or_default();
        let mut out = Vec::with_capacity(entries.len());
        for entry in entries {
            let mut running = false;
            let mut exit_code = None;
            let mut logs = Vec::new();
            if let Ok(procs) = self.playtest_procs().lock()
                && let Some(proc) = procs.get(&entry.run_id)
                && proc.project_id == project_id
            {
                if let Ok(mut child_guard) = proc.child.lock()
                    && let Some(child) = child_guard.as_mut()
                {
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            running = false;
                            exit_code = status.code().map(i64::from);
                        }
                        Ok(None) => running = true,
                        Err(_) => running = false,
                    }
                }
                if let Ok(buf) = proc.logs.lock() {
                    let start = buf.len().saturating_sub(MAX_LOG_TAIL_LINES);
                    logs = buf[start..].to_vec();
                }
            }
            out.push(StudioServiceRunStatus {
                id: entry.id,
                label: entry.label,
                run_id: entry.run_id,
                command: entry.command,
                cwd_rel: entry.cwd_rel,
                running,
                exit_code,
                started_at_ms: entry.started_at_ms,
                logs,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_command_guard_blocks_destructive_infra_and_shell_commands() {
        assert!(classify_service_command("terraform apply -auto-approve").is_some());
        assert!(classify_service_command("terraform   destroy").is_some());
        assert!(classify_service_command("docker compose down -v").is_some());
        assert!(classify_service_command("rm -rf /tmp/x").is_some());
        assert!(classify_service_command("sudo docker compose up -d").is_some());
        assert!(classify_service_command("docker compose -f compose.yml up -d").is_none());
        assert!(classify_service_command("pnpm run dev").is_none());
        assert!(classify_service_command("cargo check --workspace").is_none());
    }

    #[test]
    fn resolve_safe_service_cwd_rejects_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("apps/web");
        fs::create_dir_all(&sub).unwrap();
        let (rel, abs) = resolve_safe_service_cwd(dir.path(), Some("apps/web")).unwrap();
        assert_eq!(rel, "apps/web");
        assert!(abs.ends_with("apps/web"));
        assert!(resolve_safe_service_cwd(dir.path(), Some("../outside")).is_err());
        assert!(resolve_safe_service_cwd(dir.path(), Some("/etc")).is_err());
    }

    #[test]
    fn detects_multi_bin_rust_and_just_web_build() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"towers\"\n\n[[bin]]\nname = \"towers\"\npath = \"src/main.rs\"\n\n[[bin]]\nname = \"mesh_gen\"\npath = \"src/bin/mesh_gen.rs\"\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("justfile"),
            "dev:\n    cargo run --bin towers\n\nweb:\n    wasm-bindgen\n\nbuild:\n    cargo build\n",
        )
        .unwrap();
        let mut services = Vec::new();
        detect_rust_services(dir.path(), &mut services);
        detect_just_recipes(dir.path(), &mut services);
        let cmds: Vec<&str> = services.iter().map(|s| s.command.as_str()).collect();
        assert!(cmds.contains(&"cargo run --bin towers"));
        assert!(cmds.contains(&"cargo run --bin mesh_gen"));
        assert!(!cmds.contains(&"cargo run"));
        assert!(cmds.contains(&"just web"));
        assert!(cmds.contains(&"just build"));
        assert_eq!(
            detect_preview_build_command(dir.path()).as_deref(),
            Some("just web")
        );
    }
}
