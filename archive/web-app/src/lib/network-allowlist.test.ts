import { describe, expect, it } from "vitest"
import {
  formatAllowlistEntry,
  normalizeHostAllowlistEntry,
} from "./network-allowlist.ts"

describe("network allowlist helpers", () => {
  it("normalizes hosts, wildcards, ports, and URLs", () => {
    expect(
      normalizeHostAllowlistEntry("https://Graph.Facebook.com/v20.0"),
    ).toEqual({
      display: "graph.facebook.com",
      pattern: "^graph\\.facebook\\.com$",
    })
    expect(normalizeHostAllowlistEntry("*.facebook.com:443")).toEqual({
      display: "*.facebook.com:443",
      pattern: "^(?:[^.]+\\.)+facebook\\.com:443$",
    })
  })

  it("rejects wildcards too broad, local hosts, and IPs", () => {
    expect(normalizeHostAllowlistEntry("*")).toHaveProperty("error")
    expect(normalizeHostAllowlistEntry("*.com")).toHaveProperty("error")
    expect(normalizeHostAllowlistEntry("localhost")).toHaveProperty("error")
    expect(normalizeHostAllowlistEntry("printer.local")).toHaveProperty("error")
    expect(normalizeHostAllowlistEntry("127.0.0.1")).toHaveProperty("error")
  })

  it("formats anchored regex entries back to readable hosts and preserves custom regexes", () => {
    expect(formatAllowlistEntry("^graph\\.facebook\\.com$")).toBe(
      "graph.facebook.com",
    )
    expect(formatAllowlistEntry("^(?:[^.]+\\.)+facebook\\.com:443$")).toBe(
      "*.facebook.com:443",
    )
    expect(formatAllowlistEntry("^api-(dev|prod)\\.example\\.com$")).toBe(
      "^api-(dev|prod)\\.example\\.com$",
    )
  })
})
