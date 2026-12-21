import { describe, expect, it } from "vitest"

import { contextWindowHint, parseContextWindow } from "./context-window.ts"

describe("parseContextWindow", () => {
  it("expands K and M suffixes", () => {
    expect(parseContextWindow("256K")).toEqual({ ok: true, value: 262144 })
    expect(parseContextWindow("256k")).toEqual({ ok: true, value: 262144 })
    expect(parseContextWindow("1M")).toEqual({ ok: true, value: 1048576 })
  })

  it("accepts plain token counts and blank input", () => {
    expect(parseContextWindow("128000")).toEqual({ ok: true, value: 128000 })
    expect(parseContextWindow("  ")).toEqual({ ok: true, value: null })
  })

  it("rejects zero and non-numeric input", () => {
    expect(parseContextWindow("0")).toEqual({ ok: false, reason: "zero" })
    expect(parseContextWindow("abc")).toEqual({
      ok: false,
      reason: "notWholeNumber",
    })
  })
})

describe("contextWindowHint", () => {
  it("shows the resolved token count for a suffix", () => {
    expect(contextWindowHint("256K")).toBe("256K = 262144 tokens")
  })

  it("stays quiet for a plain token count", () => {
    expect(contextWindowHint("262144")).toBeNull()
  })
})
