import { describe, expect, it } from "vitest"

import {
  BROWSER_THEME_OPTIONS,
  browserThemeFromKey,
  DEFAULT_THEME_TOKENS,
  isLightColor,
  isValidColor,
  resolveTheme,
} from "./theme"
import type { ThemeTokensDto } from "@/protocol/generated"

describe("theme", () => {
  it("resolves contrast foregrounds for light and dark accents", () => {
    const dark = resolveTheme(DEFAULT_THEME_TOKENS)
    expect(dark.light).toBe(false)
    expect(dark.vars["color-scheme"]).toBe("dark")
    expect(dark.vars["--m-on-accent"]).toBe("#04201d")

    const light = resolveTheme({
      ...DEFAULT_THEME_TOKENS,
      background: "#fafbfc",
      accent: "#0f766e",
    })
    expect(light.light).toBe(true)
    expect(light.vars["color-scheme"]).toBe("light")
    expect(light.vars["--m-on-accent"]).toBe("#ffffff")
  })

  it("round-trips known browser theme keys and defaults unknown to host", () => {
    for (const [variant] of BROWSER_THEME_OPTIONS) {
      expect(browserThemeFromKey(variant)).toBe(variant)
    }
    expect(browserThemeFromKey("unknown")).toBe("host")
  })

  it("validates 3-digit hex, named colors, and rejects invalid inputs", () => {
    expect(isValidColor("#fff")).toBe(true)
    expect(isValidColor("  #0aB  ")).toBe(true)
    expect(isValidColor("SlateGray")).toBe(true)
    expect(isValidColor("red;}")).toBe(false)
    expect(isValidColor("#12345")).toBe(false)
    expect(isValidColor("a".repeat(33))).toBe(false)

    const fallback = resolveTheme({
      ...DEFAULT_THEME_TOKENS,
      background: "red;}",
      surface: "#12345",
      accent: "a".repeat(33),
    })
    expect(fallback.vars["--m-bg"]).toBe(DEFAULT_THEME_TOKENS.background)
    expect(fallback.vars["--m-surface"]).toBe(DEFAULT_THEME_TOKENS.surface)
    expect(fallback.vars["--m-accent"]).toBe(DEFAULT_THEME_TOKENS.accent)
  })

  it("keeps text and border tokens above WCAG AA contrast", () => {
    const relativeLuminance = (hex: string): number => {
      const raw = hex.replace("#", "")
      const channels = [0, 2, 4].map((i) => {
        const value = Number.parseInt(raw.slice(i, i + 2), 16) / 255
        return value <= 0.04045
          ? value / 12.92
          : ((value + 0.055) / 1.055) ** 2.4
      })
      return 0.2126 * channels[0]! + 0.7152 * channels[1]! + 0.0722 * channels[2]!
    }
    const contrast = (a: string, b: string): number => {
      const [hi, lo] = [relativeLuminance(a), relativeLuminance(b)].sort(
        (x, y) => y - x,
      )
      return (hi! + 0.05) / (lo! + 0.05)
    }

    const themes: ReadonlyArray<readonly [string, ThemeTokensDto]> = [
      ["dark", DEFAULT_THEME_TOKENS],
      [
        "light",
        {
          ...DEFAULT_THEME_TOKENS,
          background: "#f5f5f5",
          surface: "#fbfbfb",
          surfaceHigh: "#e9e9e9",
          text: "#1a1a1a",
          muted: "#5a5a5a",
          faint: "#636363",
          accent: "#2e2e2e",
          interactive: "#4a4a4a",
          border: "#8a8a8a",
        },
      ],
    ]

    for (const [name, tokens] of themes) {
      for (const surface of [tokens.background, tokens.surface, tokens.surfaceHigh]) {
        expect(
          contrast(tokens.faint, surface),
          `${name}: faint on ${surface}`,
        ).toBeGreaterThanOrEqual(4.5)
        expect(
          contrast(tokens.muted, surface),
          `${name}: muted on ${surface}`,
        ).toBeGreaterThanOrEqual(4.5)
        expect(
          contrast(tokens.text, surface),
          `${name}: text on ${surface}`,
        ).toBeGreaterThanOrEqual(7)
      }
      expect(
        contrast(tokens.border, tokens.background),
        `${name}: border on background`,
      ).toBeGreaterThanOrEqual(3)
    }
  })

  it("detects 3-digit hex and light color names", () => {
    expect(isLightColor("#fff")).toBe(true)
    expect(isLightColor("#111")).toBe(false)
    for (const name of [
      "white",
      "Ivory",
      "snow",
      "beige",
      "linen",
      "aliceblue",
      "ghostwhite",
      "whitesmoke",
    ]) {
      expect(isLightColor(name)).toBe(true)
    }
    expect(isLightColor("black")).toBe(false)
  })
})
