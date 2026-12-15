// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { DiagnoseOverlay } from "./diagnose-overlay.tsx"
import { SessionDiagnoseStats } from "./session-diagnose-stats.tsx"

afterEach(cleanup)

describe("DiagnoseOverlay", () => {
  it("renders Agent session diagnostics with compact duration, wire timing, and idle step format", () => {
    const now = Date.now()
    const onClose = vi.fn()
    const { rerender } = render(
      <DiagnoseOverlay open onClose={onClose}>
        <SessionDiagnoseStats
          isRunning
          usage={{
            promptTokens: 200,
            completionTokens: 50,
            totalTokens: 250,
            cachedTokens: 150,
            cacheCreationTokens: 20,
            estCostUsd: 0.0042,
          }}
          metrics={{
            turnCount: 1,
            toolCalls: 2,
            sessionPromptTokens: 200,
            sessionCompletionTokens: 50,
            sessionTotalTokens: 250,
            sessionCachedTokens: 150,
            sessionCacheCreationTokens: 20,
            lastTurnMs: 157_000,
            tokensPerSec: 42.53,
          }}
          context={{
            contextWindowTokens: 1_048_576,
            highWatermarkTokens: 786_432,
            estimatedTotalTokens: 21_050,
            systemPromptTokens: 2_000,
            toolSchemasTokens: 1_500,
            memoryTokens: 500,
            userMessagesTokens: 5_000,
            assistantTokens: 6_000,
            toolResultsTokens: 6_050,
            reasoningTokens: 0,
            compactionSummaryTokens: 0,
            spilledBlobCount: 0,
            clearedToolResultsCount: 0,
            pinnedTurnIds: [],
            turnIds: [],
            turnsInVerbatimWindow: 1,
            verbatimWindowTurns: 4,
            reasoningPruning: true,
            clearOldToolResults: true,
            spilledBlobs: [],
            lastPromptCachedTokens: null,
          }}
          activity={{
            turnId: "turn-1",
            step: 3,
            phase: "llmWaiting",
            detail: "openai",
            phaseStartedAtMs: now - 12_000,
            llmMs: 45_000,
            toolMs: 1_500,
            llmRequests: 3,
            llmRetries: 1,
            toolCalls: 2,
            lastProviderEventAtMs: now - 8_000,
            lastRetryError: "503 Service Unavailable",
            stream: {
              rawFrames: 1,
              firstFrameMs: 1_200,
              firstFrameEvent: "message_start",
              lastFrameEvent: "message_start",
            },
          }}
        />
      </DiagnoseOverlay>,
    )

    expect(screen.getByRole("dialog", { name: "Session diagnostics" })).toBeTruthy()
    expect(screen.getByText("Phase")).toBeTruthy()
    expect(screen.getByText(/llm: waiting/)).toBeTruthy()
    expect(screen.getByText("LLM time")).toBeTruthy()
    expect(screen.getByText(/3 req · 1 retry/)).toBeTruthy()
    expect(screen.getByText("Wire / TTFT")).toBeTruthy()
    expect(screen.getByText("1st 1.2s (message_start) · TTFT — · 1f")).toBeTruthy()
    expect(screen.getByText("Tool time")).toBeTruthy()
    expect(screen.getByText(/1\.5s · 2 calls · s3/)).toBeTruthy()
    expect(screen.getByText("Last retry error")).toBeTruthy()
    expect(screen.getByText("503 Service Unavailable")).toBeTruthy()
    expect(screen.getByText("21,050 / 1,048,576")).toBeTruthy()
    expect(screen.getByText("$0.0042")).toBeTruthy()
    expect(screen.getByText("42.5 tok/s")).toBeTruthy()
    expect(screen.getByText("2m37s")).toBeTruthy()
    expect(screen.getByText("75%")).toBeTruthy()

    rerender(
      <DiagnoseOverlay open onClose={onClose}>
        <SessionDiagnoseStats
          isRunning={false}
          activity={{
            turnId: "turn-1",
            step: 3,
            phase: "llmWaiting",
            detail: "openai",
            phaseStartedAtMs: now - 12_000,
            llmMs: 45_000,
            toolMs: 1_500,
            llmRequests: 3,
            llmRetries: 0,
            toolCalls: 2,
          }}
        />
      </DiagnoseOverlay>,
    )
    expect(screen.getByText("idle · step 3")).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Close diagnostics" }))
    expect(onClose).toHaveBeenCalledTimes(1)

    fireEvent.keyDown(window, { key: "Escape" })
    expect(onClose).toHaveBeenCalledTimes(2)
  })

  it("renders compact Hub diagnostics and omits empty rows until details expand", () => {
    render(
      <DiagnoseOverlay open subtitle="builder" onClose={vi.fn()}>
        <SessionDiagnoseStats
          compact
          usage={{
            promptTokens: 200,
            completionTokens: 50,
            totalTokens: 250,
            cachedTokens: 100,
            cacheCreationTokens: 0,
            estCostUsd: 0.0042,
          }}
          metrics={{
            turnCount: 1,
            toolCalls: 0,
            sessionPromptTokens: 200,
            sessionCompletionTokens: 50,
            sessionTotalTokens: 250,
            sessionCachedTokens: 100,
            sessionCacheCreationTokens: 0,
          }}
        />
      </DiagnoseOverlay>,
    )

    expect(screen.getByText("builder")).toBeTruthy()
    expect(screen.queryByText("— means no data reported.")).toBeNull()
    expect(screen.getByText("$0.0042")).toBeTruthy()
    expect(screen.queryByText("Last request input")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "More details" }))
    expect(screen.getByText("Last request input")).toBeTruthy()
  })

  it("renders nothing when closed", () => {
    render(
      <DiagnoseOverlay open={false} onClose={vi.fn()}>
        <p>hidden</p>
      </DiagnoseOverlay>,
    )
    expect(screen.queryByRole("dialog", { name: "Session diagnostics" })).toBeNull()
  })
})
