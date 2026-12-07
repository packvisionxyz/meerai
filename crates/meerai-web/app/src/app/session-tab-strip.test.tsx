// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type { SessionSummaryDto } from "@/protocol/generated"

import { SessionTabStrip } from "./session-tab-strip.tsx"

const noop = () => {}
let navWidth = 0

class FakeResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

beforeEach(() => {
  vi.stubGlobal("ResizeObserver", FakeResizeObserver)
  Object.defineProperty(HTMLElement.prototype, "clientWidth", {
    configurable: true,
    get() {
      return navWidth
    },
  })
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth
})

function summary(id: string, title: string): SessionSummaryDto {
  return {
    id,
    title,
    backend: { type: "native" },
    provider: "anthropic",
    model: "m",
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
  } as SessionSummaryDto
}

function renderStrip(props: {
  ids: string[]
  active?: string | null
  onSelectSession?: (id: string) => void
  onCloseTab?: (id: string) => void
}) {
  return render(
    <SessionTabStrip
      sessions={props.ids.map((id) => summary(id, `Title ${id}`))}
      visibleTabIds={props.ids}
      activeSessionId={props.active ?? props.ids[0] ?? null}
      sessionTabs={{}}
      onSelectSession={props.onSelectSession ?? noop}
      onCloseTab={props.onCloseTab ?? noop}
      onNewSession={noop}
    />,
  )
}

describe("SessionTabStrip", () => {
  it("renders every tab and no overflow control when they fit", () => {
    navWidth = 1200
    renderStrip({ ids: ["a", "b", "c"] })

    expect(screen.getByText("Title a")).toBeTruthy()
    expect(screen.getByText("Title b")).toBeTruthy()
    expect(screen.getByText("Title c")).toBeTruthy()
    expect(screen.queryByLabelText(/hidden sessions/)).toBeNull()
  })

  it("collapses the overflow into a menu that still reaches every tab", () => {
    navWidth = 400
    renderStrip({
      ids: ["a", "b", "c", "d", "e", "f", "g", "h"],
      active: "a",
    })

    const overflow = screen.getByLabelText(/hidden sessions/)
    expect(overflow).toBeTruthy()
    expect(screen.getByText("Title a")).toBeTruthy()
    expect(screen.queryByText("Title h")).toBeNull()

    fireEvent.click(overflow)
    expect(screen.getByText("Title h")).toBeTruthy()
  })

  it("keeps every tab visible at a realistic 840px column width", () => {
    navWidth = 840
    renderStrip({ ids: ["a", "b", "c", "d"] })

    expect(screen.getByText("Title a")).toBeTruthy()
    expect(screen.getByText("Title b")).toBeTruthy()
    expect(screen.getByText("Title c")).toBeTruthy()
    expect(screen.getByText("Title d")).toBeTruthy()
    expect(screen.queryByLabelText(/hidden sessions/)).toBeNull()
  })

  it("selects a tab on click and closes on middle click", () => {
    navWidth = 1200
    const onSelectSession = vi.fn()
    const onCloseTab = vi.fn()
    renderStrip({ ids: ["a", "b"], onSelectSession, onCloseTab })

    fireEvent.click(screen.getByText("Title b"))
    expect(onSelectSession).toHaveBeenCalledWith("b")

    const tabB = screen.getByText("Title b").closest("div")
    if (tabB) {
      fireEvent(tabB, new MouseEvent("auxclick", { bubbles: true, button: 1 }))
    }
    expect(onCloseTab).toHaveBeenCalledWith("b")
  })
})
