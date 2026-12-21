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
} from "@/protocol/generated"

import { WorkspaceModelsSection } from "./workspace-models-section.tsx"

const CATALOG: WorkspaceCatalogDto = {
  workspace: "/repo/hub-demo",
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: "medium",
  default_temperature: 0.3,
  cost_window: "daily",
  dispatch_held: false,
  connectors: [],
  connector_packs: [],
  mcp_servers: [],
  subagents: [],
  tools: [],
  env_vars: [],
  external_dirs: [],
  warnings: [],
}

const PROVIDERS: ProvidersResponse = {
  defaultProvider: "anthropic",
  providers: [
    {
      id: "anthropic",
      displayName: "Anthropic",
      adapter: "anthropic",
      authKind: "apiKey",
      configured: true,
      statusBadge: "saved",
      envVars: [],
      isCustom: false,
    },
    {
      id: "openai",
      displayName: "OpenAI",
      adapter: "openai",
      authKind: "apiKey",
      configured: true,
      statusBadge: "saved",
      envVars: [],
      isCustom: false,
    },
  ],
  models: [
    {
      id: "claude-sonnet-4",
      provider: "anthropic",
      displayName: "Claude Sonnet 4",
      supportsReasoning: true,
      supportsVision: true,
      supportsTools: true,
      isCustom: false,
    },
    {
      id: "gpt-5",
      provider: "openai",
      displayName: "GPT-5",
      supportsReasoning: true,
      supportsVision: false,
      supportsTools: true,
      isCustom: false,
    },
  ],
  recentModels: {},
}

describe("WorkspaceModelsSection", () => {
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

  it("renders provider, model, effort, and temperature controls from the catalog", () => {
    render(
      <WorkspaceModelsSection
        workspace="/repo/hub-demo"
        catalog={CATALOG}
        providers={PROVIDERS}
        onProvidersLoaded={vi.fn()}
        onCatalogUpdated={vi.fn()}
        onOpenProviders={vi.fn()}
        onError={vi.fn()}
      />,
    )

    expect(screen.getByLabelText("Default provider")).toBeTruthy()
    expect(screen.getByLabelText("Default model")).toBeTruthy()
    expect(screen.getByLabelText("Default reasoning effort")).toBeTruthy()
    expect(
      (screen.getByLabelText("Default temperature") as HTMLInputElement).value,
    ).toBe("0.3")
    expect(screen.getByText("Anthropic (saved)")).toBeTruthy()
    expect(screen.getByText("claude-sonnet-4")).toBeTruthy()
    expect(screen.getByText("medium")).toBeTruthy()
    expect(
      screen.queryByRole("switch", { name: /apply/i }),
    ).toBeNull()
    expect(
      (screen.getByRole("button", { name: "Save defaults" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true)
  })

  it("saves provider, model, effort, and temperature without touching agents and resets drafts", async () => {
    const onCatalogUpdated = vi.fn()
    const onError = vi.fn()

    render(
      <WorkspaceModelsSection
        workspace="/repo/hub-demo"
        catalog={CATALOG}
        providers={PROVIDERS}
        onProvidersLoaded={vi.fn()}
        onCatalogUpdated={onCatalogUpdated}
        onOpenProviders={vi.fn()}
        onError={onError}
      />,
    )

    fireEvent.change(screen.getByLabelText("Default temperature"), {
      target: { value: "0.7" },
    })
    expect(screen.getByText("Unsaved changes")).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Save & apply to all agents" }),
    ).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Reset" }))
    expect(
      (screen.getByLabelText("Default temperature") as HTMLInputElement).value,
    ).toBe("0.3")

    fireEvent.change(screen.getByLabelText("Default temperature"), {
      target: { value: "0.7" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Save defaults" }))

    await waitFor(() => {
      const call = fetchSpy.mock.calls.find(
        ([url]) => url === "/api/hub/workspaces/models",
      )
      expect(call).toBeTruthy()
      const body = JSON.parse(String(call?.[1]?.body ?? "{}"))
      expect(body).toMatchObject({
        workspace: "/repo/hub-demo",
        default_provider: "anthropic",
        default_model: "claude-sonnet-4",
        default_effort: "medium",
        default_temperature: 0.7,
        apply_to_agents: false,
      })
      expect(onCatalogUpdated).toHaveBeenCalledTimes(1)
    })
    expect(await screen.findByText("Defaults saved")).toBeTruthy()
    expect(onError).not.toHaveBeenCalled()
  })

  it("rejects an out-of-range temperature before saving", async () => {
    const onError = vi.fn()

    render(
      <WorkspaceModelsSection
        workspace="/repo/hub-demo"
        catalog={CATALOG}
        providers={PROVIDERS}
        onProvidersLoaded={vi.fn()}
        onCatalogUpdated={vi.fn()}
        onOpenProviders={vi.fn()}
        onError={onError}
      />,
    )

    fireEvent.change(screen.getByLabelText("Default temperature"), {
      target: { value: "9.5" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Save defaults" }))

    expect(onError).toHaveBeenCalledWith(
      "Temperature must be between 0.0 and 2.0",
    )
    expect(
      fetchSpy.mock.calls.some(([url]) => url === "/api/hub/workspaces/models"),
    ).toBe(false)
  })

  it("opens confirmation directly from Apply to all agents and sends apply_to_agents=true", async () => {
    const onCatalogUpdated = vi.fn()

    render(
      <WorkspaceModelsSection
        workspace="/repo/hub-demo"
        catalog={CATALOG}
        providers={PROVIDERS}
        onProvidersLoaded={vi.fn()}
        onCatalogUpdated={onCatalogUpdated}
        onOpenProviders={vi.fn()}
        onError={vi.fn()}
      />,
    )

    fireEvent.click(screen.getByRole("button", { name: "Apply to all agents" }))

    expect(
      await screen.findByText("Apply defaults to all agents?"),
    ).toBeTruthy()
    expect(
      fetchSpy.mock.calls.some(([url]) => url === "/api/hub/workspaces/models"),
    ).toBe(false)

    fireEvent.click(
      screen.getByRole("button", { name: "Clear overrides & apply" }),
    )

    await waitFor(() => {
      const call = fetchSpy.mock.calls.find(
        ([url]) => url === "/api/hub/workspaces/models",
      )
      expect(call).toBeTruthy()
      const body = JSON.parse(String(call?.[1]?.body ?? "{}"))
      expect(body.apply_to_agents).toBe(true)
      expect(onCatalogUpdated).toHaveBeenCalledTimes(1)
    })
    expect(await screen.findByText("Applied to all agents")).toBeTruthy()
  })

  it("loads Hub providers when they are not cached yet", async () => {
    const onProvidersLoaded = vi.fn()
    fetchSpy.mockImplementation(
      async () => new Response(JSON.stringify(PROVIDERS), { status: 200 }),
    )

    render(
      <WorkspaceModelsSection
        workspace="/repo/hub-demo"
        catalog={CATALOG}
        providers={null}
        onProvidersLoaded={onProvidersLoaded}
        onCatalogUpdated={vi.fn()}
        onOpenProviders={vi.fn()}
        onError={vi.fn()}
      />,
    )

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/providers",
        expect.objectContaining({ method: "GET" }),
      )
      expect(onProvidersLoaded).toHaveBeenCalledWith(PROVIDERS)
    })
  })
})
