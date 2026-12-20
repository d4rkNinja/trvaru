# Workspace export archive and vault transfer contract

## Status and scope

Implemented in the Rust engine and CLI for the documented subset. Workspace
transfer is a ZIP archive with a canonical JSON index
(`src/modules/workspace/archive.rs`, `src/modules/workspace/service.rs`). Vault
transfer is a separate passphrase-sealed JSON package
(`src/modules/vault/transfer.rs`, `src/modules/vault/service.rs`). Vault
transfer is exposed only on the CLI; TUI and desktop UI exposure is planned.
This document records engine contracts, not full interface parity or
cross-platform verification. Manifest and path rules are defined in the
[workspace manifest contract](workspace-manifest.md); storage ownership is
described in [portable workspace storage](../architecture/workspace-storage.md).

## Workspace archive container

- Standard single-volume ZIP.
- The first entry is the index `trvaru-export.json`.
- Entry names are UTF-8 portable relative paths.
- The writer uses Deflate compression and Unix permissions `0600`.
- The reader accepts `Stored` and `Deflated` entries only.
- Directory entries and symbolic-link entries (detected from the Unix mode)
  are rejected.
- Duplicate entry names are rejected by exact text comparison.
- The index is plaintext metadata: neither confidential nor authenticated.

| Bound | Constant | Value |
| --- | --- | --- |
| Payload entries | `EXPORT_MAX_ENTRIES` | 50,000 (plus the index) |
| Index size | `EXPORT_MAX_INDEX_BYTES` | 8 MiB |
| One file | `EXPORT_MAX_FILE_BYTES` | 128 MiB |
| Total uncompressed | `EXPORT_MAX_TOTAL_BYTES` | 512 MiB |
| Whole archive | `EXPORT_MAX_ARCHIVE_BYTES` | 256 MiB |

## Index schema

Top-level object with exactly these keys:

| Field | Type | Required | Constraint |
| --- | --- | --- | --- |
| `format` | string | Yes | Exactly `trvaru-export` |
| `version` | integer | Yes | Exactly `1` |
| `scope` | string | Yes | `workspace` |
| `mode` | string | Yes | `encrypted` or `recovery` |
| `workspaceId` | string | Yes | The manifest `workspaceId`; routing label only |
| `createdAt` | string | Yes | Canonical timestamp |
| `files` | array | Yes | One entry for every archive entry except the index |

`files[]` entries have exactly three members:

| Field | Type | Required | Constraint |
| --- | --- | --- | --- |
| `path` | string | Yes | Portable relative path, unique within the array, not the index name |
| `size` | integer | Yes | Decoded byte length, at most 128 MiB |
| `sha256` | string | Yes | Lowercase hexadecimal SHA-256, exactly 64 characters |

Index rules:

- The index is canonical JSON plus exactly one LF, and is validated before any
  extraction.
- Unknown fields, duplicate `path` values, missing fields, wrong JSON types, an
  index listing itself, and a total size above the bound are rejected.
- Every index entry must have a matching archive entry and every archive entry
  other than the index must be listed. An unlisted entry is rejected.
- The writer emits one entry per index file in index order.

## Export modes

| Mode | Default | Included | Excluded |
| --- | --- | --- | --- |
| `encrypted` | Yes | Encrypted database container, owner-key anchor, manifest, profile routing registry, audit artifacts | Private owner keys, recovery kits |
| `recovery` | No | The encrypted-mode content plus the passphrase-protected recovery kit(s) referenced by the manifest | Private owner keys; any unprotected recovery material |

Both modes carry only ciphertext and protected files. An owner key is never
included in either mode.

## Included and excluded content

The export walks the whole workspace without following links and applies these
rules:

| Rule | Result |
| --- | --- |
| The manifest `backups` or `exports` directory (case-insensitive prefix) | Excluded |
| Anything under `keys/` that does not end in `.database-anchor` | Excluded (owner key and other private key material) |
| Recovery kit paths in `encrypted` mode | Excluded |
| Extension `zip`, `lock`, or `tmp` | Excluded |
| Base name beginning `.trvaru-` | Excluded |
| Links or special objects anywhere | Export aborts as `unsafe` |
| Everything else | Included: manifest, portable registry, database, owner-key anchor, audit, and recovery kits in recovery mode |

The owner-key anchor is authenticated workspace state and is exported even
though the owner key is not, because rollback/fork detection must survive
transfer. When the owner key is external, its anchor lives beside it outside
the workspace and is not part of the archive.

## Integrity model

- ZIP provides no confidentiality or authenticity. The database records remain
  protected by the existing authenticated storage envelopes.
- Per-file SHA-256 and size detect accidental corruption and naive tampering
  before activation. They are not a signature: an attacker who rewrites the
  archive can rewrite the index hashes too. Authenticity comes from opening the
  imported database with the owner key or recovery path.
- The index is untrusted input and is validated as strictly as the manifest.
- No plaintext secret may appear in the index, entry names, staging paths, logs,
  or error messages.

## Import rules

`decode_archive` performs all of the following in memory before any filesystem
write:

1. Enforce the archive size bound and the entry-count bound.
2. Reject duplicate entry names, directory entries, symbolic-link entries, and
   unsupported compression methods.
3. Validate every entry name as a portable relative path.
4. Enforce per-entry and cumulative declared size bounds.
5. Decompress with a hard cap; the actual length must equal the ZIP header size.
6. Parse and validate the index.
7. Require the index file set to equal the set of non-index entries exactly.
8. Verify each entry's size and SHA-256 against the index.

The service then:

1. Requires the destination to be vacant. An existing destination is a
   `conflict` and nothing is overwritten.
2. Creates a staging directory `.trvaru-import-<random>` on the destination
   parent.
3. Writes every indexed file create-new through the protected filesystem port,
   resolving each path inside staging.
4. Requires the staged manifest `workspaceId` to equal the index `workspaceId`.
5. Requires the staged profile registry to parse.
6. Requires the registry, data file, and declared anchor to exist as protected
   files.
7. Parses the container and, when an anchor is declared, checks it structurally
   against the container.
8. Atomically renames staging to the destination.
9. With `--open`, resolves the owner key and activates the workspace; a
   missing, incorrect, or locked key does not fail the import. Without
   `--open`, a supplied `--key` is not consulted, registered, or selected:
   the receipt reports `keySupplied` and a `keyNote` naming
   `workspace locate-key` as the registration step.
10. On any failure, removes only staging. The destination is never partially
    populated.

## Snapshot and locking

- Export holds `<workspace>/storage/data.db.lock`, the same lock used by the
  file-container store, for the duration of the snapshot read.
- A busy lock yields `conflict`; export never bypasses it.
- Export does not mutate the workspace. The archive is written to the
  `exports` directory or another user-chosen destination.
- Import reads an immutable archive. After the atomic rename, optional open and
  activation use the normal workspace and registry locks.

## Vault transfer package

Vault transfer is a different format from the workspace ZIP: a single protected
JSON document carrying one vault.

### Outer sealed envelope

Canonical JSON plus exactly one LF, at most 16 MiB. The envelope is sealed with
XChaCha20-Poly1305 under a 32-byte key derived from the transfer passphrase with
Argon2id at 65,536 KiB, 3 passes, and 4 lanes. The additional authenticated data
is canonical JSON of `{domain: "trvaru/vault-transfer/v1", format, version,
derivation, nonce}`.

| Field | Type | Constraint |
| --- | --- | --- |
| `format` | string | Exactly `trvaru-vault-transfer` |
| `version` | integer | Exactly `1` |
| `derivation` | object | `{algorithm:"argon2id", version:1, salt (base64url, 16 bytes), memoryKiB, passes, parallelism, outputLength:32}` |
| `nonce` | string | Canonical unpadded base64url, 24 bytes |
| `ciphertext` | string | Canonical unpadded base64url, bounded |
| `authenticationTag` | string | Canonical unpadded base64url, 16 bytes |

The reader rejects non-canonical bytes, extra or missing fields, an unsupported
format or version, unsupported Argon2id parameters, malformed base64url, and
wrong lengths before deriving a key.

### Inner vault package

The sealed plaintext is a canonical JSON document (no trailing newline) with
exactly these fields:

| Field | Type | Constraint |
| --- | --- | --- |
| `format` | string | Exactly `trvaru-vault-package` |
| `version` | integer | Exactly `1` |
| `vaultId` | string | Valid opaque vault identifier |
| `label` | string | Valid vault name |
| `createdAt` | string | Canonical timestamp |
| `exportedAt` | string | Canonical timestamp |
| `payload` | object | Structured vault payload; its embedded vault identity must equal `vaultId` |

### Behavior and interfaces

- `trvaru vault export <vault>`: the source profile must be unlocked. It
  verifies the catalog binding, opens the vault, serializes the structured
  payload, builds the package, seals it with the transfer passphrase, and writes
  it through the protected filesystem port. The default name is
  `trvaru-vault-<sanitized-vault>-<YYYY-MM-DD>.json`; `--overwrite` is required
  to replace an existing archive.
- `trvaru vault verify <archive>`: reads, unseals, and summarizes the package
  (vault identity, label, creation time, item/folder/tag/note counts) without
  touching stored vaults.
- `trvaru vault import <archive>`: requires an unlocked destination database.
  It unseals the package, appends a catalog entry preserving the vault
  identifier, label, and creation time, re-encrypts the catalog, generates a new
  vault root sealed under the destination database root, creates the vault
  transactionally at the expected revision, and publishes the anchor. The
  preserved payload is unchanged.
- Importing the same package twice conflicts on the preserved vault identity.
  A different vault with the same label is reported separately as a duplicate
  name.
- The package is portable across workspaces owned by the same or a different
  installation because only the payload and identity travel, not the source
  vault root.
- `--name` overrides the label and `--select` selects the imported vault after
  verification.
- Vault transfer is not exposed in the TUI or the desktop UI; the CLI is the
  implemented interface.

## Versioning

- Workspace index `version` 1 is the only supported version; newer versions are
  `unsupported-version` and nothing is extracted.
- Vault transfer envelope and package versions are both 1; an unknown version is
  rejected as malformed.
- Unknown fields are rejected in every schema. Additive changes require a
  version bump.
- There is no downgrade path; an older build refuses a newer artifact rather
  than guessing.

## Error taxonomy

Archive and transfer failures reuse the workspace vocabulary (`validation`,
`not-found`, `corrupted`, `unsupported-version`, `inaccessible`, `conflict`,
`unsafe`, `authentication`, `storage`, `unsupported`, `internal`) from the
[manifest contract](workspace-manifest.md).

| Condition | Category |
| --- | --- |
| Malformed or non-canonical index | `corrupted` |
| Unsupported index version | `unsupported-version` |
| Path traversal, link entry, duplicate name | `unsafe` or `corrupted` |
| Bound exceeded (count, size, archive) | `corrupted` or `validation` |
| Hash or size mismatch | `corrupted` |
| Destination already exists | `conflict` |
| Cannot stage or rename | `storage` or `inaccessible` |
| Wrong transfer passphrase or tampered package | `authentication` |
| Duplicate vault identity on import | `conflict` |
| Duplicate vault label on import | Duplicate-name error |

## Residual risks

- Entry-name validation is case-sensitive. A case-insensitive destination
  volume can still collide entries that differ only by case; extraction relies
  on create-new writes failing rather than a case-folded pre-check.
- The portable path validator does not reject Windows reserved device names or
  trailing dots/spaces; the protected filesystem adapter is the remaining line
  of defense.
- ZIP-level entry encryption is not explicitly rejected by the decoder; the
  writer never produces it.
- The index is unauthenticated by design.
- No cross-platform archive or transfer evidence is recorded.

## Test obligations

- Workspace round trip: export, import into a vacant directory, open with the
  same key.
- Encrypted mode excludes owner keys and recovery kits; recovery mode includes
  only a protected kit; the owner-key anchor is present in both.
- Hostile archive matrix: absolute path, `..`, backslash, drive prefix, symlink
  entry, duplicate entry, unlisted entry, missing listed entry, oversized entry,
  bad hash, bad size, nested index.
- Import refuses a non-vacant destination and leaves it untouched.
- Interrupted import never promotes staging.
- Export during concurrent writes either observes one consistent revision or
  reports `conflict`.
- Vault transfer: export, verify, import into another workspace, and preserve
  identity; repeated import conflicts; wrong passphrase fails; no plaintext
  canary appears in the sealed package.
