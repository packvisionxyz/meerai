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
  HubAgentDto,
  ProvidersResponse,
  WorkspaceCatalogDto,
} from "@/protocol/generated"

import { AgentFormDialog } from "./agent-form-dialog.tsx"

const AGENT: HubAgentDto = {
  id: "w-1",
  name: "explorer",
  workspace: "/repo/hub-demo",
  role: "worker",
  state: "active",
  managed_by: "orch-1",
  agent_definition: null,
  instructions: "Inspect codebase",
  provider: "anthropic",
  model: "claude-sonnet-4",
  approval_mode: "ask",
  tool_profile: "content",
  allowed_tools: null,
  permissions_yaml: null,
  capabilities: {
    mcp_servers: [{ server: "browse", permission: "allow" }],
    working_dirs: [],
    subagents: [],
    tools: [],
    env_vars: [],
    network: null,
  },
  workspace_isolation: "shared_lock",
  notify_manager: "on_exception",
  run_deadline_secs: 600,
  max_cost_usd: 2.5,
  cost_window: "daily",
  max_concurrency: null,
  effort: "medium",
  temperature: 0.2,
  created_at_ms: 1,
  updated_at_ms: 1,
}

const CATALOG: WorkspaceCatalogDto = {
  workspace: "/repo/hub-demo",
  cost_window: "daily",
  telegram: {
    configured: false,
    enabled: false,
    trust_state: "absent",
    token_stored: false,
    chat_id: 0,
    allowed_user_ids: [],
    notify_approvals: true,
    notify_permissions: true,
    notify_questions: true,
    notify_failures: true,
    notify_completions: true,
    allow_chat: true,
    poll_timeout_secs: 25,
    connected: false,
  },
  mcp_servers: [
    {
      name: "browse",
      transport: "stdio",
      enabled: true,
      read_only: false,
      timeout_ms: 5000,
      source: "workspace",
      args: [],
      env_keys: [],
      header_keys: [],
      auth_kind: "none",
      auth_env_keys: [],
      oauth_scopes: [],
      auth_status: "ready",
      tools: [],
    },
  ],
  subagents: [
    {
      id: "explore",
      source: "builtin",
      description: "Explore repository",
      read_only: true,
      enabled: true,
      builtin: true,
      editable: false,
    },
  ],
  tools: [
    {
      name: "code-read_file",
      id: "code-read_file",
      category: "builtin",
      effect: "read",
      description: "Read file contents",
      enabled: true,
      args: [],
    },
    {
      name: "web-fetch",
      id: "web-fetch",
      category: "builtin",
      effect: "read",
      description: "Fetch web page",
      enabled: true,
      args: [],
    },
  ],
  env_vars: [
    {
      key: "API_TOKEN",
      description: "External API token",
      is_secret: true,
      is_set: true,
      updated_at_ms: 1,
    },
  ],
  external_dirs: [{ path: "/tmp/shared", permission: "read" }],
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
  ],
  recentModels: {},
}

describe("AgentFormDialog", () => {
  let fetchSpy: ReturnType<typeof vi.fn>

  beforeEach(() => {
    fetchSpy = vi.fn(
      async () => new Response(JSON.stringify(AGENT), { status: 200 }),
    )
    vi.stubGlobal("fetch", fetchSpy)
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it("arranges worker config into tabs, filters capabilities, and submits updates", async () => {
    const onSaved = vi.fn()
    const onClose = vi.fn()

    render(
      <AgentFormDialog
        open
        workspace="/repo/hub-demo"
        editingAgent={AGENT}
        catalog={CATALOG}
        providers={PROVIDERS}
        onSaved={onSaved}
        onClose={onClose}
      />,
    )

    expect(screen.getByText("Model & Sampling")).toBeTruthy()
    expect(screen.getByLabelText("Instructions")).toBeTruthy()

    fireEvent.click(screen.getByRole("tab", { name: "Execution & Limits" }))
    await waitFor(() => {
      expect(screen.getByText("Execution & Coordination")).toBeTruthy()
      expect(screen.getByText("Budget & Timeouts")).toBeTruthy()
      expect(screen.getByLabelText("Run deadline seconds")).toBeTruthy()
    })

    fireEvent.click(screen.getByRole("tab", { name: /Capabilities/ }))
    await waitFor(() => {
      expect(screen.getByText("browse")).toBeTruthy()
      expect(screen.getByText("web-fetch")).toBeTruthy()
    })

    fireEvent.change(screen.getByLabelText("Filter capability grants"), {
      target: { value: "web" },
    })
    expect(screen.getByText("web-fetch")).toBeTruthy()
    expect(screen.queryByText("code-read_file")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Save changes" }))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/agents/w-1/update",
        expect.objectContaining({ method: "POST" }),
      )
      expect(onSaved).toHaveBeenCalledTimes(1)
      expect(onClose).toHaveBeenCalledTimes(1)
    })
  })

  it("switches to General tab and shows error on invalid temperature", async () => {
    render(
      <AgentFormDialog
        open
        workspace="/repo/hub-demo"
        editingAgent={AGENT}
        catalog={CATALOG}
        providers={PROVIDERS}
        onSaved={vi.fn()}
        onClose={vi.fn()}
      />,
    )

    fireEvent.change(screen.getByLabelText("Temperature"), {
      target: { value: "9.5" },
    })
    fireEvent.click(screen.getByRole("tab", { name: "Execution & Limits" }))
    fireEvent.click(screen.getByRole("button", { name: "Save changes" }))

    await waitFor(() => {
      expect(
        screen.getByText("Temperature must be between 0.0 and 2.0"),
      ).toBeTruthy()
      expect(screen.getByLabelText("Temperature")).toBeTruthy()
    })
  })
})
