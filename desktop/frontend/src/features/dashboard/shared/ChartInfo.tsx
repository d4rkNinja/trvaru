import { Info } from "lucide-react"

import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"

/**
 * Per-chart methodology tooltip. The title and description stay visible; this
 * carries the scope, unit, and coverage limit a headline cannot hold.
 */
export function ChartInfo({ label, content }: { label: string; content: string }) {
  return (
    <Tooltip>
      <TooltipTrigger
        icon
        render={
          <button
            type="button"
            aria-label={`About: ${label}`}
            className="inline-flex size-6 items-center justify-center"
          >
            <Info className="size-3.5" aria-hidden="true" />
          </button>
        }
      />
      <TooltipContent className="max-w-xs">
        <p>{content}</p>
      </TooltipContent>
    </Tooltip>
  )
}
