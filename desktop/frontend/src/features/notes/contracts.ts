/** Typed secure-note IPC contracts mirroring `src/infrastructure/ipc/organization.rs`. */

export const NOTE_OPERATIONS = {
  create: "note_create",
  list: "note_list",
  getMetadata: "note_get_metadata",
  update: "note_update",
  revealContent: "note_reveal_content",
  copyContent: "note_copy_content",
  pin: "note_pin",
  unpin: "note_unpin",
  remove: "note_remove",
  listForCredential: "note_list_for_credential",
  duplicate: "note_duplicate",
  historyList: "note_history_list",
  historyReveal: "note_history_reveal",
  historyRestore: "note_history_restore",
  restoreArchived: "note_restore_archived",
  listArchived: "note_list_archived",
} as const

export interface NoteMetadata {
  id: string
  credentialId?: string
  folderId?: string
  title: string
  format: "plain" | "markdown" | string
  sensitivity: "standard" | "sensitive" | string
  tags: string[]
  tagIds: string[]
  pinned: boolean
  revision: number
  createdAt: string
  updatedAt: string
}

export interface NoteMutationReceipt {
  noteId: string
  noteRevision: number
  vaultRevision: number
}

export type NoteSort = "updated" | "title" | "created"

export interface NoteListRequest {
  vaultId?: string
  credential?: { id: string } | { name: string }
  folder?: string
  tags?: string[]
  pinnedOnly?: boolean
  query?: string
  includeArchived?: boolean
  sort?: NoteSort
  cursor?: string
  limit?: number
}

export interface ArchivedNoteListRequest {
  vaultId?: string
  credential?: { id: string } | { name: string }
  folder?: string
  tags?: string[]
  pinnedOnly?: boolean
  query?: string
  sort?: NoteSort
  cursor?: string
  limit?: number
}

/** One stable, secret-free page of note metadata. */
export interface NoteListPage {
  items: NoteMetadata[]
  /** Notes matching every filter, independent of page length. */
  total: number
  /** Zero-based position of the first row in the stable sort order. */
  offset: number
  /** Page size requested by the caller. */
  limit: number
  /** Authenticated vault generation at the instant this page was read. Every page in one enumeration must match it. */
  vaultRevision: number
  /** Opaque generation-bound cursor to pass as `cursor` for the next page, when more rows remain. */
  nextCursor?: string
}

export interface NoteEditorValue {
  title: string
  content: string
  format: "plain" | "markdown"
  sensitivity: "standard" | "sensitive"
  folder?: string
  tags: string[]
  pinned: boolean
  credential?: { id: string } | { name: string }
}

/** Secret-free history metadata row. Never carries note content. */
export interface NoteHistoryEntry {
  versionId: string
  sourceRevision: number
  createdAt: string
  changeCategory: string
  changeSummary: string
  changedFields: string[]
  restoredFromVersion?: string | null
  sensitivity: string
  archivedAt?: string | null
}

export interface NoteService {
  isBackendAvailable(): boolean
  /** First page of matching notes. Cursor paging consumers use `listPage`. */
  list(request?: NoteListRequest): Promise<NoteMetadata[]>
  /** Follows every cursor; intended for locate-after-write flows. */
  listAll(request?: NoteListRequest): Promise<NoteMetadata[]>
  listPage(request?: NoteListRequest): Promise<NoteListPage>
  listArchived(request?: ArchivedNoteListRequest): Promise<NoteMetadata[]>
  listArchivedPage(request?: ArchivedNoteListRequest): Promise<NoteListPage>
  listForCredential(credential: { id: string } | { name: string }, vaultId?: string): Promise<NoteMetadata[]>
  create(input: NoteEditorValue & { vaultId?: string }): Promise<NoteMutationReceipt>
  update(input: {
    vaultId?: string
    reference: string
    credential?: { id: string } | { name: string }
    expectedRevision: number
    title?: string
    content?: string
    format?: "plain" | "markdown"
    sensitivity?: "standard" | "sensitive"
    folder?: string
    clearFolder?: boolean
    tags?: string[]
    clearTags?: boolean
    pinned?: boolean
    confirmSensitivityDowngrade?: boolean
  }): Promise<NoteMutationReceipt>
  reveal(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string }; confirmed: boolean }): Promise<string>
  copy(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string }; confirmed: boolean; autoClearSeconds?: number }): Promise<void>
  pin(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string } }): Promise<NoteMutationReceipt>
  unpin(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string } }): Promise<NoteMutationReceipt>
  remove(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string }; expectedRevision: number; confirmed: boolean }): Promise<NoteMutationReceipt>
  duplicate(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string }; title?: string; confirmed: boolean }): Promise<NoteMutationReceipt>
  historyList(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string }; includeArchived?: boolean; limit?: number }): Promise<NoteHistoryEntry[]>
  historyReveal(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string }; versionId: string; includeArchived?: boolean; confirmed: boolean }): Promise<string>
  historyRestore(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string }; versionId: string; expectedRevision: number; includeArchived?: boolean; confirmed: boolean }): Promise<NoteMutationReceipt>
  restoreArchived(input: { vaultId?: string; reference: string; credential?: { id: string } | { name: string }; expectedRevision: number; confirmed: boolean }): Promise<NoteMutationReceipt>
}
