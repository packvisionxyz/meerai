import type { ComponentProps, ReactNode, Ref, UIEventHandler } from "react"

import { SparklesIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import {
  MessageScroller,
  MessageScrollerButton,
  MessageScrollerContent,
  MessageScrollerItem,
  MessageScrollerProvider,
  MessageScrollerViewport,
  useMessageScroller,
} from "@/components/ui/message-scroller.tsx"
import { cn } from "@/lib/utils.ts"

export const NEAR_BOTTOM_THRESHOLD_PX = 80
export { useMessageScroller }

export function Conversation({
  className,
  autoScroll = true,
  defaultScrollPosition = "end",
  children,
  ...props
}: ComponentProps<"div"> & {
  autoScroll?: boolean
  defaultScrollPosition?: ComponentProps<
    typeof MessageScrollerProvider
  >["defaultScrollPosition"]
}) {
  return (
    <MessageScrollerProvider
      autoScroll={autoScroll}
      defaultScrollPosition={defaultScrollPosition}
    >
      <MessageScroller
        data-slot="conversation"
        className={cn("relative flex min-h-0 flex-1 flex-col", className)}
        {...props}
      >
        {children}
      </MessageScroller>
    </MessageScrollerProvider>
  )
}

export function ConversationContent({
  className,
  innerClassName,
  label = "Conversation transcript",
  viewportRef,
  onViewportScroll,
  children,
}: {
  className?: string
  innerClassName?: string
  label?: string
  viewportRef?: Ref<HTMLDivElement>
  onViewportScroll?: UIEventHandler<HTMLDivElement>
  children: ReactNode
}) {
  return (
    <MessageScrollerViewport
      ref={viewportRef}
      role="log"
      aria-live="polite"
      aria-label={label}
      onScroll={onViewportScroll}
      className={className}
    >
      <MessageScrollerContent
        className={cn(
          "mx-auto w-full max-w-[var(--thread-max)] gap-5 px-3 pt-5 pb-6 sm:px-5",
          innerClassName,
        )}
      >
        {children}
      </MessageScrollerContent>
    </MessageScrollerViewport>
  )
}

export function ConversationItem({
  messageId,
  scrollAnchor = false,
  className,
  children,
}: {
  messageId?: string
  scrollAnchor?: boolean
  className?: string
  children: ReactNode
}) {
  return (
    <MessageScrollerItem
      messageId={messageId}
      scrollAnchor={scrollAnchor}
      className={className}
    >
      {children}
    </MessageScrollerItem>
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
  className,
}: {
  className?: string
}) {
  return (
    <MessageScrollerButton
      className={cn("shadow-md backdrop-blur-sm", className)}
    />
  )
}
