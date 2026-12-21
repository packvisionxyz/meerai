import {
  AlertCircleIcon,
  Loading03Icon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import { cn } from "@/lib/utils.ts"

export type PendingStatus = "idle" | "pending" | "ok" | "error"

export interface PendingProps {
  status: PendingStatus
  label?: string
  className?: string
  announce?: boolean
}

export function Pending({
  status,
  label,
  className,
  announce = true,
}: PendingProps) {
  if (status === "idle" && !label) return null

  return (
    <span
      role={announce ? "status" : undefined}
      aria-live={announce ? "polite" : undefined}
      className={cn(
        "inline-flex min-w-0 items-center gap-1",
        status === "error" && "text-destructive",
        status === "ok" && "text-success",
        status === "pending" && "text-info",
        className,
      )}
    >
      {status === "pending" && (
        <HugeiconsIcon
          icon={Loading03Icon}
          strokeWidth={2}
          className="size-3 shrink-0 motion-safe:animate-spin"
          aria-hidden="true"
        />
      )}
      {status === "ok" && (
        <HugeiconsIcon
          icon={Tick02Icon}
          strokeWidth={2}
          className="size-3 shrink-0"
          aria-hidden="true"
        />
      )}
      {status === "error" && (
        <HugeiconsIcon
          icon={AlertCircleIcon}
          strokeWidth={2}
          className="size-3 shrink-0"
          aria-hidden="true"
        />
      )}
      {label && <span className="truncate">{label}</span>}
    </span>
  )
}
