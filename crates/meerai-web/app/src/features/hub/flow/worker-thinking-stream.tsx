import {
  AlertCircleIcon,
  BotIcon,
  BrainIcon,
  InformationCircleIcon,
  Loading03Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useRef, useState } from "react"

import type { HubAgentActivityDto, TranscriptEntryDto } from "@/protocol/generated"
import type { HubSessionViewState } from "@/state/hub-reducer.ts"

import {
  Reasoning,
  ReasoningContent,
  ReasoningTrigger,
} from "@/components/ai-elements/reasoning.tsx"
import {
  Tool,
  ToolContent,
  ToolHeader,
  ToolInput,
  ToolOutput,
} from "@/components/ai-elements/tool.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { Markdown } from "@/components/markdown.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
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

function sourceLabel(
  source: Extract<TranscriptEntryDto, { type: "user" }>["data"]["source"],
): string {
  if (source === "chain") return "Auto · Chain"
  if (source === "schedule") return "Auto · Schedule"
  if (source === "webhook") return "Auto · Webhook"
  return "Instruction"
}

function summarizeArgs(raw: string): string | undefined {
  const trimmed = raw.trim()
  if (!trimmed || trimmed === "{}") return undefined
  return trimmed.length > 72 ? `${trimmed.slice(0, 71)}…` : trimmed
}

export function WorkerThinkingStream({
  sessionView,
  activity,
  isRunning,
  onCopy,
}: {
  sessionView: HubSessionViewState | null
  activity?: HubAgentActivityDto
  isRunning: boolean
  onCopy: (text: string) => void
}) {
  const scrollRef = useRef<HTMLDivElement | null>(null)
  const stickBottomRef = useRef(true)
  const [openReasoning, setOpenReasoning] = useState<Record<string, boolean>>({})
  const [openTools, setOpenTools] = useState<Record<string, boolean>>({})
  const [openSubagents, setOpenSubagents] = useState<Record<string, boolean>>(
    {},
  )
  const [visibleLimit, setVisibleLimit] = useState(40)

  const allEntries = sessionView?.entries ?? []
  const hiddenCount = Math.max(0, allEntries.length - visibleLimit)
  const entries =
    hiddenCount > 0 ? allEntries.slice(allEntries.length - visibleLimit) : allEntries

  const streamingReasoning = sessionView?.streamingReasoning ?? ""
  const streamingText = sessionView?.streamingText ?? ""
  const activeTool = sessionView?.activeTool ?? null
  const hasLiveContent = Boolean(
    streamingReasoning ||
      streamingText ||
      activeTool ||
      (isRunning && activity && activity.kind !== "idle"),
  )

  useEffect(() => {
    const node = scrollRef.current
    if (!node || !stickBottomRef.current) return
    node.scrollTop = node.scrollHeight
  }, [allEntries.length, streamingReasoning, streamingText, activeTool])

  const handleScroll = () => {
    const node = scrollRef.current
    if (!node) return
    const dist = node.scrollHeight - node.scrollTop - node.clientHeight
    stickBottomRef.current = dist < 48
  }

  if (entries.length === 0 && !hasLiveContent) {
    return (
      <div className="flex flex-1 items-center justify-center p-4">
        <EmptyState
          variant="inline"
          icon={
            <HugeiconsIcon
              icon={BrainIcon}
              strokeWidth={2}
              className="size-5"
              aria-hidden="true"
            />
          }
          title="No activity yet"
          description="Send an instruction below to start this worker."
        />
      </div>
    )
  }

  return (
    <div
      ref={scrollRef}
      onScroll={handleScroll}
      className="min-h-0 flex-1 space-y-3 overflow-y-auto pr-1"
    >
      {hiddenCount > 0 && (
        <div className="flex justify-center">
          <Button
            type="button"
            size="xs"
            variant="ghost"
            onClick={() => setVisibleLimit((n) => n + 40)}
          >
            Show earlier ({hiddenCount})
          </Button>
        </div>
      )}

      {entries.map((entry) => {
        if (entry.type === "user") {
          return (
            <div
              key={entry.data.id}
              className="border-border bg-muted/40 rounded-lg border px-3 py-2 text-xs"
            >
              <div className="text-muted-foreground text-3xs mb-1 font-semibold tracking-[0.06em] uppercase">
                {sourceLabel(entry.data.source)}
              </div>
              <p className="text-foreground whitespace-pre-wrap leading-relaxed">
                {entry.data.text}
              </p>
            </div>
          )
        }

        if (entry.type === "assistant") {
          const hasReasoning = entry.data.reasoning.trim().length > 0
          const hasText = entry.data.text.trim().length > 0
          if (!hasReasoning && !hasText) return null
          const isOpen = openReasoning[entry.data.id] ?? false
          return (
            <div key={entry.data.id} className="space-y-1.5">
              {hasReasoning && (
                <Reasoning
                  open={isOpen}
                  onOpenChange={(next) =>
                    setOpenReasoning((prev) => ({
                      ...prev,
                      [entry.data.id]: next,
                    }))
                  }
                >
                  <ReasoningTrigger label="Thought" />
                  <ReasoningContent>
                    <Markdown source={entry.data.reasoning} onCopy={onCopy} />
                  </ReasoningContent>
                </Reasoning>
              )}
              {hasText && (
                <div className="text-foreground rounded-lg px-0.5 text-xs">
                  <Markdown source={entry.data.text} onCopy={onCopy} />
                </div>
              )}
            </div>
          )
        }

        if (entry.type === "toolCall") {
          const isOpen = openTools[entry.data.id] ?? false
          return (
            <Tool
              key={entry.data.id}
              open={isOpen}
              onOpenChange={(next) =>
                setOpenTools((prev) => ({ ...prev, [entry.data.id]: next }))
              }
            >
              <ToolHeader
                verb={entry.data.status === "running" ? "Running" : "Tool"}
                name={entry.data.name}
                summary={summarizeArgs(entry.data.args)}
                status={entry.data.status}
              />
              <ToolContent>
                <ToolInput raw={entry.data.args} />
                <ToolOutput
                  output={entry.data.output}
                  editDiff={entry.data.editDiff}
                  onCopy={onCopy}
                />
              </ToolContent>
            </Tool>
          )
        }

        if (entry.type === "subagent") {
          const isOpen = openSubagents[entry.data.id] ?? false
          const subRunning = entry.data.status === "running"
          const subFailed =
            entry.data.status === "failed" || entry.data.status === "error"
          const subLine = (
            <TraceLine
              status={subFailed ? "error" : subRunning ? "running" : undefined}
            >
              <TraceIcon>
                <HugeiconsIcon icon={BotIcon} strokeWidth={2} aria-hidden="true" />
              </TraceIcon>
              <TraceTitle className="text-foreground font-medium">
                {entry.data.name || entry.data.agent}
              </TraceTitle>
              {entry.data.activeTool && (
                <TraceDescription className="text-2xs font-mono">
                  Running {entry.data.activeTool}
                </TraceDescription>
              )}
              <Badge variant="secondary" className="text-3xs ml-1">
                {entry.data.status}
              </Badge>
            </TraceLine>
          )
          return (
            <Trace key={entry.data.id} className="gap-1">
              {entry.data.report ? (
                <TraceCollapsible
                  open={isOpen}
                  onOpenChange={(next) =>
                    setOpenSubagents((prev) => ({
                      ...prev,
                      [entry.data.id]: next,
                    }))
                  }
                >
                  <TraceCollapsibleTrigger>{subLine}</TraceCollapsibleTrigger>
                  <TraceCollapsibleContent>
                    <Markdown source={entry.data.report} onCopy={onCopy} />
                  </TraceCollapsibleContent>
                </TraceCollapsible>
              ) : (
                subLine
              )}
            </Trace>
          )
        }

        if (entry.type === "error") {
          return (
            <div
              key={entry.data.id}
              role="alert"
              className="border-destructive/30 bg-status-error-bg text-destructive flex items-start gap-2 rounded-lg border px-2.5 py-2 text-xs"
            >
              <HugeiconsIcon
                icon={AlertCircleIcon}
                strokeWidth={2}
                className="mt-0.5 size-3.5 shrink-0"
                aria-hidden="true"
              />
              <span className="min-w-0 flex-1 whitespace-pre-wrap">
                {entry.data.message}
              </span>
            </div>
          )
        }

        if (entry.type === "system") {
          return (
            <div
              key={entry.data.id}
              className="text-muted-foreground text-2xs flex items-center gap-1.5 px-1 py-0.5"
            >
              <HugeiconsIcon
                icon={InformationCircleIcon}
                strokeWidth={2}
                className="size-3 shrink-0"
                aria-hidden="true"
              />
              <span>{entry.data.text}</span>
            </div>
          )
        }

        return null
      })}

      {hasLiveContent && (
        <div className="space-y-2">
          {streamingReasoning && (
            <div
              aria-label="Live worker thinking"
              className="border-info/40 border-l-2 py-0.5 pl-3 text-xs"
            >
              <div className="text-info text-3xs mb-1 flex items-center gap-1.5 font-semibold tracking-[0.06em] uppercase">
                <span
                  aria-hidden="true"
                  className="bg-info size-1.5 animate-pulse rounded-full"
                />
                <span>Thinking live</span>
              </div>
              <div className="text-muted-foreground max-h-56 overflow-y-auto whitespace-pre-wrap leading-relaxed">
                {streamingReasoning}
              </div>
            </div>
          )}

          {activeTool && (
            <Trace>
              <TraceLine status="running">
                <TraceIcon>
                  <HugeiconsIcon
                    icon={Loading03Icon}
                    strokeWidth={2}
                    className="animate-spin"
                    aria-hidden="true"
                  />
                </TraceIcon>
                <TraceTitle className="font-mono text-xs font-medium">
                  Running {activeTool}
                </TraceTitle>
              </TraceLine>
            </Trace>
          )}

          {streamingText && (
            <div className="border-border bg-card rounded-lg border p-2.5 text-xs">
              <Markdown source={streamingText} onCopy={onCopy} />
            </div>
          )}

          {!streamingReasoning &&
            !streamingText &&
            !activeTool &&
            activity &&
            activity.kind !== "idle" && (
              <Trace>
                <TraceLine status="running">
                  <TraceIcon>
                    <HugeiconsIcon
                      icon={Loading03Icon}
                      strokeWidth={2}
                      className="animate-spin"
                      aria-hidden="true"
                    />
                  </TraceIcon>
                  <TraceTitle
                    className={cn(
                      "text-xs",
                      !activity.summary && "text-muted-foreground",
                    )}
                  >
                    {activity.summary || "Working…"}
                  </TraceTitle>
                </TraceLine>
              </Trace>
            )}
        </div>
      )}
    </div>
  )
}
