// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { TooltipProvider } from "@/components/ui/tooltip.tsx"

import { TopBar } from "./top-bar.tsx"

function mountTopBar(overrides: Partial<Parameters<typeof TopBar>[0]> = {}) {
  const onToggleSessionsRail = vi.fn()
  const onToggleInspector = vi.fn()
  const onToggleHubRail = vi.fn()
  const onToggleHubRequestsPanel = vi.fn()
  const onOpenSettings = vi.fn()

  render(
    <TooltipProvider>
      <TopBar
        mode="agent"
        onSwitchMode={vi.fn()}
        sessions={[]}
        visibleTabIds={[]}
        activeSessionId={null}
        sessionTabs={{}}
        sessionsRailOpen
        inspectorOpen
        hubRailOpen
        hubRequestsPanelOpen
        hubRequestCount={3}
        browserTheme="system"
        workspaceName="meerai"
        onToggleSessionsRail={onToggleSessionsRail}
        onToggleInspector={onToggleInspector}
        onToggleHubRail={onToggleHubRail}
        onToggleHubRequestsPanel={onToggleHubRequestsPanel}
        onSelectSession={vi.fn()}
        onCloseTab={vi.fn()}
        onNewSession={vi.fn()}
        onOpenCommandPalette={vi.fn()}
        onOpenSettings={onOpenSettings}
        onSelectTheme={vi.fn()}
        {...overrides}
      />
    </TooltipProvider>,
  )

  return {
    onToggleSessionsRail,
    onToggleInspector,
    onToggleHubRail,
    onToggleHubRequestsPanel,
    onOpenSettings,
  }
}

describe("TopBar", () => {
  beforeEach(() => {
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

  it("shows Agent workspace badge, sessions rail toggle, settings, and inspector toggle in agent mode", () => {
    const { onToggleSessionsRail, onToggleInspector, onOpenSettings } =
      mountTopBar({
        mode: "agent",
      })

    expect(screen.getByText("meerai")).toBeTruthy()
    fireEvent.click(
      screen.getByRole("button", { name: "Toggle sessions sidebar" }),
    )
    expect(onToggleSessionsRail).toHaveBeenCalledTimes(1)

    fireEvent.click(screen.getByRole("button", { name: "Settings" }))
    expect(onOpenSettings).toHaveBeenCalledTimes(1)

    fireEvent.click(screen.getByRole("button", { name: "Toggle inspector" }))
    expect(onToggleInspector).toHaveBeenCalledTimes(1)
  })

  it("hides Agent workspace badge and exposes Hub rail, settings, and requests toggles in hub mode", () => {
    const { onToggleHubRail, onToggleHubRequestsPanel, onOpenSettings } =
      mountTopBar({
        mode: "hub",
        hubRequestCount: 3,
      })

    expect(screen.queryByText("meerai")).toBeNull()
    expect(
      screen.queryByRole("button", { name: "Toggle inspector" }),
    ).toBeNull()

    fireEvent.click(
      screen.getByRole("button", { name: "Toggle workspaces sidebar" }),
    )
    expect(onToggleHubRail).toHaveBeenCalledTimes(1)

    fireEvent.click(screen.getByRole("button", { name: "Settings" }))
    expect(onOpenSettings).toHaveBeenCalledTimes(1)

    const reqBtn = screen.getByRole("button", {
      name: "Toggle requests sidebar",
    })
    expect(reqBtn.textContent).toContain("3")
    fireEvent.click(reqBtn)
    expect(onToggleHubRequestsPanel).toHaveBeenCalledTimes(1)
  })
})
