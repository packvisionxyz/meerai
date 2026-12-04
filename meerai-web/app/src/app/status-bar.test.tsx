// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { StatusBar } from "./status-bar"

afterEach(cleanup)

function renderStatusBar(
  overrides: Partial<Parameters<typeof StatusBar>[0]> = {},
) {
  return render(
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
    />,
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
})
