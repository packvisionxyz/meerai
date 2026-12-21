// @vitest-environment jsdom
import { act, renderHook } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import { useHubActionMap } from "./use-hub-action.ts"

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

describe("useHubActionMap", () => {
  it("prevents stale earlier resolution or rejection from overwriting a newer run on the same key", async () => {
    const { result } = renderHook(() => useHubActionMap())
    const first = deferred<string>()
    const second = deferred<string>()

    let p1!: Promise<string | undefined>
    let p2!: Promise<string | undefined>
    act(() => {
      p1 = result.current.run("k", () => first.promise)
      p2 = result.current.run("k", () => second.promise)
    })
    expect(result.current.statusOf("k")).toBe("pending")

    await act(async () => {
      first.reject(new Error("stale error"))
      await p1
    })
    expect(result.current.statusOf("k")).toBe("pending")
    expect(result.current.errorOf("k")).toBeNull()

    await act(async () => {
      second.resolve("fresh")
      await p2
    })
    expect(result.current.statusOf("k")).toBe("ok")
    expect(result.current.errorOf("k")).toBeNull()
  })

  it("ignores in-flight settlement after clear(key)", async () => {
    const { result } = renderHook(() => useHubActionMap())
    const d = deferred<string>()

    let p!: Promise<string | undefined>
    act(() => {
      p = result.current.run("k", () => d.promise)
    })
    expect(result.current.statusOf("k")).toBe("pending")

    act(() => {
      result.current.clear("k")
    })
    expect(result.current.statusOf("k")).toBe("idle")

    await act(async () => {
      d.reject(new Error("late failure"))
      await p
    })
    expect(result.current.statusOf("k")).toBe("idle")
    expect(result.current.errorOf("k")).toBeNull()
  })

  it("passes the real error message to onError", async () => {
    const { result } = renderHook(() => useHubActionMap())
    const onError = vi.fn()

    await act(async () => {
      await result.current.run(
        "k",
        () => Promise.reject(new Error("HTTP 422: bad cap")),
        "fallback",
        onError,
      )
    })

    expect(result.current.statusOf("k")).toBe("error")
    expect(result.current.errorOf("k")).toBe("HTTP 422: bad cap")
    expect(onError).toHaveBeenCalledWith("HTTP 422: bad cap")
  })
})
