// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { SessionsRail } from "./sessions-rail.tsx"
import { WorkspaceInspector } from "./workspace-inspector.tsx"

afterEach(cleanup)

const noop = () => {}

function rail() {
  return render(
    <SessionsRail
      open
      activeSessionId={null}
      history={[]}
      workspaceRoot="/repo"
      onNewSession={noop}
      onOpenStoredSession={noop}
      onDeleteSession={noop}
      onForkSession={noop}
      onSwitchWorkspace={noop}
      onRevealWorkspace={noop}
      onCloseRail={noop}
    />,
  )
}

describe("responsive drawers", () => {
  it("renders the sessions rail as an overlay below lg and a static column at lg", () => {
    rail()
    const aside = screen.getByLabelText("Sessions sidebar")
    const cls = aside.className
    expect(cls).toContain("fixed")
    expect(cls).toContain("lg:static")
    expect(cls).toContain("lg:w-[var(--rail-w)]")
    expect(cls).toContain("w-[min(88vw,var(--rail-w))]")
  })

  it("gives the rail a mobile-only backdrop that closes it", () => {
    const onCloseRail = vi.fn()
    render(
      <SessionsRail
        open
        activeSessionId={null}
        history={[]}
        workspaceRoot="/repo"
        onNewSession={noop}
        onOpenStoredSession={noop}
        onDeleteSession={noop}
        onForkSession={noop}
        onSwitchWorkspace={noop}
        onRevealWorkspace={noop}
        onCloseRail={onCloseRail}
      />,
    )
    const aside = screen.getByLabelText("Sessions sidebar")
    const backdrop = aside.previousElementSibling as HTMLElement
    expect(backdrop.getAttribute("aria-hidden")).toBe("true")
    expect(backdrop.className).toContain("lg:hidden")
    expect(backdrop.tabIndex).toBe(-1)
    backdrop.click()
    expect(onCloseRail).toHaveBeenCalled()
  })

  it("keeps the rail backdrop out of the tab order", () => {
    rail()
    expect(screen.queryByLabelText("Close sessions sidebar")).toBeNull()
  })

  it("renders the inspector as an overlay below xl and a static column at xl", () => {
    render(
      <WorkspaceInspector
        open
        changesOpen
        diagnoseOpen={false}
        hostInfo={null}
        activeTab={null}
        sessionId={null}
        fileChanges={[]}
        onToggleSection={noop}
        onRefreshChanges={noop}
        onToggleStage={noop}
        onOpenDiff={noop}
        onOpenMcp={noop}
        onOpenControlPanel={noop}
        onCloseInspector={noop}
      />,
    )
    const aside = screen.getByLabelText("Workspace inspector")
    const cls = aside.className
    expect(cls).toContain("fixed")
    expect(cls).toContain("right-0")
    expect(cls).toContain("xl:static")
    expect(cls).toContain("xl:w-[var(--rail-w)]")
  })

  it("hides both drawers when closed", () => {
    const { container } = render(
      <WorkspaceInspector
        open={false}
        changesOpen
        diagnoseOpen={false}
        hostInfo={null}
        activeTab={null}
        sessionId={null}
        fileChanges={[]}
        onToggleSection={noop}
        onRefreshChanges={noop}
        onToggleStage={noop}
        onOpenDiff={noop}
        onOpenMcp={noop}
        onOpenControlPanel={noop}
        onCloseInspector={noop}
      />,
    )
    expect(container.querySelector("aside")).toBeNull()
  })
})
