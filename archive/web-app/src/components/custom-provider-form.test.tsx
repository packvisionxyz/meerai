// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { CustomProviderForm } from "./custom-provider-form.tsx"

describe("CustomProviderForm", () => {
  afterEach(() => {
    cleanup()
  })

  it("submits provider name, url, adapter, api key, model, max context, effort, and temperature", async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    render(
      <CustomProviderForm
        busy={false}
        error={null}
        onCancel={vi.fn()}
        onSubmit={onSubmit}
      />,
    )

    fireEvent.change(screen.getByLabelText("Provider name"), {
      target: { value: "Acme" },
    })
    fireEvent.change(screen.getByLabelText("Base URL"), {
      target: { value: "https://api.example.com/v1/" },
    })
    fireEvent.change(screen.getByLabelText("API key (optional)"), {
      target: { value: "sk-acme-123" },
    })
    fireEvent.change(screen.getByLabelText("Model"), {
      target: { value: "acme-1" },
    })
    fireEvent.change(screen.getByLabelText("Max context (tokens)"), {
      target: { value: "128000" },
    })
    fireEvent.change(screen.getByLabelText("Temperature"), {
      target: { value: "0.45" },
    })

    fireEvent.click(screen.getByRole("button", { name: "Save provider" }))

    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1))
    expect(onSubmit).toHaveBeenCalledWith({
      id: null,
      displayName: "Acme",
      adapter: "openai",
      baseUrl: "https://api.example.com/v1/",
      apiKey: "sk-acme-123",
      requiresApiKey: true,
      model: "acme-1",
      contextWindowTokens: 128000,
      effort: "medium",
      temperature: 0.45,
    })
  })

  it("expands a K suffix and shows the resolved token count", async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    render(
      <CustomProviderForm
        busy={false}
        error={null}
        onCancel={vi.fn()}
        onSubmit={onSubmit}
      />,
    )

    fireEvent.change(screen.getByLabelText("Provider name"), {
      target: { value: "Acme" },
    })
    fireEvent.change(screen.getByLabelText("Base URL"), {
      target: { value: "https://api.example.com/v1/" },
    })
    fireEvent.change(screen.getByLabelText("Max context (tokens)"), {
      target: { value: "256K" },
    })

    expect(await screen.findByText("256K = 262144 tokens")).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Save provider" }))

    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1))
    expect(onSubmit).toHaveBeenCalledWith(
      expect.objectContaining({ contextWindowTokens: 262144 }),
    )
  })

  it("rejects a non-positive max context before submitting", async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    render(
      <CustomProviderForm
        busy={false}
        error={null}
        onCancel={vi.fn()}
        onSubmit={onSubmit}
      />,
    )

    fireEvent.change(screen.getByLabelText("Provider name"), {
      target: { value: "Acme" },
    })
    fireEvent.change(screen.getByLabelText("Base URL"), {
      target: { value: "https://api.example.com/v1/" },
    })
    fireEvent.change(screen.getByLabelText("Max context (tokens)"), {
      target: { value: "0" },
    })

    fireEvent.click(screen.getByRole("button", { name: "Save provider" }))

    expect(
      await screen.findByText("Max context must be a whole number of tokens"),
    ).toBeTruthy()
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it("validates temperature range before submitting", async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined)
    render(
      <CustomProviderForm
        busy={false}
        error={null}
        onCancel={vi.fn()}
        onSubmit={onSubmit}
      />,
    )

    fireEvent.change(screen.getByLabelText("Provider name"), {
      target: { value: "Acme" },
    })
    fireEvent.change(screen.getByLabelText("Base URL"), {
      target: { value: "https://api.example.com/v1/" },
    })
    fireEvent.change(screen.getByLabelText("Temperature"), {
      target: { value: "3.5" },
    })

    fireEvent.click(screen.getByRole("button", { name: "Save provider" }))

    expect(
      await screen.findByText("Temperature must be between 0.0 and 2.0"),
    ).toBeTruthy()
    expect(onSubmit).not.toHaveBeenCalled()
  })

  it("exposes Delete provider when editing a custom provider", () => {
    const onDelete = vi.fn()
    render(
      <CustomProviderForm
        initialProvider={{
          id: "acme",
          displayName: "Acme",
          adapter: "openai",
          authKind: "apiKey",
          configured: true,
          statusBadge: "saved",
          envVars: [],
          baseUrl: "https://api.example.com/v1/",
          isCustom: true,
        }}
        busy={false}
        error={null}
        onCancel={vi.fn()}
        onDelete={onDelete}
        onSubmit={vi.fn().mockResolvedValue(undefined)}
      />,
    )

    fireEvent.click(screen.getByRole("button", { name: "Delete provider" }))
    expect(onDelete).toHaveBeenCalledTimes(1)
  })
})
