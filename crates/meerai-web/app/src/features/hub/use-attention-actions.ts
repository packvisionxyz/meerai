import { useCallback, useMemo, useState } from "react"

import type { AttentionItem } from "@/state/hub-attention.ts"

import * as hubApi from "@/transport/hub-api.ts"

import { useHubActionMap } from "./use-hub-action.ts"

export function useAttentionActions({
  items,
  scopeKey,
  onRefresh,
  onRefreshRuns,
  onError,
}: {
  items: ReadonlyArray<AttentionItem>
  scopeKey?: string | null
  onRefresh: () => void
  onRefreshRuns?: () => void
  onError?: (message: string) => void
}) {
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

  const run = actions.run

  const onApprove = useCallback(
    (item: AttentionItem) => {
      if (!item.requestId) return
      if (item.kind === "permission") {
        void run(
          item.id,
          () =>
            hubApi.decidePermissionRequest(item.requestId as string, {
              approve: true,
              note: null,
              resume_worker: true,
            }),
          "Permission approval failed",
          onError,
        ).then((ok) => {
          if (ok !== undefined) onRefresh()
        })
        return
      }
      if (!item.sessionId) return
      void run(
        item.id,
        () =>
          hubApi.decideHubApproval(
            item.sessionId as string,
            item.requestId as string,
            {
              decision: { type: "accept" },
              scope: "turn",
              rerun: false,
              prompt: null,
            },
          ),
        "Approval failed",
        onError,
      ).then((ok) => {
        if (ok !== undefined) onRefresh()
      })
    },
    [onError, onRefresh, run],
  )

  const onAllowSession = useCallback(
    (item: AttentionItem) => {
      if (!item.sessionId || !item.requestId) return
      void run(
        item.id,
        () =>
          hubApi.decideHubApproval(
            item.sessionId as string,
            item.requestId as string,
            {
              decision: { type: "accept_for_session" },
              scope: "session",
              rerun: false,
              prompt: null,
            },
          ),
        "Approval failed",
        onError,
      ).then((ok) => {
        if (ok !== undefined) onRefresh()
      })
    },
    [onError, onRefresh, run],
  )

  const onDecline = useCallback(
    (item: AttentionItem) => {
      if (!item.requestId) return
      if (item.kind === "permission") {
        void run(
          item.id,
          () =>
            hubApi.decidePermissionRequest(item.requestId as string, {
              approve: false,
              note: null,
              resume_worker: false,
            }),
          "Permission denial failed",
          onError,
        ).then((ok) => {
          if (ok !== undefined) onRefresh()
        })
        return
      }
      if (item.kind === "env") {
        void run(
          item.id,
          () =>
            hubApi.decideEnvRequest(item.requestId as string, {
              approve: false,
            }),
          "Env decision failed",
          onError,
        ).then((ok) => {
          if (ok === undefined) return
          clearEnvDraft(item.id)
          onRefresh()
        })
        return
      }
      if (!item.sessionId) return
      void run(
        item.id,
        () =>
          hubApi.decideHubApproval(
            item.sessionId as string,
            item.requestId as string,
            {
              decision: { type: "decline" },
              scope: null,
              rerun: false,
              prompt: null,
            },
          ),
        "Decline failed",
        onError,
      ).then((ok) => {
        if (ok !== undefined) onRefresh()
      })
    },
    [clearEnvDraft, onError, onRefresh, run],
  )

  const onProvideEnv = useCallback(
    (item: AttentionItem, value: string) => {
      if (!item.requestId || !value) return
      void run(
        item.id,
        () =>
          hubApi.provideEnvRequest(item.requestId as string, {
            value,
            is_secret: item.isSecret ?? true,
            grant_to_worker: true,
          }),
        "Failed to provide env",
        onError,
      ).then((ok) => {
        if (ok === undefined) return
        clearEnvDraft(item.id)
        onRefresh()
      })
    },
    [clearEnvDraft, onError, onRefresh, run],
  )

  const onDismiss = useCallback(
    (item: AttentionItem) => {
      if (item.kind !== "failed_run" || !item.runId) return
      const runId = item.runId
      void run(
        item.id,
        () => hubApi.dismissHubRun(runId),
        "Failed to dismiss run",
        onError,
      ).then((ok) => {
        if (ok !== undefined) (onRefreshRuns ?? onRefresh)()
      })
    },
    [onError, onRefresh, onRefreshRuns, run],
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
