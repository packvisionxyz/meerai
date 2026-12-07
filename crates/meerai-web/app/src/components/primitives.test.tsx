// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import { ErrorBanner } from "./error-banner.tsx"

afterEach(cleanup)

describe("shared primitives", () => {
  it("renders an error banner with a dismiss control", () => {
    const onDismiss = vi.fn()
    render(<ErrorBanner message="boom" onDismiss={onDismiss} />)

    expect(screen.getByRole("alert").textContent).toContain("boom")
    screen.getByLabelText("Dismiss error").click()
    expect(onDismiss).toHaveBeenCalled()
  })

  it("honours a custom dismiss label", () => {
    render(
      <ErrorBanner
        message="boom"
        dismissLabel="Dismiss Hub error"
        onDismiss={vi.fn()}
      />,
    )
    expect(screen.getByLabelText("Dismiss Hub error")).toBeTruthy()
  })
})
