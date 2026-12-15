import { ActivityIcon, Cancel01Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { type ReactNode, useEffect } from "react"

import { Button } from "@/components/ui/button.tsx"

export interface DiagnoseOverlayProps {
  open: boolean
  title?: string
  subtitle?: string | null
  onClose: () => void
  children: ReactNode
}

export function DiagnoseOverlay({
  open,
  title = "Diagnose",
  subtitle,
  onClose,
  children,
}: DiagnoseOverlayProps) {
  useEffect(() => {
    if (!open) return
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose()
      }
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [open, onClose])

  if (!open) return null

  return (
    <section
      id="session-diagnose-overlay"
      role="dialog"
      aria-modal="false"
      aria-label="Session diagnostics"
      className="border-border bg-card text-foreground fixed right-3 bottom-[calc(var(--statusbar-h)+8px)] z-40 w-[min(22rem,calc(100vw-1.5rem))] overflow-hidden rounded-xl border shadow-lg"
    >
      <div className="bg-muted/20 border-border flex items-center justify-between gap-2 border-b px-3 py-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <HugeiconsIcon
            icon={ActivityIcon}
            strokeWidth={2}
            className="text-muted-foreground size-3.5 shrink-0"
            aria-hidden="true"
          />
          <span className="text-xs font-semibold">{title}</span>
          {subtitle && (
            <span className="text-muted-foreground text-2xs truncate font-mono">
              {subtitle}
            </span>
          )}
        </div>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label="Close diagnostics"
          title="Close diagnostics"
          onClick={onClose}
        >
          <HugeiconsIcon
            icon={Cancel01Icon}
            strokeWidth={2}
            className="size-3.5"
            aria-hidden="true"
          />
        </Button>
      </div>
      <div className="max-h-[min(65vh,30rem)] overflow-y-auto px-3.5 py-2.5">
        {children}
      </div>
    </section>
  )
}
