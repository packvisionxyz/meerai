mod fetch;
mod search;
pub(crate) mod text;

pub(crate) use fetch::is_blocked_ip;

use std::sync::OnceLock;
use std::time::Duration;

use meerai_core::env::MEERAI_USER_AGENT;
use meerai_core::{
    EffectClass, PermissionAction, ToolDefinition, ToolError, ToolOutput, ToolPermissionSpec,
    ToolRun, Toolset, async_trait,
};
use reqwest::Client;

use crate::code::parse_args;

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

#[derive(Clone)]
pub struct WebTools {
    client: Option<Client>,
    allow_private_networks: bool,
    search_endpoints: Vec<String>,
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
        }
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
        bare_name(fn_name).is_some_and(|name| TOOL_NAMES.contains(&name))
    }

    fn effect_of(&self, _fn_name: &str) -> EffectClass {
        EffectClass::External
    }

    fn permission_spec(&self, fn_name: &str) -> Option<ToolPermissionSpec> {
        match bare_name(fn_name)? {
            "fetch" => Some(ToolPermissionSpec {
                action: PermissionAction::WebFetch,
                resource_arg: Some("url"),
            }),
            "search" => Some(ToolPermissionSpec {
                action: PermissionAction::WebFetch,
                resource_arg: Some("query"),
            }),
            _ => None,
        }
    }

    fn permission_resource(&self, fn_name: &str, args: &str) -> Option<String> {
        match bare_name(fn_name)? {
            "fetch" => {
                let parsed: FetchArgs = serde_json::from_str(args).ok()?;
                fetch::canonical_url(&parsed.url)
            }
            "search" => {
                let parsed: SearchArgs = serde_json::from_str(args).ok()?;
                Some(parsed.query.trim().to_string())
            }
            _ => None,
        }
    }

    async fn invoke(&self, fn_name: &str, args: &str) -> Result<ToolOutput, ToolError> {
        Ok(self.invoke_structured(fn_name, args).await?.output)
    }

    async fn invoke_structured(&self, fn_name: &str, args: &str) -> Result<ToolRun, ToolError> {
        match bare_name(fn_name) {
            Some("fetch") => Ok(self.fetch(parse_args::<FetchArgs>(args)?).await),
            Some("search") => Ok(self.search(parse_args::<SearchArgs>(args)?).await),
            _ => Err(ToolError::InvalidFunctionName(fn_name.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use meerai_core::Toolset;

    use super::{TOOL_NAMES, WebTools};

    #[test]
    fn toolset_exposes_fetch_and_search_as_external_with_webfetch_permissions() {
        let tools = WebTools::new();
        let names: Vec<String> = tools
            .definition()
            .into_iter()
            .map(|definition| definition.name)
            .collect();
        assert_eq!(names, vec!["web-fetch", "web-search"]);
        assert!(tools.contain("web-fetch"));
        assert!(tools.contain("web-search"));
        assert!(!tools.contain("code-read_file"));
        for name in TOOL_NAMES {
            let fn_name = format!("web-{name}");
            assert_eq!(
                tools.effect_of(&fn_name),
                meerai_core::EffectClass::External
            );
            let spec = tools.permission_spec(&fn_name).expect("permission spec");
            assert_eq!(spec.action, meerai_core::PermissionAction::WebFetch);
        }
        assert_eq!(
            tools
                .permission_spec("web-fetch")
                .and_then(|spec| spec.resource_arg),
            Some("url")
        );
        assert_eq!(
            tools
                .permission_spec("web-search")
                .and_then(|spec| spec.resource_arg),
            Some("query")
        );
    }

    #[test]
    fn unknown_function_names_are_rejected() {
        let tools = WebTools::new();
        assert!(!tools.contain("fetch"));
        let error = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(tools.invoke_structured("web-missing", "{}"))
            .expect_err("unknown tool");
        assert!(matches!(
            error,
            meerai_core::ToolError::InvalidFunctionName(_)
        ));
    }
}
