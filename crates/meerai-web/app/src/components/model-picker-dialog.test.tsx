// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { ProvidersResponse } from "@/protocol/generated"

import { SharedModelPickerDialog } from "./model-picker-dialog.tsx"

const PROVIDERS: ProvidersResponse = {
  defaultProvider: "llama-cpp",
  providers: [
    {
      id: "llama-cpp",
      displayName: "llama.cpp (Local)",
      adapter: "openai",
      authKind: "none",
      configured: true,
      statusBadge: "local",
      envVars: [],
      baseUrl: "http://[IP_ADDRESS]:9931/v1/",
      isCustom: false,
    },
  ],
  models: [],
  recentModels: {},
}

function renderPicker() {
  return render(
    <SharedModelPickerDialog
      open
      target={{
        provider: "llama-cpp",
        model: null,
        effort: null,
        temperature: null,
      }}
      providersData={PROVIDERS}
      onLoadProviders={vi.fn().mockResolvedValue(PROVIDERS)}
      onSelectModel={vi.fn().mockResolvedValue(undefined)}
      onChangeEffort={vi.fn().mockResolvedValue(undefined)}
      onChangeTemperature={vi.fn().mockResolvedValue(undefined)}
      onOpenProviders={vi.fn()}
      onClose={vi.fn()}
    />,
  )
}

describe("SharedModelPickerDialog local server hint", () => {
  afterEach(() => {
    cleanup()
  })

  it("follows the repository typed in the local field", () => {
    renderPicker()
    expect(screen.getByText("Type a model to see the command.")).toBeTruthy()

    fireEvent.change(screen.getByLabelText("Hugging Face repository"), {
      target: { value: "org/model:Q4_K_M" },
    })

    expect(
      screen.getByText("llama-server -hf org/model:Q4_K_M --port 9931"),
    ).toBeTruthy()
  })

  it("uses the configured port in the command", () => {
    renderPicker()
    fireEvent.change(screen.getByLabelText("Hugging Face repository"), {
      target: { value: "org/model:Q4_K_M" },
    })
    expect(screen.getByText(/--port 9931$/)).toBeTruthy()
  })
})
