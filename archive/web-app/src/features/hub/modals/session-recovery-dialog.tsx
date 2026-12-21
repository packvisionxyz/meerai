import { Alert02Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type { InboxItemDto } from "@/protocol/generated"

import {
  buildQuestionAnswers,
  hasQuestionAnswer,
  QuestionPromptsList,
  toggleQuestionSelection,
} from "@/components/question-form.tsx"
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

import { resolveHubQuestionPrompts } from "./hub-question-dialog.tsx"

export interface SessionRecoveryDialogProps {
  open: boolean
  item: InboxItemDto | null
  onResolved: () => void | Promise<void>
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
  const [selectedByIdx, setSelectedByIdx] = useState<Record<number, string[]>>(
    {},
  )
  const [customByIdx, setCustomByIdx] = useState<Record<number, string>>({})
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const itemKey = item ? `${item.session_id}:${item.request_id}` : ""

  useEffect(() => {
    setRerun(true)
    setPrompt("")
    setSelectedByIdx({})
    setCustomByIdx({})
    setError(null)
  }, [itemKey])

  if (!open || !item) return null

  const questionPrompts =
    item.kind === "question" ? resolveHubQuestionPrompts(item) : []
  const canAnswerQuestion =
    item.kind === "question" &&
    hasQuestionAnswer(questionPrompts, selectedByIdx, customByIdx)

  const resolveApproval = async (accept: boolean) => {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      await decideHubApproval(item.session_id, item.request_id, {
        decision: accept ? { type: "accept" } : { type: "decline" },
        scope: accept ? "turn" : null,
        rerun,
        prompt: rerun && prompt.trim() ? prompt.trim() : null,
      })
      await onResolved()
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Recovery action failed")
    } finally {
      setBusy(false)
    }
  }

  const resolveQuestion = async (withAnswers: boolean) => {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      const answers = withAnswers
        ? buildQuestionAnswers(questionPrompts, selectedByIdx, customByIdx)
        : null
      await answerHubQuestion(item.session_id, item.request_id, {
        answers,
        rerun,
        prompt: rerun && prompt.trim() ? prompt.trim() : null,
      })
      await onResolved()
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

        <div className="max-h-[60svh] space-y-3 overflow-y-auto pr-1 text-xs">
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
            <pre className="border-hairline bg-surface text-2xs max-h-40 overflow-auto rounded-xl border p-3 font-mono whitespace-pre-wrap">
              {item.preview.title}
              {"\n"}
              {item.preview.detail}
            </pre>
          )}

          {item.kind === "question" && (
            <QuestionPromptsList
              questions={questionPrompts}
              selectedByIdx={selectedByIdx}
              customByIdx={customByIdx}
              onToggleOption={(idx, label, multiple) =>
                setSelectedByIdx((prev) =>
                  toggleQuestionSelection(prev, idx, label, multiple),
                )
              }
              onChangeCustom={(idx, value) =>
                setCustomByIdx((prev) => ({ ...prev, [idx]: value }))
              }
              className="space-y-3"
            />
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

        <DialogFooter className="flex-wrap gap-2">
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={busy}
            onClick={onClose}
          >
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
            <>
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={busy}
                onClick={() => void resolveQuestion(false)}
              >
                Clear & Recover
              </Button>
              <Button
                type="button"
                size="sm"
                disabled={busy || !canAnswerQuestion}
                onClick={() => void resolveQuestion(true)}
              >
                Answer & Recover
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
