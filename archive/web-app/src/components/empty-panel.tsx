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
        "border-hairline bg-panel/60 flex flex-col items-center justify-center gap-3 rounded-2xl border border-dashed px-6 py-9 text-center",
        className,
      )}
    >
      {icon && (
        <div className="border-hairline-strong bg-panel-raised text-muted-foreground flex size-10 items-center justify-center rounded-xl border">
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
    </div>
  )
}
