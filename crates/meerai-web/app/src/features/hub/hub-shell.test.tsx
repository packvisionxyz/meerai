// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { createInitialHubState } from "@/state/hub-reducer.ts"
import { useHubStore } from "@/state/hub-store.ts"

import { HubShell } from "./hub-shell.tsx"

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
  return []
}

beforeEach(() => {
  useHubStore.getState().reset()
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
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})

function seed() {
  useHubStore.setState({
    hub: {
      ...createInitialHubState(),
      workspaces: [WORKSPACE] as never,
      selectedWorkspace: WORKSPACE.workspace,
    },
  })
}

describe("HubShell", () => {
  it("renders the classic views as a radiogroup and switches tab", () => {
    seed()
    render(<HubShell />)

    expect(screen.getByRole("radiogroup", { name: "Hub views" })).toBeTruthy()

    fireEvent.click(screen.getByRole("radio", { name: "Team" }))
    expect(useHubStore.getState().hub.activeTab).toBe("team")
  })

  it("renders the display mode switch as a radiogroup", () => {
    seed()
    render(<HubShell />)

    expect(
      screen.getByRole("radiogroup", { name: "Hub display mode" }),
    ).toBeTruthy()

    const classic = screen.getByRole("radio", { name: "Classic" })
    const board = screen.getByRole("radio", { name: "Board" })
    expect(classic.getAttribute("aria-checked")).toBe("true")
    expect(board.getAttribute("aria-checked")).toBe("false")
  })

  it("shows the empty workspace state when nothing is registered", () => {
    render(<HubShell />)
    expect(screen.getByText("Select or create a Hub workspace")).toBeTruthy()
  })
})
