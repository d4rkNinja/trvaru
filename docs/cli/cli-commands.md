# Implemented credential CLI surface

The routes below are wired to the shared credential, organization, and migration services. `item history list|show|restore` are wired to the authenticated history service (`restore` requires `--yes` or an interactive confirmation). Credential-area routes that remain deferred: `context *`, `service *`, `stats`, and the legacy-shaped `note add` adapter (see the notes section).

- `trvaru add <name>` / `credential create` — create from a built-in template. Non-interactive input: `--value-stdin` (single required value), `--values-stdin` (JSON `{ "<key>": <value> }`), or `--definition-stdin` (JSON definition). Interactive TTY gives a guided flow. `--overwrite` updates the primary value of an existing single-value-template credential.
- `trvaru get <name>` / `credential show <name>` — masked details; `--reveal` prints the primary secret field plaintext (explicit confirmation). JSON is redacted-only: combining `--json` with `--reveal` (or `--reveal-base64` on routes that expose it) fails with a machine-readable `USAGE_ERROR` before any content is printed; use text output for an explicit reveal. Credential-engine routing uses `--profile`, `--config-dir`/`--profile-config-dir`, and optionally `--vault`; the legacy direct overrides `--session`, `--data-file`, `--key-file`, `--database`, and `--collection` are hidden from help but still accepted by the parser long enough to fail closed with the profile-routing diagnostic. `--datastore` remains visible only for the accepted local `file`/`local` assertion; remote routing comes from the selected profile.
- `trvaru ls [query]` / `list` / `credential list` — list summaries (`--limit` 1–100, `--offset`, `--include-removed`, `--json`). Pages are explicit: JSON output carries `total`, `offset`, `limit`, `hasMore`, and `nextOffset` (null on the final page); human output ends with a continuation line naming the remaining count and the next `--offset` instead of truncating silently.
- `trvaru rm <name>` / `remove` / `credential remove` — soft-remove; `--yes` confirms non-interactively.
- `trvaru mv <old> <new>` / `credential rename` — rename.
- `trvaru edit <name>` / `credential edit` — `--description`, `--expires-at`, `--rotate-days`, `--values-stdin` patch (`{"key": value | {"action":"clear"}}`).
- `credential duplicate <name> <new-name> --authorized`.
- `credential field add|list|get|edit|remove` — field operations; `get --reveal|--copy`. `get --copy --json` emits the redacted receipt `{"copied":true}` (or a typed JSON failure, e.g. when no OS clipboard is available), never a text fallback.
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
- `note list` — `--credential`/`--folder`/`--tag`/`--pinned`/`--query`/`--include-archived`/`--limit`/`--cursor` filters; metadata only. JSON carries `items`, `total`, `offset`, `limit`, `vaultRevision`, and `nextCursor`; text prints the readable range and the continuation command. `nextCursor` is opaque and generation-bound to one stable full-set order (pinned first, `updated_at` descending, title, unique id). If another client mutates the vault before continuation, the CLI returns typed `STALE_CURSOR` (exit 19); automation must discard the partial list and restart from page one rather than patching or merely deduplicating rows.
- `note show <ref>` — masked metadata; `--reveal` prints content plaintext after the confirmation gate (sensitive notes always require confirmation).
- `note edit <ref>` — `--content-stdin`/`--content-stdin-base64` replacement, `--new-title`, `--format`, `--sensitivity` with `--confirm-downgrade`, `--folder`/`--clear-folder`, `--tag`/`--clear-tags`; attached notes reject folder/tag mutation.
- `note rename <ref> <new-title>`; `note pin|unpin <ref>`; `note remove <ref>` (`--confirm`).
- `note restore <ref> --confirm` (or interactive confirmation; `--credential <ref>` optionally scopes attached-note resolution) — restores an archived note using its current archived revision. Resolution considers archived rows only: a live note with the same title does not block a unique archived title restore, while multiple archived title matches remain `Ambiguous` and require the stable id. Restore bumps the revision and preserves snapshot history.
- `note history list|show|restore <ref>` — archived snapshots remain reachable beyond the first 100 archived list rows. History restore uses the resolved stable id after the same archived-only fallback; passing a live title resolves through the ordinary history path and can remain `Ambiguous` when a different archived note shares that title rather than silently choosing between notes.
- There is no `note copy` CLI route; clipboard copy exists on TUI and desktop only.
- Compatibility deviation: legacy `note list|add|show|remove <item> --context … --service …` shapes are not preserved. The legacy-shaped `note add` route parses but still delegates to the fail-closed `UNIMPLEMENTED` path — use `note create` instead. This is recorded in `docs/migration/command-compatibility.md`.

## Migration routes

- `migrate preview [--vault <id>] [--json]` — read-only combined inspection/dry-run of the legacy context/service → folder/tag mapping with the full conflict report.
- `migrate apply --backup-file <path> [--vault <id>] [--confirm] [--json]` — verified migration-scoped encrypted backup, explicit confirmation, atomic single-mutation apply, post-migration verification. CLI-only; see `docs/migration/organization-migration.md` for the backup-format and no-restore-workflow limitations.
- `db migrate --source-profile <id> --datastore <file|mongodb|postgresql|neon> [routing flags] --backup <path> --preview|--yes [--secrets-stdin] [--json]` — moves one profile's encrypted database to different storage; records are copied verbatim (same ids, revisions, envelopes) and the source is never modified or deleted. Destination routing flags: `--data-file` (file), `--database`/`--database-collection`/`--vault-collection` (mongodb), `--schema` (postgresql/neon). `--preview` authenticates the source and classifies the destination (`empty`/`identical`/`conflicting`) without writing; a run writes a verified encrypted backup to the create-only `--backup` path, imports atomically, re-verifies the destination, and switches only that profile's routing. `--secrets-stdin` frames: passphrase, then source URL (remote source), then destination URL (remote destination). See `docs/cli/remote-storage.md`.

## Sharing a database with another device/person

Enroll a second client on the same encrypted database with these routes:

1. On the owner device, initialize the owner's profile if this is a new
   database. For a file-backed database, use four frames: owner passphrase,
   confirmation, recovery passphrase, recovery confirmation.

   ```sh
   trvaru db profile add <owner-profile> --config-dir <owner-config-dir> --datastore file --data-file <owner-data-file> --key-file <owner-key-file> --recovery-file <owner-recovery-file> --initialize
   # stdin: owner-passphrase, owner-passphrase-confirmation, recovery-passphrase, recovery-passphrase-confirmation
   ```

   For a MongoDB-backed database, add the routing values and put the MongoDB
   URI last (five frames total). For an already initialized owner profile,
   omit this `db profile add --initialize` step.

   ```sh
   trvaru db profile add <owner-profile> --config-dir <owner-config-dir> --datastore mongodb --database <name> --database-collection <name> --vault-collection <name> --key-file <owner-key-file> --recovery-file <owner-recovery-file> --initialize
   # stdin: owner-passphrase, owner-passphrase-confirmation, recovery-passphrase, recovery-passphrase-confirmation, mongodb-uri
   ```

   Then create a whole-database share key. For a file profile, supply only
   the three passphrase frames:

   ```sh
   trvaru db key create --config-dir <owner-config-dir> --profile <owner-profile> --output-key-file <share-key-file> --passphrase-stdin
   # stdin: owner-passphrase, share-key-passphrase, share-key-passphrase-confirmation
   ```

   For a MongoDB profile, include `--database-url-stdin` and append the URI
   as the fourth frame:

   ```sh
   trvaru db key create --config-dir <owner-config-dir> --profile <owner-profile> --output-key-file <share-key-file> --passphrase-stdin --database-url-stdin
   # stdin: owner-passphrase, share-key-passphrase, share-key-passphrase-confirmation, mongodb-uri
   ```

   This replaces the old onboarding wording that named `db key share`;
   `trvaru db key share` is not a public route (it exits 2 as an
   unrecognized subcommand).
2. Transfer only the created share-key file out of band (never the anchor
   or registry state of the owner device). Store it owner-only on the
   receiving device: the protected reader rejects a key file whose
   permissions are broader than owner-only, so a plain copy under default
   inherited ACLs fails enrollment with `SECURITY_INTEGRITY_FAILURE`
   ("protected file permissions are broader than owner-only") until the
   recipient restricts the file to their own account (for example
   `icacls <share-key-file> /inheritance:r /grant:r <you>:(F)` on Windows
   or `chmod 600 <share-key-file>` on POSIX).
3. On the recipient device, register the existing database with that key
   file. `db profile add` has no stdin flags: in a terminal it prompts for
   the key-file passphrase (and MongoDB URI for MongoDB profiles); with
   piped stdin it reads protected frames in the same order. Registration
   does not switch the current profile unless none is set; use
   `db profile use <id>` to switch. The recipient unlocks with the
   share-key passphrase, not the owner passphrase.

   For a file-backed database, pass `--data-file <path>` and one frame:

   ```sh
   trvaru db profile add <profile-id> --config-dir <recipient-config-dir> --datastore file --data-file <path> --key-file <transferred-share-key-file>
   # stdin: share-key-passphrase
   ```

   For a MongoDB-backed database, pass the MongoDB routing values and two
   frames (share-key passphrase, then MongoDB URI):

   ```sh
   trvaru db profile add <profile-id> --config-dir <recipient-config-dir> --datastore mongodb --database <name> --database-collection <name> --vault-collection <name> --key-file <transferred-share-key-file>
   # stdin: share-key-passphrase, mongodb-uri
   ```

### File-backed write/read proof

```sh
# Owner writes; stdin: owner-passphrase, owner-value.
trvaru add owner-note --profile <owner-profile> --config-dir <owner-config-dir> --passphrase-stdin --value-stdin

# Recipient reads; stdin: share-key-passphrase.
trvaru get owner-note --profile <profile-id> --config-dir <recipient-config-dir> --passphrase-stdin --reveal

# Recipient writes; stdin: share-key-passphrase, peer-value.
trvaru add peer-note --profile <profile-id> --config-dir <recipient-config-dir> --passphrase-stdin --value-stdin

# Owner reads; stdin: owner-passphrase.
trvaru get peer-note --profile <owner-profile> --config-dir <owner-config-dir> --passphrase-stdin --reveal
```

### Remote-storage write/read proof

The same profile flows work for every remote provider: substitute
`--datastore postgresql --schema <name>` or `--datastore neon --schema
<name>` wherever `--datastore mongodb --database <name>
--database-collection <name> --vault-collection <name>` appears (Neon needs
no routing flag beyond `--schema` and always uses TLS). The connection-URL
flag is required even for a profile created with `db profile add`:

The URI flag is required even for a profile created with `db profile add`:
profile registration does not persist the connection URL. Each command reads
it from protected stdin. `--allow-insecure-transport` is needed only when the
URL is non-local plaintext (never valid for Neon); it is not needed for the
local `127.0.0.1` examples.

```sh
# Owner writes; stdin: owner-passphrase, mongodb-uri, owner-value.
trvaru add owner-note --profile <owner-profile> --config-dir <owner-config-dir> --passphrase-stdin --database-url-stdin --value-stdin

# Recipient reads; stdin: share-key-passphrase, mongodb-uri.
trvaru get owner-note --profile <profile-id> --config-dir <recipient-config-dir> --passphrase-stdin --database-url-stdin --reveal

# Recipient writes; stdin: share-key-passphrase, mongodb-uri, peer-value.
trvaru add peer-note --profile <profile-id> --config-dir <recipient-config-dir> --passphrase-stdin --database-url-stdin --value-stdin

# Owner reads; stdin: owner-passphrase, mongodb-uri.
trvaru get peer-note --profile <owner-profile> --config-dir <owner-config-dir> --passphrase-stdin --database-url-stdin --reveal
```

A copied share key is **whole-database authority**: full access to the
entire encrypted database snapshot, not a separately revocable per-user
seat and not per-vault or per-credential sharing. There is no per-recipient
credential to disable once the key file has been copied; removing one
holder requires authority rotation at database scale (owner-key/recovery
rotation), not deleting a seat.

## Protected stdin-frame order

Frames are strict UTF-8 lines (CRLF normalized, at most 1 MiB each, at most 5 total):

1. `--passphrase-stdin` — vault passphrase.
2. `--database-url-stdin` — remote connection URL (MongoDB, PostgreSQL, or Neon).
3. Command stdin flags in spec declaration order (`--value-stdin`, `--values-stdin`, `--definition-stdin`).

Non-interactive invocations without `--passphrase-stdin` fail with a usage error; secrets are never accepted as argv. A single leading UTF-8 byte-order mark on the stdin stream is ignored because Windows PowerShell 5.1 can prepend one when piping to native commands.
