import { type ReactNode, useId } from "react"

import { cn } from "@/lib/utils.ts"

export interface FieldProps {
  label: ReactNode
  children: (props: {
    id: string
    "aria-describedby": string | undefined
    "aria-invalid": boolean | undefined
  }) => ReactNode
  hint?: ReactNode
  error?: string | null
  required?: boolean
  className?: string
  labelClassName?: string
}

export function Field({
  label,
  children,
  hint,
  error,
  required = false,
  className,
  labelClassName,
}: FieldProps) {
  const id = useId()
  const hintId = hint ? `${id}-hint` : undefined
  const errorId = error ? `${id}-error` : undefined
  const describedBy = [errorId, hintId].filter(Boolean).join(" ") || undefined

  return (
    <div className={cn("space-y-1", className)}>
      <label
        htmlFor={id}
        className={cn(
          "text-muted-foreground text-2xs block font-medium",
          labelClassName,
        )}
      >
        {label}
        {required && (
          <span className="text-destructive ml-0.5" aria-hidden="true">
            *
          </span>
        )}
      </label>
      {children({
        id,
        "aria-describedby": describedBy,
        "aria-invalid": error ? true : undefined,
      })}
      {error ? (
        <p id={errorId} role="alert" className="text-destructive text-2xs">
          {error}
        </p>
      ) : hint ? (
        <p id={hintId} className="text-muted-foreground text-2xs">
          {hint}
        </p>
      ) : null}
    </div>
  )
}
