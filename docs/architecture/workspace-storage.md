# Portable workspace storage architecture

## Status

Design record for portable workspace storage. The engine module
`src/modules/workspace/` implements the manifest, portable paths, canonical
layout, machine-local state, bounded key discovery, export/import archives,
relocation, migration, and the shared `WorkspaceService`. The CLI registers
`trvaru workspace ...` (listed in parent help) and
`trvaru vault export|import|verify` routes (hidden from help), the desktop Rust IPC surface registers twelve `workspace_*`
commands with a Workspace & Storage settings section in the React frontend, and
the TUI exposes three workspace palette actions. Integration tests cover the
workspace lifecycle, key classification and manifest versioning, migration
idempotency, and cross-workspace vault transfer.

This is not a claim that the feature is complete or verified: TUI flows,
desktop onboarding, vault transfer outside the CLI, cross-platform evidence,
packaged desktop evidence, and independent review remain incomplete.

## Terminology

A **portable workspace** (also "storage workspace") is a directory chosen by
the user that owns persistent Trvaru data. The word "workspace" already has two
other meanings in this repository:

| Term | Meaning | Relationship |
| --- | --- | --- |
| Portable workspace | User-chosen root for persistent vault data | This document |
| Cargo workspace | Multi-crate Rust layout | Prohibited; the repository is one package ([module boundaries](module-boundaries.md)) |
| Projects workspace | Product project/environment records and run configuration | A feature stored *inside* the vault, unrelated to storage roots ([project workspace execution](project-workspace-execution.md)) |

Interface copy uses "workspace" only where context is unambiguous;
documentation says "portable workspace" or "storage workspace" when confusion
is possible.

## Storage ownership

Every artifact belongs to exactly one ownership category.

| Category | Location | Authoritative for | Secret content | Consequence of loss |
| --- | --- | --- | --- | --- |
| A. Workspace directory | User-chosen directory | Encrypted database container, profile routing metadata, optional owner-key copy and its revision anchor, recovery metadata, audit, backups, exports | Ciphertext and protected key/recovery files only; never plaintext secrets | Persistent vault data is lost unless a backup or export exists |
| B. Owner key directory | User-controlled; may be `keys/owner.key` inside A, a separate directory, an external drive, or an existing secure provider | The owner key file and, when the key is external, its adjacent revision anchor | Yes: passphrase-protected key material | The database cannot be unlocked without another owner key, share key, or recovery kit |
| C. OS application data | Platform configuration directory | Active and recent workspace references, external key locations, appearance and window preferences, caches, the materialized runtime registry | No plaintext secrets; absolute paths and preferences only | Machine preferences and routing are lost; workspaces A and B are unaffected |

Ownership rules:

- A is authoritative. Its manifest and encrypted container define the
  workspace identity and contents.
- B is user-controlled and is not implicitly part of A. When the key is
  outside A, the manifest records `ownerKey.mode = "external"` and the absolute
  location exists only in category C.
- The owner-key revision anchor stays beside its key: inside A for a
  workspace-owned key, and machine-local beside an external key. External key
  anchors are never named by the portable manifest.
- C is derived, disposable state. Deleting it must not destroy a workspace;
  opening the workspace directory again rebuilds routing.
- One machine may know many workspaces (at most 64) but has exactly one active
  workspace at a time.
- Recovering on another machine requires A, B (or a share key or recovery
  path), and the passphrase.
- No category C file may be the only copy of a manifest, owner key, recovery
  kit, or database.

## Canonical layout (version 1)

```
<workspace>/
  manifest.json
  config/profiles.json
  keys/owner.key                      # optional; only when ownerKey.mode = workspace
  keys/owner.key.database-anchor      # optional; legacy anchor location
  storage/data.db
  storage/data.db.lock                # runtime lock, not workspace payload
  storage/data.db.transition.lock      # runtime lock, not workspace payload
  recovery/recovery-kit.json          # optional
  audit/
  backups/
  exports/
```

| Root-relative path | Purpose | Transferable |
| --- | --- | --- |
| `manifest.json` | Workspace identity, storage references, owner-key mode, directories | Yes |
| `config/profiles.json` | Non-secret datastore profile routing | Yes |
| `keys/owner.key` | Owner-key copy when the user keeps it with the workspace | No; excluded from both export modes |
| `keys/owner.key.database-anchor` | Authenticated revision anchor published beside the owner key | Yes; the anchor survives transfer even though the key does not |
| `storage/data.db` | Encrypted file-container database | Yes |
| `storage/data.db.lock` | Store mutation lock | No; runtime artifact |
| `storage/data.db.transition.lock` | Commit/anchor publication lock | No; runtime artifact |
| `recovery/recovery-kit.json` | Passphrase-protected recovery kit | Only in recovery-mode export |
| `audit/` | Audit/activity artifacts | Yes |
| `backups/` | Local backups, including pre-migration backups | No; excluded from export |
| `exports/` | Previously produced exports | No; excluded from export |

The revision anchor is the legacy `<owner-key-file>.database-anchor`. The
storage engine publishes rollback/fork metadata there, so the anchor is not
derived from the database file name. When the owner key is external, the anchor
is published beside that external key and is machine-local state.

`WorkspaceLayout` derives every workspace path from the root; no
machine-specific location is compiled into the layout. Directory creation is
owner-only (0700) on POSIX, while Windows protection is enforced per protected
file by the filesystem adapter. Lock files are runtime artifacts and are never
treated as workspace data.

## Portable path model

Manifest paths, archive index paths, and archive entry names are untrusted. The
validator enforces:

| Rule | Limit or rejection |
| --- | --- |
| Separator | `/` only; `\` is rejected on every platform |
| Form | Relative; a leading `/` is rejected |
| Components | No empty, `.` or `..` component |
| Drive or stream marker | Any `:` in a component is rejected |
| Characters | NUL and all control characters are rejected |
| Component length | At most 255 bytes |
| Component count | At most 32 |
| Whole path length | At most 512 bytes |
| Machine-local absolute path | At most 4096 bytes (local state only) |

Lexical containment (`resolve_inside`) proves the joined path has no parent or
prefix component. It does not resolve links: callers inspect with
`symlink_metadata` and reject links before reading or writing. The validator
does not reject Windows reserved device names (`CON`, `NUL`, `AUX`, ...) or
components ending in a dot or space, and it is case-sensitive. Producers must
not emit those names, and import must treat them as unsafe on the destination
platform rather than relying on this lexical check alone.

## Workspace identity and binding

- `workspaceId` (for example `ws_01234567-89ab-4cde-8f01-23456789abcd`) is a
  routing and display identifier: 4 to 64 characters, beginning `ws_`, with
  ASCII alphanumerics, `-`, or `_` after the prefix. It is not a secret and not
  an authenticator.
- The encrypted container header carries the database identity and revision.
- The owner-key revision anchor metadata carries the database identity,
  revision, and vault heads. It is authenticated by an HMAC keyed from the
  database root, so its structure can be inspected before unlock but its
  authenticity is proven only after unlock.
- The armored owner-key header carries non-secret binding metadata: the
  database identity and the key slot.
- A key is accepted only when its header database identity equals the
  container identity. A manifest cannot redirect an open to another database
  because the key and container must agree.
- Structural container/anchor agreement is not authentication.

## Opening a workspace

1. Resolve the root to a lexical absolute path; reject empty paths and control
   characters.
2. Read `manifest.json` through the protected filesystem port with the 64 KiB
   bound; reject exposed permissions, links, directories, and special objects.
3. Parse and validate the manifest ([workspace manifest contract](../contracts/workspace-manifest.md)).
4. Resolve `profileRegistry` under the root, read it, and validate every
   referenced path with the portable rules.
5. Read and parse the encrypted container.
6. If the manifest declares `ownerKey.anchorFile`, resolve it under the root,
   parse the anchor, and compare database identity, revision, and the vault-head
   set with the container. A *missing* anchor is tolerated because key
   discovery reports the actionable failure; a present but malformed or
   mismatched anchor fails closed. For external owner keys no anchor is named,
   so this structural check does not run.
7. Reject a profile registry whose recorded database identity differs from the
   container.
8. Collect owner-key candidates in priority order.
9. Inspect each candidate without following links; only owner-only regular
   files within the key-file size bound are read.
10. Match the armored header database identity to the container identity.
11. Materialize the runtime registry from the workspace registry and the
    discovered key path.
12. If a passphrase is supplied, unlock through the existing key and database
    services. Never generate a new owner key for an existing workspace.
13. If activation is requested, record the workspace and key location in
    machine-local state.

Owner-key candidate priority:

| Priority | Source | Path | Notes |
| --- | --- | --- | --- |
| 1 | `explicit` | User-supplied path | Made absolute lexically |
| 2 | `workspace-manifest` | `ownerKey.path` | Only when mode is `workspace` |
| 3 | `local-registration` | `workspaces.json` `keyLocations[]` | Absolute machine-local paths |
| 4 | `workspace-keys-directory` | Top-level `*.key` files in `keys/` | At most 32 directory entries examined |

Candidates are de-duplicated case-insensitively by path text. The expected
database identity is always supplied by the container before a candidate can be
accepted; a structural match without an expected identity is not authorization
to unlock.

| Condition | Failure category | Operator action |
| --- | --- | --- |
| No manifest at the path | `not-found` | Choose another directory or create a workspace |
| Manifest malformed or non-canonical | `corrupted` | Restore from backup or export |
| Manifest version is newer | `unsupported-version` | Upgrade Trvaru |
| No candidate matches | `missing-owner-key` | Provide the key path or attach the drive |
| Candidate belongs to another database | `incorrect-owner-key` | Choose the correct key |
| Matching key cannot be unlocked yet | `locked-owner-key` | Unlock with the passphrase |
| Container and anchor disagree | `corrupted` | Restore from backup |
| Link or broad permissions | `unsafe` | Repair the object |
| Drive removed or unreadable | `inaccessible` | Reattach or repair access |

## Machine-local state and materialization

`workspaces.json`:

- Located at `<config dir>/workspaces.json`, beside the runtime
  `profiles.json`.
- A protected owner-only file, bounded at 256 KiB, written atomically while
  holding `<config dir>/workspaces.json.lock`.
- Contents: `version`, `activeWorkspaceId` (or null), and at most 64 entries
  with `workspaceId`, absolute `path`, `label`, `lastOpenedAt`, and at most 16
  absolute `keyLocations`.
- Deleting it is safe: reopening a workspace directory recreates the entry. It
  is not a workspace backup.

Materialization:

- Existing credential, key, vault, project, and desktop services read
  `<config dir>/profiles.json`, which contains absolute paths.
- Opening or switching a workspace writes a materialized `profiles.json`
  derived from the workspace registry and the discovered owner key.
- If a different registry already exists, it is preserved as
  `<config dir>/materialized-backups/profiles-<timestamp>.json` before
  replacement; `:` in the timestamp is replaced by `-`, and an existing backup
  at that name is not overwritten.
- The registry lock is held across inspect, backup, and replace.
- The materialized registry is derived machine state: it is never committed,
  exported, or treated as authoritative. The workspace copy at
  `config/profiles.json` is the portable source.

## Locking and concurrency

| Lock | Path | Held by | Protects |
| --- | --- | --- | --- |
| Workspace state lock | `<config>/workspaces.json.lock` | Machine-local registry writers | Read-modify-write of the workspace registry |
| Runtime registry lock | `<config>/profiles.json.lock` | Profile registry writers; workspace materialization | Registry replacement and backup |
| Store mutation lock | `<workspace>/storage/data.db.lock` | File-container store; export snapshot | Consistent container and anchor pair |
| Transition lock | `<workspace>/storage/data.db.transition.lock` | Storage mutation commit | Database commit and anchor publication |

Rules:

- Locks are cooperating-process locks over protected lock files. A busy lock
  yields `conflict`; the bounded wait documented by the storage engine is the
  only exception.
- No in-process singleton substitutes for a cross-process lock. CLI, TUI, and
  desktop processes may run concurrently against the same files.
- Readers use bounded retries to obtain a consistent container/anchor pair and
  never repeat bootstrap or anchor side effects.
- Long operations (export, relocation) hold the store lock where applicable and
  report busy instead of bypassing it.
- Stale-lock handling belongs to the storage engine: zero-length pre-metadata
  locks are adoptable, malformed non-empty locks remain busy, and dead-owner
  reconciliation is bounded.

## Relocation

`trvaru workspace move <destination>` relocates a workspace (default: the
active workspace) with `--source`, `--remove-source`, `--yes`, and `--json`.

1. Resolve source and destination; reject equal paths and paths that contain
   each other.
2. Require the destination to be vacant. Nothing is overwritten.
3. Require `--yes` together with `--remove-source` before the original may be
   deleted.
4. Inventory the source without following links and reject links or special
   objects.
5. Copy protected files into a staging directory `.trvaru-move-<random>` on the
   destination parent, checking each copied size.
6. Re-inventory the staging copy and require the same relative path set and the
   same total byte count as the source. Verification is inventory equality, not
   a per-file SHA-256 manifest.
7. Atomically rename staging to the destination.
8. Update the machine-local path for the workspace.
9. Remove the source directory only when both flags were supplied.

An interrupted move leaves the source intact and at most a staging directory.
A failure after the rename but during source removal reports the partial state
rather than claiming a clean move.

## Migration from an existing installation

`trvaru workspace migrate --path <workspace>` copies an existing installation
into a workspace without changing encryption, database identity, revisions, or
history. Options: `--from`, `--profile`, `--database-url-stdin`,
`--allow-insecure-transport`, `--recovery-file`, `--open`, `--json`.

1. Read the legacy protected profile registry (default: the platform
   configuration directory) and resolve exactly one profile.
2. Read the source container. The local file store is read directly. MongoDB
   profiles are read record-for-record through the per-operation URI supplied
   as a protected stdin frame; the URI is a zeroizing secret and is never
   persisted.
3. Reject a registry whose recorded database identity differs from the
   container.
4. Create the staging directory `.trvaru-migration-<name>` and a verified
   pre-migration backup inside the workspace at
   `backups/pre-migration-<timestamp>/` containing the database container, the
   profile registry, the owner key, and the owner-key anchor when present.
5. Persist `migration-state.json` (versioned, canonical, 64 KiB bound) in the
   backup directory, binding the migration to the source database identity and
   profile. A staged migration for a different source is rejected.
6. Copy or verify each artifact idempotently, including the owner key, the
   anchor, and an explicitly requested recovery kit.
7. Structurally verify the resulting workspace before updating machine-local
   references.
8. Keep the original installation. Migration never deletes source data.
9. Re-running against an already migrated workspace refreshes local references
   and reports `alreadyMigrated` instead of duplicating data.
10. `--open` activates the workspace after success.

## Security invariants

- Confidentiality and integrity of vault records come from the existing authenticated storage envelopes; the workspace adds no new cryptography.
- Manifests, archives, indexes, logs, temporary paths, and error messages contain no plaintext secrets.
- Workspace paths are untrusted input and are validated lexically before any filesystem operation.
- Links are never followed during discovery, export, import, relocation, or migration.
- Ambiguity fails closed: multiple matching keys, duplicate archive entries, or mismatched identity block the operation.
- The owner key is never regenerated for an existing workspace.
- Imports and migrations never overwrite an existing workspace.
- Passphrases travel only through protected stdin frames, masked prompts, or typed secret IPC fields, never argv or metadata.
- Machine-local state is disposable and never the sole copy of persistent data.

## Explicit non-claims

- No protection against privileged or same-user host compromise, keyloggers, memory inspection, screen or clipboard capture, or malicious authorized child processes.
- No claim that a portable workspace is a sandbox or that it protects plaintext while unlocked.
- No cross-platform verification of workspace behavior is recorded here; protected-file behavior differs between Windows DACLs and POSIX modes.
- No live MongoDB workspace evidence is recorded here.
- No packaged desktop, interactive TUI, or independent security review evidence is recorded here.
