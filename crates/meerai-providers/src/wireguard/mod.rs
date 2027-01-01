mod config;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use meerai_common::llm_network::WireGuardSource;
use meerai_common::providers::RuntimeProviderState;
use meerai_common::secrets::SecretStore;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use wgproxyrs::config::resolve_mtu;
use wgproxyrs::proxy::{ProxyAuth, ProxyCtx, handle_http};
use wgproxyrs::stack::{EngineConfig, EngineHandle, PeerTunnel, spawn_engine};
use wgproxyrs::tunnel::{UdpTransport, WgTunnel};
use zeroize::Zeroizing;

pub use config::import_config;
use config::{ZeroizeConfig, parse_config, read_config_file, unicast};

const MISSING_CONFIG: &str = "no WireGuard configuration in this profile vault";
const HANDSHAKE_WAIT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const MAX_HEADER_BYTES: usize = 16 * 1024;

#[derive(Debug)]
pub(crate) enum WireGuardStartError {
    MissingConfig,
    InvalidConfig,
    Runtime,
}

#[derive(Clone)]
enum TunnelState {
    Starting,
    Ready(EngineHandle),
    Failed,
}

struct RunningEngine {
    handle: EngineHandle,
    join: Option<std::thread::JoinHandle<()>>,
}

struct TunnelEntry {
    runtime: Weak<std::sync::RwLock<RuntimeProviderState>>,
    tunnel: Weak<WireGuardTunnel>,
}

static TUNNELS: OnceLock<Mutex<Vec<TunnelEntry>>> = OnceLock::new();

pub(crate) struct WireGuardTunnel {
    proxy_addr: SocketAddr,
    proxy_user: String,
    proxy_pass: Zeroizing<String>,
    shutdown: Arc<AtomicBool>,
    shutdown_tx: watch::Sender<bool>,
    failed: Arc<AtomicBool>,
    engine: Arc<Mutex<Option<RunningEngine>>>,
    init_task: JoinHandle<()>,
    task: JoinHandle<()>,
}

impl WireGuardTunnel {
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn proxy_addr(&self) -> SocketAddr {
        self.proxy_addr
    }

    pub(crate) fn is_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    pub(crate) fn reqwest_proxy(&self) -> reqwest::Result<reqwest::Proxy> {
        Ok(reqwest::Proxy::all(format!("http://{}", self.proxy_addr))?
            .basic_auth(&self.proxy_user, &self.proxy_pass))
    }
}

impl Drop for WireGuardTunnel {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let _ = self.shutdown_tx.send(true);
        self.init_task.abort();
        self.task.abort();
        let running = self.engine.lock().ok().and_then(|mut slot| slot.take());
        if let Some(mut running) = running {
            running.handle.stop();
            if let Some(join) = running.join.take() {
                let _ = join.join();
            }
        }
    }
}

pub(crate) fn tunnel_for(
    runtime: &Arc<std::sync::RwLock<RuntimeProviderState>>,
    secrets: &dyn SecretStore,
    source: &WireGuardSource,
) -> std::result::Result<Arc<WireGuardTunnel>, WireGuardStartError> {
    let registry = TUNNELS.get_or_init(|| Mutex::new(Vec::new()));
    let mut entries = registry.lock().map_err(|_| WireGuardStartError::Runtime)?;
    entries.retain(|entry| {
        entry.runtime.strong_count() > 0
            && entry
                .tunnel
                .upgrade()
                .is_some_and(|tunnel| !tunnel.is_failed())
    });
    let target = Arc::as_ptr(runtime);
    for entry in &*entries {
        if Weak::as_ptr(&entry.runtime) == target
            && let Some(tunnel) = entry.tunnel.upgrade()
        {
            return Ok(tunnel);
        }
    }

    let raw = match source {
        WireGuardSource::Vault => secrets.read_wireguard_config().map_err(|err| {
            if err.to_string().contains(MISSING_CONFIG) {
                WireGuardStartError::MissingConfig
            } else {
                WireGuardStartError::InvalidConfig
            }
        })?,
        WireGuardSource::File(path) => read_config_file(path).map_err(|err| {
            let not_found = err.chain().any(|cause| {
                cause
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
            });
            if not_found {
                WireGuardStartError::MissingConfig
            } else {
                WireGuardStartError::InvalidConfig
            }
        })?,
    };
    let config = parse_config(&raw).map_err(|_| WireGuardStartError::InvalidConfig)?;
    drop(raw);

    let handle = tokio::runtime::Handle::try_current().map_err(|_| WireGuardStartError::Runtime)?;
    let tunnel = start_tunnel(&handle, config).map_err(|_| WireGuardStartError::Runtime)?;
    entries.push(TunnelEntry {
        runtime: Arc::downgrade(runtime),
        tunnel: Arc::downgrade(&tunnel),
    });
    Ok(tunnel)
}

fn generate_proxy_auth() -> Result<(String, Zeroizing<String>)> {
    let mut secret = Zeroizing::new([0u8; 24]);
    getrandom::fill(&mut *secret).map_err(|err| anyhow!("cannot generate proxy secret: {err}"))?;
    let pass = Zeroizing::new(URL_SAFE_NO_PAD.encode(*secret));
    Ok(("meerai".to_string(), pass))
}

fn start_tunnel(
    runtime: &tokio::runtime::Handle,
    config: ZeroizeConfig,
) -> Result<Arc<WireGuardTunnel>> {
    let std_listener = std::net::TcpListener::bind("127.0.0.1:0")
        .context("cannot bind local WireGuard proxy listener")?;
    std_listener
        .set_nonblocking(true)
        .context("cannot configure local WireGuard proxy listener")?;
    let proxy_addr = std_listener.local_addr()?;
    let _guard = runtime.enter();
    let listener = TcpListener::from_std(std_listener)
        .context("cannot register local WireGuard proxy listener")?;

    let (proxy_user, proxy_pass) = generate_proxy_auth()?;
    let auth = ProxyAuth {
        user: proxy_user.clone(),
        pass: (*proxy_pass).clone(),
    };
    let shutdown = Arc::new(AtomicBool::new(false));
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let failed = Arc::new(AtomicBool::new(false));
    let engine = Arc::new(Mutex::new(None));

    let (state_tx, state_rx) = watch::channel(TunnelState::Starting);
    let init_shutdown = Arc::clone(&shutdown);
    let mut init_shutdown_rx = shutdown_rx.clone();
    let init_failed = Arc::clone(&failed);
    let init_engine = Arc::clone(&engine);
    let init_task = runtime.spawn(async move {
        match init_engine_handle(config, init_shutdown, &mut init_shutdown_rx, init_engine).await {
            Ok(Some(handle)) => {
                let _ = state_tx.send(TunnelState::Ready(handle));
            }
            Ok(None) | Err(_) => {
                init_failed.store(true, Ordering::Release);
                let _ = state_tx.send(TunnelState::Failed);
            }
        }
    });

    let permits = Arc::new(tokio::sync::Semaphore::new(64));
    let task = runtime.spawn(async move {
        loop {
            let stream = tokio::select! {
                biased;
                _ = shutdown_rx.wait_for(|shutting_down| *shutting_down) => break,
                accepted = listener.accept() => match accepted {
                    Ok((stream, _)) => stream,
                    Err(_) => break,
                },
            };
            let permit = tokio::select! {
                biased;
                _ = shutdown_rx.wait_for(|shutting_down| *shutting_down) => break,
                res = Arc::clone(&permits).acquire_owned() => match res {
                    Ok(permit) => permit,
                    Err(_) => break,
                },
            };
            let auth = auth.clone();
            let mut rx = state_rx.clone();
            let mut conn_shutdown = shutdown_rx.clone();
            tokio::spawn(async move {
                let _permit = permit;
                tokio::select! {
                    biased;
                    _ = conn_shutdown.wait_for(|shutting_down| *shutting_down) => {}
                    _ = serve_connection(stream, auth, &mut rx) => {}
                }
            });
        }
    });

    Ok(Arc::new(WireGuardTunnel {
        proxy_addr,
        proxy_user,
        proxy_pass,
        shutdown,
        shutdown_tx,
        failed,
        engine,
        init_task,
        task,
    }))
}

async fn init_engine_handle(
    config: ZeroizeConfig,
    shutdown: Arc<AtomicBool>,
    shutdown_rx: &mut watch::Receiver<bool>,
    engine_slot: Arc<Mutex<Option<RunningEngine>>>,
) -> Result<Option<EngineHandle>> {
    if shutdown.load(Ordering::Acquire) {
        return Ok(None);
    }
    let peer = &config.peers[0];
    let peer_addr = if let Some(addr) = peer.endpoint_addr() {
        addr
    } else {
        let lookup = tokio::select! {
            biased;
            _ = shutdown_rx.wait_for(|shutting_down| *shutting_down) => return Ok(None),
            res = tokio::net::lookup_host(&peer.endpoint) => res,
        };
        lookup
            .context("cannot resolve WireGuard endpoint")?
            .find(|addr| addr.port() != 0 && unicast(addr.ip()))
            .context("no usable address for WireGuard endpoint")?
    };

    if shutdown.load(Ordering::Acquire) {
        return Ok(None);
    }

    let listen_port = config.interface.listen_port.unwrap_or(0);
    let bind = match peer_addr {
        SocketAddr::V4(_) => SocketAddr::from(([0, 0, 0, 0], listen_port)),
        SocketAddr::V6(_) => SocketAddr::from(([0u16; 8], listen_port)),
    };
    let transport =
        UdpTransport::new(bind, peer_addr).context("cannot open WireGuard UDP socket")?;
    let tunnel = WgTunnel::new(
        config.interface.private_key,
        peer.public_key,
        peer.preshared_key,
        peer.persistent_keepalive,
        Box::new(transport),
    );
    let addresses = config.interface.addresses.clone();
    let dns_servers = config.interface.dns.clone();
    let mtu = resolve_mtu(None, config.interface.mtu) as usize;
    let allowed_ips = peer.allowed_ips.clone();
    let endpoint = peer.endpoint.clone();
    drop(config);

    let (handle, join) = spawn_engine(
        vec![PeerTunnel {
            tunnel,
            allowed_ips,
            endpoint,
        }],
        EngineConfig {
            addresses,
            dns_servers,
            mtu,
        },
    );

    {
        let mut slot = engine_slot
            .lock()
            .map_err(|_| anyhow!("WireGuard engine lock poisoned"))?;
        if !shutdown.load(Ordering::Acquire) {
            *slot = Some(RunningEngine {
                handle: handle.clone(),
                join: Some(join),
            });
            return Ok(Some(handle));
        }
    }
    handle.stop();
    let _ = join.join();
    Ok(None)
}

async fn serve_connection(
    mut stream: TcpStream,
    auth: ProxyAuth,
    state_rx: &mut watch::Receiver<TunnelState>,
) {
    let deadline = tokio::time::Instant::now() + HANDSHAKE_WAIT;
    let handle = loop {
        let current = state_rx.borrow().clone();
        match current {
            TunnelState::Ready(handle) => {
                if handle.is_up() || tokio::time::Instant::now() >= deadline {
                    break Some(handle);
                }
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                tokio::time::sleep(remaining.min(POLL_INTERVAL)).await;
            }
            TunnelState::Failed => break None,
            TunnelState::Starting => {
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining.is_zero() {
                    break None;
                }
                let _ = tokio::time::timeout(remaining, state_rx.changed()).await;
            }
        }
    };
    match handle {
        Some(handle) => {
            let ctx = ProxyCtx::new(handle).with_auth(Some(auth));
            let _ = handle_http(stream, ctx).await;
        }
        None => {
            reject_unready(&mut stream, &auth).await;
        }
    }
}

async fn reject_unready(stream: &mut TcpStream, auth: &ProxyAuth) {
    let mut buf = Vec::with_capacity(4096);
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") && buf.len() < MAX_HEADER_BYTES {
        match tokio::time::timeout(Duration::from_secs(2), stream.read(&mut byte)).await {
            Ok(Ok(1)) => buf.push(byte[0]),
            _ => return,
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let mut lines = text.lines();
    let method = lines
        .next()
        .unwrap_or("")
        .split_whitespace()
        .next()
        .unwrap_or("");
    if method != "CONNECT" {
        let _ = stream
            .write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n")
            .await;
        return;
    }
    let authorized = lines
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("proxy-authorization")
                .then_some(value.trim())
        })
        .next()
        .is_some_and(|value| auth.matches_basic_header(value));
    if !authorized {
        let _ = stream
            .write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"meerai\"\r\nContent-Length: 0\r\n\r\n")
            .await;
        return;
    }
    let _ = stream
        .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
        .await;
}
