# Release process

Release requires explicit user authorization. Before release: freeze scope, verify feature statuses, run all gates, validate fixtures and platform matrix, inspect artifacts for secrets, generate hashes/provenance, validate update authenticity, review migration impact, document limitations, and obtain approval.

Release notes distinguish new, changed, fixed, deprecated, deferred, and known-limitation behavior. Do not publish from uncommitted or unverified trees.

## GitHub Actions pipeline

The release pipeline is implemented as reusable workflows under `.github/workflows/` and is entry-point driven rather than one monolithic job graph:

- `ci.yml` (push to `main`, pull requests) calls `test.yml` and `security.yml`, then a short fuzz run. It is the required status check surface for branch protection.
- `test.yml` runs formatting, `cargo check`, Clippy with `-D warnings`, doc tests, the Rust test matrix on Ubuntu/macOS/Windows, frontend typecheck/lint/test/build, repository policy scripts, and a coverage job gated by `scripts/check-coverage.py`. Measured baseline (2026-12-12): overall 61.04%, security primitives 90.57%, database and crypto 88.66%, desktop IPC 44.88%. Gates are set at overall 60% and security/database 80%; the IPC floor is 40% because Tauri command handlers (`tauri.rs`, `credential.rs`, `updater.rs`, `storage.rs`) need a live Tauri runtime that headless CI unit tests cannot fully provide. The IPC threshold is a ratchet: raise it as mock-runtime IPC probe tests land, never lower it without recorded justification.
- `security.yml` runs Cargo Audit, Cargo Deny, OSV Scanner, Gitleaks, dependency review on pull requests, CodeQL, actionlint, and the workflow policy checker. Every scanner fails closed; there is no `continue-on-error` on scanner steps.
- `fuzz.yml` builds the isolated `fuzz/` crate and replays corpora in short mode; long mode runs timed fuzzing from the scheduled audit.
- `build.yml` produces unsigned validation bundles per platform on pull requests, branch pushes, and manual dispatch, then uploads them with short retention. Unsigned artifacts are never release assets. Version tags intentionally do not trigger this duplicate unsigned matrix: the production release workflow reruns the complete gates and signed platform builds for the tag, and an extra unsigned aarch64 job would only consume scarce hosted macOS arm64 capacity during the release.
- `release.yml` runs only on version tags. Its job order is mandatory: validate tag/version/branch ancestry, run the complete `test.yml` and `security.yml` gates, then build signed artifacts per platform, verify artifacts and smoke-test the CLI, generate SBOMs/checksums/attestations and the updater manifest, create a draft release, then publish. Signed builds deliberately wait for the complete gates so the macOS Rust test leg and the aarch64 signed build never compete for the same scarce hosted arm64 runner pool; this trades wall-clock speed for release reliability without skipping any gate. The publish job is the only job with `contents: write`.

Across `test.yml`, `build.yml`, and `release.yml`, only matrix legs whose `matrix.os` is exactly `macos-15` join the same-ref job-level concurrency group `trvaru-macos-arm64-<ref>`. Other matrix legs receive run-unique groups and remain parallel. This prevents the macOS Rust test leg and unsigned or signed aarch64 build legs for the same ref from simultaneously entering the scarce hosted arm64 runner pool. `cancel-in-progress` is false at that job level, so one workflow cannot kill another workflow's running arm64 job merely by reaching the group; superseded-run cancellation remains controlled by each workflow's top-level concurrency policy. This serialization trades wall-clock speed for reliability and does not remove or weaken any test, build, or security gate. GitHub's external arm64 capacity shortage can still delay the serialized jobs, and independent refs can still coexist; the workflow fix removes this repository's same-ref self-contention rather than claiming control over GitHub-hosted capacity.

Pull requests do not use arm64 macOS runners: `ci.yml` runs the macOS Rust tests on `macos-15-intel` and `build.yml` omits the `macos-aarch64` leg. Pushes to `main` and release tags still test and build arm64, so an arm64-only defect is found after merge. Before releasing, confirm the arm64 jobs on the `main` commit passed. To check arm64 before merging, dispatch `debug.yml` with `macos-15`.

When GitHub cancels a `CI` or `Build desktop app` job because no hosted runner acquired it, `rerun-unacquired.yml` re-runs the unfinished jobs, waiting 5, 10, 15, then 20 minutes, up to attempt 5. It acts only when every job that did not pass has no runner, no steps, and the `was not acquired by Runner` annotation, and no newer run exists for the same workflow, branch, event, and repository. Test failures, lost runners, and manual or superseded cancellations stay red. `Production release` is not watched; re-running a release remains a maintainer decision. The workflow holds `actions: write`, runs only the default-branch copy, and so takes effect after it is merged. Manual dispatch with a run ID prints the decision without re-running anything.

All third-party actions are pinned to full commit SHAs. `scripts/check-workflows.py` enforces top-level least-privilege permissions, per-job timeouts, `persist-credentials: false` on checkout, PR concurrency, and forbids untrusted event interpolation into shell steps.

## Channels and updater signing

- A tag containing a prerelease suffix (for example `v0.1.0-beta.1`) publishes as a GitHub prerelease on the beta channel. A plain version tag publishes on the stable channel. `scripts/ci/generate-updater-manifest.py` rejects channel/version mismatches.
- Desktop update feeds are channel-specific: a Beta build reads `https://github.com/d4rkNinja/trvaru/releases/download/updater-beta/latest.json`, and a Stable build reads `https://github.com/d4rkNinja/trvaru/releases/download/updater-stable/latest.json`. The installed version's prerelease suffix selects the channel in one Rust resolver shared by startup, periodic, Settings, and application-menu checks. GitHub's `/releases/latest` URL is not used because it deliberately ignores prereleases.
- The publish job refreshes the matching rolling feed only after `scripts/ci/publish-updater-feed.py` proves every signed artifact URL in the new manifest is publicly reachable. The same gate refuses to move a feed backwards or to replace same-version content. The rolling feed releases are manifest containers, never installable binaries, and stay marked as prereleases.
- One-time bridge for shipped Beta 1/Beta 2 builds: those builds compiled the dead `/releases/latest` endpoint and cannot self-update. Install the newest signed package from the release page over the existing application without uninstalling it and without deleting the vault, owner key, or configuration. After that build starts, the Beta feed applies. Verify the reported version after restart and reopen the same vault.
- Signed A→B install evidence is tracked in `docs/testing/updater-verification-matrix.md`; do not treat a manifest response as install evidence.
- Updater manifests carry bundle-qualified entries (`...-appimage`, `...-deb`, `...-rpm`, `...-nsis`, `...-msi`, `...-app`). The desktop resolves its own bundle type through Tauri and refuses to download or install a package for a different installer format; a mismatch or unsupported format shows a manual-download path. Debian/RPM installation runs `dpkg`/`rpm` and may require administrator approval.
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

Each release also uploads `downloads.json`, generated by `scripts/ci/build-downloads-manifest.py` from the verified platform metadata: versions, channels, operating systems, architectures, artifact kinds, file sizes, SHA-256 checksums, signature entries, and permanent download URLs, with full release history carried forward through repeated `--previous` manifests. History lookup must include prereleases: the workflow scans published version tags from the unfiltered releases API rather than `/releases/latest` (which ignores prereleases), excludes the rolling updater-feed container tags, and skips the current tag. It downloads every prior version release's manifest newest-to-oldest, merges the first occurrence of each prior version, and validates that every expected prior release is represented before upload; this repairs a broken generation from that release's own manifest instead of permanently truncating history. Release enumeration or prior-manifest download failure fails the release rather than silently dropping history. After publishing, the `verify-published` job HEAD-checks every URL in `downloads.json` and fails closed on any missing or wrong-size asset.

## Downloads website

The public downloads page is <https://trvaru.com/download>, served by the Trvaru marketing site (maintained in a separate repository). This repository does not bundle or deploy a website: the former GitHub Pages site under `website/` was retired in favour of that canonical domain.

The site renders downloads live from the public GitHub Releases API, so a newly published release appears without redeploying anything. `downloads.json` remains the machine-readable release manifest (versions, sizes, SHA-256 checksums, signature entries, permanent URLs) and is still published with every release for consumers that need checksums the Releases API does not expose.

## Development iteration vs production gates

Selective execution exists for development speed only. It never substitutes for the production gates.

- **Production (merge/release evidence):** `ci.yml` on every PR (full test + security gates, short fuzz in parallel) and `release.yml` on tags (validate → full test/security gates → signed builds → artifact verification → SBOM/checksums/attestations → draft → publish → post-publish verification), all against the exact commit being merged or released. Branch protection requires the full-gate check contexts; skipped or selectively-run stages do not satisfy them.
- **Development debugging:** the manually dispatched `debug.yml` workflow runs one stage (`test`, `security`, `fuzz`, `build`), one OS, one build target, and optionally another ref, by calling the same reusable workflows with selective inputs. A debug result is a debugging signal only — never release evidence, never a merge justification on its own. For a transient runner failure on an unchanged commit, use GitHub's "Re-run failed jobs" on the original run instead of a fresh dispatch.
- **Shared frontend artifact:** within one test-workflow run, `frontend-dist` builds the frontend once; compile jobs download it and verify its SHA-256 manifest before use. Same commit, same run, integrity-checked — test *results* are never reused across commits.
- **Change-aware triggers:** docs-only branch pushes skip the unsigned bundle matrix (`build.yml` paths-ignore); superseded PR runs are cancelled automatically (concurrency). Fuzz runs in parallel with the test/security gates rather than behind them.
- **Local mirror:** `scripts/ci/validate-local.py --stage <name>` runs the same commands CI runs, per stage, with timings (e.g. `--stage fmt --stage clippy --stage workflows`). Run affected stages locally before pushing; use `debug.yml` for the cross-platform slice you cannot run locally.

Measured stage durations on GitHub-hosted runners (full PR run, before selective execution was added): coverage 21m26s, Ubuntu tests 13m18s, CodeQL 12m11s, macOS tests 8m57s, Rust quality 2m44s, Frontend 2m21s, security scanners 8–30s each; wall-clock ≈26 minutes. The dominant costs were the coverage job and serial fuzz. A selective debug run (one OS, warm rust-cache, shared frontend dist, no coverage/CodeQL) targets the 4–8 minute range for a single-stage check.

## Local validation

Before opening a pull request or cutting a tag, run `scripts/verify-foundation.sh` (full local gate) plus the pipeline scripts that CI runs: `scripts/check-versions.py`, `scripts/check-branding.py`, `scripts/check-workflows.py`, `scripts/check-desktop-ipc-parity.py`, the `scripts/ci/test_*.py` regression tests, and the CLI smoke test `scripts/smoke-cli.py`. A missing tool or lockfile is a failed gate, not a skipped one. For fast per-stage iteration use `scripts/ci/validate-local.py` (see above).

## Recovery from a failed release

If any gate or build fails, the release stays unpublished: fix forward on `main`, delete the tag, and re-tag from the fixed commit. Never move a published tag, never edit a published release's assets in place, and never bypass `verify-artifacts.py`, the smoke tests, or the updater manifest channel checks to force a publish. If a draft release was created, delete the draft (and its tag only if nothing was downloaded from it) before retrying.
