# Benchmark results

Post-optimization measurements against `baseline.md`. Recorded on the same
development host (macOS arm64, 10 logical CPUs, 16 GB memory) after the
changes in `optimization-report.md`. No production vault or secret was used.

## Method

- CLI startup: `python3 scripts/bench-cli.py --binary target/release/trvaru`,
  wall-clock from process spawn to exit with stdout/stderr discarded. The
  baseline used 20 iterations per command; the final "after" figures are the
  median of three independent 100-iteration runs on the same host.
- Spawn floor: 30 runs of `/usr/bin/true` measured in the same session as each
  side of the comparison.
- Frontend: production `npm run build` output, raw bytes and `gzip -c` size.
- Binary: `target/release/trvaru` size on disk.

The host is a shared developer machine, so absolute numbers move by roughly
±0.5 ms between sessions. Compare medians and relative improvement, not single
runs; p95 values are especially unstable.

## CLI startup

| Command | Baseline median | After median | Baseline p95 | After p95 |
|---|---:|---:|---:|---:|
| `trvaru --help` | 6.30 ms | 5.04 ms | 7.09 ms | 5.4–5.9 ms |
| `trvaru --version` | 5.44 ms | 4.91 ms | 6.83 ms | 5.2–5.3 ms |
| `trvaru project --help` | 5.55 ms | 4.93 ms | 6.28 ms | 5.3–5.5 ms |
| `trvaru env --help` | 5.57 ms | 4.96 ms | 6.23 ms | 5.4–5.5 ms |
| `trvaru run --help` | 5.22 ms | 5.01 ms | 6.01 ms | 5.3–5.6 ms |
| `trvaru doctor --help` | 5.05 ms | 4.96 ms | 6.59 ms | 5.3–5.4 ms |
| `/usr/bin/true` spawn floor | 1.56 ms | 1.30 ms | 2.84 ms | 1.41 ms |

The spawn floor is itself noisy at the ±0.3 ms level, so the derived "work
above spawn" figure is an estimate, not a point measurement. Depending on
which floor sample is used, Trvaru's own work per invocation fell by roughly
0.3–0.5 ms (about 7–14%, mean around 10%). The largest and most consistent
single improvement is `--help`, whose median fell from 6.30 ms to about
5.0 ms. The mechanism is parsing the command line before composing
`AppContext`, so help, version, and parse errors never construct services.

## Frontend bundle

| Asset | Baseline raw | After raw | Baseline gzip | After gzip |
|---|---:|---:|---:|---:|
| Startup JS chunk | 989.52 kB | 458.23 kB | 286.28 kB | 144.96 kB |
| CSS | 228.82 kB | 229.09 kB | 33.88 kB | 33.87 kB |
| `VaultWorkspace` chunk | in startup | 193.76 kB | in startup | 53.98 kB |

The startup JavaScript payload is 53.7% smaller raw and 49.4% smaller gzip.
Onboarding (98.47 kB), notes (83.90 kB), security (22.17 kB), usage
(17.01 kB), storage (10.43 kB), and templates (3.74 kB) now load on demand.

## Binary and artifacts

| Artifact | Baseline | After |
|---|---:|---:|
| `target/release/trvaru` | 19,565,360 B | 19,270,176 B |
| `desktop/frontend/dist` | 1.3 MB | 1.4 MB |

The release binary is 295,184 bytes (1.5%) smaller. Individual lazy-loaded
chunks add files to `dist` while the bytes a user must download before first
paint shrink substantially.

## Storage reads (structural, not timing)

| Operation | Baseline container reads | After |
|---|---:|---:|
| `CredentialService::unlock` | 3 | 1 |
| `CredentialService::authenticated_payload` | 2 | 1 |
| One credential mutation | 5 | 3 |
| `publish_anchor_after_commit` | 2 | 1 |

These counts come from the call sites; a counting `ProtectedFileSystemPort`
test asserts that the snapshot path parses the container once. Every read is
still authenticated before plaintext is accepted.

## TUI

Nineteen actions that previously performed two full vault decrypts
(`refresh_list` then `refresh_details`) now perform one list read and reload
details only when the freshly read page shows a new id or revision. No
terminal-level timing harness was available in this session, so this is
recorded as a structural reduction (half the decrypts on unchanged state)
rather than a timed result.

## Not measured

- Memory high-water mark: no sampling profiler (`samply`) was installable on
  the host.
- MongoDB latency: no live transaction-capable MongoDB was available.
- TUI frame time: requires a pty harness; `tuistory` was not used in this
  session.

## Storage backend comparison (2026-12)

Separate session on a Windows x86_64 host, release build. Identical
synthetic workload per backend (same `LegacyItem` records built once into
the vault payload — not N CLI calls), 11 timed runs per cell, local loopback
servers. Raw rows: `target/trvaru-bench/results.jsonl` (harness:
`src/infrastructure/storage_bench_test.rs`, gated, `--release
--include-ignored`). `unlock+list` = unlock, authenticate, and list all
credentials; `add`/`get` = a single credential write/read. `stored` is the
persisted document size.

| Credentials | Backend | unlock+list p50 | unlock+list p95 | add p50 | add p95 | get p50 | get p95 | stored |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 0 | file | 573 ms | 641 ms | 1,038 ms | 1,161 ms | 48 ms | 53 ms | 5,294 B |
| 0 | mongodb | 444 ms | 499 ms | 527 ms | 653 ms | 2.5 ms | 3.1 ms | 2,421 B |
| 0 | postgresql | 449 ms | 494 ms | 498 ms | 652 ms | 4.0 ms | 4.4 ms | 2,421 B |
| 100 | file | 593 ms | 650 ms | 1,002 ms | 1,612 ms | 60 ms | 72 ms | 163,211 B |
| 100 | mongodb | 472 ms | 531 ms | 536 ms | 620 ms | 10.6 ms | 11.7 ms | 160,338 B |
| 100 | postgresql | 463 ms | 535 ms | 529 ms | 615 ms | 14.1 ms | 16.6 ms | 160,338 B |
| 10,000 | file | 2,711 ms | 2,913 ms | 4,002 ms | 5,199 ms | 1,189 ms | 1,799 ms | 15,726,011 B |
| 10,000 | mongodb | 2,519 ms | 3,236 ms | 3,517 ms | 3,832 ms | 971 ms | 1,156 ms | 15,723,138 B |
| 10,000 | postgresql | 2,744 ms | 3,169 ms | 4,213 ms | 4,402 ms | 1,080 ms | 1,303 ms | 15,723,138 B |
| 100,000 | all | — | — | — | — | — | — | seed fails `Crypto` |

The 100,000-credential workload cannot be seeded on any backend: the vault
document exceeds `MAX_ENVELOPE_CIPHERTEXT_BYTES` (16,777,224) during sealing
(10,000 credentials already produce an ~11.8 MB payload). This is a
deliberate format bound, reported rather than raised. Below it, remote and
local backends are within ~10–25% of each other; credential operations are
dominated by envelope cryptography, not transport.
