# Local browser UI for meerai

This document defines the loopback browser companion: the implemented host, protocol, server, and Leptos DOM client, plus the remaining parity work.

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-11-19. Host, protocol, server, launch surfaces, and the Leptos client are implemented. Rune is removed. |
| **Audience** | Terminal developers, tech lead, security reviewers, contributors |
| **Scope** | `meerai web` (Agent + Hub modes, single-instance `web.lock`); `meerai-engine`; `meerai-host`; `meerai-web-protocol`; `meerai-web`; `meerai-web-client`; `scripts/build-web.py` |
| **Related** | [Architecture](architecture.md) · [Harness spec](harness-spec.md) · [TUI design](tui-design.md) · [Threat model](threat-model.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

The browser companion lets a developer start, supervise, review, and resume a coding task from a browser on the same machine. It uses the same agent, session log, policy engine, approvals, and workspace as the TUI. The native process keeps credentials, tool execution, and the authoritative live state. The browser is a second client of the same live session registry.

The client is a Leptos 0.8 client-side-rendered DOM application. It replaces the earlier Rune canvas client. Text, controls, dialogs, and diffs are real DOM nodes, so browser selection, find-in-page, zoom, screen readers, IME, and native form controls work. The client does not need WebGPU and runs in Chromium, Firefox, and Safari.

**Done condition for the first full release:** the browser covers the implemented TUI workflows in [TUI design](tui-design.md#2-implemented), including the [transcript invariants](tui-design.md#5-invariants). The browser authenticates with a launch secret. Reloading neither repeats a turn nor bypasses policy. The remaining gaps are listed in §3.

## 2. Implemented

The browser companion is behind the opt-in `web` Cargo feature on `meerai-cli` (included in all releases) and launches via `meerai web`. Hub mode is unconditionally included in `meerai web`; `meerai-tui` runs multi-instance with no `/serve` and zero `meerai-hub` or `meerai-web` dependency.

### 2.1 Host seams and live registry

`meerai-host` owns `SessionOpener`, `OpenedSession`, `WorkspaceQuery`, and `SessionRegistry` ([`meerai-host/src/session.rs`](../meerai-host/src/session.rs), [`meerai-host/src/registry.rs`](../meerai-host/src/registry.rs)). `meerai-engine` wires shared `SessionHost`, `EngineAcpSpawner`, and isolated `RuntimeProfile::{Agent, Hub}` runtimes for both `meerai tui` and `meerai web`. Diff review, syntax highlighting, theme resolution, update status, and workspace search live in `meerai-host`, not in the TUI.

### 2.2 Session ownership

`SessionLock` uses an advisory `session.lock` with `try_lock`, mode `0600` on Unix, and a PID holder hint. It prevents two processes from writing one session. `Session::fork_stored` reads a stored log without the exclusive lock, so a live or stored session forks cleanly. The lock lives in [`meerai-session/src/session.rs`](../meerai-session/src/session.rs).

### 2.3 Server and authorization

`meerai-web` runs a `hyper` HTTP/1 server on `127.0.0.1` ([`meerai-web/src/server.rs`](../meerai-web/src/server.rs)). It refuses a non-loopback bind. It serves the embedded Wasm bundle, JSON intents, and SSE.

Authentication and request checks are in [`meerai-web/src/auth.rs`](../meerai-web/src/auth.rs):

- HTTP Basic with a constant-time secret compare (`subtle`).
- A secret must have at least 8 characters and no control characters.
- `Host` must be `127.0.0.1:<port>` or `localhost:<port>`.
- State-changing requests must use `POST`, `PUT`, or `DELETE`, send `Content-Type: application/json`, and carry an `Origin` equal to the served origin.
- A workspace move is host-owned. The registry publishes `WorkspaceChanged` only after the originating turn completes, and an aborted turn drops it. On `carry` the client posts to `/api/sessions/<id>/workspace`; on `new` it posts to `/api/sessions` with a `cwd`, so a second session opens at the new root while the source session keeps its own. The client never moves a workspace on its own. A `cwd` must resolve inside the launched workspace; with `ServeAuth::None`, a path outside it returns `401`. The registry appends a system entry so both clients show the move in the transcript.
- Rejected requests are logged by reason, never with the secret.
- Failed authentication backs off from 50 ms to 1 s.
- When auth is enabled, every route requires Basic, including the snapshot, the SSE stream, and the prompt route. When auth is disabled, the snapshot, SSE stream, session creation, and prompt stay open, and privileged routes return `401`. Both launch surfaces always construct `ServeAuth::Basic`; `--user` and `MEERAI_SERVE_USER` default to `meerai`.

The static handler rejects traversal and serves `.wasm` as `application/wasm`. The CSP is `default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' blob: data:; font-src 'self'`.

### 2.4 Wire protocol

`meerai-web-protocol` is serde-only and builds for `wasm32-unknown-unknown` ([`meerai-web-protocol/src/lib.rs`](../meerai-web-protocol/src/lib.rs)). It defines the snapshot, view events, intents, and DTOs for sessions, turns, approvals, questions, workspace, providers, settings, and ACP. The server maps `AgentEvent` and host results into this vocabulary. The client never receives provider secrets, raw session files, or direct tool invocation.

The protocol crate exists because `AgentEvent` lives in `meerai-agents`, which depends on `genai`, `tokio`, and `tokio-util`. Its ID and request types come from `meerai-session`, and `FileDiff` comes from `meerai-core`. Those crates are not Wasm clients.

### 2.5 Leptos client

`meerai-web-client` is a Leptos 0.8 CSR application mounted into `#app` by `start()` ([`meerai-web-client/src/lib.rs`](../meerai-web-client/src/lib.rs)). It uses `leptos`, `wasm-bindgen`, `web-sys`, `js-sys`, `comrak`, and the wire protocol. It does not depend on `meerai-agents`, `meerai-session`, `meerai-tools`, `meerai-providers`, or `meerai-syntax`.

| Module | Role |
| --- | --- |
| `store.rs` | `StoreHandle`: an `RwSignal<AppState>` plus an effect queue. `UiEffect` covers copy, focus, scroll, title, and external URL. |
| `state.rs` | Pure reducers: snapshot, view events, tabs, queue, slash commands, mentions, settings form, transcript grouping, history. |
| `text.rs` | `TextBuffer` replaces the Rune `TextEdit`; no renderer type remains in state. |
| `transport.rs`, `transport/wasm.rs`, `transport/hub_wasm.rs` | `fetch` for intents, session detail hydration, and `/api/hub/*`; `EventSource` for `/api/events` (with `requestAnimationFrame` delta coalescing) and `/api/hub/events`; snapshot-first attach, resync on an expired cursor, and reconnect. |
| `markdown.rs` | `comrak` AST to Leptos views with the same feature set as the TUI: tables with alignment, task lists, footnotes, description lists, GitHub alerts, math, and front matter. Soft breaks render as line breaks. HTML blocks and inline HTML render as text. Links are scheme-checked. Images render as links. |
| `highlight.rs` | Lexical highlighting returns semantic spans; CSS owns colour. |
| `theme.rs` | Validates `ThemeTokensDto` (hex and CSS named colors), computes `color-scheme` and contrast foregrounds, and manages browser-only `BrowserTheme` (`Host`, `System`, `Light`, `Dark`). |
| `keymap.rs` | Normalizes `KeyboardEvent.code` to app actions, handles modal navigation and `Tab` focus trapping, and keeps text-field handling separate. |
| `views/` | `App`, top bar with integrated tabs (`header.rs`), bottom status bar, Sessions rail (`sessions.rs`), workspace inspector sidebar (`sidebar.rs`), transcript, two-zone composer (`composer.rs`), modals, and Settings. |

The client renders:

- Snapshot-first state, SSE cursor resume, resync, a manual Reconnect control, and dismissible notice/error banners.
- Draggable tabs with `+` session creation, status dots, `ACP` tags, unread markers, a workspace inspector sidebar (MCP servers, cost/metrics, a Diagnose block shown by default, collapsible changed files, subagents), a mobile drawer, and a numbered turn rail with conditional near-bottom (`80px`) auto-follow and a floating `↓ Latest` pill when scrolled up to read earlier messages. The tab title truncates with an ellipsis and the close control keeps its fixed size. The inspector lists no built-in tool names: the harness toolset is not workspace state, so only MCP servers appear. Each MCP server row shows its transport, status badge, tool count, and the connection error beneath it when a server failed. A server reads `configured` until a client connects it, then `connected` or `failed`; the sidebar fills from the host snapshot at load, so servers appear before any `/mcp` command. A server that needs trust shows a `warn` badge and `run /mcp trust` beneath it, matching the TUI, so an unaccepted `.mcp.json` is never invisible. The statusline shows a `mcp <connected>/<total>` chip (with `· <n> failed` when any server failed) that opens the MCP servers modal; `/mcp` opens the same modal, and `/mcp trust|untrust|reload` runs the host action. In the modal, `↑↓` move, `r` reloads, and `t` trusts the project.
- Collapsed activity digests per contiguous activity run (with thoughts, tools, and subagents in chronological order, including reasoning preceding a visible reply), using the TUI category counts, gerund phrasing, and structured tool summaries.
- A clock time on each user message head, next to `You` and `#N`, and on the last assistant message head of each turn, next to `meerai`. The `<time>` element carries a full local date and time in its `title`. The format is `HH:MM` today and a full local timestamp on hover, matching the TUI clock rule.
- Markdown, highlighted code blocks, per-reply and tool-output copy buttons, and inline unified edit diffs.
- Streaming assistant text and reasoning, system lines, errors, subagent rows, and question results.
- Composer carries three rows at most: one editable line, one quiet control line, and one hint line. The control line holds the model pill (or `ACP:<preset>`), a single `plan`/`ask`/`auto` button that cycles on click, run chips only while work is running, and a right-aligned status that keeps `Stop` in the same place. Queued prompts keep `Edit` and `Remove` behind hover or keyboard focus. Top-bar `ACP:<preset>`, update status, and the pending request reopen bar stay outside the composer.
- FIFO composer queue, steering (queued items or the active draft), cancel, compact, reset, and resolved `@agent`/`@skill` definition chips in the composer and in directly submitted user messages. The built-in `goal` and `orchestrate` skills also accept `@goal` and `@orchestrate`. Submitting strips known mention tokens from the prompt sent to the model and keeps the chip in the user message; replay shows the stripped prompt.
- Approval decisions for once, turn, session, decline, decline with reason, and cancel.
- Question answers with single or multiple choice, a multiline free-text field, Back/Next, keyboard navigation, submit, and cancel.
- Session picker, history, fork, rewind, delete, workspace diff, debounced search with highlighted preview lines, and workspace inspector actions.
- User shell through `!command`, with a scrollable shell dialog, concurrent runs, and transcript result. Running shells and subagents appear as clickable `N agents` and `N shells` chips inside the composer toolbar; a chip opens a `Runs` list, and a row opens the agent conversation or the shell detail. Opening the agent conversation does not expand the transcript card. Rows and cards show an optional run name with its preset. The agent conversation is a full-height overlay that renders the child transcript with the same transcript components as the chat, and its text is selectable with native browser selection. `Esc` closes the agent overlay to the chat and returns from a shell detail to the list.
- Provider and model pickers (cross-provider or scoped by provider, recent and custom models, active/configured sorting, type-to-filter with prefix matches ranked first, `Tab` completion of the highlighted model, removal of recent or misspelled model ids via the `Forget` badge), API key and base URL entry (including independent Base URL edits for keyless or already-configured providers), clickable ChatGPT sign-in, removal of stored credentials, and Settings (`Providers & Models`, `Current session`, grouped `Context & Limits` with model spec suggestions and a reasoning-effort tier selector (`low` 0.00, `medium` 0.20, `high` 0.50), `Theme` with color swatches, `Retention`, `Sandbox` including outbound network mode and regex host allowlist, `Permissions`) with `config_writable` guards.
- Command palette, slash commands, `@` mentions, completion, Help, an auto-refreshing subagent overlay, and the running-work panels.

The interface is a flat, DOM-native studio workbench: a single-row `46px` top bar integrating the session tabs and utility actions, a `28px` bottom status bar, borderless `1px`-divided `Sessions` (left) and `Inspector` (right) rails, a neutral charcoal dark palette with a single desaturated sage accent, rounded surfaces, no gradients, and a shared transcript and composer column capped at `840px`. Every dialog uses a unified modal shell with backdrop click-to-close, a title band with a close control, an optional footer action row, `pick-row` lists for selectable rows, and `Esc` to close or return to the previous panel. Titles use sentence case; TUI slash-command hints are omitted because the same dialog opens from the palette, the sidebar, and a shortcut. Transcript bubbles, error/system banners, markdown blocks, and subagent cards wrap long content inside the conversation column; the transcript keeps one disclosure level, so an activity digest is the only container, each tool or thought row is a single line whose caret reveals its details in place, and subagent cards fold their Markdown `Report` and child `Messages` with the same row-and-caret pattern, the child `Messages` body uses the same transcript renderer as the chat, and optimistic in-flight prompts render at the bottom of the transcript until committed, while queued prompts render only in the composer queue strip as stacked rows with `Steer`, `Edit`, and `Remove` actions and one shared strip background. Hover and focus states are visible, dialogs trap `Tab` focus and restore focus to the opener on close, and the two-zone composer card pairs the prompt input with an inline model selector, approval-mode switcher, active run chips, live working status, and send/queue/stop action, with hint keys below the card. The empty state opens directly on the canvas with three starter prompt cards that fill the composer. Light, dark, or custom colors come from the browser color scheme selector (`Host theme`, `System`, `Light`, `Dark`) or the host theme tokens; the client validates host tokens, sets `color-scheme` and contrast foregrounds, and writes CSS custom properties. The top bar also carries a segmented `.mode-switcher` right of the brand (`Agent` | `Hub`, keyboard shortcuts `Alt+1` / `Alt+2`, URL sync `/` vs `/hub`, live unread Inbox+notification counter): `Agent` shows the interactive session workbench; `Hub` renders the native Leptos Hub workspace (`views/hub/`) inside the same SPA with six tabs — `Chat`, `Team`, `Work`, `Triggers`, `Ops` (with an unread count badge), and `Workspace` — over a compact workspace rail. Chat reuses the Agent composer controls from `views/composer_controls.rs` (icon-only send, model chip, `effort` chip and `temp` chip that cycle independently per thread, approval-mode chip, Stop, Enter-to-send, `/`-command hint row) and the shared `TranscriptScroll` container, so the log role, `aria-live`, conditional `80px` near-bottom auto-follow with a floating `↓ Latest` pill when scrolled up, and the `840px` conversation column are identical in both modes; the Chat tab suppresses the `14px` `.hub-body` padding (`.hub-body:has(> .hub-chat)`) so the transcript, the thread bar, and the composer all take their gutters from the same `--thread-gutter` / `--thread-max` pair, and the Hub rail uses the same `clamp(232px, 21vw, 272px)` width as the Agent Sessions rail, so switching modes does not shift the column; only the queue behavior and Hub dispatch differ, with `compact`, `cancel`, `mode`, `model`, `rewind`, `new`, and `help` as slash commands instead of header controls. Hub thread rows reuse the Agent transcript look: activity digests, one-line tool rows with an in-place caret, folded reasoning rows, and Markdown assistant replies render flat rather than as boxed cards. Pending approvals and questions for the open session render as in-thread cards built by the same `render_inbox_item` the Ops tab uses, and the right side of Hub `Chat` (`HubChatRequestsPanel`) renders all workspace **Pending requests** (`render_inbox_item`), open worker **Permission requests** (`render_permission_request`), and pending **Env requests** (`render_env_request`, accepting secret/non-secret values or operator grant/deny decisions) side-by-side with the conversation so a decision does not require switching to the `Ops` tab. The Hub bar carries a notification bell with an unacked count that opens a floating notification panel showing unacknowledged alerts sorted newest-first with a single `Dismiss` (`POST /api/hub/notifications/{id}/ack`) button and `Dismiss all` (`POST /api/hub/notifications/ack-all`) header action that hide alerts from the popover without removing them from `Ops` or `<workspace>/.meerai/notifications.jsonc`; `Ops` displays all notifications newest-first with `Acknowledge`, `Delete` (`DELETE /api/hub/notifications/{id}`), `Clear acknowledged`, and `Clear all` (`POST /api/hub/notifications/clear`), and the workspace rail shows `workspaces` / `running` / `failed` statistics plus a `Worker works` list of worker runs and assigned tasks for the selected workspace (clicking opens the worker's thread or the `Work` tab). Automated Hub turns (`chain` wakeups, scheduled crons, and webhooks) tag `PromptSourceKindDto` so Hub Chat displays `Auto · Chain wakeup` / `Auto · Schedule` / `Auto · Webhook` pills instead of `"You"`. Existing repositories with pre-existing untrusted `.meerai/config.jsonc` crons, `.mcp.json`, hooks, custom tools, Telegram configs, or `hub.yml` open `HubTrustReviewModal` once per workspace alongside **Review trust** / **Trust crons** controls in `Workspace` settings and `Triggers`. Hub mode mirrors the Agent top bar instead of dropping it: the left rail toggle (also `Alt+S`), a labeled `Settings` button that opens the same settings dialog as Agent mode, and a right inspector toggle (also `Ctrl+B`) that opens a Hub inspector with the workspace path, orchestrator, counters, and project-file trust. The rail and inspector both collapse without leaving dead shortcuts, because `Alt+S` and `Ctrl+B` branch on the active mode. `Team` separates the **Orchestrator (Workspace Manager)** card (`Manager` pill, fixed `Approval: Auto (fixed)` badge, optional `Delegate only` badge, model summary, capability ceiling, `Run` / `Open chat` / `Configure`) from the **Workers (Delegated Specialists)** grid (`+ New worker`, `Configure`, per-worker approval/profile/isolation/notify badges). `HubAgentModal` adapts by role: orchestrator mode is locked to `Auto (fixed)` with an execution preset selector (`Full access` vs `Delegate only`, keeping `tool_profile: Full` so Worker ceilings stay intact) and no worker-only controls, both roles share one unified `Model` dropdown with an on-demand `Custom model ID...` field, capability grants (`+ Pick MCP`, `+ Pick Subagent`, `+ Pick Tool`, `+ Pick Env Var`, and worker `+ Pick External Dir`) open `HubCapabilityPickerModal`, which lists only items discovered in the current workspace catalog (including configured workspace env keys and registered external working directories for worker data and temporary scripts) rather than free-text inputs, and the `Network sandbox` control overrides or tightens outbound network access (`Inherit workspace` / `Disabled` / `Allowlist (regex)` / `Enabled`). When any of the starter workers are missing from a workspace, `Team` offers `Seed starter workers` (`POST /api/hub/workspaces/seed-workers`). `Ops` surfaces pending approvals, escalated worker permission requests (`GET /api/hub/permission-requests`, `POST /api/hub/permission-requests/{id}/decide`), pending workspace env requests (`GET /api/hub/env-requests`, `POST /api/hub/env-requests/{id}/{provide,decide}`), questions, and notifications with one shared unread badge. `Work` merges the task board with run history. Creation and configuration are separate: the rail's `+ Workspace` opens a three-step **New workspace** wizard in the shared modal shell, whose stepper is a `list-style: none` flex row of `.wizard-step` pills (numbered `.wizard-step-index` badge plus `.wizard-step-label`, dim ahead of the cursor, accent on `.reached` and filled on `.active`), so no browser list marker duplicates the step number. Step one sets the workspace name, the workspace directory (with an interactive `Browse…` folder picker backed by the operator-only `GET /api/hub/fs/dirs` endpoint, also available on external working directory and cross-workspace link inputs), and the workspace default provider and model. The config directory is always `<workspace>/.meerai` and is not a field: creating a workspace writes a starter `.meerai/instructions.md` there when the directory has none, so project settings, agents, skills, hooks, and instructions are discovered from a known place. Step two lists external working directories, each marked `read` or `edit`; external directories are reserved for worker work, task data, and reusable or removable temp scripts (never scanned for MCP, subagents, or tools). Step three takes a mission prompt, calls the selected provider and model to write the orchestrator instructions, and lets the operator pick separate `Orchestrator provider` / `Orchestrator model` overrides (defaulting to Step one). The wizard creates the workspace (auto-trusting workspace MCP on creation), its directory rows, and its `Auto`-mode orchestrator in one step; pre-existing `.mcp.json` files brought in via `register_workspace` remain `NeedsTrust` until explicitly approved in Workspace settings. The Settings **tab** is named `Workspace` (`HubSettingsView`, `HubWorkspaceModelsCard`, `HubWorkspaceBudgetCard`, `HubWorkspaceNetworkCard`, `HubWorkspaceEnvCard`, `HubWorkspaceMcpCard`, `HubWorkspaceTelegramCard`, `HubWorkspaceSubagentsCard`, `HubWorkspaceToolsCard`, `HubWorkspaceExternalDirsCard`, `HubDirectoryView`) and configures only the selected workspace: discovery catalog (`GET /api/hub/workspaces/catalog`), workspace default provider and model plus per-agent model overrides (`POST /api/hub/workspaces/models` and `POST /api/hub/agents/{id}/update`), rolling workspace spend budget (`POST /api/hub/workspaces/budget`, matching the per-agent `cost_window` selector in `HubAgentModal` and team cards, plus optional IANA `timezone` on schedule triggers), workspace outbound network sandbox policy (`POST /api/hub/workspaces/network`, supporting `Deny`, regex `Allowlist`, or `AllowAll` as the workspace default for non-readonly runs), workspace env variables & secrets (`GET /api/hub/workspaces/env`, `POST /api/hub/workspaces/env/{set,delete}`, stored encrypted in Hub SQLite `vault_secrets` `kind = 'env'`), MCP servers in `<workspace>/.meerai/mcp.json` (enable/disable, add/edit/delete, explicit **Trust workspace MCP** for untrusted pre-existing `.mcp.json` files which invalidates the live registry, and SQLite-vault-backed OAuth 2.1 / Bearer / Env authentication when an MCP server reports `NeedsAuth`), per-workspace outbound Telegram bot bridge (`POST /api/hub/workspaces/telegram/{save,test,clear-token}` storing config in `.meerai/telegram.yml` and the bot token encrypted in the Hub vault), subagents (`.meerai/agents/*.md` and built-in toggles), tools (built-in toggles and custom `.meerai/tools/*.yml` scripts executed sandboxed through `ExecutionWorld`, SHA-256 trusted for `support`/`content` capability grants and disabled in `plan`/`readonly`), external working directories (`POST /api/hub/workspaces/dirs`), MCP/hooks/tools/Telegram trust (`POST /api/hub/workspaces/trust`), blueprint trust & import (`POST /api/hub/workspaces/import-blueprint`), and workspace lifecycle (`Start`, `Stop`, `Reset`, `Delete`). In Hub `Chat`, the top bar renders `HubTabStrip` (using the same `.tabs`/`.tab`/`.tab-add` strip as Agent mode's `TabStrip` for switching sessions, opening a `+` new session tab, or closing/deleting via `HubConfirmModal`), while `.hub-chat-bar` shows the active agent, status badge, and thread ID copy button; the composer displays `auto (fixed)` when chatting with the orchestrator and enables the model button whenever a workspace is selected. When an orchestrator is idle with a previous session (`done`, `interrupted`, `failed`, or `cancelled`), Hub opens `HubSessionRecoveryModal` so the operator can resume/continue it, inspect it, compact it, or start a new session; broken runs (`interrupted`, `failed`, `cancelled`) also surface in the header `Recovery needed` pill, the `Alerts` popover, and the top `Session recovery` card in `Ops` (instead of showing a recovery banner inside chat history). `HubWorkspaceModelsCard`, `HubAgentModal`, and team cards configure workspace default `default_effort` and `default_temperature` alongside per-agent inheritance, while `Work` runs and `Workspace` settings expose `Clean up idle sessions` and `Clear finished runs` (`POST /api/hub/workspaces/cleanup`) and route destructive actions through `HubConfirmModal`. All Hub mutations and reads flow through `/api/hub/*` behind the same `ServeAuth` gate (except `POST /api/hub/hooks/{id}`, which authenticates by the trigger's secret), while Agent and Hub keep isolated `RuntimeProfile` stores and vaults.

Both modes open the same settings dialog from the topbar `Settings` button, with the same shell, tab rail, and footer. They differ only in sections: Agent carries `Providers & Models`, `Current session`, `Context & Limits`, `Theme`, `Retention`, `Sandbox`, and `Permissions`; Hub carries `Connect providers` (the isolated Hub vault for API keys, ChatGPT plan sign-in, and Base URLs, with an explicit `Copy keys from Agent vault` button calling `POST /api/hub/providers/copy-from-agent` to import `ApiKey` and `OAuth` entries without overwriting existing Hub keys, and no model picker — provider and model defaults are configured per workspace in the `Workspace` tab) and `Appearance` (the browser color scheme, shared with Agent mode). Workspace-scoped configuration never enters the dialog. In Hub `Connect providers`, `Configured` and `Available` groups of `.settings-provider-row` entries show the display name with `active`, `custom`, and status badges, a metadata line (`id · adapter · base URL · default: model`), and a single `Connect` / `Base URL` / `Manage` credential action per row. Credential editing opens a separate dialog in the shared modal shell with the same fields in the same order — provider and status rows, the API key field with its vault-or-env hint, the optional `Base URL`, and the `Remove saved key` / `Cancel` / `Save` footer — so the only difference is which vault the credential lands in and the `Hub` wording in the hints.

The base stylesheet is [`meerai-web-client/styles/app.css`](../meerai-web-client/styles/app.css). Theme values become `--m-*` custom properties on the app shell. The layout uses CSS media queries instead of a manual breakpoint constant, and `env(safe-area-inset-*)` for insets.

### 2.6 Launch and build

`meerai web` acquires a single-instance `web.lock` (under the web/hub data directory, with stale-PID recovery and listening port metadata) and binds to `127.0.0.1:28860` unless `--port` is specified; starting a second `meerai web` instance fails fast rather than running a competing web server. When unspecified, Basic auth defaults to username `meerai` and password `12345678`, overridden by `--user`, `--password`, `MEERAI_SERVE_SECRET`, or `--auth` prompt.

`scripts/generate_favicon.py` generates the SVG brand logo and browser favicons (`logo.svg`, `favicon.svg`, `favicon.ico`, PNG icons, and `apple-touch-icon.png`) under `meerai-web-client/assets/`. `scripts/build-web.py` builds `meerai-web-client` for `wasm32-unknown-unknown`, runs the workspace `meerai-web-bindgen` helper (`wasm-bindgen-cli-support`), optionally runs `wasm-opt -Oz`, copies `styles/app.css` to `styles.css` and copies the SVG/favicon assets, writes `index.html` and `boot.js`, and reports the Wasm size. It has no Rune font step and no WebGPU check. `meerai-web/build.rs` embeds every file under `target/web` (or `MEERAI_WEB_DIR`) into the binary.

`index.html` contains `#app`, the loading overlay, favicon `<link>` tags, a `styles.css` link, and a module `boot.js` that calls the Wasm `init()`. If initialization fails, the overlay names the error and points at the TUI.

### 2.7 Worker and item protocol

`spawn_worker` returns one `AgentCommand` sender and one `AgentEvent` receiver ([`meerai-agents/src/multi_turn_agent/worker.rs`](../meerai-agents/src/multi_turn_agent/worker.rs)). The registry is the only consumer and fans events out to clients.

Two constraints shape the browser API:

- An `Approve` for a request ID that is not pending is silently ignored by the worker. The registry rejects stale decisions before forwarding.
- A second `SubmitPrompt` while a turn runs is not supported. The registry rejects it as busy; the client queues the prompt locally and submits it when the turn ends, or steers it explicitly.

### 2.8 Replay and live state

The replay projection reconstructs transcript entries from logged events ([`meerai-session/src/replay.rs`](../meerai-session/src/replay.rs)). `Session::load_events` is the read-only history path. Neither includes in-flight deltas or pending requests: deltas are not logged. The registry folds live events and serves a snapshot plus a stream. The TUI folds the same events for its own view.

### 2.9 Implemented browser parity

| TUI workflow | Browser status |
| --- | --- |
| Layout, theme, transcript | Implemented: responsive shell, theme tokens, sidebar, turn rail, activity digests, Markdown, highlighted code. |
| Keyboard, navigation, copy | Implemented for the shortcuts in §4.3. Browser find, selection, zoom, and copy work on the DOM. |
| Composer and active turns | Implemented: multiline editing, IME, queue, steer, cancel, compact, reset. Clicking a queued row steers it; hover or focus reveals `Edit` and `Remove`; `Edit` opens the narrow queued-edit dialog and saves the new text in place. Hub `Chat` shows the same queue strip above its composer. Its rows are the open thread's `queued` runs, so the queue is server-side and survives a reload. Clicking a row calls `POST /api/hub/runs/{id}/steer-queued`, `Edit` swaps the row for an inline editor that calls `POST /api/hub/runs/{id}/queued-prompt`, and `Remove` calls `POST /api/hub/runs/{id}/stop`. The Hub composer effort and temperature buttons work with or without an open thread, apply while a turn runs (`POST /api/hub/sessions/{id}/sampling`), and show the open thread's saved values after a switch or reload. |
| Slash commands and palette | Implemented for the dispatcher's current command set plus `/settings` for in-browser configuration. `/effort` with no argument and `/sampling` open Settings → Context, where effort and temperature are edited together; the effort choices follow the active model's catalog levels and `/effort xhigh` or `/effort max` clamps to the nearest accepted tier. `/diagnose` toggles the inspector's Diagnose block. `/btw` opens a transient, read-only tab seeded from the active session; its summary has `transient: true`, so it stays out of the Sessions panel and never persists. Unknown commands stay errors, never prompts. |
| Mentions and definitions | Implemented: completion, apply, and resolved agent/skill chips with remove controls; the raw text stays in the textarea. The built-in `goal` and `orchestrate` skills accept `@goal` and `@orchestrate` as aliases for `@skill/goal` and `@skill/orchestrate`. |
| Approvals | Implemented: once, turn, session, decline, reason, cancel. A resolved request closes in every client. |
| Questions | Implemented: single and multiple choice, a multiline `Other` textarea, Back/Next, keyboard selection, submit, cancel. |
| Message actions, rewind, fork | Implemented: copy, rewind (`Both`, `Code`, or `Conversation`), fork before a message, and the draft restore on rewind. |
| Replay | Implemented through the shared replay projection. Historical items are not marked live. |
| Tabs and sessions | Implemented: open, resume, HTML5 drag or shortcut reorder, `+` create, detach, fork, confirmed delete. The left Sessions sidebar lists live and stored sessions; row actions appear on hover or keyboard focus. Tab state stays local. Provider, model, and approval mode are per session: a model or mode change applies to the active session and is stored in its row, and reopening the session restores those values. |
| Workspace review and search | Implemented: changed files with per-file Stage and Unstage actions, unified diff with a split toggle, debounced file/content search, highlighted preview. |
| User shell | Implemented through `SessionOpener::run_user_shell`; concurrent runs are tracked by id, the dialog and transcript receive the output, and the composer chips open the run list. |
| Status and usage | Implemented: workspace, branch, connection, mode, model, effective temperature with its tier (`temp 0.20 · medium`), live turn timer, active tool, cost, throughput, update status badge, and clickable `N agents` / `N shells` counters for running work. The composer hint keeps cost and throughput only; token counters live in the inspector. The inspector's Diagnose block shows last-request tokens, last-request cache hit ratio, last-request cache write tokens, context use, memory tokens, and tool schema tokens, and is shown by default. The Changed files block is also shown by default and has a Show/Hide control. It does not show a cumulative cache ratio: the percentage is always the last request, and a fork or a resumed stored session shows `n/a` until a new request reports usage. Browser notifications are not shown yet. |
| Reload | Implemented through `/reload`; it reloads config and reports warnings. |
| Context, loop, memory, routing, packs, subagents | Implemented as one tabbed Control panel: `/context`, `/loop`, `/memory`, `/routing`, `/packs`, `/definitions`, and `/subagent` open the matching tab. The Context tab shows the token breakdown, projection toggles, turn pin/unpin, summarize-from-here, the summary-focus input, and a blob viewer. The Loop tab shows the objective, done condition, constraints, phase, items with action and observation, and round and turn counts; use `@goal <instruction>` for the goal preset or `@orchestrate <instruction>` for the multi-area preset. The Subagent tab exposes name (one word, optional), agent, task, model, mode, steps, tokens, cost, and tool subset. The Packs tab installs, pins, enables, trusts, and removes packs and lists definition diagnostics with a `model`/`manual` marker for skills. The panel fetches `GET /api/memories`, `/api/routes`, `/api/packs`, and `/api/definitions/diagnostics`; mutations and spawns call `POST /api/actions`, which runs the same `meerai-host` executor as the TUI. Context and loop state arrive through `ContextUpdated` and `LoopUpdated`; blobs use `GET /api/sessions/{id}/blobs/{key}`. `/vault-reset` opens a confirmation panel that calls the shared reset action. |
| Providers and sign-in | Implemented: provider status, model choice, API key, ChatGPT sign-in, paste, cancel, removal. |
| ACP | Implemented: `/acp` creates an ACP session; tabs and header show `ACP` badges with the external-engine warning banner. |
| Reconnect | Implemented: snapshot, cursor, resync, manual Reconnect action, and no automatic replay of unknown outcomes. |

## 3. Planned

The remaining work is automation, bundle gating, and manual accessibility sign-off, not a renderer migration.

| Item | Description | Gate |
| --- | --- | --- |
| Browser notifications | Optional notifications for turn completion when the tab is hidden. | Permission and privacy review |
| Search request ids | Add explicit client sequence tokens on preview/search requests beyond query/mode matching. | Workspace search tests |
| Accessibility audit | Run VoiceOver and NVDA across nested dialogs and document screen-reader verification. | Audit record |
| Browser automation | Add a headless browser suite for mount, snapshot, prompt, approval, and settings flows. | CI browser runner |
| Bundle budget | The release bundle is about 1.9 MB raw and 547 KB gzip. Enforce a budget in CI. | Release check |
| CI bundle build | Build the Wasm bundle in CI when `web` is exercised, not only the Wasm check. | CI time budget |
| Transcript click-to-open | The TUI opens a clicked transcript path through `HostAction::OpenInEditor`. The browser has the action (`/open`, `POST /api/actions`) but no click handler on rendered paths. | Parity with `docs/tui-design.md` §2.3 |

## 4. Reference

### 4.1 HTTP and SSE routes

| Method | Path | Purpose | Auth rule |
| --- | --- | --- | --- |
| GET | `/api/snapshot` | Registry and active-session snapshot with `event_id` | Basic when enabled; open only if auth is disabled |
| GET | `/api/events` | SSE stream; `?after=` or `Last-Event-ID` | Basic when enabled; open only if auth is disabled |
| POST | `/api/sessions` | Create a native or ACP session | Basic when enabled; open only if auth is disabled |
| POST | `/api/sessions/{id}/prompt` | Submit a prompt | Basic when enabled; open only if auth is disabled |
| GET | `/api/sessions/history` | Stored session list | Basic; 401 if auth is disabled |
| GET | `/api/sessions/{id}` | Session detail | Basic; 401 if auth is disabled |
| GET | `/api/sessions/{id}/events` | Session event history | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/open` | Open a stored session | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/activate` | Make a session active | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/close` | Close the worker | Basic; 401 if auth is disabled |
| DELETE | `/api/sessions/{id}` | Delete stored history | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/fork` | Fork a session | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/btw` | Open a transient, read-only side session seeded from this one. Body: `{ "text": "optional first question" }`. The summary has `transient: true`. | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/steer` | Steer the running turn | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/cancel` | Cancel the turn | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/compact` | Compact context, with an optional `focus` string | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/reset` | Start a fresh conversation: shadows prior turns, keeps the system prompt, deletes nothing | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/rewind` | Rewind code, conversation, or both | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/model` | Set the model | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/mode` | Set the approval mode | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/apply-agent` | Apply an agent definition | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/apply-skill` | Apply a skill definition | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/shell` | Run a user shell command. Body: `{ "command": "...", "runId": "optional" }`. The summary's `shellRuns` lists the runs that are still active. | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/approvals/{request}` | Decide an approval | Basic; 401 if auth is disabled |
| POST | `/api/sessions/{id}/questions/{request}` | Answer a question | Basic; 401 if auth is disabled |
| GET | `/api/workspace/files` | List workspace files | Basic; 401 if auth is disabled |
| GET | `/api/workspace/search` | Search names or content | Basic; 401 if auth is disabled |
| GET | `/api/workspace/preview` | Preview a file | Basic; 401 if auth is disabled |
| GET | `/api/workspace/changes` | List working-tree changes | Basic; 401 if auth is disabled |
| GET | `/api/workspace/diff` | Working-tree diff | Basic; 401 if auth is disabled |
| POST | `/api/workspace/stage` | Stage or unstage one path (`path`, `stage`) | Basic; 401 if auth is disabled |
| GET | `/api/providers` | Provider catalog and credential status | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/api-key` | Store an API key | Basic; 401 if auth is disabled |
| DELETE | `/api/providers/{id}/credential` | Remove a stored credential | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/base-url` | Set or clear a base URL | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/chatgpt/start` | Start a ChatGPT sign-in | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/chatgpt/{attempt}/paste` | Paste a redirect URL | Basic; 401 if auth is disabled |
| POST | `/api/providers/{id}/chatgpt/{attempt}/cancel` | Cancel a sign-in attempt | Basic; 401 if auth is disabled |
| POST | `/api/actions` | Run a host action such as `/memory`, `/routing`, `/packs`, `/context`, `/pin-turn`, `/context-policy`, `/summarize`, `/subagent`, or `/open` | Basic; 401 if auth is disabled |
| GET | `/api/memories` | List or search project memories (`?query=`) | Basic; 401 if auth is disabled |
| GET | `/api/routes` | List task model routes | Basic; 401 if auth is disabled |
| GET | `/api/packs` | List installed packs | Basic; 401 if auth is disabled |
| GET | `/api/definitions/diagnostics` | Agent and skill diagnostics | Basic; 401 if auth is disabled |
| GET | `/api/sessions/{id}/context` | Latest context breakdown | Basic; 401 if auth is disabled |
| GET | `/api/sessions/{id}/blobs/{key}` | Read a spilled tool-output blob | Basic; 401 if auth is disabled |
| POST | `/api/settings` | Update settings | Basic; 401 if auth is disabled |
| POST | `/api/reload` | Reload configuration | Basic; 401 if auth is disabled |

The launch surfaces always configure Basic auth. The four open rows are a library-state caveat, not a supported launch mode.

### 4.2 Approval decisions

| Control | Key | Decision | Grant |
| --- | --- | --- | --- |
| Approve once | `y` / `Enter` | `Accept` | none |
| Allow turn | `t` | `Accept` with `Turn` | Turn grant, cleared at turn end |
| Allow session | `a` | `AcceptForSession` | Session grant |
| Decline | `n` | `Decline` | none |
| With reason | `r` | `DeclineWithReason` | none |
| Cancel request | `c` | `Cancel` | none |

`Esc` leaves reason editing back to the action row without a decision; closing the dialog with `Esc` leaves the request pending so it can be reopened from the pending pill (`c` cancels the request). This differs from the TUI on purpose: there `Esc` and `c` both cancel, because a terminal overlay has no other meaning for `Esc`. In the question dialog `Esc` cancels the question in both clients. Any attached client can resolve it; the first valid decision wins and later decisions are rejected as stale.

### 4.3 Browser shortcuts

| Action | Shortcut | Notes |
| --- | --- | --- |
| Command palette | `Alt+K` | Does not use `Ctrl+P` (print); `Ctrl+K` is reserved by some browsers. |
| Focus composer | `Alt+A` | Does not use `Ctrl+L` (address bar). |
| Next / previous tab | `Alt+]` / `Alt+[` | Does not use `Alt+Left` / `Alt+Right` (history). |
| Select tab 1–9 | `Alt+1` … `Alt+9` | Mirrors the TUI. |
| Move tab left / right | `Alt+Shift+[` / `Alt+Shift+]` | Drag also works. |
| Close tab view | `Alt+W` | Detaches the view; it does not close the worker. Guard against text focus. |
| Toggle sidebar / Hub inspector | `Ctrl+B` | Toggles the Agent inspector, or the Hub inspector in Hub mode. Safe because the app has no `contenteditable` region. |
| Cycle approval mode | `Alt+M` | `plan` → `ask` → `auto`. |
| Sessions sidebar / Hub rail | `Alt+S` | Reveals and focuses the left Sessions panel, the same surface as `/sessions`; in Hub mode it toggles the workspace rail. |
| Model picker | `Alt+L` | Opens the same modal as `/models`. |
| Workspace diff | `Alt+Shift+D` | Opens the same view as `/diff`. |
| Workspace search | `Alt+Shift+F` | Opens the same view as `/search`. |
| Steer queued prompt or draft | `Alt+G` | Steers the oldest queued prompt, or the active draft when the queue is empty; does not use `Ctrl+G`. In Hub `Chat`, it steers the oldest queued message of the open thread into the running turn. |
| Cancel turn | `Alt+X` | Also available as a visible button. |
| Copy latest answer | `Alt+C` | Requires a user gesture for the Clipboard API. |
| Help | `?` | Only when focus is not in a text field. |
| Approval decisions | `y` `t` `a` `n` `r` `c` | Only inside the approval dialog, and not while the reason editor has focus. |
| Close dialog | `Esc` | Except the approval dialog while reason editing is active. |

`Alt` means `Option` on macOS. Handlers do not run when focus is in a text field, except approval and question decisions. Every shortcut also exists as a visible control.

### 4.4 Theme tokens

`ThemeTokensDto` maps one-to-one to CSS custom properties:

| DTO field | CSS variable |
| --- | --- |
| `background` | `--m-bg` |
| `surface` | `--m-surface` |
| `surface_high` | `--m-surface-high` |
| `text` | `--m-text` |
| `muted` | `--m-muted` |
| `faint` | `--m-faint` |
| `accent` | `--m-accent` |
| `interactive` | `--m-interactive` |
| `border` | `--m-border` |
| `error` | `--m-error` |
| `warning` | `--m-warning` |
| `success` | `--m-success` |
| `info` | `--m-info` |
| `diff_added` | `--m-diff-added` |
| `diff_removed` | `--m-diff-removed` |
| `diff_context` | `--m-diff-context` |
| `code_function` | `--m-code-function` |

The host sends effective theme strings. The client accepts `#rgb`, `#rrggbb`, or a CSS color name and otherwise keeps the default. Theme values are written as custom properties, never as arbitrary CSS. When `Host theme` is selected, `UiTheme::resolve` also computes `--m-on-accent` and `--m-on-warning` contrast foregrounds from `accent` and `warning`. Selecting `Host theme`, `System`, `Light`, or `Dark` updates `meerai.browser-theme` in `localStorage` and persists `theme.color_scheme` in user `settings.yml` when writable so restarts keep the chosen mode.

The default dark palette is a neutral charcoal, not a near-black blue: `#14171a` background, `#1a1e22` surface, `#22272c` raised surface, `#e6e9ed` text, and a desaturated sage accent `#6aa9a0` at 6.7:1 contrast against the background. The light theme uses a warm off-white `#f7f5f2` with a deeper `#37726a` accent. `HostPalette` in `meerai-host` and `ThemeTokensDto` in `meerai-web-protocol` carry the same values, so an unset `theme` section and `Host theme` mode agree with the stylesheet.

### 4.5 Build commands

```sh
cargo check -p meerai-web-client --target wasm32-unknown-unknown
cargo test -p meerai-web-client
python3 scripts/build-web.py --dev
python3 scripts/build-web.py
cargo run -p meerai-cli --features web -- web
make build-web
make run-web
make dev
make install
```

`MEERAI_WEB_DIR` points the server at an unembedded bundle during development. The release build embeds `target/web`, and every release archive and `make install` binary ships with `--features web`.

### 4.6 Hot-restart development loop

`make dev` (or `python3 scripts/dev.py`) runs the build-and-restart loop under `watchexec`. It is the intended way to work on meerai in meerai.

```sh
make dev                                  # full loop, resume the latest session
python3 scripts/dev.py --no-web           # skip the Wasm build for Rust-only changes
python3 scripts/dev.py --no-resume        # always start a fresh session
python3 scripts/dev.py -- --port 3000     # forward flags to `meerai web`
```

The loop has two layers. `watchexec` watches `*.rs`, `*.toml`, `*.yml`, `*.css`, `*.html`, `*.js`, `*.svg`, and `*.py` outside `target/`, `dist/`, and `.git/`, and sends `SIGHUP` to the supervisor on a change. The supervisor rebuilds the Wasm bundle with `--dev` and then `cargo build -p meerai-cli --features web`. It restarts `meerai web` only when both steps succeed.

The observable guarantees:

- A failed build leaves the previous server running. The browser keeps its SSE connection, so an in-flight turn is not interrupted.
- A successful build stops the old server with `SIGINT`, waits for its graceful shutdown, and starts the new binary on the same port.
- The new server resumes the latest session with `--continue`, so the browser tab reconnects to the same session log. When no stored session exists yet, the loop falls back to a fresh session once and then keeps resuming.
- Each restart resets the registry sequence. A reconnecting client whose cursor is ahead of the new host sends `?after=<n>` with `n` greater than the new `current_seq`, and the registry answers `ResyncRequired`, so the client re-bootstraps from a snapshot instead of waiting on a silent stream.
- Server output goes to `target/dev-serve.log`. The supervisor prints the tail when a start fails.

## 5. Invariants

- The host is the source of truth for workers, turns, history, policy, grants, and pending requests. The browser never invokes a tool directly.
- State reducers carry no DOM types. UI actions become explicit `UiEffect` values.
- A `StoreHandle::update` or `update_with_effects` closure runs under the `AppState` write lock. Never
  read `store.state` inside it, and never call a transport method there that reads state. On `wasm32`
  the non-threaded rwlock aborts on a nested read, which reaches the browser as
  `RuntimeError: unreachable` and leaves the UI unresponsive. Read the value first, close the update,
  then act.
- Untrusted content is text. No `inner_html`, no raw Markdown HTML, no remote image load.
- Transcript text stays in the DOM. Do not virtualize it or move it into a canvas.
- A disconnect, reload, modal close, or focus change never decides a request or cancels a shared turn.
- The first valid decision for a pending request wins. Later decisions are stale.
- A direct prompt submit while a turn runs is rejected by the host. Queueing is a client behavior.
- Dialogs trap focus and restore it to the opener.
- Browser storage holds no transcript, draft, queue, or secret.
- The server stays loopback-only with mandatory Basic auth on both launch surfaces.
- `plan` mode stays hard read-only through every browser and TUI surface.

## 6. Open questions

| # | Question | What settles it |
| --- | --- | --- |
| 1 | Does per-frame delta coalescing materially improve long-turn typing latency? | Measure a 10k-token fixture turn. |
| 2 | Does `content-visibility: auto` preserve find-in-page and screen-reader order? | Test in Chromium, Firefox, and Safari. |
| 3 | Which browser and OS combinations are release blockers, and which are best effort? | A written matrix and smoke results. |
| 4 | Should the Settings panel expose raw theme values or only reviewed presets? | Security review of the CSS value grammar. |
| 5 | Can CI run a real browser without a long setup step? | A headless browser spike. |
| 6 | Should the current 547 KB gzip bundle become a hard CI gate? | Add the gate to CI. |