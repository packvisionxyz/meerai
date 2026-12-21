import type { ApprovalDecisionDto } from "@/protocol/generated"

export interface KeyboardEventLike {
  key: string
  code: string
  altKey: boolean
  ctrlKey: boolean
  metaKey: boolean
  shiftKey: boolean
  isComposing?: boolean
  targetTagName?: string | null
  targetIsContentEditable?: boolean
}

export type GlobalShortcutIntent =
  | { kind: "openCommandPalette" }
  | { kind: "toggleModeSwitch" }
  | { kind: "prevSession" }
  | { kind: "nextSession" }
  | { kind: "moveTabLeft" }
  | { kind: "moveTabRight" }
  | { kind: "selectTabIndex"; index: number }
  | { kind: "closeActiveTab" }
  | { kind: "toggleSessionsRail" }
  | { kind: "openModelPicker" }
  | { kind: "cycleMode" }
  | { kind: "openControlPanel" }
  | { kind: "openDiff" }
  | { kind: "openSearch" }
  | { kind: "toggleInspector" }
  | { kind: "openSettings" }
  | { kind: "cancelRun" }
  | { kind: "openHelp" }
  | { kind: "closeModal" }

export type ApprovalShortcutIntent =
  | {
      kind: "decide"
      decision: ApprovalDecisionDto
      scope: "turn" | "session" | null
    }
  | { kind: "openDeclineReason" }

const TEXT_ENTRY_TAGS = new Set(["INPUT", "TEXTAREA", "SELECT"])

export function isTypingTarget(event: KeyboardEventLike): boolean {
  if (event.targetIsContentEditable) return true
  const tag = event.targetTagName?.toUpperCase()
  return Boolean(tag && TEXT_ENTRY_TAGS.has(tag))
}

export function resolveApprovalShortcut(
  event: KeyboardEventLike,
  declineReasonFocused: boolean,
): ApprovalShortcutIntent | null {
  if (event.isComposing || event.altKey || event.ctrlKey || event.metaKey)
    return null
  if (event.key === "Escape") {
    return { kind: "decide", decision: { type: "cancel" }, scope: null }
  }
  if (declineReasonFocused) return null
  const lower = event.key.toLowerCase()
  switch (lower) {
    case "y":
    case "enter":
      return { kind: "decide", decision: { type: "accept" }, scope: "turn" }
    case "t":
      return { kind: "decide", decision: { type: "accept" }, scope: "turn" }
    case "a":
      return {
        kind: "decide",
        decision: { type: "acceptForSession" },
        scope: "session",
      }
    case "n":
      return { kind: "decide", decision: { type: "decline" }, scope: null }
    case "r":
      return { kind: "openDeclineReason" }
    case "c":
      return { kind: "decide", decision: { type: "cancel" }, scope: null }
    default:
      return null
  }
}

export function shouldHandleGlobalShortcut(
  intent: GlobalShortcutIntent,
  hasBlockingPrompt: boolean,
): boolean {
  if (!hasBlockingPrompt) return true
  return intent.kind === "closeModal"
}

export function resolveGlobalShortcut(
  event: KeyboardEventLike,
  hasOpenModal: boolean,
): GlobalShortcutIntent | null {
  if (event.isComposing) return null

  if (
    event.key === "Escape" &&
    hasOpenModal &&
    !event.altKey &&
    !event.ctrlKey &&
    !event.metaKey
  ) {
    return { kind: "closeModal" }
  }

  if (
    event.ctrlKey &&
    !event.altKey &&
    !event.metaKey &&
    event.key.toLowerCase() === "b"
  ) {
    return { kind: "toggleSessionsRail" }
  }

  if (event.altKey && !event.ctrlKey && !event.metaKey) {
    const key = event.key.toLowerCase()
    if (key === "k") return { kind: "openCommandPalette" }
    if (key === "a") return { kind: "toggleModeSwitch" }
    if (key === "w") return { kind: "closeActiveTab" }
    if (key === "m") return { kind: "openModelPicker" }
    if (key === "s") return { kind: "cycleMode" }
    if (key === "l") return { kind: "openControlPanel" }
    if (key === "g") return { kind: "toggleInspector" }
    if (key === "x") return { kind: "openSettings" }
    if (key === "c") return { kind: "cancelRun" }

    if (event.shiftKey && key === "d") return { kind: "openDiff" }
    if (event.shiftKey && key === "f") return { kind: "openSearch" }

    if (event.code === "BracketLeft") {
      return event.shiftKey ? { kind: "moveTabLeft" } : { kind: "prevSession" }
    }
    if (event.code === "BracketRight") {
      return event.shiftKey ? { kind: "moveTabRight" } : { kind: "nextSession" }
    }

    if (/^[1-9]$/.test(event.key)) {
      return { kind: "selectTabIndex", index: Number(event.key) - 1 }
    }
  }

  if (
    event.key === "?" &&
    !event.altKey &&
    !event.ctrlKey &&
    !event.metaKey &&
    !isTypingTarget(event)
  ) {
    return { kind: "openHelp" }
  }

  return null
}
