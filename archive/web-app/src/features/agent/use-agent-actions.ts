import type {
  ApprovalModeDto,
  PromptAttachmentDto,
  RewindScopeDto,
  SetSamplingRequest,
} from "@/protocol/generated"

import { toast } from "sonner"

import { saveBrowserTheme } from "@/app/theme-apply.ts"
import { clearSessionScrollPosition } from "@/components/transcript-scroll.tsx"
import {
  collectPromptAttachments,
  preparePromptSubmission,
} from "@/lib/mentions.ts"
import {
  BROWSER_THEME_OPTIONS,
  type BrowserTheme,
  browserThemeFromKey,
} from "@/lib/theme.ts"
import { useAgentStore } from "@/state/agent-store.ts"
import {
  resolveSlashCommand,
  type SlashCommandIntent,
} from "@/state/slash-commands.ts"
import { PENDING_SESSION_KEY } from "@/state/workbench-reducer.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"
import * as api from "@/transport/agent-api.ts"
import { HttpApiError } from "@/transport/http.ts"

const MODE_ORDER: ReadonlyArray<ApprovalModeDto> = ["ask", "auto", "plan"]

const TEMPERATURE_STEPS: ReadonlyArray<number> = [0, 0.2, 0.5, 0.7, 0.9, 1.2]

function nextTemperature(current: number | null): number {
  if (current == null) return TEMPERATURE_STEPS[0]
  return (
    TEMPERATURE_STEPS.find((step) => step > current + 0.001) ??
    TEMPERATURE_STEPS[0]
  )
}

function isAlreadyOpenError(err: unknown): boolean {
  return err instanceof HttpApiError && err.code === "conflictStale"
}

function reportError(err: unknown, fallback: string) {
  const msg = err instanceof Error ? err.message : fallback
  useAgentStore.getState().dispatch({ type: "setError", message: msg })
  useWorkbenchStore.getState()
  return msg
}

export async function refreshHistoryAndFiles(): Promise<void> {
  const wbDispatch = useWorkbenchStore.getState().dispatch
  const agentDispatch = useAgentStore.getState().dispatch
  await Promise.allSettled([
    api
      .fetchSessionsHistory()
      .then((res) =>
        wbDispatch({ type: "setSessionsHistory", sessions: res.sessions }),
      ),
    api.fetchWorkspaceFiles().then((res) =>
      wbDispatch({
        type: "setWorkspaceFiles",
        files: res.files,
        dirs: res.dirs ?? [],
      }),
    ),
    api
      .fetchWorkspaceChanges()
      .then((changes) => agentDispatch({ type: "updateFileChanges", changes })),
  ])
}

export function selectBrowserTheme(theme: BrowserTheme): void {
  saveBrowserTheme(theme)
  useWorkbenchStore.getState().dispatch({ type: "setBrowserTheme", theme })
  useAgentStore
    .getState()
    .dispatch({ type: "setStatusNotice", message: `Theme: ${theme}` })
}

export async function createAndSelectSession(cwd?: string): Promise<void> {
  try {
    const res = await api.createSession(cwd ? { cwd } : {})
    useAgentStore
      .getState()
      .dispatch({ type: "unhideSessionTab", sessionId: res.session.id })
    useAgentStore
      .getState()
      .dispatch({ type: "selectSession", sessionId: res.session.id })
    await refreshHistoryAndFiles()
  } catch (err) {
    reportError(err, "Failed to create session")
  }
}

export function requestNewSession(): void {
  useWorkbenchStore.getState().dispatch({
    type: "openModal",
    modal: { kind: "workspacePicker", purpose: "newSession" },
  })
}

export function requestSwitchWorkspace(): void {
  useWorkbenchStore.getState().dispatch({
    type: "openModal",
    modal: { kind: "workspacePicker", purpose: "switchSession" },
  })
}

export async function openAndSelectSession(sessionId: string): Promise<void> {
  const state = useAgentStore.getState()
  const alreadyOpen = state.agent.sessions.some(
    (session) => session.id === sessionId,
  )

  if (alreadyOpen) {
    state.dispatch({ type: "selectSession", sessionId })
    await api.activateSession(sessionId).catch(() => {})
    return
  }

  try {
    await api.openSession(sessionId)
  } catch (err) {
    if (isAlreadyOpenError(err)) {
      reportError(
        new Error(
          "This session is open in another process. Close it there, then try again.",
        ),
        "Failed to open session",
      )
      return
    }
    reportError(err, "Failed to open session")
    return
  }

  useAgentStore.getState().dispatch({ type: "unhideSessionTab", sessionId })
  useAgentStore.getState().dispatch({ type: "selectSession", sessionId })
  await api.activateSession(sessionId).catch(() => {})
}

export async function revealWorkspace(): Promise<void> {
  try {
    await api.revealWorkspace()
  } catch (err) {
    reportError(err, "Failed to open the workspace folder")
  }
}

export async function closeSessionTab(sessionId: string): Promise<void> {
  const { agent, dispatch } = useAgentStore.getState()
  dispatch({ type: "hideSessionTab", sessionId })
  if (!agent.sessions.find((session) => session.id === sessionId)?.transient)
    return

  try {
    clearSessionScrollPosition(sessionId)
    await api.closeSession(sessionId)
  } catch (err) {
    dispatch({ type: "unhideSessionTab", sessionId })
    reportError(err, "Failed to close session")
  }
}

export async function deletePersistedSession(sessionId: string): Promise<void> {
  try {
    await api.deleteSession(sessionId)
    clearSessionScrollPosition(sessionId)
    useAgentStore.getState().dispatch({ type: "hideSessionTab", sessionId })
    await refreshHistoryAndFiles()
  } catch (err) {
    reportError(err, "Failed to delete session")
  }
}

export async function switchSessionWorkspace(
  sessionId: string,
  path: string,
): Promise<void> {
  try {
    await api.switchWorkspace(sessionId, path)
    await refreshHistoryAndFiles()
  } catch (err) {
    reportError(err, "Failed to switch workspace")
  }
}

export async function forkActiveSession(
  sessionId: string,
  turnId?: string,
): Promise<void> {
  try {
    const res = await api.forkSession(sessionId, turnId ?? null)
    useAgentStore
      .getState()
      .dispatch({ type: "unhideSessionTab", sessionId: res.session.id })
    useAgentStore
      .getState()
      .dispatch({ type: "selectSession", sessionId: res.session.id })
  } catch (err) {
    reportError(err, "Failed to fork session")
  }
}

export async function openBtwSession(
  sessionId: string,
  text?: string,
): Promise<void> {
  try {
    const res = await api.btwSession(sessionId, text ?? null)
    useAgentStore
      .getState()
      .dispatch({ type: "unhideSessionTab", sessionId: res.session.id })
    useAgentStore
      .getState()
      .dispatch({ type: "selectSession", sessionId: res.session.id })
  } catch (err) {
    reportError(err, "Failed to open side session")
  }
}

export async function cycleSessionMode(sessionId: string): Promise<void> {
  const session = useAgentStore
    .getState()
    .agent.sessions.find((s) => s.id === sessionId)
  const current = session?.approvalMode ?? "ask"
  const idx = MODE_ORDER.indexOf(current)
  const nextMode = MODE_ORDER[(idx + 1) % MODE_ORDER.length]
  try {
    await api.setMode(sessionId, { mode: nextMode })
    useAgentStore
      .getState()
      .dispatch({ type: "setStatusNotice", message: `Mode: ${nextMode}` })
  } catch (err) {
    reportError(err, "Failed to update approval mode")
  }
}

export async function updateSessionSampling(
  sessionId: string,
  body: SetSamplingRequest,
): Promise<void> {
  try {
    const res = await api.setSampling(sessionId, body)
    if (res?.session) {
      useAgentStore.getState().dispatch({
        type: "applyViewEvent",
        event: { type: "sessionUpdated", data: { session: res.session } },
      })
    }
  } catch (err) {
    reportError(err, "Failed to update sampling settings")
  }
}

export async function openInEditor(
  command: string,
): Promise<{ ok: true } | { ok: false; message: string }> {
  try {
    const res = await api.runHostAction(command)
    if (res.text) {
      useAgentStore
        .getState()
        .dispatch({ type: "setStatusNotice", message: res.text })
    }
    return { ok: true }
  } catch (err) {
    return {
      ok: false,
      message: err instanceof Error ? err.message : "Could not open the editor",
    }
  }
}

export async function executeHostCommand(
  command: string,
): Promise<string | null> {
  try {
    const res = await api.runHostAction(command)
    if (res.mcpServers) {
      useAgentStore
        .getState()
        .dispatch({ type: "updateMcpServers", servers: res.mcpServers })
    }
    if (res.text) {
      useAgentStore
        .getState()
        .dispatch({ type: "setStatusNotice", message: res.text })
    }
    return res.text
  } catch (err) {
    reportError(err, "Host action failed")
    return null
  }
}

export async function runSessionShellCommand(
  sessionId: string,
  command: string,
): Promise<void> {
  const summary = useAgentStore
    .getState()
    .agent.sessions.find((s) => s.id === sessionId)
  if (summary?.transient) {
    useAgentStore.getState().dispatch({
      type: "setError",
      message: "btw sessions are read-only; shell commands are disabled.",
    })
    return
  }

  const runId = `sh-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`
  const wbDispatch = useWorkbenchStore.getState().dispatch
  wbDispatch({
    type: "startShellRun",
    sessionId,
    run: {
      id: runId,
      command,
      output: null,
      error: null,
      running: true,
      startedAtMs: Date.now(),
    },
  })

  try {
    const res = await api.runShell(sessionId, command, runId)
    wbDispatch({
      type: "finishShellRun",
      sessionId,
      runId,
      output: res.output,
      error: null,
    })
  } catch (err) {
    const message = err instanceof Error ? err.message : "Shell command failed"
    wbDispatch({
      type: "finishShellRun",
      sessionId,
      runId,
      output: null,
      error: message,
    })
  }
}

async function applyMentionsAndSend(
  sessionId: string,
  rawText: string,
  steer: boolean,
  explicitAttachments: ReadonlyArray<PromptAttachmentDto> = [],
): Promise<void> {
  const hostInfo = useAgentStore.getState().agent.hostInfo
  const wb = useWorkbenchStore.getState().wb
  const agents = hostInfo?.agents ?? []
  const skills = hostInfo?.skills ?? []
  const prepared = preparePromptSubmission(rawText, agents, skills)
  const attachments = collectPromptAttachments(
    rawText,
    wb.workspaceFiles,
    wb.workspaceDirs,
    explicitAttachments,
  )

  for (const agentName of prepared.agentsToApply) {
    await api.applyAgent(sessionId, agentName)
  }
  for (const skillName of prepared.skillsToApply) {
    await api.applySkill(sessionId, skillName)
  }

  const prompt = prepared.prompt.length > 0 ? prepared.prompt : prepared.display
  const body =
    attachments.length > 0
      ? { prompt, display: prepared.display, attachments }
      : { prompt, display: prepared.display }

  const response = steer
    ? await api.steerPrompt(sessionId, body)
    : await api.submitPrompt(sessionId, body)
  for (const notice of response.attachmentNotices ?? []) {
    toast.warning(notice)
  }
}

export function toggleSessionDiagnostics(): void {
  useWorkbenchStore.getState().dispatch({ type: "toggleDiagnose" })
}

export async function executeSlashIntent(
  sessionId: string | null,
  intent: SlashCommandIntent,
): Promise<void> {
  const agentDispatch = useAgentStore.getState().dispatch
  const wbDispatch = useWorkbenchStore.getState().dispatch

  switch (intent.kind) {
    case "newSession":
      requestNewSession()
      return
    case "switchWorkspace":
      if (intent.path && sessionId) {
        await switchSessionWorkspace(sessionId, intent.path)
      } else {
        requestSwitchWorkspace()
      }
      return
    case "openSessions":
      await refreshHistoryAndFiles()
      wbDispatch({ type: "openModal", modal: { kind: "sessionPicker" } })
      return
    case "closeSession":
      if (sessionId) await closeSessionTab(sessionId)
      return
    case "deleteSession":
      if (sessionId) await deletePersistedSession(sessionId)
      return
    case "forkSession":
      if (sessionId) await forkActiveSession(sessionId, intent.turnId)
      return
    case "btwSession":
      if (sessionId) await openBtwSession(sessionId, intent.text)
      return
    case "cancelSession":
      if (sessionId)
        await api
          .cancelSession(sessionId)
          .catch((e) => reportError(e, "Cancel failed"))
      return
    case "compactSession":
      if (sessionId) {
        await api
          .compactSession(sessionId, intent.focus)
          .catch((e) => reportError(e, "Compact failed"))
      }
      return
    case "resetSession":
      if (sessionId) {
        await api
          .resetSession(sessionId)
          .catch((e) => reportError(e, "Reset failed"))
      }
      return
    case "openRewind":
      wbDispatch({ type: "openModal", modal: { kind: "rewind" } })
      return
    case "setMode":
      if (sessionId) {
        await api
          .setMode(sessionId, { mode: intent.mode })
          .catch((e) => reportError(e, "Mode change failed"))
      }
      return
    case "cycleMode":
      if (sessionId) await cycleSessionMode(sessionId)
      return
    case "openModelPicker":
      wbDispatch({ type: "openModal", modal: { kind: "modelPicker" } })
      return
    case "openProviders":
      wbDispatch({ type: "openModal", modal: { kind: "providers" } })
      return
    case "setEffort":
      if (sessionId) {
        await api
          .setSampling(sessionId, { effort: intent.effort })
          .catch((e) => reportError(e, "Effort update failed"))
      }
      return
    case "setTemperature":
      if (sessionId) {
        await api
          .setSampling(sessionId, { temperature: intent.temperature })
          .catch((e) => reportError(e, "Temperature update failed"))
      }
      return
    case "cycleTemperature": {
      const session = useAgentStore
        .getState()
        .agent.sessions.find((s) => s.id === sessionId)
      const current =
        session?.temperature ??
        useWorkbenchStore.getState().wb.pendingSettings.temperature
      const next = nextTemperature(current)
      if (sessionId) {
        await api
          .setSampling(sessionId, { temperature: next })
          .catch((e) => reportError(e, "Temperature update failed"))
      } else {
        wbDispatch({
          type: "setPendingSettings",
          settings: { temperature: next },
        })
      }
      agentDispatch({
        type: "setStatusNotice",
        message: `Temperature ${next.toFixed(2)}`,
      })
      return
    }
    case "showServiceTier": {
      const tier =
        useAgentStore.getState().agent.hostInfo?.settings.context.serviceTier ??
        "standard"
      agentDispatch({
        type: "setStatusNotice",
        message: `Service tier: ${tier} · use /tier standard|flex`,
      })
      return
    }
    case "setServiceTier": {
      const currentContext =
        useAgentStore.getState().agent.hostInfo?.settings.context ?? {
          effortLevels: [],
        }
      await api
        .updateSettings({
          resetTheme: false,
          context: {
            ...currentContext,
            serviceTier: intent.tier,
          },
        })
        .then(() =>
          agentDispatch({
            type: "setStatusNotice",
            message: `Service tier: ${intent.tier}`,
          }),
        )
        .catch((e) => reportError(e, "Service tier update failed"))
      return
    }
    case "applyAgent":
      if (sessionId) {
        await api
          .applyAgent(sessionId, intent.name)
          .then(() =>
            agentDispatch({
              type: "setStatusNotice",
              message: `Applied agent ${intent.name}`,
            }),
          )
          .catch((e) => reportError(e, "Apply agent failed"))
      }
      return
    case "applySkill":
      if (sessionId) {
        await api
          .applySkill(sessionId, intent.name)
          .then(() =>
            agentDispatch({
              type: "setStatusNotice",
              message: `Applied skill ${intent.name}`,
            }),
          )
          .catch((e) => reportError(e, "Apply skill failed"))
      }
      return
    case "openDiff":
      wbDispatch({
        type: "openModal",
        modal: { kind: "diff", path: intent.path },
      })
      return
    case "openSearch":
      wbDispatch({
        type: "openModal",
        modal: { kind: "search", initialQuery: intent.query },
      })
      return
    case "openMcp":
      wbDispatch({ type: "openModal", modal: { kind: "mcpServers" } })
      return
    case "toggleDiagnose":
      toggleSessionDiagnostics()
      return
    case "openSettings":
      wbDispatch({ type: "openModal", modal: { kind: "settings" } })
      return
    case "setTheme": {
      if (!intent.themeName) {
        wbDispatch({ type: "openModal", modal: { kind: "settings" } })
        return
      }
      const normalized = intent.themeName.trim().toLowerCase()
      const known = BROWSER_THEME_OPTIONS.some(([key]) => key === normalized)
      if (!known) {
        agentDispatch({
          type: "setError",
          message: `Unknown theme '${intent.themeName}'. Use host, system, light, or dark.`,
        })
        return
      }
      selectBrowserTheme(browserThemeFromKey(normalized))
      return
    }
    case "reloadHost":
      await api
        .reloadHost()
        .then(() =>
          agentDispatch({
            type: "setStatusNotice",
            message: "Reloaded host config",
          }),
        )
        .catch((e) => reportError(e, "Reload failed"))
      return
    case "openHelp":
      wbDispatch({ type: "openModal", modal: { kind: "help" } })
      return
    case "openTerminal":
      wbDispatch({ type: "openModal", modal: { kind: "terminal" } })
      return
    case "openRuns":
      wbDispatch({ type: "openModal", modal: { kind: "runs" } })
      return
    case "openVaultReset":
      wbDispatch({ type: "openModal", modal: { kind: "vaultReset" } })
      return
    case "openControlPanel":
      wbDispatch({
        type: "openModal",
        modal: { kind: "controlPanel", tab: intent.tab },
      })
      return
    case "runShell":
      if (sessionId) await runSessionShellCommand(sessionId, intent.command)
      return
    case "runHostAction":
      await executeHostCommand(intent.command)
      return
    case "showUsageError":
      agentDispatch({ type: "setError", message: intent.message })
      return
  }
}

function formatAttachmentSummary(
  attachments: ReadonlyArray<PromptAttachmentDto>,
): string {
  return attachments
    .map((item) => (item.kind === "dir" ? `${item.path}/` : item.path))
    .join(", ")
}

export async function submitComposerText(
  sessionId: string,
  rawText: string,
  explicitAttachments: ReadonlyArray<PromptAttachmentDto> = [],
): Promise<void> {
  const trimmed = rawText.trim()
  if (!trimmed && explicitAttachments.length === 0) return

  const wbState = useWorkbenchStore.getState().wb
  if (wbState.pendingSubmit[sessionId]) return

  const wbDispatch = useWorkbenchStore.getState().dispatch
  if (trimmed) wbDispatch({ type: "pushHistory", entry: trimmed })

  if (
    explicitAttachments.length === 0 &&
    (trimmed.startsWith("/") || trimmed.startsWith("!"))
  ) {
    const intent = resolveSlashCommand(trimmed)
    if (intent) {
      wbDispatch({ type: "clearDraft", sessionId })
      await executeSlashIntent(
        sessionId === PENDING_SESSION_KEY ? null : sessionId,
        intent,
      )
      return
    }
  }

  let targetSessionId = sessionId
  if (sessionId === PENDING_SESSION_KEY) {
    try {
      const res = await api.createSession()
      targetSessionId = res.session.id
      useAgentStore.getState().dispatch({
        type: "applyViewEvent",
        event: { type: "sessionOpened", data: { session: res.session } },
      })
      useAgentStore
        .getState()
        .dispatch({ type: "selectSession", sessionId: targetSessionId })
      wbDispatch({
        type: "setAttachments",
        sessionId: targetSessionId,
        attachments: [...explicitAttachments],
      })
      wbDispatch({ type: "clearAttachments", sessionId: PENDING_SESSION_KEY })
      wbDispatch({ type: "clearDraft", sessionId: PENDING_SESSION_KEY })

      const settings = wbState.pendingSettings
      const applySettings: Promise<unknown>[] = []
      if (settings.provider && settings.model) {
        applySettings.push(
          api.setModel(targetSessionId, {
            provider: settings.provider,
            model: settings.model,
          }),
        )
      }
      if (settings.temperature != null || settings.effort != null) {
        applySettings.push(
          api.setSampling(targetSessionId, {
            temperature: settings.temperature,
            effort: settings.effort,
          }),
        )
      }
      if (settings.approvalMode !== "ask") {
        applySettings.push(
          api.setMode(targetSessionId, { mode: settings.approvalMode }),
        )
      }
      await Promise.allSettled(applySettings)
      wbDispatch({ type: "resetPendingSettings" })
      await refreshHistoryAndFiles()
    } catch (err) {
      reportError(err, "Failed to create session")
      return
    }
  }

  const session = useAgentStore
    .getState()
    .agent.sessions.find((s) => s.id === targetSessionId)
  const isBusy = Boolean(
    session &&
    (session.status === "running" ||
      session.status === "waitingApproval" ||
      session.status === "waitingQuestion"),
  )

  const displayLabel = trimmed || formatAttachmentSummary(explicitAttachments)

  if (isBusy) {
    wbDispatch({
      type: "enqueuePrompt",
      sessionId: targetSessionId,
      item: {
        id: `q-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
        prompt: trimmed,
        display: displayLabel,
        attachments:
          explicitAttachments.length > 0 ? [...explicitAttachments] : undefined,
      },
    })
    wbDispatch({ type: "clearDraft", sessionId: targetSessionId })
    wbDispatch({ type: "clearAttachments", sessionId: targetSessionId })
    return
  }

  wbDispatch({ type: "clearDraft", sessionId: targetSessionId })
  wbDispatch({ type: "clearAttachments", sessionId: targetSessionId })
  wbDispatch({
    type: "setPendingSubmit",
    sessionId: targetSessionId,
    text: displayLabel,
  })
  try {
    await applyMentionsAndSend(
      targetSessionId,
      trimmed,
      false,
      explicitAttachments,
    )
  } catch (err) {
    wbDispatch({ type: "setDraft", sessionId: targetSessionId, text: trimmed })
    if (explicitAttachments.length > 0) {
      wbDispatch({
        type: "setAttachments",
        sessionId: targetSessionId,
        attachments: [...explicitAttachments],
      })
    }
    reportError(err, "Prompt submission failed")
  } finally {
    wbDispatch({
      type: "setPendingSubmit",
      sessionId: targetSessionId,
      text: null,
    })
  }
}

export async function steerQueuedOrDraft(
  sessionId: string,
  text: string,
  queueId?: string,
  explicitAttachments: ReadonlyArray<PromptAttachmentDto> = [],
): Promise<void> {
  const wbState = useWorkbenchStore.getState().wb
  const wbDispatch = useWorkbenchStore.getState().dispatch
  let attachments = explicitAttachments
  if (queueId) {
    const queued = (wbState.pendingQueue[sessionId] ?? []).find(
      (item) => item.id === queueId,
    )
    if (queued?.attachments) attachments = queued.attachments
    wbDispatch({ type: "removeQueuedPrompt", sessionId, id: queueId })
  } else {
    wbDispatch({ type: "clearDraft", sessionId })
    wbDispatch({ type: "clearAttachments", sessionId })
  }
  try {
    await applyMentionsAndSend(sessionId, text, true, attachments)
  } catch (err) {
    reportError(err, "Steer failed")
  }
}

export async function drainNextQueuedPrompt(sessionId: string): Promise<void> {
  const wbState = useWorkbenchStore.getState().wb
  const queue = wbState.pendingQueue[sessionId]
  if (!queue || queue.length === 0) return

  const session = useAgentStore
    .getState()
    .agent.sessions.find((s) => s.id === sessionId)
  if (!session || session.status !== "idle") return

  const next = queue[0]
  const wbDispatch = useWorkbenchStore.getState().dispatch
  wbDispatch({ type: "shiftQueuedPrompt", sessionId })
  wbDispatch({ type: "setPendingSubmit", sessionId, text: next.display })
  try {
    await applyMentionsAndSend(
      sessionId,
      next.prompt,
      false,
      next.attachments ?? [],
    )
  } catch (err) {
    wbDispatch({ type: "enqueuePrompt", sessionId, item: next })
    reportError(err, "Queued prompt failed")
  } finally {
    wbDispatch({ type: "setPendingSubmit", sessionId, text: null })
  }
}

export async function rewindToTurn(
  sessionId: string,
  turnId: string,
  scope: RewindScopeDto,
): Promise<boolean> {
  try {
    const res = await api.rewindSession(sessionId, { turnId, scope })
    if (res.restoredPrompt) {
      useWorkbenchStore.getState().dispatch({
        type: "setDraft",
        sessionId,
        text: res.restoredPrompt,
      })
    }
    return res.accepted
  } catch (err) {
    reportError(err, "Rewind failed")
    return false
  }
}
