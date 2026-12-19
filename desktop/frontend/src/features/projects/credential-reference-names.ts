import { useEffect, useState } from "react"

import type { CredentialService } from "@/features/credentials/service"

/**
 * Referenced credential id → display name, resolved with the metadata-only
 * credential operation. A `null` value records a failed lookup so consumers
 * can render an explicit unavailable state instead of the internal id.
 */
export type CredentialReferenceNames = ReadonlyMap<string, string | null>

const PENDING_LABEL = "Credential"
export const UNAVAILABLE_REFERENCE_LABEL = "Unavailable reference"

/** Display label for one reference; `resolved` is true only for a real name. */
export function credentialReferenceLabel(
  credentialId: string | undefined,
  names: CredentialReferenceNames | undefined,
): { text: string; resolved: boolean } {
  if (!credentialId) return { text: PENDING_LABEL, resolved: false }
  const name = names?.get(credentialId)
  if (name === null) return { text: UNAVAILABLE_REFERENCE_LABEL, resolved: false }
  if (name) return { text: name, resolved: true }
  return { text: PENDING_LABEL, resolved: false }
}

/**
 * Resolves credential ids one metadata lookup at a time. It never lists
 * credentials, so an id outside the first list page still resolves, and no
 * secret-bearing operation is invoked.
 *
 * `refreshKey` re-runs resolution when the owning data reloads (for example
 * after a credential rename). Entries are replaced as a whole per run.
 */
export function useCredentialReferenceNames(
  credentialService: CredentialService | undefined,
  credentialIds: readonly string[],
  refreshKey?: unknown,
): CredentialReferenceNames {
  const [names, setNames] = useState<CredentialReferenceNames>(new Map())
  const idsKey = credentialIds.join("\u0000")

  useEffect(() => {
    if (!credentialService || credentialIds.length === 0) return
    let cancelled = false
    void (async () => {
      const entries = await Promise.all(
        credentialIds.map(async (id): Promise<readonly [string, string | null]> => {
          try {
            const summary = await credentialService.metadata({ reference: { id } })
            return [id, summary.name]
          } catch {
            return [id, null]
          }
        }),
      )
      if (!cancelled) setNames(new Map(entries))
    })()
    return () => {
      cancelled = true
    }
    // idsKey is the stable identity of credentialIds; refreshKey re-runs on reload.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [credentialService, idsKey, refreshKey])

  return names
}
