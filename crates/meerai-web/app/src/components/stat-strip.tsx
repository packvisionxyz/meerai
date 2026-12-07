import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

export type StatTone = "neutral" | "info" | "success" | "warning" | "error"

const TONE_CLASS: Record<StatTone, string> = {
  neutral: "border-border bg-surface-subtle text-foreground",
  info: "border-info/40 bg-status-info-bg text-info",
  success: "border-success/40 bg-status-success-bg text-success",
  warning: "border-warning/40 bg-status-warning-bg text-warning",
  error: "border-destructive/40 bg-status-error-bg text-destructive",
}

export interface StatItem {
  id: string
  label: string
  value: ReactNode
  tone?: StatTone
  title?: string
}

export interface StatStripProps {
  items: ReadonlyArray<StatItem>
  ariaLabel: string
  className?: string
}

export function StatStrip({ items, ariaLabel, className }: StatStripProps) {
  if (items.length === 0) return null
  return (
    <ul
      aria-label={ariaLabel}
      className={cn("flex flex-wrap items-center gap-1.5", className)}
    >
      {items.map((item) => (
        <li
          key={item.id}
          title={item.title}
          aria-label={`${item.label}: ${String(item.value)}`}
          className={cn(
            "text-3xs inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 font-medium tabular-nums",
            TONE_CLASS[item.tone ?? "neutral"],
          )}
        >
          <span className="text-muted-foreground">{item.label}</span>
          <span className="font-mono font-semibold">{item.value}</span>
        </li>
      ))}
    </ul>
  )
}
