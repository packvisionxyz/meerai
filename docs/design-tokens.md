# Meerai Design Tokens

Canonical cross-platform design token specification for the browser companion (`crates/meerai-web/app`), host palette defaults (`crates/meerai-host/src/theme.rs`), and the native desktop launcher (`meerai-desktop`).

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-18 |
| **Audience** | Frontend, Flutter desktop, and Rust host contributors |
| **Scope** | `crates/meerai-web/app/src/index.css`, `crates/meerai-web/app/src/lib/theme.ts`, `crates/meerai-host/src/theme.rs`, `meerai-desktop/lib/theme/meerai_theme.dart` |
| **Related** | [browser-ui.md](browser-ui.md) · [desktop-and-remote-access.md](desktop-and-remote-access.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

Meerai pairs a flat, 1px-bordered studio workspace layout with Meerai's logo teal brand accents (`#0D9488` light / `#2DD4BF` dark, matching [logo.svg](../crates/meerai-web/assets/logo.svg)) on pure neutral grayscale surfaces and crisp semantic status colors:

1. **Workspace Shell (`crates/meerai-web/app` and `meerai-desktop`):** Pure neutral surfaces (`#FFFFFF` light / `#090909` dark), slightly recessed sidebar (`#FAFAFA` / `#050505`), zero card drop shadows, four-sided `1px` borders on cards, strips, and toolbars, `bg-muted/20` card header bands, and `bg-muted/15` card footer bands.
2. **No ambient glows or heavy drop shadows:** Surfaces stay flat and sharp. Elevation and shadow are reserved strictly for transient floating menus, popovers, and modal dialogs.
3. **Semantic Telemetry & Status:** Use `info` (cobalt blue) for active thinking/telemetry, `success` (emerald green `#16A34A` / `#4ADE80`, kept distinct from teal `primary`) for running/completed states, `warning` (amber) for blocked/waiting/paused states, `destructive` (crimson) for offline/errors/danger actions, and `primary` (Meerai teal) for primary actions, active focus rings, and brand accents.

## 2. Implemented

### 2.1 Brand, Semantic, Code Stage, and Chart Tokens

Web tokens are authored in OKLCH in [`crates/meerai-web/app/src/index.css`](../crates/meerai-web/app/src/index.css), host fallbacks in [`crates/meerai-host/src/theme.rs`](../crates/meerai-host/src/theme.rs), and Flutter sRGB equivalents in [`meerai-desktop/lib/theme/meerai_theme.dart`](../meerai-desktop/lib/theme/meerai_theme.dart).

| Token | Light OKLCH | Light Hex | Light Flutter | Dark OKLCH | Dark Hex | Dark Flutter | Usage |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `primary` | `oklch(0.600 0.118 184.704)` | `#0D9488` | `Color(0xFF0D9488)` | `oklch(0.777 0.152 181.912)` | `#2DD4BF` | `Color(0xFF2DD4BF)` | Primary CTA buttons, focus rings, brand badges (from `logo.svg`) |
| `primary-foreground` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.145 0.02 184)` | `#041A18` | `Color(0xFF041A18)` | Text/icons on solid `primary` fills |
| `success` | `oklch(0.627 0.194 149.214)` | `#16A34A` | `Color(0xFF16A34A)` | `oklch(0.792 0.209 151.711)` | `#4ADE80` | `Color(0xFF4ADE80)` | Active/completed status, diff added, optimal flow |
| `success-foreground` | `oklch(0.985 0.02 150)` | `#F0FDF4` | `Color(0xFFF0FDF4)` | `oklch(0.18 0.05 150)` | `#052E16` | `Color(0xFF052E16)` | Foreground on solid `success` fills |
| `warning` | `oklch(0.75 0.16 75)` | `#D99000` | `Color(0xFFD99000)` | `oklch(0.828 0.165 84.429)` | `#FBBF24` | `Color(0xFFFBBF24)` | Waiting approval/answer, paused, auto-mode caution |
| `warning-foreground` | `oklch(0.2 0.05 75)` | `#231200` | `Color(0xFF231200)` | `oklch(0.2 0.05 75)` | `#231200` | `Color(0xFF231200)` | Foreground on solid `warning` fills |
| `destructive` | `oklch(0.577 0.245 27.325)` | `#DC2626` | `Color(0xFFDC2626)` | `oklch(0.704 0.191 22.216)` | `#FF6467` | `Color(0xFFFF6467)` | Errors, offline/failed states, diff removed, danger zone |
| `destructive-foreground` | `oklch(0.99 0.01 25)` | `#FEF2F2` | `Color(0xFFFEF2F2)` | `oklch(0.2 0.06 25)` | `#2C0807` | `Color(0xFF2C0807)` | Foreground on solid `destructive` fills |
| `info` | `oklch(0.546 0.245 262.881)` | `#155DFC` | `Color(0xFF155DFC)` | `oklch(0.707 0.165 254.624)` | `#51A2FF` | `Color(0xFF51A2FF)` | Worker thinking, reasoning traces, telemetry, plan mode |
| `info-foreground` | `oklch(0.985 0.01 260)` | `#F6FAFF` | `Color(0xFFF6FAFF)` | `oklch(0.282 0.091 267.935)` | `#162456` | `Color(0xFF162456)` | Foreground on solid `info` fills |
| `code-stage` | `oklch(0.125 0 0)` | `#080808` | `Color(0xFF080808)` | `oklch(0.125 0 0)` | `#080808` | `Color(0xFF080808)` | Always-dark code/daemon-log stage |
| `code-stage-foreground` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFF5F5F5)` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFF5F5F5)` | Foreground text inside `code-stage` |
| `chart-1` | `oklch(0.600 0.118 184.704)` | `#0D9488` | `Color(0xFF0D9488)` | `oklch(0.777 0.152 181.912)` | `#2DD4BF` | `Color(0xFF2DD4BF)` | Brand chart accent |
| `chart-2` | `oklch(0.627 0.194 149.214)` | `#16A34A` | `Color(0xFF16A34A)` | `oklch(0.792 0.209 151.711)` | `#4ADE80` | `Color(0xFF4ADE80)` | Completed runs/tasks series |
| `chart-3` | `oklch(0.546 0.245 262.881)` | `#155DFC` | `Color(0xFF155DFC)` | `oklch(0.707 0.165 254.624)` | `#51A2FF` | `Color(0xFF51A2FF)` | Primary throughput/telemetry series |
| `chart-4` | `oklch(0.58 0.16 295)` | `#8362CD` | `Color(0xFF8362CD)` | `oklch(0.7 0.16 295)` | `#A787F6` | `Color(0xFFA787F6)` | Optional fourth series / syntax function accent |
| `chart-5` | `oklch(0.58 0.18 18)` | `#CF3F50` | `Color(0xFFCF3F50)` | `oklch(0.68 0.18 18)` | `#F3606D` | `Color(0xFFF3606D)` | Optional fifth series |

### 2.2 Workspace Shell Neutral Tokens

| Token | Light OKLCH | Light Hex | Light Flutter | Dark OKLCH | Dark Hex | Dark Flutter | Usage |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `background` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.135 0 0)` | `#090909` | `Color(0xFF090909)` | Main workspace canvas |
| `card` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.165 0 0)` | `#111111` | `Color(0xFF111111)` | Cards, tables, list panels, board nodes |
| `popover` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.185 0 0)` | `#161616` | `Color(0xFF161616)` | Menus, tooltips, sheets, dialogs |
| `sidebar` | `oklch(0.985 0 0)` | `#FAFAFA` | `Color(0xFFFAFAFA)` | `oklch(0.11 0 0)` | `#050505` | `Color(0xFF050505)` | Left rails, status bar, desktop nav rail |
| `foreground` | `oklch(0.145 0 0)` | `#0A0A0A` | `Color(0xFF0A0A0A)` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFF5F5F5)` | Primary text & active icons |
| `secondary` | `oklch(0.96 0 0)` | `#F2F2F2` | `Color(0xFFF2F2F2)` | `oklch(0.23 0 0)` | `#1F1F1F` | `Color(0xFF1F1F1F)` | Neutral chips, secondary badges |
| `muted` | `oklch(0.965 0 0)` | `#F4F4F4` | `Color(0xFFF4F4F4)` | `oklch(0.205 0 0)` | `#1A1A1A` | `Color(0xFF1A1A1A)` | Card header/footer band tint (`20%`/`15%`) |
| `muted-foreground` | `oklch(0.45 0 0)` | `#575757` | `Color(0xFF575757)` | `oklch(0.68 0 0)` | `#999999` | `Color(0xFF999999)` | Labels, subtitles, metadata |
| `accent` | `oklch(0.958 0.024 182)` | `#E6F7F5` | `Color(0xFFE6F7F5)` | `oklch(0.225 0.032 182)` | `#132927` | `Color(0xFF132927)` | Subtle teal hover/selected accent surface |
| `sidebar-foreground` | `oklch(0.16 0 0)` | `#0F0F0F` | `Color(0xFF0F0F0F)` | `oklch(0.93 0 0)` | `#E8E8E8` | `Color(0xFFE8E8E8)` | Sidebar nav labels |
| `sidebar-accent` | `oklch(0.945 0 0)` | `#EDEDED` | `Color(0xFFEDEDED)` | `oklch(0.21 0 0)` | `#1B1B1B` | `Color(0xFF1B1B1B)` | Active/hovered sidebar item background |
| `sidebar-accent-foreground` | `oklch(0.145 0 0)` | `#0A0A0A` | `Color(0xFF0A0A0A)` | `oklch(0.97 0 0)` | `#F5F5F5` | `Color(0xFFF5F5F5)` | Active sidebar item text |
| `sidebar-border` | `oklch(0.92 0 0)` | `#E5E5E5` | `Color(0xFFE5E5E5)` | `oklch(1 0 0 / 8%)` | `#FFFFFF` @ 8% | `Color(0x14FFFFFF)` | Sidebar divider & resize handle |
| `border` | `oklch(0.915 0 0)` | `#E3E3E3` | `Color(0xFFE3E3E3)` | `oklch(1 0 0 / 10%)` | `#FFFFFF` @ 10% | `Color(0x1AFFFFFF)` | Card, strip, toolbar, divider borders |
| `input` | `oklch(0.89 0 0)` | `#DCDCDC` | `Color(0xFFDCDCDC)` | `oklch(1 0 0 / 14%)` | `#FFFFFF` @ 14% | `Color(0x24FFFFFF)` | Resting input & outline button borders |

### 2.3 Semantic Tint & Container Rules

- **Tinted status badges & alert banners:** Translucent fill + subtle border + full semantic text:
  - Light: `10%` fill (`alpha: 0.10`), `30%` border (`alpha: 0.30`), `100%` semantic text (`success`, `warning`, `destructive`, `info`, or `primary`).
  - Dark: `10–20%` fill, `30%` border, `100%` semantic text.
  - Include a `6px` (`size-1.5`) rounded dot; animate with pulse only on live active/running/thinking indicators.
- **Tinted icon containers (`IconBadge`):** `32px` (`size-8`) or `28px` (`size-7`) square with `rounded-lg` (`8px`), `1px` border at `20%` tint, background at `10%` tint.

### 2.4 Typography & Frozen Browser Type Ladder

- **Primary Sans Font:** `Geist` (`"Geist Variable"` on web) and platform-native system UI font in Flutter (`MeeraiTypography.sansFamily = null` so macOS uses SF Pro, Windows uses Segoe UI, and Linux uses system sans cleanly).
- **Monospace / Numeric Figures:** `ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace` (`['SF Mono', 'Menlo', 'Consolas', 'monospace']` in Flutter). Always enable tabular figures (`tabular-nums` on web, `FontFeature.tabularFigures()` in Flutter) for counters, costs, timestamps, token counts, and durations.
- **Frozen Browser Type Ladder:** body `text-sm` (`0.875rem`), trace `text-md` (`0.8125rem` / normalized ladder step), headers/controls `text-xs` (`0.75rem`), labels/metadata `text-2xs` (`0.6875rem`–`0.75rem`), uppercase micro-labels `text-3xs` (`0.6875rem`); markdown internals use `em`; composer input uses `text-base` below `sm` on iOS/mobile viewports.

### 2.5 Radii, Borders, Elevation, and Control Sizing

- **Radii (`MeeraiRadii`):**
  - `sm`: `4px` — inline tags, heatmap/status chips, segmented active thumb
  - `md`: `6px` — buttons, inputs, selects, nav items, tab strip tabs
  - `lg`: `8px` — icon containers, inner surface boxes, reasoning/tool cards, user bubbles
  - `xl`: `12px` — cards, KPI strips, composer frame, board node cards, dialogs
  - `full`: `999px` — avatars, status dots, pill badges
- **Borders & Elevation:** `1px` solid `border` on all four sides of cards, KPI strips, and toolbars. Focus borders use `1.5px` `primary`. Danger cards use `border-destructive/30`. Workspace cards, strips, and tables keep `elevation: 0` (`box-shadow: none`); shadows apply only to floating popovers/menus (`elevation: 6`) and dialogs (`elevation: 8`).
- **Control Sizes (`MeeraiControlSize`):**
  - Desktop (`>= 768px` & desktop app): `field: 34–36px`, `toolbar: 30–32px`, `compact: 26–28px`, `xs: 24px`.
  - Mobile (`< 600px` / touch): `button: 48dp`, `field: 44dp`, `compact: 36dp`.
- **Card Anatomy:** `rounded-xl border border-border bg-card shadow-none` with zero vertical gap between bands: header band (`bg-muted/20` + bottom `1px` border), body (`p-4`), optional footer band (`bg-muted/15` + top `1px` border).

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
