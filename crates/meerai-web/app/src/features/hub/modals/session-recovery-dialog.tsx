import { Alert02Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type { InboxItemDto } from "@/protocol/generated"

import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { Input } from "@/components/ui/input.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { answerHubQuestion, decideHubApproval } from "@/transport/hub-api.ts"

export interface SessionRecoveryDialogProps {
  open: boolean
  item: InboxItemDto | null
  onResolved: () => void
  onClose: () => void
}

export function SessionRecoveryDialog({
  open,
  item,
  onResolved,
  onClose,
}: SessionRecoveryDialogProps) {
  const [rerun, setRerun] = useState(true)
  const [prompt, setPrompt] = useState("")
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  if (!open || !item) return null

  const resolveApproval = async (accept: boolean) => {
    setBusy(true)
    setError(null)
    try {
      await decideHubApproval(item.session_id, item.request_id, {
        decision: accept ? { type: "accept" } : { type: "decline" },
        scope: accept ? "turn" : null,
        rerun,
        prompt: rerun && prompt.trim() ? prompt.trim() : null,
      })
      onResolved()
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Recovery action failed")
    } finally {
      setBusy(false)
    }
  }

  const dismissQuestion = async () => {
    setBusy(true)
    setError(null)
    try {
      await answerHubQuestion(item.session_id, item.request_id, {
        answers: null,
        rerun,
        prompt: rerun && prompt.trim() ? prompt.trim() : null,
      })
      onResolved()
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Question recovery failed")
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <HugeiconsIcon
              icon={Alert02Icon}
              strokeWidth={2}
              className="text-warning size-4"
              aria-hidden="true"
            />
            <DialogTitle>Session Recovery — {item.agent_name}</DialogTitle>
          </div>
          <DialogDescription>
            This parked request became {item.stale ? "stale" : "interrupted"}{" "}
            after restart. Resolve and optionally re-run.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          <div className="flex items-center gap-2">
            <StatusBadge tone="warning">{item.kind}</StatusBadge>
            {item.approval_kind && (
              <Badge variant="secondary">{item.approval_kind}</Badge>
            )}
            <span className="text-faint text-2xs font-mono">
              {item.session_id}
            </span>
          </div>

          {item.preview && (
            <pre className="border-border bg-surface text-2xs max-h-40 overflow-auto rounded-xl border p-3 font-mono whitespace-pre-wrap">
              {item.preview.title}
              {"\n"}
              {item.preview.detail}
            </pre>
          )}

          <label
            htmlFor="session-recovery-rerun"
            className="flex cursor-pointer items-center justify-between gap-3"
          >
            <span>Re-run agent turn after resolving</span>
            <Switch
              id="session-recovery-rerun"
              checked={rerun}
              onCheckedChange={setRerun}
            />
          </label>

          {rerun && (
            <Input
              aria-label="Follow-up prompt"
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              placeholder="Optional follow-up prompt…"
            />
          )}

          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter>
          <Button type="button" size="sm" variant="outline" onClick={onClose}>
            Cancel
          </Button>
          {item.kind === "approval" ? (
            <>
              <Button
                type="button"
                size="sm"
                variant="destructive"
                disabled={busy}
                onClick={() => void resolveApproval(false)}
              >
                Decline
              </Button>
              <Button
                type="button"
                size="sm"
                disabled={busy}
                onClick={() => void resolveApproval(true)}
              >
                Accept & Recover
              </Button>
            </>
          ) : (
            <Button
              type="button"
              size="sm"
              disabled={busy}
              onClick={() => void dismissQuestion()}
            >
              Clear & Recover
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
