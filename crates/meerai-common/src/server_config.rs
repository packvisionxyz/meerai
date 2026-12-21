use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use url::Url;

pub const SERVER_CONFIG_FILE: &str = "server.yml";
pub const DEFAULT_SERVER_PORT: u16 = 28860;

fn default_server_port() -> u16 {
    DEFAULT_SERVER_PORT
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExposureMode {
    #[default]
    LocalOnly,
    LocalTunnel,
    RemoteServer,
}

impl ExposureMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LocalOnly => "local_only",
            Self::LocalTunnel => "local_tunnel",
            Self::RemoteServer => "remote_server",
        }
    }
}

impl FromStr for ExposureMode {
    type Err = anyhow::Error;

    fn from_str(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "local_only" | "local" => Ok(Self::LocalOnly),
            "local_tunnel" | "tunnel" => Ok(Self::LocalTunnel),
            "remote_server" | "remote" => Ok(Self::RemoteServer),
            other => bail!(
                "invalid exposure mode `{other}`; expected `local_only`, `local_tunnel`, or `remote_server`"
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerAuthMode {
    #[default]
    Basic,
    SessionCookie,
    CloudflareAccess,
    CloudflareAccessOrSecret,
}

impl ServerAuthMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Basic => "basic",
            Self::SessionCookie => "session_cookie",
            Self::CloudflareAccess => "cloudflare_access",
            Self::CloudflareAccessOrSecret => "cloudflare_access_or_secret",
        }
    }

    pub fn allows_secret(self) -> bool {
        matches!(
            self,
            Self::Basic | Self::SessionCookie | Self::CloudflareAccessOrSecret
        )
    }

    pub fn requires_cloudflare_access(self) -> bool {
        matches!(
            self,
            Self::CloudflareAccess | Self::CloudflareAccessOrSecret
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PublicOrigin(String);

impl PublicOrigin {
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        let url = Url::parse(trimmed).with_context(|| format!("invalid origin `{trimmed}`"))?;
        let scheme = url.scheme();
        if scheme != "https" && scheme != "http" {
            bail!("origin `{trimmed}` must use https or http");
        }
        if !url.username().is_empty() || url.password().is_some() {
            bail!("origin `{trimmed}` must not contain userinfo");
        }
        let Some(host) = url.host_str().filter(|h| !h.is_empty()) else {
            bail!("origin `{trimmed}` must contain a host");
        };
        if !matches!(url.path(), "" | "/") || url.query().is_some() || url.fragment().is_some() {
            bail!("origin `{trimmed}` must not include a path, query, or fragment");
        }
        let host_lower = host.to_ascii_lowercase();
        let normalized = match url.port() {
            Some(port) => format!("{scheme}://{host_lower}:{port}"),
            None => format!("{scheme}://{host_lower}"),
        };
        Ok(Self(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn scheme(&self) -> &str {
        self.0.split("://").next().unwrap_or("https")
    }

    pub fn host_header(&self) -> &str {
        self.0.split("://").nth(1).unwrap_or("")
    }

    pub fn is_https(&self) -> bool {
        self.scheme() == "https"
    }

    pub fn matches_host(&self, candidate_host: &str) -> bool {
        let candidate = candidate_host.trim();
        let expected = self.host_header();
        if candidate.eq_ignore_ascii_case(expected) {
            return true;
        }
        let has_explicit_port = has_host_port(expected);
        if has_explicit_port {
            return false;
        }
        let default_port = if self.is_https() { 443 } else { 80 };
        let with_default = format!("{expected}:{default_port}");
        candidate.eq_ignore_ascii_case(&with_default)
    }
}

fn has_host_port(host_header: &str) -> bool {
    if let Some(rest) = host_header.strip_prefix('[') {
        return rest
            .split_once("]:")
            .is_some_and(|(_, port)| !port.is_empty());
    }
    host_header
        .rsplit_once(':')
        .is_some_and(|(_, port)| !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()))
}

impl Serialize for PublicOrigin {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for PublicOrigin {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudflareAccessConfig {
    pub team_domain: String,
    pub audience: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_emails: Vec<String>,
}

impl CloudflareAccessConfig {
    pub fn normalized_team_domain(&self) -> Result<String> {
        let trimmed = self.team_domain.trim();
        let stripped = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .unwrap_or(trimmed)
            .trim_end_matches('/');
        if stripped.is_empty()
            || stripped
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '/' | '@' | '?' | '#'))
        {
            bail!(
                "invalid Cloudflare Access team_domain `{}`",
                self.team_domain
            );
        }
        Ok(stripped.to_ascii_lowercase())
    }

    pub fn issuer(&self) -> Result<String> {
        Ok(format!("https://{}", self.normalized_team_domain()?))
    }

    pub fn certs_url(&self) -> Result<String> {
        Ok(format!(
            "https://{}/cdn-cgi/access/certs",
            self.normalized_team_domain()?
        ))
    }

    pub fn normalized_allowed_emails(&self) -> Result<Vec<String>> {
        let mut out = Vec::with_capacity(self.allowed_emails.len());
        for raw in &self.allowed_emails {
            let email = raw.trim().to_ascii_lowercase();
            let Some((local, domain)) = email.split_once('@') else {
                bail!("invalid Cloudflare Access allowed email `{raw}`");
            };
            if local.is_empty() || domain.is_empty() || domain.contains('@') {
                bail!("invalid Cloudflare Access allowed email `{raw}`");
            }
            out.push(email);
        }
        Ok(out)
    }

    pub fn validate(&self) -> Result<()> {
        let _ = self.normalized_team_domain()?;
        if self.audience.trim().is_empty() {
            bail!("Cloudflare Access audience must not be empty");
        }
        let _ = self.normalized_allowed_emails()?;
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerAuthConfig {
    #[serde(default)]
    pub mode: ServerAuthMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloudflare_access: Option<CloudflareAccessConfig>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuitBehavior {
    #[default]
    StopServer,
    DetachServer,
}

impl QuitBehavior {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::StopServer => "stop_server",
            Self::DetachServer => "detach_server",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_server_port")]
    pub port: u16,
    #[serde(default)]
    pub exposure: ExposureMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_addr: Option<IpAddr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_origins: Vec<PublicOrigin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cors_allowed_origins: Vec<PublicOrigin>,
    #[serde(default)]
    pub auth: ServerAuthConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_workspace: Option<PathBuf>,
    #[serde(default)]
    pub autostart_server: bool,
    #[serde(default)]
    pub launch_at_login: bool,
    #[serde(default)]
    pub quit_behavior: QuitBehavior,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_SERVER_PORT,
            exposure: ExposureMode::LocalOnly,
            bind_addr: None,
            public_origins: Vec::new(),
            cors_allowed_origins: Vec::new(),
            auth: ServerAuthConfig::default(),
            default_workspace: None,
            autostart_server: false,
            launch_at_login: false,
            quit_behavior: QuitBehavior::StopServer,
        }
    }
}

impl ServerConfig {
    pub fn effective_bind_addr(&self) -> SocketAddr {
        SocketAddr::new(
            self.bind_addr.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)),
            self.port,
        )
    }

    pub fn validate(&self) -> Result<()> {
        match self.exposure {
            ExposureMode::LocalOnly => {
                if let Some(ip) = self.bind_addr
                    && !ip.is_loopback()
                {
                    bail!("local_only exposure requires a loopback bind_addr, got {ip}");
                }
                if !self.public_origins.is_empty() {
                    bail!(
                        "public_origins requires exposure mode `local_tunnel` or `remote_server`"
                    );
                }
                if !self.cors_allowed_origins.is_empty() {
                    bail!(
                        "cors_allowed_origins requires exposure mode `local_tunnel` or `remote_server`"
                    );
                }
            }
            ExposureMode::LocalTunnel => {
                if let Some(ip) = self.bind_addr
                    && !ip.is_loopback()
                {
                    bail!("local_tunnel exposure requires a loopback bind_addr, got {ip}");
                }
                if self.public_origins.is_empty() {
                    bail!("local_tunnel exposure requires at least one https public_origin");
                }
                if let Some(bad) = self.public_origins.iter().find(|origin| !origin.is_https()) {
                    bail!(
                        "local_tunnel public_origin `{}` must use https://",
                        bad.as_str()
                    );
                }
            }
            ExposureMode::RemoteServer => {
                if self.public_origins.is_empty() {
                    bail!("remote_server exposure requires at least one https public_origin");
                }
                if let Some(bad) = self.public_origins.iter().find(|origin| !origin.is_https()) {
                    bail!(
                        "remote_server public_origin `{}` must use https://",
                        bad.as_str()
                    );
                }
            }
        }

        if let Some(bad) = self
            .cors_allowed_origins
            .iter()
            .find(|origin| !origin.is_https())
        {
            bail!(
                "cors_allowed_origins entry `{}` must use https://",
                bad.as_str()
            );
        }

        if let Some(cf) = &self.auth.cloudflare_access {
            cf.validate()?;
        }
        if self.auth.mode.requires_cloudflare_access() && self.auth.cloudflare_access.is_none() {
            bail!(
                "auth.mode `{}` requires auth.cloudflare_access to be configured",
                self.auth.mode.as_str()
            );
        }
        Ok(())
    }
}

pub fn server_config_path(config_dir: &Path) -> PathBuf {
    config_dir.join(SERVER_CONFIG_FILE)
}

pub fn load_server_config(config_dir: &Path) -> Result<Option<ServerConfig>> {
    let path = server_config_path(config_dir);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(err)
                .with_context(|| format!("failed to read server config {}", path.display()));
        }
    };
    let parsed: ServerConfig = serde_yaml::from_str(&raw)
        .with_context(|| format!("failed to parse server config {}", path.display()))?;
    parsed
        .validate()
        .with_context(|| format!("invalid server config {}", path.display()))?;
    Ok(Some(parsed))
}

pub fn save_server_config(config_dir: &Path, config: &ServerConfig) -> Result<PathBuf> {
    config.validate()?;
    fs::create_dir_all(config_dir)
        .with_context(|| format!("failed to create config dir {}", config_dir.display()))?;
    let path = server_config_path(config_dir);
    let yaml = serde_yaml::to_string(config)?;
    fs::write(&path, yaml)
        .with_context(|| format!("failed to write server config {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_origin_normalizes_and_rejects_invalid_shapes() {
        let origin = PublicOrigin::parse("HTTPS://Hub.Example.COM/").unwrap();
        assert_eq!(origin.as_str(), "https://hub.example.com");
        assert_eq!(origin.scheme(), "https");
        assert_eq!(origin.host_header(), "hub.example.com");
        assert!(origin.is_https());
        assert!(origin.matches_host("HUB.EXAMPLE.COM"));
        assert!(origin.matches_host("hub.example.com:443"));
        assert!(!origin.matches_host("hub.example.com:8443"));

        let custom_port = PublicOrigin::parse("https://hub.example.com:8443").unwrap();
        assert_eq!(custom_port.as_str(), "https://hub.example.com:8443");
        assert!(custom_port.matches_host("hub.example.com:8443"));
        assert!(!custom_port.matches_host("hub.example.com"));

        assert!(PublicOrigin::parse("ftp://hub.example.com").is_err());
        assert!(PublicOrigin::parse("https://user:pass@hub.example.com").is_err());
        assert!(PublicOrigin::parse("https://hub.example.com/subpath").is_err());
        assert!(PublicOrigin::parse("https://hub.example.com?a=1").is_err());
        assert!(PublicOrigin::parse("https://hub.example.com#frag").is_err());
    }

    #[test]
    fn exposure_mode_validation_enforces_invariants() {
        let default_cfg = ServerConfig::default();
        assert!(default_cfg.validate().is_ok());

        let bad_local = ServerConfig {
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            ..ServerConfig::default()
        };
        assert!(bad_local.validate().is_err());

        let bad_local_bind = ServerConfig {
            bind_addr: Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
            ..ServerConfig::default()
        };
        assert!(bad_local_bind.validate().is_err());

        let mut tunnel_http = ServerConfig {
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("http://hub.example.com").unwrap()],
            ..ServerConfig::default()
        };
        assert!(tunnel_http.validate().is_err());

        tunnel_http.public_origins = vec![PublicOrigin::parse("https://hub.example.com").unwrap()];
        assert!(tunnel_http.validate().is_ok());

        tunnel_http.bind_addr = Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        assert!(tunnel_http.validate().is_err());

        let remote_cfg = ServerConfig {
            exposure: ExposureMode::RemoteServer,
            bind_addr: Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            ..ServerConfig::default()
        };
        assert!(remote_cfg.validate().is_ok());

        assert!(PublicOrigin::parse("*").is_err());

        let local_cors = ServerConfig {
            cors_allowed_origins: vec![PublicOrigin::parse("https://remote.example.com").unwrap()],
            ..ServerConfig::default()
        };
        assert!(local_cors.validate().is_err());

        let tunnel_http_cors = ServerConfig {
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            cors_allowed_origins: vec![PublicOrigin::parse("http://remote.example.com").unwrap()],
            ..ServerConfig::default()
        };
        assert!(tunnel_http_cors.validate().is_err());

        let tunnel_https_cors = ServerConfig {
            exposure: ExposureMode::LocalTunnel,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            cors_allowed_origins: vec![PublicOrigin::parse("https://remote.example.com").unwrap()],
            ..ServerConfig::default()
        };
        assert!(tunnel_https_cors.validate().is_ok());
    }

    #[test]
    fn cloudflare_access_config_normalizes_domain_and_emails() {
        let cf = CloudflareAccessConfig {
            team_domain: "https://My-Team.CloudflareAccess.com/".to_string(),
            audience: "aud-tag-123".to_string(),
            allowed_emails: vec![" Alice@Example.COM ".to_string()],
        };
        assert_eq!(
            cf.normalized_team_domain().unwrap(),
            "my-team.cloudflareaccess.com"
        );
        assert_eq!(cf.issuer().unwrap(), "https://my-team.cloudflareaccess.com");
        assert_eq!(
            cf.certs_url().unwrap(),
            "https://my-team.cloudflareaccess.com/cdn-cgi/access/certs"
        );
        assert_eq!(
            cf.normalized_allowed_emails().unwrap(),
            vec!["alice@example.com".to_string()]
        );

        let bad_email = CloudflareAccessConfig {
            allowed_emails: vec!["not-an-email".to_string()],
            ..cf.clone()
        };
        assert!(bad_email.validate().is_err());

        let bad_domain = CloudflareAccessConfig {
            team_domain: "team.cloudflareaccess.com/extra".to_string(),
            ..cf
        };
        assert!(bad_domain.validate().is_err());
    }

    #[test]
    fn server_config_round_trips_yaml() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "meerai_server_config_{}_{}",
            std::process::id(),
            nanos
        ));
        assert_eq!(load_server_config(&dir).unwrap(), None);

        let cfg = ServerConfig {
            port: 29999,
            exposure: ExposureMode::LocalTunnel,
            bind_addr: None,
            public_origins: vec![PublicOrigin::parse("https://hub.example.com").unwrap()],
            cors_allowed_origins: vec![PublicOrigin::parse("https://remote.example.com").unwrap()],
            auth: ServerAuthConfig {
                mode: ServerAuthMode::CloudflareAccessOrSecret,
                username: Some("operator".to_string()),
                cloudflare_access: Some(CloudflareAccessConfig {
                    team_domain: "myteam.cloudflareaccess.com".to_string(),
                    audience: "aud-123".to_string(),
                    allowed_emails: vec!["ops@example.com".to_string()],
                }),
            },
            default_workspace: Some(PathBuf::from("/tmp/workspace")),
            autostart_server: true,
            launch_at_login: false,
            quit_behavior: QuitBehavior::DetachServer,
        };

        save_server_config(&dir, &cfg).unwrap();
        let loaded = load_server_config(&dir).unwrap().unwrap();
        assert_eq!(loaded, cfg);

        let without_quit = "port: 29999\nexposure: local_only\n";
        let parsed_default: ServerConfig = serde_yaml::from_str(without_quit).unwrap();
        assert_eq!(parsed_default.quit_behavior, QuitBehavior::StopServer);
        let _ = fs::remove_dir_all(&dir);
    }
}
