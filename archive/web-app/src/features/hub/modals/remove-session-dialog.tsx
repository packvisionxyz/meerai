import { useState } from "react"

import { Pending } from "@/components/pending.tsx"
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
import * as hubApi from "@/transport/hub-api.ts"

export interface RemoveSessionResult {
  sessionId: string
  summarized: boolean
  summary: string | null
  memoryId: string | null
  usedFallback: boolean
}

export interface RemoveSessionDialogProps {
  open: boolean
  sessionId: string | null
  sessionLabel?: string
  onClose: () => void
  onRemoved: (result: RemoveSessionResult) => void
  onError: (message: string) => void
}

function RemoveSessionDialogForm({
  sessionId,
  sessionLabel,
  onClose,
  onRemoved,
  onError,
  busyMode,
  setBusyMode,
}: {
  sessionId: string | null
  sessionLabel?: string
  onClose: () => void
  onRemoved: (result: RemoveSessionResult) => void
  onError: (message: string) => void
  busyMode: "summarize" | "delete" | null
  setBusyMode: (mode: "summarize" | "delete" | null) => void
}) {
  const [focus, setFocus] = useState("")
  const [error, setError] = useState<string | null>(null)
  const busy = busyMode !== null

  const handleSummarizeAndRemove = async () => {
    if (!sessionId || busy) return
    setBusyMode("summarize")
    setError(null)
    try {
      const response = await hubApi.summarizeAndDeleteHubSession(sessionId, {
        focus: focus.trim() || null,
      })
      onRemoved({
        sessionId,
        summarized: true,
        summary: response.summary,
        memoryId: response.memory?.id ?? null,
        usedFallback: !response.used_model,
      })
      onClose()
    } catch (err) {
      const message =
        err instanceof Error
          ? err.message
          : "Failed to summarize and remove session"
      setError(message)
      onError(message)
    } finally {
      setBusyMode(null)
    }
  }

  const handleDeleteOnly = async () => {
    if (!sessionId || busy) return
    setBusyMode("delete")
    setError(null)
    try {
      await hubApi.deleteHubSession(sessionId)
      onRemoved({
        sessionId,
        summarized: false,
        summary: null,
        memoryId: null,
        usedFallback: false,
      })
      onClose()
    } catch (err) {
      const message =
        err instanceof Error ? err.message : "Failed to remove session"
      setError(message)
      onError(message)
    } finally {
      setBusyMode(null)
    }
  }

  return (
    <DialogContent className="sm:max-w-lg!">
      <DialogHeader>
        <DialogTitle>Remove session?</DialogTitle>
        <DialogDescription>
          {sessionLabel
            ? `Remove session ${sessionLabel} from Hub.`
            : "Remove this session from Hub."}{" "}
          Workspace files and durable Hub tasks are preserved; the session
          transcript is deleted.
        </DialogDescription>
      </DialogHeader>

      <div className="space-y-1.5">
        <label
          htmlFor="remove-session-focus"
          className="text-muted-foreground text-2xs block font-medium"
        >
          Summary focus (optional)
        </label>
        <Input
          id="remove-session-focus"
          value={focus}
          disabled={busy}
          placeholder="Key decisions, blockers, or follow-ups to remember"
          onChange={(e) => setFocus(e.target.value)}
        />
      </div>

      {error && <Pending status="error" label={error} />}

      <DialogFooter>
        <Button
          type="button"
          variant="outline"
          disabled={busy}
          onClick={onClose}
        >
          Cancel
        </Button>
        <Button
          type="button"
          variant="destructive"
          disabled={!sessionId || busy}
          onClick={() => void handleDeleteOnly()}
        >
          {busyMode === "delete" ? "Removing…" : "Remove without summary"}
        </Button>
        <Button
          type="button"
          disabled={!sessionId || busy}
          onClick={() => void handleSummarizeAndRemove()}
        >
          {busyMode === "summarize" ? "Summarizing…" : "Summarize & remove"}
        </Button>
      </DialogFooter>
    </DialogContent>
  )
}

export function RemoveSessionDialog({
  open,
  sessionId,
  sessionLabel,
  onClose,
  onRemoved,
  onError,
}: RemoveSessionDialogProps) {
  const [busyMode, setBusyMode] = useState<"summarize" | "delete" | null>(null)
  const busy = busyMode !== null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && !busy && onClose()}>
      {open && (
        <RemoveSessionDialogForm
          key={sessionId ?? "__open__"}
          sessionId={sessionId}
          sessionLabel={sessionLabel}
          onClose={onClose}
          onRemoved={onRemoved}
          onError={onError}
          busyMode={busyMode}
          setBusyMode={setBusyMode}
        />
      )}
    </Dialog>
  )
}
