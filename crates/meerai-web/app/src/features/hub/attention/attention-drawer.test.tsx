// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { InboxItemDto } from "@/protocol/generated"
import type { AttentionItem } from "@/state/hub-attention.ts"

import { AttentionDrawer } from "./attention-drawer.tsx"

const WS = "/repo/hub-demo"

function item(overrides: Partial<AttentionItem> = {}): AttentionItem {
  return {
    id: "approval:ses-1:req-1",
    kind: "approval",
    severity: "warning",
    workspace: WS,
    agentId: "w-1",
    agentName: "builder",
    title: "Run git status",
    detail: "git status",
    createdAtMs: 100,
    sessionId: "ses-1",
    requestId: "req-1",
    runId: null,
    ...overrides,
  }
}

function recoveryItem(): InboxItemDto {
  return {
    kind: "approval",
    workspace: WS,
    agent_id: "w-1",
    agent_name: "builder",
    session_id: "ses-9",
    request_id: "req-9",
    created_at_ms: 1,
    stale: true,
    interrupted: false,
    preview: { title: "Old session", detail: "" },
    questions: null,
  }
}

function mount(overrides: Partial<Parameters<typeof AttentionDrawer>[0]> = {}) {
  const onApprove = vi.fn()
  const onDecline = vi.fn()
  const onAllowSession = vi.fn()
  const onProvideEnv = vi.fn()
  const onTrust = vi.fn()
  const onOpenSession = vi.fn()
  const onDismiss = vi.fn()
  const onFilterChange = vi.fn()
  const onClose = vi.fn()
  const onOpenRecovery = vi.fn()
  const onEnvDraftChange = vi.fn()

  render(
    <AttentionDrawer
      open
      items={[item()]}
      filter={null}
      workspace={WS}
      onFilterChange={onFilterChange}
      onClose={onClose}
      onOpenRecovery={onOpenRecovery}
      recoveryItems={[]}
      busyKeys={new Set<string>()}
      errorByKey={{}}
      envDraftByKey={{}}
      onEnvDraftChange={onEnvDraftChange}
      onApprove={onApprove}
      onAllowSession={onAllowSession}
      onDecline={onDecline}
      onProvideEnv={onProvideEnv}
      onTrust={onTrust}
      onOpenSession={onOpenSession}
      onDismiss={onDismiss}
      {...overrides}
    />,
  )

  return {
    onApprove,
    onDecline,
    onAllowSession,
    onProvideEnv,
    onTrust,
    onOpenSession,
    onDismiss,
    onFilterChange,
    onClose,
    onOpenRecovery,
    onEnvDraftChange,
  }
}

afterEach(cleanup)

describe("AttentionDrawer", () => {
  it("renders nothing when closed", () => {
    mount({ open: false })
    expect(screen.queryByRole("region", { name: "Needs attention" })).toBeNull()
  })

  it("names the region and announces the count", () => {
    mount({ items: [item(), item({ id: "b", kind: "env" })] })
    expect(
      screen.getByRole("region", { name: "Needs attention" }),
    ).toBeTruthy()
    expect(screen.getByRole("status").textContent).toContain("2 items")
  })

  it("shows an all-clear empty state", () => {
    mount({ items: [] })
    expect(screen.getByText("All clear")).toBeTruthy()
    expect(screen.getByRole("status").textContent).toContain("Nothing needs you")
  })

  it("routes approval actions", () => {
    const { onApprove, onDecline, onAllowSession } = mount()
    fireEvent.click(screen.getByRole("button", { name: "Accept" }))
    fireEvent.click(screen.getByRole("button", { name: "Allow session" }))
    fireEvent.click(screen.getByRole("button", { name: "Decline" }))
    expect(onApprove).toHaveBeenCalledTimes(1)
    expect(onAllowSession).toHaveBeenCalledTimes(1)
    expect(onDecline).toHaveBeenCalledTimes(1)
  })

  it("routes permission actions", () => {
    const { onApprove, onDecline } = mount({
      items: [item({ id: "p", kind: "permission", title: "mcp: github" })],
    })
    fireEvent.click(screen.getByRole("button", { name: "Approve & resume" }))
    fireEvent.click(screen.getByRole("button", { name: "Deny" }))
    expect(onApprove).toHaveBeenCalledTimes(1)
    expect(onDecline).toHaveBeenCalledTimes(1)
  })

  it("labels the env input by key and disables provide until typed", () => {
    const { onProvideEnv, onEnvDraftChange } = mount({
      items: [item({ id: "e", kind: "env", title: "Needs API_TOKEN" })],
    })
    const input = screen.getByLabelText("Value for API_TOKEN")
    const provide = screen.getByRole("button", { name: /Provide/ })
    expect(provide.hasAttribute("disabled")).toBe(true)

    fireEvent.change(input, { target: { value: "secret" } })
    expect(onEnvDraftChange).toHaveBeenCalledWith("e", "secret")

    fireEvent.click(provide)
    expect(onProvideEnv).not.toHaveBeenCalled()
  })

  it("enables provide when a draft exists and sends it", () => {
    const { onProvideEnv } = mount({
      items: [item({ id: "e", kind: "env", title: "Needs API_TOKEN" })],
      envDraftByKey: { e: "secret" },
    })
    fireEvent.click(screen.getByRole("button", { name: /Provide/ }))
    expect(onProvideEnv).toHaveBeenCalledWith(
      expect.objectContaining({ id: "e" }),
      "secret",
    )
  })

  it("opens recovery for a stale session", () => {
    const { onOpenRecovery } = mount({
      items: [
        item({
          id: "inbox:ses-9:req-9",
          kind: "stale_session",
          sessionId: "ses-9",
          requestId: "req-9",
          title: "Old session",
        }),
      ],
      recoveryItems: [recoveryItem()],
    })
    fireEvent.click(screen.getByRole("button", { name: "Recover session" }))
    expect(onOpenRecovery).toHaveBeenCalledWith(
      expect.objectContaining({ session_id: "ses-9" }),
    )
  })

  it("filters by kind through the radiogroup", () => {
    const { onFilterChange } = mount({
      items: [item(), item({ id: "e", kind: "env", title: "Needs KEY" })],
    })
    fireEvent.click(screen.getByRole("radio", { name: "Env requests (1)" }))
    expect(onFilterChange).toHaveBeenCalledWith("env")
  })

  it("shows a filtered empty state that names the reason", () => {
    mount({
      items: [item()],
      filter: "trust",
    })
    expect(screen.getByText("No items of this kind")).toBeTruthy()
  })

  it("reports a per-item error inline", () => {
    mount({
      items: [item()],
      errorByKey: { "approval:ses-1:req-1": "HTTP 403" },
    })
    expect(screen.getByText("HTTP 403")).toBeTruthy()
  })

  it("disables actions while the item is pending", () => {
    mount({
      items: [item()],
      busyKeys: new Set(["approval:ses-1:req-1"]),
    })
    expect(
      screen.getByRole("button", { name: "Accept" }).hasAttribute("disabled"),
    ).toBe(true)
    expect(screen.getByText("Working…")).toBeTruthy()
  })

  it("closes from the close button", () => {
    const { onClose } = mount()
    fireEvent.click(screen.getByRole("button", { name: "Close attention panel" }))
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it("keeps a zero-count active filter visible with a Clear filter button and closes on Escape", () => {
    const { onFilterChange, onClose } = mount({
      items: [item()],
      filter: "env",
    })
    expect(screen.getByRole("radio", { name: "Env requests (0)" })).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Clear filter" }))
    expect(onFilterChange).toHaveBeenCalledWith(null)

    fireEvent.keyDown(document, { key: "Escape" })
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it("routes failed_run Open session and Dismiss actions", () => {
    const failed = item({
      id: "run:run-1",
      kind: "failed_run",
      severity: "error",
      title: "Tool timed out",
      requestId: null,
      runId: "run-1",
      sessionId: "ses-1",
    })
    const { onOpenSession, onDismiss } = mount({ items: [failed] })
    fireEvent.click(screen.getByRole("button", { name: "Open session" }))
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }))
    expect(onOpenSession).toHaveBeenCalledWith(failed)
    expect(onDismiss).toHaveBeenCalledWith(failed)
  })
})
