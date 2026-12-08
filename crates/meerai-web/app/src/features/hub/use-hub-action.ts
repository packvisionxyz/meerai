import { useCallback, useMemo, useRef, useState } from "react"

export type HubActionStatus = "idle" | "pending" | "ok" | "error"

function messageOf(cause: unknown, fallback: string): string {
  if (cause instanceof Error && cause.message.trim()) return cause.message
  if (typeof cause === "string" && cause.trim()) return cause
  return fallback
}

export interface HubActionMap {
  statusOf: (key: string) => HubActionStatus
  errorOf: (key: string) => string | null
  run: <T>(
    key: string,
    task: () => Promise<T>,
    fallbackError?: string,
    onError?: (message: string) => void,
  ) => Promise<T | undefined>
  clear: (key: string) => void
}

interface Entry {
  status: HubActionStatus
  error: string | null
}

export function useHubActionMap(): HubActionMap {
  const [entries, setEntries] = useState<Record<string, Entry>>({})
  const seqRef = useRef(new Map<string, number>())

  const patch = useCallback((key: string, next: Entry | null) => {
    setEntries((prev) => {
      if (next === null) {
        if (!(key in prev)) return prev
        const copy = { ...prev }
        delete copy[key]
        return copy
      }
      return { ...prev, [key]: next }
    })
  }, [])

  const statusOf = useCallback(
    (key: string): HubActionStatus => entries[key]?.status ?? "idle",
    [entries],
  )

  const errorOf = useCallback(
    (key: string): string | null => entries[key]?.error ?? null,
    [entries],
  )

  const clear = useCallback(
    (key: string) => {
      seqRef.current.set(key, (seqRef.current.get(key) ?? 0) + 1)
      patch(key, null)
    },
    [patch],
  )

  const run = useCallback(
    async <T>(
      key: string,
      task: () => Promise<T>,
      fallbackError = "Hub action failed",
      onError?: (message: string) => void,
    ): Promise<T | undefined> => {
      const ticket = (seqRef.current.get(key) ?? 0) + 1
      seqRef.current.set(key, ticket)
      patch(key, { status: "pending", error: null })
      try {
        const value = await task()
        if (seqRef.current.get(key) === ticket) {
          patch(key, { status: "ok", error: null })
        }
        return value
      } catch (cause) {
        const message = messageOf(cause, fallbackError)
        if (seqRef.current.get(key) === ticket) {
          patch(key, { status: "error", error: message })
        }
        onError?.(message)
        return undefined
      }
    },
    [patch],
  )

  return useMemo(
    () => ({ statusOf, errorOf, run, clear }),
    [clear, errorOf, run, statusOf],
  )
}
