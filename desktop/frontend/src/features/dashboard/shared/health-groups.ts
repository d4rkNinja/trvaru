/**
 * Credential health finding groups: presentation mapping from recorded
 * finding kinds to severity, explanation, and the opening action. Kept
 * free of components so HealthFindings.tsx stays component-only for
 * React Fast Refresh.
 */

export type FindingSeverity = "action" | "review" | "informational"

export interface FindingGroupDef {
  kind: string
  title: string
  severity: FindingSeverity
  what: string
  why: string
  actionLabel: string
}

export const SEVERITY_ORDER: Record<FindingSeverity, number> = {
  action: 0,
  review: 1,
  informational: 2,
}

export const SEVERITY_LABEL: Record<FindingSeverity, string> = {
  action: "Needs action",
  review: "Review",
  informational: "Informational",
}

export const CREDENTIAL_HEALTH_GROUPS: FindingGroupDef[] = [
  {
    kind: "expired",
    title: "Expired",
    severity: "action",
    what: "The stored expiry date has passed.",
    why: "Services still accepting this credential may reject it, or worse, an expired credential may keep being used unnoticed.",
    actionLabel: "Open credential",
  },
  {
    kind: "expiring",
    title: "Expiring within 30 days",
    severity: "review",
    what: "The credential expires within the next 30 days.",
    why: "Renewal needs lead time with the issuing service.",
    actionLabel: "Open credential",
  },
  {
    kind: "rotation-due",
    title: "Rotation overdue",
    severity: "action",
    what: "The rotation interval has elapsed since the last recorded rotation (or creation, when no rotation was recorded).",
    why: "Long-lived secrets have a wider exposure window if they leak.",
    actionLabel: "Open credential",
  },
  {
    kind: "rotation-due-soon",
    title: "Rotation due soon",
    severity: "review",
    what: "Rotation is due within 30 days.",
    why: "Plan the rotation before it becomes overdue.",
    actionLabel: "Open credential",
  },
  {
    kind: "missing-required-field",
    title: "Missing required fields",
    severity: "action",
    what: "A required field has no stored value.",
    why: "Managed executions and copies using this credential will fail or fall back unexpectedly.",
    actionLabel: "Open credential",
  },
  {
    kind: "broken-reference",
    title: "Broken references",
    severity: "action",
    what: "A project environment references this credential, but it is no longer available.",
    why: "Executions that need the value will fail at resolution time.",
    actionLabel: "Open credential",
  },
  {
    kind: "denied-activity",
    title: "Denied attempts recorded",
    severity: "review",
    what: "Recorded denied executions touched this credential's projects.",
    why: "Repeated denials can signal a misconfigured policy or a probing client.",
    actionLabel: "Open credential",
  },
  {
    kind: "never-referenced",
    title: "No recorded usage",
    severity: "informational",
    what: "No retained execution references this credential. Retention is bounded, so this is not proof it was never used.",
    why: "Unreferenced credentials are usually stale clutter, not a vulnerability on their own.",
    actionLabel: "Open credential",
  },
  {
    kind: "unused-in-period",
    title: "Not used in this period",
    severity: "informational",
    what: "This credential was referenced before, but not within the selected period.",
    why: "Included for inventory hygiene only.",
    actionLabel: "Open credential",
  },
]
