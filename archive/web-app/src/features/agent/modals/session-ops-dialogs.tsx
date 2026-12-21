import {
  Delete02Icon,
  HelpCircleIcon,
  KeyboardIcon,
  RotateLeft01Icon,
  ShieldAlertIcon,
  TerminalIcon,
  ZapIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useState } from "react"

import type {
  RewindScopeDto,
  SessionSummaryDto,
  StoredSessionDto,
  TranscriptEntryDto,
} from "@/protocol/generated"
import type { QueuedPrompt, ShellRunEntry } from "@/state/workbench-reducer.ts"

import { EmptyPanel } from "@/components/empty-panel.tsx"
import { Markdown } from "@/components/markdown.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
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
import {
  executeHostCommand,
  openAndSelectSession,
  rewindToTurn,
  runSessionShellCommand,
  steerQueuedOrDraft,
} from "@/features/agent/use-agent-actions.ts"
import { cn } from "@/lib/utils.ts"

export function RewindDialog({
  open,
  sessionId,
  entries,
  initialTurnId,
  onClose,
}: {
  open: boolean
  sessionId: string
  entries: ReadonlyArray<TranscriptEntryDto>
  initialTurnId?: string
  onClose: () => void
}) {
  const userTurns = entries.filter(
    (e): e is Extract<TranscriptEntryDto, { type: "user" }> =>
      e.type === "user",
  )
  const [selectedTurn, setSelectedTurn] = useState(
    initialTurnId || userTurns[userTurns.length - 1]?.data.id || "",
  )
  const [scope, setScope] = useState<RewindScopeDto>("both")

  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={RotateLeft01Icon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>Rewind Session</DialogTitle>
          </div>
          <DialogDescription>
            Choose a user turn and whether to revert conversation history,
            workspace files, or both.
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          <SegmentedControl
            ariaLabel="Rewind scope"
            value={scope}
            onChange={setScope}
            size="sm"
            options={[
              { value: "conversation", label: "Conversation" },
              { value: "code", label: "Code" },
              { value: "both", label: "Both" },
            ]}
          />

          <div className="max-h-60 space-y-1.5 overflow-y-auto pr-1">
            {userTurns.length === 0 ? (
              <EmptyPanel title="No turns to rewind." className="py-6" />
            ) : (
              userTurns.map((turn, idx) => (
                <button
                  key={turn.data.id}
                  type="button"
                  onClick={() => setSelectedTurn(turn.data.id)}
                  className={cn(
                    "flex w-full items-center gap-2 rounded-xl border px-3 py-2 text-left transition-colors",
                    selectedTurn === turn.data.id
                      ? "border-primary/60 bg-surface-active text-foreground shadow-2xs"
                      : "border-hairline bg-surface-subtle/50 text-muted-foreground hover:bg-surface-hover",
                  )}
                >
                  <Badge variant="secondary" className="font-mono">
                    #{idx + 1}
                  </Badge>
                  <span className="truncate">{turn.data.text}</span>
                </button>
              ))
            )}
          </div>
        </div>

        <DialogFooter>
          <Button type="button" size="sm" variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={!selectedTurn}
            onClick={() => {
              void rewindToTurn(sessionId, selectedTurn, scope).then((ok) => {
                if (ok) onClose()
              })
            }}
          >
            Rewind
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function TerminalDialog({
  open,
  sessionId,
  runs,
  readOnly,
  onClose,
}: {
  open: boolean
  sessionId: string
  runs: ReadonlyArray<ShellRunEntry>
  readOnly: boolean
  onClose: () => void
}) {
  const [command, setCommand] = useState("")
  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={TerminalIcon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>Host Shell Runner</DialogTitle>
          </div>
          <DialogDescription>
            Run one-off workspace shell commands (!command).
          </DialogDescription>
        </DialogHeader>

        <div className="space-y-3 text-xs">
          <form
            onSubmit={(e) => {
              e.preventDefault()
              if (command.trim()) {
                void runSessionShellCommand(sessionId, command.trim())
                setCommand("")
              }
            }}
            className="flex gap-2"
          >
            <Input
              aria-label="Shell command"
              value={command}
              disabled={readOnly}
              onChange={(e) => setCommand(e.target.value)}
              placeholder={
                readOnly ? "Read-only session" : "git status --short"
              }
              className="font-mono"
              autoFocus
            />
            <Button
              type="submit"
              size="sm"
              disabled={readOnly || !command.trim()}
            >
              Run
            </Button>
          </form>

          <div className="max-h-72 space-y-2 overflow-y-auto pr-1">
            {runs.length === 0 ? (
              <EmptyPanel title="No shell runs yet." className="py-6" />
            ) : (
              [...runs].reverse().map((run) => (
                <div
                  key={run.id}
                  className="border-hairline bg-surface-subtle/60 text-2xs space-y-1.5 rounded-2xl border p-3 font-mono"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-foreground truncate font-medium">
                      $ {run.command}
                    </span>
                    <StatusBadge
                      tone={
                        run.running
                          ? "info"
                          : run.error
                            ? "destructive"
                            : "success"
                      }
                    >
                      {run.running ? "running" : run.error ? "error" : "done"}
                    </StatusBadge>
                  </div>
                  {run.output && (
                    <pre className="text-muted-foreground max-h-40 overflow-auto whitespace-pre-wrap">
                      {run.output}
                    </pre>
                  )}
                  {run.error && <p className="text-destructive">{run.error}</p>}
                </div>
              ))
            )}
          </div>
        </div>

        <DialogFooter>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function RunsDialog({
  open,
  session,
  entries,
  onSelectSubagent,
  onClose,
}: {
  open: boolean
  session: SessionSummaryDto | null
  entries: ReadonlyArray<TranscriptEntryDto>
  onSelectSubagent: (id: string) => void
  onClose: () => void
}) {
  if (!open) return null
  const subagents = entries.filter(
    (e): e is Extract<TranscriptEntryDto, { type: "subagent" }> =>
      e.type === "subagent",
  )

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-xl!">
        <DialogHeader>
          <DialogTitle>Active Runs & Subagents</DialogTitle>
          <DialogDescription>
            Status: {session?.status ?? "idle"}{" "}
            {session?.activeTool ? `· tool: ${session.activeTool}` : ""}
          </DialogDescription>
        </DialogHeader>
        <div className="max-h-[55svh] space-y-2 overflow-y-auto pr-1 text-xs">
          {subagents.length === 0 ? (
            <EmptyPanel title="No subagent runs recorded." className="py-6" />
          ) : (
            subagents.map((s) => (
              <button
                key={s.data.id}
                type="button"
                onClick={() => onSelectSubagent(s.data.id)}
                className="border-hairline bg-surface-subtle/60 hover:bg-surface-hover flex w-full items-center justify-between rounded-2xl border p-3 text-left transition-colors"
              >
                <div>
                  <div className="text-foreground font-medium">
                    {s.data.name ?? s.data.agent}
                  </div>
                  <div className="text-faint text-2xs tabular-nums">
                    {s.data.stepsUsed}/{s.data.maxSteps} steps ·{" "}
                    {s.data.usage.totalTokens ?? 0} tokens
                  </div>
                </div>
                <StatusBadge
                  tone={s.data.status === "running" ? "info" : "secondary"}
                >
                  {s.data.status}
                </StatusBadge>
              </button>
            ))
          )}
        </div>
        <DialogFooter>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function SubagentOverlay({
  open,
  entry,
  onClose,
}: {
  open: boolean
  entry: Extract<TranscriptEntryDto, { type: "subagent" }> | null
  onClose: () => void
}) {
  if (!open || !entry) return null
  const d = entry.data
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
        <DialogHeader>
          <DialogTitle>{d.name ?? d.agent}</DialogTitle>
          <DialogDescription>
            {d.status} · {d.stepsUsed}/{d.maxSteps} steps ·{" "}
            {d.usage.totalTokens ?? 0} tokens
            {d.model ? ` · ${d.model}` : ""}
          </DialogDescription>
        </DialogHeader>
        <div className="max-h-[60svh] space-y-3 overflow-y-auto pr-1 text-xs">
          <div className="border-hairline bg-surface-subtle/60 rounded-2xl border p-3">
            <div className="text-muted-foreground text-2xs mb-1 font-semibold tracking-wider uppercase">
              Configuration
            </div>
            <p className="text-foreground">
              Agent: {d.agent} · Mode: {d.approvalMode}
              {d.activeTool ? ` · Active tool: ${d.activeTool}` : ""}
              {d.estCostUsd != null
                ? ` · Est cost: $${d.estCostUsd.toFixed(4)}`
                : ""}
            </p>
          </div>
          {d.report && (
            <div className="border-hairline bg-surface rounded-2xl border p-3.5">
              <div className="text-muted-foreground text-2xs mb-2 font-semibold tracking-wider uppercase">
                Report
              </div>
              <Markdown source={d.report} />
            </div>
          )}
        </div>
        <DialogFooter>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function QueuedEditDialog({
  open,
  sessionId,
  queue,
  onUpdate,
  onRemove,
  onClear,
  onClose,
}: {
  open: boolean
  sessionId: string
  queue: ReadonlyArray<QueuedPrompt>
  onUpdate: (id: string, text: string) => void
  onRemove: (id: string) => void
  onClear: () => void
  onClose: () => void
}) {
  if (!open) return null
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-xl!">
        <DialogHeader>
          <DialogTitle>Queued Prompts ({queue.length})</DialogTitle>
          <DialogDescription>
            Edit queued prompts, steer one immediately, or remove items from the
            FIFO queue.
          </DialogDescription>
        </DialogHeader>
        <div className="max-h-[55svh] space-y-2 overflow-y-auto pr-1 text-xs">
          {queue.length === 0 ? (
            <EmptyPanel title="Queue is empty." className="py-6" />
          ) : (
            queue.map((item, idx) => (
              <div key={item.id} className="flex items-center gap-2">
                <span className="bg-muted text-faint text-3xs rounded-full px-2 py-0.5 font-mono">
                  Q{idx + 1}
                </span>
                <Input
                  aria-label={`Queued prompt ${idx + 1}`}
                  value={item.display}
                  onChange={(e) => onUpdate(item.id, e.target.value)}
                />
                <Button
                  type="button"
                  size="icon-sm"
                  variant="outline"
                  title="Steer now"
                  aria-label={`Steer queued prompt ${idx + 1}`}
                  onClick={() =>
                    void steerQueuedOrDraft(sessionId, item.prompt, item.id)
                  }
                >
                  <HugeiconsIcon
                    icon={ZapIcon}
                    strokeWidth={2}
                    className="text-warning size-3.5"
                    aria-hidden="true"
                  />
                </Button>
                <Button
                  type="button"
                  size="icon-sm"
                  variant="ghost"
                  title="Remove"
                  aria-label={`Remove queued prompt ${idx + 1}`}
                  onClick={() => onRemove(item.id)}
                >
                  <HugeiconsIcon
                    icon={Delete02Icon}
                    strokeWidth={2}
                    className="text-destructive size-3.5"
                    aria-hidden="true"
                  />
                </Button>
              </div>
            ))
          )}
        </div>
        <DialogFooter className="justify-between">
          <Button
            type="button"
            size="sm"
            variant="destructive"
            onClick={onClear}
            disabled={queue.length === 0}
          >
            Clear queue
          </Button>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function VaultResetDialog({
  open,
  onClose,
}: {
  open: boolean
  onClose: () => void
}) {
  const [confirmText, setConfirmText] = useState("")
  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-md!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-status-error-bg text-destructive flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={ShieldAlertIcon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>Reset Credential Vault</DialogTitle>
          </div>
          <DialogDescription>
            Type RESET to erase all stored provider keys and tokens from the
            encrypted vault.
          </DialogDescription>
        </DialogHeader>
        <div>
          <Input
            aria-label="Type RESET to confirm"
            value={confirmText}
            onChange={(e) => setConfirmText(e.target.value)}
            placeholder="Type RESET to confirm"
            autoFocus
          />
        </div>
        <DialogFooter>
          <Button type="button" size="sm" variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button
            type="button"
            size="sm"
            variant="destructive"
            disabled={confirmText.trim() !== "RESET"}
            onClick={() => {
              void executeHostCommand("/vault-reset reset").then(() => {
                setConfirmText("")
                onClose()
              })
            }}
          >
            Reset vault
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function SessionPickerDialog({
  open,
  history,
  openSessionIds,
  onClose,
}: {
  open: boolean
  history: ReadonlyArray<StoredSessionDto>
  openSessionIds: ReadonlyArray<string>
  onClose: () => void
}) {
  const [q, setQ] = useState("")
  if (!open) return null
  const openIds = new Set(openSessionIds)
  const filtered = history.filter(
    (s) =>
      !s.isChild &&
      !openIds.has(s.id) &&
      (!q.trim() ||
        (s.title ?? "").toLowerCase().includes(q.toLowerCase()) ||
        s.id.toLowerCase().includes(q.toLowerCase())),
  )
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <DialogTitle>Open Stored Session</DialogTitle>
          <DialogDescription>
            Resume a previously persisted conversation.
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-2.5 text-xs">
          <Input
            aria-label="Search stored sessions"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="Search sessions…"
            autoFocus
          />
          <div className="max-h-64 space-y-1 overflow-y-auto pr-1">
            {filtered.length === 0 ? (
              <EmptyPanel
                title="No matching stored sessions."
                className="py-6"
              />
            ) : (
              filtered.map((s) => {
                const held = s.heldBy ?? null
                return (
                  <button
                    key={s.id}
                    type="button"
                    disabled={held !== null}
                    aria-disabled={held !== null || undefined}
                    title={
                      held
                        ? `Session ${held}. Close it there first.`
                        : undefined
                    }
                    onClick={() => {
                      void openAndSelectSession(s.id).then(onClose)
                    }}
                    className="border-hairline bg-surface-subtle/50 hover:bg-surface-hover flex w-full items-center justify-between gap-2 rounded-xl border px-3 py-2 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-45 disabled:hover:bg-transparent"
                  >
                    <span className="text-foreground min-w-0 flex-1 truncate font-medium">
                      {s.title || s.id}
                    </span>
                    <span className="text-faint text-2xs shrink-0 font-mono">
                      {held ? "held by another process" : (s.model ?? "")}
                    </span>
                  </button>
                )
              })
            )}
          </div>
        </div>
        <DialogFooter>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

const SHORTCUTS: ReadonlyArray<readonly [string, string]> = [
  ["Alt + K", "Open command palette"],
  ["Alt + A", "Switch Agent / Hub mode"],
  ["Alt + [ / ]", "Previous / Next session tab"],
  ["Alt + Shift + [ / ]", "Reorder session tab left / right"],
  ["Alt + 1..9", "Jump to session tab 1..9"],
  ["Alt + W", "Close current session tab"],
  ["Ctrl + B", "Toggle sessions sidebar"],
  ["Alt + M", "Open Model Picker"],
  ["Alt + S", "Cycle approval mode (ask / auto / plan)"],
  ["Alt + L", "Open Context / Loop / Control Panel"],
  ["Alt + Shift + D", "Open Workspace Diff dialog"],
  ["Alt + Shift + F", "Open Workspace Search"],
  ["Alt + G", "Toggle Workspace Inspector"],
  ["Alt + X", "Open Settings"],
  ["Alt + C", "Cancel active turn"],
  ["?", "Open this keyboard shortcuts help"],
]

export function HelpDialog({
  open,
  onClose,
}: {
  open: boolean
  onClose: () => void
}) {
  if (!open) return null
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={KeyboardIcon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>Keyboard Shortcuts</DialogTitle>
          </div>
          <DialogDescription>
            Navigation, composer, and approval keybindings.
          </DialogDescription>
        </DialogHeader>
        <div className="grid max-h-[60svh] grid-cols-1 gap-1.5 overflow-y-auto pr-1 text-xs sm:grid-cols-2">
          {SHORTCUTS.map(([keys, desc]) => (
            <div
              key={keys}
              className="border-hairline bg-surface-subtle/60 flex items-center justify-between gap-2 rounded-xl border px-3 py-2"
            >
              <span className="text-muted-foreground">{desc}</span>
              <kbd className="border-hairline bg-background text-foreground text-3xs shrink-0 rounded-md border px-1.5 py-0.5 font-mono">
                {keys}
              </kbd>
            </div>
          ))}
        </div>
        <DialogFooter>
          <div className="text-faint text-2xs mr-auto flex items-center gap-1.5">
            <HugeiconsIcon
              icon={HelpCircleIcon}
              strokeWidth={2}
              className="size-3.5"
              aria-hidden="true"
            />
            <span>Use /help in composer at any time</span>
          </div>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
