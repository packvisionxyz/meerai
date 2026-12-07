import type { ComponentProps } from "react"

import { Badge } from "@/components/ui/badge.tsx"
import { cn } from "@/lib/utils.ts"

const toneClasses = {
  info: "bg-status-info-bg text-info",
  success: "bg-status-success-bg text-success",
  warning: "bg-status-warning-bg text-warning",
} as const

export type StatusTone = keyof typeof toneClasses

type BadgeVariant = NonNullable<ComponentProps<typeof Badge>["variant"]>

export interface StatusBadgeProps extends Omit<
  ComponentProps<typeof Badge>,
  "variant"
> {
  tone: StatusTone | BadgeVariant
}

export function StatusBadge({ tone, className, ...props }: StatusBadgeProps) {
  if (tone in toneClasses) {
    return (
      <Badge
        variant="secondary"
        className={cn(toneClasses[tone as StatusTone], className)}
        {...props}
      />
    )
  }
  return (
    <Badge variant={tone as BadgeVariant} className={className} {...props} />
  )
}
