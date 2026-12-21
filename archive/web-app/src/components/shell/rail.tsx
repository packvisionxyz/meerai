import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

export function RailHeader({
  label,
  count,
  actions,
  className,
}: {
  label: string
  count?: ReactNode
  actions?: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "flex h-11 shrink-0 items-center justify-between gap-2 px-3.5",
        className,
      )}
    >
      <span className="flex min-w-0 items-center gap-2">
        <span className="text-muted-foreground text-3xs font-semibold tracking-[0.14em] uppercase">
          {label}
        </span>
        {count !== undefined && (
          <span className="bg-surface-high text-faint text-3xs rounded-full px-1.5 py-0.5 font-mono tabular-nums">
            {count}
          </span>
        )}
      </span>
      {actions && (
        <span className="flex shrink-0 items-center gap-0.5">{actions}</span>
      )}
    </div>
  )
}

export function RailSectionLabel({
  label,
  count,
  actions,
  className,
}: {
  label: string
  count?: ReactNode
  actions?: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "flex items-center justify-between gap-2 px-3.5 pt-3 pb-1.5",
        className,
      )}
    >
      <span className="flex min-w-0 items-center gap-2">
        <span className="text-muted-foreground text-3xs font-semibold tracking-[0.14em] uppercase">
          {label}
        </span>
        {count !== undefined && (
          <span className="text-faint text-3xs font-mono tabular-nums">
            {count}
          </span>
        )}
      </span>
      {actions && (
        <span className="flex shrink-0 items-center gap-0.5">{actions}</span>
      )}
    </div>
  )
}

export function RailFooter({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "border-sidebar-border bg-sidebar shrink-0 border-t px-2.5 py-2.5",
        className,
      )}
    >
      {children}
    </div>
  )
}

export function RailBody({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <div className={cn("min-h-0 flex-1 overflow-y-auto px-2 pb-2", className)}>
      {children}
    </div>
  )
}

export function RailRow({
  active,
  disabled,
  className,
  children,
}: {
  active?: boolean
  disabled?: boolean
  className?: string
  children: ReactNode
}) {
  return (
    <div
      className={cn(
        "group/rail-row relative flex items-center rounded-md text-xs transition-colors",
        active
          ? "bg-surface-active text-foreground"
          : "text-sidebar-foreground/80",
        !active &&
          (disabled
            ? "cursor-not-allowed opacity-60"
            : "hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"),
        className,
      )}
    >
      {active && (
        <span
          aria-hidden="true"
          className="bg-primary absolute top-1/2 left-0 h-5 w-0.5 -translate-y-1/2 rounded-full"
        />
      )}
      {children}
    </div>
  )
}
