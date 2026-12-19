import { readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { describe, expect, it } from "vitest"

import type { SnapshotResponse, ViewEvent } from "@/protocol/generated"

import {
  activitySummary,
  groupTranscriptBlocks,
  summarizeToolArgs,
} from "./digest.ts"
import {
  activeSessionOf,
  activeTabOf,
  createInitialAgentState,
  reduceAgentState,
  windowTitle,
} from "./transcript-reducer.ts"

interface FixtureFile {
  initialSnapshot: SnapshotResponse
  frames: Array<{ id: number; event: ViewEvent }>
  resyncEvent: ViewEvent
  resyncSnapshot: SnapshotResponse
}

const fixturePath = fileURLToPath(
  new URL("../../fixtures/transcript.json", import.meta.url),
)
const fixture = JSON.parse(readFileSync(fixturePath, "utf8")) as FixtureFile

describe("transcriptReducer golden parity", () => {
  it("replays snapshot + frames matching settled transcript and isolates other sessions", () => {
    const initial = fixture.initialSnapshot
    const settledDetail = fixture.resyncSnapshot.activeSession!
    const finalEntry = settledDetail.entries[settledDetail.entries.length - 1]
    expect(finalEntry.type).toBe("assistant")
    if (finalEntry.type !== "assistant") throw new Error("expected assistant")

    expect(initial.activeSession!.entries).toHaveLength(2)
    expect(
      finalEntry.data.text.startsWith(initial.activeSession!.streamingText),
    ).toBe(true)
    expect(finalEntry.data.text).not.toBe(initial.activeSession!.streamingText)

    let state = createInitialAgentState()
    const cursor = initial.eventId
    state = reduceAgentState(state, {
      type: "applySnapshot",
      snapshot: initial,
    }).state
    expect(state.lastEventId).toBe(cursor)
    expect(state.connection).toBe("connected")

    let lastId = cursor
    fixture.frames.forEach((frame, index) => {
      expect(frame.id).toBeGreaterThan(lastId)
      lastId = frame.id
      state = reduceAgentState(state, {
        type: "applyViewEvent",
        event: frame.event,
        eventId: frame.id,
      }).state
      const tab = activeTabOf(state)!
      if (index === 0 || index === 1) {
        expect(tab.streamingText).toBe(finalEntry.data.text)
        expect(tab.entries).toEqual(settledDetail.entries.slice(0, 2))
      } else {
        expect(tab.streamingItemId).toBeNull()
        expect(tab.streamingText).toBe("")
        expect(tab.entries).toEqual(settledDetail.entries)
      }
    })

    expect(activeSessionOf(state)?.status).toBe("idle")
    expect(state.sessionTabs["other-session"]?.streamingText).toBe(
      "Do not show this in the selected transcript.",
    )
    expect(state.sessionTabs["other-session"]?.unread).toBe(true)
  })

  it("transitions to resyncing on resyncRequired and replaces partial reply on snapshot", () => {
    let state = createInitialAgentState()
    state = reduceAgentState(state, {
      type: "applySnapshot",
      snapshot: fixture.initialSnapshot,
    }).state

    const resyncRes = reduceAgentState(state, {
      type: "applyViewEvent",
      event: fixture.resyncEvent,
    })
    state = resyncRes.state
    expect(state.connection).toBe("resyncing")
    expect(resyncRes.effects).toContainEqual({ type: "resyncSnapshot" })

    state = reduceAgentState(state, {
      type: "applySnapshot",
      snapshot: fixture.resyncSnapshot,
    }).state
    expect(state.connection).toBe("connected")
    expect(state.lastEventId).toBe(fixture.resyncSnapshot.eventId)
    const tab = activeTabOf(state)!
    expect(tab.entries).toEqual(fixture.resyncSnapshot.activeSession!.entries)
    expect(tab.streamingItemId).toBeNull()
    expect(tab.streamingText).toBe("")
  })

  it("keeps a detached tab hidden when a snapshot still marks it active on the host", () => {
    const snapshot = fixture.initialSnapshot
    const sessionId = snapshot.activeSession!.summary.id
    const initial = reduceAgentState(createInitialAgentState(), {
      type: "applySnapshot",
      snapshot,
    }).state
    const detached = reduceAgentState(initial, {
      type: "hideSessionTab",
      sessionId,
    }).state
    const resynced = reduceAgentState(detached, {
      type: "applySnapshot",
      snapshot,
    }).state

    expect(resynced.hiddenSessionIds[sessionId]).toBe(true)
    expect(resynced.activeSessionId).not.toBe(sessionId)
    expect(resynced.sessions.find((s) => s.id === sessionId)?.status).toBe(
      "running",
    )
  })

  it("preserves tool and digest expand state while streaming deltas arrive", () => {
    let state = createInitialAgentState()
    state = reduceAgentState(state, {
      type: "applySnapshot",
      snapshot: fixture.initialSnapshot,
    }).state

    state = reduceAgentState(state, {
      type: "toggleExpand",
      sessionId: "pilot-session",
      target: "digest",
      id: "digest-sample-tool",
    }).state
    state = reduceAgentState(state, {
      type: "toggleExpand",
      sessionId: "pilot-session",
      target: "tool",
      id: "sample-tool",
    }).state

    state = reduceAgentState(state, {
      type: "applyViewEvent",
      event: fixture.frames[0].event,
      eventId: fixture.frames[0].id,
    }).state

    const tab = activeTabOf(state)!
    expect(tab.expandedDigests["digest-sample-tool"]).toBe(true)
    expect(tab.expandedTools["sample-tool"]).toBe(true)
  })

  it("formats window title and groups transcript activity digests", () => {
    let state = createInitialAgentState()
    state = reduceAgentState(state, {
      type: "applySnapshot",
      snapshot: fixture.initialSnapshot,
    }).state
    expect(windowTitle(state)).toBe("M | Synthetic transcript [Running]")

    const blocks = groupTranscriptBlocks(
      fixture.resyncSnapshot.activeSession!.entries,
    )
    expect(blocks.map((b) => b.type)).toEqual([
      "user",
      "activityDigest",
      "assistant",
    ])
    expect(summarizeToolArgs("code-read_file", '{"path":"src/main.rs"}')).toBe(
      "src/main.rs",
    )
    expect(
      activitySummary(
        [
          ["code-read_file", false],
          ["code-shell", true],
        ],
        2,
      ),
    ).toBe("Running 1 · 1 read · 2 thoughts")
    expect(
      activitySummary(
        [
          ["code-shell", true],
          ["code-shell", false],
          ["code-shell", false],
          ["code-shell", false],
        ],
        0,
      ),
    ).toBe("Running 1 · 3 commands")

    const foldedAutoBlocks = groupTranscriptBlocks([
      {
        type: "toolCall",
        data: {
          id: "t-1",
          name: "code-list_dir",
          args: '{"path":"."}',
          status: "completed",
          output: "",
          editDiff: null,
        },
      },
      {
        type: "system",
        data: {
          id: "sys-auto",
          text: "auto mode allowed a shell effect without asking: code-shell",
        },
      },
      {
        type: "toolCall",
        data: {
          id: "t-2",
          name: "code-shell",
          args: '{"command":"git status"}',
          status: "completed",
          output: "",
          editDiff: null,
        },
      },
      {
        type: "system",
        data: {
          id: "sys-other",
          text: "Session compacted",
        },
      },
    ])
    expect(foldedAutoBlocks.map((b) => b.type)).toEqual([
      "activityDigest",
      "system",
    ])
    expect(
      foldedAutoBlocks[0].type === "activityDigest"
        ? foldedAutoBlocks[0].items.map((i) => i.kind)
        : [],
    ).toEqual(["toolCall", "notice", "toolCall"])
  })

  it("keeps a reasoning entry above the assistant message it precedes", () => {
    const blocks = groupTranscriptBlocks([
      {
        type: "assistant",
        data: {
          id: "r-1",
          text: "",
          reasoning: "thinking first",
          atMs: 1,
        },
      },
      {
        type: "assistant",
        data: { id: "m-1", text: "answer", reasoning: "", atMs: 2 },
      },
    ])
    expect(blocks.map((b) => b.type)).toEqual(["activityDigest", "assistant"])
    expect(
      blocks[0].type === "activityDigest"
        ? blocks[0].items.map((i) => i.kind)
        : [],
    ).toEqual(["reasoning"])
  })

  it("tracks turnActivityUpdated, preserves on turnCompleted, and clears on turnStarted/sessionReset", () => {
    let state = createInitialAgentState()
    state = reduceAgentState(state, {
      type: "applySnapshot",
      snapshot: fixture.initialSnapshot,
    }).state

    const activity = {
      turnId: "pilot-turn",
      step: 2,
      phase: "llmWaiting" as const,
      detail: "openai",
      phaseStartedAtMs: 1_700_000_000_000,
      llmMs: 12_000,
      toolMs: 350,
      llmRequests: 2,
      llmRetries: 1,
      toolCalls: 1,
      lastProviderEventAtMs: 1_700_000_002_000,
      lastRetryError: "503 Service Unavailable",
      stream: {
        rawFrames: 1,
        firstFrameMs: 1_200,
        firstFrameEvent: "message_start",
        lastFrameEvent: "message_start",
      },
    }

    state = reduceAgentState(state, {
      type: "applyViewEvent",
      event: {
        type: "turnActivityUpdated",
        data: { sessionId: "pilot-session", activity },
      },
      eventId: 41,
    }).state
    expect(activeTabOf(state)?.turnActivity).toEqual(activity)

    state = reduceAgentState(state, {
      type: "applyViewEvent",
      event: {
        type: "turnCompleted",
        data: { sessionId: "pilot-session", turnId: "pilot-turn", reason: "completed" },
      },
      eventId: 42,
    }).state
    expect(activeTabOf(state)?.turnActivity).toEqual(activity)

    state = reduceAgentState(state, {
      type: "applyViewEvent",
      event: {
        type: "turnStarted",
        data: { sessionId: "pilot-session", turnId: "turn-2", model: "gpt-5" },
      },
      eventId: 43,
    }).state
    expect(activeTabOf(state)?.turnActivity).toBeNull()

    state = reduceAgentState(state, {
      type: "applyViewEvent",
      event: {
        type: "turnActivityUpdated",
        data: { sessionId: "pilot-session", activity },
      },
      eventId: 44,
    }).state
    expect(activeTabOf(state)?.turnActivity).toEqual(activity)

    state = reduceAgentState(state, {
      type: "applyViewEvent",
      event: {
        type: "sessionReset",
        data: { sessionId: "pilot-session" },
      },
      eventId: 45,
    }).state
    expect(activeTabOf(state)?.turnActivity).toBeNull()
  })
})
