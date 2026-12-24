# Credential security posture

## Authorization boundary

Every credential operation runs inside `CredentialService`'s invocation-scoped unlock. `unlock` re-reads the profile registry, opens the passphrase-protected owner key file, verifies the database owner slot, authenticates the vault catalog, and opens the vault payload — storing only `{profile_id, database_id, vault_id, database_root, vault_root, routing}` in a `Mutex` on the service instance. There is no global session, no OS-keychain claim, and no persisted session token.

Every subsequent operation re-reads and re-authenticates authoritative storage (`authenticated_payload`): the database and vault documents are re-loaded, catalog and payload digests re-verified, and the re-derived vault root is constant-time compared against the unlocked state before any plaintext projection is used.

## Encryption at rest

Credential fields are stored inside the vault payload, which is sealed under the per-vault root key (`vault_seal`/`vault_open`) whose wrap is bound to the database root. MongoDB remains zero-knowledge — store adapters are structurally unable to decrypt records. Secret values live only inside the encrypted payload; metadata projections (`CredentialSummary`, `CredentialField`/`FieldValueState`) carry no plaintext.

## Fail-closed behavior

- Ambiguous or malformed references, corrupt ciphertext, invalid revisions, cross-vault requests, and integrity failures produce typed `CredentialError`s — never partial data.
- File-store compare-and-write operations use expected-revision optimistic concurrency inside a cooperating-process `<data-file>.lock` OS lock held for the whole storage read/check/publish sequence (`flock` on Unix; a read/write-exclusive open with delete sharing on Windows, unlinked before close). Runtime mutations additionally hold `<data-file>.transition.lock` across the revisioned commit and anchor publication; an ambiguous update result locks the service state rather than risking a split write. Platforms without a supported lock implementation fail closed as unsafe/storage-class errors.
- Without a clipboard port, `copy_field` fails `Unsupported` rather than printing the secret.
- User-defined template persistence fails `UnsupportedTemplatePersistence`; nothing fabricates a success.

## Secret handling

- `SecretString`/`SecretBytes` zeroize on drop; `Debug` is redacted across every secret-bearing type (`UnlockRequest`, `CreateCredentialRequest`, `RevealedFieldValue`, `UnlockedState`, `StorageRouting`). Secret-bearing mutation requests remain in those zeroizing input types for the bounded contention-retry window. Retrying operations either borrow the original zeroizing input per attempt or, where an attempt must move credential field input, consume an independently zeroized `clone_for_attempt` copy rather than reusing a moved value. This deliberately extends in-memory input lifetime only while a mutation is actively retrying transient vault contention and never writes those inputs to logs, diagnostics, or plaintext temporary files.
- Secret input is limited to masked prompts or the documented stdin-frame contract (`commands/init/frames.rs` reader — strict UTF-8, CRLF-normalized, ≤1MiB/frame, ≤5 frames). Plaintext in CLI arguments is forbidden.
- `reveal_field`/`copy_field` evaluate `copyPolicy` before decryption on every field, and `revealPolicy` on sensitive fields; `never` hard-denies and `confirm` requires explicit confirmation. The legacy wire schema requires `revealPolicy: never` on every non-sensitive field (a not-applicable encoding, not a deny), so enforcement is intentionally gated on `sensitive`.
- Terminal/desktop outputs sanitize control content; revealed plaintext is returned only through the explicit reveal operation — never inside lists, details, errors, logs, or audit records.

## Boundaries not claimed

The implementation does not claim protection against same-user host compromise, keyloggers, memory inspection, clipboard/screen capture, malicious authorized child processes, complete memory/swap/crash-artifact erasure, or physical secure deletion of historical ciphertext on SSDs. Clipboard clearing is best-effort and cannot undo exposure.

## Concurrency

Every mutation enters a bounded vault-contention loop (at most 180 seconds). Each attempt holds the service `Mutex`, acquires `<data-file>.transition.lock`, re-reads and re-authenticates authoritative storage, re-applies the operation to fresh payload state, validates and seals it, publishes through the store's expected-revision compare-and-write, and publishes the revision anchor. Only transient `VaultContention` — a busy lock, a peer mid-publication, or a store revision/CAS race — is retried with jittered backoff. Durable caller/item revision preconditions remain `Conflict` and fail immediately, as do validation, authentication, malformed-storage, and ambiguous-commit outcomes; ambiguous commits invalidate the unlocked state rather than risking a split write. Read/unlock snapshots use shorter bounded retries only for transient mixed publication states.

On Unix the file store additionally serializes cooperating processes through a `<data-file>.lock` flock (`LocalLocking`, `O_NOFOLLOW`, `0o600`, stale-lock adoption via owner pid) covering each storage read/check/write sequence; on Windows the same rendezvous is a read/write-exclusive open with delete sharing so release and adoption unlink before close. Platforms without a supported implementation fail closed rather than risking a lost update. Credential payload and vault catalog mutations hold `<data-file>.transition.lock` across commit plus anchor publication. MongoDB mutations use the server transaction/revision predicate for storage atomicity and the key-file anchor transition lock for local anchor/bootstrap publication. Writers that bypass these locks are outside the cooperating-process guarantee but are detected when revision/digest re-verification observes their effects.
