import type { ReactNode } from "react"

import { cn } from "@/lib/utils.ts"

export interface SegmentedOption<T extends string> {
  value: T
  label: string
  icon?: ReactNode
  badge?: ReactNode
  title?: string
}

export function SegmentedControl<T extends string>({
  value,
  onChange,
  options,
  ariaLabel,
  size = "xs",
  className,
}: {
  value: T
  onChange: (next: T) => void
  options: ReadonlyArray<SegmentedOption<T>>
  ariaLabel?: string
  size?: "xs" | "sm"
  className?: string
}) {
  return (
    <div
      role="group"
      aria-label={ariaLabel}
      className={cn(
        "bg-muted/70 border-border inline-flex items-center rounded-full border p-0.5",
        size === "sm" && "min-h-8",
        className,
      )}
    >
      {options.map((opt) => {
        const active = opt.value === value
        return (
          <button
            key={opt.value}
            type="button"
            title={opt.title}
            aria-pressed={active}
            onClick={() => onChange(opt.value)}
            className={cn(
              "inline-flex items-center justify-center gap-1.5 rounded-full border font-medium transition-all",
              size === "xs"
                ? "text-2xs px-2.5 py-0.5"
                : "min-h-6.5 px-3 py-0.5 text-xs",
              active
                ? "border-border bg-background text-foreground shadow-2xs"
                : "text-muted-foreground hover:text-foreground border-transparent",
            )}
          >
            {opt.icon}
            <span>{opt.label}</span>
            {opt.badge}
          </button>
        )
      })}
    </div>
  )
}
