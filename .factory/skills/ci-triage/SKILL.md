---
name: ci-triage
description: Diagnose and fix failing GitHub Actions checks in this repository. Maps every required check to its local gate, separates code failures from runner-capacity flakes, and states the release-tag rules so a release publishes on the first attempt.
---

# CI Triage skill

## Purpose

Get a pull request, main, or release tag back to green with the fewest possible
revisions by classifying a failure before changing anything.

Trvaru CI is intentionally heavy (three OS test matrices, coverage, fuzzing,
CodeQL, signed desktop builds). Most "CI failed" cycles come from one of four
causes, and each has a different response:

1. A real code failure - reproduce locally with the narrowest gate, fix, push.
2. A stale release prerequisite - README link, CHANGELOG section, or version
   mismatch - fix on main through a PR before tagging.
3. Runner capacity - macOS arm64 jobs are often never acquired - rerun.
4. A load-sensitive concurrency test - rerun with evidence; fix the retry
   budget only if it repeats.

## Activation conditions

Use whenever a check fails on a pull request, main, a version tag, or the
release workflow, or before pushing a change whose gates are expensive.

## Required inputs

Failing run or job URL/ID, the PR or tag it belongs to, the exact failing step,
and its log.

## Required documentation

1. `AGENTS.md`
2. `rules/00-source-of-truth.md` and the numbered rule relevant to the change
3. `.github/workflows/ci.yml`, `test.yml`, `security.yml`, `fuzz.yml`,
   `build.yml`, `release.yml`
4. `docs/engineering/validation-evidence.md`

## Branch and merge rules

- `main` is protected: changes land only through a pull request. A direct
  `git push origin main` is rejected with `GH006: Protected branch update
  failed`.
- Required checks are the jobs below. A red check blocks merge.
- Never rewrite published history. The one accepted exception is moving a
  version tag that has not produced a release yet (no GitHub release exists
  for it).

## The complete gate inventory

### CI entry point (`ci.yml`, runs on PRs and pushes to main)

Reusable workflows: Test gate, Security gate, Fuzz (short).

### Test gate (`test.yml`)

| Check | What it runs | Local equivalent |
| --- | --- | --- |
| Frontend dist (shared) | `npm ci` + `npm run build`, SHA-256 manifest | `npm --prefix desktop/frontend ci; npm --prefix desktop/frontend run build` |
| Rust quality | fmt, check, clippy `-D warnings`, `cargo doc -D warnings` | `cargo fmt --all -- --check; cargo check --locked --all-targets; cargo clippy --locked --all-targets -- -D warnings; cargo doc --locked --no-deps --all-features` |
| Headless CLI (no GTK/WebKit) | release build `--no-default-features` + `scripts/ci/headless-cli-smoke.sh` | `cargo build --locked --release --bin trvaru --no-default-features` |
| Rust tests (ubuntu-24.04, macos-15, windows-2025) | `cargo nextest run --locked --all-targets`, then `cargo test --locked --doc` | same (build the frontend dist first: tauri-codegen needs `desktop/frontend/dist`) |
| Frontend | `npm ci`, typecheck, lint, test, build (Node 22) | `npm --prefix desktop/frontend run typecheck; ... run lint; ... run test; ... run build` |
| Repository policy checks | `check-module-boundaries.py`, `check-docs.py`, `check-ui-anti-slop.py`, `check-versions.py`, `check-branding.py`, `check-workflows.py`, `check-desktop-ipc-parity.py` | the same `python -B scripts/...` commands |
| Coverage gate | `cargo llvm-cov --locked --all-targets --lcov`, then `scripts/check-coverage.py` (overall 60%, critical 80%, desktop IPC 40%) | same with `cargo llvm-cov` installed |

Rust tests are the long pole (about 18 to 32 minutes per OS). `nextest` is
installed with `continue-on-error`, so a Windows install-action flake falls back
to `cargo test` instead of failing the job.

### Security gate (`security.yml`)

| Check | What it runs | Local equivalent |
| --- | --- | --- |
| Cargo audit | `cargo audit --file Cargo.lock` | `cargo audit --file Cargo.lock` |
| Cargo deny | `cargo deny --locked check all` | same (policy in `deny.toml`) |
| OSV scanner | OSV-Scanner over `Cargo.lock` and `desktop/frontend/package-lock.json`, ignores in `.github/osv-scanner.toml` | run the pinned container if Docker is available |
| Gitleaks | full-history secret scan; reviewed false positives go in `.gitleaksignore` | `gitleaks` if installed |
| Dependency review | PR-only, fails on moderate or higher | n/a locally |
| CodeQL | Rust and JavaScript/TypeScript analysis | n/a locally |
| Actionlint and workflow policy | `actionlint .github/workflows/*.yml` + `scripts/check-workflows.py` | `python -B scripts/check-workflows.py` |

Every scanner step fails closed; there is no `continue-on-error` on scanner
steps.

### Fuzz short (`fuzz.yml`)

Builds the `fuzz/` targets on nightly and replays the committed corpus.

### Build desktop app (`build.yml`)

Unsigned Tauri installers for windows-x86_64, macos-aarch64, macos-x86_64,
linux-x86_64 plus the standalone CLI archive, then `scripts/ci/verify-artifacts.py`
and `scripts/smoke-cli.py`. Runs on PRs, main pushes (docs-only pushes are
skipped), version tags, and manual dispatch.

### Production release (`release.yml`)

Only a pushed `v*.*.*` tag (or a manual dispatch) starts it; merging a PR never
does. The comment at the top of the file is authoritative: validate -> gates
(test + security) in parallel with signed builds -> verify -> SBOM, checksums,
attestation -> draft release -> publish -> verify downloads.

## Release prerequisites (checked by the validate job)

Before any signed build starts, all of these must already be true on the tagged
commit:

1. Tag matches `^v\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$` and the version equals
   `Cargo.toml`'s `version`.
2. `desktop/tauri.conf.json` has `productName: Trvaru`,
   `identifier: app.trvaru.desktop`, and both updater endpoints
   (`updater-beta` and `updater-stable` `latest.json`).
3. `CHANGELOG.md` contains a `## [<version>]` section.
4. The tagged commit is an **ancestor of `origin/main`**
   (`git merge-base --is-ancestor HEAD origin/main`). A tag on an unmerged
   branch commit fails here even if everything else is right.
5. `README.md` contains exactly one
   `Latest beta: <https://github.com/d4rkNinja/trvaru/releases/tag/vX.Y.Z-beta.N>`
   link and, for a prerelease tag, it must name that exact tag. The
   `/releases/latest` route is rejected because GitHub ignores prereleases.
6. `scripts/check-versions.py` passes: `Cargo.toml`, `Cargo.lock`,
   `desktop/tauri.conf.json`, `desktop/frontend/package.json` and its lockfile,
   and `CHANGELOG.md` all agree.

The correct release order is therefore: land every change (including the
README link bump) on main through a PR, then tag the main tip and push it.

## Known infrastructure flakes (not code)

- macOS arm64: `The job was not acquired by Runner of type hosted even after
  multiple attempts` (with a capacity-constraints notice). The job is
  cancelled after ~25 minutes. Rerun the failed job; it is not a code failure.
- Node.js 20 deprecation annotations and CodeQL database-cleanup notices are
  noise.
- Windows Rust tests under extreme parallel load: the mixed-workload blackbox
  test can exhaust the 60-second vault-contention retry and surface
  `REVISION_CONFLICT` (exit 19) for a child run that should succeed. That is a
  structured contention result, not corruption or a panic. Rerun first. If it
  repeats, the retry budget (`MUTATION_CONTENTION_TIMEOUT` in
  `src/modules/credential/service.rs`) or a non-retrying `mutate` call site is
  the suspect.

## Step-by-step workflow

1. Identify the failing check by name and open its job log:
   `gh pr checks <pr-number>`, `gh run view <run-id>`,
   `gh run view <run-id> --log-failed`.
   When a run is still in progress, `gh run view --log` refuses; download the
   completed job's log through the API instead:
   `gh api repos/d4rkNinja/trvaru/actions/jobs/<job-id>/logs`.
2. Classify the failure using the four causes at the top. Read the actual
   error line before acting.
3. For a code failure, reproduce with the narrowest local gate from the table
   above, fix, and rerun that gate. Do not push a guess.
4. For a stale prerequisite, fix it on main through a PR (main is protected),
   then move the tag if it was already pushed and no release exists.
5. For runner capacity, `gh run rerun <run-id> --failed` and watch:
   `gh run watch <run-id> --interval 60 --exit-status`.
6. For a load flake, record the evidence (test name, error code, platform),
   rerun, and only change retry behavior if it reproduces.
7. Never weaken a test, threshold, permission, or assertion to make a check
   pass. Fix the cause or rerun the infrastructure failure.

## Architectural rules

Never change workflow semantics to make a check pass: no `continue-on-error` on
scanner steps, no lowered coverage thresholds, no path filters that leave a
required check pending forever, and no test retries that hide flakes. A rerun is
only for proven infrastructure failures (runner capacity, `hdiutil` busy,
cancelled jobs). Code fixes land through a pull request to protected `main`;
a version tag may be moved only while no release exists for it.

## PowerShell notes on this host

- PowerShell 5.1 does not support `&&`/`||`; chain with `;`.
- Inner double quotes are stripped when passing arguments to native tools, so
  `gh ... --jq 'select(.conclusion=="failure")'` breaks. Prefer `--json` and
  parse the JSON in the driver, or fetch the endpoint and filter in JavaScript.
- `python` is not always on PATH; use
  `C:\Users\alien\AppData\Local\Programs\Python\Python312\python.exe` (or `py`).

## Validation commands (full local gate before a release-impacting push)

```sh
cargo fmt --all -- --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
python3 -B scripts/check-module-boundaries.py
python3 -B scripts/check-docs.py
python3 -B scripts/check-ui-anti-slop.py
npm --prefix desktop/frontend ci
npm --prefix desktop/frontend run typecheck
npm --prefix desktop/frontend run lint
npm --prefix desktop/frontend run test
npm --prefix desktop/frontend run build
cargo audit --file Cargo.lock
cargo deny --locked check all
```

On Windows replace `python3` with the interpreter path above. Test artifacts
stay inside the repository (`target/trvaru-test-tmp/`).

## Open CI improvements (TODO)

Ordered backlog for making CI pass on the first attempt. Keep this list honest:
mark items done only with evidence, and never weaken a gate to shorten it.

### 1. Harden the vault-contention path

- [ ] Reproduce the `mixed_workload_at_twelve_workers_leaves_coherent_history`
      `REVISION_CONFLICT` deterministically with a local stress loop before
      changing retry behavior.
- [ ] Audit every user-facing mutation for a plain `mutate` call site
      (project, note, tags, environment, migration, workspace) and decide which
      ones must use `mutate_retrying`/`mutate_retrying_reusable`.
- [ ] Classify lock errors precisely: transient OS errors from lock
      acquisition/adoption (interrupted, too many open files, lock-table
      exhaustion) should be retryable contention, not an immediate
      `StoreError::Operation`/`DATASTORE_FAILURE`.
- [ ] Re-evaluate `MUTATION_CONTENTION_TIMEOUT` (60 s) and the 50 ms to 500 ms
      jittered backoff against 12-worker contention on a 2-core runner.
- [ ] Keep `REVISION_CONFLICT` as the honest structured result when the budget
      really is exhausted; never swallow it into a success.

### 2. Make CI faster

- [ ] Record the per-job critical path per run (Rust tests about 18 to 32 min,
      coverage about 33 to 42 min, fuzz about 18 min) and compare after changes.
- [ ] Skip the three-OS Rust matrix and the desktop build matrix on
      docs-only pull requests (build.yml already does this for branch pushes).
- [ ] Split or shrink the slowest blackbox tests (`credential_list_paginates...`
      about 10 min, `project_environment_lifecycle...` about 3 min) without
      dropping assertions.
- [ ] Check nextest profile settings and artifact reuse between the Rust tests
      and coverage jobs.
- [ ] Do not add test retries as a way to hide flakes; if retries are used,
      they must be reported in the summary.

### 3. Fix the release flow

- [ ] Add a local `scripts/ci/check-release-ready.py` that runs the validate
      job's conditions before tagging: tag/version match, README beta link,
      CHANGELOG section, tag commit is an ancestor of `origin/main`.
- [ ] Document the exact release command sequence in this skill (merge the
      README bump first, then tag the main tip, then push the tag).
- [ ] Consider a manual-dispatch helper that opens the README/CHANGELOG bump PR
      and, after a human merges it, tags main. Human authorization stays
      mandatory.

### 4. Runner capacity

- [ ] Treat `The job was not acquired by Runner of type hosted` as
      infrastructure-only: rerun the failed job, never mark it as a code
      failure.
## Required outputs

A classified failure (code, prerequisite, capacity, or load) with the exact
error line, the narrowest local gate that reproduces it, the fix or rerun
result, and a background watcher for anything rerun. Update the TODO list in
this skill when an item is proven.

## Failure handling

Report exactly which check failed, on which platform, with the error line, and
whether it was code, prerequisite, capacity, or load. Never claim a rerun
passed until the watcher reports it.

## Completion criteria

The failing check is green (or proven infrastructure-only and rerun green),
the root cause is stated, no gate was weakened, and any release prerequisite is
fixed on main before the tag is pushed.
