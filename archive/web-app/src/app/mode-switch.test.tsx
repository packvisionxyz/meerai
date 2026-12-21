// @vitest-environment jsdom
import {
  createHashHistory,
  createRouter,
  RouterProvider,
} from "@tanstack/react-router"
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { useAgentStore } from "@/state/agent-store.ts"
import { useHubStore } from "@/state/hub-store.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"

import { router } from "./router.tsx"

const WORKSPACE = {
  workspace: "/repo/hub-demo",
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: null,
  default_temperature: null,
  orchestrator: null,
  worker_count: 0,
  running_runs: 0,
  failed_runs: 0,
  discovery: {
    workspace: "/repo/hub-demo",
    has_agents_md: false,
    has_instructions_md: false,
    has_settings_yml: false,
    has_config_jsonc: false,
    agent_definitions: [],
    skills: [],
    mcp_trust: "absent",
    hooks_trust: "absent",
    warnings: [],
  },
}

function bodyFor(url: string): unknown {
  if (url.includes("/api/hub/workspaces/catalog")) {
    return {
      workspace: "/repo/hub-demo",
      agents: [],
      skills: [],
      mcp_servers: [],
      tools: [],
      subagents: [],
      external_dirs: [],
      env: [],
      links: [],
      warnings: [],
    }
  }
  if (url.includes("/api/hub/workspaces")) return [WORKSPACE]
  if (url.includes("/api/hub/status")) return { workspace_count: 1 }
  if (url.includes("/api/hub/activity")) return []
  if (url.includes("/api/hub/threads")) return { threads: [] }
  if (url.includes("/providers")) return { providers: [] }
  if (url.includes("/api/sessions/history")) return { sessions: [] }
  if (url.includes("/api/workspace/files")) return { files: [], dirs: [] }
  if (url.includes("/api/workspace/changes")) return []
  return []
}

beforeEach(() => {
  useAgentStore.getState().reset()
  useHubStore.getState().reset()
  useWorkbenchStore.getState().reset()
  window.location.hash = ""
  vi.stubGlobal(
    "fetch",
    vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : String(input)
      return new Response(JSON.stringify(bodyFor(url)), { status: 200 })
    }),
  )
  vi.stubGlobal(
    "EventSource",
    class {
      close() {}
      addEventListener() {}
    },
  )
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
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

function mountHash() {
  const probe = createRouter({
    routeTree: router.routeTree,
    history: createHashHistory(),
  })
  render(<RouterProvider router={probe} />)
  return probe
}

describe("Agent/Hub mode switch with hash history", () => {
  it("stays on /hub after clicking Hub", async () => {
    const probe = mountHash()

    const hubTab = await screen.findByRole("radio", { name: "Hub" })
    fireEvent.click(hubTab)

    await waitFor(() => {
      expect(probe.state.location.pathname).toContain("/hub")
    })

    await new Promise((r) => setTimeout(r, 400))

    expect(probe.state.location.pathname).toContain("/hub")
    expect(
      screen.getByRole("radiogroup", { name: "Hub display mode" }),
    ).toBeTruthy()
  })

  it("stays on /hub when an agent session is active", async () => {
    useAgentStore.setState({
      agent: {
        ...useAgentStore.getState().agent,
        activeSessionId: "ses-active",
        sessions: [
          {
            id: "ses-active",
            title: "Active",
            status: "idle",
            model: "m",
            provider: "p",
            transient: false,
            turnStartedAtMs: 0,
            userShellRunning: false,
            backend: { type: "native" },
          } as never,
        ],
      },
    })

    const probe = mountHash()

    const hubTab = await screen.findByRole("radio", { name: "Hub" })
    fireEvent.click(hubTab)

    await new Promise((r) => setTimeout(r, 400))

    expect(probe.state.location.pathname).toContain("/hub")
  })

  it("returns to the active session when switching back to Agent", async () => {
    useAgentStore.setState({
      agent: {
        ...useAgentStore.getState().agent,
        activeSessionId: "ses-active",
        sessions: [
          {
            id: "ses-active",
            title: "Active",
            status: "idle",
            model: "m",
            provider: "p",
            transient: false,
            turnStartedAtMs: 0,
            userShellRunning: false,
            backend: { type: "native" },
          } as never,
        ],
      },
    })

    const probe = mountHash()

    fireEvent.click(await screen.findByRole("radio", { name: "Hub" }))
    await waitFor(() => {
      expect(probe.state.location.pathname).toContain("/hub")
    })

    fireEvent.click(screen.getByRole("radio", { name: "Agent" }))

    await waitFor(() => {
      expect(probe.state.location.pathname).toBe("/sessions/ses-active")
    })
  })

  it("toggles the Diagnose overlay from the bottom bar in Agent and Hub without opening the sidebar", async () => {
    mountHash()

    const agentButton = await screen.findByRole("button", {
      name: "Session diagnostics",
    })
    expect(agentButton.getAttribute("aria-expanded")).toBe("false")
    expect(useWorkbenchStore.getState().wb.inspectorOpen).toBe(false)

    fireEvent.click(agentButton)
    expect(useWorkbenchStore.getState().wb.diagnoseOpen).toBe(true)
    expect(useWorkbenchStore.getState().wb.inspectorOpen).toBe(false)
    expect(screen.getByRole("dialog", { name: "Session diagnostics" })).toBeTruthy()

    fireEvent.click(screen.getByRole("radio", { name: "Hub" }))
    await waitFor(() => {
      expect(useHubStore.getState().hub.diagnoseOpen).toBe(false)
    })
    useHubStore.getState().dispatch({ type: "toggleInspector", open: false })
    expect(screen.queryByRole("dialog", { name: "Session diagnostics" })).toBeNull()

    const hubButton = screen.getByRole("button", {
      name: "Session diagnostics",
    })
    fireEvent.click(hubButton)
    expect(useHubStore.getState().hub.diagnoseOpen).toBe(true)
    expect(useHubStore.getState().hub.inspectorOpen).toBe(false)
    expect(screen.getByRole("dialog", { name: "Session diagnostics" })).toBeTruthy()
    expect(
      screen.getByText("Select or start a thread to inspect diagnostics."),
    ).toBeTruthy()
  })
})
