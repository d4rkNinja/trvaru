# Secure notes management

**Feature IDs:** `KAV-CRED-010` (primary), `KAV-CRED-008`/`KAV-CRED-009` (note folder/tag organization)  
**Specification status:** target specification with an implemented Rust subset; verification incomplete

## Purpose and user problem

Users need encrypted free-text storage both alongside credentials (recovery procedures, environment-specific instructions) and standalone (runbooks, keys-in-progress, operational notes) with the same masking discipline as credential fields: hidden by default, revealed only through explicit authorization, never rendered into lists or logs.

## Existing implementation status

Legacy 0.3.4 ships per-item notes inside the item aggregate (`note list|add|show|remove` with `--context`/`--service`; archived rather than hard-deleted; `--sensitive` masking and `--pin` support). Legacy has no standalone vault-level notes and no markdown format concept.

Rust: `NoteService` (`src/modules/note/`) implements the unified secure-note model end to end over the shared `CredentialService` transaction boundary: standalone and credential-attached notes, plain/markdown formats, sensitive-by-default classification with explicit reveal/copy authorization, revisioned masked updates, sensitivity-downgrade confirmation, pinning, bounded 1 MiB content, archival removal, and archived restore. Credential deletion archives attached notes in the same transaction. All three interfaces are wired: CLI `note create|list|show|edit|rename|pin|unpin|remove|restore` plus note history routes (there is no `note copy` CLI route; clipboard copy is TUI/Desktop only; legacy-shaped `note add` remains fail-closed `UNIMPLEMENTED`), the TUI notes view with a multiline editor, reveal overlay, and clipboard copy, and the desktop secure-notes screen plus credential-detail attached-notes section over `note_*` IPC. Verification includes engine integration coverage (104 live + 101 archived paging in every sort mode, archived-only restore-title resolution, and a 113-note generation matrix across pin/unpin, page-two pin, archive/restore, rename/filter membership, content edit, create, all sort modes, shared clients, and two concurrent updates), TUI state/palette/editor/rebuild tests plus one `tuistory` PTY continuation session, jsdom generation-recovery and browser-preview frontend interaction, CLI black-box organization, stale-cursor, and restore-collision evidence in `tests/org_parity.rs`, and raw invoke-handler IPC probes in `src/infrastructure/ipc/probe_tests.rs` exercising real command routing, serde transport deserialization, generation-bound cursors, and service enforcement under the Tauri mock runtime. Cross-platform, packaged-desktop, and live-webview evidence remain unverified; the browser-preview rows use an explicitly dev-only mock fixture.

Legacy item-embedded notes (`item.notes` opaque records) are preserved byte-for-byte through every mutation but are not projected into the unified note model; no migration of embedded legacy notes into secure notes exists yet. This is recorded in `docs/migration/organization-migration.md`.

## Proposed improvements

- Migration of legacy item-embedded notes into unified secure notes is not implemented; notes created by legacy clients remain opaque compatibility data.
- Attached notes currently inherit organization implicitly; a projected read-only folder/tag display for attached notes in list output is a candidate enhancement, not implemented behavior.

## User journeys

1. User creates a standalone sensitive note `on-call runbook` with markdown content; it is masked everywhere and revealable only after explicit confirmation.
2. User attaches a note to the `prod-database` credential; the note inherits the credential's organization and cannot be independently filed or tagged.
3. User copies note content to the clipboard; plaintext passes only through the authorized copy path inside Rust and auto-clear is best-effort.
4. User edits a sensitive note; the interface requires explicit authorization before content is loaded into the editor, and the save is a revision-checked masked update.
5. User removes a note; it is archived (not hard-deleted) and disappears from default listings. It remains reachable in the archived list and can be restored through CLI `note restore`, TUI history restore, or Desktop archived restore.
6. User removes a credential; its attached notes are archived in the same transaction.

## Business rules

- Ownership is exactly one of: standalone (vault-scoped, optional folder + managed tags) or credential-attached (`credential_id` set). Attached notes inherit organization from their credential: the engine rejects direct folder/tag mutation on attached notes at create and update time, and authenticated schema validation makes attached notes with folder/tag data malformed.
- Content is 1 byte–1 MiB of printable text plus tab/CR/LF only; other control characters are rejected. Format is `plain` or `markdown`; sensitivity is `standard` or `sensitive` (default sensitive on every interface).
- Sensitive notes require explicit confirmation for every reveal/copy (`ConfirmationRequired` otherwise). Downgrading sensitivity from sensitive to standard requires explicit `confirm_sensitivity_downgrade`.
- Title and content can never be cleared; updates are masked keep/replace/clear patches requiring the current expected revision.
- Pinning is presentation ordering metadata (pinned first, then updated-at descending), not a security property.
- Removal is archival (`archived_at` timestamp) with explicit confirmation; there is no hard-delete path. Archived restore is an explicit revision-checked, confirmed operation, not a hard delete reversal.
- Note references resolve by id or exact title, optionally scoped by credential; duplicates produce `Ambiguous` and interfaces must scope or use ids. Archived restore resolves only among archived rows, so a live note with the same title does not block restoration; multiple archived title matches remain ambiguous and fail closed.
- Markdown is data, never executable: no interface renders HTML, executes scripts, or loads external resources for note content. Desktop preview is safe-by-construction React rendering without `dangerouslySetInnerHTML`; TUI/CLI render sanitized text only.

## Domain entities

`SecureNote` (stable `note_` id, vault id, optional `credential_id`, optional `folder_id`, title, content, `content_format`, `sensitivity`, `tag_ids`, pinned, revision, timestamps, `archived_at`), `NoteMetadata` (secret-free projection), `NoteReference` (id-or-title plus optional credential scope), `NoteFormat`, `NoteSensitivity`, `NoteMutationReceipt`. Wire records live in the encrypted payload `secureNotes` array (record version 1, payload version 3).

## Request and response contracts

`docs/contracts/secure-notes.md` is authoritative for `note_create` (`OP-NOTE-001`), `note_list` (`OP-NOTE-002`), `note_show` (`OP-NOTE-003`), `note_reveal_content` (`OP-NOTE-004`), `note_copy_content` (`OP-NOTE-005`), `note_update` (`OP-NOTE-006`), `note_set_pinned` (`OP-NOTE-007`), `note_remove` (`OP-NOTE-008`), and `note_restore_archived` (`OP-NOTE-009`). List/metadata responses are secret-free; content appears only in the explicit reveal response or the CLI `note show --reveal` output channel.

## Validation rules

- Title: `validate_label` bounds (non-empty, bounded, control-free); content bounds as above; tag count ≤ 100 per note; list limit 1–100.
- Vault resource bound: at most 10,000 secure notes per vault in authenticated schema validation.
- Mutations require the note's current expected revision; mismatches produce typed `Conflict`.
- Creating an attached note with folder/tag input, or updating an attached note's folder/tags, is a validation error — inheritance is mandatory.
- Reveal/copy of standard notes does not require confirmation; sensitive notes always do.

## Permissions and security requirements

- Every operation runs inside the invocation-scoped vault unlock; note content exists in plaintext only inside the decrypted payload in memory.
- Reveal and copy are the only operations that project content out of the engine, and only after the sensitivity gate; copy routes through `CredentialService::copy_secret_text_best_effort` so plaintext never returns to the caller or crosses into JavaScript.
- Note titles, formats, sensitivity labels, and counts are metadata; they are not treated as secret but remain inside the encrypted payload at rest.
- CLI `note show --reveal` prints or JSON-emits plaintext only after confirmation — terminal exposure is the operator's explicit choice, consistent with the field-reveal contract.

## CLI, TUI, and desktop interactions

- **CLI** — `trvaru note create <title>` reads content exclusively through `--content-stdin`/`--content-stdin-base64` protected frames (never argv); `list` filters by `--credential`/`--folder`/`--tag`/`--pinned`/`--query`/`--include-archived`/`--limit`/`--cursor`; `show --reveal` gates on confirmation; `edit` supports content replacement frames, `--new-title`, `--format`, `--sensitivity` with `--confirm-downgrade`, `--folder`/`--clear-folder`, `--tag`/`--clear-tags`; `rename`, `pin`/`unpin`, `remove` complete the surface; clipboard copy is not a CLI route.
- **TUI** — `N` toggles the notes view; notes-view keys `n/e/m/r/c/p/D/o/t/u` (create/edit/rename/reveal/copy/pin/remove/folder/tags/clear-filter); details-mode `Y` creates an attached note and `Z` views the credential's notes; reveal renders only inside the reveal overlay; editing a sensitive note passes through an explicit authorization confirmation before content loads into the editor. The editor is a zeroizing grapheme-safe multiline editor: arrow/Home/End/Ctrl+Home/Ctrl+End and word-level cursor movement, mid-buffer insertion and deletion, soft wrapping with vertical scrolling, shift-arrow selection where the terminal reports it, bounded coalescing undo/redo (Ctrl+Z/Ctrl+Y), bracketed paste where supported, unsaved-change discard protection, Ctrl+T plain/markdown format toggle, Ctrl+P safe styled-text markdown preview, Ctrl+S save, Esc cancel. The list loads 100-row pages through the shared generation-bound cursor: `j`/Down at the loaded end fetches the next page, `G` drains every remaining page before jumping to the final row, and every non-empty title shows `showing N of total`, including the completed final page. Continuations must belong to one vault generation; stale or inconsistent pages are rejected atomically, the visible coverage is rebuilt from page one without mixing generations, duplicate stable ids are suppressed only as a malformed-response guard, selection follows the same id or clamps to a valid row, and the status line communicates the refresh. `R` is the explicit notes-refresh action in both keys and palette. The TUI notes view is live-only; archived browsing is a Desktop/CLI concern.
- **Desktop** — top-level secure-notes screen (list/folder+tag filters/editor/reveal/copy/pin/remove with confirmation dialogs) and the attached-notes section embedded in credential details; a revealed note keeps its reader header fixed with an immediate Hide content action alongside the short-interval auto-hide, markdown preview is React-safe; context menus mirror every workflow. The list requests one 100-row page at a time from the engine, always shows `Showing N of total` for a non-empty result, and offers Load more while `nextCursor` is present; an empty result shows `0 notes`. It sends the selected sort to the engine on every page so filtering and ordering apply to the full matching set; filter or sort changes restart at the first page. Continuations carry `vaultRevision`; typed stale cursors or inconsistent pages cause the whole visible coverage to rebuild from page one in one generation rather than appending deduplicated rows across generations. Selection follows the same stable id or falls back to a valid row, displayed rows never exceed the filter-wide total, and recovery is announced in an accessible alert with a dismiss control. Archived mode sends search, folder, tag, pinned, and sort filters through the same full-set contract before paging, exposes archived restore, and keeps archived notes older than the first 100 reachable. Evidence is jsdom plus browser-preview interaction (dev-only mock IPC), not a packaged live webview.

## Service dependencies

`NoteService` is constructed over `Arc<CredentialService>`; clipboard copying delegates to `CredentialService::copy_secret_text_best_effort` (composed `ClipboardPort`) after disclosure authorization. Tag materialization shares the single `ensure_tag_ids` path. Adapters: `src/commands/support/organization_ops.rs` (CLI), `src/presentation/tui/` (TUI), `src/infrastructure/ipc/organization.rs` (desktop).

## Edge cases and failure scenarios

Duplicate titles across standalone and attached notes (ambiguous resolution), content at exact 0/1 MiB boundaries, control-character smuggling, markdown content containing HTML/script-like text (stored as inert data, rendered as text), sensitivity downgrade without confirmation, attached-note organization mutation attempts, archival of notes whose credential is tombstoned (schema requires attached notes of deleted credentials to be archived), concurrent edit conflicts, and clipboard-less platforms (typed unsupported, never a plaintext fallback).

## Compatibility considerations

Legacy `note` command shapes (`note list <item> --context … --service …`, positional `<item>` first) are intentionally not preserved for the unified surface: the implemented `note` routes are simplified additions with different positional semantics, and the legacy-shaped `note add` adapter remains fail-closed `UNIMPLEMENTED` rather than silently misrouting. This deviation is recorded in `docs/migration/command-compatibility.md`. Legacy embedded item notes remain opaque preserved data; see `docs/migration/organization-migration.md` for the unmigrated-notes limitation.

## Acceptance criteria

- `NoteService` is the single business owner; content never appears in list/metadata/error output.
- Attached-note inheritance is enforced by both the service and authenticated schema validation.
- Reveal/copy authorization precedes content projection on every interface.
- Markdown is rendered as inert text in every interface; no HTML execution path exists.

## Test scenarios

Engine integration coverage (`src/infrastructure/credential_integration_test.rs::secure_notes_are_unified_masked_revisable_and_credential_scoped`) exercises standalone/attached creation, inheritance rejection, reveal confirmation, sensitivity downgrade, pinning, revisioned updates, archival, and credential-deletion archiving. `note_pages_cover_104_live_and_101_archived_rows_in_every_sort_mode` walks 104 live and 101 archived notes in every sort mode with no duplicates or missing rows, including `Aardvark oldest` leading title order from a small page; `note_generation_cursors_rebuild_exactly_across_mutations_sorts_filters_and_clients` uses at least 113 notes and proves exact stable-id-set equality, no duplicates, contiguous counts, typed stale cursors, and generation-consistent rebuilds across the mutation/filter/sort/shared-client/concurrency matrix; `archived_restore_resolves_only_archived_titles_when_a_live_twin_exists` covers the restore collision. Raw IPC probes cover paged live/archived envelopes, malformed cursor/sort rejection, cross-vault denial, archived restore with a live title twin, and a 113-note filtered typed-stale-cursor rebuild with exact stable-id equality. `raw_ipc_archived_filters_exclude_live_twins` proves archived search, pinned, folder, tag-name, and tag-id filters return only the matching archived row while the equivalent live request returns only its live twin, including combined filters and reverse-scope isolation. CLI `tests/org_parity.rs` covers title-based archived restore and stable-id archived history restore with a live twin. TUI state/rebuild tests plus a real `tuistory` session prove loaded-100/total-104 continuation, `G` reaching the oldest row, 113-row generation rebuilds, defensive id deduplication with raw-offset accounting, mixed-generation rejection, selection preservation, and keyboard/palette access to consistent refresh. Desktop tests cover loaded counts, continuation, full-set sort requests, filter reset, stale-continuation invalidation, archived search/pinned/folder/tag filtering with a live twin, 113 live and 113 archived rows, second-client boundary/page-two pins, boundary archive/restore recovery, exact visible ordering, selection preservation/fallback, count reconciliation, accessible recovery alerts, and service restarts across two concurrent generation updates. The dev-only mock IPC test (`mock-ipc.test.ts`) resolves tag display names through the same id/name/normalized-name semantics as the engine. Browser-preview interaction repeats live/archived continuation and the archived filter controls against the dev mock fixture. Required but missing: interactive terminal evidence for the editor body, plaintext-lifetime review of IPC reveal responses and JS editor state (security review item), live-webview/packaged-Tauri ACL evidence, and macOS or packaged-platform evidence.
