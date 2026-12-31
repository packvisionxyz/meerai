use serde::{Deserialize, Serialize};

use crate::providers::ProviderInfo;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenRouterSort {
    Price,
    Throughput,
    Latency,
}

impl OpenRouterSort {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Price => "price",
            Self::Throughput => "throughput",
            Self::Latency => "latency",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenRouterConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_fallbacks: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<OpenRouterSort>,
}

fn normalize_slugs(slugs: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in slugs {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

impl OpenRouterConfig {
    pub fn is_provider(provider: &ProviderInfo) -> bool {
        provider.id == "openrouter" || provider.adapter == "open_router"
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
            && self.only.is_empty()
            && self.ignore.is_empty()
            && self.sort.is_none()
            && self.allow_fallbacks != Some(false)
    }

    pub fn normalized(self) -> Option<Self> {
        let result = Self {
            order: normalize_slugs(self.order),
            only: normalize_slugs(self.only),
            ignore: normalize_slugs(self.ignore),
            allow_fallbacks: self.allow_fallbacks,
            sort: self.sort,
        };
        (!result.is_empty()).then_some(result)
    }

    pub fn to_request_json(&self) -> Option<serde_json::Value> {
        if self.is_empty() {
            return None;
        }
        let mut map = serde_json::Map::new();
        if !self.order.is_empty() {
            map.insert(
                "order".to_string(),
                serde_json::Value::Array(
                    self.order
                        .iter()
                        .cloned()
                        .map(serde_json::Value::String)
                        .collect(),
                ),
            );
        }
        if !self.only.is_empty() {
            map.insert(
                "only".to_string(),
                serde_json::Value::Array(
                    self.only
                        .iter()
                        .cloned()
                        .map(serde_json::Value::String)
                        .collect(),
                ),
            );
        }
        if !self.ignore.is_empty() {
            map.insert(
                "ignore".to_string(),
                serde_json::Value::Array(
                    self.ignore
                        .iter()
                        .cloned()
                        .map(serde_json::Value::String)
                        .collect(),
                ),
            );
        }
        if let Some(sort) = self.sort {
            map.insert(
                "sort".to_string(),
                serde_json::Value::String(sort.as_str().to_string()),
            );
        }
        if let Some(allow) = self.allow_fallbacks {
            map.insert(
                "allow_fallbacks".to_string(),
                serde_json::Value::Bool(allow),
            );
        } else if !self.order.is_empty() {
            map.insert("allow_fallbacks".to_string(), serde_json::Value::Bool(true));
        }
        Some(serde_json::Value::Object(map))
    }

    pub fn summary(&self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let mut parts = Vec::new();
        if !self.order.is_empty() {
            parts.push(format!("order=[{}]", self.order.join(", ")));
        }
        if !self.only.is_empty() {
            parts.push(format!("only=[{}]", self.only.join(", ")));
        }
        if !self.ignore.is_empty() {
            parts.push(format!("ignore=[{}]", self.ignore.join(", ")));
        }
        if let Some(allow) = self.allow_fallbacks {
            parts.push(format!("allow_fallbacks={allow}"));
        }
        if let Some(sort) = self.sort {
            parts.push(format!("sort={}", sort.as_str()));
        }
        Some(format!("openrouter({})", parts.join(", ")))
    }
}
