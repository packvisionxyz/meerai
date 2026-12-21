import {
  Add01Icon,
  Delete02Icon,
  PinIcon,
  RefreshIcon,
  Search01Icon,
  SparklesIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useCallback, useEffect, useState } from "react"

import type {
  CompactHubMemoriesResponse,
  HubMemoryDto,
} from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { EmptyState } from "@/components/empty-state.tsx"
import { Pending } from "@/components/pending.tsx"
import { SegmentedControl } from "@/components/segmented-control.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
import { Button } from "@/components/ui/button.tsx"
import { Input } from "@/components/ui/input.tsx"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { useHubActionMap } from "@/features/hub/use-hub-action.ts"
import * as hubApi from "@/transport/hub-api.ts"

const MEMORY_KINDS = [
  "notice",
  "decision",
  "progress",
  "fact",
  "convention",
] as const

type BrainMemoryKind = (typeof MEMORY_KINDS)[number]
type BrainKindFilter = "all" | BrainMemoryKind

function kindTone(kind: string) {
  if (kind === "notice") return "warning" as const
  if (kind === "decision") return "info" as const
  if (kind === "progress") return "success" as const
  return "secondary" as const
}

function sortMemories(items: ReadonlyArray<HubMemoryDto>): HubMemoryDto[] {
  return [...items].sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1
    return b.updated_at_ms - a.updated_at_ms
  })
}

export interface WorkspaceBrainSectionProps {
  workspace: string
  onError: (message: string) => void
}

export function WorkspaceBrainSection({
  workspace,
  onError,
}: WorkspaceBrainSectionProps) {
  return (
    <WorkspaceBrainContent
      key={workspace}
      workspace={workspace}
      onError={onError}
    />
  )
}

function WorkspaceBrainContent({
  workspace,
  onError,
}: WorkspaceBrainSectionProps) {
  const [memories, setMemories] = useState<HubMemoryDto[]>([])
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [searchInput, setSearchInput] = useState("")
  const [submittedQuery, setSubmittedQuery] = useState("")
  const [kindFilter, setKindFilter] = useState<BrainKindFilter>("all")

  const [editingId, setEditingId] = useState<string | null>(null)
  const [kind, setKind] = useState<BrainMemoryKind>("notice")
  const [title, setTitle] = useState("")
  const [body, setBody] = useState("")
  const [pinned, setPinned] = useState(false)

  const [deleteTarget, setDeleteTarget] = useState<HubMemoryDto | null>(null)
  const [compactOpen, setCompactOpen] = useState(false)
  const [compactIncludePinned, setCompactIncludePinned] = useState(false)
  const [compactFocus, setCompactFocus] = useState("")
  const [compactResult, setCompactResult] =
    useState<CompactHubMemoriesResponse | null>(null)
  const actions = useHubActionMap()

  const loadMemories = useCallback(
    async (queryText: string) => {
      setLoading(true)
      setLoadError(null)
      try {
        const res = await hubApi.fetchWorkspaceMemories(workspace, queryText)
        setMemories(sortMemories(res.memories))
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : "Failed to load workspace memories"
        setLoadError(msg)
        onError(msg)
      } finally {
        setLoading(false)
      }
    },
    [onError, workspace],
  )

  useEffect(() => {
    let cancelled = false
    void hubApi
      .fetchWorkspaceMemories(workspace, submittedQuery)
      .then((res) => {
        if (!cancelled) {
          setMemories(sortMemories(res.memories))
          setLoadError(null)
        }
      })
      .catch((err) => {
        if (cancelled) return
        const msg =
          err instanceof Error
            ? err.message
            : "Failed to load workspace memories"
        setLoadError(msg)
        onError(msg)
      })
      .finally(() => {
        if (!cancelled) setLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [onError, submittedQuery, workspace])

  const resetForm = () => {
    setEditingId(null)
    setKind("notice")
    setTitle("")
    setBody("")
    setPinned(false)
  }

  const handleSave = async () => {
    const trimmedTitle = title.trim()
    const trimmedBody = body.trim()
    if (!trimmedTitle || !trimmedBody) return
    const saved = await actions.run(
      "brain-save",
      () =>
        hubApi.saveWorkspaceMemory({
          workspace,
          id: editingId,
          kind,
          title: trimmedTitle,
          body: trimmedBody,
          pinned,
        }),
      editingId ? "Failed to update memory" : "Failed to save memory",
      onError,
    )
    if (!saved) return
    setMemories((prev) => {
      const filtered = prev.filter((item) => item.id !== saved.id)
      return sortMemories([saved, ...filtered])
    })
    resetForm()
  }

  const visibleMemories = memories.filter(
    (item) => kindFilter === "all" || item.kind === kindFilter,
  )
  const saveBusy = actions.statusOf("brain-save") === "pending"
  const saveError = actions.errorOf("brain-save")
  const compactBusy = actions.statusOf("brain-compact") === "pending"
  const compactError = actions.errorOf("brain-compact")
  const pinnedCount = memories.filter((item) => item.pinned).length

  return (
    <div className="space-y-5">
      <div className="border-border bg-card space-y-3 rounded-xl border p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <HugeiconsIcon
              icon={SparklesIcon}
              strokeWidth={2}
              className="text-primary size-4"
              aria-hidden="true"
            />
            <div>
              <h3 className="text-foreground text-sm font-semibold">
                Orchestrator Brain
              </h3>
              <p className="text-muted-foreground text-xs">
                Persistent workspace decisions, progress snapshots, and operational notices injected into manager runs.
              </p>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <StatusBadge tone="secondary">
              {memories.length} records · {pinnedCount} pinned
            </StatusBadge>
            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={loading || compactBusy || memories.length < 2}
              onClick={() => {
                setCompactIncludePinned(false)
                setCompactFocus("")
                setCompactOpen(true)
              }}
            >
              <span>Compact Brain</span>
            </Button>
            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={loading}
              onClick={() => void loadMemories(submittedQuery)}
            >
              <HugeiconsIcon
                icon={RefreshIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>Refresh</span>
            </Button>
          </div>
        </div>

        {compactError && <Pending status="error" label={compactError} />}
        {compactResult && (
          <div className="border-hairline bg-surface-subtle text-muted-foreground flex items-center justify-between gap-2 rounded-lg border px-3 py-2 text-xs">
            <span>
              Compacted Brain ({compactResult.used_model ? "model" : "dedup"}):{" "}
              {compactResult.before_count} → {compactResult.after_count}{" "}
              memories ({compactResult.removed_count} removed,{" "}
              {compactResult.merged_count} merged)
            </span>
            <Button
              type="button"
              size="xs"
              variant="ghost"
              onClick={() => setCompactResult(null)}
            >
              Dismiss
            </Button>
          </div>
        )}

        <form
          onSubmit={(e) => {
            e.preventDefault()
            void handleSave()
          }}
          className="border-hairline space-y-3 border-t pt-3"
        >
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
            <div className="space-y-1">
              <span className="text-muted-foreground text-2xs block font-medium">
                Kind
              </span>
              <Select
                value={kind}
                onValueChange={(value) => {
                  if (
                    value &&
                    MEMORY_KINDS.includes(value as BrainMemoryKind)
                  ) {
                    setKind(value as BrainMemoryKind)
                  }
                }}
              >
                <SelectTrigger aria-label="Memory kind">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent alignItemWithTrigger={false}>
                  {MEMORY_KINDS.map((k) => (
                    <SelectItem key={k} value={k}>
                      {k}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1 sm:col-span-2">
              <label
                htmlFor="brain-memory-title"
                className="text-muted-foreground text-2xs block font-medium"
              >
                Title
              </label>
              <Input
                id="brain-memory-title"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                placeholder="e.g. Deploy verification rule or test caveat"
              />
            </div>
          </div>

          <div className="space-y-1">
            <label
              htmlFor="brain-memory-body"
              className="text-muted-foreground text-2xs block font-medium"
            >
              Memory details
            </label>
            <Textarea
              id="brain-memory-body"
              rows={3}
              value={body}
              onChange={(e) => setBody(e.target.value)}
              placeholder="Write the decision, notice, or outcome the orchestrator should keep in mind."
            />
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <label className="flex items-center gap-2 text-xs">
              <Switch
                checked={pinned}
                onCheckedChange={setPinned}
                aria-label="Pin to Brain prompt"
              />
              <span className="text-foreground font-medium">
                Pin to Brain prompt
              </span>
            </label>
            <div className="flex items-center gap-1.5">
              {editingId && (
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  disabled={saveBusy}
                  onClick={resetForm}
                >
                  Cancel edit
                </Button>
              )}
              <Button
                type="submit"
                size="sm"
                disabled={saveBusy || !title.trim() || !body.trim()}
              >
                <HugeiconsIcon
                  icon={Add01Icon}
                  strokeWidth={2}
                  className="size-3.5"
                  aria-hidden="true"
                />
                <span>{editingId ? "Update memory" : "Save memory"}</span>
              </Button>
            </div>
          </div>

          {saveBusy && <Pending status="pending" label="Saving memory…" />}
          {saveError && <Pending status="error" label={saveError} />}
        </form>
      </div>

      <div className="space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <form
            onSubmit={(e) => {
              e.preventDefault()
              const next = searchInput.trim()
              setSubmittedQuery(next)
              void loadMemories(next)
            }}
            className="flex min-w-56 flex-1 items-center gap-1.5"
          >
            <Input
              aria-label="Search brain memories"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Search Brain memories…"
            />
            <Button type="submit" size="sm" variant="outline">
              <HugeiconsIcon
                icon={Search01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>Search</span>
            </Button>
            {submittedQuery && (
              <Button
                type="button"
                size="sm"
                variant="ghost"
                onClick={() => {
                  setSearchInput("")
                  setSubmittedQuery("")
                  void loadMemories("")
                }}
              >
                Clear
              </Button>
            )}
          </form>

          <SegmentedControl
            ariaLabel="Filter memory kinds"
            size="sm"
            value={kindFilter}
            onChange={setKindFilter}
            options={[
              { value: "all", label: "All" },
              { value: "notice", label: "Notice" },
              { value: "decision", label: "Decision" },
              { value: "progress", label: "Progress" },
              { value: "fact", label: "Fact" },
              { value: "convention", label: "Convention" },
            ]}
          />
        </div>

        {loading && <Pending status="pending" label="Loading Brain memories…" />}
        {loadError && <Pending status="error" label={loadError} />}

        {!loading && visibleMemories.length === 0 ? (
          <EmptyState
            title="No Brain memories yet"
            description="Save key decisions, progress notes, or operational notices here, or summarize and remove a finished session."
          />
        ) : (
          <ul className="space-y-2">
            {visibleMemories.map((memory) => {
              const pinKey = `brain-pin:${memory.id}`
              const delKey = `brain-del:${memory.id}`
              const busy =
                actions.statusOf(pinKey) === "pending" ||
                actions.statusOf(delKey) === "pending"
              const itemError =
                actions.errorOf(pinKey) ?? actions.errorOf(delKey)

              return (
                <li
                  key={memory.id}
                  className="border-border bg-card space-y-2 rounded-xl border p-3 text-xs"
                >
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <StatusBadge tone={kindTone(memory.kind)}>
                          {memory.kind}
                        </StatusBadge>
                        {memory.pinned && (
                          <StatusBadge tone="info" className="gap-1">
                            <HugeiconsIcon
                              icon={PinIcon}
                              strokeWidth={2}
                              className="size-3"
                              aria-hidden="true"
                            />
                            <span>Pinned</span>
                          </StatusBadge>
                        )}
                        <span className="text-foreground font-semibold">
                          {memory.title}
                        </span>
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-1">
                      <Button
                        type="button"
                        size="xs"
                        variant="outline"
                        disabled={busy}
                        onClick={() =>
                          void actions
                            .run(
                              pinKey,
                              () =>
                                hubApi.pinWorkspaceMemory(memory.id, {
                                  workspace,
                                  pinned: !memory.pinned,
                                }),
                              "Failed to update pin state",
                              onError,
                            )
                            .then((updated) => {
                              if (!updated) return
                              setMemories((prev) =>
                                sortMemories(
                                  prev.map((m) =>
                                    m.id === updated.id ? updated : m,
                                  ),
                                ),
                              )
                            })
                        }
                      >
                        <HugeiconsIcon
                          icon={PinIcon}
                          strokeWidth={2}
                          className="size-3"
                          aria-hidden="true"
                        />
                        <span>{memory.pinned ? "Unpin" : "Pin"}</span>
                      </Button>
                      <Button
                        type="button"
                        size="xs"
                        variant="outline"
                        disabled={busy}
                        onClick={() => {
                          setEditingId(memory.id)
                          setKind(
                            MEMORY_KINDS.includes(
                              memory.kind as BrainMemoryKind,
                            )
                              ? (memory.kind as BrainMemoryKind)
                              : "notice",
                          )
                          setTitle(memory.title)
                          setBody(memory.body)
                          setPinned(memory.pinned)
                        }}
                      >
                        Edit
                      </Button>
                      <Button
                        type="button"
                        size="icon-xs"
                        variant="ghost"
                        aria-label={`Delete memory ${memory.title}`}
                        disabled={busy}
                        onClick={() => setDeleteTarget(memory)}
                      >
                        <HugeiconsIcon
                          icon={Delete02Icon}
                          strokeWidth={2}
                          className="text-destructive size-3.5"
                          aria-hidden="true"
                        />
                      </Button>
                    </div>
                  </div>

                  <p className="text-muted-foreground whitespace-pre-wrap leading-relaxed">
                    {memory.body}
                  </p>

                  <div className="text-faint text-2xs flex flex-wrap items-center gap-3 font-mono">
                    <span>
                      Updated {new Date(memory.updated_at_ms).toLocaleString()}
                    </span>
                    {memory.source_session_id && (
                      <span>session {memory.source_session_id}</span>
                    )}
                  </div>

                  {itemError && <Pending status="error" label={itemError} />}
                </li>
              )
            })}
          </ul>
        )}
      </div>

      <ConfirmDialog
        open={compactOpen}
        title="Compact Brain memories?"
        description="Merges duplicate and related workspace memories into concise entries."
        confirmLabel="Compact"
        busy={compactBusy}
        onCancel={() => setCompactOpen(false)}
        onConfirm={() => {
          const includePinned = compactIncludePinned
          const focus = compactFocus.trim() || null
          setCompactOpen(false)
          void actions
            .run(
              "brain-compact",
              () =>
                hubApi.compactWorkspaceMemories({
                  workspace,
                  include_pinned: includePinned,
                  focus,
                }),
              "Failed to compact Brain memories",
              onError,
            )
            .then((res) => {
              if (!res) return
              setMemories(sortMemories(res.memories))
              setCompactResult(res)
              setEditingId(null)
            })
        }}
      >
        <div className="space-y-3 pt-1">
          <label
            htmlFor="brain-compact-pinned"
            className="flex cursor-pointer items-center justify-between gap-2 text-xs"
          >
            <span className="text-muted-foreground">
              Include pinned memories ({pinnedCount})
            </span>
            <Switch
              id="brain-compact-pinned"
              checked={compactIncludePinned}
              onCheckedChange={setCompactIncludePinned}
            />
          </label>
          <div className="space-y-1">
            <label
              htmlFor="brain-compact-focus"
              className="text-muted-foreground text-2xs block font-medium"
            >
              Focus (optional)
            </label>
            <Input
              id="brain-compact-focus"
              value={compactFocus}
              onChange={(e) => setCompactFocus(e.target.value)}
              placeholder="e.g. preserve release & DB constraints"
            />
          </div>
        </div>
      </ConfirmDialog>

      <ConfirmDialog
        open={deleteTarget !== null}
        title="Delete Brain memory?"
        description={
          deleteTarget
            ? `Delete "${deleteTarget.title}" from the workspace Brain?`
            : "Delete this memory from the workspace Brain?"
        }
        confirmLabel="Delete"
        destructive
        onCancel={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (!deleteTarget) return
          const target = deleteTarget
          setDeleteTarget(null)
          void actions
            .run(
              `brain-del:${target.id}`,
              () => hubApi.deleteWorkspaceMemory(workspace, target.id),
              "Failed to delete memory",
              onError,
            )
            .then((ok) => {
              if (!ok) return
              setMemories((prev) => prev.filter((m) => m.id !== target.id))
              if (editingId === target.id) {
                resetForm()
              }
            })
        }}
      />
    </div>
  )
}
