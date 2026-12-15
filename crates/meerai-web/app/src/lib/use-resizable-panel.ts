import {
  type KeyboardEventHandler,
  type PointerEventHandler,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react"

export type ResizeEdge = "left" | "right" | "top" | "bottom"

export interface UseResizablePanelOptions {
  storageKey: string
  defaultSize: number
  minSize: number
  maxSize: number
  edge: ResizeEdge
  label: string
  viewportFractionCap?: number
}

export interface ResizeHandleProps {
  role: "separator"
  "aria-orientation": "vertical" | "horizontal"
  "aria-label": string
  "aria-valuenow": number
  "aria-valuemin": number
  "aria-valuemax": number
  tabIndex: number
  title: string
  "data-dragging"?: "true"
  onPointerDown: PointerEventHandler<HTMLDivElement>
  onDoubleClick: () => void
  onKeyDown: KeyboardEventHandler<HTMLDivElement>
}

const STORAGE_PREFIX = "meerai.panelSize."

function clampSize(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Math.round(value)))
}

function readStoredSize(storageKey: string): number | null {
  try {
    const raw = window.localStorage.getItem(`${STORAGE_PREFIX}${storageKey}`)
    if (raw == null) return null
    const parsed = Number(raw)
    return Number.isFinite(parsed) ? parsed : null
  } catch {
    return null
  }
}

function writeStoredSize(storageKey: string, size: number | null) {
  try {
    const key = `${STORAGE_PREFIX}${storageKey}`
    if (size == null) {
      window.localStorage.removeItem(key)
    } else {
      window.localStorage.setItem(key, String(size))
    }
  } catch {
    // ignore storage errors
  }
}

function computeEffectiveMax(
  edge: ResizeEdge,
  minSize: number,
  maxSize: number,
  viewportFractionCap?: number,
): number {
  const isHorizontal = edge === "left" || edge === "right"
  const fraction = viewportFractionCap ?? (isHorizontal ? 0.45 : 0.65)
  if (typeof window === "undefined") return maxSize
  const viewportDim = isHorizontal ? window.innerWidth : window.innerHeight
  if (!Number.isFinite(viewportDim) || viewportDim <= 0) return maxSize
  return Math.max(minSize, Math.min(maxSize, Math.floor(viewportDim * fraction)))
}

export function useResizablePanel({
  storageKey,
  defaultSize,
  minSize,
  maxSize,
  edge,
  label,
  viewportFractionCap,
}: UseResizablePanelOptions) {
  const [size, setSize] = useState<number>(() => {
    const stored = typeof window !== "undefined" ? readStoredSize(storageKey) : null
    const effectiveMax = computeEffectiveMax(edge, minSize, maxSize, viewportFractionCap)
    return clampSize(stored ?? defaultSize, minSize, effectiveMax)
  })
  const [dragging, setDragging] = useState(false)
  const latestSizeRef = useRef(size)

  useEffect(() => {
    latestSizeRef.current = size
  }, [size])

  const cleanupRef = useRef<(() => void) | null>(null)

  useEffect(() => {
    return () => {
      cleanupRef.current?.()
    }
  }, [])

  const isHorizontal = edge === "left" || edge === "right"
  const effectiveMax = computeEffectiveMax(edge, minSize, maxSize, viewportFractionCap)

  const commitSize = useCallback(
    (next: number) => {
      const cap = computeEffectiveMax(edge, minSize, maxSize, viewportFractionCap)
      const clamped = clampSize(next, minSize, cap)
      latestSizeRef.current = clamped
      setSize(clamped)
      writeStoredSize(storageKey, clamped)
    },
    [edge, maxSize, minSize, storageKey, viewportFractionCap],
  )

  const reset = useCallback(() => {
    const cap = computeEffectiveMax(edge, minSize, maxSize, viewportFractionCap)
    const clamped = clampSize(defaultSize, minSize, cap)
    latestSizeRef.current = clamped
    setSize(clamped)
    writeStoredSize(storageKey, null)
  }, [defaultSize, edge, maxSize, minSize, storageKey, viewportFractionCap])

  const onPointerDown: PointerEventHandler<HTMLDivElement> = useCallback(
    (event) => {
      if (event.button !== 0) return
      event.preventDefault()

      cleanupRef.current?.()

      const startPos = isHorizontal ? event.clientX : event.clientY
      const startSize = latestSizeRef.current
      const sign = edge === "right" || edge === "bottom" ? 1 : -1

      const prevCursor = document.body.style.cursor
      const prevUserSelect = document.body.style.userSelect
      document.body.style.cursor = isHorizontal ? "col-resize" : "row-resize"
      document.body.style.userSelect = "none"
      setDragging(true)

      const onMove = (moveEvent: PointerEvent) => {
        const currentPos = isHorizontal ? moveEvent.clientX : moveEvent.clientY
        const delta = (currentPos - startPos) * sign
        const cap = computeEffectiveMax(edge, minSize, maxSize, viewportFractionCap)
        const clamped = clampSize(startSize + delta, minSize, cap)
        latestSizeRef.current = clamped
        setSize(clamped)
      }

      const finish = () => {
        cleanup()
        writeStoredSize(storageKey, latestSizeRef.current)
      }

      const cleanup = () => {
        window.removeEventListener("pointermove", onMove)
        window.removeEventListener("pointerup", finish)
        window.removeEventListener("pointercancel", finish)
        document.body.style.cursor = prevCursor
        document.body.style.userSelect = prevUserSelect
        setDragging(false)
        cleanupRef.current = null
      }

      cleanupRef.current = cleanup
      window.addEventListener("pointermove", onMove)
      window.addEventListener("pointerup", finish)
      window.addEventListener("pointercancel", finish)
    },
    [edge, isHorizontal, maxSize, minSize, storageKey, viewportFractionCap],
  )

  const onKeyDown: KeyboardEventHandler<HTMLDivElement> = useCallback(
    (event) => {
      const step = event.shiftKey ? 48 : 16
      const sign = edge === "right" || edge === "bottom" ? 1 : -1
      if (isHorizontal) {
        if (event.key === "ArrowRight") {
          event.preventDefault()
          commitSize(latestSizeRef.current + step * sign)
          return
        }
        if (event.key === "ArrowLeft") {
          event.preventDefault()
          commitSize(latestSizeRef.current - step * sign)
          return
        }
      } else {
        if (event.key === "ArrowDown") {
          event.preventDefault()
          commitSize(latestSizeRef.current + step * sign)
          return
        }
        if (event.key === "ArrowUp") {
          event.preventDefault()
          commitSize(latestSizeRef.current - step * sign)
          return
        }
      }

      if (event.key === "Home") {
        event.preventDefault()
        commitSize(minSize)
      } else if (event.key === "End") {
        event.preventDefault()
        commitSize(computeEffectiveMax(edge, minSize, maxSize, viewportFractionCap))
      } else if (event.key === "Enter" || event.key === "0") {
        event.preventDefault()
        reset()
      }
    },
    [commitSize, edge, isHorizontal, maxSize, minSize, reset, viewportFractionCap],
  )

  const handleProps: ResizeHandleProps = {
    role: "separator",
    "aria-orientation": isHorizontal ? "vertical" : "horizontal",
    "aria-label": label,
    "aria-valuenow": size,
    "aria-valuemin": minSize,
    "aria-valuemax": effectiveMax,
    tabIndex: 0,
    title: "Drag to resize · Double-click to reset",
    "data-dragging": dragging ? "true" : undefined,
    onPointerDown,
    onDoubleClick: reset,
    onKeyDown,
  }

  return { size, dragging, reset, handleProps }
}
