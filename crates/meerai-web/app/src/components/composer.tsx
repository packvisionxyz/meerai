import {
  AtSignIcon,
  Attachment01Icon,
  BotIcon,
  Cancel01Icon,
  File01Icon,
  Folder01Icon,
  SparklesIcon,
  ZapIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import {
  type DragEvent,
  Fragment,
  type KeyboardEvent,
  type ReactNode,
  useMemo,
  useRef,
  useState,
} from "react"

import type {
  AgentInfoDto,
  PromptAttachmentDto,
  SkillInfoDto,
} from "@/protocol/generated"

import {
  PromptInput,
  PromptInputQueue,
  PromptInputSubmit,
  PromptInputTextarea,
  PromptInputToolbar,
  PromptInputTools,
} from "@/components/ai-elements/prompt-input.tsx"
import { AttachPickerDialog } from "@/components/attach-picker-dialog.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import {
  Attachment,
  AttachmentAction,
  AttachmentActions,
  AttachmentContent,
  AttachmentDescription,
  AttachmentGroup,
  AttachmentMedia,
  AttachmentTitle,
} from "@/components/ui/attachment.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  canAcceptDrop,
  captureDropData,
  resolveCapturedDropAttachments,
  resolveDroppedPath,
} from "@/lib/drop-attachments.ts"
import {
  buildMentionCandidates,
  extractFileMentions,
  extractMentionChips,
  findMentionTrigger,
  type MentionCandidate,
  removeMentionToken,
} from "@/lib/mentions.ts"
import { cn } from "@/lib/utils.ts"
import { type CommandItem, getWebCore } from "@/wasm/index.ts"

export interface ComposerQueueItem {
  id: string
  label: string
}

export interface ComposerMentionSources {
  agents: ReadonlyArray<AgentInfoDto>
  skills: ReadonlyArray<SkillInfoDto>
  files: ReadonlyArray<string>
  dirs?: ReadonlyArray<string>
}

export interface ComposerProps {
  draft: string
  onDraftChange: (next: string) => void
  attachments?: ReadonlyArray<PromptAttachmentDto>
  onAddAttachment?: (attachment: PromptAttachmentDto) => void
  onRemoveAttachment?: (attachment: PromptAttachmentDto) => void
  onBrowseDirectory?: () => void
  workspaceRoot?: string
  onSubmit: (text: string) => void
  onSteerDraft?: (text: string) => void
  onStop?: () => void
  isBusy: boolean
  isSubmitting?: boolean
  canSubmit: boolean
  disabled?: boolean
  placeholder: string
  queue?: ReadonlyArray<ComposerQueueItem>
  onSteerQueued?: (index: number) => void
  onEditQueued?: (index: number) => void
  onRemoveQueued?: (index: number) => void
  mentions?: ComposerMentionSources
  promptHistory?: ReadonlyArray<string>
  enableCommands?: boolean
  inputId?: string
  notice?: ReactNode
  tools?: ReactNode
  hint?: ReactNode
  className?: string
}

type AutocompleteItem =
  | { kind: "mention"; item: MentionCandidate }
  | { kind: "command"; item: CommandItem }

function splitAttachmentPath(path: string): { name: string; dir: string } {
  const clean = path.length > 1 ? path.replace(/[\\/]+$/, "") : path
  const slashIdx = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"))
  if (slashIdx === -1) return { name: clean, dir: "" }
  return {
    name: clean.slice(slashIdx + 1) || clean,
    dir: clean.slice(0, slashIdx),
  }
}

export function Composer({
  draft,
  onDraftChange,
  attachments = [],
  onAddAttachment,
  onRemoveAttachment,
  onBrowseDirectory,
  workspaceRoot,
  onSubmit,
  onSteerDraft,
  onStop,
  isBusy,
  isSubmitting = false,
  canSubmit,
  disabled = false,
  placeholder,
  queue = [],
  onSteerQueued,
  onEditQueued,
  onRemoveQueued,
  mentions,
  promptHistory = [],
  enableCommands = false,
  inputId = "agent-composer-input",
  notice,
  tools,
  hint,
  className,
}: ComposerProps) {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null)
  const [cursorPos, setCursorPos] = useState(0)
  const [selectedIdx, setSelectedIdx] = useState(0)
  const [historyIdx, setHistoryIdx] = useState<number | null>(null)
  const [savedBeforeHistory, setSavedBeforeHistory] = useState("")
  const [dismissedDraft, setDismissedDraft] = useState<string | null>(null)
  const [attachOpen, setAttachOpen] = useState(false)
  const [isDragOver, setIsDragOver] = useState(false)
  const dragDepthRef = useRef(0)

  const chips = useMemo(
    () =>
      mentions
        ? extractMentionChips(draft, mentions.agents, mentions.skills)
        : [],
    [draft, mentions],
  )

  const explicitKeys = useMemo(
    () => new Set(attachments.map((a) => `${a.kind}:${a.path}`)),
    [attachments],
  )

  const fileChips = useMemo(() => {
    if (!mentions) return []
    return extractFileMentions(
      draft,
      mentions.files,
      mentions.dirs ?? [],
    ).filter(
      (chip) =>
        !attachments.some(
          (att) =>
            att.kind === chip.kind &&
            (att.path === chip.path ||
              att.path.endsWith(`/${chip.path}`) ||
              chip.path.endsWith(`/${att.path}`)),
        ),
    )
  }, [draft, mentions, attachments])

  const mentionTrigger = useMemo(
    () => (mentions ? findMentionTrigger(draft, cursorPos) : null),
    [draft, cursorPos, mentions],
  )

  const slashPrefix = useMemo(() => {
    if (!enableCommands) return null
    if (!draft.startsWith("/") || /\s/.test(draft)) return null
    return draft.slice(1)
  }, [draft, enableCommands])

  const suggestions = useMemo<AutocompleteItem[]>(() => {
    if (dismissedDraft === draft) return []
    if (mentionTrigger && mentions) {
      return buildMentionCandidates(
        mentionTrigger.query,
        mentions.agents,
        mentions.skills,
        mentions.files,
        10,
        mentions.dirs ?? [],
      ).map((item) => ({ kind: "mention", item }))
    }
    if (slashPrefix !== null) {
      return getWebCore()
        .completeCommand(`/${slashPrefix}`)
        .slice(0, 10)
        .map((item) => ({ kind: "command", item }))
    }
    return []
  }, [dismissedDraft, draft, mentionTrigger, mentions, slashPrefix])

  const activeIdx =
    suggestions.length > 0 ? Math.min(selectedIdx, suggestions.length - 1) : 0

  const applySuggestion = (choice: AutocompleteItem) => {
    if (choice.kind === "mention" && mentionTrigger) {
      const before = draft.slice(0, mentionTrigger.start)
      const after = draft.slice(mentionTrigger.end)
      const inserted = `${choice.item.insertToken} `
      const next = `${before}${inserted}${after}`
      const nextCursor = before.length + inserted.length
      onDraftChange(next)
      setCursorPos(nextCursor)
      setSelectedIdx(0)
      requestAnimationFrame(() => {
        textareaRef.current?.setSelectionRange(nextCursor, nextCursor)
        textareaRef.current?.focus()
      })
      return
    }
    if (choice.kind === "command") {
      const next = choice.item.insert
      onDraftChange(next)
      setCursorPos(next.length)
      setSelectedIdx(0)
      requestAnimationFrame(() => {
        textareaRef.current?.setSelectionRange(next.length, next.length)
        textareaRef.current?.focus()
      })
    }
  }

  const syncCursor = () => {
    const pos = textareaRef.current?.selectionStart ?? draft.length
    setCursorPos(pos)
  }

  const handleToggleAttachment = (target: PromptAttachmentDto) => {
    if (onAddAttachment && onRemoveAttachment) {
      const existing = attachments.find((att) => {
        if (att.kind !== target.kind) return false
        if (att.path === target.path) return true
        return (
          att.path.endsWith(`/${target.path}`) ||
          target.path.endsWith(`/${att.path}`)
        )
      })
      if (existing) {
        onRemoveAttachment(existing)
      } else {
        onAddAttachment(target)
      }
      return
    }
    const token = target.kind === "dir" ? `@${target.path}/` : `@${target.path}`
    const sep = draft.length > 0 && !/\s$/.test(draft) ? " " : ""
    onDraftChange(`${draft}${sep}${token} `)
    setAttachOpen(false)
  }

  const applyDroppedAttachments = (
    items: ReadonlyArray<PromptAttachmentDto>,
  ) => {
    if (items.length === 0) return
    if (onAddAttachment) {
      const seen = new Set(explicitKeys)
      for (const item of items) {
        const key = `${item.kind}:${item.path}`
        if (seen.has(key)) continue
        const covered = attachments.some(
          (att) =>
            att.kind === item.kind &&
            (att.path === item.path ||
              att.path.endsWith(`/${item.path}`) ||
              item.path.endsWith(`/${att.path}`)),
        )
        if (covered) continue
        seen.add(key)
        onAddAttachment(item)
      }
      return
    }
    let next = draft
    for (const item of items) {
      const token = item.kind === "dir" ? `@${item.path}/` : `@${item.path}`
      if (next.includes(token)) continue
      const sep = next.length > 0 && !/\s$/.test(next) ? " " : ""
      next = `${next}${sep}${token}`
    }
    if (next !== draft) {
      onDraftChange(`${next} `)
    }
  }

  const handleDragEnter = (e: DragEvent<HTMLDivElement>) => {
    if (disabled || !canAcceptDrop(e.dataTransfer)) return
    e.preventDefault()
    dragDepthRef.current += 1
    setIsDragOver(true)
  }

  const handleDragOver = (e: DragEvent<HTMLDivElement>) => {
    if (disabled || !canAcceptDrop(e.dataTransfer)) return
    e.preventDefault()
    e.dataTransfer.dropEffect = "copy"
    if (!isDragOver) setIsDragOver(true)
  }

  const handleDragLeave = (e: DragEvent<HTMLDivElement>) => {
    if (disabled) return
    if (!isDragOver && dragDepthRef.current === 0) return
    if (
      e.relatedTarget instanceof Node &&
      e.currentTarget.contains(e.relatedTarget)
    ) {
      return
    }
    dragDepthRef.current = Math.max(0, dragDepthRef.current - 1)
    if (dragDepthRef.current === 0) {
      setIsDragOver(false)
    }
  }

  const handleDrop = (e: DragEvent<HTMLDivElement>) => {
    dragDepthRef.current = 0
    setIsDragOver(false)
    if (disabled) return

    const files = mentions?.files ?? []
    const dirs = mentions?.dirs ?? []
    const captured = captureDropData(e.dataTransfer)
    const hasFileOrCustomPayload =
      canAcceptDrop(e.dataTransfer) ||
      captured.entries.length > 0 ||
      Boolean(captured.customAttachmentJson) ||
      Boolean(captured.uriList)

    if (!hasFileOrCustomPayload) {
      const plainMatch =
        captured.plainText &&
        !captured.plainText.includes("\n") &&
        !captured.plainText.includes(" ")
          ? resolveDroppedPath(
              captured.plainText,
              undefined,
              files,
              dirs,
              workspaceRoot,
            )
          : null
      if (!plainMatch) return
      e.preventDefault()
      applyDroppedAttachments([plainMatch])
      return
    }

    e.preventDefault()
    void resolveCapturedDropAttachments(
      captured,
      files,
      dirs,
      workspaceRoot,
    ).then(applyDroppedAttachments)
  }

  const trySubmit = () => {
    if (disabled || !canSubmit || isSubmitting) return
    if (draft.trim().length === 0 && attachments.length === 0) return
    setHistoryIdx(null)
    onSubmit(draft)
  }

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return

    if (suggestions.length > 0) {
      if (e.key === "ArrowDown") {
        e.preventDefault()
        setSelectedIdx((i) => (i + 1) % suggestions.length)
        return
      }
      if (e.key === "ArrowUp") {
        e.preventDefault()
        setSelectedIdx((i) => (i - 1 + suggestions.length) % suggestions.length)
        return
      }
      if (e.key === "Tab") {
        e.preventDefault()
        applySuggestion(suggestions[activeIdx])
        return
      }
      if (e.key === "Escape") {
        e.preventDefault()
        setDismissedDraft(draft)
        return
      }
      if (
        e.key === "Enter" &&
        !e.shiftKey &&
        !e.altKey &&
        !e.ctrlKey &&
        !e.metaKey
      ) {
        const choice = suggestions[activeIdx]
        const exactCommand =
          choice?.kind === "command" &&
          choice.item.insert.trim() === draft.trim()
        if (choice && !exactCommand) {
          e.preventDefault()
          applySuggestion(choice)
          return
        }
      }
    }

    if (e.key === "ArrowUp" && !e.shiftKey && promptHistory.length > 0) {
      const el = textareaRef.current
      if (el && el.selectionStart === 0 && el.selectionEnd === 0) {
        e.preventDefault()
        if (historyIdx === null) {
          setSavedBeforeHistory(draft)
          const idx = promptHistory.length - 1
          setHistoryIdx(idx)
          onDraftChange(promptHistory[idx])
        } else if (historyIdx > 0) {
          const idx = historyIdx - 1
          setHistoryIdx(idx)
          onDraftChange(promptHistory[idx])
        }
        return
      }
    }

    if (e.key === "ArrowDown" && !e.shiftKey && historyIdx !== null) {
      const el = textareaRef.current
      if (el && el.selectionStart === draft.length) {
        e.preventDefault()
        if (historyIdx < promptHistory.length - 1) {
          const idx = historyIdx + 1
          setHistoryIdx(idx)
          onDraftChange(promptHistory[idx])
        } else {
          setHistoryIdx(null)
          onDraftChange(savedBeforeHistory)
        }
        return
      }
    }

    if (
      e.key === "Enter" &&
      !e.shiftKey &&
      !e.altKey &&
      !e.ctrlKey &&
      !e.metaKey
    ) {
      e.preventDefault()
      trySubmit()
    }
  }

  const isCommandList = suggestions[0]?.kind === "command"
  const hasAttachmentsOrChips =
    chips.length > 0 || attachments.length > 0 || fileChips.length > 0
  const showAttachButton = Boolean(onAddAttachment || mentions)
  const listboxId = `${inputId}-suggestions`
  const optionId = (index: number) => `${listboxId}-option-${index}`
  const hasSuggestions = suggestions.length > 0

  return (
    <div
      className={cn(
        "relative mx-auto w-full max-w-[var(--thread-max)] px-3 pt-2 pb-[max(0.75rem,env(safe-area-inset-bottom))] sm:px-5",
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="from-background pointer-events-none absolute inset-x-0 -top-6 h-6 bg-linear-to-t to-transparent"
      />
      {notice}

      <div
        className="relative"
        onDragEnter={handleDragEnter}
        onDragOver={handleDragOver}
        onDragLeave={handleDragLeave}
        onDrop={handleDrop}
      >
        {suggestions.length > 0 && (
          <div className="border-hairline-strong bg-popover/95 shadow-2 absolute inset-x-0 bottom-full z-20 mb-2 overflow-hidden rounded-2xl border backdrop-blur-md">
            <div className="text-faint text-3xs border-hairline flex items-center justify-between border-b px-3.5 py-2 font-semibold tracking-wider uppercase">
              <span className="inline-flex items-center gap-1.5">
                {!isCommandList && (
                  <HugeiconsIcon
                    icon={AtSignIcon}
                    strokeWidth={2}
                    className="size-3"
                    aria-hidden="true"
                  />
                )}
                <span>{isCommandList ? "Commands" : "Mentions"}</span>
              </span>
              <span className="font-mono font-normal tracking-normal normal-case">
                Tab accept · Esc dismiss
              </span>
            </div>
            <div
              id={listboxId}
              role="listbox"
              aria-label="Autocomplete suggestions"
              className="max-h-56 overflow-y-auto p-1.5"
            >
              {suggestions.map((choice, idx) => {
                const active = idx === activeIdx
                const key =
                  choice.kind === "mention"
                    ? `m:${choice.item.kind}:${choice.item.insertToken}`
                    : `c:${choice.item.name}`
                const group =
                  choice.kind === "command" ? choice.item.group : null
                const previousGroup =
                  idx > 0 && suggestions[idx - 1].kind === "command"
                    ? (suggestions[idx - 1].item as CommandItem).group
                    : null
                const showGroup = group !== null && group !== previousGroup
                return (
                  <Fragment key={key}>
                    {showGroup && (
                      <div className="text-faint text-3xs px-3 pt-2 pb-1 font-semibold tracking-wider uppercase">
                        {group}
                      </div>
                    )}
                    <button
                      id={optionId(idx)}
                      type="button"
                      role="option"
                      aria-selected={active}
                      onMouseDown={(ev) => {
                        ev.preventDefault()
                        applySuggestion(choice)
                      }}
                      className={cn(
                        "flex w-full items-baseline gap-3 rounded-xl px-3 py-1.5 text-left text-xs transition-colors",
                        active
                          ? "bg-surface-active text-foreground"
                          : "text-muted-foreground hover:bg-surface-hover",
                      )}
                    >
                      <span className="text-foreground shrink-0 font-mono font-medium">
                        {choice.item.label}
                      </span>
                      <span className="text-faint min-w-0 flex-1 truncate">
                        {choice.item.description}
                      </span>
                    </button>
                  </Fragment>
                )
              })}
            </div>
          </div>
        )}

        <PromptInput
          className={cn(isDragOver && "ring-primary/40 rounded-2xl ring-2")}
          onSubmit={(e) => {
            e.preventDefault()
            trySubmit()
          }}
        >
          {isDragOver && (
            <div
              data-testid="composer-drop-indicator"
              className="border-primary/40 bg-primary/5 text-primary pointer-events-none flex items-center gap-1.5 border-b px-3.5 py-2 text-xs font-medium"
            >
              <HugeiconsIcon
                icon={Attachment01Icon}
                strokeWidth={2}
                className="size-3.5 shrink-0"
                aria-hidden="true"
              />
              <span>Drop files or directories to attach</span>
            </div>
          )}
          <PromptInputQueue
            items={queue.map((item) => item.label)}
            onSteer={onSteerQueued}
            onEdit={(idx) => onEditQueued?.(idx)}
            onRemove={(idx) => onRemoveQueued?.(idx)}
          />

          {hasAttachmentsOrChips && (
            <div className="space-y-1.5 px-3.5 pt-3">
              {chips.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {chips.map((chip) => (
                    <StatusBadge
                      key={chip.rawToken}
                      tone="info"
                      className="gap-1.5 pr-1"
                    >
                      <HugeiconsIcon
                        icon={chip.kind === "agent" ? BotIcon : SparklesIcon}
                        strokeWidth={2}
                        className="size-3"
                        aria-hidden="true"
                      />
                      <span>
                        {chip.kind === "agent"
                          ? `@agent/${chip.name}`
                          : `@skill/${chip.name}`}
                      </span>
                      <button
                        type="button"
                        aria-label={`Remove ${chip.rawToken}`}
                        onClick={() =>
                          onDraftChange(
                            removeMentionToken(draft, chip.rawToken),
                          )
                        }
                        className="hover:text-foreground hover:bg-foreground/10 rounded-full p-0.5 transition-colors"
                      >
                        <HugeiconsIcon
                          icon={Cancel01Icon}
                          strokeWidth={2}
                          className="size-3"
                          aria-hidden="true"
                        />
                      </button>
                    </StatusBadge>
                  ))}
                </div>
              )}

              {(attachments.length > 0 || fileChips.length > 0) && (
                <AttachmentGroup>
                  {attachments.map((att) => {
                    const { name, dir } = splitAttachmentPath(att.path)
                    const desc =
                      att.kind === "dir"
                        ? dir
                          ? `${dir} · Directory`
                          : "Directory"
                        : dir
                    return (
                      <Attachment
                        key={`${att.kind}:${att.path}`}
                        size="xs"
                        className="max-w-56"
                      >
                        <AttachmentMedia variant="icon">
                          <HugeiconsIcon
                            icon={
                              att.kind === "dir" ? Folder01Icon : File01Icon
                            }
                            strokeWidth={2}
                            className={cn(
                              "size-3.5",
                              att.kind === "dir" && "text-primary",
                            )}
                            aria-hidden="true"
                          />
                        </AttachmentMedia>
                        <AttachmentContent>
                          <AttachmentTitle title={att.path}>
                            {att.kind === "dir" ? `${name}/` : name}
                          </AttachmentTitle>
                          {desc && (
                            <AttachmentDescription title={att.path}>
                              {desc}
                            </AttachmentDescription>
                          )}
                        </AttachmentContent>
                        {onRemoveAttachment && (
                          <AttachmentActions>
                            <AttachmentAction
                              type="button"
                              aria-label={`Remove ${att.path}`}
                              onClick={() => onRemoveAttachment(att)}
                            >
                              <HugeiconsIcon
                                icon={Cancel01Icon}
                                strokeWidth={2}
                                className="size-3"
                                aria-hidden="true"
                              />
                            </AttachmentAction>
                          </AttachmentActions>
                        )}
                      </Attachment>
                    )
                  })}

                  {fileChips.map((file) => {
                    const desc =
                      file.kind === "dir"
                        ? file.dir
                          ? `${file.dir} · Directory`
                          : "Directory"
                        : file.dir
                    return (
                      <Attachment
                        key={`${file.kind}:${file.rawToken}`}
                        size="xs"
                        className="max-w-56"
                      >
                        <AttachmentMedia variant="icon">
                          <HugeiconsIcon
                            icon={
                              file.kind === "dir" ? Folder01Icon : File01Icon
                            }
                            strokeWidth={2}
                            className={cn(
                              "size-3.5",
                              file.kind === "dir" && "text-primary",
                            )}
                            aria-hidden="true"
                          />
                        </AttachmentMedia>
                        <AttachmentContent>
                          <AttachmentTitle title={file.path}>
                            {file.kind === "dir" ? `${file.name}/` : file.name}
                          </AttachmentTitle>
                          {desc && (
                            <AttachmentDescription title={file.path}>
                              {desc}
                            </AttachmentDescription>
                          )}
                        </AttachmentContent>
                        <AttachmentActions>
                          <AttachmentAction
                            type="button"
                            aria-label={`Remove ${file.rawToken}`}
                            onClick={() =>
                              onDraftChange(
                                removeMentionToken(draft, file.rawToken),
                              )
                            }
                          >
                            <HugeiconsIcon
                              icon={Cancel01Icon}
                              strokeWidth={2}
                              className="size-3"
                              aria-hidden="true"
                            />
                          </AttachmentAction>
                        </AttachmentActions>
                      </Attachment>
                    )
                  })}
                </AttachmentGroup>
              )}
            </div>
          )}

          <PromptInputTextarea
            id={inputId}
            textareaRef={textareaRef}
            value={draft}
            onChange={(next) => {
              setHistoryIdx(null)
              onDraftChange(next)
              requestAnimationFrame(syncCursor)
            }}
            onKeyDown={handleKeyDown}
            disabled={disabled}
            placeholder={placeholder}
            ariaExpanded={hasSuggestions}
            ariaControls={hasSuggestions ? listboxId : undefined}
            ariaActiveDescendant={
              hasSuggestions ? optionId(activeIdx) : undefined
            }
            ariaAutocomplete={hasSuggestions ? "list" : undefined}
          />

          <PromptInputToolbar>
            <PromptInputTools className="min-w-0 flex-1">
              {showAttachButton && (
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  aria-label="Attach files or directories"
                  title="Attach files or directories"
                  disabled={disabled}
                  onClick={() => setAttachOpen(true)}
                >
                  <HugeiconsIcon
                    icon={Attachment01Icon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                </Button>
              )}
              {tools}
            </PromptInputTools>

            <div className="flex items-center gap-1.5">
              {isBusy &&
                onSteerDraft &&
                (draft.trim().length > 0 || attachments.length > 0) && (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={isSubmitting}
                    onClick={() => {
                      if (!isSubmitting) onSteerDraft(draft.trim())
                    }}
                    title="Steer running turn with current draft"
                    className="h-7 gap-1 rounded-full px-2.5 text-xs"
                  >
                    <HugeiconsIcon
                      icon={ZapIcon}
                      strokeWidth={2}
                      className="text-warning size-3.5"
                      aria-hidden="true"
                    />
                    <span>Steer</span>
                  </Button>
                )}
              <PromptInputSubmit
                isBusy={isBusy}
                isSubmitting={isSubmitting}
                canSubmit={canSubmit}
                onStop={onStop}
              />
            </div>
          </PromptInputToolbar>
        </PromptInput>
      </div>

      {hint && (
        <div className="text-faint text-2xs mt-2 flex items-center justify-center px-2">
          {hint}
        </div>
      )}

      {attachOpen && (
        <AttachPickerDialog
          open
          workspaceRoot={workspaceRoot}
          attachments={attachments}
          onToggleAttachment={handleToggleAttachment}
          onBrowseDirectory={onBrowseDirectory}
          onClose={() => setAttachOpen(false)}
        />
      )}
    </div>
  )
}
