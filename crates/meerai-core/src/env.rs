use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MEERAI_USER_AGENT: &str = concat!("meerai/", env!("CARGO_PKG_VERSION"));

pub fn is_opencode_provider(provider_id: Option<&str>, model_spec: Option<&str>) -> bool {
    let matches_opencode = |raw: &str| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "opencode" | "opencode-go" | "opencode_go"
        )
    };
    if let Some(provider_id) = provider_id.map(str::trim).filter(|id| !id.is_empty()) {
        return matches_opencode(provider_id);
    }
    model_spec
        .and_then(|spec| spec.split_once("::"))
        .is_some_and(|(ns, _)| matches_opencode(ns))
}

pub fn session_headers(
    provider_id: Option<&str>,
    model_spec: Option<&str>,
    session_id: &str,
) -> genai::Headers {
    let mut headers = vec![
        ("x-session-id", session_id),
        ("user-agent", MEERAI_USER_AGENT),
    ];
    if is_opencode_provider(provider_id, model_spec) {
        headers.push(("x-opencode-session", session_id));
    }
    genai::Headers::from(headers)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn header_value<'a>(headers: &'a genai::Headers, key: &str) -> Option<&'a str> {
        headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn is_opencode_provider_matches_opencode_and_opencode_go_only() {
        assert!(is_opencode_provider(
            Some("opencode"),
            Some("openai::gpt-5")
        ));
        assert!(is_opencode_provider(Some("opencode-go"), None));
        assert!(is_opencode_provider(Some("OpenCode_Go"), None));
        assert!(is_opencode_provider(None, Some("opencode::gpt-5")));
        assert!(is_opencode_provider(None, Some("opencode_go::glm-5")));

        assert!(!is_opencode_provider(Some("openai"), Some("openai::gpt-5")));
        assert!(!is_opencode_provider(Some("acme"), Some("openai::gpt-5")));
        assert!(!is_opencode_provider(None, Some("gemini::gemini-2.5-pro")));
        assert!(!is_opencode_provider(None, Some("gpt-4o-mini")));
    }

    #[test]
    fn session_headers_include_opencode_session_only_for_opencode_providers() {
        let opencode = session_headers(Some("opencode"), Some("openai::gpt-5"), "ses_abc");
        assert_eq!(header_value(&opencode, "x-session-id"), Some("ses_abc"));
        assert_eq!(
            header_value(&opencode, "x-opencode-session"),
            Some("ses_abc")
        );
        assert_eq!(
            header_value(&opencode, "user-agent"),
            Some(MEERAI_USER_AGENT)
        );

        let other = session_headers(Some("acme"), Some("openai::gpt-5"), "ses_abc");
        assert_eq!(header_value(&other, "x-session-id"), Some("ses_abc"));
        assert_eq!(header_value(&other, "x-opencode-session"), None);
        assert_eq!(header_value(&other, "user-agent"), Some(MEERAI_USER_AGENT));
    }
}
