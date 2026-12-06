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
      ["/hub/board", "/hub/board"],
      ["/hub/team", "/hub/$tab"],
      ["/hub/ops", "/hub/$tab"],
      ["/hub/work/active", "/hub/work/$workTab"],
      ["/hub/work/history", "/hub/work/$workTab"],
      ["/hub/workspace/extensions", "/hub/workspace/$section"],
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

    const work = createRouter({
      routeTree: router.routeTree,
      history: createMemoryHistory({ initialEntries: ["/hub/work/history"] }),
    })
    await work.load()
    expect(work.state.matches.at(-1)?.params).toEqual({ workTab: "history" })

    const workspace = createRouter({
      routeTree: router.routeTree,
      history: createMemoryHistory({
        initialEntries: ["/hub/workspace/extensions"],
      }),
    })
    await workspace.load()
    expect(workspace.state.matches.at(-1)?.params).toEqual({
      section: "extensions",
    })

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
