import { describe, expect, it } from "vitest"

import {
  type KeyboardEventLike,
  resolveApprovalShortcut,
  resolveGlobalShortcut,
  shouldHandleGlobalShortcut,
} from "./keymap.ts"

function key(overrides: Partial<KeyboardEventLike>): KeyboardEventLike {
  return {
    key: "",
    code: "",
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    isComposing: false,
    targetTagName: "DIV",
    targetIsContentEditable: false,
    ...overrides,
  }
}

describe("keymap", () => {
  it("resolves global navigation, modal, and tab shortcuts", () => {
    expect(
      resolveGlobalShortcut(key({ key: "k", altKey: true }), false),
    ).toEqual({
      kind: "openCommandPalette",
    })
    expect(
      resolveGlobalShortcut(key({ key: "a", altKey: true }), false),
    ).toEqual({
      kind: "toggleModeSwitch",
    })
    expect(
      resolveGlobalShortcut(
        key({ key: "[", code: "BracketLeft", altKey: true }),
        false,
      ),
    ).toEqual({
      kind: "prevSession",
    })
    expect(
      resolveGlobalShortcut(
        key({ key: "{", code: "BracketLeft", altKey: true, shiftKey: true }),
        false,
      ),
    ).toEqual({
      kind: "moveTabLeft",
    })
    expect(
      resolveGlobalShortcut(key({ key: "3", altKey: true }), false),
    ).toEqual({
      kind: "selectTabIndex",
      index: 2,
    })
    expect(
      resolveGlobalShortcut(key({ key: "b", ctrlKey: true }), false),
    ).toEqual({
      kind: "toggleSessionsRail",
    })
    expect(
      resolveGlobalShortcut(
        key({ key: "D", altKey: true, shiftKey: true }),
        false,
      ),
    ).toEqual({
      kind: "openDiff",
    })
    expect(
      resolveGlobalShortcut(
        key({ key: "F", altKey: true, shiftKey: true }),
        false,
      ),
    ).toEqual({
      kind: "openSearch",
    })
    expect(
      resolveGlobalShortcut(key({ key: "c", altKey: true }), false),
    ).toEqual({
      kind: "cancelRun",
    })
  })

  it("guards ? outside inputs and suppresses all shortcuts during IME composition", () => {
    expect(resolveGlobalShortcut(key({ key: "?" }), false)).toEqual({
      kind: "openHelp",
    })
    expect(
      resolveGlobalShortcut(
        key({ key: "?", targetTagName: "TEXTAREA" }),
        false,
      ),
    ).toBeNull()
    expect(
      resolveGlobalShortcut(
        key({ key: "k", altKey: true, isComposing: true }),
        false,
      ),
    ).toBeNull()
  })

  it("maps approval shortcuts and protects decline reason typing", () => {
    expect(resolveApprovalShortcut(key({ key: "y" }), false)).toEqual({
      kind: "decide",
      decision: { type: "accept" },
      scope: "turn",
    })
    expect(resolveApprovalShortcut(key({ key: "a" }), false)).toEqual({
      kind: "decide",
      decision: { type: "acceptForSession" },
      scope: "session",
    })
    expect(resolveApprovalShortcut(key({ key: "n" }), false)).toEqual({
      kind: "decide",
      decision: { type: "decline" },
      scope: null,
    })
    expect(resolveApprovalShortcut(key({ key: "r" }), false)).toEqual({
      kind: "openDeclineReason",
    })
    expect(resolveApprovalShortcut(key({ key: "y" }), true)).toBeNull()
    expect(resolveApprovalShortcut(key({ key: "Escape" }), true)).toEqual({
      kind: "decide",
      decision: { type: "cancel" },
      scope: null,
    })
  })

  it("still closes modals while an approval or question blocks the session", () => {
    expect(shouldHandleGlobalShortcut({ kind: "closeModal" }, true)).toBe(true)
    expect(shouldHandleGlobalShortcut({ kind: "openHelp" }, true)).toBe(false)
    expect(shouldHandleGlobalShortcut({ kind: "cancelRun" }, true)).toBe(false)
    expect(shouldHandleGlobalShortcut({ kind: "nextSession" }, true)).toBe(false)

    expect(shouldHandleGlobalShortcut({ kind: "openHelp" }, false)).toBe(true)
    expect(shouldHandleGlobalShortcut({ kind: "cancelRun" }, false)).toBe(true)
  })
})
