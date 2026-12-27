# Meerai Design Tokens

Canonical cross-platform design token specification for the browser companion (`crates/meerai-web/app`), host palette defaults (`crates/meerai-host/src/theme.rs`), and the native desktop launcher (`meerai-desktop`).

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-24 |
| **Audience** | Frontend, Flutter desktop, and Rust host contributors |
| **Scope** | `crates/meerai-web/app/src/index.css`, `crates/meerai-web/app/src/lib/theme.ts`, `crates/meerai-host/src/theme.rs`, `meerai-desktop/lib/theme/app_theme.dart` |
| **Related** | [browser-ui.md](browser-ui.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

Meerai desktop (`meerai-desktop`) uses an **obsidian hairline** palette (ink `#141417` light / chalk `#F5F5F7` dark) with crisp `1px` translucent hairlines separating flat layered neutral surfaces and cobalt (`#2563EB` / `#3B82F6`) reserved for active controls and focus rings, while semantic colors represent real state. The archived web SPA tokens under `crates/meerai-web/app` / `crates/meerai-host/src/theme.rs` retain the legacy teal accents (`#0D9488` / `#2DD4BF`, matching [logo.svg](../crates/meerai-web/assets/logo.svg)).

1. **Workspace Shell (`meerai-desktop`):** Charcoal full-height sidebar (`#F6F6F8` light / `#111114` dark), deep obsidian canvas (`#FFFFFF` / `#060608`), hairline-grouped setting cards (`#FAFAFC` / `#121216`), nested composer outer frame (`#F3F3F6` / `#0C0C0F`), elevated composer/popovers (`#FFFFFF` / `#15151A`), code stage (`#111115` / `#0E0E12`), `1px` translucent hairlines (`#000000 @ 7–8%` / `#FFFFFF @ 8%`), monochrome `primary` (`#141417` / `#F5F5F7`), and cobalt `activeAccent` (`#2563EB` / `#3B82F6`). Custom host themes remain supported via `buildMeeraiThemeFromHostTokens`.
2. **Soft elevation for floating layers only:** Resting surfaces use tonal separation and `1px` hairlines instead of drop shadows. Elevation and ambient shadow are reserved strictly for floating popovers, menus, overlay drawers, and modal dialogs.
3. **Semantic Telemetry & Status:** Use `info` (cobalt blue) for active thinking/running states, `success` (green) for connected/completed states, `warning` (amber) for blocked/waiting/approval states, and `destructive` (red) for errors and danger actions. Do not color neutral navigation icons or chrome with `primary`.

## 2. Implemented

### 2.1 Brand, Semantic, Code Stage, and Chart Tokens

Web tokens are authored in OKLCH in [`crates/meerai-web/app/src/index.css`](../crates/meerai-web/app/src/index.css), host fallbacks in [`crates/meerai-host/src/theme.rs`](../crates/meerai-host/src/theme.rs), and Flutter sRGB equivalents in [`meerai-desktop/lib/theme/app_theme.dart`](../meerai-desktop/lib/theme/app_theme.dart).

| Token | Light OKLCH | Light Hex | Light Flutter | Dark OKLCH | Dark Hex | Dark Flutter | Usage |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `primary` | `oklch(0.600 0.118 184.704)` | `#0D9488` | `Color(0xFF18181D)` | `oklch(0.777 0.152 181.912)` | `#2DD4BF` | `Color(0xFFE2E2EA)` | Primary actions, brand mark (monochrome in `meerai-desktop`; legacy teal in archived web SPA) |
| `primary-foreground` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.145 0.02 184)` | `#041A18` | `Color(0xFF0B0B0E)` | Text/icons on solid `primary` fills |
| `success` | `oklch(0.627 0.194 149.214)` | `#16A34A` | `Color(0xFF16A34A)` | `oklch(0.792 0.209 151.711)` | `#4ADE80` | `Color(0xFF4ADE80)` | Active/completed status, diff added, optimal flow |
| `success-foreground` | `oklch(0.985 0.02 150)` | `#F0FDF4` | `Color(0xFFF0FDF4)` | `oklch(0.18 0.05 150)` | `#052E16` | `Color(0xFF052E16)` | Foreground on solid `success` fills |
| `warning` | `oklch(0.75 0.16 75)` | `#D99000` | `Color(0xFFC27803)` | `oklch(0.828 0.165 84.429)` | `#FBBF24` | `Color(0xFFF59E0B)` | Waiting approval/answer, paused, auto-mode caution |
| `warning-foreground` | `oklch(0.2 0.05 75)` | `#231200` | `Color(0xFF231200)` | `oklch(0.2 0.05 75)` | `#231200` | `Color(0xFF231200)` | Foreground on solid `warning` fills |
| `destructive` | `oklch(0.577 0.245 27.325)` | `#DC2626` | `Color(0xFFDC2626)` | `oklch(0.704 0.191 22.216)` | `#FF6467` | `Color(0xFFF87171)` | Errors, offline/failed states, diff removed, danger zone |
| `destructive-foreground` | `oklch(0.99 0.01 25)` | `#FEF2F2` | `Color(0xFFFEF2F2)` | `oklch(0.2 0.06 25)` | `#2C0807` | `Color(0xFF2C0807)` | Foreground on solid `destructive` fills |
| `info` | `oklch(0.546 0.245 262.881)` | `#155DFC` | `Color(0xFF2563EB)` | `oklch(0.707 0.165 254.624)` | `#51A2FF` | `Color(0xFF3B82F6)` | Worker thinking, reasoning traces, telemetry, plan mode |
| `info-foreground` | `oklch(0.985 0.01 260)` | `#F6FAFF` | `Color(0xFFF6FAFF)` | `oklch(0.282 0.091 267.935)` | `#162456` | `Color(0xFF162456)` | Foreground on solid `info` fills |
| `code-stage` | `oklch(0.125 0 0)` | `#080808` | `Color(0xFF111115)` | `oklch(0.125 0 0)` | `#080808` | `Color(0xFF0E0E12)` | Always-dark code/daemon-log stage |
| `code-stage-foreground` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFD6D6DF)` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFD0D0DA)` | Foreground text inside `code-stage` |
| `chart-1` | `oklch(0.600 0.118 184.704)` | `#0D9488` | `Color(0xFF0D9488)` | `oklch(0.777 0.152 181.912)` | `#2DD4BF` | `Color(0xFF2DD4BF)` | Brand chart accent |
| `chart-2` | `oklch(0.627 0.194 149.214)` | `#16A34A` | `Color(0xFF16A34A)` | `oklch(0.792 0.209 151.711)` | `#4ADE80` | `Color(0xFF4ADE80)` | Completed runs/tasks series |
| `chart-3` | `oklch(0.546 0.245 262.881)` | `#155DFC` | `Color(0xFF155DFC)` | `oklch(0.707 0.165 254.624)` | `#51A2FF` | `Color(0xFF51A2FF)` | Primary throughput/telemetry series |
| `chart-4` | `oklch(0.58 0.16 295)` | `#8362CD` | `Color(0xFF8362CD)` | `oklch(0.7 0.16 295)` | `#A787F6` | `Color(0xFFA787F6)` | Optional fourth series / syntax function accent |
| `chart-5` | `oklch(0.58 0.18 18)` | `#CF3F50` | `Color(0xFFCF3F50)` | `oklch(0.68 0.18 18)` | `#F3606D` | `Color(0xFFF3606D)` | Optional fifth series |

### 2.2 Workspace Shell Neutral Tokens

| Token | Light OKLCH | Light Hex | Light Flutter | Dark OKLCH | Dark Hex | Dark Flutter | Usage |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `background` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.135 0 0)` | `#090909` | `Color(0xFF060608)` | Main flush workspace canvas |
| `card` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFAFAFC)` | `oklch(0.165 0 0)` | `#111111` | `Color(0xFF121216)` | Hairline-bordered grouped cards, list panels, KPI tiles |
| `popover` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.185 0 0)` | `#161616` | `Color(0xFF141418)` | Menus, tooltips, sheets, dialogs |
| `sidebar` | `oklch(0.985 0 0)` | `#FAFAFA` | `Color(0xFFF6F6F8)` | `oklch(0.11 0 0)` | `#050505` | `Color(0xFF111114)` | Top chrome, left & right split panes |
| `foreground` | `oklch(0.145 0 0)` | `#0A0A0A` | `Color(0xFF1E1E24)` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFD4D4DC)` | Primary prose text (calm 4-tier ink ladder on desktop) |
| `secondary` | `oklch(0.96 0 0)` | `#F2F2F2` | `Color(0xFFEEEEF2)` | `oklch(0.23 0 0)` | `#1F1F1F` | `Color(0xFF1D1D22)` | Neutral chips, tonal buttons, secondary badges |
| `muted` | `oklch(0.965 0 0)` | `#F4F4F4` | `Color(0xFFF2F2F5)` | `oklch(0.205 0 0)` | `#1A1A1A` | `Color(0xFF18181D)` | Subtle band & recessed container fills |
| `muted-foreground` | `oklch(0.45 0 0)` | `#575757` | `Color(0xFF646470)` | `oklch(0.68 0 0)` | `#999999` | `Color(0xFF7E7E8B)` | Labels, subtitles, metadata |
| `accent` | `oklch(0.958 0.024 182)` | `#E6F7F5` | `Color(0xFFE8E8EE)` | `oklch(0.225 0.032 182)` | `#132927` | `Color(0xFF202027)` | Neutral selected accent surface |
| `sidebar-foreground` | `oklch(0.16 0 0)` | `#0F0F0F` | `Color(0xFF44444F)` | `oklch(0.93 0 0)` | `#E8E8E8` | `Color(0xFFA6A6B2)` | Sidebar nav labels |
| `sidebar-accent` | `oklch(0.945 0 0)` | `#EDEDED` | `Color(0xFFE8E8EE)` | `oklch(0.21 0 0)` | `#1B1B1B` | `Color(0xFF1E1E24)` | Active/hovered sidebar item background |
| `sidebar-accent-foreground` | `oklch(0.145 0 0)` | `#0A0A0A` | `Color(0xFF111114)` | `oklch(0.97 0 0)` | `#F5F5F5` | `Color(0xFFECECF1)` | Active sidebar item text |
| `sidebar-border` | `oklch(0.92 0 0)` | `#E5E5E5` | `Color(0x0F000000)` | `oklch(1 0 0 / 8%)` | `#FFFFFF` @ 8% | `Color(0x0AFFFFFF)` | Sidebar & top bar `1px` hairlines |
| `border` | `oklch(0.915 0 0)` | `#E3E3E3` | `Color(0x14000000)` | `oklch(1 0 0 / 10%)` | `#FFFFFF` @ 10% | `Color(0x0DFFFFFF)` | Card, button, and input `1px` hairlines |
| `input` | `oklch(0.89 0 0)` | `#DCDCDC` | `Color(0x1C000000)` | `oklch(1 0 0 / 14%)` | `#FFFFFF` @ 14% | `Color(0x14FFFFFF)` | Input & checkbox border accent |

Desktop (`meerai-desktop`) also defines computed surface and 4-tier neutral ink helpers on `AppColors`:

- **4-tier ink ladder:** `foregroundStrong` (`#111114` light / `#ECECF1` dark for titles, headings, bold spans, mode switcher), `foreground` (`#1E1E24` / `#D4D4DC` for body prose), `secondaryForeground` (`#4A4A56` / `#A5A5B2` for blockquotes, activity trace targets, subtitles, breadcrumbs), and `mutedForeground` (`#646470` / `#7E7E8B` for micro-labels and metadata).
- **Shell surfaces:** `topBar` (matches `sidebar`: `#F6F6F8` light / `#16161A` dark), `chatSurface` (`#EEEEF2` / `#0B0B0E`), and `chatSurfaceBorder` (`#000000` @ 5% / `#FFFFFF` @ 4%).

### 2.3 Semantic Tint & Container Rules

- **Tinted status badges & alert banners:** Translucent fill + subtle border + full semantic text:
  - Light: `10%` fill (`alpha: 0.10`), `30%` border (`alpha: 0.30`), `100%` semantic text (`success`, `warning`, `destructive`, `info`, or `primary`).
  - Dark: `10–20%` fill, `30%` border, `100%` semantic text.
  - Include a `6px` (`size-1.5`) rounded dot; animate with pulse only on live active/running/thinking indicators.
- **Tinted icon containers (`IconBadge`):** `32px` (`size-8`) or `28px` (`size-7`) square with `rounded-lg` (`8px`), `1px` border at `20%` tint, background at `10%` tint.

### 2.4 Typography & Frozen Browser Type Ladder

- **Primary Sans Font:** `Geist` (`"Geist Variable"` on web) and platform-native system UI font in Flutter (`AppTypography.sansFamily = null` so macOS uses SF Pro, Windows uses Segoe UI, and Linux uses system sans cleanly).
- **Monospace / Numeric Figures:** `ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace` on web; platform-aware `monoFamily` in Flutter (`SF Mono` on macOS, `Cascadia Mono` on Windows, `JetBrains Mono` elsewhere). Always enable tabular figures (`tabular-nums` on web, `FontFeature.tabularFigures()` in Flutter) for counters, costs, timestamps, token counts, and durations.
- **Desktop Type Ladder (`meerai-desktop`):** `displaySmall` `28px`, `headlineSmall` `23px`, `titleLarge` `20px`, `titleMedium` `17px`, `titleSmall` `15px`, `settingsHeadingStyle` `15.5px`, prose `14.5px` (`height: 1.58`; inline code `13px` mono, code blocks `13px` mono), `bodyMedium` / `rowTitle` / `fieldLabel` `14.5px`, `bodyLarge` (form inputs) / `labelLarge` / buttons / menus `14px` (`InputDecorationTheme` hints/labels `14px`), `bodySmall` / compact buttons / rail labels `13.5px`, `labelMedium` / chips `13px`, `caption` / tooltips / helper text `12.5px`, `labelSmall` / section micro-labels / mono floor `12px`.
- **Frozen Browser Type Ladder:** body `text-sm` (`0.875rem`), trace `text-md` (`0.8125rem` / normalized ladder step), headers/controls `text-xs` (`0.75rem`), labels/metadata `text-2xs` (`0.6875rem`–`0.75rem`), uppercase micro-labels `text-3xs` (`0.6875rem`); markdown internals use `em`; composer input uses `text-base` below `sm` on iOS/mobile viewports.

### 2.5 Radii, Borders, Elevation, and Control Sizing

- **Radii (`AppRadii`):**
  - `sm`: `6px` — inline tags, keycaps, segmented active thumb
  - `md`: `8px` — buttons, inputs, selects, nav items, list rows
  - `lg`: `12px` — cards, KPI tiles, inset canvas, banners, dialogs/popovers
  - `xl`: `16px` — dialogs, user message bubbles, bootstrap card
  - `xxl`: `20px` — large elevated shells
  - `full`: `999px` — avatars, status dots, pill badges
- **Borders & Elevation:** Desktop resting cards, KPI tiles, toolbars, buttons, and inputs use borderless tonal fills with `elevation: 0`. Focus states use `1.25px` `focusRing`. Dialogs (`elevation: 16`), floating menus (`elevation: 10`), and overlay drawers use soft ambient shadows with subtle `modalEdge`.
- **Control Sizes (`MeeraiControlSize`):**
  - Desktop (`>= 768px` & desktop app): `field: 36px`, `toolbar: 34px`, `compact: 28px`, `xs: 24px`.
  - Mobile (`< 600px` / touch): `button: 48dp`, `field: 44dp`, `compact: 36dp`.
- **Card Anatomy:** `rounded-lg bg-card shadow-none` with borderless title/subtitle header, clean body padding, and optional subtle tonal footer band (`bandFooter`).

### 2.6 Cross-Platform Component Parity (`crates/meerai-web/app` ↔ `meerai-desktop`)

| Pattern | Web (`crates/meerai-web/app`) | Flutter (`meerai-desktop`) | Visual Rule |
| :--- | :--- | :--- | :--- |
| Section Card | `SectionCard` | `MeeraiCard` | `12px` radius, `1px` border, `bg-muted/20` header, `bg-muted/15` footer, `0` shadow |
| KPI Strip | `StatStrip` (`variant="strip"`) | `MeeraiStatStrip` | Equal-width `1px`-divided strip, `11px` uppercase label, `6px` dot, tabular value |
| Status Pill | `StatusBadge` | `MeeraiStatusBadge` | `10%` fill, `30%` border, `6px` dot (pulsing on live states) |
| Tinted Icon | `IconBadge` | `MeeraiSectionHeader` | `28–32px` (`7–8px` radius) container with `10%` fill & `20%` border |
| Alert Banner | `ErrorBanner` / semantic notices | `MeeraiBanner` | `10%` fill, `30%` border, leading icon, optional action |
| Mode Toggle | `SegmentedControl` | `MeeraiSegmentedControl` | `6px` radius container, `muted/65` track, `card` active thumb |
| Form Field | External `<label>` + `<Input>` | `MeeraiField` | External `12px` label, crisp `34px` input, aligned trailing actions |
| Switch Row | Setting toggle row | `MeeraiSwitchRow` | Compact `13px`/`12px` label pair with scaled desktop toggle |
| Code / Logs | `CodeBlock` | `MeeraiLogBox` / `MeeraiSnippetCard` | `code-stage` (`#080808`) or recessed monospace surface, tabular figures |
