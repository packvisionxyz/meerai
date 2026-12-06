import { readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { describe, expect, it, vi } from "vitest"

import type { SnapshotResponse, ViewEvent } from "@/protocol/generated"

import {
  type AgentAction,
  type AgentState,
  createInitialAgentState,
  reduceAgentState,
} from "@/state/transcript-reducer.ts"

import { AgentStreamManager, type EventSourceLike } from "./sse.ts"

interface FixtureFile {
  initialSnapshot: SnapshotResponse
  frames: Array<{ id: number; event: ViewEvent }>
  resyncEvent: ViewEvent
  resyncSnapshot: SnapshotResponse
}

const fixture = JSON.parse(
  readFileSync(
    fileURLToPath(new URL("../../fixtures/transcript.json", import.meta.url)),
    "utf8",
  ),
) as FixtureFile

class MockEventSource implements EventSourceLike {
  readonly url: string
  readyState = 1
  onmessage: ((event: MessageEvent<string>) => void) | null = null
  onerror: ((event: Event) => void) | null = null
  closed = false

  constructor(url: string) {
    this.url = url
  }

  emit(id: number | null, data: string): void {
    this.onmessage?.({
      data,
      lastEventId: id === null ? "" : String(id),
    } as MessageEvent<string>)
  }

  emitError(): void {
    this.onerror?.(new Event("error"))
  }

  close(): void {
    this.closed = true
    this.readyState = 2
  }
}

function createHarness(snapshots: SnapshotResponse[]) {
  let state: AgentState = createInitialAgentState()
  const sources: MockEventSource[] = []
  let rafQueue: Array<{ id: number; cb: () => void }> = []
  let nextRaf = 1
  let timerQueue: Array<{ id: number; cb: () => void; ms: number }> = []
  let nextTimer = 1
  let snapIndex = 0
  let batchCount = 0

  const dispatch = (action: AgentAction) => {
    state = reduceAgentState(state, action, 1000).state
  }
  const dispatchBatch = (actions: ReadonlyArray<AgentAction>) => {
    batchCount += 1
    for (const action of actions) {
      state = reduceAgentState(state, action, 1000).state
    }
  }

  const manager = new AgentStreamManager({
    dispatch,
    dispatchBatch,
    getLastEventId: () => state.lastEventId,
    getConnection: () => state.connection,
    fetchImpl: async () => {
      const snap = snapshots[Math.min(snapIndex++, snapshots.length - 1)]
      return new Response(JSON.stringify(snap), {
        status: 200,
        headers: { "content-type": "application/json" },
      })
    },
    createEventSource: (url) => {
      const src = new MockEventSource(url)
      sources.push(src)
      return src
    },
    scheduleFrame: (cb) => {
      const id = nextRaf++
      rafQueue.push({ id, cb })
      return id
    },
    cancelFrame: (id) => {
      rafQueue = rafQueue.filter((item) => item.id !== id)
    },
    setTimer: (cb, ms) => {
      const id = nextTimer++
      timerQueue.push({ id, cb, ms })
      return id as unknown as ReturnType<typeof setTimeout>
    },
    clearTimer: (handle) => {
      const num = handle as unknown as number
      timerQueue = timerQueue.filter((item) => item.id !== num)
    },
  })

  return {
    manager,
    getState: () => state,
    sources,
    getBatchCount: () => batchCount,
    flushRaf: () => {
      const pending = rafQueue
      rafQueue = []
      for (const item of pending) item.cb()
    },
    runNextTimer: () => {
      const item = timerQueue.shift()
      item?.cb()
    },
    pendingTimers: () => timerQueue,
  }
}

describe("AgentStreamManager", () => {
  it("connects snapshot-first with ?after=, coalesces deltas per frame, and flushes before structural events", async () => {
    const h = createHarness([fixture.initialSnapshot])
    await h.manager.start()

    expect(h.sources).toHaveLength(1)
    expect(h.sources[0].url).toBe("/api/events?after=40")
    expect(h.manager.activeStreamCount).toBe(1)

    const splitA: ViewEvent = {
      type: "textDelta",
      data: {
        sessionId: "pilot-session",
        itemId: "live-reply",
        delta: " notes.",
      },
    }
    const splitB: ViewEvent = {
      type: "textDelta",
      data: {
        sessionId: "pilot-session",
        itemId: "live-reply",
        delta: "\n\n```text\nready\n```",
      },
    }

    h.sources[0].emit(41, JSON.stringify(splitA))
    h.sources[0].emit(42, JSON.stringify(splitB))
    expect(h.getBatchCount()).toBe(0)

    h.flushRaf()
    expect(h.getBatchCount()).toBe(1)
    expect(h.getState().lastEventId).toBe(42)
    expect(h.getState().sessionTabs["pilot-session"].streamingText).toContain(
      "ready",
    )

    // Structural event flushes unrendered deltas first without waiting for rAF
    h.sources[0].emit(43, JSON.stringify(fixture.frames[1].event))
    h.sources[0].emit(44, JSON.stringify(fixture.frames[2].event))
    expect(h.getState().sessionTabs["pilot-session"].entries).toHaveLength(3)
    expect(h.getState().sessionTabs["pilot-session"].streamingText).toBe("")

    h.manager.stop()
    expect(h.sources[0].closed).toBe(true)
    expect(h.manager.activeStreamCount).toBe(0)
  })

  it("ignores malformed JSON frames without crashing and handles resyncRequired", async () => {
    const h = createHarness([fixture.initialSnapshot, fixture.resyncSnapshot])
    await h.manager.start()

    h.sources[0].emit(null, "{not-valid-json")
    expect(h.getState().connection).toBe("connected")
    expect(h.getState().sessionTabs["pilot-session"].entries).toHaveLength(2)

    h.sources[0].emit(45, JSON.stringify(fixture.resyncEvent))
    await vi.waitFor(() => {
      expect(h.sources).toHaveLength(2)
    })

    expect(h.sources[0].closed).toBe(true)
    expect(h.sources[1].url).toBe("/api/events?after=100")
    expect(h.getState().connection).toBe("connected")
    expect(h.getState().sessionTabs["pilot-session"].entries).toHaveLength(3)
  })

  it("backs off exponentially on transient stream errors and supports manual reconnect", async () => {
    const h = createHarness([
      fixture.initialSnapshot,
      fixture.resyncSnapshot,
      fixture.resyncSnapshot,
    ])
    await h.manager.start()

    h.sources[0].emitError()
    expect(h.sources[0].closed).toBe(true)
    expect(h.getState().connection).toBe("reconnecting")
    expect(h.pendingTimers()).toHaveLength(1)
    expect(h.pendingTimers()[0].ms).toBe(50)

    h.runNextTimer()
    await vi.waitFor(() => {
      expect(h.sources).toHaveLength(2)
    })
    expect(h.getState().connection).toBe("connected")

    h.sources[1].emitError()
    expect(h.pendingTimers()[0].ms).toBe(50)
    await h.manager.reconnect()
    expect(h.sources).toHaveLength(3)
    expect(h.getState().connection).toBe("connected")
  })
})
