import { create } from "zustand"

import type { UiEffect } from "./effects.ts"

import {
  type AgentAction,
  type AgentState,
  createInitialAgentState,
  reduceAgentState,
} from "./transcript-reducer.ts"

export type EffectHandler = (effect: UiEffect) => void

export interface AgentStore {
  agent: AgentState
  dispatch: (action: AgentAction) => UiEffect[]
  dispatchBatch: (actions: ReadonlyArray<AgentAction>) => UiEffect[]
  setEffectHandler: (handler: EffectHandler | null) => void
  reset: () => void
}

let effectHandler: EffectHandler | null = null

export const useAgentStore = create<AgentStore>((set) => ({
  agent: createInitialAgentState(),
  dispatch(action) {
    let emitted: UiEffect[] = []
    set((store) => {
      const res = reduceAgentState(store.agent, action, Date.now())
      emitted = res.effects
      return res.state === store.agent ? store : { agent: res.state }
    })
    if (effectHandler && emitted.length > 0) {
      for (const effect of emitted) effectHandler(effect)
    }
    return emitted
  },
  dispatchBatch(actions) {
    if (actions.length === 0) return []
    let emitted: UiEffect[] = []
    set((store) => {
      let current = store.agent
      const collected: UiEffect[] = []
      const now = Date.now()
      for (const action of actions) {
        const res = reduceAgentState(current, action, now)
        current = res.state
        for (const effect of res.effects) collected.push(effect)
      }
      emitted = collected
      return current === store.agent ? store : { agent: current }
    })
    if (effectHandler && emitted.length > 0) {
      for (const effect of emitted) effectHandler(effect)
    }
    return emitted
  },
  setEffectHandler(handler) {
    effectHandler = handler
  },
  reset() {
    set({ agent: createInitialAgentState() })
  },
}))
