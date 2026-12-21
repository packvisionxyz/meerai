import { ShieldAlertIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useRef, useState } from "react"

import type {
  ApprovalDecisionDto,
  ApprovalRequestDto,
  GrantScopeDto,
} from "@/protocol/generated"

import { resolveApprovalShortcut } from "@/app/keymap.ts"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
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
import { decideApproval } from "@/transport/agent-api.ts"

export interface ApprovalDialogProps {
  sessionId: string
  approval: ApprovalRequestDto | null
  queueLength: number
}

export function ApprovalDialog({
  sessionId,
  approval,
  queueLength,
}: ApprovalDialogProps) {
  const [declineMode, setDeclineMode] = useState(false)
  const [reason, setReason] = useState("")
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const reasonInputRef = useRef<HTMLInputElement | null>(null)

  const submitDecision = async (
    decision: ApprovalDecisionDto,
    scope: GrantScopeDto | null,
  ) => {
    if (!approval || submitting) return
    setSubmitting(true)
    setError(null)
    try {
      await decideApproval(sessionId, approval.requestId, { decision, scope })
      setDeclineMode(false)
      setReason("")
    } catch (err) {
      setError(err instanceof Error ? err.message : "Approval request failed")
    } finally {
      setSubmitting(false)
    }
  }

  useEffect(() => {
    setDeclineMode(false)
    setReason("")
    setError(null)
  }, [approval?.requestId])

  useEffect(() => {
    if (!approval) return
    const onKeyDown = (e: globalThis.KeyboardEvent) => {
      const reasonFocused = document.activeElement === reasonInputRef.current
      const intent = resolveApprovalShortcut(
        {
          key: e.key,
          code: e.code,
          altKey: e.altKey,
          ctrlKey: e.ctrlKey,
          metaKey: e.metaKey,
          shiftKey: e.shiftKey,
          isComposing: e.isComposing,
        },
        reasonFocused,
      )
      if (!intent) return
      e.preventDefault()
      e.stopPropagation()
      if (intent.kind === "openDeclineReason") {
        setDeclineMode(true)
        requestAnimationFrame(() => reasonInputRef.current?.focus())
      } else {
        void submitDecision(intent.decision, intent.scope)
      }
    }
    window.addEventListener("keydown", onKeyDown, true)
    return () => window.removeEventListener("keydown", onKeyDown, true)
  })

  if (!approval) return null

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) void submitDecision({ type: "cancel" }, null)
      }}
    >
      <DialogContent className="sm:max-w-lg!" showCloseButton={false}>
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
              {approval.title}
            </DialogTitle>
            <StatusBadge tone="warning">{approval.kind}</StatusBadge>
            {approval.effect && (
              <Badge variant="secondary">{approval.effect}</Badge>
            )}
          </div>
          <DialogDescription>
            {queueLength > 1
              ? `${queueLength} approvals pending. Shortcuts: y/t turn · a session · n decline · r reason · Esc cancel`
              : "Shortcuts: y/t turn · a session · n decline · r reason · Esc cancel"}
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[55svh] space-y-3 overflow-y-auto text-xs">
          <CodeBlock
            size="sm"
            className="bg-surface border-hairline rounded-xl border ring-0"
          >
            <CodeBlockContent wrap className="max-h-56 px-3.5 py-3 text-xs">
              {approval.detail}
            </CodeBlockContent>
          </CodeBlock>

          {declineMode && (
            <form
              onSubmit={(e) => {
                e.preventDefault()
                const trimmed = reason.trim()
                if (!trimmed) {
                  void submitDecision({ type: "decline" }, null)
                  return
                }
                void submitDecision(
                  { type: "declineWithReason", data: { reason: trimmed } },
                  null,
                )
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
              onClick={() => void submitDecision({ type: "cancel" }, null)}
            >
              Cancel (c)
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
              Reason (r)
            </Button>
            <Button
              type="button"
              size="sm"
              variant="destructive"
              disabled={submitting}
              onClick={() => void submitDecision({ type: "decline" }, null)}
            >
              Decline (n)
            </Button>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <Button
              type="button"
              size="sm"
              variant="secondary"
              disabled={submitting}
              onClick={() =>
                void submitDecision({ type: "acceptForSession" }, "session")
              }
            >
              Allow session (a)
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={submitting}
              onClick={() => void submitDecision({ type: "accept" }, "turn")}
            >
              Allow turn (y)
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
