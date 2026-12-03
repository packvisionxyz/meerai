use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::{
    MCP_CONFIG_FILE, McpAuthConfig, McpConfig, McpServerConfig, McpTransport, ToolFilter,
    WORKSPACE_MCP_CONFIG_FILE, content_hash, read_config_file, validate_server_name,
};
use crate::error::{McpError, McpResult};

pub fn workspace_mcp_path(workspace: &Path) -> PathBuf {
    workspace.join(WORKSPACE_MCP_CONFIG_FILE)
}

pub fn mcp_vault_key(canonical_workspace: &str, server_name: &str) -> String {
    let digest = Sha256::digest(canonical_workspace.as_bytes());
    let mut prefix = String::with_capacity(16);
    for byte in &digest[..8] {
        use std::fmt::Write;
        let _ = write!(prefix, "{byte:02x}");
    }
    format!("hub:mcp:{prefix}:{server_name}")
}

pub fn load_workspace_only_config(
    workspace: &Path,
) -> (
    McpConfig,
    Option<String>,
    Vec<String>,
    BTreeMap<String, &'static str>,
) {
    let mut warnings = Vec::new();
    let mut merged = McpConfig::default();
    let mut sources: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut hash_inputs = Vec::new();

    let meerai_path = workspace_mcp_path(workspace);
    if meerai_path.is_file() {
        match read_config_file(&meerai_path) {
            Ok((config, hash)) => {
                warnings.extend(config.warnings);
                for server in config.servers {
                    sources.insert(server.name.clone(), WORKSPACE_MCP_CONFIG_FILE);
                    merged.servers.push(server);
                }
                hash_inputs.push(hash);
            }
            Err(error) => {
                warnings.push(format!("ignoring {WORKSPACE_MCP_CONFIG_FILE}: {error}"));
            }
        }
    }

    let root_path = workspace.join(MCP_CONFIG_FILE);
    if root_path.is_file() {
        match read_config_file(&root_path) {
            Ok((config, hash)) => {
                warnings.extend(config.warnings);
                for server in config.servers {
                    if !sources.contains_key(&server.name) {
                        sources.insert(server.name.clone(), MCP_CONFIG_FILE);
                        merged.servers.push(server);
                    }
                }
                hash_inputs.push(hash);
            }
            Err(error) => {
                warnings.push(format!("ignoring {MCP_CONFIG_FILE}: {error}"));
            }
        }
    }

    merged
        .servers
        .sort_by(|left, right| left.name.cmp(&right.name));

    let combined_hash = if hash_inputs.is_empty() {
        None
    } else {
        Some(content_hash(hash_inputs.join(":").as_bytes()))
    };

    (merged, combined_hash, warnings, sources)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoredMcpFile {
    #[serde(default, rename = "mcpServers")]
    mcp_servers: BTreeMap<String, serde_json::Value>,
}

fn read_stored_file(path: &Path) -> McpResult<StoredMcpFile> {
    if !path.is_file() {
        return Ok(StoredMcpFile::default());
    }
    let bytes = fs::read(path)
        .map_err(|error| McpError::Config(format!("read {}: {error}", path.display())))?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(StoredMcpFile::default());
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| McpError::Config(format!("parse {}: {error}", path.display())))
}

fn write_stored_file(path: &Path, file: &StoredMcpFile) -> McpResult<String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| McpError::Config(format!("create {}: {error}", parent.display())))?;
    }
    let mut bytes = serde_json::to_vec_pretty(file)
        .map_err(|error| McpError::Config(format!("encode {}: {error}", path.display())))?;
    bytes.push(b'\n');
    fs::write(path, &bytes)
        .map_err(|error| McpError::Config(format!("write {}: {error}", path.display())))?;
    Ok(content_hash(&bytes))
}

#[derive(Debug, Serialize)]
struct SerializedServer {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    args: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cwd: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    env: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    headers: BTreeMap<String, String>,
    enabled: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    read_only: bool,
    timeout_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<SerializedTools>,
    #[serde(skip_serializing_if = "is_auth_none")]
    auth: McpAuthConfig,
}

#[derive(Debug, Serialize)]
struct SerializedTools {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    allow: Vec<String>,
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_auth_none(auth: &McpAuthConfig) -> bool {
    matches!(auth, McpAuthConfig::None)
}

fn encode_server(server: &McpServerConfig) -> McpResult<serde_json::Value> {
    let serialized = match &server.transport {
        McpTransport::Stdio {
            command,
            args,
            env,
            cwd,
        } => SerializedServer {
            kind: Some("stdio".to_string()),
            command: Some(command.clone()),
            args: args.clone(),
            cwd: cwd.clone(),
            env: env.clone(),
            url: None,
            headers: BTreeMap::new(),
            enabled: server.enabled,
            read_only: server.read_only,
            timeout_ms: server.timeout_ms,
            tools: server.tools.as_ref().map(|filter| SerializedTools {
                allow: match filter {
                    ToolFilter::All => Vec::new(),
                    ToolFilter::Only(list) => list.clone(),
                },
            }),
            auth: server.auth.clone(),
        },
        McpTransport::Http { url, headers } => SerializedServer {
            kind: Some("http".to_string()),
            command: None,
            args: Vec::new(),
            cwd: None,
            env: BTreeMap::new(),
            url: Some(url.clone()),
            headers: headers.clone(),
            enabled: server.enabled,
            read_only: server.read_only,
            timeout_ms: server.timeout_ms,
            tools: server.tools.as_ref().map(|filter| SerializedTools {
                allow: match filter {
                    ToolFilter::All => Vec::new(),
                    ToolFilter::Only(list) => list.clone(),
                },
            }),
            auth: server.auth.clone(),
        },
        McpTransport::Unsupported { kind } => {
            return Err(McpError::Config(format!(
                "cannot save mcp server '{}' with unsupported transport '{kind}'",
                server.name
            )));
        }
    };
    serde_json::to_value(serialized)
        .map_err(|error| McpError::Config(format!("encode server '{}': {error}", server.name)))
}

pub fn upsert_workspace_server(workspace: &Path, server: &McpServerConfig) -> McpResult<String> {
    validate_server_name(&server.name).map_err(McpError::Config)?;
    let path = workspace_mcp_path(workspace);
    let mut stored = read_stored_file(&path)?;
    let encoded = encode_server(server)?;
    stored.mcp_servers.insert(server.name.clone(), encoded);
    write_stored_file(&path, &stored)
}

pub fn set_workspace_server_enabled(
    workspace: &Path,
    name: &str,
    enabled: bool,
) -> McpResult<String> {
    let path = workspace_mcp_path(workspace);
    let mut stored = read_stored_file(&path)?;
    if let Some(entry) = stored.mcp_servers.get_mut(name) {
        let obj = entry.as_object_mut().ok_or_else(|| {
            McpError::Config(format!("mcp server '{name}' entry is not an object"))
        })?;
        obj.insert("enabled".to_string(), serde_json::Value::Bool(enabled));
        return write_stored_file(&path, &stored);
    }

    let (config, _, _, _) = load_workspace_only_config(workspace);
    let Some(mut existing) = config.server(name).cloned() else {
        return Err(McpError::Config(format!(
            "unknown workspace mcp server '{name}'"
        )));
    };
    existing.enabled = enabled;
    stored
        .mcp_servers
        .insert(name.to_string(), encode_server(&existing)?);
    write_stored_file(&path, &stored)
}

pub fn delete_workspace_server(workspace: &Path, name: &str) -> McpResult<bool> {
    let path = workspace_mcp_path(workspace);
    if !path.is_file() {
        return Ok(false);
    }
    let mut stored = read_stored_file(&path)?;
    let removed = stored.mcp_servers.remove(name).is_some();
    if removed {
        write_stored_file(&path, &stored)?;
    }
    Ok(removed)
}
