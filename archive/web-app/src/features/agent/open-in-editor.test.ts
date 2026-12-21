// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { useAgentStore } from "@/state/agent-store.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"

import { openInEditor } from "./use-agent-actions.ts"

beforeEach(() => {
  useAgentStore.getState().reset()
  useWorkbenchStore.getState().reset()
})

afterEach(() => {
  vi.unstubAllGlobals()
})

function stubFetch(impl: () => Promise<Response>) {
  vi.stubGlobal("fetch", vi.fn(impl))
}

describe("openInEditor", () => {
  it("posts the /open command to the host action endpoint", async () => {
    const fetchSpy = vi.fn(
      async () =>
        new Response(JSON.stringify({ text: "Opened src/a.ts:12" }), {
          status: 200,
        }),
    )
    vi.stubGlobal("fetch", fetchSpy)

    const result = await openInEditor("/open src/a.ts:12")

    expect(result).toEqual({ ok: true })
    const [url, init] = fetchSpy.mock.calls[0] as unknown as [
      string,
      RequestInit,
    ]
    expect(url).toBe("/api/actions")
    expect(init.method).toBe("POST")
    expect(JSON.parse(String(init.body))).toEqual({
      command: "/open src/a.ts:12",
    })
  })

  it("reports the host message as a status notice", async () => {
    stubFetch(
      async () =>
        new Response(JSON.stringify({ text: "Opened src/a.ts:12" }), {
          status: 200,
        }),
    )

    await openInEditor("/open src/a.ts:12")

    expect(useAgentStore.getState().agent.statusNotice).toBe(
      "Opened src/a.ts:12",
    )
  })

  it("returns the host message when the editor cannot open", async () => {
    stubFetch(
      async () =>
        new Response(
          JSON.stringify({
            code: "bad_request",
            message: "set EDITOR to open files from the transcript",
          }),
          { status: 400 },
        ),
    )

    const result = await openInEditor("/open src/a.ts:12")

    expect(result.ok).toBe(false)
    if (!result.ok) {
      expect(result.message).toContain("EDITOR")
    }
  })

  it("does not raise a global error banner on failure", async () => {
    stubFetch(
      async () =>
        new Response(JSON.stringify({ code: "internal", message: "boom" }), {
          status: 500,
        }),
    )

    await openInEditor("/open src/a.ts:12")

    expect(useAgentStore.getState().agent.errorBanner).toBeNull()
  })
})
