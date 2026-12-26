# Storage model architecture

## Storage generations

1. Legacy v2 single-vault stores — read/migrate compatibility artifacts.
2. Database containers — multi-vault containers with per-vault key hierarchy, policy state, registry metadata, encrypted private catalog, and revision anchors.

## Backend contract

A common storage contract exposes profile identity, atomic transactions, expected-revision mutation, vault/catalog records, authorization state, revision anchors, health checks, migration inspection, and snapshot import. Local-file, MongoDB, and PostgreSQL adapters implement it independently. The contract must not leak backend-specific behavior into business services.

Operations that need both the database record and one or more vault records use the snapshot read methods on the port. A container-backed adapter reads and parses its encrypted file once for that logical read; the returned ciphertext is still untrusted until the business service authenticates every envelope, catalog binding, and revision. Snapshot reads are an I/O optimization, not a trust boundary.

## Local files

Protected paths use owner-only creation/permissions, strict validation, bounded reads, conflict handling, and atomic publication. Platform differences require real native evidence.

## MongoDB

MongoDB is zero-knowledge storage. It stores ciphertext and minimum routing metadata only. Multi-document mutations require transactions and therefore a transaction-capable replica set. Remote non-TLS transport is rejected; localhost plaintext is the documented exception; explicit insecure transport relaxation is narrow and reviewed.

## PostgreSQL and Neon

PostgreSQL is zero-knowledge storage: one validated schema (`trvaru` by default) holds a layout-version marker plus `trvaru_databases` and `trvaru_vaults` ciphertext tables. Schema initialization is transactional and advisory-locked, runs only on writes that create data, and never drops or alters unrelated objects; a newer recorded layout version is refused on every connect, read, probe, and mutation. Mutations use single-statement or single-transaction compare-and-swap on the stored revision; snapshot reads run inside one REPEATABLE READ read-only transaction so database and vault rows are never torn. Neon is the same adapter with dedicated routing: TLS is mandatory, pooled `-pooler` endpoints are handled (unnamed statements, no session-level state), and the default connect timeout tolerates compute wake-up. Remote plaintext is rejected under the same loopback/insecure-transport policy as MongoDB. See `docs/cli/remote-storage.md` and `docs/adr/0012-postgresql-and-neon-storage-dependencies.md`.

## Cross-provider migration

`db migrate` moves a profile's encrypted database between any two providers (file, MongoDB, PostgreSQL, Neon) by copying records verbatim — the same ids, revisions, and envelopes; nothing is re-encrypted. The shared migration service authenticates the full source snapshot (including the revision-anchor rollback/fork check), classifies the destination as empty/identical/conflicting, writes a verified encrypted backup before the atomic import, re-verifies the destination, and only then switches the profile's routing. The source is never modified or deleted; a source changed mid-run aborts the switch. Interface parity and the TUI profile-management limitation are recorded in `docs/testing/interface-parity-matrix.md`.

## Concurrency and integrity

Storage is authoritative across CLI/TUI/desktop processes. Use exact revisions, transactional compare-and-write, cross-process locking where needed, and HMAC revision anchors for rollback/fork detection. Do not rely on process-local state.
