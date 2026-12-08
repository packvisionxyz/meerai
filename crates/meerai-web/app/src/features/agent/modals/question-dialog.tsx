import { HelpCircleIcon, Tick02Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import type { QuestionRequestDto } from "@/protocol/generated"

import { Button } from "@/components/ui/button.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { cn } from "@/lib/utils.ts"
import { answerQuestion } from "@/transport/agent-api.ts"

export interface QuestionDialogProps {
  sessionId: string
  question: QuestionRequestDto | null
}

export function QuestionDialog({ sessionId, question }: QuestionDialogProps) {
  const [selectedByHeader, setSelectedByHeader] = useState<
    Record<string, string[]>
  >({})
  const [customByHeader, setCustomByHeader] = useState<Record<string, string>>(
    {},
  )
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    setSelectedByHeader({})
    setCustomByHeader({})
    setError(null)
  }, [question?.requestId])

  if (!question) return null

  const toggleOption = (header: string, label: string, multiple: boolean) => {
    setSelectedByHeader((prev) => {
      const current = prev[header] ?? []
      if (!multiple) {
        return { ...prev, [header]: [label] }
      }
      const next = current.includes(label)
        ? current.filter((item) => item !== label)
        : [...current, label]
      return { ...prev, [header]: next }
    })
  }

  const handleSubmit = async (cancel: boolean) => {
    if (submitting) return
    setSubmitting(true)
    setError(null)
    try {
      const answers = cancel
        ? []
        : question.questions.map((q) => {
            const picked = selectedByHeader[q.header] ?? []
            const custom = (customByHeader[q.header] ?? "").trim()
            const combined = custom ? [...picked, custom] : picked
            return { header: q.header, selected: combined }
          })
      await answerQuestion(sessionId, question.requestId, { answers, cancel })
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to submit answer")
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) void handleSubmit(true)
      }}
    >
      <DialogContent className="sm:max-w-2xl!" showCloseButton={false}>
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            <span className="bg-status-info-bg text-info flex size-7 shrink-0 items-center justify-center rounded-full">
              <HugeiconsIcon
                icon={HelpCircleIcon}
                strokeWidth={2}
                className="size-4"
                aria-hidden="true"
              />
            </span>
            <DialogTitle>Question for you</DialogTitle>
          </div>
          <DialogDescription>
            Select an option or enter a custom answer below.
          </DialogDescription>
        </DialogHeader>

        <div className="max-h-[60svh] space-y-4 overflow-y-auto pr-1 text-xs">
          {question.questions.map((prompt) => {
            const chosen = selectedByHeader[prompt.header] ?? []
            return (
              <div key={prompt.header} className="space-y-2.5">
                <div className="text-faint text-2xs font-medium tracking-wide uppercase">
                  {prompt.header}
                </div>
                <div className="text-foreground text-xs leading-relaxed font-medium whitespace-pre-wrap break-words">
                  {prompt.question}
                </div>
                <div className="space-y-1.5">
                  {prompt.options.map((opt) => {
                    const active = chosen.includes(opt.label)
                    return (
                      <button
                        key={opt.label}
                        type="button"
                        onClick={() =>
                          toggleOption(
                            prompt.header,
                            opt.label,
                            prompt.multiple,
                          )
                        }
                        className={cn(
                          "flex w-full items-start gap-2.5 rounded-2xl border px-3.5 py-2.5 text-left transition-all",
                          active
                            ? "border-primary/60 bg-surface-active text-foreground shadow-2xs"
                            : "border-border bg-surface-subtle/60 text-muted-foreground hover:bg-surface-hover hover:text-foreground",
                        )}
                      >
                        <span
                          className={cn(
                            "mt-0.5 flex size-4 shrink-0 items-center justify-center border transition-colors",
                            prompt.multiple ? "rounded-md" : "rounded-full",
                            active
                              ? "border-primary bg-primary text-primary-foreground"
                              : "border-border bg-background",
                          )}
                          aria-hidden="true"
                        >
                          {active && (
                            <HugeiconsIcon
                              icon={Tick02Icon}
                              strokeWidth={2.5}
                              className="size-2.5"
                            />
                          )}
                        </span>
                        <span className="min-w-0 flex-1 space-y-0.5">
                          <span className="text-foreground block font-medium whitespace-pre-wrap break-words">
                            {opt.label}
                          </span>
                          {opt.description && (
                            <span className="text-faint text-2xs block whitespace-pre-wrap break-words">
                              {opt.description}
                            </span>
                          )}
                        </span>
                      </button>
                    )
                  })}
                </div>
                <Textarea
                  aria-label={`Custom answer for ${prompt.header}`}
                  value={customByHeader[prompt.header] ?? ""}
                  onChange={(e) =>
                    setCustomByHeader((prev) => ({
                      ...prev,
                      [prompt.header]: e.target.value,
                    }))
                  }
                  placeholder="Or type a custom response…"
                  rows={2}
                  className="min-h-9 resize-y px-3 py-2 text-xs"
                />
              </div>
            )
          })}
          {error && <p className="text-destructive">{error}</p>}
        </div>

        <DialogFooter>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={submitting}
            onClick={() => void handleSubmit(true)}
          >
            Cancel
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={submitting}
            onClick={() => void handleSubmit(false)}
          >
            Submit answers
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
