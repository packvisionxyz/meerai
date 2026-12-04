import {
  ActivityIcon,
  GitBranchIcon,
  TerminalIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useMemo } from "react"

import { ErrorBanner } from "@/components/error-banner.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { TranscriptScroll } from "@/components/transcript-scroll.tsx"
import { Button } from "@/components/ui/button.tsx"
import { basename } from "@/lib/path.ts"
import { cn } from "@/lib/utils.ts"
import { useAgentStore } from "@/state/agent-store.ts"
import { activeSessionOf } from "@/state/transcript-reducer.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"
import { cancelSession, stageWorkspaceFile } from "@/transport/agent-api.ts"

import { Composer } from "./composer.tsx"
import { ApprovalDialog } from "./modals/approval-dialog.tsx"
import { CommandPalette } from "./modals/command-palette.tsx"
import { ControlPanelDialog } from "./modals/control-panel-dialog.tsx"
import { DiffDialog } from "./modals/diff-dialog.tsx"
import { McpServersDialog } from "./modals/mcp-servers-dialog.tsx"
import { ModelPickerDialog } from "./modals/model-picker-dialog.tsx"
import { ProviderDialog } from "./modals/provider-dialog.tsx"
import { QuestionDialog } from "./modals/question-dialog.tsx"
import { SearchDialog } from "./modals/search-dialog.tsx"
import {
  QueuedEditDialog,
  RewindDialog,
  RunsDialog,
  SessionPickerDialog,
  SubagentOverlay,
  TerminalDialog,
} from "./modals/session-ops-dialogs.tsx"
import { SessionsRail } from "./sessions-rail.tsx"
import {
  createAndSelectSession,
  cycleSessionMode,
  deletePersistedSession,
  forkActiveSession,
  openAndSelectSession,
  refreshHistoryAndFiles,
  revealWorkspace,
  steerQueuedOrDraft,
  submitComposerText,
  switchSessionWorkspace,
  toggleSessionDiagnostics,
  updateSessionSampling,
} from "./use-agent-actions.ts"
import { WorkspaceInspector } from "./workspace-inspector.tsx"

export function AgentWorkbench() {
  const agent = useAgentStore((s) => s.agent)
  const dispatchAgent = useAgentStore((s) => s.dispatch)
  const wb = useWorkbenchStore((s) => s.wb)
  const dispatchWb = useWorkbenchStore((s) => s.dispatch)

  const activeSession = activeSessionOf(agent)
  const activeSessionId = agent.activeSessionId
  const activeTab = activeSessionId
    ? (agent.sessionTabs[activeSessionId] ?? null)
    : null

  const visibleTabIds = useMemo(
    () => agent.tabOrder.filter((id) => !agent.hiddenSessionIds[id]),
    [agent.tabOrder, agent.hiddenSessionIds],
  )

  const activeDraft = activeSessionId ? (wb.drafts[activeSessionId] ?? "") : ""
  const activeAttachments = activeSessionId
    ? (wb.attachmentsBySession[activeSessionId] ?? [])
    : []
  const activeQueue = activeSessionId
    ? (wb.pendingQueue[activeSessionId] ?? [])
    : []
  const activeShellRuns = activeSessionId
    ? (wb.shellRuns[activeSessionId] ?? [])
    : []
  const activePendingSubmit = activeSessionId
    ? (wb.pendingSubmit[activeSessionId] ?? null)
    : null

  const pendingApproval = activeTab?.pendingApprovals[0] ?? null
  const pendingQuestion = !pendingApproval
    ? (activeTab?.pendingQuestions[0] ?? null)
    : null

  const handleCopy = (text: string) => {
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(text).catch(() => {})
    }
  }

  const overlaySubagentId =
    wb.activeModal?.kind === "subagentOverlay"
      ? wb.activeModal.subagentId
      : null
  const subagentEntry =
    overlaySubagentId && activeTab
      ? (activeTab.entries.find(
          (e): e is Extract<typeof e, { type: "subagent" }> =>
            e.type === "subagent" && e.data.id === overlaySubagentId,
        ) ?? null)
      : null

  return (
    <div className="relative flex min-h-0 flex-1 overflow-hidden">
      <SessionsRail
        open={wb.sessionsRailOpen}
        activeSessionId={activeSessionId}
        history={wb.sessionsHistory}
        workspaceRoot={agent.hostInfo?.workspaceRoot ?? ""}
        onNewSession={() => void createAndSelectSession()}
        onOpenStoredSession={(id) => void openAndSelectSession(id)}
        onDeleteSession={(id) => void deletePersistedSession(id)}
        onForkSession={(id) => void forkActiveSession(id)}
        onSwitchWorkspace={(id, path) => void switchSessionWorkspace(id, path)}
        onRevealWorkspace={() => void revealWorkspace()}
        onCloseRail={() =>
          dispatchWb({ type: "toggleSessionsRail", open: false })
        }
      />

      <main className="bg-background flex min-w-0 flex-1 flex-col">
        <header className="border-border bg-background/95 flex h-11 shrink-0 items-center border-b backdrop-blur-sm">
          <div className="mx-auto flex w-full max-w-[var(--thread-max)] items-center justify-between gap-3 px-3 sm:px-5">
            <div className="flex min-w-0 items-center gap-2">
              <h1
                className="text-foreground text-md truncate font-semibold tracking-tight"
                title={activeSession?.title ?? undefined}
              >
                {activeSession?.title ||
                  (activeSession ? "Untitled session" : "Agent workbench")}
              </h1>
              {activeSession?.backend.type === "acp" && (
                <StatusBadge tone="info" className="shrink-0">
                  ACP
                </StatusBadge>
              )}
            </div>
            {agent.hostInfo?.workspaceRoot && (
              <div className="text-muted-foreground text-2xs flex shrink-0 items-center gap-1.5">
                <span
                  className="bg-surface-subtle hidden max-w-40 truncate rounded-full px-2 py-0.5 font-mono sm:inline"
                  title={agent.hostInfo.workspaceRoot}
                >
                  {basename(agent.hostInfo.workspaceRoot) ||
                    agent.hostInfo.workspaceRoot}
                </span>
                {agent.hostInfo.gitBranch && (
                  <span
                    className="bg-surface-subtle inline-flex max-w-35 items-center gap-1 rounded-full px-2 py-0.5 font-mono"
                    title={agent.hostInfo.gitBranch}
                  >
                    <HugeiconsIcon
                      icon={GitBranchIcon}
                      className="size-3 shrink-0"
                      aria-hidden="true"
                    />
                    <span className="truncate">{agent.hostInfo.gitBranch}</span>
                  </span>
                )}
              </div>
            )}
          </div>
        </header>
        {agent.errorBanner && (
          <ErrorBanner
            message={agent.errorBanner}
            onDismiss={() => dispatchAgent({ type: "setError", message: null })}
          />
        )}

        <div className="relative flex min-h-0 flex-1 flex-col">
          <TranscriptScroll
            sessionId={activeSessionId}
            tab={activeTab}
            connection={agent.connection}
            pendingSubmit={activePendingSubmit}
            onToggleExpand={(sid, target, id) =>
              dispatchAgent({
                type: "toggleExpand",
                sessionId: sid,
                target,
                id,
              })
            }
            onCopy={handleCopy}
            onPathClick={(cmd) => {
              if (cmd.startsWith("/diff ")) {
                const path = cmd.slice("/diff ".length).trim()
                dispatchWb({ type: "openModal", modal: { kind: "diff", path } })
              } else {
                dispatchWb({
                  type: "openModal",
                  modal: { kind: "search", initialQuery: cmd },
                })
              }
            }}
            onRewind={(turnId) =>
              dispatchWb({
                type: "openModal",
                modal: { kind: "rewind", turnId },
              })
            }
            onFork={(turnId) => {
              if (activeSessionId)
                void forkActiveSession(activeSessionId, turnId)
            }}
            onSelectSuggestion={(prompt) => {
              if (!activeSessionId) return
              dispatchWb({
                type: "setDraft",
                sessionId: activeSessionId,
                text: activeDraft.trim()
                  ? `${activeDraft.trimEnd()}\n\n${prompt}`
                  : prompt,
              })
              document.getElementById("agent-composer-input")?.focus()
            }}
          />

          <Button
            type="button"
            variant="outline"
            size="icon-sm"
            className={cn(
              "bg-card/90 hover:bg-surface-hover absolute right-4 bottom-4 z-10 rounded-full shadow-md backdrop-blur-sm",
              wb.inspectorOpen &&
                wb.inspectorDiagnoseOpen &&
                "bg-surface-active text-foreground",
            )}
            aria-expanded={wb.inspectorOpen && wb.inspectorDiagnoseOpen}
            aria-controls={
              wb.inspectorOpen ? "workspace-diagnostics" : undefined
            }
            aria-label="Session diagnostics"
            title="Session diagnostics (/diagnose)"
            onClick={toggleSessionDiagnostics}
          >
            <HugeiconsIcon
              icon={ActivityIcon}
              strokeWidth={2}
              className="size-4"
              aria-hidden="true"
            />
          </Button>
        </div>

        {activeShellRuns.length > 0 && (
          <div className="mx-auto w-full max-w-[var(--thread-max)] space-y-1.5 px-3 pb-1 sm:px-5">
            {activeShellRuns.slice(-2).map((run) => (
              <div
                key={run.id}
                className="border-border bg-surface-subtle/90 text-2xs rounded-xl border p-3 font-mono shadow-2xs"
              >
                <div className="flex items-center gap-2">
                  <HugeiconsIcon
                    icon={TerminalIcon}
                    strokeWidth={2}
                    className="text-warning size-3"
                    aria-hidden="true"
                  />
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
                    className="ml-auto"
                  >
                    {run.running ? "running" : run.error ? "error" : "done"}
                  </StatusBadge>
                </div>
                {run.output && (
                  <pre className="text-muted-foreground mt-1 max-h-24 overflow-auto whitespace-pre-wrap">
                    {run.output}
                  </pre>
                )}
                {run.error && (
                  <p className="text-destructive mt-1">{run.error}</p>
                )}
              </div>
            ))}
          </div>
        )}

        <Composer
          session={activeSession}
          hostInfo={agent.hostInfo}
          workspaceFiles={wb.workspaceFiles}
          workspaceDirs={wb.workspaceDirs}
          draft={activeDraft}
          attachments={activeAttachments}
          queue={activeQueue}
          promptHistory={wb.promptHistory}
          isSubmitting={Boolean(activePendingSubmit)}
          onDraftChange={(next) => {
            if (activeSessionId)
              dispatchWb({
                type: "setDraft",
                sessionId: activeSessionId,
                text: next,
              })
          }}
          onAddAttachment={(attachment) => {
            if (activeSessionId)
              dispatchWb({
                type: "addAttachment",
                sessionId: activeSessionId,
                attachment,
              })
          }}
          onRemoveAttachment={(attachment) => {
            if (activeSessionId)
              dispatchWb({
                type: "removeAttachment",
                sessionId: activeSessionId,
                attachment,
              })
          }}
          onSubmit={(text) => {
            if (activeSessionId)
              void submitComposerText(activeSessionId, text, activeAttachments)
          }}
          onSteer={(text, queueId) => {
            if (activeSessionId)
              void steerQueuedOrDraft(
                activeSessionId,
                text,
                queueId,
                queueId ? [] : activeAttachments,
              )
          }}
          onStop={() => {
            if (activeSessionId) void cancelSession(activeSessionId)
          }}
          onOpenModelPicker={() =>
            dispatchWb({ type: "openModal", modal: { kind: "modelPicker" } })
          }
          onOpenProvider={() =>
            dispatchWb({
              type: "openModal",
              modal: {
                kind: "providers",
                providerId: activeSession?.provider || undefined,
              },
            })
          }
          onChangeTemperature={(temperature) => {
            if (activeSessionId)
              void updateSessionSampling(activeSessionId, { temperature })
          }}
          onChangeEffort={(effort) => {
            if (activeSessionId)
              void updateSessionSampling(activeSessionId, { effort })
          }}
          onCycleMode={() => {
            if (activeSessionId) void cycleSessionMode(activeSessionId)
          }}
          onOpenQueueEdit={() =>
            dispatchWb({ type: "openModal", modal: { kind: "queuedEdit" } })
          }
          onRemoveQueued={(id) => {
            if (activeSessionId)
              dispatchWb({
                type: "removeQueuedPrompt",
                sessionId: activeSessionId,
                id,
              })
          }}
        />
      </main>

      <WorkspaceInspector
        open={wb.inspectorOpen}
        changesOpen={wb.inspectorChangesOpen}
        diagnoseOpen={wb.inspectorDiagnoseOpen}
        hostInfo={agent.hostInfo}
        activeTab={activeTab}
        sessionId={activeSessionId}
        fileChanges={agent.fileChanges}
        onToggleSection={(section) =>
          dispatchWb({ type: "toggleInspectorSection", section })
        }
        onRefreshChanges={() => void refreshHistoryAndFiles()}
        onToggleStage={(path, stage) => {
          void stageWorkspaceFile(path, stage).then((changes) =>
            dispatchAgent({ type: "updateFileChanges", changes }),
          )
        }}
        onOpenDiff={(path, status) =>
          dispatchWb({
            type: "openModal",
            modal: { kind: "diff", path, status },
          })
        }
        onOpenMcp={() =>
          dispatchWb({ type: "openModal", modal: { kind: "mcpServers" } })
        }
        onOpenControlPanel={(tab) =>
          dispatchWb({
            type: "openModal",
            modal: { kind: "controlPanel", tab },
          })
        }
        onCloseInspector={() =>
          dispatchWb({ type: "toggleInspector", open: false })
        }
      />

      {activeSessionId && pendingApproval && (
        <ApprovalDialog
          sessionId={activeSessionId}
          approval={pendingApproval}
          queueLength={activeTab?.pendingApprovals.length ?? 1}
        />
      )}

      {activeSessionId && pendingQuestion && (
        <QuestionDialog
          sessionId={activeSessionId}
          question={pendingQuestion}
        />
      )}

      <CommandPalette
        open={wb.activeModal?.kind === "commandPalette"}
        sessionId={activeSessionId}
        sessions={agent.sessions}
        onClose={() => dispatchWb({ type: "closeModal" })}
        onPrefillComposer={(text) => {
          if (activeSessionId)
            dispatchWb({ type: "setDraft", sessionId: activeSessionId, text })
        }}
      />

      <ModelPickerDialog
        open={wb.activeModal?.kind === "modelPicker"}
        session={activeSession}
        availableEfforts={agent.hostInfo?.settings.context.effortLevels}
        onClose={() => dispatchWb({ type: "closeModal" })}
        onOpenProviders={(providerId) =>
          dispatchWb({
            type: "openModal",
            modal: { kind: "providers", providerId },
          })
        }
      />

      {wb.activeModal?.kind === "providers" && (
        <ProviderDialog
          key={wb.activeModal.providerId}
          open
          initialProviderId={wb.activeModal.providerId}
          onClose={() => dispatchWb({ type: "closeModal" })}
        />
      )}

      <McpServersDialog
        open={wb.activeModal?.kind === "mcpServers"}
        servers={agent.hostInfo?.mcpServers ?? []}
        onClose={() => dispatchWb({ type: "closeModal" })}
      />

      <DiffDialog
        open={wb.activeModal?.kind === "diff"}
        initialPath={
          wb.activeModal?.kind === "diff" ? wb.activeModal.path : undefined
        }
        initialStatus={
          wb.activeModal?.kind === "diff" ? wb.activeModal.status : undefined
        }
        fileChanges={agent.fileChanges}
        onCopy={handleCopy}
        onClose={() => dispatchWb({ type: "closeModal" })}
      />

      <SearchDialog
        open={wb.activeModal?.kind === "search"}
        initialQuery={
          wb.activeModal?.kind === "search"
            ? wb.activeModal.initialQuery
            : undefined
        }
        onInsertMention={(token) => {
          if (!activeSessionId) return
          const sep =
            activeDraft.length > 0 && !/\s$/.test(activeDraft) ? " " : ""
          dispatchWb({
            type: "setDraft",
            sessionId: activeSessionId,
            text: `${activeDraft}${sep}${token} `,
          })
        }}
        onClose={() => dispatchWb({ type: "closeModal" })}
      />

      <ControlPanelDialog
        open={wb.activeModal?.kind === "controlPanel"}
        sessionId={activeSessionId}
        initialTab={
          wb.activeModal?.kind === "controlPanel"
            ? wb.activeModal.tab
            : "context"
        }
        context={activeTab?.context ?? null}
        loopState={activeTab?.loopState ?? null}
        onClose={() => dispatchWb({ type: "closeModal" })}
      />

      {activeSessionId && (
        <>
          <RewindDialog
            open={wb.activeModal?.kind === "rewind"}
            sessionId={activeSessionId}
            entries={activeTab?.entries ?? []}
            initialTurnId={
              wb.activeModal?.kind === "rewind"
                ? wb.activeModal.turnId
                : undefined
            }
            onClose={() => dispatchWb({ type: "closeModal" })}
          />
          <TerminalDialog
            open={wb.activeModal?.kind === "terminal"}
            sessionId={activeSessionId}
            runs={activeShellRuns}
            readOnly={Boolean(activeSession?.transient)}
            onClose={() => dispatchWb({ type: "closeModal" })}
          />
          <QueuedEditDialog
            open={wb.activeModal?.kind === "queuedEdit"}
            sessionId={activeSessionId}
            queue={activeQueue}
            onUpdate={(id, text) =>
              dispatchWb({
                type: "updateQueuedPrompt",
                sessionId: activeSessionId,
                id,
                text,
              })
            }
            onRemove={(id) =>
              dispatchWb({
                type: "removeQueuedPrompt",
                sessionId: activeSessionId,
                id,
              })
            }
            onClear={() =>
              dispatchWb({
                type: "clearQueuedPrompts",
                sessionId: activeSessionId,
              })
            }
            onClose={() => dispatchWb({ type: "closeModal" })}
          />
        </>
      )}

      <RunsDialog
        open={wb.activeModal?.kind === "runs"}
        session={activeSession}
        entries={activeTab?.entries ?? []}
        onSelectSubagent={(subagentId) =>
          dispatchWb({
            type: "openModal",
            modal: { kind: "subagentOverlay", subagentId },
          })
        }
        onClose={() => dispatchWb({ type: "closeModal" })}
      />

      <SubagentOverlay
        open={wb.activeModal?.kind === "subagentOverlay"}
        entry={subagentEntry}
        onClose={() => dispatchWb({ type: "closeModal" })}
      />

      <SessionPickerDialog
        open={wb.activeModal?.kind === "sessionPicker"}
        history={wb.sessionsHistory}
        openSessionIds={visibleTabIds}
        onClose={() => dispatchWb({ type: "closeModal" })}
      />
    </div>
  )
}
