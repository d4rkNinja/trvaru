import type { CredentialFieldType, CustomFieldInput } from "../contracts"
import { FIELD_TYPE_LABELS } from "../contracts"

/**
 * Credential field draft model: local editing state for field rows.
 * Kept free of components so CredentialFieldRepeater.tsx stays
 * component-only for React Fast Refresh.
 */

export interface CredentialFieldDraft extends CustomFieldInput {
  /**
   * Stable local editing identity. It is never submitted over IPC: it exists
   * only so React keys (and renderer state) follow the draft when fields are
   * reordered, instead of sticking to a position.
   */
  draftId: string
  /** Stored template/custom identity for drafts seeded from an existing
   * credential. Absent for newly added fields. */
  fieldId?: string
  /** Stored stable key for existing fields. Absent for new fields, whose
   * key the Rust service generates on submit. */
  key?: string
  origin?: "template" | "custom"
  /** Whether an existing field's stored value is staged for clearing. */
  clearValue?: boolean
  /** Original label of an existing custom field (relabel detection). */
  originalLabel?: string
}

let nextDraftSequence = 0

export function createCredentialFieldDraft(
  patch: Partial<CredentialFieldDraft> = {},
): CredentialFieldDraft {
  nextDraftSequence += 1
  return {
    draftId: `draft-${nextDraftSequence}`,
    label: "",
    fieldType: "text",
    required: false,
    repeatable: false,
    sensitive: false,
    validation: { allowedSchemes: [] },
    ...patch,
  }
}

/** Suggests a field name from the type, counter-suffixed on collision. */
export function suggestedFieldLabel(
  fieldType: CredentialFieldType,
  existingLabels: string[],
): string {
  const base = FIELD_TYPE_LABELS[fieldType]
  const taken = new Set(existingLabels.map((label) => label.trim().toLowerCase()))
  if (!taken.has(base.toLowerCase())) {
    return base
  }
  let suffix = 2
  while (taken.has(`${base} ${suffix}`.toLowerCase())) {
    suffix += 1
  }
  return `${base} ${suffix}`
}
