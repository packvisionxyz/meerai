import { useCallback, useMemo, useState } from "react"

import type { AttentionItem } from "@/state/hub-attention.ts"

import * as hubApi from "@/transport/hub-api.ts"

import { useHubActionMap } from "./use-hub-action.ts"

export interface AttentionActionsController {
  busyKeys: ReadonlySet<string>
  errorByKey: Readonly<Record<string, string>>
  envDraftByKey: Readonly<Record<string, string>>
  onEnvDraftChange: (key: string, value: string) => void
  onApprove: (item: AttentionItem) => void
  onAllowSession: (item: AttentionItem) => void
  onDecline: (item: AttentionItem) => void
  onProvideEnv: (item: AttentionItem, value: string) => void
  onDismiss: (item: AttentionItem) => void
}

export function useAttentionActions({
  items,
  scopeKey,
  onRefresh,
  onRefreshRuns,
  onError,
}: {
  items: ReadonlyArray<AttentionItem>
  scopeKey?: string | null
  onRefresh: () => void | Promise<void>
  onRefreshRuns?: () => void | Promise<void>
  onError?: (message: string) => void
}): AttentionActionsController {
  const actions = useHubActionMap()
  const [draftState, setDraftState] = useState<{
    scope: string | null | undefined
    map: Record<string, string>
  }>({ scope: scopeKey, map: {} })

  const envDraftByKey = useMemo(
    () => (draftState.scope === scopeKey ? draftState.map : {}),
    [draftState, scopeKey],
  )

  const clearEnvDraft = useCallback(
    (id: string) => {
      setDraftState((prev) => {
        const base = prev.scope === scopeKey ? prev.map : {}
        if (!(id in base)) return { scope: scopeKey, map: base }
        const next = { ...base }
        delete next[id]
        return { scope: scopeKey, map: next }
      })
    },
    [scopeKey],
  )

  const onEnvDraftChange = useCallback(
    (key: string, value: string) => {
      setDraftState((prev) => {
        const base = prev.scope === scopeKey ? prev.map : {}
        return { scope: scopeKey, map: { ...base, [key]: value } }
      })
    },
    [scopeKey],
  )

  const busyKeys = useMemo(() => {
    const set = new Set<string>()
    for (const item of items) {
      if (actions.statusOf(item.id) === "pending") set.add(item.id)
    }
    return set
  }, [actions, items])

  const errorByKey = useMemo(() => {
    const map: Record<string, string> = {}
    for (const item of items) {
      const error = actions.errorOf(item.id)
      if (error) map[item.id] = error
    }
    return map
  }, [actions, items])

  const { run, statusOf } = actions

  const onApprove = useCallback(
    (item: AttentionItem) => {
      if (!item.requestId || statusOf(item.id) === "pending") return
      const requestId = item.requestId
      if (item.kind === "permission") {
        void run(
          item.id,
          async () => {
            await hubApi.decidePermissionRequest(requestId, {
              approve: true,
              note: null,
              resume_worker: true,
            })
            await onRefresh()
          },
          "Permission approval failed",
          onError,
        )
        return
      }
      if (item.kind === "env" && item.envKind === "request_access") {
        void run(
          item.id,
          async () => {
            await hubApi.decideEnvRequest(requestId, { approve: true })
            await onRefresh()
          },
          "Env approval failed",
          onError,
        )
        return
      }
      if (!item.sessionId) return
      const sessionId = item.sessionId
      void run(
        item.id,
        async () => {
          await hubApi.decideHubApproval(sessionId, requestId, {
            decision: { type: "accept" },
            scope: "turn",
            rerun: false,
            prompt: null,
          })
          await onRefresh()
        },
        "Approval failed",
        onError,
      )
    },
    [onError, onRefresh, run, statusOf],
  )

  const onAllowSession = useCallback(
    (item: AttentionItem) => {
      if (!item.sessionId || !item.requestId || statusOf(item.id) === "pending") {
        return
      }
      const sessionId = item.sessionId
      const requestId = item.requestId
      void run(
        item.id,
        async () => {
          await hubApi.decideHubApproval(sessionId, requestId, {
            decision: { type: "accept_for_session" },
            scope: "session",
            rerun: false,
            prompt: null,
          })
          await onRefresh()
        },
        "Approval failed",
        onError,
      )
    },
    [onError, onRefresh, run, statusOf],
  )

  const onDecline = useCallback(
    (item: AttentionItem) => {
      if (!item.requestId || statusOf(item.id) === "pending") return
      const requestId = item.requestId
      if (item.kind === "permission") {
        void run(
          item.id,
          async () => {
            await hubApi.decidePermissionRequest(requestId, {
              approve: false,
              note: null,
              resume_worker: false,
            })
            await onRefresh()
          },
          "Permission denial failed",
          onError,
        )
        return
      }
      if (item.kind === "env") {
        void run(
          item.id,
          async () => {
            await hubApi.decideEnvRequest(requestId, { approve: false })
            clearEnvDraft(item.id)
            await onRefresh()
          },
          "Env decision failed",
          onError,
        )
        return
      }
      if (!item.sessionId) return
      const sessionId = item.sessionId
      void run(
        item.id,
        async () => {
          await hubApi.decideHubApproval(sessionId, requestId, {
            decision: { type: "decline" },
            scope: null,
            rerun: false,
            prompt: null,
          })
          await onRefresh()
        },
        "Decline failed",
        onError,
      )
    },
    [clearEnvDraft, onError, onRefresh, run, statusOf],
  )

  const onProvideEnv = useCallback(
    (item: AttentionItem, value: string) => {
      if (!item.requestId || !value || statusOf(item.id) === "pending") return
      const requestId = item.requestId
      void run(
        item.id,
        async () => {
          await hubApi.provideEnvRequest(requestId, {
            value,
            is_secret: item.isSecret ?? true,
            grant_to_worker: true,
          })
          clearEnvDraft(item.id)
          await onRefresh()
        },
        "Failed to provide env",
        onError,
      )
    },
    [clearEnvDraft, onError, onRefresh, run, statusOf],
  )

  const onDismiss = useCallback(
    (item: AttentionItem) => {
      if (
        item.kind !== "failed_run" ||
        !item.runId ||
        statusOf(item.id) === "pending"
      ) {
        return
      }
      const runId = item.runId
      void run(
        item.id,
        async () => {
          await hubApi.dismissHubRun(runId)
          await (onRefreshRuns ?? onRefresh)()
        },
        "Failed to dismiss run",
        onError,
      )
    },
    [onError, onRefresh, onRefreshRuns, run, statusOf],
  )

  return {
    busyKeys,
    errorByKey,
    envDraftByKey,
    onEnvDraftChange,
    onApprove,
    onAllowSession,
    onDecline,
    onProvideEnv,
    onDismiss,
  }
}
