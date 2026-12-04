import { create } from "zustand"

import type { BrowserTheme } from "@/lib/theme.ts"

import {
  createInitialWorkbenchState,
  reduceWorkbenchState,
  type WorkbenchAction,
  type WorkbenchState,
} from "./workbench-reducer.ts"

export interface WorkbenchStore {
  wb: WorkbenchState
  dispatch: (action: WorkbenchAction) => void
  reset: (initialTheme?: BrowserTheme) => void
}

export const useWorkbenchStore = create<WorkbenchStore>((set) => ({
  wb: {
    ...createInitialWorkbenchState(),
    sessionsRailOpen:
      globalThis.matchMedia?.("(min-width: 64rem)").matches ?? true,
    inspectorOpen:
      globalThis.matchMedia?.("(min-width: 80rem)").matches ?? true,
  },
  dispatch(action) {
    set((store) => {
      const next = reduceWorkbenchState(store.wb, action)
      return next === store.wb ? store : { wb: next }
    })
  },
  reset(initialTheme = "host") {
    set({ wb: createInitialWorkbenchState(initialTheme) })
  },
}))
