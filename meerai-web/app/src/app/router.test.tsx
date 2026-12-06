// @vitest-environment jsdom
import { createMemoryHistory, createRouter } from "@tanstack/react-router"
import { describe, expect, it } from "vitest"

import { router } from "./router.tsx"

describe("router", () => {
  it("resolves the agent, session, and hub routes", async () => {
    const cases: ReadonlyArray<readonly [string, string]> = [
      ["/", "/"],
      ["/sessions/abc123", "/sessions/$sessionId"],
      ["/hub", "/hub"],
      ["/hub/team", "/hub/$tab"],
      ["/hub/ops", "/hub/$tab"],
      ["/hub/chat/hs-1", "/hub/chat/$sessionId"],
    ]

    for (const [path, expectedId] of cases) {
      const probe = createRouter({
        routeTree: router.routeTree,
        history: createMemoryHistory({ initialEntries: [path] }),
      })
      await probe.load()
      expect(probe.state.matches.at(-1)?.routeId).toBe(expectedId)
    }
  })

  it("parses route params", async () => {
    const probe = createRouter({
      routeTree: router.routeTree,
      history: createMemoryHistory({ initialEntries: ["/hub/chat/hs-42"] }),
    })
    await probe.load()
    expect(probe.state.matches.at(-1)?.params).toEqual({ sessionId: "hs-42" })

    const session = createRouter({
      routeTree: router.routeTree,
      history: createMemoryHistory({ initialEntries: ["/sessions/sess-9"] }),
    })
    await session.load()
    expect(session.state.matches.at(-1)?.params).toEqual({
      sessionId: "sess-9",
    })
  })
})
