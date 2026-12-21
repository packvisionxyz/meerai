# meerai-desktop

Standalone two-mode Flutter desktop app for Meerai. It supervises the headless
`meerai daemon` sidecar and renders native Agent and Hub views over HTTP/SSE.
A Rust C-ABI bridge (`rust/`) provides markdown AST, syntax highlighting,
slash commands, protocol validation, and the local Agent Terminal PTY via `dart:ffi`.

See [docs/desktop-and-remote-access.md](../docs/desktop-and-remote-access.md)
for the full specification and [deploy/README.md](../deploy/README.md) for
headless deployment templates.

## Run

```sh
make run-desktop          # current host OS
make run-desktop-macos
make run-desktop-linux
make run-desktop-windows
```

## Install

```sh
make install              # installs both meerai CLI/TUI/daemon and desktop app
make install-desktop      # installs only the desktop app (optional DESKTOP_APP_DIR=/path)
```

## Test

```sh
make desktop-test         # Rust bridge tests + flutter analyze + flutter test
```

## Layout

- `lib/features/agent/` — Agent workbench
- `lib/features/hub/` — Hub Secretary chat and inbox
- `lib/daemon/` — sidecar supervision, secrets, daemon.lock
- `lib/shell/` — tray, window, OS notifications
- `lib/ui/` — Settings modal (General, Access, Plugins, Status & Logs)
- `lib/plugins/cloudflared/` — opt-in tunnel plugin (disabled by default)
- `rust/` — native FFI bridge (isolated from the Cargo workspace)
- `packaging/` — `.dmg`, `.msi`, and `.AppImage` builders
