// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type { SnapshotResponse } from "@/protocol/generated"

import { TooltipProvider } from "@/components/ui/tooltip.tsx"
import { useAgentStore } from "@/state/agent-store.ts"
import { PENDING_SESSION_KEY } from "@/state/workbench-reducer.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"

import { AgentWorkbench } from "./agent-workbench.tsx"

if (
  typeof window !== "undefined" &&
  !window.HTMLElement.prototype.scrollIntoView
) {
  window.HTMLElement.prototype.scrollIntoView = () => {}
}

const emptySnapshot: SnapshotResponse = {
  sessions: [],
  activeSessionId: null,
  hostInfo: null,
  fileChanges: [],
  eventId: 1,
}

function newSession() {
  return {
    id: "sess-new",
    title: null,
    backend: { type: "native" as const },
    provider: "anthropic",
    model: "m",
    approvalMode: "ask" as const,
    status: "idle" as const,
    activeTurnId: null,
    activeTool: null,
    turnStartedAtMs: null,
    userShellRunning: false,
    effort: "medium" as const,
    temperature: null,
    transient: false,
    shellRuns: [],
  }
}

describe("lazy session creation", () => {
  const fetchSpy = vi.fn()

  beforeEach(() => {
    useAgentStore.getState().reset()
    useWorkbenchStore.getState().reset()
    fetchSpy.mockReset()
    fetchSpy.mockImplementation(
      async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString()
        if (url === "/api/sessions" && init?.method === "POST") {
          return Response.json({ session: newSession() }, { status: 201 })
        }
        if (url.endsWith("/prompt")) {
          return Response.json(
            { accepted: true, sessionId: "sess-new" },
            { status: 200 },
          )
        }
        if (url.endsWith("/sessions/history")) {
          return Response.json({ sessions: [] }, { status: 200 })
        }
        if (url.endsWith("/workspace/files")) {
          return Response.json({ files: [], dirs: [] }, { status: 200 })
        }
        if (url.endsWith("/workspace/changes")) {
          return Response.json([], { status: 200 })
        }
        return Response.json({ ok: true }, { status: 200 })
      },
    )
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

  it("shows Start a conversation with an enabled composer when no session exists", () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: emptySnapshot })
    mountWorkbench()

    expect(screen.getByText("Start a conversation")).toBeTruthy()
    const textarea =
      screen.getByLabelText<HTMLTextAreaElement>("Prompt composer")
    expect(textarea.disabled).toBe(false)
    expect(fetchSpy).not.toHaveBeenCalled()
  })

  it("creates a session and submits the first message", async () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: emptySnapshot })
    mountWorkbench()

    const textarea =
      screen.getByLabelText<HTMLTextAreaElement>("Prompt composer")
    fireEvent.change(textarea, { target: { value: "first message" } })
    fireEvent.keyDown(textarea, { key: "Enter" })

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions",
        expect.objectContaining({ method: "POST" }),
      )
    })
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-new/prompt",
        expect.anything(),
      )
    })
    expect(useAgentStore.getState().agent.activeSessionId).toBe("sess-new")
    expect(
      useWorkbenchStore.getState().wb.drafts[PENDING_SESSION_KEY],
    ).toBeUndefined()
  })

  it("keeps the draft under the pending key until a session is created", () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: emptySnapshot })
    mountWorkbench()

    const textarea =
      screen.getByLabelText<HTMLTextAreaElement>("Prompt composer")
    fireEvent.change(textarea, { target: { value: "draft text" } })

    expect(useWorkbenchStore.getState().wb.drafts[PENDING_SESSION_KEY]).toBe(
      "draft text",
    )
    expect(fetchSpy).not.toHaveBeenCalled()
  })

  it("shows model, provider, temperature, effort, and mode controls without a session", () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: emptySnapshot })
    mountWorkbench()

    expect(screen.getByRole("button", { name: /^Model:/ })).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Provider: Not set" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Temperature: auto" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Reasoning effort: auto" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Approval mode: ask. Cycle mode" }),
    ).toBeTruthy()
  })

  it("stores control changes as pending settings without a session", () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: emptySnapshot })
    mountWorkbench()

    fireEvent.click(
      screen.getByRole("button", { name: "Approval mode: ask. Cycle mode" }),
    )
    expect(useWorkbenchStore.getState().wb.pendingSettings.approvalMode).toBe(
      "auto",
    )
    expect(fetchSpy).not.toHaveBeenCalled()
  })

  it("preselects the last used model before a session exists", () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: emptySnapshot })
    useWorkbenchStore.getState().dispatch({
      type: "setProvidersData",
      data: {
        defaultProvider: "anthropic",
        providers: [
          {
            id: "anthropic",
            displayName: "Anthropic",
            adapter: "anthropic",
            authKind: "apiKey",
            configured: true,
            statusBadge: "stored",
            envVars: [],
            defaultModel: "claude-sonnet-4",
            isCustom: false,
          },
        ],
        models: [],
        recentModels: { anthropic: ["claude-opus-4"] },
      },
    })
    mountWorkbench()

    expect(
      screen.getByRole("button", { name: "Model: claude-opus-4" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Provider: anthropic" }),
    ).toBeTruthy()
    expect(fetchSpy).not.toHaveBeenCalled()
  })

  it("applies pending settings to the session created on first send", async () => {
    useAgentStore
      .getState()
      .dispatch({ type: "applySnapshot", snapshot: emptySnapshot })
    useWorkbenchStore.getState().dispatch({
      type: "setPendingSettings",
      settings: {
        provider: "anthropic",
        model: "claude-sonnet-4",
        temperature: 0.5,
        effort: "high",
        approvalMode: "auto",
      },
    })
    mountWorkbench()

    const textarea =
      screen.getByLabelText<HTMLTextAreaElement>("Prompt composer")
    fireEvent.change(textarea, { target: { value: "first message" } })
    fireEvent.keyDown(textarea, { key: "Enter" })

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-new/model",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            provider: "anthropic",
            model: "claude-sonnet-4",
          }),
        }),
      )
    })
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-new/sampling",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({ temperature: 0.5, effort: "high" }),
        }),
      )
    })
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/sess-new/mode",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({ mode: "auto" }),
        }),
      )
    })
    expect(useWorkbenchStore.getState().wb.pendingSettings.approvalMode).toBe(
      "ask",
    )
  })
})
