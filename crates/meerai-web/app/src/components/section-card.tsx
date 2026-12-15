import type { ReactNode } from "react"

import { IconBadge, type IconBadgeTone } from "@/components/icon-badge.tsx"
import { cn } from "@/lib/utils.ts"

export function SectionCard({
  title,
  description,
  icon,
  iconTone,
  actions,
  footer,
  tone = "default",
  children,
  className,
  contentClassName,
}: {
  title?: ReactNode
  description?: ReactNode
  icon?: ReactNode
  iconTone?: IconBadgeTone
  actions?: ReactNode
  footer?: ReactNode
  tone?: "default" | "danger"
  children: ReactNode
  className?: string
  contentClassName?: string
}) {
  const hasHeader = Boolean(title || description || actions)
  const resolvedIconTone: IconBadgeTone =
    iconTone ?? (tone === "danger" ? "destructive" : "neutral")

  return (
    <section
      className={cn(
        "bg-card overflow-hidden rounded-xl border shadow-none",
        tone === "danger" ? "border-destructive/30" : "border-border",
        className,
      )}
    >
      {hasHeader && (
        <div
          className={cn(
            "flex flex-wrap items-start justify-between gap-2 border-b px-4 py-3",
            tone === "danger"
              ? "border-destructive/20 bg-destructive/5"
              : "border-border bg-muted/20",
          )}
        >
          <div className="flex min-w-0 items-center gap-2.5">
            {icon && (
              <IconBadge tone={resolvedIconTone} size="sm">
                {icon}
              </IconBadge>
            )}
            <div className="min-w-0">
              {title && (
                <h3 className="text-foreground text-xs font-semibold tracking-tight">
                  {title}
                </h3>
              )}
              {description && (
                <p className="text-muted-foreground text-2xs mt-0.5 leading-relaxed">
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
      <div className={cn("space-y-3 p-4", contentClassName)}>{children}</div>
      {footer && (
        <div className="border-border bg-muted/15 flex flex-wrap items-center justify-between gap-2 border-t px-4 py-3">
          {footer}
        </div>
      )}
    </section>
  )
}
