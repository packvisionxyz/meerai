import type { ReactNode } from "react"

import { PageHeader } from "@/components/shell/workbench-header.tsx"

export function HubPage({
  title,
  description,
  actions,
  icon,
  children,
}: {
  title: string
  description?: ReactNode
  actions?: ReactNode
  icon?: ReactNode
  children: ReactNode
}) {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-4 py-5 text-xs sm:px-6 sm:py-6">
      <div className="mx-auto w-full max-w-6xl space-y-5">
        <PageHeader
          title={title}
          description={description}
          actions={actions}
          icon={icon}
        />
        {children}
      </div>
    </div>
  )
}
