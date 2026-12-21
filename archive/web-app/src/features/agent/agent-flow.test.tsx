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

import type { SnapshotResponse } from "@/protocol/generated"

import { TooltipProvider } from "@/components/ui/tooltip.tsx"
import { useAgentStore } from "@/state/agent-store.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"

import { AgentWorkbench } from "./agent-workbench.tsx"
import { drainNextQueuedPrompt } from "./use-agent-actions.ts"

if (
  typeof window !== "undefined" &&
  !window.HTMLElement.prototype.scrollIntoView
) {
  window.HTMLElement.prototype.scrollIntoView = () => {}
}

function makeSnapshot(status: "idle" | "running" = "idle"): SnapshotResponse {
  return {
    sessions: [
      {
        id: "sess-1",
        title: "Main session",
        backend: { type: "native" },
        provider: "anthropic",
        model: "claude-sonnet-4",
        approvalMode: "ask",
        status,
        activeTurnId: status === "running" ? "turn-1" : null,
        activeTool: null,
        turnStartedAtMs: null,
        userShellRunning: false,
        effort: "medium",
        temperature: null,
        transient: false,
        shellRuns: [],
      },
    ],
    activeSessionId: "sess-1",
    hostInfo: {
      workspaceRoot: "/repo/demo",
      gitBranch: "main",
      acpPresets: [],
      agents: [
        {
          id: "reviewer",
          source: "workspace",
          description: "Code reviewer",
          model: null,
        },
      ],
      skills: [{ id: "goal", source: "builtin", description: "Goal runner" }],
      mcpServers: [
        {
          name: "local-trusted",
          kind: "stdio",
          enabled: true,
          status: "needsTrust",
          tools: [],
          detail: "SHA-256 hash not trusted yet",
        },
        {
          name: "broken-mcp",
          kind: "http",
          enabled: true,
          status: "failed",
          tools: [],
          detail: "connection refused on port 9999",
        },
      ],
      enabledTools: [],
      hooksCount: 0,
      updateAvailable: null,
      installHint: "",
      settings: {
        theme: {
          background: "#14171a",
          surface: "#1a1e22",
          surfaceHigh: "#22272c",
          text: "#e6e9ed",
          muted: "#98a1ab",
          faint: "#6b747e",
          accent: "#6aa9a0",
          interactive: "#7aa7d4",
          border: "#2a2f35",
          error: "#d97b83",
          warning: "#d9a05b",
          success: "#7fb88f",
          info: "#6c9fb5",
          diffAdded: "#6fae94",
          diffRemoved: "#c46a72",
          diffContext: "#7d8590",
          codeFunction: "#b08cc4",
        },
        rawTheme: {
          background: null,
          surface: null,
          surfaceHigh: null,
          text: null,
          muted: null,
          faint: null,
          accent: null,
          interactive: null,
          border: null,
          error: null,
          warning: null,
          success: null,
          info: null,
          diffAdded: null,
          diffRemoved: null,
          diffContext: null,
          codeFunction: null,
        },
        context: { effortLevels: ["low", "medium", "high"] },
        session: {},
        sandbox: {},
        permissionsSummary: [],
        configWritable: true,
      },
    },
    fileChanges: [],
    eventId: 1,
  }
}

describe("AgentFlow", () => {
  const fetchSpy = vi.fn()

  beforeEach(() => {
    useAgentStore.getState().reset()
    useWorkbenchStore.getState().reset()
    fetchSpy.mockReset()
    fetchSpy.mockImplementation(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString()
      if (url.endsWith("/providers")) {
        return Response.json({ providers: [], models: [] })
      }
      if (url.includes("/api/fs/list")) {
        return Response.json({
          currentPath: "/repo/demo",
          parentPath: "/repo",
          homePath: "/home/dev",
          shortcuts: [{ label: "Home", path: "/home/dev" }],
          entries: [
            { name: "src", path: "/repo/demo/src", kind: "dir" },
            { name: "main.rs", path: "/repo/demo/main.rs", kind: "file" },
            { name: "README.md", path: "/repo/demo/README.md", kind: "file" },
          ],
        })
      }
      if (url.endsWith("/apply-skill")) {
        return new Response(JSON.stringify({ ok: true }), { status: 200 })
      }
      if (url.endsWith("/prompt")) {
        return new Response(
          JSON.stringify({ accepted: true, sessionId: "sess-1" }),
          { status: 200 },
        )
      }
      if (url.includes("/approvals/")) {
        return new Response(JSON.stringify({ ok: true }), { status: 200 })
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 })
    })
    vi.stubGlobal("fetch", fetchSpy)
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  function mountWorkbench() {
    return render(
      <TooltipProvider>
        <AgentWorkbench />
      </TooltipProvider>,
    )
  }

  it("updates the sidebar title and activity from the live session even after hiding its tab", () => {
    const snapshot = makeSnapshot()
    const session = { ...snapshot.sessions[0]!, title: null }
    const { dispatch } = useAgentStore.getState()
    dispatch({
      type: "applySnapshot",
      snapshot: { ...snapshot, sessions: [session] },
    })
    mountWorkbench()

    const rail = screen.getByRole("complementary", { name: "Sessions sidebar" })
    expect(rail.textContent).toContain(session.id)

    act(() => {
      dispatch({
        type: "applyViewEvent",
        event: {
          type: "sessionUpdated",
          data: {
            session: { ...session, title: "First prompt", status: "running" },
          },
        },
      })
      dispatch({ type: "hideSessionTab", sessionId: session.id })
    })
    const row = within(rail).getByText("First prompt").closest("button")!
    expect(within(row).getByText("Running")).toBeTruthy()
    expect(useAgentStore.getState().agent.activeSessionId).toBeNull()

    act(() =>
      dispatch({
        type: "applyViewEvent",
        event: {
          type: "sessionUpdated",
          data: {
            session: {
              ...session,
              title: "First prompt",
              status: "waitingApproval",
            },
          },
        },
      }),
    )
    expect(row.textContent).toContain("Needs approval")

    act(() =>
      dispatch({
        type: "applyViewEvent",
        event: {
          type: "turnCompleted",
          data: { sessionId: session.id, turnId: "turn-1", reason: "done" },
        },
      }),
    )
    expect(row.textContent).not.toMatch(/Needs approval|Running/)
  })

  it("opens the current model and provider controls from the composer", async () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot() })
    mountWorkbench()

    expect(screen.getByRole("heading", { name: "Main session" })).toBeTruthy()
    fireEvent.click(
      screen.getByRole("button", {
        name: "Model: claude-sonnet-4, effort: medium",
      }),
    )
    expect(useWorkbenchStore.getState().wb.activeModal).toEqual({
      kind: "modelPicker",
    })
    await waitFor(() =>
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/providers",
        expect.anything(),
      ),
    )
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" })
    await waitFor(() =>
      expect(useWorkbenchStore.getState().wb.activeModal).toBeNull(),
    )
    fireEvent.click(screen.getByRole("button", { name: "Provider: anthropic" }))
    expect(useWorkbenchStore.getState().wb.activeModal).toEqual({
      kind: "providers",
      providerId: "anthropic",
    })
  })

  it("opens diagnostics from a closed inspector and shows reported cache data without guessing missing values", () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot() })
    const metrics = useAgentStore.getState().agent.sessionTabs["sess-1"].metrics
    useAgentStore.getState().dispatch({
      type: "applyViewEvent",
      event: {
        type: "usageUpdated",
        data: {
          sessionId: "sess-1",
          usage: {
            promptTokens: 100,
            cachedTokens: 25,
            cacheCreationTokens: 0,
          },
          metrics,
        },
      },
      eventId: 2,
    })
    useWorkbenchStore
      .getState()
      .dispatch({ type: "toggleInspector", open: false })
    useWorkbenchStore
      .getState()
      .dispatch({ type: "toggleDiagnose", open: false })
    mountWorkbench()

    expect(
      screen.queryByRole("button", { name: "Session diagnostics" }),
    ).toBeNull()
    expect(screen.queryByText("Diagnose")).toBeNull()
    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.change(textarea, { target: { value: "/diagnose" } })
    fireEvent.keyDown(textarea, { key: "Enter" })
    expect(useWorkbenchStore.getState().wb.diagnoseOpen).toBe(true)
    expect(useWorkbenchStore.getState().wb.inspectorOpen).toBe(false)

    fireEvent.change(textarea, { target: { value: "/diagnose" } })
    fireEvent.keyDown(textarea, { key: "Enter" })
    expect(useWorkbenchStore.getState().wb.diagnoseOpen).toBe(false)
    expect(fetchSpy).not.toHaveBeenCalled()
  })

  it("adds a starter prompt to the existing draft without running it", () => {
    const snapshot = makeSnapshot()
    const dispatch = useAgentStore.getState().dispatch
    dispatch({ type: "applySnapshot", snapshot })
    dispatch({
      type: "applySessionDetail",
      detail: {
        summary: snapshot.sessions[0],
        entries: [],
        streamingText: "",
        streamingReasoning: "",
        pendingApprovals: [],
        pendingQuestions: [],
        usage: {},
        metrics: useAgentStore.getState().agent.sessionTabs["sess-1"].metrics,
      },
    })
    mountWorkbench()
    const textarea =
      screen.getByLabelText<HTMLTextAreaElement>("Prompt composer")
    fireEvent.change(textarea, {
      target: { value: "Focus on the browser UI." },
    })
    fireEvent.click(screen.getByRole("button", { name: /^Explore codebase/ }))
    expect(textarea.value).toBe(
      "Focus on the browser UI.\n\nSummarize the architecture and key crates in this repository.",
    )
    expect(document.activeElement).toBe(textarea)
    expect(fetchSpy).not.toHaveBeenCalled()
  })

  it("applies @goal chip and strips token from submitted prompt while keeping display text", async () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot("idle") })
    mountWorkbench()

    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.change(textarea, {
      target: { value: "@goal run the verification suite" },
    })

    expect(screen.getByText("@skill/goal")).toBeTruthy()
    fireEvent.keyDown(textarea, { key: "Enter" })

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-1/apply-skill",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({ name: "goal" }),
        }),
      )
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-1/prompt",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            prompt: "run the verification suite",
            display: "@goal run the verification suite",
          }),
        }),
      )
    })
  })

  it("surfaces an attachment notice returned with the prompt response", async () => {
    const toast = await import("sonner")
    const warning = vi.spyOn(toast.toast, "warning").mockImplementation(() => "")
    fetchSpy.mockImplementation(async (input: RequestInfo | URL) => {
      const url = String(input)
      if (url.endsWith("/prompt")) {
        return new Response(
          JSON.stringify({
            accepted: true,
            sessionId: "sess-1",
            attachmentNotices: ["Attached image shot.png was not sent: the file was not found."],
          }),
          { status: 200 },
        )
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 })
    })
    useAgentStore.getState().dispatch({ type: "applySnapshot", snapshot: makeSnapshot() })
    mountWorkbench()

    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.change(textarea, { target: { value: "look at this" } })
    fireEvent.keyDown(textarea, { key: "Enter" })

    await waitFor(() => {
      expect(warning).toHaveBeenCalledWith(
        "Attached image shot.png was not sent: the file was not found.",
      )
    })
    warning.mockRestore()
  })

  it("queues prompts while running and drains FIFO when session turns idle", async () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot("running") })
    mountWorkbench()

    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.change(textarea, { target: { value: "queued follow-up" } })
    fireEvent.keyDown(textarea, { key: "Enter" })

    expect(useWorkbenchStore.getState().wb.pendingQueue["sess-1"]?.length).toBe(
      1,
    )
    expect(screen.getByText("queued follow-up")).toBeTruthy()

    useAgentStore.getState().dispatch({
      type: "applyViewEvent",
      event: {
        type: "turnCompleted",
        data: { sessionId: "sess-1", turnId: "turn-1", reason: "completed" },
      },
      eventId: 2,
    })

    await drainNextQueuedPrompt("sess-1")

    await waitFor(() => {
      expect(
        useWorkbenchStore.getState().wb.pendingQueue["sess-1"]?.length,
      ).toBe(0)
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-1/prompt",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            prompt: "queued follow-up",
            display: "queued follow-up",
          }),
        }),
      )
    })
  })

  it("opens ApprovalDialog on approvalRequested and submits y keyboard shortcut", async () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot("running") })
    useAgentStore.getState().dispatch({
      type: "applyViewEvent",
      event: {
        type: "approvalRequested",
        data: {
          sessionId: "sess-1",
          request: {
            requestId: "req-42",
            turnId: "turn-1",
            kind: "toolCall",
            title: "Run cargo test",
            detail: "cargo test -p meerai-web",
            effect: null,
          },
        },
      },
      eventId: 2,
    })

    mountWorkbench()
    expect(screen.getByText("Run cargo test")).toBeTruthy()

    fireEvent.keyDown(window, { key: "y" })

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-1/approvals/req-42",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({ decision: { type: "accept" }, scope: "turn" }),
        }),
      )
    })
  })

  it("keeps MCP needs trust and failed statuses plus error detail text visible", () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot("idle") })
    useWorkbenchStore
      .getState()
      .dispatch({ type: "openModal", modal: { kind: "mcpServers" } })

    mountWorkbench()

    expect(screen.getAllByText("needs trust").length).toBeGreaterThan(0)
    expect(screen.getAllByText("failed").length).toBeGreaterThan(0)
    expect(
      screen.getAllByText("connection refused on port 9999").length,
    ).toBeGreaterThan(0)
  })

  it("attaches and removes files and directories in Agent composer and sends them on submit", async () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot("idle") })
    useWorkbenchStore.getState().dispatch({
      type: "setWorkspaceFiles",
      files: ["src/main.rs", "README.md"],
      dirs: ["src"],
    })
    mountWorkbench()

    fireEvent.click(
      screen.getByRole("button", { name: "Attach files or directories" }),
    )
    await waitFor(() => {
      expect(screen.getByText("src/")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("src/"))
    fireEvent.click(screen.getByText("main.rs"))
    fireEvent.click(screen.getByText("README.md"))
    fireEvent.click(screen.getByRole("button", { name: "Done" }))

    expect(screen.getByText("src/")).toBeTruthy()
    expect(screen.getByText("main.rs")).toBeTruthy()
    expect(screen.getByText("README.md")).toBeTruthy()

    fireEvent.click(
      screen.getByRole("button", { name: "Remove /repo/demo/README.md" }),
    )
    expect(screen.queryByText("README.md")).toBeNull()

    const textarea = screen.getByLabelText("Prompt composer")
    fireEvent.change(textarea, { target: { value: "inspect attachments" } })
    fireEvent.keyDown(textarea, { key: "Enter" })

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-1/prompt",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            prompt: "inspect attachments",
            display: "inspect attachments",
            attachments: [
              { path: "/repo/demo/src", kind: "dir" },
              { path: "/repo/demo/main.rs", kind: "file" },
            ],
          }),
        }),
      )
    })
  })

  it("renders Diagnose stats in the right sidebar without a context window progress bar", () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot("idle") })
    useAgentStore.getState().dispatch({
      type: "applyViewEvent",
      event: {
        type: "contextUpdated",
        data: {
          sessionId: "sess-1",
          breakdown: {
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
        },
      },
      eventId: 2,
    })
    useAgentStore.getState().dispatch({
      type: "applyViewEvent",
      event: {
        type: "usageUpdated",
        data: {
          sessionId: "sess-1",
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
            lastTurnMs: 12_400,
            tokensPerSec: 42.53,
          },
        },
      },
      eventId: 3,
    })

    useWorkbenchStore
      .getState()
      .dispatch({ type: "toggleInspector", open: true })
    mountWorkbench()

    const inspector = screen.getByRole("complementary", {
      name: "Workspace inspector",
    })
    expect(inspector.querySelector('[role="progressbar"]')).toBeNull()
    expect(screen.queryByText("Diagnose")).toBeNull()
    expect(screen.queryByText("Estimated cost")).toBeNull()
  })

  it("does not render live turn diagnostics inside WorkspaceInspector", () => {
    const now = Date.now()
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: makeSnapshot("running") })
    useAgentStore.getState().dispatch({
      type: "applyViewEvent",
      event: {
        type: "turnActivityUpdated",
        data: {
          sessionId: "sess-1",
          activity: {
            turnId: "turn-1",
            step: 3,
            phase: "llmWaiting",
            detail: "openai",
            phaseStartedAtMs: now - 12_000,
            llmMs: 45_000,
            toolMs: 1_500,
            llmRequests: 3,
            llmRetries: 1,
            toolCalls: 2,
            lastProviderEventAtMs: now - 8_000,
            lastRetryError: "503 Service Unavailable",
            stream: {
              rawFrames: 1,
              firstFrameMs: 1_200,
              firstFrameEvent: "message_start",
              lastFrameEvent: "message_start",
            },
          },
        },
      },
      eventId: 2,
    })

    useWorkbenchStore
      .getState()
      .dispatch({ type: "toggleInspector", open: true })
    mountWorkbench()

    expect(screen.queryByText("Diagnose")).toBeNull()
    expect(screen.queryByText("Wire / TTFT")).toBeNull()
  })
})
