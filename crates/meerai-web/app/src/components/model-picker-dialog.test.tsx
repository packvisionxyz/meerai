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

  it("applies a max context for the active model", () => {
    const onChangeContextWindow = vi.fn().mockResolvedValue(undefined)
    render(
      <SharedModelPickerDialog
        open
        target={{
          provider: "llama-cpp",
          model: "org/model:Q4_K_M",
          effort: null,
          temperature: null,
        }}
        providersData={PROVIDERS}
        onLoadProviders={vi.fn().mockResolvedValue(PROVIDERS)}
        onSelectModel={vi.fn().mockResolvedValue(undefined)}
        onChangeEffort={vi.fn().mockResolvedValue(undefined)}
        onChangeTemperature={vi.fn().mockResolvedValue(undefined)}
        onChangeContextWindow={onChangeContextWindow}
        onOpenProviders={vi.fn()}
        onClose={vi.fn()}
      />,
    )

    fireEvent.change(screen.getByLabelText("Max context (tokens)"), {
      target: { value: "32768" },
    })
    fireEvent.click(screen.getAllByRole("button", { name: "Apply" })[1])
    expect(onChangeContextWindow).toHaveBeenCalledWith(
      "llama-cpp",
      "org/model:Q4_K_M",
      32768,
    )
  })

  it("expands a K suffix and shows the resolved token count", () => {
    const onChangeContextWindow = vi.fn().mockResolvedValue(undefined)
    render(
      <SharedModelPickerDialog
        open
        target={{
          provider: "llama-cpp",
          model: "org/model:Q4_K_M",
          effort: null,
          temperature: null,
        }}
        providersData={PROVIDERS}
        onLoadProviders={vi.fn().mockResolvedValue(PROVIDERS)}
        onSelectModel={vi.fn().mockResolvedValue(undefined)}
        onChangeEffort={vi.fn().mockResolvedValue(undefined)}
        onChangeTemperature={vi.fn().mockResolvedValue(undefined)}
        onChangeContextWindow={onChangeContextWindow}
        onOpenProviders={vi.fn()}
        onClose={vi.fn()}
      />,
    )

    fireEvent.change(screen.getByLabelText("Max context (tokens)"), {
      target: { value: "256K" },
    })
    expect(screen.getByText("256K = 262144 tokens")).toBeTruthy()
    fireEvent.click(screen.getAllByRole("button", { name: "Apply" })[1])
    expect(onChangeContextWindow).toHaveBeenCalledWith(
      "llama-cpp",
      "org/model:Q4_K_M",
      262144,
    )
  })

  it("rejects a non-positive max context before applying", () => {
    const onChangeContextWindow = vi.fn().mockResolvedValue(undefined)
    render(
      <SharedModelPickerDialog
        open
        target={{
          provider: "llama-cpp",
          model: "org/model:Q4_K_M",
          effort: null,
          temperature: null,
        }}
        providersData={PROVIDERS}
        onLoadProviders={vi.fn().mockResolvedValue(PROVIDERS)}
        onSelectModel={vi.fn().mockResolvedValue(undefined)}
        onChangeEffort={vi.fn().mockResolvedValue(undefined)}
        onChangeTemperature={vi.fn().mockResolvedValue(undefined)}
        onChangeContextWindow={onChangeContextWindow}
        onOpenProviders={vi.fn()}
        onClose={vi.fn()}
      />,
    )

    fireEvent.change(screen.getByLabelText("Max context (tokens)"), {
      target: { value: "0" },
    })
    fireEvent.click(screen.getAllByRole("button", { name: "Apply" })[1])
    expect(onChangeContextWindow).not.toHaveBeenCalled()
    expect(
      screen.getByText("Max context must be a whole number of tokens"),
    ).toBeTruthy()
  })

  it("allows selecting a typed custom model for a provider", () => {
    const onSelectModel = vi.fn().mockResolvedValue(undefined)
    render(
      <SharedModelPickerDialog
        open
        target={{
          provider: "acme",
          model: null,
          effort: null,
          temperature: null,
        }}
        providersData={{
          defaultProvider: "acme",
          providers: [
            {
              id: "acme",
              displayName: "Acme",
              adapter: "openai",
              authKind: "apiKey",
              configured: true,
              statusBadge: "saved",
              envVars: [],
              baseUrl: "https://api.example.com/v1/",
              isCustom: true,
            },
          ],
          models: [],
          recentModels: {},
        }}
        onLoadProviders={vi.fn().mockResolvedValue(PROVIDERS)}
        onSelectModel={onSelectModel}
        onChangeEffort={vi.fn().mockResolvedValue(undefined)}
        onChangeTemperature={vi.fn().mockResolvedValue(undefined)}
        onOpenProviders={vi.fn()}
        onClose={vi.fn()}
      />,
    )

    fireEvent.change(screen.getByLabelText("Filter models or providers"), {
      target: { value: "acme-1" },
    })
    fireEvent.click(screen.getByRole("button", { name: "Use model" }))
    expect(onSelectModel).toHaveBeenCalledWith("acme", "acme-1")
  })
})
