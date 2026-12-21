import type { SnapshotResponse, ViewEvent } from "@/protocol/generated"
import type {
  AgentAction,
  ConnectionState,
} from "@/state/transcript-reducer.ts"

import {
  type FetchLike,
  fetchSessionDetail,
  fetchSnapshot,
  HttpApiError,
} from "./http.ts"

export interface EventSourceLike {
  readonly readyState: number
  onmessage: ((event: MessageEvent<string>) => void) | null
  onerror: ((event: Event) => void) | null
  close(): void
}

export type EventSourceFactory = (url: string) => EventSourceLike

interface PendingDeltaItem {
  event: Extract<ViewEvent, { type: "textDelta" | "reasoningDelta" }>
  eventId?: number
}

export interface StreamHooks {
  dispatch: (action: AgentAction) => void
  dispatchBatch: (actions: ReadonlyArray<AgentAction>) => void
  getLastEventId: () => number
  getConnection: () => ConnectionState
  fetchImpl?: FetchLike
  createEventSource?: EventSourceFactory
  scheduleFrame?: (cb: () => void) => number
  cancelFrame?: (handle: number) => void
  setTimer?: (cb: () => void, ms: number) => ReturnType<typeof setTimeout>
  clearTimer?: (handle: ReturnType<typeof setTimeout>) => void
  minBackoffMs?: number
  maxBackoffMs?: number
}

const DEFAULT_MIN_BACKOFF_MS = 50
const DEFAULT_MAX_BACKOFF_MS = 5000

function defaultCreateEventSource(url: string): EventSourceLike {
  return new EventSource(url)
}

function parseEventSeq(raw: string): number | undefined {
  if (!raw) return undefined
  const parsed = Number(raw)
  return Number.isInteger(parsed) && parsed >= 0 ? parsed : undefined
}

function isViewEvent(value: unknown): value is ViewEvent {
  return (
    value !== null &&
    typeof value === "object" &&
    "type" in value &&
    typeof (value as { type: unknown }).type === "string"
  )
}

export class AgentStreamManager {
  private readonly hooks: StreamHooks
  private readonly fetchImpl: FetchLike | undefined
  private readonly createEventSource: EventSourceFactory
  private readonly scheduleFrame: ((cb: () => void) => number) | null
  private readonly cancelFrame: ((handle: number) => void) | null
  private readonly setTimer: (
    cb: () => void,
    ms: number,
  ) => ReturnType<typeof setTimeout>
  private readonly clearTimer: (handle: ReturnType<typeof setTimeout>) => void
  private readonly minBackoffMs: number
  private readonly maxBackoffMs: number

  private source: EventSourceLike | null = null
  private pendingDeltas: PendingDeltaItem[] = []
  private frameHandle: number | null = null
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null
  private reconnectAttempt = 0
  private generation = 0
  private stopped = true
  private abortController: AbortController | null = null

  constructor(hooks: StreamHooks) {
    this.hooks = hooks
    this.fetchImpl = hooks.fetchImpl
    this.createEventSource = hooks.createEventSource ?? defaultCreateEventSource
    this.scheduleFrame =
      hooks.scheduleFrame ??
      (typeof globalThis.requestAnimationFrame === "function"
        ? globalThis.requestAnimationFrame.bind(globalThis)
        : null)
    this.cancelFrame =
      hooks.cancelFrame ??
      (typeof globalThis.cancelAnimationFrame === "function"
        ? globalThis.cancelAnimationFrame.bind(globalThis)
        : null)
    this.setTimer = hooks.setTimer ?? globalThis.setTimeout.bind(globalThis)
    this.clearTimer =
      hooks.clearTimer ?? globalThis.clearTimeout.bind(globalThis)
    this.minBackoffMs = hooks.minBackoffMs ?? DEFAULT_MIN_BACKOFF_MS
    this.maxBackoffMs = hooks.maxBackoffMs ?? DEFAULT_MAX_BACKOFF_MS
  }

  start(): Promise<void> {
    this.stopped = false
    this.reconnectAttempt = 0
    return this.resync()
  }

  stop(): void {
    this.stopped = true
    this.generation += 1
    this.clearScheduledWork()
    this.closeStream()
    this.pendingDeltas = []
  }

  reconnect(): Promise<void> {
    this.stopped = false
    this.reconnectAttempt = 0
    this.hooks.dispatch({
      type: "setConnection",
      connection: "connecting",
      errorBanner: null,
    })
    return this.resync()
  }

  async resync(): Promise<void> {
    if (this.stopped) return
    const gen = ++this.generation
    this.clearScheduledWork()
    this.closeStream()
    this.pendingDeltas = []
    const controller = new AbortController()
    this.abortController = controller

    let cursor: number | null = null
    try {
      const snapshot: SnapshotResponse = await fetchSnapshot(
        this.fetchImpl,
        controller.signal,
      )
      if (this.stopped || gen !== this.generation) return
      cursor = snapshot.eventId
      this.reconnectAttempt = 0
      this.hooks.dispatch({ type: "applySnapshot", snapshot })
    } catch (error) {
      if (this.stopped || gen !== this.generation) return
      const message = error instanceof Error ? error.message : String(error)
      const isAuthFailure =
        error instanceof HttpApiError && error.status === 401
      if (isAuthFailure) {
        this.hooks.dispatch({
          type: "setConnection",
          connection: "disconnected",
          errorBanner: message,
        })
        return
      }
      this.hooks.dispatch({
        type: "setConnection",
        connection: "reconnecting",
        errorBanner: message,
      })
      this.scheduleReconnect(gen)
      return
    }

    this.openEventStream(gen, cursor)
  }

  async hydrateSession(sessionId: string): Promise<void> {
    if (this.stopped) return
    try {
      const detail = await fetchSessionDetail(sessionId, this.fetchImpl)
      if (this.stopped) return
      this.hooks.dispatch({ type: "applySessionDetail", detail })
    } catch (error) {
      if (this.stopped) return
      const message = error instanceof Error ? error.message : String(error)
      this.hooks.dispatch({ type: "setError", message })
    }
  }

  get activeStreamCount(): number {
    return this.source ? 1 : 0
  }

  flushDeltas(): void {
    if (this.frameHandle !== null && this.cancelFrame) {
      this.cancelFrame(this.frameHandle)
    }
    this.frameHandle = null
    if (this.pendingDeltas.length === 0) return
    const batch = this.pendingDeltas
    this.pendingDeltas = []
    this.hooks.dispatchBatch(
      batch.map((item) => ({
        type: "applyViewEvent",
        event: item.event,
        eventId: item.eventId,
      })),
    )
  }

  private scheduleDeltaFlush(): void {
    if (this.frameHandle !== null) return
    if (!this.scheduleFrame) {
      this.flushDeltas()
      return
    }
    this.frameHandle = this.scheduleFrame(() => {
      this.frameHandle = null
      this.flushDeltas()
    })
  }

  private openEventStream(gen: number, afterEventId: number | null): void {
    if (this.stopped || gen !== this.generation) return
    this.closeStream()

    const cursor = afterEventId ?? this.hooks.getLastEventId()
    const url = cursor > 0 ? `/api/events?after=${cursor}` : "/api/events"
    let es: EventSourceLike
    try {
      es = this.createEventSource(url)
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error)
      this.hooks.dispatch({
        type: "setConnection",
        connection: "reconnecting",
        errorBanner: `Failed to open event stream: ${msg}`,
      })
      this.scheduleReconnect(gen)
      return
    }

    this.source = es

    es.onmessage = (rawEvent: MessageEvent<string>) => {
      if (this.stopped || gen !== this.generation || this.source !== es) return
      if (typeof rawEvent.data !== "string") return

      let parsed: unknown
      try {
        parsed = JSON.parse(rawEvent.data)
      } catch {
        return
      }
      if (!isViewEvent(parsed)) return

      const seq = parseEventSeq(rawEvent.lastEventId)
      if (parsed.type === "textDelta" || parsed.type === "reasoningDelta") {
        this.pendingDeltas.push({ event: parsed, eventId: seq })
        this.scheduleDeltaFlush()
        return
      }

      this.flushDeltas()
      this.reconnectAttempt = 0

      if (parsed.type === "hostDisconnected") {
        this.closeStream()
        this.hooks.dispatch({
          type: "applyViewEvent",
          event: parsed,
          eventId: seq,
        })
        return
      }

      if (parsed.type === "resyncRequired") {
        this.hooks.dispatch({
          type: "applyViewEvent",
          event: parsed,
          eventId: seq,
        })
        void this.resync()
        return
      }

      this.hooks.dispatch({
        type: "applyViewEvent",
        event: parsed,
        eventId: seq,
      })
    }

    es.onerror = () => {
      if (this.stopped || gen !== this.generation || this.source !== es) return
      this.flushDeltas()
      this.closeStream()
      if (this.hooks.getConnection() !== "disconnected") {
        this.hooks.dispatch({
          type: "setConnection",
          connection: "reconnecting",
        })
      }
      this.scheduleReconnect(gen)
    }
  }

  private scheduleReconnect(gen: number): void {
    if (this.stopped || gen !== this.generation || this.reconnectTimer !== null)
      return
    const delay = Math.min(
      this.maxBackoffMs,
      this.minBackoffMs * 2 ** this.reconnectAttempt,
    )
    this.reconnectAttempt += 1
    this.reconnectTimer = this.setTimer(() => {
      this.reconnectTimer = null
      if (!this.stopped && gen === this.generation) {
        void this.resync()
      }
    }, delay)
  }

  private closeStream(): void {
    if (this.source) {
      this.source.onmessage = null
      this.source.onerror = null
      this.source.close()
      this.source = null
    }
  }

  private clearScheduledWork(): void {
    if (this.abortController) {
      this.abortController.abort()
      this.abortController = null
    }
    if (this.frameHandle !== null && this.cancelFrame) {
      this.cancelFrame(this.frameHandle)
    }
    this.frameHandle = null
    if (this.reconnectTimer !== null) {
      this.clearTimer(this.reconnectTimer)
      this.reconnectTimer = null
    }
  }
}
