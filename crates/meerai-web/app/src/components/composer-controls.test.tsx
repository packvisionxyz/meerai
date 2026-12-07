// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { ModelItemDto } from "@/protocol/generated"

import { ComposerControls } from "./composer-controls.tsx"

const MODELS: ModelItemDto[] = [
  {
    id: "claude-sonnet-4",
    provider: "anthropic",
    displayName: "Claude Sonnet 4",
    supportsReasoning: true,
    supportsVision: true,
    supportsTools: true,
    isCustom: false,
  },
  {
    id: "gpt-4o",
    provider: "openai",
    displayName: "GPT-4o",
    supportsReasoning: false,
    supportsVision: true,
    supportsTools: true,
    isCustom: false,
  },
]

describe("ComposerControls", () => {
  afterEach(() => {
    cleanup()
  })

  it("renders model, provider, temperature, effort, and approval mode in Agent mode", async () => {
    const onOpenModelPicker = vi.fn()
    const onOpenProvider = vi.fn()
    const onChangeTemperature = vi.fn()
    const onChangeEffort = vi.fn()
    const onCycleMode = vi.fn()

    render(
      <ComposerControls
        model="claude-sonnet-4"
        provider="anthropic"
        temperature={0.2}
        effort="medium"
        approvalMode="ask"
        onOpenModelPicker={onOpenModelPicker}
        onOpenProvider={onOpenProvider}
        onChangeTemperature={onChangeTemperature}
        onChangeEffort={onChangeEffort}
        onCycleMode={onCycleMode}
      />,
    )

    fireEvent.click(
      screen.getByRole("button", {
        name: "Model: claude-sonnet-4, effort: medium",
      }),
    )
    expect(onOpenModelPicker).toHaveBeenCalledTimes(1)

    fireEvent.click(screen.getByRole("button", { name: "Provider: anthropic" }))
    expect(onOpenProvider).toHaveBeenCalledTimes(1)

    fireEvent.click(screen.getByRole("button", { name: "Temperature: 0.2" }))
    await waitFor(() => {
      expect(screen.getByText("0.5 · Balanced")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("0.5 · Balanced"))
    expect(onChangeTemperature).toHaveBeenCalledWith(0.5)

    fireEvent.click(
      screen.getByRole("button", { name: "Reasoning effort: medium" }),
    )
    await waitFor(() => {
      expect(screen.getByText("high")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("high"))
    expect(onChangeEffort).toHaveBeenCalledWith("high")

    fireEvent.click(
      screen.getByRole("button", { name: "Approval mode: ask. Cycle mode" }),
    )
    expect(onCycleMode).toHaveBeenCalledTimes(1)
  })

  it("supports inline model menu and locked approval mode in Hub mode", async () => {
    const onModelMenuOpen = vi.fn()
    const onSelectModel = vi.fn()
    const onCycleMode = vi.fn()

    render(
      <ComposerControls
        model="claude-sonnet-4"
        provider="anthropic"
        temperature={null}
        effort={null}
        approvalMode="auto"
        modelOptions={MODELS}
        onModelMenuOpen={onModelMenuOpen}
        onSelectModel={onSelectModel}
        onOpenProvider={vi.fn()}
        onChangeTemperature={vi.fn()}
        onChangeEffort={vi.fn()}
        onCycleMode={onCycleMode}
        modeLocked
      />,
    )

    fireEvent.click(
      screen.getByRole("button", { name: "Model: claude-sonnet-4" }),
    )
    expect(onModelMenuOpen).toHaveBeenCalledTimes(1)
    await waitFor(() => {
      expect(screen.getByText("GPT-4o")).toBeTruthy()
    })
    fireEvent.click(screen.getByText("GPT-4o"))
    expect(onSelectModel).toHaveBeenCalledWith("openai", "gpt-4o")

    expect(
      screen.getByRole("button", { name: "Temperature: auto" }),
    ).toBeTruthy()
    expect(
      screen.getByRole("button", { name: "Reasoning effort: auto" }),
    ).toBeTruthy()

    const modeBtn = screen.getByRole("button", {
      name: "Approval mode: auto (fixed)",
    })
    expect((modeBtn as HTMLButtonElement).disabled).toBe(true)
    fireEvent.click(modeBtn)
    expect(onCycleMode).not.toHaveBeenCalled()
  })
})
