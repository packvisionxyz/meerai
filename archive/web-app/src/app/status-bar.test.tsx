// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { TooltipProvider } from "@/components/ui/tooltip.tsx"
import { createEmptyTab } from "@/state/transcript-reducer.ts"

import { StatusBar } from "./status-bar"

afterEach(cleanup)

function renderStatusBar(
  overrides: Partial<Parameters<typeof StatusBar>[0]> = {},
) {
  return render(
    <TooltipProvider>
      <StatusBar
        connection="connected"
        activeSession={null}
        activeTab={null}
        mcpServers={[]}
        queuedCount={0}
        gitBranch="main"
        statusNotice={null}
        onOpenModelPicker={vi.fn()}
        onCycleMode={vi.fn()}
        onOpenControlPanel={vi.fn()}
        onOpenMcpServers={vi.fn()}
        onOpenQueue={vi.fn()}
        onOpenHelp={vi.fn()}
        {...overrides}
      />
    </TooltipProvider>,
  )
}

describe("StatusBar", () => {
  it("shows workspace path without root label and shows MCP in agent mode", () => {
    renderStatusBar({
      workspacePath: "/repo/app",
      showMcp: true,
    })

    expect(screen.getByText("/repo/app")).toBeTruthy()
    expect(screen.queryByText("root")).toBeNull()
    expect(screen.getByText("MCP")).toBeTruthy()
  })

  it("exposes the full workspace path without truncating it", () => {
    const path = `/workspaces/${"long-directory/".repeat(12)}app`
    renderStatusBar({ workspacePath: path })

    const visible = screen.getByText(path)
    const host = visible.closest<HTMLElement>("span[title]")

    expect(host?.getAttribute("title")).toBe(`Workspace: ${path}`)
    expect(screen.getByText(`Workspace: ${path}`)).toBeTruthy()
    expect(visible.className).not.toContain("truncate")
  })

  it("opens the working directory picker when the path is clicked", () => {
    const onSwitchWorkspace = vi.fn()
    renderStatusBar({
      workspacePath: "/repo/app",
      onSwitchWorkspace,
    })

    fireEvent.click(
      screen.getByRole("button", {
        name: "Workspace: /repo/app. Change working directory",
      }),
    )
    expect(onSwitchWorkspace).toHaveBeenCalledTimes(1)
  })

  it("shows the active session working directory instead of the host root", () => {
    renderStatusBar({
      workspacePath: "/repo/session-b",
      activeSession: {
        id: "ses-b",
        title: "Session B",
        backend: { type: "native" },
        provider: "anthropic",
        model: "claude-sonnet-4",
        approvalMode: "ask",
        status: "idle",
        activeTurnId: null,
        activeTool: null,
        turnStartedAtMs: null,
        userShellRunning: false,
        effort: "medium",
        temperature: null,
        transient: false,
        shellRuns: [],
        cwd: "/repo/session-b",
      },
    })

    expect(screen.getByText("/repo/session-b")).toBeTruthy()
  })

  it("shows only selected workspace path without root label and hides MCP in hub mode", () => {
    renderStatusBar({
      workspacePath: "/workspaces/alpha",
      showMcp: false,
    })

    expect(screen.getByText("/workspaces/alpha")).toBeTruthy()
    expect(screen.queryByText("root")).toBeNull()
    expect(screen.queryByText("MCP")).toBeNull()
  })

  it("gives the model chip and the approval badge the same height", () => {
    renderStatusBar({
      activeSession: {
        id: "ses-1",
        title: "Main",
        backend: { type: "native" },
        provider: "anthropic",
        model: "claude-sonnet-4",
        approvalMode: "ask",
        status: "idle",
        activeTurnId: null,
        activeTool: null,
        turnStartedAtMs: null,
        userShellRunning: false,
        effort: "medium",
        temperature: null,
        transient: false,
        shellRuns: [],
      },
    })

    const model = screen.getByTitle("Switch model (Alt+M)")
    const mode = screen.getByTitle("Cycle approval mode (Alt+S)")
    const badge = mode.querySelector("[data-slot=badge]")

    expect(model.className).toContain("h-6")
    expect(model.className).toContain("items-center")
    expect(mode.className).toContain("h-6")
    expect(mode.className).toContain("items-center")
    expect(badge?.className).toContain("h-6")
  })

  it("renders live turn phase and wire frame hint while waiting on the LLM", () => {
    const now = Date.now()
    const tab = createEmptyTab()
    tab.turnActivity = {
      turnId: "turn-1",
      step: 2,
      phase: "llmWaiting",
      detail: "openai",
      phaseStartedAtMs: now - 12_000,
      llmMs: 45_000,
      toolMs: 1_500,
      llmRequests: 2,
      llmRetries: 0,
      toolCalls: 1,
      lastProviderEventAtMs: now - 8_000,
      lastRetryError: null,
      stream: {
        rawFrames: 1,
        firstFrameMs: 1_200,
        firstFrameEvent: "message_start",
        lastFrameEvent: "message_start",
      },
    }

    renderStatusBar({
      activeSession: {
        id: "ses-1",
        title: "Main",
        backend: { type: "native" },
        provider: "anthropic",
        model: "claude-sonnet-4",
        approvalMode: "ask",
        status: "running",
        activeTurnId: "turn-1",
        activeTool: null,
        turnStartedAtMs: now - 30_000,
        userShellRunning: false,
        effort: "medium",
        temperature: null,
        transient: false,
        shellRuns: [],
      },
      activeTab: tab,
    })

    expect(screen.getByText(/llm: waiting/)).toBeTruthy()
    expect(screen.getByText(/1st 1\.2s · 1f · idle \d+\.\ds/)).toBeTruthy()
  })

  it("renders the bottom Diagnose toggle in both agent and hub modes", () => {
    const onToggleDiagnose = vi.fn()
    const { rerender } = renderStatusBar({
      showMcp: true,
      diagnoseOpen: false,
      onToggleDiagnose,
    })

    const button = screen.getByRole("button", { name: "Session diagnostics" })
    expect(button.getAttribute("aria-expanded")).toBe("false")
    fireEvent.click(button)
    expect(onToggleDiagnose).toHaveBeenCalledTimes(1)

    rerender(
      <TooltipProvider>
        <StatusBar
          connection="connected"
          activeSession={null}
          activeTab={null}
          mcpServers={[]}
          queuedCount={0}
          gitBranch={null}
          showMcp={false}
          diagnoseOpen
          statusNotice={null}
          onOpenModelPicker={vi.fn()}
          onCycleMode={vi.fn()}
          onOpenControlPanel={vi.fn()}
          onOpenMcpServers={vi.fn()}
          onOpenQueue={vi.fn()}
          onToggleDiagnose={onToggleDiagnose}
          onOpenHelp={vi.fn()}
        />
      </TooltipProvider>,
    )

    const hubButton = screen.getByRole("button", { name: "Session diagnostics" })
    expect(hubButton.getAttribute("aria-expanded")).toBe("true")
    expect(hubButton.getAttribute("aria-controls")).toBe(
      "session-diagnose-overlay",
    )
    fireEvent.click(hubButton)
    expect(onToggleDiagnose).toHaveBeenCalledTimes(2)
  })
})
