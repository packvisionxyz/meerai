import {
  Delete02Icon,
  ExternalLinkIcon,
  Key01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { StatusBadge } from "@/components/status-badge.tsx"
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
import { cn } from "@/lib/utils.ts"
import { useWorkbenchStore } from "@/state/workbench-store.ts"
import {
  cancelChatGptLogin,
  fetchProviders,
  pasteChatGptLogin,
  removeProviderCredential,
  setProviderApiKey,
  setProviderBaseUrl,
  startChatGptLogin,
} from "@/transport/agent-api.ts"

export interface ProviderDialogProps {
  open: boolean
  initialProviderId?: string
  onClose: () => void
}

export function ProviderDialog({
  open,
  initialProviderId,
  onClose,
}: ProviderDialogProps) {
  const providersData = useWorkbenchStore((s) => s.wb.providersData)
  const oauthAttempt = useWorkbenchStore((s) => s.wb.oauthAttempt)
  const oauthStatus = useWorkbenchStore((s) => s.wb.oauthStatus)
  const dispatchWb = useWorkbenchStore((s) => s.dispatch)

  const [selectedId, setSelectedId] = useState<string>(initialProviderId ?? "")
  const [apiKeyDraft, setApiKeyDraft] = useState("")
  const [baseUrlDraft, setBaseUrlDraft] = useState("")
  const [oauthPasteDraft, setOauthPasteDraft] = useState("")
  const [confirmRemove, setConfirmRemove] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setError(null)
    void fetchProviders()
      .then((data) => {
        dispatchWb({ type: "setProvidersData", data })
        const first =
          initialProviderId ||
          data.defaultProvider ||
          data.providers[0]?.id ||
          ""
        setSelectedId((prev) => prev || first)
      })
      .catch((err) =>
        setError(
          err instanceof Error ? err.message : "Failed to load providers",
        ),
      )
  }, [open, initialProviderId, dispatchWb])

  const selectedProvider =
    providersData?.providers.find((p) => p.id === selectedId) ??
    providersData?.providers[0] ??
    null

  useEffect(() => {
    if (selectedProvider) {
      setBaseUrlDraft(selectedProvider.baseUrl ?? "")
      setApiKeyDraft("")
    }
  }, [selectedProvider?.id, selectedProvider?.baseUrl])

  if (!open) return null

  const saveApiKey = async () => {
    if (!selectedProvider || !apiKeyDraft.trim() || busy) return
    setBusy(true)
    setError(null)
    try {
      const data = await setProviderApiKey(
        selectedProvider.id,
        apiKeyDraft.trim(),
      )
      dispatchWb({ type: "setProvidersData", data })
      setApiKeyDraft("")
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save API key")
    } finally {
      setBusy(false)
    }
  }

  const saveBaseUrl = async () => {
    if (!selectedProvider || busy) return
    setBusy(true)
    setError(null)
    try {
      const data = await setProviderBaseUrl(
        selectedProvider.id,
        baseUrlDraft.trim() ? baseUrlDraft.trim() : null,
      )
      dispatchWb({ type: "setProvidersData", data })
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update base URL")
    } finally {
      setBusy(false)
    }
  }

  const doRemoveCredential = async () => {
    if (!selectedProvider || busy) return
    setBusy(true)
    setError(null)
    try {
      const data = await removeProviderCredential(selectedProvider.id)
      dispatchWb({ type: "setProvidersData", data })
      setConfirmRemove(false)
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to remove credential",
      )
    } finally {
      setBusy(false)
    }
  }

  const beginChatGptLogin = async () => {
    if (!selectedProvider || busy) return
    setBusy(true)
    setError(null)
    try {
      const attempt = await startChatGptLogin(selectedProvider.id)
      dispatchWb({ type: "setOauthAttempt", attempt })
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to start OAuth login",
      )
    } finally {
      setBusy(false)
    }
  }

  const submitOauthPaste = async () => {
    if (!oauthAttempt || !oauthPasteDraft.trim() || busy) return
    setBusy(true)
    setError(null)
    try {
      const data = await pasteChatGptLogin(
        oauthAttempt.providerId,
        oauthAttempt.attemptId,
        oauthPasteDraft.trim(),
      )
      dispatchWb({ type: "setProvidersData", data })
      dispatchWb({ type: "setOauthAttempt", attempt: null })
      setOauthPasteDraft("")
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to complete OAuth login",
      )
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-muted text-primary flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={Key01Icon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>Providers & Credentials</DialogTitle>
          </div>
          <DialogDescription>
            API keys and OAuth tokens are stored encrypted in the host
            credential vault.
          </DialogDescription>
        </DialogHeader>

        <div className="border-border bg-surface-subtle/50 divide-border/60 grid min-h-72 grid-cols-1 divide-y overflow-hidden rounded-2xl border text-xs md:grid-cols-[210px_1fr] md:divide-x md:divide-y-0">
          <div className="max-h-80 space-y-1 overflow-y-auto p-2">
            {(providersData?.providers ?? []).map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => setSelectedId(p.id)}
                className={cn(
                  "flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left transition-colors",
                  selectedProvider?.id === p.id
                    ? "bg-surface-active text-foreground shadow-2xs"
                    : "text-muted-foreground hover:bg-surface-hover",
                )}
              >
                <span className="truncate font-medium">{p.displayName}</span>
                <StatusBadge tone={p.configured ? "success" : "secondary"}>
                  {p.statusBadge}
                </StatusBadge>
              </button>
            ))}
          </div>

          <div className="bg-card space-y-4 overflow-y-auto p-4">
            {selectedProvider ? (
              <>
                <div className="flex items-center justify-between gap-2">
                  <div>
                    <div className="text-foreground text-md font-semibold">
                      {selectedProvider.displayName}
                    </div>
                    <div className="text-faint text-2xs font-mono">
                      {selectedProvider.id} · {selectedProvider.adapter}
                    </div>
                  </div>
                  {selectedProvider.configured && (
                    <Button
                      type="button"
                      variant="outline"
                      size="xs"
                      onClick={() => setConfirmRemove(true)}
                    >
                      <HugeiconsIcon
                        icon={Delete02Icon}
                        strokeWidth={2}
                        className="text-destructive size-3"
                        aria-hidden="true"
                      />
                      <span>Remove key</span>
                    </Button>
                  )}
                </div>

                <div className="space-y-1.5">
                  <label
                    htmlFor="agent-provider-api-key"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    API Key
                  </label>
                  <div className="flex gap-2">
                    <Input
                      id="agent-provider-api-key"
                      type="password"
                      value={apiKeyDraft}
                      onChange={(e) => setApiKeyDraft(e.target.value)}
                      placeholder="Paste API key…"
                    />
                    <Button
                      type="button"
                      size="sm"
                      disabled={busy || !apiKeyDraft.trim()}
                      onClick={() => void saveApiKey()}
                    >
                      Save
                    </Button>
                  </div>
                  {selectedProvider.envVars.length > 0 && (
                    <p className="text-faint text-2xs">
                      Env vars: {selectedProvider.envVars.join(", ")}
                    </p>
                  )}
                </div>

                <div className="space-y-1.5">
                  <label
                    htmlFor="agent-provider-base-url"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Base URL override
                  </label>
                  <div className="flex gap-2">
                    <Input
                      id="agent-provider-base-url"
                      value={baseUrlDraft}
                      onChange={(e) => setBaseUrlDraft(e.target.value)}
                      placeholder="https://api.example.com/v1"
                    />
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      disabled={busy}
                      onClick={() => void saveBaseUrl()}
                    >
                      Save URL
                    </Button>
                  </div>
                </div>

                {(selectedProvider.authKind === "oAuth" ||
                  selectedProvider.authKind === "either") && (
                  <div className="border-border bg-surface-subtle space-y-2.5 rounded-2xl border p-3.5">
                    <div className="flex items-center justify-between">
                      <span className="text-foreground font-medium">
                        ChatGPT OAuth Login
                      </span>
                      <Button
                        type="button"
                        size="xs"
                        disabled={busy}
                        onClick={() => void beginChatGptLogin()}
                      >
                        Start OAuth
                      </Button>
                    </div>
                    {oauthAttempt &&
                      oauthAttempt.providerId === selectedProvider.id && (
                        <div className="space-y-2">
                          <a
                            href={oauthAttempt.url}
                            target="_blank"
                            rel="noopener noreferrer"
                            className="text-interactive inline-flex items-center gap-1 hover:underline"
                          >
                            <HugeiconsIcon
                              icon={ExternalLinkIcon}
                              strokeWidth={2}
                              className="size-3"
                              aria-hidden="true"
                            />
                            <span>Open authorization link</span>
                          </a>
                          <div className="flex gap-2">
                            <Input
                              aria-label="OAuth redirect URL or code"
                              value={oauthPasteDraft}
                              onChange={(e) =>
                                setOauthPasteDraft(e.target.value)
                              }
                              placeholder="Paste redirect URL or code…"
                            />
                            <Button
                              type="button"
                              size="sm"
                              disabled={busy || !oauthPasteDraft.trim()}
                              onClick={() => void submitOauthPaste()}
                            >
                              Complete
                            </Button>
                            <Button
                              type="button"
                              size="sm"
                              variant="ghost"
                              onClick={() => {
                                void cancelChatGptLogin(
                                  oauthAttempt.providerId,
                                  oauthAttempt.attemptId,
                                )
                                dispatchWb({
                                  type: "setOauthAttempt",
                                  attempt: null,
                                })
                              }}
                            >
                              Cancel
                            </Button>
                          </div>
                        </div>
                      )}
                    {oauthStatus &&
                      oauthStatus.providerId === selectedProvider.id && (
                        <p className="text-muted-foreground text-2xs">
                          OAuth status: {JSON.stringify(oauthStatus.state)}
                        </p>
                      )}
                  </div>
                )}

                {error && <p className="text-destructive">{error}</p>}
              </>
            ) : (
              <p className="text-muted-foreground">No providers loaded.</p>
            )}
          </div>
        </div>

        <DialogFooter>
          <Button type="button" variant="secondary" size="sm" onClick={onClose}>
            Close
          </Button>
        </DialogFooter>

        <ConfirmDialog
          open={confirmRemove}
          title="Remove provider credential?"
          description={`Delete stored credentials for ${selectedProvider?.displayName ?? "this provider"}?`}
          confirmLabel="Remove"
          destructive
          onCancel={() => setConfirmRemove(false)}
          onConfirm={() => void doRemoveCredential()}
        />
      </DialogContent>
    </Dialog>
  )
}
