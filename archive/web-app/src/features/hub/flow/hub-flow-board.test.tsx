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
  HubAgentActivityDto,
  HubAgentDto,
  HubRunDto,
  HubTaskDto,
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
    skills: ["code-review"],
    mcp_trust: "trusted",
    hooks_trust: "absent",
    tools_trust: "absent",
    crons_trust: "absent",
    connectors_trust: "absent",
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
  notify_manager: "always",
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
  capabilities: {
    subagents: [{ agent_type: "research", permission: "ask" }],
  },
}

const TASKS: HubTaskDto[] = [
  {
    id: "task-1",
    workspace: WS_PATH,
    orchestrator_id: "orch-1",
    title: "Build dashboard",
    goal: "Create Lucid board",
    status: "in_progress",
    assigned_agent_id: "worker-1",
    active_run_id: "run-1",
    summary: null,
    created_at_ms: 1,
    updated_at_ms: 2,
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
  dispatch_held: false,
  network_policy: null,  connectors: [],
  connector_packs: [],
  mcp_servers: [],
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
  env_vars: [
    {
      key: "API_SECRET",
      description: "API secret token",
      is_secret: true,
      is_set: true,
      updated_at_ms: 10,
    },
  ],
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
      if (url.startsWith("/api/hub/agents/worker-1/threads")) {
        return new Response(
          JSON.stringify({
            agent_id: "worker-1",
            threads: [
              {
                session_id: "ses-w1",
                agent_id: "worker-1",
                title: "Build dashboard",
                created_at_ms: 1,
                updated_at_ms: 2,
              },
            ],
          }),
          { status: 200 },
        )
      }
      if (url.startsWith("/api/hub/sessions/ses-w1/events")) {
        return new Response(
          JSON.stringify({
            session_id: "ses-w1",
            live: false,
            status: "idle",
            provider: "anthropic",
            model: "claude-sonnet-4",
            entries: [
              {
                type: "assistant",
                data: {
                  id: "a1",
                  text: "Implemented Lucid board cards.",
                  reasoning: "",
                  atMs: 5,
                },
              },
            ],
            streaming_text: "",
            streaming_reasoning: "",
            total_entries: 1,
            has_more: false,
            next_before: null,
            active_tool: null,
            loop_state: {
              objective: "Deliver Lucid board",
              doneWhen: ["All tests green"],
              constraints: [],
              items: [
                { id: 1, text: "Design cards", status: "done" },
                { id: 2, text: "Verify tests", status: "open" },
              ],
              phase: "act",
              rounds: 1,
              turns: 1,
            },
          }),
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

  function renderBoard() {
    const onSessionEventsLoaded = vi.fn()

    render(
      <HubFlowBoard
        workspace={WORKSPACE}
        agents={[ORCH, WORKER]}
        runs={[] as HubRunDto[]}
        tasks={TASKS}
        triggers={[]}
        inbox={[]}
        permissionRequests={[]}
        envRequests={[]}
        catalog={CATALOG}
        templates={[]}
        activitiesByAgent={{}}
        sessionViews={{}}
        threadsByAgent={{}}
        onOpenChat={vi.fn()}
        onOpenSession={vi.fn()}
        onOpenAgentForm={vi.fn()}
        onOpenOps={vi.fn()}
        onOpenWorkspaceSettings={vi.fn()}
        onInspectSession={vi.fn()}
        onSessionEventsLoaded={onSessionEventsLoaded}
        onThreadsLoaded={vi.fn()}
        onCatalogUpdated={vi.fn()}
        onRefresh={onRefresh}
        onError={onError}
      />,
    )
  }

  it("shows the board status strip and lane controls", async () => {
    renderBoard()
    await waitFor(() => {
      expect(screen.getByLabelText("Board status")).toBeTruthy()
    })
    expect(screen.getByRole("group", { name: "Board lanes" })).toBeTruthy()
    expect(
      screen.getByRole("button", { name: /workers lane: 1 nodes/ }),
    ).toBeTruthy()
  })

  it("writes collapsed_lanes when a lane is collapsed", async () => {
    renderBoard()
    const laneButton = await screen.findByRole("button", {
      name: /workers lane: 1 nodes\. Hide lane/,
    })
    expect(laneButton.getAttribute("aria-pressed")).toBe("true")

    fireEvent.click(laneButton)

    await waitFor(() => {
      const saveCall = fetchSpy.mock.calls.find(
        ([url, init]) =>
          String(url).startsWith("/api/hub/workspaces/board") &&
          (init as RequestInit | undefined)?.method === "POST",
      )
      expect(saveCall).toBeTruthy()
      const init = saveCall?.[1] as RequestInit | undefined
      const body = JSON.parse(String(init?.body))
      expect(body.board.collapsed_lanes).toEqual(["workers"])
      expect(body.board.version).toBe(1)
      expect(body.board.nodes).toEqual({})
      expect(body.board.groups).toEqual([])
      expect(body.board.notes).toEqual([])
    })
  })

  it("renders Env Note without graph env nodes, inspects worker plan/setup, and exports blueprint", async () => {
    const activities: Record<string, HubAgentActivityDto> = {
      "worker-1": {
        agent_id: "worker-1",
        workspace: WS_PATH,
        session_id: "ses-w1",
        kind: "working",
        summary: "Building board UI",
        updated_at_ms: 100,
      },
    }

    const onSessionEventsLoaded = vi.fn()

    render(
      <HubFlowBoard
        workspace={WORKSPACE}
        agents={[ORCH, WORKER]}
        runs={[] as HubRunDto[]}
        tasks={TASKS}
        triggers={[]}
        inbox={[]}
        permissionRequests={[]}
        envRequests={[]}
        catalog={CATALOG}
        templates={[]}
        activitiesByAgent={activities}
        sessionViews={{
          "ses-w1": {
            sessionId: "ses-w1",
            live: false,
            status: "idle",
            provider: "anthropic",
            model: "claude-sonnet-4",
            approvalMode: null,
            effort: null,
            temperature: null,
            entries: [
              {
                type: "assistant",
                data: {
                  id: "a1",
                  text: "Implemented Lucid board cards.",
                  reasoning: "",
                  atMs: 5,
                },
              },
            ],
            entriesVersion: 1,
            streamingText: "",
            streamingReasoning: "",
            totalEntries: 1,
            hasMore: false,
            nextBefore: null,
            activeTool: null,
            usage: {},
            metrics: {
              turnCount: 0,
              toolCalls: 0,
              sessionPromptTokens: 0,
              sessionCompletionTokens: 0,
              sessionTotalTokens: 0,
              sessionCachedTokens: 0,
              sessionCacheCreationTokens: 0,
            },
            context: null,
            loopState: {
              objective: "Deliver Lucid board",
              doneWhen: ["All tests green"],
              constraints: [],
              items: [
                { id: 1, text: "Design cards", status: "done" },
                { id: 2, text: "Verify tests", status: "open" },
              ],
              phase: "act",
              rounds: 1,
              turns: 1,
            },
            expandedDigests: {},
            expandedTools: {},
            expandedReasoning: {},
            expandedErrors: {},
            expandedSubagents: {},
          },
        }}
        threadsByAgent={{}}
        onOpenChat={vi.fn()}
        onOpenSession={vi.fn()}
        onOpenAgentForm={vi.fn()}
        onOpenOps={vi.fn()}
        onOpenWorkspaceSettings={vi.fn()}
        onInspectSession={vi.fn()}
        onSessionEventsLoaded={onSessionEventsLoaded}
        onThreadsLoaded={vi.fn()}
        onCatalogUpdated={vi.fn()}
        onRefresh={onRefresh}
        onError={onError}
      />,
    )

    expect(screen.getByTestId("flow-env-note")).toBeTruthy()
    expect(screen.getByText("API_SECRET")).toBeTruthy()
    expect(screen.queryByTestId("flow-node-env:API_SECRET")).toBeNull()
    expect(
      screen.queryByTestId("flow-node-subagent:builder:research"),
    ).toBeNull()

    fireEvent.click(screen.getByLabelText("Show subagents for builder"))
    await waitFor(() => {
      expect(
        screen.getByTestId("flow-node-subagent:builder:research"),
      ).toBeTruthy()
      expect(screen.getByLabelText("Hide subagents for builder")).toBeTruthy()
    })

    fireEvent.click(screen.getByLabelText("Permissions and skills for builder"))
    await waitFor(() => {
      expect(screen.getByText("Worker · builder")).toBeTruthy()
      expect(screen.getByText("Permissions & execution")).toBeTruthy()
      expect(screen.getByText("code-review")).toBeTruthy()
      expect(screen.getByLabelText("Subagent research permission")).toBeTruthy()
    })

    fireEvent.click(screen.getByText("Outline"))
    await waitFor(() => {
      expect(
        screen.getByRole("tree", { name: "Workflow outline" }),
      ).toBeTruthy()
    })

    fireEvent.click(screen.getByText("builder", { selector: "div" }))
    await waitFor(() => {
      expect(screen.getByText("Worker · builder")).toBeTruthy()
    })

    fireEvent.click(screen.getByRole("radio", { name: "Plan" }))
    await waitFor(() => {
      expect(screen.getByText("Deliver Lucid board")).toBeTruthy()
      expect(screen.getByText("Design cards")).toBeTruthy()
    })

    fireEvent.click(screen.getByRole("radio", { name: "Setup" }))
    const subSelect = screen.getByLabelText("Subagent research permission")
    fireEvent.click(subSelect)
    const allowOpt = await screen.findByRole("option", { name: "allow" })
    fireEvent.pointerDown(allowOpt)
    fireEvent.click(allowOpt)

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

  it("toggles Workspace Diagnose rollup and renders Done tab Run Diagnose", async () => {
    const sampleRuns: HubRunDto[] = [
      {
        id: "run-1",
        agent_id: "worker-1",
        trigger_id: null,
        task_id: "task-1",
        parent_run_id: null,
        session_id: "ses-w1",
        prompt: "Build dashboard",
        origin: "manual",
        state: "done",
        parked_reason: null,
        started_at_ms: Date.now() - 60_000,
        ended_at_ms: Date.now(),
        last_event_at_ms: Date.now() - 5_000,
        est_cost_usd: 0.42,
        error: null,
      },
    ]

    const onSessionEventsLoaded = vi.fn()

    render(
      <HubFlowBoard
        workspace={WORKSPACE}
        agents={[ORCH, { ...WORKER, max_cost_usd: 2.0, cost_window: "daily" }]}
        runs={sampleRuns}
        tasks={TASKS}
        triggers={[]}
        inbox={[]}
        permissionRequests={[]}
        envRequests={[]}
        catalog={{ ...CATALOG, max_cost_usd: 5.0, cost_window: "lifetime" }}
        templates={[]}
        activitiesByAgent={{}}
        sessionViews={{}}
        threadsByAgent={{}}
        onOpenChat={vi.fn()}
        onOpenSession={vi.fn()}
        onOpenAgentForm={vi.fn()}
        onOpenOps={vi.fn()}
        onOpenWorkspaceSettings={vi.fn()}
        onInspectSession={vi.fn()}
        onSessionEventsLoaded={onSessionEventsLoaded}
        onThreadsLoaded={vi.fn()}
        onCatalogUpdated={vi.fn()}
        onRefresh={onRefresh}
        onError={onError}
      />,
    )

    fireEvent.click(screen.getByRole("button", { name: "Diagnose" }))
    const region = await screen.findByRole("region", {
      name: "Workspace diagnose",
    })
    expect(region.textContent).toContain("$0.42 / $5.00 (lifetime) · 8%")
    expect(region.textContent).toContain("1 open · 0 blocked · 0 done")
    expect(region.textContent).toContain("builder $0.4200")

    fireEvent.click(screen.getByLabelText("Permissions and skills for builder"))
    fireEvent.click(await screen.findByRole("radio", { name: /^Plan/ }))
    await waitFor(() => {
      expect(screen.getByText("Cost cap")).toBeTruthy()
      expect(screen.getByText("$0.4200 / $2.0000 (daily)")).toBeTruthy()
    })
  })

  it("shows live worker thinking alongside streaming text and lets operator steer a running worker", async () => {
    const runningRun: HubRunDto = {
      id: "run-live-1",
      agent_id: "worker-1",
      trigger_id: null,
      task_id: "task-1",
      parent_run_id: null,
      session_id: "ses-w1",
      prompt: "Build dashboard",
      origin: "manual",
      state: "running",
      parked_reason: null,
      started_at_ms: Date.now() - 10_000,
      ended_at_ms: null,
      last_event_at_ms: Date.now() - 1_000,
      est_cost_usd: 0.12,
      error: null,
    }

    const onSessionEventsLoaded = vi.fn()

    render(
      <HubFlowBoard
        workspace={WORKSPACE}
        agents={[ORCH, WORKER]}
        runs={[runningRun]}
        tasks={TASKS}
        triggers={[]}
        inbox={[]}
        permissionRequests={[]}
        envRequests={[]}
        catalog={CATALOG}
        templates={[]}
        activitiesByAgent={{
          "worker-1": {
            agent_id: "worker-1",
            workspace: WS_PATH,
            session_id: "ses-w1",
            kind: "thinking",
            summary: "Checking component hierarchy",
            updated_at_ms: 100,
          },
        }}
        sessionViews={{
          "ses-w1": {
            sessionId: "ses-w1",
            live: true,
            status: "running",
            provider: "anthropic",
            model: "claude-sonnet-4",
            approvalMode: null,
            effort: null,
            temperature: null,
            entries: [
              {
                type: "assistant",
                data: {
                  id: "a1",
                  text: "First pass ready.",
                  reasoning: "Evaluated layout constraints first.",
                  atMs: 5,
                },
              },
              {
                type: "toolCall",
                data: {
                  id: "t1",
                  name: "code-read_file",
                  args: '{"path":"src/App.tsx"}',
                  status: "done",
                  output: "ok",
                  editDiff: null,
                },
              },
            ],
            entriesVersion: 1,
            streamingText: "Drafting updated card component.",
            streamingReasoning: "Checking token contrast ratios before editing.",
            totalEntries: 2,
            hasMore: false,
            nextBefore: null,
            activeTool: null,
            usage: {},
            metrics: {
              turnCount: 1,
              toolCalls: 1,
              sessionPromptTokens: 0,
              sessionCompletionTokens: 0,
              sessionTotalTokens: 0,
              sessionCachedTokens: 0,
              sessionCacheCreationTokens: 0,
            },
            context: null,
            loopState: null,
            expandedDigests: {},
            expandedTools: {},
            expandedReasoning: {},
            expandedErrors: {},
            expandedSubagents: {},
          },
        }}
        threadsByAgent={{}}
        onOpenChat={vi.fn()}
        onOpenSession={vi.fn()}
        onOpenAgentForm={vi.fn()}
        onOpenOps={vi.fn()}
        onOpenWorkspaceSettings={vi.fn()}
        onInspectSession={vi.fn()}
        onSessionEventsLoaded={onSessionEventsLoaded}
        onThreadsLoaded={vi.fn()}
        onCatalogUpdated={vi.fn()}
        onRefresh={onRefresh}
        onError={onError}
      />,
    )

    fireEvent.click(screen.getByText("builder", { selector: "div" }))
    await waitFor(() => {
      expect(screen.getByLabelText("Live worker thinking")).toBeTruthy()
    })
    expect(
      screen.getByText("Checking token contrast ratios before editing."),
    ).toBeTruthy()
    expect(screen.getByText("Drafting updated card component.")).toBeTruthy()
    expect(screen.getByText("code-read_file")).toBeTruthy()

    const steerBox = screen.getByLabelText("Instruct builder")
    fireEvent.change(steerBox, { target: { value: "Focus on mobile layout" } })
    fireEvent.click(screen.getByRole("button", { name: "Steer" }))

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/runs/run-live-1/amend",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            steer: "Focus on mobile layout",
            approval_mode: null,
            max_session_tokens: null,
            max_cost_usd: null,
          }),
        }),
      )
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/sessions/ses-w1/events?limit=100",
        expect.anything(),
      )
      expect(onSessionEventsLoaded).toHaveBeenCalledWith(
        expect.objectContaining({ session_id: "ses-w1" }),
      )
    })
  })
})
