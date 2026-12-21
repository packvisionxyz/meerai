import type { ReactNode } from "react"

import { BrainIcon, Loading03Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import {
  Trace,
  TraceCollapsible,
  TraceCollapsibleContent,
  TraceCollapsibleTrigger,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from "@/components/ui/trace.tsx"
import { cn } from "@/lib/utils.ts"

export function Reasoning({
  open,
  onOpenChange,
  className,
  children,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  className?: string
  children: ReactNode
}) {
  return (
    <Trace className={cn("gap-1", className)}>
      <TraceCollapsible open={open} onOpenChange={onOpenChange}>
        {children}
      </TraceCollapsible>
    </Trace>
  )
}

export function ReasoningTrigger({
  isStreaming = false,
  label,
  className,
}: {
  isStreaming?: boolean
  label?: string
  className?: string
}) {
  const title = label ?? (isStreaming ? "Thinking" : "Thought")
  return (
    <TraceCollapsibleTrigger className={className}>
      <TraceLine status={isStreaming ? "running" : undefined}>
        <TraceIcon>
          {isStreaming ? (
            <HugeiconsIcon
              icon={Loading03Icon}
              strokeWidth={2}
              className="animate-spin"
              aria-hidden="true"
            />
          ) : (
            <HugeiconsIcon
              icon={BrainIcon}
              strokeWidth={2}
              aria-hidden="true"
            />
          )}
        </TraceIcon>
        <TraceTitle>{title}</TraceTitle>
      </TraceLine>
    </TraceCollapsibleTrigger>
  )
}

export function ReasoningContent({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <TraceCollapsibleContent className={cn("text-muted-foreground", className)}>
      {children}
    </TraceCollapsibleContent>
  )
}
