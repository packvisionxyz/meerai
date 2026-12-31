use serde::{Deserialize, Serialize};

use crate::openrouter::OpenRouterConfig;
use crate::providers::ProviderInfo;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ProviderExtension {
    #[serde(rename = "openrouter")]
    OpenRouter(OpenRouterConfig),
}

impl ProviderExtension {
    pub fn is_empty(&self) -> bool {
        match self {
            Self::OpenRouter(config) => config.is_empty(),
        }
    }

    pub fn normalized(self) -> Option<Self> {
        match self {
            Self::OpenRouter(config) => config.normalized().map(Self::OpenRouter),
        }
    }

    pub fn applies_to(&self, provider: &ProviderInfo) -> bool {
        match self {
            Self::OpenRouter(_) => OpenRouterConfig::is_provider(provider),
        }
    }

    pub fn summary(&self) -> Option<String> {
        match self {
            Self::OpenRouter(config) => config.summary(),
        }
    }
}
