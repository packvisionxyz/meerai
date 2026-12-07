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

pub fn validate_network_allowlist(patterns: &[String]) -> Result<Vec<String>, String> {
    let mut normalized = Vec::new();
    for raw in patterns {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let _ = compile_network_allowlist_pattern(trimmed)?;
        if !normalized.iter().any(|existing| existing == trimmed) {
            normalized.push(trimmed.to_string());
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
        let valid = validate_network_allowlist(&[
            "  ^graph\\.facebook\\.com$ ".to_string(),
            "".to_string(),
            "^graph\\.facebook\\.com$".to_string(),
        ])
        .unwrap();
        assert_eq!(valid, vec![r"^graph\.facebook\.com$"]);
    }
}
