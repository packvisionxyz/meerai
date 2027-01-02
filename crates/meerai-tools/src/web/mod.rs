mod fetch;
mod search;
pub(crate) mod text;

pub(crate) use fetch::is_blocked_ip;

use std::sync::OnceLock;
use std::time::Duration;

use meerai_core::env::MEERAI_USER_AGENT;
use meerai_core::network::{CompiledNetworkAllowlist, NetworkPolicy};
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    ToolRun, Toolset, async_trait,
};
use reqwest::{Client, Url};

use crate::code::{failure_run, parse_args};

use self::fetch::FetchArgs;
use self::search::SearchArgs;

pub const TOOL_NAMES: [&str; 2] = ["fetch", "search"];

const TOOLSET_NAME: &str = "web";
const FETCH_TIMEOUT: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub(crate) const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_OUTPUT_CHARS: usize = 60_000;

const SEARCH_ENDPOINTS: [&str; 2] = [
    "https://html.duckduckgo.com/html/",
    "https://lite.duckduckgo.com/lite/",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WebEscalationProfile {
    #[default]
    Agent,
    Hub,
    Studio,
}

#[derive(Clone)]
pub struct WebTools {
    client: Option<Client>,
    allow_private_networks: bool,
    search_endpoints: Vec<String>,
    network_policy_resolver: Option<crate::world::SharedNetworkPolicyResolver>,
    escalation_profile: WebEscalationProfile,
}

impl Default for WebTools {
    fn default() -> Self {
        Self::new()
    }
}

impl WebTools {
    pub fn new() -> Self {
        Self {
            client: build_client(),
            allow_private_networks: false,
            search_endpoints: SEARCH_ENDPOINTS
                .iter()
                .map(|endpoint| endpoint.to_string())
                .collect(),
            network_policy_resolver: None,
            escalation_profile: WebEscalationProfile::Agent,
        }
    }

    pub fn with_escalation_profile(mut self, profile: WebEscalationProfile) -> Self {
        self.escalation_profile = profile;
        self
    }

    pub fn with_client(mut self, client: Client) -> Self {
        self.client = Some(client);
        self
    }

    pub fn with_allow_private_networks(mut self, allow: bool) -> Self {
        self.allow_private_networks = allow;
        self
    }

    pub fn with_search_endpoints(mut self, endpoints: Vec<String>) -> Self {
        if !endpoints.is_empty() {
            self.search_endpoints = endpoints;
        }
        self
    }

    pub fn with_network_policy_resolver(
        mut self,
        resolver: crate::world::SharedNetworkPolicyResolver,
    ) -> Self {
        self.network_policy_resolver = Some(resolver);
        self
    }

    pub(super) fn has_network_policy(&self) -> bool {
        self.network_policy_resolver.is_some()
    }

    pub(super) fn network_escalation_hint(&self, target: &str) -> String {
        let suggested = meerai_core::network::suggest_network_url_pattern(target)
            .unwrap_or_else(|_| target.to_string());
        match self.escalation_profile {
            WebEscalationProfile::Agent => format!(
                "URL host '{target}' is blocked or inaccessible under the current network policy."
            ),
            WebEscalationProfile::Hub => format!(
                "URL host '{target}' is blocked or inaccessible. If needed to finish the task, call hub-request_permission (kind=\"network\", target=\"{suggested}\", level=\"allow\") or hub-request_network."
            ),
            WebEscalationProfile::Studio => format!(
                "URL host '{target}' is blocked or inaccessible. If needed to finish the task, call studio-request_permission (kind=\"network\", target=\"{suggested}\") or studio-escalate."
            ),
        }
    }

    pub(super) fn with_escalation_hint(&self, run: ToolRun, url: &Url) -> ToolRun {
        if !self.has_network_policy() {
            return run;
        }
        let target = url.host_str().unwrap_or(url.as_str());
        crate::code::shell::append_network_hint(run, self.network_escalation_hint(target))
    }

    pub(super) fn check_network_policy(&self, url: &Url, deny_only: bool) -> Option<ToolRun> {
        let resolver = self.network_policy_resolver.as_ref()?;
        let host = url.host_str().unwrap_or("");
        let target = if host.is_empty() { url.as_str() } else { host };
        let port = url.port_or_known_default().unwrap_or(443);
        match resolver.resolve() {
            NetworkPolicy::AllowAll => None,
            NetworkPolicy::Deny => Some(crate::code::shell::append_network_hint(
                failure_run(format!(
                    "Blocked outbound network request to {url}: outbound network egress is disabled by the network policy."
                )),
                self.network_escalation_hint(target),
            )),
            NetworkPolicy::AllowHosts { allow_groups } => {
                if deny_only {
                    return None;
                }
                let allowed = CompiledNetworkAllowlist::compile(&allow_groups)
                    .is_ok_and(|compiled| compiled.is_allowed(host, port));
                if allowed {
                    None
                } else {
                    Some(crate::code::shell::append_network_hint(
                        failure_run(format!(
                            "Blocked outbound network request to {url}: host '{target}' is not in the network allowlist."
                        )),
                        self.network_escalation_hint(target),
                    ))
                }
            }
        }
    }

    fn client(&self) -> Option<&Client> {
        self.client.as_ref()
    }

    fn allow_private_networks(&self) -> bool {
        self.allow_private_networks
    }

    fn search_endpoints(&self) -> &[String] {
        &self.search_endpoints
    }
}

fn build_client() -> Option<Client> {
    Client::builder()
        .timeout(FETCH_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(MEERAI_USER_AGENT)
        .build()
        .ok()
}

/// Builds a client that can only connect to the addresses the private-address
/// guard already validated. Without this, a second DNS lookup at connect time
/// can reach an address the guard never saw.
pub(crate) fn pinned_client(domain: &str, addresses: &[std::net::SocketAddr]) -> Option<Client> {
    Client::builder()
        .timeout(FETCH_TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(MEERAI_USER_AGENT)
        .resolve_to_addrs(domain, addresses)
        .build()
        .ok()
}

fn runtime_name(tool: &str) -> String {
    format!("{TOOLSET_NAME}-{tool}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WebTool {
    Fetch,
    Search,
}

impl WebTool {
    fn from_bare_name(name: &str) -> Option<Self> {
        match name {
            "fetch" => Some(Self::Fetch),
            "search" => Some(Self::Search),
            _ => None,
        }
    }
}

fn bare_name(fn_name: &str) -> Option<&str> {
    fn_name.strip_prefix(TOOLSET_NAME)?.strip_prefix('-')
}

#[async_trait]
impl Toolset for WebTools {
    fn name(&self) -> String {
        TOOLSET_NAME.to_string()
    }

    fn definition(&self) -> Vec<ToolDefinition> {
        static DEFINITIONS: OnceLock<Vec<ToolDefinition>> = OnceLock::new();
        DEFINITIONS
            .get_or_init(|| {
                vec![
                    fetch::definition(&runtime_name("fetch")),
                    search::definition(&runtime_name("search")),
                ]
            })
            .clone()
    }

    fn contain(&self, fn_name: &str) -> bool {
        bare_name(fn_name)
            .and_then(WebTool::from_bare_name)
            .is_some()
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::External
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        match bare_name(fn_name).and_then(WebTool::from_bare_name)? {
            WebTool::Fetch => Some(ToolPermissionSpec {
                action: PermissionAction::WebFetch,
                resource_arg: Some("url"),
            }),
            WebTool::Search => Some(ToolPermissionSpec {
                action: PermissionAction::WebFetch,
                resource_arg: Some("query"),
            }),
        }
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        match bare_name(fn_name).and_then(WebTool::from_bare_name)? {
            WebTool::Fetch => {
                let parsed: FetchArgs = parse_args(args).ok()?;
                fetch::canonical_url(&parsed.url)
            }
            WebTool::Search => {
                let parsed: SearchArgs = parse_args(args).ok()?;
                Some(parsed.query.trim().to_string())
            }
        }
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        Ok(self.invoke_structured(fn_name, args).await?.output)
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        match bare_name(fn_name).and_then(WebTool::from_bare_name) {
            Some(WebTool::Fetch) => Ok(self.fetch(parse_args::<FetchArgs>(args)?).await),
            Some(WebTool::Search) => Ok(self.search(parse_args::<SearchArgs>(args)?).await),
            None => Err(ToolError::InvalidFunctionName(fn_name.to_string())),
        }
    }
}
