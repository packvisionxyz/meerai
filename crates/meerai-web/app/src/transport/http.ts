import type {
  ApiError,
  SessionDetailDto,
  SnapshotResponse,
} from "@/protocol/generated"

export class HttpApiError extends Error {
  readonly status: number
  readonly code: string | null

  constructor(status: number, message: string, code: string | null = null) {
    super(message)
    this.name = "HttpApiError"
    this.status = status
    this.code = code
  }
}

export type FetchLike = (input: string, init?: RequestInit) => Promise<Response>

function isApiErrorPayload(value: unknown): value is ApiError {
  return (
    value !== null &&
    typeof value === "object" &&
    "message" in value &&
    typeof (value as ApiError).message === "string"
  )
}

export function formatApiError(status: number, bodyText: string): HttpApiError {
  if (bodyText.trim().length > 0) {
    try {
      const parsed: unknown = JSON.parse(bodyText)
      if (isApiErrorPayload(parsed)) {
        return new HttpApiError(status, parsed.message, parsed.code ?? null)
      }
    } catch {
      return new HttpApiError(status, `${status}: ${bodyText}`)
    }
  }
  return new HttpApiError(status, `HTTP ${status}`)
}

export interface ApiRequestOptions {
  method?: "GET" | "POST" | "PUT" | "DELETE"
  body?: unknown
  signal?: AbortSignal
  fetchImpl?: FetchLike
}

export async function apiRequest<T>(
  path: string,
  options: ApiRequestOptions = {},
): Promise<T> {
  const method = options.method ?? "GET"
  const fetchFn = options.fetchImpl ?? globalThis.fetch.bind(globalThis)
  const headers = new Headers()
  const needsJsonHeader =
    method === "POST" ||
    method === "PUT" ||
    method === "DELETE" ||
    options.body !== undefined
  if (needsJsonHeader) {
    headers.set("Content-Type", "application/json")
  }

  const response = await fetchFn(path, {
    method,
    credentials: "same-origin",
    headers,
    body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
    signal: options.signal,
  })

  const text = await response.text()
  if (!response.ok) {
    throw formatApiError(response.status, text)
  }
  if (!text) {
    return undefined as T
  }
  return JSON.parse(text) as T
}

export function fetchSnapshot(
  fetchImpl?: FetchLike,
  signal?: AbortSignal,
): Promise<SnapshotResponse> {
  return apiRequest<SnapshotResponse>("/api/snapshot", {
    method: "GET",
    fetchImpl,
    signal,
  })
}

export function fetchSessionDetail(
  sessionId: string,
  fetchImpl?: FetchLike,
  signal?: AbortSignal,
): Promise<SessionDetailDto> {
  const encoded = encodeURIComponent(sessionId)
  return apiRequest<SessionDetailDto>(`/api/sessions/${encoded}`, {
    method: "GET",
    fetchImpl,
    signal,
  })
}
