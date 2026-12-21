import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

export type EmptyStateTone = "neutral" | "info" | "warning" | "error"

const toneClasses: Record<EmptyStateTone, string> = {
  neutral: "border-hairline bg-panel/60",
  info: "border-info/40 bg-status-info-bg",
  warning: "border-warning/40 bg-status-warning-bg",
  error: "border-destructive/40 bg-status-error-bg",
}

export interface EmptyStateProps {
  icon?: ReactNode
  title: ReactNode
  description?: ReactNode
  actions?: ReactNode
  tone?: EmptyStateTone
  variant?: "panel" | "inline"
  className?: string
  children?: ReactNode
}

export function EmptyState({
  icon,
  title,
  description,
  actions,
  tone = "neutral",
  variant = "panel",
  className,
  children,
}: EmptyStateProps) {
  if (variant === "inline") {
    return (
      <div
        className={cn(
          "flex flex-col items-center gap-1.5 px-3 py-6 text-center",
          className,
        )}
      >
        {icon && (
          <span className="text-muted-foreground mb-0.5" aria-hidden="true">
            {icon}
          </span>
        )}
        <p className="text-muted-foreground text-xs font-medium">{title}</p>
        {description && (
          <p className="text-muted-foreground text-2xs max-w-sm leading-relaxed">
            {description}
          </p>
        )}
        {actions && (
          <div className="mt-1.5 flex flex-wrap justify-center gap-2">
            {actions}
          </div>
        )}
        {children}
      </div>
    )
  }

  return (
    <div
      className={cn(
        "flex flex-col items-center justify-center gap-3 rounded-2xl border border-dashed px-6 py-9 text-center",
        toneClasses[tone],
        className,
      )}
    >
      {icon && (
        <div
          className="border-hairline-strong bg-panel-raised text-muted-foreground flex size-10 items-center justify-center rounded-xl border"
          aria-hidden="true"
        >
          {icon}
        </div>
      )}
      <div className="max-w-md space-y-1.5">
        <p className="text-foreground text-sm font-semibold tracking-tight">
          {title}
        </p>
        {description && (
          <p className="text-muted-foreground text-xs leading-relaxed">
            {description}
          </p>
        )}
      </div>
      {actions && (
        <div className="mt-1 flex flex-wrap justify-center gap-2">
          {actions}
        </div>
      )}
      {children}
    </div>
  )
}
