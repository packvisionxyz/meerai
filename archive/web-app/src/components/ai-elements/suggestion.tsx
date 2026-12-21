import type { ReactNode } from "react"

import { ArrowRight01Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import { Button } from "@/components/ui/button.tsx"
import { cn } from "@/lib/utils.ts"

export function Suggestions({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <div
      data-slot="suggestions"
      className={cn(
        "grid w-full max-w-2xl grid-cols-1 gap-2.5 sm:grid-cols-3",
        className,
      )}
    >
      {children}
    </div>
  )
}

export function Suggestion({
  title,
  prompt,
  onSelect,
}: {
  title: string
  prompt: string
  onSelect: (prompt: string) => void
}) {
  return (
    <Button
      type="button"
      variant="outline"
      onClick={() => onSelect(prompt)}
      className="group/suggestion border-hairline bg-panel hover:border-accent-line hover:bg-panel-raised h-auto flex-col items-start gap-2 rounded-2xl p-3.5 text-left whitespace-normal shadow-2xs transition-all"
    >
      <span className="flex w-full items-center justify-between gap-2">
        <span className="text-foreground text-xs font-medium">{title}</span>
        <HugeiconsIcon
          icon={ArrowRight01Icon}
          strokeWidth={2}
          className="text-faint group-hover/suggestion:text-primary size-3.5 shrink-0 transition-transform group-hover/suggestion:translate-x-0.5"
          aria-hidden="true"
        />
      </span>
      <span className="text-2xs text-muted-foreground line-clamp-2 leading-relaxed font-normal">
        {prompt}
      </span>
    </Button>
  )
}
