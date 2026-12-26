#![allow(dead_code)]

use std::collections::VecDeque;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::task::{Context, Poll};
use std::time::{Duration, Instant as StdInstant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use genai::adapter::AdapterKind;
use genai::resolver::{AuthData, Endpoint};
use genai::{ModelIden, ServiceTarget};
use meerai_common::profile::{RuntimePaths, RuntimeProfile};
use meerai_common::providers::{ProviderCatalog, RuntimeProviderState};
use meerai_common::settings::AppSettings;
use smoltcp::iface::{Config as SmolConfig, Interface, SocketHandle, SocketSet};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant as SmolInstant;
use smoltcp::wire::{HardwareAddress, IpCidr, Ipv4Address};
use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf,
};
use tokio::sync::mpsc;
use tokio_rustls::{TlsAcceptor, rustls};
use wgproxyrs::keys::public_from_private;
use wgproxyrs::stack::PacketDevice;
use wgproxyrs::tunnel::{Transport, WgTunnel};

use super::*;

const CLIENT_IP: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 2);
const PEER_IP: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 1);
const ORIGIN_IP: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 10);

fn keypair() -> ([u8; 32], [u8; 32]) {
    let mut private = [0u8; 32];
    getrandom::fill(&mut private).unwrap();
    private[0] &= 248;
    private[31] &= 127;
    private[31] |= 64;
    let public = public_from_private(&private);
    (private, public)
}

fn certificate() -> (TlsAcceptor, reqwest::Certificate) {
    let key =
        rcgen::generate_simple_self_signed(vec!["model.invalid".into(), ORIGIN_IP.to_string()])
            .unwrap();
    let cert = key.cert.der().clone();
    let root = reqwest::Certificate::from_der(&cert).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(
        rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![cert],
        rustls::pki_types::PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
    )
    .unwrap();
    (TlsAcceptor::from(Arc::new(config)), root)
}

struct PeerUdpTransport {
    socket: UdpSocket,
    client: Option<SocketAddr>,
    paused: Arc<AtomicBool>,
}

impl Transport for PeerUdpTransport {
    fn send(&mut self, packet: &[u8]) -> io::Result<()> {
        if self.paused.load(Ordering::Relaxed) {
            return Ok(());
        }
        if let Some(client) = self.client {
            self.socket.send_to(packet, client).map(|_| ())
        } else {
            Ok(())
        }
    }

    fn recv(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        match self.socket.recv_from(buf) {
            Ok((n, src)) => {
                if self.paused.load(Ordering::Relaxed) {
                    return Ok(None);
                }
                match self.client {
                    None => self.client = Some(src),
                    Some(existing) if existing != src => return Ok(None),
                    Some(_) => {}
                }
                Ok(Some(n))
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(err) => Err(err),
        }
    }
}

struct ChannelStream {
    tx: Option<mpsc::UnboundedSender<Vec<u8>>>,
    rx: mpsc::UnboundedReceiver<Vec<u8>>,
    pending: Vec<u8>,
    offset: usize,
}

impl AsyncRead for ChannelStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.offset < self.pending.len() {
            let n = (self.pending.len() - self.offset).min(buf.remaining());
            buf.put_slice(&self.pending[self.offset..self.offset + n]);
            self.offset += n;
            if self.offset == self.pending.len() {
                self.pending.clear();
                self.offset = 0;
            }
            return Poll::Ready(Ok(()));
        }
        match self.rx.poll_recv(cx) {
            Poll::Ready(Some(chunk)) => {
                let n = chunk.len().min(buf.remaining());
                buf.put_slice(&chunk[..n]);
                if n < chunk.len() {
                    self.pending = chunk[n..].to_vec();
                    self.offset = 0;
                }
                Poll::Ready(Ok(()))
            }
            Poll::Ready(None) => Poll::Ready(Ok(())),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl AsyncWrite for ChannelStream {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let Some(tx) = &self.tx else {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "stream shut down",
            )));
        };
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        Poll::Ready(
            tx.send(buf.to_vec())
                .map(|()| buf.len())
                .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "peer closed")),
        )
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.tx = None;
        Poll::Ready(Ok(()))
    }
}

struct PeerTcpConn {
    handle: SocketHandle,
    bridge: Option<TcpBridge>,
}

struct TcpBridge {
    to_async: mpsc::UnboundedSender<Vec<u8>>,
    from_async: mpsc::UnboundedReceiver<Vec<u8>>,
    staging: VecDeque<u8>,
    async_gone: bool,
    fin_sent: bool,
}

#[derive(Clone, Copy)]
enum MockReply {
    Json,
    Stream,
    Redirect,
}

struct TestPeer {
    client_conf: Vec<u8>,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    root_cert: reqwest::Certificate,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl TestPeer {
    fn spawn(replies: Vec<MockReply>, initially_paused: bool) -> Self {
        let (client_priv, client_pub) = keypair();
        let (peer_priv, peer_pub) = keypair();
        let (psk, _) = keypair();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let endpoint = socket.local_addr().unwrap();
        let paused = Arc::new(AtomicBool::new(initially_paused));
        let stop = Arc::new(AtomicBool::new(false));
        let (tls, root_cert) = certificate();

        let client_conf = format!(
            "[Interface]\nPrivateKey = {}\nAddress = {CLIENT_IP}/32\nDNS = {PEER_IP}\n\
             [Peer]\nPublicKey = {}\nPreSharedKey = {}\nEndpoint = {endpoint}\nAllowedIPs = 0.0.0.0/0\n",
            STANDARD.encode(client_priv),
            STANDARD.encode(peer_pub),
            STANDARD.encode(psk),
        )
        .into_bytes();

        let transport = Box::new(PeerUdpTransport {
            socket,
            client: None,
            paused: Arc::clone(&paused),
        });
        let rt_handle = tokio::runtime::Handle::current();
        let thread_stop = Arc::clone(&stop);
        let reply_queue = Arc::new(std::sync::Mutex::new(VecDeque::from(replies)));

        let thread = std::thread::Builder::new()
            .name("wg-test-peer".into())
            .spawn(move || {
                let epoch = StdInstant::now();
                let now = || SmolInstant::from_millis(epoch.elapsed().as_millis() as i64);
                let mut tunn = WgTunnel::new(peer_priv, client_pub, Some(psk), None, transport);
                let mut device = PacketDevice::with_mtu(1280);
                let mut iface =
                    Interface::new(SmolConfig::new(HardwareAddress::Ip), &mut device, now());
                iface.set_any_ip(true);
                iface.update_ip_addrs(|addrs| {
                    let _ = addrs.push(IpCidr::new(PEER_IP.into(), 32));
                });
                let _ = iface
                    .routes_mut()
                    .add_default_ipv4_route(Ipv4Address::UNSPECIFIED);

                let mut sockets = SocketSet::new(Vec::new());
                let mut dns_sock = udp::Socket::new(
                    udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 8], vec![0u8; 4096]),
                    udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 8], vec![0u8; 4096]),
                );
                dns_sock.bind(53).unwrap();
                let dns_handle = sockets.add(dns_sock);

                let listen_443 = |sockets: &mut SocketSet<'_>| {
                    let mut sock = tcp::Socket::new(
                        tcp::SocketBuffer::new(vec![0u8; 65536]),
                        tcp::SocketBuffer::new(vec![0u8; 65536]),
                    );
                    sock.listen(443).unwrap();
                    PeerTcpConn {
                        handle: sockets.add(sock),
                        bridge: None,
                    }
                };
                let mut conns: Vec<PeerTcpConn> =
                    (0..4).map(|_| listen_443(&mut sockets)).collect();
                let mut inbound = Vec::new();

                while !thread_stop.load(Ordering::Relaxed) {
                    inbound.clear();
                    tunn.poll(&mut inbound);
                    for packet in inbound.drain(..) {
                        device.push_rx(packet);
                    }
                    iface.poll(now(), &mut device, &mut sockets);
                    for packet in device.drain_tx() {
                        tunn.encapsulate_ip(&packet);
                    }

                    let dns = sockets.get_mut::<udp::Socket>(dns_handle);
                    while dns.can_recv() {
                        if let Ok((data, meta)) = dns.recv() {
                            let query = data.to_vec();
                            if let Some(response) = build_dns_response(&query, ORIGIN_IP) {
                                let _ = dns.send_slice(&response, meta.endpoint);
                            }
                        }
                    }

                    let mut replaced = Vec::new();
                    for (idx, conn) in conns.iter_mut().enumerate() {
                        let sock = sockets.get_mut::<tcp::Socket>(conn.handle);
                        if conn.bridge.is_none()
                            && matches!(
                                sock.state(),
                                tcp::State::Established | tcp::State::CloseWait
                            )
                        {
                            let (to_async, rx_async) = mpsc::unbounded_channel();
                            let (tx_async, from_async) = mpsc::unbounded_channel();
                            let stream = ChannelStream {
                                tx: Some(tx_async),
                                rx: rx_async,
                                pending: Vec::new(),
                                offset: 0,
                            };
                            let tls = tls.clone();
                            let queue = Arc::clone(&reply_queue);
                            rt_handle.spawn(async move {
                                let Ok(tls_stream) = tls.accept(stream).await else {
                                    return;
                                };
                                serve_mock_http(tls_stream, queue).await;
                            });
                            conn.bridge = Some(TcpBridge {
                                to_async,
                                from_async,
                                staging: VecDeque::new(),
                                async_gone: false,
                                fin_sent: false,
                            });
                        }

                        if let Some(bridge) = conn.bridge.as_mut() {
                            while sock.can_recv() {
                                let mut buf = vec![0u8; 16384];
                                match sock.recv_slice(&mut buf) {
                                    Ok(n) if n > 0 => {
                                        buf.truncate(n);
                                        if bridge.to_async.send(buf).is_err() {
                                            break;
                                        }
                                    }
                                    _ => break,
                                }
                            }
                            if !bridge.async_gone {
                                loop {
                                    match bridge.from_async.try_recv() {
                                        Ok(chunk) => bridge.staging.extend(chunk),
                                        Err(mpsc::error::TryRecvError::Empty) => break,
                                        Err(mpsc::error::TryRecvError::Disconnected) => {
                                            bridge.async_gone = true;
                                            break;
                                        }
                                    }
                                }
                            }
                            while sock.can_send() && !bridge.staging.is_empty() {
                                let (front, _) = bridge.staging.as_slices();
                                match sock.send_slice(front) {
                                    Ok(n) => {
                                        bridge.staging.drain(..n);
                                    }
                                    Err(_) => break,
                                }
                            }
                            if bridge.async_gone && bridge.staging.is_empty() && !bridge.fin_sent {
                                sock.close();
                                bridge.fin_sent = true;
                            }
                        }

                        if sock.state() == tcp::State::Closed {
                            replaced.push(idx);
                        }
                    }
                    for idx in replaced {
                        let old = conns[idx].handle;
                        sockets.remove(old);
                        conns[idx] = listen_443(&mut sockets);
                    }

                    std::thread::sleep(Duration::from_millis(1));
                }
            })
            .unwrap();

        Self {
            client_conf,
            paused,
            stop,
            root_cert,
            thread: Some(thread),
        }
    }
}

impl Drop for TestPeer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn serve_mock_http<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    replies: Arc<std::sync::Mutex<VecDeque<MockReply>>>,
) {
    let mut io = BufReader::new(stream);
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        let mut line = String::new();
        match io.read_line(&mut line).await {
            Ok(0) | Err(_) => return,
            Ok(_) => headers.push_str(&line),
        }
    }
    let lower = headers.to_ascii_lowercase();
    let len: usize = lower
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; len];
    if io.read_exact(&mut body).await.is_err() {
        return;
    }

    let reply = replies
        .lock()
        .unwrap()
        .pop_front()
        .unwrap_or(MockReply::Json);
    let (status, content_type, payload) = match reply {
        MockReply::Json => (
            "200 OK",
            "application/json",
            r#"{"choices":[{"message":{"role":"assistant","content":"wg-ok"},"finish_reason":"stop"}]}"#,
        ),
        MockReply::Stream => (
            "200 OK",
            "text/event-stream",
            "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"wg-stream\"}}]}\n\ndata: [DONE]\n\n",
        ),
        MockReply::Redirect => (
            "307 Temporary Redirect",
            "text/plain\r\nLocation: https://other.invalid/",
            "",
        ),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let _ = io.get_mut().write_all(response.as_bytes()).await;
    let _ = io.get_mut().shutdown().await;
}

fn build_dns_response(query: &[u8], answer: Ipv4Addr) -> Option<Vec<u8>> {
    if query.len() < 12 {
        return None;
    }
    let mut pos = 12;
    let mut labels = Vec::new();
    loop {
        let len = *query.get(pos)? as usize;
        pos += 1;
        if len == 0 {
            break;
        }
        let label = query.get(pos..pos + len)?;
        labels.push(String::from_utf8_lossy(label).into_owned());
        pos += len;
    }
    let question_end = pos + 4;
    if query.len() < question_end {
        return None;
    }
    let qtype = u16::from_be_bytes([query[pos], query[pos + 1]]);
    let known = labels.join(".") == "model.invalid" && qtype == 1;
    let mut resp = Vec::with_capacity(question_end + 16);
    resp.extend_from_slice(&query[0..2]);
    resp.extend_from_slice(if known { &[0x81, 0x80] } else { &[0x81, 0x83] });
    resp.extend_from_slice(&[0, 1]);
    resp.extend_from_slice(if known { &[0, 1] } else { &[0, 0] });
    resp.extend_from_slice(&[0, 0, 0, 0]);
    resp.extend_from_slice(&query[12..question_end]);
    if known {
        resp.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1]);
        resp.extend_from_slice(&60u32.to_be_bytes());
        resp.extend_from_slice(&[0, 4]);
        resp.extend_from_slice(&answer.octets());
    }
    Some(resp)
}

fn wireguard_runtime(profile: RuntimeProfile) -> Arc<RwLock<RuntimeProviderState>> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("config.yml"),
        "llm_network:\n  mode: wireguard\n",
    )
    .unwrap();
    let paths = RuntimePaths::for_dirs(profile, Some(dir.path().into()), None, None);
    let (catalog, warnings) = ProviderCatalog::load_for_profile_checked(&paths);
    assert!(warnings.is_empty());
    Arc::new(RwLock::new(RuntimeProviderState::from_settings(
        &AppSettings {
            active_provider: Some("openai".into()),
            ..Default::default()
        },
        catalog,
    )))
}

fn target(endpoint: &'static str) -> ServiceTarget {
    ServiceTarget {
        endpoint: Endpoint::from_static(endpoint),
        auth: AuthData::from_single("fake-key"),
        model: ModelIden::new(AdapterKind::OpenAI, "gpt-4o"),
    }
}

#[test]
fn parser_rejects_invalid_and_unsupported_configs_and_accepts_valid_shapes() {
    let (priv_k, pub_k) = keypair();
    let (psk, _) = keypair();
    let priv_b64 = STANDARD.encode(priv_k);
    let pub_b64 = STANDARD.encode(pub_k);
    let psk_b64 = STANDARD.encode(psk);

    let dual = format!(
        "\u{feff}[Interface] # header\nPrivateKey = {priv_b64}\nAddress = 10.0.0.2/32, fd00::2/128\n\
         DNS = 10.0.0.1, fd00::1\nMTU = 1392\nListenPort = 51820\n\
         ; peer section\n[Peer]\nPublicKey = {pub_b64}\nPreSharedKey = {psk_b64}\n\
         Endpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0, ::/0\nPersistentKeepalive = 25\n"
    );
    let parsed = parse_config(dual.as_bytes()).unwrap();
    assert_eq!(parsed.interface.addresses.len(), 2);
    assert_eq!(parsed.interface.dns.len(), 2);
    assert_eq!(parsed.interface.mtu, Some(1392));
    assert_eq!(parsed.peers[0].persistent_keepalive, Some(25));

    let bad_cases = [
        "[Interface]\nPrivateKey = AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\n".to_string(),
        format!(
            "[Peer]\nPublicKey = {pub_b64}\nEndpoint = 192.0.2.1:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
        format!(
            "[Interface]\nPrivateKey = {priv_b64}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\nPreUp = echo pwn\n\
             [Peer]\nPublicKey = {pub_b64}\nEndpoint = 192.0.2.1:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
        format!(
            "[Interface]\nPrivateKey = {priv_b64}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\nTable = off\n\
             [Peer]\nPublicKey = {pub_b64}\nEndpoint = 192.0.2.1:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
        format!(
            "[Interface]\nPrivateKey = AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\
             [Peer]\nPublicKey = {pub_b64}\nEndpoint = 192.0.2.1:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
        format!(
            "[Interface]\nPrivateKey = {priv_b64}\nAddress = 10.0.0.2/32\nDNS = 192.0.2.5\n\
             [Peer]\nPublicKey = {pub_b64}\nEndpoint = 192.0.2.1:51820\nAllowedIPs = 10.0.0.0/8\n"
        ),
        format!(
            "[Interface]\nPrivateKey = {priv_b64}\nAddress = 10.0.0.2/32, fd00::2/128\nDNS = 10.0.0.1\nMTU = 1200\n\
             [Peer]\nPublicKey = {pub_b64}\nEndpoint = 192.0.2.1:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
        format!(
            "[Interface]\nPrivateKey = {priv_b64}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\
             [Peer]\nPublicKey = {pub_b64}\nEndpoint = 0.0.0.0:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
        format!(
            "[Interface]\nPrivateKey = {priv_b64}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\
             [Peer]\nPublicKey = {pub_b64}\nEndpoint = 192.0.2.1:0\nAllowedIPs = 0.0.0.0/0\n"
        ),
        format!(
            "[Interface]\nPrivateKey = {priv_b64}\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\
             [Peer]\nPublicKey = {pub_b64}\nEndpoint = [fe80::1%0]:51820\nAllowedIPs = 0.0.0.0/0\n"
        ),
    ];
    for case in bad_cases {
        assert!(parse_config(case.as_bytes()).is_err(), "{case}");
    }
}
