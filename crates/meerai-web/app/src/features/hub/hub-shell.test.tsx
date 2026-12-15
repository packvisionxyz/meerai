// @vitest-environment jsdom
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react"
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
  if (
    url.includes("/api/hub/inbox/") &&
    (url.includes("/questions/") || url.includes("/approvals/"))
  ) {
    return { resolved: true, rerun: null }
  }
  if (url.includes("/api/hub/env-requests/") && url.includes("/decide")) {
    return {
      id: "env-access-1",
      workspace: "/repo/hub-demo",
      worker_id: "w-1",
      worker_name: "builder",
      session_id: "ses-1",
      key: "API_TOKEN",
      description: "",
      is_secret: true,
      kind: "request_access",
      reason: "Call API",
      status: "approved",
      target_agent_id: "w-1",
      decision_note: null,
      decided_by: "operator",
      created_at_ms: 1,
      updated_at_ms: 2,
    }
  }
  if (url.includes("/api/hub/workspaces/memories")) return { memories: [] }
  if (url.includes("/api/hub/workspaces/catalog")) {
    return {
      workspace: "/repo/hub-demo",
      cost_window: "daily",
      mcp_servers: [],
      subagents: [],
      tools: [],
      env_vars: [],
      external_dirs: [],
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

  it("groups the header controls and exposes the attention entry point", () => {
    seed()
    render(<HubShell />)

    expect(screen.getByRole("group", { name: "Hub display" })).toBeTruthy()
    expect(screen.getByRole("group", { name: "Hub views" })).toBeTruthy()
    expect(screen.getByRole("group", { name: "Hub actions" })).toBeTruthy()

    const attention = screen.getByRole("button", {
      name: "Needs attention: none pending",
    })
    expect(attention.getAttribute("aria-expanded")).toBe("true")

    fireEvent.click(attention)
    expect(useHubStore.getState().hub.attentionOpen).toBe(false)
    expect(screen.queryByRole("region", { name: "Needs attention" })).toBeNull()

    fireEvent.click(attention)
    expect(useHubStore.getState().hub.attentionOpen).toBe(true)
    expect(screen.getByRole("region", { name: "Needs attention" })).toBeTruthy()
  })

  it("docks the inspector beside the content column, not inside it", () => {
    seed()
    render(<HubShell />)

    const inspector = screen.getByRole("complementary", {
      name: "Hub inspector",
    })
    const main = document.getElementById("main-content")
    expect(main).toBeTruthy()
    expect(main?.contains(inspector)).toBe(false)
    expect(inspector.parentElement).toBe(main?.parentElement)
  })

  it("counts attention items from inbox and requests in the header badge", () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        inbox: [
          {
            kind: "approval",
            workspace: WORKSPACE.workspace,
            agent_id: "orch-1",
            agent_name: "orchestrator",
            session_id: "ses-1",
            request_id: "req-1",
            created_at_ms: 1,
            stale: false,
            interrupted: false,
            preview: { title: "Run git status", detail: "git status" },
            questions: null,
          },
        ] as never,
        permissionRequests: [
          {
            id: "perm-1",
            workspace: WORKSPACE.workspace,
            worker_id: "w-1",
            worker_name: "builder",
            session_id: "ses-2",
            kind: "mcp",
            target: "github",
            requested_level: "allow",
            reason: "Read PR",
            status: "pending_orchestrator",
            decision_note: null,
            decided_by: null,
            created_at_ms: 2,
            updated_at_ms: 2,
          },
        ] as never,
      },
    })
    render(<HubShell />)

    expect(
      screen.getByRole("button", { name: "Needs attention: 2 pending" }),
    ).toBeTruthy()
  })

  it("decides a null-session permission request via the permission endpoint", async () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        attentionOpen: true,
        permissionRequests: [
          {
            id: "perm-null-ses",
            workspace: WORKSPACE.workspace,
            worker_id: "w-1",
            worker_name: "builder",
            session_id: null,
            kind: "mcp",
            target: "github",
            requested_level: "allow",
            reason: "Need repo access",
            status: "pending_orchestrator",
            decision_note: null,
            decided_by: null,
            created_at_ms: 10,
            updated_at_ms: 10,
          },
        ] as never,
      },
    })
    render(<HubShell />)

    fireEvent.click(screen.getByRole("button", { name: "Approve & resume" }))

    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const hit = fetchMock.mock.calls.find(([url]) =>
        String(url).includes(
          "/api/hub/permission-requests/perm-null-ses/decide",
        ),
      )
      expect(hit).toBeTruthy()
    })
  })

  it("whitelists and decides a network permission request via Whitelist & resume", async () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        attentionOpen: true,
        permissionRequests: [
          {
            id: "perm-net-1",
            workspace: WORKSPACE.workspace,
            worker_id: "w-1",
            worker_name: "builder",
            session_id: "ses-net-1",
            kind: "network",
            target: "graph.facebook.com",
            requested_level: "allow",
            reason: "Publish reel",
            status: "escalated",
            decision_note: null,
            decided_by: null,
            created_at_ms: 15,
            updated_at_ms: 15,
          },
        ] as never,
      },
    })
    render(<HubShell />)

    fireEvent.click(screen.getByRole("button", { name: "Whitelist & resume" }))

    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const hit = fetchMock.mock.calls.find(([url]) =>
        String(url).includes("/api/hub/permission-requests/perm-net-1/decide"),
      )
      expect(hit).toBeTruthy()
      const body = JSON.parse(String(hit?.[1]?.body ?? "{}"))
      expect(body).toMatchObject({ approve: true, resume_worker: true })
    })
  })

  it("opens the question session in chat, closes the attention section, and opens the question dialog on Answer question", async () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "ops",
        attentionOpen: true,
        inbox: [
          {
            kind: "question",
            workspace: WORKSPACE.workspace,
            agent_id: "w-1",
            agent_name: "builder",
            session_id: "ses-q-1",
            request_id: "req-q-1",
            created_at_ms: 20,
            stale: false,
            interrupted: false,
            preview: { title: "Which port?", detail: "Pick 3000 or 8080" },
            questions: [
              {
                header: "Port",
                question: "Which port?",
                options: [
                  { label: "3000", description: "Default port" },
                  { label: "8080", description: "Alternate port" },
                ],
                multiple: false,
              },
            ],
          },
        ] as never,
      },
    })
    render(<HubShell />)

    const drawer = screen.getByRole("region", { name: "Needs attention" })
    fireEvent.click(
      within(drawer).getByRole("button", { name: "Answer question" }),
    )
    const next = useHubStore.getState().hub
    expect(next.activeTab).toBe("chat")
    expect(next.activeChatSessionId).toBe("ses-q-1")
    expect(next.attentionOpen).toBe(false)
    expect(next.activeModal?.kind).toBe("question")

    const dialog = screen.getByRole("dialog")
    expect(within(dialog).getByText("Which port?")).toBeTruthy()
    fireEvent.click(within(dialog).getByRole("button", { name: /3000/ }))
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Submit answers" }),
    )

    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const hit = fetchMock.mock.calls.find(([url]) =>
        String(url).includes("/api/hub/inbox/ses-q-1/questions/req-q-1"),
      )
      expect(hit).toBeTruthy()
      const init = hit?.[1]
      expect(init?.method).toBe("POST")
      expect(JSON.parse(String(init?.body))).toEqual({
        answers: [{ header: "Port", selected: ["3000"] }],
        rerun: false,
        prompt: null,
      })
    })
  })

  it("handles rail overflow Review trust and Pause orchestrator clicks", async () => {
    const untrustedWs = {
      ...WORKSPACE,
      orchestrator: {
        id: "orch-1",
        workspace: WORKSPACE.workspace,
        name: "orchestrator",
        role: "orchestrator",
        state: "active",
      },
      discovery: {
        ...WORKSPACE.discovery,
        mcp_trust: "needs_trust",
      },
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        const payload =
          url.includes("/api/hub/workspaces") &&
          !url.includes("/catalog") &&
          !url.includes("/stop")
            ? [untrustedWs]
            : bodyFor(url)
        return new Response(JSON.stringify(payload), { status: 200 })
      }),
    )
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [untrustedWs] as never,
        selectedWorkspace: WORKSPACE.workspace,
      },
    })
    render(<HubShell />)

    fireEvent.click(
      screen.getByRole("button", { name: "Actions for hub-demo" }),
    )
    fireEvent.click(
      await screen.findByRole("menuitem", { name: "Review trust" }),
    )
    expect(useHubStore.getState().hub.activeModal?.kind).toBe("trustReview")

    useHubStore.getState().dispatch({ type: "closeModal" })
    fireEvent.click(
      await screen.findByRole("button", { name: "Actions for hub-demo" }),
    )
    fireEvent.click(
      await screen.findByRole("menuitem", { name: "Pause orchestrator" }),
    )
    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const hit = fetchMock.mock.calls.find(([url]) =>
        String(url).includes("/api/hub/workspaces/stop"),
      )
      expect(hit).toBeTruthy()
    })
  })

  it("denies an env request from the inspector", async () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        attentionOpen: false,
        envRequests: [
          {
            id: "env-1",
            workspace: WORKSPACE.workspace,
            worker_id: "w-1",
            worker_name: "builder",
            session_id: "ses-1",
            key: "API_TOKEN",
            reason: "Auth",
            is_secret: true,
            status: "escalated",
            decision_note: null,
            decided_by: null,
            created_at_ms: 30,
            updated_at_ms: 30,
          },
        ] as never,
      },
    })
    render(<HubShell />)

    fireEvent.click(screen.getByRole("button", { name: "Deny" }))
    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const hit = fetchMock.mock.calls.find(([url]) =>
        String(url).includes("/api/hub/env-requests/env-1/decide"),
      )
      expect(hit).toBeTruthy()
      const init = hit?.[1] as RequestInit | undefined
      expect(JSON.parse(String(init?.body ?? "{}"))).toMatchObject({
        approve: false,
      })
    })
  })

  it("dismisses a failed_run from the inspector via POST /api/hub/runs/<id>/dismiss", async () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        attentionOpen: true,
        agents: [
          {
            id: "w-1",
            workspace: WORKSPACE.workspace,
            name: "builder",
            role: "worker",
          } as never,
        ],
        runs: [
          {
            id: "run-err",
            agent_id: "w-1",
            session_id: "ses-err",
            trigger_id: null,
            task_id: null,
            prompt: "Fix build",
            state: "failed",
            error: "Build failed",
            started_at_ms: 10,
            ended_at_ms: 20,
          } as never,
        ],
      },
    })
    render(<HubShell />)

    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }))
    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const hit = fetchMock.mock.calls.find(
        ([url, init]) =>
          String(url).includes("/api/hub/runs/run-err/dismiss") &&
          (init as RequestInit | undefined)?.method === "POST",
      )
      expect(hit).toBeTruthy()
    })
  })

  it("opens the Workspace Brain section from the header Brain button", async () => {
    seed()
    render(<HubShell />)

    fireEvent.click(screen.getByRole("button", { name: "Workspace brain" }))

    expect(useHubStore.getState().hub.activeTab).toBe("workspace")
    expect(useHubStore.getState().hub.workspaceSection).toBe("brain")
    expect(await screen.findByText("Orchestrator Brain")).toBeTruthy()
  })

  it("omits Diagnose stats and button from the Hub inspector and chat header", async () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        activeChatAgentId: "w-1",
        activeChatSessionId: "ses-diag-1",
        agents: [
          {
            id: "w-1",
            workspace: WORKSPACE.workspace,
            name: "builder",
            role: "worker",
            state: "active",
            approval_mode: "ask",
          } as never,
        ],
        sessionViews: {
          "ses-diag-1": {
            sessionId: "ses-diag-1",
            live: true,
            status: "idle",
            provider: "anthropic",
            model: "claude-sonnet-4",
            approvalMode: null,
            effort: null,
            temperature: null,
            entries: [],
            entriesVersion: 1,
            streamingText: "",
            streamingReasoning: "",
            totalEntries: 0,
            hasMore: false,
            nextBefore: null,
            activeTool: null,
            usage: {
              promptTokens: 200,
              completionTokens: 50,
              totalTokens: 250,
              cachedTokens: 100,
              cacheCreationTokens: 0,
              estCostUsd: 0.0042,
            },
            metrics: {
              turnCount: 1,
              toolCalls: 0,
              sessionPromptTokens: 200,
              sessionCompletionTokens: 50,
              sessionTotalTokens: 250,
              sessionCachedTokens: 100,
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
        },
      },
    })
    render(<HubShell />)

    expect(
      screen.queryByRole("button", { name: "Session diagnostics" }),
    ).toBeNull()
    expect(screen.queryByText("Diagnose")).toBeNull()
    expect(screen.queryByText("Estimated cost")).toBeNull()
  })

  it("updates TrustReviewDialog live from needs trust to trusted when clicking Trust", async () => {
    const untrustedWs = {
      ...WORKSPACE,
      discovery: {
        ...WORKSPACE.discovery,
        connectors_trust: "needs_trust",
      },
    }
    const trustedWs = {
      ...WORKSPACE,
      discovery: {
        ...WORKSPACE.discovery,
        connectors_trust: "trusted",
      },
    }
    let trustedDone = false
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        if (url.includes("/api/hub/workspaces/trust")) {
          trustedDone = true
          return new Response(JSON.stringify(trustedWs), { status: 200 })
        }
        const payload =
          url.includes("/api/hub/workspaces") && !url.includes("/catalog")
            ? [trustedDone ? trustedWs : untrustedWs]
            : bodyFor(url)
        return new Response(JSON.stringify(payload), { status: 200 })
      }),
    )
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [untrustedWs] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeModal: { kind: "trustReview", workspace: untrustedWs } as never,
      },
    })
    render(<HubShell />)

    expect(screen.getByText("needs trust")).toBeTruthy()
    const trustBtn = screen.getByRole("button", { name: "Trust" })
    fireEvent.click(trustBtn)

    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "Trust" })).toBeNull()
      expect(screen.queryByText("needs trust")).toBeNull()
    })
    expect(screen.getByText("Workspace Trust Review")).toBeTruthy()
  })

  it("shows MCP parse warnings and server trust errors in TrustReviewDialog", async () => {
    const invalidMcpWs = {
      ...WORKSPACE,
      discovery: {
        ...WORKSPACE.discovery,
        mcp_trust: "needs_trust",
        warnings: [
          "ignoring .meerai/mcp.json: parse .mcp.json: missing field `type`",
        ],
      },
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        if (url.includes("/api/hub/workspaces/trust")) {
          return new Response(
            JSON.stringify({
              code: "bad_request",
              message:
                "invalid .meerai/mcp.json: parse .mcp.json: missing field `type`",
            }),
            { status: 400 },
          )
        }
        return new Response(JSON.stringify(bodyFor(url)), { status: 200 })
      }),
    )
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [invalidMcpWs] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeModal: { kind: "trustReview", workspace: invalidMcpWs } as never,
      },
    })
    render(<HubShell />)

    expect(
      screen.getByText(
        "ignoring .meerai/mcp.json: parse .mcp.json: missing field `type`",
      ),
    ).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Trust" }))

    await waitFor(() => {
      expect(
        screen.getByText(
          "invalid .meerai/mcp.json: parse .mcp.json: missing field `type`",
        ),
      ).toBeTruthy()
    })
  })

  it("keeps healthy MCP collapsed by default and toggles the inspector", async () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        attentionOpen: false,
        catalogByWorkspace: {
          [WORKSPACE.workspace]: {
            workspace: WORKSPACE.workspace,
            cost_window: "daily",
            mcp_servers: [
              {
                name: "healthy-browse",
                enabled: true,
                auth_status: "ready",
              },
            ],
            subagents: [],
            tools: [],
            env_vars: [],
            external_dirs: [],
            warnings: [],
          } as never,
        },
        agents: [
          {
            id: "w-1",
            workspace: WORKSPACE.workspace,
            name: "builder",
            role: "worker",
            state: "active",
            approval_mode: "ask",
          } as never,
        ],
        activeChatAgentId: "w-1",
        activeChatSessionId: "ses-chat-2",
        sessionViews: {
          "ses-chat-2": {
            sessionId: "ses-chat-2",
            live: true,
            status: "idle",
            provider: "anthropic",
            model: "claude-sonnet-4",
            approvalMode: null,
            effort: null,
            temperature: null,
            entries: [],
            entriesVersion: 1,
            streamingText: "",
            streamingReasoning: "",
            totalEntries: 0,
            hasMore: false,
            nextBefore: null,
            activeTool: null,
            usage: {
              promptTokens: 200,
              completionTokens: 50,
              totalTokens: 250,
              cachedTokens: 100,
              cacheCreationTokens: 0,
              estCostUsd: 0.0042,
            },
            metrics: {
              turnCount: 1,
              toolCalls: 0,
              sessionPromptTokens: 200,
              sessionCompletionTokens: 50,
              sessionTotalTokens: 250,
              sessionCachedTokens: 100,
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
        },
      },
    })
    render(<HubShell />)

    expect(screen.queryByText("healthy-browse")).toBeNull()
    expect(screen.queryByText("Diagnose")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Close inspector" }))
    expect(useHubStore.getState().hub.inspectorOpen).toBe(false)

    fireEvent.click(screen.getByRole("button", { name: "Show inspector" }))
    expect(useHubStore.getState().hub.inspectorOpen).toBe(true)
  })

  it("renders inline question choices above the Hub Chat composer and supports submit and cancel", async () => {
    const agent = {
      id: "w-1",
      workspace: WORKSPACE.workspace,
      name: "builder",
      role: "worker",
      state: "active",
      approval_mode: "ask",
      model: "claude-sonnet-4",
      provider: "anthropic",
    }
    const inboxItem = {
      kind: "question",
      workspace: WORKSPACE.workspace,
      agent_id: "w-1",
      agent_name: "builder",
      session_id: "ses-q-inline",
      request_id: "req-q-inline",
      created_at_ms: 20,
      stale: false,
      interrupted: false,
      preview: null,
      questions: [
        {
          header: "Target",
          question: "Which target should run?",
          options: [
            { label: "Staging", description: "Deploy to staging" },
            { label: "Prod", description: "Deploy to prod" },
          ],
          multiple: false,
        },
      ],
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        const payload = url.includes("/api/hub/agents")
          ? [agent]
          : url.includes("/api/hub/inbox") && !url.includes("/questions/")
            ? [inboxItem]
            : bodyFor(url)
        return new Response(JSON.stringify(payload), { status: 200 })
      }),
    )
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        activeChatAgentId: "w-1",
        activeChatSessionId: "ses-q-inline",
        agents: [agent] as never,
        inbox: [inboxItem] as never,
      },
    })
    render(<HubShell />)

    const inlineSection = screen.getByRole("region", {
      name: "Question from builder",
    })
    expect(
      within(inlineSection).getByText("Which target should run?"),
    ).toBeTruthy()
    fireEvent.click(within(inlineSection).getByRole("button", { name: /Prod/ }))
    fireEvent.click(
      within(inlineSection).getByRole("button", { name: "Submit answers" }),
    )

    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const hit = fetchMock.mock.calls.find(([url]) =>
        String(url).includes(
          "/api/hub/inbox/ses-q-inline/questions/req-q-inline",
        ),
      )
      expect(hit).toBeTruthy()
      expect(JSON.parse(String(hit?.[1]?.body))).toEqual({
        answers: [{ header: "Target", selected: ["Prod"] }],
        rerun: false,
        prompt: null,
      })
    })

    const cancelBtn = within(inlineSection).getByRole("button", {
      name: "Cancel question",
    })
    await waitFor(() => expect(cancelBtn.hasAttribute("disabled")).toBe(false))
    fireEvent.click(cancelBtn)

    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const calls = fetchMock.mock.calls.filter(([url]) =>
        String(url).includes(
          "/api/hub/inbox/ses-q-inline/questions/req-q-inline",
        ),
      )
      expect(calls.length).toBe(2)
      expect(JSON.parse(String(calls[1]?.[1]?.body))).toEqual({
        answers: null,
        rerun: false,
        prompt: null,
      })
    })
  })

  it("opens Hub question dialog from Ops and preserves pending question on close", async () => {
    const agent = {
      id: "w-1",
      workspace: WORKSPACE.workspace,
      name: "builder",
      role: "worker",
      state: "active",
      approval_mode: "ask",
      model: "claude-sonnet-4",
      provider: "anthropic",
    }
    const inboxItem = {
      kind: "question",
      workspace: WORKSPACE.workspace,
      agent_id: "w-1",
      agent_name: "builder",
      session_id: "ses-q-ops",
      request_id: "req-q-ops",
      created_at_ms: 20,
      stale: false,
      interrupted: false,
      preview: null,
      questions: [
        {
          header: "Mode",
          question: "Pick a mode",
          options: [{ label: "Fast", description: null }],
          multiple: false,
        },
      ],
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        const payload = url.includes("/api/hub/agents")
          ? [agent]
          : url.includes("/api/hub/inbox") && !url.includes("/questions/")
            ? [inboxItem]
            : bodyFor(url)
        return new Response(JSON.stringify(payload), { status: 200 })
      }),
    )
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "ops",
        activeChatAgentId: "w-1",
        activeChatSessionId: "ses-q-ops",
        agents: [agent] as never,
        inbox: [inboxItem] as never,
      },
    })
    render(<HubShell />)

    const main = document.getElementById("main-content") as HTMLElement
    fireEvent.click(
      within(main).getByRole("button", { name: "Answer question" }),
    )
    expect(useHubStore.getState().hub.activeModal?.kind).toBe("question")
    const dialog = screen.getByRole("dialog")
    expect(within(dialog).getByRole("button", { name: "Fast" })).toBeTruthy()

    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }))
    expect(useHubStore.getState().hub.activeModal).toBeNull()

    const fetchMock = vi.mocked(fetch)
    const questionPosts = fetchMock.mock.calls.filter(([url]) =>
      String(url).includes("/questions/"),
    )
    expect(questionPosts.length).toBe(0)

    fireEvent.click(screen.getByRole("radio", { name: "Chat" }))
    const inlineSection = await screen.findByRole("region", {
      name: "Question from builder",
    })
    expect(
      within(inlineSection).getByRole("button", { name: "Fast" }),
    ).toBeTruthy()
  })

  it("grants env request_access via /decide without requiring a secret value", async () => {
    const envReq = {
      id: "env-access-1",
      workspace: WORKSPACE.workspace,
      worker_id: "w-1",
      worker_name: "builder",
      session_id: "ses-env-1",
      key: "API_TOKEN",
      description: "API token",
      is_secret: true,
      kind: "request_access",
      reason: "Need API access",
      status: "escalated",
      target_agent_id: "w-1",
      decision_note: null,
      decided_by: null,
      created_at_ms: 30,
      updated_at_ms: 30,
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        const payload =
          url.includes("/api/hub/env-requests") && !url.includes("/decide")
            ? [envReq]
            : bodyFor(url)
        return new Response(JSON.stringify(payload), { status: 200 })
      }),
    )
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "ops",
        envRequests: [envReq] as never,
      },
    })
    render(<HubShell />)

    expect(screen.queryByLabelText("Value for API_TOKEN")).toBeNull()
    const main = document.getElementById("main-content") as HTMLElement
    fireEvent.click(within(main).getByRole("button", { name: "Grant access" }))

    await waitFor(() => {
      const fetchMock = vi.mocked(fetch)
      const hit = fetchMock.mock.calls.find(([url]) =>
        String(url).includes("/api/hub/env-requests/env-access-1/decide"),
      )
      expect(hit).toBeTruthy()
      expect(JSON.parse(String(hit?.[1]?.body))).toEqual({ approve: true })
    })
  })

  it("opens HubApprovalDialog from Details, supports once/reason decisions, and auto-closes when resolved concurrently", async () => {
    const longCommand =
      "rm -rf /tmp/extremely-long-command-that-would-otherwise-get-clipped-by-summary " +
      "--preserve-root --verbose --check-details-in-dialog"
    const approvalItem = {
      kind: "approval",
      workspace: WORKSPACE.workspace,
      agent_id: "w-1",
      agent_name: "builder",
      session_id: "ses-app-1",
      request_id: "req-app-1",
      created_at_ms: 20,
      stale: false,
      interrupted: false,
      approval_kind: "tool_call",
      preview: {
        title: "Run cleanup script with full arguments",
        detail: longCommand,
      },
      questions: null,
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        const payload =
          url.includes("/api/hub/inbox") && !url.includes("/approvals/")
            ? [approvalItem]
            : bodyFor(url)
        return new Response(JSON.stringify(payload), { status: 200 })
      }),
    )
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "ops",
        inbox: [approvalItem] as never,
      },
    })
    render(<HubShell />)

    const main = document.getElementById("main-content") as HTMLElement
    fireEvent.click(within(main).getByRole("button", { name: "Details" }))
    const dialog = screen.getByRole("dialog")
    expect(within(dialog).getByText(longCommand)).toBeTruthy()

    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }))
    expect(useHubStore.getState().hub.activeModal).toBeNull()
    expect(
      vi
        .mocked(fetch)
        .mock.calls.filter(([url]) => String(url).includes("/approvals/"))
        .length,
    ).toBe(0)

    fireEvent.click(within(main).getByRole("button", { name: "Details" }))
    const reopened = screen.getByRole("dialog")
    fireEvent.click(within(reopened).getByRole("button", { name: "Reason" }))
    fireEvent.change(within(reopened).getByLabelText("Decline reason"), {
      target: { value: "Needs review" },
    })
    fireEvent.click(
      within(reopened).getByRole("button", { name: "Send decline" }),
    )

    await waitFor(() => {
      const hit = vi
        .mocked(fetch)
        .mock.calls.find(([url]) =>
          String(url).includes("/api/hub/inbox/ses-app-1/approvals/req-app-1"),
        )
      expect(hit).toBeTruthy()
      expect(JSON.parse(String(hit?.[1]?.body))).toEqual({
        decision: {
          type: "decline_with_reason",
          data: { reason: "Needs review" },
        },
        scope: null,
        rerun: false,
        prompt: null,
      })
    })

    fireEvent.click(within(main).getByRole("button", { name: "Details" }))
    const dialogForOnce = screen.getByRole("dialog")
    fireEvent.click(
      within(dialogForOnce).getByRole("button", { name: "Accept once" }),
    )

    await waitFor(() => {
      const calls = vi
        .mocked(fetch)
        .mock.calls.filter(([url]) =>
          String(url).includes("/api/hub/inbox/ses-app-1/approvals/req-app-1"),
        )
      expect(calls.length).toBe(2)
      expect(JSON.parse(String(calls[1]?.[1]?.body))).toEqual({
        decision: { type: "accept" },
        scope: null,
        rerun: false,
        prompt: null,
      })
    })

    fireEvent.click(within(main).getByRole("button", { name: "Details" }))
    expect(screen.getByRole("dialog")).toBeTruthy()

    act(() => {
      useHubStore.getState().dispatch({
        type: "setInboxBundle",
        inbox: [],
        permissionRequests: [],
        envRequests: [],
      })
    })
    expect(screen.queryByRole("dialog")).toBeNull()
  })

  it("displays stale question options in SessionRecoveryDialog, supports Answer & Recover, and auto-closes when resolved concurrently", async () => {
    const staleQuestion = {
      kind: "question",
      workspace: WORKSPACE.workspace,
      agent_id: "w-1",
      agent_name: "builder",
      session_id: "ses-stale-q",
      request_id: "req-stale-q",
      created_at_ms: 10,
      stale: true,
      interrupted: false,
      preview: null,
      questions: [
        {
          header: "Env",
          question: "Which environment should recover?",
          options: [
            { label: "Dev", description: "Local dev" },
            { label: "Prod", description: "Production" },
          ],
          multiple: false,
        },
      ],
    }
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        const payload =
          url.includes("/api/hub/inbox") && !url.includes("/questions/")
            ? [staleQuestion]
            : bodyFor(url)
        return new Response(JSON.stringify(payload), { status: 200 })
      }),
    )
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "ops",
        inbox: [staleQuestion] as never,
      },
    })
    render(<HubShell />)

    const main = document.getElementById("main-content") as HTMLElement
    fireEvent.click(
      within(main).getByRole("button", { name: "Recover session" }),
    )
    const dialog = screen.getByRole("dialog")
    expect(
      within(dialog).getByText("Which environment should recover?"),
    ).toBeTruthy()
    fireEvent.click(within(dialog).getByRole("button", { name: /Dev/ }))
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Answer & Recover" }),
    )

    await waitFor(() => {
      const hit = vi
        .mocked(fetch)
        .mock.calls.find(([url]) =>
          String(url).includes(
            "/api/hub/inbox/ses-stale-q/questions/req-stale-q",
          ),
        )
      expect(hit).toBeTruthy()
      expect(JSON.parse(String(hit?.[1]?.body))).toEqual({
        answers: [{ header: "Env", selected: ["Dev"] }],
        rerun: true,
        prompt: null,
      })
    })

    fireEvent.click(
      within(main).getByRole("button", { name: "Recover session" }),
    )
    expect(screen.getByRole("dialog")).toBeTruthy()

    act(() => {
      useHubStore.getState().dispatch({
        type: "setInboxBundle",
        inbox: [],
        permissionRequests: [],
        envRequests: [],
      })
    })
    expect(screen.queryByRole("dialog")).toBeNull()
  })

  it("shares in-flight busy state across Drawer and Ops, ignores duplicate clicks, and stays busy until refresh resolves", async () => {
    const approvalItem = {
      kind: "approval",
      workspace: WORKSPACE.workspace,
      agent_id: "w-1",
      agent_name: "builder",
      session_id: "ses-sync-1",
      request_id: "req-sync-1",
      created_at_ms: 20,
      stale: false,
      interrupted: false,
      approval_kind: "tool_call",
      preview: { title: "Run tests", detail: "cargo test" },
      questions: null,
    }

    let resolvePost!: (resp: Response) => void
    let resolveInboxRefresh!: (resp: Response) => void
    let inboxCalls = 0
    vi.stubGlobal(
      "fetch",
      vi.fn((input: RequestInfo | URL) => {
        const url = typeof input === "string" ? input : String(input)
        if (url.includes("/api/hub/inbox/ses-sync-1/approvals/req-sync-1")) {
          return new Promise<Response>((resolve) => {
            resolvePost = resolve
          })
        }
        if (url.includes("/api/hub/inbox")) {
          inboxCalls += 1
          if (inboxCalls === 1) {
            return Promise.resolve(
              new Response(JSON.stringify([approvalItem]), { status: 200 }),
            )
          }
          return new Promise<Response>((resolve) => {
            resolveInboxRefresh = resolve
          })
        }
        return Promise.resolve(
          new Response(JSON.stringify(bodyFor(url)), { status: 200 }),
        )
      }),
    )

    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "ops",
        attentionOpen: true,
        inbox: [approvalItem] as never,
      },
    })
    render(<HubShell />)

    const drawer = screen.getByRole("region", { name: "Needs attention" })
    const main = document.getElementById("main-content") as HTMLElement
    const drawerAccept = within(drawer).getByRole("button", { name: "Accept" })
    const opsAccept = within(main).getByRole("button", { name: "Accept" })

    fireEvent.click(drawerAccept)
    fireEvent.click(drawerAccept)
    expect(drawerAccept.hasAttribute("disabled")).toBe(true)
    expect(opsAccept.hasAttribute("disabled")).toBe(true)

    const postCalls = vi
      .mocked(fetch)
      .mock.calls.filter(([url]) =>
        String(url).includes("/api/hub/inbox/ses-sync-1/approvals/req-sync-1"),
      )
    expect(postCalls.length).toBe(1)

    await act(async () => {
      resolvePost(
        new Response(JSON.stringify({ resolved: true, rerun: null }), {
          status: 200,
        }),
      )
      await Promise.resolve()
    })

    expect(drawerAccept.hasAttribute("disabled")).toBe(true)
    expect(opsAccept.hasAttribute("disabled")).toBe(true)

    await act(async () => {
      resolveInboxRefresh(new Response(JSON.stringify([]), { status: 200 }))
      await Promise.resolve()
    })

    await waitFor(() => {
      expect(within(main).queryByRole("button", { name: "Accept" })).toBeNull()
    })
  })

  it("shows 1 of 2 badge for concurrent questions and renders approvals in the inspector", () => {
    const agent = {
      id: "w-1",
      workspace: WORKSPACE.workspace,
      name: "builder",
      role: "worker",
      state: "active",
      approval_mode: "ask",
      model: "claude-sonnet-4",
      provider: "anthropic",
    }
    const q1 = {
      kind: "question",
      workspace: WORKSPACE.workspace,
      agent_id: "w-1",
      agent_name: "builder",
      session_id: "ses-multi-1",
      request_id: "req-q1",
      created_at_ms: 10,
      stale: false,
      interrupted: false,
      preview: null,
      questions: [
        {
          header: "First",
          question: "First question?",
          options: [{ label: "A", description: null }],
          multiple: false,
        },
      ],
    }
    const q2 = {
      kind: "question",
      workspace: WORKSPACE.workspace,
      agent_id: "w-1",
      agent_name: "builder",
      session_id: "ses-multi-1",
      request_id: "req-q2",
      created_at_ms: 20,
      stale: false,
      interrupted: false,
      preview: null,
      questions: [
        {
          header: "Second",
          question: "Second question?",
          options: [{ label: "B", description: null }],
          multiple: false,
        },
      ],
    }
    const app = {
      kind: "approval",
      workspace: WORKSPACE.workspace,
      agent_id: "w-1",
      agent_name: "builder",
      session_id: "ses-multi-1",
      request_id: "req-app-inline",
      created_at_ms: 30,
      stale: false,
      interrupted: false,
      approval_kind: "tool_call",
      preview: { title: "Run build", detail: "cargo build" },
      questions: null,
    }
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        activeChatAgentId: "w-1",
        activeChatSessionId: "ses-multi-1",
        agents: [agent] as never,
        inbox: [q1, q2, app] as never,
      },
    })
    render(<HubShell />)

    const questionSection = screen.getByRole("region", {
      name: "Question from builder",
    })
    expect(within(questionSection).getByText("1 of 2")).toBeTruthy()

    const inspector = screen.getByRole("complementary", {
      name: "Hub inspector",
    })
    expect(
      within(inspector).getByRole("button", { name: "Accept" }),
    ).toBeTruthy()
    expect(
      within(inspector).getByRole("button", { name: "Details" }),
    ).toBeTruthy()
  })

  it("supports clicking, keyboard navigation, and overflow selection in Hub thread tabs", async () => {
    const threads = [
      {
        session_id: "ses-t1",
        agent_id: "orch-1",
        title: "First thread",
        created_at_ms: 1,
        updated_at_ms: 4,
      },
      {
        session_id: "ses-t2",
        agent_id: "orch-1",
        title: "Second thread",
        created_at_ms: 1,
        updated_at_ms: 3,
      },
      {
        session_id: "ses-t3",
        agent_id: "orch-1",
        title: "Third thread",
        created_at_ms: 1,
        updated_at_ms: 2,
      },
      {
        session_id: "ses-t4",
        agent_id: "orch-1",
        title: "Fourth thread",
        created_at_ms: 1,
        updated_at_ms: 1,
      },
    ]
    const agent = {
      id: "orch-1",
      workspace: WORKSPACE.workspace,
      name: "PackVision-secretary",
      role: "orchestrator",
      state: "active",
      approval_mode: "auto",
    }
    vi.stubGlobal(
      "ResizeObserver",
      class {
        private cb: ResizeObserverCallback
        constructor(cb: ResizeObserverCallback) {
          this.cb = cb
        }
        observe(target: Element) {
          Object.defineProperty(target, "clientWidth", {
            configurable: true,
            value: 250,
          })
          this.cb([], this as never)
        }
        unobserve() {}
        disconnect() {}
      },
    )
    const baseFetch = globalThis.fetch
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : String(input)
        if (url === "/api/hub/agents") {
          return new Response(JSON.stringify([agent]), { status: 200 })
        }
        if (url === "/api/hub/agents/orch-1/threads") {
          return new Response(
            JSON.stringify({ agent_id: "orch-1", threads }),
            { status: 200 },
          )
        }
        if (url.includes("/api/hub/sessions/") && url.includes("/events")) {
          const match = /\/api\/hub\/sessions\/([^/]+)\/events/.exec(url)
          return new Response(
            JSON.stringify({
              session_id: match?.[1] ?? "ses-t1",
              live: true,
              status: "idle",
              provider: "anthropic",
              model: "claude-sonnet-4",
              entries: [],
              streaming_text: "",
              streaming_reasoning: "",
              total_entries: 0,
              has_more: false,
              next_before: null,
            }),
            { status: 200 },
          )
        }
        return baseFetch(input, init)
      }),
    )

    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        activeChatAgentId: "orch-1",
        activeChatSessionId: "ses-t1",
        agents: [agent] as never,
        threadsByAgent: { "orch-1": threads as never },
      },
    })
    render(<HubShell />)

    const tablist = await screen.findByRole("tablist", {
      name: "Agent threads",
    })
    expect(screen.getByRole("button", { name: "Thread" })).toBeTruthy()
    expect(
      within(tablist).getByRole("tab", { name: "First thread" }),
    ).toBeTruthy()
    expect(
      within(tablist).getByRole("tab", { name: "Second thread" }),
    ).toBeTruthy()
    expect(
      within(tablist).queryByRole("tab", { name: "Fourth thread" }),
    ).toBeNull()

    fireEvent.click(
      within(tablist).getByRole("tab", { name: "Second thread" }),
    )
    expect(useHubStore.getState().hub.activeChatSessionId).toBe("ses-t2")

    fireEvent.keyDown(tablist, { key: "ArrowRight" })
    expect(useHubStore.getState().hub.activeChatSessionId).toBe("ses-t3")

    fireEvent.keyDown(tablist, { key: "ArrowLeft" })
    expect(useHubStore.getState().hub.activeChatSessionId).toBe("ses-t2")

    fireEvent.click(
      screen.getByRole("button", { name: "Show 2 hidden threads" }),
    )
    fireEvent.click(await screen.findByText("Fourth thread"))
    expect(useHubStore.getState().hub.activeChatSessionId).toBe("ses-t4")
  })

  it("hides steer controls and explains waiting state on an empty session while another thread runs", async () => {
    const agent = {
      id: "orch-1",
      workspace: WORKSPACE.workspace,
      name: "PackVision-secretary",
      role: "orchestrator",
      state: "active",
      approval_mode: "auto",
    }
    const threads = [
      {
        session_id: "ses-empty",
        agent_id: "orch-1",
        title: null,
        created_at_ms: 2,
        updated_at_ms: 2,
      },
      {
        session_id: "ses-busy",
        agent_id: "orch-1",
        title: "Running thread",
        created_at_ms: 1,
        updated_at_ms: 1,
      },
    ]
    const runs = [
      {
        id: "run-active",
        agent_id: "orch-1",
        trigger_id: null,
        task_id: null,
        parent_run_id: null,
        session_id: "ses-busy",
        prompt: "working",
        origin: "manual",
        state: "running",
        parked_reason: null,
        started_at_ms: 10,
        ended_at_ms: null,
        last_event_at_ms: 10,
        est_cost_usd: null,
        error: null,
      },
      {
        id: "run-queued",
        agent_id: "orch-1",
        trigger_id: null,
        task_id: null,
        parent_run_id: null,
        session_id: "ses-empty",
        prompt: "queued prompt",
        origin: "manual",
        state: "queued",
        parked_reason: null,
        started_at_ms: 20,
        ended_at_ms: null,
        last_event_at_ms: 20,
        est_cost_usd: null,
        error: null,
      },
    ]
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        activeChatAgentId: "orch-1",
        activeChatSessionId: "ses-empty",
        agents: [agent] as never,
        runs: runs as never,
        threadsByAgent: { "orch-1": threads as never },
      },
    })
    render(<HubShell />)

    expect(screen.getByText("queued prompt")).toBeTruthy()
    expect(screen.queryByLabelText("Steer queued prompt 1")).toBeNull()
    expect(
      screen.getByText(
        "PackVision-secretary is running on another thread — queued prompts will start once it finishes.",
      ),
    ).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Open active thread" }))
    expect(useHubStore.getState().hub.activeChatSessionId).toBe("ses-busy")
  })

  it("does not leak queued runs into a blank + Thread composer and updates runs/threads on submit", async () => {
    const agent = {
      id: "orch-1",
      workspace: WORKSPACE.workspace,
      name: "PackVision-secretary",
      role: "orchestrator",
      state: "active",
      approval_mode: "auto",
    }
    const existingThreads = [
      {
        session_id: "ses-empty",
        agent_id: "orch-1",
        title: null,
        created_at_ms: 1,
        updated_at_ms: 1,
      },
      {
        session_id: "ses-other",
        agent_id: "orch-1",
        title: "Other thread",
        created_at_ms: 1,
        updated_at_ms: 1,
      },
    ]
    const otherQueuedRun = {
      id: "run-other-queued",
      agent_id: "orch-1",
      trigger_id: null,
      task_id: null,
      parent_run_id: null,
      session_id: "ses-other",
      prompt: "do not leak me",
      origin: "manual",
      state: "queued",
      parked_reason: null,
      started_at_ms: 10,
      ended_at_ms: null,
      last_event_at_ms: 10,
      est_cost_usd: null,
      error: null,
    }
    const submittedRun = {
      id: "run-submitted",
      agent_id: "orch-1",
      trigger_id: null,
      task_id: null,
      parent_run_id: null,
      session_id: "ses-empty",
      prompt: "new prompt",
      origin: "manual",
      state: "queued",
      parked_reason: null,
      started_at_ms: 20,
      ended_at_ms: null,
      last_event_at_ms: 20,
      est_cost_usd: null,
      error: null,
    }
    let promptSubmitted = false
    const baseFetch = globalThis.fetch
    const fetchMock = vi.fn(
      async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : String(input)
        if (url === "/api/hub/agents") {
          return new Response(JSON.stringify([agent]), { status: 200 })
        }
        if (url === "/api/hub/runs?limit=200") {
          return new Response(JSON.stringify([otherQueuedRun]), { status: 200 })
        }
        if (url === "/api/hub/agents/orch-1/threads") {
          return new Response(
            JSON.stringify({
              agent_id: "orch-1",
              threads: promptSubmitted
                ? [
                    { ...existingThreads[0], title: "new prompt" },
                    existingThreads[1],
                  ]
                : existingThreads,
            }),
            { status: 200 },
          )
        }
        if (url === "/api/hub/sessions/ses-empty/prompt") {
          promptSubmitted = true
          return new Response(
            JSON.stringify({ session_id: "ses-empty", run: submittedRun }),
            { status: 202 },
          )
        }
        if (url.startsWith("/api/hub/sessions/ses-empty/events")) {
          return new Response(
            JSON.stringify({
              session_id: "ses-empty",
              live: true,
              status: "idle",
              provider: "anthropic",
              model: "claude-sonnet-4",
              entries: [],
              streaming_text: "",
              streaming_reasoning: "",
              total_entries: 0,
              has_more: false,
              next_before: null,
            }),
            { status: 200 },
          )
        }
        return baseFetch(input, init)
      },
    )
    vi.stubGlobal("fetch", fetchMock)

    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        activeChatAgentId: "orch-1",
        activeChatSessionId: null,
        chatThreadSelection: "new",
        agents: [agent] as never,
        runs: [otherQueuedRun] as never,
        threadsByAgent: { "orch-1": existingThreads as never },
      },
    })
    render(<HubShell />)

    expect(screen.queryByText("do not leak me")).toBeNull()

    act(() => {
      useHubStore.getState().dispatch({
        type: "openChatSession",
        sessionId: "ses-empty",
        agentId: "orch-1",
      })
    })

    const textarea = await screen.findByLabelText("Prompt composer")
    fireEvent.change(textarea, { target: { value: "new prompt" } })
    fireEvent.keyDown(textarea, { key: "Enter" })

    await waitFor(() => {
      expect(
        useHubStore.getState().hub.runs.some((r) => r.id === "run-submitted"),
      ).toBe(true)
      expect(screen.getByRole("tab", { name: "new prompt, queued" })).toBeTruthy()
    })
  })

  it("refreshes transcript immediately when steering draft or queued prompt in Hub chat", async () => {
    const agent = {
      id: "orch-1",
      workspace: WORKSPACE.workspace,
      name: "PackVision-secretary",
      role: "orchestrator",
      state: "active",
      approval_mode: "auto",
      tool_profile: "full",
      provider: "openai",
      model: "gpt-5",
      effort: null,
      temperature: null,
      max_turns: 10,
      max_session_tokens: null,
      max_cost_usd: null,
      cost_window: "daily",
      notify_manager: "on_finish",
      workspace_isolation: "shared",
      instructions: null,
      created_at_ms: 1,
      updated_at_ms: 1,
    }
    const activeRun = {
      id: "run-active",
      agent_id: "orch-1",
      trigger_id: null,
      task_id: null,
      parent_run_id: null,
      session_id: "ses-busy",
      prompt: "working",
      origin: "manual",
      state: "running",
      parked_reason: null,
      started_at_ms: 10,
      ended_at_ms: null,
      last_event_at_ms: 10,
      est_cost_usd: null,
      error: null,
    }
    const queuedRun = {
      id: "run-queued",
      agent_id: "orch-1",
      trigger_id: null,
      task_id: null,
      parent_run_id: null,
      session_id: "ses-busy",
      prompt: "queued follow-up",
      origin: "manual",
      state: "queued",
      parked_reason: null,
      started_at_ms: 20,
      ended_at_ms: null,
      last_event_at_ms: 20,
      est_cost_usd: null,
      error: null,
    }
    const entries: Array<Record<string, unknown>> = [
      {
        type: "user",
        data: { id: "u-0", text: "working", atMs: 10 },
      },
    ]
    const baseFetch = globalThis.fetch
    const fetchMock = vi.fn(
      async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : String(input)
        if (url === "/api/hub/agents") {
          return new Response(JSON.stringify([agent]), { status: 200 })
        }
        if (url === "/api/hub/runs?limit=200") {
          return new Response(JSON.stringify([activeRun, queuedRun]), {
            status: 200,
          })
        }
        if (url === "/api/hub/agents/orch-1/threads") {
          return new Response(
            JSON.stringify({
              agent_id: "orch-1",
              threads: [
                {
                  session_id: "ses-busy",
                  agent_id: "orch-1",
                  title: "Running thread",
                  created_at_ms: 1,
                  updated_at_ms: 1,
                },
              ],
            }),
            { status: 200 },
          )
        }
        if (url === "/api/hub/runs/run-active/amend") {
          entries.push({
            type: "user",
            data: { id: "u-draft", text: "steer draft now", atMs: 15 },
          })
          return new Response(JSON.stringify(activeRun), { status: 200 })
        }
        if (url === "/api/hub/runs/run-queued/steer-queued") {
          entries.push({
            type: "user",
            data: { id: "u-queued", text: "queued follow-up", atMs: 25 },
          })
          return new Response(
            JSON.stringify({ ...queuedRun, state: "cancelled", ended_at_ms: 25 }),
            { status: 200 },
          )
        }
        if (url.startsWith("/api/hub/sessions/ses-busy/events")) {
          return new Response(
            JSON.stringify({
              session_id: "ses-busy",
              live: true,
              status: "running",
              provider: "openai",
              model: "gpt-5",
              entries,
              streaming_text: "",
              streaming_reasoning: "",
              total_entries: entries.length,
              has_more: false,
              next_before: null,
            }),
            { status: 200 },
          )
        }
        return baseFetch(input, init)
      },
    )
    vi.stubGlobal("fetch", fetchMock)

    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        activeChatAgentId: "orch-1",
        activeChatSessionId: "ses-busy",
        agents: [agent] as never,
        runs: [activeRun, queuedRun] as never,
        threadsByAgent: {
          "orch-1": [
            {
              session_id: "ses-busy",
              agent_id: "orch-1",
              title: "Running thread",
              created_at_ms: 1,
              updated_at_ms: 1,
            },
          ] as never,
        },
      },
    })
    render(<HubShell />)

    const textarea = await screen.findByLabelText("Prompt composer")
    fireEvent.change(textarea, { target: { value: "steer draft now" } })
    fireEvent.click(screen.getByTitle("Steer running turn with current draft"))

    await waitFor(() => {
      expect(screen.getByText("steer draft now")).toBeTruthy()
      expect((textarea as HTMLTextAreaElement).value).toBe("")
    })

    fireEvent.click(screen.getByLabelText("Steer queued prompt 1"))

    await waitFor(() => {
      expect(screen.queryByLabelText("Steer queued prompt 1")).toBeNull()
      expect(
        useHubStore.getState().hub.runs.find((r) => r.id === "run-queued")
          ?.state,
      ).toBe("cancelled")
      expect(screen.getAllByText("queued follow-up").length).toBeGreaterThan(0)
    })
  })
})
