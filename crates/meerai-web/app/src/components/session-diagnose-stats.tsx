import type { ReactNode } from "react"

import type {
  ContextBreakdownDto,
  LoopDto,
  UsageDto,
} from "@/protocol/generated"

export interface SessionDiagnoseStatsProps {
  usage?: UsageDto | null
  context?: ContextBreakdownDto | null
  loopState?: LoopDto | null
  footer?: ReactNode
}

function StatRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-0.5">
      <span className="text-muted-foreground text-2xs">{label}</span>
      <span className="text-foreground text-2xs font-mono tabular-nums">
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

export function SessionDiagnoseStats({
  usage,
  context,
  loopState,
  footer,
}: SessionDiagnoseStatsProps) {
  const promptTokens = usage?.promptTokens
  const cachedTokens = usage?.cachedTokens
  const cacheHit =
    promptTokens != null && promptTokens > 0 && cachedTokens != null
      ? `${Math.round((cachedTokens / promptTokens) * 100)}%`
      : "—"

  return (
    <>
      <StatRow label="Last request input" value={formatTokens(promptTokens)} />
      <StatRow
        label="Last request output"
        value={formatTokens(usage?.completionTokens)}
      />
      <StatRow label="Last request cache hit" value={cacheHit} />
      <StatRow
        label="Last request cache writes"
        value={formatTokens(usage?.cacheCreationTokens)}
      />
      <StatRow label="Estimated cost" value={formatCost(usage?.estCostUsd)} />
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
