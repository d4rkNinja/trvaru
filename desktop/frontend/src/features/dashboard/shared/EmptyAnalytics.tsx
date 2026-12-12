import type { ReactNode } from "react"
import { ChartNoAxesColumn } from "lucide-react"

import { EmptyState } from "@/components/ui/empty-state"

/**
 * Honest empty or unavailable state.
 *
 * Dashboards show this instead of zero-filled charts when the vault holds no
 * records for the period, so an empty history never looks like measured zero
 * activity. It is the dashboard adapter over the shared EmptyState surface.
 */
export function EmptyAnalytics({
  title,
  description,
  action,
}: {
  title: string
  description: string
  action?: ReactNode
}) {
  return (
    <EmptyState
      icon={<ChartNoAxesColumn width={24} height={24} strokeWidth={1.5} />}
      title={title}
      description={description}
      action={action}
      label={title}
    />
  )
}
