import type { CredentialSummary } from "@/features/credentials/contracts"
import { sanitizeDisplayText } from "@/features/onboarding/contracts/validation"
import type { OrganizationService, TagDetails, TagMutationReceipt } from "./contracts"

export { TAG_COLORS, tagColorLabel } from "./tag-colors"

/**
 * Shared organization operation invocation points. Hover actions, toolbar
 * buttons, dialogs, and context menus must all funnel through these helpers
 * (or through the dialogs that use them) so no parallel handler logic can
 * diverge. The Rust engine remains authoritative for every rule; these
 * helpers only assemble the typed IPC requests.
 */

/** Set or clear a tag color. The empty string clears the color. */
export function updateTagColor(
  service: OrganizationService,
  tag: TagDetails,
  color: string,
): Promise<TagMutationReceipt> {
  return service.tagUpdate({
    reference: tag.id,
    expectedRevision: tag.revision,
    ...(color === "" ? { clearColor: true } : { color }),
  })
}

/**
 * Move credentials into a folder (or to the vault root when no folder is
 * given) as one atomic engine operation with per-credential revision
 * preconditions.
 */
export function moveCredentialsToFolder(
  service: OrganizationService,
  items: CredentialSummary[],
  targetFolder?: string,
) {
  return service.credentialMove({
    references: items.map((item) => ({ id: item.id })),
    ...(targetFolder ? { targetFolder } : {}),
    expectedRevisions: items.map((item) => item.revision),
  })
}

export interface TagMutationFailure {
  credentialId: string
  credentialName: string
  /** Sanitized, bounded engine message. Never raw terminal content. */
  message: string
}

export interface TagMutationOutcome {
  succeeded: CredentialSummary[]
  failed: TagMutationFailure[]
}

/**
 * Assign or unassign tags on a set of credentials. The engine exposes
 * per-credential association mutation, so the operation loops per credential
 * and returns exactly which credentials changed and which did not. A partial
 * result is never reported as success: callers must surface the failures and
 * refresh the succeeded credentials before offering a retry.
 */
export async function mutateTagsOnCredentials(
  service: OrganizationService,
  items: CredentialSummary[],
  tags: string[],
  assign: boolean,
): Promise<TagMutationOutcome> {
  const succeeded: CredentialSummary[] = []
  const failed: TagMutationFailure[] = []
  for (const item of items) {
    try {
      const request = {
        credential: { id: item.id } as { id: string },
        tags,
        expectedRevision: item.revision,
      }
      if (assign) await service.tagAssign(request)
      else await service.tagUnassign(request)
      succeeded.push(item)
    } catch (cause) {
      const raw = cause instanceof Error ? cause.message : "The engine rejected the change."
      failed.push({
        credentialId: item.id,
        credentialName: item.name,
        message: sanitizeDisplayText(raw, 240).trim() || "The engine rejected the change.",
      })
    }
  }
  return { succeeded, failed }
}

/**
 * Aggregated, human-readable partial result. Names and engine messages are
 * sanitized for terminal-grade hostility before they reach the interface.
 */
export function describeTagMutationOutcome(outcome: TagMutationOutcome): string {
  const MAX_LISTED = 5
  const total = outcome.succeeded.length + outcome.failed.length
  function summarize(entries: string[]): string {
    if (entries.length <= MAX_LISTED) return entries.join(", ")
    return `${entries.slice(0, MAX_LISTED).join(", ")}, and ${entries.length - MAX_LISTED} more`
  }
  const succeededNames = summarize(outcome.succeeded.map((item) => sanitizeDisplayText(item.name, 128)))
  const failedNames = summarize(
    outcome.failed.map(
      (item) => `${sanitizeDisplayText(item.credentialName, 128)} (${item.message})`,
    ),
  )
  const succeededPart = succeededNames ? ` (${succeededNames})` : ""
  return `${outcome.succeeded.length} of ${total} credentials updated${succeededPart}. Failed: ${failedNames}.`
}
