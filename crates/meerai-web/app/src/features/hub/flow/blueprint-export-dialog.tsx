import {
  Alert02Icon,
  Copy01Icon,
  Download01Icon,
  RefreshIcon,
  Tick02Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useCallback, useEffect, useState } from "react"

import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import * as hubApi from "@/transport/hub-api.ts"

export interface BlueprintExportDialogProps {
  open: boolean
  workspace: string
  onExported?: () => void
  onClose: () => void
}

export function BlueprintExportDialog({
  open,
  workspace,
  onExported,
  onClose,
}: BlueprintExportDialogProps) {
  const [yaml, setYaml] = useState("")
  const [existingSha, setExistingSha] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [exporting, setExporting] = useState(false)
  const [conflictSha, setConflictSha] = useState<string | null | undefined>(
    undefined,
  )
  const [error, setError] = useState<string | null>(null)
  const [savedNotice, setSavedNotice] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)

  const loadPreview = useCallback(async () => {
    if (!workspace) return
    setLoading(true)
    setError(null)
    setConflictSha(undefined)
    try {
      const preview = await hubApi.fetchWorkspaceBlueprint(workspace)
      setYaml(preview.yaml)
      setExistingSha(preview.existing_sha256 ?? null)
    } catch (e) {
      setError(
        e instanceof Error ? e.message : "Failed to load blueprint preview",
      )
    } finally {
      setLoading(false)
    }
  }, [workspace])

  useEffect(() => {
    if (!open) {
      setSavedNotice(null)
      setConflictSha(undefined)
      setError(null)
      return
    }
    void loadPreview()
  }, [open, loadPreview])

  async function handleExport(overrideSha?: string | null) {
    setExporting(true)
    setError(null)
    setSavedNotice(null)
    try {
      const result = await hubApi.exportWorkspaceBlueprint({
        workspace,
        base_sha256: overrideSha !== undefined ? overrideSha : existingSha,
      })
      if (!result.ok) {
        setYaml(result.conflict.yaml)
        setConflictSha(result.conflict.existing_sha256 ?? null)
        return
      }
      setYaml(result.data.yaml)
      setExistingSha(result.data.sha256)
      setConflictSha(undefined)
      setSavedNotice(
        `Exported .meerai/hub.yml (sha256 ${result.data.sha256.slice(0, 12)})`,
      )
      onExported?.()
    } catch (e) {
      setError(e instanceof Error ? e.message : "Blueprint export failed")
    } finally {
      setExporting(false)
    }
  }

  function handleCopy() {
    if (typeof navigator !== "undefined" && navigator.clipboard && yaml) {
      void navigator.clipboard
        .writeText(yaml)
        .then(() => {
          setCopied(true)
          setTimeout(() => setCopied(false), 1500)
        })
        .catch(() => {})
    }
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
        <DialogHeader>
          <DialogTitle>Export Team Blueprint (.meerai/hub.yml)</DialogTitle>
          <DialogDescription>
            Generates a portable YAML blueprint from the live Hub roster and
            triggers. Worker auto mode is downgraded to ask, and secrets or
            webhook tokens are never written. Export does not auto-trust
            .meerai/hub.yml.
          </DialogDescription>
        </DialogHeader>

        {error && (
          <div
            role="alert"
            className="border-destructive/40 bg-status-error-bg text-destructive rounded-xl border px-3 py-2 text-xs"
          >
            {error}
          </div>
        )}

        {conflictSha !== undefined && (
          <div className="border-warning/40 bg-status-warning-bg text-foreground flex flex-wrap items-center justify-between gap-2 rounded-xl border px-3 py-2 text-xs">
            <span className="flex items-center gap-1.5">
              <HugeiconsIcon
                icon={Alert02Icon}
                strokeWidth={2}
                className="text-warning size-3.5"
                aria-hidden="true"
              />
              <span>
                .meerai/hub.yml changed on disk since this dialog opened.
              </span>
            </span>
            <div className="flex gap-1.5">
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={() => void loadPreview()}
              >
                <HugeiconsIcon
                  icon={RefreshIcon}
                  strokeWidth={2}
                  className="size-3"
                  aria-hidden="true"
                />
                <span>Reload</span>
              </Button>
              <Button
                type="button"
                size="xs"
                variant="destructive"
                disabled={exporting}
                onClick={() => void handleExport(conflictSha)}
              >
                Overwrite disk file
              </Button>
            </div>
          </div>
        )}

        {savedNotice && (
          <div className="border-success/40 bg-status-success-bg text-success rounded-xl border px-3 py-2 text-xs">
            {savedNotice}
          </div>
        )}

        <pre className="border-hairline bg-surface text-foreground text-2xs max-h-80 overflow-auto rounded-xl border p-3.5 font-mono leading-relaxed">
          {loading
            ? "Loading blueprint preview…"
            : yaml || "# Empty workspace roster"}
        </pre>

        <DialogFooter className="gap-2 sm:justify-between">
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={handleCopy}
            disabled={!yaml}
          >
            {copied ? (
              <HugeiconsIcon
                icon={Tick02Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            ) : (
              <HugeiconsIcon
                icon={Copy01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
            )}
            <span>{copied ? "Copied" : "Copy YAML"}</span>
          </Button>
          <div className="flex gap-2">
            <Button type="button" size="sm" variant="ghost" onClick={onClose}>
              Close
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={loading || exporting}
              onClick={() => void handleExport()}
            >
              <HugeiconsIcon
                icon={Download01Icon}
                strokeWidth={2}
                className="size-3.5"
                aria-hidden="true"
              />
              <span>{exporting ? "Exporting…" : "Write .meerai/hub.yml"}</span>
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
