import { useMemo } from "react"

import type { SessionSummaryDto } from "@/protocol/generated"

import {
  Command,
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command.tsx"
import { executeSlashIntent } from "@/features/agent/use-agent-actions.ts"
import { useAgentStore } from "@/state/agent-store.ts"
import { resolveSlashCommand } from "@/state/slash-commands.ts"
import { getWebCore } from "@/wasm/index.ts"

export interface CommandPaletteProps {
  open: boolean
  sessionId: string | null
  sessions: ReadonlyArray<SessionSummaryDto>
  onClose: () => void
  onPrefillComposer: (text: string) => void
}

export function CommandPalette({
  open,
  sessionId,
  sessions,
  onClose,
  onPrefillComposer,
}: CommandPaletteProps) {
  const selectSession = useAgentStore((s) => s.dispatch)
  const commands = useMemo(() => getWebCore().listCommands(), [])
  const commandGroups = useMemo(() => {
    const groups = new Map<string, typeof commands>()
    for (const cmd of commands) {
      const bucket = groups.get(cmd.group)
      if (bucket) {
        bucket.push(cmd)
      } else {
        groups.set(cmd.group, [cmd])
      }
    }
    return [...groups.entries()]
  }, [commands])

  if (!open) return null

  return (
    <CommandDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose()
      }}
      title="Command Palette"
      description="Run a slash command or switch sessions"
    >
      <Command>
        <CommandInput placeholder="Type a command or session name…" />
        <CommandList>
          <CommandEmpty>No matching commands or sessions.</CommandEmpty>
          {sessions.length > 0 && (
            <CommandGroup heading="Sessions">
              {sessions.map((s) => {
                const title =
                  s.title && s.title.trim().length > 0
                    ? s.title
                    : s.id.slice(0, 8)
                return (
                  <CommandItem
                    key={`session-${s.id}`}
                    value={`session ${title} ${s.model} ${s.id}`}
                    onSelect={() => {
                      selectSession({ type: "selectSession", sessionId: s.id })
                      onClose()
                    }}
                  >
                    <span className="min-w-0 flex-1 truncate font-medium">
                      {title}
                    </span>
                    <span className="text-faint text-2xs shrink-0 font-mono">
                      {s.model}
                    </span>
                  </CommandItem>
                )
              })}
            </CommandGroup>
          )}

          {commandGroups.map(([group, items]) => (
            <CommandGroup key={group} heading={group}>
              {items.map((cmd) => (
                <CommandItem
                  key={cmd.name}
                  value={`${cmd.label} ${cmd.name} ${cmd.description}`}
                  onSelect={() => {
                    onClose()
                    if (cmd.takesArg) {
                      onPrefillComposer(`${cmd.insert} `)
                      return
                    }
                    const intent = resolveSlashCommand(cmd.insert)
                    if (intent) {
                      void executeSlashIntent(sessionId, intent)
                    }
                  }}
                >
                  <div className="flex min-w-0 flex-1 items-center gap-2.5">
                    <span className="text-foreground shrink-0 font-mono font-medium">
                      {cmd.label}
                    </span>
                    <span className="text-faint truncate">
                      {cmd.description}
                    </span>
                  </div>
                  {cmd.takesArg && (
                    <span className="bg-muted text-faint text-3xs shrink-0 rounded-full px-1.5 py-0.25 font-mono">
                      args
                    </span>
                  )}
                </CommandItem>
              ))}
            </CommandGroup>
          ))}
        </CommandList>
      </Command>
    </CommandDialog>
  )
}
