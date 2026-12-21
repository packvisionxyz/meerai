import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

const TONE_CLASSES = {
  neutral: "border-border bg-muted/50 text-foreground",
  primary: "border-primary/20 bg-primary/10 text-primary",
  info: "border-info/20 bg-info/10 text-info",
  success: "border-success/20 bg-success/10 text-success",
  warning: "border-warning/20 bg-warning/10 text-warning",
  destructive: "border-destructive/20 bg-destructive/10 text-destructive",
} as const

export type IconBadgeTone = keyof typeof TONE_CLASSES

export function IconBadge({
  children,
  tone = "neutral",
  size = "md",
  className,
}: {
  children: ReactNode
  tone?: IconBadgeTone
  size?: "sm" | "md"
  className?: string
}) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "inline-flex shrink-0 items-center justify-center rounded-lg border",
        size === "sm" ? "size-7" : "size-8",
        TONE_CLASSES[tone],
        className,
      )}
    >
      {children}
    </span>
  )
}
