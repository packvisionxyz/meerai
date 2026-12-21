import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

export function ToolbarBar({
  left,
  right,
  children,
  className,
  ariaLabel,
}: {
  left?: ReactNode
  right?: ReactNode
  children?: ReactNode
  className?: string
  ariaLabel?: string
}) {
  return (
    <div
      role={ariaLabel ? "toolbar" : undefined}
      aria-label={ariaLabel}
      className={cn(
        "border-border bg-card flex min-h-10 shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-1.5 text-xs",
        className,
      )}
    >
      {children ?? (
        <>
          {left && (
            <div className="flex min-w-0 flex-wrap items-center gap-1.5">
              {left}
            </div>
          )}
          {right && (
            <div className="ml-auto flex shrink-0 flex-wrap items-center gap-1.5">
              {right}
            </div>
          )}
        </>
      )}
    </div>
  )
}
