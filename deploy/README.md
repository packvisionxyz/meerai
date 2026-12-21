# Headless deployment templates

These templates run `meerai daemon start` behind a TLS-terminating proxy or
Cloudflare Tunnel. The daemon binds loopback only. Remote and tunnel exposure
fail closed without a strong operator secret, a Bearer token
(`MEERAI_API_TOKEN` or the `api_token` keychain slot), or Cloudflare Access.

| File | Use |
| --- | --- |
| `meerai.service` | systemd unit (Linux VPS) |
| `meerai.env.example` | Environment file for the systemd unit (mode `0600`) |
| `com.meerai.daemon.plist` | launchd agent (macOS) |
| `docker-compose.yml` | Docker Compose service |
| `Caddyfile` | Caddy reverse proxy with automatic HTTPS |
| `nginx.conf` | Nginx reverse proxy with SSE-friendly settings |
| `cloudflared-config.yml` | Named Cloudflare Tunnel ingress |

## Steps

1. Set `MEERAI_PUBLIC_ORIGINS` to your exact `https://` origin.
2. Set a strong `MEERAI_SERVE_SECRET` or `MEERAI_API_TOKEN`. The default
   secret `12345678` is refused for non-local exposure.
3. On a headless host without an OS keychain, set
   `MEERAI_VAULT_PASSPHRASE` and `MEERAI_HUB_VAULT_PASSPHRASE`. Startup fails
   closed when an initialized passphrase vault cannot be opened.
4. Install one service template and one proxy or tunnel template.
5. Point the Flutter desktop Remote Server URL at your `https://` origin, or
   use the Bearer token from the `api_token` slot.

Webhooks at `POST /api/hub/hooks/{id}` keep per-trigger secret auth. Behind
Cloudflare Access, add a scoped bypass rule for that path only.
