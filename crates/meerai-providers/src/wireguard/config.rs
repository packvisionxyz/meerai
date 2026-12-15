use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::ops::{Deref, DerefMut};
use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use wgproxyrs::config::{Cidr, Config, InterfaceConfig, PeerConfig, parse_mtu};
use wgproxyrs::keys::public_from_private;
use zeroize::{Zeroize, Zeroizing};

use crate::secrets::VaultSecretStore;

const MAX_BYTES: usize = 64 * 1024;
const INTERFACE: &[&str] = &["PrivateKey", "Address", "DNS", "ListenPort", "MTU"];
const PEER: &[&str] = &[
    "PublicKey",
    "PresharedKey",
    "Endpoint",
    "AllowedIPs",
    "PersistentKeepalive",
];

pub(super) struct ZeroizeConfig(pub(super) Config);

impl Deref for ZeroizeConfig {
    type Target = Config;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ZeroizeConfig {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Drop for ZeroizeConfig {
    fn drop(&mut self) {
        self.0.interface.private_key.zeroize();
        for peer in &mut self.0.peers {
            peer.preshared_key.zeroize();
        }
    }
}

pub(super) fn read_config_file(path: &Path) -> Result<Zeroizing<Vec<u8>>> {
    ensure!(
        fs::metadata(path)?.is_file(),
        "expected a regular WireGuard config file"
    );
    let file = File::open(path).context("cannot open WireGuard config")?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= MAX_BYTES as u64,
        "expected a regular WireGuard config file up to 64 KiB"
    );
    let mut bytes = Zeroizing::new(Vec::with_capacity(MAX_BYTES + 1));
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .context("cannot read WireGuard config")?;
    Ok(bytes)
}

pub fn import_config(vault: &VaultSecretStore, path: &Path, replace: bool) -> Result<String> {
    let bytes = read_config_file(path)?;
    let config = parse_config(&bytes)?;
    let public_key = public_from_private(&config.interface.private_key);
    drop(config);
    vault.save_wireguard_config(&bytes, replace)?;
    Ok(STANDARD.encode(public_key))
}

fn fields(text: &str) -> Result<BTreeMap<&'static str, &str>> {
    let mut fields = BTreeMap::new();
    let mut section: &[&'static str] = &[];
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split_once('#').map_or(raw, |(left, _)| left).trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line.eq_ignore_ascii_case("[Interface]") && section.is_empty() {
            section = INTERFACE;
            continue;
        }
        if line.eq_ignore_ascii_case("[Peer]") && section == INTERFACE {
            section = PEER;
            continue;
        }
        let number = index + 1;
        ensure!(
            !line.starts_with('['),
            "expected one WireGuard [Interface] followed by one [Peer] (line {number})"
        );
        let (key, value) = line
            .split_once('=')
            .context("expected a WireGuard key and value")?;
        let key = section
            .iter()
            .copied()
            .find(|name| name.eq_ignore_ascii_case(key.trim()))
            .with_context(|| format!("unsupported WireGuard directive on line {number}"))?;
        let value = value.trim();
        ensure!(!value.is_empty(), "empty WireGuard {key}");
        ensure!(
            fields.insert(key, value).is_none(),
            "duplicate WireGuard {key}"
        );
    }
    Ok(fields)
}

fn decode_key(name: &'static str, value: &str) -> Result<Zeroizing<[u8; 32]>> {
    let mut key = Zeroizing::new([0; 32]);
    ensure!(
        STANDARD.decode_slice(value, &mut *key).ok() == Some(32) && *key != [0; 32],
        "invalid WireGuard {name}"
    );
    Ok(key)
}

pub(super) fn unicast(ip: IpAddr) -> bool {
    !ip.is_unspecified()
        && !ip.is_multicast()
        && !matches!(ip, IpAddr::V4(addr) if addr.is_broadcast())
}

fn valid_endpoint(endpoint: &str) -> bool {
    if let Ok(addr) = endpoint.parse::<SocketAddr>() {
        return !endpoint.contains('%') && addr.port() != 0 && unicast(addr.ip());
    }
    let Some((host, port)) = endpoint.rsplit_once(':') else {
        return false;
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    port.parse::<std::num::NonZeroU16>().is_ok()
        && port.bytes().all(|b| b.is_ascii_digit())
        && host.len() <= 253
        && host.bytes().any(|b| b.is_ascii_alphabetic())
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

pub(super) fn parse_config(bytes: &[u8]) -> Result<ZeroizeConfig> {
    ensure!(bytes.len() <= MAX_BYTES, "WireGuard config exceeds 64 KiB");
    let text = std::str::from_utf8(bytes).context("WireGuard config must be UTF-8")?;
    let fields = fields(text.trim_start_matches('\u{feff}'))?;
    let required = |name: &'static str| {
        fields
            .get(name)
            .copied()
            .with_context(|| format!("missing WireGuard {name}"))
    };
    let cidrs = |name: &'static str| -> Result<Vec<Cidr>> {
        required(name)?
            .split(',')
            .map(|item| Cidr::parse(item).map_err(|_| anyhow!("invalid WireGuard {name}")))
            .collect()
    };
    let number = |name: &'static str| -> Result<Option<u16>> {
        fields
            .get(name)
            .map(|value| {
                value
                    .parse::<u16>()
                    .map_err(|_| anyhow!("invalid WireGuard {name}"))
            })
            .transpose()
    };
    let addresses = cidrs("Address")?;
    let has_family = |ip: IpAddr| {
        addresses
            .iter()
            .any(|addr| addr.addr.is_ipv4() == ip.is_ipv4())
    };
    ensure!(
        addresses.iter().all(|addr| unicast(addr.addr))
            && addresses.iter().filter(|addr| addr.addr.is_ipv4()).count() == 1
            && addresses.len() <= 2,
        "WireGuard Address requires one IPv4 address and at most one IPv6 address"
    );
    let allowed_ips = cidrs("AllowedIPs")?;
    let mut dns = required("DNS")?
        .split(',')
        .map(|item| {
            item.trim()
                .parse::<IpAddr>()
                .ok()
                .filter(|ip| unicast(*ip))
                .context("invalid WireGuard DNS address")
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        dns.len() <= 3,
        "expected at most three WireGuard DNS addresses"
    );
    dns.retain(|ip| has_family(*ip) && allowed_ips.iter().any(|cidr| cidr.contains(*ip)));
    ensure!(
        !dns.is_empty(),
        "WireGuard DNS needs an address reachable through Address and AllowedIPs"
    );
    let endpoint = required("Endpoint")?;
    ensure!(
        valid_endpoint(endpoint),
        "invalid WireGuard Endpoint, expected a host and nonzero port"
    );
    let listen_port = number("ListenPort")?;
    let mtu = fields
        .get("MTU")
        .map(|value| parse_mtu(value).map_err(|_| anyhow!("invalid WireGuard MTU")))
        .transpose()?;
    ensure!(
        addresses.len() == 1 || !mtu.is_some_and(|value| value < 1280),
        "dual-stack WireGuard requires MTU of at least 1280"
    );
    let persistent_keepalive = number("PersistentKeepalive")?.filter(|value| *value != 0);
    let public_key = decode_key("PublicKey", required("PublicKey")?)?;
    let private_key = decode_key("PrivateKey", required("PrivateKey")?)?;
    let preshared_key = fields
        .get("PresharedKey")
        .map(|value| decode_key("PresharedKey", value))
        .transpose()?;
    Ok(ZeroizeConfig(Config {
        interface: InterfaceConfig {
            private_key: *private_key,
            addresses,
            dns,
            listen_port,
            mtu,
        },
        peers: vec![PeerConfig {
            public_key: *public_key,
            preshared_key: preshared_key.map(|key| *key),
            endpoint: endpoint.into(),
            allowed_ips,
            persistent_keepalive,
        }],
    }))
}
