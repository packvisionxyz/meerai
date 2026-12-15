import { useCallback, useMemo } from "react"

import type { EffortDto, SessionSummaryDto } from "@/protocol/generated"

import { SharedModelPickerDialog } from "@/components/model-picker-dialog.tsx"
import { useWorkbenchStore } from "@/state/workbench-store.ts"
import {
  fetchProviders,
  setModel,
  setModelContextWindow,
  setSampling,
  updateSettings,
} from "@/transport/agent-api.ts"

export interface ModelPickerDialogProps {
  open: boolean
  session: SessionSummaryDto | null
  availableEfforts?: ReadonlyArray<EffortDto>
  onClose: () => void
  onOpenProviders: (providerId?: string) => void
}

export function ModelPickerDialog({
  open,
  session,
  availableEfforts,
  onClose,
  onOpenProviders,
}: ModelPickerDialogProps) {
  const providersData = useWorkbenchStore((s) => s.wb.providersData)
  const dispatchWb = useWorkbenchStore((s) => s.dispatch)

  const pendingSettings = useWorkbenchStore((s) => s.wb.pendingSettings)

  const target = useMemo(
    () =>
      session
        ? {
            provider: session.provider || null,
            model: session.model || null,
            effort: session.effort ?? null,
            temperature: session.temperature ?? null,
          }
        : {
            provider: pendingSettings.provider,
            model: pendingSettings.model,
            effort: pendingSettings.effort,
            temperature: pendingSettings.temperature,
          },
    [session, pendingSettings],
  )

  const handleLoadProviders = useCallback(async () => {
    const data = await fetchProviders()
    dispatchWb({ type: "setProvidersData", data })
    return data
  }, [dispatchWb])

  const handleSelectModel = useCallback(
    async (provider: string, model: string) => {
      if (session) {
        await setModel(session.id, { provider, model })
      } else {
        dispatchWb({
          type: "setPendingSettings",
          settings: { provider, model },
        })
      }
    },
    [session, dispatchWb],
  )

  const handleChangeEffort = useCallback(
    async (effort: EffortDto) => {
      if (session) {
        await setSampling(session.id, { effort })
      } else {
        dispatchWb({ type: "setPendingSettings", settings: { effort } })
      }
    },
    [session, dispatchWb],
  )

  const handleChangeTemperature = useCallback(
    async (temperature: number | null) => {
      if (session) {
        await setSampling(session.id, { temperature })
      } else {
        dispatchWb({ type: "setPendingSettings", settings: { temperature } })
      }
    },
    [session, dispatchWb],
  )

  const handleChangeContextWindow = useCallback(
    async (
      provider: string,
      model: string,
      contextWindowTokens: number | null,
    ) => {
      const data = await setModelContextWindow(
        provider,
        model,
        contextWindowTokens,
      )
      dispatchWb({ type: "setProvidersData", data })
      if (session) {
        await setModel(session.id, { provider, model })
      }
    },
    [dispatchWb, session],
  )

  const handleForgetModel = useCallback(
    async (provider: string, model: string) => {
      await updateSettings({
        resetTheme: false,
        forgetModel: { provider, model },
      })
      const refreshed = await fetchProviders()
      dispatchWb({ type: "setProvidersData", data: refreshed })
    },
    [dispatchWb],
  )

  return (
    <SharedModelPickerDialog
      open={open}
      target={target}
      providersData={providersData}
      availableEfforts={availableEfforts}
      onLoadProviders={handleLoadProviders}
      onSelectModel={handleSelectModel}
      onChangeEffort={handleChangeEffort}
      onChangeTemperature={handleChangeTemperature}
      onChangeContextWindow={handleChangeContextWindow}
      onForgetModel={handleForgetModel}
      onOpenProviders={onOpenProviders}
      onClose={onClose}
    />
  )
}
