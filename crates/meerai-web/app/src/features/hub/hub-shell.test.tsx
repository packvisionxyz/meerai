// @vitest-environment jsdom
import {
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
  if (url.includes("/api/hub/workspaces/memories")) return { memories: [] }
  if (url.includes("/api/hub/workspaces/catalog")) {
    return {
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
        notify_completions: false,
        allow_chat: false,
        poll_timeout_secs: 25,
        connected: false,
      },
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
    expect(attention.getAttribute("aria-expanded")).toBe("false")

    fireEvent.click(attention)
    expect(useHubStore.getState().hub.attentionOpen).toBe(true)
    expect(screen.getByRole("region", { name: "Needs attention" })).toBeTruthy()

    fireEvent.click(
      screen.getByRole("button", { name: "Close attention panel" }),
    )
    expect(useHubStore.getState().hub.attentionOpen).toBe(false)
    expect(screen.queryByRole("region", { name: "Needs attention" })).toBeNull()
  })

  it("docks the attention panel beside the content column, not inside it", () => {
    seed()
    render(<HubShell />)
    fireEvent.click(
      screen.getByRole("button", { name: "Needs attention: none pending" }),
    )

    const panel = screen.getByRole("region", { name: "Needs attention" })
    const main = document.getElementById("main-content")
    expect(main).toBeTruthy()
    expect(main?.contains(panel)).toBe(false)
    expect(panel.parentElement).toBe(main?.parentElement)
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

  it("opens the question session in chat and closes the attention drawer on Answer question", () => {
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
                id: "q1",
                header: "Port",
                question: "Which port?",
                options: [],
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

  it("denies an env request from HubChatView inline Requests sidebar", async () => {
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

  it("dismisses a failed_run from AttentionDrawer via POST /api/hub/runs/<id>/dismiss", async () => {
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

  it("shows Diagnose stats in the HubChatView right sidebar for the active session", async () => {
    useHubStore.setState({
      hub: {
        ...createInitialHubState(),
        workspaces: [WORKSPACE] as never,
        selectedWorkspace: WORKSPACE.workspace,
        activeTab: "chat",
        attentionOpen: false,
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
        activeChatSessionId: "ses-chat-1",
        sessionViews: {
          "ses-chat-1": {
            sessionId: "ses-chat-1",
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
              cachedTokens: 150,
              cacheCreationTokens: 20,
              estCostUsd: 0.0042,
            },
            metrics: {
              turnCount: 1,
              toolCalls: 0,
              sessionPromptTokens: 200,
              sessionCompletionTokens: 50,
              sessionTotalTokens: 250,
              sessionCachedTokens: 150,
              sessionCacheCreationTokens: 20,
            },
            context: {
              contextWindowTokens: 1_048_576,
              highWatermarkTokens: 786_432,
              estimatedTotalTokens: 21_050,
              systemPromptTokens: 2_000,
              toolSchemasTokens: 1_500,
              memoryTokens: 500,
              userMessagesTokens: 5_000,
              assistantTokens: 6_000,
              toolResultsTokens: 6_050,
              reasoningTokens: 0,
              compactionSummaryTokens: 0,
              spilledBlobCount: 0,
              clearedToolResultsCount: 0,
              pinnedTurnIds: [],
              turnIds: [],
              turnsInVerbatimWindow: 1,
              verbatimWindowTurns: 4,
              reasoningPruning: true,
              clearOldToolResults: true,
              spilledBlobs: [],
              lastPromptCachedTokens: null,
            },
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

    expect(await screen.findByText("Estimated cost")).toBeTruthy()
    expect(screen.getByText("$0.0042")).toBeTruthy()
    expect(screen.getByText("21,050 / 1,048,576")).toBeTruthy()
  })
})
