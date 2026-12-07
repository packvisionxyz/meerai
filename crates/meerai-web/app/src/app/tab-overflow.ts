export const TAB_MIN_WIDTH = 88
export const TAB_GAP = 4
export const TAB_NEW_WIDTH = 24
export const TAB_OVERFLOW_WIDTH = 24

export interface TabLayoutPlan {
  visibleCount: number
  overflow: boolean
}

export function planTabs(available: number, count: number): TabLayoutPlan {
  if (count <= 0) return { visibleCount: 0, overflow: false }
  if (!(available > 0)) return { visibleCount: count, overflow: false }

  for (let visible = count; visible >= 1; visible -= 1) {
    const reserved = TAB_NEW_WIDTH + (count > visible ? TAB_OVERFLOW_WIDTH : 0)
    const needed = visible * TAB_MIN_WIDTH + (visible + 1) * TAB_GAP + reserved
    if (needed <= available)
      return { visibleCount: visible, overflow: count > visible }
  }

  return { visibleCount: 1, overflow: count > 1 }
}

export function visibleTabWindow(
  ids: ReadonlyArray<string>,
  activeId: string | null,
  visibleCount: number,
): { shown: string[]; hidden: string[] } {
  if (visibleCount >= ids.length) return { shown: [...ids], hidden: [] }
  const activeIndex = activeId ? ids.indexOf(activeId) : -1
  let start = 0
  if (activeIndex >= visibleCount) start = activeIndex - visibleCount + 1
  const shown = ids.slice(start, start + visibleCount)
  const shownSet = new Set(shown)
  const hidden = ids.filter((id) => !shownSet.has(id))
  return { shown, hidden }
}
