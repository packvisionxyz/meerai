# Meerai Design Tokens

Canonical cross-platform design tokens for the native desktop app (`meerai-desktop`), host palette defaults (`crates/meerai-host/src/theme.rs`), and archived web SPA (`crates/meerai-web/app`).

| | |
| --- | --- |
| **Status** | Verified against the tree on 2026-12-24 |
| **Audience** | Flutter desktop, frontend, and Rust host contributors |
| **Scope** | `crates/meerai-web/app/src/index.css`, `crates/meerai-web/app/src/lib/theme.ts`, `crates/meerai-host/src/theme.rs`, `meerai-desktop/lib/theme/app_theme.dart` |
| **Related** | [desktop-and-remote-access.md](desktop-and-remote-access.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

`meerai-desktop` uses an **obsidian hairline** palette: monochrome ink (`#141417` light / `#F5F5F7` dark), layered neutral surfaces separated by `1px` translucent hairlines (`#000000 @ 7–8%` / `#FFFFFF @ 8%`), cobalt `activeAccent` (`#2563EB` / `#3B82F6`) for active controls and focus rings, and semantic colors strictly for state. Archived web tokens (`crates/meerai-web/app`, `crates/meerai-host/src/theme.rs`) retain legacy teal accents (`#0D9488` / `#2DD4BF`, matching [logo.svg](../crates/meerai-daemon/assets/logo.svg)). Custom host themes remain supported via `buildMeeraiThemeFromHostTokens`.

Resting surfaces use tonal separation and hairlines (`elevation: 0`). Ambient shadows are reserved for floating popovers, menus, overlay drawers, and modals.

## 2. Tokens

### 2.1 Brand, semantic, code stage, and chart tokens

| Token | Light OKLCH | Light Hex | Light Flutter | Dark OKLCH | Dark Hex | Dark Flutter | Usage |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `primary` | `oklch(0.600 0.118 184.704)` | `#0D9488` | `Color(0xFF18181D)` | `oklch(0.777 0.152 181.912)` | `#2DD4BF` | `Color(0xFFE2E2EA)` | Primary actions, brand mark (monochrome desktop; teal archived web) |
| `primary-foreground` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.145 0.02 184)` | `#041A18` | `Color(0xFF0B0B0E)` | Text/icons on `primary` |
| `success` | `oklch(0.627 0.194 149.214)` | `#16A34A` | `Color(0xFF16A34A)` | `oklch(0.792 0.209 151.711)` | `#4ADE80` | `Color(0xFF4ADE80)` | Connected/completed, diff added |
| `success-foreground` | `oklch(0.985 0.02 150)` | `#F0FDF4` | `Color(0xFFF0FDF4)` | `oklch(0.18 0.05 150)` | `#052E16` | `Color(0xFF052E16)` | Foreground on `success` |
| `warning` | `oklch(0.75 0.16 75)` | `#D99000` | `Color(0xFFC27803)` | `oklch(0.828 0.165 84.429)` | `#FBBF24` | `Color(0xFFF59E0B)` | Approval/waiting, paused, auto caution |
| `warning-foreground` | `oklch(0.2 0.05 75)` | `#231200` | `Color(0xFF231200)` | `oklch(0.2 0.05 75)` | `#231200` | `Color(0xFF231200)` | Foreground on `warning` |
| `destructive` | `oklch(0.577 0.245 27.325)` | `#DC2626` | `Color(0xFFDC2626)` | `oklch(0.704 0.191 22.216)` | `#FF6467` | `Color(0xFFF87171)` | Errors, failed, diff removed, danger |
| `destructive-foreground` | `oklch(0.99 0.01 25)` | `#FEF2F2` | `Color(0xFFFEF2F2)` | `oklch(0.2 0.06 25)` | `#2C0807` | `Color(0xFF2C0807)` | Foreground on `destructive` |
| `info` | `oklch(0.546 0.245 262.881)` | `#155DFC` | `Color(0xFF2563EB)` | `oklch(0.707 0.165 254.624)` | `#51A2FF` | `Color(0xFF3B82F6)` | Active thinking/running, telemetry, plan mode |
| `info-foreground` | `oklch(0.985 0.01 260)` | `#F6FAFF` | `Color(0xFFF6FAFF)` | `oklch(0.282 0.091 267.935)` | `#162456` | `Color(0xFF162456)` | Foreground on `info` |
| `code-stage` | `oklch(0.125 0 0)` | `#080808` | `Color(0xFF111115)` | `oklch(0.125 0 0)` | `#080808` | `Color(0xFF0E0E12)` | Always-dark code/log stage |
| `code-stage-foreground` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFD6D6DF)` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFD0D0DA)` | Foreground in `code-stage` |
| `chart-1` | `oklch(0.600 0.118 184.704)` | `#0D9488` | `Color(0xFF0D9488)` | `oklch(0.777 0.152 181.912)` | `#2DD4BF` | `Color(0xFF2DD4BF)` | Brand chart accent |
| `chart-2` | `oklch(0.627 0.194 149.214)` | `#16A34A` | `Color(0xFF16A34A)` | `oklch(0.792 0.209 151.711)` | `#4ADE80` | `Color(0xFF4ADE80)` | Completed runs/tasks |
| `chart-3` | `oklch(0.546 0.245 262.881)` | `#155DFC` | `Color(0xFF155DFC)` | `oklch(0.707 0.165 254.624)` | `#51A2FF` | `Color(0xFF51A2FF)` | Throughput/telemetry |
| `chart-4` | `oklch(0.58 0.16 295)` | `#8362CD` | `Color(0xFF8362CD)` | `oklch(0.7 0.16 295)` | `#A787F6` | `Color(0xFFA787F6)` | Fourth series / syntax function |
| `chart-5` | `oklch(0.58 0.18 18)` | `#CF3F50` | `Color(0xFFCF3F50)` | `oklch(0.68 0.18 18)` | `#F3606D` | `Color(0xFFF3606D)` | Fifth series |

### 2.2 Workspace shell neutral tokens

| Token | Light OKLCH | Light Hex | Light Flutter | Dark OKLCH | Dark Hex | Dark Flutter | Usage |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `background` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.135 0 0)` | `#090909` | `Color(0xFF060608)` | Flush workspace canvas |
| `card` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFAFAFC)` | `oklch(0.165 0 0)` | `#111111` | `Color(0xFF121216)` | Grouped cards, list panels, KPI tiles |
| `popover` | `oklch(1 0 0)` | `#FFFFFF` | `Color(0xFFFFFFFF)` | `oklch(0.185 0 0)` | `#161616` | `Color(0xFF141418)` | Menus, tooltips, sheets, dialogs |
| `sidebar` | `oklch(0.985 0 0)` | `#FAFAFA` | `Color(0xFFF6F6F8)` | `oklch(0.11 0 0)` | `#050505` | `Color(0xFF111114)` | Top chrome, split panes |
| `foreground` | `oklch(0.145 0 0)` | `#0A0A0A` | `Color(0xFF1E1E24)` | `oklch(0.965 0 0)` | `#F5F5F5` | `Color(0xFFD4D4DC)` | Primary prose text |
| `secondary` | `oklch(0.96 0 0)` | `#F2F2F2` | `Color(0xFFEEEEF2)` | `oklch(0.23 0 0)` | `#1F1F1F` | `Color(0xFF1D1D22)` | Neutral chips, tonal buttons |
| `muted` | `oklch(0.965 0 0)` | `#F4F4F4` | `Color(0xFFF2F2F5)` | `oklch(0.205 0 0)` | `#1A1A1A` | `Color(0xFF18181D)` | Recessed bands/containers |
| `muted-foreground` | `oklch(0.45 0 0)` | `#575757` | `Color(0xFF646470)` | `oklch(0.68 0 0)` | `#999999` | `Color(0xFF7E7E8B)` | Labels, subtitles, metadata |
| `accent` | `oklch(0.958 0.024 182)` | `#E6F7F5` | `Color(0xFFE8E8EE)` | `oklch(0.225 0.032 182)` | `#132927` | `Color(0xFF202027)` | Selected accent surface |
| `sidebar-foreground` | `oklch(0.16 0 0)` | `#0F0F0F` | `Color(0xFF44444F)` | `oklch(0.93 0 0)` | `#E8E8E8` | `Color(0xFFA6A6B2)` | Sidebar nav labels |
| `sidebar-accent` | `oklch(0.945 0 0)` | `#EDEDED` | `Color(0xFFE8E8EE)` | `oklch(0.21 0 0)` | `#1B1B1B` | `Color(0xFF1E1E24)` | Active/hovered sidebar item |
| `sidebar-accent-foreground` | `oklch(0.145 0 0)` | `#0A0A0A` | `Color(0xFF111114)` | `oklch(0.97 0 0)` | `#F5F5F5` | `Color(0xFFECECF1)` | Active sidebar item text |
| `sidebar-border` | `oklch(0.92 0 0)` | `#E5E5E5` | `Color(0x0F000000)` | `oklch(1 0 0 / 8%)` | `#FFFFFF` @ 8% | `Color(0x0AFFFFFF)` | Sidebar/top-bar `1px` hairlines |
| `border` | `oklch(0.915 0 0)` | `#E3E3E3` | `Color(0x14000000)` | `oklch(1 0 0 / 10%)` | `#FFFFFF` @ 10% | `Color(0x0DFFFFFF)` | Card, button, input `1px` hairlines |
| `input` | `oklch(0.89 0 0)` | `#DCDCDC` | `Color(0x1C000000)` | `oklch(1 0 0 / 14%)` | `#FFFFFF` @ 14% | `Color(0x14FFFFFF)` | Input/checkbox borders |

Desktop `AppColors` computed helpers:

- **4-tier ink ladder:** `foregroundStrong` (`#111114` / `#ECECF1`), `foreground` (`#1E1E24` / `#D4D4DC`), `secondaryForeground` (`#4A4A56` / `#A5A5B2`), `mutedForeground` (`#646470` / `#7E7E8B`).
- **Shell surfaces:** `topBar` (`#F6F6F8` / `#16161A`), `chatSurface` (`#EEEEF2` / `#0B0B0E`), `chatSurfaceBorder` (`#000000` @ 5% / `#FFFFFF` @ 4%).

### 2.3 Semantic containers, typography, radii, and sizing

- **Status badges / banners:** Light `10%` fill, `30%` border, `100%` semantic text (Dark `10–20%` fill); `6px` dot (pulse on live active/running states only).
- **Icon containers (`IconBadge`):** `28–32px` square, `rounded-lg` (`8px`), `10%` fill, `20%` `1px` border.
- **Fonts:** Web `Geist` (`"Geist Variable"`) + `ui-monospace`; Flutter system sans (`AppTypography.sansFamily = null`) + platform mono (`SF Mono` / `Cascadia Mono` / `JetBrains Mono`). Always enable tabular figures (`tabular-nums` / `FontFeature.tabularFigures()`).
- **Desktop type ladder:** `displaySmall` `28px`, `headlineSmall` `23px`, `titleLarge` `20px`, `titleMedium` `17px`, `titleSmall` `15px`, `settingsHeadingStyle` `15.5px`, prose/`bodyMedium`/`rowTitle`/`fieldLabel` `14.5px` (height `1.58`; code `13px` mono), `bodyLarge`/`labelLarge`/controls `14px`, `bodySmall`/rail `13.5px`, `labelMedium`/chips `13px`, `caption`/helper `12.5px`, `labelSmall`/mono floor `12px`.
- **Archived web type ladder:** body `text-sm` (`0.875rem`), trace `text-md` (`0.8125rem`), headers/controls `text-xs` (`0.75rem`), labels `text-2xs` (`0.6875rem`–`0.75rem`), uppercase micro-labels `text-3xs` (`0.6875rem`); markdown internals in `em`; mobile composer `text-base` below `sm`.
- **Radii (`AppRadii`):** `sm: 6px`, `md: 8px`, `lg: 12px`, `xl: 16px`, `xxl: 20px`, `full: 999px`.
- **Elevation & focus:** resting cards/toolbars/buttons `elevation: 0`; focus `1.25px` `focusRing`; dialogs `elevation: 16`, menus `elevation: 10` with `modalEdge`.
- **Control sizes (`MeeraiControlSize`):** Desktop `field: 36px`, `toolbar: 34px`, `compact: 28px`, `xs: 24px`. Mobile `button: 48dp`, `field: 44dp`, `compact: 36dp`.

### 2.4 Component parity

| Pattern | Web (`crates/meerai-web/app`) | Flutter (`meerai-desktop`) | Rule |
| :--- | :--- | :--- | :--- |
| Section Card | `SectionCard` | `MeeraiCard` | `12px` radius, `1px` border, `0` shadow |
| KPI Strip | `StatStrip` (`variant="strip"`) | `MeeraiStatStrip` | Equal-width divided strip, `11px` uppercase label, `6px` dot, tabular value |
| Status Pill | `StatusBadge` | `MeeraiStatusBadge` | `10%` fill, `30%` border, `6px` dot |
| Tinted Icon | `IconBadge` | `MeeraiSectionHeader` | `28–32px` (`7–8px` radius), `10%` fill, `20%` border |
| Alert Banner | `ErrorBanner` / notices | `MeeraiBanner` | `10%` fill, `30%` border, leading icon |
| Mode Toggle | `SegmentedControl` | `MeeraiSegmentedControl` | `6px` radius, `muted/65` track, `card` thumb |
| Form Field | `<label>` + `<Input>` | `MeeraiField` | External `12px` label, `34px` input |
| Switch Row | Setting toggle row | `MeeraiSwitchRow` | Compact label pair + scaled toggle |
| Code / Logs | `CodeBlock` | `MeeraiLogBox` / `MeeraiSnippetCard` | `code-stage` (`#080808`) or recessed mono, tabular figures |
