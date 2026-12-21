import {
  Delete02Icon,
  FolderOpenIcon,
  SparklesIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type {
  HubDirPermissionDto,
  HubWorkspaceDirDto,
  ProvidersResponse,
  WorkspaceOverviewDto,
} from "@/protocol/generated"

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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select.tsx"
import { Switch } from "@/components/ui/switch.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { cn } from "@/lib/utils.ts"
import {
  createWorkspace,
  fetchHubProviders,
  generateInstructions,
  registerWorkspace,
} from "@/transport/hub-api.ts"

import { DirBrowserDialog } from "./dir-browser-dialog.tsx"

const EMPTY_VALUE = "__default__"

export interface CreateWorkspaceWizardProps {
  open: boolean
  providers: ProvidersResponse | null
  onCreated: (ws: WorkspaceOverviewDto) => void
  onClose: () => void
}

export function CreateWorkspaceWizard({
  open,
  providers: cachedProviders,
  onCreated,
  onClose,
}: CreateWorkspaceWizardProps) {
  const [step, setStep] = useState<1 | 2 | 3>(1)
  const [name, setName] = useState("")
  const [path, setPath] = useState("")
  const [provider, setProvider] = useState("")
  const [model, setModel] = useState("")
  const [dirs, setDirs] = useState<HubWorkspaceDirDto[]>([])
  const [dirInput, setDirInput] = useState("")
  const [dirPerm, setDirPerm] = useState<HubDirPermissionDto>("read")
  const [goalPrompt, setGoalPrompt] = useState("")
  const [instructions, setInstructions] = useState("")
  const [browseFor, setBrowseFor] = useState<"main" | "extra" | null>(null)
  const [providers, setProviders] = useState<ProvidersResponse | null>(
    cachedProviders,
  )
  const [generating, setGenerating] = useState(false)
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setStep(1)
    setError(null)
    if (!providers) {
      void fetchHubProviders()
        .then(setProviders)
        .catch(() => {})
    }
  }, [open, providers])

  if (!open) return null

  const availableModels = (providers?.models ?? []).filter(
    (m) => !provider || m.provider === provider,
  )

  const handleGenerate = async () => {
    const prompt =
      goalPrompt.trim() ||
      `Orchestrate repository at ${path.trim() || name.trim()}`
    setGenerating(true)
    setError(null)
    try {
      const res = await generateInstructions({
        prompt,
        provider: provider || null,
        model: model || null,
        workspace: path.trim() || null,
      })
      setInstructions(res.instructions)
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to generate instructions",
      )
    } finally {
      setGenerating(false)
    }
  }

  const handleSubmit = async () => {
    if (!name.trim() || !path.trim() || submitting) return
    setSubmitting(true)
    setError(null)
    try {
      const created = await createWorkspace({
        name: name.trim(),
        path: path.trim(),
        provider: provider || null,
        model: model || null,
        dirs,
        orchestrator_instructions: instructions.trim() || null,
      })
      onCreated(created)
      onClose()
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to create workspace",
      )
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
        <DialogContent className="sm:max-w-xl!">
          <DialogHeader>
            <DialogTitle>Create Hub Workspace (Step {step} of 3)</DialogTitle>
            <DialogDescription>
              Configure directory, default model and external access, and
              orchestrator instructions.
            </DialogDescription>
          </DialogHeader>

          <div className="max-h-[60svh] space-y-4 overflow-y-auto pr-1 text-xs">
            <div className="bg-muted/70 border-hairline flex gap-1 rounded-full border p-0.5">
              {([1, 2, 3] as const).map((s) => (
                <button
                  key={s}
                  type="button"
                  onClick={() => setStep(s)}
                  className={cn(
                    "text-2xs flex-1 rounded-full border py-1 text-center font-medium transition-all",
                    step === s
                      ? "border-hairline bg-background text-foreground shadow-2xs"
                      : "text-muted-foreground hover:text-foreground border-transparent",
                  )}
                >
                  {s === 1
                    ? "1. Identity"
                    : s === 2
                      ? "2. Model & Dirs"
                      : "3. Instructions"}
                </button>
              ))}
            </div>

            {step === 1 && (
              <div className="space-y-3">
                <div className="space-y-1">
                  <label
                    htmlFor="wizard-ws-name"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Workspace name
                  </label>
                  <Input
                    id="wizard-ws-name"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    placeholder="payments-backend"
                    autoFocus
                  />
                </div>
                <div className="space-y-1">
                  <label
                    htmlFor="wizard-ws-path"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Project path
                  </label>
                  <div className="flex gap-2">
                    <Input
                      id="wizard-ws-path"
                      value={path}
                      onChange={(e) => setPath(e.target.value)}
                      placeholder="/Users/you/projects/payments"
                      className="font-mono"
                    />
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      onClick={() => setBrowseFor("main")}
                    >
                      <HugeiconsIcon
                        icon={FolderOpenIcon}
                        strokeWidth={2}
                        className="size-3.5"
                        aria-hidden="true"
                      />
                      <span>Browse</span>
                    </Button>
                  </div>
                </div>
              </div>
            )}

            {step === 2 && (
              <div className="space-y-3">
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div className="space-y-1">
                    <label
                      htmlFor="wizard-ws-provider"
                      className="text-muted-foreground text-2xs block font-medium"
                    >
                      Default provider
                    </label>
                    <Select
                      value={provider || EMPTY_VALUE}
                      onValueChange={(v) => {
                        setProvider(!v || v === EMPTY_VALUE ? "" : v)
                        setModel("")
                      }}
                    >
                      <SelectTrigger id="wizard-ws-provider" className="w-full">
                        <SelectValue>
                          {(() => {
                            const matched = (providers?.providers ?? []).find(
                              (p) => p.id === provider,
                            )
                            return matched
                              ? `${matched.displayName} (${matched.statusBadge})`
                              : "Host default"
                          })()}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value={EMPTY_VALUE}>
                          Host default
                        </SelectItem>
                        {(providers?.providers ?? []).map((p) => (
                          <SelectItem key={p.id} value={p.id}>
                            {p.displayName} ({p.statusBadge})
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>
                  <div className="space-y-1">
                    <label
                      htmlFor="wizard-ws-model"
                      className="text-muted-foreground text-2xs block font-medium"
                    >
                      Default model
                    </label>
                    <Select
                      value={model || EMPTY_VALUE}
                      onValueChange={(v) =>
                        setModel(!v || v === EMPTY_VALUE ? "" : v)
                      }
                    >
                      <SelectTrigger id="wizard-ws-model" className="w-full">
                        <SelectValue>{model || "Provider default"}</SelectValue>
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value={EMPTY_VALUE}>
                          Provider default
                        </SelectItem>
                        {availableModels.map((m) => (
                          <SelectItem
                            key={`${m.provider}/${m.id}`}
                            value={m.id}
                          >
                            {m.id}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>
                </div>

                <div className="border-hairline bg-surface-subtle/60 space-y-2 rounded-2xl border p-3.5">
                  <div className="text-muted-foreground font-medium">
                    External directories
                  </div>
                  <div className="flex gap-1.5">
                    <Input
                      aria-label="External directory path"
                      value={dirInput}
                      onChange={(e) => setDirInput(e.target.value)}
                      placeholder="/path/to/external-dir"
                      className="flex-1 font-mono"
                    />
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      onClick={() => setBrowseFor("extra")}
                    >
                      Browse
                    </Button>
                    <Select
                      value={dirPerm}
                      onValueChange={(v) => {
                        if (v) setDirPerm(v as HubDirPermissionDto)
                      }}
                    >
                      <SelectTrigger
                        aria-label="External directory permission"
                        className="w-24"
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent alignItemWithTrigger={false}>
                        <SelectItem value="read">read</SelectItem>
                        <SelectItem value="edit">edit</SelectItem>
                      </SelectContent>
                    </Select>
                    <Button
                      type="button"
                      size="sm"
                      disabled={!dirInput.trim()}
                      onClick={() => {
                        const target = dirInput.trim()
                        if (!target) return
                        setDirs((prev) => [
                          ...prev,
                          { path: target, permission: dirPerm },
                        ])
                        setDirInput("")
                      }}
                    >
                      Add
                    </Button>
                  </div>
                  {dirs.map((d, i) => (
                    <div
                      key={`${d.path}:${i}`}
                      className="border-hairline text-2xs flex items-center justify-between py-1 font-mono"
                    >
                      <span className="truncate">
                        {d.permission}: {d.path}
                      </span>
                      <button
                        type="button"
                        aria-label={`Remove directory ${d.path}`}
                        onClick={() =>
                          setDirs((prev) => prev.filter((_, idx) => idx !== i))
                        }
                        className="text-destructive"
                      >
                        <HugeiconsIcon
                          icon={Delete02Icon}
                          strokeWidth={2}
                          className="size-3"
                          aria-hidden="true"
                        />
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {step === 3 && (
              <div className="space-y-3">
                <div className="space-y-1">
                  <label
                    htmlFor="wizard-goal-prompt"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Goal / AI draft prompt
                  </label>
                  <div className="flex gap-2">
                    <Input
                      id="wizard-goal-prompt"
                      value={goalPrompt}
                      onChange={(e) => setGoalPrompt(e.target.value)}
                      placeholder="What should the orchestrator manage in this workspace?"
                    />
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      disabled={generating}
                      onClick={() => void handleGenerate()}
                    >
                      <HugeiconsIcon
                        icon={SparklesIcon}
                        strokeWidth={2}
                        className="text-primary size-3.5"
                        aria-hidden="true"
                      />
                      <span>{generating ? "Drafting…" : "Generate"}</span>
                    </Button>
                  </div>
                </div>
                <div className="space-y-1">
                  <label
                    htmlFor="wizard-instructions"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Orchestrator instructions
                  </label>
                  <Textarea
                    id="wizard-instructions"
                    value={instructions}
                    onChange={(e) => setInstructions(e.target.value)}
                    placeholder="Instructions for the workspace orchestrator…"
                    rows={6}
                  />
                </div>
              </div>
            )}

            {error && <p className="text-destructive">{error}</p>}
          </div>

          <DialogFooter className="justify-between">
            <Button type="button" size="sm" variant="outline" onClick={onClose}>
              Cancel
            </Button>
            <div className="flex items-center gap-2">
              {step > 1 && (
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() => setStep((s) => (s - 1) as 1 | 2 | 3)}
                >
                  Back
                </Button>
              )}
              {step < 3 ? (
                <Button
                  type="button"
                  size="sm"
                  onClick={() => setStep((s) => (s + 1) as 1 | 2 | 3)}
                >
                  Next
                </Button>
              ) : (
                <Button
                  type="button"
                  size="sm"
                  disabled={submitting || !name.trim() || !path.trim()}
                  onClick={() => void handleSubmit()}
                >
                  {submitting ? "Creating…" : "Create workspace"}
                </Button>
              )}
            </div>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <DirBrowserDialog
        open={browseFor !== null}
        initialPath={browseFor === "main" ? path : dirInput}
        onSelect={(picked) => {
          if (browseFor === "main") {
            setPath(picked)
            if (!name.trim()) {
              const seg = picked.replace(/\/+$/, "").split("/").pop() ?? ""
              setName(seg)
            }
          } else {
            setDirInput(picked)
          }
        }}
        onClose={() => setBrowseFor(null)}
      />
    </>
  )
}

export function RegisterWorkspaceDialog({
  open,
  onRegistered,
  onClose,
}: {
  open: boolean
  onRegistered: (ws: WorkspaceOverviewDto) => void
  onClose: () => void
}) {
  const [path, setPath] = useState("")
  const [createOrch, setCreateOrch] = useState(true)
  const [orchName, setOrchName] = useState("orchestrator")
  const [browseOpen, setBrowseOpen] = useState(false)
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  if (!open) return null

  const submit = async () => {
    if (!path.trim() || submitting) return
    setSubmitting(true)
    setError(null)
    try {
      const ws = await registerWorkspace({
        path: path.trim(),
        create_orchestrator: createOrch,
        orchestrator_name: orchName.trim() || null,
        provider: null,
        model: null,
      })
      onRegistered(ws)
      onClose()
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to register workspace",
      )
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
        <DialogContent className="sm:max-w-md!">
          <DialogHeader>
            <DialogTitle>Register Existing Workspace</DialogTitle>
            <DialogDescription>
              Attach an existing repository path to Hub Mode without altering
              files.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3 text-xs">
            <div className="flex gap-2">
              <Input
                aria-label="Repository path"
                value={path}
                onChange={(e) => setPath(e.target.value)}
                placeholder="/path/to/repo"
                className="font-mono"
                autoFocus
              />
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => setBrowseOpen(true)}
              >
                Browse
              </Button>
            </div>
            <label
              htmlFor="register-ws-orch"
              className="flex cursor-pointer items-center justify-between gap-3"
            >
              <span>Create orchestrator agent</span>
              <Switch
                id="register-ws-orch"
                checked={createOrch}
                onCheckedChange={setCreateOrch}
              />
            </label>
            {createOrch && (
              <Input
                aria-label="Orchestrator name"
                value={orchName}
                onChange={(e) => setOrchName(e.target.value)}
                placeholder="Orchestrator name"
              />
            )}
            {error && <p className="text-destructive">{error}</p>}
          </div>
          <DialogFooter>
            <Button type="button" size="sm" variant="outline" onClick={onClose}>
              Cancel
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={submitting || !path.trim()}
              onClick={() => void submit()}
            >
              Register
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <DirBrowserDialog
        open={browseOpen}
        initialPath={path}
        onSelect={setPath}
        onClose={() => setBrowseOpen(false)}
      />
    </>
  )
}
