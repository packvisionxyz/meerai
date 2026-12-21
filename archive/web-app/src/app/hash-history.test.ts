// @vitest-environment jsdom
import { createHashHistory } from "@tanstack/react-router"
import { describe, expect, it } from "vitest"

async function flush(): Promise<void> {
  await Promise.resolve()
  await Promise.resolve()
}

describe("hash history", () => {
  it("keeps every route inside the fragment so the server only serves index.html", async () => {
    window.location.hash = ""
    const history = createHashHistory()

    history.push("/sessions/abc123", undefined)
    await flush()
    expect(window.location.pathname).toBe("/")
    expect(window.location.hash).toBe("#/sessions/abc123")

    history.push("/hub/chat/hs-1", undefined)
    await flush()
    expect(window.location.pathname).toBe("/")
    expect(window.location.hash).toBe("#/hub/chat/hs-1")

    history.push("/hub/ops", undefined)
    await flush()
    expect(window.location.pathname).toBe("/")
    expect(window.location.hash).toBe("#/hub/ops")
  })

  it("reads an existing hash on boot", () => {
    window.location.hash = "#/hub/team"
    const history = createHashHistory()
    expect(history.location.pathname).toBe("/hub/team")
  })
})
