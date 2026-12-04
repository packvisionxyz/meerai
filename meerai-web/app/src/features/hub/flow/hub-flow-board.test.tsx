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
  HubRunDto,
  HubTriggerDto,
  WorkspaceCatalogDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { HubFlowBoard } from "./hub-flow-board.tsx"

const WS_PATH = "/repo/flow-demo"

const WORKSPACE: WorkspaceOverviewDto = {
  workspace: WS_PATH,
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: null,
  default_temperature: null,
  orchestrator: null,
  worker_count: 1,
  running_runs: 0,
  failed_runs: 0,
  discovery: {
    workspace: WS_PATH,
    has_agents_md: true,
    has_instructions_md: false,
    has_settings_yml: false,
    has_config_jsonc: false,
    agent_definitions: [],
    skills: [],
    mcp_trust: "trusted",
    hooks_trust: "absent",
    tools_trust: "absent",
    telegram_trust: "absent",
    crons_trust: "absent",
    hub_yml_trust: "absent",
    warnings: [],
  },
}

const ORCH: HubAgentDto = {
  id: "orch-1",
  name: "orchestrator",
  workspace: WS_PATH,
  role: "orchestrator",
  state: "active",
  managed_by: null,
  agent_definition: null,
  instructions: "Lead team",
  provider: "anthropic",
  model: "claude-sonnet-4",
  approval_mode: "auto",
  tool_profile: "full",
  allowed_tools: null,
  permissions_yaml: null,
  capabilities: null,
  workspace_isolation: "shared_lock",
  notify_manager: "on_exception",
  run_deadline_secs: 600,
  max_cost_usd: null,
  cost_window: "daily",
  max_concurrency: null,
  effort: null,
  temperature: null,
  created_at_ms: 1,
  updated_at_ms: 1,
}

const WORKER: HubAgentDto = {
  ...ORCH,
  id: "worker-1",
  name: "builder",
  role: "worker",
  approval_mode: "ask",
  tool_profile: "content",
}

const TRIGGERS: HubTriggerDto[] = [
  {
    id: "trig-1",
    agent_id: "orch-1",
    kind: "schedule",
    spec: "0 * * * *",
    timezone: "UTC",
    auth_mode: "bearer",
    prompt: "Check build",
    enabled: true,
    next_fire_ms: 5000,
    created_at_ms: 1,
    updated_at_ms: 1,
  },
]

const CATALOG: WorkspaceCatalogDto = {
  workspace: WS_PATH,
  default_provider: "anthropic",
  default_model: "claude-sonnet-4",
  default_effort: null,
  default_temperature: null,
  max_cost_usd: null,
  cost_window: "daily",
  network_policy: null,
  telegram: {
    configured: false,
    enabled: false,
    trust_state: "absent",
    token_stored: false,
    token_env: null,
    chat_id: 0,
    allowed_user_ids: [],
    api_base_url: null,
    notify_approvals: true,
    notify_permissions: true,
    notify_questions: true,
    notify_failures: true,
    notify_completions: true,
    allow_chat: true,
    poll_timeout_secs: 25,
    connected: false,
    bot_username: null,
    last_error: null,
    last_poll_at_ms: null,
  },
  mcp_servers: [
    {
      name: "github",
      transport: "stdio",
      enabled: true,
      read_only: false,
      timeout_ms: 30000,
      source: ".mcp.json",
      command: "npx",
      args: [],
      env_keys: [],
      url: null,
      header_keys: [],
      auth_kind: "none",
      auth_header: null,
      auth_env_keys: [],
      oauth_client_id: null,
      oauth_scopes: [],
      oauth_authorization_url: null,
      oauth_token_url: null,
      auth_status: "ready",
      auth_detail: null,
      tools: ["list_issues"],
    },
  ],
  subagents: [
    {
      id: "research",
      source: "builtin",
      description: "Read-only explorer",
      model: null,
      prompt: null,
      read_only: true,
      enabled: true,
      builtin: true,
      editable: false,
    },
  ],
  tools: [],
  env_vars: [],
  external_dirs: [],
  warnings: [],
}

describe("HubFlowBoard", () => {
  const fetchSpy = vi.fn()
  const onRefresh = vi.fn()
  const onError = vi.fn()

  beforeEach(() => {
    fetchSpy.mockReset()
    onRefresh.mockReset()
    onError.mockReset()

    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    )
    vi.stubGlobal(
      "DOMMatrixReadOnly",
      class {
        m22 = 1
      },
    )

    fetchSpy.mockImplementation(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString()
      if (url.startsWith("/api/hub/workspaces/board")) {
        return new Response(
          JSON.stringify({
            board: {
              version: 1,
              nodes: {},
              collapsed_lanes: [],
              groups: [],
              notes: [],
            },
            sha256: null,
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/triggers/trig-1/update")) {
        return new Response(
          JSON.stringify({ ...TRIGGERS[0], agent_id: "worker-1" }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/agents/worker-1/update")) {
        return new Response(JSON.stringify(WORKER), { status: 200 })
      }
      if (url.startsWith("/api/hub/workspaces/blueprint/export")) {
        return new Response(
          JSON.stringify({
            sha256: "abc123def456",
            yaml: "workers:\n  - name: builder\n",
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/workspaces/blueprint")) {
        return new Response(
          JSON.stringify({
            yaml: "workers:\n  - name: builder\n",
            existing_sha256: null,
          }),
          { status: 200 },
        )
      }
      return new Response(JSON.stringify({}), { status: 200 })
    })
    vi.stubGlobal("fetch", fetchSpy)
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it("switches to Outline, inspects trigger to rewire, grants resource, and exports blueprint", async () => {
    render(
      <HubFlowBoard
        workspace={WORKSPACE}
        agents={[ORCH, WORKER]}
        runs={[] as HubRunDto[]}
        triggers={TRIGGERS}
        inbox={[]}
        permissionRequests={[]}
        envRequests={[]}
        links={[]}
        catalog={CATALOG}
        onOpenChat={vi.fn()}
        onOpenAgentForm={vi.fn()}
        onOpenTriggerForm={vi.fn()}
        onOpenTrust={vi.fn()}
        onOpenWorkspaceSettings={vi.fn()}
        onRefresh={onRefresh}
        onError={onError}
      />,
    )

    fireEvent.click(screen.getByText("Outline"))
    await waitFor(() => {
      expect(
        screen.getByRole("tree", { name: "Workflow outline" }),
      ).toBeTruthy()
    })

    fireEvent.click(screen.getByText("Cron 0 * * * *"))
    const targetSelect = screen.getByLabelText("Target agent")
    fireEvent.click(targetSelect)
    const workerOption = await screen.findByRole("option", {
      name: "builder (worker)",
    })
    fireEvent.pointerDown(workerOption)
    fireEvent.click(workerOption)

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/triggers/trig-1/update",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({ agent_id: "worker-1" }),
        }),
      )
    })

    fireEvent.click(screen.getByText("builder", { selector: "div" }))
    const grantSelect = screen.getByLabelText("Grant subagent or resource")
    fireEvent.click(grantSelect)
    const mcpOption = await screen.findByRole("option", {
      name: "[mcp] github",
    })
    fireEvent.pointerDown(mcpOption)
    fireEvent.click(mcpOption)
    fireEvent.click(screen.getByText("Connect"))

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/agents/worker-1/update",
        expect.objectContaining({ method: "POST" }),
      )
    })

    fireEvent.click(screen.getByText("Export blueprint"))
    await waitFor(() => {
      expect(screen.getByText("Write .meerai/hub.yml")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("Write .meerai/hub.yml"))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/workspaces/blueprint/export",
        expect.objectContaining({ method: "POST" }),
      )
    })
  })
})
