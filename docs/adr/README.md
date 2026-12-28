# Architecture decision records

ADRs are permanent architecture decisions. Accepted ADRs outrank feature specs and implementation.

## Index

- 0001–0004: historical/stub workspace-era decisions; consult ADR 0005 before use.
- 0005: single-package modular monolith — active and authoritative.
- 0006: Tauri single-package integration — accepted for the single-package desktop onboarding shell; platform release evidence remains incomplete.
- 0007: React desktop frontend tooling scope — accepted for `desktop/frontend/` presentation assets only.
- 0008: Async runtime policy — accepted with narrow MongoDB/Tauri integration boundaries.
- 0009: Desktop/MongoDB dependency license policy — accepted for narrow reviewed transitive license families; packaging notice evidence remains required.
- 0010: Console CLI and windowed desktop entry points — accepted; amends the earlier single-executable constraint while preserving one engine and one Cargo package.
- 0011: Feature-gated desktop dependencies — accepted; the `desktop` Cargo feature is default-on and the standalone CLI release is built with `--no-default-features`.
- 0012: PostgreSQL/Neon storage driver dependencies — accepted; sync `postgres` facade + `tokio-postgres-rustls` within the ADR 0008 boundary, ring-only, exact pins ≥7 days old.

## Unresolved decision register

Resolved by ADR 0010: Windows console behavior for the CLI/GUI entry-point split. The remaining register keeps its original item numbers so existing references stay stable.

2. Stable-ID execution reference syntax versus legacy `field:` references.
3. Uniform `--session` availability versus exact legacy coverage.
4. Native update/packaging channel replacing npm self-update.
5. Treatment of legacy write-only `config.toml`.
6. Bare `grant <secret>` sugar versus canonical `grant create` (current evidence favors create-only).
7. Destroy stdin-frame order confirmation with fixtures (implementation order favored).
8. Exact per-command `--limit` bounds replication versus unification.
9. `--output-key-file` versus `--destination` precedence.
10. Canonical JSON collation corner cases.
11. Compatibility floor versus intentional product redesign for credential-centric simplified commands.
12. Interface-parity matrix granularity: workflow-level versus operation-level evidence.
13. Whether any mobile entry point is ever in scope; currently no mobile product commitment exists.
14. User-defined reusable credential templates: credential template create/edit/duplicate/remove currently fail closed with typed `TEMPLATE_UNSUPPORTED` on all interfaces; approval for persisted custom templates is not yet granted.
15. Live Neon endpoint verification: the `neon` datastore routes through the shared PostgreSQL adapter with Neon-specific transport policy and pooler handling, but no managed Neon endpoint was available for end-to-end evidence; whether dedicated Neon verification is required before the feature is claimed verified remains open.
16. Remote-connection pooling: one cached mutex-guarded connection per (URL digest, target) is implemented; whether a configurable pool is ever needed for vault workloads is undecided.
