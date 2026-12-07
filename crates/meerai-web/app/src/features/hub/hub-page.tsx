import type { ReactNode } from "react"

export function HubPage({
  title,
  description,
  actions,
  children,
}: {
  title: string
  description?: ReactNode
  actions?: ReactNode
  children: ReactNode
}) {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-4 py-5 text-xs sm:px-6 sm:py-6">
      <div className="mx-auto w-full max-w-5xl space-y-5">
        <div className="border-border/60 flex flex-wrap items-start justify-between gap-3 border-b pb-4">
          <div className="min-w-0 flex-1">
            <h2 className="text-foreground text-md font-semibold">{title}</h2>
            {description && (
              <p className="text-muted-foreground mt-0.5 truncate text-xs">
                {description}
              </p>
            )}
          </div>
          {actions && (
            <div className="flex shrink-0 flex-wrap items-center gap-2">
              {actions}
            </div>
          )}
        </div>
        {children}
      </div>
    </div>
  )
}
