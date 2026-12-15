import type {
  HubAgentDto,
  HubApprovalKind,
  HubEnvRequestDto,
  HubEnvRequestKind,
  HubPermissionRequestDto,
  HubPermissionRequestKind,
  HubRunDto,
  InboxItemDto,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

export type AttentionKind =
  | "approval"
  | "question"
  | "permission"
  | "env"
  | "failed_run"
  | "stale_session"
  | "trust"

export type AttentionSeverity = "error" | "warning" | "info"

export interface AttentionItem {
  id: string
  kind: AttentionKind
  severity: AttentionSeverity
  workspace: string
  agentId: string
  agentName: string
  title: string
  detail: string
  createdAtMs: number
  sessionId: string | null
  requestId: string | null
  runId: string | null
  isSecret?: boolean
  approvalKind?: HubApprovalKind | null
  permissionKind?: HubPermissionRequestKind
  envKind?: HubEnvRequestKind
}

export interface AttentionInput {
  inbox?: ReadonlyArray<InboxItemDto>
  permissionRequests?: ReadonlyArray<HubPermissionRequestDto>
  envRequests?: ReadonlyArray<HubEnvRequestDto>
  runs?: ReadonlyArray<HubRunDto>
  agents?: ReadonlyArray<HubAgentDto>
  workspaces?: ReadonlyArray<WorkspaceOverviewDto>
}

export interface AttentionCounts {
  total: number
  byKind: Record<AttentionKind, number>
}

export const ATTENTION_KINDS: ReadonlyArray<AttentionKind> = [
  "approval",
  "question",
  "permission",
  "env",
  "failed_run",
  "stale_session",
  "trust",
]

export const ATTENTION_LABELS: Record<AttentionKind, string> = {
  approval: "Approvals",
  question: "Questions",
  permission: "Permissions",
  env: "Env requests",
  failed_run: "Failed runs",
  stale_session: "Stale sessions",
  trust: "Trust review",
}

const SEVERITY_RANK: Record<AttentionSeverity, number> = {
  error: 0,
  warning: 1,
  info: 2,
}

function clip(raw: string | null | undefined, max = 96): string {
  const text = (raw ?? "").replace(/\s+/g, " ").trim()
  if (!text) return ""
  return text.length <= max ? text : `${text.slice(0, max - 1)}…`
}

export function isPermissionOpen(
  status: HubPermissionRequestDto["status"],
): boolean {
  return status === "pending_orchestrator" || status === "escalated"
}

export function isEnvOpen(status: HubEnvRequestDto["status"]): boolean {
  return (
    status === "pending_orchestrator" ||
    status === "pending_user" ||
    status === "escalated"
  )
}

export function workspaceNeedsTrust(ws: WorkspaceOverviewDto): boolean {
  const d = ws.discovery
  return (
    d.mcp_trust === "needs_trust" ||
    d.hooks_trust === "needs_trust" ||
    d.tools_trust === "needs_trust" ||
    d.crons_trust === "needs_trust" ||
    d.connectors_trust === "needs_trust" ||
    d.hub_yml_trust === "needs_trust"
  )
}

function trustDetail(ws: WorkspaceOverviewDto): string {
  const d = ws.discovery
  const parts: string[] = []
  if (d.mcp_trust === "needs_trust") parts.push("MCP")
  if (d.hooks_trust === "needs_trust") parts.push("hooks")
  if (d.tools_trust === "needs_trust") parts.push("tools")
  if (d.crons_trust === "needs_trust") parts.push("crons")
  if (d.connectors_trust === "needs_trust") parts.push("connectors")
  if (d.hub_yml_trust === "needs_trust") parts.push("blueprint")
  return parts.length > 0
    ? `Untrusted project files: ${parts.join(", ")}.`
    : "Workspace needs a trust review."
}

export function countPendingRequests(
  input: AttentionInput,
  workspace: string | null,
): number {
  if (!workspace) return 0
  let total = 0
  for (const item of input.inbox ?? []) {
    if (item.workspace === workspace) total += 1
  }
  for (const req of input.permissionRequests ?? []) {
    if (req.workspace === workspace && isPermissionOpen(req.status)) total += 1
  }
  for (const req of input.envRequests ?? []) {
    if (req.workspace === workspace && isEnvOpen(req.status)) total += 1
  }
  return total
}

export function buildAttention(
  input: AttentionInput,
  workspace: string | null,
): AttentionItem[] {
  if (!workspace) return []

  const items: AttentionItem[] = []

  for (const item of input.inbox ?? []) {
    if (item.workspace !== workspace) continue
    const recovered = item.stale || item.interrupted
    const kind: AttentionKind = recovered
      ? "stale_session"
      : item.kind === "question"
        ? "question"
        : "approval"
    const question = item.questions?.[0]?.question
    const preview = item.preview
    items.push({
      id: `inbox:${item.session_id}:${item.request_id}`,
      kind,
      severity: "warning",
      workspace: item.workspace,
      agentId: item.agent_id,
      agentName: item.agent_name,
      title: clip(question || preview?.title || `${item.kind} requested`, 88),
      detail: clip(
        item.stale
          ? "Session is stale. Recover it to continue."
          : item.interrupted
            ? "Session was interrupted. Recover it to continue."
            : (preview?.detail ?? ""),
        160,
      ),
      createdAtMs: item.created_at_ms,
      sessionId: item.session_id,
      requestId: item.request_id,
      runId: item.run_id ?? null,
      approvalKind:
        kind === "approval" ? (item.approval_kind ?? null) : undefined,
    })
  }

  for (const req of input.permissionRequests ?? []) {
    if (req.workspace !== workspace || !isPermissionOpen(req.status)) continue
    const isNetwork = req.kind === "network"
    items.push({
      id: `permission:${req.id}`,
      kind: "permission",
      severity: req.status === "escalated" ? "warning" : "info",
      workspace: req.workspace,
      agentId: req.worker_id,
      agentName: req.worker_name,
      title: clip(
        isNetwork ? `Network egress: ${req.target}` : `${req.kind}: ${req.target}`,
        88,
      ),
      detail: clip(
        isNetwork
          ? req.reason || "No reason given."
          : `${req.requested_level} · ${req.reason || "No reason given."}`,
        160,
      ),
      createdAtMs: req.created_at_ms,
      sessionId: req.session_id,
      requestId: req.id,
      runId: null,
      permissionKind: req.kind,
    })
  }

  for (const req of input.envRequests ?? []) {
    if (req.workspace !== workspace || !isEnvOpen(req.status)) continue
    items.push({
      id: `env:${req.id}`,
      kind: "env",
      severity: req.status === "escalated" ? "warning" : "info",
      workspace: req.workspace,
      agentId: req.worker_id,
      agentName: req.worker_name,
      title: clip(`Needs ${req.key}`, 88),
      detail: clip(req.reason || "Worker requested an environment value.", 160),
      createdAtMs: req.created_at_ms,
      sessionId: req.session_id,
      requestId: req.id,
      runId: null,
      isSecret: req.is_secret,
      envKind: req.kind,
    })
  }

  const agents = input.agents ?? []
  const agentById = new Map(agents.map((a) => [a.id, a] as const))

  for (const run of input.runs ?? []) {
    if (run.state !== "failed" || run.dismissed_at_ms != null) continue
    const owner = agentById.get(run.agent_id)
    if (!owner || owner.workspace !== workspace) continue
    items.push({
      id: `run:${run.id}`,
      kind: "failed_run",
      severity: "error",
      workspace,
      agentId: run.agent_id,
      agentName: owner.name,
      title: clip(run.error || "Run failed", 88),
      detail: clip(run.prompt, 160),
      createdAtMs: run.ended_at_ms ?? run.started_at_ms,
      sessionId: run.session_id,
      requestId: null,
      runId: run.id,
    })
  }

  for (const ws of input.workspaces ?? []) {
    if (ws.workspace !== workspace || !workspaceNeedsTrust(ws)) continue
    items.push({
      id: `trust:${ws.workspace}`,
      kind: "trust",
      severity: "warning",
      workspace: ws.workspace,
      agentId: "",
      agentName: "",
      title: "Trust review needed",
      detail: clip(trustDetail(ws), 160),
      createdAtMs: 0,
      sessionId: null,
      requestId: null,
      runId: null,
    })
  }

  return items.sort((a, b) => {
    const rank = SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity]
    if (rank !== 0) return rank
    if (b.createdAtMs !== a.createdAtMs) return b.createdAtMs - a.createdAtMs
    return a.id.localeCompare(b.id)
  })
}

export function countAttention(
  input: AttentionInput,
  workspace: string | null,
): AttentionCounts {
  const byKind = Object.fromEntries(
    ATTENTION_KINDS.map((kind) => [kind, 0]),
  ) as Record<AttentionKind, number>
  const items = buildAttention(input, workspace)
  for (const item of items) {
    byKind[item.kind] += 1
  }
  return { total: items.length, byKind }
}

export function filterAttention(
  items: ReadonlyArray<AttentionItem>,
  kind: AttentionKind | null,
): AttentionItem[] {
  if (kind === null) return [...items]
  return items.filter((item) => item.kind === kind)
}
