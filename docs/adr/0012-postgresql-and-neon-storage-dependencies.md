# ADR 0012 — PostgreSQL/Neon storage driver dependencies

**Status:** accepted for the single-package implementation, within the ADR 0008 sync-facade boundary

## Context

Trvaru adds PostgreSQL (self-hosted or managed) and Neon as remote zero-knowledge
storage providers alongside MongoDB. The storage boundary needs a maintained
PostgreSQL driver with certificate-verifying TLS and a synchronous call surface
compatible with the synchronous-first architecture of ADR 0008.

## Decision

The PostgreSQL adapter uses the sync `postgres` facade (version `=0.19.14`,
published 2026-06-12) over `tokio-postgres`, with TLS provided by
`tokio-postgres-rustls` (version `=0.14.0`, published 2026-05-21,
`default-features = false`, features `ring` + `webpki-roots` only). `rustls` is
pinned `=0.23.49` (published 2026-12-11) and `webpki-roots` `=1.0.12`
(published 2026-11-10) to match the lockfile TLS chain already approved for the
MongoDB adapter.

Every pin is at least seven days old at adoption and is exact-version locked in
`Cargo.toml` and `Cargo.lock`, per the repository dependency policy.

## Constraints

- The sync facade and any runtime it owns are confined to
  `infrastructure::storage::postgres`; no async surface leaks into business
  services (ADR 0008).
- The ring crypto provider only; `aws-lc-rs` is not introduced.
- TLS always verifies certificate chain and hostname; no option may disable
  verification (transport policy in the adapter).
- Neon pooled endpoints (PgBouncer transaction mode) must work: the adapter
  uses unnamed statements and no session-level `options` startup parameters.
- `cargo deny --locked check all` and `cargo audit --file Cargo.lock` pass on
  the pinned graph (verified 2026-12-26: advisories/bans/licenses/sources ok).

## Consequences

PostgreSQL and Neon storage reuse the same rustls/webpki root store and license
posture as the MongoDB TLS chain; no new license families enter the graph.
