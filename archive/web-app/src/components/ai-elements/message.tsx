import type { ComponentProps, ReactNode } from "react"

import {
  AlertCircleIcon,
  InformationCircleIcon,
  SparklesIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import { Bubble, BubbleContent } from "@/components/ui/bubble.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Marker, MarkerContent, MarkerIcon } from "@/components/ui/marker.tsx"
import {
  MessageContent as MessageBody,
  MessageFooter,
  MessageHeader as MessageHead,
  Message as MessageRoot,
} from "@/components/ui/message.tsx"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip.tsx"
import { cn } from "@/lib/utils.ts"

export type MessageFrom = "user" | "assistant" | "system" | "error"

export function Message({
  from,
  className,
  children,
  ...props
}: ComponentProps<"div"> & { from: MessageFrom }) {
  const isUser = from === "user"
  return (
    <MessageRoot
      data-role={from}
      align={isUser ? "end" : "start"}
      className={cn("transcript-block group/message", className)}
      {...props}
    >
      {from === "assistant" && (
        <span
          aria-hidden="true"
          className="border-primary/20 bg-primary/10 text-primary mt-0.5 flex size-6 shrink-0 items-center justify-center rounded-md border"
        >
          <HugeiconsIcon
            icon={SparklesIcon}
            strokeWidth={2}
            className="size-3"
          />
        </span>
      )}
      <MessageBody
        className={cn("gap-1.5", isUser ? "items-end" : "items-start")}
      >
        {children}
      </MessageBody>
    </MessageRoot>
  )
}

export function MessageHeader({
  className,
  children,
  ...props
}: ComponentProps<"div">) {
  return (
    <MessageHead
      className={cn(
        "gap-2 px-0 text-xs group-data-[align=end]/message:justify-end group-data-[align=end]/message:px-1",
        className,
      )}
      {...props}
    >
      {children}
    </MessageHead>
  )
}

export function MessageContent({
  variant = "plain",
  className,
  children,
  ...props
}: ComponentProps<"div"> & {
  variant?: "plain" | "bubble" | "system" | "error"
}) {
  if (variant === "bubble") {
    return (
      <Bubble
        variant="secondary"
        align="end"
        className="max-w-[88%] sm:max-w-[80%]"
      >
        <BubbleContent
          data-slot="message-content"
          className={cn(
            "border-border bg-muted/50 text-foreground text-md rounded-xl border px-3.5 py-2 leading-relaxed whitespace-pre-wrap",
            className,
          )}
          {...props}
        >
          {children}
        </BubbleContent>
      </Bubble>
    )
  }

  if (variant === "system") {
    return (
      <Marker
        variant="separator"
        data-slot="message-content"
        className={cn("my-1 text-xs", className)}
        {...props}
      >
        <MarkerIcon>
          <HugeiconsIcon
            icon={InformationCircleIcon}
            strokeWidth={2}
            className="text-faint size-3.5"
            aria-hidden="true"
          />
        </MarkerIcon>
        <MarkerContent className="text-muted-foreground max-w-[90%] text-xs">
          {children}
        </MarkerContent>
      </Marker>
    )
  }

  if (variant === "error") {
    return (
      <div
        role="alert"
        data-slot="message-content"
        className={cn(
          "border-destructive/40 bg-status-error-bg text-destructive flex w-full items-start gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs leading-relaxed",
          className,
        )}
        {...props}
      >
        <HugeiconsIcon
          icon={AlertCircleIcon}
          strokeWidth={2}
          className="mt-0.5 size-3.5 shrink-0"
          aria-hidden="true"
        />
        <div className="min-w-0 flex-1 wrap-break-word">{children}</div>
      </div>
    )
  }

  return (
    <div
      data-slot="message-content"
      className={cn("w-full min-w-0", className)}
      {...props}
    >
      {children}
    </div>
  )
}

export function MessageActions({
  className,
  children,
  ...props
}: ComponentProps<"div">) {
  return (
    <MessageFooter
      className={cn(
        "gap-0.5 px-0 pt-0.5 opacity-100 transition-opacity group-focus-within/message:opacity-100 group-hover/message:opacity-100 [@media(hover:hover)]:opacity-0",
        className,
      )}
      {...props}
    >
      {children}
    </MessageFooter>
  )
}

export function MessageAction({
  label,
  children,
  onClick,
  disabled = false,
  className,
}: {
  label: string
  children: ReactNode
  onClick: () => void
  disabled?: boolean
  className?: string
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label={label}
            disabled={disabled}
            onClick={onClick}
            className={cn(
              "text-muted-foreground hover:text-foreground hover:bg-surface-hover rounded-full",
              className,
            )}
          />
        }
      >
        {children}
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}
