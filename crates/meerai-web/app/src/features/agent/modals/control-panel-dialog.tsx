import {
  Add01Icon,
  Delete02Icon,
  Layers01Icon,
  PinIcon,
  RefreshIcon,
  ShieldCheckIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type {
  ContextBreakdownDto,
  DefinitionsDiagnosticsDto,
  LoopDto,
  MemoryDto,
  PackDto,
  RouteDto,
} from "@/protocol/generated"
import type { ControlPanelTab } from "@/state/workbench-reducer.ts"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { EmptyPanel } from "@/components/empty-panel.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Badge } from "@/components/ui/badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { Input } from "@/components/ui/input.tsx"
import { Progress } from "@/components/ui/progress.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import {
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@/components/ui/tabs.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { executeHostCommand } from "@/features/agent/use-agent-actions.ts"
import {
  compactSession,
  fetchDefinitionsDiagnostics,
  fetchMemories,
  fetchPacks,
  fetchRoutes,
  fetchSessionBlob,
  fetchSessionContext,
} from "@/transport/agent-api.ts"

export interface ControlPanelDialogProps {
  open: boolean
  sessionId: string | null
  initialTab: ControlPanelTab
  context: ContextBreakdownDto | null
  loopState: LoopDto | null
  onClose: () => void
}

export function ControlPanelDialog({
  open,
  sessionId,
  initialTab,
  context: liveContext,
  loopState,
  onClose,
}: ControlPanelDialogProps) {
  const [tab, setTab] = useState<ControlPanelTab>(initialTab)
  const [contextSnap, setContextSnap] = useState<ContextBreakdownDto | null>(
    liveContext,
  )
  const [blobText, setBlobText] = useState<{
    key: string
    content: string
  } | null>(null)
  const [summaryFocus, setSummaryFocus] = useState("")
  const [memories, setMemories] = useState<MemoryDto[]>([])
  const [memQuery, setMemQuery] = useState("")
  const [memTitle, setMemTitle] = useState("")
  const [memBody, setMemBody] = useState("")
  const [compactOpen, setCompactOpen] = useState(false)
  const [compactIncludePinned, setCompactIncludePinned] = useState(false)
  const [routes, setRoutes] = useState<RouteDto[]>([])
  const [packs, setPacks] = useState<PackDto[]>([])
  const [diagnostics, setDiagnostics] =
    useState<DefinitionsDiagnosticsDto | null>(null)
  const [packUri, setPackUri] = useState("")
  const [subName, setSubName] = useState("")
  const [subAgent, setSubAgent] = useState("")
  const [subTask, setSubTask] = useState("")
  const [subModel, setSubModel] = useState("")
  const [subMode, setSubMode] = useState("")
  const [subSteps, setSubSteps] = useState("")
  const [subTokens, setSubTokens] = useState("")
  const [subCost, setSubCost] = useState("")
  const [subTools, setSubTools] = useState("")
  const [statusMsg, setStatusMsg] = useState<string | null>(null)

  useEffect(() => {
    if (open) setTab(initialTab)
  }, [open, initialTab])

  useEffect(() => {
    setContextSnap(liveContext)
  }, [liveContext])

  const loadTabData = async (target: ControlPanelTab) => {
    if (target === "context" && sessionId) {
      await fetchSessionContext(sessionId)
        .then(setContextSnap)
        .catch(() => {})
    } else if (target === "memory") {
      await fetchMemories(memQuery)
        .then((r) => setMemories(r.memories))
        .catch(() => {})
    } else if (target === "routing") {
      await fetchRoutes()
        .then((r) => setRoutes(r.routes))
        .catch(() => {})
    } else if (target === "packs") {
      await Promise.allSettled([
        fetchPacks().then((r) => setPacks(r.packs)),
        fetchDefinitionsDiagnostics().then(setDiagnostics),
      ])
    }
  }

  useEffect(() => {
    if (!open) return
    void loadTabData(tab)
  }, [open, tab, sessionId])

  if (!open) return null

  const ctx = contextSnap ?? liveContext
  const ctxPct =
    ctx && ctx.contextWindowTokens > 0
      ? Math.min(
          100,
          Math.round(
            (ctx.estimatedTotalTokens / ctx.contextWindowTokens) * 100,
          ),
        )
      : 0

  const runActionAndRefresh = async (
    cmd: string,
    refreshTab: ControlPanelTab,
  ): Promise<string | null> => {
    const out = await executeHostCommand(cmd)
    if (out) setStatusMsg(out)
    await loadTabData(refreshTab)
    return out
  }

  const spawnSubagent = async () => {
    if (!subTask.trim()) return
    const agent = subAgent.trim() || "explore"
    const parts = ["/subagent", agent]
    if (subName.trim()) parts.push("--name", subName.trim())
    if (subModel.trim()) parts.push("--model", subModel.trim())
    if (subMode.trim()) parts.push("--mode", subMode.trim())
    if (subSteps.trim()) parts.push("--steps", subSteps.trim())
    if (subTokens.trim()) parts.push("--tokens", subTokens.trim())
    if (subCost.trim()) parts.push("--cost", subCost.trim())
    if (subTools.trim()) parts.push("--tools", subTools.trim())
    parts.push(subTask.trim())
    const out = await runActionAndRefresh(parts.join(" "), "subagent")
    if (out !== null) setSubTask("")
  }

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-4xl!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={Layers01Icon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>Control Panel</DialogTitle>
          </div>
          <DialogDescription>
            Inspect context, autonomous loop, persistent memories, routing,
            packs, and subagents.
          </DialogDescription>
        </DialogHeader>

        <Tabs
          value={tab}
          onValueChange={(v) => setTab(v as ControlPanelTab)}
          className="flex min-h-95 flex-1 flex-col overflow-hidden"
        >
          <div className="flex items-center justify-between gap-2 overflow-x-auto">
            <TabsList>
              <TabsTrigger value="context">Context</TabsTrigger>
              <TabsTrigger value="loop">Loop</TabsTrigger>
              <TabsTrigger value="memory">Memory</TabsTrigger>
              <TabsTrigger value="routing">Routing</TabsTrigger>
              <TabsTrigger value="packs">Packs & Defs</TabsTrigger>
              <TabsTrigger value="subagent">Subagent</TabsTrigger>
            </TabsList>
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              aria-label="Refresh panel"
              onClick={() => void loadTabData(tab)}
            >
              <HugeiconsIcon
                icon={RefreshIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            </Button>
          </div>

          <div className="max-h-[58svh] min-h-0 flex-1 overflow-y-auto pt-3 pr-1 text-xs">
            <TabsContent value="context" className="space-y-3.5">
              {ctx ? (
                <>
                  {ctx.contextWindowTokens > 0 && (
                    <div className="border-hairline bg-surface-subtle/60 rounded-2xl border p-3">
                      <Progress value={ctxPct} className="gap-1.5">
                        <span className="text-muted-foreground text-2xs font-medium">
                          Context usage
                        </span>
                        <span className="text-foreground text-2xs ml-auto font-mono tabular-nums">
                          {ctxPct}%
                        </span>
                      </Progress>
                    </div>
                  )}

                  <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                    <div className="border-hairline bg-surface-subtle/60 rounded-2xl border p-3">
                      <div className="text-faint text-2xs">Estimated total</div>
                      <div className="mt-0.5 font-mono font-medium tabular-nums">
                        {ctx.estimatedTotalTokens.toLocaleString()} /{" "}
                        {ctx.contextWindowTokens.toLocaleString()}
                      </div>
                    </div>
                    <div className="border-hairline bg-surface-subtle/60 rounded-2xl border p-3">
                      <div className="text-faint text-2xs">System + Tools</div>
                      <div className="mt-0.5 font-mono font-medium tabular-nums">
                        {(
                          ctx.systemPromptTokens + ctx.toolSchemasTokens
                        ).toLocaleString()}
                      </div>
                    </div>
                    <div className="border-hairline bg-surface-subtle/60 rounded-2xl border p-3">
                      <div className="text-faint text-2xs">Verbatim window</div>
                      <div className="mt-0.5 font-mono font-medium tabular-nums">
                        {ctx.turnsInVerbatimWindow}/{ctx.verbatimWindowTurns}{" "}
                        turns
                      </div>
                    </div>
                    <div className="border-hairline bg-surface-subtle/60 rounded-2xl border p-3">
                      <div className="text-faint text-2xs">
                        Cleared / Spilled
                      </div>
                      <div className="mt-0.5 font-mono font-medium tabular-nums">
                        {ctx.clearedToolResultsCount} / {ctx.spilledBlobCount}
                      </div>
                    </div>
                  </div>

                  {sessionId && (
                    <div className="flex flex-wrap items-center gap-2">
                      <Input
                        aria-label="Summary compaction focus"
                        value={summaryFocus}
                        onChange={(e) => setSummaryFocus(e.target.value)}
                        placeholder="Optional focus for summary compaction…"
                        className="flex-1"
                      />
                      <Button
                        type="button"
                        size="sm"
                        onClick={() =>
                          void compactSession(
                            sessionId,
                            summaryFocus.trim() || null,
                          ).then(() => setStatusMsg("Compaction requested"))
                        }
                      >
                        Compact
                      </Button>
                    </div>
                  )}

                  {ctx.turnIds.length > 0 && (
                    <div className="space-y-1.5">
                      <div className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
                        Turns (pin / summarize)
                      </div>
                      <div className="space-y-1.5">
                        {ctx.turnIds.map((tid, idx) => {
                          const pinned = ctx.pinnedTurnIds.includes(tid)
                          return (
                            <div
                              key={tid}
                              className="border-hairline bg-surface-subtle/40 flex items-center justify-between gap-2 rounded-xl border px-3 py-2"
                            >
                              <span className="text-2xs font-mono">
                                #{idx + 1} · {tid}
                              </span>
                              <div className="flex items-center gap-1">
                                <Button
                                  type="button"
                                  size="xs"
                                  variant={pinned ? "default" : "outline"}
                                  onClick={() =>
                                    void runActionAndRefresh(
                                      pinned
                                        ? `/pin-turn ${tid} off`
                                        : `/pin-turn ${tid}`,
                                      "context",
                                    )
                                  }
                                >
                                  <HugeiconsIcon
                                    icon={PinIcon}
                                    strokeWidth={2}
                                    className="size-3"
                                    aria-hidden="true"
                                  />
                                  <span>{pinned ? "Unpin" : "Pin"}</span>
                                </Button>
                                <Button
                                  type="button"
                                  size="xs"
                                  variant="ghost"
                                  onClick={() =>
                                    void runActionAndRefresh(
                                      summaryFocus.trim()
                                        ? `/summarize --from ${tid} ${summaryFocus.trim()}`
                                        : `/summarize --from ${tid}`,
                                      "context",
                                    )
                                  }
                                >
                                  Summarize from here
                                </Button>
                              </div>
                            </div>
                          )
                        })}
                      </div>
                    </div>
                  )}

                  {ctx.spilledBlobs.length > 0 && sessionId && (
                    <div className="space-y-1.5">
                      <div className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
                        Spilled Blobs
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        {ctx.spilledBlobs.map((key) => (
                          <Button
                            key={key}
                            type="button"
                            size="xs"
                            variant="outline"
                            className="font-mono"
                            onClick={() =>
                              void fetchSessionBlob(sessionId, key)
                                .then((r) =>
                                  setBlobText({ key, content: r.content }),
                                )
                                .catch(() => {})
                            }
                          >
                            {key}
                          </Button>
                        ))}
                      </div>
                      {blobText && (
                        <pre className="border-hairline bg-surface text-2xs max-h-40 overflow-auto rounded-xl border p-3 font-mono">
                          {blobText.content}
                        </pre>
                      )}
                    </div>
                  )}
                </>
              ) : (
                <EmptyPanel
                  title="No active context"
                  description="Open or activate a session to view context breakdown."
                />
              )}
            </TabsContent>

            <TabsContent value="loop" className="space-y-3">
              {loopState ? (
                <>
                  <div className="border-hairline bg-surface-subtle/60 flex items-center justify-between rounded-2xl border p-3.5">
                    <div>
                      <div className="text-foreground font-medium">
                        {loopState.objective || "Active loop"}
                      </div>
                      <div className="text-faint text-2xs tabular-nums">
                        Rounds: {loopState.rounds} · Turns: {loopState.turns}
                      </div>
                    </div>
                    <StatusBadge tone="info">{loopState.phase}</StatusBadge>
                  </div>

                  {loopState.doneWhen.length > 0 && (
                    <div className="space-y-1">
                      <div className="text-muted-foreground font-medium">
                        Done when
                      </div>
                      <ul className="text-foreground list-disc pl-5">
                        {loopState.doneWhen.map((d, i) => (
                          <li key={i}>{d}</li>
                        ))}
                      </ul>
                    </div>
                  )}

                  <div className="space-y-1.5">
                    {loopState.items.map((item) => (
                      <div
                        key={item.id}
                        className="border-hairline bg-surface-subtle/40 space-y-1 rounded-xl border p-3"
                      >
                        <div className="flex items-center justify-between">
                          <span className="text-foreground font-medium">
                            {item.text}
                          </span>
                          <Badge variant="secondary">{item.status}</Badge>
                        </div>
                        {item.action && (
                          <p className="text-muted-foreground text-2xs">
                            Action: {item.action}
                          </p>
                        )}
                        {item.observation && (
                          <p className="text-faint text-2xs">
                            Observation: {item.observation}
                          </p>
                        )}
                      </div>
                    ))}
                  </div>
                </>
              ) : (
                <EmptyPanel
                  title="No active loop in this session"
                  description="Use @goal or @orchestrate in the composer to start one."
                />
              )}
            </TabsContent>

            <TabsContent value="memory" className="space-y-3">
              <div className="flex gap-2">
                <Input
                  aria-label="Search memories"
                  value={memQuery}
                  onChange={(e) => setMemQuery(e.target.value)}
                  placeholder="Search memories…"
                />
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() => void loadTabData("memory")}
                >
                  Search
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={memories.length < 2}
                  onClick={() => {
                    setCompactIncludePinned(false)
                    setCompactOpen(true)
                  }}
                >
                  Compact
                </Button>
              </div>
              <div className="border-hairline bg-surface-subtle/60 grid grid-cols-1 gap-2 rounded-2xl border p-3 sm:grid-cols-[1fr_2fr_auto]">
                <Input
                  aria-label="Memory title"
                  value={memTitle}
                  onChange={(e) => setMemTitle(e.target.value)}
                  placeholder="Title"
                />
                <Input
                  aria-label="Memory note"
                  value={memBody}
                  onChange={(e) => setMemBody(e.target.value)}
                  placeholder="Memory note…"
                />
                <Button
                  type="button"
                  size="sm"
                  disabled={!memTitle.trim() || !memBody.trim()}
                  onClick={() =>
                    void runActionAndRefresh(
                      `/remember ${memTitle.trim()}\n${memBody.trim()}`,
                      "memory",
                    ).then((out) => {
                      if (out !== null) {
                        setMemTitle("")
                        setMemBody("")
                      }
                    })
                  }
                >
                  <HugeiconsIcon
                    icon={Add01Icon}
                    strokeWidth={2}
                    className="size-3.5"
                    aria-hidden="true"
                  />
                  <span>Add</span>
                </Button>
              </div>
              <div className="space-y-1.5">
                {memories.map((m) => (
                  <div
                    key={m.id}
                    className="border-hairline bg-surface-subtle/40 flex items-start justify-between gap-2 rounded-xl border p-3"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="text-foreground font-medium">
                          {m.title}
                        </span>
                        <Badge variant="outline">{m.kind}</Badge>
                        {m.pinned && (
                          <StatusBadge tone="info">pinned</StatusBadge>
                        )}
                      </div>
                      <p className="text-muted-foreground mt-1 whitespace-pre-wrap">
                        {m.body}
                      </p>
                    </div>
                    <Button
                      type="button"
                      size="icon-xs"
                      variant="ghost"
                      aria-label={`Delete memory ${m.title}`}
                      onClick={() =>
                        void runActionAndRefresh(`/forget ${m.id}`, "memory")
                      }
                    >
                      <HugeiconsIcon
                        icon={Delete02Icon}
                        strokeWidth={2}
                        className="text-destructive size-3.5"
                        aria-hidden="true"
                      />
                    </Button>
                  </div>
                ))}
              </div>
            </TabsContent>

            <TabsContent value="routing" className="space-y-2">
              {routes.length === 0 ? (
                <EmptyPanel title="No custom task routes configured." />
              ) : (
                routes.map((r) => (
                  <div
                    key={r.taskType}
                    className="border-hairline bg-surface-subtle/40 flex items-center justify-between rounded-xl border p-3"
                  >
                    <div>
                      <div className="text-foreground font-medium">
                        {r.taskType}
                      </div>
                      <div className="text-faint text-2xs font-mono">
                        {r.provider}/{r.model}
                        {r.effort ? ` · effort:${r.effort}` : ""}
                      </div>
                    </div>
                    {r.maxConcurrency && (
                      <Badge variant="secondary">conc {r.maxConcurrency}</Badge>
                    )}
                  </div>
                ))
              )}
            </TabsContent>

            <TabsContent value="packs" className="space-y-3">
              <div className="flex gap-2">
                <Input
                  aria-label="Pack git URL or path"
                  value={packUri}
                  onChange={(e) => setPackUri(e.target.value)}
                  placeholder="Pack git URL or path to install…"
                />
                <Button
                  type="button"
                  size="sm"
                  disabled={!packUri.trim()}
                  onClick={() =>
                    void runActionAndRefresh(
                      `/pack install ${packUri.trim()}`,
                      "packs",
                    ).then((out) => {
                      if (out !== null) setPackUri("")
                    })
                  }
                >
                  Install pack
                </Button>
              </div>
              <div className="space-y-1.5">
                {packs.map((p) => (
                  <div
                    key={p.id}
                    className="border-hairline bg-surface-subtle/40 flex flex-wrap items-center gap-2 rounded-xl border p-3"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="text-foreground font-medium">
                          {p.id}
                        </span>
                        <StatusBadge tone={p.trusted ? "success" : "warning"}>
                          {p.trusted ? "trusted" : "untrusted"}
                        </StatusBadge>
                        <StatusBadge tone={p.enabled ? "info" : "secondary"}>
                          {p.enabled ? "enabled" : "disabled"}
                        </StatusBadge>
                      </div>
                      <div className="text-faint text-2xs truncate font-mono">
                        {p.sourceUri} @ {p.pinnedRev}
                      </div>
                    </div>
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      onClick={() =>
                        void runActionAndRefresh(`/pack trust ${p.id}`, "packs")
                      }
                    >
                      <HugeiconsIcon
                        icon={ShieldCheckIcon}
                        strokeWidth={2}
                        className="size-3"
                        aria-hidden="true"
                      />
                      <span>Trust</span>
                    </Button>
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      onClick={() =>
                        void runActionAndRefresh(
                          p.enabled
                            ? `/pack disable ${p.id}`
                            : `/pack enable ${p.id}`,
                          "packs",
                        )
                      }
                    >
                      {p.enabled ? "Disable" : "Enable"}
                    </Button>
                    <Button
                      type="button"
                      size="icon-xs"
                      variant="ghost"
                      aria-label={`Remove pack ${p.id}`}
                      onClick={() =>
                        void runActionAndRefresh(
                          `/pack remove ${p.id}`,
                          "packs",
                        )
                      }
                    >
                      <HugeiconsIcon
                        icon={Delete02Icon}
                        strokeWidth={2}
                        className="text-destructive size-3.5"
                        aria-hidden="true"
                      />
                    </Button>
                  </div>
                ))}
              </div>

              {diagnostics && (
                <div className="border-hairline space-y-2 border-t pt-3">
                  <div className="text-muted-foreground text-2xs font-semibold tracking-wider uppercase">
                    Definitions Diagnostics
                  </div>
                  {diagnostics.warnings.map((w, i) => (
                    <div
                      key={i}
                      className="bg-status-warning-bg text-warning rounded-xl px-3 py-1.5"
                    >
                      {w}
                    </div>
                  ))}
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    {[...diagnostics.agents, ...diagnostics.skills].map(
                      (def) => (
                        <div
                          key={`${def.kind}:${def.id}`}
                          className="border-hairline bg-surface-subtle/60 rounded-xl border p-2.5"
                        >
                          <div className="flex items-center gap-1.5">
                            <span className="text-foreground font-mono font-medium">
                              {def.id}
                            </span>
                            <Badge variant="outline">{def.kind}</Badge>
                            {def.kind === "skill" && (
                              <StatusBadge
                                tone={def.modelInvocable ? "info" : "secondary"}
                              >
                                {def.modelInvocable ? "model" : "manual"}
                              </StatusBadge>
                            )}
                          </div>
                          <div className="text-faint text-3xs truncate font-mono">
                            {def.path}
                          </div>
                        </div>
                      ),
                    )}
                  </div>
                </div>
              )}
            </TabsContent>

            <TabsContent value="subagent" className="space-y-3">
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <Input
                  aria-label="Subagent name"
                  value={subName}
                  onChange={(e) => setSubName(e.target.value)}
                  placeholder="Optional one-word name"
                />
                <Input
                  aria-label="Agent definition"
                  value={subAgent}
                  onChange={(e) => setSubAgent(e.target.value)}
                  placeholder="Agent definition (optional)"
                />
                <Input
                  aria-label="Model override"
                  value={subModel}
                  onChange={(e) => setSubModel(e.target.value)}
                  placeholder="Model override (provider/model)"
                />
                <Input
                  aria-label="Approval mode"
                  value={subMode}
                  onChange={(e) => setSubMode(e.target.value)}
                  placeholder="Mode (ask / auto / plan)"
                />
                <Input
                  aria-label="Max steps"
                  inputMode="numeric"
                  value={subSteps}
                  onChange={(e) => setSubSteps(e.target.value)}
                  placeholder="Max steps"
                />
                <Input
                  aria-label="Token budget"
                  inputMode="numeric"
                  value={subTokens}
                  onChange={(e) => setSubTokens(e.target.value)}
                  placeholder="Token budget"
                />
                <Input
                  aria-label="Cost USD cap"
                  inputMode="decimal"
                  value={subCost}
                  onChange={(e) => setSubCost(e.target.value)}
                  placeholder="Cost USD cap"
                />
                <Input
                  aria-label="Tool subset"
                  value={subTools}
                  onChange={(e) => setSubTools(e.target.value)}
                  placeholder="Comma-separated tool subset"
                />
              </div>
              <Textarea
                aria-label="Subagent task prompt"
                value={subTask}
                onChange={(e) => setSubTask(e.target.value)}
                placeholder="Subagent task prompt…"
                rows={4}
              />
              <Button
                type="button"
                size="sm"
                disabled={!subTask.trim()}
                onClick={() => void spawnSubagent()}
              >
                Spawn subagent
              </Button>
            </TabsContent>
          </div>
          {statusMsg && (
            <div className="border-hairline bg-surface-subtle text-muted-foreground text-2xs mt-2 rounded-xl border px-3 py-2">
              {statusMsg}
            </div>
          )}
        </Tabs>

        <DialogFooter>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <ConfirmDialog
      open={compactOpen}
      title="Compact project memories?"
      description="Merges duplicate and related project memories into fewer entries."
      confirmLabel="Compact"
      onCancel={() => setCompactOpen(false)}
      onConfirm={() => {
        const includePinned = compactIncludePinned
        setCompactOpen(false)
        void runActionAndRefresh(
          includePinned ? "/compact-memory all" : "/compact-memory",
          "memory",
        )
      }}
    >
      <label
        htmlFor="agent-compact-pinned"
        className="flex cursor-pointer items-center justify-between gap-2 pt-1 text-xs"
      >
        <span className="text-muted-foreground">Include pinned memories</span>
        <Switch
          id="agent-compact-pinned"
          checked={compactIncludePinned}
          onCheckedChange={setCompactIncludePinned}
        />
      </label>
    </ConfirmDialog>
    </>
  )
}
