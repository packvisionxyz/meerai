use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Result, anyhow};
use genai::{Client, ClientBuilder};
use meerai_common::llm_network::{InferenceBlocked, LlmNetwork, LoopbackProxy, WireGuardSource};
use meerai_common::profile::RuntimeProfile;
use meerai_common::providers::{LocalServerKind, RuntimeProviderState};
use meerai_common::secrets::SecretStore;

use crate::wireguard::{WireGuardStartError, WireGuardTunnel, tunnel_for};

pub(crate) struct InferenceBuilder {
    pub(crate) builder: ClientBuilder,
    pub(crate) _wireguard: Option<Arc<WireGuardTunnel>>,
}

pub(crate) struct ProbeHttpClient {
    pub(crate) client: reqwest::Client,
    pub(crate) _wireguard: Option<Arc<WireGuardTunnel>>,
}

fn is_loopback_base_url(base_url: &str) -> bool {
    reqwest::Url::parse(base_url)
        .ok()
        .and_then(|url| {
            url.host_str()
                .map(meerai_common::llama_cpp::is_loopback_host)
        })
        .unwrap_or(false)
}

pub(crate) fn probe_http_client(
    runtime: &Arc<RwLock<RuntimeProviderState>>,
    secrets: &Arc<dyn SecretStore>,
    provider: &str,
    base_url: &str,
) -> Result<ProbeHttpClient> {
    let loopback = is_loopback_base_url(base_url);
    let network = if loopback {
        LlmNetwork::Default
    } else {
        let state = runtime
            .read()
            .map_err(|_| anyhow!("provider runtime poisoned"))?;
        effective_llm_network(&state, provider)
    };
    let build_base = || {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(4))
            .gzip(false)
            .http1_only()
    };
    match network {
        LlmNetwork::Default => {
            let client = build_base().build().map_err(|_| {
                anyhow!("provider '{provider}' could not initialize the probe HTTP client")
            })?;
            Ok(ProbeHttpClient {
                client,
                _wireguard: None,
            })
        }
        LlmNetwork::Blocked { profile, reason } => Err(InferenceBlocked {
            profile,
            provider: provider.to_string(),
            reason,
        }
        .into()),
        LlmNetwork::RequireProxy { profile, proxy } => {
            let proxy = reqwest::Proxy::all(format!("http://{proxy}"))
                .map_err(|_| anyhow!("{} provider '{provider}' invalid proxy", profile.label()))?;
            let client = build_base()
                .proxy(proxy)
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| {
                    anyhow!(
                        "{} provider '{provider}' could not initialize the required proxy",
                        profile.label()
                    )
                })?;
            Ok(ProbeHttpClient {
                client,
                _wireguard: None,
            })
        }
        LlmNetwork::WireGuard { profile, source } => {
            let tunnel =
                tunnel_for(runtime, secrets.as_ref(), &source).map_err(|err| match err {
                    WireGuardStartError::MissingConfig => anyhow::Error::new(InferenceBlocked {
                        profile,
                        provider: provider.to_string(),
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
                        provider: provider.to_string(),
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
            let client = build_base()
                .proxy(tunnel.reqwest_proxy()?)
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| {
                    anyhow!(
                        "{} provider '{provider}' could not initialize WireGuard",
                        profile.label()
                    )
                })?;
            Ok(ProbeHttpClient {
                client,
                _wireguard: Some(tunnel),
            })
        }
    }
}

fn default_http_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .gzip(false)
        .tcp_nodelay(true)
        .tcp_keepalive(Duration::from_secs(30))
        .pool_idle_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(4)
        .http1_only()
}

fn configured_proxy_builder(proxy: reqwest::Proxy) -> reqwest::ClientBuilder {
    default_http_builder()
        .proxy(proxy)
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

fn effective_llm_network(state: &RuntimeProviderState, provider: &str) -> LlmNetwork {
    if LocalServerKind::for_provider_id(provider).is_some() {
        return LlmNetwork::Default;
    }
    state.catalog.llm_network().clone()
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
        (effective_llm_network(&state, &provider), provider)
    };
    match network {
        LlmNetwork::Default => {
            let client = default_http_builder().build().map_err(|_| {
                anyhow!("provider '{provider}' could not initialize the HTTP client")
            })?;
            Ok(InferenceBuilder {
                builder: Client::builder().with_reqwest(client),
                _wireguard: None,
            })
        }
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

#[derive(Debug)]
struct GenaiErrorWithSources {
    error: genai::Error,
    sources: String,
}

impl std::fmt::Display for GenaiErrorWithSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.error, self.sources)
    }
}

impl std::error::Error for GenaiErrorWithSources {}

fn genai_inner_error(error: &genai::Error) -> Option<&(dyn std::error::Error + 'static)> {
    match error {
        genai::Error::WebStream { error, .. } if !error.is::<genai::Error>() => {
            Some(error.as_ref())
        }
        genai::Error::WebModelCall {
            webc_error: genai::webc::Error::Reqwest(err),
            ..
        }
        | genai::Error::WebAdapterCall {
            webc_error: genai::webc::Error::Reqwest(err),
            ..
        } => Some(err),
        _ => None,
    }
}

fn format_source_chain(error: &(dyn std::error::Error + 'static)) -> Option<String> {
    let mut parts = Vec::new();
    let mut source = error.source();
    while let Some(cause) = source {
        let text = cause.to_string();
        if !text.is_empty() && parts.last() != Some(&text) {
            parts.push(text);
        }
        source = cause.source();
    }
    (!parts.is_empty()).then(|| parts.join(": "))
}

fn with_inner_sources(error: genai::Error) -> anyhow::Error {
    if error.status().is_some() {
        return error.into();
    }
    let Some(sources) = genai_inner_error(&error).and_then(format_source_chain) else {
        return error.into();
    };
    anyhow::Error::new(GenaiErrorWithSources { error, sources })
}

pub fn inference_error(
    runtime: &RwLock<RuntimeProviderState>,
    provider: &str,
    error: genai::Error,
) -> anyhow::Error {
    let Ok(state) = runtime.read() else {
        return anyhow!("provider runtime poisoned");
    };
    let network = effective_llm_network(&state, provider);
    let Some(kind) = PolicyKind::from_network(&network) else {
        return with_inner_sources(error);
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
