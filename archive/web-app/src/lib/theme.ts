import type { ThemeTokensDto } from "@/protocol/generated"

export type BrowserTheme = "host" | "system" | "light" | "dark"

export const BROWSER_THEME_OPTIONS: ReadonlyArray<
  readonly [BrowserTheme, string]
> = [
  ["host", "Host theme"],
  ["system", "System"],
  ["light", "Light"],
  ["dark", "Dark"],
]

export const BROWSER_THEME_STORAGE_KEY = "meerai.browser-theme"

export function browserThemeFromKey(key: string): BrowserTheme {
  const match = BROWSER_THEME_OPTIONS.find(([theme]) => theme === key)
  return match ? match[0] : "host"
}

export const DEFAULT_THEME_TOKENS: ThemeTokensDto = {
  background: "#090909",
  surface: "#111111",
  surfaceHigh: "#1a1a1a",
  text: "#f5f5f5",
  muted: "#999999",
  faint: "#8c8c8c",
  accent: "#2dd4bf",
  interactive: "#5eead4",
  border: "#616161",
  error: "#ff6467",
  warning: "#fbbf24",
  success: "#4ade80",
  info: "#51a2ff",
  diffAdded: "#4ade80",
  diffRemoved: "#ff6467",
  diffContext: "#8c8c8c",
  codeFunction: "#a787f6",
}

export function isDefaultThemeTokens(tokens: ThemeTokensDto): boolean {
  return (
    Object.keys(DEFAULT_THEME_TOKENS) as Array<keyof ThemeTokensDto>
  ).every(
    (key) =>
      tokens[key].trim().toLowerCase() ===
      DEFAULT_THEME_TOKENS[key].toLowerCase(),
  )
}

const LIGHT_COLOR_NAMES = new Set([
  "white",
  "ivory",
  "snow",
  "beige",
  "linen",
  "aliceblue",
  "ghostwhite",
  "whitesmoke",
])

export function isValidColor(raw: string): boolean {
  const trimmed = raw.trim()
  if (trimmed.startsWith("#")) {
    const hex = trimmed.slice(1)
    return (hex.length === 3 || hex.length === 6) && /^[0-9a-fA-F]+$/.test(hex)
  }
  return (
    trimmed.length > 0 && trimmed.length <= 32 && /^[a-zA-Z]+$/.test(trimmed)
  )
}

export function isLightColor(raw: string): boolean {
  const trimmed = raw.trim()
  if (trimmed.startsWith("#")) {
    const hex = trimmed.slice(1)
    let rgb: readonly [number, number, number] | null = null
    if (hex.length === 3 && /^[0-9a-fA-F]{3}$/.test(hex)) {
      rgb = [
        Number.parseInt(hex[0], 16) * 17,
        Number.parseInt(hex[1], 16) * 17,
        Number.parseInt(hex[2], 16) * 17,
      ]
    } else if (hex.length === 6 && /^[0-9a-fA-F]{6}$/.test(hex)) {
      rgb = [
        Number.parseInt(hex.slice(0, 2), 16),
        Number.parseInt(hex.slice(2, 4), 16),
        Number.parseInt(hex.slice(4, 6), 16),
      ]
    }
    if (rgb !== null) {
      const luma = 2126 * rgb[0] + 7152 * rgb[1] + 722 * rgb[2]
      return luma > 128 * 10000
    }
  }
  return LIGHT_COLOR_NAMES.has(trimmed.toLowerCase())
}

export interface ResolvedTheme {
  vars: Record<string, string>
  light: boolean
}

function resolveColor(raw: string, fallback: string): string {
  return isValidColor(raw) ? raw.trim() : fallback
}

export function resolveTheme(tokens: ThemeTokensDto): ResolvedTheme {
  const bg = resolveColor(tokens.background, DEFAULT_THEME_TOKENS.background)
  const accent = resolveColor(tokens.accent, DEFAULT_THEME_TOKENS.accent)
  const warning = resolveColor(tokens.warning, DEFAULT_THEME_TOKENS.warning)
  const light = isLightColor(bg)
  const scheme = light ? "light" : "dark"
  const onAccent = isLightColor(accent) ? "#041A18" : "#FFFFFF"
  const onWarning = isLightColor(warning) ? "#231200" : "#FFFFFF"

  const vars: Record<string, string> = {
    "color-scheme": scheme,
    "--m-bg": bg,
    "--m-surface": resolveColor(tokens.surface, DEFAULT_THEME_TOKENS.surface),
    "--m-surface-high": resolveColor(
      tokens.surfaceHigh,
      DEFAULT_THEME_TOKENS.surfaceHigh,
    ),
    "--m-text": resolveColor(tokens.text, DEFAULT_THEME_TOKENS.text),
    "--m-muted": resolveColor(tokens.muted, DEFAULT_THEME_TOKENS.muted),
    "--m-faint": resolveColor(tokens.faint, DEFAULT_THEME_TOKENS.faint),
    "--m-accent": accent,
    "--m-on-accent": onAccent,
    "--m-interactive": resolveColor(
      tokens.interactive,
      DEFAULT_THEME_TOKENS.interactive,
    ),
    "--m-border": resolveColor(tokens.border, DEFAULT_THEME_TOKENS.border),
    "--m-error": resolveColor(tokens.error, DEFAULT_THEME_TOKENS.error),
    "--m-warning": warning,
    "--m-on-warning": onWarning,
    "--m-success": resolveColor(tokens.success, DEFAULT_THEME_TOKENS.success),
    "--m-info": resolveColor(tokens.info, DEFAULT_THEME_TOKENS.info),
    "--m-diff-added": resolveColor(
      tokens.diffAdded,
      DEFAULT_THEME_TOKENS.diffAdded,
    ),
    "--m-diff-removed": resolveColor(
      tokens.diffRemoved,
      DEFAULT_THEME_TOKENS.diffRemoved,
    ),
    "--m-diff-context": resolveColor(
      tokens.diffContext,
      DEFAULT_THEME_TOKENS.diffContext,
    ),
    "--m-code-function": resolveColor(
      tokens.codeFunction,
      DEFAULT_THEME_TOKENS.codeFunction,
    ),
  }

  return { vars, light }
}
