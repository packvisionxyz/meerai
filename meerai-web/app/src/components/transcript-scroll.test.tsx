// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import {
  createEmptyTab,
  type SessionTabState,
} from "@/state/transcript-reducer.ts"

import {
  clearAllSessionScrollPositions,
  getSavedSessionScrollPosition,
  TranscriptScroll,
} from "./transcript-scroll.tsx"

function makeTab(id: string, hydrated = true): SessionTabState {
  const tab = createEmptyTab()
  tab.hydrated = hydrated
  tab.entries = hydrated
    ? [
        {
          type: "user",
          data: {
            id: `${id}-u1`,
            turnId: `${id}-t1`,
            text: `Hello from ${id}`,
            atMs: 1_000,
            source: "user",
          },
        },
        {
          type: "assistant",
          data: {
            id: `${id}-a1`,
            text: `Reply from ${id}`,
            reasoning: "",
            atMs: 1_100,
          },
        },
      ]
    : []
  return tab
}

function mockViewportMetrics(
  el: HTMLElement,
  {
    scrollHeight = 1200,
    clientHeight = 400,
  }: { scrollHeight?: number; clientHeight?: number } = {},
) {
  let currentScrollTop = 0
  Object.defineProperty(el, "scrollHeight", {
    configurable: true,
    get: () => scrollHeight,
  })
  Object.defineProperty(el, "clientHeight", {
    configurable: true,
    get: () => clientHeight,
  })
  Object.defineProperty(el, "scrollTop", {
    configurable: true,
    get: () => currentScrollTop,
    set: (val: number) => {
      currentScrollTop = val
    },
  })
  el.scrollTo = ((arg?: ScrollToOptions | number, y?: number) => {
    const top = typeof arg === "number" ? (y ?? 0) : (arg?.top ?? 0)
    currentScrollTop = top
  }) as typeof el.scrollTo
}

describe("TranscriptScroll session scroll retention", () => {
  let rafQueue: Array<FrameRequestCallback> = []

  beforeEach(() => {
    clearAllSessionScrollPositions()
    rafQueue = []
    if (!HTMLElement.prototype.scrollTo) {
      HTMLElement.prototype.scrollTo = function () {}
    }
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((cb) => {
      rafQueue.push(cb)
      return rafQueue.length
    })
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {})
  })

  afterEach(() => {
    cleanup()
    vi.restoreAllMocks()
  })

  function flushRaf() {
    const pending = rafQueue.splice(0, rafQueue.length)
    for (const cb of pending) cb(performance.now())
  }

  it("scrolls to newest message when an opened session hydrates", async () => {
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={makeTab("sess-1", false)}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={makeTab("sess-1", true)}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    mockViewportMetrics(viewport, { scrollHeight: 1500, clientHeight: 400 })

    flushRaf()

    await waitFor(() => {
      expect(viewport.scrollTop).toBe(1100)
      expect(getSavedSessionScrollPosition("sess-1")?.atBottom).toBe(true)
    })

    // Non-user scroll event while layout expands must not mark session as scrolled away
    viewport.scrollTop = 0
    fireEvent.scroll(viewport)
    expect(getSavedSessionScrollPosition("sess-1")?.atBottom).toBe(true)
  })

  it("scrolls to newest message when switching back and forth between un-scrolled tabs", async () => {
    const tab1 = makeTab("sess-1", true)
    const tab2 = makeTab("sess-2", true)

    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab1}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    let viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    mockViewportMetrics(viewport, { scrollHeight: 1600, clientHeight: 400 })
    flushRaf()
    expect(viewport.scrollTop).toBe(1200)

    // Switch to sess-2
    rerender(
      <TranscriptScroll
        sessionId="sess-2"
        tab={tab2}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    mockViewportMetrics(viewport, { scrollHeight: 1000, clientHeight: 400 })
    flushRaf()
    expect(viewport.scrollTop).toBe(600)

    // Switch back to sess-1 -> still scrolls to newest message
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab1}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    mockViewportMetrics(viewport, { scrollHeight: 1600, clientHeight: 400 })
    flushRaf()
    expect(viewport.scrollTop).toBe(1200)
  })

  it("preserves prior scroll offset when switching tabs and restores it on return", async () => {
    const tab1 = makeTab("sess-1", true)
    const tab2 = makeTab("sess-2", true)

    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab1}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    let viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    mockViewportMetrics(viewport, { scrollHeight: 1600, clientHeight: 400 })
    flushRaf()

    // Simulate user scrolling up in sess-1
    fireEvent.wheel(viewport)
    viewport.scrollTop = 320
    fireEvent.scroll(viewport)
    expect(getSavedSessionScrollPosition("sess-1")).toEqual({
      scrollTop: 320,
      atBottom: false,
    })

    // Switch to sess-2 (never opened before -> scrolls to bottom)
    rerender(
      <TranscriptScroll
        sessionId="sess-2"
        tab={tab2}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    mockViewportMetrics(viewport, { scrollHeight: 1000, clientHeight: 400 })
    flushRaf()
    expect(viewport.scrollTop).toBe(600)

    // Switch back to sess-1 -> restores scrollTop 320 instead of jumping to bottom
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab1}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    mockViewportMetrics(viewport, { scrollHeight: 1600, clientHeight: 400 })
    flushRaf()

    await waitFor(() => {
      expect(viewport.scrollTop).toBe(320)
    })
  })
})
