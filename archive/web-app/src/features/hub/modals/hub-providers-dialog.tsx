import {
  Add01Icon,
  Copy01Icon,
  Delete02Icon,
  ExternalLinkIcon,
  Key01Icon,
  ShieldAlertIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type {
  ChatGptLoginStartResponse,
  SaveCustomProviderRequest,
} from "@/protocol/generated"

import { ConfirmDialog } from "@/components/confirm-dialog.tsx"
import { CustomProviderForm } from "@/components/custom-provider-form.tsx"
import { ResizeHandle } from "@/components/resize-handle.tsx"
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
import { useResizablePanel } from "@/lib/use-resizable-panel.ts"
import { cn } from "@/lib/utils.ts"
import { useHubStore } from "@/state/hub-store.ts"
import {
  cancelHubChatGptLogin,
  copyProvidersFromAgent,
  deleteHubCustomProvider,
  fetchHubProviders,
  pasteHubChatGptLogin,
  removeHubProviderCredential,
  resetHubVault,
  saveHubCustomProvider,
  setHubProviderApiKey,
  setHubProviderBaseUrl,
  startHubChatGptLogin,
} from "@/transport/hub-api.ts"

export interface HubProvidersDialogProps {
  open: boolean
  initialProviderId?: string
  onClose: () => void
}

export function HubProvidersDialog({
  open,
  initialProviderId,
  onClose,
}: HubProvidersDialogProps) {
  const providersData = useHubStore((s) => s.hub.hubProviders)
  const dispatchHub = useHubStore((s) => s.dispatch)

  const [selectedId, setSelectedId] = useState(initialProviderId ?? "")
  const { size: listWidth, handleProps: listHandleProps } = useResizablePanel({
    storageKey: "providers-dialog-list",
    defaultSize: 224,
    minSize: 170,
    maxSize: 340,
    edge: "right",
    label: "Resize providers list",
  })
  const [customMode, setCustomMode] = useState<"none" | "new" | "edit">("none")
  const [apiKeyDraft, setApiKeyDraft] = useState("")
  const [baseUrlDraft, setBaseUrlDraft] = useState("")
  const [oauthAttempt, setOauthAttempt] =
    useState<ChatGptLoginStartResponse | null>(null)
  const [oauthPaste, setOauthPaste] = useState("")
  const [confirmRemove, setConfirmRemove] = useState(false)
  const [confirmDeleteProvider, setConfirmDeleteProvider] = useState(false)
  const [confirmResetVault, setConfirmResetVault] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const refresh = async () => {
    const providers = await fetchHubProviders()
    dispatchHub({ type: "setHubProviders", providers })
    return providers
  }

  useEffect(() => {
    if (!open) return
    setCustomMode("none")
    setConfirmDeleteProvider(false)
    setError(null)
    setNotice(null)
    void refresh()
      .then((data) => {
        const first =
          initialProviderId ||
          data.defaultProvider ||
          data.providers[0]?.id ||
          ""
        setSelectedId((prev) => prev || first)
      })
      .catch((err) =>
        setError(
          err instanceof Error ? err.message : "Failed to load Hub providers",
        ),
      )
  }, [open, initialProviderId])

  const selected =
    providersData?.providers.find((p) => p.id === selectedId) ??
    providersData?.providers[0] ??
    null

  const editContextWindow =
    customMode === "edit" && selected?.defaultModel
      ? ((providersData?.models ?? []).find(
          (m) =>
            m.provider === selected.id && m.id === selected.defaultModel,
        )?.contextWindowTokens ?? null)
      : null

  useEffect(() => {
    if (selected) {
      setBaseUrlDraft(selected.baseUrl ?? "")
      setApiKeyDraft("")
    }
  }, [selected?.id, selected?.baseUrl])

  if (!open) return null

  const handleSaveCustomProvider = async (req: SaveCustomProviderRequest) => {
    if (busy) return
    setBusy(true)
    setError(null)
    setNotice(null)
    try {
      const res = await saveHubCustomProvider(req)
      dispatchHub({ type: "setHubProviders", providers: res.providers })
      setSelectedId(res.providerId)
      setCustomMode("none")
      setNotice(`Saved custom Hub provider ${res.providerId}`)
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to save custom provider",
      )
    } finally {
      setBusy(false)
    }
  }

  const doDeleteCustomProvider = async () => {
    if (!selected || !selected.isCustom || busy) return
    setBusy(true)
    setError(null)
    setNotice(null)
    try {
      const res = await deleteHubCustomProvider(selected.id)
      dispatchHub({ type: "setHubProviders", providers: res.providers })
      setConfirmDeleteProvider(false)
      setCustomMode("none")
      setSelectedId(
        res.providers.defaultProvider || res.providers.providers[0]?.id || "",
      )
      setNotice(`Deleted custom Hub provider ${res.providerId}`)
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : "Failed to delete custom provider",
      )
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-3xl!">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <HugeiconsIcon
              icon={Key01Icon}
              strokeWidth={2}
              className="text-primary size-4"
              aria-hidden="true"
            />
            <DialogTitle>Hub Providers & Vault</DialogTitle>
          </div>
          <DialogDescription>
            Hub credentials are stored separately from Agent credentials in an
            isolated vault.
          </DialogDescription>
        </DialogHeader>

        <div className="border-hairline bg-surface-subtle/50 divide-border/60 flex min-h-80 max-h-[70svh] flex-col divide-y overflow-hidden rounded-2xl border text-xs md:flex-row md:divide-y-0">
          <div
            style={{ ["--pane-w" as string]: `${listWidth}px` }}
            className="md:border-hairline max-h-48 w-full space-y-1 overflow-y-auto p-2 md:max-h-none md:w-[var(--pane-w)] md:shrink-0 md:border-r"
          >
            <Button
              type="button"
              variant={customMode === "new" ? "default" : "outline"}
              size="xs"
              className="mb-1.5 w-full justify-start"
              onClick={() => {
                setError(null)
                setNotice(null)
                setCustomMode("new")
              }}
            >
              <HugeiconsIcon
                icon={Add01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>Add custom provider</span>
            </Button>
            {(providersData?.providers ?? []).map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => {
                  setCustomMode("none")
                  setError(null)
                  setNotice(null)
                  setSelectedId(p.id)
                }}
                className={cn(
                  "flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left transition-colors",
                  customMode === "none" && selected?.id === p.id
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

          <ResizeHandle
            orientation="vertical"
            handleProps={listHandleProps}
            className="hidden md:flex"
          />

          <div className="bg-panel min-w-0 flex-1 space-y-4 overflow-y-auto p-4">
            {customMode !== "none" ? (
              <CustomProviderForm
                initialProvider={customMode === "edit" ? selected : null}
                initialContextWindow={editContextWindow}
                showSampling={false}
                busy={busy}
                error={error}
                onCancel={() => {
                  setError(null)
                  setCustomMode("none")
                }}
                onDelete={
                  customMode === "edit" && selected?.isCustom
                    ? () => setConfirmDeleteProvider(true)
                    : undefined
                }
                onSubmit={handleSaveCustomProvider}
              />
            ) : selected ? (
              <>
                <div className="flex items-center justify-between gap-2">
                  <div>
                    <div className="text-foreground text-md font-semibold">
                      {selected.displayName}
                    </div>
                    <div className="text-faint text-2xs font-mono">
                      {selected.id} · {selected.adapter}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    {selected.isCustom && (
                      <>
                        <Button
                          type="button"
                          variant="outline"
                          size="xs"
                          onClick={() => {
                            setError(null)
                            setNotice(null)
                            setCustomMode("edit")
                          }}
                        >
                          Edit
                        </Button>
                        <Button
                          type="button"
                          variant="outline"
                          size="xs"
                          className="text-destructive"
                          onClick={() => setConfirmDeleteProvider(true)}
                        >
                          <HugeiconsIcon
                            icon={Delete02Icon}
                            strokeWidth={2}
                            className="size-3"
                            aria-hidden="true"
                          />
                          <span>Delete</span>
                        </Button>
                      </>
                    )}
                    {selected.configured && (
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
                </div>

                <div className="space-y-1.5">
                  <label
                    htmlFor="hub-provider-api-key"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Hub API Key
                  </label>
                  <div className="flex gap-2">
                    <Input
                      id="hub-provider-api-key"
                      type="password"
                      value={apiKeyDraft}
                      onChange={(e) => setApiKeyDraft(e.target.value)}
                      placeholder="Paste API key…"
                    />
                    <Button
                      type="button"
                      size="sm"
                      disabled={busy || !apiKeyDraft.trim()}
                      onClick={() => {
                        setBusy(true)
                        setError(null)
                        void setHubProviderApiKey(
                          selected.id,
                          apiKeyDraft.trim(),
                        )
                          .then((providers) => {
                            dispatchHub({ type: "setHubProviders", providers })
                            setApiKeyDraft("")
                            setNotice(
                              `Saved Hub API key for ${selected.displayName}`,
                            )
                          })
                          .catch((err) =>
                            setError(
                              err instanceof Error
                                ? err.message
                                : "Save failed",
                            ),
                          )
                          .finally(() => setBusy(false))
                      }}
                    >
                      Save
                    </Button>
                  </div>
                </div>

                <div className="space-y-1.5">
                  <label
                    htmlFor="hub-provider-base-url"
                    className="text-muted-foreground text-2xs block font-medium"
                  >
                    Base URL override
                  </label>
                  <div className="flex gap-2">
                    <Input
                      id="hub-provider-base-url"
                      value={baseUrlDraft}
                      onChange={(e) => setBaseUrlDraft(e.target.value)}
                      placeholder="https://api.example.com/v1"
                    />
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      disabled={busy}
                      onClick={() => {
                        setBusy(true)
                        setError(null)
                        void setHubProviderBaseUrl(
                          selected.id,
                          baseUrlDraft.trim() ? baseUrlDraft.trim() : null,
                        )
                          .then((providers) => {
                            dispatchHub({ type: "setHubProviders", providers })
                            setNotice(
                              `Updated Base URL for ${selected.displayName}`,
                            )
                          })
                          .catch((err) =>
                            setError(
                              err instanceof Error
                                ? err.message
                                : "Update failed",
                            ),
                          )
                          .finally(() => setBusy(false))
                      }}
                    >
                      Save URL
                    </Button>
                  </div>
                </div>

                {(selected.authKind === "oAuth" ||
                  selected.authKind === "either") && (
                  <div className="border-hairline bg-surface-subtle space-y-2.5 rounded-2xl border p-3.5">
                    <div className="flex items-center justify-between">
                      <span className="font-medium">ChatGPT OAuth</span>
                      <Button
                        type="button"
                        size="xs"
                        disabled={busy}
                        onClick={() => {
                          setBusy(true)
                          void startHubChatGptLogin(selected.id)
                            .then(setOauthAttempt)
                            .catch((err) =>
                              setError(
                                err instanceof Error
                                  ? err.message
                                  : "OAuth start failed",
                              ),
                            )
                            .finally(() => setBusy(false))
                        }}
                      >
                        Start OAuth
                      </Button>
                    </div>
                    {oauthAttempt &&
                      oauthAttempt.providerId === selected.id && (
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
                              value={oauthPaste}
                              onChange={(e) => setOauthPaste(e.target.value)}
                              placeholder="Paste redirect URL or code…"
                            />
                            <Button
                              type="button"
                              size="sm"
                              disabled={busy || !oauthPaste.trim()}
                              onClick={() => {
                                setBusy(true)
                                void pasteHubChatGptLogin(
                                  oauthAttempt.providerId,
                                  oauthAttempt.attemptId,
                                  oauthPaste.trim(),
                                )
                                  .then((providers) => {
                                    dispatchHub({
                                      type: "setHubProviders",
                                      providers,
                                    })
                                    setOauthAttempt(null)
                                    setOauthPaste("")
                                  })
                                  .catch((err) =>
                                    setError(
                                      err instanceof Error
                                        ? err.message
                                        : "OAuth failed",
                                    ),
                                  )
                                  .finally(() => setBusy(false))
                              }}
                            >
                              Complete
                            </Button>
                            <Button
                              type="button"
                              size="sm"
                              variant="ghost"
                              onClick={() => {
                                void cancelHubChatGptLogin(
                                  oauthAttempt.providerId,
                                  oauthAttempt.attemptId,
                                )
                                setOauthAttempt(null)
                              }}
                            >
                              Cancel
                            </Button>
                          </div>
                        </div>
                      )}
                  </div>
                )}

                {notice && <p className="text-success">{notice}</p>}
                {error && <p className="text-destructive">{error}</p>}
              </>
            ) : (
              <p className="text-muted-foreground">
                No Hub providers available.
              </p>
            )}
          </div>
        </div>

        <DialogFooter className="flex-wrap justify-between">
          <div className="flex items-center gap-2">
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={busy}
              onClick={() => {
                setBusy(true)
                setError(null)
                void copyProvidersFromAgent()
                  .then(async (res) => {
                    await refresh()
                    setNotice(
                      `Copied ${res.copied} provider(s), skipped ${res.skipped}.`,
                    )
                  })
                  .catch((err) =>
                    setError(
                      err instanceof Error
                        ? err.message
                        : "Copy from Agent failed",
                    ),
                  )
                  .finally(() => setBusy(false))
              }}
            >
              <HugeiconsIcon
                icon={Copy01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>Copy from Agent vault</span>
            </Button>
            <Button
              type="button"
              size="sm"
              variant="destructive"
              disabled={busy}
              onClick={() => setConfirmResetVault(true)}
            >
              <HugeiconsIcon
                icon={ShieldAlertIcon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>Reset Hub vault</span>
            </Button>
          </div>
          <Button type="button" size="sm" variant="secondary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>

        <ConfirmDialog
          open={confirmRemove}
          title="Remove Hub credential?"
          description={`Remove stored Hub credential for ${selected?.displayName ?? ""}?`}
          confirmLabel="Remove"
          destructive
          onCancel={() => setConfirmRemove(false)}
          onConfirm={() => {
            if (!selected) return
            setConfirmRemove(false)
            void removeHubProviderCredential(selected.id)
              .then((providers) =>
                dispatchHub({ type: "setHubProviders", providers }),
              )
              .catch((err) =>
                setError(err instanceof Error ? err.message : "Remove failed"),
              )
          }}
        />

        <ConfirmDialog
          open={confirmDeleteProvider}
          title="Delete Hub custom provider?"
          description={`Delete ${selected?.displayName ?? "this provider"} (${selected?.id ?? ""}), its Hub key, and its model history?`}
          confirmLabel="Delete provider"
          destructive
          onCancel={() => setConfirmDeleteProvider(false)}
          onConfirm={() => void doDeleteCustomProvider()}
        />

        <ConfirmDialog
          open={confirmResetVault}
          title="Reset Hub vault?"
          description="Erase all encrypted provider credentials stored inside the Hub vault."
          confirmLabel="Reset Hub vault"
          destructive
          onCancel={() => setConfirmResetVault(false)}
          onConfirm={() => {
            setConfirmResetVault(false)
            void resetHubVault()
              .then(() => refresh())
              .then(() => setNotice("Hub vault reset."))
              .catch((err) =>
                setError(
                  err instanceof Error ? err.message : "Vault reset failed",
                ),
              )
          }}
        />
      </DialogContent>
    </Dialog>
  )
}
