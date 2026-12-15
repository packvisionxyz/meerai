// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type {
  ProvidersResponse,
  WorkspaceCatalogDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { HubWorkspaceView } from "./hub-workspace-view.tsx"

const WORKSPACE: WorkspaceOverviewDto = {
  workspace: "/repo/hub-demo",
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: "medium",
  default_temperature: 0.3,
  orchestrator: null,
  worker_count: 1,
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
    tools_trust: "absent",
    crons_trust: "absent",
    connectors_trust: "absent",
    hub_yml_trust: "absent",
    warnings: [],
  },
}

const CATALOG: WorkspaceCatalogDto = {
  workspace: "/repo/hub-demo",
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: "medium",
  default_temperature: 0.3,
  max_cost_usd: 25,
  cost_window: "daily",
  network_policy: { mode: "allowlist", allowlist: [] },
  dispatch_held: false,
  connectors: [],
  connector_packs: [],
  mcp_servers: [],
  subagents: [],
  tools: [],
  env_vars: [
    {
      key: "API_TOKEN",
      description: "",
      is_secret: true,
      is_set: true,
      updated_at_ms: 1,
    },
    {
      key: "UNSET_KEY",
      description: "",
      is_secret: false,
      is_set: false,
      updated_at_ms: 1,
    },
  ],
  external_dirs: [{ path: "/tmp/shared", permission: "read" }],
  warnings: [],
}

const PROVIDERS: ProvidersResponse = {
  defaultProvider: "anthropic",
  providers: [],
  models: [],
  recentModels: {},
}

describe("HubWorkspaceView", () => {
  let fetchSpy: ReturnType<typeof vi.fn>

  beforeEach(() => {
    fetchSpy = vi.fn(
      async () => new Response(JSON.stringify(CATALOG), { status: 200 }),
    )
    vi.stubGlobal("fetch", fetchSpy)
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it("separates Model defaults and Blueprint rows and renders human-readable budget, network, and dispatch hold state", async () => {
    const onCatalogUpdated = vi.fn()
    const onError = vi.fn()

    const { rerender } = render(
      <HubWorkspaceView
        workspace={WORKSPACE}
        allWorkspaces={[WORKSPACE]}
        catalog={CATALOG}
        providers={PROVIDERS}
        links={[]}
        section="general"
        onCatalogUpdated={onCatalogUpdated}
        onProvidersLoaded={vi.fn()}
        onOpenProviders={vi.fn()}
        onOpenTrust={vi.fn()}
        onRefresh={vi.fn()}
        onError={onError}
      />,
    )

    expect(screen.getByText("Model defaults")).toBeTruthy()
    expect(screen.getByText("Blueprint")).toBeTruthy()
    expect(screen.getByText("Daily")).toBeTruthy()
    expect(screen.getByText("Allowlist only")).toBeTruthy()
    expect(screen.getByText("Active")).toBeTruthy()
    expect(
      screen.getByText("Active. New work dispatches normally."),
    ).toBeTruthy()

    const saveBudgetBtn = screen.getByRole("button", {
      name: "Save budget",
    }) as HTMLButtonElement
    expect(saveBudgetBtn.disabled).toBe(true)

    fireEvent.change(screen.getByPlaceholderText("Unlimited"), {
      target: { value: "50" },
    })
    expect(saveBudgetBtn.disabled).toBe(false)
    fireEvent.click(saveBudgetBtn)

    await waitFor(() => {
      const call = fetchSpy.mock.calls.find(
        ([url]) => url === "/api/hub/workspaces/budget",
      )
      expect(call).toBeTruthy()
      const body = JSON.parse(String(call?.[1]?.body ?? "{}"))
      expect(body).toMatchObject({
        workspace: "/repo/hub-demo",
        max_cost_usd: 50,
        cost_window: "daily",
      })
    })
    expect(await screen.findByText("Budget saved")).toBeTruthy()

    fetchSpy.mockImplementationOnce(
      async () =>
        new Response(JSON.stringify({ error: "network blocked" }), {
          status: 400,
        }),
    )
    fireEvent.click(screen.getByRole("combobox", { name: "Network policy" }))
    const allowAllOpt = await screen.findByRole("option", {
      name: "Allow all outbound",
    })
    fireEvent.pointerDown(allowAllOpt)
    fireEvent.click(allowAllOpt)

    await waitFor(() => {
      expect(onError).toHaveBeenCalled()
    })
    expect(
      screen.getByRole("combobox", { name: "Network policy" }).textContent,
    ).toContain("Allowlist only")

    rerender(
      <HubWorkspaceView
        workspace={WORKSPACE}
        allWorkspaces={[WORKSPACE]}
        catalog={{ ...CATALOG, dispatch_held: true }}
        providers={PROVIDERS}
        links={[]}
        section="general"
        onCatalogUpdated={onCatalogUpdated}
        onProvidersLoaded={vi.fn()}
        onOpenProviders={vi.fn()}
        onOpenTrust={vi.fn()}
        onRefresh={vi.fn()}
        onError={onError}
      />,
    )
    expect(screen.getByText("Held")).toBeTruthy()
  })

  it("shows Set/Unset badges, Read/Edit badges, and surfaces env save errors in Access", async () => {
    const onError = vi.fn()
    fetchSpy.mockImplementation(
      async () =>
        new Response(JSON.stringify({ error: "invalid env key" }), {
          status: 400,
        }),
    )

    render(
      <HubWorkspaceView
        workspace={WORKSPACE}
        allWorkspaces={[WORKSPACE]}
        catalog={CATALOG}
        providers={PROVIDERS}
        links={[]}
        section="access"
        onCatalogUpdated={vi.fn()}
        onProvidersLoaded={vi.fn()}
        onOpenProviders={vi.fn()}
        onOpenTrust={vi.fn()}
        onRefresh={vi.fn()}
        onError={onError}
      />,
    )

    expect(screen.getByText("Set")).toBeTruthy()
    expect(screen.getByText("Unset")).toBeTruthy()
    expect(screen.getAllByText("Read").length).toBeGreaterThanOrEqual(2)
    expect(
      screen.getByText("Register another workspace to create a link."),
    ).toBeTruthy()

    fireEvent.change(screen.getByLabelText("Environment variable key"), {
      target: { value: "BAD_KEY" },
    })
    fireEvent.change(screen.getByLabelText("Environment variable value"), {
      target: { value: "secret123" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Save" }))

    await waitFor(() => {
      expect(onError).toHaveBeenCalled()
    })
  })

  it("defaults null network_policy to deny and saves normalized allowlist host updates", async () => {
    const onCatalogUpdated = vi.fn()
    render(
      <HubWorkspaceView
        workspace={WORKSPACE}
        allWorkspaces={[WORKSPACE]}
        catalog={{ ...CATALOG, network_policy: null }}
        providers={PROVIDERS}
        links={[]}
        section="general"
        onCatalogUpdated={onCatalogUpdated}
        onProvidersLoaded={vi.fn()}
        onOpenProviders={vi.fn()}
        onOpenTrust={vi.fn()}
        onRefresh={vi.fn()}
        onError={vi.fn()}
      />,
    )

    expect(
      screen.getByRole("combobox", { name: "Network policy" }).textContent,
    ).toContain("Disabled (no outbound)")

    fireEvent.click(screen.getByRole("combobox", { name: "Network policy" }))
    const allowlistOpt = await screen.findByRole("option", {
      name: "Allowlist only",
    })
    fireEvent.pointerDown(allowlistOpt)
    fireEvent.click(allowlistOpt)

    await waitFor(() => {
      expect(
        fetchSpy.mock.calls.find(
          ([url]) => url === "/api/hub/workspaces/network",
        ),
      ).toBeTruthy()
    })

    fireEvent.change(screen.getByLabelText("Allowlist host"), {
      target: { value: "graph.facebook.com" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Add host" }))

    await waitFor(() => {
      const calls = fetchSpy.mock.calls.filter(
        ([url]) => url === "/api/hub/workspaces/network",
      )
      const lastBody = JSON.parse(
        String(calls[calls.length - 1]?.[1]?.body ?? "{}"),
      )
      expect(lastBody).toMatchObject({
        workspace: "/repo/hub-demo",
        network_policy: {
          mode: "allowlist",
          allowlist: ["^graph\\.facebook\\.com$"],
        },
      })
    })
  })
})
