import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

export function EmptyPanel({
  icon,
  title,
  description,
  actions,
  className,
}: {
  icon?: ReactNode
  title: ReactNode
  description?: ReactNode
  actions?: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "border-border bg-surface-subtle/50 flex flex-col items-center justify-center gap-2.5 rounded-2xl border border-dashed px-6 py-8 text-center",
        className,
      )}
    >
      {icon && (
        <div className="bg-muted text-muted-foreground flex size-9 items-center justify-center rounded-full">
          {icon}
        </div>
      )}
      <div className="max-w-md space-y-1">
        <p className="text-foreground text-xs font-medium">{title}</p>
        {description && (
          <p className="text-muted-foreground text-2xs">{description}</p>
        )}
      </div>
      {actions && (
        <div className="mt-1 flex flex-wrap justify-center gap-2">
          {actions}
        </div>
      )}
    </div>
  )
}
