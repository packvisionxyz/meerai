use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

pub(crate) const LEGACY_PROTOCOL_VERSION: &str = "2025-11-25";
pub(crate) const META_PROTOCOL_VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
pub(crate) const META_CLIENT_INFO_KEY: &str = "io.modelcontextprotocol/clientInfo";
pub(crate) const META_CLIENT_CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProtocolMode {
    Modern2026 { version: String },
    Legacy { version: String },
}

impl ProtocolMode {
    pub(crate) fn version(&self) -> &str {
        match self {
            Self::Modern2026 { version } | Self::Legacy { version } => version,
        }
    }

    pub(crate) fn is_modern(&self) -> bool {
        matches!(self, Self::Modern2026 { .. })
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct JsonRpcRequest<'a> {
    pub(crate) jsonrpc: &'static str,
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) params: Option<Value>,
}

#[derive(Debug, Serialize)]
pub(crate) struct JsonRpcNotification<'a> {
    pub(crate) jsonrpc: &'static str,
    pub(crate) method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) params: Option<Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct JsonRpcError {
    pub(crate) code: i64,
    pub(crate) message: String,
}

impl std::fmt::Display for JsonRpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "JSON-RPC error {}: {}", self.code, self.message)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct JsonRpcResponse {
    #[serde(default)]
    pub(crate) id: Option<Value>,
    #[serde(default)]
    pub(crate) result: Option<Value>,
    #[serde(default)]
    pub(crate) error: Option<JsonRpcError>,
}

pub(crate) fn id_matches(value: &Value, expected: u64) -> bool {
    value.as_u64() == Some(expected)
        || value
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .is_some_and(|n| n == expected)
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ListToolsResult {
    #[serde(default)]
    pub(crate) tools: Vec<RemoteTool>,
    #[serde(rename = "nextCursor", default)]
    pub(crate) next_cursor: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RemoteTool {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) description: Option<String>,
    #[serde(rename = "inputSchema", default)]
    pub(crate) input_schema: Map<String, Value>,
    #[serde(default)]
    pub(crate) annotations: Option<ToolAnnotations>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ToolAnnotations {
    #[serde(rename = "readOnlyHint", default)]
    pub(crate) read_only_hint: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CallToolResult {
    pub content: Vec<ContentBlock>,
    pub structured_content: Option<Value>,
    pub is_error: Option<bool>,
}

impl<'de> Deserialize<'de> for CallToolResult {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Wire {
            #[serde(default)]
            content: Vec<ContentBlock>,
            #[serde(rename = "structuredContent", default)]
            structured_content: Option<Value>,
            #[serde(rename = "isError", default)]
            is_error: Option<bool>,
        }
        let wire = Wire::deserialize(deserializer)?;
        Ok(Self {
            content: wire.content,
            structured_content: wire.structured_content,
            is_error: wire.is_error,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContentBlock {
    Text { text: String },
    Image { mime_type: String },
    Audio { mime_type: String },
    Resource { uri: String },
    ResourceLink { uri: String },
    Unsupported,
}

impl<'de> Deserialize<'de> for ContentBlock {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let kind = value.get("type").and_then(Value::as_str);
        Ok(match kind {
            Some("text") => Self::Text {
                text: value
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            },
            Some("image") => Self::Image {
                mime_type: value
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .unwrap_or("application/octet-stream")
                    .to_string(),
            },
            Some("audio") => Self::Audio {
                mime_type: value
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .unwrap_or("application/octet-stream")
                    .to_string(),
            },
            Some("resource") => {
                let uri = value
                    .get("resource")
                    .and_then(|res| res.get("uri"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                Self::Resource {
                    uri: uri.to_string(),
                }
            }
            Some("resource_link") => Self::ResourceLink {
                uri: value
                    .get("uri")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
            },
            _ => Self::Unsupported,
        })
    }
}
