import { HelpCircleIcon } from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import type { InboxItemDto } from "@/protocol/generated"

import {
  QuestionForm,
  type QuestionPromptItem,
} from "@/components/question-form.tsx"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx"
import { answerHubQuestion } from "@/transport/hub-api.ts"

export interface HubQuestionDialogProps {
  open: boolean
  item: InboxItemDto | null
  onResolved: () => void | Promise<void>
  onClose: () => void
}

export function resolveHubQuestionPrompts(
  item: InboxItemDto,
): ReadonlyArray<QuestionPromptItem> {
  if (item.questions && item.questions.length > 0) {
    return item.questions
  }
  return [
    {
      header: "Response",
      question: item.preview?.title || "Provide an answer to continue.",
      options: [],
      multiple: false,
    },
  ]
}

export function HubQuestionDialog({
  open,
  item,
  onResolved,
  onClose,
}: HubQuestionDialogProps) {
  if (!open || !item) return null

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl!">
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
            <DialogTitle>Question from {item.agent_name}</DialogTitle>
          </div>
          <DialogDescription>
            Select an option or enter a custom answer below.
          </DialogDescription>
        </DialogHeader>

        <QuestionForm
          requestKey={`${item.session_id}:${item.request_id}`}
          questions={resolveHubQuestionPrompts(item)}
          cancelLabel="Cancel question"
          submitLabel="Submit answers"
          onSubmitAnswers={async (answers) => {
            await answerHubQuestion(item.session_id, item.request_id, {
              answers,
              rerun: false,
              prompt: null,
            })
            await onResolved()
            onClose()
          }}
          onCancelQuestion={async () => {
            await answerHubQuestion(item.session_id, item.request_id, {
              answers: null,
              rerun: false,
              prompt: null,
            })
            await onResolved()
            onClose()
          }}
        />
      </DialogContent>
    </Dialog>
  )
}
