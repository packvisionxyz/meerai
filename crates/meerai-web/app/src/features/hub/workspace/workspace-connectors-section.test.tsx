// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react"
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import type {
  WorkspaceCatalogDto,
  WorkspaceConnectorDto,
  WorkspaceConnectorPackDto,
} from "@/protocol/generated"

import { WorkspaceConnectorsSection } from "./workspace-connectors-section.tsx"

const BASE_CATALOG: WorkspaceCatalogDto = {
  workspace: "/repo/hub-demo",
  cost_window: "daily",
  dispatch_held: false,
  connectors: [],
  connector_packs: [],
  mcp_servers: [],
  subagents: [],
  tools: [],
  env_vars: [],
  external_dirs: [],
  warnings: [],
}

const UNTRUSTED_BRIDGE: WorkspaceConnectorDto = {
  id: "chat-bridge",
  title: "Chat Bridge",
  description: "Two-way bridge server",
  enabled: true,
  transport: "poll",
  protocol: "hub_v1",
  trust_state: "needs_trust",
  connected: false,
  base_url: null,
  server_command: "node .meerai/connectors/chat-bridge/server.mjs",
  server_state: "stopped",
  sender_policy: "allowlist",
  last_error: null,
  last_poll_at_ms: null,
  recent_logs: [],
  secrets: [
    {
      key: "BRIDGE_TOKEN",
      description: "Bot token",
      is_secret: true,
      is_set: false,
    },
  ],
  config: [
    {
      key: "channel_id",
      label: "Channel ID",
      value: "chan-1",
      description: "",
      placeholder: "",
    },
  ],
  panel: [
    { kind: "status", label: "Connected", source: "runtime.connected" },
    { kind: "info", label: "Server", source: "runtime.server_state" },
    { kind: "config", label: "Channel ID", key: "channel_id" },
    { kind: "action", label: "Restart server", endpoint: "restart_server" },
  ],
}

describe("WorkspaceConnectorsSection", () => {
  let fetchSpy: ReturnType<typeof vi.fn>

  beforeEach(() => {
    fetchSpy = vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString()
      if (url === "/api/hub/workspaces/connectors/trust") {
        return new Response(
          JSON.stringify({
            ...BASE_CATALOG,
            connectors: [
              {
                ...UNTRUSTED_BRIDGE,
                trust_state: "trusted",
                connected: true,
                server_state: "running",
              },
            ],
          }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/workspaces/connectors/save") {
        return new Response(
          JSON.stringify({
            ...BASE_CATALOG,
            connectors: [
              {
                ...UNTRUSTED_BRIDGE,
                trust_state: "trusted",
                config: [
                  {
                    key: "channel_id",
                    label: "Channel ID",
                    value: "chan-2",
                    description: "",
                    placeholder: "",
                  },
                ],
              },
            ],
          }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/workspaces/connectors/action") {
        return new Response(
          JSON.stringify({ ok: true, detail: "Connector restarted" }),
          { status: 200 },
        )
      }
      if (url === "/api/hub/workspaces/connectors/install-pack") {
        return new Response(
          JSON.stringify({
            ...BASE_CATALOG,
            connectors: [
              {
                ...UNTRUSTED_BRIDGE,
                id: "telegram",
                title: "Telegram",
                pack_id: "telegram",
                pack_version: "1.0.0",
              },
            ],
          }),
          { status: 200 },
        )
      }
      return new Response(
        JSON.stringify({
          ...BASE_CATALOG,
          connectors: [{ ...UNTRUSTED_BRIDGE, trust_state: "trusted" }],
        }),
        { status: 200 },
      )
    })
    vi.stubGlobal("fetch", fetchSpy)
  })

  afterEach(() => {
    cleanup()
    vi.unstubAllGlobals()
  })

  it("renders Review & Trust card for untrusted connector and trusts it", async () => {
    const onCatalogUpdated = vi.fn()
    const onError = vi.fn()
    render(
      <WorkspaceConnectorsSection
        workspace="/repo/hub-demo"
        connectors={[UNTRUSTED_BRIDGE]}
        onCatalogUpdated={onCatalogUpdated}
        onError={onError}
      />,
    )

    expect(screen.getByText("Review & Trust")).toBeTruthy()
    expect(
      screen.getByText("node .meerai/connectors/chat-bridge/server.mjs"),
    ).toBeTruthy()
    expect(screen.getByText("stopped")).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Trust connector" }))

    await waitFor(() => {
      expect(onCatalogUpdated).toHaveBeenCalledTimes(1)
    })
    expect(fetchSpy).toHaveBeenCalledWith(
      "/api/hub/workspaces/connectors/trust",
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({
          workspace: "/repo/hub-demo",
          id: "chat-bridge",
        }),
      }),
    )
    expect(onError).not.toHaveBeenCalled()
  })

  it("saves single config key and dispatches specific action endpoint", async () => {
    const onCatalogUpdated = vi.fn()
    const onError = vi.fn()
    const trustedConnector: WorkspaceConnectorDto = {
      ...UNTRUSTED_BRIDGE,
      trust_state: "trusted",
      connected: true,
      server_state: "running",
    }

    render(
      <WorkspaceConnectorsSection
        workspace="/repo/hub-demo"
        connectors={[trustedConnector]}
        onCatalogUpdated={onCatalogUpdated}
        onError={onError}
      />,
    )

    expect(screen.queryByText("Review & Trust")).toBeNull()
    expect(screen.getByText("running")).toBeTruthy()

    const input = screen.getByDisplayValue("chan-1")
    fireEvent.change(input, { target: { value: "chan-2" } })
    fireEvent.click(screen.getByRole("button", { name: "Save" }))

    await waitFor(() => {
      expect(onCatalogUpdated).toHaveBeenCalledTimes(1)
    })
    expect(fetchSpy).toHaveBeenCalledWith(
      "/api/hub/workspaces/connectors/save",
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({
          workspace: "/repo/hub-demo",
          id: "chat-bridge",
          config: { channel_id: "chan-2" },
        }),
      }),
    )

    fireEvent.click(screen.getByRole("button", { name: "Restart server" }))

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/workspaces/connectors/action",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            workspace: "/repo/hub-demo",
            id: "chat-bridge",
            endpoint: "restart_server",
          }),
        }),
      )
    })
    expect(onError).not.toHaveBeenCalled()
  })

  it("renders declarative dynamic components, blocks unsafe links, and confirms custom actions", async () => {
    const onCatalogUpdated = vi.fn()
    const onError = vi.fn()
    const clipboardWrite = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: clipboardWrite },
      configurable: true,
    })

    const richConnector: WorkspaceConnectorDto = {
      ...UNTRUSTED_BRIDGE,
      trust_state: "trusted",
      connected: true,
      server_state: "running",
      recent_logs: ["[boot] gateway ready", "[info] subscribed"],
      config: [
        {
          key: "channel_id",
          label: "Channel",
          value: "ch-1",
          description: "Target channel",
          placeholder: "",
        },
        {
          key: "mention_only",
          label: "Mention only",
          value: "false",
          description: "Require bot mention",
          placeholder: "",
        },
        {
          key: "allowed_senders",
          label: "Allowed senders",
          value: "alice",
          description: "",
          placeholder: "One per line",
        },
      ],
      dynamic_ui: {
        fields: {
          bot_handle: "@meerai-bot",
          callback_url: "https://example.com/oauth/cb",
        },
        statuses: {
          gateway: { label: "Ready", tone: "success" },
        },
        options: {
          channels: [{ value: "ch-2", label: "#ops" }],
        },
        stats: {
          stats: [{ label: "Guilds", value: "3", tone: "info" }],
        },
      },
      panel: [
        { kind: "section", label: "Gateway Status" },
        { kind: "status", label: "Gateway", source: "ui.gateway" },
        { kind: "info", label: "Bot", source: "ui.bot_handle" },
        { kind: "stats", label: "Usage", source: "ui.stats" },
        {
          kind: "notice",
          label: "Setup",
          text: "Authorize the bot in your server.",
          tone: "info",
        },
        {
          kind: "link",
          label: "Developer Portal",
          url: "https://discord.com/developers",
          text: "Open portal",
        },
        {
          kind: "link",
          label: "Unsafe Link",
          url: "javascript:alert(1)",
          text: "Bad link",
        },
        { kind: "copy", label: "Callback URL", source: "ui.callback_url" },
        {
          kind: "select",
          label: "Channel",
          key: "channel_id",
          options: [{ value: "ch-1", label: "#general" }],
          options_source: "ui.channels",
        },
        {
          kind: "toggle",
          label: "Mention only",
          key: "mention_only",
        },
        {
          kind: "textarea",
          label: "Allowed senders",
          key: "allowed_senders",
        },
        {
          kind: "action",
          label: "Sync channels",
          endpoint: "custom",
          action_id: "sync_channels",
          confirm: "Sync channels from Discord?",
        },
        { kind: "logs", label: "Server logs" },
      ],
    }

    render(
      <WorkspaceConnectorsSection
        workspace="/repo/hub-demo"
        connectors={[richConnector]}
        onCatalogUpdated={onCatalogUpdated}
        onError={onError}
      />,
    )

    expect(screen.getByText("Gateway Status")).toBeTruthy()
    expect(screen.getByText("Ready")).toBeTruthy()
    expect(screen.getByText("@meerai-bot")).toBeTruthy()
    expect(screen.getByText("Guilds")).toBeTruthy()
    expect(
      screen.getByText("Authorize the bot in your server."),
    ).toBeTruthy()

    const portalLink = screen.getByRole("link", { name: "Open portal" })
    expect(portalLink.getAttribute("href")).toBe(
      "https://discord.com/developers",
    )
    expect(portalLink.getAttribute("rel")).toBe("noopener noreferrer")
    expect(screen.queryByRole("link", { name: "Bad link" })).toBeNull()
    expect(screen.getByText("Not available")).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Copy Callback URL" }))
    expect(clipboardWrite).toHaveBeenCalledWith(
      "https://example.com/oauth/cb",
    )

    fireEvent.click(screen.getByRole("switch", { name: "Mention only" }))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/workspaces/connectors/save",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            workspace: "/repo/hub-demo",
            id: "chat-bridge",
            config: { mention_only: "true" },
          }),
        }),
      )
    })

    const textarea = screen.getByLabelText("Allowed senders")
    fireEvent.change(textarea, { target: { value: "alice\nbob" } })
    fireEvent.click(screen.getByRole("button", { name: "Save" }))
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/workspaces/connectors/save",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            workspace: "/repo/hub-demo",
            id: "chat-bridge",
            config: { allowed_senders: "alice\nbob" },
          }),
        }),
      )
    })

    fireEvent.click(screen.getByRole("combobox", { name: "Channel" }))
    const opsOpt = await screen.findByRole("option", { name: "#ops" })
    fireEvent.pointerDown(opsOpt)
    fireEvent.click(opsOpt)
    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/workspaces/connectors/save",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            workspace: "/repo/hub-demo",
            id: "chat-bridge",
            config: { channel_id: "ch-2" },
          }),
        }),
      )
    })

    fireEvent.click(screen.getByRole("button", { name: "Server logs (2)" }))
    expect(await screen.findByText(/\[boot\] gateway ready/)).toBeTruthy()

    fireEvent.click(screen.getByRole("button", { name: "Sync channels" }))
    expect(screen.getByText("Sync channels from Discord?")).toBeTruthy()
    const syncButtons = screen.getAllByRole("button", { name: "Sync channels" })
    fireEvent.click(syncButtons[syncButtons.length - 1]!)

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/hub/workspaces/connectors/action",
        expect.objectContaining({
          method: "POST",
          body: JSON.stringify({
            workspace: "/repo/hub-demo",
            id: "chat-bridge",
            endpoint: "custom",
            action_id: "sync_channels",
          }),
        }),
      )
    })
    expect(await screen.findByText("Connector restarted")).toBeTruthy()
    expect(onError).not.toHaveBeenCalled()
  })

  it("installs and updates official connector packs", async () => {
    const onCatalogUpdated = vi.fn()
    const onError = vi.fn()
    const availablePack: WorkspaceConnectorPackDto = {
      id: "telegram",
      version: "1.0.0",
      title: "Telegram",
      description: "Official Telegram bridge",
      runtime: "uv",
      installed_version: null,
      update_available: false,
    }

    const { rerender } = render(
      <WorkspaceConnectorsSection
        workspace="/repo/hub-demo"
        connectors={[]}
        connectorPacks={[availablePack]}
        onCatalogUpdated={onCatalogUpdated}
        onError={onError}
      />,
    )

    expect(screen.getByText("Official connector packs")).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Install" }))

    await waitFor(() => {
      expect(onCatalogUpdated).toHaveBeenCalledTimes(1)
    })
    expect(fetchSpy).toHaveBeenCalledWith(
      "/api/hub/workspaces/connectors/install-pack",
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({
          workspace: "/repo/hub-demo",
          pack_id: "telegram",
          overwrite: false,
        }),
      }),
    )

    const outdatedPack: WorkspaceConnectorPackDto = {
      ...availablePack,
      version: "1.1.0",
      installed_version: "1.0.0",
      update_available: true,
    }
    const installedConnector: WorkspaceConnectorDto = {
      ...UNTRUSTED_BRIDGE,
      id: "telegram",
      title: "Telegram",
      pack_id: "telegram",
      pack_version: "1.0.0",
      pack_update_available: "1.1.0",
      trust_state: "trusted",
    }

    rerender(
      <WorkspaceConnectorsSection
        workspace="/repo/hub-demo"
        connectors={[installedConnector]}
        connectorPacks={[outdatedPack]}
        onCatalogUpdated={onCatalogUpdated}
        onError={onError}
      />,
    )

    const updateButtons = screen.getAllByRole("button", {
      name: "Update to v1.1.0",
    })
    fireEvent.click(updateButtons[0]!)
    expect(screen.getByText("Update Telegram to v1.1.0")).toBeTruthy()
    fireEvent.click(screen.getByRole("button", { name: "Update" }))

    await waitFor(() => {
      expect(onCatalogUpdated).toHaveBeenCalledTimes(2)
    })
    expect(fetchSpy).toHaveBeenCalledWith(
      "/api/hub/workspaces/connectors/install-pack",
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({
          workspace: "/repo/hub-demo",
          pack_id: "telegram",
          overwrite: true,
        }),
      }),
    )

    const sameVersionDirtyPack: WorkspaceConnectorPackDto = {
      ...availablePack,
      version: "1.0.0",
      installed_version: "1.0.0",
      update_available: true,
    }
    const sameVersionConnector: WorkspaceConnectorDto = {
      ...installedConnector,
      pack_version: "1.0.0",
      pack_update_available: "1.0.0",
    }
    rerender(
      <WorkspaceConnectorsSection
        workspace="/repo/hub-demo"
        connectors={[sameVersionConnector]}
        connectorPacks={[sameVersionDirtyPack]}
        onCatalogUpdated={onCatalogUpdated}
        onError={onError}
      />,
    )
    expect(screen.getAllByRole("button", { name: "Update pack" })).toHaveLength(
      2,
    )
    expect(onError).not.toHaveBeenCalled()
  })
})
