import { useCallback, useMemo } from "react"

import type { EffortDto, SessionSummaryDto } from "@/protocol/generated"

import { SharedModelPickerDialog } from "@/components/model-picker-dialog.tsx"
import { useWorkbenchStore } from "@/state/workbench-store.ts"
import {
  fetchProviders,
  setModel,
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

  const target = useMemo(
    () =>
      session
        ? {
            provider: session.provider || null,
            model: session.model || null,
            effort: session.effort ?? null,
            temperature: session.temperature ?? null,
          }
        : null,
    [session],
  )

  const handleLoadProviders = useCallback(async () => {
    const data = await fetchProviders()
    dispatchWb({ type: "setProvidersData", data })
    return data
  }, [dispatchWb])

  const handleSelectModel = useCallback(
    async (provider: string, model: string) => {
      if (!session) return
      await setModel(session.id, { provider, model })
    },
    [session],
  )

  const handleChangeEffort = useCallback(
    async (effort: EffortDto) => {
      if (!session) return
      await setSampling(session.id, { effort })
    },
    [session],
  )

  const handleChangeTemperature = useCallback(
    async (temperature: number | null) => {
      if (!session) return
      await setSampling(session.id, { temperature })
    },
    [session],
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
      onForgetModel={handleForgetModel}
      onOpenProviders={onOpenProviders}
      onClose={onClose}
    />
  )
}
