import { CredentialServiceError } from "@/features/credentials/service"

import type { NoteListPage, NoteMetadata } from "./contracts"

/** A complete or partially loaded page projection belonging to one vault generation. */
export interface ConsistentNotePageSet {
  items: NoteMetadata[]
  total: number
  nextCursor?: string
  vaultRevision: number
  /**
   * Raw row positions consumed from the engine. This differs from items.length
   * only if defensive duplicate suppression removed malformed repeated ids;
   * continuation offsets still follow the engine positions.
   */
  loadedRows: number
}

export type NotePageConsistencyReason =
  | "invalid-range"
  | "mixed-generation"
  | "total-changed"
  | "offset-mismatch"
  | "no-progress"

/**
 * Presentation-cache consistency failure. This is never a substitute for the
 * Rust engine's generation validation; it only prevents a malformed or stale
 * response from being merged into the visible projection.
 */
export class NotePageConsistencyError extends Error {
  readonly reason: NotePageConsistencyReason

  constructor(reason: NotePageConsistencyReason, message: string) {
    super(message)
    this.name = "NotePageConsistencyError"
    this.reason = reason
  }
}

export function isStaleCursorError(error: unknown): boolean {
  if (error instanceof CredentialServiceError) return error.category === "stale-cursor"
  if (typeof error === "object" && error !== null) {
    return (error as { category?: unknown }).category === "stale-cursor"
  }
  return false
}

function validateRange(page: NoteListPage): void {
  if (
    !Number.isSafeInteger(page.total) ||
    !Number.isSafeInteger(page.offset) ||
    !Number.isSafeInteger(page.limit) ||
    !Number.isSafeInteger(page.vaultRevision) ||
    page.total < 0 ||
    page.offset < 0 ||
    page.limit < 1 ||
    page.limit > 100 ||
    page.vaultRevision < 0 ||
    page.items.length > page.limit ||
    page.offset + page.items.length > page.total
  ) {
    throw new NotePageConsistencyError(
      "invalid-range",
      "A secure-note page had inconsistent counts and was rejected.",
    )
  }
  if (page.items.length === 0 && page.nextCursor !== undefined) {
    throw new NotePageConsistencyError(
      "no-progress",
      "A secure-note page could not advance pagination and was rejected.",
    )
  }
}

function appendUnique(target: NoteMetadata[], rows: NoteMetadata[]): void {
  const seen = new Set(target.map((row) => row.id))
  for (const row of rows) {
    if (!seen.has(row.id)) {
      seen.add(row.id)
      target.push(row)
    }
  }
}

/** Validates and normalizes a first page without exposing malformed duplicate rows. */
export function firstConsistentPage(page: NoteListPage): ConsistentNotePageSet {
  validateRange(page)
  if (page.offset !== 0) {
    throw new NotePageConsistencyError(
      "offset-mismatch",
      "The first secure-note page did not start at the beginning and was rejected.",
    )
  }
  const items: NoteMetadata[] = []
  appendUnique(items, page.items)
  return {
    items,
    total: page.total,
    nextCursor: page.nextCursor,
    vaultRevision: page.vaultRevision,
    loadedRows: page.items.length,
  }
}

/**
 * Validates and merges a continuation. On any failure the input projection is
 * not mutated, so callers can either keep the old coherent snapshot or rebuild
 * from page one; rows from different generations are never interleaved.
 */
export function mergeConsistentPage(
  current: ConsistentNotePageSet,
  page: NoteListPage,
): ConsistentNotePageSet {
  validateRange(page)
  if (page.vaultRevision !== current.vaultRevision) {
    throw new NotePageConsistencyError(
      "mixed-generation",
      "A secure-note continuation belonged to a different vault generation and was rejected.",
    )
  }
  if (page.total !== current.total) {
    throw new NotePageConsistencyError(
      "total-changed",
      "A secure-note continuation reported a different total and was rejected.",
    )
  }
  if (page.offset !== current.loadedRows) {
    throw new NotePageConsistencyError(
      "offset-mismatch",
      "A secure-note continuation was not contiguous and was rejected.",
    )
  }
  const items = [...current.items]
  appendUnique(items, page.items)
  return {
    items,
    total: page.total,
    nextCursor: page.nextCursor,
    vaultRevision: page.vaultRevision,
    loadedRows: current.loadedRows + page.items.length,
  }
}

/**
 * Reads pages from page one until at least `targetRows` engine positions are
 * covered or the filtered set ends. Generation equality is validated at every
 * merge. Any stale/mixed response throws before mutating a visible list.
 */
export async function readConsistentPageSet(
  fetchPage: (cursor: string | undefined) => Promise<NoteListPage>,
  targetRows: number,
): Promise<ConsistentNotePageSet> {
  const first = await fetchPage(undefined)
  let current = firstConsistentPage(first)
  // The engine permits at most 10,000 notes. Derive the transport-page bound
  // from the actual page size: smaller valid pages need more than 100 pages,
  // while a still-continuing chain beyond the derived bound is malformed and
  // must be rejected rather than silently truncated. Normal termination is
  // the absent nextCursor (or reaching the caller's intended coverage).
  const maxPages = Math.ceil(10_000 / first.limit)
  let pages = 1
  while (current.loadedRows < targetRows && current.nextCursor) {
    if (pages >= maxPages) {
      throw new NotePageConsistencyError(
        "no-progress",
        "Secure-note pagination exceeded the engine page bound and was rejected.",
      )
    }
    current = mergeConsistentPage(current, await fetchPage(current.nextCursor))
    pages += 1
  }
  return current
}

/**
 * Boundedly restarts a generation-coherent read when the vault changes under
 * the first attempt. The retry unit is always the whole page set, never the
 * individual continuation cursor.
 */
export async function rebuildConsistentPageSet(
  fetchPage: (cursor: string | undefined) => Promise<NoteListPage>,
  targetRows: number,
  attempts = 3,
): Promise<ConsistentNotePageSet> {
  let lastError: unknown
  for (let attempt = 0; attempt < attempts; attempt += 1) {
    try {
      return await readConsistentPageSet(fetchPage, targetRows)
    } catch (error) {
      lastError = error
      if (!isStaleCursorError(error) && !(error instanceof NotePageConsistencyError)) throw error
    }
  }
  throw lastError
}
