import type { BrowserTheme } from "@/lib/theme.ts"
import type {
  ApprovalModeDto,
  ChatGptLoginStartResponse,
  ChatGptLoginStateDto,
  EffortDto,
  PromptAttachmentDto,
  ProvidersResponse,
  StoredSessionDto,
} from "@/protocol/generated"

export const PENDING_SESSION_KEY = "__pending__"

export interface PendingSessionSettings {
  provider: string | null
  model: string | null
  temperature: number | null
  effort: EffortDto | null
  approvalMode: ApprovalModeDto
}

export const DEFAULT_PENDING_SETTINGS: PendingSessionSettings = {
  provider: null,
  model: null,
  temperature: null,
  effort: null,
  approvalMode: "ask",
}

function nonEmpty(value: string | null | undefined): string | null {
  const trimmed = value?.trim()
  return trimmed ? trimmed : null
}

export function pendingSettingsWithModelDefault(
  settings: PendingSessionSettings,
  providersData: ProvidersResponse | null,
): PendingSessionSettings {
  if (!providersData) return settings
  if (settings.provider && settings.model) return settings

  const provider =
    settings.provider ??
    (providersData.models ?? []).find((item) => item.id === settings.model)
      ?.provider ??
    providersData.defaultProvider ??
    null
  if (!provider) return settings

  const model =
    settings.model ??
    nonEmpty(providersData.recentModels?.[provider]?.[0]) ??
    nonEmpty(
      (providersData.providers ?? []).find((item) => item.id === provider)
        ?.defaultModel,
    ) ??
    (providersData.models ?? []).find((item) => item.provider === provider)
      ?.id ??
    null
  if (!model) return settings
  return { ...settings, provider, model }
}

export type ControlPanelTab =
  | "context"
  | "loop"
  | "memory"
  | "routing"
  | "packs"
  | "subagent"

export type AgentModal =
  | { kind: "commandPalette" }
  | { kind: "modelPicker" }
  | { kind: "providers"; providerId?: string }
  | { kind: "settings" }
  | { kind: "mcpServers" }
  | { kind: "diff"; path?: string; status?: string }
  | { kind: "search"; initialQuery?: string }
  | { kind: "controlPanel"; tab: ControlPanelTab }
  | { kind: "rewind"; turnId?: string }
  | { kind: "terminal" }
  | { kind: "runs" }
  | { kind: "subagentOverlay"; subagentId: string }
  | { kind: "queuedEdit" }
  | { kind: "vaultReset" }
  | { kind: "help" }
  | { kind: "sessionPicker" }
  | { kind: "workspacePicker"; purpose: "newSession" | "switchSession" }

export interface QueuedPrompt {
  id: string
  prompt: string
  display: string
  attachments?: PromptAttachmentDto[]
}

export interface ShellRunEntry {
  id: string
  command: string
  output: string | null
  error: string | null
  running: boolean
  startedAtMs: number
}

export interface WorkbenchState {
  drafts: Record<string, string>
  attachmentsBySession: Record<string, PromptAttachmentDto[]>
  pendingSubmit: Record<string, string | null>
  pendingQueue: Record<string, QueuedPrompt[]>
  promptHistory: string[]
  activeModal: AgentModal | null
  sessionsRailOpen: boolean
  inspectorOpen: boolean
  diagnoseOpen: boolean
  inspectorChangesOpen: boolean
  browserTheme: BrowserTheme
  sessionsHistory: StoredSessionDto[]
  providersData: ProvidersResponse | null
  workspaceFiles: string[]
  workspaceDirs: string[]
  shellRuns: Record<string, ShellRunEntry[]>
  pendingSettings: PendingSessionSettings
  oauthAttempt: ChatGptLoginStartResponse | null
  oauthStatus: { providerId: string; state: ChatGptLoginStateDto } | null
  pendingMcpAuth: Record<
    string,
    { server: string; authorizeUrl: string; callbackUrl: string }
  >
}

export type WorkbenchAction =
  | { type: "setDraft"; sessionId: string; text: string }
  | { type: "clearDraft"; sessionId: string }
  | {
      type: "addAttachment"
      sessionId: string
      attachment: PromptAttachmentDto
    }
  | {
      type: "removeAttachment"
      sessionId: string
      attachment: PromptAttachmentDto
    }
  | {
      type: "setAttachments"
      sessionId: string
      attachments: PromptAttachmentDto[]
    }
  | { type: "clearAttachments"; sessionId: string }
  | { type: "setPendingSubmit"; sessionId: string; text: string | null }
  | { type: "enqueuePrompt"; sessionId: string; item: QueuedPrompt }
  | { type: "updateQueuedPrompt"; sessionId: string; id: string; text: string }
  | { type: "removeQueuedPrompt"; sessionId: string; id: string }
  | { type: "shiftQueuedPrompt"; sessionId: string }
  | { type: "clearQueuedPrompts"; sessionId: string }
  | { type: "pushHistory"; entry: string }
  | { type: "openModal"; modal: AgentModal }
  | { type: "closeModal" }
  | { type: "toggleSessionsRail"; open?: boolean }
  | { type: "toggleInspector"; open?: boolean }
  | { type: "toggleDiagnose"; open?: boolean }
  | {
      type: "toggleInspectorSection"
      section: "changes"
      open?: boolean
    }
  | { type: "setBrowserTheme"; theme: BrowserTheme }
  | { type: "setSessionsHistory"; sessions: StoredSessionDto[] }
  | { type: "setProvidersData"; data: ProvidersResponse }
  | { type: "setWorkspaceFiles"; files: string[]; dirs?: string[] }
  | { type: "startShellRun"; sessionId: string; run: ShellRunEntry }
  | {
      type: "finishShellRun"
      sessionId: string
      runId: string
      output: string | null
      error: string | null
    }
  | { type: "setPendingSettings"; settings: Partial<PendingSessionSettings> }
  | { type: "resetPendingSettings" }
  | { type: "setOauthAttempt"; attempt: ChatGptLoginStartResponse | null }
  | { type: "setOauthStatus"; providerId: string; state: ChatGptLoginStateDto }
  | {
      type: "setPendingMcpAuth"
      entry: { server: string; authorizeUrl: string; callbackUrl: string }
    }
  | { type: "clearPendingMcpAuth"; server: string }

const MAX_PROMPT_HISTORY = 100

export function createInitialWorkbenchState(
  initialTheme: BrowserTheme = "host",
): WorkbenchState {
  return {
    drafts: {},
    attachmentsBySession: {},
    pendingSubmit: {},
    pendingQueue: {},
    promptHistory: [],
    activeModal: null,
    sessionsRailOpen: true,
    inspectorOpen: false,
    diagnoseOpen: false,
    inspectorChangesOpen: false,
    browserTheme: initialTheme,
    sessionsHistory: [],
    providersData: null,
    workspaceFiles: [],
    workspaceDirs: [],
    shellRuns: {},
    pendingSettings: { ...DEFAULT_PENDING_SETTINGS },
    oauthAttempt: null,
    oauthStatus: null,
    pendingMcpAuth: {},
  }
}

export function reduceWorkbenchState(
  state: WorkbenchState,
  action: WorkbenchAction,
): WorkbenchState {
  switch (action.type) {
    case "setDraft":
      if (state.drafts[action.sessionId] === action.text) return state
      return {
        ...state,
        drafts: { ...state.drafts, [action.sessionId]: action.text },
      }
    case "clearDraft": {
      if (!(action.sessionId in state.drafts)) return state
      const drafts = { ...state.drafts }
      delete drafts[action.sessionId]
      return { ...state, drafts }
    }
    case "addAttachment": {
      const prev = state.attachmentsBySession[action.sessionId] ?? []
      if (
        prev.some(
          (item) =>
            item.kind === action.attachment.kind &&
            item.path === action.attachment.path,
        )
      ) {
        return state
      }
      return {
        ...state,
        attachmentsBySession: {
          ...state.attachmentsBySession,
          [action.sessionId]: [...prev, action.attachment],
        },
      }
    }
    case "removeAttachment": {
      const prev = state.attachmentsBySession[action.sessionId] ?? []
      const next = prev.filter(
        (item) =>
          !(
            item.kind === action.attachment.kind &&
            item.path === action.attachment.path
          ),
      )
      if (next.length === prev.length) return state
      return {
        ...state,
        attachmentsBySession: {
          ...state.attachmentsBySession,
          [action.sessionId]: next,
        },
      }
    }
    case "setAttachments":
      return {
        ...state,
        attachmentsBySession: {
          ...state.attachmentsBySession,
          [action.sessionId]: action.attachments,
        },
      }
    case "clearAttachments": {
      if (!(action.sessionId in state.attachmentsBySession)) return state
      const attachmentsBySession = { ...state.attachmentsBySession }
      delete attachmentsBySession[action.sessionId]
      return { ...state, attachmentsBySession }
    }
    case "setPendingSubmit":
      return {
        ...state,
        pendingSubmit: {
          ...state.pendingSubmit,
          [action.sessionId]: action.text,
        },
      }
    case "enqueuePrompt": {
      const prev = state.pendingQueue[action.sessionId] ?? []
      return {
        ...state,
        pendingQueue: {
          ...state.pendingQueue,
          [action.sessionId]: [...prev, action.item],
        },
      }
    }
    case "updateQueuedPrompt": {
      const prev = state.pendingQueue[action.sessionId] ?? []
      return {
        ...state,
        pendingQueue: {
          ...state.pendingQueue,
          [action.sessionId]: prev.map((item) =>
            item.id === action.id
              ? { ...item, prompt: action.text, display: action.text }
              : item,
          ),
        },
      }
    }
    case "removeQueuedPrompt": {
      const prev = state.pendingQueue[action.sessionId] ?? []
      return {
        ...state,
        pendingQueue: {
          ...state.pendingQueue,
          [action.sessionId]: prev.filter((item) => item.id !== action.id),
        },
      }
    }
    case "shiftQueuedPrompt": {
      const prev = state.pendingQueue[action.sessionId] ?? []
      if (prev.length === 0) return state
      return {
        ...state,
        pendingQueue: {
          ...state.pendingQueue,
          [action.sessionId]: prev.slice(1),
        },
      }
    }
    case "clearQueuedPrompts": {
      if (!(action.sessionId in state.pendingQueue)) return state
      const pendingQueue = { ...state.pendingQueue }
      delete pendingQueue[action.sessionId]
      return { ...state, pendingQueue }
    }
    case "pushHistory": {
      const trimmed = action.entry.trim()
      if (!trimmed) return state
      const deduped = state.promptHistory.filter((item) => item !== trimmed)
      const next = [...deduped, trimmed].slice(-MAX_PROMPT_HISTORY)
      return { ...state, promptHistory: next }
    }
    case "openModal":
      return { ...state, activeModal: action.modal }
    case "closeModal":
      return state.activeModal === null
        ? state
        : { ...state, activeModal: null }
    case "toggleSessionsRail":
      return {
        ...state,
        sessionsRailOpen: action.open ?? !state.sessionsRailOpen,
      }
    case "toggleInspector":
      return {
        ...state,
        inspectorOpen: action.open ?? !state.inspectorOpen,
      }
    case "toggleDiagnose":
      return {
        ...state,
        diagnoseOpen: action.open ?? !state.diagnoseOpen,
      }
    case "toggleInspectorSection":
      return {
        ...state,
        inspectorChangesOpen: action.open ?? !state.inspectorChangesOpen,
      }
    case "setBrowserTheme":
      return { ...state, browserTheme: action.theme }
    case "setSessionsHistory":
      return { ...state, sessionsHistory: action.sessions }
    case "setProvidersData":
      return {
        ...state,
        providersData: action.data,
        pendingSettings: pendingSettingsWithModelDefault(
          state.pendingSettings,
          action.data,
        ),
      }
    case "setWorkspaceFiles":
      return {
        ...state,
        workspaceFiles: action.files,
        workspaceDirs: action.dirs ?? state.workspaceDirs,
      }
    case "startShellRun": {
      const prev = state.shellRuns[action.sessionId] ?? []
      return {
        ...state,
        shellRuns: {
          ...state.shellRuns,
          [action.sessionId]: [...prev, action.run],
        },
      }
    }
    case "finishShellRun": {
      const prev = state.shellRuns[action.sessionId] ?? []
      return {
        ...state,
        shellRuns: {
          ...state.shellRuns,
          [action.sessionId]: prev.map((run) =>
            run.id === action.runId
              ? {
                  ...run,
                  running: false,
                  output: action.output,
                  error: action.error,
                }
              : run,
          ),
        },
      }
    }
    case "setPendingSettings":
      return {
        ...state,
        pendingSettings: { ...state.pendingSettings, ...action.settings },
      }
    case "resetPendingSettings":
      return {
        ...state,
        pendingSettings: pendingSettingsWithModelDefault(
          { ...DEFAULT_PENDING_SETTINGS },
          state.providersData,
        ),
      }
    case "setOauthAttempt":
      return { ...state, oauthAttempt: action.attempt }
    case "setOauthStatus":
      return {
        ...state,
        oauthStatus: { providerId: action.providerId, state: action.state },
      }
    case "setPendingMcpAuth":
      return {
        ...state,
        pendingMcpAuth: {
          ...state.pendingMcpAuth,
          [action.entry.server]: action.entry,
        },
      }
    case "clearPendingMcpAuth": {
      if (!(action.server in state.pendingMcpAuth)) return state
      const next = { ...state.pendingMcpAuth }
      delete next[action.server]
      return { ...state, pendingMcpAuth: next }
    }
  }
}
