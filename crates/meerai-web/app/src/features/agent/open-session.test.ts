// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest"

import { useAgentStore } from "@/state/agent-store.ts"

import { closeSessionTab, openAndSelectSession } from "./use-agent-actions.ts"

const closeSession = vi.fn()
const openSession = vi.fn()
const activateSession = vi.fn()

vi.mock("@/transport/agent-api.ts", () => ({
  closeSession: (...args: unknown[]) => closeSession(...args),
  openSession: (...args: unknown[]) => openSession(...args),
  activateSession: (...args: unknown[]) => activateSession(...args),
  fetchSessionsHistory: async () => ({ sessions: [] }),
  fetchWorkspaceFiles: async () => ({ files: [] }),
}))

beforeEach(() => {
  closeSession.mockReset()
  openSession.mockReset()
  activateSession.mockReset()
  openSession.mockResolvedValue({})
  activateSession.mockResolvedValue({})
  useAgentStore.getState().reset()
})

function seedOpen(ids: string[], hidden: string[] = []) {
  useAgentStore.getState().dispatch({
    type: "applySnapshot",
    snapshot: {
      sessions: ids.map((id) => ({
        id,
        title: id,
        backend: { type: "native" },
        provider: "anthropic",
        model: "m",
        approvalMode: "ask",
        status: "idle",
        activeTurnId: null,
        activeTool: null,
        turnStartedAtMs: null,
        userShellRunning: false,
        effort: "medium",
        temperature: null,
        transient: false,
        shellRuns: [],
      })),
      activeSessionId: ids[0] ?? null,
      hostInfo: null,
      fileChanges: [],
      eventId: 1,
    } as never,
  })
  for (const id of hidden) {
    useAgentStore.getState().dispatch({ type: "hideSessionTab", sessionId: id })
  }
}

describe("openAndSelectSession", () => {
  it("does not re-open a session that is already open", async () => {
    seedOpen(["ses-a", "ses-b"])

    await openAndSelectSession("ses-b")

    expect(openSession).not.toHaveBeenCalled()
    expect(activateSession).toHaveBeenCalledWith("ses-b")
    expect(useAgentStore.getState().agent.activeSessionId).toBe("ses-b")
  })

  it("opens a session that is not open yet", async () => {
    seedOpen(["ses-a"])

    await openAndSelectSession("ses-new")

    expect(openSession).toHaveBeenCalledWith("ses-new")
    expect(activateSession).toHaveBeenCalledWith("ses-new")
  })

  it("detaches the tab without closing a running session and reselects it", async () => {
    seedOpen(["ses-a", "ses-b"])
    useAgentStore.getState().dispatch({
      type: "applyViewEvent",
      event: {
        type: "turnStarted",
        data: { sessionId: "ses-a", turnId: "turn-1", model: "m" },
      },
    })

    await closeSessionTab("ses-a")

    expect(closeSession).not.toHaveBeenCalled()
    expect(useAgentStore.getState().agent.hiddenSessionIds["ses-a"]).toBe(true)
    expect(useAgentStore.getState().agent.activeSessionId).toBe("ses-b")
    expect(useAgentStore.getState().agent.sessions[0]?.status).toBe("running")

    await openAndSelectSession("ses-a")

    expect(openSession).not.toHaveBeenCalled()
    expect(activateSession).toHaveBeenCalledWith("ses-a")
    expect(
      useAgentStore.getState().agent.hiddenSessionIds["ses-a"],
    ).toBeUndefined()
    expect(useAgentStore.getState().agent.activeSessionId).toBe("ses-a")
  })

  it("surfaces a clear message when another process holds the session", async () => {
    seedOpen(["ses-a"])
    const { HttpApiError } = await import("@/transport/http.ts")
    openSession.mockRejectedValue(
      new HttpApiError(
        409,
        "failed to open session: session ses-x is already open (held by pid=21038)",
        "conflictStale",
      ),
    )

    await openAndSelectSession("ses-x")

    const banner = useAgentStore.getState().agent.errorBanner
    expect(banner).toContain("open in another process")
    expect(useAgentStore.getState().agent.activeSessionId).toBe("ses-a")
  })
})
