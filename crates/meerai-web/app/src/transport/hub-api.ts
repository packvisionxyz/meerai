import type {
  AckAllNotificationsRequest,
  AmendRunRequest,
  AnswerQuestionRequest,
  BlueprintImportResponse,
  BrowseDirectoriesResponse,
  ChatGptLoginStartResponse,
  CleanupWorkspaceRequest,
  CleanupWorkspaceResponse,
  ClearNotificationsRequest,
  ClearWorkspaceMcpAuthRequest,
  CompactHubMemoriesRequest,
  CompactHubMemoriesResponse,
  CompactSessionRequest,
  CompleteWorkspaceMcpAuthRequest,
  ContinueRunRequest,
  CopyProvidersFromAgentResponse,
  CreateAgentRequest,
  CreateTriggerRequest,
  CreateWorkspaceRequest,
  DecideApprovalRequest,
  DecideHubEnvRequest,
  DecidePermissionRequest,
  DeleteCustomProviderResponse,
  DeleteWorkspaceEnvRequest,
  DeleteWorkspaceLinkRequest,
  DeleteWorkspaceMcpRequest,
  DeleteWorkspaceSubagentRequest,
  DeleteWorkspaceToolRequest,
  EditQueuedRunRequest,
  ExportBlueprintRequest,
  ExportBlueprintResponse,
  GenerateInstructionsRequest,
  GenerateInstructionsResponse,
  HubAgentActivityDto,
  HubAgentDto,
  HubAgentThreadsResponse,
  HubEnvRequestDto,
  HubMemoriesResponse,
  HubMemoryDto,
  HubNotificationDto,
  HubPermissionRequestDto,
  HubRunDto,
  HubSessionEventsResponse,
  HubStatusDto,
  HubTaskDto,
  HubTriggerDto,
  HubWorkspaceLinkDto,
  ImportBlueprintRequest,
  InboxActionResponse,
  InboxItemDto,
  InstallWorkspaceConnectorPackRequest,
  PinHubMemoryRequest,
  PromptAttachmentDto,
  ProvideHubEnvRequest,
  ProvidersResponse,
  RegisterWorkspaceRequest,
  ResetWorkspaceResponse,
  RewindSessionRequest,
  RunNowRequest,
  RunStartedResponse,
  SaveCustomProviderRequest,
  SaveCustomProviderResponse,
  SaveHubMemoryRequest,
  SaveWorkspaceBoardRequest,
  SaveWorkspaceMcpCredentialsRequest,
  ConnectorActionRequest,
  ConnectorActionResponse,
  SaveWorkspaceConnectorRequest,
  TestWorkspaceConnectorRequest,
  TestWorkspaceConnectorResponse,
  DeleteWorkspaceConnectorRequest,
  TrustWorkspaceConnectorRequest,
  SeedStarterWorkersRequest,
  SeedStarterWorkersResponse,
  SetHubSessionModelRequest,
  SetHubSessionModeRequest,
  SetSamplingRequest,
  SetWorkspaceEnvRequest,
  StartWorkspaceMcpAuthRequest,
  StartWorkspaceMcpAuthResponse,
  SummarizeAndDeleteSessionRequest,
  SummarizeAndDeleteSessionResponse,
  ToggleTriggerRequest,
  ToggleWorkspaceMcpRequest,
  ToggleWorkspaceSubagentRequest,
  ToggleWorkspaceToolRequest,
  TriggerCreatedResponse,
  TrustWorkspaceRequest,
  UpdateAgentRequest,
  UpdateTriggerRequest,
  UpdateWorkspaceBudgetRequest,
  UpdateWorkspaceDirsRequest,
  UpdateWorkspaceModelsRequest,
  UpdateWorkspaceHoldRequest,
  UpdateWorkspaceNetworkRequest,
  UpsertTaskRequest,
  UpsertWorkspaceMcpRequest,
  UpsertWorkspaceSubagentRequest,
  UpsertWorkspaceToolRequest,
  WebhookTokenResponse,
  WorkerTemplateDto,
  WorkspaceBlueprintResponse,
  WorkspaceBoardResponse,
  WorkspaceCatalogDto,
  WorkspaceEnvEntryDto,
  WorkspaceFilesResponse,
  WorkspaceLinkRequest,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

import { apiRequest, formatApiError } from "./http.ts"

export type FetchImpl = typeof fetch

function opts(fetchImpl?: FetchImpl) {
  return fetchImpl ? { fetchImpl } : {}
}

export function fetchHubStatus(fetchImpl?: FetchImpl): Promise<HubStatusDto> {
  return apiRequest<HubStatusDto>("/api/hub/status", opts(fetchImpl))
}

export function fetchWorkspaces(
  fetchImpl?: FetchImpl,
): Promise<WorkspaceOverviewDto[]> {
  return apiRequest<WorkspaceOverviewDto[]>(
    "/api/hub/workspaces",
    opts(fetchImpl),
  )
}

export function fetchWorkspaceCatalog(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    `/api/hub/workspaces/catalog?workspace=${encodeURIComponent(workspace)}`,
    opts(fetchImpl),
  )
}

export function fetchHubWorkspaceFiles(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceFilesResponse> {
  return apiRequest<WorkspaceFilesResponse>(
    `/api/hub/workspaces/files?workspace=${encodeURIComponent(workspace)}`,
    opts(fetchImpl),
  )
}

export function fetchWorkspaceEnv(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceEnvEntryDto[]> {
  return apiRequest<WorkspaceEnvEntryDto[]>(
    `/api/hub/workspaces/env?workspace=${encodeURIComponent(workspace)}`,
    opts(fetchImpl),
  )
}

export function fetchHubAgents(
  workspace?: string,
  fetchImpl?: FetchImpl,
): Promise<HubAgentDto[]> {
  const qs = workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""
  return apiRequest<HubAgentDto[]>(`/api/hub/agents${qs}`, opts(fetchImpl))
}

export function fetchHubRuns(
  workspace?: string,
  limit = 200,
  fetchImpl?: FetchImpl,
): Promise<HubRunDto[]> {
  const params = new URLSearchParams()
  if (workspace) params.set("workspace", workspace)
  params.set("limit", String(limit))
  return apiRequest<HubRunDto[]>(
    `/api/hub/runs?${params.toString()}`,
    opts(fetchImpl),
  )
}

export function fetchHubTasks(
  workspace?: string,
  fetchImpl?: FetchImpl,
): Promise<HubTaskDto[]> {
  const qs = workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""
  return apiRequest<HubTaskDto[]>(`/api/hub/tasks${qs}`, opts(fetchImpl))
}

export function fetchHubTriggers(
  workspace?: string,
  fetchImpl?: FetchImpl,
): Promise<HubTriggerDto[]> {
  const qs = workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""
  return apiRequest<HubTriggerDto[]>(`/api/hub/triggers${qs}`, opts(fetchImpl))
}

export function fetchHubInbox(
  workspace?: string,
  fetchImpl?: FetchImpl,
): Promise<InboxItemDto[]> {
  const qs = workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""
  return apiRequest<InboxItemDto[]>(`/api/hub/inbox${qs}`, opts(fetchImpl))
}

export function fetchPermissionRequests(
  workspace?: string,
  fetchImpl?: FetchImpl,
): Promise<HubPermissionRequestDto[]> {
  const qs = workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""
  return apiRequest<HubPermissionRequestDto[]>(
    `/api/hub/permission-requests${qs}`,
    opts(fetchImpl),
  )
}

export function fetchEnvRequests(
  workspace?: string,
  fetchImpl?: FetchImpl,
): Promise<HubEnvRequestDto[]> {
  const qs = workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""
  return apiRequest<HubEnvRequestDto[]>(
    `/api/hub/env-requests${qs}`,
    opts(fetchImpl),
  )
}

export function fetchWorkspaceLinks(
  fetchImpl?: FetchImpl,
): Promise<HubWorkspaceLinkDto[]> {
  return apiRequest<HubWorkspaceLinkDto[]>(
    "/api/hub/workspace-links",
    opts(fetchImpl),
  )
}

export function fetchNotifications(
  fetchImpl?: FetchImpl,
): Promise<HubNotificationDto[]> {
  return apiRequest<HubNotificationDto[]>(
    "/api/hub/notifications",
    opts(fetchImpl),
  )
}

export function fetchHubProviders(
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>("/api/hub/providers", opts(fetchImpl))
}

export function fetchWorkerTemplates(
  fetchImpl?: FetchImpl,
): Promise<WorkerTemplateDto[]> {
  return apiRequest<WorkerTemplateDto[]>(
    "/api/hub/worker-templates",
    opts(fetchImpl),
  )
}

export function fetchHubActivity(
  workspace?: string,
  fetchImpl?: FetchImpl,
): Promise<HubAgentActivityDto[]> {
  const qs = workspace ? `?workspace=${encodeURIComponent(workspace)}` : ""
  return apiRequest<HubAgentActivityDto[]>(
    `/api/hub/activity${qs}`,
    opts(fetchImpl),
  )
}

export function browseHubDirs(
  path?: string,
  fetchImpl?: FetchImpl,
): Promise<BrowseDirectoriesResponse> {
  const qs = path ? `?path=${encodeURIComponent(path)}` : ""
  return apiRequest<BrowseDirectoriesResponse>(
    `/api/hub/fs/dirs${qs}`,
    opts(fetchImpl),
  )
}

export function fetchAgentThreads(
  agentId: string,
  fetchImpl?: FetchImpl,
): Promise<HubAgentThreadsResponse> {
  return apiRequest<HubAgentThreadsResponse>(
    `/api/hub/agents/${encodeURIComponent(agentId)}/threads`,
    opts(fetchImpl),
  )
}

export function fetchHubSessionEvents(
  sessionId: string,
  before?: number | null,
  limit = 100,
  fetchImpl?: FetchImpl,
): Promise<HubSessionEventsResponse> {
  const params = new URLSearchParams()
  if (before != null) params.set("before", String(before))
  params.set("limit", String(limit))
  return apiRequest<HubSessionEventsResponse>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/events?${params.toString()}`,
    opts(fetchImpl),
  )
}

export function registerWorkspace(
  body: RegisterWorkspaceRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceOverviewDto> {
  return apiRequest<WorkspaceOverviewDto>("/api/hub/workspaces", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function removeWorkspace(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>("/api/hub/workspaces/remove", {
    method: "POST",
    body: { workspace },
    ...opts(fetchImpl),
  })
}

export function createWorkspace(
  body: CreateWorkspaceRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceOverviewDto> {
  return apiRequest<WorkspaceOverviewDto>("/api/hub/workspaces/create", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function startWorkspace(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceOverviewDto> {
  return apiRequest<WorkspaceOverviewDto>("/api/hub/workspaces/start", {
    method: "POST",
    body: { workspace },
    ...opts(fetchImpl),
  })
}

export function stopWorkspace(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceOverviewDto> {
  return apiRequest<WorkspaceOverviewDto>("/api/hub/workspaces/stop", {
    method: "POST",
    body: { workspace },
    ...opts(fetchImpl),
  })
}

export function resetWorkspace(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<ResetWorkspaceResponse> {
  return apiRequest<ResetWorkspaceResponse>("/api/hub/workspaces/reset", {
    method: "POST",
    body: { workspace },
    ...opts(fetchImpl),
  })
}

export function cleanupWorkspace(
  body: CleanupWorkspaceRequest,
  fetchImpl?: FetchImpl,
): Promise<CleanupWorkspaceResponse> {
  return apiRequest<CleanupWorkspaceResponse>("/api/hub/workspaces/cleanup", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function deleteWorkspace(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>("/api/hub/workspaces/delete", {
    method: "POST",
    body: { workspace },
    ...opts(fetchImpl),
  })
}

export function generateInstructions(
  body: GenerateInstructionsRequest,
  fetchImpl?: FetchImpl,
): Promise<GenerateInstructionsResponse> {
  return apiRequest<GenerateInstructionsResponse>(
    "/api/hub/workspaces/instructions",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function trustWorkspace(
  body: TrustWorkspaceRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceOverviewDto> {
  return apiRequest<WorkspaceOverviewDto>("/api/hub/workspaces/trust", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function importBlueprint(
  body: ImportBlueprintRequest,
  fetchImpl?: FetchImpl,
): Promise<BlueprintImportResponse> {
  return apiRequest<BlueprintImportResponse>(
    "/api/hub/workspaces/import-blueprint",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function seedStarterWorkers(
  body: SeedStarterWorkersRequest,
  fetchImpl?: FetchImpl,
): Promise<SeedStarterWorkersResponse> {
  return apiRequest<SeedStarterWorkersResponse>(
    "/api/hub/workspaces/seed-workers",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function upsertWorkspaceMcp(
  body: UpsertWorkspaceMcpRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/mcp/upsert", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function toggleWorkspaceMcp(
  body: ToggleWorkspaceMcpRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/mcp/toggle", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function deleteWorkspaceMcp(
  body: DeleteWorkspaceMcpRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/mcp/delete", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function startWorkspaceMcpAuth(
  body: StartWorkspaceMcpAuthRequest,
  fetchImpl?: FetchImpl,
): Promise<StartWorkspaceMcpAuthResponse> {
  return apiRequest<StartWorkspaceMcpAuthResponse>(
    "/api/hub/workspaces/mcp/auth/start",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function completeWorkspaceMcpAuth(
  body: CompleteWorkspaceMcpAuthRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    "/api/hub/workspaces/mcp/auth/complete",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function saveWorkspaceMcpCredentials(
  body: SaveWorkspaceMcpCredentialsRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    "/api/hub/workspaces/mcp/auth/credentials",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function clearWorkspaceMcpAuth(
  body: ClearWorkspaceMcpAuthRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/mcp/auth/clear", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function upsertWorkspaceSubagent(
  body: UpsertWorkspaceSubagentRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    "/api/hub/workspaces/subagents/upsert",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function toggleWorkspaceSubagent(
  body: ToggleWorkspaceSubagentRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    "/api/hub/workspaces/subagents/toggle",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function deleteWorkspaceSubagent(
  body: DeleteWorkspaceSubagentRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    "/api/hub/workspaces/subagents/delete",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function upsertWorkspaceTool(
  body: UpsertWorkspaceToolRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/tools/upsert", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function toggleWorkspaceTool(
  body: ToggleWorkspaceToolRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/tools/toggle", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function deleteWorkspaceTool(
  body: DeleteWorkspaceToolRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/tools/delete", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function setWorkspaceEnv(
  body: SetWorkspaceEnvRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceEnvEntryDto> {
  return apiRequest<WorkspaceEnvEntryDto>("/api/hub/workspaces/env/set", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function deleteWorkspaceEnv(
  body: DeleteWorkspaceEnvRequest,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>("/api/hub/workspaces/env/delete", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function updateWorkspaceDirs(
  body: UpdateWorkspaceDirsRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/dirs", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function updateWorkspaceModels(
  body: UpdateWorkspaceModelsRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/models", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function updateWorkspaceBudget(
  body: UpdateWorkspaceBudgetRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/budget", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function updateWorkspaceNetwork(
  body: UpdateWorkspaceNetworkRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/network", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function updateWorkspaceHold(
  body: UpdateWorkspaceHoldRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/hold", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function saveWorkspaceConnector(
  body: SaveWorkspaceConnectorRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>("/api/hub/workspaces/connectors/save", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function testWorkspaceConnector(
  body: TestWorkspaceConnectorRequest,
  fetchImpl?: FetchImpl,
): Promise<TestWorkspaceConnectorResponse> {
  return apiRequest<TestWorkspaceConnectorResponse>(
    "/api/hub/workspaces/connectors/test",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function deleteWorkspaceConnector(
  body: DeleteWorkspaceConnectorRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    "/api/hub/workspaces/connectors/delete",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function trustWorkspaceConnector(
  body: TrustWorkspaceConnectorRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    "/api/hub/workspaces/connectors/trust",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function runWorkspaceConnectorAction(
  body: ConnectorActionRequest,
  fetchImpl?: FetchImpl,
): Promise<ConnectorActionResponse> {
  return apiRequest<ConnectorActionResponse>(
    "/api/hub/workspaces/connectors/action",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function installWorkspaceConnectorPack(
  body: InstallWorkspaceConnectorPackRequest,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceCatalogDto> {
  return apiRequest<WorkspaceCatalogDto>(
    "/api/hub/workspaces/connectors/install-pack",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function setWorkspaceLink(
  body: WorkspaceLinkRequest,
  fetchImpl?: FetchImpl,
): Promise<HubWorkspaceLinkDto> {
  return apiRequest<HubWorkspaceLinkDto>("/api/hub/workspace-links", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function deleteWorkspaceLink(
  body: DeleteWorkspaceLinkRequest,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>("/api/hub/workspace-links/delete", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function createHubAgent(
  body: CreateAgentRequest,
  fetchImpl?: FetchImpl,
): Promise<HubAgentDto> {
  return apiRequest<HubAgentDto>("/api/hub/agents", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function updateHubAgent(
  agentId: string,
  body: UpdateAgentRequest,
  fetchImpl?: FetchImpl,
): Promise<HubAgentDto> {
  return apiRequest<HubAgentDto>(
    `/api/hub/agents/${encodeURIComponent(agentId)}/update`,
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function pauseHubAgent(
  agentId: string,
  fetchImpl?: FetchImpl,
): Promise<HubAgentDto> {
  return apiRequest<HubAgentDto>(
    `/api/hub/agents/${encodeURIComponent(agentId)}/pause`,
    {
      method: "POST",
      body: {},
      ...opts(fetchImpl),
    },
  )
}

export function resumeHubAgent(
  agentId: string,
  fetchImpl?: FetchImpl,
): Promise<HubAgentDto> {
  return apiRequest<HubAgentDto>(
    `/api/hub/agents/${encodeURIComponent(agentId)}/resume`,
    {
      method: "POST",
      body: {},
      ...opts(fetchImpl),
    },
  )
}

export function deleteHubAgent(
  agentId: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>(
    `/api/hub/agents/${encodeURIComponent(agentId)}/delete`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export function runHubAgent(
  agentId: string,
  body: RunNowRequest,
  fetchImpl?: FetchImpl,
): Promise<RunStartedResponse> {
  return apiRequest<RunStartedResponse>(
    `/api/hub/agents/${encodeURIComponent(agentId)}/run`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function stopHubRun(
  runId: string,
  fetchImpl?: FetchImpl,
): Promise<HubRunDto> {
  return apiRequest<HubRunDto>(
    `/api/hub/runs/${encodeURIComponent(runId)}/stop`,
    {
      method: "POST",
      body: {},
      ...opts(fetchImpl),
    },
  )
}

export function editQueuedHubRun(
  runId: string,
  body: EditQueuedRunRequest,
  fetchImpl?: FetchImpl,
): Promise<HubRunDto> {
  return apiRequest<HubRunDto>(
    `/api/hub/runs/${encodeURIComponent(runId)}/queued-prompt`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function steerQueuedHubRun(
  runId: string,
  fetchImpl?: FetchImpl,
): Promise<HubRunDto> {
  return apiRequest<HubRunDto>(
    `/api/hub/runs/${encodeURIComponent(runId)}/steer-queued`,
    {
      method: "POST",
      body: {},
      ...opts(fetchImpl),
    },
  )
}

export function amendHubRun(
  runId: string,
  body: AmendRunRequest,
  fetchImpl?: FetchImpl,
): Promise<HubRunDto> {
  return apiRequest<HubRunDto>(
    `/api/hub/runs/${encodeURIComponent(runId)}/amend`,
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function continueHubRun(
  runId: string,
  body: ContinueRunRequest,
  fetchImpl?: FetchImpl,
): Promise<RunStartedResponse> {
  return apiRequest<RunStartedResponse>(
    `/api/hub/runs/${encodeURIComponent(runId)}/continue`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function submitHubSessionPrompt(
  sessionId: string,
  prompt: string,
  attachments?: ReadonlyArray<PromptAttachmentDto>,
  display?: string | null,
  fetchImpl?: FetchImpl,
): Promise<RunStartedResponse> {
  const body: Record<string, unknown> = { prompt }
  if (display) body.display = display
  if (attachments && attachments.length > 0) body.attachments = attachments
  return apiRequest<RunStartedResponse>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/prompt`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function compactHubSession(
  sessionId: string,
  body: CompactSessionRequest,
  fetchImpl?: FetchImpl,
): Promise<{ accepted: boolean }> {
  return apiRequest<{ accepted: boolean }>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/compact`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function rewindHubSession(
  sessionId: string,
  body: RewindSessionRequest,
  fetchImpl?: FetchImpl,
): Promise<{ restored_prompt?: string | null }> {
  return apiRequest<{ restored_prompt?: string | null }>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/rewind`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function cancelHubSession(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<{ accepted: boolean }> {
  return apiRequest<{ accepted: boolean }>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/cancel`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export function setHubSessionModel(
  sessionId: string,
  body: SetHubSessionModelRequest,
  fetchImpl?: FetchImpl,
): Promise<{ accepted: boolean }> {
  return apiRequest<{ accepted: boolean }>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/model`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function setHubSessionSampling(
  sessionId: string,
  body: SetSamplingRequest,
  fetchImpl?: FetchImpl,
): Promise<{ accepted: boolean }> {
  return apiRequest<{ accepted: boolean }>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/sampling`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function setHubSessionMode(
  sessionId: string,
  body: SetHubSessionModeRequest,
  fetchImpl?: FetchImpl,
): Promise<{ accepted: boolean }> {
  return apiRequest<{ accepted: boolean }>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/mode`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function upsertHubTask(
  body: UpsertTaskRequest,
  fetchImpl?: FetchImpl,
): Promise<HubTaskDto> {
  return apiRequest<HubTaskDto>("/api/hub/tasks", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function createHubTrigger(
  body: CreateTriggerRequest,
  fetchImpl?: FetchImpl,
): Promise<TriggerCreatedResponse> {
  return apiRequest<TriggerCreatedResponse>("/api/hub/triggers", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function toggleHubTrigger(
  triggerId: string,
  body: ToggleTriggerRequest,
  fetchImpl?: FetchImpl,
): Promise<HubTriggerDto> {
  return apiRequest<HubTriggerDto>(
    `/api/hub/triggers/${encodeURIComponent(triggerId)}/toggle`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function deleteHubTrigger(
  triggerId: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>(
    `/api/hub/triggers/${encodeURIComponent(triggerId)}/delete`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export function rotateWebhookToken(
  triggerId: string,
  fetchImpl?: FetchImpl,
): Promise<WebhookTokenResponse> {
  return apiRequest<WebhookTokenResponse>(
    `/api/hub/triggers/${encodeURIComponent(triggerId)}/rotate-token`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export function revokeWebhookToken(
  triggerId: string,
  fetchImpl?: FetchImpl,
): Promise<{ revoked: boolean }> {
  return apiRequest<{ revoked: boolean }>(
    `/api/hub/triggers/${encodeURIComponent(triggerId)}/revoke-token`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export function decideHubApproval(
  sessionId: string,
  requestId: string,
  body: DecideApprovalRequest,
  fetchImpl?: FetchImpl,
): Promise<InboxActionResponse> {
  return apiRequest<InboxActionResponse>(
    `/api/hub/inbox/${encodeURIComponent(sessionId)}/approvals/${encodeURIComponent(requestId)}`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function answerHubQuestion(
  sessionId: string,
  requestId: string,
  body: AnswerQuestionRequest,
  fetchImpl?: FetchImpl,
): Promise<InboxActionResponse> {
  return apiRequest<InboxActionResponse>(
    `/api/hub/inbox/${encodeURIComponent(sessionId)}/questions/${encodeURIComponent(requestId)}`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function decidePermissionRequest(
  requestId: string,
  body: DecidePermissionRequest,
  fetchImpl?: FetchImpl,
): Promise<HubPermissionRequestDto> {
  return apiRequest<HubPermissionRequestDto>(
    `/api/hub/permission-requests/${encodeURIComponent(requestId)}/decide`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function provideEnvRequest(
  requestId: string,
  body: ProvideHubEnvRequest,
  fetchImpl?: FetchImpl,
): Promise<HubEnvRequestDto> {
  return apiRequest<HubEnvRequestDto>(
    `/api/hub/env-requests/${encodeURIComponent(requestId)}/provide`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function decideEnvRequest(
  requestId: string,
  body: DecideHubEnvRequest,
  fetchImpl?: FetchImpl,
): Promise<HubEnvRequestDto> {
  return apiRequest<HubEnvRequestDto>(
    `/api/hub/env-requests/${encodeURIComponent(requestId)}/decide`,
    { method: "POST", body, ...opts(fetchImpl) },
  )
}

export function ackNotification(
  id: string,
  fetchImpl?: FetchImpl,
): Promise<{ acknowledged: boolean }> {
  return apiRequest<{ acknowledged: boolean }>(
    `/api/hub/notifications/${encodeURIComponent(id)}/ack`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export function ackAllNotifications(
  body: AckAllNotificationsRequest,
  fetchImpl?: FetchImpl,
): Promise<{ acknowledged: number }> {
  return apiRequest<{ acknowledged: number }>(
    "/api/hub/notifications/ack-all",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function clearNotifications(
  body: ClearNotificationsRequest,
  fetchImpl?: FetchImpl,
): Promise<{ cleared: number }> {
  return apiRequest<{ cleared: number }>("/api/hub/notifications/clear", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function copyProvidersFromAgent(
  fetchImpl?: FetchImpl,
): Promise<CopyProvidersFromAgentResponse> {
  return apiRequest<CopyProvidersFromAgentResponse>(
    "/api/hub/providers/copy-from-agent",
    {
      method: "POST",
      body: {},
      ...opts(fetchImpl),
    },
  )
}

export function resetHubVault(fetchImpl?: FetchImpl): Promise<{ ok: boolean }> {
  return apiRequest<{ ok: boolean }>("/api/hub/vault/reset", {
    method: "POST",
    body: {},
    ...opts(fetchImpl),
  })
}

export function setHubProviderApiKey(
  providerId: string,
  apiKey: string,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/hub/providers/${encodeURIComponent(providerId)}/api-key`,
    { method: "POST", body: { apiKey }, ...opts(fetchImpl) },
  )
}

export function setHubProviderBaseUrl(
  providerId: string,
  baseUrl: string | null,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/hub/providers/${encodeURIComponent(providerId)}/base-url`,
    { method: "POST", body: { baseUrl }, ...opts(fetchImpl) },
  )
}

export function setHubModelContextWindow(
  providerId: string,
  model: string,
  contextWindowTokens: number | null,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/hub/providers/${encodeURIComponent(providerId)}/context-window`,
    {
      method: "POST",
      body: { model, contextWindowTokens },
      ...opts(fetchImpl),
    },
  )
}

export function saveHubCustomProvider(
  body: SaveCustomProviderRequest,
  fetchImpl?: FetchImpl,
): Promise<SaveCustomProviderResponse> {
  return apiRequest<SaveCustomProviderResponse>("/api/hub/providers/custom", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function deleteHubCustomProvider(
  providerId: string,
  fetchImpl?: FetchImpl,
): Promise<DeleteCustomProviderResponse> {
  return apiRequest<DeleteCustomProviderResponse>(
    `/api/hub/providers/${encodeURIComponent(providerId)}`,
    { method: "DELETE", ...opts(fetchImpl) },
  )
}

export function removeHubProviderCredential(
  providerId: string,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/hub/providers/${encodeURIComponent(providerId)}/credential`,
    { method: "DELETE", ...opts(fetchImpl) },
  )
}

export function startHubChatGptLogin(
  providerId: string,
  fetchImpl?: FetchImpl,
): Promise<ChatGptLoginStartResponse> {
  return apiRequest<ChatGptLoginStartResponse>(
    `/api/hub/providers/${encodeURIComponent(providerId)}/chatgpt/start`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export function pasteHubChatGptLogin(
  providerId: string,
  attemptId: string,
  input: string,
  fetchImpl?: FetchImpl,
): Promise<ProvidersResponse> {
  return apiRequest<ProvidersResponse>(
    `/api/hub/providers/${encodeURIComponent(providerId)}/chatgpt/${encodeURIComponent(attemptId)}/paste`,
    { method: "POST", body: { input }, ...opts(fetchImpl) },
  )
}

export function cancelHubChatGptLogin(
  providerId: string,
  attemptId: string,
  fetchImpl?: FetchImpl,
): Promise<{ cancelled: boolean }> {
  return apiRequest<{ cancelled: boolean }>(
    `/api/hub/providers/${encodeURIComponent(providerId)}/chatgpt/${encodeURIComponent(attemptId)}/cancel`,
    { method: "POST", body: {}, ...opts(fetchImpl) },
  )
}

export function dismissNotification(
  id: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>(
    `/api/hub/notifications/${encodeURIComponent(id)}`,
    {
      method: "DELETE",
      ...opts(fetchImpl),
    },
  )
}

export function deleteHubSession(
  sessionId: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}`,
    {
      method: "DELETE",
      ...opts(fetchImpl),
    },
  )
}

export function deleteHubRun(
  runId: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>(
    `/api/hub/runs/${encodeURIComponent(runId)}`,
    {
      method: "DELETE",
      ...opts(fetchImpl),
    },
  )
}

export function dismissHubRun(
  runId: string,
  fetchImpl?: FetchImpl,
): Promise<HubRunDto> {
  return apiRequest<HubRunDto>(
    `/api/hub/runs/${encodeURIComponent(runId)}/dismiss`,
    {
      method: "POST",
      ...opts(fetchImpl),
    },
  )
}

export function deleteHubTask(
  taskId: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  return apiRequest<{ deleted: boolean }>(
    `/api/hub/tasks/${encodeURIComponent(taskId)}`,
    {
      method: "DELETE",
      ...opts(fetchImpl),
    },
  )
}

export type SaveWorkspaceBoardResult =
  | { ok: true; data: WorkspaceBoardResponse }
  | { ok: false; conflict: WorkspaceBoardResponse }

export type ExportBlueprintResult =
  | { ok: true; data: ExportBlueprintResponse }
  | { ok: false; conflict: WorkspaceBlueprintResponse }

async function postJsonWithConflict<TOk, TConflict>(
  path: string,
  body: unknown,
  fetchImpl?: FetchImpl,
): Promise<{ ok: true; data: TOk } | { ok: false; conflict: TConflict }> {
  const fetchFn = fetchImpl ?? globalThis.fetch.bind(globalThis)
  const response = await fetchFn(path, {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  })
  const text = await response.text()
  if (response.status === 409) {
    return { ok: false, conflict: JSON.parse(text) as TConflict }
  }
  if (!response.ok) {
    throw formatApiError(response.status, text)
  }
  return { ok: true, data: JSON.parse(text) as TOk }
}

export function updateHubTrigger(
  triggerId: string,
  body: Partial<UpdateTriggerRequest>,
  fetchImpl?: FetchImpl,
): Promise<HubTriggerDto> {
  return apiRequest<HubTriggerDto>(
    `/api/hub/triggers/${encodeURIComponent(triggerId)}/update`,
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function fetchWorkspaceBoard(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceBoardResponse> {
  return apiRequest<WorkspaceBoardResponse>(
    `/api/hub/workspaces/board?workspace=${encodeURIComponent(workspace)}`,
    { method: "GET", ...opts(fetchImpl) },
  )
}

export function saveWorkspaceBoard(
  body: SaveWorkspaceBoardRequest,
  fetchImpl?: FetchImpl,
): Promise<SaveWorkspaceBoardResult> {
  return postJsonWithConflict<WorkspaceBoardResponse, WorkspaceBoardResponse>(
    "/api/hub/workspaces/board",
    body,
    fetchImpl,
  )
}

export function fetchWorkspaceBlueprint(
  workspace: string,
  fetchImpl?: FetchImpl,
): Promise<WorkspaceBlueprintResponse> {
  return apiRequest<WorkspaceBlueprintResponse>(
    `/api/hub/workspaces/blueprint?workspace=${encodeURIComponent(workspace)}`,
    { method: "GET", ...opts(fetchImpl) },
  )
}

export function exportWorkspaceBlueprint(
  body: ExportBlueprintRequest,
  fetchImpl?: FetchImpl,
): Promise<ExportBlueprintResult> {
  return postJsonWithConflict<
    ExportBlueprintResponse,
    WorkspaceBlueprintResponse
  >("/api/hub/workspaces/blueprint/export", body, fetchImpl)
}

export function fetchWorkspaceMemories(
  workspace: string,
  query?: string,
  fetchImpl?: FetchImpl,
): Promise<HubMemoriesResponse> {
  const params = new URLSearchParams({ workspace })
  const trimmedQuery = query?.trim()
  if (trimmedQuery) {
    params.set("query", trimmedQuery)
  }
  return apiRequest<HubMemoriesResponse>(
    `/api/hub/workspaces/memories?${params.toString()}`,
    { method: "GET", ...opts(fetchImpl) },
  )
}

export function saveWorkspaceMemory(
  body: SaveHubMemoryRequest,
  fetchImpl?: FetchImpl,
): Promise<HubMemoryDto> {
  return apiRequest<HubMemoryDto>("/api/hub/workspaces/memories", {
    method: "POST",
    body,
    ...opts(fetchImpl),
  })
}

export function pinWorkspaceMemory(
  memoryId: string,
  body: PinHubMemoryRequest,
  fetchImpl?: FetchImpl,
): Promise<HubMemoryDto> {
  return apiRequest<HubMemoryDto>(
    `/api/hub/workspaces/memories/${encodeURIComponent(memoryId)}/pin`,
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function deleteWorkspaceMemory(
  workspace: string,
  memoryId: string,
  fetchImpl?: FetchImpl,
): Promise<{ deleted: boolean }> {
  const params = new URLSearchParams({ workspace })
  return apiRequest<{ deleted: boolean }>(
    `/api/hub/workspaces/memories/${encodeURIComponent(memoryId)}?${params.toString()}`,
    { method: "DELETE", ...opts(fetchImpl) },
  )
}

export function compactWorkspaceMemories(
  body: CompactHubMemoriesRequest,
  fetchImpl?: FetchImpl,
): Promise<CompactHubMemoriesResponse> {
  return apiRequest<CompactHubMemoriesResponse>(
    "/api/hub/workspaces/memories/compact",
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}

export function summarizeAndDeleteHubSession(
  sessionId: string,
  body: SummarizeAndDeleteSessionRequest = { focus: null },
  fetchImpl?: FetchImpl,
): Promise<SummarizeAndDeleteSessionResponse> {
  return apiRequest<SummarizeAndDeleteSessionResponse>(
    `/api/hub/sessions/${encodeURIComponent(sessionId)}/summarize-delete`,
    {
      method: "POST",
      body,
      ...opts(fetchImpl),
    },
  )
}
