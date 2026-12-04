use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use meerai_core::network::CompiledNetworkAllowlist;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use url::{Host, Url};

use crate::web::is_blocked_ip;

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_CONCURRENT_CONNS: usize = 64;
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

pub struct AllowlistProxy {
    port: u16,
    task: JoinHandle<()>,
}

impl Drop for AllowlistProxy {
    fn drop(&mut self) {
        self.task.abort();
    }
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
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let allowlist = Arc::new(allowlist);
        let permits = Arc::new(Semaphore::new(MAX_CONCURRENT_CONNS));

        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let Ok(permit) = Arc::clone(&permits).acquire_owned().await else {
                    break;
                };
                let allowlist = Arc::clone(&allowlist);
                tokio::spawn(async move {
                    let _permit = permit;
                    let _ = handle_client(stream, allowlist, allow_private_ips).await;
                });
            }
        });

        Ok(Self { port, task })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn proxy_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

async fn handle_client(
    mut client: TcpStream,
    allowlist: Arc<CompiledNetworkAllowlist>,
    allow_private_ips: bool,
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

    if method.eq_ignore_ascii_case("CONNECT") {
        handle_connect(client, target, &rest, &allowlist, allow_private_ips).await
    } else {
        let headers: Vec<&str> = lines.collect();
        handle_http(
            client,
            method,
            target,
            version,
            &headers,
            &rest,
            &allowlist,
            allow_private_ips,
        )
        .await
    }
}

async fn handle_connect(
    mut client: TcpStream,
    target: &str,
    rest: &[u8],
    allowlist: &CompiledNetworkAllowlist,
    allow_private_ips: bool,
) -> io::Result<()> {
    let Some((host, port)) = parse_authority(target, 443) else {
        return send_error(&mut client, "400 Bad Request", "Invalid CONNECT authority").await;
    };
    if !allowlist.is_allowed(&host, port) {
        return send_error(
            &mut client,
            "403 Forbidden",
            "Blocked by sandbox network allowlist",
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
        return send_error(
            &mut client,
            "403 Forbidden",
            "Blocked by sandbox network allowlist",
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

    let mut out = format!("{method} {path_and_query} {version}\r\n");
    for line in headers {
        if line.is_empty() {
            continue;
        }
        let lower_name = line
            .split_once(':')
            .map(|(name, _)| name.trim().to_ascii_lowercase());
        if matches!(
            lower_name.as_deref(),
            Some("proxy-connection" | "connection")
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
    async fn proxy_rejects_disallowed_and_localhost_destinations() {
        let proxy = AllowlistProxy::start(&[vec![
            r"^graph\.facebook\.com$".to_string(),
            r".*".to_string(),
        ]])
        .await
        .unwrap();

        let mut stream = TcpStream::connect(("127.0.0.1", proxy.port()))
            .await
            .unwrap();
        stream
            .write_all(b"CONNECT localhost:443 HTTP/1.1\r\nHost: localhost:443\r\n\r\n")
            .await
            .unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 403 Forbidden"), "{resp}");

        let proxy_strict = AllowlistProxy::start(&[vec![r"^graph\.facebook\.com$".to_string()]])
            .await
            .unwrap();
        let mut stream2 = TcpStream::connect(("127.0.0.1", proxy_strict.port()))
            .await
            .unwrap();
        stream2
            .write_all(
                b"CONNECT evil.example.com:443 HTTP/1.1\r\nHost: evil.example.com:443\r\n\r\n",
            )
            .await
            .unwrap();
        let mut resp2 = String::new();
        stream2.read_to_string(&mut resp2).await.unwrap();
        assert!(resp2.starts_with("HTTP/1.1 403 Forbidden"), "{resp2}");
        assert!(
            resp2.contains("Blocked by sandbox network allowlist"),
            "{resp2}"
        );
    }

    #[tokio::test]
    async fn proxy_forwards_allowed_connect_and_http_requests() {
        let upstream = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let upstream_port = upstream.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = upstream.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 512];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.starts_with("GET /hello") {
                        let _ = sock
                            .write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                            )
                            .await;
                    } else {
                        let _ = sock.write_all(b"tunnel-pong").await;
                    }
                });
            }
        });

        let proxy = AllowlistProxy::start_for_test(&[vec![r"^127\.0\.0\.1$".to_string()]])
            .await
            .unwrap();

        let mut connect_client = TcpStream::connect(("127.0.0.1", proxy.port()))
            .await
            .unwrap();
        let req = format!(
            "CONNECT 127.0.0.1:{upstream_port} HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\n\r\n"
        );
        connect_client.write_all(req.as_bytes()).await.unwrap();
        let mut head = [0u8; 64];
        let n = connect_client.read(&mut head).await.unwrap();
        let head_str = String::from_utf8_lossy(&head[..n]);
        assert!(
            head_str.starts_with("HTTP/1.1 200 Connection Established"),
            "{head_str}"
        );
        connect_client.write_all(b"ping").await.unwrap();
        let mut body = [0u8; 32];
        let bn = connect_client.read(&mut body).await.unwrap();
        assert_eq!(&body[..bn], b"tunnel-pong");

        let mut http_client = TcpStream::connect(("127.0.0.1", proxy.port()))
            .await
            .unwrap();
        let http_req = format!(
            "GET http://127.0.0.1:{upstream_port}/hello HTTP/1.1\r\nHost: 127.0.0.1:{upstream_port}\r\n\r\n"
        );
        http_client.write_all(http_req.as_bytes()).await.unwrap();
        let mut http_resp = String::new();
        http_client.read_to_string(&mut http_resp).await.unwrap();
        assert!(
            http_resp.contains("200 OK") && http_resp.ends_with("ok"),
            "{http_resp}"
        );

        server.abort();
    }
}
