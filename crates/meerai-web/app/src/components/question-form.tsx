import { Tick02Icon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useEffect, useState } from "react"

import { Button } from "@/components/ui/button.tsx"
import { Textarea } from "@/components/ui/textarea.tsx"
import { cn } from "@/lib/utils.ts"

export interface QuestionOptionItem {
  label: string
  description?: string | null
}

export interface QuestionPromptItem {
  header: string
  question: string
  options: ReadonlyArray<QuestionOptionItem>
  multiple: boolean
}

export interface QuestionAnswerItem {
  header: string
  selected: string[]
}

export function toggleQuestionSelection(
  prev: Readonly<Record<number, string[]>>,
  idx: number,
  label: string,
  multiple: boolean,
): Record<number, string[]> {
  const current = prev[idx] ?? []
  if (!multiple) {
    return { ...prev, [idx]: current.includes(label) ? [] : [label] }
  }
  const next = current.includes(label)
    ? current.filter((item) => item !== label)
    : [...current, label]
  return { ...prev, [idx]: next }
}

export function hasQuestionAnswer(
  questions: ReadonlyArray<QuestionPromptItem>,
  selectedByIdx: Readonly<Record<number, string[]>>,
  customByIdx: Readonly<Record<number, string>>,
): boolean {
  return questions.some((_, idx) => {
    const picked = selectedByIdx[idx] ?? []
    const custom = (customByIdx[idx] ?? "").trim()
    return picked.length > 0 || custom.length > 0
  })
}

export function buildQuestionAnswers(
  questions: ReadonlyArray<QuestionPromptItem>,
  selectedByIdx: Readonly<Record<number, string[]>>,
  customByIdx: Readonly<Record<number, string>>,
): QuestionAnswerItem[] {
  return questions.map((q, idx) => {
    const picked = selectedByIdx[idx] ?? []
    const custom = (customByIdx[idx] ?? "").trim()
    const selected = custom ? [...picked, custom] : picked
    return { header: q.header, selected }
  })
}

export interface QuestionPromptsListProps {
  questions: ReadonlyArray<QuestionPromptItem>
  selectedByIdx: Readonly<Record<number, string[]>>
  customByIdx: Readonly<Record<number, string>>
  onToggleOption: (idx: number, label: string, multiple: boolean) => void
  onChangeCustom: (idx: number, value: string) => void
  className?: string
}

export function QuestionPromptsList({
  questions,
  selectedByIdx,
  customByIdx,
  onToggleOption,
  onChangeCustom,
  className,
}: QuestionPromptsListProps) {
  return (
    <div className={className}>
      {questions.map((prompt, idx) => {
        const chosen = selectedByIdx[idx] ?? []
        const customLabel = prompt.header || `question ${idx + 1}`
        return (
          <div key={`${idx}:${prompt.header}`} className="space-y-2.5">
            {prompt.header && (
              <div className="text-faint text-2xs font-medium tracking-wide uppercase">
                {prompt.header}
              </div>
            )}
            <div className="text-foreground text-xs leading-relaxed font-medium whitespace-pre-wrap break-words">
              {prompt.question}
            </div>
            {prompt.options.length > 0 && (
              <div className="space-y-1.5">
                {prompt.options.map((opt) => {
                  const active = chosen.includes(opt.label)
                  return (
                    <button
                      key={opt.label}
                      type="button"
                      aria-pressed={active}
                      onClick={() =>
                        onToggleOption(idx, opt.label, prompt.multiple)
                      }
                      className={cn(
                        "flex w-full items-start gap-2.5 rounded-2xl border px-3.5 py-2.5 text-left transition-all",
                        active
                          ? "border-primary/60 bg-surface-active text-foreground shadow-2xs"
                          : "border-hairline bg-surface-subtle/60 text-muted-foreground hover:bg-surface-hover hover:text-foreground",
                      )}
                    >
                      <span
                        className={cn(
                          "mt-0.5 flex size-4 shrink-0 items-center justify-center border transition-colors",
                          prompt.multiple ? "rounded-md" : "rounded-full",
                          active
                            ? "border-primary bg-primary text-primary-foreground"
                            : "border-hairline bg-background",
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
            )}
            <Textarea
              aria-label={`Custom answer for ${customLabel}`}
              value={customByIdx[idx] ?? ""}
              onChange={(e) => onChangeCustom(idx, e.target.value)}
              placeholder="Or type a custom response…"
              rows={2}
              className="min-h-9 resize-y px-3 py-2 text-xs"
            />
          </div>
        )
      })}
    </div>
  )
}

export interface QuestionFormProps {
  requestKey: string
  questions: ReadonlyArray<QuestionPromptItem>
  onSubmitAnswers: (answers: QuestionAnswerItem[]) => Promise<void>
  onCancelQuestion: () => Promise<void>
  cancelLabel?: string
  submitLabel?: string
  bodyClassName?: string
  footerClassName?: string
}

export function QuestionForm({
  requestKey,
  questions,
  onSubmitAnswers,
  onCancelQuestion,
  cancelLabel = "Cancel",
  submitLabel = "Submit answers",
  bodyClassName = "max-h-[60svh] space-y-4 overflow-y-auto pr-1 text-xs",
  footerClassName = "flex flex-wrap justify-end gap-2 pt-3",
}: QuestionFormProps) {
  const [selectedByIdx, setSelectedByIdx] = useState<Record<number, string[]>>(
    {},
  )
  const [customByIdx, setCustomByIdx] = useState<Record<number, string>>({})
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    setSelectedByIdx({})
    setCustomByIdx({})
    setError(null)
  }, [requestKey])

  const hasAnyAnswer = hasQuestionAnswer(questions, selectedByIdx, customByIdx)

  const handleSubmit = async () => {
    if (submitting || !hasAnyAnswer) return
    setSubmitting(true)
    setError(null)
    try {
      const answers = buildQuestionAnswers(questions, selectedByIdx, customByIdx)
      await onSubmitAnswers(answers)
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to submit answer")
    } finally {
      setSubmitting(false)
    }
  }

  const handleCancel = async () => {
    if (submitting) return
    setSubmitting(true)
    setError(null)
    try {
      await onCancelQuestion()
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to cancel question")
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <div>
      <div className={bodyClassName}>
        <QuestionPromptsList
          questions={questions}
          selectedByIdx={selectedByIdx}
          customByIdx={customByIdx}
          onToggleOption={(idx, label, multiple) =>
            setSelectedByIdx((prev) =>
              toggleQuestionSelection(prev, idx, label, multiple),
            )
          }
          onChangeCustom={(idx, value) =>
            setCustomByIdx((prev) => ({ ...prev, [idx]: value }))
          }
          className="space-y-3"
        />
        {error && <p className="text-destructive">{error}</p>}
      </div>

      <div className={footerClassName}>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={submitting}
          onClick={() => void handleCancel()}
        >
          {cancelLabel}
        </Button>
        <Button
          type="button"
          size="sm"
          disabled={submitting || !hasAnyAnswer}
          onClick={() => void handleSubmit()}
        >
          {submitLabel}
        </Button>
      </div>
    </div>
  )
}
