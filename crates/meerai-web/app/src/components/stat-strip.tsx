import { cn } from "@/lib/utils.ts"

export type StatTone = "neutral" | "info" | "success" | "warning" | "error"

const TONE_CLASS: Record<StatTone, string> = {
  neutral: "border-border bg-card text-foreground",
  info: "border-info/30 bg-status-info-bg text-info",
  success: "border-success/30 bg-status-success-bg text-success",
  warning: "border-warning/30 bg-status-warning-bg text-warning",
  error: "border-destructive/30 bg-status-error-bg text-destructive",
}

const DOT_CLASS: Record<StatTone, string> = {
  neutral: "bg-muted-foreground",
  info: "bg-info",
  success: "bg-success",
  warning: "bg-warning",
  error: "bg-destructive",
}

export interface StatItem {
  id: string
  label: string
  value: string | number
  tone?: StatTone
  title?: string
}

export interface StatStripProps {
  items: ReadonlyArray<StatItem>
  ariaLabel: string
  variant?: "compact" | "strip"
  className?: string
}

export function StatStrip({
  items,
  ariaLabel,
  variant = "compact",
  className,
}: StatStripProps) {
  if (items.length === 0) return null

  if (variant === "strip") {
    return (
      <ul
        aria-label={ariaLabel}
        className={cn(
          "border-border bg-card divide-border grid grid-cols-2 divide-x divide-y overflow-hidden rounded-xl border sm:grid-flow-col sm:grid-cols-none sm:divide-y-0",
          className,
        )}
      >
        {items.map((item) => {
          const tone = item.tone ?? "neutral"
          return (
            <li
              key={item.id}
              title={item.title}
              className="flex flex-col gap-1 px-3.5 py-2.5 tabular-nums"
            >
              <span className="text-muted-foreground text-3xs flex items-center gap-1.5 font-medium tracking-[0.06em] uppercase">
                <span
                  aria-hidden="true"
                  className={cn("size-1.5 shrink-0 rounded-full", DOT_CLASS[tone])}
                />
                <span className="truncate">{item.label}</span>
              </span>
              <span className="text-foreground font-mono text-base font-semibold tracking-tight">
                {item.value}
              </span>
            </li>
          )
        })}
      </ul>
    )
  }

  return (
    <ul
      aria-label={ariaLabel}
      className={cn("flex flex-wrap items-center gap-1.5", className)}
    >
      {items.map((item) => {
        const tone = item.tone ?? "neutral"
        return (
          <li
            key={item.id}
            title={item.title}
            className={cn(
              "text-3xs inline-flex items-center gap-1.5 rounded-md border px-2 py-0.5 font-medium tabular-nums",
              TONE_CLASS[tone],
            )}
          >
            <span
              aria-hidden="true"
              className={cn("size-1.5 shrink-0 rounded-full", DOT_CLASS[tone])}
            />
            <span className="text-muted-foreground">{item.label}</span>
            <span className="font-mono font-semibold">{item.value}</span>
          </li>
        )
      })}
    </ul>
  )
}
