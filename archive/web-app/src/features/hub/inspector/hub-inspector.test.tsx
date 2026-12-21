// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, describe, expect, it, vi } from "vitest"

import type { InboxItemDto } from "@/protocol/generated"
import type { AttentionItem } from "@/state/hub-attention.ts"

import { HubInspector } from "./hub-inspector.tsx"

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

function mount(overrides: Partial<Parameters<typeof HubInspector>[0]> = {}) {
  const onApprove = vi.fn()
  const onDecline = vi.fn()
  const onAllowSession = vi.fn()
  const onInspectApproval = vi.fn()
  const onProvideEnv = vi.fn()
  const onTrust = vi.fn()
  const onOpenSession = vi.fn()
  const onDismiss = vi.fn()
  const onAttentionFilterChange = vi.fn()
  const onAttentionExpandedChange = vi.fn()
  const onOpenRecovery = vi.fn()
  const onEnvDraftChange = vi.fn()
  const onClose = vi.fn()

  render(
    <HubInspector
      open
      workspace={WS}
      catalog={null}
      attentionItems={[item()]}
      attentionFilter={null}
      attentionExpanded
      onAttentionExpandedChange={onAttentionExpandedChange}
      onAttentionFilterChange={onAttentionFilterChange}
      recoveryItems={[]}
      busyKeys={new Set<string>()}
      errorByKey={{}}
      envDraftByKey={{}}
      onEnvDraftChange={onEnvDraftChange}
      onOpenRecovery={onOpenRecovery}
      onApprove={onApprove}
      onAllowSession={onAllowSession}
      onDecline={onDecline}
      onInspectApproval={onInspectApproval}
      onProvideEnv={onProvideEnv}
      onAnswer={vi.fn()}
      onTrust={onTrust}
      onOpenSession={onOpenSession}
      onDismiss={onDismiss}
      mcpOAuthPending={{}}
      onMcpOAuthPending={vi.fn()}
      onMcpOAuthCleared={vi.fn()}
      onCatalogUpdated={vi.fn()}
      onOpenWorkspaceMcp={vi.fn()}
      onOpenWorkspaceBrain={vi.fn()}
      onRefresh={vi.fn()}
      onClose={onClose}
      {...overrides}
    />,
  )

  return {
    onApprove,
    onDecline,
    onAllowSession,
    onInspectApproval,
    onProvideEnv,
    onTrust,
    onOpenSession,
    onDismiss,
    onAttentionFilterChange,
    onAttentionExpandedChange,
    onOpenRecovery,
    onEnvDraftChange,
    onClose,
  }
}

afterEach(cleanup)

describe("HubInspector", () => {
  it("renders nothing when closed", () => {
    mount({ open: false })
    expect(
      screen.queryByRole("complementary", { name: "Hub inspector" }),
    ).toBeNull()
  })

  it("names the rail and announces the attention count", () => {
    mount({ attentionItems: [item(), item({ id: "b", kind: "env" })] })
    expect(
      screen.getByRole("complementary", { name: "Hub inspector" }),
    ).toBeTruthy()
    expect(screen.getByRole("status").textContent).toContain("2 items")
  })

  it("shows an all-clear empty state", () => {
    mount({ attentionItems: [] })
    expect(screen.getByText("All clear")).toBeTruthy()
    expect(screen.getByRole("status").textContent).toContain(
      "Nothing needs you",
    )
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
      attentionItems: [
        item({ id: "p", kind: "permission", title: "mcp: github" }),
      ],
    })
    fireEvent.click(screen.getByRole("button", { name: "Approve & resume" }))
    fireEvent.click(screen.getByRole("button", { name: "Deny" }))
    expect(onApprove).toHaveBeenCalledTimes(1)
    expect(onDecline).toHaveBeenCalledTimes(1)
  })

  it("labels the env input by key and disables provide until typed", () => {
    const { onProvideEnv, onEnvDraftChange } = mount({
      attentionItems: [
        item({ id: "e", kind: "env", title: "Needs API_TOKEN" }),
      ],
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
      attentionItems: [
        item({ id: "e", kind: "env", title: "Needs API_TOKEN" }),
      ],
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
      attentionItems: [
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
    const { onAttentionFilterChange } = mount({
      attentionItems: [
        item(),
        item({ id: "e", kind: "env", title: "Needs KEY" }),
      ],
    })
    fireEvent.click(screen.getByRole("radio", { name: "Env requests (1)" }))
    expect(onAttentionFilterChange).toHaveBeenCalledWith("env")
  })

  it("shows a filtered empty state that names the reason", () => {
    mount({ attentionItems: [item()], attentionFilter: "trust" })
    expect(screen.getByText("No items of this kind")).toBeTruthy()
  })

  it("reports a per-item error inline", () => {
    mount({
      attentionItems: [item()],
      errorByKey: { "approval:ses-1:req-1": "HTTP 403" },
    })
    expect(screen.getByText("HTTP 403")).toBeTruthy()
  })

  it("disables actions while the item is pending", () => {
    mount({
      attentionItems: [item()],
      busyKeys: new Set(["approval:ses-1:req-1"]),
    })
    expect(
      screen.getByRole("button", { name: "Accept" }).hasAttribute("disabled"),
    ).toBe(true)
    expect(screen.getByText("Working…")).toBeTruthy()
  })

  it("closes from the close button", () => {
    const { onClose } = mount()
    fireEvent.click(screen.getByRole("button", { name: "Close inspector" }))
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it("keeps a zero-count active filter visible with a Clear filter button", () => {
    const { onAttentionFilterChange } = mount({
      attentionItems: [item()],
      attentionFilter: "env",
    })
    expect(screen.getByRole("radio", { name: "Env requests (0)" })).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Clear filter" }))
    expect(onAttentionFilterChange).toHaveBeenCalledWith(null)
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
    const { onOpenSession, onDismiss } = mount({ attentionItems: [failed] })
    fireEvent.click(screen.getByRole("button", { name: "Open session" }))
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }))
    expect(onOpenSession).toHaveBeenCalledWith(failed)
    expect(onDismiss).toHaveBeenCalledWith(failed)
  })

  it("renders Grant access and Deny without a secret input for env request_access", () => {
    const { onApprove, onDecline } = mount({
      attentionItems: [
        item({
          id: "env:e-access",
          kind: "env",
          envKind: "request_access",
          title: "Needs STORED_KEY",
        }),
      ],
    })
    expect(screen.queryByLabelText("Value for STORED_KEY")).toBeNull()
    fireEvent.click(screen.getByRole("button", { name: "Grant access" }))
    fireEvent.click(screen.getByRole("button", { name: "Deny" }))
    expect(onApprove).toHaveBeenCalledTimes(1)
    expect(onDecline).toHaveBeenCalledTimes(1)
  })

  it("renders Details for approvals and hides Allow session for sandbox_escape and spend", () => {
    const { onInspectApproval } = mount({
      attentionItems: [item({ approvalKind: "tool_call" })],
    })
    fireEvent.click(screen.getByRole("button", { name: "Details" }))
    expect(onInspectApproval).toHaveBeenCalledTimes(1)
    expect(screen.getByRole("button", { name: "Allow session" })).toBeTruthy()

    cleanup()
    mount({ attentionItems: [item({ approvalKind: "sandbox_escape" })] })
    expect(screen.queryByRole("button", { name: "Allow session" })).toBeNull()

    cleanup()
    mount({ attentionItems: [item({ approvalKind: "spend" })] })
    expect(screen.queryByRole("button", { name: "Allow session" })).toBeNull()
  })

  it("renders Whitelist & resume for network permission requests and Approve & resume otherwise", () => {
    const { onApprove, onDecline } = mount({
      attentionItems: [
        item({
          id: "permission:p-net",
          kind: "permission",
          permissionKind: "network",
          title: "Network egress: graph.facebook.com",
          detail: "Publish reel via Meta Graph API",
          requestId: "p-net",
        }),
      ],
    })
    fireEvent.click(screen.getByRole("button", { name: "Whitelist & resume" }))
    fireEvent.click(screen.getByRole("button", { name: "Deny" }))
    expect(onApprove).toHaveBeenCalledTimes(1)
    expect(onDecline).toHaveBeenCalledTimes(1)

    cleanup()
    mount({
      attentionItems: [
        item({
          id: "permission:p-mcp",
          kind: "permission",
          permissionKind: "mcp",
          title: "mcp: github",
          detail: "allow · Need repo access",
          requestId: "p-mcp",
        }),
      ],
    })
    expect(
      screen.getByRole("button", { name: "Approve & resume" }),
    ).toBeTruthy()
  })

  it("hides the attention section when it is collapsed", () => {
    mount({ attentionExpanded: false })
    expect(screen.queryByRole("region", { name: "Needs attention" })).toBeNull()
  })

  it("omits the diagnose section from the sidebar inspector", () => {
    mount()
    expect(screen.queryByText("Diagnose")).toBeNull()
    expect(
      screen.queryByText("Select or start a thread to inspect diagnostics."),
    ).toBeNull()
  })

  it("keeps the MCP section collapsed until it is opened", () => {
    mount()
    expect(screen.getByText("MCP servers")).toBeTruthy()
    expect(screen.queryByText("No MCP servers configured.")).toBeNull()

    fireEvent.click(screen.getByText("MCP servers"))
    expect(screen.getByText("No MCP servers configured.")).toBeTruthy()
  })
})
