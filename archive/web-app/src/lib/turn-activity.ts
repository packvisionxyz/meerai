import type {
  StreamProbeDto,
  TurnActivityDto,
  TurnPhaseDto,
} from "@/protocol/generated"

export function isLlmPhase(phase: TurnPhaseDto): boolean {
  return (
    phase === "routingWait" ||
    phase === "llmConnecting" ||
    phase === "llmWaiting" ||
    phase === "llmStreaming" ||
    phase === "llmToolArgs" ||
    phase === "llmRetrying" ||
    phase === "compacting"
  )
}

export function isToolPhase(phase: TurnPhaseDto): boolean {
  return phase === "runningTools"
}

export function formatTurnPhaseLabel(activity: TurnActivityDto): string {
  switch (activity.phase) {
    case "routingWait":
      return "llm: queue"
    case "llmConnecting":
      return "llm: request"
    case "llmWaiting":
      return "llm: waiting"
    case "llmStreaming":
      return "llm: streaming"
    case "llmToolArgs":
      return activity.detail
        ? `llm: tool args (${activity.detail})`
        : "llm: tool args"
    case "llmRetrying":
      return activity.detail ? `llm: retry ${activity.detail}` : "llm: retry"
    case "compacting":
      return "llm: compact"
    case "waitingApproval":
      return "approval"
    case "waitingQuestion":
      return "question"
    case "runningTools":
      return activity.detail ? `tool: ${activity.detail}` : "tool"
    case "runningHook":
      return activity.detail ? `hook: ${activity.detail}` : "hook"
  }
}

export function formatCompactDuration(ms: number): string {
  const safe = Math.max(0, ms)
  if (safe >= 60_000) {
    const totalSecs = Math.floor(safe / 1000)
    return `${Math.floor(totalSecs / 60)}m${totalSecs % 60}s`
  }
  if (safe >= 1000) {
    return `${(safe / 1000).toFixed(1)}s`
  }
  return `${Math.round(safe)}ms`
}

export interface LiveTurnTiming {
  phaseLabel: string
  phaseElapsedMs: number
  llmMs: number
  toolMs: number
  providerIdleMs: number | null
  isStalled: boolean
}

export function computeLiveTurnTiming(
  activity: TurnActivityDto,
  isRunning: boolean,
  nowMs: number,
): LiveTurnTiming {
  const phaseElapsedMs = Math.max(0, nowMs - activity.phaseStartedAtMs)
  const llmMs =
    activity.llmMs + (isRunning && isLlmPhase(activity.phase) ? phaseElapsedMs : 0)
  const toolMs =
    activity.toolMs +
    (isRunning && isToolPhase(activity.phase) ? phaseElapsedMs : 0)
  const awaitingProvider =
    activity.phase === "llmWaiting" ||
    activity.phase === "llmStreaming" ||
    activity.phase === "llmToolArgs"
  const providerIdleMs =
    isRunning && awaitingProvider && activity.lastProviderEventAtMs != null
      ? Math.max(0, nowMs - activity.lastProviderEventAtMs)
      : null
  const isStalled = providerIdleMs != null && providerIdleMs >= 5_000

  return {
    phaseLabel: formatTurnPhaseLabel(activity),
    phaseElapsedMs,
    llmMs,
    toolMs,
    providerIdleMs,
    isStalled,
  }
}

export function formatWireSummary(stream: StreamProbeDto): string {
  const n = stream.rawFrames
  if (n === 0 && stream.firstTokenMs == null) {
    return "0 frames (connecting)"
  }
  const ff =
    stream.firstFrameMs != null
      ? formatCompactDuration(stream.firstFrameMs)
      : null
  const ft =
    stream.firstTokenMs != null
      ? formatCompactDuration(stream.firstTokenMs)
      : null
  const ev = stream.firstFrameEvent ? ` (${stream.firstFrameEvent})` : ""
  if (ff != null && ft != null) {
    return `1st ${ff}${ev} · TTFT ${ft} · ${n}f`
  }
  if (ff != null) {
    return `1st ${ff}${ev} · TTFT — · ${n}f`
  }
  if (ft != null) {
    return `TTFT ${ft}`
  }
  return `${n}f`
}

export function formatWireTitle(stream: StreamProbeDto): string {
  const parts = [`Raw SSE frames: ${stream.rawFrames}`]
  if (stream.firstFrameMs != null) {
    parts.push(
      `1st frame: ${formatCompactDuration(stream.firstFrameMs)}${stream.firstFrameEvent ? ` (${stream.firstFrameEvent})` : ""}`,
    )
  }
  if (stream.firstTokenMs != null) {
    parts.push(`TTFT: ${formatCompactDuration(stream.firstTokenMs)}`)
  }
  if (stream.lastFrameEvent) {
    parts.push(`last frame: ${stream.lastFrameEvent}`)
  }
  return parts.join(" · ")
}

export function formatStatusWireHint(
  activity: TurnActivityDto,
  providerIdleMs: number | null,
): string | null {
  if (activity.phase !== "llmWaiting") return null
  const parts: string[] = []
  const stream = activity.stream
  if (stream && stream.firstFrameMs != null && stream.firstTokenMs == null) {
    let hint = `1st ${formatCompactDuration(stream.firstFrameMs)} · ${stream.rawFrames}f`
    if (stream.rawFrames > 1 && stream.lastFrameEvent) {
      hint += ` ${stream.lastFrameEvent}`
    }
    parts.push(hint)
  }
  if (providerIdleMs != null && providerIdleMs >= 5_000) {
    parts.push(`idle ${formatCompactDuration(providerIdleMs)}`)
  }
  return parts.length > 0 ? parts.join(" · ") : null
}
