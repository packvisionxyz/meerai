// @vitest-environment jsdom
import {
  createMemoryHistory,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router"
import { act, cleanup, render, waitFor } from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { useAgentStore } from "@/state/agent-store.ts"
import { useHubStore } from "@/state/hub-store.ts"

import { router } from "./router.tsx"

vi.mock("@/features/agent/agent-workbench.tsx", () => ({
  AgentWorkbench: () => <div data-testid="agent-workbench" />,
}))
vi.mock("@/features/hub/hub-shell.tsx", () => ({
  HubShell: () => <div data-testid="hub-shell" />,
}))
vi.mock("./app-shell.tsx", async () => {
  const { Outlet } = await import("@tanstack/react-router")
  return { AppShell: () => <Outlet /> }
})

const apiMocks = vi.hoisted(() => ({
  openSession: vi.fn(async () => ({})),
  activateSession: vi.fn(async () => ({})),
}))
vi.mock("@/transport/agent-api.ts", async () => {
  const actual = await vi.importActual<
    typeof import("@/transport/agent-api.ts")
  >("@/transport/agent-api.ts")
  return {
    ...actual,
    openSession: apiMocks.openSession,
    activateSession: apiMocks.activateSession,
  }
})

beforeEach(() => {
  useAgentStore.getState().reset()
  useHubStore.getState().reset()
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => new Response(JSON.stringify({}), { status: 200 })),
  )
  vi.stubGlobal(
    "EventSource",
    class {
      close() {}
      addEventListener() {}
    },
  )
  vi.stubGlobal(
    "matchMedia",
    vi.fn(() => ({
      matches: false,
      media: "",
      addEventListener() {},
      removeEventListener() {},
      addListener() {},
      removeListener() {},
      dispatchEvent: () => false,
    })),
  )
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

async function mountAt(path: string) {
  const probe = createRouter({
    routeTree: router.routeTree,
    history: createMemoryHistory({ initialEntries: [path] }),
  })
  await probe.load()
  render(<RouterProvider router={probe} />)
  return probe
}

function session(id: string) {
  return {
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
  }
}

describe("route to store sync", () => {
  it("selects the agent session named in the URL", async () => {
    useAgentStore.getState().dispatch({
      type: "applySnapshot",
      snapshot: {
        sessions: [session("sess-a"), session("sess-b")],
        activeSessionId: "sess-a",
        hostInfo: null,
        fileChanges: [],
        eventId: 1,
      } as never,
    })

    await mountAt("/sessions/sess-b")

    await waitFor(() => {
      expect(useAgentStore.getState().agent.activeSessionId).toBe("sess-b")
    })
  })

  it("keeps the URL-selected session when snapshot arrives after mount", async () => {
    const probe = await mountAt("/sessions/sess-b")

    act(() => {
      useAgentStore.getState().dispatch({
        type: "applySnapshot",
        snapshot: {
          sessions: [session("sess-a"), session("sess-b")],
          activeSessionId: "sess-a",
          hostInfo: null,
          fileChanges: [],
          eventId: 1,
        } as never,
      })
    })

    await waitFor(() => {
      expect(useAgentStore.getState().agent.activeSessionId).toBe("sess-b")
    })
    expect(probe.state.location.pathname).toBe("/sessions/sess-b")
  })

  it("opens a URL session that the host has not opened yet", async () => {
    const probe = await mountAt("/sessions/ses-bdd34698")

    act(() => {
      useAgentStore.getState().dispatch({
        type: "applySnapshot",
        snapshot: {
          sessions: [session("sess-a")],
          activeSessionId: "sess-a",
          hostInfo: null,
          fileChanges: [],
          eventId: 1,
        } as never,
      })
    })

    await waitFor(() => {
      expect(apiMocks.openSession).toHaveBeenCalledWith("ses-bdd34698")
    })
    expect(probe.state.location.pathname).toBe("/sessions/ses-bdd34698")
  })

  it("sets the hub tab named in the URL", async () => {
    await mountAt("/hub/ops")

    await waitFor(() => {
      expect(useHubStore.getState().hub.activeTab).toBe("ops")
    })
  })

  it("opens the hub chat session named in the URL", async () => {
    await mountAt("/hub/chat/hs-77")

    await waitFor(() => {
      expect(useHubStore.getState().hub.activeChatSessionId).toBe("hs-77")
    })
  })

  it("restores hub board mode from /hub/board and updates URL on toggle", async () => {
    const probe = await mountAt("/hub/board")

    await waitFor(() => {
      expect(useHubStore.getState().hub.displayMode).toBe("board")
    })

    act(() => {
      useHubStore
        .getState()
        .dispatch({ type: "setDisplayMode", mode: "classic" })
    })

    await waitFor(() => {
      expect(probe.state.location.pathname).toBe("/hub/chat")
    })
  })

  it("restores and updates hub work sub-tabs in the URL", async () => {
    const probe = await mountAt("/hub/work/history")

    await waitFor(() => {
      expect(useHubStore.getState().hub.activeTab).toBe("work")
      expect(useHubStore.getState().hub.workTab).toBe("history")
    })

    act(() => {
      useHubStore.getState().dispatch({ type: "setWorkTab", tab: "active" })
    })

    await waitFor(() => {
      expect(probe.state.location.pathname).toBe("/hub/work/active")
    })
  })

  it("restores and updates hub workspace sections in the URL", async () => {
    const probe = await mountAt("/hub/workspace/extensions")

    await waitFor(() => {
      expect(useHubStore.getState().hub.activeTab).toBe("workspace")
      expect(useHubStore.getState().hub.workspaceSection).toBe("extensions")
    })

    act(() => {
      useHubStore
        .getState()
        .dispatch({ type: "setWorkspaceSection", section: "access" })
    })

    await waitFor(() => {
      expect(probe.state.location.pathname).toBe("/hub/workspace/access")
    })

    act(() => {
      useHubStore
        .getState()
        .dispatch({ type: "setWorkspaceSection", section: "brain" })
    })

    await waitFor(() => {
      expect(probe.state.location.pathname).toBe("/hub/workspace/brain")
    })

    const brainProbe = await mountAt("/hub/workspace/brain")
    await waitFor(() => {
      expect(useHubStore.getState().hub.activeTab).toBe("workspace")
      expect(useHubStore.getState().hub.workspaceSection).toBe("brain")
    })
    expect(brainProbe.state.location.pathname).toBe("/hub/workspace/brain")
  })

  it("opens the attention panel from /hub/attention", async () => {
    await mountAt("/hub/attention")

    await waitFor(() => {
      expect(useHubStore.getState().hub.attentionOpen).toBe(true)
      expect(useHubStore.getState().hub.attentionFilter).toBeNull()
    })
  })

  it("restores and updates the attention filter in the URL", async () => {
    const probe = await mountAt("/hub/attention/approval")

    await waitFor(() => {
      expect(useHubStore.getState().hub.attentionOpen).toBe(true)
      expect(useHubStore.getState().hub.attentionFilter).toBe("approval")
    })

    act(() => {
      useHubStore
        .getState()
        .dispatch({ type: "setAttentionFilter", filter: "permission" })
    })

    await waitFor(() => {
      expect(probe.state.location.pathname).toBe("/hub/attention/permission")
    })
  })

  it("drops the attention URL when the panel closes", async () => {
    const probe = await mountAt("/hub/attention/env")

    await waitFor(() => {
      expect(useHubStore.getState().hub.attentionOpen).toBe(true)
    })

    act(() => {
      useHubStore.getState().dispatch({ type: "toggleAttention", open: false })
    })

    await waitFor(() => {
      expect(useHubStore.getState().hub.attentionOpen).toBe(false)
      expect(probe.state.location.pathname.startsWith("/hub/attention")).toBe(
        false,
      )
    })
  })

  it("treats an unknown attention kind as the unfiltered panel", async () => {
    await mountAt("/hub/attention/nonsense")

    await waitFor(() => {
      expect(useHubStore.getState().hub.attentionOpen).toBe(true)
      expect(useHubStore.getState().hub.attentionFilter).toBeNull()
    })
  })

  it("switches hub chat sessions sequentially without snapping back to stale URLs", async () => {
    const probe = await mountAt("/hub/chat/hs-1")

    await waitFor(() => {
      expect(useHubStore.getState().hub.activeChatSessionId).toBe("hs-1")
    })

    act(() => {
      useHubStore.getState().dispatch({
        type: "openChatSession",
        sessionId: "hs-2",
        agentId: "orch-1",
      })
      useHubStore.getState().dispatch({
        type: "openChatSession",
        sessionId: "hs-3",
        agentId: "orch-1",
      })
    })

    await waitFor(() => {
      expect(useHubStore.getState().hub.activeChatSessionId).toBe("hs-3")
      expect(probe.state.location.pathname).toBe("/hub/chat/hs-3")
    })

    act(() => {
      useHubStore
        .getState()
        .dispatch({ type: "startNewChatThread", agentId: "orch-1" })
    })

    await waitFor(() => {
      expect(useHubStore.getState().hub.activeChatSessionId).toBeNull()
      expect(probe.state.location.pathname).toBe("/hub/chat")
    })
  })
})
