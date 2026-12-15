import type { ResizeHandleProps } from "@/lib/use-resizable-panel.ts"
import { cn } from "@/lib/utils.ts"

export interface ResizeHandlePropsInput {
  orientation: "vertical" | "horizontal"
  handleProps: ResizeHandleProps
  className?: string
}

export function ResizeHandle({
  orientation,
  handleProps,
  className,
}: ResizeHandlePropsInput) {
  const isVertical = orientation === "vertical"
  return (
    <div
      {...handleProps}
      className={cn(
        "group relative z-20 flex shrink-0 items-center justify-center transition-colors select-none outline-none focus-visible:outline-none",
        isVertical
          ? "-mx-1 w-2 cursor-col-resize"
          : "-my-1 h-2 w-full cursor-row-resize",
        className,
      )}
    >
      <div
        aria-hidden="true"
        className={cn(
          "bg-transparent transition-colors group-hover:bg-ring/60 group-focus-visible:bg-ring group-data-[dragging=true]:bg-ring",
          isVertical ? "h-full w-px" : "h-px w-full",
        )}
      />
      <div
        aria-hidden="true"
        className={cn(
          "bg-ring/85 pointer-events-none absolute rounded-full opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100 group-data-[dragging=true]:opacity-100",
          isVertical ? "h-7 w-1" : "h-1 w-7",
        )}
      />
    </div>
  )
}
