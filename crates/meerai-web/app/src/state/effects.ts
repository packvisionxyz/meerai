import type {
  ChatGptLoginStateDto,
  McpAuthStateDto,
} from "@/protocol/generated"

export type ToastKind = "info" | "success" | "warning" | "error"

export type UiEffect =
  | { type: "copyText"; text: string }
  | { type: "focusElement"; targetId: string }
  | { type: "restoreFocus"; openerId: string }
  | { type: "scrollTranscriptToBottom" }
  | { type: "syncJumpLatest" }
  | { type: "setDocumentTitle"; title: string }
  | { type: "openExternalUrl"; url: string }
  | { type: "notifyToast"; kind: ToastKind; message: string }
  | { type: "resyncSnapshot" }
  | { type: "fetchSessionDetail"; sessionId: string }
  | { type: "applyHostTheme" }
  | { type: "refreshProviders" }
  | {
      type: "chatGptLoginState"
      providerId: string
      state: ChatGptLoginStateDto
    }
  | {
      type: "mcpAuthState"
      server: string
      state: McpAuthStateDto
      authorizeUrl?: string | null
      callbackUrl?: string | null
      message?: string | null
    }
  | { type: "drainSessionQueue"; sessionId: string }
