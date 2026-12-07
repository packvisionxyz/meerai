import { useCallback, useRef, useState } from "react"

export type HubActionStatus = "idle" | "pending" | "ok" | "error"

export interface HubActionResult<T> {
  status: HubActionStatus
  message: string | null
  error: string | null
  value: T | null
}

export interface HubAction<T> extends HubActionResult<T> {
  run: (task: () => Promise<T>) => Promise<T | undefined>
  reset: () => void
}

const IDLE: HubActionResult<never> = {
  status: "idle",
  message: null,
  error: null,
  value: null,
}

function messageOf(cause: unknown, fallback: string): string {
  if (cause instanceof Error && cause.message.trim()) return cause.message
  if (typeof cause === "string" && cause.trim()) return cause
  return fallback
}

export function useHubAction<T = unknown>(
  fallbackError = "Hub action failed",
): HubAction<T> {
  const [state, setState] = useState<HubActionResult<T>>(IDLE)
  const seq = useRef(0)

  const run = useCallback(
    async (task: () => Promise<T>): Promise<T | undefined> => {
      const ticket = seq.current + 1
      seq.current = ticket
      setState({ status: "pending", message: null, error: null, value: null })
      try {
        const value = await task()
        if (seq.current === ticket) {
          setState({ status: "ok", message: null, error: null, value })
        }
        return value
      } catch (cause) {
        if (seq.current === ticket) {
          setState({
            status: "error",
            message: null,
            error: messageOf(cause, fallbackError),
            value: null,
          })
        }
        return undefined
      }
    },
    [fallbackError],
  )

  const reset = useCallback(() => {
    seq.current += 1
    setState(IDLE)
  }, [])

  return { ...state, run, reset }
}

export interface HubActionMap {
  statusOf: (key: string) => HubActionStatus
  errorOf: (key: string) => string | null
  run: <T>(
    key: string,
    task: () => Promise<T>,
    fallbackError?: string,
  ) => Promise<T | undefined>
  clear: (key: string) => void
}

interface Entry {
  status: HubActionStatus
  error: string | null
}

export function useHubActionMap(): HubActionMap {
  const [entries, setEntries] = useState<Record<string, Entry>>({})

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

  const clear = useCallback((key: string) => patch(key, null), [patch])

  const run = useCallback(
    async <T>(
      key: string,
      task: () => Promise<T>,
      fallbackError = "Hub action failed",
    ): Promise<T | undefined> => {
      patch(key, { status: "pending", error: null })
      try {
        const value = await task()
        patch(key, { status: "ok", error: null })
        return value
      } catch (cause) {
        patch(key, { status: "error", error: messageOf(cause, fallbackError) })
        return undefined
      }
    },
    [patch],
  )

  return { statusOf, errorOf, run, clear }
}
