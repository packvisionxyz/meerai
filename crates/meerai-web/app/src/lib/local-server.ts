import type { ProviderItemDto } from "@/protocol/generated"

export type LocalServerKind = "llamaCpp" | "ollama"

const LOCAL_SERVER_BY_PROVIDER: Record<string, LocalServerKind> = {
  "llama-cpp": "llamaCpp",
  ollama: "ollama",
}

const MODEL_PLACEHOLDER: Record<LocalServerKind, string> = {
  llamaCpp: "ggml-org/GLM-4.7-Flash-GGUF:Q4_K_M",
  ollama: "qwen3:8b",
}

const LAUNCH_LABEL: Record<LocalServerKind, string> = {
  llamaCpp: "Start llama-server",
  ollama: "Start Ollama",
}

const DEFAULT_LLAMA_CPP_PORT = 9931

export interface LocalServerHint {
  kind: LocalServerKind
  label: string
  placeholder: string
  command: string | null
}

export function localServerKind(
  provider: ProviderItemDto | null | undefined,
): LocalServerKind | null {
  if (!provider) return null
  return LOCAL_SERVER_BY_PROVIDER[provider.id] ?? null
}

function llamaCppPort(baseUrl: string | null | undefined): number {
  if (!baseUrl) return DEFAULT_LLAMA_CPP_PORT
  const match = /^[a-z]+:\/\/[^/]*:(\d+)/i.exec(baseUrl)
  if (!match) return DEFAULT_LLAMA_CPP_PORT
  const port = Number(match[1])
  return Number.isInteger(port) && port > 0 && port <= 65535
    ? port
    : DEFAULT_LLAMA_CPP_PORT
}

export function launchCommand(
  kind: LocalServerKind,
  model: string,
  baseUrl: string | null | undefined,
): string | null {
  const trimmed = model.trim()
  if (!trimmed) return null
  if (kind === "llamaCpp") {
    return `llama-server -hf ${trimmed} --port ${llamaCppPort(baseUrl)}`
  }
  return `ollama run ${trimmed}`
}

export function localServerHint(
  provider: ProviderItemDto | null | undefined,
  model: string,
): LocalServerHint | null {
  const kind = localServerKind(provider)
  if (!kind) return null
  return {
    kind,
    label: LAUNCH_LABEL[kind],
    placeholder: MODEL_PLACEHOLDER[kind],
    command: launchCommand(kind, model, provider?.baseUrl),
  }
}
