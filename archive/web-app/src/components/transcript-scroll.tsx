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
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type WheelEvent,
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
import { cn } from "@/lib/utils.ts"
import {
  activitySummary,
  activityVerb,
  type DigestItem,
  groupTranscriptBlocks,
  type TranscriptBlock,
} from "@/state/digest.ts"

import {
  AT_BOTTOM_EPSILON_PX,
  Conversation,
  ConversationContent,
  ConversationEmptyState,
  ConversationItem,
  ConversationScrollButton,
  NEAR_BOTTOM_THRESHOLD_PX,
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

const STREAMING_REASONING_ID = "__streaming__"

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
  scrollToBottomSignal?: number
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
  const time = date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  })
  const short = sameDay
    ? time
    : `${date.toLocaleDateString([], {
        month: "short",
        day: "numeric",
      })}, ${time}`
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

const MAX_VISIBLE_DIGEST_STEPS = 8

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
  const [showAllSteps, setShowAllSteps] = useState(false)
  const expanded = Boolean(tab.expandedDigests[digestId])
  const toolPairs: Array<readonly [string, boolean]> = []
  let thoughts = 0
  let noticeCount = 0
  let anyRunning = false
  const actionItems: Array<
    | Extract<DigestItem, { kind: "toolCall" }>
    | Extract<DigestItem, { kind: "subagent" }>
  > = []
  const thoughtItems: Array<Extract<DigestItem, { kind: "reasoning" }>> = []

  for (const item of items) {
    if (item.kind === "reasoning") {
      thoughts += 1
      thoughtItems.push(item)
    } else if (item.kind === "toolCall") {
      const running =
        item.entry.data.status === "running" ||
        item.entry.data.status === "pending"
      if (running) anyRunning = true
      toolPairs.push([item.entry.data.name, running])
      actionItems.push(item)
    } else if (item.kind === "subagent") {
      const running = item.entry.data.status === "running"
      if (running) anyRunning = true
      toolPairs.push(["subagent-run", running])
      actionItems.push(item)
    } else if (item.kind === "notice") {
      noticeCount += 1
    }
  }
  const summary =
    activitySummary(toolPairs, thoughts) ||
    (noticeCount > 0
      ? `${noticeCount} auto-allowed`
      : `${items.length} step(s)`)

  const hiddenStepCount =
    !showAllSteps && actionItems.length > MAX_VISIBLE_DIGEST_STEPS
      ? actionItems.length - MAX_VISIBLE_DIGEST_STEPS
      : 0
  const visibleActionItems =
    hiddenStepCount > 0 ? actionItems.slice(hiddenStepCount) : actionItems

  const renderThoughtItem = (
    item: Extract<DigestItem, { kind: "reasoning" }>,
  ) => {
    const id = item.entry.data.id
    const thoughtOpen = Boolean(tab.expandedReasoning[id])
    return (
      <Reasoning
        key={`thought-${id}`}
        open={thoughtOpen}
        onOpenChange={() => onToggleExpand(sessionId, "reasoning", id)}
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

  return (
    <Trace className="transcript-block gap-1">
      <TraceCollapsible
        open={expanded}
        onOpenChange={() => onToggleExpand(sessionId, "digest", digestId)}
      >
        <TraceCollapsibleTrigger chevronVisibility="subtle">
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
        <TraceCollapsibleContent className="space-y-1">
          {hiddenStepCount > 0 && (
            <button
              type="button"
              onClick={() => setShowAllSteps(true)}
              className="text-muted-foreground hover:text-foreground text-2xs py-0.5 text-left transition-colors"
            >
              Show {hiddenStepCount} earlier step
              {hiddenStepCount === 1 ? "" : "s"}
            </button>
          )}
          {visibleActionItems.map((item) => {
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
          {thoughtItems.map(renderThoughtItem)}
          {noticeCount > 0 && (
            <p className="text-faint text-2xs py-0.5">
              {noticeCount} auto-allowed
            </p>
          )}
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
                  disabled={!block.turnId}
                  onClick={() => {
                    if (block.turnId) onRewind(block.turnId)
                  }}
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
                  disabled={!block.turnId}
                  onClick={() => {
                    if (block.turnId) onFork(block.turnId)
                  }}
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
          className="transcript-block border-info/40 bg-status-info-bg text-foreground flex items-start gap-2.5 rounded-2xl border px-3.5 py-2.5 text-xs"
        >
          <HugeiconsIcon
            icon={HelpCircleIcon}
            strokeWidth={2}
            className="text-info mt-0.5 size-3.5 shrink-0"
            aria-hidden="true"
          />
          <span className="min-w-0 flex-1 space-y-1">
            {block.entry.data.questions.map((q) => (
              <span
                key={q.header}
                className="block break-words whitespace-pre-wrap"
              >
                {q.question}
              </span>
            ))}
          </span>
        </div>
      )
  }
}

function TranscriptScrollContainer({
  sessionId,
  hasContent,
  blockCount,
  firstBlockKey,
  lastBlockKey,
  entriesVersion,
  streamingLen,
  streamingTextLen,
  pendingSubmit,
  scrollToBottomSignal,
  children,
}: {
  sessionId: string | null
  hasContent: boolean
  blockCount: number
  firstBlockKey: string | null
  lastBlockKey: string | null
  entriesVersion: number
  streamingLen: number
  streamingTextLen: number
  pendingSubmit: string | null
  scrollToBottomSignal?: number
  children: (props: {
    viewportRef: RefObject<HTMLDivElement | null>
    contentRef: RefObject<HTMLDivElement | null>
    onViewportScroll: () => void
    onViewportWheel: (e: WheelEvent<HTMLDivElement>) => void
    onViewportTouchMove: () => void
    onViewportPointerDown: (e: PointerEvent<HTMLDivElement>) => void
    onViewportKeyDown: (e: KeyboardEvent<HTMLDivElement>) => void
  }) => ReactNode
}) {
  const signal = scrollToBottomSignal ?? 0
  const [savedOnMount] = useState<SavedScrollPosition | undefined>(() =>
    sessionId ? sessionScrollPositions.get(sessionId) : undefined,
  )
  const [showScrollButton, setShowScrollButton] = useState(false)
  const [prevSignal, setPrevSignal] = useState(signal)
  if (signal !== prevSignal) {
    setPrevSignal(signal)
    setShowScrollButton(false)
  }

  const viewportRef = useRef<HTMLDivElement | null>(null)
  const contentRef = useRef<HTMLDivElement | null>(null)
  const initializedRef = useRef(false)
  const pinnedToBottomRef = useRef(!savedOnMount || savedOnMount.atBottom)
  const userScrollGestureRef = useRef(false)
  const programmaticScrollRef = useRef(false)
  const handledSignalRef = useRef(signal)
  const prevLayoutRef = useRef<{
    firstBlockKey: string | null
    blockCount: number
    scrollHeight: number
  }>({
    firstBlockKey: null,
    blockCount: 0,
    scrollHeight: 0,
  })

  const pinViewportToBottom = useCallback(
    (viewport: HTMLDivElement, behavior: ScrollBehavior = "auto") => {
      const maxTop = Math.max(0, viewport.scrollHeight - viewport.clientHeight)
      pinnedToBottomRef.current = true
      if (behavior === "smooth") {
        viewport.scrollTo({ top: maxTop, behavior: "smooth" })
      } else {
        viewport.scrollTop = maxTop
      }
      if (sessionId) {
        sessionScrollPositions.set(sessionId, {
          scrollTop: maxTop,
          atBottom: true,
        })
      }
      prevLayoutRef.current.scrollHeight = viewport.scrollHeight
    },
    [sessionId],
  )

  useLayoutEffect(() => {
    if (!sessionId || !hasContent || initializedRef.current) return
    const viewport = viewportRef.current
    if (!viewport) return

    initializedRef.current = true
    let frameId = 0

    if (savedOnMount && !savedOnMount.atBottom) {
      pinnedToBottomRef.current = false
      viewport.scrollTop = savedOnMount.scrollTop
      frameId = window.requestAnimationFrame(() => {
        if (!viewport.isConnected) return
        if (!userScrollGestureRef.current) {
          viewport.scrollTop = savedOnMount.scrollTop
        }
        prevLayoutRef.current.scrollHeight = viewport.scrollHeight
        const distance = Math.max(
          0,
          viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight,
        )
        setShowScrollButton(distance > NEAR_BOTTOM_THRESHOLD_PX)
      })
    } else {
      pinViewportToBottom(viewport, "auto")
      frameId = window.requestAnimationFrame(() => {
        if (!viewport.isConnected) return
        if (pinnedToBottomRef.current && !userScrollGestureRef.current) {
          pinViewportToBottom(viewport, "auto")
        }
      })
    }

    return () => {
      if (frameId) window.cancelAnimationFrame(frameId)
    }
  }, [sessionId, hasContent, savedOnMount, pinViewportToBottom])

  useLayoutEffect(() => {
    const viewport = viewportRef.current
    if (!viewport || !hasContent || !initializedRef.current) return

    const prev = prevLayoutRef.current
    const isPrepend =
      !pinnedToBottomRef.current &&
      prev.firstBlockKey !== null &&
      firstBlockKey !== null &&
      firstBlockKey !== prev.firstBlockKey &&
      blockCount > prev.blockCount

    if (isPrepend) {
      const delta = viewport.scrollHeight - prev.scrollHeight
      if (delta > 0) {
        viewport.scrollTop += delta
        if (sessionId) {
          sessionScrollPositions.set(sessionId, {
            scrollTop: viewport.scrollTop,
            atBottom: false,
          })
        }
      }
    } else if (pinnedToBottomRef.current && !userScrollGestureRef.current) {
      pinViewportToBottom(viewport, "auto")
    }

    prevLayoutRef.current = {
      firstBlockKey,
      blockCount,
      scrollHeight: viewport.scrollHeight,
    }
  }, [
    sessionId,
    hasContent,
    blockCount,
    firstBlockKey,
    lastBlockKey,
    entriesVersion,
    streamingLen,
    streamingTextLen,
    pendingSubmit,
    pinViewportToBottom,
  ])

  useLayoutEffect(() => {
    const currentSignal = scrollToBottomSignal ?? 0
    if (currentSignal === handledSignalRef.current) return
    handledSignalRef.current = currentSignal
    userScrollGestureRef.current = false
    pinnedToBottomRef.current = true
    const viewport = viewportRef.current
    if (viewport) {
      pinViewportToBottom(viewport, "auto")
    }
  }, [scrollToBottomSignal, sessionId, pinViewportToBottom])

  useEffect(() => {
    if (!sessionId || !hasContent || typeof ResizeObserver === "undefined") {
      return
    }
    const viewport = viewportRef.current
    const contentEl = contentRef.current
    if (!viewport) return

    const handleResize = () => {
      if (!initializedRef.current || !viewport.isConnected) return
      if (pinnedToBottomRef.current && !userScrollGestureRef.current) {
        pinViewportToBottom(viewport, "auto")
        return
      }
      prevLayoutRef.current.scrollHeight = viewport.scrollHeight
      const distance = Math.max(
        0,
        viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight,
      )
      setShowScrollButton(distance > NEAR_BOTTOM_THRESHOLD_PX)
    }

    const observer = new ResizeObserver(handleResize)
    observer.observe(viewport)
    if (contentEl) {
      observer.observe(contentEl)
    }
    return () => {
      observer.disconnect()
    }
  }, [sessionId, hasContent, pinViewportToBottom])

  const unpinFromGesture = () => {
    programmaticScrollRef.current = false
    userScrollGestureRef.current = true
    pinnedToBottomRef.current = false
    const viewport = viewportRef.current
    if (!viewport) return
    const distance = Math.max(
      0,
      viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight,
    )
    if (distance > AT_BOTTOM_EPSILON_PX) {
      setShowScrollButton(distance > NEAR_BOTTOM_THRESHOLD_PX)
    }
  }

  const handleViewportWheel = (e: WheelEvent<HTMLDivElement>) => {
    if (e.deltaY >= 0) return
    unpinFromGesture()
  }

  const handleViewportTouchMove = () => {
    programmaticScrollRef.current = false
    userScrollGestureRef.current = true
  }

  const handleViewportPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.target === viewportRef.current) {
      programmaticScrollRef.current = false
      userScrollGestureRef.current = true
    }
  }

  const handleViewportKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "ArrowUp" || e.key === "PageUp" || e.key === "Home") {
      unpinFromGesture()
    }
  }

  const handleViewportScroll = () => {
    if (!sessionId || !hasContent || !initializedRef.current) return
    const viewport = viewportRef.current
    if (!viewport) return
    const distance = Math.max(
      0,
      viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight,
    )
    const atBottom = distance <= AT_BOTTOM_EPSILON_PX
    prevLayoutRef.current.scrollHeight = viewport.scrollHeight
    if (atBottom) {
      programmaticScrollRef.current = false
      pinnedToBottomRef.current = true
      userScrollGestureRef.current = false
      setShowScrollButton(false)
      sessionScrollPositions.set(sessionId, {
        scrollTop: viewport.scrollTop,
        atBottom: true,
      })
    } else if (!programmaticScrollRef.current || userScrollGestureRef.current) {
      pinnedToBottomRef.current = false
      setShowScrollButton(distance > NEAR_BOTTOM_THRESHOLD_PX)
      sessionScrollPositions.set(sessionId, {
        scrollTop: viewport.scrollTop,
        atBottom: false,
      })
    }
  }

  const handleScrollButtonClick = () => {
    const viewport = viewportRef.current
    if (!viewport) return
    userScrollGestureRef.current = false
    programmaticScrollRef.current = true
    setShowScrollButton(false)
    pinViewportToBottom(viewport, "smooth")
  }

  return (
    <Conversation>
      {children({
        viewportRef,
        contentRef,
        onViewportScroll: handleViewportScroll,
        onViewportWheel: handleViewportWheel,
        onViewportTouchMove: handleViewportTouchMove,
        onViewportPointerDown: handleViewportPointerDown,
        onViewportKeyDown: handleViewportKeyDown,
      })}
      <ConversationScrollButton
        visible={hasContent && showScrollButton}
        onClick={handleScrollButtonClick}
      />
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
  scrollToBottomSignal,
}: TranscriptScrollProps) {
  const entries = tab?.entries
  const blocks = useMemo(
    () => (entries ? groupTranscriptBlocks(entries) : []),
    [entries],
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

  const streamingLen =
    (tab?.streamingText.length ?? 0) + (tab?.streamingReasoning.length ?? 0)
  const streamingTextLen = tab?.streamingText.length ?? 0
  const hasLiveStream = streamingLen > 0
  const hasContent = Boolean(
    tab?.hydrated &&
    (blocks.length > 0 || hasLiveStream || Boolean(pendingSubmit)),
  )
  const firstBlockKey = blocks.length > 0 ? blockKey(blocks[0], 0) : null
  const lastBlockKey =
    blocks.length > 0
      ? blockKey(blocks[blocks.length - 1], blocks.length - 1)
      : null

  return (
    <TranscriptScrollContainer
      key={sessionId ?? "__none__"}
      sessionId={sessionId}
      hasContent={hasContent}
      blockCount={blocks.length}
      firstBlockKey={firstBlockKey}
      lastBlockKey={lastBlockKey}
      entriesVersion={tab?.entriesVersion ?? 0}
      streamingLen={streamingLen}
      streamingTextLen={streamingTextLen}
      pendingSubmit={pendingSubmit ?? null}
      scrollToBottomSignal={scrollToBottomSignal}
    >
      {({
        viewportRef,
        contentRef,
        onViewportScroll,
        onViewportWheel,
        onViewportTouchMove,
        onViewportPointerDown,
        onViewportKeyDown,
      }) => (
        <ConversationContent
          viewportRef={viewportRef}
          contentRef={contentRef}
          onViewportScroll={onViewportScroll}
          onViewportWheel={onViewportWheel}
          onViewportTouchMove={onViewportTouchMove}
          onViewportPointerDown={onViewportPointerDown}
          onViewportKeyDown={onViewportKeyDown}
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
                      <StatusBadge tone="info" className="gap-1.5">
                        <span
                          className="bg-info text-info live-dot size-1.5"
                          aria-hidden="true"
                        />
                        <span>streaming</span>
                      </StatusBadge>
                    </MessageHeader>
                    {tab.streamingReasoning.length > 0 && (
                      <Reasoning
                        open={Boolean(
                          tab.expandedReasoning[STREAMING_REASONING_ID],
                        )}
                        onOpenChange={() =>
                          onToggleExpand(
                            sessionId ?? "",
                            "reasoning",
                            STREAMING_REASONING_ID,
                          )
                        }
                        className="mb-1"
                      >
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
