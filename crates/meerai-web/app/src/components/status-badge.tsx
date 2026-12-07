import type { ComponentProps } from "react"

import { Badge } from "@/components/ui/badge.tsx"
import { cn } from "@/lib/utils.ts"

const toneClasses = {
  info: "bg-status-info-bg text-info",
  success: "bg-status-success-bg text-success",
  warning: "bg-status-warning-bg text-warning",
  destructive: "bg-status-error-bg text-destructive",
  secondary: "",
} as const

export type StatusTone = keyof typeof toneClasses

export interface StatusBadgeProps extends Omit<
  ComponentProps<typeof Badge>,
  "variant"
> {
  tone: StatusTone
}

export function StatusBadge({ tone, className, ...props }: StatusBadgeProps) {
  return (
    <Badge
      variant="secondary"
      className={cn(toneClasses[tone], className)}
      {...props}
    />
  )
}
