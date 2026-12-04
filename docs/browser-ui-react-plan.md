# Browser UI React rewrite and Hub Flow board plan

Rewrite `meerai-web-client` in React, TypeScript, Tailwind CSS, and shadcn/ui with identical behavior, and add an n8n-style **Flow** board tab to Hub mode as a visual projection over existing Hub entities.

| | |
| --- | --- |
| **Status** | Direction approved on 2026-12-04; **Phases 0 and 1 implemented**, Leptos removed. |
| **Audience** | Browser UI contributors, Hub contributors, maintainers, release reviewers |
| **Scope** | Full React + TypeScript + shadcn/ui rewrite of `meerai-web-client` (`Agent` and `Hub`), Rust/Wasm core (`meerai-web-core`), and the Hub `Flow` board |
| **Related** | [Browser UI](browser-ui.md) · [Agent Hub](hub.md) · [TUI design](tui-design.md) · [Repository rules](../AGENTS.md) · [shadcn AI Elements](https://ui.shadcn.com/docs/ai-elements) · [React Flow](https://reactflow.dev) · [n8n Docs](https://docs.n8n.io) |

## 1. Overview

Coding UI features and consistent component styles in Leptos CSR (`meerai-web-client/src`, ~43.7k lines of Rust) carries high iteration cost and weak component reuse. Moving the browser presentation layer to React, TypeScript, and shadcn/ui cuts UI iteration time, unlocks accessible Radix primitives and reusable form/overlay components, and enables an intuitive n8n-style workflow board for Hub workspaces.

What does **not** change:

- **Backend, policy, and protocol:** `meerai-web`, `meerai-hub`, `meerai-host`, `meerai-agents`, `meerai-session`, and `meerai-web-protocol` stay Rust-owned. No second authorization path, no client-side policy decision, and no Hub workflow engine are introduced.
- **TUI and CLI:** `meerai-tui` remains untouched and keeps zero `meerai-hub` or `meerai-web` dependencies.
- **Functional parity:** Every workflow in [Browser UI](browser-ui.md) (§2.5, §2.9, §4.1–§4.3) and [Agent Hub](hub.md) (§4.7) keeps identical behavior, keyboard shortcuts, and security invariants. Parity requires zero new HTTP or SSE endpoints. The `Flow` board adds zero new backend authority; its Phase 3b endpoints (§7.14) only persist layout, edit existing triggers, and export blueprints.

## 2. Implemented

- **Shipped browser foundation:** Legacy `meerai-web-client` has been removed; the React + TypeScript + Tailwind + shadcn/ui application lives inside [`meerai-web/app`](../meerai-web/app/package.json) alongside [`meerai-web/assets/`](../meerai-web/assets). `meerai-web-core` compiles to `wasm32-unknown-unknown` (~`454 KB` raw, ~`150 KB` gzip) for `comrak` Markdown AST trees, syntax highlighting, path links, and `meerai-commands`.
- **Transport:** `AgentStreamManager` (`src/transport/sse.ts`) loads `/api/snapshot`, opens `/api/events?after=<id>`, and coalesces `textDelta`/`reasoningDelta` events via `requestAnimationFrame` before flushing structural events (`entryCompleted`, `turnCompleted`, `resyncRequired`). Hub will use `/api/hub/*` and `/api/hub/events` in Phase 3. Rust defines all wire DTOs in [`meerai-web-protocol`](../meerai-web-protocol/src/lib.rs).
- **Packaging and runtime serving:** [`meerai-web/build.rs`](../meerai-web/build.rs#L52) `has_bundle` checks for `index.html` and `assets/`. [`statics.rs`](../meerai-web/src/server/statics.rs#L18-L41) serves `MEERAI_WEB_DIR` (default `target/web`) at runtime only when no bundle is embedded. [`.github/workflows/release.yml`](../.github/workflows/release.yml#L182) installs Node/pnpm and runs `scripts/build-web.py` before building the release binary.
- **CSP:** `default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' blob: data:; font-src 'self'`.

### 2.1 Transcript reducer baseline

The [synthetic fixture](../meerai-web/app/fixtures/transcript.json) starts at cursor `40` with two stored rows and a partial assistant reply. It supplies four ordered event payloads (`41`–`44`), including a delta for a different session, and a resync event with a replacement snapshot at cursor `100`. Each frame stores the SSE `id` and the decoded JSON payload separately; it does not model network timing.

Regenerate the fixture from the Rust wire types and run the golden parity tests in Vitest:

```sh
cargo run --locked --quiet -p meerai-web-protocol --example transcript_pilot_fixture \
  > meerai-web/app/fixtures/transcript.json
pnpm --dir meerai-web/app test
```

The [Vitest reducer and SSE suites](../meerai-web/app/src/state/transcript-reducer.test.ts) check delta assembly, session isolation, replacement of the live row by the final reply, `rAF` coalescing, malformed JSON resilience, exponential reconnect backoff, and replacement of stale state on resync.

### 2.2 React application & `meerai-web-core`

[`meerai-web/app`](../meerai-web/app/package.json) is a React 19, Vite, TypeScript, and Tailwind CSS v4 application (`clsx`, `tailwind-merge`, `zustand`, `lucide-react`, shadcn/ui primitives, AI Elements patterns) with [shadcn/ui configuration](../meerai-web/app/components.json) (`new-york` style, `lucide` icons, `@/*` aliases), `engines: { node: >=24, pnpm: >=12 }`, and `pnpm-lock.yaml`.

```sh
python3 scripts/build-web.py --core-only
cd meerai-web/app
pnpm install --frozen-lockfile
pnpm dev
```

Open the loopback URL printed by Vite (`http://127.0.0.1:5173`). Run `pnpm build` to type-check and build `dist/`, or `python3 scripts/build-web.py` to compile both `meerai-web-core` and Vite into `target/web`.

### 2.3 Phase 0 & Phase 1 progress

Completed in Phases 0 and 1:

- **Directory & HMR proxy:** Moved `app/` and `assets/` under [`meerai-web/`](../meerai-web/build.rs) and deleted `meerai-web-client/`; configured `pnpm typecheck` / `pnpm test` / `pnpm build`, [`dev/origin-guard.ts`](../meerai-web/app/dev/origin-guard.ts) + [`dev/origin-guard.test.ts`](../meerai-web/app/dev/origin-guard.test.ts), [`vite.config.ts`](../meerai-web/app/vite.config.ts) (`strictPort`, loopback-only `MEERAI_WEB_URL` `/api` proxy, 403 `Origin` guard), and favicon/title updates in [`index.html`](../meerai-web/app/index.html).
- **Build & embed integration:** Removed Leptos crate; unified [`scripts/build-web.py`](../scripts/build-web.py) (`meerai-web-core` Wasm + React Vite bundle, `--core-only` flag), updated [`meerai-web/build.rs`](../meerai-web/build.rs), `Makefile` (`build-web`, `build-web-core`), `ci.yml`, `release.yml`, and `meerai-autonomy/src/verify.rs`.
- **Wire contract generation:** `ts-rs` (`TS_RS_LARGE_INT=number`) under the `ts` Cargo feature in [`meerai-web-protocol`](../meerai-web-protocol/Cargo.toml), [`scripts/gen-web-types.py`](../scripts/gen-web-types.py), and 240 generated bindings in `meerai-web/app/src/protocol/generated/`.
- **Theme port:** Pure [`theme.ts`](../meerai-web/app/src/lib/theme.ts) + [`theme.test.ts`](../meerai-web/app/src/lib/theme.test.ts) and semantic `--m-*` CSS variable mapping in [`index.css`](../meerai-web/app/src/index.css).
- **`meerai-web-core` Wasm crate:** Implemented [`markdown.rs`](../meerai-web-core/src/markdown.rs) (`comrak` AST JSON tree matching TUI options), [`code.rs`](../meerai-web-core/src/code.rs) (syntax tokens and path links), [`commands.rs`](../meerai-web-core/src/commands.rs), and [`wasm_api.rs`](../meerai-web-core/src/wasm_api.rs).
- **Phase 1 read-only transcript preview:** Implemented [`src/wasm/`](../meerai-web/app/src/wasm/index.ts), [`transcript-reducer.ts`](../meerai-web/app/src/state/transcript-reducer.ts), [`digest.ts`](../meerai-web/app/src/state/digest.ts), [`agent-store.ts`](../meerai-web/app/src/state/agent-store.ts), [`sse.ts`](../meerai-web/app/src/transport/sse.ts), [`markdown.tsx`](../meerai-web/app/src/components/markdown.tsx), [`code-block.tsx`](../meerai-web/app/src/components/code-block.tsx), and [`transcript-scroll.tsx`](../meerai-web/app/src/components/transcript-scroll.tsx).

## 3. Decisions

| Decision | Choice | Why not the alternative |
| --- | --- | --- |
| D1 — Rewrite approval | Rewrite approved on 2026-12-04; Leptos removed directly in Phase 0/1 since this workspace is single-operator without external Leptos fallback users. Phase 1 establishes hard quality gates (streaming latency, CSP, Markdown parity, bundle budget). | Keeping a legacy Leptos build and dual-UI switcher doubles maintenance with no active users. |
| D2 — Frontend stack | React 19 + TypeScript (strict) + Vite + Tailwind v4 + shadcn/ui (Radix, `new-york`, `lucide`). Copy AI Elements patterns directly without the Vercel AI SDK. Use `zustand`, `@tanstack/react-query`, `@xyflow/react`, `cmdk`, `sonner`, `react-hook-form`, `zod`, and `class-variance-authority`. Use a tiny History API hook for `/` and `/hub` instead of a router library. | Next.js and AI SDK add server/transport abstractions we do not use. A router library is overhead for two routes. Do not pin exact package versions in docs; `pnpm-lock.yaml` is the pin. |
| D3 — Wire contract | Keep Rust (`meerai-web-protocol`) as the single source of truth. Generate TypeScript types with `ts-rs` behind a `ts` Cargo feature into `app/src/protocol/generated/` (never hand-edited). CI exports and fails on `git diff --exit-code`. | Hand-written TS interfaces drift silently from Rust serde tags (`tag = "type", content = "data"`). |
| D4 — Rust/Wasm boundary | Extract a small `meerai-web-core` crate (`wasm-bindgen` `cdylib`) exporting Markdown AST-to-JSON tree (`comrak`), syntax highlighting spans and path links (`code.rs`), and slash-command parsing/completion (`meerai-commands`). React renders elements and owns UI state. | Remark/micromark drifts from TUI `comrak` on description lists, GitHub alerts, footnotes, and math. Keeping app state/reducers in Rust/Wasm repeats Leptos's serialization friction and slows iteration. |
| D5 — State and transcript | Pure TS reducers `(state, action) => { state, effects }` emitting explicit `UiEffect` values (`copy`, `focus`, `scroll`, `title`, `externalUrl`). Agent mode uses `zustand` with `useSyncExternalStore` selectors and `requestAnimationFrame` delta coalescing. Transcript stays in the DOM using `content-visibility: auto` (no virtualization, no canvas). | React Context over root state re-renders the transcript on every token delta. Virtualization breaks native browser find-in-page and text selection ([Browser UI §5](browser-ui.md#5-invariants)). |
| D6 — Delivery and dev loop | Single pipeline in [`scripts/build-web.py`](../scripts/build-web.py) builds `meerai-web-core` (`wasm-bindgen` into `app/src/wasm/pkg/`) plus the Vite React bundle into `target/web`; `--core-only` builds only the Wasm package for HMR dev. Default dev loop: `pnpm dev` (Vite dev server with HMR, `strictPort` on `127.0.0.1:5173`) proxying `/api` to `MEERAI_WEB_URL` (default `http://127.0.0.1:28860`, loopback-only validated at startup). The proxy rewrites `Origin` to the backend origin **only** when incoming `Origin` equals `http://127.0.0.1:<vite port>` or `http://localhost:<vite port>`, returns `403` for any other `Origin`, passes requests without `Origin` unchanged (backend still enforces `Origin` on mutations), and forwards Basic auth. Embedded smoke tests run `python3 scripts/build-web.py` + Cargo build. | `vite build --watch` triggers multiple full rebuilds across bursts of edits. Serving under a second URL prefix creates route-divergence bugs. Weakening `meerai-web/src/auth.rs` `Origin` checks violates security invariants. |
| D7 — Directory lifecycle | React app lives directly at `meerai-web/app/` alongside `meerai-web/assets/` and workspace crate `meerai-web-core/`. `meerai-web-client` has been deleted completely. | Keeping two web directories creates unnecessary indirection. |
| D8 — Hub `Flow` board | Add a 7th Hub tab named `Flow` after `Team` using `@xyflow/react` (DOM nodes, MIT). The board is a **live projection** over existing Hub entities (`workspaces`, `agents`, `triggers`, `runs`, `tasks`, `workspace-links`, `discovery`). Gestures invoke `/api/hub/*` endpoints immediately and open prefilled forms/confirmations. Workspace layout (node positions, collapsed lanes, groups, sticky notes) persists in `<workspace>/.meerai/board.json` via §7.14 endpoints; per-browser view state (viewport, minimap, outline toggle) persists in `localStorage` (`meerai.board-view.v1.<workspace-id>`). Undo/redo covers layout only. | An executable DAG engine conflicts with [Agent Hub §8](hub.md#8-non-goals) (flat 2-level org, no item-passing engine, triggers cannot mutate mode/model/permissions). Node-RED draft/deploy adds a second state machine. WebGL/canvas in v1 loses DOM accessibility, text selection, and shadcn reuse. |

## 4. Target architecture

### 4.1 System data flow

```mermaid
flowchart LR
  Host["meerai-web HTTP and SSE (/api/*, /api/hub/*)"] --> Transport["transport/ (fetch, EventSource, rAF batching)"]
  Transport --> AgentStore["state/agent-store (zustand + pure reducers)"]
  Transport --> HubQuery["state/hubQuery (TanStack Query + SSE cache patch)"]
  AgentStore --> AgentUI["features/agent/"]
  HubQuery --> HubUI["features/hub/ (chat, team, work, triggers, ops, workspace, flow)"]
  WasmCore["meerai-web-core.wasm (comrak tree, highlight, commands)"] --> SharedUI["components/ (Markdown, CodeBlock, Composer)"]
  SharedUI --> Primitives["components/ui/ (shadcn + Radix + cva)"]
  AgentUI --> SharedUI
  HubUI --> SharedUI
```

### 4.2 Directory structure

Workspace frontend directory `meerai-web/app/` alongside `meerai-web-core/`:

```text
meerai-web-core/                 # Rust wasm-bindgen cdylib (comrak tree, highlight, commands)
meerai-web/app/
  index.html
  package.json
  pnpm-lock.yaml
  vite.config.ts
  components.json
  src/
    app/                         # Root shell, mode switcher (/ vs /hub), History hook, keymap, UiEffect runner
    protocol/generated/          # ts-rs output from meerai-web-protocol (read-only)
    transport/                   # HTTP client (Content-Type + same-origin), SSE manager, reconnect/resync
    state/                       # Pure TS reducers, UiEffect types, zustand Agent store, TanStack Query keys/patchers
    wasm/                        # Typed wrapper + fallback loader for meerai-web-core
    components/ui/               # Unmodified shadcn/ui primitives + cva variants
    components/                  # Shared domain components (Markdown, CodeBlock, Composer, Transcript, ModalShell, forms)
    features/
      agent/                     # Sessions rail, inspector, transcript, approvals, questions, control panel, settings
      hub/
        chat/                    # HubTabStrip, transcript reuse, inline inbox, right requests panel
        team/                    # Orchestrator card, Workers grid, AgentForm, CapabilityPicker
        work/                    # Task board + grouped run history + cleanup
        triggers/                # Schedule & webhook triggers + token reveal
        ops/                     # Recovery card, approvals, permission/env requests, questions, notifications
        workspace/               # Workspace settings cards, wizard, directory browser, trust review
        flow/                    # React Flow canvas, lanes, custom nodes/edges, outline view, run trace overlay
    lib/                         # Theme resolver, time/token formatting, layout utils
  tests/                         # Vitest unit, reducer parity, and component tests
  e2e/                           # Playwright + axe-core tests against embedded loopback server
```

### 4.3 Layer rules

| Layer | Allowed imports | Forbidden |
| --- | --- | --- |
| `protocol/generated/` | None | Manual edits; non-generated DTO types |
| `state/` | `protocol/`, `lib/` | `react`, `react-dom`, `window`, `document`, `fetch`, `EventSource` |
| `transport/` | `protocol/`, `state/` action types | React components; DOM access; `localStorage` |
| `wasm/` | `meerai-web-core` pkg, `protocol/` | Rendering HTML strings; calling `fetch` |
| `components/ui/` | Radix, `clsx`, `tailwind-merge`, `cva`, `lucide-react` | App state, transport, business logic |
| `components/` & `features/` | `state/`, `components/ui/`, `wasm/`, `lib/` | Inline restyling of primitives (add a `cva` variant instead); `dangerouslySetInnerHTML`; `fetch`; external fonts/scripts/telemetry |

### 4.4 Transport

- **Snapshot-first + cursor resume:** Agent loads `GET /api/snapshot`, captures `event_id`, and opens one `EventSource` to `/api/events?after=<id>`. Hub loads workspace/agent/inbox queries via `GET /api/hub/*` and opens one `EventSource` to `/api/hub/events`.
- **Resync & reconnect:** `ResyncRequired` discards stale stream state and triggers a fresh snapshot/query invalidation. Leaving a mode or unmounting closes its `EventSource` cleanly (never two concurrent streams per mode). Transient drops back off exponentially (`50ms`–`5s`) and surface a disconnected banner with manual `Reconnect`.
- **Delta coalescing & Hub cache patching:** Incoming `ItemDelta` events buffer in a frame queue flushed once per `requestAnimationFrame` before structural events (`ItemCompleted`, `TurnCompleted`). Hub SSE events patch TanStack Query caches in-place for high-frequency run/agent status updates and invalidate coarse lists when needed.
- **Same-origin mutation headers:** All `POST`, `PUT`, and `DELETE` requests send `Content-Type: application/json`, matching [`meerai-web/src/auth.rs`](../meerai-web/src/auth.rs).

### 4.5 State and `UiEffect`

Pure reducers `(state, action) => { state, effects }` return explicit `UiEffect` records consumed by a single effect runner in `app/`:

- `CopyText(text)` (requires user gesture context for `navigator.clipboard.writeText`)
- `FocusElement(targetId)` / `RestoreFocus(openerId)`
- `ScrollTranscriptToBottom` (honoring the `80px` near-bottom auto-follow threshold)
- `SetDocumentTitle(title)`
- `OpenExternalUrl(url)` (scheme-validated `http:`/`https:` only)
- `NotifyToast(kind, message)` (rendered via `sonner`, never replacing durable error banners)

Browser storage holds **no** transcript, draft, prompt queue, or secret (`meerai.browser-theme` and `meerai.board-view.v1.<workspace-id>` view state only).

### 4.6 Rust/Wasm core (`meerai-web-core`)

| Export | Backing Rust crate/code | Purpose and contract |
| --- | --- | --- |
| `markdown_render_tree(src: &str)` | `comrak` (same options as `meerai-tui/src/markdown.rs`) | Returns JSON AST nodes: headings, lists, task lists, tables with column alignment, fenced code (`lang`), blockquotes & GitHub alerts, footnotes, description lists, inline/display math, front matter, scheme-checked links (`http`, `https`, `mailto`), images rendered as links (no remote auto-load), and HTML blocks/inline HTML rendered as inert plain text. |
| `highlight(lang: &str, code: &str)` | Port of legacy `highlight.rs` | Returns `{ kind, text }[]` semantic token spans; CSS owns color via `--m-*` tokens. |
| `list_commands()`, `parse_slash_command(input)`, `complete_command(prefix)` | `meerai-commands` | Single source of truth for slash-command names, descriptions, aliases, and argument completion. |

React traverses the JSON render tree into JSX elements; ESLint `react/no-danger` stays enabled repo-wide. If Wasm fails to initialize, `wasm/` falls back to plain `<pre>`/text rendering and displays a non-fatal degradation banner. Phase 1 establishes the `meerai-web-core.wasm` gzip size budget from measurement.

### 4.7 Theme mapping and layout constants

| `ThemeTokensDto` validation (`#rgb`, `#rrggbb`, or safe CSS color names) and contrast calculation (`--m-on-accent`, `--m-on-warning`) live in `app/src/lib/theme.ts`. Map shadcn/ui CSS variables onto `--m-*` custom properties in `index.css`:

| shadcn / Tailwind variable | `--m-*` token | Role |
| --- | --- | --- |
| `--background` | `--m-bg` | App canvas (`#121212` dark / `#f5f5f5` light) |
| `--card` | `--m-surface` | Panels, cards, rails (`#171717`) |
| `--popover` | `--m-surface-high` | Raised menus, popovers, dialogs (`#212121`) |
| `--foreground`, `--card-foreground`, `--popover-foreground` | `--m-text` | Primary text (`#e8e8e8`) |
| `--muted-foreground` | `--m-muted` | Secondary text (plus `--m-faint` utility token) |
| `--border`, `--input` | `--m-border` | `1px` hairlines and input borders |
| `--primary` | `--m-accent` | Neutral accent (`#d4d4d4` dark / `#2e2e2e` light) |
| `--primary-foreground` | `--m-on-accent` | Computed contrast foreground on `--m-accent` |
| `--ring` | `--m-interactive` | Focus ring |
| `--destructive` | `--m-error` | Errors and destructive controls |
| `--m-warning`, `--m-success`, `--m-info`, `--m-diff-*`, `--m-code-function` | Same `--m-*` tokens | Status badges, diffs, syntax, Flow edge port colors |

Preserve all layout geometry from [Browser UI §2.5](browser-ui.md#25-leptos-client): `46px` top bar, `28px` status bar, `840px` max conversation column (`--thread-max`), `clamp(232px, 21vw, 272px)` left rail, `80px` near-bottom scroll-follow threshold, and `env(safe-area-inset-*)` mobile spacing.

### 4.8 Shared component catalog

| React component | Replaces Leptos source | Notes |
| --- | --- | --- |
| `ModalShell` | [`views/modals/chrome.rs`](../meerai-web-client/src/views/modals/chrome.rs) | Radix `Dialog` wrapper with backdrop click-to-close, focus trap/restore, optional footer |
| `Combobox` | [`views/combobox.rs`](../meerai-web-client/src/views/combobox.rs) | Prefix-first ranking, `Tab` completion, accessible listbox |
| `Markdown` | [`markdown.rs`](../meerai-web-client/src/markdown.rs) | Walks `meerai-web-core` JSON render tree; zero `innerHTML` |
| `CodeBlock` | [`highlight.rs`](../meerai-web-client/src/highlight.rs) + transcript | Copy button + semantic span tokens |
| `TranscriptScroll`, `ActivityDigest`, `ToolRow`, `SubagentCard` | [`views/transcript.rs`](../meerai-web-client/src/views/transcript.rs) | Shared by Agent, Hub Chat, and Subagent overlay; `content-visibility: auto` |
| `Composer` | [`views/composer.rs`](../meerai-web-client/src/views/composer.rs), [`composer_controls.rs`](../meerai-web-client/src/views/composer_controls.rs) | Multiline IME input, `@` mentions, `/` completion, queue strip, model/effort/temp/mode chips |
| `InboxItemCard`, `PermissionRequestCard`, `EnvRequestCard` | [`views/hub/inline_inbox.rs`](../meerai-web-client/src/views/hub/inline_inbox.rs), [`inbox.rs`](../meerai-web-client/src/views/hub/inbox.rs) | Shared across Hub Chat thread, Chat right panel, Ops tab, and Flow parked drawer |
| `ConfirmDialog` | [`views/modals/hub_confirm.rs`](../meerai-web-client/src/views/modals/hub_confirm.rs) | Single confirmation surface for destructive Agent, Hub, and Flow actions |
| `CapabilityPicker` | [`views/modals/hub_picker.rs`](../meerai-web-client/src/views/modals/hub_picker.rs) | Catalog-only picker for MCP, subagents, tools, env keys, and external dirs |
| `AgentForm`, `TriggerForm` | [`views/modals/hub_agent.rs`](../meerai-web-client/src/views/modals/hub_agent.rs), [`views/hub/triggers.rs`](../meerai-web-client/src/views/hub/triggers.rs) | `react-hook-form` + `zod`; shared by Team/Triggers tabs and Flow inspector |
| `ProviderFields` | [`views/provider_fields.rs`](../meerai-web-client/src/views/provider_fields.rs) | Shared between Agent provider modal and Hub credential modal |
| `DiffView` | [`views/modals/workspace.rs`](../meerai-web-client/src/views/modals/workspace.rs) | Unified + split diff viewer with stage/unstage actions |

Include a dev-only `/__ui` component gallery route (`import.meta.env.DEV` tree-shaken out of production builds) to visually verify components across `--m-*` themes.

### 4.9 Keyboard and focus handling

Port [`keymap.rs`](../meerai-web-client/src/keymap.rs) to `app/src/app/keymap.ts`, matching every shortcut in [Browser UI §4.3](browser-ui.md#43-browser-shortcuts) (`Alt+K`, `Alt+A`, `Alt+[`/`]`, `Alt+1`–`9`, `Alt+S`, `Ctrl+B`, `Alt+M`, `Alt+L`, `Alt+Shift+D`/`F`, `Alt+G`, `Alt+X`, `Alt+C`, `?`, approval single-key bindings `y`/`t`/`a`/`n`/`r`/`c`). Radix `Dialog` and `Popover` own focus trapping and focus restore to the opener.

## 5. Dependencies

Exact versions are locked in `pnpm-lock.yaml` at implementation time rather than pinned in prose.

| Package | Purpose | Replaces |
| --- | --- | --- |
| `react`, `react-dom`, `typescript`, `vite`, `@vitejs/plugin-react` | UI runtime, strict typechecking, bundling | `leptos` CSR + `meerai-web-bindgen` for UI |
| `tailwindcss`, `@tailwindcss/vite`, `clsx`, `tailwind-merge`, `class-variance-authority` | Styling, `--m-*` theme utilities, component variants | Hand-authored CSS classes in `styles/app.css` |
| `@radix-ui/*` (via shadcn/ui), `lucide-react` | Accessible dialogs, popovers, tabs, selects, tooltips, icons | `views/modals/chrome.rs`, `views/icons.rs`, manual focus trap |
| `zustand` | High-frequency Agent session stream & transcript state | `StoreHandle` (`RwSignal<AppState>`) |
| `@tanstack/react-query` | Hub REST fetching, caching, SSE patch updates | Manual `fetch` + signal state in `state/hub.rs` |
| `@xyflow/react` (MIT) | Hub `Flow` board canvas, pan/zoom, minimap, handles, edges | New capability |
| `cmdk` (via shadcn `Command`) | Command palette (`Alt+K`) and Flow node creator palette | Custom filter list in `views/modals/session_ops.rs` |
| `sonner` | Ephemeral copy/action toasts | Ad-hoc status notices |
| `react-hook-form`, `zod`, `@hookform/resolvers` | Typed validation for Agent, Trigger, Workspace, Provider, Settings forms | `state/forms.rs` |
| `vitest`, `@testing-library/react`, `playwright`, `@axe-core/playwright`, `eslint` (`typescript-eslint`, `react-hooks`, `jsx-a11y`, `react/no-danger`) | Unit/parity, component, E2E, accessibility, and XSS static checks | New JS/TS verification tooling alongside `cargo test` |

## 6. Parity inventory

Every legacy module maps to a React feature module and delivery phase:

| Legacy module(s) | React module | Phase | Scope source |
| --- | --- | --- | --- |
| `views/app.rs`, `views/header.rs`, `views/icons.rs`, `views/mod.rs` | `app/` (`Shell`, `TopBar`, `StatusBar`, `TabStrip`) | 2 | [Browser UI §2.5](browser-ui.md#25-react--meerai-web-core-client), [§4.3](browser-ui.md#43-browser-shortcuts) |
| `views/sessions.rs` | `features/agent/SessionsRail` | 2 | [Browser UI §2.9](browser-ui.md#29-implemented-browser-parity) |
| `views/sidebar.rs` | `features/agent/Inspector` | 2 | [Browser UI §2.9](browser-ui.md#29-implemented-browser-parity) (MCP trust/errors, Diagnose, Changed files, Subagents) |
| `views/transcript.rs` | `components/TranscriptScroll` + `features/agent/Transcript` | 1–2 | [Browser UI §2.5](browser-ui.md#25-react--meerai-web-core-client) (digests, clocks, turn rail, `↓ Latest`) |
| `views/composer.rs`, `views/composer_controls.rs`, `views/combobox.rs`, `views/modals/session_ops.rs` (`QueuedEdit`) | `components/Composer`, `components/Combobox` | 2 | [Browser UI §2.9](browser-ui.md#29-implemented-browser-parity) (IME, `@` mentions, `/` commands, queue strip, steer/edit/remove) |
| `views/modals/input.rs`, `views/question_option.rs` | `features/agent/ApprovalDialog`, `QuestionDialog` | 2 | [Browser UI §4.2](browser-ui.md#42-approval-decisions), [§2.9](browser-ui.md#29-implemented-browser-parity) |
| `views/modals/provider.rs`, `views/provider_fields.rs` | `features/agent/ProviderModals`, `components/ProviderFields` | 2 | [Browser UI §2.9](browser-ui.md#29-implemented-browser-parity) |
| `views/settings.rs`, `views/appearance.rs` | `features/agent/SettingsDialog` | 2 | [Browser UI §2.5](browser-ui.md#25-react--meerai-web-core-client) |
| `views/modals/session_ops.rs`, `views/modals/workspace.rs`, `views/modals/dispatch.rs`, `views/modals.rs`, `views/modals/chrome.rs` | `features/agent/{ControlPanel, DiffModal, SearchModal, TerminalModal, RunsModal, SubagentOverlay, RewindModal, CommandPalette, HelpModal, McpModal, VaultResetModal}` | 2 | [Browser UI §2.9](browser-ui.md#29-implemented-browser-parity) (Context, Loop, Memory, Routing, Packs, Diagnostics, Subagent, ACP, Shell) |
| `views/hub/shell.rs`, `views/hub/inspector.rs`, `views/hub/mod.rs` | `features/hub/HubShell`, `HubRail`, `HubInspector` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) |
| `views/hub/chat.rs`, `views/hub/inline_inbox.rs` | `features/hub/chat/` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) (`HubTabStrip`, effort/temp chips, right requests panel, `Auto ·` source pills) |
| `views/hub/workers.rs`, `views/modals/hub_agent.rs`, `views/modals/hub_picker.rs` | `features/hub/team/` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) (Orchestrator vs Workers, templates, capability pickers) |
| `views/hub/tasks.rs`, `views/hub/runs.rs` | `features/hub/work/` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) (task board, grouped runs, inline amend/continue, cleanup) |
| `views/hub/triggers.rs` | `features/hub/triggers/` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) (cron+TZ, webhook URL/secret/rotate/revoke) |
| `views/hub/inbox.rs` | `features/hub/ops/` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) (recovery, approvals, permissions, env requests, notifications) |
| `views/hub/settings.rs`, `workspace_models.rs`, `workspace_mcp.rs`, `workspace_telegram.rs`, `workspace_items.rs`, `directory.rs` | `features/hub/workspace/` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) (models, budget, network, env, MCP, Telegram, subagents, tools, external dirs, lifecycle) |
| `views/hub/providers.rs`, `views/hub/credential.rs` | `features/hub/HubProvidersDialog` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) (isolated Hub vault, copy from Agent vault) |
| `views/modals/hub_workspace.rs`, `hub_dir_browser.rs`, `hub_session_recovery.rs`, `hub_trust.rs`, `hub_confirm.rs` | `features/hub/modals/` + `components/ConfirmDialog` | 3 | [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) (3-step wizard, dir browser, recovery, trust review) |
| *(New)* | `features/hub/flow/` | 4 | §7 below |

## 7. Hub `Flow` board

### 7.1 Goal and principles

`Flow` is a 7th Hub tab placed right after `Team`. It gives operators an intuitive spatial map of who enters the workspace, who orchestrates, which workers exist, what triggers fire, what resources each agent can touch, and what is running or parked right now.

1. **Projection, not engine:** Nodes and edges are derived purely from `workspaces`, `agents`, `triggers`, `runs`, `tasks`, `discovery`, and `workspace-links`.
2. **Existing endpoints only:** Every action calls an existing `/api/hub/*` endpoint immediately. No draft/deploy step exists.
3. **Server is authority:** Clamping (`403`, orchestrator ceiling, `tool_profile`) and validation errors appear inline in the node inspector; failed optimistic edge creations roll back immediately.
4. **List tabs remain first-class:** `Team`, `Work`, `Triggers`, `Ops`, and `Workspace` stay unchanged.
5. **No secrets on canvas:** Only key names and `is_set` status render; env/webhook/Telegram secrets stay out of DOM attributes and `localStorage`.
6. **Keyboard-complete:** Every action works without a mouse via the Outline view and inspector forms.

### 7.2 Prior art

| Tool | Borrow | Reject and why |
| --- | --- | --- |
| **n8n** | Left-to-right flow; `Tab` / `+` handle node creator with search; right node inspector; per-node execution status rings and edge run counters; sticky notes; tidy-up button; reopening past runs on canvas | Pinned mock data, `{{ }}` expressions, and item-passing semantics; Hub runs prompts on agents, not JSON items between nodes |
| **Make.com** | Animated run bubbles traveling along active edges | Conditional routers/filters; Hub has no declarative branch conditions |
| **Zapier** | Linear top-to-bottom stack | Used as the accessible **Outline** view mode (`O`), not the main canvas |
| **Node-RED** | — | Explicit Deploy/Draft dirty state; Hub applies edits immediately like existing modals |
| **Lucidchart** | Four structural swimlanes, smart alignment guides, snap-to-grid, auto-layout, group containers | — |
| **Figma** | Infinite canvas, Space+drag pan, `Shift+1` fit all, `Shift+2` zoom selection, right properties inspector, multi-select marquee, quick-action palette | Multiplayer cursors/presence; Hub is single-operator |
| **tldraw / Excalidraw** | Canvas-local sticky notes for operator annotations | Freehand drawing tools |
| **ComfyUI / Unreal Blueprints** | Color-coded typed ports; dimming invalid target handles while dragging a connection | Arbitrary graph cycles or arbitrary node wiring |

### 7.3 Five-lane layout and workspace links

```mermaid
flowchart LR
  subgraph Top["Linked Workspaces (Ghost Nodes)"]
    Linked["Linked Workspace Orchestrator"]
  end
  subgraph L1["1. Inputs"]
    Chat["Operator Chat"]
    Cron["Schedule Trigger"]
    Hook["Webhook Trigger"]
    Tg["Telegram Bridge"]
  end
  subgraph L2["2. Manager"]
    Orch["Workspace Orchestrator"]
  end
  subgraph L3["3. Workers"]
    W1["Worker: explorer"]
    W2["Worker: implementer"]
  end
  subgraph L4["4. Subagents"]
    Sub1["Subagent: codebase-research"]
    Sub2["Subagent: test-runner"]
  end
  subgraph L5["5. Resources"]
    Mcp["MCP Server"]
    Tool["Custom Tool"]
    Dir["External Dir"]
    Env["Env Var"]
  end
  Chat --> Orch
  Cron -->|fires| Orch
  Hook -->|fires| W1
  Tg -->|routes| Orch
  Orch -->|manages| W1
  Orch -->|manages| W2
  W1 -.->|reports| Orch
  Orch -.->|links| Linked
  W1 -->|delegates| Sub1
  W1 -->|delegates| Sub2
  W2 -->|delegates| Sub1
  W2 -->|delegates| Sub2
  W1 -->|uses| Mcp
  W2 -->|uses| Dir
  W2 -->|uses| Tool
  W2 -->|uses| Env
```

- **Deterministic auto-layout:** `Tidy up` (`Alt+Shift+T`) arranges nodes across the 5 fixed vertical lanes (`Inputs`, `Manager`, `Workers`, `Subagents`, `Resources`) plus a top row for linked-workspace ghost nodes, ordering nodes with a single-pass barycenter sort in pure TypeScript (zero extra layout dependency in v1).

### 7.4 Node catalog

| Node | Backing DTO / data | Card displays | Inspector actions (existing + §7.14 endpoints) | Creation path |
| --- | --- | --- | --- | --- |
| **Operator chat** | Selected workspace orchestrator thread | Active thread count, open status | `Open chat` (navigates to `Chat` tab) | Always present when workspace has orchestrator |
| **Schedule trigger** | `HubTriggerDto` (`kind: schedule`) | Cron/`every` spec, `timezone`, `enabled`, `next_fire_ms` | `Edit` (spec, timezone, prompt via `update`), Enable/Disable (`toggle`), Delete (`delete` + `ConfirmDialog`) | `+` / palette → `TriggerForm` → `POST /api/hub/triggers` |
| **Webhook trigger** | `HubTriggerDto` (`kind: webhook`) | Auth mode (`bearer` / `hmac_sha256`), masked path, `enabled` | `Edit` (prompt via `update`), `Copy URL`, `Enable`/`Disable`, `Rotate token`, `Revoke token`, `Delete` (one-time secret banner on create/rotate) | `+` / palette → `TriggerForm` → `POST /api/hub/triggers` |
| **Telegram bridge** | Workspace Telegram status (`WorkspaceDiscoveryDto`) | Bot enabled/trust state, chat ID summary | Configure/Trust/Test/Clear (delegates to `Workspace` Telegram card/modal) | `Workspace` tab or node shortcut |
| **Orchestrator** | `HubAgentDto` (`role: orchestrator`) | `Auto (fixed)` badge, `Delegate only` badge, model/provider, rolling budget meter, active run ring | `Run` (`POST /api/hub/agents/{id}/run`), `Open chat`, `Configure` (`AgentForm` → `update`), `Pause`/`Resume` | Created by workspace wizard |
| **Worker** | `HubAgentDto` (`role: worker`) | Template badge, `tool_profile`, `approval_mode`, `workspace_isolation`, `notify_manager`, model, budget, active tool, open `hub_tasks` count | `Run`, `Open chat`, `Configure` (`AgentForm`), `Pause`/`Resume`, `Delete` (`ConfirmDialog`) | Palette template → prefilled `AgentForm` → `POST /api/hub/agents`; or `Seed starter workers` |
| **Subagent def** *(Subagents lane)* | `WorkspaceSubagentItemDto` | Definition name, source tier, incoming `delegates` edges | View/Configure in `Workspace` subagents card | `.meerai/agents/*.md` or `Workspace` subagents card |
| **MCP server** | `WorkspaceDiscoveryDto` MCP entry | Transport, status (`configured`/`connected`/`failed`/`needs_trust`/`needs_auth`), tool count, error text | `Trust workspace MCP`, Auth/Settings jump (`Workspace` tab) | Configured in `Workspace` MCP card |
| **Custom tool** | `WorkspaceDiscoveryDto` `.meerai/tools/*.yml` | Tool ID, `TrustState` badge | `Trust tools` (`POST /api/hub/workspaces/trust`) | `.meerai/tools/*.yml` + `Workspace` trust |
| **External dir** | Workspace external dir entry | Canonical path, `read`/`edit` access badge | Add/Remove (`POST /api/hub/workspaces/dirs`) | Wizard step 2 or `Workspace` tab |
| **Env var** | `WorkspaceEnvEntryDto` | `key`, `is_secret` lock icon, `is_set` badge (never the value) | Set/Delete (`POST /api/hub/workspaces/env/{set,delete}`) | `Workspace` Environment & Secrets card |
| **Linked workspace** | `hub_workspace_links` entry | Target workspace name, directed link indicator | Open workspace, Remove link (`POST /api/hub/workspace-links/delete`) | Drag `links` port or inspector → `POST /api/hub/workspace-links` |
| **Sticky note / Group** | `.meerai/board.json` metadata | Note text or group title | Edit text/palette color, delete | `Shift+S` or selection group action (saved in `.meerai/board.json`) |

### 7.5 Edge catalog and typed connection rules

| Edge type | Source → Target | Meaning & visual | Interactive behavior |
| --- | --- | --- | --- |
| `fires` | Trigger → Agent | Trigger targets `agent_id` | Drag target end to another agent in the same workspace → `ConfirmDialog` (`"Webhook URL and secret stay the same; future calls run on <agent>"`) → `POST /api/hub/triggers/{id}/update` |
| `routes` | Telegram → Orchestrator | Outbound polling & callback bridge | Read-only structural link |
| `manages` | Orchestrator → Worker | Flat 2-level ownership (`managed_by`) | Structural; read-only |
| `reports` | Worker → Orchestrator | `notify_manager` mode (`always` solid, `on_exception` dashed, `never` hidden/faint) | Click edge → segmented `always \| on_exception \| never` popover → `POST /api/hub/agents/{id}/update` |
| `delegates` | Agent → Subagent definition | `HubAgentCapabilities.subagents` grant (`allow` / `ask`), multi-subagent per worker | Drag agent `delegates` port → subagent node → level picker (`allow \| ask`) → `POST /api/hub/agents/{id}/update` (server clamps to orchestrator ceiling & `tool_profile`; `403` rolls back with inline error); `Delete` opens `ConfirmDialog` and removes grant |
| `uses` | Agent → Resource (MCP, Tool, External Dir, Env) | `HubAgentCapabilities` grant (`allow`/`ask`/`deny` or `read`/`read_write`), shown with `--m-*` color + icon + text label (never color alone) | Drag handle → opens prefilled capability level picker → `POST /api/hub/agents/{id}/update` (clamped by server); `Delete` edge opens `ConfirmDialog` → removes grant |
| `links` | Orchestrator → Linked Workspace | Directed `hub-message_orchestrator` permission | Drag or delete calls `/api/hub/workspace-links{,/delete}` |

**Typed handle constraints:** Dragging from any port highlights valid targets and dims invalid targets. Subagent nodes accept only `delegates` from agents, cannot be triggered, and have no outgoing edges. `Worker→Worker` edges and `Trigger→Resource` edges are rejected at handle validation (enforcing [Agent Hub §8](hub.md#8-non-goals)).

### 7.6 Interactions and inspector

| Gesture / Key | Action | Notes |
| --- | --- | --- |
| Drag canvas / `Space`+drag / trackpad | Pan & zoom | — |
| `Shift+1` / `Shift+2` / `Shift+0` | Fit all / zoom selection / 100% | Active only when canvas has focus and no text input has focus |
| Drag marquee / `Shift`+click | Multi-select nodes | — |
| `N` or `Tab` (or `+` port drag-drop) | Open node creator palette (`cmdk`) | Lists only starter worker templates, trigger kinds, and **catalog-discovered** resources |
| `Enter` or double-click node | Open right resizable inspector panel | Reuses `AgentForm`, `TriggerForm`, `InboxItemCard`, `PermissionRequestCard`, `EnvRequestCard` |
| `Delete` / `Backspace` | Delete selected edge or node | Always routes through `ConfirmDialog` for server entities |
| `Alt+Shift+T` | Tidy up (run 5-lane auto-layout) | Leaves local sticky notes in place unless selected |
| `M` / `O` / `Shift+S` | Toggle Minimap / Outline view / Add sticky note | — |
| `Ctrl+Z` / `Cmd+Z` (and `Shift+Z`) | Undo / redo | **Layout-only** (positions, notes, groups); never reverses server API mutations |

Verify shortcuts do not conflict with [Browser UI §4.3](browser-ui.md#43-browser-shortcuts) (`Alt+1`–`9`, `Alt+S`, `Ctrl+B`, `Alt+K`, `?`, etc.).

### 7.7 Live execution overlay and Run Trace

- **Node status rings:** Derived from active/recent `HubRunDto` states (`running` pulse, `parked` warning ring, `failed`/`interrupted` error ring, `done` brief highlight, `paused` dimmed). Respects `prefers-reduced-motion` (static border/badge instead of pulse/bubble animation).
- **Parked badge:** Clicking a `parked` badge (`approval`, `question`, `env`) opens the inspector directly to the matching `InboxItemCard`, `PermissionRequestCard`, or `EnvRequestCard`.
- **Edge activity & counters:** Correlates `HubRunDto` (`trigger_id`, `parent_run_id`, `origin: chain`) to flash `fires`, `manages`, and `reports` edges on events and show compact run counts on edges.
- **Run trace mode:** Selecting any run from `Work` or a node's recent runs enters **Run trace** on the canvas: highlights the subgraph linked by `trigger_id`, `parent_run_id`, and `task_id`, dims unrelated nodes, and provides a timeline scrubber over the run's timestamps.
- **Cost tint toggle:** Optional canvas overlay shading agent nodes by rolling window spend vs. `max_cost_usd`.

### 7.8 Accessibility

Pressing `O` (or clicking the `Outline` segmented toggle) switches the `Flow` tab to a semantic keyboard-navigable tree/list of Lanes → Nodes → Outgoing Connections → Parked Actions, keeping screen-reader and keyboard parity without spatial dragging. Standard Hub tabs (`Team`, `Work`, `Triggers`, `Ops`, `Workspace`) also remain intact.

### 7.9 Performance budget and WebGL / Wasm escalation

- **v1 budget (DOM nodes via `@xyflow/react`):** Target `<100ms` first render and `60fps` pan/zoom at `<=200` nodes and `<=500` edges per workspace.
- **Escalation thresholds (only if measured budgets fail at larger scale):**
  1. `onlyRenderVisibleElements` in `@xyflow/react` (`>300` nodes).
  2. Custom WebGL edge/bubble renderer (`regl` / PixiJS, or Rust `wgpu`→WebGL2 via Wasm) while keeping DOM nodes for accessibility and text selection (`>1,000` nodes/edges).
  3. Off-thread layout in a Web Worker using a Rust layout crate in Wasm or `elkjs` (`>1,000` nodes).
- **Other optional Rust/Wasm candidates (post-cutover, measured only):** `similar` for huge workspace diffs and `nucleo` for fuzzy search ranking. **Invariant:** transcript text never moves onto a `<canvas>` or WebGL surface.

### 7.10 Persistence

Workspace layout persists in `<workspace>/.meerai/board.json` via the §7.14 endpoints, while per-browser view state (`viewport`, `minimap`, `outline`) persists in `localStorage` under `meerai.board-view.v1.<workspace-id>`:

- **Schema (`version: 1`):** `{ "version": 1, "nodes": { "<node-key>": { "x": number, "y": number } }, "collapsed_lanes": string[], "groups": [{ id, title, x, y, w, h, color }], "notes": [{ id, text, x, y, w, h, color }] }`.
- **Portable node keys:** `chat`, `telegram`, `agent:<name>` (keyed by agent name so coordinates stay portable across blueprint export/import), `trigger:<id>`, `mcp:<server>`, `tool:<id>`, `subagent:<id>`, `dir:<path>`, `env:<key>`, `link:<workspace>`.
- **Validation limits (read and write):** file size `<= 256 KiB`; `<= 2,000` node positions; `<= 200` notes; `<= 50` groups; note text `<= 2,000` chars; finite coordinates within `±1e6`; `color` restricted to a fixed palette enum (never arbitrary CSS). Unknown fields are dropped.
- **Concurrency & saves:** Writes use atomic temp+rename and require `base_sha256` (`409` Conflict returns the current file + `sha256`). The client debounces saves (~`800ms` after drag end) and on `409` reloads the server layout and re-applies local moves.
- **Trust & stale entries:** `board.json` grants zero capabilities or tools, so it requires no SHA-256 trust gate; its text is treated as untrusted display text. Unknown or stale keys are ignored; new entities auto-place into their lane without clobbering saved coordinates.

### 7.11 Security

- Canvas labels and `board.json` note/group titles come from sanitized text (`textContent`, JSX text interpolation; never HTML).
- Capabilities/permissions are never trusted client-side; server responses remain authoritative on every mutation.
- Env values, Telegram bot tokens, and rotated webhook secrets (beyond the existing one-time reveal banner) are never cached in flow store, `board.json`, or `localStorage`.

### 7.12 Board sub-phases and acceptance checks

| Sub-phase | Scope | Acceptance check |
| --- | --- | --- |
| **4a — Read-only graph + live overlay** | Projection mapper, 5-lane layout, all §7.4 nodes & §7.5 edges, `Outline` view, live run rings, parked drawer, `board.json` read + `localStorage` view state, `Tidy up` | Fixture tests verify deterministic node/edge count for orchestrator + workers + multi-subagent delegations + triggers + resources; parked click resolves an approval without leaving `Flow` |
| **4b — Interactive editing** | Requires Phase 3b: `fires` re-target + `TriggerForm` edit, `reports` mode popover, drag `delegates` / `uses` / `links` edges with invalid-target dimming, `+` node palette (`cmdk`), inspector `AgentForm`/`TriggerForm` mutations, `ConfirmDialog` deletes, `board.json` debounced save + `409` merge, sticky notes/groups, blueprint export toolbar, layout undo | Dragging `Worker→Worker` is rejected; `fires` drag keeps webhook URL/secret and calls `POST /api/hub/triggers/{id}/update`; `delegates` drag calls `POST /api/hub/agents/{id}/update`; server `403` clamp error rolls back edge and renders inline message |
| **4c — Run trace and polish** | `Run trace` subgraph filter + timeline scrubber, cost tint toggle, edge run counters, keyboard audit, performance benchmark at 200 nodes | Scrubber isolates `parent_run_id`/`trigger_id` chain; `axe-core` reports zero critical/serious violations on `Outline` and inspector |

### 7.13 Org model

The flat 2-level Hub org (`orchestrator -> workers`) stays permanent. A subagent is an in-turn helper of a single agent run (`subagent-run`), not a persistent roster member. Each agent (typically workers) may delegate to multiple subagent definitions via `capabilities.subagents`, which the `Subagents` lane and `delegates` edges visualize. Executable conditional routing and item-passing flows are explicitly rejected ([Agent Hub §8](hub.md#8-non-goals)). Live `"N subagents running"` badges on `Subagents` nodes require run/event data that `HubSseEvent` does not yet carry and remain a follow-up.

### 7.14 Hub backend additions (Phase 3b)

| Endpoint | Request / Response & behavior | Tests & doc updates |
| --- | --- | --- |
| `POST /api/hub/triggers/{id}/update` | Body `UpdateTriggerRequest { agent_id?, spec?, timezone?, prompt? }` using explicit-null semantics (`null` clears `timezone`, matching `UpdateAgentRequest`). `kind` and `auth_mode` cannot change; `enabled` stays on `toggle`. Refuses cross-workspace `agent_id` (`403`). Re-validates schedule `spec`/`timezone` and recomputes `next_fire_ms`. Preserves webhook `id`, URL (`/api/hub/hooks/{id}`), and token. Emits `TriggerUpdated`. Operator-only (`ServeAuth` + same-origin; refused from worker/trigger sessions). `hub-trigger_set` unchanged. | Unit + server route tests (same-workspace check, webhook URL/token preservation, schedule recompute, worker `403`). Update `docs/hub.md` §4.7 and `docs/agent-vs-hub.md`. |
| `GET /api/hub/workspaces/board?workspace=` & `POST /api/hub/workspaces/board` | `GET` returns `{ board, sha256 \| null }`. `POST` takes `{ workspace, board, base_sha256 \| null }`, enforces §7.10 validation limits, writes `<workspace>/.meerai/board.json` atomically, and returns `409` with current board + `sha256` on mismatch. | Unit validation tests (size, counts, bounds, palette color, unknown fields) + `409` conflict + route tests. Update `docs/hub.md` §4.7 & §4.10 and `docs/agent-vs-hub.md`. |
| `GET /api/hub/workspaces/blueprint?workspace=` & `POST /api/hub/workspaces/blueprint/export` | `GET` returns `{ yaml, existing_sha256 \| null }`. `POST` takes `{ workspace, base_sha256 \| null }`, returns `409` on mismatch, writes `.meerai/hub.yml` atomically, and returns the new `sha256`. Emits only fields accepted by [`blueprint.rs`](../meerai-hub/src/blueprint.rs): orchestrator, workers, schedule triggers with target agent name, and webhook placeholders (`id`, `auth_mode`). Never emits secrets, tokens, env values, MCP servers, or `approval_mode: auto`. Output stays untrusted until explicit operator **Import blueprint** (no self-trust). Surfaced in `Workspace` tab (`Export blueprint`) and `Flow` toolbar. | Round-trip test: export then import into a fresh workspace produces equivalent roster and schedules (with `approval_mode` downgraded as import requires), plus route tests. Update `docs/hub.md` §4.7 & §4.10 and `docs/agent-vs-hub.md`. |

### 7.15 Future follow-ups

- Live subagent activity counters on `Flow` nodes (requires deciding whether to extend `HubRunDto`/`HubSseEvent` or query session snapshots).
- Hub surface in `meerai-tui` (still explicitly deferred).

## 8. Phases and exit gates

Legacy Leptos and `meerai-web-client` have been removed cleanly, and `scripts/build-web.py` compiles `meerai-web-core` + `meerai-web/app`.

| Phase | Work | Exit gate |
| --- | --- | --- |
| **0 — Foundations (Done)** | Moved `app/` & `assets/` under `meerai-web/`, deleted `meerai-web-client/`; `dev/origin-guard.ts` + Vite `/api` HMR proxy; unified `scripts/build-web.py`, `meerai-web/build.rs`, CI/release workflow updates; `ts-rs` exports + `scripts/gen-web-types.py`; semantic `--m-*` theme resolver + CSS tokens; `meerai-web-core` (`comrak` tree, `highlight`, `pathlink`, `commands`). | `cargo test -p meerai-web-core`, `cargo check -p meerai-web-core --target wasm32-unknown-unknown`, `python3 scripts/gen-web-types.py`, `scripts/build-web.py`, and `pnpm test && pnpm build` pass. |
| **1 — Technical spike (Done)** | Transport (`snapshot`, `?after=`, `ResyncRequired`, backoff reconnect), pure TS transcript reducer + `zustand` store + rAF delta coalescing, `Markdown`/`CodeBlock`/`TranscriptScroll`, read-only preview shell, golden parity + real-Wasm tests. | Golden TS tests, SSE tests, and real-Wasm Markdown component tests pass (`21/21` Vitest); embedded React bundle passes `meerai-web` server baseline tests; cross-browser Safari/Firefox manual smoke recorded. |
| **2 — Agent parity** | Implement remaining Agent features in `meerai-web/app/`: shell, tabs, sessions rail, inspector, composer (IME, queue, steer, mentions, slash), approvals, questions, provider/model pickers, settings, control panel, diff/search, terminal/runs/subagent overlays, ACP, palette, help using shadcn/ui + AI Elements components. | Every Agent row in [Browser UI §2.9](browser-ui.md#29-implemented-browser-parity) passes Playwright E2E + `axe-core` against an embedded build. |
| **3 — Hub parity** | Implement all Hub views and modals: workspace rail + wizard, `Chat` (reuse `TranscriptScroll`/`Composer` + requests panel), `Team`, `Work`, `Triggers`, `Ops`, `Workspace` settings cards, isolated Hub providers, trust review, session recovery. | Every Hub surface in [Agent Hub §4.7](hub.md#47-hub-ui-native-leptos-workspace-mode-in-meerai-web-client) passes Playwright E2E; Agent/Hub isolation verified (`4a` read-only graph can start in parallel once Hub TanStack queries land). |
| **3b — Hub backend additions** | Implement §7.14 endpoints (`triggers/{id}/update`, `workspaces/board`, `workspaces/blueprint` + `export`), tests, and `hub.md` / `agent-vs-hub.md` updates. Can run in parallel after Phase 0; required before Flow `4b`. | All §7.14 unit, round-trip, and server route tests pass; docs updated. |
| **4 — Hub `Flow` board** | Deliver `4a` (read-only + live overlay), `4b` (interactive editing, depending on Phase 3 forms and Phase 3b endpoints), and `4c` (run trace + polish). | All §7.12 checks pass; 200-node canvas stays within `60fps` / `<100ms` budget; `Outline` mode passes keyboard + `axe-core` audit. |
| **5 — Hardening & release polish (Partial — Playwright deferred)** | Enforced release bundle gzip budgets (`200 KiB` Wasm / `750 KiB` total) in `scripts/build-web.py` and `.github/workflows/ci.yml`, unified `2rem` (`32px`) form/dialog control heights and accessible labels/links across `meerai-web/app`, and expanded `meerai-web` release-smoke static tests (`/`, `/hub`, `/hub/`, CSS/JS/Wasm MIME types, security headers, traversal rejection). | Release gates (§9.4) pass via `scripts/build-web.py`, Vitest, and `meerai-web` server tests; Playwright E2E + `axe-core` suite deferred to manual verification. |

## 9. Verification

### 9.1 Required spike checks (Phase 1)

Run deterministic fixtures in automated tests. Run browser checks on Chromium, Firefox, and real Safari. Use a disposable, authenticated loopback instance for live smoke testing (start demonstration turns from Leptos or TUI during Phase 1).

| Check | Pass condition |
| --- | --- |
| Snapshot and live handoff | Stored turns appear once and in order. Deltas attach to the right session and item. Final reply replaces live row without duplicate text. Events for other sessions never leak into the active transcript. |
| Reconnect and resync | Disconnect mid-stream. Valid cursor resumes without loss or duplication. Stale cursor triggers snapshot resync. Only one `EventSource` remains open; leaving the view closes it. |
| Failure states | Empty session shows empty state. Failed snapshot or offline stream shows disconnected/retry state, never false empty history. Malformed event never crashes or erases prior messages. |
| Markdown and tool output | Headings, lists, task lists, tables with alignment, footnotes, description lists, alerts, math, front matter, code fences, long/partial output match `comrak`. Raw HTML stays text; unsafe links are blocked; remote images do not auto-load. Tool rows retain expand state during streaming. |
| Scroll and accessibility | Auto-follows within `80px` of bottom; pauses when scrolled up; `↓ Latest` resumes follow. Keyboard focus, screen-reader smoke test, browser find, native text selection, and narrow viewports work. |
| Read-only and local | Phase 1 preview sends zero mutation requests. Unauthenticated requests still fail `401`. Zero external scripts, fonts, or telemetry; zero credentials or transcript content logged or stored. |
| Streaming cost | Replay a long session and burst deltas in both Leptos and React on the same browser/machine. Record time to first message and delta batch time; no visible freeze or scroll jump. |

### 9.2 Stop or revise conditions

Because the React rewrite direction is approved, Phase 1 no longer runs a 20% speed race. Instead, trigger **Revise** or **Stop** only on hard technical blockers:

- **Revise:** A localized check fails (for example, Wasm bundle size exceeds budget or Safari scroll-follow drifts) and has a bounded fix inside the React architecture.
- **Stop:** Phase 1 cannot match Leptos streaming performance, Markdown parity, CSP compliance (`unsafe-eval` or external assets forbidden), or embedded packaging without weakening security or server boundaries.

### 9.3 Automated test plan

| Suite | Tooling | Coverage |
| --- | --- | --- |
| Protocol & TS drift | `cargo test -p meerai-web-protocol --features ts` + `git diff --exit-code` | Guarantees `app/src/protocol/generated/` matches Rust DTOs |
| Wasm core | `cargo test -p meerai-web-core` | Markdown AST tree edge cases, HTML escaping, URL schemes, highlighter spans, command table |
| Reducers & projection | `vitest` | Golden transcript fixture parity (`transcript-reducer.test.ts`), SSE coalescing/resync (`sse.test.ts`), `Flow` graph projection from DTO fixtures; edge validation |
| Components | `vitest` + `@testing-library/react` | `Markdown` (including real-Wasm integration), composer IME/queue/mentions, forms (`zod`), `Outline` view, `Mock` gesture → HTTP request assertions |
| Browser E2E & a11y | `playwright` + `@axe-core/playwright` | Runs against an embedded binary with disposable data dir across Chromium, Firefox, and WebKit: auth, Agent workflows, Hub workflows, `Flow` board, focus trapping, `axe` audit |

### 9.4 Release gates

- **Agent parity:** Composer IME/shortcuts, mentions/slash commands, queue/steer/stop, scoped approvals and questions, session resume/fork/rewind/btw, workspace diff/search, settings, control panel, shell/runs/subagents, ACP, and Markdown parity per [Browser UI §2.9](browser-ui.md#29-implemented-browser-parity).
- **Hub parity:** History pagination, tab strip/switching, persisted queue, inline + side-panel requests, `Team`, `Work`, `Triggers`, `Ops`, `Workspace` cards, Agent/Hub profile isolation, and mode switching without interrupting active runs.
- **Flow parity & safety:** All §7.12 gates pass; no secret values in canvas DOM/`localStorage`; server `403` clamping respected.
- **Contracts, security & packaging:** Loopback bind, Basic auth, same-origin `POST`/`PUT`/`DELETE` `Content-Type` checks, and CSP stay intact. Node and `pnpm` stay pinned in CI and `release.yml`. Verify direct navigation to `/` and `/hub`, reload, MIME types (`application/wasm`, JS, CSS), and release artifacts without Node installed. Enforce measured bundle gzip budget in CI.

### 9.5 Commands

```sh
# Verified Phase 0 & 1 checks
cargo run --locked --quiet -p meerai-web-protocol --example transcript_pilot_fixture \
  > meerai-web/app/fixtures/transcript.json
python3 scripts/gen-web-types.py
cargo test -p meerai-web-protocol --features ts
cargo test -p meerai-web-core
cargo check -p meerai-web-core --target wasm32-unknown-unknown
python3 scripts/build-web.py
cd meerai-web/app && pnpm install --frozen-lockfile && pnpm typecheck && pnpm test && pnpm build

# Planned commands (added in later phases)
cd meerai-web/app && pnpm e2e                # planned: Playwright E2E
```

## 10. Repository rule changes required across phases

| File | Required update | Phase / Status |
| --- | --- | --- |
| [`AGENTS.md`](../AGENTS.md) | Updated browser/web rules for `meerai-web/app` + `meerai-web-core` and Markdown paths. | Done (Phase 0/1) |
| [`.agents/repo/profile.md`](../.agents/repo/profile.md) | Updated `meerai-web-core/`, `meerai-web-client/`, Markdown, and verification matrix. | Done (Phase 0/1) |
| [`README.md`](../README.md) | Updated Node/pnpm prerequisites and `build-web` / HMR instructions. | Done (Phase 0/1) |
| [`docs/browser-ui.md`](browser-ui.md) | Updated §2.5, §2.6, §3, §4.5, and §5 for React + `meerai-web-core`. | Done (Phase 0/1) |
| [`docs/hub.md`](hub.md) & [`docs/agent-vs-hub.md`](agent-vs-hub.md) | Document `POST /api/hub/triggers/{id}/update`, `board.json` endpoints, and blueprint export endpoints in §4.7 and §4.10. | Planned (Phase 3b) |
| [`meerai-web/build.rs`](../meerai-web/build.rs) | Updated `has_bundle` to recognize Vite bundle artifacts (`index.html` + `assets/`). | Done (Phase 0/1) |
| [`.github/workflows/release.yml`](../.github/workflows/release.yml) & [`ci.yml`](../.github/workflows/ci.yml) | Added pinned `pnpm` 12 + Node 24 setup, `meerai-web-core` wasm32 check, and React build/test steps. | Done (Phase 0/1) |

## 11. Impact and open questions

**Impact:** Release builds and CI add a pinned Node >=24 and `pnpm` >=12 step alongside Rust. Zero database migration, zero credential/vault migration, zero TUI impact, and zero change to `Agent`/`Hub` profile isolation.

| Open question | Owner and resolution target |
| --- | --- |
| **Performance and Wasm size budget:** What exact frame-time limit and `meerai-web-core.wasm` + JS gzip ceiling apply? | Browser UI maintainer records Phase 1 Leptos vs. React baseline and sets CI gate before Phase 2. |
| **Live subagent activity on the board:** Extend `HubRunDto` / `HubSseEvent` or query session snapshots to show `"N subagents running"` badges on `Subagents` nodes? | Hub maintainer settles before adding live subagent badges (§7.13). |
| **Safari minimum version:** Which macOS/iOS Safari versions are release blockers for `@xyflow/react` and `content-visibility: auto`? | Browser UI maintainer records supported Safari version matrix in Phase 1. |
