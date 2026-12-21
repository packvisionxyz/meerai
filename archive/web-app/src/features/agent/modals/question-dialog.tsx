import { HelpCircleIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"
import { useRef } from "react"

import type { QuestionRequestDto } from "@/protocol/generated"

import { QuestionForm } from "@/components/question-form.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { answerQuestion } from "@/transport/agent-api.ts"

export interface QuestionDialogProps {
  sessionId: string
  question: QuestionRequestDto | null
}

export function QuestionDialog({ sessionId, question }: QuestionDialogProps) {
  const cancellingRef = useRef(false)

  if (!question) return null

  const cancelQuestion = async () => {
    if (cancellingRef.current) return
    cancellingRef.current = true
    try {
      await answerQuestion(sessionId, question.requestId, {
        answers: [],
        cancel: true,
      })
    } finally {
      cancellingRef.current = false
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) void cancelQuestion()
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

        <QuestionForm
          requestKey={question.requestId}
          questions={question.questions}
          cancelLabel="Cancel"
          submitLabel="Submit answers"
          onSubmitAnswers={async (answers) => {
            await answerQuestion(sessionId, question.requestId, {
              answers,
              cancel: false,
            })
          }}
          onCancelQuestion={cancelQuestion}
        />
      </DialogContent>
    </Dialog>
  )
}
