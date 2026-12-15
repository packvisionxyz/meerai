import type { ReactNode } from "react"

import {
  ActivityIcon,
  ArrowRight01Icon,
  ChevronDownIcon,
  ChevronRightIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible.tsx"
import { cn } from "@/lib/utils.ts"

export function InspectorRail({
  label,
  width,
  onClose,
  actions,
  resizeHandle,
  children,
}: {
  label: string
  width: number
  onClose: () => void
  actions?: ReactNode
  resizeHandle?: ReactNode
  children: ReactNode
}) {
  return (
    <>
      <div
        aria-hidden="true"
        onClick={onClose}
        className="bg-background/60 fixed inset-0 z-30 backdrop-blur-sm xl:hidden"
      />
      {resizeHandle}
      <aside
        aria-label={label}
        style={{ ["--rail-w" as string]: `${width}px` }}
        className="border-sidebar-border bg-sidebar text-sidebar-foreground fixed inset-y-0 right-0 z-40 flex w-[min(88vw,var(--rail-w))] shrink-0 flex-col border-l shadow-xl xl:static xl:z-auto xl:w-[var(--rail-w)] xl:shadow-none"
      >
        <div className="border-sidebar-border flex h-11 items-center justify-between gap-2 border-b px-3.5">
          <span className="text-muted-foreground text-3xs font-semibold tracking-[0.14em] uppercase">
            Inspector
          </span>
          {actions && (
            <div className="flex shrink-0 items-center gap-0.5">{actions}</div>
          )}
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-3.5">{children}</div>
      </aside>
    </>
  )
}

export function InspectorSection({
  id,
  icon,
  label,
  count,
  open,
  onOpenChange,
  children,
}: {
  id?: string
  icon: typeof ActivityIcon
  label: string
  count?: number
  open: boolean
  onOpenChange: (open: boolean) => void
  children: ReactNode
}) {
  return (
    <Collapsible
      id={id}
      open={open}
      onOpenChange={onOpenChange}
      className="border-sidebar-border border-b last:border-b-0"
    >
      <CollapsibleTrigger className="text-foreground hover:text-primary flex w-full items-center gap-2 py-3 text-left text-xs font-medium transition-colors">
        <HugeiconsIcon
          icon={icon}
          strokeWidth={2}
          className="text-muted-foreground size-3.5 shrink-0"
          aria-hidden="true"
        />
        <span className="min-w-0 flex-1 truncate">{label}</span>
        {count !== undefined && (
          <span className="text-faint text-2xs shrink-0 font-mono tabular-nums">
            {count}
          </span>
        )}
        <HugeiconsIcon
          icon={open ? ChevronDownIcon : ChevronRightIcon}
          strokeWidth={2}
          className="text-faint size-3.5 shrink-0"
          aria-hidden="true"
        />
      </CollapsibleTrigger>
      <CollapsibleContent className="space-y-1 pb-3.5">
        {children}
      </CollapsibleContent>
    </Collapsible>
  )
}

export function InspectorLink({
  children,
  onClick,
}: {
  children: ReactNode
  onClick: () => void
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="text-muted-foreground hover:text-primary text-2xs inline-flex items-center gap-1 pt-1.5 transition-colors"
    >
      {children}
      <HugeiconsIcon
        icon={ArrowRight01Icon}
        strokeWidth={2}
        className="size-3"
        aria-hidden="true"
      />
    </button>
  )
}

export function InspectorStatRow({
  label,
  value,
}: {
  label: string
  value: string
}) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-0.5">
      <span className="text-muted-foreground text-2xs">{label}</span>
      <span className="text-foreground text-2xs font-mono tabular-nums">
        {value}
      </span>
    </div>
  )
}

export function InspectorEmpty({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <p className={cn("text-faint text-2xs py-0.5", className)}>{children}</p>
  )
}
