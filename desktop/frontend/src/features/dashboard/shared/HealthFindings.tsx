import { useMemo, useState } from "react"
import { TriangleAlert } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { cn } from "@/lib/utils"
import type { HealthFinding } from "../contracts"
import { EmptyAnalytics } from "./EmptyAnalytics"

import type { FindingGroupDef } from "./health-groups"
import { SEVERITY_ORDER } from "./health-groups"
import { SEVERITY_LABEL } from "./health-groups"

/**
 * Grouped health findings with what/why/action per category.
 *
 * Severity is a presentation mapping from recorded finding kinds; no risk
 * score is synthesized. "No recorded usage" is informational, never presented
 * as a vulnerability without evidence.
 */
export function CredentialHealthFindings({
  findings,
  groups,
  onOpen,
}: {
  findings: HealthFinding[]
  groups: FindingGroupDef[]
  onOpen?: (credentialId: string) => void
}) {
  const [expanded, setExpanded] = useState<Record<string, boolean>>({})
  const grouped = useMemo(() => {
    const byKind = new Map<string, HealthFinding[]>()
    for (const finding of findings) {
      const list = byKind.get(finding.kind) ?? []
      list.push(finding)
      byKind.set(finding.kind, list)
    }
    return groups
      .map((group) => ({ group, items: byKind.get(group.kind) ?? [] }))
      .filter((entry) => entry.items.length > 0)
      .sort(
        (left, right) =>
          SEVERITY_ORDER[left.group.severity] - SEVERITY_ORDER[right.group.severity],
      )
  }, [findings, groups])

  if (findings.length === 0) {
    return (
      <EmptyAnalytics
        title="Nothing needs attention"
        description="No expiry, rotation, required-field, broken-reference, or recorded-usage finding was raised."
      />
    )
  }

  return (
    <div className="grid gap-3">
      {grouped.map(({ group, items }) => {
        const isOpen = expanded[group.kind] ?? false
        const visible = isOpen ? items : items.slice(0, 5)
        return (
          <section key={group.kind} aria-label={group.title} className="grid gap-(--spacing-group)">
            <div className="flex flex-wrap items-center gap-2">
              <h4 className="text-xs font-medium">{group.title}</h4>
              <Badge
                variant={group.severity === "action" ? "destructive" : "outline"}
              >
                {SEVERITY_LABEL[group.severity]}
              </Badge>
              <span className="text-xs text-muted-foreground tabular-nums">{items.length}</span>
              {group.severity === "action" ? (
                <TriangleAlert className="size-3.5 text-destructive" aria-hidden="true" />
              ) : null}
            </div>
            <p className="text-xs text-muted-foreground">
              <span className="font-medium text-foreground">What:</span> {group.what}{" "}
              <span className="font-medium text-foreground">Why it matters:</span> {group.why}
            </p>
            <ul className="grid gap-(--spacing-group-tight)">
              {visible.map((finding, index) => (
                <li
                  key={`${finding.credentialId}-${index}`}
                  className="flex min-w-0 items-baseline justify-between gap-3 border-b py-1 text-xs last:border-0"
                >
                  <span className="min-w-0 flex-1">
                    {onOpen ? (
                      <button
                        type="button"
                        className="-ml-1 cursor-pointer truncate rounded-xs px-1 font-medium underline-offset-3 transition-colors hover:bg-hover hover:underline focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none motion-reduce:transition-none"
                        onClick={() => onOpen(finding.credentialId)}
                      >
                        {finding.name}
                      </button>
                    ) : (
                      <span className="font-medium">{finding.name}</span>
                    )}{" "}
                    <span className="text-muted-foreground">{finding.detail}</span>
                  </span>
                  <span className="shrink-0 text-muted-foreground">{group.actionLabel}</span>
                </li>
              ))}
            </ul>
            {items.length > 5 ? (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                className="w-fit"
                aria-expanded={isOpen}
                onClick={() =>
                  setExpanded((current) => ({ ...current, [group.kind]: !isOpen }))
                }
              >
                {isOpen ? "Show fewer" : `Show all ${items.length}`}
              </Button>
            ) : null}
          </section>
        )
      })}
      <p className={cn("text-xs text-muted-foreground")}>
        Findings come from credential metadata and retained records. They never read secret values.
      </p>
    </div>
  )
}
