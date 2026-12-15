import { useEffect, useRef, useState, type ReactNode } from "react"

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

export function ConfirmDialog({
  open,
  title,
  description,
  confirmLabel = "Confirm",
  cancelLabel = "Cancel",
  destructive = false,
  busy = false,
  confirmPhrase,
  children,
  onConfirm,
  onCancel,
}: {
  open: boolean
  title: string
  description: string
  confirmLabel?: string
  cancelLabel?: string
  destructive?: boolean
  busy?: boolean
  confirmPhrase?: string
  children?: ReactNode
  onConfirm: () => void
  onCancel: () => void
}) {
  const cancelRef = useRef<HTMLButtonElement | null>(null)
  const [typed, setTyped] = useState("")

  useEffect(() => {
    if (!open) {
      setTyped("")
      return
    }
    const frame = requestAnimationFrame(() => cancelRef.current?.focus())
    return () => cancelAnimationFrame(frame)
  }, [open])

  const needsPhrase = Boolean(confirmPhrase)
  const phraseSatisfied = !needsPhrase || typed.trim() === confirmPhrase

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onCancel()}>
      <DialogContent className="sm:max-w-md!">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>

        {needsPhrase && (
          <div className="space-y-1">
            <label
              htmlFor="confirm-phrase"
              className="text-muted-foreground text-2xs block font-medium"
            >
              Type <span className="text-foreground font-mono">{confirmPhrase}</span>{" "}
              to confirm
            </label>
            <Input
              id="confirm-phrase"
              value={typed}
              autoComplete="off"
              onChange={(e) => setTyped(e.target.value)}
              aria-invalid={typed.length > 0 && !phraseSatisfied}
            />
          </div>
        )}

        {children}

        <DialogFooter>
          <Button
            ref={cancelRef}
            type="button"
            size="sm"
            variant="ghost"
            onClick={onCancel}
            disabled={busy}
          >
            {cancelLabel}
          </Button>
          <Button
            type="button"
            size="sm"
            variant={destructive ? "destructive" : "default"}
            onClick={onConfirm}
            disabled={busy || !phraseSatisfied}
          >
            {confirmLabel}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
