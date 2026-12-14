# Workspace manifest and machine-local state contract

## Scope and authority

This contract defines the two persisted JSON documents of the portable
workspace feature:

- `manifest.json` inside a workspace: portable, authoritative, secret-free.
- `workspaces.json` inside the platform configuration directory: machine-local
  routing only, disposable and rebuildable.

The implementing module is `src/modules/workspace/` (`manifest.rs`,
`local.rs`, `paths.rs`). Canonical JSON is produced by
`src/shared/serialization/mod.rs`; timestamps use the 24-character form from
`src/shared/time/mod.rs`. The surrounding architecture is described in
[portable workspace storage](../architecture/workspace-storage.md).

## Encoding and canonical form

Both documents use **canonical JSON**:

- UTF-8 without a byte-order mark.
- Compact output: no insignificant whitespace, no comments, no trailing commas.
- Object members sorted lexicographically by key, recursively; array order is
  preserved and semantically meaningful.
- Strings use only JSON-mandatory escapes; non-ASCII characters are emitted as
  UTF-8 rather than `\u` escapes.
- Exactly one trailing LF (`\n`) after the JSON document. No other leading or
  trailing bytes.

Timestamps are exactly 24 ASCII characters shaped
`YYYY-MM-DDTHH:MM:SS.sssZ` (millisecond precision, UTC). Readers validate the
shape only; producers must emit real UTC instants.

Readers parse the document, re-serialize it canonically, and require byte
equality with the input (after stripping the single trailing LF). A document
that is valid JSON but not canonical is rejected, not normalized.

## `manifest.json` schema

Size bound: 1 to 65,536 bytes. Top-level object with exactly these 11 keys; a
missing or unknown key is rejected.

| Field | Type | Required | Constraint |
| --- | --- | --- | --- |
| `format` | string | Yes | Exactly `trvaru-workspace` |
| `version` | integer | Yes | Exactly `1` for this contract |
| `workspaceId` | string | Yes | Begins `ws_`, total length 4-64, remainder ASCII alphanumeric, `-`, or `_` |
| `label` | string | Yes | 1-128 Unicode scalar values, no control characters, no leading or trailing whitespace |
| `createdAt` | string | Yes | Canonical timestamp |
| `updatedAt` | string | Yes | Canonical timestamp |
| `profileRegistry` | string | Yes | Portable relative path; version 1 producers write `config/profiles.json` |
| `storage` | object | Yes | Exactly one member, `dataFile` |
| `storage.dataFile` | string | Yes | Portable relative path; version 1 producers write `storage/data.db` |
| `ownerKey` | object | Yes | One of two shapes, discriminated by `mode` |
| `ownerKey.mode` | string | Yes | `workspace` or `external` |
| `ownerKey.path` | string | Yes when mode is `workspace` | Portable relative path to the owner key. Forbidden when mode is `external` |
| `ownerKey.anchorFile` | string | No | Portable relative path to the owner-key revision anchor. Allowed only when mode is `workspace`; absent is allowed |
| `recoveryKits` | array of strings | Yes | 0-16 entries; each a portable relative path; may be empty |
| `directories` | object | Yes | Exactly `audit`, `backups`, `exports` |
| `directories.audit` | string | Yes | Portable relative path |
| `directories.backups` | string | Yes | Portable relative path |
| `directories.exports` | string | Yes | Portable relative path |

The manifest contains no secrets and no machine-specific values: no absolute
paths, drive letters, usernames, host names, or OS names. `workspaceId` is a
routing label, not an authenticator.

## Owner-key and anchor rules

- `ownerKey.mode = "workspace"` describes a key copy inside the workspace. The
  object has `path` and may have `anchorFile`; it has no other members.
- `ownerKey.mode = "external"` describes a key outside the workspace. The
  object has exactly `mode`. It carries no portable path and no anchor, because
  external locations are machine-local.
- The revision anchor is the legacy `<owner-key-file>.database-anchor`
  published by the storage engine beside the owner key. It is declared in the
  manifest only when the key is in the workspace.
- An absent anchor is allowed. Opening tolerates a missing anchor but fails
  closed on a present anchor that is malformed or inconsistent with the
  container.
- For an external owner key, the anchor beside that key is machine-local state
  and is never named by the manifest or included in an export.

## Manifest validation stages

Validation is ordered so that a future format is reported as unsupported rather
than corrupted.

| Stage | Check | Failure category |
| --- | --- | --- |
| 1 | Non-empty and at most 65,536 bytes | `corrupted` |
| 2 | Valid UTF-8 | `corrupted` |
| 3 | Ends with exactly one LF and no second trailing LF | `corrupted` |
| 4 | Parses as JSON | `corrupted` |
| 5 | Re-serializes to the exact input bytes | `corrupted` |
| 6 | Top-level object with exactly the 11 known keys | `corrupted` |
| 7 | `format` equals `trvaru-workspace` | `corrupted` |
| 8 | `version` equals `1` | `unsupported-version` |
| 9 | Nested shapes: `storage` exactly one key, `directories` three keys, `ownerKey` discriminator and exact key count, `recoveryKits` array of strings | `corrupted` |
| 10 | Required string fields exist and have the right JSON type | `corrupted` |
| 11 | Semantic rules: `workspaceId`, `label`, timestamps, portable paths, kit count, owner-key path and anchor rules | `validation` or `unsafe` |

Portable-path failures surface as the `unsafe` category; field-semantic
failures (identifier, label, timestamp, kit count) surface as `validation`.

## Canonical manifest example

The following is one canonical line plus LF; it is wrapped here only for
display.

```
{"createdAt":"2026-12-14T10:00:00.000Z","directories":{"audit":"audit","backups":"backups","exports":"exports"},"format":"trvaru-workspace","label":"Personal","ownerKey":{"anchorFile":"keys/owner.key.database-anchor","mode":"workspace","path":"keys/owner.key"},"profileRegistry":"config/profiles.json","recoveryKits":["recovery/recovery-kit.json"],"storage":{"dataFile":"storage/data.db"},"updatedAt":"2026-12-14T10:00:00.000Z","version":1,"workspaceId":"ws_01234567-89ab-4cde-8f01-23456789abcd"}
```

An external owner key has the shape `"ownerKey":{"mode":"external"}` with no
`path` or `anchorFile` member. A workspace-owned key may omit `anchorFile`, in
which case the anchor is not declared even if a file happens to exist beside
the key.

## `workspaces.json` schema

Size bound: 1 to 262,144 bytes. Located beside `profiles.json` in the platform
configuration directory and written as a protected owner-only file.

| Field | Type | Required | Constraint |
| --- | --- | --- | --- |
| `version` | integer | Yes | Exactly `1` |
| `activeWorkspaceId` | string or null | Yes | Null, or the `workspaceId` of one listed entry |
| `workspaces` | array | Yes | 0-64 entries, unique `workspaceId` values |
| `workspaces[].workspaceId` | string | Yes | Begins `ws_`; unique within the array |
| `workspaces[].path` | string | Yes | Absolute platform path, 1-4096 bytes, no control characters |
| `workspaces[].label` | string | Yes | 1-128 Unicode scalar values, no control characters |
| `workspaces[].lastOpenedAt` | string | Yes | Canonical timestamp |
| `workspaces[].keyLocations` | array of strings | Yes | 0-16 unique absolute paths, each 1-4096 bytes, no control characters |

Writer rules: entries are sorted by `workspaceId`; `keyLocations` preserve
first-seen order, are de-duplicated by exact text, and are truncated to 16.
Unlike the manifest, the local label rule does not reject surrounding
whitespace.

## Canonical local-state example (Windows host)

```
{"activeWorkspaceId":"ws_01234567-89ab-4cde-8f01-23456789abcd","version":1,"workspaces":[{"keyLocations":["D:\\Keys\\trvaru-owner.key"],"label":"Personal","lastOpenedAt":"2026-12-14T10:05:00.000Z","path":"D:\\Trvaru\\Personal","workspaceId":"ws_01234567-89ab-4cde-8f01-23456789abcd"}]}
```

Local-state paths are platform-absolute and therefore machine-specific by
design; this document is never portable and never exported.

## Local-state validation

| Stage | Check | Failure category |
| --- | --- | --- |
| 1 | Non-empty and at most 262,144 bytes | `inaccessible` |
| 2 | Valid UTF-8, one trailing LF, JSON, canonical bytes | `inaccessible` |
| 3 | Top-level object with exactly `version`, `activeWorkspaceId`, `workspaces` | `inaccessible` |
| 4 | `version` equals `1` | `unsupported-version` |
| 5 | `activeWorkspaceId` is null or a string | `inaccessible` |
| 6 | Each entry has exactly five keys with valid values and unique identifiers | `inaccessible` |
| 7 | At most 64 workspaces and 16 key locations per workspace | `inaccessible` |
| 8 | An active identifier is registered | `inaccessible` |

The local registry uses `inaccessible` rather than `corrupted` because it is
disposable: the workspace directory remains authoritative and the registry can
be rebuilt by reopening it. The current reader reports the error instead of
silently deleting a malformed registry.

## Versioning and compatibility

- `manifest.json` `version` is the workspace storage format version. Version 1 is the only supported version. A newer version is reported as `unsupported-version`, and the directory is never modified.
- Any shape change (new, removed, or renamed field, changed meaning, or changed bound) requires a version bump. Unknown fields are rejected even inside version 1, so additive changes are not silently tolerated.
- Older readers must never rewrite a newer manifest. Upgrading Trvaru is the only forward path; no downgrade migration is specified.
- `workspaces.json` is versioned independently. Because it is machine-local, a future version may be rebuilt from workspace directories; the current implementation reports `unsupported-version` rather than discarding it.
- Manifest canonical bytes are a compatibility surface: a producer change to key order, escaping, or whitespace is a format change.

## Error taxonomy

Workspace failures use one stable kebab-case vocabulary across interfaces:

| Category | Meaning |
| --- | --- |
| `validation` | Request shape or user input failed validation |
| `not-found` | A referenced workspace object does not exist |
| `missing-owner-key` | No owner key is discoverable |
| `incorrect-owner-key` | A key exists but belongs to another workspace |
| `locked-owner-key` | The key needs its passphrase or is otherwise locked |
| `corrupted` | Workspace or record integrity failed |
| `unsupported-version` | The format is newer than this build |
| `inaccessible` | The workspace exists but cannot be read safely now |
| `conflict` | Another workspace or process holds an exclusive operation |
| `unsafe` | A path, archive entry, or filesystem object is unsafe |
| `authentication` | Authenticated decryption failed |
| `storage` | A storage backend operation failed |
| `unsupported` | The operation does not apply to this workspace shape |
| `internal` | Unexpected internal failure |

Messages are operator-safe and never contain passphrases, key material,
decrypted payloads, or archive contents. The CLI maps these categories onto the
stable error codes in `docs/contracts/error-codes.md`.

## Test obligations

- Canonical round trip for both documents.
- Rejection of non-canonical bytes, missing or extra trailing LF, unknown and missing keys, oversized input, and invalid UTF-8.
- Rejection of absolute paths, drive prefixes, backslashes, dot segments, over-long components, and over-long paths.
- Rejection of an external owner key carrying `path` or `anchorFile`, and of a workspace owner key without `path`.
- Acceptance of a workspace owner key without `anchorFile`.
- Rejection of duplicate workspace identifiers, an unregistered active workspace, and more than 64 workspaces.
- `unsupported-version` is distinct from `corrupted` for both documents.
- No test writes outside an isolated repository-local directory.
