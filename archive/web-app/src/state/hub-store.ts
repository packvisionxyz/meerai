import { create } from "zustand"

import {
  createInitialHubState,
  type HubAction,
  type HubState,
  reduceHubState,
} from "./hub-reducer.ts"

export interface HubStore {
  hub: HubState
  dispatch: (action: HubAction) => void
  reset: () => void
}

export const useHubStore = create<HubStore>((set) => ({
  hub: createInitialHubState(),
  dispatch(action) {
    set((store) => {
      const next = reduceHubState(store.hub, action)
      return next === store.hub ? store : { hub: next }
    })
  },
  reset() {
    set({ hub: createInitialHubState() })
  },
}))
