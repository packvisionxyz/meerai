use std::path::Path;

use crate::client::McpConnection;
use crate::config::{MCP_CONFIG_FILE, McpConfig, McpServerConfig, McpTransport, read_config_file};
use crate::merge::merge_configs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerStatus {
    Disabled,
    Unsupported,
    Untrusted,
    Undeclared,
    NeedsAuth,
    Configured,
    Connected,
    Failed,
}

impl ServerStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Unsupported => "unsupported",
            Self::Untrusted => "needs trust",
            Self::Undeclared => "undeclared",
            Self::NeedsAuth => "needs auth",
            Self::Configured => "configured",
            Self::Connected => "connected",
            Self::Failed => "failed",
        }
    }

    pub fn is_connected(self) -> bool {
        self == Self::Connected
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerReport {
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub status: ServerStatus,
    pub tools: Vec<String>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpSetupReport {
    pub servers: Vec<ServerReport>,
    pub configs: Vec<McpServerConfig>,
    pub warnings: Vec<String>,
    pub project_untrusted: bool,
    pub project_config_present: bool,
}

impl McpSetupReport {
    pub fn connectable_names(&self) -> Vec<String> {
        self.servers
            .iter()
            .filter(|server| server.status == ServerStatus::Configured)
            .map(|server| server.name.clone())
            .collect()
    }

    pub fn report_mut(&mut self, name: &str) -> Option<&mut ServerReport> {
        self.servers.iter_mut().find(|server| server.name == name)
    }
}

pub fn load_user_config(config_dir: Option<&Path>) -> (McpConfig, Vec<String>) {
    let Some(dir) = config_dir else {
        return (McpConfig::default(), Vec::new());
    };
    read_optional(&dir.join(MCP_CONFIG_FILE))
}

pub fn load_project_config(
    project_root: &Path,
) -> (Option<McpConfig>, Option<String>, Vec<String>) {
    let path = project_root.join(MCP_CONFIG_FILE);
    if !path.is_file() {
        return (None, None, Vec::new());
    }
    match read_config_file(&path) {
        Ok((config, hash)) => {
            let warnings = config.warnings.clone();
            (Some(config), Some(hash), warnings)
        }
        Err(error) => (
            None,
            None,
            vec![format!("ignoring project {MCP_CONFIG_FILE}: {error}")],
        ),
    }
}

fn read_optional(path: &Path) -> (McpConfig, Vec<String>) {
    if !path.is_file() {
        return (McpConfig::default(), Vec::new());
    }
    match read_config_file(path) {
        Ok((config, _)) => {
            let warnings = config.warnings.clone();
            (config, warnings)
        }
        Err(error) => (
            McpConfig::default(),
            vec![format!("ignoring {}: {error}", path.display())],
        ),
    }
}

pub fn build_setup(
    config_dir: Option<&Path>,
    project_root: &Path,
    trusted_hash: Option<&str>,
) -> McpSetupReport {
    let (user, mut warnings) = load_user_config(config_dir);
    let (project, project_hash, project_warnings) = load_project_config(project_root);
    warnings.extend(project_warnings);

    let project_config_present = project.is_some();
    let merged = merge_configs(user, project, project_hash.as_deref(), trusted_hash);
    warnings.extend(merged.warnings.clone());

    let mut servers: Vec<ServerReport> = merged
        .config
        .servers
        .iter()
        .map(|server| report_for(server, None))
        .chain(
            merged
                .untrusted_servers
                .iter()
                .filter(|server| {
                    !merged
                        .config
                        .servers
                        .iter()
                        .any(|user| user.name == server.name)
                })
                .map(|server| report_for(server, Some(ServerStatus::Untrusted))),
        )
        .chain(
            merged
                .undeclared_servers
                .iter()
                .map(|server| report_for(server, Some(ServerStatus::Undeclared))),
        )
        .collect();
    servers.sort_by(|left, right| left.name.cmp(&right.name));

    McpSetupReport {
        configs: merged.config.servers.clone(),
        servers,
        warnings,
        project_untrusted: merged.project_untrusted,
        project_config_present,
    }
}

pub fn build_hub_workspace_setup(
    workspace_root: &Path,
    trusted_hash: Option<&str>,
) -> McpSetupReport {
    let (config, hash, warnings, _sources) =
        crate::workspace_config::load_workspace_only_config(workspace_root);
    let project_config_present = hash.is_some();
    let project_untrusted = hash
        .as_deref()
        .is_some_and(|digest| trusted_hash != Some(digest));
    let rejected = project_untrusted.then_some(ServerStatus::Untrusted);
    let mut servers: Vec<ServerReport> = config
        .servers
        .iter()
        .map(|server| report_for(server, rejected))
        .collect();
    servers.sort_by(|left, right| left.name.cmp(&right.name));
    McpSetupReport {
        configs: if project_untrusted {
            Vec::new()
        } else {
            config.servers
        },
        servers,
        warnings,
        project_untrusted,
        project_config_present,
    }
}

fn report_for(server: &McpServerConfig, rejected: Option<ServerStatus>) -> ServerReport {
    let (status, detail) = if let Some(status) = rejected {
        let detail = match status {
            ServerStatus::Undeclared => format!(
                "declare it in your own {MCP_CONFIG_FILE}: a project file cannot add a server"
            ),
            ServerStatus::Untrusted => {
                "trust workspace MCP in Hub Workspace Settings or run /mcp trust".to_string()
            }
            _ => "run /mcp trust".to_string(),
        };
        (status, Some(detail))
    } else if !server.enabled {
        (ServerStatus::Disabled, None)
    } else if matches!(server.transport, McpTransport::Unsupported { .. }) {
        let detail = if server.kind() == "sse" {
            "legacy 'sse' transport is deprecated and unsupported; use Streamable HTTP ('http')"
                .to_string()
        } else {
            format!("transport '{}' is not supported", server.kind())
        };
        (ServerStatus::Unsupported, Some(detail))
    } else {
        (ServerStatus::Configured, None)
    };

    ServerReport {
        name: server.name.clone(),
        kind: server.kind().to_string(),
        enabled: server.enabled,
        status,
        tools: Vec::new(),
        detail,
    }
}

pub fn apply_connection(report: &mut ServerReport, connection: &McpConnection) {
    report.status = ServerStatus::Connected;
    report.tools = connection
        .tools()
        .iter()
        .map(|tool| tool.runtime_name())
        .collect();
    report.detail = if connection.warnings().is_empty() {
        None
    } else {
        Some(crate::registry::sanitize_diagnostic(
            &connection.warnings().join("; "),
        ))
    };
}

pub fn mark_failed(report: &mut ServerReport, error: &str) {
    report.status = ServerStatus::Failed;
    report.tools.clear();
    report.detail = Some(crate::registry::sanitize_diagnostic(error));
}

pub fn mark_needs_auth(report: &mut ServerReport, detail: &str) {
    report.status = ServerStatus::NeedsAuth;
    report.tools.clear();
    report.detail = Some(crate::registry::sanitize_diagnostic(detail));
}

pub fn ready_servers(config: &McpConfig) -> Vec<&McpServerConfig> {
    config.connectable().collect()
}

pub fn read_only_servers(config: &McpConfig) -> Vec<&McpServerConfig> {
    config
        .connectable()
        .filter(|server| server.read_only)
        .collect()
}
