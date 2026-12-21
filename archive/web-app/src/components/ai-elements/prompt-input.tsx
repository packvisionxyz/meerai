import type { ComponentProps, KeyboardEvent, ReactNode, RefObject } from "react"

import {
  AddToListIcon,
  ArrowUpIcon,
  Delete02Icon,
  Loading03Icon,
  PencilIcon,
  SquareIcon,
  ZapIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import { Button } from "@/components/ui/button.tsx"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupText,
  InputGroupTextarea,
} from "@/components/ui/input-group.tsx"
import { cn } from "@/lib/utils.ts"

export function PromptInput({
  className,
  children,
  ...props
}: ComponentProps<"form">) {
  return (
    <form data-slot="prompt-input" className={className} {...props}>
      <InputGroup className="border-input bg-card focus-within:border-primary flex-col items-stretch rounded-xl border shadow-none transition-[border-color]">
        {children}
      </InputGroup>
    </form>
  )
}

export function PromptInputQueue({
  items,
  onSteer,
  onEdit,
  onRemove,
}: {
  items: ReadonlyArray<string>
  onSteer?: (index: number) => void
  onEdit: (index: number) => void
  onRemove: (index: number) => void
}) {
  if (items.length === 0) return null
  return (
    <div
      data-slot="prompt-queue"
      className="divide-hairline border-hairline bg-surface-subtle/80 divide-y rounded-t-2xl border-b"
    >
      {items.map((text, index) => (
        <div
          key={index}
          className="group hover:bg-surface-hover flex items-center gap-2.5 px-3.5 py-2 text-xs first:rounded-t-2xl"
        >
          <span className="bg-muted text-faint text-3xs shrink-0 rounded-full px-1.5 py-0.5 font-mono font-medium">
            Q{index + 1}
          </span>
          {onSteer ? (
            <button
              type="button"
              onClick={() => onSteer(index)}
              title="Click to steer this prompt now"
              className="text-foreground min-w-0 flex-1 truncate text-left"
            >
              {text}
            </button>
          ) : (
            <span
              title={text}
              className="text-foreground min-w-0 flex-1 truncate text-left"
            >
              {text}
            </span>
          )}
          <div className="flex shrink-0 items-center gap-0.5 opacity-100 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100 [@media(hover:hover)]:opacity-0">
            {onSteer && (
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                title="Steer now"
                aria-label={`Steer queued prompt ${index + 1}`}
                onClick={() => onSteer(index)}
              >
                <HugeiconsIcon
                  icon={ZapIcon}
                  strokeWidth={2}
                  className="text-warning"
                  aria-hidden="true"
                />
              </Button>
            )}
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              title="Edit queued prompt"
              aria-label={`Edit queued prompt ${index + 1}`}
              onClick={() => onEdit(index)}
            >
              <HugeiconsIcon
                icon={PencilIcon}
                strokeWidth={2}
                aria-hidden="true"
              />
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              title="Remove queued prompt"
              aria-label={`Remove queued prompt ${index + 1}`}
              onClick={() => onRemove(index)}
            >
              <HugeiconsIcon
                icon={Delete02Icon}
                strokeWidth={2}
                className="text-destructive"
                aria-hidden="true"
              />
            </Button>
          </div>
        </div>
      ))}
    </div>
  )
}

export function PromptInputTextarea({
  id = "agent-composer-input",
  textareaRef,
  value,
  onChange,
  onKeyDown,
  placeholder = "Ask meerai anything, use / for commands, @ for mentions, ! for shell…",
  disabled = false,
  ariaExpanded,
  ariaControls,
  ariaActiveDescendant,
  ariaAutocomplete,
  className,
}: {
  id?: string
  textareaRef?: RefObject<HTMLTextAreaElement | null>
  value: string
  onChange: (next: string) => void
  onKeyDown?: (e: KeyboardEvent<HTMLTextAreaElement>) => void
  placeholder?: string
  disabled?: boolean
  ariaExpanded?: boolean
  ariaControls?: string
  ariaActiveDescendant?: string
  ariaAutocomplete?: "list" | "none"
  className?: string
}) {
  return (
    <InputGroupTextarea
      ref={textareaRef}
      id={id}
      aria-label="Prompt composer"
      aria-expanded={ariaExpanded}
      aria-controls={ariaControls}
      aria-activedescendant={ariaActiveDescendant}
      aria-autocomplete={ariaAutocomplete}
      rows={1}
      value={value}
      disabled={disabled}
      placeholder={placeholder}
      onChange={(e) => onChange(e.target.value)}
      onKeyDown={onKeyDown}
      className={cn(
        "text-foreground placeholder:text-faint text-md max-h-52 min-h-11 px-4 pt-3 pb-1.5 leading-relaxed",
        className,
      )}
    />
  )
}

export function PromptInputToolbar({
  className,
  children,
  ...props
}: ComponentProps<"div">) {
  return (
      <InputGroupAddon
        align="block-end"
        data-slot="prompt-toolbar"
        className={cn(
          "border-border/60 bg-muted/15 flex-wrap items-center justify-between gap-2 border-t px-3 py-1.5",
          className,
        )}
        {...props}
      >
      {children}
    </InputGroupAddon>
  )
}

export function PromptInputTools({
  className,
  children,
}: {
  className?: string
  children: ReactNode
}) {
  return (
    <div
      data-slot="prompt-tools"
      className={cn("flex flex-wrap items-center gap-1", className)}
    >
      {children}
    </div>
  )
}

export function PromptInputSubmit({
  isBusy,
  isSubmitting = false,
  canSubmit,
  onStop,
}: {
  isBusy: boolean
  isSubmitting?: boolean
  canSubmit: boolean
  onStop?: () => void
}) {
  const state = isSubmitting ? "submitting" : isBusy ? "queue" : "idle"
  const icon = isSubmitting
    ? Loading03Icon
    : isBusy
      ? AddToListIcon
      : ArrowUpIcon
  const label = isSubmitting
    ? isBusy
      ? "Queueing prompt"
      : "Sending prompt"
    : isBusy
      ? "Queue prompt"
      : "Send prompt"
  const title = isSubmitting
    ? isBusy
      ? "Queueing prompt…"
      : "Sending prompt…"
    : isBusy
      ? "Queue prompt (Enter)"
      : "Send prompt (Enter)"

  return (
    <div className="flex items-center gap-1.5">
      {isBusy && onStop && (
        <InputGroupButton
          type="button"
          variant="outline"
          size="sm"
          onClick={onStop}
          title="Cancel active turn (Alt+C)"
          className="border-destructive/30 bg-status-error-bg text-destructive hover:bg-destructive/20 h-7 gap-1.5 rounded-md px-2.5 text-xs"
        >
          <HugeiconsIcon
            icon={SquareIcon}
            strokeWidth={2}
            className="size-3 fill-current"
            aria-hidden="true"
          />
          <span>Stop</span>
        </InputGroupButton>
      )}
      <InputGroupButton
        type="submit"
        size="icon-sm"
        variant="default"
        disabled={!canSubmit || isSubmitting}
        data-state={state}
        aria-label={label}
        aria-busy={isSubmitting || undefined}
        title={title}
        className="aspect-square size-7 shrink-0 rounded-full p-0 shadow-none"
      >
        <HugeiconsIcon
          icon={icon}
          strokeWidth={2}
          className={cn("size-3.5", isSubmitting && "animate-spin")}
          aria-hidden="true"
        />
      </InputGroupButton>
    </div>
  )
}

export { InputGroupText }
