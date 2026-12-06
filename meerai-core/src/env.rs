use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MEERAI_USER_AGENT: &str = concat!("meerai/", env!("CARGO_PKG_VERSION"));

pub fn generate_opencode_session_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let millis = now_millis();
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = u64::from(std::process::id());
    format!("ses_{millis:012x}{pid:08x}{seq:08x}")
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn config_dir() -> Option<PathBuf> {
    xdg_dir("XDG_CONFIG_HOME", &[".config"])
}

pub fn data_dir() -> Option<PathBuf> {
    xdg_dir("XDG_DATA_HOME", &[".local", "share"])
}

pub fn sessions_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MEERAI_SESSION_DIR") {
        return PathBuf::from(dir);
    }
    match data_dir() {
        Some(dir) => dir.join("sessions"),
        None => PathBuf::from(".local/share/meerai/sessions"),
    }
}

pub fn display_path(path: &Path) -> String {
    let raw = path.display().to_string();
    if let Some(home) = home_dir() {
        let home = home.display().to_string();
        if raw == home {
            return "~".to_string();
        }
        if let Some(rest) = raw.strip_prefix(&home)
            && (rest.starts_with('/') || rest.starts_with('\\'))
        {
            return format!("~{rest}");
        }
    }
    raw
}

fn xdg_dir(var: &str, fallback_parts: &[&str]) -> Option<PathBuf> {
    let base = match std::env::var_os(var).filter(|value| !value.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => {
            let mut path = home_dir()?;
            for part in fallback_parts {
                path.push(part);
            }
            path
        }
    };
    Some(base.join("meerai"))
}

pub fn resolve_lexical_subpath(root: &Path, raw: &str) -> Option<PathBuf> {
    let candidate = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        root.join(raw)
    };
    let mut resolved = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !resolved.pop() {
                    return None;
                }
            }
            other => resolved.push(other.as_os_str()),
        }
    }
    resolved.starts_with(root).then_some(resolved)
}

pub fn find_binary_in_path(name: &str, path_env: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let paths = path_env?;
    for dir in std::env::split_paths(paths) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{name}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}
