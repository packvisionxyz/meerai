import { AlertCircleIcon, Cancel01Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import { Button } from "@/components/ui/button.tsx"
import { cn } from "@/lib/utils.ts"

export function ErrorBanner({
  message,
  onDismiss,
  dismissLabel = "Dismiss error",
  className,
}: {
  message: string
  onDismiss: () => void
  dismissLabel?: string
  className?: string
}) {
  return (
    <div
      role="alert"
      className={cn(
        "border-destructive/40 bg-status-error-bg text-destructive flex items-center gap-2.5 border-b px-3 py-2 text-xs sm:px-5",
        className,
      )}
    >
      <HugeiconsIcon
        icon={AlertCircleIcon}
        strokeWidth={2}
        className="size-3.5 shrink-0"
        aria-hidden="true"
      />
      <span className="min-w-0 flex-1 truncate font-medium">{message}</span>
      <Button
        type="button"
        variant="ghost"
        size="icon-xs"
        aria-label={dismissLabel}
        onClick={onDismiss}
        className="text-destructive/80 hover:text-destructive hover:bg-destructive/10 shrink-0"
      >
        <HugeiconsIcon
          icon={Cancel01Icon}
          strokeWidth={2}
          className="size-3.5"
          aria-hidden="true"
        />
      </Button>
    </div>
  )
}
