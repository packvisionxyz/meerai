import type { ComponentProps, ReactNode } from "react"

import { Button } from "@/components/ui/button.tsx"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip.tsx"
import { cn } from "@/lib/utils.ts"

type ButtonProps = ComponentProps<typeof Button>

export interface IconButtonProps extends Omit<ButtonProps, "children" | "size"> {
  label: string
  icon: ReactNode
  size?: "icon-xs" | "icon-sm" | "icon"
  shortcut?: string
  tooltip?: boolean
  pressed?: boolean
}

export function IconButton({
  label,
  icon,
  size = "icon-xs",
  shortcut,
  tooltip = true,
  pressed,
  className,
  ...props
}: IconButtonProps) {
  const button = (
    <Button
      type="button"
      variant="ghost"
      size={size}
      aria-label={label}
      aria-pressed={pressed}
      className={cn(
        "text-muted-foreground hover:text-foreground focus-visible:ring-ring/40 focus-visible:ring-2",
        pressed && "bg-surface-active text-foreground",
        className,
      )}
      {...props}
    >
      {icon}
    </Button>
  )

  if (!tooltip) return button

  return (
    <Tooltip>
      <TooltipTrigger render={button} />
      <TooltipContent>
        {label}
        {shortcut && (
          <kbd className="text-faint ml-1.5 font-mono text-3xs">{shortcut}</kbd>
        )}
      </TooltipContent>
    </Tooltip>
  )
}
