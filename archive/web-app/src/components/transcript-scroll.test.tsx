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
  let currentScrollHeight = scrollHeight
  Object.defineProperty(el, "scrollHeight", {
    configurable: true,
    get: () => currentScrollHeight,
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
  return {
    setScrollHeight(next: number) {
      currentScrollHeight = next
    },
  }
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

    // A scroll that lands away from the bottom means the user is not at the
    // bottom, however it was produced. It must not be recorded as at-bottom.
    viewport.scrollTop = 0
    fireEvent.scroll(viewport)
    expect(getSavedSessionScrollPosition("sess-1")?.atBottom).toBe(false)
  })

  it("does not yank the reader to the bottom when they scrolled away", async () => {
    const tab = makeTab("sess-1", true)
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1500,
      clientHeight: 400,
    })
    flushRaf()
    await waitFor(() => expect(viewport.scrollTop).toBe(1100))

    // Reader scrolls up a little, still inside the 80px button threshold.
    viewport.scrollTop = 1050
    fireEvent.wheel(viewport, { deltaY: -30 })
    fireEvent.scroll(viewport)

    // New content arrives while the reader is 50px from the bottom.
    metrics.setScrollHeight(1900)
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={{
          ...tab,
          entriesVersion: tab.entriesVersion + 1,
          entries: [
            ...tab.entries,
            {
              type: "assistant",
              data: {
                id: "sess-1-a9",
                text: "Streaming reply",
                reasoning: "",
                atMs: 1_400,
              },
            },
          ],
        }}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    // The reader stays where they were instead of being dragged to 1500.
    expect(viewport.scrollTop).toBe(1050)
  })

  it("keeps pinning when the reader really is at the bottom", async () => {
    const tab = makeTab("sess-1", true)
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1500,
      clientHeight: 400,
    })
    flushRaf()
    await waitFor(() => expect(viewport.scrollTop).toBe(1100))

    metrics.setScrollHeight(1800)
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={{
          ...tab,
          entriesVersion: tab.entriesVersion + 1,
          entries: [
            ...tab.entries,
            {
              type: "assistant",
              data: {
                id: "sess-1-a10",
                text: "Another reply",
                reasoning: "",
                atMs: 1_500,
              },
            },
          ],
        }}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    expect(viewport.scrollTop).toBe(1400)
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

  it("stays pinned at bottom when pendingSubmit transitions to a real user entry", () => {
    const tab = makeTab("sess-1", true)
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab}
        connection="connected"
        pendingSubmit="Follow up"
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1200,
      clientHeight: 400,
    })
    flushRaf()
    expect(viewport.scrollTop).toBe(800)

    const nextTab: SessionTabState = {
      ...tab,
      entriesVersion: tab.entriesVersion + 1,
      entries: [
        ...tab.entries,
        {
          type: "user",
          data: {
            id: "sess-1-u2",
            turnId: "sess-1-t2",
            text: "Follow up",
            atMs: 1_200,
            source: "user",
          },
        },
      ],
    }
    metrics.setScrollHeight(1320)
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={nextTab}
        connection="connected"
        pendingSubmit={null}
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(920)
  })

  it("stays pinned at bottom through streaming and replacement with final assistant entry", () => {
    const baseTab = makeTab("sess-1", true)
    const streamingTab: SessionTabState = {
      ...baseTab,
      streamingItemId: "hub-stream",
      streamingText: "Working...",
    }
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={streamingTab}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1400,
      clientHeight: 400,
    })
    flushRaf()
    expect(viewport.scrollTop).toBe(1000)

    metrics.setScrollHeight(1500)
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={{
          ...streamingTab,
          streamingText: "Working... more output",
        }}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(1100)

    metrics.setScrollHeight(1560)
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={{
          ...baseTab,
          entriesVersion: baseTab.entriesVersion + 1,
          entries: [
            ...baseTab.entries,
            {
              type: "assistant",
              data: {
                id: "sess-1-a2",
                text: "Working... done.",
                reasoning: "",
                atMs: 1_300,
              },
            },
          ],
        }}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(1160)
  })

  it("keeps scroll position pinned or preserved when entry IDs are replaced cleanly", () => {
    const replayTab = makeTab("replay", true)
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-replace"
        tab={replayTab}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1200,
      clientHeight: 400,
    })
    flushRaf()
    expect(viewport.scrollTop).toBe(800)

    metrics.setScrollHeight(1280)
    const liveTab = makeTab("live", true)
    liveTab.entriesVersion = 2
    rerender(
      <TranscriptScroll
        sessionId="sess-replace"
        tab={liveTab}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(880)

    fireEvent.wheel(viewport, { deltaY: -120 })
    viewport.scrollTop = 250
    fireEvent.scroll(viewport)

    metrics.setScrollHeight(1360)
    const liveTab2 = makeTab("live-2", true)
    liveTab2.entriesVersion = 3
    rerender(
      <TranscriptScroll
        sessionId="sess-replace"
        tab={liveTab2}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(250)
  })

  it("does not unpin when scrolling downward at the bottom", () => {
    const tab = makeTab("sess-1", true)
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1200,
      clientHeight: 400,
    })
    flushRaf()
    expect(viewport.scrollTop).toBe(800)

    fireEvent.wheel(viewport, { deltaY: 120 })

    metrics.setScrollHeight(1450)
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={{
          ...tab,
          entriesVersion: tab.entriesVersion + 1,
          entries: [
            ...tab.entries,
            {
              type: "assistant",
              data: {
                id: "sess-1-a2",
                text: "Next message",
                reasoning: "",
                atMs: 1_200,
              },
            },
          ],
        }}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(1050)
  })

  it("shows scroll button when scrolled up and jumps to bottom on submit signal or button click", () => {
    const tab = makeTab("sess-1", true)
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab}
        connection="connected"
        scrollToBottomSignal={0}
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1400,
      clientHeight: 400,
    })
    flushRaf()
    expect(viewport.scrollTop).toBe(1000)

    const scrollBtn = screen.getByLabelText("Scroll to bottom")
    expect(scrollBtn.getAttribute("aria-hidden")).toBe("true")

    fireEvent.wheel(viewport, { deltaY: -120 })
    viewport.scrollTop = 300
    fireEvent.scroll(viewport)
    expect(scrollBtn.getAttribute("aria-hidden")).toBe("false")

    metrics.setScrollHeight(1650)
    const nextTab: SessionTabState = {
      ...tab,
      entriesVersion: tab.entriesVersion + 1,
      entries: [
        ...tab.entries,
        {
          type: "assistant",
          data: {
            id: "sess-1-a2",
            text: "Incoming reply",
            reasoning: "",
            atMs: 1_300,
          },
        },
      ],
    }
    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={nextTab}
        connection="connected"
        scrollToBottomSignal={0}
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(300)

    rerender(
      <TranscriptScroll
        sessionId="sess-1"
        tab={nextTab}
        connection="connected"
        scrollToBottomSignal={1}
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(1250)
    expect(scrollBtn.getAttribute("aria-hidden")).toBe("true")

    fireEvent.wheel(viewport, { deltaY: -120 })
    viewport.scrollTop = 400
    fireEvent.scroll(viewport)
    expect(scrollBtn.getAttribute("aria-hidden")).toBe("false")

    fireEvent.click(scrollBtn)
    expect(viewport.scrollTop).toBe(1250)
    expect(scrollBtn.getAttribute("aria-hidden")).toBe("true")
  })

  it("shifts scrollTop to preserve reading position when older entries are prepended", () => {
    const tab = makeTab("late", true)
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-prepend"
        tab={tab}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )

    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1400,
      clientHeight: 400,
    })
    flushRaf()
    expect(viewport.scrollTop).toBe(1000)

    fireEvent.wheel(viewport, { deltaY: -120 })
    viewport.scrollTop = 300
    fireEvent.scroll(viewport)

    const olderTab = makeTab("early", true)
    metrics.setScrollHeight(1900)
    rerender(
      <TranscriptScroll
        sessionId="sess-prepend"
        tab={{
          ...tab,
          entriesVersion: tab.entriesVersion + 1,
          entries: [...olderTab.entries, ...tab.entries],
        }}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    expect(viewport.scrollTop).toBe(800)
  })

  it("rewinds and forks by turn id, not by entry id", () => {
    const onRewind = vi.fn()
    const onFork = vi.fn()
    render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={makeTab("sess-1", true)}
        connection="connected"
        onToggleExpand={() => {}}
        onRewind={onRewind}
        onFork={onFork}
      />,
    )

    fireEvent.click(screen.getByRole("button", { name: "Rewind to turn" }))
    fireEvent.click(screen.getByRole("button", { name: "Fork from turn" }))

    expect(onRewind).toHaveBeenCalledWith("sess-1-t1")
    expect(onFork).toHaveBeenCalledWith("sess-1-t1")
    expect(onRewind).not.toHaveBeenCalledWith("sess-1-u1")
    expect(onFork).not.toHaveBeenCalledWith("sess-1-u1")
  })

  it("disables rewind and fork when the turn id is missing", () => {
    const onRewind = vi.fn()
    const onFork = vi.fn()
    const tab = makeTab("sess-1", true)
    tab.entries = tab.entries.map((entry) =>
      entry.type === "user"
        ? { ...entry, data: { ...entry.data, turnId: null } }
        : entry,
    )
    render(
      <TranscriptScroll
        sessionId="sess-1"
        tab={tab}
        connection="connected"
        onToggleExpand={() => {}}
        onRewind={onRewind}
        onFork={onFork}
      />,
    )

    const rewind = screen.getByRole("button", { name: "Rewind to turn" })
    expect(rewind.hasAttribute("disabled")).toBe(true)
    fireEvent.click(rewind)
    expect(onRewind).not.toHaveBeenCalled()
  })

  it("ignores horizontal wheel events and stays pinned through smooth scroll frames after button click", () => {
    const tab = makeTab("sess-horiz", true)
    const { rerender } = render(
      <TranscriptScroll
        sessionId="sess-horiz"
        tab={tab}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    const viewport = screen.getByRole("log", {
      name: "Conversation transcript",
    })
    const metrics = mockViewportMetrics(viewport, {
      scrollHeight: 1200,
      clientHeight: 400,
    })
    flushRaf()
    expect(viewport.scrollTop).toBe(800)

    fireEvent.wheel(viewport, { deltaX: 120, deltaY: 0 })
    expect(getSavedSessionScrollPosition("sess-horiz")?.atBottom).toBe(true)

    fireEvent.wheel(viewport, { deltaY: -120 })
    viewport.scrollTop = 200
    fireEvent.scroll(viewport)
    expect(getSavedSessionScrollPosition("sess-horiz")?.atBottom).toBe(false)

    fireEvent.click(screen.getByLabelText("Scroll to bottom"))
    viewport.scrollTop = 500
    fireEvent.scroll(viewport)
    expect(getSavedSessionScrollPosition("sess-horiz")?.atBottom).toBe(true)

    metrics.setScrollHeight(1400)
    rerender(
      <TranscriptScroll
        sessionId="sess-horiz"
        tab={{
          ...tab,
          entriesVersion: tab.entriesVersion + 1,
        }}
        connection="connected"
        onToggleExpand={() => {}}
      />,
    )
    flushRaf()
    expect(viewport.scrollTop).toBe(1000)
  })

  it("renders borderless activity trace lines with subtle outer chevron and hover-revealed child chevrons", () => {
    const onToggleExpand = vi.fn()
    const tab = {
      ...makeTab("sess-trace", false),
      entries: [
        {
          type: "user" as const,
          data: { id: "u-1", turnId: "t-1", text: "Check files", atMs: 1 },
        },
        {
          type: "assistant" as const,
          data: {
            id: "a-1",
            text: "",
            reasoning: "Inspecting workspace",
            atMs: 2,
          },
        },
        {
          type: "toolCall" as const,
          data: {
            id: "tool-1",
            name: "hub-follow",
            args: "{}",
            output: "ok",
            status: "completed",
            atMs: 3,
          },
        },
      ],
      expandedDigests: { "digest-a-1": true as const },
    }

    const { container } = render(
      <TranscriptScroll
        sessionId="sess-trace"
        tab={tab}
        connection="connected"
        onToggleExpand={onToggleExpand}
      />,
    )

    const traceLines = container.querySelectorAll('[data-slot="trace-line"]')
    expect(traceLines.length).toBeGreaterThanOrEqual(3)
    for (const line of traceLines) {
      expect(line.className).not.toContain("bg-card")
      expect(line.className).not.toContain("border-border")
    }

    const triggers = Array.from(
      container.querySelectorAll('[data-slot="trace-collapsible-trigger"]'),
    )
    expect(triggers.length).toBeGreaterThanOrEqual(3)

    const outerTrigger = triggers[0]!
    const outerChevron = outerTrigger.querySelector('[data-slot="trace-icon"]:last-child')
    expect(outerChevron?.className).toContain("opacity-45")

    const toolTrigger = triggers.find((t) =>
      t.textContent?.includes("hub-follow"),
    )
    expect(toolTrigger).toBeTruthy()
    const toolChevron = toolTrigger?.querySelector('[data-slot="trace-icon"]:last-child')
    expect(toolChevron?.className).toContain("opacity-0")

    const thoughtTrigger = triggers.find((t) =>
      t.textContent?.includes("Thought"),
    )
    expect(thoughtTrigger).toBeTruthy()
    const thoughtChevron = thoughtTrigger?.querySelector('[data-slot="trace-icon"]:last-child')
    expect(thoughtChevron?.className).toContain("opacity-0")

    fireEvent.click(toolTrigger!)
    expect(onToggleExpand).toHaveBeenCalledWith("sess-trace", "tool", "tool-1")

    fireEvent.click(thoughtTrigger!)
    expect(onToggleExpand).toHaveBeenCalledWith("sess-trace", "reasoning", "a-1")
  })
})
