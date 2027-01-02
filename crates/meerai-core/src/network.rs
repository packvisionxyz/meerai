use std::net::IpAddr;

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

const MAX_PATTERN_CHARS: usize = 512;
const MAX_ALLOWLIST_PATTERNS: usize = 128;
const REGEX_SIZE_LIMIT_BYTES: usize = 64 * 1024;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum NetworkAccessMode {
    #[default]
    Deny,
    Allowlist,
    AllowAll,
}

impl NetworkAccessMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deny => "deny",
            Self::Allowlist => "allowlist",
            Self::AllowAll => "allow_all",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "deny" | "off" | "disabled" => Ok(Self::Deny),
            "allowlist" | "allow_list" => Ok(Self::Allowlist),
            "allow_all" | "allowall" | "allow" | "all" => Ok(Self::AllowAll),
            other => Err(format!("invalid network access mode: {other}")),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NetworkPolicy {
    #[default]
    Deny,
    AllowAll,
    AllowHosts {
        allow_groups: Vec<Vec<String>>,
    },
}

impl NetworkPolicy {
    pub fn allow_hosts(patterns: Vec<String>) -> Self {
        Self::AllowHosts {
            allow_groups: vec![patterns],
        }
    }

    pub fn from_mode_and_allowlist(mode: NetworkAccessMode, allowlist: &[String]) -> Self {
        match mode {
            NetworkAccessMode::Deny => Self::Deny,
            NetworkAccessMode::AllowAll => Self::AllowAll,
            NetworkAccessMode::Allowlist => Self::allow_hosts(allowlist.to_vec()),
        }
    }

    pub fn narrow(&self, tighter: &Self) -> Self {
        match (self, tighter) {
            (Self::Deny, _) | (_, Self::Deny) => Self::Deny,
            (Self::AllowAll, other) | (other, Self::AllowAll) => other.clone(),
            (
                Self::AllowHosts { allow_groups: left },
                Self::AllowHosts {
                    allow_groups: right,
                },
            ) => {
                let mut combined = Vec::with_capacity(left.len() + right.len());
                combined.extend(left.iter().cloned());
                combined.extend(right.iter().cloned());
                Self::AllowHosts {
                    allow_groups: combined,
                }
            }
        }
    }

    pub fn is_denied(&self) -> bool {
        matches!(self, Self::Deny)
    }

    pub fn is_unrestricted(&self) -> bool {
        matches!(self, Self::AllowAll)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredNetworkPolicy {
    #[serde(default)]
    pub mode: NetworkAccessMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowlist: Vec<String>,
}

impl StoredNetworkPolicy {
    pub fn deny() -> Self {
        Self {
            mode: NetworkAccessMode::Deny,
            allowlist: Vec::new(),
        }
    }

    pub fn allow_all() -> Self {
        Self {
            mode: NetworkAccessMode::AllowAll,
            allowlist: Vec::new(),
        }
    }

    pub fn allowlist(allowlist: Vec<String>) -> Self {
        Self {
            mode: NetworkAccessMode::Allowlist,
            allowlist,
        }
    }

    pub fn default_trusted() -> Self {
        Self::allowlist(default_trusted_network_allowlist())
    }

    pub fn to_network_policy(&self) -> NetworkPolicy {
        NetworkPolicy::from_mode_and_allowlist(self.mode, &self.allowlist)
    }

    pub fn add_host_pattern(&mut self, pattern: String) {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.mode == NetworkAccessMode::Deny {
            self.mode = NetworkAccessMode::Allowlist;
        }
        if !self.allowlist.iter().any(|existing| existing == trimmed) {
            self.allowlist.push(trimmed.to_string());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrustedNetworkPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub patterns: &'static [&'static str],
}

pub const TRUSTED_NETWORK_PRESETS: &[TrustedNetworkPreset] = &[
    TrustedNetworkPreset {
        id: "npm",
        label: "npm",
        patterns: &[r"^registry\.npmjs\.org$"],
    },
    TrustedNetworkPreset {
        id: "pypi",
        label: "PyPI",
        patterns: &[r"^pypi\.org$", r"^files\.pythonhosted\.org$"],
    },
    TrustedNetworkPreset {
        id: "github",
        label: "GitHub",
        patterns: &[
            r"^github\.com$",
            r"^api\.github\.com$",
            r"^raw\.githubusercontent\.com$",
            r"^objects\.githubusercontent\.com$",
            r"^codeload\.github\.com$",
        ],
    },
    TrustedNetworkPreset {
        id: "crates",
        label: "crates.io",
        patterns: &[
            r"^crates\.io$",
            r"^index\.crates\.io$",
            r"^static\.crates\.io$",
        ],
    },
    TrustedNetworkPreset {
        id: "pub_dev",
        label: "pub.dev",
        patterns: &[r"^pub\.dev$", r"^storage\.googleapis\.com$"],
    },
    TrustedNetworkPreset {
        id: "golang",
        label: "Go Modules",
        patterns: &[r"^proxy\.golang\.org$", r"^sum\.golang\.org$"],
    },
    TrustedNetworkPreset {
        id: "js_cdns",
        label: "JS CDNs",
        patterns: &[
            r"^cdn\.jsdelivr\.net$",
            r"^unpkg\.com$",
            r"^esm\.sh$",
            r"^cdnjs\.cloudflare\.com$",
        ],
    },
    TrustedNetworkPreset {
        id: "huggingface",
        label: "Hugging Face",
        patterns: &[
            r"^huggingface\.co$",
            r"^cdn-lfs\.huggingface\.co$",
            r"^cdn-lfs-us-1\.huggingface\.co$",
        ],
    },
    TrustedNetworkPreset {
        id: "docker",
        label: "Docker Hub",
        patterns: &[
            r"^registry-1\.docker\.io$",
            r"^auth\.docker\.io$",
            r"^production\.cloudflare\.docker\.com$",
        ],
    },
    TrustedNetworkPreset {
        id: "docs",
        label: "Docs & MDN",
        patterns: &[r"^developer\.mozilla\.org$", r"^docs\.rs$"],
    },
    TrustedNetworkPreset {
        id: "google_fonts",
        label: "Google Fonts",
        patterns: &[
            r"^fonts\.google\.com$",
            r"^fonts\.googleapis\.com$",
            r"^fonts\.gstatic\.com$",
        ],
    },
    TrustedNetworkPreset {
        id: "gitlab",
        label: "GitLab",
        patterns: &[r"^gitlab\.com$"],
    },
    TrustedNetworkPreset {
        id: "maven",
        label: "Maven",
        patterns: &[r"^repo1\.maven\.org$"],
    },
    TrustedNetworkPreset {
        id: "nuget",
        label: "NuGet",
        patterns: &[r"^api\.nuget\.org$"],
    },
    TrustedNetworkPreset {
        id: "rubygems",
        label: "RubyGems",
        patterns: &[r"^rubygems\.org$"],
    },
    TrustedNetworkPreset {
        id: "cloudflare",
        label: "Cloudflare",
        patterns: &[r"^api\.cloudflare\.com$"],
    },
    TrustedNetworkPreset {
        id: "vercel",
        label: "Vercel",
        patterns: &[r"^api\.vercel\.com$"],
    },
    TrustedNetworkPreset {
        id: "wikimedia",
        label: "Wikimedia",
        patterns: &[r"^upload\.wikimedia\.org$", r"^en\.wikipedia\.org$"],
    },
];

pub fn default_trusted_network_allowlist() -> Vec<String> {
    let mut out = Vec::new();
    for preset in TRUSTED_NETWORK_PRESETS {
        for pattern in preset.patterns {
            if !out.iter().any(|existing: &String| existing == pattern) {
                out.push((*pattern).to_string());
            }
        }
    }
    out
}

pub fn compile_network_allowlist_pattern(raw: &str) -> Result<Regex, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("network allowlist regex cannot be empty".to_string());
    }
    if trimmed.chars().count() > MAX_PATTERN_CHARS {
        return Err(format!(
            "network allowlist regex exceeds {MAX_PATTERN_CHARS} characters"
        ));
    }
    let anchored = format!("^(?:{trimmed})$");
    RegexBuilder::new(&anchored)
        .case_insensitive(true)
        .size_limit(REGEX_SIZE_LIMIT_BYTES)
        .build()
        .map_err(|err| format!("invalid network allowlist regex '{trimmed}': {err}"))
}

pub fn normalize_network_allowlist_entry(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("network allowlist entry cannot be empty".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    let is_url_or_wildcard =
        lower.starts_with("https://") || lower.starts_with("http://") || trimmed.starts_with("*.");
    let has_regex_meta = trimmed.contains([
        '^', '$', '\\', '[', ']', '(', ')', '+', '?', '{', '}', '|', '*',
    ]);
    if is_url_or_wildcard || !has_regex_meta {
        host_target_to_allowlist_pattern(trimmed)
    } else {
        let _ = compile_network_allowlist_pattern(trimmed)?;
        Ok(trimmed.to_string())
    }
}

pub fn validate_network_allowlist(patterns: &[String]) -> Result<Vec<String>, String> {
    let mut normalized = Vec::new();
    for raw in patterns {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let entry = normalize_network_allowlist_entry(trimmed)?;
        if !normalized.iter().any(|existing| existing == &entry) {
            normalized.push(entry);
        }
    }
    if normalized.len() > MAX_ALLOWLIST_PATTERNS {
        return Err(format!(
            "network allowlist exceeds {MAX_ALLOWLIST_PATTERNS} patterns"
        ));
    }
    Ok(normalized)
}

pub fn normalize_network_host(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&trimmed);
    unbracketed.trim_end_matches('.').to_string()
}

pub fn is_local_hostname(host: &str) -> bool {
    let norm = normalize_network_host(host);
    norm == "localhost" || norm.ends_with(".localhost") || norm.ends_with(".local")
}

fn split_target_port(raw: &str) -> Result<(&str, Option<u16>), String> {
    if let Some((host, port_raw)) = raw.rsplit_once(':')
        && !host.contains(':')
    {
        let port = port_raw
            .parse::<u16>()
            .ok()
            .filter(|port| *port > 0)
            .ok_or_else(|| format!("invalid network port: {port_raw}"))?;
        return Ok((host, Some(port)));
    }
    if raw.contains(':') {
        return Err("invalid network target host".to_string());
    }
    Ok((raw, None))
}

fn is_valid_host_labels(host: &str) -> bool {
    if host.is_empty() || host.contains("..") {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    labels.iter().all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

pub fn normalize_network_host_target(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("network target host cannot be empty".to_string());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("network target host cannot contain whitespace".to_string());
    }
    let lower_trimmed = trimmed.to_ascii_lowercase();
    let without_scheme = if lower_trimmed.starts_with("https://") {
        &trimmed["https://".len()..]
    } else if lower_trimmed.starts_with("http://") {
        &trimmed["http://".len()..]
    } else {
        trimmed
    };
    let authority = without_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("network target cannot contain userinfo".to_string());
    }
    let (raw_host, port) = split_target_port(authority)?;
    let lower = raw_host.to_ascii_lowercase();
    let trimmed_dot = lower.trim_end_matches('.');
    if trimmed_dot.is_empty() {
        return Err("network target host cannot be empty".to_string());
    }
    if trimmed_dot == "*" || trimmed_dot == "*.*" {
        return Err("wildcard '*' is too broad; specify a domain like *.example.com".to_string());
    }
    let normalized_host = if let Some(suffix) = trimmed_dot.strip_prefix("*.") {
        if suffix.contains('*') || !is_valid_host_labels(suffix) || is_local_hostname(suffix) {
            return Err(format!("invalid wildcard network target: {raw}"));
        }
        if suffix.parse::<IpAddr>().is_ok() {
            return Err("IP literals cannot be used as network targets".to_string());
        }
        format!("*.{suffix}")
    } else {
        if trimmed_dot.contains('*') {
            return Err(format!(
                "invalid wildcard placement in network target: {raw}"
            ));
        }
        let unbracketed = trimmed_dot
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(trimmed_dot);
        if unbracketed.parse::<IpAddr>().is_ok() {
            return Err("IP literals cannot be used as network targets".to_string());
        }
        if !is_valid_host_labels(unbracketed) || is_local_hostname(unbracketed) {
            return Err(format!("invalid or local network target: {raw}"));
        }
        unbracketed.to_string()
    };
    Ok(match port {
        Some(port) => format!("{normalized_host}:{port}"),
        None => normalized_host,
    })
}

const SHARED_PUBLIC_SUFFIXES: &[&str] = &[
    "co.uk",
    "org.uk",
    "ac.uk",
    "gov.uk",
    "com.au",
    "net.au",
    "org.au",
    "co.jp",
    "ne.jp",
    "or.jp",
    "co.kr",
    "com.br",
    "com.cn",
    "com.sg",
    "com.tw",
    "com.hk",
    "co.nz",
    "co.in",
    "github.io",
    "githubusercontent.com",
    "googleapis.com",
    "appspot.com",
    "cloudfunctions.net",
    "cloudfront.net",
    "amazonaws.com",
    "azurewebsites.net",
    "vercel.app",
    "netlify.app",
    "pages.dev",
    "workers.dev",
    "herokuapp.com",
    "fly.dev",
    "onrender.com",
    "firebaseapp.com",
    "web.app",
    "r2.dev",
    "s3.amazonaws.com",
];

pub fn suggest_network_url_pattern(raw: &str) -> Result<String, String> {
    let normalized = normalize_network_host_target(raw)?;
    let (host, port) = split_target_port(&normalized)?;
    if host.starts_with("*.") {
        return Ok(normalized);
    }
    let port_suffix = port.map(|p| format!(":{p}")).unwrap_or_default();
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() >= 3 {
        let parent = &host[labels[0].len() + 1..];
        if !SHARED_PUBLIC_SUFFIXES.contains(&parent) {
            return Ok(format!("*.{parent}{port_suffix}"));
        }
    }
    Ok(format!("{host}{port_suffix}"))
}

pub fn host_target_to_allowlist_pattern(target: &str) -> Result<String, String> {
    let normalized = normalize_network_host_target(target)?;
    let (host, port) = split_target_port(&normalized)?;
    let port_suffix = port.map(|p| format!(":{p}")).unwrap_or_default();
    let pattern = if let Some(suffix) = host.strip_prefix("*.") {
        let escaped = regex::escape(suffix);
        format!(r"^(?:[^.]+\.)+{escaped}{port_suffix}$")
    } else {
        let escaped = regex::escape(host);
        format!(r"^{escaped}{port_suffix}$")
    };
    let _ = compile_network_allowlist_pattern(&pattern)?;
    Ok(pattern)
}

pub fn network_allowlist_covers_target(allowlist: &[String], target: &str) -> bool {
    let Ok(normalized) = normalize_network_host_target(target) else {
        return false;
    };
    if let Ok(exact_pattern) = host_target_to_allowlist_pattern(&normalized)
        && allowlist
            .iter()
            .any(|pat| pat.trim().eq_ignore_ascii_case(&exact_pattern))
    {
        return true;
    }
    let Ok(compiled) = CompiledNetworkAllowlist::compile(&[allowlist.to_vec()]) else {
        return false;
    };
    let Ok((host, port_opt)) = split_target_port(&normalized) else {
        return false;
    };
    let port = port_opt.unwrap_or(443);
    if let Some(suffix) = host.strip_prefix("*.") {
        compiled.is_allowed(&format!("sub.{suffix}"), port)
            && compiled.is_allowed(&format!("a.b.{suffix}"), port)
    } else {
        compiled.is_allowed(host, port)
    }
}

#[derive(Clone, Debug, Default)]
pub struct CompiledNetworkAllowlist {
    groups: Vec<Vec<Regex>>,
}

impl CompiledNetworkAllowlist {
    pub fn compile(allow_groups: &[Vec<String>]) -> Result<Self, String> {
        let mut groups = Vec::with_capacity(allow_groups.len());
        for group in allow_groups {
            let mut compiled = Vec::with_capacity(group.len());
            for pattern in group {
                let trimmed = pattern.trim();
                if trimmed.is_empty() {
                    continue;
                }
                compiled.push(compile_network_allowlist_pattern(trimmed)?);
            }
            groups.push(compiled);
        }
        Ok(Self { groups })
    }

    pub fn is_allowed(&self, host: &str, port: u16) -> bool {
        if port == 0 || self.groups.is_empty() {
            return false;
        }
        let norm_host = normalize_network_host(host);
        if norm_host.is_empty() || is_local_hostname(&norm_host) {
            return false;
        }
        let host_with_port = format!("{norm_host}:{port}");
        self.groups.iter().all(|group| {
            !group.is_empty()
                && group
                    .iter()
                    .any(|re| re.is_match(&norm_host) || re.is_match(&host_with_port))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_anchors_patterns_and_supports_optional_port() {
        let compiled = CompiledNetworkAllowlist::compile(&[vec![
            r"^graph\.facebook\.com$".to_string(),
            r"(?:ads|api)\.example\.com:443".to_string(),
            r"sub\.domain\.org".to_string(),
        ]])
        .unwrap();

        assert!(compiled.is_allowed("graph.facebook.com", 443));
        assert!(compiled.is_allowed("GRAPH.FACEBOOK.COM.", 443));
        assert!(!compiled.is_allowed("graph.facebook.com.evil.com", 443));
        assert!(!compiled.is_allowed("evil-graph.facebook.com", 443));

        assert!(compiled.is_allowed("ads.example.com", 443));
        assert!(!compiled.is_allowed("ads.example.com", 80));

        assert!(compiled.is_allowed("sub.domain.org", 8080));
        assert!(!compiled.is_allowed("sub.domain.org.attacker.net", 8080));
        assert!(!compiled.is_allowed("localhost", 443));
    }

    #[test]
    fn empty_groups_fail_closed() {
        let empty = CompiledNetworkAllowlist::compile(&[]).unwrap();
        assert!(!empty.is_allowed("graph.facebook.com", 443));

        let empty_group = CompiledNetworkAllowlist::compile(&[Vec::new()]).unwrap();
        assert!(!empty_group.is_allowed("graph.facebook.com", 443));
    }

    #[test]
    fn narrow_intersects_allow_groups_and_never_widens() {
        let user = NetworkPolicy::allow_hosts(vec![r".*\.facebook\.com".to_string()]);
        let project = NetworkPolicy::allow_hosts(vec![r"^graph\.facebook\.com$".to_string()]);
        let narrowed = user.narrow(&project);
        let NetworkPolicy::AllowHosts { allow_groups } = narrowed else {
            panic!("expected AllowHosts");
        };
        let compiled = CompiledNetworkAllowlist::compile(&allow_groups).unwrap();
        assert!(compiled.is_allowed("graph.facebook.com", 443));
        assert!(!compiled.is_allowed("ads.facebook.com", 443));

        assert_eq!(user.narrow(&NetworkPolicy::Deny), NetworkPolicy::Deny);
        assert_eq!(
            NetworkPolicy::Deny.narrow(&NetworkPolicy::AllowAll),
            NetworkPolicy::Deny
        );
    }

    #[test]
    fn validate_network_allowlist_rejects_invalid_regex_and_dedups() {
        assert!(validate_network_allowlist(&["[unclosed".to_string()]).is_err());
        assert!(validate_network_allowlist(&["http://localhost:8080".to_string()]).is_err());
        assert!(validate_network_allowlist(&["http://127.0.0.1".to_string()]).is_err());
        let valid = validate_network_allowlist(&[
            "  ^graph\\.facebook\\.com$ ".to_string(),
            "".to_string(),
            "^graph\\.facebook\\.com$".to_string(),
            "https://fonts.google.com/specimen/Inter".to_string(),
            "https://fonts.googleapis.com/css2?family=Inter:wght@400,700".to_string(),
            "api.example.com".to_string(),
            "*.example.org".to_string(),
        ])
        .unwrap();
        assert_eq!(
            valid,
            vec![
                r"^graph\.facebook\.com$",
                r"^fonts\.google\.com$",
                r"^fonts\.googleapis\.com$",
                r"^api\.example\.com$",
                r"^(?:[^.]+\.)+example\.org$",
            ]
        );
    }

    #[test]
    fn normalizes_targets_converts_patterns_and_checks_coverage() {
        assert_eq!(
            normalize_network_host_target("https://Graph.Facebook.com/v20.0/me?a=1").unwrap(),
            "graph.facebook.com"
        );
        assert_eq!(
            normalize_network_host_target("*.facebook.com:443").unwrap(),
            "*.facebook.com:443"
        );
        assert!(normalize_network_host_target("*").is_err());
        assert!(normalize_network_host_target("*.com").is_err());
        assert!(normalize_network_host_target("localhost").is_err());
        assert!(normalize_network_host_target("127.0.0.1").is_err());
        assert!(normalize_network_host_target("192.168.1.1:443").is_err());

        let exact = host_target_to_allowlist_pattern("graph.facebook.com").unwrap();
        assert_eq!(exact, r"^graph\.facebook\.com$");
        let wild = host_target_to_allowlist_pattern("*.facebook.com").unwrap();
        assert_eq!(wild, r"^(?:[^.]+\.)+facebook\.com$");

        assert!(network_allowlist_covers_target(
            std::slice::from_ref(&wild),
            "graph.facebook.com"
        ));
        assert!(network_allowlist_covers_target(
            std::slice::from_ref(&wild),
            "*.facebook.com"
        ));
        assert!(!network_allowlist_covers_target(&[exact], "*.facebook.com"));
        assert!(!network_allowlist_covers_target(
            &[wild],
            "evilfacebook.com"
        ));
    }

    #[test]
    fn default_trusted_allowlist_validates_and_matches_expected_hosts() {
        let allowlist = default_trusted_network_allowlist();
        let validated = validate_network_allowlist(&allowlist).unwrap();
        assert_eq!(validated, allowlist);
        let compiled = CompiledNetworkAllowlist::compile(&[allowlist]).unwrap();
        assert!(compiled.is_allowed("registry.npmjs.org", 443));
        assert!(compiled.is_allowed("github.com", 443));
        assert!(compiled.is_allowed("crates.io", 443));
        assert!(compiled.is_allowed("huggingface.co", 443));
        assert!(compiled.is_allowed("fonts.google.com", 443));
        assert!(compiled.is_allowed("fonts.googleapis.com", 443));
        assert!(compiled.is_allowed("fonts.gstatic.com", 443));
        assert!(!compiled.is_allowed("evil.example.com", 443));
    }

    #[test]
    fn suggest_network_url_pattern_prefers_wildcard_domain_over_full_url() {
        assert_eq!(
            suggest_network_url_pattern("https://cdn.example.com/v1/font.ttf").unwrap(),
            "*.example.com"
        );
        assert_eq!(
            suggest_network_url_pattern("https://fonts.gstatic.com/s/noto.ttf").unwrap(),
            "*.gstatic.com"
        );
        assert_eq!(
            suggest_network_url_pattern("https://fonts.googleapis.com/css2?family=Inter").unwrap(),
            "fonts.googleapis.com"
        );
        assert_eq!(
            suggest_network_url_pattern("https://my-app.vercel.app/api").unwrap(),
            "my-app.vercel.app"
        );
        assert_eq!(
            suggest_network_url_pattern("https://example.com/path?a=1").unwrap(),
            "example.com"
        );
        assert_eq!(
            suggest_network_url_pattern("*.example.org:8443").unwrap(),
            "*.example.org:8443"
        );
    }
}
