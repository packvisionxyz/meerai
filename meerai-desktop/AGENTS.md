# Meerai Desktop Agent & UI Guide

Unified minimalist design specification and agent rules for `meerai-desktop` (Flutter), covering **Agent**, **Hub**, and **Studio** modes.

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

### Button & Interactive Control Hover Rule

- Every interactive button, icon button, segmented pill control, toolbar action, chip, and clickable surface must render visible hover feedback (`120ms`, `Curves.easeOut`) and a pointer cursor when enabled, and suppress both hover fill and click cursor when disabled (`onTap: null` / `onPressed: null`).
- Never place a bare `InkWell` inside an opaque `Container`. `InkWell` paints its hover highlight on the nearest ancestor `Material` behind the container, which completely occludes the hover effect.
- Never nest an opaque `Container` inside an `InkWell` or `TapSurface`. An opaque child fill covers the hover surface underneath it; pass `selected` / `selectedColor` / `color` to `TapSurface` instead.
- Build custom interactive controls and toolbar/pill buttons with `TapSurface` (`lib/ui/widgets/tap_surface.dart`) or standard themed Material buttons (`FilledButton`, `OutlinedButton`, `TextButton`, `IconButton`).
- Every icon-only control must carry a `tooltip`, keyboard focus support, and `Semantics`.

## Unified Shell Layout

Both **Agent** (default) and **Hub** share one flush edge-to-edge split-pane layout separated by `1px` hairlines:

1. **Fixed Window Chrome (38px, outside sidebars, seamless canvas edge):**
   - **Left zone:** macOS traffic-light clearance (`78px` live app), sidebar toggle (`Cmd/Ctrl+B`), and crisp Back/Forward history navigation arrows (`<` / `>`, `Cmd+[` / `Cmd+]` on macOS, `Alt+←` / `Alt+→`, and mouse Back/Forward buttons). Sits outside the sidebar so toggling the sidebar never moves the controls. Matches the sidebar width and fill with a `1px` right hairline when the sidebar is open. When the sidebar is collapsed or stopped, the mode dropdown (`Agent ▾` / `Hub ▾`), notification bell, and search icon dock beside the arrows.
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
   - **Agent:** Full-width workspace pane with a single borderless `40px` tab bar listing open tabs (selected tab pill uses `sidebarAccent` + `border`, hover-reveal `×` button and middle-click to close), plus `+` launcher, Files/Artifacts/Terminal quick-open icons, `More` tool menu (`Files`, `Changes`, `Artifacts`, `New Terminal`, `Context`, `Memory`, `MCP Servers`, `Activity & Session`), and `×` hide pane. Open terminal sessions stay alive across tab switches, pane hide/show, and responsive overlay resizing until their tab is closed. `Files` renders an expandable/collapsible workspace directory tree with indent guides, collapse-all, hidden-files toggle, `.gitignore` / `.git/info/exclude` fading, sorting/filtering, live filesystem watching (automatic file, directory, `.gitignore`, and active-file content updates without manual refresh), right-click and hover-revealed context menus (new file/folder, rename, delete with confirmation, copy path, copy relative path, reveal in Finder/Explorer, and native OS-compatible copy/cut/paste matching VS Code and Finder/Explorer/Nautilus formats), live git status badges and folder change indicators (with jump-to-diff action), file metadata (size, line count, modified date, mode), and safe markdown/code/image/binary preview. `Changes` shows all workspace-wide modified and untracked git files (not session-isolated) in a flat responsive master-detail diff viewer (side-by-side at `>= 640px`, collapsible top file list below `640px`) with compact accept/revert icon controls and `Apply ▾`. `Terminal` runs a real interactive shell (`xterm` + Rust `portable-pty`) auto-opened in the workspace cwd inside a rounded hairline frame. `Context` formats token usage cleanly with raw keys tucked under a collapsed disclosure. Empty sidebar panes expand inside framed margins (`MeeraiSidebarEmptyState`).
   - **Hub:** `Needs Review` drawer (Approvals, Access, Secrets, and expandable Updates) and per-agent inspector (`Sessions`, `Behaviors` with collapsed advanced options, and `Memory`) with borderless `40px` headers matching the left sidebar.
5. **CLI Working Directory Launch:**
   - Launching `meerai-desktop` always opens in **Agent** mode by default. Launching from a shell (or via `make run-desktop`) resolves `--cwd <path>`, positional directory arg, `MEERAI_DESKTOP_CWD`, or the shell cwd and automatically opens a new **Agent** session in that directory.
   - Selecting a model, provider, sampling tier, temperature, approval mode, or running `!shell` on an empty Agent chat automatically creates an active session and applies the selection. In **Hub**, changing sampling on an empty chat preserves workspace `defaultProvider` / `defaultModel` defaults.
   - `ModelPickerDialog` includes a provider filter dropdown (`MeeraiSelect<String>`) next to the search field and constrains the `RECENT` chips strip to a scrollable `76px` max height so the catalog list stays visible.

## Configuration Inside Modals

All configuration lives in three unified full-height two-pane modals (`SplitModalShell` using `AppLayout.settingsModalMaxWidth = 1120`, `settingsModalMaxHeight = 760`, `settingsSidebarWidth = 236`, and `settingsContentMaxWidth = 880`): charcoal sidebar with persistent title (`sidebarTitle`), pill compact `SearchField` (`sidebarHeader`), grouped `ModalNavGroupLabel`/`ModalNavItem` navigation, and pinned live status footer (`sidebarFooter`), separated by a `1px` vertical hairline from the obsidian content pane with floating top-right `ModalCloseButton`, flush `SettingsPageHeader`, `SettingsGroup` hairline-divided setting cards, `AppBanner` status feedback, `SettingsOfflineState` when stopped, and optional sticky `SettingsFooterBar`.

1. **Global Settings Modal (`Settings`):**
   - `PREFERENCES`: `General` (Appearance option cards, Desktop & Server hairline groups), `Keyboard Shortcuts` (inline searchable keycap groups covering Navigation, Agent & Hub, Studio, and Composer)
   - `AGENT`: `Agent Preferences` (Sandbox & Runtime groups, collapsible Advanced limits, sticky `SettingsFooterBar`), `Agent Providers`
   - `HUB`: `Default Model`, `Hub Providers`, `Secrets Vault`
   - `STUDIO`: `Default Model`, `Studio Providers`, `Studio MCP Vault`
   - `MODELS`: `Hugging Face`
   - `SYSTEM`: `Access & Remote`, `Plugins`, `Status & Logs`
   - Pinned sidebar footer displays live daemon status and version.
   - Agent, Hub, and Studio vaults remain strictly isolated.
2. **Hub Workspace Settings Modal (`Workspace & Team`):**
   - Sidebar title shows the workspace name, searchable via `ws-settings-search`, with live active/paused/dispatch-held status in `sidebarFooter`.
   - `WORKSPACE`: `General` (Status group, default AI model, spending limit, working folders, instructions & blueprint, destructive Danger Zone card), `Team & Helpers`, `Tasks & Activity`, `Checkpoints` (`SegmentedControl` for Checkpoints vs. Working Changes)
   - `CONFIGURATION`: `Automations`, `Knowledge`, `Safety & Integrations`
3. **Studio Project Settings Modal (`Project Settings`):**
   - Sidebar title shows the project name, searchable via `studio-settings-search`, with Studio kind status in `sidebarFooter`.
   - `PROJECT`: `Constitution & Manifest`, `Team & Roles`, `Models & Routing`
   - `CAPABILITIES`: `MCPs & Tools`, `Instructions & Skills`
   - `GOVERNANCE`: `Budgets & Modules`, `Links & Exports`
   - Primary save actions for `Models & Routing`, `Instructions & Skills`, and `Budgets & Modules` live in the sticky `SettingsFooterBar`.

### CTA Button Hierarchy in Settings

- **Page header (`SettingsPageHeader.trailing`):** `34px` toolbar height (`FilledButton` for primary creation, `OutlinedButton` for navigation/refresh).
- **Sticky footer (`SettingsFooterBar`):** `34px` toolbar height (`TextButton` for Revert/Cancel, `OutlinedButton` for secondary, `FilledButton` for primary Save/Apply, `AppButtonStyles.toolbarDestructive` for destructive actions).
- **Inline field row (beside `36px` inputs/selects):** `36px` (`AppButtonStyles.fieldFilled`, `fieldOutlined`, `fieldDestructive`).
- **Dense card/list row actions:** `28px` (`AppButtonStyles.compactFilled`, `compactOutlined`, `compactText`, `compactDestructive`).
- **Sub-dialogs:** Always `FormDialog` (never raw `AlertDialog`) using `Field(label: ...)` and `TextButton('Cancel')` + `FilledButton('<Verb>')`.

## Approachability Principles (Hub)

- Chat-first main view with **zero** developer tab bars on the canvas.
- Plain, welcoming empty states for both first-time onboarding and new chats.
- Single-page **Create Workspace** dialog with required name + folder and collapsed **Advanced options**.
- Plain-English helper statuses (`Working…`, `Waiting for you`, `Done`, `Stopped`, `Failed`) and clear action cards (`Approve`, `Allow for this chat`, `Decline`).
- Progressive disclosure for tool outputs, raw logs, and custom cron expressions.

## Studio v2 Platform Shell

- **Calm 5-section left rail:** `Board`, `Threads`, `Library` (Files & Assets), `Changes & Snapshots`, and `Project Settings` (`SplitModalShell` modal with 7 tabs: Constitution, Team & Roles, Models & Routing, MCPs & Tools, Instructions & Skills, Governance & Budgets, Links & Exports). Experimental/raw domain editors live inside a collapsible **Studio Lab** section.
- **Responsive Split Chat-and-Stage center desk:** Displays Conversation (`StudioChatView` with durable threads and inline question/approval cards) and active Stage side-by-side at width `>= 900px`, falling back to a single-pane `Stage` / `Chat` toggle below `900px`. Composer trailing controls show the live Approval Mode chip (`Auto`/`Ask`/`Plan`, defaulting to `Auto` for scoped worker tasks while editor MCPs still prompt unless explicitly saved as `Auto`) and the Worker Role switcher (hiding its chevron when role switching is unavailable).
- **Idea-First Onboarding:** Empty Studio view offers **Start from an Idea** (pitch, preset, folder, optional Kickoff drafting initial `constitution.md` and starter milestones), **Open Existing Folder**, and **Browse Templates**.
- **Operational right drawer:** Tabbed `Review` (Needs Review queue + project default model), `Files` (shared `WorkspaceFilesPanel` explorer/viewer with git status badges, line highlighting, and resizable directory tree), `Workers & Models`, `Project`, and `Terminal` (embedded `AppTerminalView` PTY with explicit non-sandboxed disclosure). Hub exposes the same shared `WorkspaceFilesPanel` in its rail and right drawer. All workbench drawers use dynamic viewport-capped `ResizablePane` bounds (preserving center reading width when docked and matching visual bounds when overlaid), and internal split panes (Files tree, Diff/Changes file lists, Studio Split Desk, and Asset split preview) are drag-resizable with double-tap reset. Quoted files and directories in `MarkdownView` and `UserMessageBubble` open directly inside `Files` across Agent (directories and files without diffs), Hub, and Studio.

## Unified Neutral UI Architecture (Agent, Hub & Studio)

Agent, Hub, and Studio stay strictly isolated (zero cross-imports between `lib/features/agent/`, `lib/features/hub/`, and `lib/features/studio/`, and zero imports from `lib/features/` inside `lib/ui/`). Shared layout, controls, and client factory typedefs live in neutral modules:

- **Client factories & API transport (`lib/api/`):** `AgentClientFactory`, `HubClientFactory`, and `StudioClientFactory` decouple feature views from `MeeraiShell`. `JsonApiTransport` (`lib/api/json_api_transport.dart`) and `ModelCatalogApiMixin` (`lib/api/model_catalog_mixin.dart`, with `LlamaServerApi` and `HfModelsApi`) centralize HTTP/SSE transport, idempotent-only retries, query encoding, timeouts, JSON error wrapping, and namespace prefix guards across Agent, Hub, and Studio without cross-client imports. `workspace_vcs_models.dart` stays strictly neutral; `HubApiClient` and `StudioApiClient` expose `toChangesAdapter` and `toDocProposalAdapter` directly.
- **Neutral core helpers (`lib/core/`):** `buildContextHandoff` (`context_handoff.dart`) and `AsyncControllerMixin` (`async_controller_mixin.dart`) share context-merge formatting and guarded async error/notice plumbing.
- **Top chrome & shell (`lib/shell/`):** Split into `meerai_shell.dart`, `desktop_services.dart` (`DesktopShellServices` / `DesktopServicesScope`), `hf_download_coordinator.dart`, `shell_title_bar.dart`, `shell_overview_menu.dart`, `sidebar_mode_header.dart`, `shell_shortcuts.dart` (single canonical `shellShortcutGroups` catalog driving both Help and Settings), `shell_settings_modal.dart`, `shell_notifications_dialog.dart`, and `shell_overlays.dart`. `ShellChromeState` uses `ModeRailLayout`, immutable value-equality mode snapshots (`AgentChromeSnapshot`, `HubChromeSnapshot`, `StudioChromeSnapshot`), and non-notifying action holders so streaming updates never rebuild offscreen modes. All three modes expose `OpenIdeButton`, `OverviewMenuButton` (`shell-overview-menu-button`), unified `520px` default right-drawer width, and `studioNeedsReviewCount` wired into the global notification bell and dialog. `HubEnvVaultView` / `HubEnvVaultDialog` live in `lib/features/hub/hub_env_vault_dialog.dart`.
- **Shared workbench primitives (`lib/ui/widgets/`):**
  - `WorkbenchScaffold` (`workbench_scaffold.dart`) unifies `AdaptiveWorkbench` + left/right `ResizablePane` bounds across Agent, Hub, and Studio.
  - `TabbedDrawerShell<K>` (`tabbed_drawer_shell.dart`) unifies `TerminalTabMountTracker`, `DrawerTabBar`, `More` menu, `IndexedStack` with `TickerMode` guard, `DrawerTerminalPane` (preserving explicit non-sandbox warning and optional `bridge == null` fallback), and `DrawerLauncher`.
  - `ChatComposerBinding` (`chat_composer_binding.dart`) bundles `TextEditingController`, `FocusNode`, `ScrollController`, `TimelineFoldCache`, `ChatAutocompleteController`, and `ComposerDraftBinding`.
  - `shared_slash_commands.dart` shares `/mode`, `/effort`, and `/rewind` completions across Hub and Studio.
  - `GroupedSearchPaletteDialog<T>` (`command_palette_dialog.dart`), `SearchableSettingsModalShell<T>` (`shells.dart`), `CappedMonoText` (`capped_mono_text.dart`), `InlineDiffBox` (`inline_diff_box.dart`), `classifyToolStatus` (`timeline_grouper.dart`), and `settleScrollAfterCollapse` (`rail_chrome.dart`).
  - Shared panels (`lib/ui/shared/`): `local_model_runtime.dart`, `oauth_completion_card.dart`, `mcp_dialogs.dart`, and `governance_forms.dart` (`showCustomToolFormDialog`, `showCustomRoleFormDialog`).
  - `WorkbenchHeader` (`40px`, optional bottom hairline) and `NoticeBanner` (`actions` + nullable `onDismiss`) drive consistent headers and status/error banners across Agent, Hub, and Studio.
  - `ToolApprovalCard` + `showDenyReasonDialog` (`FormDialog`, selectable monospace details) and `InteractiveQuestionCard` (preserving header casing and supporting `requireAllAnswers`) back inline approval and question cards in all three modes.
  - `ReviewCard` and `PermissionReviewCard` (`review_card.dart`) unify the tinted left-accent review shell, icon badge, responsive header/badge/detail layout, busy locking, and compact actions across Agent, Hub, and Studio (backing `ToolApprovalCard`, `SessionToolApprovalCard`, `InteractiveQuestionCard`, Hub's `InlinePermissionCard`/`InlineEnvCard`, and Studio's Needs Review drawer including Change Request cards).
  - `ApprovalModeMenu` (`Auto` / `Ask` / `Plan` dropdown) and `ComposerHeaderAction` unify composer controls across Agent, Hub, and Studio.
  - `ChatSection`, `ChatTranscriptView`, `ChatTimelineSource`, `ChatStreamingState`, and `scrollChatToBottom` unify the chat shell layout, empty/loading state handling, folded transcript caching, streaming turns, and banners across Agent, Hub, and Studio.
  - `ComposerModelChip` unifies model origin/status chip rendering across Agent, Hub, and Studio composers.
  - `ComposerDraftBinding` unifies draft restoration, key switching, offline bootstrap migration, attachment tracking, and clear-on-send guards across Agent, Hub, and Studio.
  - `ChatAutocompleteController` and `ChatAutocompleteState` unify `/` and `@` autocomplete state and insertion across Agent, Hub, and Studio.
  - `SessionToolApprovalCard`, `SessionApprovalKeys`, and `ApprovalActionShortcuts` unify the 6-action tool approval card and deny-with-reason flow across Agent and Studio.
  - `TimelineFoldCache` + `buildFoldedTimelineWidgets` memoize and render folded timelines identically across all three modes.
  - `DrawerTabController<K>`, `TerminalTabMountTracker`, `DrawerTerminalPane` (explicit non-sandbox OS shell warning banner in Agent, Hub, and Studio), and `DrawerLauncher` unify right-drawer tabs; Hub preserves mounted right-drawer tabs/PTYs across hide and reopen.
  - `SplitDesk` provides the responsive `>= 900px` dual-pane / `< 900px` segmented toggle layout.
  - `RailSettingsFooter` and `RailDirectoryGroupHeader` unify left-rail footers and collapsible folder headers across Agent, Hub, and Studio.
  - `QuickPickDialog<T>` provides reusable searchable quick-pick dialogs (used by Studio asset search).
- **Focused feature splits:**
  - `lib/features/agent/`: `agent_mode_view.dart`, `agent_chat_canvas.dart`, `agent_drawer_panel.dart` + `drawer/{agent_drawer_paths,agent_diff_tab,agent_artifact_tab,agent_context_tab,agent_memory_tab,agent_mcp_tab,agent_runs_tab}.dart`.
  - `lib/features/hub/`: `hub_mode_view.dart`, `hub_chat_canvas.dart`, `hub_worker_card.dart`, `hub_attention_cards.dart` (re-exported via `hub_inline_cards.dart`), `hub_agent_inspector.dart` + `inspector/{hub_inspector_sessions_tab,hub_inspector_behaviors_tab,hub_inspector_memory_tab}.dart` (fixing duplicate `"Delete helper"` action).
  - `lib/features/studio/`: `studio_mode_view.dart`, `studio_left_rail.dart`, `studio_stage.dart`, `studio_thread_scope.dart`, `studio_project_files_fallback.dart`, `drawer/{studio_review_tab,studio_project_tab}.dart`, and `viewports/studio_starter_prompts.dart`.
