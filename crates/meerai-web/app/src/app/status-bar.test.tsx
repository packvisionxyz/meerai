// @vitest-environment jsdom
import { act, cleanup, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { TooltipProvider } from "@/components/ui/tooltip.tsx"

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
  it("shows workspace path without duplicate root label when equal and shows MCP in agent mode", () => {
    renderStatusBar({
      workspacePath: "/repo/app",
      workingRootPath: "/repo/app",
      showMcp: true,
    })

    expect(screen.getByText("/repo/app")).toBeTruthy()
    expect(screen.queryByText("root")).toBeNull()
    expect(screen.getByText("MCP")).toBeTruthy()
  })

  it("exposes the full workspace path without adding a focus stop", () => {
    const path = `/workspaces/${"long-directory/".repeat(12)}app`
    renderStatusBar({ workspacePath: path })

    const visible = screen.getByText(path)
    const host = visible.closest<HTMLElement>("span[title]")

    expect(host?.tabIndex).toBe(-1)
    expect(host?.getAttribute("title")).toBe(`Workspace: ${path}`)
    expect(screen.getByText(`Workspace: ${path}`)).toBeTruthy()
  })

  it("shows both workspace path and working root path and hides MCP in hub mode", () => {
    renderStatusBar({
      workspacePath: "/workspaces/alpha",
      workingRootPath: "/server/root",
      showMcp: false,
    })

    expect(screen.getByText("/workspaces/alpha")).toBeTruthy()
    expect(screen.getByText("root")).toBeTruthy()
    expect(screen.getByText("/server/root")).toBeTruthy()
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
})
