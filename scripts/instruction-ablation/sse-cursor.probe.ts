// Judge only: stage in src/transport as sse-cursor.probe.test.ts after the task run.
import { expect, it } from "vitest"
import fixture from "../../fixtures/transcript.json"
import type { AgentAction } from "@/state/transcript-reducer"
import { AgentStreamManager, type EventSourceLike } from "./sse"

async function observe(id: string) {
  const source: EventSourceLike = {
    readyState: 1,
    onmessage: null,
    onerror: null,
    close() {},
  }
  const actions: AgentAction[] = []
  const manager = new AgentStreamManager({
    dispatch: (action) => actions.push(action),
    dispatchBatch: (batch) => actions.push(...batch),
    getLastEventId: () => 40,
    getConnection: () => "connected",
    fetchImpl: async () => Response.json(fixture.initialSnapshot),
    createEventSource: () => source,
  })
  try {
    await manager.start()
    expect(source.onmessage).not.toBeNull()
    source.onmessage?.(new MessageEvent<string>("message", {
      lastEventId: id,
      data: JSON.stringify(fixture.frames[0].event),
    }))
    manager.flushDeltas()
    return actions.filter((action) => action.type === "applyViewEvent")
  } finally {
    manager.stop()
  }
}

it("valid: exactly represented unsigned decimal cursors", async () => {
  for (const [raw, expected] of [["0", 0], ["0041", 41], ["9007199254740991", Number.MAX_SAFE_INTEGER]] as const) {
    expect((await observe(raw))[0]?.eventId, raw).toBe(expected)
  }
})

it("invalid: malformed IDs never become replay cursors", async () => {
  for (const raw of ["", " ", "44\n", " 41", "+41", "-0", "-1", "41.0", "1e3", "0x40", "9007199254740992", "9007199254740993"]) {
    const events = await observe(raw)
    expect(events, JSON.stringify(raw)).toHaveLength(1)
    expect(events[0]?.eventId, JSON.stringify(raw)).toBeUndefined()
  }
})

it("payload: a message with no usable cursor is still delivered", async () => {
  expect(await observe("not-an-id")).toEqual([
    expect.objectContaining({ type: "applyViewEvent", event: fixture.frames[0].event }),
  ])
})
