import { describe, expect, it } from "vitest"

import {
  planTabs,
  TAB_GAP,
  TAB_MIN_WIDTH,
  TAB_NEW_WIDTH,
  TAB_OVERFLOW_WIDTH,
  visibleTabWindow,
} from "./tab-overflow.ts"

const SCREENS = [320, 420, 520, 680, 840, 1100, 1440, 1920, 2560]

function needed(visible: number, overflow: boolean): number {
  return (
    visible * TAB_MIN_WIDTH +
    (visible + 1) * TAB_GAP +
    TAB_NEW_WIDTH +
    (overflow ? TAB_OVERFLOW_WIDTH : 0)
  )
}

describe("planTabs", () => {
  it("shows every tab when they all fit at the minimum width", () => {
    for (const available of SCREENS) {
      const count = 3
      if (needed(count, false) > available) continue
      expect(planTabs(available, count)).toEqual({
        visibleCount: count,
        overflow: false,
      })
    }
  })

  it("drops exactly one tab when the full row does not fit", () => {
    for (const available of SCREENS) {
      for (let count = 2; count <= 10; count += 1) {
        const plan = planTabs(available, count)
        expect(needed(plan.visibleCount, plan.overflow)).toBeLessThanOrEqual(
          available,
        )
        if (plan.visibleCount < count) {
          expect(
            needed(plan.visibleCount + 1, true),
            `available=${available} count=${count}`,
          ).toBeGreaterThan(available)
        }
      }
    }
  })

  it("never reports a visible count above the tab count", () => {
    for (const available of SCREENS) {
      for (let count = 0; count <= 12; count += 1) {
        expect(planTabs(available, count).visibleCount).toBeLessThanOrEqual(
          count,
        )
      }
    }
  })

  it("marks overflow only when tabs are hidden", () => {
    for (const available of SCREENS) {
      for (let count = 0; count <= 12; count += 1) {
        const plan = planTabs(available, count)
        expect(plan.overflow).toBe(plan.visibleCount < count)
      }
    }
  })

  it("keeps at least one tab visible at any width", () => {
    for (const available of [40, 90, 120, 200]) {
      expect(planTabs(available, 8).visibleCount).toBe(1)
    }
  })

  it("reports no tabs when none are open", () => {
    expect(planTabs(680, 0)).toEqual({ visibleCount: 0, overflow: false })
  })

  it("shows all tabs before the width is measured", () => {
    expect(planTabs(0, 5)).toEqual({ visibleCount: 5, overflow: false })
  })

  it("does not hard-code a tab cap", () => {
    expect(planTabs(2560, 9).visibleCount).toBeGreaterThan(6)
  })
})

describe("visibleTabWindow", () => {
  const ids = ["a", "b", "c", "d", "e"]

  it("returns every tab when the window covers them", () => {
    expect(visibleTabWindow(ids, "c", 5)).toEqual({ shown: ids, hidden: [] })
  })

  it("anchors at the start when the active tab is early", () => {
    const { shown, hidden } = visibleTabWindow(ids, "a", 2)
    expect(shown).toEqual(["a", "b"])
    expect(hidden).toEqual(["c", "d", "e"])
  })

  it("slides so the active tab stays visible", () => {
    const { shown, hidden } = visibleTabWindow(ids, "e", 2)
    expect(shown).toEqual(["d", "e"])
    expect(hidden).toEqual(["a", "b", "c"])
  })

  it("anchors at the start when no tab is active", () => {
    const { shown } = visibleTabWindow(ids, null, 3)
    expect(shown).toEqual(["a", "b", "c"])
  })
})
