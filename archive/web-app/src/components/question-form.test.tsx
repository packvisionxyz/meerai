// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { QuestionForm, type QuestionPromptItem } from "./question-form.tsx"

afterEach(cleanup)

const PROMPTS: QuestionPromptItem[] = [
  {
    header: "Port",
    question: "Which port should the server bind?",
    options: [
      { label: "3000", description: "Default dev port" },
      { label: "8080", description: "Alternate port" },
    ],
    multiple: false,
  },
  {
    header: "Checks",
    question: "Which checks should run?",
    options: [
      { label: "Lint", description: null },
      { label: "Tests", description: null },
    ],
    multiple: true,
  },
]

describe("QuestionForm", () => {
  it("disables submit until an option or custom answer is entered", () => {
    render(
      <QuestionForm
        requestKey="req-1"
        questions={PROMPTS}
        onSubmitAnswers={vi.fn()}
        onCancelQuestion={vi.fn()}
      />,
    )

    const submit = screen.getByRole("button", { name: "Submit answers" })
    expect(submit.hasAttribute("disabled")).toBe(true)

    fireEvent.click(screen.getByRole("button", { name: /3000/ }))
    expect(submit.hasAttribute("disabled")).toBe(false)

    fireEvent.click(screen.getByRole("button", { name: /3000/ }))
    expect(submit.hasAttribute("disabled")).toBe(true)

    fireEvent.change(screen.getByLabelText("Custom answer for Port"), {
      target: { value: "  " },
    })
    expect(submit.hasAttribute("disabled")).toBe(true)

    fireEvent.change(screen.getByLabelText("Custom answer for Port"), {
      target: { value: "4000" },
    })
    expect(submit.hasAttribute("disabled")).toBe(false)
  })

  it("supports single-select switching, multi-select toggling, and combines trimmed custom text", async () => {
    const onSubmitAnswers = vi.fn().mockResolvedValue(undefined)
    render(
      <QuestionForm
        requestKey="req-2"
        questions={PROMPTS}
        onSubmitAnswers={onSubmitAnswers}
        onCancelQuestion={vi.fn()}
      />,
    )

    const opt3000 = screen.getByRole("button", { name: /3000/ })
    const opt8080 = screen.getByRole("button", { name: /8080/ })
    fireEvent.click(opt3000)
    expect(opt3000.getAttribute("aria-pressed")).toBe("true")
    fireEvent.click(opt8080)
    expect(opt3000.getAttribute("aria-pressed")).toBe("false")
    expect(opt8080.getAttribute("aria-pressed")).toBe("true")

    const lint = screen.getByRole("button", { name: "Lint" })
    const tests = screen.getByRole("button", { name: "Tests" })
    fireEvent.click(lint)
    fireEvent.click(tests)
    expect(lint.getAttribute("aria-pressed")).toBe("true")
    expect(tests.getAttribute("aria-pressed")).toBe("true")
    fireEvent.click(lint)
    expect(lint.getAttribute("aria-pressed")).toBe("false")
    expect(tests.getAttribute("aria-pressed")).toBe("true")

    fireEvent.change(screen.getByLabelText("Custom answer for Port"), {
      target: { value: " 9000 " },
    })

    fireEvent.click(screen.getByRole("button", { name: "Submit answers" }))

    await waitFor(() => {
      expect(onSubmitAnswers).toHaveBeenCalledWith([
        { header: "Port", selected: ["8080", "9000"] },
        { header: "Checks", selected: ["Tests"] },
      ])
    })
  })

  it("invokes onCancelQuestion and shows inline error when submit rejects", async () => {
    const onSubmitAnswers = vi
      .fn()
      .mockRejectedValue(new Error("Network error"))
    const onCancelQuestion = vi.fn().mockResolvedValue(undefined)

    render(
      <QuestionForm
        requestKey="req-3"
        questions={[PROMPTS[0]]}
        onSubmitAnswers={onSubmitAnswers}
        onCancelQuestion={onCancelQuestion}
        cancelLabel="Cancel question"
      />,
    )

    fireEvent.click(screen.getByRole("button", { name: /3000/ }))
    fireEvent.click(screen.getByRole("button", { name: "Submit answers" }))

    expect(await screen.findByText("Network error")).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Cancel question" }))
    await waitFor(() => {
      expect(onCancelQuestion).toHaveBeenCalledTimes(1)
    })
  })
})
