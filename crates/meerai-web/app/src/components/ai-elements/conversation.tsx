import type {
  ComponentProps,
  KeyboardEventHandler,
  PointerEventHandler,
  ReactNode,
  Ref,
  TouchEventHandler,
  UIEventHandler,
  WheelEventHandler,
} from "react"

import { ArrowDown02Icon, SparklesIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import { Button } from "@/components/ui/button.tsx"
import { cn } from "@/lib/utils.ts"

export const NEAR_BOTTOM_THRESHOLD_PX = 80

export const AT_BOTTOM_EPSILON_PX = 2

export function Conversation({
  className,
  children,
  ...props
}: ComponentProps<"div">) {
  return (
    <div
      data-slot="conversation"
      className={cn("relative flex min-h-0 flex-1 flex-col overflow-hidden", className)}
      {...props}
    >
      {children}
    </div>
  )
}

export function ConversationContent({
  className,
  innerClassName,
  label = "Conversation transcript",
  viewportRef,
  contentRef,
  onViewportScroll,
  onViewportWheel,
  onViewportTouchMove,
  onViewportPointerDown,
  onViewportKeyDown,
  children,
}: {
  className?: string
  innerClassName?: string
  label?: string
  viewportRef?: Ref<HTMLDivElement>
  contentRef?: Ref<HTMLDivElement>
  onViewportScroll?: UIEventHandler<HTMLDivElement>
  onViewportWheel?: WheelEventHandler<HTMLDivElement>
  onViewportTouchMove?: TouchEventHandler<HTMLDivElement>
  onViewportPointerDown?: PointerEventHandler<HTMLDivElement>
  onViewportKeyDown?: KeyboardEventHandler<HTMLDivElement>
  children: ReactNode
}) {
  return (
    <div
      ref={viewportRef}
      data-slot="conversation-viewport"
      role="log"
      aria-live="polite"
      aria-label={label}
      tabIndex={0}
      onScroll={onViewportScroll}
      onWheel={onViewportWheel}
      onTouchMove={onViewportTouchMove}
      onPointerDown={onViewportPointerDown}
      onKeyDown={onViewportKeyDown}
      className={cn(
        "size-full min-h-0 min-w-0 scroll-fade-b scrollbar-thin scrollbar-gutter-stable overflow-y-auto overscroll-contain",
        className,
      )}
    >
      <div
        ref={contentRef}
        data-slot="conversation-content"
        className={cn(
          "mx-auto flex h-max min-h-full w-full max-w-[var(--thread-max)] flex-col gap-5 px-3 pt-5 pb-6 sm:px-5",
          innerClassName,
        )}
      >
        {children}
      </div>
    </div>
  )
}

export function ConversationItem({
  messageId,
  className,
  children,
}: {
  messageId?: string
  className?: string
  children: ReactNode
}) {
  return (
    <div
      data-slot="conversation-item"
      data-message-id={messageId}
      className={cn("min-w-0 shrink-0", className)}
    >
      {children}
    </div>
  )
}

export function ConversationEmptyState({
  title,
  description,
  children,
  className,
}: {
  title: string
  description?: string
  children?: ReactNode
  className?: string
}) {
  return (
    <div
      data-slot="conversation-empty"
      className={cn(
        "my-auto flex flex-col items-center justify-center gap-5 py-16 text-center",
        className,
      )}
    >
      <div className="border-border bg-surface-subtle flex size-9 items-center justify-center rounded-xl border">
        <HugeiconsIcon
          icon={SparklesIcon}
          strokeWidth={1.75}
          className="text-primary size-4"
          aria-hidden="true"
        />
      </div>
      <div className="max-w-md space-y-1.5">
        <p className="text-foreground text-sm font-semibold tracking-tight">
          {title}
        </p>
        {description && (
          <p className="text-muted-foreground text-xs leading-relaxed">
            {description}
          </p>
        )}
      </div>
      {children}
    </div>
  )
}

export function ConversationScrollButton({
  visible,
  onClick,
  className,
}: {
  visible: boolean
  onClick: () => void
  className?: string
}) {
  return (
    <Button
      type="button"
      variant="secondary"
      size="icon-sm"
      aria-label="Scroll to bottom"
      aria-hidden={!visible}
      tabIndex={visible ? 0 : -1}
      onClick={onClick}
      className={cn(
        "border-border bg-background text-foreground hover:bg-muted absolute bottom-4 left-1/2 z-10 -translate-x-1/2 border shadow-md backdrop-blur-sm transition-[transform,opacity] duration-200",
        visible
          ? "translate-y-0 scale-100 opacity-100"
          : "pointer-events-none translate-y-2 scale-95 opacity-0",
        className,
      )}
    >
      <HugeiconsIcon icon={ArrowDown02Icon} strokeWidth={2} aria-hidden="true" />
      <span className="sr-only">Scroll to bottom</span>
    </Button>
  )
}
