import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

export function WorkbenchHeader({
  icon,
  title,
  titleTitle,
  badges,
  meta,
  actions,
  sub,
  busy,
  className,
}: {
  icon?: ReactNode
  title: ReactNode
  titleTitle?: string
  badges?: ReactNode
  meta?: ReactNode
  actions?: ReactNode
  sub?: ReactNode
  busy?: boolean
  className?: string
}) {
  return (
    <header
      className={cn(
        "border-border bg-card relative z-10 shrink-0 border-b",
        className,
      )}
    >
      <div className="mx-auto flex min-h-10 w-full max-w-[var(--thread-max)] items-center gap-2.5 px-3 sm:px-5">
        {icon && (
          <span className="border-border bg-muted/40 text-foreground flex size-6 shrink-0 items-center justify-center rounded-md border">
            {icon}
          </span>
        )}
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <h1
            className="text-foreground truncate text-sm font-semibold tracking-tight"
            title={titleTitle}
          >
            {title}
          </h1>
          {badges}
        </div>
        {meta && (
          <div className="text-muted-foreground text-2xs hidden shrink-0 items-center gap-1.5 sm:flex">
            {meta}
          </div>
        )}
        {actions && (
          <div className="flex shrink-0 items-center gap-1">{actions}</div>
        )}
      </div>
      {sub}
      {busy && (
        <span
          aria-hidden="true"
          className="bg-accent-soft absolute inset-x-0 bottom-0 h-px overflow-hidden"
        >
          <span className="bg-primary/70 sheen block h-full w-full" />
        </span>
      )}
    </header>
  )
}

export function WorkbenchSubBar({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "border-hairline/70 mx-auto flex w-full max-w-[var(--thread-max)] items-center gap-1.5 overflow-x-auto border-t px-3 py-1.5 text-xs sm:px-5",
        className,
      )}
    >
      {children}
    </div>
  )
}

export function PageHeader({
  title,
  description,
  actions,
  icon,
  className,
}: {
  title: string
  description?: ReactNode
  actions?: ReactNode
  icon?: ReactNode
  className?: string
}) {
  return (
    <div
      className={cn(
        "border-border flex flex-wrap items-start justify-between gap-3 border-b pb-4",
        className,
      )}
    >
      <div className="flex min-w-0 flex-1 items-start gap-3">
        {icon && (
          <span className="border-primary/20 bg-primary/10 text-primary mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg border">
            {icon}
          </span>
        )}
        <div className="min-w-0 flex-1">
          <h2 className="text-foreground text-md font-semibold tracking-tight">
            {title}
          </h2>
          {description && (
            <p className="text-muted-foreground mt-0.5 text-xs leading-relaxed">
              {description}
            </p>
          )}
        </div>
      </div>
      {actions && (
        <div className="flex shrink-0 flex-wrap items-center gap-2">
          {actions}
        </div>
      )}
    </div>
  )
}
