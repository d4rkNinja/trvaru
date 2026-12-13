import type { ReactNode } from "react"
import { Info } from "lucide-react"

import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { cn } from "@/lib/utils"

export function OnboardingTooltip({
  label,
  content,
  className,
}: {
  label: string
  content: ReactNode
  className?: string
}) {
  return (
    <TooltipProvider delay={150}>
      <Tooltip>
        <TooltipTrigger
          type="button"
          aria-label={label}
          icon
          className={cn("inline-flex size-5 items-center justify-center", className)}
        >
          <Info className="size-3.5" aria-hidden="true" />
        </TooltipTrigger>
        <TooltipContent side="top" sideOffset={6} pretty className="max-w-72">
          {content}
        </TooltipContent>
      </Tooltip>
    </TooltipProvider>
  )
}
