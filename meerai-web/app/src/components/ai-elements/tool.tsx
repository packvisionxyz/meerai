import type { ReactNode } from "react"

import {
  AlertCircleIcon,
  Copy01Icon,
  File01Icon,
  Globe02Icon,
  Loading03Icon,
  PencilEdit02Icon,
  Plug01Icon,
  Search01Icon,
  TerminalIcon,
  Tick02Icon,
  Wrench01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type { UnifiedLineDto } from "@/protocol/generated"

import { Button } from "@/components/ui/button.tsx"
import {
  CodeBlock,
  CodeBlockActions,
  CodeBlockContent,
  CodeBlockCopyButton,
  CodeBlockHeader,
  CodeBlockLine,
  CodeBlockTitle,
} from "@/components/ui/code-block.tsx"
import {
  Trace,
  TraceCollapsible,
  TraceCollapsibleContent,
  TraceCollapsibleTrigger,
  TraceDescription,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from "@/components/ui/trace.tsx"
import { cn } from "@/lib/utils.ts"

export function Tool({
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

function toolCategoryIcon(name: string) {
  const lower = name.toLowerCase()
  if (
    lower.includes("shell") ||
    lower.includes("bash") ||
    lower.includes("exec")
  ) {
    return TerminalIcon
  }
  if (
    lower.includes("edit") ||
    lower.includes("write") ||
    lower.includes("patch")
  ) {
    return PencilEdit02Icon
  }
  if (
    lower.includes("read") ||
    lower.includes("view") ||
    lower.includes("file")
  ) {
    return File01Icon
  }
  if (
    lower.includes("search") ||
    lower.includes("grep") ||
    lower.includes("glob") ||
    lower.includes("find")
  ) {
    return Search01Icon
  }
  if (
    lower.includes("web") ||
    lower.includes("fetch") ||
    lower.includes("url")
  ) {
    return Globe02Icon
  }
  if (lower.startsWith("mcp__")) {
    return Plug01Icon
  }
  return Wrench01Icon
}

export function ToolHeader({
  verb,
  name,
  summary,
  status,
  className,
}: {
  verb: string
  name: string
  summary?: string
  status: string
  className?: string
}) {
  const isRunning = status === "running" || status === "pending"
  const isFailed =
    status === "failed" || status === "error" || status === "declined"
  const Icon = toolCategoryIcon(name)

  return (
    <TraceCollapsibleTrigger className={className}>
      <TraceLine
        status={isFailed ? "error" : isRunning ? "running" : undefined}
      >
        <TraceIcon>
          {isRunning ? (
            <HugeiconsIcon
              icon={Loading03Icon}
              strokeWidth={2}
              className="animate-spin"
              aria-hidden="true"
            />
          ) : isFailed ? (
            <HugeiconsIcon
              icon={AlertCircleIcon}
              strokeWidth={2}
              aria-hidden="true"
            />
          ) : (
            <HugeiconsIcon icon={Icon} strokeWidth={2} aria-hidden="true" />
          )}
        </TraceIcon>
        <TraceTitle>
          <span className="text-foreground font-medium">{verb}</span>{" "}
          <span className="text-muted-foreground">{name}</span>
        </TraceTitle>
        {summary && (
          <TraceDescription className="max-w-104 truncate font-mono text-xs">
            {summary}
          </TraceDescription>
        )}
      </TraceLine>
    </TraceCollapsibleTrigger>
  )
}

export function ToolContent({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <TraceCollapsibleContent className={cn("space-y-2", className)}>
      {children}
    </TraceCollapsibleContent>
  )
}

export function ToolInput({ raw }: { raw: string }) {
  const trimmed = raw.trim()
  if (!trimmed) return null
  let formatted = trimmed
  try {
    formatted = JSON.stringify(JSON.parse(trimmed), null, 2)
  } catch {
    // Keep partial JSON verbatim while streaming.
  }
  return (
    <CodeBlock
      size="sm"
      className="bg-surface border-border rounded-xl border ring-0"
    >
      <CodeBlockHeader className="border-border/60 border-b px-3 py-1.5">
        <CodeBlockTitle className="text-muted-foreground text-2xs font-mono">
          Input
        </CodeBlockTitle>
      </CodeBlockHeader>
      <CodeBlockContent wrap className="max-h-64 px-3 py-2.5 text-xs">
        {formatted}
      </CodeBlockContent>
    </CodeBlock>
  )
}

export function ToolOutput({
  output,
  editDiff,
  onCopy,
}: {
  output?: string | null
  editDiff?: ReadonlyArray<UnifiedLineDto> | null
  onCopy?: (text: string) => void
}) {
  const [copied, setCopied] = useState(false)

  const handleCopy = (text: string) => {
    onCopy?.(text)
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1500)
  }

  return (
    <>
      {editDiff && editDiff.length > 0 && (
        <CodeBlock
          size="sm"
          className="bg-surface border-border rounded-xl border ring-0"
        >
          <CodeBlockHeader className="border-border/60 border-b px-3 py-1.5">
            <CodeBlockTitle className="text-muted-foreground text-2xs font-mono">
              Diff
            </CodeBlockTitle>
          </CodeBlockHeader>
          <CodeBlockContent wrap className="max-h-72 px-3 py-2 text-xs">
            {editDiff.map((line, idx) => (
              <CodeBlockLine
                key={idx}
                variant={
                  line.kind === "added"
                    ? "added"
                    : line.kind === "removed"
                      ? "removed"
                      : "default"
                }
                className={
                  line.kind === "added"
                    ? "bg-diff-added-bg text-diff-added"
                    : line.kind === "removed"
                      ? "bg-diff-removed-bg text-diff-removed"
                      : "text-diff-context"
                }
              >
                {line.text}
              </CodeBlockLine>
            ))}
          </CodeBlockContent>
        </CodeBlock>
      )}
      {output && (
        <CodeBlock
          size="sm"
          className="bg-surface border-border rounded-xl border ring-0"
        >
          <CodeBlockHeader className="border-border/60 border-b px-3 py-1.5">
            <CodeBlockTitle className="text-muted-foreground text-2xs font-mono">
              Output
            </CodeBlockTitle>
            <CodeBlockActions className="static m-0 opacity-100">
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                aria-label={copied ? "Copied" : "Copy output"}
                onClick={() => handleCopy(output)}
              >
                <HugeiconsIcon
                  icon={copied ? Tick02Icon : Copy01Icon}
                  strokeWidth={2}
                  className={copied ? "text-success" : undefined}
                  aria-hidden="true"
                />
              </Button>
            </CodeBlockActions>
          </CodeBlockHeader>
          <CodeBlockContent wrap className="max-h-72 px-3 py-2.5 text-xs">
            {output}
          </CodeBlockContent>
        </CodeBlock>
      )}
    </>
  )
}

export { CodeBlockCopyButton }
