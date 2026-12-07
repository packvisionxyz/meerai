use std::net::IpAddr;

use meerai_core::text::{floor_char_boundary, percent_decode_strict};
use meerai_core::{ToolDefinition, ToolRun};
use reqwest::Url;
use reqwest::header::{ACCEPT, CONTENT_TYPE, LOCATION};
use url::Host;

use super::text::html_to_text;
use super::{MAX_BODY_BYTES, MAX_OUTPUT_CHARS, WebTools};
use crate::code::{failure_run, success_run};

const MAX_REDIRECTS: usize = 5;
const MIN_OUTPUT_CHARS: usize = 200;

const ACCEPT_VALUE: &str =
    "text/html,application/xhtml+xml,application/json;q=0.9,text/plain;q=0.8,*/*;q=0.5";

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub(crate) struct FetchArgs {
    #[schemars(description = "Absolute http or https URL to fetch.")]
    #[serde(alias = "uri", alias = "link")]
    pub(crate) url: String,

    #[schemars(
        description = "Maximum characters to return. Defaults to 60000 and is capped at that value."
    )]
    #[serde(default, deserialize_with = "meerai_core::lenient::option_usize_value")]
    pub(crate) max_chars: Option<usize>,
}

pub(crate) fn definition(name: &str) -> ToolDefinition {
    crate::code::definition_for::<FetchArgs>(
        name,
        "Fetch an http or https URL and return its readable text. HTML is converted to plain text; JSON, XML, and plain text are returned as-is. Private and local addresses are refused, and a redirect that leaves the approved origin must be fetched as its own URL.",
    )
}

impl WebTools {
    pub(crate) async fn fetch(&self, args: FetchArgs) -> ToolRun {
        let max_chars = args
            .max_chars
            .unwrap_or(MAX_OUTPUT_CHARS)
            .clamp(MIN_OUTPUT_CHARS, MAX_OUTPUT_CHARS);
        let mut url = match parse_target(&args.url) {
            Ok(url) => url,
            Err(reason) => return failure_run(reason),
        };
        let authorized = url.clone();

        for _ in 0..=MAX_REDIRECTS {
            let addresses = match self.resolve_target(&url).await {
                Ok(addresses) => addresses,
                Err(reason) => return failure_run(reason),
            };
            let Some(client) = self.client_for(&url, &addresses) else {
                return failure_run(
                    "web fetch is unavailable: the HTTP client failed to start".to_string(),
                );
            };
            let response = match client
                .get(url.clone())
                .header(ACCEPT, ACCEPT_VALUE)
                .send()
                .await
            {
                Ok(response) => response,
                Err(err) => return failure_run(format!("cannot fetch {url}: {err}")),
            };
            let status = response.status();
            if status.is_redirection() {
                let Some(location) = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                else {
                    return failure_run(format!("{url} redirected without a Location header"));
                };
                let next = match url.join(location) {
                    Ok(next) => next,
                    Err(err) => return failure_run(format!("invalid redirect from {url}: {err}")),
                };
                let next = match parse_target(next.as_str()) {
                    Ok(next) => next,
                    Err(reason) => {
                        return failure_run(format!("refusing the redirect from {url}: {reason}"));
                    }
                };
                if !redirect_stays_authorized(&authorized, &next) {
                    return failure_run(format!(
                        "{url} redirects to {next}, which the approval for {authorized} does not cover\nfetch {next} directly so the request is authorized on its own"
                    ));
                }
                url = next;
                continue;
            }
            if !status.is_success() {
                return failure_run(format!("{url} returned HTTP {status}"));
            }
            return self.read_page(url, response, max_chars).await;
        }
        failure_run(format!("too many redirects (limit {MAX_REDIRECTS})"))
    }

    async fn read_page(
        &self,
        url: Url,
        mut response: reqwest::Response,
        max_chars: usize,
    ) -> ToolRun {
        let media = media_type(
            response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
        );
        let (body, body_truncated) = match read_body(&mut response).await {
            Ok(body) => body,
            Err(reason) => return failure_run(reason),
        };
        let raw = String::from_utf8_lossy(&body);
        let text = match render_body(&media, &raw) {
            Ok(text) => text,
            Err(reason) => return failure_run(reason),
        };
        let (sliced, text_truncated) = cap_chars(&text, max_chars);
        let mut output = format!(
            "URL: {url}\nContent-Type: {}\n\n",
            if media.is_empty() { "unknown" } else { &media }
        );
        output.push_str(sliced);
        if body_truncated || text_truncated {
            output.push_str(&format!(
                "\n\n(truncated; raise max_chars for more text, up to {MAX_OUTPUT_CHARS} characters)"
            ));
        }
        success_run(output)
    }

    pub(super) fn client_for(
        &self,
        url: &Url,
        addresses: &[std::net::SocketAddr],
    ) -> Option<reqwest::Client> {
        if self.allow_private_networks() {
            return self.client().cloned();
        }
        match url.host() {
            Some(Host::Domain(domain)) => {
                // A failed pinned build must fail closed: falling back to the
                // unpinned client would repeat the unchecked lookup.
                crate::web::pinned_client(domain, addresses)
            }
            _ => self.client().cloned(),
        }
    }

    pub(super) async fn resolve_target(
        &self,
        url: &Url,
    ) -> Result<Vec<std::net::SocketAddr>, String> {
        if !matches!(url.scheme(), "http" | "https") {
            return Err(format!(
                "refusing to fetch {url}: only http and https are allowed"
            ));
        }
        let port = url.port_or_known_default().unwrap_or(443);
        if self.allow_private_networks() {
            return resolve_unchecked(url, port).await;
        }
        match url.host() {
            Some(Host::Ipv4(ip)) => {
                let address = IpAddr::V4(ip);
                ensure_public(address, url)?;
                Ok(vec![std::net::SocketAddr::new(address, port)])
            }
            Some(Host::Ipv6(ip)) => {
                let address = IpAddr::V6(ip);
                ensure_public(address, url)?;
                Ok(vec![std::net::SocketAddr::new(address, port)])
            }
            Some(Host::Domain(domain)) => {
                let domain = domain.to_ascii_lowercase();
                if domain == "localhost"
                    || domain.ends_with(".localhost")
                    || domain.ends_with(".local")
                {
                    return Err(format!("refusing to fetch {url}: local hosts are blocked"));
                }
                let addrs = lookup(domain.as_str(), port).await?;
                for addr in &addrs {
                    ensure_public(addr.ip(), url)?;
                }
                Ok(addrs)
            }
            None => Err(format!("refusing to fetch {url}: the URL has no host")),
        }
    }
}

async fn resolve_unchecked(url: &Url, port: u16) -> Result<Vec<std::net::SocketAddr>, String> {
    match url.host() {
        Some(Host::Ipv4(ip)) => Ok(vec![std::net::SocketAddr::new(IpAddr::V4(ip), port)]),
        Some(Host::Ipv6(ip)) => Ok(vec![std::net::SocketAddr::new(IpAddr::V6(ip), port)]),
        Some(Host::Domain(domain)) => lookup(&domain.to_ascii_lowercase(), port).await,
        None => Err(format!("refusing to fetch {url}: the URL has no host")),
    }
}

async fn lookup(domain: &str, port: u16) -> Result<Vec<std::net::SocketAddr>, String> {
    let addrs = tokio::net::lookup_host((domain, port))
        .await
        .map_err(|err| format!("cannot resolve {domain}: {err}"))?
        .collect::<Vec<_>>();
    if addrs.is_empty() {
        return Err(format!("refusing to fetch {domain}: it did not resolve"));
    }
    Ok(addrs)
}

/// A redirect may stay on the origin the caller authorized, or upgrade that
/// same host to https. Any other destination needs its own approval, so the
/// fetch stops and the model must request the new URL explicitly.
pub(crate) fn redirect_stays_authorized(authorized: &Url, next: &Url) -> bool {
    let same_host = authorized
        .host_str()
        .zip(next.host_str())
        .is_some_and(|(left, right)| left.eq_ignore_ascii_case(right));
    if !same_host {
        return false;
    }
    let same_port = authorized.port_or_known_default() == next.port_or_known_default();
    let scheme_allowed = match (authorized.scheme(), next.scheme()) {
        ("https", "https") => same_port,
        ("http", "http") => same_port,
        // An upgrade keeps the host; a non-default port must stay the same one,
        // otherwise the request silently moves to a port nobody approved.
        ("http", "https") => match next.port() {
            None => true,
            Some(port) => authorized.port() == Some(port),
        },
        _ => false,
    };
    scheme_allowed && next.username().is_empty() && next.password().is_none()
}

/// The single place that turns a caller-supplied URL into the value policy sees
/// and the tool fetches. Policy and execution must never disagree about it.
pub(crate) fn canonical_url(raw: &str) -> Option<String> {
    parse_target(raw).ok().map(|url| url.to_string())
}

fn parse_target(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("url is required".to_string());
    }
    let url = Url::parse(trimmed).map_err(|err| format!("invalid URL '{trimmed}': {err}"))?;
    match url.scheme() {
        "http" | "https" => {}
        other => {
            return Err(format!(
                "unsupported URL scheme '{other}': only http and https are allowed"
            ));
        }
    }
    if url.host_str().is_none() {
        return Err(format!("invalid URL '{trimmed}': the URL has no host"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(
            "URL userinfo is not allowed; pass credentials through the provider settings"
                .to_string(),
        );
    }
    Ok(url)
}

fn ensure_public(ip: IpAddr, url: &Url) -> Result<(), String> {
    if is_blocked_ip(ip) {
        Err(format!(
            "refusing to fetch {url}: {ip} is a private or local address"
        ))
    } else {
        Ok(())
    }
}

pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
                || octets[0] == 0
                || (octets[0] == 100 && (64..=127).contains(&octets[1]))
                || (octets[0] == 192 && octets[1] == 0 && (octets[2] == 0 || octets[2] == 2))
                || (octets[0] == 198 && (18..=19).contains(&octets[1]))
                || (octets[0] == 198 && octets[1] == 51 && octets[2] == 100)
                || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113)
                || octets[0] >= 240
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_blocked_ip(IpAddr::V4(mapped));
            }
            let segments = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (segments[0] & 0xfe00) == 0xfc00
                || (segments[0] & 0xffc0) == 0xfe80
                || (segments[0] & 0xffc0) == 0xfec0
                || (segments[0] == 0x0064
                    && segments[1] == 0xff9b
                    && ((segments[2..6] == [0, 0, 0, 0]) || segments[2] == 1))
                || segments[0] == 0x2002
                || (segments[0] == 0x2001 && (segments[1] == 0 || segments[1] == 0x0db8))
        }
    }
}

fn media_type(header: Option<&str>) -> String {
    header
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

fn is_textual(media: &str) -> bool {
    media.starts_with("text/")
        || media.ends_with("+json")
        || media.ends_with("+xml")
        || matches!(
            media,
            "application/json"
                | "application/xml"
                | "application/yaml"
                | "application/x-yaml"
                | "application/toml"
                | "application/javascript"
                | "application/x-javascript"
                | "application/ecmascript"
                | "application/sql"
                | "application/graphql"
                | "application/ld+json"
        )
}

fn render_body(media: &str, raw: &str) -> Result<String, String> {
    if media.is_empty() {
        return Ok(if looks_like_html(raw) {
            html_to_text(raw)
        } else {
            raw.to_string()
        });
    }
    if media == "text/html" || media == "application/xhtml+xml" {
        return Ok(html_to_text(raw));
    }
    if is_textual(media) {
        return Ok(raw.to_string());
    }
    Err(format!(
        "unsupported content type '{media}': web fetch returns text only; use shell curl for binary content"
    ))
}

fn looks_like_html(raw: &str) -> bool {
    let head = raw
        .trim_start()
        .chars()
        .take(1024)
        .collect::<String>()
        .to_ascii_lowercase();
    head.starts_with("<!doctype html") || head.contains("<html")
}

pub(super) async fn read_body(response: &mut reqwest::Response) -> Result<(Vec<u8>, bool), String> {
    if let Some(length) = response.content_length()
        && length > MAX_BODY_BYTES as u64
    {
        return Err(format!(
            "response is too large ({length} bytes; limit {MAX_BODY_BYTES})"
        ));
    }
    let mut body = Vec::new();
    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|err| format!("cannot read the response: {err}"))?;
        let Some(chunk) = chunk else {
            return Ok((body, false));
        };
        let remaining = MAX_BODY_BYTES.saturating_sub(body.len());
        if chunk.len() >= remaining {
            body.extend_from_slice(&chunk[..remaining]);
            return Ok((body, true));
        }
        body.extend_from_slice(&chunk);
    }
}

fn cap_chars(text: &str, limit: usize) -> (&str, bool) {
    match text.char_indices().nth(limit) {
        Some((index, _)) => (&text[..floor_char_boundary(text, index)], true),
        None => (text, false),
    }
}

pub(crate) fn decode_redirect_target(href: &str) -> Option<String> {
    let decoded = super::text::decode_entities(href);
    let absolute = if decoded.starts_with("//") {
        format!("https:{decoded}")
    } else if decoded.starts_with('/') {
        format!("https://duckduckgo.com{decoded}")
    } else {
        decoded
    };
    let parsed = Url::parse(&absolute).ok()?;
    let redirect = parsed
        .host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case("duckduckgo.com"))
        && parsed.path().starts_with("/l/");
    let target = if redirect {
        parsed
            .query_pairs()
            .find(|(key, _)| key == "uddg")
            .map(|(_, value)| percent_decode_strict(&value).unwrap_or_else(|| value.into_owned()))?
    } else {
        absolute
    };
    let url = Url::parse(&target).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    if url
        .host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case("duckduckgo.com"))
    {
        return None;
    }
    Some(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_addresses_cover_private_loopback_and_mapped_ranges() {
        for ip in [
            "127.0.0.1",
            "10.0.0.5",
            "172.16.4.4",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(is_blocked_ip(ip.parse().unwrap()), "{ip} should be blocked");
        }
        for ip in ["1.1.1.1", "8.8.8.8", "2606:4700:4700::1111"] {
            assert!(
                !is_blocked_ip(ip.parse().unwrap()),
                "{ip} should be allowed"
            );
        }
    }

    #[test]
    fn parse_target_rejects_other_schemes_and_userinfo() {
        assert!(parse_target("file:///etc/passwd").is_err());
        assert!(parse_target("ftp://example.com").is_err());
        assert!(parse_target("https://user:pass@example.com").is_err());
        assert!(parse_target("https://example.com/docs").is_ok());
    }

    #[test]
    fn body_rendering_accepts_text_and_refuses_binary() {
        assert_eq!(render_body("text/plain", "hello").unwrap(), "hello");
        assert_eq!(
            render_body("text/html", "<p>hi</p>").unwrap(),
            "hi".to_string()
        );
        assert!(render_body("image/png", "...").is_err());
        assert_eq!(
            render_body("", "<html><body>x</body></html>").unwrap(),
            "x".to_string()
        );
    }

    #[test]
    fn cap_chars_slices_on_a_character_boundary() {
        assert_eq!(cap_chars("abc", 10), ("abc", false));
        let (sliced, cut) = cap_chars("aébc", 2);
        assert_eq!(sliced, "aé");
        assert!(cut);
    }

    #[test]
    fn redirect_targets_unwrap_duckduckgo_and_drop_ads() {
        assert_eq!(
            decode_redirect_target(
                "//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fdoc&amp;rut=abc"
            ),
            Some("https://example.com/doc".to_string())
        );
        assert_eq!(
            decode_redirect_target("https://example.com/direct"),
            Some("https://example.com/direct".to_string())
        );
        assert_eq!(
            decode_redirect_target("https://duckduckgo.com/y.js?ad=1"),
            None
        );
    }

    #[tokio::test]
    async fn fetch_follows_redirects_and_converts_html_on_a_local_server() {
        let page = "<html><body><h1>Hello &amp; hi</h1></body></html>";
        let server = crate::web::test_server::spawn(vec![
            "HTTP/1.1 302 Found\r\nLocation: /page\r\nContent-Length: 0\r\n\r\n".to_string(),
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
                page.len(),
                page
            ),
        ])
        .await;
        let tools = WebTools::new().with_allow_private_networks(true);
        let run = tools
            .fetch(FetchArgs {
                url: server.url("/start"),
                max_chars: None,
            })
            .await;
        assert_eq!(
            run.observation.status,
            meerai_core::ObservationStatus::Success
        );
        assert!(run.observation.stdout.contains("Hello & hi"));
        assert!(!run.observation.stdout.contains("<h1>"));
        server.stop();
    }

    #[tokio::test]
    async fn fetch_refuses_private_targets_unless_explicitly_allowed() {
        let tools = WebTools::new();
        let run = tools
            .fetch(FetchArgs {
                url: "http://127.0.0.1:9/".to_string(),
                max_chars: None,
            })
            .await;
        assert_eq!(
            run.observation.status,
            meerai_core::ObservationStatus::Error
        );
        assert!(run.observation.stderr.contains("private or local"));
    }

    #[test]
    fn redirects_stay_inside_the_authorized_origin() {
        let authorized = Url::parse("https://docs.example.com/a/b").unwrap();
        for allowed in [
            "https://docs.example.com/a/c",
            "https://docs.example.com/other",
        ] {
            assert!(
                redirect_stays_authorized(&authorized, &Url::parse(allowed).unwrap()),
                "{allowed} stays on the approved origin"
            );
        }
        for refused in [
            "https://evil.example.com/a/b",
            "https://docs.example.com:8443/a/b",
            "http://docs.example.com/a/b",
            "https://user:pass@docs.example.com/a/b",
        ] {
            assert!(
                !redirect_stays_authorized(&authorized, &Url::parse(refused).unwrap()),
                "{refused} leaves the approved origin"
            );
        }
        let plain = Url::parse("http://docs.example.com/a").unwrap();
        assert!(redirect_stays_authorized(
            &plain,
            &Url::parse("https://docs.example.com/a").unwrap()
        ));
        assert!(
            !redirect_stays_authorized(
                &plain,
                &Url::parse("https://docs.example.com:8443/a").unwrap()
            ),
            "an upgrade must not silently change the port"
        );
    }

    #[tokio::test]
    async fn a_cross_origin_redirect_is_refused_before_the_next_request() {
        let server = crate::web::test_server::spawn(vec![
            "HTTP/1.1 302 Found\r\nLocation: https://elsewhere.example.com/page\r\nContent-Length: 0\r\n\r\n".to_string(),
        ])
        .await;
        let tools = WebTools::new().with_allow_private_networks(true);
        let run = tools
            .fetch(FetchArgs {
                url: server.url("/start"),
                max_chars: None,
            })
            .await;
        assert_eq!(
            run.observation.status,
            meerai_core::ObservationStatus::Error
        );
        assert!(run.observation.stderr.contains("does not cover"));
        server.stop();
    }

    #[tokio::test]
    async fn a_url_userinfo_redirect_is_refused() {
        let server = crate::web::test_server::spawn(vec![
            "HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\n\r\n".to_string(),
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nok"
                .to_string(),
        ])
        .await;
        let base = server.url("");
        let tools = WebTools::new().with_allow_private_networks(true);
        let run = tools
            .fetch(FetchArgs {
                url: format!("http://user:pass@{}/start", &base[7..]),
                max_chars: None,
            })
            .await;
        assert_eq!(
            run.observation.status,
            meerai_core::ObservationStatus::Error
        );
        assert!(run.observation.stderr.contains("userinfo"));
        server.stop();
    }

    #[test]
    fn permission_resource_uses_the_same_canonical_url_as_the_tool() {
        use meerai_core::Toolset;

        let tools = WebTools::new();
        let spec = tools.permission_spec("web-fetch").expect("fetch spec");
        assert_eq!(spec.resource_arg, Some("url"));
        for args in [
            r#"{"url":"https://Example.COM/a/../b"}"#,
            r#"{"uri":"https://Example.COM/a/../b"}"#,
            r#"{"link":"https://Example.COM/a/../b"}"#,
        ] {
            assert_eq!(
                tools.permission_resource("web-fetch", args).as_deref(),
                Some("https://example.com/b"),
                "{args} must authorize exactly the URL the tool fetches"
            );
        }
        assert_eq!(
            tools.permission_resource("web-fetch", r#"{"url":"file:///etc/passwd"}"#),
            None
        );
        assert_eq!(
            tools
                .permission_resource("web-search", r#"{"query":"  rust  "}"#)
                .as_deref(),
            Some("rust")
        );
    }

    #[test]
    fn blocks_special_ipv4_and_ipv6_ranges() {
        for addr in [
            "127.0.0.1",
            "192.0.0.1",
            "192.0.2.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
            "240.0.0.1",
            "::ffff:127.0.0.1",
            "64:ff9b::127.0.0.1",
            "64:ff9b:1::1",
            "2002:7f00:1::1",
            "2001::1",
            "2001:db8::1",
            "fec0::1",
        ] {
            let ip: IpAddr = addr.parse().unwrap();
            assert!(is_blocked_ip(ip), "{addr} must be blocked");
        }
        for public in ["93.184.216.34", "2606:2800:220:1:248:1893:25c8:1946"] {
            let ip: IpAddr = public.parse().unwrap();
            assert!(!is_blocked_ip(ip), "{public} should be allowed");
        }
    }
}
