# Secure note contracts

**Feature IDs:** `KAV-CRED-010`
**Operation IDs:** `OP-NOTE-001`–`OP-NOTE-009`

**Status:** implementation contract for the implemented Rust subset. Note operations are implemented in `NoteService` (`src/modules/note/`) over the shared `CredentialService` transaction boundary with CLI, TUI, and desktop IPC adapters. Evidence is Linux engine integration, CLI black-box, raw-IPC, TUI state plus one `tuistory` PTY pagination session, jsdom/browser-preview frontend coverage, and Windows engine/raw-IPC/CLI/TUI/jsdom generation-cursor regression coverage. Cross-platform, packaged-live-webview, and plaintext-lifetime review evidence remain missing. The shared organization rules in [organization.md](organization.md) (transaction boundary, reference resolution, masked updates, revision model, error classification) apply to every operation here.

## Content and secrecy rules

1. Content is 1 byte–1 MiB of printable text plus tab/CR/LF; other control characters are rejected at service and schema level.
2. List, metadata, receipt, and error responses never carry content. Content leaves the engine only through `note_reveal_content` (explicit response) or `note_copy_content` (clipboard port, never returned to the caller).
3. Secret transport uses zeroizing `SecretString` containers end to end; CLI content input is limited to `--content-stdin`/`--content-stdin-base64` protected stdin frames — never argv.
4. `NoteMetadata` projections carry: id, optional credential/folder ids, title, format, sensitivity, resolved tag display names plus tag ids, pinned, revision, timestamps, and `archived_at`. No content, no content length, no content digest.

## Operations

### `note_create` (`OP-NOTE-001`)

```text
CreateNoteRequest {
  vault_id
  title: string                  # validate_label bounds
  content: SecretString          # bounds above
  format: "plain" | "markdown"   # default plain
  sensitivity: "sensitive" | "standard"   # default sensitive on all interfaces
  credential: CredentialReference?        # present = attached note
  folder: FolderReference?       # standalone only
  tags: [string]                 # standalone only, <= 100
  pinned: bool
}
```

Attached notes (`credential` set) reject folder/tag input with a validation error — inheritance is mandatory. The owning credential must exist and be active. Standalone notes resolve folder/tag references inside the mutation (`ensure_tag_ids` materializes missing managed definitions). Response: `NoteMutationReceipt { note_id, note_revision: 0, vault_revision }`. No confirmation required — creation exposes nothing.

### `note_list` (`OP-NOTE-002`)

Read-only, metadata-only. Filters: credential scope, folder, tag references (match-all), pinned-only, title substring query (Unicode case-insensitive after canonical normalization, so composed and decomposed accents match), include-archived, limit 1–100 (CLI and IPC transport default to 50; the Desktop and TUI list adapters explicitly request 100-row pages). Sort modes are applied to the full filtered set before paging: live `updated` (pinned first, then `updated_at` descending, title, id), `title` (title ascending, then `updated_at` descending, pinned, id), or `created` (`created_at` descending, title, pinned, id). Every mode terminates with the unique note id so equal sort keys stay in one total order.

Pagination uses opaque generation-bound cursors. Every page reports the filter-wide `total`, zero-based `offset`, `limit`, authenticated `vaultRevision`, and `nextCursor` when more rows remain. A continuation is valid only with the same filter/sort request that issued it and only while the vault generation is unchanged. Callers must treat `nextCursor` as opaque; the current implementation is versioned as `n1` and carries the issuing vault revision with the row anchor. A malformed, legacy, unknown, or filtered-out cursor is validation failure. A well-formed cursor whose generation no longer matches is the typed retryable `STALE_CURSOR` / `stale-cursor` failure, not `Conflict` and not a shifted window. The documented retry strategy is: discard the entire partial enumeration, restart from page one without `cursor` using the same filters/sort, validate that every accepted page has one `vaultRevision`, contiguous offsets, one total, and no duplicated stable ids, and bound automatic retries (each page-set rebuild uses at most three attempts) so a continuously changing vault surfaces an explicit refresh state. Client-side duplicate suppression is only a malformed-response guard; it is never a substitute for restarting after `STALE_CURSOR`, because deduplication alone can silently skip moved notes.

`note_list_archived` and `note_list_for_credential` (desktop IPC commands) are paged facets of this operation, not separate operations: each accepts `cursor`/`limit`, returns `items/total/offset/limit/vaultRevision/nextCursor`, and applies full-set stable ordering. Archived `updated` is `updated_at` descending, title, id (the historic ordering, not `archived_at` descending); archived `title` is title ascending, `updated_at` descending, id; archived `created` is `created_at` descending, title, id. `note_list_archived` also accepts vault, credential, folder, tag, pinned, query, and sort filters before paging. Sorting and filtering a page in the interface is explicitly not a substitute for the engine's full-set ordering.

### `note_show` (`OP-NOTE-003`)

Read-only metadata for one note resolved by id or exact title (optionally credential-scoped). Title collisions across notes produce `Ambiguous` — callers must scope by credential or use the stable id.

### `note_reveal_content` (`OP-NOTE-004`)

```text
note_reveal_content(vault_id, reference, confirmed: bool) -> SecretString
```

Sensitivity gate: `sensitive` notes require `confirmed: true` (`ConfirmationRequired` otherwise); `standard` notes do not. This is the only response type permitted to carry note plaintext. Interfaces must confine rendering to explicit reveal surfaces (CLI stdout by operator choice, TUI reveal overlay, desktop ephemeral dialog state) — see `docs/security/secret-reveal.md`.

### `note_copy_content` (`OP-NOTE-005`)

Same authorization gate as reveal. Plaintext passes directly from the engine to the composed clipboard port through `CredentialService::copy_secret_text_best_effort`; it is never returned to the caller and never crosses the JavaScript boundary. `auto_clear_seconds` is a best-effort clear bounded by the clipboard contract. Platforms without a clipboard port fail typed-unsupported — never a plaintext fallback.

### `note_update` (`OP-NOTE-006`)

```text
UpdateNoteRequest {
  vault_id, reference, expected_revision: u64
  title/content/format/sensitivity/folder/tags/pinned: MaskedUpdate<…>
  confirm_sensitivity_downgrade: bool
}
```

- Title and content cannot be cleared.
- Sensitivity downgrade (`sensitive` → `standard`) requires `confirm_sensitivity_downgrade: true` (`ConfirmationRequired` otherwise); upgrades need no confirmation.
- Attached notes reject any non-`Keep` folder/tags patch (`Validation` — inheritance invariant); standalone notes may replace or clear folder/tags.
- Content replacement revalidates the content bounds; format replace accepts only `plain`/`markdown`.

### `note_set_pinned` (`OP-NOTE-007`)

Pin or unpin through the same revisioned update path (the service reads the current revision internally before applying the masked update). Pinning is presentation metadata with no security semantics.

### `note_remove` (`OP-NOTE-008`)

Requires `expected_revision` and `confirmed: true` (`ConfirmationRequired` otherwise). Removal is archival: `archived_at` is set, the revision bumps, and the note leaves default listings. There is no hard-delete surface. Credential removal archives all attached notes in the same transaction as the credential tombstone.

### `note_restore_archived` (`OP-NOTE-009`)

Requires `expected_revision` and `confirmed: true`. Resolves the reference only among archived rows: a stable id resolves directly; an exact title resolves only against archived notes, so a live note with the same title does not make the operation ambiguous. Zero archived matches is `NotFound`; multiple archived title matches remain `Ambiguous` and fail closed. Restore clears `archived_at`, increments the revision, and captures snapshot history. The desktop IPC command is `note_restore_archived`.

## Error classification additions

Beyond the shared classes: malformed content (empty, oversize, control characters) → `Validation`; unknown format/sensitivity spellings → `Validation`; sensitivity gate or downgrade without confirmation → `ConfirmationRequired`; clipboard-less copy → typed `Unsupported`; generation-expired pagination continuations → typed `StaleCursor` (`STALE_CURSOR` in CLI JSON, `stale-cursor` over desktop IPC) with the whole-page-set retry strategy above. CLI exit mapping follows `docs/contracts/error-codes.md`; stale cursors use the revision-conflict exit because automation can retry after re-reading, and the CLI reveal confirmation uses the standard interactive/`--confirm` pattern (exit 17 when declined).

## Interface mapping summary

| Operation | CLI route | Desktop IPC command | TUI action (key) |
| --- | --- | --- | --- |
| `OP-NOTE-001` | `note create` | `note_create` | `CreateNote` (`n` notes view), `CreateAttachedNote` (`Y` details) |
| `OP-NOTE-002` | `note list` | `note_list`, `note_list_archived`, `note_list_for_credential` | notes view list, `ViewCredentialNotes` (`Z` details) |
| `OP-NOTE-003` | `note show` | `note_get_metadata` | notes details pane |
| `OP-NOTE-004` | `note show --reveal` | `note_reveal_content` | `RevealNote` (`r`) |
| `OP-NOTE-005` | `note copy` (no CLI route) | `note_copy_content` | `CopyNote` (`c`) |
| `OP-NOTE-006` | `note edit`/`note rename` | `note_update` | `EditNote` (`e`), `RenameNote` (`m`), `AssignNoteFolder` (`o`), `EditNoteTags` (`t`) |
| `OP-NOTE-007` | `note pin`/`note unpin` | `note_pin`/`note_unpin` | `ToggleNotePin` (`p`) |
| `OP-NOTE-008` | `note remove` | `note_remove` | `RemoveNote` (`D`) |
| `OP-NOTE-009` | `note restore`; history fallback `note history restore` | `note_restore_archived`, `note_history_restore` | history restore |

