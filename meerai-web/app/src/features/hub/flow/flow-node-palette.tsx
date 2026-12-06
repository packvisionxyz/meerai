import {
  Add01Icon,
  BotIcon,
  ClockIcon,
  FrameIcon,
  Settings02Icon,
  StickyNote01Icon,
} from "@hugeicons/core-free-icons"
import { HugeiconsIcon } from "@hugeicons/react"

import { Button } from "@/components/ui/button.tsx"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu.tsx"

export interface FlowNodePaletteProps {
  onAddWorker: () => void
  onAddTrigger: () => void
  onAddNote: () => void
  onAddGroup: () => void
  onOpenWorkspaceSettings: () => void
}

export function FlowNodePalette({
  onAddWorker,
  onAddTrigger,
  onAddNote,
  onAddGroup,
  onOpenWorkspaceSettings,
}: FlowNodePaletteProps) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <Button type="button" size="xs" variant="default">
            <HugeiconsIcon
              icon={Add01Icon}
              strokeWidth={2}
              className="size-3"
              aria-hidden="true"
            />
            <span>Add</span>
          </Button>
        }
      />
      <DropdownMenuContent align="start">
        <DropdownMenuItem onSelect={onAddWorker}>
          <HugeiconsIcon
            icon={BotIcon}
            strokeWidth={2}
            className="size-3.5"
            aria-hidden="true"
          />
          <span>Worker agent</span>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={onAddTrigger}>
          <HugeiconsIcon
            icon={ClockIcon}
            strokeWidth={2}
            className="size-3.5"
            aria-hidden="true"
          />
          <span>Cron / Webhook trigger</span>
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={onAddNote}>
          <HugeiconsIcon
            icon={StickyNote01Icon}
            strokeWidth={2}
            className="size-3.5"
            aria-hidden="true"
          />
          <span>Sticky note</span>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={onAddGroup}>
          <HugeiconsIcon
            icon={FrameIcon}
            strokeWidth={2}
            className="size-3.5"
            aria-hidden="true"
          />
          <span>Group frame</span>
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={onOpenWorkspaceSettings}>
          <HugeiconsIcon
            icon={Settings02Icon}
            strokeWidth={2}
            className="size-3.5"
            aria-hidden="true"
          />
          <span>MCP / Env / Telegram settings</span>
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
