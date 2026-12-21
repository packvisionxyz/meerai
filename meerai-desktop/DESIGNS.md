# Meerai Desktop UI Spec

Unified minimalist design specification for `meerai-desktop` (Flutter), covering both **Agent** and **Hub** modes.

## Visual Direction

- **Obsidian hairline depth:** Crisp `1px` translucent hairlines (`#FFFFFF @ 8%` dark / `#000000 @ 8%` light) separate flat layered surfaces — full-height charcoal sidebar (`#F6F6F8` / `#111114`), deep obsidian main canvas (`#FFFFFF` / `#060608`), grouped setting cards (`#FAFAFC` / `#121216`), nested composer outer frame (`#F3F3F6` / `#0C0C0F`), elevated composer/popovers (`#FFFFFF` / `#15151A`), and code blocks (`#111115` / `#0E0E12`).
- **Primary ink/chalk + cobalt focus accent:** Use `#141417` (light) and `#F5F5F7` (dark) for primary buttons and brand mark. Use cobalt (`#2563EB` light / `#3B82F6` dark) for active toggles, selected option cards, and input focus rings. Keep navigation chrome and generic icons monochrome.
- **Semantic status only:** Reserve `success` (green), `warning` (amber), `destructive` (red), and `info` (cobalt blue) strictly for real state: connected/done, waiting for review/approval, error/destructive action, and live running/thinking indicators. Use borderless soft tinted fills with an optional `3px` left accent bar on approval/error cards.
- **Typography:**
  - UI & editorial prose: platform-native optical sans (`SF Pro Text` / `Inter` / `Segoe UI` / `Roboto` fallback), `13.5px` base (`height: 1.58`, `-0.05` tracking) for conversation prose, user bubbles, list items, blockquotes, table cells, and composer input. Almost all UI text is `<= 13.5px`; only rare page headers (`17–18px`), empty-state greetings (`19px`), and display accents (`22px`) are larger.
  - Form input hierarchy: `13.5px` group headings and row titles, `13.0px` button labels/inputs/hints/selects, `12.5px` dense/secondary copy and mono inputs/code blocks, `12.0px` inline code and helper copy, `11.0px` uppercase section micro-labels.
  - Code, paths, diffs, logs: platform-aware monospace (`SF Mono` on macOS, `Cascadia Mono` on Windows, `JetBrains Mono` elsewhere) with tabular figures and `1.48–1.55` line height.
  - Selection & copy: `textSelectionTheme` uses translucent cobalt `activeAccent` (`0.38` dark / `0.25` light). Inline code chips use translucent foreground tint so selection highlights stay visible across inline code. Drag-select + `Cmd+C` copies plain rendered text; the assistant `Copy markdown` button copies raw Markdown source.
- **Uniform Form Controls & Common Widgets (`lib/ui/widgets/`):**
  - Standard single-line `TextField`, `MeeraiSelect<T>`, `MeeraiButtonStyles.fieldFilled`, `MeeraiButtonStyles.fieldOutlined`, and `MeeraiButtonStyles.fieldDestructive` all lock to exactly `36px` height and `8px` (`MeeraiRadii.radiusMd`) border radius with subtle `1px` resting borders.
  - Inline table/row controls use `28px` (`MeeraiSelect(dense: true)`, `compactFilled`, `compactOutlined`).
  - Default dialog/toolbar buttons use `34px` (`toolbarDestructive` matches `34px`).
  - Focus borders use cobalt `focusRing` (`1.25px`, `MeeraiBorderWidth.focus`) on both `TextField` and `MeeraiSelect<T>`.
  - `MeeraiSelect<T>` renders selected labels single-line with ellipsis (`selectedItemBuilder`) and supports optional `leading` indicators and `tooltip` hints.
  - Reusable overlays and chrome live in common widgets exported via `lib/ui/widgets/widgets.dart`: `FormDialog` + `showTextPromptDialog`, `showConfirmDialog`, `DialogShell`, `SplitModalShell` + `ModalNavItem` + `ModalNavGroupLabel`, `PopupMenu<T>` + `MenuItem<T>`, `SearchField`, and `NoticeBanner(scrollable: ...)`.
  - Shared building blocks keep Agent and Hub at parity and must be reused instead of copied: `MeeraiDivider` / `MeeraiVerticalDivider` (hairline rules), `MeeraiTapSurface` (hover + focus ring + Enter/Space activation + tooltip + semantics for every tappable row), `MeeraiStarterPromptList` + `MeeraiStarterPrompt` (empty-state openers), `MeeraiRailPrimaryAction` (sidebar `+ New task` / `+ New chat`), `showMeeraiPathPickerDialog` (folder picker with Browse), `showMeeraiMergeContextDialog` (merge-context target picker), and `formatMeeraiRelativeTime` (`lib/ui/format/relative_time.dart`) for rail timestamps.
  - Every icon-only control carries a `tooltip`. Tappable rows must be reachable by keyboard and expose `Semantics` labels. Interactive buttons, chips, menu triggers, and icon buttons animate hover feedback over `120ms` (`Curves.easeOut`).
  - Design tokens (`MeeraiRadii`, `MeeraiBorderWidth`, `MeeraiInsets`, `MeeraiTypography`, `MeeraiColors` including `codeStage*` / `switchTrackOff*` / `composerShadow` / `inlineCodeBackground`) are the single source of truth for spacing, radii, borders, colors, and typography.

## Unified Shell Layout

Both **Agent** (default) and **Hub** share one flush edge-to-edge split-pane layout separated by `1px` hairlines:

1. **Fixed Window Chrome (38px, outside sidebars, seamless canvas edge):**
   - **Left zone:** macOS traffic-light clearance (`78px` live app), sidebar toggle (`Cmd/Ctrl+B`), and crisp Back/Forward history navigation arrows (`<` / `>`, `Cmd+[` / `Cmd+]` on macOS, `Alt+←` / `Alt+→`). Sits outside the sidebar so toggling the sidebar never moves the controls. Matches the sidebar width and fill with a `1px` right hairline when the sidebar is open. When the sidebar is collapsed or stopped, the mode dropdown (`Agent ▾` / `Hub ▾`), notification bell, and search icon dock beside the arrows.
   - **Right zone (zero bottom divider):** Quiet single-line active task/chat title, Agent side-pane toggle, Hub warning Needs Review badge/icon, plain `"Offline · Retry"` / `"Offline · Connect"` pill only when stopped or errored, and Settings gear icon only when the left sidebar is collapsed. No `Diff N` button in the top bar and no startup server/daemon screen: the real workspace renders immediately on launch and enables actions automatically once ready.
2. **Collapsible Left Sidebar (240px default, resizable, right hairline):**
   - Invisible resize handle at rest; subtle `2.5px` pill indicator appears only on hover or drag.
   - **Mode Header Row:** Transparent-at-rest Codex-style dropdown mode switcher (`Agent ▾` / `Hub ▾` popover with title, description, and active checkmark; **Agent** default) on the left, with unified **Notifications** bell (`shell-notifications-button`) and **Search** icon (`shell-search-button`, `Cmd/Ctrl+K`) on the right.
   - **Primary CTA:** Full-width `32px` hairline-outlined `+ New task` (Agent) or `+ New chat` (Hub) button.
   - **Top-level quick links:** `Files`, `Inspector` / `Changes (N)`, `Artifacts`, `MCP & Plugins` (Agent); `Workspace & Team` and `Automations` (Hub).
   - **Workspace / Project Groups:** In Agent mode, sessions are grouped under collapsible working-directory project headers (active workspace pinned first with branch tag; hover `+` creates a new task directly in that directory; up to 6 rows visible per project with `Show N More`). Untitled or raw-ID sessions display as `New task`. In Hub mode, `Workspaces` lists registered Hub workspaces and chats.
   - **List:** Compact `30px` rows with relative timestamps fading into hover-reveal delete actions; semantic dots only on active/waiting items.
   - **Bottom-pinned anchor:** Borderless `32px` `Settings` row.
3. **Flush Center Canvas:**
   - Full-width scrolling conversation/timeline (scrollbar anchored to the right edge beside the right pane) with centered reading-width (`760px` max) messages, subtle hero empty state (`MeeraiBrandMark(subtle: true)` + greeting + flat inline starter rows), consecutive intermediate thoughts and tool calls folded into one collapsible activity digest (expanding into flat single-line file/command steps with `#Lstart-end` line ranges and total duration), unified `13.5px` markdown output with Copy and Fork revealed on hover/focus strictly on real non-empty LLM output messages, quiet horizontal system separators, an optional collapsible Queued Messages panel docked directly above the composer (header with count pill, `"Sends after agent finishes working"` subtitle, rotating chevron, and per-item steer/edit/remove hover icon buttons), and a nested double-border rounded composer (`composerOuter` outer bezel at `24px` radius with borderless top context strip around a concentric `20px` inner input card, prominent model selector on the left (showing a rounded-square origin badge with a live status dot and compact status pill for custom providers, custom models, local servers such as `llama-cpp`/`ollama`, ACP presets, and unconfigured providers), muted approval mode chip on the right beside the hollow context-size progress ring and `32px` circular send/stop buttons with stop on the far right).
4. **Right Tabbed Workspace Pane (optional, toggleable via `Alt+G`):**
   - Seamless `sidebar` surface with no outer or tab-bar bottom border to match the left sidebar; narrow-viewport overlays also use the `sidebar` fill.
   - **Agent:** Full-width workspace pane with a single borderless `40px` tab bar listing open tabs (selected tab pill uses `sidebarAccent` + `border`, hover-reveal `×` button and middle-click to close), plus `+` launcher, Files/Artifacts/Terminal quick-open icons, `More` tool menu (`Files`, `Changes`, `Artifacts`, `New Terminal`, `Context`, `Memory`, `MCP Servers`, `Activity & Session`), and `×` hide pane. Open terminal sessions stay alive across tab switches, pane hide/show, and responsive overlay resizing until their tab is closed. `Files` renders an expandable/collapsible workspace directory tree with indent guides, collapse-all, hidden-files toggle, `.gitignore` / `.git/info/exclude` fading, sorting/filtering, live git status badges and folder change indicators (with jump-to-diff action), file metadata (size, line count, modified date, mode), and safe markdown/code/image/binary preview. `Changes` shows all workspace-wide modified and untracked git files (not session-isolated) in a flat responsive master-detail diff viewer (side-by-side at `>= 640px`, collapsible top file list below `640px`) with compact accept/revert icon controls and `Apply ▾`. `Terminal` runs a real interactive shell (`xterm` + Rust `portable-pty`) auto-opened in the workspace cwd inside a rounded hairline frame. `Context` formats token usage cleanly with raw keys tucked under a collapsed disclosure. Empty sidebar panes expand inside framed margins (`MeeraiSidebarEmptyState`).
   - **Hub:** `Needs Review` drawer (Approvals, Access, Secrets, and expandable Updates) and per-agent inspector (`Sessions`, `Behaviors` with collapsed advanced options, and `Memory`) with borderless `40px` headers matching the left sidebar.
5. **CLI Working Directory Launch:**
   - Launching `meerai-desktop` always opens in **Agent** mode by default. Launching from a shell (or via `make run-desktop`) resolves `--cwd <path>`, positional directory arg, `MEERAI_DESKTOP_CWD`, or the shell cwd and automatically opens a new **Agent** session in that directory.
   - Selecting a model, provider, sampling tier, temperature, approval mode, or running `!shell` on an empty Agent chat automatically creates an active session and applies the selection. In **Hub**, changing sampling on an empty chat preserves workspace `defaultProvider` / `defaultModel` defaults.
   - `ModelPickerDialog` includes a provider filter dropdown (`MeeraiSelect<String>`) next to the search field and constrains the `RECENT` chips strip to a scrollable `76px` max height so the catalog list stays visible.

## Configuration Inside Modals

All configuration lives in two unified full-height two-pane modals (`SplitModalShell`: charcoal sidebar with search/categories + pinned daemon footer, separated by a `1px` vertical hairline from the obsidian content pane with floating top-right close button, `MeeraiSettingsPageHeader`, `MeeraiOptionCard` grids, and `MeeraiSettingsGroup` hairline-divided setting cards):

1. **Global Settings Modal (`Settings`):**
   - `PREFERENCES`: `General` (Appearance option cards, Desktop & Server hairline groups), `Keyboard Shortcuts` (inline searchable keycap groups)
   - `AGENT`: `Agent Preferences` (Sandbox & Runtime groups, collapsible Advanced limits), `Agent Providers`
   - `HUB`: `Hub Providers`, `Secrets Vault`
   - `SYSTEM`: `Access & Remote`, `Plugins`, `Status & Logs`
   - Pinned sidebar footer displays live daemon status and version.
   - Agent and Hub vaults remain strictly isolated.
2. **Hub Workspace Settings Modal (`Workspace & Team`):**
   - `WORKSPACE`: `General` (Status group, default AI model, spending limit, Danger Zone with confirmation), `Team & Helpers`, `Tasks & Activity`
   - `CONFIGURATION`: `Automations`, `Knowledge`, `Safety & Integrations`

## Approachability Principles (Hub)

- Chat-first main view with **zero** developer tab bars on the canvas.
- Plain, welcoming empty states for both first-time onboarding and new chats.
- Single-page **Create Workspace** dialog with required name + folder and collapsed **Advanced options**.
- Plain-English helper statuses (`Working…`, `Waiting for you`, `Done`, `Stopped`, `Failed`) and clear action cards (`Approve`, `Allow for this chat`, `Decline`).
- Progressive disclosure for tool outputs, raw logs, and custom cron expressions.
