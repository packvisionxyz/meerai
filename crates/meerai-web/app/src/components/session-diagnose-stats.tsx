import { type ReactNode, useEffect, useState } from "react"

import type {
  ContextBreakdownDto,
  LoopDto,
  TurnActivityDto,
  TurnMetricsDto,
  UsageDto,
} from "@/protocol/generated"

import {
  computeLiveTurnTiming,
  formatCompactDuration,
  formatWireSummary,
  formatWireTitle,
} from "@/lib/turn-activity.ts"
import { cn } from "@/lib/utils.ts"

export interface SessionDiagnoseStatsProps {
  usage?: UsageDto | null
  context?: ContextBreakdownDto | null
  loopState?: LoopDto | null
  metrics?: TurnMetricsDto | null
  activity?: TurnActivityDto | null
  isRunning?: boolean
  compact?: boolean
  footer?: ReactNode
}

function StatRow({
  label,
  value,
  valueClassName,
  title,
}: {
  label: string
  value: string
  valueClassName?: string
  title?: string
}) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-0.5">
      <span className="text-muted-foreground text-2xs">{label}</span>
      <span
        className={cn(
          "text-foreground text-2xs truncate font-mono tabular-nums",
          valueClassName,
        )}
        title={title ?? value}
      >
        {value}
      </span>
    </div>
  )
}

function formatTokens(value: number | null | undefined): string {
  return value?.toLocaleString() ?? "—"
}

function formatCost(value: number | null | undefined): string {
  return value != null && Number.isFinite(value) && value >= 0
    ? `$${value.toFixed(4)}`
    : "—"
}

function formatSpeed(value: number | null | undefined): string {
  return value != null && Number.isFinite(value) && value >= 0
    ? `${value.toFixed(1)} tok/s`
    : "—"
}

function formatLastTurn(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms) || ms < 0) return "—"
  return formatCompactDuration(ms)
}

export function SessionDiagnoseStats({
  usage,
  context,
  loopState,
  metrics,
  activity,
  isRunning = false,
  compact = false,
  footer,
}: SessionDiagnoseStatsProps) {
  const [nowMs, setNowMs] = useState(() => Date.now())
  const [showDetails, setShowDetails] = useState(false)

  useEffect(() => {
    if (!isRunning || !activity) return
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [isRunning, activity])

  const timing = activity
    ? computeLiveTurnTiming(activity, isRunning, nowMs)
    : null
  const phaseValue = timing && activity
    ? isRunning
      ? `${timing.phaseLabel} ${formatCompactDuration(timing.phaseElapsedMs)}${timing.isStalled && timing.providerIdleMs !== null ? ` (idle ${formatCompactDuration(timing.providerIdleMs)})` : ""}`
      : activity.step > 0
        ? `idle · step ${activity.step}`
        : "idle"
    : isRunning
      ? "running"
      : null
  const llmValue = timing && activity
    ? `${formatCompactDuration(timing.llmMs)} · ${activity.llmRequests} req${activity.llmRetries > 0 ? ` · ${activity.llmRetries} retry` : ""}`
    : null
  const toolValue = timing && activity
    ? `${formatCompactDuration(timing.toolMs)} · ${activity.toolCalls} calls · s${activity.step}`
    : null

  const promptTokens = usage?.promptTokens
  const cachedTokens = usage?.cachedTokens
  const cacheHit =
    promptTokens != null && promptTokens > 0 && cachedTokens != null
      ? `${Math.round((cachedTokens / promptTokens) * 100)}%`
      : null

  if (!compact) {
    return (
      <>
        <StatRow label="Phase" value={phaseValue ?? "—"} />
        <StatRow label="LLM time" value={llmValue ?? "—"} />
        {activity?.stream && (
          <StatRow
            label="Wire / TTFT"
            value={formatWireSummary(activity.stream)}
            title={formatWireTitle(activity.stream)}
          />
        )}
        <StatRow label="Tool time" value={toolValue ?? "—"} />
        {activity?.lastRetryError && (
          <StatRow
            label="Last retry error"
            value={activity.lastRetryError}
            valueClassName="text-warning"
          />
        )}
        <StatRow label="Last request input" value={formatTokens(promptTokens)} />
        <StatRow
          label="Last request output"
          value={formatTokens(usage?.completionTokens)}
        />
        <StatRow label="Last request cache hit" value={cacheHit ?? "—"} />
        <StatRow
          label="Last request cache writes"
          value={formatTokens(usage?.cacheCreationTokens)}
        />
        <StatRow label="Estimated cost" value={formatCost(usage?.estCostUsd)} />
        <StatRow label="Output speed" value={formatSpeed(metrics?.tokensPerSec)} />
        <StatRow label="Last turn" value={formatLastTurn(metrics?.lastTurnMs)} />
        <StatRow
          label="Estimated context"
          value={
            context && context.contextWindowTokens > 0
              ? `${formatTokens(context.estimatedTotalTokens)} / ${formatTokens(context.contextWindowTokens)}`
              : "—"
          }
        />
        <StatRow
          label="Memory tokens"
          value={formatTokens(context?.memoryTokens)}
        />
        <StatRow
          label="Tool schema tokens"
          value={formatTokens(context?.toolSchemasTokens)}
        />
        {context && context.verbatimWindowTurns > 0 && (
          <StatRow
            label="Verbatim window"
            value={`${context.turnsInVerbatimWindow}/${context.verbatimWindowTurns} turns`}
          />
        )}
        {loopState && <StatRow label="Loop phase" value={loopState.phase} />}
        <p className="text-faint text-2xs py-0.5">— means no data reported.</p>
        {footer}
      </>
    )
  }

  const primaryRows: ReactNode[] = []
  if (phaseValue !== null) {
    primaryRows.push(<StatRow key="phase" label="Phase" value={phaseValue} />)
  }
  if (llmValue !== null) {
    primaryRows.push(<StatRow key="llm" label="LLM time" value={llmValue} />)
  }
  if (activity?.stream) {
    primaryRows.push(
      <StatRow
        key="wire"
        label="Wire / TTFT"
        value={formatWireSummary(activity.stream)}
        title={formatWireTitle(activity.stream)}
      />,
    )
  }
  if (toolValue !== null) {
    primaryRows.push(<StatRow key="tool" label="Tool time" value={toolValue} />)
  }
  if (activity?.lastRetryError) {
    primaryRows.push(
      <StatRow
        key="retry"
        label="Last retry error"
        value={activity.lastRetryError}
        valueClassName="text-warning"
      />,
    )
  }
  if (context && context.contextWindowTokens > 0) {
    primaryRows.push(
      <StatRow
        key="ctx"
        label="Estimated context"
        value={`${formatTokens(context.estimatedTotalTokens)} / ${formatTokens(context.contextWindowTokens)}`}
      />,
    )
  }
  if (cacheHit !== null) {
    primaryRows.push(
      <StatRow key="cache-hit" label="Last request cache hit" value={cacheHit} />,
    )
  }
  if (
    usage?.estCostUsd != null &&
    Number.isFinite(usage.estCostUsd) &&
    usage.estCostUsd >= 0
  ) {
    primaryRows.push(
      <StatRow
        key="cost"
        label="Estimated cost"
        value={formatCost(usage.estCostUsd)}
      />,
    )
  }
  if (
    metrics?.tokensPerSec != null &&
    Number.isFinite(metrics.tokensPerSec) &&
    metrics.tokensPerSec >= 0
  ) {
    primaryRows.push(
      <StatRow
        key="speed"
        label="Output speed"
        value={formatSpeed(metrics.tokensPerSec)}
      />,
    )
  }
  if (
    metrics?.lastTurnMs != null &&
    Number.isFinite(metrics.lastTurnMs) &&
    metrics.lastTurnMs >= 0
  ) {
    primaryRows.push(
      <StatRow
        key="last-turn"
        label="Last turn"
        value={formatLastTurn(metrics.lastTurnMs)}
      />,
    )
  }
  if (loopState) {
    primaryRows.push(
      <StatRow key="loop" label="Loop phase" value={loopState.phase} />,
    )
  }

  const detailRows: ReactNode[] = []
  if (promptTokens != null) {
    detailRows.push(
      <StatRow
        key="in"
        label="Last request input"
        value={formatTokens(promptTokens)}
      />,
    )
  }
  if (usage?.completionTokens != null) {
    detailRows.push(
      <StatRow
        key="out"
        label="Last request output"
        value={formatTokens(usage.completionTokens)}
      />,
    )
  }
  if (usage?.cacheCreationTokens != null) {
    detailRows.push(
      <StatRow
        key="cache-writes"
        label="Last request cache writes"
        value={formatTokens(usage.cacheCreationTokens)}
      />,
    )
  }
  if (context?.memoryTokens != null) {
    detailRows.push(
      <StatRow
        key="mem"
        label="Memory tokens"
        value={formatTokens(context.memoryTokens)}
      />,
    )
  }
  if (context?.toolSchemasTokens != null) {
    detailRows.push(
      <StatRow
        key="tools"
        label="Tool schema tokens"
        value={formatTokens(context.toolSchemasTokens)}
      />,
    )
  }
  if (context && context.verbatimWindowTurns > 0) {
    detailRows.push(
      <StatRow
        key="verbatim"
        label="Verbatim window"
        value={`${context.turnsInVerbatimWindow}/${context.verbatimWindowTurns} turns`}
      />,
    )
  }

  if (primaryRows.length === 0 && detailRows.length === 0) {
    return (
      <>
        <p className="text-faint text-2xs py-0.5">No telemetry reported yet.</p>
        {footer}
      </>
    )
  }

  return (
    <>
      {primaryRows}
      {detailRows.length > 0 && (
        <>
          <button
            type="button"
            onClick={() => setShowDetails((v) => !v)}
            className="text-muted-foreground hover:text-foreground text-2xs py-0.5 text-left transition-colors"
          >
            {showDetails ? "Hide details" : "More details"}
          </button>
          {showDetails && detailRows}
        </>
      )}
      {footer}
    </>
  )
}
