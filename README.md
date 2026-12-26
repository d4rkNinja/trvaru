# Trvaru

Trvaru (Trusted Vault Runtime) is a local-first secrets runtime for
developers, applications, and AI agents. Encrypted vault storage sits behind
scoped secret execution, policies, grants, and agent brokers — secrets are
injected into child processes only, never written to files, shell history, or
conversations.

This repository is the Rust single-package implementation with a Tauri/React
desktop frontend (`desktop/frontend/`) over the same engine.

![CI](https://github.com/d4rkNinja/trvaru/actions/workflows/ci.yml/badge.svg)
![Latest release](https://img.shields.io/github/v/release/d4rkNinja/trvaru?include_prereleases&label=latest%20release)

## Download

Installers for Windows, macOS (Apple Silicon and Intel), and Linux are
published on GitHub Releases together with signed updater bundles, CLI
archives, and checksum files:

- Downloads page: <https://trvaru.com/download>
- All releases: <https://github.com/d4rkNinja/trvaru/releases>
- Latest beta: <https://github.com/d4rkNinja/trvaru/releases/tag/v0.1.0-beta.11>

| Platform | Installer | CLI |
| --- | --- | --- |
| Windows x86_64 | `trvaru-<version>-windows-x86_64-setup.exe` | `...-windows-x86_64-cli.tar.gz` |
| macOS Apple Silicon | `trvaru-<version>-macos-aarch64.dmg` | `...-macos-aarch64-cli.tar.gz` |
| macOS Intel | `trvaru-<version>-macos-x86_64.dmg` | `...-macos-x86_64-cli.tar.gz` |
| Linux x86_64 | `trvaru-<version>-linux-x86_64.AppImage` / `.deb` | `...-linux-x86_64-cli.tar.gz` |

Every release also carries `latest.json` (updater manifest),
`downloads.json` (machine-readable manifest with sizes and SHA-256),
per-platform `SHA256SUMS-<platform>.txt` files, and SPDX SBOMs. Verify a
download against its checksum file before running it. The desktop app checks
for updates itself and only installs bundles whose signature matches the
embedded updater public key.

CI runs formatting, Clippy, the full Rust and frontend test suites, security
scanners (Cargo Audit/Deny, OSV, Gitleaks, CodeQL), a coverage gate, and short
fuzz runs on every pull request. Releases are built only from gated,
signed artifacts; see `docs/engineering/release-process.md` for the pipeline
contract, channels, and required repository settings.

## Brand identity

The Trvaru mark is a pixel-based "T" that dissolves into pixels at its stem
foot — reconstructed as clean SVG geometry, not an embedded image:

- `desktop/frontend/src/components/brand-geometry.ts` — the shared 13×11
  pixel grid, dot field, and wordmark letterforms (single source of truth).
- `desktop/frontend/src/components/brand.tsx` — `BrandIcon`,
  `BrandWordmark`, and `BrandLockup`, painted with `currentColor` so the
  identity follows the active theme foreground automatically.
- `scripts/generate-brand-assets.mjs` — reproducible generator for the
  favicon and platform icons (PNG/ICO/ICNS): `node scripts/generate-brand-assets.mjs`.
- `src/presentation/tui/brand.rs` — the terminal form of the same mark for
  the CLI/TUI.

## Implementation status

This is a **Phase 1 development preview**, not a production-ready replacement.
The centralized parser, command tree, composition root, service boundaries,
error envelope, redaction primitives, validation helpers, vault encryption,
storage adapters, process execution, policies, grants, backup/recovery
workflows, agent broker, and the interactive TUI are implemented behind the
shared Rust engine; desktop runtime, packaging, and platform support remain
evidence-bound and are recorded in the docs.

## Package architecture

Trvaru is exactly one Cargo package and two executable targets (ADR 0010):

- one root `Cargo.toml` and committed `Cargo.lock`;
- the console CLI/TUI entry point and the windowed desktop entry point;
- feature logic in reusable modules under `src/modules/`;
- centralized parsing and typed dispatch under `src/cli/` and `src/commands/`;
- explicit invocation-scoped composition in `src/bootstrap.rs`.

## Command compatibility

The authoritative historical inventory is
`docs/migration/command-inventory.md`. Important compatibility rules include:

- secrets are never ordinary argv or option values;
- secret input uses masked prompts, protected key files, native keychains, or
  exact bounded stdin frames;
- JSON errors use `{error:{code,exitCode,message}}`;
- usage errors exit 2.

## Documentation and engineering operating system

The permanent product/engineering documentation system starts at
`docs/README.md`. Contributors and AI agents must start with `AGENTS.md`, then
follow `rules/00-source-of-truth.md`, the relevant feature specification and
contracts, the applicable canonical skill in `.factory/skills/`, and the agent
pipeline in `.factory/droids/`. Those `.factory` files are the canonical harness
locations, not duplicate adapters.

## Verification

Run the full local foundation gate:

```sh
scripts/verify-foundation.sh
```

The gate verifies formatting, module boundaries, compilation, Clippy, tests,
release build, dependency advisories, and dependency policy. Cross-platform,
MongoDB, keychain, and real workflow claims require platform/integration
evidence and are not implied by this foundation gate.

## Storage providers

Encrypted vault storage runs on an owner-protected local file (default) or a
zero-knowledge remote provider — MongoDB, PostgreSQL ≥ 13, or Neon — selected
per profile. Records are ciphertext plus minimum routing metadata only, and
`db migrate` moves a profile's database between providers without
re-encryption. Setup, least-privilege grants, TLS policy, migration, and
known limitations: `docs/cli/remote-storage.md`.

## License

MIT — see `LICENSE`.

<!-- BEGIN SUBQ CONTEXTMAXXING -->
## How I used SubQ Savant to build Trvaru

I used SubQ Savant 1.4 as a coding subagent in Factory Droid throughout Trvaru’s development. Its role was project-wide, including the move from the original Node.js implementation to a shared Rust engine with three interfaces: a Tauri desktop app, a CLI, and a TUI.

I configured Droid with a 4M-token context window because much of the work spanned the repository. For example, runtime secret injection has to behave consistently whether someone starts a command from the desktop, the CLI, or the TUI. The interfaces handle input and confirmation differently, but they share the engine that resolves the project environment and launches the process. Reviewing the engine alone wouldn’t tell me whether all three interfaces agreed on defaults, errors, or what to show before a run.

That’s where I found long context useful: I could work through changes at the level of the whole product, with the architecture, the migration constraints, and the three interfaces in view, instead of treating each surface as a separate project.

Savant was part of my development workflow. Trvaru does not call Savant at runtime, and users don’t need a SubQ account or API key to use it.
<!-- END SUBQ CONTEXTMAXXING -->