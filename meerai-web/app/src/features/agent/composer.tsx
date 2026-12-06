import { TerminalIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import type {
  EffortDto,
  HostInfoDto,
  PromptAttachmentDto,
  SessionSummaryDto,
} from "@/protocol/generated"
import type {
  PendingSessionSettings,
  QueuedPrompt,
} from "@/state/workbench-reducer.ts"

import { ComposerControls } from "@/components/composer-controls.tsx"
import { Composer as SharedComposer } from "@/components/composer.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"

export interface ComposerProps {
  session: SessionSummaryDto | null
  hostInfo: HostInfoDto | null
  workspaceFiles: ReadonlyArray<string>
  workspaceDirs: ReadonlyArray<string>
  draft: string
  attachments: ReadonlyArray<PromptAttachmentDto>
  queue: ReadonlyArray<QueuedPrompt>
  promptHistory: ReadonlyArray<string>
  pendingSettings: PendingSessionSettings
  isSubmitting?: boolean
  onDraftChange: (next: string) => void
  onAddAttachment: (attachment: PromptAttachmentDto) => void
  onRemoveAttachment: (attachment: PromptAttachmentDto) => void
  onSubmit: (text: string) => void
  onSteer: (text: string, queueId?: string) => void
  onStop: () => void
  onOpenModelPicker: () => void
  onOpenProvider: () => void
  onChangeTemperature: (temperature: number | null) => void
  onChangeEffort: (effort: EffortDto | null) => void
  onCycleMode: () => void
  onOpenQueueEdit: () => void
  onRemoveQueued: (id: string) => void
}

export function Composer({
  session,
  hostInfo,
  workspaceFiles,
  workspaceDirs,
  draft,
  attachments,
  queue,
  promptHistory,
  pendingSettings,
  isSubmitting = false,
  onDraftChange,
  onAddAttachment,
  onRemoveAttachment,
  onSubmit,
  onSteer,
  onStop,
  onOpenModelPicker,
  onOpenProvider,
  onChangeTemperature,
  onChangeEffort,
  onCycleMode,
  onOpenQueueEdit,
  onRemoveQueued,
}: ComposerProps) {
  const isBusy = Boolean(
    session &&
    (session.status === "running" ||
      session.status === "waitingApproval" ||
      session.status === "waitingQuestion"),
  )
  const isReadOnly = Boolean(session?.transient)
  const isShellMode = draft.trimStart().startsWith("!")

  return (
    <SharedComposer
      draft={draft}
      onDraftChange={onDraftChange}
      attachments={attachments}
      onAddAttachment={onAddAttachment}
      onRemoveAttachment={onRemoveAttachment}
      workspaceRoot={hostInfo?.workspaceRoot}
      onSubmit={onSubmit}
      onSteerDraft={(text) => onSteer(text)}
      onStop={onStop}
      isBusy={isBusy}
      isSubmitting={isSubmitting}
      canSubmit={
        !isSubmitting && (draft.trim().length > 0 || attachments.length > 0)
      }
      placeholder="Describe what you want to work on…"
      queue={queue.map((item) => ({ id: item.id, label: item.display }))}
      onSteerQueued={(idx) => {
        const item = queue[idx]
        if (item) onSteer(item.prompt, item.id)
      }}
      onEditQueued={() => onOpenQueueEdit()}
      onRemoveQueued={(idx) => {
        const item = queue[idx]
        if (item) onRemoveQueued(item.id)
      }}
      mentions={{
        agents: hostInfo?.agents ?? [],
        skills: hostInfo?.skills ?? [],
        files: workspaceFiles,
        dirs: workspaceDirs,
      }}
      promptHistory={promptHistory}
      enableCommands
      notice={
        isReadOnly ? (
          <div className="border-border bg-surface-subtle text-muted-foreground mb-2 rounded-xl border px-3.5 py-2 text-xs">
            Side (/btw) session is active — workspace shell commands are
            read-only.
          </div>
        ) : null
      }
      tools={
        <ComposerControls
          model={session?.model || pendingSettings.model || null}
          provider={session?.provider || pendingSettings.provider || null}
          temperature={
            session
              ? (session.temperature ?? null)
              : pendingSettings.temperature
          }
          effort={session ? (session.effort ?? null) : pendingSettings.effort}
          effortLevels={hostInfo?.settings.context.effortLevels}
          approvalMode={session?.approvalMode ?? pendingSettings.approvalMode}
          acpPreset={
            session?.backend.type === "acp" ? session.backend.data.preset : null
          }
          onOpenModelPicker={onOpenModelPicker}
          modelTitle={`Switch model (Alt+M): ${session?.model || pendingSettings.model || "Not set"}`}
          onOpenProvider={onOpenProvider}
          onChangeTemperature={onChangeTemperature}
          onChangeEffort={onChangeEffort}
          onCycleMode={onCycleMode}
          modeTitle="Cycle approval mode (Alt+S)"
          extra={
            isShellMode ? (
              <StatusBadge tone="warning" className="gap-1">
                <HugeiconsIcon
                  icon={TerminalIcon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
                <span>Host shell</span>
              </StatusBadge>
            ) : null
          }
        />
      }
      hint={
        <span className="hidden sm:inline">
          Enter to send · Shift+Enter newline · / commands · @ mentions · !
          shell
        </span>
      }
    />
  )
}
