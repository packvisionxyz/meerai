import {
  ActivityIcon,
  BotIcon,
  Copy01Icon,
  GitBranchIcon,
  HelpCircleIcon,
  Loading03Icon,
  RotateLeft01Icon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import {
  type ReactNode,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react"

import type {
  PromptSourceKindDto,
  TranscriptEntryDto,
} from "@/protocol/generated"
import type {
  ConnectionState,
  ExpandTarget,
  SessionTabState,
} from "@/state/transcript-reducer.ts"

import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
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
import {
  activitySummary,
  activityVerb,
  type DigestItem,
  groupTranscriptBlocks,
  type TranscriptBlock,
} from "@/state/digest.ts"

import {
  Conversation,
  ConversationContent,
  ConversationEmptyState,
  ConversationItem,
  ConversationScrollButton,
  NEAR_BOTTOM_THRESHOLD_PX,
  useMessageScroller,
} from "./ai-elements/conversation.tsx"
import {
  Message,
  MessageAction,
  MessageActions,
  MessageContent,
  MessageHeader,
} from "./ai-elements/message.tsx"
import {
  Reasoning,
  ReasoningContent,
  ReasoningTrigger,
} from "./ai-elements/reasoning.tsx"
import { Suggestion, Suggestions } from "./ai-elements/suggestion.tsx"
import {
  Tool,
  ToolContent,
  ToolHeader,
  ToolInput,
  ToolOutput,
} from "./ai-elements/tool.tsx"
import { Markdown } from "./markdown.tsx"

export { NEAR_BOTTOM_THRESHOLD_PX }

interface SavedScrollPosition {
  scrollTop: number
  atBottom: boolean
}

const sessionScrollPositions = new Map<string, SavedScrollPosition>()

export function clearSessionScrollPosition(sessionId: string): void {
  sessionScrollPositions.delete(sessionId)
}

export function clearAllSessionScrollPositions(): void {
  sessionScrollPositions.clear()
}

export function getSavedSessionScrollPosition(
  sessionId: string,
): SavedScrollPosition | undefined {
  return sessionScrollPositions.get(sessionId)
}

export interface TranscriptScrollProps {
  sessionId: string | null
  tab: SessionTabState | null
  connection: ConnectionState
  onToggleExpand: (sessionId: string, target: ExpandTarget, id: string) => void
  onCopy?: (text: string) => void
  onPathClick?: (command: string) => void
  onRewind?: (turnId: string) => void
  onFork?: (turnId: string) => void
  onSelectSuggestion?: (prompt: string) => void
  pendingSubmit?: string | null
}

const STARTER_SUGGESTIONS: ReadonlyArray<{ title: string; prompt: string }> = [
  {
    title: "Explore codebase",
    prompt: "Summarize the architecture and key crates in this repository.",
  },
  {
    title: "Review workspace changes",
    prompt: "Inspect uncommitted git changes and flag any risks.",
  },
  {
    title: "Run test suite",
    prompt: "Run the relevant unit tests and report any failures.",
  },
]

function formatClock(atMs: number): { short: string; full: string } {
  if (!atMs) return { short: "", full: "" }
  const date = new Date(atMs)
  const full = date.toLocaleString()
  const now = new Date()
  const sameDay =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate()
  const short = sameDay
    ? date.toLocaleTimeString([], {
        hour: "2-digit",
        minute: "2-digit",
        hour12: false,
      })
    : date.toLocaleDateString([], { month: "short", day: "numeric" })
  return { short, full }
}

function formatSourceLabel(source: PromptSourceKindDto | null): string {
  switch (source) {
    case "chain":
      return "Auto · Chain wakeup"
    case "schedule":
      return "Auto · Schedule"
    case "webhook":
      return "Auto · Webhook"
    case "user":
    default:
      return "You"
  }
}

function CopyMessageAction({
  label,
  text,
  onCopy,
}: {
  label: string
  text: string
  onCopy: (text: string) => void
}) {
  const [copied, setCopied] = useState(false)
  return (
    <MessageAction
      label={copied ? "Copied" : label}
      onClick={() => {
        onCopy(text)
        setCopied(true)
        window.setTimeout(() => setCopied(false), 1500)
      }}
    >
      <HugeiconsIcon
        icon={copied ? Tick02Icon : Copy01Icon}
        strokeWidth={2}
        className={copied ? "text-success size-3.5" : "size-3.5"}
        aria-hidden="true"
      />
    </MessageAction>
  )
}

function ToolRowView({
  entry,
  expanded,
  onToggle,
  onCopy,
}: {
  entry: Extract<TranscriptEntryDto, { type: "toolCall" }>
  expanded: boolean
  onToggle: () => void
  onCopy?: (text: string) => void
}) {
  const { name, args, status, output, editDiff } = entry.data
  const verb = activityVerb(name)
  const summary = useMemo(() => {
    const trimmed = args.trim()
    if (!trimmed) return ""
    try {
      const parsed = JSON.parse(trimmed) as Record<string, unknown>
      for (const key of [
        "path",
        "file",
        "command",
        "cmd",
        "pattern",
        "query",
        "url",
      ]) {
        if (typeof parsed[key] === "string" && parsed[key].length > 0) {
          const val = parsed[key]
          return val.length > 72 ? `${val.slice(0, 71)}…` : val
        }
      }
    } catch {
      return ""
    }
    return ""
  }, [args])

  return (
    <Tool open={expanded} onOpenChange={() => onToggle()}>
      <ToolHeader verb={verb} name={name} summary={summary} status={status} />
      <ToolContent>
        <ToolInput raw={args} />
        <ToolOutput output={output} editDiff={editDiff} onCopy={onCopy} />
      </ToolContent>
    </Tool>
  )
}

function DigestSection({
  digestId,
  items,
  tab,
  sessionId,
  onToggleExpand,
  onCopy,
  onPathClick,
}: {
  digestId: string
  items: ReadonlyArray<DigestItem>
  tab: SessionTabState
  sessionId: string
  onToggleExpand: (sessionId: string, target: ExpandTarget, id: string) => void
  onCopy?: (text: string) => void
  onPathClick?: (command: string) => void
}) {
  const expanded = Boolean(tab.expandedDigests[digestId])
  const toolPairs: Array<readonly [string, boolean]> = []
  let thoughts = 0
  let anyRunning = false
  for (const item of items) {
    if (item.kind === "reasoning") {
      thoughts += 1
    } else if (item.kind === "toolCall") {
      const running =
        item.entry.data.status === "running" ||
        item.entry.data.status === "pending"
      if (running) anyRunning = true
      toolPairs.push([item.entry.data.name, running])
    } else {
      const running = item.entry.data.status === "running"
      if (running) anyRunning = true
      toolPairs.push(["subagent-run", running])
    }
  }
  const summary =
    activitySummary(toolPairs, thoughts) || `${items.length} step(s)`

  return (
    <Trace className="transcript-block gap-1">
      <TraceCollapsible
        open={expanded}
        onOpenChange={() => onToggleExpand(sessionId, "digest", digestId)}
      >
        <TraceCollapsibleTrigger>
          <TraceLine status={anyRunning ? "running" : undefined}>
            <TraceIcon>
              {anyRunning ? (
                <HugeiconsIcon
                  icon={Loading03Icon}
                  strokeWidth={2}
                  className="animate-spin"
                  aria-hidden="true"
                />
              ) : (
                <HugeiconsIcon
                  icon={ActivityIcon}
                  strokeWidth={2}
                  aria-hidden="true"
                />
              )}
            </TraceIcon>
            <TraceTitle>{summary}</TraceTitle>
          </TraceLine>
        </TraceCollapsibleTrigger>
        <TraceCollapsibleContent className="space-y-1.5">
          {items.map((item) => {
            if (item.kind === "toolCall") {
              const id = item.entry.data.id
              return (
                <ToolRowView
                  key={id}
                  entry={item.entry}
                  expanded={Boolean(tab.expandedTools[id])}
                  onToggle={() => onToggleExpand(sessionId, "tool", id)}
                  onCopy={onCopy}
                />
              )
            }
            if (item.kind === "reasoning") {
              const id = item.entry.data.id
              const thoughtOpen = Boolean(tab.expandedReasoning[id])
              return (
                <Reasoning
                  key={`thought-${id}`}
                  open={thoughtOpen}
                  onOpenChange={() =>
                    onToggleExpand(sessionId, "reasoning", id)
                  }
                >
                  <ReasoningTrigger />
                  <ReasoningContent>
                    <Markdown
                      source={item.entry.data.reasoning}
                      onCopy={onCopy}
                      onPathClick={onPathClick}
                    />
                  </ReasoningContent>
                </Reasoning>
              )
            }
            const sub = item.entry.data
            const subOpen = Boolean(tab.expandedSubagents[sub.id])
            const subRunning = sub.status === "running"
            const subFailed = sub.status === "failed" || sub.status === "error"
            return (
              <Trace key={sub.id} className="gap-1">
                <TraceCollapsible
                  open={subOpen}
                  onOpenChange={() =>
                    onToggleExpand(sessionId, "subagent", sub.id)
                  }
                >
                  <TraceCollapsibleTrigger>
                    <TraceLine
                      status={
                        subFailed ? "error" : subRunning ? "running" : undefined
                      }
                    >
                      <TraceIcon>
                        <HugeiconsIcon
                          icon={BotIcon}
                          strokeWidth={2}
                          aria-hidden="true"
                        />
                      </TraceIcon>
                      <TraceTitle className="text-foreground font-medium">
                        {sub.name ?? sub.agent}
                      </TraceTitle>
                      <TraceDescription className="text-2xs">
                        {sub.stepsUsed}/{sub.maxSteps} steps
                      </TraceDescription>
                      <Badge variant="secondary" className="text-3xs ml-1">
                        {sub.status}
                      </Badge>
                    </TraceLine>
                  </TraceCollapsibleTrigger>
                  {sub.report && (
                    <TraceCollapsibleContent>
                      <Markdown
                        source={sub.report}
                        onCopy={onCopy}
                        onPathClick={onPathClick}
                      />
                    </TraceCollapsibleContent>
                  )}
                </TraceCollapsible>
              </Trace>
            )
          })}
        </TraceCollapsibleContent>
      </TraceCollapsible>
    </Trace>
  )
}

function blockKey(block: TranscriptBlock, index: number): string {
  switch (block.type) {
    case "user":
      return `user-${block.id}`
    case "activityDigest":
      return `digest-${block.digestId}`
    case "assistant":
    case "system":
    case "error":
    case "question":
      return `${block.type}-${block.entry.data.id}`
    default:
      return `block-${index}`
  }
}

function renderBlock(
  block: TranscriptBlock,
  isLastAssistantInTurn: boolean,
  tab: SessionTabState,
  sessionId: string,
  onToggleExpand: (sessionId: string, target: ExpandTarget, id: string) => void,
  onCopy?: (text: string) => void,
  onPathClick?: (command: string) => void,
  onRewind?: (turnId: string) => void,
  onFork?: (turnId: string) => void,
) {
  switch (block.type) {
    case "user": {
      const clock = formatClock(block.atMs)
      return (
        <Message key={block.id} from="user" id={`turn-${block.turnNum}`}>
          <MessageHeader>
            <Badge
              variant="secondary"
              className="text-3xs h-4 px-1.5 font-mono"
            >
              #{block.turnNum}
            </Badge>
            <span className="text-muted-foreground font-medium">
              {formatSourceLabel(block.source)}
            </span>
            {clock.short && (
              <time className="text-faint tabular-nums" title={clock.full}>
                {clock.short}
              </time>
            )}
          </MessageHeader>
          <MessageContent variant="bubble">{block.text}</MessageContent>
          {(onCopy || onRewind || onFork) && (
            <MessageActions>
              {onCopy && (
                <CopyMessageAction
                  label="Copy prompt"
                  text={block.text}
                  onCopy={onCopy}
                />
              )}
              {onRewind && (
                <MessageAction
                  label="Rewind to turn"
                  onClick={() => onRewind(block.id)}
                >
                  <HugeiconsIcon
                    icon={RotateLeft01Icon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                </MessageAction>
              )}
              {onFork && (
                <MessageAction
                  label="Fork from turn"
                  onClick={() => onFork(block.id)}
                >
                  <HugeiconsIcon
                    icon={GitBranchIcon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                </MessageAction>
              )}
            </MessageActions>
          )}
        </Message>
      )
    }
    case "activityDigest":
      return (
        <DigestSection
          key={block.digestId}
          digestId={block.digestId}
          items={block.items}
          tab={tab}
          sessionId={sessionId}
          onToggleExpand={onToggleExpand}
          onCopy={onCopy}
          onPathClick={onPathClick}
        />
      )
    case "assistant": {
      const clock = isLastAssistantInTurn
        ? formatClock(block.entry.data.atMs)
        : { short: "", full: "" }
      return (
        <Message key={block.entry.data.id} from="assistant">
          <MessageHeader>
            <span className="text-foreground font-medium">meerai</span>
            {clock.short && (
              <time className="text-faint tabular-nums" title={clock.full}>
                {clock.short}
              </time>
            )}
          </MessageHeader>
          <MessageContent>
            <Markdown
              source={block.entry.data.text}
              onCopy={onCopy}
              onPathClick={onPathClick}
            />
          </MessageContent>
          {onCopy && (
            <MessageActions>
              <CopyMessageAction
                label="Copy response"
                text={block.entry.data.text}
                onCopy={onCopy}
              />
            </MessageActions>
          )}
        </Message>
      )
    }
    case "system":
      return (
        <MessageContent
          key={block.entry.data.id}
          variant="system"
          className="transcript-block"
        >
          {block.entry.data.text}
        </MessageContent>
      )
    case "error":
      return (
        <MessageContent
          key={block.entry.data.id}
          variant="error"
          className="transcript-block"
        >
          {block.entry.data.message}
        </MessageContent>
      )
    case "question":
      return (
        <div
          key={block.entry.data.id}
          className="transcript-block border-info/40 bg-status-info-bg text-foreground flex items-start gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs"
        >
          <HugeiconsIcon
            icon={HelpCircleIcon}
            strokeWidth={2}
            className="text-info mt-0.5 size-3.5 shrink-0"
            aria-hidden="true"
          />
          <span className="min-w-0 flex-1">
            {block.entry.data.questions.map((q) => q.question).join(" · ")}
          </span>
        </div>
      )
  }
}

function TranscriptScrollSync({
  sessionId,
  hasContent,
  savedOnMount,
  viewportRef,
  restoreSettledRef,
  userInteractedRef,
  onRestoreComplete,
}: {
  sessionId: string | null
  hasContent: boolean
  savedOnMount: SavedScrollPosition | undefined
  viewportRef: RefObject<HTMLDivElement | null>
  restoreSettledRef: RefObject<boolean>
  userInteractedRef: RefObject<boolean>
  onRestoreComplete: () => void
}) {
  const { scrollToEnd } = useMessageScroller()
  const appliedRef = useRef(false)
  const initialPinActiveRef = useRef(false)

  useEffect(() => {
    const viewport = viewportRef.current
    if (!viewport) return
    const markInteracted = () => {
      userInteractedRef.current = true
      initialPinActiveRef.current = false
      restoreSettledRef.current = true
    }
    const handleKeyDown = (e: globalThis.KeyboardEvent) => {
      if (e.key === "ArrowUp" || e.key === "PageUp" || e.key === "Home") {
        markInteracted()
      }
    }
    viewport.addEventListener("wheel", markInteracted, { passive: true })
    viewport.addEventListener("touchmove", markInteracted, { passive: true })
    viewport.addEventListener("pointerdown", markInteracted, { passive: true })
    viewport.addEventListener("keydown", handleKeyDown)
    return () => {
      viewport.removeEventListener("wheel", markInteracted)
      viewport.removeEventListener("touchmove", markInteracted)
      viewport.removeEventListener("pointerdown", markInteracted)
      viewport.removeEventListener("keydown", handleKeyDown)
    }
  }, [viewportRef, restoreSettledRef, userInteractedRef])

  useLayoutEffect(() => {
    if (!sessionId || !hasContent || appliedRef.current) return
    const viewport = viewportRef.current
    if (!viewport) return

    appliedRef.current = true
    let frameId = 0
    let settleTimer = 0
    let resizeObserver: ResizeObserver | null = null

    if (savedOnMount && !savedOnMount.atBottom) {
      viewport.scrollTop = savedOnMount.scrollTop
      frameId = window.requestAnimationFrame(() => {
        if (!userInteractedRef.current && viewport.isConnected) {
          viewport.scrollTop = savedOnMount.scrollTop
          viewport.dispatchEvent(new Event("scroll"))
        }
        restoreSettledRef.current = true
        onRestoreComplete()
      })
    } else {
      initialPinActiveRef.current = true
      const pinToBottom = () => {
        if (
          userInteractedRef.current ||
          !initialPinActiveRef.current ||
          !viewport.isConnected
        ) {
          return
        }
        const maxTop = Math.max(
          0,
          viewport.scrollHeight - viewport.clientHeight,
        )
        viewport.scrollTop = maxTop
        scrollToEnd({ behavior: "auto" })
        sessionScrollPositions.set(sessionId, {
          scrollTop: viewport.scrollTop,
          atBottom: true,
        })
      }

      pinToBottom()
      frameId = window.requestAnimationFrame(() => {
        pinToBottom()
        restoreSettledRef.current = true
      })

      const contentEl = viewport.firstElementChild
      if (typeof ResizeObserver !== "undefined" && contentEl) {
        resizeObserver = new ResizeObserver(() => {
          pinToBottom()
        })
        resizeObserver.observe(contentEl)
      }
      settleTimer = window.setTimeout(() => {
        initialPinActiveRef.current = false
        resizeObserver?.disconnect()
        resizeObserver = null
      }, 300)
    }

    return () => {
      initialPinActiveRef.current = false
      if (frameId) window.cancelAnimationFrame(frameId)
      if (settleTimer) window.clearTimeout(settleTimer)
      resizeObserver?.disconnect()
    }
  }, [
    sessionId,
    hasContent,
    savedOnMount,
    viewportRef,
    restoreSettledRef,
    userInteractedRef,
    scrollToEnd,
    onRestoreComplete,
  ])

  return null
}

function TranscriptScrollContainer({
  sessionId,
  hasContent,
  children,
}: {
  sessionId: string | null
  hasContent: boolean
  children: (props: {
    viewportRef: RefObject<HTMLDivElement | null>
    onViewportScroll: () => void
  }) => ReactNode
}) {
  const [savedOnMount] = useState<SavedScrollPosition | undefined>(() =>
    sessionId ? sessionScrollPositions.get(sessionId) : undefined,
  )
  const shouldRestore = Boolean(savedOnMount && !savedOnMount.atBottom)
  const [autoScroll, setAutoScroll] = useState(!shouldRestore)
  const viewportRef = useRef<HTMLDivElement | null>(null)
  const restoreSettledRef = useRef(false)
  const userInteractedRef = useRef(false)

  const handleViewportScroll = () => {
    if (!sessionId || !hasContent || !restoreSettledRef.current) return
    const viewport = viewportRef.current
    if (!viewport) return
    const distanceFromBottom =
      viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight
    const atBottom = distanceFromBottom <= NEAR_BOTTOM_THRESHOLD_PX
    if (!atBottom && !userInteractedRef.current) {
      return
    }
    if (atBottom) {
      userInteractedRef.current = false
    }
    sessionScrollPositions.set(sessionId, {
      scrollTop: viewport.scrollTop,
      atBottom,
    })
  }

  return (
    <Conversation
      autoScroll={autoScroll}
      defaultScrollPosition={shouldRestore ? "start" : "end"}
    >
      {children({ viewportRef, onViewportScroll: handleViewportScroll })}
      <TranscriptScrollSync
        sessionId={sessionId}
        hasContent={hasContent}
        savedOnMount={savedOnMount}
        viewportRef={viewportRef}
        restoreSettledRef={restoreSettledRef}
        userInteractedRef={userInteractedRef}
        onRestoreComplete={() => setAutoScroll(true)}
      />
      <ConversationScrollButton />
    </Conversation>
  )
}

export function TranscriptScroll({
  sessionId,
  tab,
  connection,
  onToggleExpand,
  onCopy,
  onPathClick,
  onRewind,
  onFork,
  onSelectSuggestion,
  pendingSubmit,
}: TranscriptScrollProps) {
  const blocks = useMemo(
    () => (tab ? groupTranscriptBlocks(tab.entries) : []),
    [tab],
  )

  const lastAssistantIndexes = useMemo(() => {
    const lastSet = new Set<number>()
    let lastIdx = -1
    blocks.forEach((b, i) => {
      if (b.type === "assistant") {
        lastIdx = i
      } else if (b.type === "user" && lastIdx !== -1) {
        lastSet.add(lastIdx)
        lastIdx = -1
      }
    })
    if (lastIdx !== -1) lastSet.add(lastIdx)
    return lastSet
  }, [blocks])

  const hasLiveStream = Boolean(
    tab && (tab.streamingText.length > 0 || tab.streamingReasoning.length > 0),
  )
  const hasContent = Boolean(
    tab?.hydrated &&
    (blocks.length > 0 || hasLiveStream || Boolean(pendingSubmit)),
  )

  return (
    <TranscriptScrollContainer
      key={`${sessionId ?? "__none__"}:${hasContent ? "ready" : "empty"}`}
      sessionId={sessionId}
      hasContent={hasContent}
    >
      {({ viewportRef, onViewportScroll }) => (
        <ConversationContent
          viewportRef={viewportRef}
          onViewportScroll={onViewportScroll}
        >
          {(!tab && connection !== "connected") ||
          (tab &&
            !tab.hydrated &&
            blocks.length === 0 &&
            !hasLiveStream &&
            !pendingSubmit) ? (
            <ConversationEmptyState
              title={
                connection === "connecting" || connection === "resyncing"
                  ? "Loading session transcript…"
                  : "Transcript unavailable while offline."
              }
            />
          ) : !tab ||
            (blocks.length === 0 && !hasLiveStream && !pendingSubmit) ? (
            <ConversationEmptyState
              title="Start a conversation"
              description="Type a prompt below, reference files with @, or run a slash command with /."
            >
              {onSelectSuggestion && (
                <Suggestions>
                  {STARTER_SUGGESTIONS.map((item) => (
                    <Suggestion
                      key={item.title}
                      title={item.title}
                      prompt={item.prompt}
                      onSelect={onSelectSuggestion}
                    />
                  ))}
                </Suggestions>
              )}
            </ConversationEmptyState>
          ) : (
            <>
              {blocks.map((block, index) => (
                <ConversationItem
                  key={blockKey(block, index)}
                  messageId={blockKey(block, index)}
                  scrollAnchor={block.type === "user"}
                >
                  {renderBlock(
                    block,
                    lastAssistantIndexes.has(index),
                    tab,
                    sessionId ?? "",
                    onToggleExpand,
                    onCopy,
                    onPathClick,
                    onRewind,
                    onFork,
                  )}
                </ConversationItem>
              ))}
              {pendingSubmit && (
                <ConversationItem messageId="pending-submit">
                  <Message from="user" className="opacity-80">
                    <MessageHeader>
                      <StatusBadge tone="info">Sending</StatusBadge>
                      <span className="text-muted-foreground font-medium">
                        You
                      </span>
                    </MessageHeader>
                    <MessageContent variant="bubble">
                      {pendingSubmit}
                    </MessageContent>
                  </Message>
                </ConversationItem>
              )}
              {hasLiveStream && tab && (
                <ConversationItem messageId="streaming-reply">
                  <Message from="assistant" data-testid="streaming-reply">
                    <MessageHeader>
                      <span className="text-foreground font-medium">
                        meerai
                      </span>
                      <StatusBadge tone="info" className="gap-1">
                        <span className="bg-info size-1.5 animate-pulse rounded-full" />
                        <span>streaming</span>
                      </StatusBadge>
                    </MessageHeader>
                    {tab.streamingReasoning.length > 0 && (
                      <Reasoning open onOpenChange={() => {}} className="mb-1">
                        <ReasoningTrigger isStreaming />
                        <ReasoningContent>
                          <Markdown
                            source={tab.streamingReasoning}
                            onCopy={onCopy}
                            onPathClick={onPathClick}
                          />
                        </ReasoningContent>
                      </Reasoning>
                    )}
                    {tab.streamingText.length > 0 && (
                      <MessageContent>
                        <Markdown
                          source={tab.streamingText}
                          onCopy={onCopy}
                          onPathClick={onPathClick}
                        />
                      </MessageContent>
                    )}
                  </Message>
                </ConversationItem>
              )}
            </>
          )}
        </ConversationContent>
      )}
    </TranscriptScrollContainer>
  )
}
