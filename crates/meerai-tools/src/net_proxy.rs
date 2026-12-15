use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use meerai_core::network::{CompiledNetworkAllowlist, normalize_network_host};
use subtle::ConstantTimeEq;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinHandle;
use url::{Host, Url};

use crate::web::is_blocked_ip;

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_CONCURRENT_CONNS: usize = 64;
const MAX_BLOCKED_HOSTS: usize = 16;
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

pub struct AllowlistProxy {
    port: u16,
    auth_token: String,
    blocked_hosts: Arc<Mutex<Vec<String>>>,
    shutdown: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Drop for AllowlistProxy {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
        self.task.abort();
    }
}

fn generate_proxy_token() -> io::Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|err| io::Error::other(format!("rng failed: {err}")))?;
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

fn expected_proxy_auth(token: &str) -> String {
    let creds = format!("meerai:{token}");
    let encoded = base64::engine::general_purpose::STANDARD.encode(creds.as_bytes());
    format!("Basic {encoded}")
}

impl AllowlistProxy {
    pub async fn start(allow_groups: &[Vec<String>]) -> io::Result<Self> {
        Self::start_inner(allow_groups, false).await
    }

    #[cfg(test)]
    pub(crate) async fn start_for_test(allow_groups: &[Vec<String>]) -> io::Result<Self> {
        Self::start_inner(allow_groups, true).await
    }

    async fn start_inner(
        allow_groups: &[Vec<String>],
        allow_private_ips: bool,
    ) -> io::Result<Self> {
        let allowlist = CompiledNetworkAllowlist::compile(allow_groups)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
        let auth_token = generate_proxy_token()?;
        let expected_auth = Arc::new(expected_proxy_auth(&auth_token));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let allowlist = Arc::new(allowlist);
        let blocked_hosts = Arc::new(Mutex::new(Vec::new()));
        let permits = Arc::new(Semaphore::new(MAX_CONCURRENT_CONNS));
        let (shutdown, _) = watch::channel(false);
        let mut accept_shutdown = shutdown.subscribe();

        let task = tokio::spawn({
            let blocked_hosts = Arc::clone(&blocked_hosts);
            async move {
                loop {
                    let accepted = tokio::select! {
                        _ = accept_shutdown.changed() => break,
                        res = listener.accept() => match res {
                            Ok(conn) => conn,
                            Err(_) => break,
                        }
                    };
                    let (stream, _) = accepted;
                    let Ok(permit) = Arc::clone(&permits).acquire_owned().await else {
                        break;
                    };
                    let allowlist = Arc::clone(&allowlist);
                    let expected_auth = Arc::clone(&expected_auth);
                    let blocked_hosts = Arc::clone(&blocked_hosts);
                    let mut client_shutdown = accept_shutdown.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        tokio::select! {
                            _ = client_shutdown.changed() => {}
                            _ = handle_client(stream, allowlist, &expected_auth, allow_private_ips, blocked_hosts) => {}
                        }
                    });
                }
            }
        });

        Ok(Self {
            port,
            auth_token,
            blocked_hosts,
            shutdown,
            task,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn proxy_url(&self) -> String {
        format!("http://meerai:{}@127.0.0.1:{}", self.auth_token, self.port)
    }

    pub fn blocked_hosts(&self) -> Vec<String> {
        self.blocked_hosts
            .lock()
            .map(|hosts| hosts.clone())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn auth_header(&self) -> String {
        expected_proxy_auth(&self.auth_token)
    }
}

fn record_blocked_host(blocked: &Mutex<Vec<String>>, host: &str) {
    let norm = normalize_network_host(host);
    if norm.is_empty() {
        return;
    }
    if let Ok(mut guard) = blocked.lock()
        && guard.len() < MAX_BLOCKED_HOSTS
        && !guard.iter().any(|existing| existing == &norm)
    {
        guard.push(norm);
    }
}

async fn handle_client(
    mut client: TcpStream,
    allowlist: Arc<CompiledNetworkAllowlist>,
    expected_auth: &str,
    allow_private_ips: bool,
    blocked_hosts: Arc<Mutex<Vec<String>>>,
) -> io::Result<()> {
    let Some((header_bytes, rest)) = read_http_head(&mut client).await? else {
        return Ok(());
    };
    let head = String::from_utf8_lossy(&header_bytes);
    let mut lines = head.split("\r\n");
    let Some(request_line) = lines.next() else {
        return send_error(&mut client, "400 Bad Request", "Missing request line").await;
    };
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next())
    else {
        return send_error(&mut client, "400 Bad Request", "Malformed request line").await;
    };
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return send_error(&mut client, "400 Bad Request", "Unsupported HTTP version").await;
    }

    let headers: Vec<&str> = lines.collect();
    if !proxy_authorized(&headers, expected_auth) {
        return send_proxy_auth_required(&mut client).await;
    }

    if method.eq_ignore_ascii_case("CONNECT") {
        handle_connect(
            client,
            target,
            &rest,
            &allowlist,
            allow_private_ips,
            &blocked_hosts,
        )
        .await
    } else {
        handle_http(
            client,
            method,
            target,
            version,
            &headers,
            &rest,
            &allowlist,
            allow_private_ips,
            &blocked_hosts,
        )
        .await
    }
}

fn proxy_authorized(headers: &[&str], expected_auth: &str) -> bool {
    let mut authorized = false;
    for line in headers {
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("proxy-authorization")
        {
            let trimmed = value.trim();
            if bool::from(trimmed.as_bytes().ct_eq(expected_auth.as_bytes())) {
                authorized = true;
            } else {
                return false;
            }
        }
    }
    authorized
}

async fn send_proxy_auth_required(stream: &mut TcpStream) -> io::Result<()> {
    let body = "Proxy authentication required\n";
    let resp = format!(
        "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"meerai-proxy\"\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await
}

async fn handle_connect(
    mut client: TcpStream,
    target: &str,
    rest: &[u8],
    allowlist: &CompiledNetworkAllowlist,
    allow_private_ips: bool,
    blocked_hosts: &Mutex<Vec<String>>,
) -> io::Result<()> {
    let Some((host, port)) = parse_authority(target, 443) else {
        return send_error(&mut client, "400 Bad Request", "Invalid CONNECT authority").await;
    };
    if !allowlist.is_allowed(&host, port) {
        record_blocked_host(blocked_hosts, &host);
        return send_error(
            &mut client,
            "403 Forbidden",
            &format!("Blocked by sandbox network allowlist: {host}"),
        )
        .await;
    }

    let mut upstream = match connect_checked(&host, port, allow_private_ips).await {
        Ok(stream) => stream,
        Err(ConnectError::Blocked(msg)) => {
            return send_error(&mut client, "403 Forbidden", &msg).await;
        }
        Err(ConnectError::Upstream(msg)) => {
            return send_error(&mut client, "502 Bad Gateway", &msg).await;
        }
    };

    client
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .await?;
    if !rest.is_empty() {
        upstream.write_all(rest).await?;
    }
    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn handle_http(
    mut client: TcpStream,
    method: &str,
    target: &str,
    version: &str,
    headers: &[&str],
    rest: &[u8],
    allowlist: &CompiledNetworkAllowlist,
    allow_private_ips: bool,
    blocked_hosts: &Mutex<Vec<String>>,
) -> io::Result<()> {
    let Ok(url) = Url::parse(target) else {
        return send_error(&mut client, "400 Bad Request", "Expected absolute HTTP URL").await;
    };
    if url.scheme() != "http" {
        return send_error(
            &mut client,
            "403 Forbidden",
            "Only http:// requests and HTTPS CONNECT are allowed",
        )
        .await;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return send_error(
            &mut client,
            "400 Bad Request",
            "URL userinfo is not allowed",
        )
        .await;
    }
    let Some(host) = url.host_str().map(str::to_string) else {
        return send_error(&mut client, "400 Bad Request", "Missing target host").await;
    };
    let port = url.port_or_known_default().unwrap_or(80);
    if !allowlist.is_allowed(&host, port) {
        record_blocked_host(blocked_hosts, &host);
        return send_error(
            &mut client,
            "403 Forbidden",
            &format!("Blocked by sandbox network allowlist: {host}"),
        )
        .await;
    }

    let mut has_transfer_encoding = false;
    let mut content_length: Option<&str> = None;
    for line in headers {
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return send_error(&mut client, "400 Bad Request", "Malformed header line").await;
        };
        let lower_name = name.trim().to_ascii_lowercase();
        if lower_name == "transfer-encoding" {
            has_transfer_encoding = true;
        } else if lower_name == "content-length" {
            let trimmed = value.trim();
            if trimmed.parse::<u64>().is_err() || content_length.is_some_and(|prev| prev != trimmed)
            {
                return send_error(&mut client, "400 Bad Request", "Conflicting Content-Length")
                    .await;
            }
            content_length = Some(trimmed);
        }
    }
    if has_transfer_encoding && content_length.is_some() {
        return send_error(
            &mut client,
            "400 Bad Request",
            "Conflicting Transfer-Encoding and Content-Length headers",
        )
        .await;
    }

    let mut upstream = match connect_checked(&host, port, allow_private_ips).await {
        Ok(stream) => stream,
        Err(ConnectError::Blocked(msg)) => {
            return send_error(&mut client, "403 Forbidden", &msg).await;
        }
        Err(ConnectError::Upstream(msg)) => {
            return send_error(&mut client, "502 Bad Gateway", &msg).await;
        }
    };

    let mut path_and_query = url.path().to_string();
    if path_and_query.is_empty() {
        path_and_query.push('/');
    }
    if let Some(query) = url.query() {
        path_and_query.push('?');
        path_and_query.push_str(query);
    }

    let host_header = match (url.host(), url.port()) {
        (Some(Host::Ipv6(addr)), Some(p)) => format!("[{addr}]:{p}"),
        (Some(Host::Ipv6(addr)), None) => format!("[{addr}]"),
        (_, Some(p)) => format!("{host}:{p}"),
        (_, None) => host.clone(),
    };

    let mut out = format!("{method} {path_and_query} {version}\r\nHost: {host_header}\r\n");
    for line in headers {
        if line.is_empty() {
            continue;
        }
        let lower_name = line
            .split_once(':')
            .map(|(name, _)| name.trim().to_ascii_lowercase());
        if matches!(
            lower_name.as_deref(),
            Some("proxy-connection" | "proxy-authorization" | "connection" | "host")
        ) {
            continue;
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");

    upstream.write_all(out.as_bytes()).await?;
    if !rest.is_empty() {
        upstream.write_all(rest).await?;
    }
    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
    Ok(())
}

enum ConnectError {
    Blocked(String),
    Upstream(String),
}

async fn connect_checked(
    host: &str,
    port: u16,
    allow_private_ips: bool,
) -> Result<TcpStream, ConnectError> {
    let norm = meerai_core::network::normalize_network_host(host);
    let addrs: Vec<SocketAddr> =
        match Url::parse(&format!("http://{host}:{port}"))
            .ok()
            .and_then(|u| match u.host() {
                Some(Host::Ipv4(ip)) => Some(vec![SocketAddr::new(ip.into(), port)]),
                Some(Host::Ipv6(ip)) => Some(vec![SocketAddr::new(ip.into(), port)]),
                _ => None,
            }) {
            Some(addrs) => addrs,
            None => tokio::net::lookup_host((norm.as_str(), port))
                .await
                .map_err(|err| ConnectError::Upstream(format!("DNS resolution failed: {err}")))?
                .collect(),
        };

    if addrs.is_empty() {
        return Err(ConnectError::Upstream(
            "Host resolved to no addresses".to_string(),
        ));
    }
    if !allow_private_ips {
        for addr in &addrs {
            if is_blocked_ip(addr.ip()) {
                return Err(ConnectError::Blocked(format!(
                    "Blocked private or local address: {}",
                    addr.ip()
                )));
            }
        }
    }

    let mut last_err = None;
    for addr in addrs {
        match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)).await {
            Ok(Ok(stream)) => return Ok(stream),
            Ok(Err(err)) => last_err = Some(err.to_string()),
            Err(_) => last_err = Some("connect timed out".to_string()),
        }
    }
    Err(ConnectError::Upstream(
        last_err.unwrap_or_else(|| "failed to connect".to_string()),
    ))
}

fn parse_authority(authority: &str, default_port: u16) -> Option<(String, u16)> {
    let trimmed = authority.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = if after.is_empty() {
            default_port
        } else {
            after.strip_prefix(':')?.parse::<u16>().ok()?
        };
        if host.is_empty() || port == 0 {
            return None;
        }
        return Some((host.to_string(), port));
    }
    if let Some((host, port_str)) = trimmed.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return None;
        }
        let port = port_str.parse::<u16>().ok()?;
        if port == 0 {
            return None;
        }
        return Some((host.to_string(), port));
    }
    Some((trimmed.to_string(), default_port))
}

async fn read_http_head(stream: &mut TcpStream) -> io::Result<Option<(Vec<u8>, Vec<u8>)>> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 2048];
    loop {
        if let Some(pos) = find_header_end(&buf) {
            let head = buf[..pos].to_vec();
            let rest = buf[pos + 4..].to_vec();
            return Ok(Some((head, rest)));
        }
        if buf.len() >= MAX_HEADER_BYTES {
            let _ = send_error(
                stream,
                "431 Request Header Fields Too Large",
                "Header too large",
            )
            .await;
            return Ok(None);
        }
        let n = match tokio::time::timeout(HEADER_READ_TIMEOUT, stream.read(&mut tmp)).await {
            Ok(Ok(n)) => n,
            Ok(Err(err)) => return Err(err),
            Err(_) => return Ok(None),
        };
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&tmp[..n]);
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn send_error(stream: &mut TcpStream, status: &str, message: &str) -> io::Result<()> {
    let body = format!("{message}\n");
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_authority_handles_hosts_ports_and_ipv6() {
        assert_eq!(
            parse_authority("graph.facebook.com:443", 443),
            Some(("graph.facebook.com".to_string(), 443))
        );
        assert_eq!(
            parse_authority("graph.facebook.com", 443),
            Some(("graph.facebook.com".to_string(), 443))
        );
        assert_eq!(
            parse_authority("[2001:db8::1]:8443", 443),
            Some(("2001:db8::1".to_string(), 8443))
        );
        assert_eq!(parse_authority("bad:0", 443), None);
        assert_eq!(parse_authority("", 443), None);
    }

    #[tokio::test]
    async fn proxy_records_blocked_hosts_and_reports_them_in_403() {
        let proxy = AllowlistProxy::start_for_test(&[vec![r"^allowed\.example\.com$".to_string()]])
            .await
            .unwrap();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, proxy.port()))
            .await
            .unwrap();
        let req = format!(
            "CONNECT graph.facebook.com:443 HTTP/1.1\r\nHost: graph.facebook.com:443\r\nProxy-Authorization: {}\r\n\r\n",
            proxy.auth_header()
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 403 Forbidden"), "{resp}");
        assert!(resp.contains("graph.facebook.com"), "{resp}");
        assert_eq!(proxy.blocked_hosts(), vec!["graph.facebook.com"]);
    }
}
