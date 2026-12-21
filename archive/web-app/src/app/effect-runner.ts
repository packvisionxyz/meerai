import { toast } from "sonner"

import type { UiEffect } from "@/state/effects.ts"
import type { AgentStreamManager } from "@/transport/sse.ts"

import { useAgentStore } from "@/state/agent-store.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"
import { fetchProviders } from "@/transport/agent-api.ts"

import { applyBrowserTheme } from "./theme-apply.ts"

function isSafeExternalUrl(raw: string): boolean {
  try {
    const url = new URL(raw)
    return url.protocol === "http:" || url.protocol === "https:"
  } catch {
    return false
  }
}

export interface EffectRunnerOptions {
  getStream: () => AgentStreamManager | null
  onDrainSessionQueue?: (sessionId: string) => void
}

export function createEffectRunner(
  getStream: () => AgentStreamManager | null,
  onDrainSessionQueue?: (sessionId: string) => void,
) {
  return (effect: UiEffect): void => {
    switch (effect.type) {
      case "copyText":
        if (typeof navigator !== "undefined" && navigator.clipboard) {
          void navigator.clipboard.writeText(effect.text).catch(() => {})
          toast.success("Copied to clipboard")
        }
        break
      case "focusElement": {
        const el = document.getElementById(effect.targetId)
        if (el instanceof HTMLElement) el.focus()
        break
      }
      case "restoreFocus": {
        const el = document.getElementById(effect.openerId)
        if (el instanceof HTMLElement) el.focus()
        break
      }
      case "setDocumentTitle":
        document.title = effect.title
        break
      case "openExternalUrl":
        if (isSafeExternalUrl(effect.url)) {
          window.open(effect.url, "_blank", "noopener,noreferrer")
        }
        break
      case "notifyToast":
        if (effect.kind === "error") toast.error(effect.message)
        else if (effect.kind === "warning") toast.warning(effect.message)
        else if (effect.kind === "success") toast.success(effect.message)
        else toast.info(effect.message)
        break
      case "resyncSnapshot":
        void getStream()?.resync()
        break
      case "fetchSessionDetail":
        void getStream()?.hydrateSession(effect.sessionId)
        break
      case "applyHostTheme": {
        const wb = useWorkbenchStore.getState().wb
        const hostTokens =
          useAgentStore.getState().agent.hostInfo?.settings.theme
        applyBrowserTheme(wb.browserTheme, hostTokens)
        break
      }
      case "refreshProviders":
        void fetchProviders()
          .then((data) => {
            useWorkbenchStore
              .getState()
              .dispatch({ type: "setProvidersData", data })
          })
          .catch(() => {})
        break
      case "chatGptLoginState":
        useWorkbenchStore.getState().dispatch({
          type: "setOauthStatus",
          providerId: effect.providerId,
          state: effect.state,
        })
        break
      case "mcpAuthState":
        if (effect.state === "started" && effect.authorizeUrl) {
          useWorkbenchStore.getState().dispatch({
            type: "setPendingMcpAuth",
            entry: {
              server: effect.server,
              authorizeUrl: effect.authorizeUrl,
              callbackUrl: effect.callbackUrl ?? "",
            },
          })
        } else {
          useWorkbenchStore.getState().dispatch({
            type: "clearPendingMcpAuth",
            server: effect.server,
          })
          if (effect.state === "completed") {
            toast.success(`Authenticated MCP server "${effect.server}"`)
          } else if (effect.state === "failed") {
            toast.error(
              effect.message ||
                `MCP authentication failed for "${effect.server}"`,
            )
          }
        }
        break
      case "drainSessionQueue":
        onDrainSessionQueue?.(effect.sessionId)
        break
      case "scrollTranscriptToBottom":
      case "syncJumpLatest":
        break
    }
  }
}
