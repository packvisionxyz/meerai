import { describe, expect, it } from "vitest"

import type { ProviderItemDto } from "@/protocol/generated"

import { launchCommand, localServerHint, localServerKind } from "./local-server.ts"

function provider(overrides: Partial<ProviderItemDto>): ProviderItemDto {
  return {
    id: "llama-cpp",
    displayName: "llama.cpp (Local)",
    adapter: "openai",
    authKind: "none",
    configured: true,
    statusBadge: "local",
    envVars: [],
    isCustom: false,
    ...overrides,
  }
}

describe("localServerKind", () => {
  it("recognizes the bundled local providers", () => {
    expect(localServerKind(provider({ id: "llama-cpp" }))).toBe("llamaCpp")
    expect(localServerKind(provider({ id: "ollama" }))).toBe("ollama")
  })

  it("ignores remote providers and a missing provider", () => {
    expect(localServerKind(provider({ id: "openai" }))).toBeNull()
    expect(localServerKind(null)).toBeNull()
    expect(localServerKind(undefined)).toBeNull()
  })
})

describe("launchCommand", () => {
  it("uses the configured llama-server port", () => {
    expect(
      launchCommand("llamaCpp", "org/model:Q4_K_M", "http://127.0.0.1:8080/v1/"),
    ).toBe("llama-server -hf org/model:Q4_K_M --port 8080")
  })

  it("falls back to the llama-server default port", () => {
    expect(launchCommand("llamaCpp", "org/model:Q4_K_M", null)).toBe(
      "llama-server -hf org/model:Q4_K_M --port 9931",
    )
    expect(launchCommand("llamaCpp", "org/model:Q4_K_M", "not a url")).toBe(
      "llama-server -hf org/model:Q4_K_M --port 9931",
    )
  })

  it("returns no command for a blank model", () => {
    expect(launchCommand("llamaCpp", "   ", null)).toBeNull()
    expect(launchCommand("ollama", "", null)).toBeNull()
  })

  it("uses ollama run for ollama", () => {
    expect(launchCommand("ollama", "qwen3:8b", null)).toBe("ollama run qwen3:8b")
  })

  it("adds the configured context window to the llama-server command", () => {
    expect(
      launchCommand("llamaCpp", "org/model:Q4_K_M", null, 32768),
    ).toBe("llama-server -hf org/model:Q4_K_M --port 9931 --ctx-size 32768")
  })

  it("adds the configured context window to the ollama command", () => {
    expect(launchCommand("ollama", "qwen3:8b", null, 16384)).toBe(
      "OLLAMA_CONTEXT_LENGTH=16384 ollama serve\nollama run qwen3:8b",
    )
  })

  it("ignores a non-positive context window", () => {
    expect(launchCommand("llamaCpp", "org/model:Q4_K_M", null, 0)).toBe(
      "llama-server -hf org/model:Q4_K_M --port 9931",
    )
  })
})

describe("localServerHint", () => {
  it("describes a llama.cpp provider with its launch command", () => {
    const hint = localServerHint(
      provider({ id: "llama-cpp", baseUrl: "http://127.0.0.1:9931/v1/" }),
      "ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M",
    )
    expect(hint).toEqual({
      kind: "llamaCpp",
      label: "Start llama-server",
      placeholder: "ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M",
      command: "llama-server -hf ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M --port 9931",
    })
  })

  it("still describes the provider before a model is typed", () => {
    const hint = localServerHint(provider({ id: "llama-cpp" }), "")
    expect(hint?.command).toBeNull()
    expect(hint?.label).toBe("Start llama-server")
  })

  it("returns nothing for a remote provider", () => {
    expect(localServerHint(provider({ id: "gemini" }), "gemini-4-neon")).toBeNull()
  })
})
