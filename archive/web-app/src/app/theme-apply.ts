import type { ThemeTokensDto } from "@/protocol/generated"

import {
  BROWSER_THEME_STORAGE_KEY,
  type BrowserTheme,
  browserThemeFromKey,
  DEFAULT_THEME_TOKENS,
  isDefaultThemeTokens,
  resolveTheme,
} from "@/lib/theme.ts"

const MANAGED_VAR_NAMES = Object.keys(
  resolveTheme(DEFAULT_THEME_TOKENS).vars,
).filter((k) => k.startsWith("--"))

export function readStoredBrowserTheme(): BrowserTheme {
  if (typeof window === "undefined") return "host"
  try {
    const raw = window.localStorage.getItem(BROWSER_THEME_STORAGE_KEY)
    return raw ? browserThemeFromKey(raw) : "host"
  } catch {
    return "host"
  }
}

export function saveBrowserTheme(theme: BrowserTheme): void {
  if (typeof window === "undefined") return
  try {
    window.localStorage.setItem(BROWSER_THEME_STORAGE_KEY, theme)
  } catch {
    // Storage may be disabled in private contexts.
  }
}

export function applyBrowserTheme(
  theme: BrowserTheme,
  hostTokens: ThemeTokensDto | null | undefined,
): void {
  if (typeof document === "undefined") return
  const root = document.documentElement

  for (const name of MANAGED_VAR_NAMES) {
    root.style.removeProperty(name)
  }
  root.style.removeProperty("color-scheme")
  delete root.dataset.themeSource

  if (theme === "host" && hostTokens) {
    if (isDefaultThemeTokens(hostTokens)) {
      root.dataset.theme = "dark"
      root.style.colorScheme = "dark"
      return
    }
    const resolved = resolveTheme(hostTokens)
    root.dataset.theme = resolved.light ? "light" : "dark"
    root.dataset.themeSource = "host"
    for (const [key, value] of Object.entries(resolved.vars)) {
      root.style.setProperty(key, value)
    }
    return
  }

  if (theme === "light") {
    root.dataset.theme = "light"
    root.style.colorScheme = "light"
    return
  }

  if (
    theme === "system" &&
    typeof window !== "undefined" &&
    window.matchMedia
  ) {
    const isLight = window.matchMedia("(prefers-color-scheme: light)").matches
    root.dataset.theme = isLight ? "light" : "dark"
    root.style.colorScheme = isLight ? "light" : "dark"
    return
  }

  root.dataset.theme = "dark"
  root.style.colorScheme = "dark"
}
