import type { ComponentProps } from "react"

import { Badge } from "@/components/ui/badge.tsx"
import { cn } from "@/lib/utils.ts"

const toneClasses = {
  info: "border-info/30 bg-status-info-bg text-info",
  success: "border-success/30 bg-status-success-bg text-success",
  warning: "border-warning/30 bg-status-warning-bg text-warning",
  destructive: "border-destructive/30 bg-status-error-bg text-destructive",
  primary: "border-primary/30 bg-accent-soft text-primary",
  secondary: "border-border bg-secondary text-secondary-foreground",
} as const

const dotClasses = {
  info: "bg-info",
  success: "bg-success",
  warning: "bg-warning",
  destructive: "bg-destructive",
  primary: "bg-primary",
  secondary: "bg-muted-foreground",
} as const

export type StatusTone = keyof typeof toneClasses

export interface StatusBadgeProps extends Omit<
  ComponentProps<typeof Badge>,
  "variant"
> {
  tone: StatusTone
  dot?: boolean
  pulse?: boolean
}

export function StatusBadge({
  tone,
  dot = false,
  pulse = false,
  className,
  children,
  ...props
}: StatusBadgeProps) {
  return (
    <Badge
      variant="outline"
      className={cn(
        "gap-1.5 rounded-full border font-medium",
        toneClasses[tone],
        className,
      )}
      {...props}
    >
      {(dot || pulse) && (
        <span
          aria-hidden="true"
          className={cn(
            "size-1.5 shrink-0 rounded-full",
            dotClasses[tone],
            pulse && "animate-pulse",
          )}
        />
      )}
      {children}
    </Badge>
  )
}
