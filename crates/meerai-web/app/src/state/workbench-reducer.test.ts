import { describe, expect, it } from "vitest"

import {
  createInitialWorkbenchState,
  reduceWorkbenchState,
} from "./workbench-reducer.ts"

describe("workbenchReducer", () => {
  it("tracks per-session drafts and FIFO prompt queue", () => {
    let state = createInitialWorkbenchState("dark")
    state = reduceWorkbenchState(state, {
      type: "setDraft",
      sessionId: "s1",
      text: "hello",
    })
    expect(state.drafts["s1"]).toBe("hello")

    state = reduceWorkbenchState(state, {
      type: "enqueuePrompt",
      sessionId: "s1",
      item: { id: "q1", prompt: "first", display: "first" },
    })
    state = reduceWorkbenchState(state, {
      type: "enqueuePrompt",
      sessionId: "s1",
      item: { id: "q2", prompt: "second", display: "second" },
    })
    expect(state.pendingQueue["s1"]?.map((i) => i.id)).toEqual(["q1", "q2"])

    state = reduceWorkbenchState(state, {
      type: "updateQueuedPrompt",
      sessionId: "s1",
      id: "q2",
      text: "edited second",
    })
    expect(state.pendingQueue["s1"]?.[1]?.prompt).toBe("edited second")

    state = reduceWorkbenchState(state, {
      type: "shiftQueuedPrompt",
      sessionId: "s1",
    })
    expect(state.pendingQueue["s1"]?.map((i) => i.id)).toEqual(["q2"])

    state = reduceWorkbenchState(state, { type: "clearDraft", sessionId: "s1" })
    expect(state.drafts["s1"]).toBeUndefined()
  })

  it("tracks modal state, panels, prompt history deduplication, and shell runs", () => {
    let state = createInitialWorkbenchState()
    state = reduceWorkbenchState(state, { type: "pushHistory", entry: "first" })
    state = reduceWorkbenchState(state, {
      type: "pushHistory",
      entry: "second",
    })
    state = reduceWorkbenchState(state, { type: "pushHistory", entry: "first" })
    expect(state.promptHistory).toEqual(["second", "first"])

    state = reduceWorkbenchState(state, {
      type: "openModal",
      modal: { kind: "controlPanel", tab: "context" },
    })
    expect(state.activeModal).toEqual({ kind: "controlPanel", tab: "context" })

    state = reduceWorkbenchState(state, { type: "toggleSessionsRail" })
    expect(state.sessionsRailOpen).toBe(false)

    state = reduceWorkbenchState(state, {
      type: "startShellRun",
      sessionId: "s1",
      run: {
        id: "r1",
        command: "ls",
        output: null,
        error: null,
        running: true,
        startedAtMs: 1,
      },
    })
    state = reduceWorkbenchState(state, {
      type: "finishShellRun",
      sessionId: "s1",
      runId: "r1",
      output: "README.md",
      error: null,
    })
    expect(state.shellRuns["s1"]?.[0]?.running).toBe(false)
    expect(state.shellRuns["s1"]?.[0]?.output).toBe("README.md")
  })
})
