import {
  Copy01Icon,
  ExternalLinkIcon,
  Key01Icon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import { Button, buttonVariants } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import { cn } from "@/lib/utils.ts"

export interface McpOAuthPromptProps {
  server: string
  authorizeUrl: string
  busy?: boolean
  compact?: boolean
  onComplete: (callbackInput: string) => Promise<void> | void
  onDismiss?: () => void
  className?: string
}

export function McpOAuthPrompt({
  server,
  authorizeUrl,
  busy = false,
  compact = false,
  onComplete,
  onDismiss,
  className,
}: McpOAuthPromptProps) {
  const [pasteOpen, setPasteOpen] = useState(false)
  const [pasteValue, setPasteValue] = useState("")
  const [copied, setCopied] = useState(false)

  const handleCopy = () => {
    if (typeof navigator === "undefined" || !navigator.clipboard) return
    void navigator.clipboard
      .writeText(authorizeUrl)
      .then(() => {
        setCopied(true)
        setTimeout(() => setCopied(false), 1800)
      })
      .catch(() => {})
  }

  const handleSubmit = () => {
    const trimmed = pasteValue.trim()
    if (!trimmed || busy) return
    void Promise.resolve(onComplete(trimmed)).then(() => {
      setPasteValue("")
      setPasteOpen(false)
    })
  }

  return (
    <div
      className={cn(
        "border-hairline bg-surface-subtle space-y-2 rounded-xl border text-xs",
        compact ? "p-2" : "p-2.5",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5 font-medium">
          <HugeiconsIcon
            icon={Key01Icon}
            strokeWidth={2}
            className="text-primary size-3 shrink-0"
            aria-hidden="true"
          />
          <span className="text-2xs truncate">
            {compact ? "Browser sign-in pending" : `Authorize "${server}"`}
          </span>
        </div>
        {onDismiss && (
          <Button
            type="button"
            size="xs"
            variant="ghost"
            onClick={onDismiss}
            disabled={busy}
          >
            {compact ? "Cancel" : "Dismiss"}
          </Button>
        )}
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        <a
          href={authorizeUrl}
          target="_blank"
          rel="noopener noreferrer"
          className={buttonVariants({ size: "xs", variant: "outline" })}
        >
          <HugeiconsIcon
            icon={ExternalLinkIcon}
            strokeWidth={2}
            className="size-3"
            aria-hidden="true"
          />
          <span>{compact ? "Open" : "Open browser"}</span>
        </a>
        <Button type="button" size="xs" variant="outline" onClick={handleCopy}>
          <HugeiconsIcon
            icon={copied ? Tick02Icon : Copy01Icon}
            strokeWidth={2}
            className="size-3"
            aria-hidden="true"
          />
          <span>{copied ? "Copied" : "Copy URL"}</span>
        </Button>
        <Button
          type="button"
          size="xs"
          variant="ghost"
          onClick={() => setPasteOpen((prev) => !prev)}
        >
          Paste code
        </Button>
      </div>

      {pasteOpen && (
        <div className="flex flex-wrap gap-1.5">
          <Input
            aria-label={`OAuth callback URL or code for ${server}`}
            value={pasteValue}
            onChange={(e) => setPasteValue(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault()
                handleSubmit()
              }
            }}
            placeholder="Redirect URL or code…"
            className="min-w-36 flex-1"
          />
          <Button
            type="button"
            size="xs"
            disabled={busy || !pasteValue.trim()}
            onClick={handleSubmit}
          >
            Complete
          </Button>
        </div>
      )}
    </div>
  )
}
