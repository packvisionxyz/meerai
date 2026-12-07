import { describe, expect, it } from "vitest"

import {
  BROWSER_THEME_OPTIONS,
  browserThemeFromKey,
  DEFAULT_THEME_TOKENS,
  isLightColor,
  isValidColor,
  resolveTheme,
} from "./theme"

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
