import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

export function SectionCard({
  title,
  description,
  icon,
  actions,
  children,
  className,
  contentClassName,
}: {
  title?: ReactNode
  description?: ReactNode
  icon?: ReactNode
  actions?: ReactNode
  children: ReactNode
  className?: string
  contentClassName?: string
}) {
  const hasHeader = Boolean(title || description || actions)
  return (
    <section
      className={cn(
        "border-border bg-card rounded-2xl border p-4 shadow-2xs",
        className,
      )}
    >
      {hasHeader && (
        <div className="mb-3 flex flex-wrap items-start justify-between gap-2">
          <div className="flex min-w-0 items-start gap-2">
            {icon && <span className="mt-0.5 shrink-0">{icon}</span>}
            <div className="min-w-0">
              {title && (
                <h3 className="text-foreground text-xs font-semibold">
                  {title}
                </h3>
              )}
              {description && (
                <p className="text-muted-foreground text-2xs mt-0.5">
                  {description}
                </p>
              )}
            </div>
          </div>
          {actions && (
            <div className="flex shrink-0 items-center gap-1.5">{actions}</div>
          )}
        </div>
      )}
      <div className={cn("space-y-3", contentClassName)}>{children}</div>
    </section>
  )
}
