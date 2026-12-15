use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Result, anyhow};
use genai::{Client, ClientBuilder, WebConfig};
use meerai_common::llm_network::{InferenceBlocked, LlmNetwork, LoopbackProxy, WireGuardSource};
use meerai_common::profile::RuntimeProfile;
use meerai_common::providers::RuntimeProviderState;
use meerai_common::secrets::SecretStore;

use crate::wireguard::{WireGuardStartError, WireGuardTunnel, tunnel_for};

pub(crate) struct InferenceBuilder {
    pub(crate) builder: ClientBuilder,
    pub(crate) _wireguard: Option<Arc<WireGuardTunnel>>,
}

fn configured_proxy_builder(proxy: reqwest::Proxy) -> reqwest::ClientBuilder {
    WebConfig::default()
        .with_proxy(proxy)
        .with_connect_timeout(Duration::from_secs(10))
        .apply_to_builder(reqwest::Client::builder())
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
}

fn proxy_builder(proxy: LoopbackProxy) -> reqwest::Result<reqwest::ClientBuilder> {
    let proxy = reqwest::Proxy::all(format!("http://{proxy}"))?;
    Ok(configured_proxy_builder(proxy))
}

pub(crate) fn wireguard_builder(
    tunnel: &WireGuardTunnel,
) -> reqwest::Result<reqwest::ClientBuilder> {
    Ok(configured_proxy_builder(tunnel.reqwest_proxy()?))
}

pub(crate) fn inference_builder(
    runtime: &Arc<RwLock<RuntimeProviderState>>,
    secrets: &Arc<dyn SecretStore>,
    provider: Option<&str>,
) -> Result<InferenceBuilder> {
    let (network, provider) = {
        let state = runtime
            .read()
            .map_err(|_| anyhow!("provider runtime poisoned"))?;
        let provider = provider.unwrap_or(&state.active_provider).to_string();
        (state.catalog.llm_network().clone(), provider)
    };
    match network {
        LlmNetwork::Default => Ok(InferenceBuilder {
            builder: Client::builder(),
            _wireguard: None,
        }),
        LlmNetwork::Blocked { profile, reason } => Err(InferenceBlocked {
            profile,
            provider,
            reason,
        }
        .into()),
        LlmNetwork::RequireProxy { profile, proxy } => {
            let client = proxy_builder(proxy)
                .and_then(reqwest::ClientBuilder::build)
                .map_err(|_| {
                    anyhow!(
                        "{} provider '{provider}' could not initialize the required proxy",
                        profile.label()
                    )
                })?;
            Ok(InferenceBuilder {
                builder: Client::builder().with_reqwest(client),
                _wireguard: None,
            })
        }
        LlmNetwork::WireGuard { profile, source } => {
            let tunnel =
                tunnel_for(runtime, secrets.as_ref(), &source).map_err(|err| match err {
                    WireGuardStartError::MissingConfig => anyhow::Error::new(InferenceBlocked {
                        profile,
                        provider: provider.clone(),
                        reason: match &source {
                            WireGuardSource::Vault => {
                                "no WireGuard configuration in this profile vault"
                            }
                            WireGuardSource::File(_) => {
                                "cannot read WireGuard config file in config.yml"
                            }
                        },
                    }),
                    WireGuardStartError::InvalidConfig => anyhow::Error::new(InferenceBlocked {
                        profile,
                        provider: provider.clone(),
                        reason: match &source {
                            WireGuardSource::Vault => {
                                "invalid WireGuard configuration in this profile vault"
                            }
                            WireGuardSource::File(_) => {
                                "invalid WireGuard config file in config.yml"
                            }
                        },
                    }),
                    WireGuardStartError::Runtime => anyhow!(
                        "{} provider '{provider}' could not initialize WireGuard",
                        profile.label()
                    ),
                })?;
            let client = wireguard_builder(&tunnel)
                .and_then(reqwest::ClientBuilder::build)
                .map_err(|_| {
                    anyhow!(
                        "{} provider '{provider}' could not initialize WireGuard",
                        profile.label()
                    )
                })?;
            Ok(InferenceBuilder {
                builder: Client::builder().with_reqwest(client),
                _wireguard: Some(tunnel),
            })
        }
    }
}

enum PolicyKind {
    RequireProxy(RuntimeProfile),
    WireGuard(RuntimeProfile),
}

impl PolicyKind {
    fn from_network(network: &LlmNetwork) -> Option<Self> {
        match network {
            LlmNetwork::RequireProxy { profile, .. } => Some(Self::RequireProxy(*profile)),
            LlmNetwork::WireGuard { profile, .. } => Some(Self::WireGuard(*profile)),
            LlmNetwork::Default | LlmNetwork::Blocked { .. } => None,
        }
    }

    fn profile(&self) -> RuntimeProfile {
        match self {
            Self::RequireProxy(profile) | Self::WireGuard(profile) => *profile,
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::RequireProxy(_) => "required proxy",
            Self::WireGuard(_) => "WireGuard",
        }
    }

    fn https_reason(&self) -> &'static str {
        match self {
            Self::RequireProxy(_) => "the required proxy policy needs an HTTPS endpoint",
            Self::WireGuard(_) => "WireGuard mode needs an HTTPS endpoint",
        }
    }

    fn check_hint(&self) -> &'static str {
        match self {
            Self::RequireProxy(_) => "Check the endpoint, proxy and VPN.",
            Self::WireGuard(_) => "Check the endpoint, WireGuard configuration and peer.",
        }
    }
}

pub fn inference_error(
    runtime: &RwLock<RuntimeProviderState>,
    provider: &str,
    error: genai::Error,
) -> anyhow::Error {
    let Ok(state) = runtime.read() else {
        return anyhow!("provider runtime poisoned");
    };
    let Some(kind) = PolicyKind::from_network(state.catalog.llm_network()) else {
        return error.into();
    };
    let profile = kind.profile();
    let transport_error = match &error {
        genai::Error::WebStream { error, .. } => error.downcast_ref::<reqwest::Error>(),
        genai::Error::WebModelCall {
            webc_error: genai::webc::Error::Reqwest(err),
            ..
        }
        | genai::Error::WebAdapterCall {
            webc_error: genai::webc::Error::Reqwest(err),
            ..
        } => Some(err),
        genai::Error::ChatResponseGeneration { .. } => {
            return anyhow!(
                "{} provider '{provider}' returned an invalid response",
                profile.label()
            );
        }
        _ => None,
    };
    let Some(err) = transport_error else {
        return error.into();
    };
    if err.url().is_some_and(|url| url.scheme() != "https") {
        return InferenceBlocked {
            profile,
            provider: provider.into(),
            reason: kind.https_reason(),
        }
        .into();
    }
    let category = if err.is_timeout() {
        "request timed out"
    } else if err.is_connect() {
        "connection or TLS handshake failed"
    } else {
        "request failed"
    };
    anyhow!(
        "{} provider '{provider}' via {}: {category}. {}",
        profile.label(),
        kind.label(),
        kind.check_hint()
    )
}

#[cfg(test)]
mod tests;
