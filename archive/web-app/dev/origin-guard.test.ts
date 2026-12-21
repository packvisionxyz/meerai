import { describe, expect, it } from "vitest"

import { decideOrigin, devOrigins, parseBackendUrl } from "./origin-guard.ts"

describe("originGuard", () => {
  const allowed = devOrigins(5173)
  const backendOrigin = "http://127.0.0.1:28860"

  it("passes requests without an Origin header", () => {
    expect(decideOrigin(undefined, allowed, backendOrigin)).toEqual({
      kind: "pass",
    })
    expect(decideOrigin("", allowed, backendOrigin)).toEqual({ kind: "pass" })
  })

  it("rewrites both loopback dev origins to backend origin", () => {
    expect(
      decideOrigin("http://127.0.0.1:5173", allowed, backendOrigin),
    ).toEqual({
      kind: "rewrite",
      origin: backendOrigin,
    })
    expect(
      decideOrigin("http://localhost:5173", allowed, backendOrigin),
    ).toEqual({
      kind: "rewrite",
      origin: backendOrigin,
    })
  })

  it("rejects foreign, null, https, and wrong-port origins", () => {
    for (const bad of [
      "https://127.0.0.1:5173",
      "http://127.0.0.1:3000",
      "http://localhost:5174",
      "http://example.com",
      "null",
    ]) {
      expect(decideOrigin(bad, allowed, backendOrigin)).toEqual({
        kind: "reject",
      })
    }
  })

  it("accepts loopback http backend URLs with an explicit port", () => {
    expect(parseBackendUrl("http://127.0.0.1:28860").origin).toBe(
      "http://127.0.0.1:28860",
    )
    expect(parseBackendUrl("http://localhost:3000").origin).toBe(
      "http://localhost:3000",
    )
  })

  it("rejects non-loopback, non-http, or portless backend URLs", () => {
    for (const bad of [
      "https://127.0.0.1:28860",
      "http://0.0.0.0:28860",
      "http://192.168.1.5:28860",
      "http://example.com:28860",
      "http://127.0.0.1",
      "http://localhost",
      "not-a-url",
    ]) {
      expect(() => parseBackendUrl(bad)).toThrow()
    }
  })
})
