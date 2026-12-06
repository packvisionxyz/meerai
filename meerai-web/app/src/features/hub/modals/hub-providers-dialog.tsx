import {
  Copy01Icon,
  Delete02Icon,
  ExternalLinkIcon,
  Key01Icon,
  ShieldAlertIcon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type { ChatGptLoginStartResponse } from "@/protocol/generated"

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
import { useHubStore } from "@/state/hub-store.ts"
import {
  cancelHubChatGptLogin,
  copyProvidersFromAgent,
  fetchHubProviders,
  pasteHubChatGptLogin,
  removeHubProviderCredential,
  resetHubVault,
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
  const [apiKeyDraft, setApiKeyDraft] = useState("")
  const [baseUrlDraft, setBaseUrlDraft] = useState("")
  const [oauthAttempt, setOauthAttempt] =
    useState<ChatGptLoginStartResponse | null>(null)
  const [oauthPaste, setOauthPaste] = useState("")
  const [confirmRemove, setConfirmRemove] = useState(false)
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

  useEffect(() => {
    if (selected) {
      setBaseUrlDraft(selected.baseUrl ?? "")
      setApiKeyDraft("")
    }
  }, [selected?.id, selected?.baseUrl])

  if (!open) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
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

        <div className="border-border bg-surface-subtle/50 divide-border/60 grid min-h-72 grid-cols-1 divide-y overflow-hidden rounded-2xl border text-xs md:grid-cols-[210px_1fr] md:divide-x md:divide-y-0">
          <div className="max-h-80 space-y-1 overflow-y-auto p-2">
            {(providersData?.providers ?? []).map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => setSelectedId(p.id)}
                className={cn(
                  "flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left transition-colors",
                  selected?.id === p.id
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
            {selected ? (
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
                  <div className="border-border bg-surface-subtle space-y-2.5 rounded-2xl border p-3.5">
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
