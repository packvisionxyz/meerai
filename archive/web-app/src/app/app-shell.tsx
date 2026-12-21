import { Outlet, useLocation, useNavigate } from "@tanstack/react-router"
import { useCallback, useEffect, useMemo, useRef } from "react"

import { DiagnoseOverlay } from "@/components/diagnose-overlay.tsx"
import { SessionDiagnoseStats } from "@/components/session-diagnose-stats.tsx"
import { Toaster } from "@/components/ui/sonner.tsx"
import { TooltipProvider } from "@/components/ui/tooltip.tsx"
import {
  HelpDialog,
  VaultResetDialog,
} from "@/features/agent/modals/session-ops-dialogs.tsx"
import { SettingsDialog } from "@/features/agent/modals/settings-dialog.tsx"
import {
  closeSessionTab,
  cycleSessionMode,
  drainNextQueuedPrompt,
  refreshHistoryAndFiles,
  requestNewSession,
  requestSwitchWorkspace,
  selectBrowserTheme,
} from "@/features/agent/use-agent-actions.ts"
import { basename } from "@/lib/path.ts"
import { useAgentStore } from "@/state/agent-store.ts"
import { countPendingRequests } from "@/state/hub-reducer.ts"
import { useHubStore } from "@/state/hub-store.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"
import { cancelSession, fetchProviders } from "@/transport/agent-api.ts"
import { AgentStreamManager } from "@/transport/sse.ts"
import { initWebCore } from "@/wasm/index.ts"

import type { AppMode } from "./app-mode.ts"

import { createEffectRunner } from "./effect-runner.ts"
import { resolveGlobalShortcut, shouldHandleGlobalShortcut } from "./keymap.ts"
import { StatusBar } from "./status-bar.tsx"
import { applyBrowserTheme, readStoredBrowserTheme } from "./theme-apply.ts"
import { TopBar } from "./top-bar.tsx"

export function AppShell() {
  const navigate = useNavigate()
  const pathname = useLocation({ select: (l) => l.pathname })
  const mode: AppMode = pathname.startsWith("/hub") ? "hub" : "agent"
  const setMode = useCallback(
    (next: AppMode) => {
      void navigate({ to: next === "hub" ? "/hub" : "/" })
    },
    [navigate],
  )
  const toggleMode = useCallback(() => {
    setMode(mode === "agent" ? "hub" : "agent")
  }, [mode, setMode])
  const agent = useAgentStore((s) => s.agent)
  const dispatchAgent = useAgentStore((s) => s.dispatch)
  const dispatchBatch = useAgentStore((s) => s.dispatchBatch)
  const setEffectHandler = useAgentStore((s) => s.setEffectHandler)

  const wb = useWorkbenchStore((s) => s.wb)
  const dispatchWb = useWorkbenchStore((s) => s.dispatch)

  const hub = useHubStore((s) => s.hub)
  const dispatchHub = useHubStore((s) => s.dispatch)

  const streamRef = useRef<AgentStreamManager | null>(null)
  const activeTab = agent.activeSessionId
    ? (agent.sessionTabs[agent.activeSessionId] ?? null)
    : null
  const visibleTabIds = useMemo(
    () => agent.tabOrder.filter((id) => !agent.hiddenSessionIds[id]),
    [agent.tabOrder, agent.hiddenSessionIds],
  )

  useEffect(() => {
    const initialTheme = readStoredBrowserTheme()
    dispatchWb({ type: "setBrowserTheme", theme: initialTheme })
  }, [dispatchWb])

  useEffect(() => {
    applyBrowserTheme(wb.browserTheme, agent.hostInfo?.settings.theme)
  }, [wb.browserTheme, agent.hostInfo?.settings.theme])

  useEffect(() => {
    void initWebCore()
    const runner = createEffectRunner(
      () => streamRef.current,
      (sid) => {
        void drainNextQueuedPrompt(sid)
      },
    )
    setEffectHandler(runner)

    const stream = new AgentStreamManager({
      dispatch: dispatchAgent,
      dispatchBatch,
      getLastEventId: () => useAgentStore.getState().agent.lastEventId,
      getConnection: () => useAgentStore.getState().agent.connection,
    })
    streamRef.current = stream
    void stream.start()
    void refreshHistoryAndFiles()
    void fetchProviders()
      .then((data) => dispatchWb({ type: "setProvidersData", data }))
      .catch(() => {})

    return () => {
      setEffectHandler(null)
      stream.stop()
      streamRef.current = null
    }
  }, [dispatchAgent, dispatchBatch, setEffectHandler])

  useEffect(() => {
    const onKeyDown = (e: globalThis.KeyboardEvent) => {
      const target = e.target as HTMLElement | null
      const hasApprovalOrQuestion = Boolean(
        activeTab &&
        (activeTab.pendingApprovals.length > 0 ||
          activeTab.pendingQuestions.length > 0),
      )

      const intent = resolveGlobalShortcut(
        {
          key: e.key,
          code: e.code,
          altKey: e.altKey,
          ctrlKey: e.ctrlKey,
          metaKey: e.metaKey,
          shiftKey: e.shiftKey,
          isComposing: e.isComposing,
          targetTagName: target?.tagName ?? null,
          targetIsContentEditable: Boolean(target?.isContentEditable),
        },
        wb.activeModal !== null,
      )
      if (!intent) return
      if (!shouldHandleGlobalShortcut(intent, hasApprovalOrQuestion)) return
      e.preventDefault()

      switch (intent.kind) {
        case "closeModal":
          dispatchWb({ type: "closeModal" })
          break
        case "openCommandPalette":
          dispatchWb({ type: "openModal", modal: { kind: "commandPalette" } })
          break
        case "toggleModeSwitch":
          toggleMode()
          break
        case "prevSession":
        case "nextSession": {
          if (mode === "hub") {
            if (hub.activeTab !== "chat" || !hub.activeChatAgentId) break
            const threads = hub.threadsByAgent[hub.activeChatAgentId] ?? []
            if (threads.length === 0) break
            const currentIdx = hub.activeChatSessionId
              ? threads.findIndex(
                  (t) => t.session_id === hub.activeChatSessionId,
                )
              : -1
            const base = currentIdx === -1 ? 0 : currentIdx
            const delta = intent.kind === "nextSession" ? 1 : -1
            const next =
              threads[(base + delta + threads.length) % threads.length]
            if (next) {
              dispatchHub({
                type: "openChatSession",
                sessionId: next.session_id,
                agentId: hub.activeChatAgentId,
              })
            }
            break
          }
          if (visibleTabIds.length === 0) break
          const idx = agent.activeSessionId
            ? visibleTabIds.indexOf(agent.activeSessionId)
            : 0
          const delta = intent.kind === "nextSession" ? 1 : -1
          const next =
            visibleTabIds[
              (idx + delta + visibleTabIds.length) % visibleTabIds.length
            ]
          if (next) dispatchAgent({ type: "selectSession", sessionId: next })
          break
        }
        case "moveTabLeft":
        case "moveTabRight": {
          if (!agent.activeSessionId || visibleTabIds.length < 2) break
          const idx = visibleTabIds.indexOf(agent.activeSessionId)
          const targetIdx =
            intent.kind === "moveTabLeft"
              ? Math.max(0, idx - 1)
              : Math.min(visibleTabIds.length - 1, idx + 1)
          const toId = visibleTabIds[targetIdx]
          if (toId) {
            dispatchAgent({
              type: "reorderTabs",
              fromId: agent.activeSessionId,
              toId,
            })
          }
          break
        }
        case "selectTabIndex": {
          if (mode === "hub") {
            if (hub.activeTab !== "chat" || !hub.activeChatAgentId) break
            const threads = hub.threadsByAgent[hub.activeChatAgentId] ?? []
            const targetThread = threads[intent.index]
            if (targetThread) {
              dispatchHub({
                type: "openChatSession",
                sessionId: targetThread.session_id,
                agentId: hub.activeChatAgentId,
              })
            }
            break
          }
          const targetId = visibleTabIds[intent.index]
          if (targetId)
            dispatchAgent({ type: "selectSession", sessionId: targetId })
          break
        }
        case "closeActiveTab":
          if (agent.activeSessionId) void closeSessionTab(agent.activeSessionId)
          break
        case "toggleSessionsRail":
          if (mode === "hub") {
            dispatchHub({ type: "toggleRail" })
          } else {
            dispatchWb({ type: "toggleSessionsRail" })
          }
          break
        case "openModelPicker":
          dispatchWb({ type: "openModal", modal: { kind: "modelPicker" } })
          break
        case "cycleMode":
          if (agent.activeSessionId)
            void cycleSessionMode(agent.activeSessionId)
          break
        case "openControlPanel":
          dispatchWb({
            type: "openModal",
            modal: { kind: "controlPanel", tab: "context" },
          })
          break
        case "openDiff":
          dispatchWb({ type: "openModal", modal: { kind: "diff" } })
          break
        case "openSearch":
          dispatchWb({ type: "openModal", modal: { kind: "search" } })
          break
        case "toggleInspector":
          if (mode === "hub") {
            dispatchHub({ type: "toggleInspector" })
          } else {
            dispatchWb({ type: "toggleInspector" })
          }
          break
        case "openSettings":
          dispatchWb({ type: "openModal", modal: { kind: "settings" } })
          break
        case "cancelRun":
          if (agent.activeSessionId) void cancelSession(agent.activeSessionId)
          break
        case "openHelp":
          dispatchWb({ type: "openModal", modal: { kind: "help" } })
          break
      }
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [
    mode,
    agent.activeSessionId,
    activeTab,
    visibleTabIds,
    hub.activeTab,
    hub.activeChatAgentId,
    hub.activeChatSessionId,
    hub.threadsByAgent,
    wb.activeModal,
    dispatchAgent,
    dispatchWb,
    dispatchHub,
    toggleMode,
  ])

  const workspaceName = agent.hostInfo?.workspaceRoot
    ? basename(agent.hostInfo.workspaceRoot)
    : ""
  const activeQueueLen = agent.activeSessionId
    ? (wb.pendingQueue[agent.activeSessionId]?.length ?? 0)
    : 0
  const selectedHubWs =
    hub.workspaces.find((w) => w.workspace === hub.selectedWorkspace)
      ?.workspace ??
    hub.workspaces[0]?.workspace ??
    null
  const hubRequestCount = countPendingRequests(hub, selectedHubWs)
  const activeAgentSession =
    mode === "agent"
      ? (agent.sessions.find(
          (session) => session.id === agent.activeSessionId,
        ) ?? null)
      : null
  const hubSessionId = hub.activeChatSessionId ?? hub.inspectedSessionId
  const hubView = hubSessionId
    ? (hub.sessionViews[hubSessionId] ?? null)
    : null
  const hubRun = hubSessionId
    ? (hub.runs.find((r) => r.session_id === hubSessionId) ?? null)
    : null
  const hubAgentId = hubRun?.agent_id ?? hub.activeChatAgentId
  const hubAgent = hubAgentId
    ? (hub.agents.find((a) => a.id === hubAgentId) ?? null)
    : null
  const diagnoseOpen = mode === "hub" ? hub.diagnoseOpen : wb.diagnoseOpen

  return (
    <TooltipProvider delay={300}>
      <div className="bg-background text-foreground flex h-dvh w-screen flex-col overflow-hidden">
        <a
          href="#main-content"
          className="bg-panel text-foreground border-hairline sr-only rounded-xl border px-3 py-2 text-xs focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50"
        >
          Skip to main content
        </a>
        <TopBar
          mode={mode}
          onSwitchMode={setMode}
          sessions={agent.sessions}
          visibleTabIds={visibleTabIds}
          activeSessionId={agent.activeSessionId}
          sessionTabs={agent.sessionTabs}
          sessionsRailOpen={wb.sessionsRailOpen}
          inspectorOpen={wb.inspectorOpen}
          hubRailOpen={hub.railOpen}
          hubRequestsPanelOpen={hub.inspectorOpen}
          hubRequestCount={hubRequestCount}
          browserTheme={wb.browserTheme}
          workspaceName={workspaceName}
          onToggleSessionsRail={() =>
            dispatchWb({ type: "toggleSessionsRail" })
          }
          onToggleInspector={() => dispatchWb({ type: "toggleInspector" })}
          onToggleHubRail={() => dispatchHub({ type: "toggleRail" })}
          onToggleHubRequestsPanel={() =>
            dispatchHub({ type: "toggleInspector" })
          }
          onSelectSession={(id) =>
            dispatchAgent({ type: "selectSession", sessionId: id })
          }
          onCloseTab={(id) => void closeSessionTab(id)}
          onNewSession={requestNewSession}
          onOpenCommandPalette={() =>
            dispatchWb({ type: "openModal", modal: { kind: "commandPalette" } })
          }
          onOpenSettings={() =>
            dispatchWb({ type: "openModal", modal: { kind: "settings" } })
          }
          onSelectTheme={selectBrowserTheme}
        />

        <Outlet />

        <StatusBar
          connection={mode === "hub" ? hub.connection : agent.connection}
          activeSession={activeAgentSession}
          activeTab={mode === "agent" ? activeTab : null}
          mcpServers={
            mode === "agent" ? (agent.hostInfo?.mcpServers ?? []) : []
          }
          queuedCount={mode === "agent" ? activeQueueLen : 0}
          gitBranch={mode === "agent" ? agent.hostInfo?.gitBranch : null}
          workspacePath={
            mode === "hub"
              ? selectedHubWs
              : (activeAgentSession?.cwd ??
                agent.hostInfo?.workspaceRoot ??
                null)
          }
          showMcp={mode === "agent"}
          diagnoseOpen={diagnoseOpen}
          statusNotice={mode === "agent" ? agent.statusNotice : null}
          onOpenModelPicker={() =>
            dispatchWb({ type: "openModal", modal: { kind: "modelPicker" } })
          }
          onCycleMode={() => {
            if (agent.activeSessionId)
              void cycleSessionMode(agent.activeSessionId)
          }}
          onOpenControlPanel={() =>
            dispatchWb({
              type: "openModal",
              modal: { kind: "controlPanel", tab: "context" },
            })
          }
          onOpenMcpServers={() =>
            dispatchWb({ type: "openModal", modal: { kind: "mcpServers" } })
          }
          onOpenQueue={() =>
            dispatchWb({ type: "openModal", modal: { kind: "queuedEdit" } })
          }
          onToggleDiagnose={() => {
            if (mode === "hub") {
              dispatchHub({ type: "toggleDiagnose" })
            } else {
              dispatchWb({ type: "toggleDiagnose" })
            }
          }}
          onOpenHelp={() =>
            dispatchWb({ type: "openModal", modal: { kind: "help" } })
          }
          onSwitchWorkspace={
            mode === "agent" && agent.activeSessionId
              ? requestSwitchWorkspace
              : undefined
          }
        />

        {mode === "hub" ? (
          <DiagnoseOverlay
            open={hub.diagnoseOpen}
            subtitle={hubAgent?.name ?? null}
            onClose={() => dispatchHub({ type: "toggleDiagnose", open: false })}
          >
            {hubSessionId ? (
              <SessionDiagnoseStats
                compact
                usage={hubView?.usage}
                context={hubView?.context}
                loopState={hubView?.loopState}
                metrics={hubView?.metrics}
                isRunning={hubView?.status === "running"}
              />
            ) : (
              <p className="text-faint text-2xs py-0.5">
                Select or start a thread to inspect diagnostics.
              </p>
            )}
            {hubAgent && (
              <div className="flex items-baseline justify-between gap-3 py-0.5">
                <span className="text-muted-foreground text-2xs">Agent</span>
                <span className="text-foreground text-2xs truncate font-mono tabular-nums">
                  {hubAgent.name}
                </span>
              </div>
            )}
            {hubRun && (
              <div className="flex items-baseline justify-between gap-3 py-0.5">
                <span className="text-muted-foreground text-2xs">Run</span>
                <span className="text-foreground text-2xs truncate font-mono tabular-nums">
                  {hubRun.state}
                </span>
              </div>
            )}
          </DiagnoseOverlay>
        ) : (
          <DiagnoseOverlay
            open={wb.diagnoseOpen}
            onClose={() => dispatchWb({ type: "toggleDiagnose", open: false })}
          >
            <SessionDiagnoseStats
              usage={activeTab?.usage}
              context={activeTab?.context}
              loopState={activeTab?.loopState}
              metrics={activeTab?.metrics}
              activity={activeTab?.turnActivity}
              isRunning={activeAgentSession?.status === "running"}
              footer={
                <button
                  type="button"
                  onClick={() => {
                    dispatchWb({ type: "toggleDiagnose", open: false })
                    dispatchWb({
                      type: "openModal",
                      modal: { kind: "controlPanel", tab: "context" },
                    })
                  }}
                  className="text-muted-foreground hover:text-foreground text-2xs mt-1 inline-flex items-center gap-1 underline-offset-2 hover:underline"
                >
                  Context details
                </button>
              }
            />
          </DiagnoseOverlay>
        )}

        <SettingsDialog
          open={wb.activeModal?.kind === "settings"}
          mode={mode}
          hostInfo={agent.hostInfo}
          browserTheme={wb.browserTheme}
          onSelectTheme={selectBrowserTheme}
          onOpenVaultReset={() =>
            dispatchWb({ type: "openModal", modal: { kind: "vaultReset" } })
          }
          onOpenHubVault={() => {
            dispatchWb({ type: "closeModal" })
            dispatchHub({ type: "openModal", modal: { kind: "providers" } })
          }}
          onClose={() => dispatchWb({ type: "closeModal" })}
        />

        <VaultResetDialog
          open={wb.activeModal?.kind === "vaultReset"}
          onClose={() => dispatchWb({ type: "closeModal" })}
        />

        <HelpDialog
          open={wb.activeModal?.kind === "help"}
          onClose={() => dispatchWb({ type: "closeModal" })}
        />

        <Toaster position="bottom-right" />
      </div>
    </TooltipProvider>
  )
}
