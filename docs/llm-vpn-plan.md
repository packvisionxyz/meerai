# VPN routing for LLM requests

Use this guide to route native MeerAI model requests through a VPN and verify what happens when a VPN disconnects.

| | |
| --- | --- |
| **Status** | Implemented for both a local HTTP CONNECT proxy (`mode: require_proxy`) and an embedded rootless WireGuard client (`mode: wireguard`). Verified against the tree on 2026-12-15. Live VPN qualification remains planned. |
| **Audience** | Operators, contributors and security reviewers |
| **Scope** | Native inference in the CLI, TUI, browser Agent and Hub |
| **Related** | [Setup](../README.md#require-a-local-proxy-or-wireguard-tunnel-for-llm-requests) · [Agent and Hub](agent-vs-hub.md) · [Threat model](threat-model.md#218-native-llm-proxy) |

## 1. Overview

A host VPN can carry model requests without a MeerAI setting. The route
must cover the destination on the machine that runs MeerAI. For a remote
browser session, this means the server. To reach a private model, first
try its HTTPS endpoint over the existing VPN with dedicated credentials.

To select inference traffic separately, set `llm_network` in `config.yml` as
described in the [setup guide](../README.md#require-a-local-proxy-or-wireguard-tunnel-for-llm-requests):

- `mode: require_proxy` uses an operator-supplied loopback HTTP CONNECT proxy:
  ```text
  MeerAI → loopback CONNECT proxy → VPN tunnel → VPN gateway → HTTPS provider
  ```
- `mode: wireguard` runs an embedded userspace WireGuard client (`wgproxyrs`)
  per profile without creating an OS tunnel interface, changing host routes, or
  requiring elevated privileges:
  ```text
  MeerAI → authenticated loopback CONNECT → userspace WireGuard (boringtun + smoltcp) → UDP peer → HTTPS provider
  ```

## 2. Implemented

### 2.1 Profile policy

[Agent startup](../meerai-cli/src/main.rs) and [profile startup](../crates/meerai-engine/src/runtime.rs)
load the [policy](../crates/meerai-common/src/llm_network.rs) into the
[provider catalog](../crates/meerai-common/src/providers.rs) once. The
policy applies to every remote provider in that profile. Local `ollama` and
`llama-cpp` providers bypass `llm_network` and connect directly. A model switch,
provider selection, retry or child request cannot clear it. The two profiles can
use independent policies, listeners and WireGuard configurations in the same process.

| State at startup | Result |
| --- | --- |
| File absent | The existing HTTP client retains its defaults and environment proxy settings. |
| File invalid or unreadable | Remote client creation fails. A safe diagnostic identifies the affected profile. Local history and local `ollama`/`llama-cpp` providers remain available. |
| `mode: require_proxy` | The client uses the specified loopback listener for remote native model calls. HTTP destinations and redirects fail. |
| `mode: wireguard` | The profile loads the WireGuard config from `llm_network.config` (if set in `config.yml`) or from the profile vault, and starts a per-profile userspace WireGuard tunnel for remote native model calls. Missing or invalid configs block remote inference permanently. |

The policy file is separate from `providers.yml`. Catalog parsing can fall
back to bundled provider definitions after a warning. It cannot change the
network policy. The [turn loop](../crates/meerai-agents/src/multi_turn_agent/turn.rs)
treats configuration denials (`InferenceBlocked`) as permanent errors. Connection failures can
retry through the same proxy or tunnel.

### 2.2 WireGuard configuration and userspace client

WireGuard configurations can be read from `llm_network.config` in
`config.yml` (`config: <path>`, resolved relative to the profile config
directory, `~/...`, or as an absolute path) or stored encrypted via the
[CLI config commands](../meerai-cli/src/cli.rs) (`config [--hub] import-wireguard <PATH> [--replace]` and `remove-wireguard --yes`):

- [WireGuard config validation](../crates/meerai-providers/src/wireguard/config.rs)
  accepts one `[Interface]` section and one `[Peer]` section, requires valid
  keys, a unicast IPv4 `Address` (plus optional IPv6), a reachable `DNS`
  server inside `AllowedIPs`, and a valid `Endpoint`, while rejecting
  `wg-quick` shell/routing directives (`PreUp`, `PostUp`, `Table`).
- When imported, configurations are encrypted in the profile's [AEAD vault](../crates/meerai-providers/src/secrets/vault.rs)
  (`vault.wireguard.v1`), isolated between Agent and Hub, and excluded from
  `config export` and provider secret listings. Plaintext keys are zeroized in memory.
- [The WireGuard tunnel manager](../crates/meerai-providers/src/wireguard/mod.rs)
  starts one shared `wgproxyrs` (`boringtun` + `smoltcp`) engine per profile
  lifetime, bound to an ephemeral `127.0.0.1:0` CONNECT listener protected by
  per-tunnel random HTTP Basic `ProxyAuth` credentials. DNS queries resolve
  through the tunnel against the configured `DNS` server. When all provider
  clients for a profile are dropped, the tunnel and listener shut down.

### 2.3 Transport

The [streamer](../crates/meerai-engine/src/streamer.rs) serves chat and
[compaction](../crates/meerai-agents/src/multi_turn_agent/compaction.rs).
The [Hub writer](../meerai-cli/src/instruction_writer.rs) uses a separate
cache for instructions and summaries. Both use the
[provider factory](../crates/meerai-providers/src/providers.rs).
The [shared builder](../crates/meerai-providers/src/network.rs) keeps
`genai` connection pooling and HTTP/2 defaults. It applies a ten-second
connect timeout in both `require_proxy` and `wireguard` modes. This limit
covers connection setup. It does not set a total time limit on generation.

The proxy or embedded WireGuard listener receives a [CONNECT](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.3.6)
request for the provider host and port. MeerAI verifies the provider TLS
certificate inside the tunnel. See the [trust limits](threat-model.md#218-native-llm-proxy).
[OAuth](../crates/meerai-providers/src/oauth/token.rs) and
[model discovery](../crates/meerai-providers/src/models.rs) use separate clients.
No event, session or database migration is necessary.

### 2.4 Local checks

The test suite uses synthetic prompts and credentials. It can run without
a live provider or external VPN. The network tests require loopback sockets.

| Test | Coverage |
| --- | --- |
| [Configuration](../crates/meerai-common/src/llm_network.rs) | Missing, malformed and unreadable files, loopback validation, strict `mode: wireguard` validation, startup snapshots and profile separation. |
| [Vault & WireGuard config](../crates/meerai-providers/src/secrets/vault.rs) | Encrypted WireGuard storage, tampering and wrong-passphrase rejection, Agent/Hub isolation, and reset handling. |
| [Transport (proxy)](../crates/meerai-providers/src/network/tests.rs) | TLS through CONNECT with a test certificate, streaming and non-streaming responses, redirects, untrusted certificates, HTTP rejection, stalled and closed proxies. |
| [Transport (WireGuard)](../crates/meerai-providers/src/wireguard/tests.rs) | Userspace `boringtun` + `smoltcp` peer with in-tunnel DNS and TLS origin, streaming/non-streaming chat, 407 auth enforcement, redirects, untrusted TLS, HTTP rejection, simulated outage/recovery with zero direct fallback, and profile lifecycle cleanup. |
| [Headless CLI](../meerai-cli/tests/llm_network.rs) | NDJSON, exit codes, proxy refusal, missing/unreachable WireGuard fail-closed checks, competing environment settings, invalid user policy, project isolation and default HTTP behavior. |
| [Hub writer](../meerai-cli/src/instruction_writer.rs) | The web-enabled CLI checks instructions and summaries across a model change. |
| [Turn recovery](../crates/meerai-agents/src/multi_turn_agent/tests/provider.rs) | Simulated stream interruption, partial output discard and retry. |

```sh
make verify
cargo test -p meerai-cli --features web --bin meerai hub_instructions_and_summaries
```

## 3. Planned

### 3.1 Live VPN qualification

Qualify each deployment independently. A successful CONNECT cannot prove
that an external proxy uses the VPN. Record the OS, mode (`require_proxy`
or `wireguard`), tunnel, expected VPN exit address or private subnet, and
observations for each check. No live setup has been certified on macOS,
Linux or Windows.

1. Use a controlled HTTPS test provider and a live [WireGuard](https://www.wireguard.com/)
   gateway.
   - For `mode: require_proxy`, configure the proxy to resolve names and open
     outbound connections only through the VPN across both IP families, and
     confirm the routes include the required destinations.
   - For `mode: wireguard`, either set `llm_network.config: /path/to/client.conf`
     in `config.yml` or import the client `.conf` with
     `meerai config [--hub] import-wireguard <PATH>` and set
     `llm_network: { mode: wireguard }` in `config.yml` (prefer a literal IP
     `Endpoint` and confirm `DNS` and `AllowedIPs` cover the test provider).
2. Set `TEST_PROVIDER` and `TEST_MODEL` to the test IDs. Run the following
   command on the MeerAI host.

   ```sh
   meerai --provider "${TEST_PROVIDER:?}" --model "${TEST_MODEL:?}" --prompt "Reply with OK" --json
   ```

3. Confirm the completed turn and expected source address at the provider.
   Verify tunnel traffic using WireGuard peer handshake and transfer counters
   (`wg show`), tunnel/host interface byte counters, and provider or gateway
   access logs. Avoid TLS key export and storage of packet payloads.
4. Exercise the TUI, browser Agent, native subagents, compaction, Hub workers
   and summaries. Give the profiles separate listeners or WireGuard configs.
   Check each gateway or proxy log for the expected destinations. Confirm
   unrelated tools retain their routes.
5. In an isolated test setup, stop the peer or disconnect the tunnel during a
   streamed reply. Keep the test origin reachable directly from the host (and,
   for `require_proxy`, keep the proxy running). The call must fail. No direct
   provider connection or provider DNS query may escape over IPv4 or IPv6.
   Check retries and replay for partial output.
6. Restore the peer or tunnel. Confirm a new request succeeds. Change the proxy
   or update the WireGuard config (`import-wireguard --replace`), restart
   MeerAI and verify the new route is used.

A deployment will qualify only after all checks pass. If an external proxy
can use a direct route during an outage, keep the deployment disabled. To
roll back, stop MeerAI and remove `llm_network` from `config.yml` (and optionally run
`meerai config [--hub] remove-wireguard --yes`). Restart only when normal
host routing is acceptable.
