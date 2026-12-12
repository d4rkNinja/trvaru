# Release process

Release requires explicit user authorization. Before release: freeze scope, verify feature statuses, run all gates, validate fixtures and platform matrix, inspect artifacts for secrets, generate hashes/provenance, validate update authenticity, review migration impact, document limitations, and obtain approval.

Release notes distinguish new, changed, fixed, deprecated, deferred, and known-limitation behavior. Do not publish from uncommitted or unverified trees.

## GitHub Actions pipeline

The release pipeline is implemented as reusable workflows under `.github/workflows/` and is entry-point driven rather than one monolithic job graph:

- `ci.yml` (push to `main`, pull requests) calls `test.yml` and `security.yml`, then a short fuzz run. It is the required status check surface for branch protection.
- `test.yml` runs formatting, `cargo check`, Clippy with `-D warnings`, doc tests, the Rust test matrix on Ubuntu/macOS/Windows, frontend typecheck/lint/test/build, repository policy scripts, and a coverage job gated by `scripts/check-coverage.py`. Measured baseline (2026-12-12): overall 61.04%, security primitives 90.57%, database and crypto 88.66%, desktop IPC 44.88%. Gates are set at overall 60% and security/database 80%; the IPC floor is 40% because Tauri command handlers (`tauri.rs`, `credential.rs`, `updater.rs`, `storage.rs`) need a live Tauri runtime that headless CI unit tests cannot fully provide. The IPC threshold is a ratchet: raise it as mock-runtime IPC probe tests land, never lower it without recorded justification.
- `security.yml` runs Cargo Audit, Cargo Deny, OSV Scanner, Gitleaks, dependency review on pull requests, CodeQL, actionlint, and the workflow policy checker. Every scanner fails closed; there is no `continue-on-error` on scanner steps.
- `fuzz.yml` builds the isolated `fuzz/` crate and replays corpora in short mode; long mode runs timed fuzzing from the scheduled audit.
- `build.yml` produces unsigned validation bundles per platform and uploads them with short retention. Unsigned artifacts are never release assets.
- `release.yml` runs only on version tags. Its job order is mandatory: validate tag/version/branch ancestry, run `test.yml` and `security.yml` gates, build signed artifacts per platform, verify artifacts and smoke-test the CLI, generate SBOMs/checksums/attestations and the updater manifest, create a draft release, then publish. The publish job is the only job with `contents: write`.

All third-party actions are pinned to full commit SHAs. `scripts/check-workflows.py` enforces top-level least-privilege permissions, per-job timeouts, `persist-credentials: false` on checkout, PR concurrency, and forbids untrusted event interpolation into shell steps.

## Channels and updater signing

- A tag containing a prerelease suffix (for example `v0.1.0-beta.1`) publishes as a GitHub prerelease on the beta channel. A plain version tag publishes on the stable channel. `scripts/ci/generate-updater-manifest.py` rejects channel/version mismatches.
- Signed builds require repository secrets `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (when the key has a password), and `TAURI_UPDATER_PUBKEY`. The workflow injects the public key into `tauri.conf.json` at build time when the committed value is empty; it never prints secret values into logs.
- Generate keys with `npx @tauri-apps/cli signer generate`, store the private key only as a GitHub secret, back it up offline, and rotate by generating a new key pair, publishing one release with both public keys trusted during migration, then removing the old public key. Losing the private key means previously shipped installs cannot verify future updates, so treat the offline backup as release-critical.

## Required repository settings

- Default branch `main` protected: require pull-request reviews, require status checks (`ci` entrypoint jobs) to pass, require branches to be up to date, prohibit force pushes, and require linear history where the plan allows.
- Tags matching `v*.*.*` restricted to maintainers (tag protection ruleset); releases are cut only from commits reachable from `main`, enforced by the release workflow ancestry check.
- Enable vulnerability alerts, Dependabot alerts and security updates, secret scanning (including push protection), and private vulnerability reporting. CodeQL can run through `security.yml` or default setup, not both.
- Dependabot (\`.github/dependabot.yml\`) watches the Cargo manifest, `desktop/frontend` npm manifest, and GitHub Actions, grouped weekly.

## Distribution: GitHub Releases and downloads.json

GitHub Releases is the single source of truth for every Trvaru binary. No paid storage, CDN, or additional hosting is used. Every published asset follows one naming contract across releases, operating systems, architectures, and installer formats:

```text
trvaru-<version>-<os>-<arch>[-setup|-cli].<ext>
```

- Windows: `...-windows-x86_64-setup.exe` (NSIS installer), `...-windows-x86_64.nsis.zip` (signed updater bundle), `...-windows-x86_64-cli.tar.gz`.
- macOS: `...-macos-<arch>.dmg`, `...-macos-<arch>.app.tar.gz` (signed updater bundle), `...-macos-<arch>-cli.tar.gz`.
- Linux: `...-linux-x86_64.AppImage`, `...-linux-x86_64.deb`, `...-linux-x86_64-cli.tar.gz`.

The permanent URL of any asset is `https://github.com/d4rkNinja/trvaru/releases/download/v<version>/<asset-name>`. `scripts/ci/verify-artifacts.py` rejects any name outside this pattern before publication, and `scripts/ci/build-tauri.sh` renames raw Tauri outputs into it during the build.

Each release also uploads `downloads.json`, generated by `scripts/ci/build-downloads-manifest.py` from the verified platform metadata: versions, channels, operating systems, architectures, artifact kinds, file sizes, SHA-256 checksums, signature entries, and permanent download URLs, with full release history carried forward via `--previous`. After publishing, the `verify-published` job HEAD-checks every URL in `downloads.json` and fails closed on any missing or wrong-size asset.

## Downloads website

`website/` is a dependency-free static page deployed to GitHub Pages by `.github/workflows/pages.yml` (one-time setup: repository Settings → Pages → Source: GitHub Actions). It never hard-codes a version and carries no token:

1. Live data comes from the public GitHub Releases API, cached in `sessionStorage` for 10 minutes to respect rate limits.
2. The bundled `website/downloads.json` snapshot (refreshed automatically by the publish job, committed with `[skip ci]`) is the fallback and supplies SHA-256 checksums, which the Releases API does not expose.
3. If both fail, the page explains the problem and links to GitHub Releases directly.

The page auto-detects the visitor's OS and architecture (including `navigator.userAgentData` high-entropy hints, which correctly identifies Apple Silicon and ARM Windows) and recommends the matching installer, with manual channel/OS/architecture selectors for unreliable detection. It shows real versions, file sizes, SHA-256 checksums, download counts, release notes, previous versions, and per-platform installation instructions. New releases appear immediately because data is fetched live; no redeploy is required.

## Development iteration vs production gates

Selective execution exists for development speed only. It never substitutes for the production gates.

- **Production (merge/release evidence):** `ci.yml` on every PR (full test + security gates, short fuzz in parallel) and `release.yml` on tags (validate → full test/security gates → signed builds → artifact verification → SBOM/checksums/attestations → draft → publish → post-publish verification), all against the exact commit being merged or released. Branch protection requires the full-gate check contexts; skipped or selectively-run stages do not satisfy them.
- **Development debugging:** the manually dispatched `debug.yml` workflow runs one stage (`test`, `security`, `fuzz`, `build`), one OS, one build target, and optionally another ref, by calling the same reusable workflows with selective inputs. A debug result is a debugging signal only — never release evidence, never a merge justification on its own. For a transient runner failure on an unchanged commit, use GitHub's "Re-run failed jobs" on the original run instead of a fresh dispatch.
- **Shared frontend artifact:** within one test-workflow run, `frontend-dist` builds the frontend once; compile jobs download it and verify its SHA-256 manifest before use. Same commit, same run, integrity-checked — test *results* are never reused across commits.
- **Change-aware triggers:** docs-only branch pushes skip the unsigned bundle matrix (`build.yml` paths-ignore); superseded PR runs are cancelled automatically (concurrency). Fuzz runs in parallel with the test/security gates rather than behind them.
- **Local mirror:** `scripts/ci/validate-local.py --stage <name>` runs the same commands CI runs, per stage, with timings (e.g. `--stage fmt --stage clippy --stage workflows`). Run affected stages locally before pushing; use `debug.yml` for the cross-platform slice you cannot run locally.

Measured stage durations on GitHub-hosted runners (full PR run, before selective execution was added): coverage 21m26s, Ubuntu tests 13m18s, CodeQL 12m11s, macOS tests 8m57s, Rust quality 2m44s, Frontend 2m21s, security scanners 8–30s each; wall-clock ≈26 minutes. The dominant costs were the coverage job and serial fuzz. A selective debug run (one OS, warm rust-cache, shared frontend dist, no coverage/CodeQL) targets the 4–8 minute range for a single-stage check.

## Local validation

Before opening a pull request or cutting a tag, run `scripts/verify-foundation.sh` (full local gate) plus the pipeline scripts that CI runs: `scripts/check-versions.py`, `scripts/check-branding.py`, `scripts/check-workflows.py`, `scripts/check-desktop-ipc-parity.py`, and the CLI smoke test `scripts/smoke-cli.py`. A missing tool or lockfile is a failed gate, not a skipped one. For fast per-stage iteration use `scripts/ci/validate-local.py` (see above).

## Recovery from a failed release

If any gate or build fails, the release stays unpublished: fix forward on `main`, delete the tag, and re-tag from the fixed commit. Never move a published tag, never edit a published release's assets in place, and never bypass `verify-artifacts.py`, the smoke tests, or the updater manifest channel checks to force a publish. If a draft release was created, delete the draft (and its tag only if nothing was downloaded from it) before retrying.
