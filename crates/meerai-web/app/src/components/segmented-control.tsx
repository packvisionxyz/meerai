import { type KeyboardEvent, type ReactNode, useRef } from "react"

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
  const refs = useRef(new Map<T, HTMLButtonElement>())

  const move = (delta: number | "first" | "last") => {
    if (options.length === 0) return
    const currentIdx = options.findIndex((opt) => opt.value === value)
    let nextIdx: number
    if (delta === "first") nextIdx = 0
    else if (delta === "last") nextIdx = options.length - 1
    else {
      const base = currentIdx === -1 ? 0 : currentIdx
      nextIdx = (base + delta + options.length) % options.length
    }
    const next = options[nextIdx]
    if (!next) return
    onChange(next.value)
    refs.current.get(next.value)?.focus()
  }

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    switch (e.key) {
      case "ArrowRight":
      case "ArrowDown":
        e.preventDefault()
        move(1)
        break
      case "ArrowLeft":
      case "ArrowUp":
        e.preventDefault()
        move(-1)
        break
      case "Home":
        e.preventDefault()
        move("first")
        break
      case "End":
        e.preventDefault()
        move("last")
        break
    }
  }

  const activeValue = options.some((opt) => opt.value === value)
    ? value
    : options[0]?.value

  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      onKeyDown={handleKeyDown}
      className={cn(
        "border-border bg-muted/60 inline-flex items-center rounded-md border p-0.5",
        size === "sm" && "min-h-8",
        className,
      )}
    >
      {options.map((opt) => {
        const active = opt.value === activeValue
        return (
          <button
            key={opt.value}
            ref={(node) => {
              if (node) refs.current.set(opt.value, node)
              else refs.current.delete(opt.value)
            }}
            type="button"
            role="radio"
            aria-checked={active}
            aria-label={opt.title}
            tabIndex={active ? 0 : -1}
            onClick={() => onChange(opt.value)}
            className={cn(
              "focus-visible:ring-ring/40 inline-flex items-center justify-center gap-1.5 rounded-[4px] border font-medium transition-colors outline-none focus-visible:ring-2",
              size === "xs"
                ? "text-2xs h-6 px-2.5"
                : "text-xs h-7 px-3",
              active
                ? "border-border bg-card text-foreground"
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
