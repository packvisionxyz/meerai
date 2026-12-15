import type {
  ApprovalDecisionRequest,
  BlobResponse,
  ChatGptLoginStartResponse,
  ContextBreakdownDto,
  CreateSessionRequest,
  CreateSessionResponse,
  DefinitionsDiagnosticsDto,
  DeleteCustomProviderResponse,
  FileChangeDto,
  FileDiffResponse,
  FsListResponse,
  HostActionResponse,
  McpAuthActionResponse,
  McpAuthClearRequest,
  McpAuthStatusResponse,
  McpAuthStoreRequest,
  McpOAuthCompleteRequest,
  McpOAuthStartResponse,
  MemoriesResponse,
  PacksResponse,
  ProvidersResponse,
  QuestionAnswerRequest,
  ReloadResponse,
  RewindRequest,
  RewindResponse,
  RoutesResponse,
  RunShellResponse,
  SaveCustomProviderRequest,
  SaveCustomProviderResponse,
  SearchModeDto,
  SessionHistoryResponse,
  SessionSummaryDto,
  SetModelRequest,
  SetModelResponse,
  SetModeRequest,
  SetSamplingRequest,
  SetSamplingResponse,
  SubmitPromptRequest,
  SubmitPromptResponse,
  UpdateSettingsRequest,
  WorkspaceFilesResponse,
  WorkspacePreviewResponse,
  WorkspaceSearchResponse,
} from "@/protocol/generated"

import { apiRequest } from "./http.ts"

export type FetchImpl = typeof fetch

function opts(fetchImpl?: FetchImpl) {
  return fetchImpl ? { fetchImpl } : {}
}

export async function createSession(
  body: CreateSessionRequest = {},
  fetchImpl?: FetchImpl,
): Promise<CreateSessionResponse> {
  return apiRequest<CreateSessionResponse>("/api/sessions", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export async function openSession(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<CreateSessionResponse> {
  return apiRequest<CreateSessionResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/open`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export async function activateSession(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/activate`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export async function closeSession(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/close`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export async function deleteSession(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}`,
    { method: "DELETE", ...opts(fetchImpl) },
  )
}

export async function forkSession(
  sessionId: string,
  turnId?: string | null,
  fetchImpl?: FetchImpl,
): Promise<CreateSessionResponse> {
  return apiRequest<CreateSessionResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/fork`,
    { method: "POST", body: turnId ? { turnId } : {}, ...opts(fetchImpl) },
  )
}

export async function btwSession(
  sessionId: string,
  text?: string | null,
  fetchImpl?: FetchImpl,
): Promise<CreateSessionResponse> {
  return apiRequest<CreateSessionResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/btw`,
    { method: "POST", body: text ? { text } : {}, ...opts(fetchImpl) },
  )
}

export async function switchWorkspace(
  sessionId: string,
  path: string,
  fetchImpl?: FetchImpl,
): Promise<{ session: SessionSummaryDto }> {
  return apiRequest<{ session: SessionSummaryDto }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/workspace`,
    { method: "POST", body: { path }, ...opts(fetchImpl) },
  )
}

export async function fetchSessionsHistory(
  fetchImpl?: FetchImpl,
): Promise<SessionHistoryResponse> {
  return apiRequest<SessionHistoryResponse>(
    "/api/sessions/history",
    opts(fetchImpl),
  )
}

export async function fetchSessionContext(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<ContextBreakdownDto> {
  return apiRequest<ContextBreakdownDto>(
    `/api/sessions/${encodeURIComponent(sessionId)}/context`,
    opts(fetchImpl),
  )
}

export async function fetchSessionBlob(
  sessionId: string,
  key: string,
  fetchImpl?: FetchImpl,
): Promise<BlobResponse> {
  return apiRequest<BlobResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/blobs/${encodeURIComponent(key)}`,
    opts(fetchImpl),
  )
}

export async function submitPrompt(
  sessionId: string,
  body: SubmitPromptRequest,
  fetchImpl?: FetchImpl,
): Promise<SubmitPromptResponse> {
  return apiRequest<SubmitPromptResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/prompt`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export async function steerPrompt(
  sessionId: string,
  body: SubmitPromptRequest,
  fetchImpl?: FetchImpl,
): Promise<SubmitPromptResponse> {
  return apiRequest<SubmitPromptResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/steer`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export async function cancelSession(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/cancel`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export async function compactSession(
  sessionId: string,
  focus: string | null = null,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/compact`,
    { method: "POST", body: { focus }, ...opts(fetchImpl) },
  )
}

export async function resetSession(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/reset`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export async function rewindSession(
  sessionId: string,
  body: RewindRequest,
  fetchImpl?: FetchImpl,
): Promise<RewindResponse> {
  return apiRequest<RewindResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/rewind`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export async function runShell(
  sessionId: string,
  command: string,
  runId?: string | null,
  fetchImpl?: FetchImpl,
): Promise<RunShellResponse> {
  return apiRequest<RunShellResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/shell`,
    {
      method: "POST",
      body: { command, runId: runId ?? null },
      ...opts(fetchImpl),
    },
  )
}

export async function setModel(
  sessionId: string,
  body: SetModelRequest,
  fetchImpl?: FetchImpl,
): Promise<SetModelResponse> {
  return apiRequest<SetModelResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/model`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export async function setSampling(
  sessionId: string,
  body: SetSamplingRequest,
  fetchImpl?: FetchImpl,
): Promise<SetSamplingResponse> {
  return apiRequest<SetSamplingResponse>(
    `/api/sessions/${encodeURIComponent(sessionId)}/sampling`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export async function setMode(
  sessionId: string,
  body: SetModeRequest,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/mode`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export async function applyAgent(
  sessionId: string,
  name: string,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/apply-agent`,
    { method: "POST", body: { name }, ...opts(fetchImpl) },
  )
}

export async function applySkill(
  sessionId: string,
  name: string,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/apply-skill`,
    { method: "POST", body: { name }, ...opts(fetchImpl) },
  )
}

export async function decideApproval(
  sessionId: string,
  requestId: string,
  body: ApprovalDecisionRequest,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/approvals/${encodeURIComponent(requestId)}`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export async function answerQuestion(
  sessionId: string,
  requestId: string,
  body: QuestionAnswerRequest,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>(
    `/api/sessions/${encodeURIComponent(sessionId)}/questions/${encodeURIComponent(requestId)}`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export async function fetchWorkspaceFiles(
  fetchImpl?: FetchImpl,
): Promise<WorkspaceFilesResponse> {
  return apiRequest<WorkspaceFilesResponse>(
    "/api/workspace/files",
    opts(fetchImpl),
  )
}

export async function listFsEntries(
  path?: string,
  fetchImpl?: FetchImpl,
): Promise<FsListResponse> {
  const qs = path ? `?path=${encodeURIComponent(path)}` : ""
  return apiRequest<FsListResponse>(`/api/fs/list${qs}`, opts(fetchImpl))
}

export async function searchWorkspace(
  mode: SearchModeDto,
  query: string,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceSearchResponse> {
  const qs = `mode=${encodeURIComponent(mode)}&q=${encodeURIComponent(query)}`
  return apiRequest<WorkspaceSearchResponse>(
    `/api/workspace/search?${qs}`,
    opts(fetchImpl),
  )
}

export async function previewWorkspace(
  path: string,
  line = 1,
  height = 24,
  fetchImpl?: FetchImpl,
): Promise<WorkspacePreviewResponse> {
  const qs = `path=${encodeURIComponent(path)}&line=${encodeURIComponent(String(line))}&height=${encodeURIComponent(String(height))}`
  return apiRequest<WorkspacePreviewResponse>(
    `/api/workspace/preview?${qs}`,
    opts(fetchImpl),
  )
}

export async function fetchWorkspaceChanges(
  fetchImpl?: FetchImpl,
): Promise<FileChangeDto[]> {
  return apiRequest<FileChangeDto[]>("/api/workspace/changes", opts(fetchImpl))
}

export async function stageWorkspaceFile(
  path: string,
  stage: boolean,
  fetchImpl?: FetchImpl,
): Promise<FileChangeDto[]> {
  return apiRequest<FileChangeDto[]>("/api/workspace/stage", {
    method: "POST",
    body: { path, stage },
    ...opts(fetchImpl),
  })
}

export async function revealWorkspace(
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>("/api/workspace/reveal", opts(fetchImpl))
}

export async function fetchWorkspaceDiff(
  path: string,
  status = "M",
  fetchImpl?: FetchImpl,
): Promise<FileDiffResponse> {
  const qs = `path=${encodeURIComponent(path)}&status=${encodeURIComponent(status)}`
  return apiRequest<FileDiffResponse>(
    `/api/workspace/diff?${qs}`,
    opts(fetchImpl),
  )
}

export async function runHostAction(
  command: string,
  fetchImpl?: FetchImpl,
): Promise<HostActionResponse> {
  return apiRequest<HostActionResponse>("/api/actions", {
    method: "POST",
    body: { command },
    ...opts(fetchImpl),
  })
}

export async function updateSettings(
  body: UpdateSettingsRequest,
  fetchImpl?: FetchImpl,
): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>("/api/settings", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export async function reloadHost(
  fetchImpl?: FetchImpl,
): Promise<ReloadResponse> {
  return apiRequest<ReloadResponse>("/api/reload", {
    method: "POST",
    body: {},
    ...opts(fetchImpl),
  })
}

export async function fetchProviders(
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>("/api/providers", opts(fetchImpl))
}

export async function setProviderApiKey(
  providerId: string,
  apiKey: string,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/providers/${encodeURIComponent(providerId)}/api-key`,
    { method: "POST", body: { apiKey }, ...opts(fetchImpl) },
  )
}

export async function setProviderBaseUrl(
  providerId: string,
  baseUrl: string | null,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/providers/${encodeURIComponent(providerId)}/base-url`,
    { method: "POST", body: { baseUrl }, ...opts(fetchImpl) },
  )
}

export async function setModelContextWindow(
  providerId: string,
  model: string,
  contextWindowTokens: number | null,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/providers/${encodeURIComponent(providerId)}/context-window`,
    {
      method: "POST",
      body: { model, contextWindowTokens },
      ...opts(fetchImpl),
    },
  )
}

export async function saveCustomProvider(
  body: SaveCustomProviderRequest,
  fetchImpl?: FetchImpl,
): Promise<SaveCustomProviderResponse> {
  return apiRequest<SaveCustomProviderResponse>("/api/providers/custom", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export async function deleteCustomProvider(
  providerId: string,
  fetchImpl?: FetchImpl,
): Promise<DeleteCustomProviderResponse> {
  return apiRequest<DeleteCustomProviderResponse>(
    `/api/providers/${encodeURIComponent(providerId)}`,
    { method: "DELETE", ...opts(fetchImpl) },
  )
}

export async function removeProviderCredential(
  providerId: string,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/providers/${encodeURIComponent(providerId)}/credential`,
    { method: "DELETE", ...opts(fetchImpl) },
  )
}

export async function startChatGptLogin(
  providerId: string,
  fetchImpl?: FetchImpl,
): Promise<ChatGptLoginStartResponse> {
  return apiRequest<ChatGptLoginStartResponse>(
    `/api/providers/${encodeURIComponent(providerId)}/chatgpt/start`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export async function pasteChatGptLogin(
  providerId: string,
  attemptId: string,
  input: string,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/providers/${encodeURIComponent(providerId)}/chatgpt/${encodeURIComponent(attemptId)}/paste`,
    { method: "POST", body: { input }, ...opts(fetchImpl) },
  )
}

export async function cancelChatGptLogin(
  providerId: string,
  attemptId: string,
  fetchImpl?: FetchImpl,
): Promise<{ cancelled: boolean }> {
  return apiRequest<{ cancelled: boolean }>(
    `/api/providers/${encodeURIComponent(providerId)}/chatgpt/${encodeURIComponent(attemptId)}/cancel`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export async function fetchMemories(
  query = "",
  fetchImpl?: FetchImpl,
): Promise<MemoriesResponse> {
  const qs = query ? `?query=${encodeURIComponent(query)}` : ""
  return apiRequest<MemoriesResponse>(`/api/memories${qs}`, opts(fetchImpl))
}

export async function fetchRoutes(
  fetchImpl?: FetchImpl,
): Promise<RoutesResponse> {
  return apiRequest<RoutesResponse>("/api/routes", opts(fetchImpl))
}

export async function fetchPacks(
  fetchImpl?: FetchImpl,
): Promise<PacksResponse> {
  return apiRequest<PacksResponse>("/api/packs", opts(fetchImpl))
}

export async function fetchDefinitionsDiagnostics(
  fetchImpl?: FetchImpl,
): Promise<DefinitionsDiagnosticsDto> {
  return apiRequest<DefinitionsDiagnosticsDto>(
    "/api/definitions/diagnostics",
    opts(fetchImpl),
  )
}

export async function fetchMcpAuthStatus(
  server?: string,
  refresh = true,
  fetchImpl?: FetchImpl,
): Promise<McpAuthStatusResponse> {
  const params = new URLSearchParams()
  if (server) params.set("server", server)
  params.set("refresh", String(refresh))
  return apiRequest<McpAuthStatusResponse>(
    `/api/mcp/auth/status?${params.toString()}`,
    opts(fetchImpl),
  )
}

export async function startMcpOAuth(
  server: string,
  fetchImpl?: FetchImpl,
): Promise<McpOAuthStartResponse> {
  return apiRequest<McpOAuthStartResponse>("/api/mcp/auth/start", {
    method: "POST",
    body: { server },
    ...opts(fetchImpl),
  })
}

export async function completeMcpOAuth(
  body: McpOAuthCompleteRequest,
  fetchImpl?: FetchImpl,
): Promise<McpAuthActionResponse> {
  return apiRequest<McpAuthActionResponse>("/api/mcp/auth/complete", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export async function storeMcpCredentials(
  body: McpAuthStoreRequest,
  fetchImpl?: FetchImpl,
): Promise<McpAuthActionResponse> {
  return apiRequest<McpAuthActionResponse>("/api/mcp/auth/credentials", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export async function clearMcpAuth(
  body: McpAuthClearRequest,
  fetchImpl?: FetchImpl,
): Promise<McpAuthActionResponse> {
  return apiRequest<McpAuthActionResponse>("/api/mcp/auth/clear", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}
