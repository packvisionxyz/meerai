import { ShieldAlertIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useRef, useState } from "react"

import type {
  DecideApprovalRequest,
  InboxItemDto,
} from "@/protocol/generated"

import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { CodeBlock, CodeBlockContent } from "@/components/ui/code-block.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { Input } from "@/components/ui/input.tsx"
import { decideHubApproval } from "@/transport/hub-api.ts"

export interface HubApprovalDialogProps {
  open: boolean
  item: InboxItemDto | null
  onResolved: () => void | Promise<void>
  onClose: () => void
}

export function HubApprovalDialog({
  open,
  item,
  onResolved,
  onClose,
}: HubApprovalDialogProps) {
  const [declineMode, setDeclineMode] = useState(false)
  const [reason, setReason] = useState("")
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const reasonInputRef = useRef<HTMLInputElement | null>(null)

  const itemKey = item ? `${item.session_id}:${item.request_id}` : ""

  useEffect(() => {
    setDeclineMode(false)
    setReason("")
    setError(null)
  }, [itemKey])

  if (!open || !item) return null

  const allowSession =
    item.approval_kind !== "sandbox_escape" && item.approval_kind !== "spend"

  const submitDecision = async (body: DecideApprovalRequest) => {
    if (submitting) return
    setSubmitting(true)
    setError(null)
    try {
      await decideHubApproval(item.session_id, item.request_id, body)
      await onResolved()
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Approval request failed")
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-status-warning-bg text-warning flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={ShieldAlertIcon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle className="flex-1 truncate">
              Approval from {item.agent_name}
            </DialogTitle>
            {item.approval_kind && (
              <StatusBadge tone="warning">{item.approval_kind}</StatusBadge>
            )}
          </div>
          <DialogDescription>
            <span className="font-mono">{item.session_id}</span>
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[55svh] space-y-3 overflow-y-auto text-xs">
          {item.preview?.title && (
            <p className="text-foreground font-medium whitespace-pre-wrap break-words">
              {item.preview.title}
            </p>
          )}
          {item.preview?.detail && (
            <CodeBlock
              size="sm"
              className="bg-surface border-hairline rounded-xl border ring-0"
            >
              <CodeBlockContent wrap className="max-h-60 px-3.5 py-3 text-xs">
                {item.preview.detail}
              </CodeBlockContent>
            </CodeBlock>
          )}

          {declineMode && (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                const trimmed = reason.trim()
                if (!trimmed) {
                  void submitDecision({
                    decision: { type: "decline" },
                    scope: null,
                    rerun: false,
                    prompt: null,
                  })
                  return
                }
                void submitDecision({
                  decision: {
                    type: "decline_with_reason",
                    data: { reason: trimmed },
                  },
                  scope: null,
                  rerun: false,
                  prompt: null,
                })
              }}
              className="flex items-center gap-2"
            >
              <Input
                ref={reasonInputRef}
                aria-label="Decline reason"
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                placeholder="Reason for declining…"
                autoFocus
              />
              <Button
                type="submit"
                size="sm"
                variant="destructive"
                disabled={submitting}
              >
                Send decline
              </Button>
            </form>
          )}

          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter className="flex-wrap justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={submitting}
              onClick={() =>
                void submitDecision({
                  decision: { type: "cancel" },
                  scope: null,
                  rerun: false,
                  prompt: null,
                })
              }
            >
              Cancel turn
            </Button>
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={submitting}
              onClick={() => {
                setDeclineMode(true)
                requestAnimationFrame(() => reasonInputRef.current?.focus())
              }}
            >
              Reason
            </Button>
            <Button
              type="button"
              size="sm"
              variant="destructive"
              disabled={submitting}
              onClick={() =>
                void submitDecision({
                  decision: { type: "decline" },
                  scope: null,
                  rerun: false,
                  prompt: null,
                })
              }
            >
              Decline
            </Button>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            {allowSession && (
              <Button
                type="button"
                size="sm"
                variant="secondary"
                disabled={submitting}
                onClick={() =>
                  void submitDecision({
                    decision: { type: "accept_for_session" },
                    scope: "session",
                    rerun: false,
                    prompt: null,
                  })
                }
              >
                Allow session
              </Button>
            )}
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={submitting}
              onClick={() =>
                void submitDecision({
                  decision: { type: "accept" },
                  scope: null,
                  rerun: false,
                  prompt: null,
                })
              }
            >
              Accept once
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={submitting}
              onClick={() =>
                void submitDecision({
                  decision: { type: "accept" },
                  scope: "turn",
                  rerun: false,
                  prompt: null,
                })
              }
            >
              Allow turn
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
