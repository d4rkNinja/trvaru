# Implemented credential CLI surface

The routes below are wired to the shared credential, organization, and migration services. `item history list|show|restore` are wired to the authenticated history service (`restore` requires `--yes` or an interactive confirmation). Credential-area routes that remain deferred: `context *`, `service *`, `stats`, and the legacy-shaped `note add` adapter (see the notes section).

- `trvaru add <name>` / `credential create` — create from a built-in template. Non-interactive input: `--value-stdin` (single required value), `--values-stdin` (JSON `{ "<key>": <value> }`), or `--definition-stdin` (JSON definition). Interactive TTY gives a guided flow. `--overwrite` updates the primary value of an existing single-value-template credential.
- `trvaru get <name>` / `credential show <name>` — masked details; `--reveal` prints the primary secret field plaintext (explicit confirmation).
- `trvaru ls [query]` / `list` / `credential list` — list summaries (`--limit` 1–100, `--offset`, `--include-removed`, `--json`). Pages are explicit: JSON output carries `total`, `offset`, `limit`, `hasMore`, and `nextOffset` (null on the final page); human output ends with a continuation line naming the remaining count and the next `--offset` instead of truncating silently.
- `trvaru rm <name>` / `remove` / `credential remove` — soft-remove; `--yes` confirms non-interactively.
- `trvaru mv <old> <new>` / `credential rename` — rename.
- `trvaru edit <name>` / `credential edit` — `--description`, `--expires-at`, `--rotate-days`, `--values-stdin` patch (`{"key": value | {"action":"clear"}}`).
- `credential duplicate <name> <new-name> --authorized`.
- `credential field add|list|get|edit|remove` — field operations; `get --reveal|--copy`.
- `template list|show|validate` — built-in registry reads; `template create|edit|duplicate|remove` return typed unsupported errors.
- `vault list|status` (hidden) — requires unlock.
- `has <name>` (hidden) — prints `true`/`false`, exit 0.
- `item *` and `field *` legacy structured routes map `--context/--service/--item` onto `CredentialReference::Structured`.

## Organization routes (folders and tags)

- `folder create <name>` — `--parent <ref>` (id/exact name/normalized name/`/`-path), `--description`, `--icon`, `--color`, `--sort-order`.
- `folder list` (`--parent <ref>` / `--root`), `folder tree`, `folder show <ref>` — metadata-only output.
- `folder rename <ref> <new-name>`; `folder edit <ref>` — `--name`/`--description`/`--icon`/`--color`/`--sort-order` plus `--clear-description`/`--clear-icon`/`--clear-color` (the name can never be cleared).
- `folder move <ref>` — `--parent <ref>` or `--root`.
- `folder remove <ref>` — `--strategy empty|move-contents-to-parent|move-contents-to-root|recursive`; non-empty removal and `recursive` require interactive confirmation or `--confirm` (`--recursive` additionally requires the strategy flag).
- `credential move <name> --folder <ref>` / `--root` — atomic move of one or more credentials (positional names plus `--credential` repetitions, 1–100 total); duplicates rejected.
- `credential list` organization filters: `--folder <ref>`, `--include-descendants`, `--unfiled`, repeatable `--tag`, `--match-any`, `--without-tags`.
- `credential create`/`add`/`edit` accept `--folder <ref>` and repeatable `--tag`.
- `tag create <name>` (`--color`); `tag list` (`--query`); `tag show <ref>`; `tag rename <ref> <new-name>`; `tag edit <ref>` (`--name`/`--color`/`--clear-color`); `tag assign|unassign <credential> --tag <ref>...`; `tag merge <source> <target>`; `tag remove <ref>` (`--confirm` when in use).

## Secure-note routes

- `note create <title>` — content exclusively through `--content-stdin` or `--content-stdin-base64` protected frames (never argv; mutually exclusive). `--credential <ref>` attaches the note; otherwise `--folder <ref>`/repeatable `--tag` apply. `--format plain|markdown`, `--sensitivity sensitive|standard` (default sensitive), `--pin`.
- `note list` — `--credential`/`--folder`/`--tag`/`--pinned`/`--query`/`--include-archived`/`--limit`/`--cursor` filters; metadata only. JSON carries `items`, `total`, `offset`, `limit`, and `nextCursor`; text prints the readable range and the continuation command.
- `note show <ref>` — masked metadata; `--reveal` prints content plaintext after the confirmation gate (sensitive notes always require confirmation).
- `note edit <ref>` — `--content-stdin`/`--content-stdin-base64` replacement, `--new-title`, `--format`, `--sensitivity` with `--confirm-downgrade`, `--folder`/`--clear-folder`, `--tag`/`--clear-tags`; attached notes reject folder/tag mutation.
- `note rename <ref> <new-title>`; `note pin|unpin <ref>`; `note remove <ref>` (`--confirm`).
- There is no `note copy` CLI route; clipboard copy exists on TUI and desktop only.
- Compatibility deviation: legacy `note list|add|show|remove <item> --context … --service …` shapes are not preserved. The legacy-shaped `note add` route parses but still delegates to the fail-closed `UNIMPLEMENTED` path — use `note create` instead. This is recorded in `docs/migration/command-compatibility.md`.

## Migration routes

- `migrate preview [--vault <id>] [--json]` — read-only combined inspection/dry-run of the legacy context/service → folder/tag mapping with the full conflict report.
- `migrate apply --backup-file <path> [--vault <id>] [--confirm] [--json]` — verified migration-scoped encrypted backup, explicit confirmation, atomic single-mutation apply, post-migration verification. CLI-only; see `docs/migration/organization-migration.md` for the backup-format and no-restore-workflow limitations.

## Sharing a database with another device/person

Enroll a second client on the same encrypted database with these routes:

1. On the owner device, create a whole-database share key:
   `trvaru db key create --config-dir <owner-config-dir> --profile <owner-profile> --output-key-file <share-key-file> --passphrase-stdin`
   stdin frames in order: owner passphrase, share-key passphrase, share-key
   passphrase confirmation, then the MongoDB URI last when the profile is
   MongoDB-backed. This replaces the old onboarding wording that named
   `db key share`; `trvaru db key share` is not a public route (it exits 2
   as an unrecognized subcommand).
2. Transfer only the created share-key file out of band (never the anchor
   or registry state of the owner device). Store it owner-only on the
   receiving device: the protected reader rejects a key file whose
   permissions are broader than owner-only, so a plain copy under default
   inherited ACLs fails enrollment with `SECURITY_INTEGRITY_FAILURE`
   ("protected file permissions are broader than owner-only") until the
   recipient restricts the file to their own account (for example
   `icacls <share-key-file> /inheritance:r /grant:r <you>:(F)` on Windows
   or `chmod 600 <share-key-file>` on POSIX).
3. On the recipient device, register the existing database with that key file:
   `trvaru db profile add <profile-id> --config-dir <recipient-config-dir> --datastore mongodb --database <name> --database-collection <name> --vault-collection <name> --key-file <transferred-share-key-file>`
   `db profile add` has no stdin flags: in a terminal it prompts for the
   key-file passphrase (and the MongoDB URI for MongoDB profiles); piped
   stdin is read as protected frames in order: share-key passphrase, then
   the MongoDB URI last.
   Omit the MongoDB routing flags for a file-backed database and pass
   `--data-file <path>` instead (one passphrase frame). Registration does
   not switch the current profile unless none is set; use
   `db profile use <id>` to switch. The recipient unlocks with the
   share-key passphrase, not the owner passphrase.

Example of the write/read proof after enrollment:

- Owner writes: `trvaru add owner-note --profile <owner-profile> --config-dir <owner-config-dir> --passphrase-stdin --value-stdin` with frames `owner-passphrase`, `owner-value` (plus `mongodb-uri` between them for MongoDB).
- Recipient reads: `trvaru get owner-note --profile <profile-id> --config-dir <recipient-config-dir> --passphrase-stdin --database-url-stdin --reveal` with frames `share-passphrase`, `mongodb-uri`.
- Recipient writes: `trvaru add peer-note --profile <profile-id> --config-dir <recipient-config-dir> --passphrase-stdin --value-stdin --database-url-stdin` with frames `share-passphrase`, `mongodb-uri`, `peer-value` (credential commands read passphrase, then MongoDB URI, then command frames such as the value).
- Owner reads: `trvaru get peer-note --profile <owner-profile> --config-dir <owner-config-dir> --passphrase-stdin --reveal` with frames `owner-passphrase` (plus `mongodb-uri` for MongoDB).

A copied share key is **whole-database authority**: full access to the
entire encrypted database snapshot, not a separately revocable per-user
seat and not per-vault or per-credential sharing. There is no per-recipient
credential to disable once the key file has been copied; removing one
holder requires authority rotation at database scale (owner-key/recovery
rotation), not deleting a seat.

## Protected stdin-frame order

Frames are strict UTF-8 lines (CRLF normalized, at most 1 MiB each, at most 5 total):

1. `--passphrase-stdin` — vault passphrase.
2. `--database-url-stdin` — MongoDB connection URI.
3. Command stdin flags in spec declaration order (`--value-stdin`, `--values-stdin`, `--definition-stdin`).

Non-interactive invocations without `--passphrase-stdin` fail with a usage error; secrets are never accepted as argv. A single leading UTF-8 byte-order mark on the stdin stream is ignored because Windows PowerShell 5.1 can prepend one when piping to native commands.
