import { Star } from "lucide-react"

import {
  DetailBlock,
  DetailColumns,
  DetailMetaRow,
  DetailTechnical,
} from "@/components/layout/detail"
import { formatTimestamp } from "@/lib/format"
import { credentialReferenceLabel, type CredentialReferenceNames } from "../credential-reference-names"
import type {
  EnvironmentDetails,
  EnvironmentSummary,
  EnvironmentVariable,
  ProjectSummary,
} from "../service"

/**
 * Read-only project overview: facts from the engine summaries plus the
 * dependency picture of the currently loaded environment (referenced
 * credentials by count and resolved name). Nothing here is computed from
 * secret material; names come from the screen's metadata-only resolution.
 */
export function ProjectOverviewSection({
  project,
  environments,
  environmentDetails,
  projectRoot,
  credentialNames,
  onOpenCredential,
}: {
  project: ProjectSummary
  environments: EnvironmentSummary[]
  environmentDetails: EnvironmentDetails | null
  projectRoot?: string | null
  /** Resolved referenced credential id → name (metadata only). */
  credentialNames?: CredentialReferenceNames
  /** Navigate to a referenced credential in the credentials workspace. */
  onOpenCredential?: (credentialId: string) => void
}) {
  const referencedCredentials = referencedCredentialSummary(
    environmentDetails?.variables ?? [],
    credentialNames,
  )

  // No DetailHeader here: the page header already names the project with
  // its counts and actions. The tab content starts at the columns so the
  // name is never repeated inside the view.
  return (
    <div className="grid min-w-0 gap-4 p-4">
      <DetailColumns
        main={
          <DetailBlock title={`Environments (${environments.length})`}>
            {environments.length === 0 ? (
              <p className="text-sm text-muted-foreground">No environments yet.</p>
            ) : (
              <ul className="divide-y border-t">
                {environments.map((environment) => (
                  <li
                    key={environment.id}
                    className="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-(--spacing-group-tight) py-(--spacing-section)"
                  >
                    <span className="min-w-0 flex-1 text-sm font-medium break-words">
                      {environment.name}
                    </span>
                    {environment.isDefault ? (
                      <Star className="size-3.5 shrink-0 fill-current text-muted-foreground" aria-label="Default environment" />
                    ) : null}
                    <span className="shrink-0 text-xs text-muted-foreground">
                      {environment.variableCount} variable{environment.variableCount === 1 ? "" : "s"}
                      {environment.sensitiveCount > 0
                        ? ` · ${environment.sensitiveCount} sensitive`
                        : ""}
                      {environment.workingDirectory ? ` · dir ${environment.workingDirectory}` : ""}
                    </span>
                    {environment.description ? (
                      <span className="w-full min-w-0 text-xs break-words">
                        {environment.description}
                      </span>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </DetailBlock>
        }
        secondary={
          <DetailBlock title="Project">
            <dl className="divide-y border-t">
              <DetailMetaRow label="Working directory" mono copyValue={project.workingDirectory ?? "project root"} copyLabel="working directory">
                {project.workingDirectory ?? "project root"}
              </DetailMetaRow>
              <DetailMetaRow label="Machine-local root" mono copyValue={projectRoot ?? "not mapped"} copyLabel="machine-local root">
                {projectRoot ?? "not mapped"}
              </DetailMetaRow>
              <DetailMetaRow label="Revision">{String(project.revision)}</DetailMetaRow>
              <DetailMetaRow label="Created">{formatTimestamp(project.createdAt)}</DetailMetaRow>
              <DetailMetaRow label="Last used">
                {project.lastUsedAt ? formatTimestamp(project.lastUsedAt) : "never"}
              </DetailMetaRow>
            </dl>
            <DetailTechnical>
              <DetailMetaRow label="Project ID" mono copyValue={project.id} copyLabel="project ID">
                {project.id}
              </DetailMetaRow>
              <DetailMetaRow label="Vault ID" mono copyValue={project.vaultId} copyLabel="vault ID">
                {project.vaultId}
              </DetailMetaRow>
            </DetailTechnical>
          </DetailBlock>
        }
        bottom={
          environmentDetails ? (
            <DetailBlock title={`Dependencies in ${environmentDetails.environment.name}`}>
              {referencedCredentials.count === 0 ? (
                <p className="text-sm text-muted-foreground">
                  No credential references in this environment; every variable is stored directly.
                </p>
              ) : (
                <div className="grid gap-1">
                  <p className="text-sm text-muted-foreground">
                    {referencedCredentials.count} referenced credential
                    {referencedCredentials.count === 1 ? "" : "s"}:
                  </p>
                  <ul className="flex flex-wrap gap-x-3 gap-y-1 text-sm">
                    {referencedCredentials.entries.map((entry) => (
                      <li key={entry.id}>
                        {onOpenCredential ? (
                          <button
                            type="button"
                            className="rounded-control underline-offset-2 outline-hidden hover:underline focus-visible:ring-2 focus-visible:ring-ring/50"
                            aria-label={`Open credential ${entry.name}`}
                            onClick={() => onOpenCredential(entry.id)}
                          >
                            {entry.name}
                          </button>
                        ) : (
                          entry.name
                        )}
                        <span className="text-xs text-muted-foreground">
                          {" "}
                          ({entry.variableCount} variable{entry.variableCount === 1 ? "" : "s"})
                        </span>
                      </li>
                    ))}
                  </ul>
                  <p className="text-xs text-muted-foreground">
                    A broken reference blocks execution and is reported by validation.
                  </p>
                </div>
              )}
            </DetailBlock>
          ) : undefined
        }
      />
    </div>
  )
}

function referencedCredentialSummary(
  variables: EnvironmentVariable[],
  credentialNames?: CredentialReferenceNames,
) {
  const byId = new Map<string, { id: string; name: string; variableCount: number }>()
  for (const variable of variables) {
    if (variable.sourceKind !== "credentialReference" || !variable.credentialId) continue
    const existing = byId.get(variable.credentialId)
    if (existing) {
      existing.variableCount += 1
    } else {
      byId.set(variable.credentialId, {
        id: variable.credentialId,
        name: credentialReferenceLabel(variable.credentialId, credentialNames).text,
        variableCount: 1,
      })
    }
  }
  const entries = [...byId.values()].sort((left, right) => left.name.localeCompare(right.name))
  return { count: entries.length, entries }
}
